//! Texture contents the title writes itself (decision 0007, "Texture
//! memory"): streamed pages, layout-library copies, movie frames, glyph
//! atlases. Such a texture lives in console memory in its tiled layout;
//! before a submission samples its host copy, the memory is detiled into a
//! staging buffer when its content changed, and the staging buffer is
//! copied into the host texture.
//!
//! "Changed" means a page of the memory was written since the last detiling
//! ([`crate::watch`]), in write-watched memory; in physical-page views,
//! which cannot be watched, a content hash of the whole memory at every
//! submission that samples it.
//!
//! shortcut: a change detiles the whole texture, not the pages written.
//! Only textures read through descriptor tables are brought up to date
//! (directly indexed views are not known per draw); plane 0 is uploaded
//! (every mip and array slice), depth and stencil planes are not.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::host::{Batch, HostList, host};
use crate::object::This;

macro_rules! once {
    ($($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!($($arg)*));
    }};
}

/// A texture's upload state: the staging buffer laid out as the host
/// texture's subresources, and what was last detiled.
pub(crate) struct Staging {
    buffer: ID3D12Resource,
    /// Its bytes.
    #[cfg(feature = "diagnostics")]
    size: u64,
    data: *mut u8,
    footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    rows: Vec<u32>,
    layout: gta6_formats::texture::Layout,
    /// Mips per array slice.
    mips: u32,
    /// The staging buffer's bytes (counted in `STAGED` while it lives).
    bytes: u64,
    memory: *const u8,
    last: Mutex<Last>,
    /// Whether the staging buffer was detiled since a submitted list last
    /// uploaded it, and whether one has uploaded it at all: a list records
    /// the upload only then. (Every list that sampled a title texture
    /// uploaded all of it again, changed or not: 5,411 subresource copies
    /// of 1,120 textures in one frame of run 18.)
    dirty: std::sync::atomic::AtomicBool,
    uploaded: std::sync::atomic::AtomicBool,
    /// Whether the latest submission-time refresh prepared bytes that this
    /// list's copy may publish. A suppressed fallback leaves this false.
    ready: std::sync::atomic::AtomicBool,
    /// When a list last recorded a use of it (`crate::host::moment`).
    used: std::sync::atomic::AtomicU64,
    /// Levels on demand (`crate::tiles`): the texture's host copy was made
    /// without memory of its own when the staging buffer was made.
    on_demand: bool,
    /// For such a texture: the levels that were the title's at the last
    /// detiling (a bit a level; the staging buffer holds zeros for the
    /// others), and what that was judged by ([`Staging::judgement`]).
    detiled: std::sync::atomic::AtomicU32,
    judged: [std::sync::atomic::AtomicU64; 2],
    /// For such a texture: when an upload last left a held level without
    /// tiles (`crate::host::moment`, never 0; 0: none did). The upload is
    /// recorded again about a second later if the card has room by then
    /// ([`upload`]).
    waiting: std::sync::atomic::AtomicU64,
    /// The subresources the staging buffer holds changed bytes for
    /// (`GTA6_TEXTURE_PARTIAL`): set at the refresh that re-detiled them,
    /// cleared where an upload's copy of them was recorded - the same
    /// moments `dirty` is set and cleared, a subresource at a time. The
    /// whole `dirty` stays for the whole paths; the upload copies every
    /// subresource when it is set, and only the marked ones otherwise.
    dirty_sub: Mutex<Vec<bool>>,
    /// The size of the buffer if it came from the pool of spare staging
    /// buffers and goes back to it ([`staging_buffer`]); 0: a buffer of its
    /// own, released when this is dropped.
    pooled: u64,
    /// Opt-in compute source and immutable per-subresource plans.
    gpu: Option<GpuTexture>,
}

/// The GPU detile path's immutable geometry and queue-ordered destination
/// state. Plans may be shared; each submission creates its own descriptors.
struct GpuTexture {
    source: Arc<crate::shadow::Shadow>,
    parts: Vec<(Arc<crate::detile::GpuPlan>, u32)>,
    /// 0: COMMON before the first dispatch; 1: COPY_SOURCE afterwards.
    state: std::sync::atomic::AtomicU8,
}

/// A staging buffer nothing holds: the buffer and where it is mapped.
struct Spare(ID3D12Resource, usize);

// SAFETY: a D3D12 buffer and its mapping, touched by nobody while it is
// spare.
unsafe impl Send for Spare {}

/// Spare staging buffers by size (a power of two), and their bytes in all.
static SPARE: Mutex<(std::collections::BTreeMap<u64, Vec<Spare>>, u64)> =
    Mutex::new((std::collections::BTreeMap::new(), 0));
/// The most bytes kept spare, and the largest buffer that is pooled.
const SPARE_MOST: (u64, u64) = (256 << 20, 8 << 20);
/// Staging buffers taken from the spare ones, and made, since the start.
pub(crate) static SPARE_STATS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// A mapped upload buffer of `total` bytes for a texture's staging, all
/// zeros, and its pool size (0: not pooled).
///
/// Every texture the title streams in got a buffer of its own from the
/// host and gave it back when its staging went: about a quarter of a
/// millisecond to make (run 213's profile: 25 ms a frame on the recording
/// threads for some 100 uploads, most of it the graphics kernel waiting)
/// and more to free on the thread that submits. A streaming burst is 200
/// to 500 uploads in a frame (run 222), and those are the frames that
/// dip. Buffers of up to 8 MiB are now kept by size and used again,
/// zeroed as a new one is (levels not there yet must read as zeros).
/// `GTA6_STAGING_POOL=0`: made and freed each time, as before.
fn staging_buffer(host: &crate::host::Host, total: u64) -> Option<(ID3D12Resource, *mut u8, u64)> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let size = total.max(64 << 10).next_power_of_two();
    if size > SPARE_MOST.1
        || !*ON.get_or_init(|| std::env::var_os("GTA6_STAGING_POOL").is_none_or(|v| v != "0"))
    {
        return host
            .upload_buffer(total)
            .map(|(buffer, data)| (buffer, data, 0));
    }
    let spare = {
        let mut all = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        let taken = all.0.get_mut(&size).and_then(Vec::pop);
        if taken.is_some() {
            all.1 -= size;
        }
        taken
    };
    if let Some(Spare(buffer, data)) = spare {
        SPARE_STATS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // SAFETY: the buffer's own mapping, `size` bytes, which nothing
        // else holds.
        unsafe { std::ptr::write_bytes(data as *mut u8, 0, total as usize) };
        return Some((buffer, data as *mut u8, size));
    }
    SPARE_STATS[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    host.upload_buffer(size)
        .map(|(buffer, data)| (buffer, data, size))
}

/// What a texture's staging buffer holds: the hash of the memory detiled
/// (memory not watched), or the write-watch asking it was detiled after.
#[derive(Default)]
struct Last {
    hash: Option<blake3::Hash>,
    asked: u64,
    /// The frame a partly mapped texture was last read in.
    partial: Option<u64>,
    /// A hash a subresource, of its tiled bytes as the watch's read stands
    /// them (`GTA6_TEXTURE_PARTIAL`). All of them present: the partial path
    /// may run; any missing: the whole path runs, as before.
    hashes: Vec<Option<blake3::Hash>>,
    /// A hash a page of the texture's memory, as the last whole read held
    /// it (`GTA6_TEX_PAGEHASH`). All the pages present: the named-pages
    /// check may run; any missing: the whole path runs, as before.
    pages: HashMap<usize, blake3::Hash>,
}

#[cfg(feature = "diagnostics")]
struct PendingDetileVerification {
    destination: usize,
    address: u64,
    source_hash: blake3::Hash,
    expected: Vec<u8>,
}

#[cfg(feature = "diagnostics")]
static PENDING_DETILE_VERIFICATION: std::sync::Mutex<Option<PendingDetileVerification>> =
    std::sync::Mutex::new(None);

#[cfg(feature = "diagnostics")]
static DETILE_VERIFICATION_CLAIMED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "diagnostics")]
fn claim_detile_verification() -> bool {
    use std::sync::atomic::Ordering;
    !DETILE_VERIFICATION_CLAIMED.swap(true, Ordering::Relaxed)
}

/// Drops a scheduled comparison when its queue wait could not be proven.
/// The raw destination pointer must never be reused by a later verification.
#[cfg(feature = "diagnostics")]
pub(crate) fn discard_detile_verification() {
    let _ = PENDING_DETILE_VERIFICATION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
}

/// Checks the one diagnostic dispatch after its queue fence has completed.
#[cfg(feature = "diagnostics")]
pub(crate) fn verify_detile() {
    let pending = PENDING_DETILE_VERIFICATION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(pending) = pending else {
        if crate::detile::trace(17) {
            tracing::warn!("GPU detile stage 17: no output verification was scheduled");
        }
        return;
    };
    // SAFETY: the submitted texture step retains this mapped staging buffer
    // until after submission and verification.
    let actual = unsafe {
        std::slice::from_raw_parts(pending.destination as *const u8, pending.expected.len())
    };
    let mismatches = actual
        .iter()
        .zip(&pending.expected)
        .filter(|(a, b)| a != b)
        .count();
    if mismatches == 0 {
        if crate::detile::trace(16) {
            tracing::warn!(
                address = format_args!("{:#x}", pending.address),
                source_hash = %pending.source_hash,
                bytes = actual.len(),
                hash = %blake3::hash(actual),
                "GPU detile stage 16: output verified against CPU detile"
            );
        }
    } else {
        let first = actual
            .iter()
            .zip(&pending.expected)
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        let from = first.saturating_sub(8).min(actual.len().saturating_sub(16));
        let to = from + 16;
        tracing::error!(
            address = format_args!("{:#x}", pending.address),
            source_hash = %pending.source_hash,
            bytes = actual.len(),
            mismatches,
            first,
            actual_window = ?actual.get(from..to),
            expected_window = ?pending.expected.get(from..to),
            expected_hash = %blake3::hash(&pending.expected),
            actual_hash = %blake3::hash(actual),
            "GPU detile stage 16: output differs from CPU detile"
        );
    }
}

/// The new hash when `bytes` differ from the last contents detiled. The
/// caller commits it only after detiling succeeds. Write-watch says that
/// memory was written, not that its contents changed: our own copy-back
/// writes can mark a texture again while leaving every byte as it was.
fn hash_changed(last: &Last, bytes: &[u8]) -> Option<blake3::Hash> {
    let hash = stepped(1, || blake3::hash(bytes));
    (last.hash != Some(hash)).then_some(hash)
}

/// Commit a new hash only when detiling finished. A failed detile leaves
/// partial staging contents, so it must be tried again rather than hidden by
/// the hash of bytes that were never fully detiled.
fn commit_detile(last: &mut Last, hash: blake3::Hash, detile: impl FnOnce() -> bool) -> bool {
    if !stepped(2, detile) {
        // Staging may now mix old and new contents. Keeping the old hash
        // would hide a repair if the title reverted to those old bytes.
        last.hash = None;
        last.asked = 0;
        return false;
    }
    last.hash = Some(hash);
    true
}

/// A partly mapped texture reads unmapped pages as synthetic zeros. With no
/// page mapped at all those zeros are not title contents: invalidate the hash
/// but leave staging alone until real pages arrive. Real zero bytes must be
/// detiled so that they replace any non-zero staging.
fn commit_partial_detile(
    last: &mut Last,
    bytes: &[u8],
    mapped_bytes: impl FnOnce() -> u64,
    detile: impl FnOnce() -> bool,
) -> bool {
    let all_zero = bytes.iter().all(|&b| b == 0);
    // This check precedes hash equality: synthetic zeros may have the same
    // hash as real zero bytes committed before every page was unmapped.
    if all_zero && mapped_bytes() == 0 {
        last.hash = None;
        last.asked = 0;
        return false;
    }
    let hash = stepped(1, || blake3::hash(bytes));
    if last.hash == Some(hash) {
        return false;
    }
    if !commit_detile(last, hash, detile) {
        last.partial = None;
        return false;
    }
    true
}

// SAFETY: the staging mapping is written only at submission, under
// `last`'s lock; the title memory is only read.
unsafe impl Send for Staging {}
// SAFETY: as above.
unsafe impl Sync for Staging {}

static STAGING: Mutex<Option<HashMap<usize, Arc<Staging>>>> = Mutex::new(None);

/// The buffer a texture the host writes is copied through into the texture
/// of a view the title placed in its memory in another format
/// ([`alias`]): every level of every layer as each of the two formats lays
/// it out for a copy (the same bytes: the texels are as wide), the written
/// texture's layout first.
struct Through {
    buffer: ID3D12Resource,
    parts: Vec<(
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    )>,
}

/// The most levels times layers [`alias`] copies (a cube of nine levels).
const ALIAS_PARTS: u32 = 54;

// SAFETY: a device-local buffer only lists record copies with.
unsafe impl Send for Through {}
// SAFETY: as above.
unsafe impl Sync for Through {}

/// The copy buffers of [`alias`], by the placed view's texture.
static THROUGH: Mutex<Option<HashMap<usize, Arc<Through>>>> = Mutex::new(None);

/// Brings `placed`, the texture of a view the title placed in the memory
/// of `source` in another format (`crate::resource::alias_of`), up to date
/// with what the host wrote to `source`: the texels of every level and
/// layer are copied as they are, through a buffer (the host copies between
/// two formats of one texel width in no other way). Recorded the first time
/// the list reads the view
/// and again whenever the list used `source` in another way since (wrote
/// it, or read it itself). Leaves `placed` in the copy destination state,
/// as [`upload`] does. False if the copy cannot be made: the caller fills
/// the texture from title memory, as before.
pub(crate) fn alias(list: &HostList, placed: This, source: This) -> bool {
    const TARGET_OR_UNORDERED: u32 = 0x4 | 0x8;
    const COPY_DEST: u32 = 0x400;
    const COPY_SOURCE: u32 = 0x800;
    let (Some(to), Some(from)) = (
        crate::resource::host_resource(placed),
        crate::resource::host_resource(source),
    ) else {
        return false;
    };
    let Some(host) = host() else { return false };
    let through = {
        let mut map = THROUGH.lock().unwrap_or_else(|e| e.into_inner());
        let map = map.get_or_insert_with(HashMap::new);
        match map.get(&(placed as usize)) {
            Some(through) => through.clone(),
            None => {
                // SAFETY: live textures.
                let (of_from, of_to) = unsafe { (from.GetDesc(), to.GetDesc()) };
                // Levels times layers (a volume's slices are one part).
                let count = |d: &D3D12_RESOURCE_DESC| {
                    let layers = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D {
                        1
                    } else {
                        u32::from(d.DepthOrArraySize)
                    };
                    u32::from(d.MipLevels) * layers
                };
                let parts = count(&of_from);
                if parts == 0 || parts > ALIAS_PARTS || parts != count(&of_to) {
                    return false;
                }
                let mut rows = [(); 2]
                    .map(|()| vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); parts as usize]);
                let mut bytes = [0u64; 2];
                // SAFETY: plain queries; the out pointers are ours and
                // hold `parts` layouts each.
                unsafe {
                    host.device.GetCopyableFootprints(
                        &of_from,
                        0,
                        parts,
                        0,
                        Some(rows[0].as_mut_ptr()),
                        None,
                        None,
                        Some(&mut bytes[0]),
                    );
                    host.device.GetCopyableFootprints(
                        &of_to,
                        0,
                        parts,
                        0,
                        Some(rows[1].as_mut_ptr()),
                        None,
                        None,
                        Some(&mut bytes[1]),
                    );
                }
                let alike = rows[0].iter().zip(&rows[1]).all(|(a, b)| {
                    let (fa, fb) = (a.Footprint, b.Footprint);
                    a.Offset == b.Offset
                        && (fa.Width, fa.Height, fa.Depth, fa.RowPitch)
                            == (fb.Width, fb.Height, fb.Depth, fb.RowPitch)
                });
                if bytes[0] == 0 || bytes[0] != bytes[1] || !alike {
                    return false;
                }
                let Some(buffer) = host.uav_buffer(bytes[0]) else {
                    return false;
                };
                crate::host::name(&buffer, || {
                    format!(
                        "alias copy {}x{} f{} to f{}",
                        of_from.Width, of_from.Height, of_from.Format.0, of_to.Format.0
                    )
                });
                tracing::info!(
                    view = ?placed,
                    texture = ?source,
                    width = of_from.Width,
                    height = of_from.Height,
                    parts,
                    written_as = of_from.Format.0,
                    read_as = of_to.Format.0,
                    "a view placed in the memory of a texture the host writes, in another format: read from that texture by a copy on the host"
                );
                let [of_written, of_read] = rows;
                let through = Arc::new(Through {
                    buffer,
                    parts: of_written.into_iter().zip(of_read).collect(),
                });
                map.insert(placed as usize, through.clone());
                through
            }
        }
    };
    let first = list.first_use(placed as usize);
    // The source's first use in the list records nothing (its prelude
    // brings it to the state); a use in another way since the last copy
    // shows as a change of state.
    let before = list
        .transition(source, COPY_SOURCE)
        .map(|(texture, before)| {
            let state = crate::host::legal_state(texture, COPY_SOURCE);
            let barrier = crate::host::transition(
                texture,
                D3D12_RESOURCE_STATES(before as i32),
                D3D12_RESOURCE_STATES(state as i32),
            );
            // SAFETY: an open list and a live texture.
            unsafe { list.list.ResourceBarrier(&[barrier]) };
            before
        });
    if !first && before.is_none() {
        return true;
    }
    card_writes(list, placed, to, None);
    crate::list::ensure_state(list, placed, COPY_DEST);
    let part = |texture: &ID3D12Resource, index: usize| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: index as u32,
        },
    };
    let rows = |row: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(&through.buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: *row,
        },
    };
    let (common, read, written) = (
        D3D12_RESOURCE_STATE_COMMON,
        D3D12_RESOURCE_STATE_COPY_SOURCE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    #[cfg(feature = "diagnostics")]
    list.note_op(|| format!("alias copy of {source:?} into {placed:?}"));
    // SAFETY: an open list and live resources; the buffer is as big as
    // the footprints and rests in the common state between copies.
    unsafe {
        list.list
            .ResourceBarrier(&[crate::host::transition(&through.buffer, common, written)]);
        for (index, (of_written, _)) in through.parts.iter().enumerate() {
            list.list
                .CopyTextureRegion(&rows(of_written), 0, 0, 0, &part(from, index), None);
        }
        list.list
            .ResourceBarrier(&[crate::host::transition(&through.buffer, written, read)]);
        for (index, (_, of_read)) in through.parts.iter().enumerate() {
            list.list
                .CopyTextureRegion(&part(to, index), 0, 0, 0, &rows(of_read), None);
        }
        list.list
            .ResourceBarrier(&[crate::host::transition(&through.buffer, read, common)]);
    }
    list.keep(&through.buffer);
    // A draw that also writes the source (a view of it handled before
    // this one) needs it in that state again; the next read of the alias
    // then copies once more, as it must after a write.
    if let Some(before) = before
        && before & TARGET_OR_UNORDERED != 0
    {
        crate::list::ensure_state(list, source, before);
    }
    true
}

/// Whether a texture refresh that finds the runtime remapping title memory
/// goes on without waiting for it (`GTA6_TEXTURE_NO_WAIT=1`; off by
/// default).
///
/// A texture whose memory is all mapped is read in place, under a lock
/// the runtime takes alone while it changes a mapping
/// (`crate::watch::title_memory_reading`), so that no page goes away under
/// the read. While the world streams in the runtime remaps all the time,
/// and each of the frame's 150-360 refreshes waited for it: runs 99-101
/// have 4, 15 and 16 frame lines with over 300 ms of "textures", up to
/// 3,708 ms, and on every one of them the wait for this lock is the whole
/// of it (1,345 of 1,381 ms; 3,630 of 3,708; the write-watch askings 3-12
/// ms, the texture's own lock 0).
///
/// With the switch the refresh asks for the lock without waiting. If the
/// runtime has it, the texture is read through the kernel instead, which
/// needs no lock: it fails if a page is not there, and then the texture is
/// left as it is and read at its next refresh, a frame later. A read
/// through the kernel costs about 0.6 ms a megabyte against 0.3 in place.
///
/// What changes for the picture: a texture that arrives while the runtime
/// is remapping may show a frame later. It never shows partly read.
fn no_wait() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_TEXTURE_NO_WAIT").is_some_and(|v| v == "1"))
}

/// Since the last frame-rate line, with [`no_wait`]: refreshes that read
/// through the kernel because title memory was being remapped, and those
/// left for the next refresh because a page was not there.
pub(crate) static UNLOCKED: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// Since the last frame-rate line, of texture refreshes on every thread, in
/// microseconds: waiting for the texture's own lock (another thread is
/// refreshing the same texture), asking the write watch and the guards,
/// waiting for title memory to hold still (the lock the runtime takes
/// alone while it remaps, `crate::watch::title_memory_reading`), and the
/// refreshes in all.
///
/// While the world streams in, the frame line's "textures" is seconds a
/// frame in some runs and tenths in others for the same megabytes (2,566
/// ms for 110 MB in run 93, 314 ms for 132 MB in run 91; before these
/// counters, runs 81, 83, 85 and 94 each had lines of 1.5-2.9 s), and the
/// submitting thread is not running while it lasts (run 93: 240-310 ms of
/// its own time a frame beside 1,100-1,800 ms of "textures"): it waits.
/// These say for what.
pub(crate) static REFRESH_WAITS: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// `f`'s result, its time added to [`REFRESH_WAITS`]' place `slot`.
fn waited<T>(slot: usize, f: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let out = f();
    let us = started.elapsed().as_micros() as u64;
    REFRESH_WAITS[slot].fetch_add(us, std::sync::atomic::Ordering::Relaxed);
    if slot == 2 {
        crate::framelog::add(crate::framelog::T::RefreshStillUs, us);
    }
    out
}

/// Microseconds a frame's texture refreshes spent working, all threads, by
/// step: [0] reading title memory (through the kernel or in place, as the
/// path goes by it), [1] hashing it, [2] detiling it into the staging
/// buffer. What the frame line's refresh waits are not is the work; this
/// says how the work splits (host.rs's refresh line).
pub(crate) static REFRESH_STEPS: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Bytes hashed a frame by each of the refresh's paths, all threads:
/// [0] the write watch's whole read, [1] the guard's in-place read,
/// [2] a partly mapped texture's read, [3] the named-pages checks (the
/// pages they hashed before passing the texture over or skipping it);
/// [4] page maps filled, [5] page maps dropped (a count each); [6] the
/// guard path's whole hashes (a count each — the textures it hashed may
/// repeat within a frame, one hash per submission that had them due).
pub(crate) static REFRESH_HASHED: [std::sync::atomic::AtomicU64; 7] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 7];

/// `f`'s result, its time added to [`REFRESH_STEPS`]' place `slot`.
fn stepped<T>(slot: usize, f: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let out = f();
    let us = started.elapsed().as_micros() as u64;
    REFRESH_STEPS[slot].fetch_add(us, std::sync::atomic::Ordering::Relaxed);
    out
}

thread_local! {
    /// Room to read a texture's memory into: one buffer per submitting
    /// thread. Each texture kept its own, a second copy in memory of every
    /// write-watched or partly mapped texture ever sampled, for the run.
    static READ: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Calls `f` with `size` bytes of this thread's read buffer (their
/// contents are whatever the last texture left).
fn with_read<R>(size: usize, f: impl FnOnce(&mut [u8]) -> R) -> R {
    READ.with(|read| {
        let mut read = read.borrow_mut();
        if read.len() < size {
            read.resize(size, 0);
        }
        f(&mut read[..size])
    })
}

/// Whether a texture all of whose memory is mapped is read through the
/// kernel's copy instead of in place (`GTA6_TEXTURE_COPY=1`; off by
/// default). Round 3 of the memory work read every such texture that way
/// to be safe from pages taken away under the read; it cost 0.6 ms per MB
/// against 0.3 in place (90-105 ms a frame while the world streams in, runs
/// 72 and 73, against 20-40), and both runs with it lost the graphics
/// device, for a reason not found. The read in place is safe now for
/// another reason (`crate::watch::title_memory_reading`); this switch is
/// left to tell whether the copy was what lost the device.
fn through_copy() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_TEXTURE_COPY").is_some_and(|v| v == "1"))
}

/// How many frames apart a view-memory texture's whole hash is taken (the
/// turn; `GTA6_TEX_HASH_EVERY`, default 8, the delivered behaviour). The
/// turn is what finds writes the guards cannot see; its cost is the view
/// textures' bytes over this, a frame — hashed whole.
fn hash_every() -> u64 {
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("GTA6_TEX_HASH_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v >= 1)
            .unwrap_or(8)
    })
}

/// Whether a texture with no detector at all (neither write watched nor a
/// guarded view) is hashed at its turn only (`GTA6_TEX_TURN=1`; off by
/// default: it is hashed at every refresh, the delivered behaviour).
fn turn_unwatched() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_TEX_TURN").is_some_and(|v| v == "1"))
}

/// Calls `f` with the `size` bytes of title memory at `memory`, read
/// through the kernel into this thread's read buffer; pages that are not
/// there read as zeros. The bytes are those a read in place would see.
fn with_title<R>(memory: *const u8, size: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    with_read(size, |read| {
        crate::host::copy_mapped(read.as_mut_ptr(), memory, size, false);
        f(read)
    })
}

/// Staging buffers alive (also those only a list still holds) and their
/// bytes.
static STAGED: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

impl Drop for Staging {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        STAGED[0].fetch_sub(1, Relaxed);
        STAGED[1].fetch_sub(self.bytes, Relaxed);
        // Nothing holds the staging any more (lists keep it until they are
        // reset, after their submission has run): its buffer is spare.
        if self.pooled != 0 {
            let mut all = SPARE.lock().unwrap_or_else(|e| e.into_inner());
            if all.1 + self.pooled <= SPARE_MOST.0 {
                all.1 += self.pooled;
                all.0
                    .entry(self.pooled)
                    .or_default()
                    .push(Spare(self.buffer.clone(), self.data as usize));
            }
        }
    }
}

/// For the memory line: staging buffers alive, their bytes, and how many
/// of them their texture still has (the others wait for a list's reset).
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 3] {
    use std::sync::atomic::Ordering::Relaxed;
    let kept = STAGING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map_or(0, |map| map.len() as u64);
    [STAGED[0].load(Relaxed), STAGED[1].load(Relaxed), kept]
}

/// Staging buffers let go as idle since the start, and their bytes.
static LET_GO: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// For the memory line: staging buffers let go as idle, and their bytes.
#[cfg(feature = "diagnostics")]
pub(crate) fn let_go() -> [u64; 2] {
    use std::sync::atomic::Ordering::Relaxed;
    [LET_GO[0].load(Relaxed), LET_GO[1].load(Relaxed)]
}

/// Lets go of the staging buffers no list recorded a use of for `IDLE_MS`
/// and `IDLE_FRAMES` frames and no list holds: a staging buffer is system memory the size of its
/// texture, kept so that an unchanged texture is not uploaded again, and
/// those of textures no longer sampled were kept for the run (2,246 of
/// them, 2.1 GB, at the end of run 24). The next list that samples such a
/// texture makes a staging buffer anew, detiles and uploads once more.
/// Called before a submission starts, by the thread that submits.
pub(crate) fn let_go_idle() {
    use std::sync::atomic::Ordering::Relaxed;
    const IDLE_FRAMES: u64 = 4;
    let mut map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(map) = map.as_mut() else {
        return;
    };
    if map.is_empty() {
        return;
    }
    let idle_ms = crate::host::ram_idle_ms(crate::host::available_physical_ram());
    // A list that recorded an upload or a check holds the staging until it
    // is reset: one only the table holds is named by no list, recorded or
    // running.
    let (mut went, mut bytes) = (0u64, 0u64);
    map.retain(|_, s| {
        let keep = Arc::strong_count(s) > 1
            || !crate::host::long_ago(s.used.load(Relaxed), idle_ms, IDLE_FRAMES);
        if !keep {
            LET_GO[0].fetch_add(1, Relaxed);
            LET_GO[1].fetch_add(s.bytes, Relaxed);
            went += 1;
            bytes += s.bytes;
        }
        keep
    });
    if went > 0 {
        crate::host::trail(|| {
            format!(
                "sweep: {went} staging buffers of textures let go ({} KiB), held by no list",
                bytes >> 10
            )
        });
    }
}

/// Textures the host GPU wrote by a copy or resolve: their contents are on
/// the host, not in title memory, which stays as it was.
static HOST_WRITTEN: Mutex<Option<std::collections::HashSet<usize>>> = Mutex::new(None);

/// A host copy or resolve writes `resource`.
pub(crate) fn host_written(resource: This) {
    let new = {
        let mut set = HOST_WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        set.get_or_insert_with(Default::default)
            .insert(resource as usize)
    };
    // Diagnostics (run 177): where its title memory is, for placed views
    // the title reads that memory through ([`placed_in_host_written`]).
    if new && let Some((at, desc)) = crate::resource::texture_memory(resource) {
        // SAFETY: 56 bytes in the description's layout.
        let words = unsafe {
            std::ptr::from_ref(&desc)
                .cast::<[u32; 14]>()
                .read_unaligned()
        };
        let bytes = crate::resource::placed_bytes(&words).unwrap_or(0);
        if !at.is_null() && bytes > 0 {
            HOST_WRITTEN_AT
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    at as u64,
                    (
                        bytes,
                        words[4],
                        words[6],
                        words[7],
                        words[8],
                        resource as usize,
                    ),
                );
        }
    }
}

/// The title memory of textures the host copied into, by address: bytes
/// and description words 4, 6, 7 and 8 (width, height, layers and levels,
/// format).
static HOST_WRITTEN_AT: Mutex<std::collections::BTreeMap<u64, (u64, u32, u32, u32, u32, usize)>> =
    Mutex::new(std::collections::BTreeMap::new());

/// A texture the title placed at `address` (description words `desc`) was
/// made: says so once if it lies in the memory of a texture the host
/// copied into ([`host_written`]). Its own host copy is filled from title
/// memory, which the copy never reached: the copied texels are on the
/// card in the other texture, where no shader that reads this view finds
/// them.
pub(crate) fn placed_in_host_written(address: u64, desc: &[u32; 14]) {
    let hit = {
        let map = HOST_WRITTEN_AT.lock().unwrap_or_else(|e| e.into_inner());
        map.range(..=address)
            .next_back()
            .filter(|(at, d)| address < **at + d.0)
            .map(|(at, d)| (*at, *d))
    };
    if let Some((at, (bytes, width, height, layers_levels, format, _))) = hit {
        static SAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 200 {
            tracing::warn!(
                view_address = format_args!("{address:#x}"),
                view_offset = address - at,
                view_width = desc[4],
                view_height = desc[6],
                view_layers_levels = format_args!("{:#x}", desc[7]),
                view_format = desc[8],
                copied_address = format_args!("{at:#x}"),
                copied_bytes = bytes,
                copied_width = width,
                copied_height = height,
                copied_layers_levels = format_args!("{layers_levels:#x}"),
                copied_format = format,
                "HERO LEAD: a placed texture view lies in the memory of a texture the host copied into: it is filled from title memory, which the copy never reached"
            );
        }
    }
}

/// Whether the host GPU wrote `resource` by a copy or resolve
/// ([`host_written`]): its host copy cannot be made again from title
/// memory.
pub(crate) fn host_wrote(resource: usize) -> bool {
    HOST_WRITTEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|set| set.contains(&resource))
}

/// The title released a resource.
pub(crate) fn forget(resource: usize) {
    let mut map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = map.as_mut() {
        map.remove(&resource);
    }
    let mut set = HOST_WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(set) = set.as_mut() {
        set.remove(&resource);
    }
    // Its memory may be given to other textures now (run 177: most of the
    // "HERO LEAD" lines were views in memory a released texture had held).
    HOST_WRITTEN_AT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|_, d| d.5 != resource);
    let mut through = THROUGH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(through) = through.as_mut() {
        through.remove(&resource);
    }
}

/// Whether `resource`'s host copy takes its contents from title memory:
/// a texture the host GPU does not render to or write.
pub(crate) fn title_written(texture: &ID3D12Resource) -> bool {
    const TARGET_DEPTH_UNORDERED: i32 = 0x7;
    // SAFETY: a live resource.
    unsafe { texture.GetDesc() }.Flags.0 & TARGET_DEPTH_UNORDERED == 0
}

/// Records, once per list, the copy of `resource`'s staging buffer into
/// its host copy, and the detiling that refreshes the staging buffer at
/// submission if the memory changed. Leaves the texture in the copy
/// destination state.
pub(crate) fn upload(list: &HostList, resource: This, texture: &ID3D12Resource) {
    let host_written = HOST_WRITTEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|set| set.contains(&(resource as usize)));
    // shortcut: a texture the host copied into keeps the host's contents
    // even if the title later writes its memory too.
    if host_written || !list.first_use(resource as usize) {
        return;
    }
    let Some(staging) = staging(resource, texture) else {
        return;
    };
    use std::sync::atomic::Ordering::Relaxed;
    staging.used.store(crate::host::moment(), Relaxed);
    if crate::detile::compute_test()
        && let Some(source) = staging.gpu.as_ref().map(|gpu| &gpu.source)
    {
        let (address, len) = staging.memory();
        // This step stays before the texture step, so a title copy recorded
        // earlier is visible and a later copy makes the texture due again.
        #[cfg(feature = "diagnostics")]
        if crate::detile::source_refresh_test() {
            list.defer_refresh(&source.clone(), address, len);
            if crate::detile::trace(12) {
                tracing::warn!(
                    address = format_args!("{address:#x}"),
                    len,
                    "GPU detile stage 12: exact-source refresh scheduled"
                );
            }
        }
        #[cfg(not(feature = "diagnostics"))]
        list.defer_refresh(&source.clone(), address, len);
    }
    // Levels on demand: a view of the texture now starts at another
    // level, or another texture now starts inside its span, with no byte
    // of its memory changed. The levels are judged anew: detiled again at
    // this list's submission, and uploaded by this list.
    if staging.on_demand && staging.judgement() != staging.judged() {
        staging.forget();
        staging.dirty.store(true, Relaxed);
    }
    // Levels on demand: the last upload left a held level without tiles
    // (the card had no room, or no heap could be had), and nothing else
    // would record an upload again until the title writes the texture: the
    // level stayed empty, the texture blurred or black. Asked again about
    // once a second, and only when the card has room; the staging buffer
    // still holds the level's bytes.
    if staging.on_demand {
        let since = staging.waiting.load(Relaxed);
        if since != 0 && crate::host::long_ago(since, 1000, 2) {
            if crate::resource::room_lately() {
                staging.waiting.store(0, Relaxed);
                staging.dirty.store(true, Relaxed);
                crate::tiles::STATS[10].fetch_add(1, Relaxed);
            } else {
                staging.waiting.store(crate::host::moment().max(1), Relaxed);
            }
        }
    }
    // The host texture has the staging buffer's contents: only the check
    // at submission is left, and what it finds changed the next list that
    // samples the texture uploads (a frame late where every list of the
    // frame was recorded before that check). With the partial path's marks
    // (`GTA6_TEXTURE_PARTIAL`), the upload is the marked subresources only;
    // a whole `dirty` uploads everything, as before.
    let bits: Vec<bool> = staging
        .dirty_sub
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let full = staging.dirty.load(Relaxed);
    if staging.uploaded.load(Relaxed) && !full && bits.iter().all(|&b| !b) {
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexSkipped, 1);
        list.defer_texture(staging);
        return;
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::TexUploads, 1);
    crate::framelog::add(crate::framelog::T::Uploads, 1);
    const COPY_DEST: u32 = 0x400;
    crate::list::ensure_state(list, resource, COPY_DEST);
    // The staging buffer lives as long as `staging`, which the deferred
    // refresh below holds until the list is reset.
    for (i, footprint) in staging.footprints.iter().enumerate() {
        if !full && !bits.get(i).copied().unwrap_or(false) {
            continue;
        }
        #[cfg(feature = "diagnostics")]
        {
            let f = footprint.Footprint;
            // SAFETY: live resources.
            let (gpu, d) = unsafe { (staging.buffer.GetGPUVirtualAddress(), texture.GetDesc()) };
            let len = u64::from(f.RowPitch) * u64::from(staging.rows[i]) * u64::from(f.Depth);
            list.note_read(
                || {
                    format!(
                        "texture upload {resource:?} ({}x{}x{} f{} mips {}) sub {i} of {} from staging {gpu:#x}+{:#x}: offset {:#x} {}x{}x{} pitch {}",
                        d.Width,
                        d.Height,
                        d.DepthOrArraySize,
                        d.Format.0,
                        d.MipLevels,
                        staging.footprints.len(),
                        staging.size,
                        footprint.Offset,
                        f.Width,
                        f.Height,
                        f.Depth,
                        f.RowPitch
                    )
                },
                (gpu + footprint.Offset, len),
            );
        }
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: i as u32,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(&staging.buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: *footprint,
            },
        };
        // SAFETY: an open list; both locations name live resources.
        unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
    // When the list is submitted, its copy takes what the staging buffer
    // holds by then: noted before the check below, which sets `dirty`
    // again if it detiles (the next list then uploads once more).
    {
        let staging = staging.clone();
        list.defer_host(move || {
            if staging.ready.load(Relaxed) {
                staging.uploaded.store(true, Relaxed);
                staging.dirty.store(false, Relaxed);
                staging.clear_dirty_sub();
            } else {
                // The copy still runs, but a later submission must refresh
                // and upload again rather than treating stale bytes as final.
                staging.uploaded.store(false, Relaxed);
                staging.dirty.store(true, Relaxed);
            }
        });
    }
    // Levels on demand (`crate::tiles`): after the check below, in the
    // order of this list's steps, and before the list is executed, the
    // levels the staging buffer holds as the title's are given the card's
    // memory if they have none. The list copies every level, so each one
    // given here is written whole by it (the rest are copies into no
    // memory, which the card drops).
    let on_demand = if staging.on_demand {
        crate::resource::host_tiled(resource)
    } else {
        None
    };
    let Some(on_demand) = on_demand else {
        // Once per submission however many of its lists sample the texture.
        list.defer_texture(staging);
        return;
    };
    list.defer_texture(staging.clone());
    list.defer_host(move || {
        let waiting = on_demand.uploaded(staging.detiled.load(Relaxed), staging.memory as u64);
        staging.waiting.store(
            if waiting {
                crate::host::moment().max(1)
            } else {
                0
            },
            Relaxed,
        );
        // A texture picked by index has no staging buffer after this
        // upload: its slots are made due again by the texture pass.
        if waiting {
            crate::descriptor::host::levels_waiting(staging.memory as u64);
        }
    });
}

/// Levels on demand: the levels a list claimed for its zeros
/// (`crate::tiles::Tiled::claim`), held by the list's submission-time
/// step. A list that is reset without having been submitted gives the
/// claim up, or the next list that writes those levels would send no zeros
/// and what its write does not cover would be what the tiles' last owner
/// left.
struct Claimed {
    on_demand: crate::resource::OnDemand,
    fresh: u32,
    ran: std::sync::atomic::AtomicBool,
}

impl Drop for Claimed {
    fn drop(&mut self) {
        if self.fresh != 0
            && !*self.ran.get_mut()
            && let Some(tiled) = self.on_demand.tiled()
        {
            tiled.unclaim(self.fresh);
        }
    }
}

/// Levels on demand (`crate::tiles`): the card itself is about to write
/// title texture `resource` in `list` (a copy or a resolve into level
/// `level`, or into every level). If its host copy `texture` was made
/// without memory, the levels written get theirs when the list is
/// submitted, ahead of it on the queue; the ones that have none yet are
/// first written with zeros, here in the same list, so that what the
/// card's write does not cover is not what the tiles' last owner left.
/// To be called before the list is brought to the state of that write.
/// shortcut: two lists that write the same new level, submitted in the
/// other order than recorded, lose the first one's write under the zeros
/// of the other; so does an upload recorded and not yet submitted.
pub(crate) fn card_writes(
    list: &HostList,
    resource: This,
    texture: &ID3D12Resource,
    level: Option<u32>,
) {
    let Some(on_demand) = crate::resource::host_tiled(resource) else {
        return;
    };
    let Some(tiled) = on_demand.tiled() else {
        return;
    };
    let levels = match level {
        Some(level) => tiled.with_level(level),
        None => tiled.every_level(),
    };
    if levels == 0 {
        return;
    }
    let fresh = tiled.claim(levels);
    // Of them, the ones whose zeros could not be recorded.
    let mut unzeroed = if host().is_none() { fresh } else { 0 };
    if fresh != 0
        && let Some(host) = host()
    {
        const COPY_DEST: u32 = 0x400;
        crate::list::ensure_state(list, resource, COPY_DEST);
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        for level in
            (0..u32::from(d.MipLevels).min(32)).filter(|&level| fresh & (1u32 << level) != 0)
        {
            let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut bytes = 0u64;
            // SAFETY: outputs for one subresource.
            unsafe {
                host.device.GetCopyableFootprints(
                    &d,
                    level,
                    1,
                    0,
                    Some(&mut footprint),
                    None,
                    None,
                    Some(&mut bytes),
                );
            }
            let Some((buffer, data)) = list.upload(host, bytes) else {
                // (With the levels that share its tiles, if it is one of
                // the small ones.)
                unzeroed |= tiled.with_level(level);
                continue;
            };
            // SAFETY: a mapped buffer of `bytes` bytes, just made.
            unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: level,
                },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above; the list holds the buffer until it is reset.
                pResource: unsafe { std::mem::transmute_copy(&buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: footprint,
                },
            };
            // SAFETY: an open list; both locations name live resources.
            unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
        }
    }
    // A new level without its zeros gets no tiles from this list: the
    // card's write into it is lost (the level reads zeros, as before the
    // write), which is less wrong than a part write over what the tiles'
    // last owner left. The next list that writes it claims it again.
    unzeroed &= fresh;
    if unzeroed != 0 {
        tiled.unclaim(unzeroed);
    }
    let levels = levels & !unzeroed;
    if levels == 0 {
        return;
    }
    let memory = crate::resource::texture_memory(resource).map_or(0, |(memory, _)| memory as u64);
    let step = Claimed {
        on_demand,
        fresh: fresh & !unzeroed,
        ran: std::sync::atomic::AtomicBool::new(false),
    };
    list.defer_host(move || {
        step.ran.store(true, std::sync::atomic::Ordering::Relaxed);
        step.on_demand.card_wrote(levels, memory);
    });
}

impl Staging {
    /// Levels on demand: what says, beside the mapping, which levels of
    /// the texture are the title's now. First the lowest level a live view
    /// of the texture shows (0 without a view that says): the title's own
    /// word, a texture it holds from level 3 on is viewed from level 3.
    /// Then where the next texture placed in this one's span starts, in
    /// bytes from this one's start (`u64::MAX`: none does): for a texture
    /// viewed from level 0 although a neighbour sits where its large
    /// levels would be.
    fn judgement(&self) -> [u64; 2] {
        let start = self.memory as u64;
        let first = crate::descriptor::host::first_viewed(start).map_or(0, u64::from);
        let limit =
            crate::descriptor::host::next_start(start, start.saturating_add(self.layout.size))
                .map_or(u64::MAX, |at| at - start);
        [first, limit]
    }

    /// What [`Staging::judgement`] said at the last detiling.
    fn judged(&self) -> [u64; 2] {
        use std::sync::atomic::Ordering::Relaxed;
        [self.judged[0].load(Relaxed), self.judged[1].load(Relaxed)]
    }

    /// Levels on demand: the levels that are the title's now, a bit a
    /// level. A level is held if no view starts above it, its bytes end
    /// before the next texture starts, and all of them are mapped. The
    /// smallest levels share the texture's first block and are held
    /// together. (The console layout: that block first, then the other
    /// levels from the smallest up, level 0 last:
    /// `gta6_formats::texture::Layout`.) A texture this cannot tell
    /// the levels of holds them all.
    fn held_levels(&self, [first, limit]: [u64; 2]) -> u32 {
        let mips = &self.layout.mips;
        if self.layout.slices != 1 || mips.is_empty() || mips.len() > 32 {
            return u32::MAX;
        }
        let tail = (self.layout.first_tail_mip as usize).min(mips.len());
        let there = |from: u64, to: u64| {
            to > from
                && to <= limit
                && committed(
                    self.memory.wrapping_add(from as usize),
                    (to - from) as usize,
                )
        };
        let mut held = 0u32;
        for (level, m) in mips.iter().enumerate().take(tail) {
            let end = if level == 0 {
                self.layout.slice_size
            } else {
                mips[level - 1].offset
            };
            if level as u64 >= first && there(m.offset, end) {
                held |= 1 << level;
            }
        }
        if tail < mips.len() && there(0, self.layout.alignment.min(self.layout.slice_size)) {
            for level in tail..mips.len() {
                if level as u64 >= first {
                    held |= 1 << level;
                }
            }
        }
        held
    }

    /// Forgets what the staging buffer was last filled from: the next
    /// refresh detiles anew, whether the memory changed or not.
    fn forget(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Last::default();
        self.dirty_sub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Whether the partial refresh may run (`GTA6_TEXTURE_PARTIAL=1`; off
    /// by default: the whole paths stay the delivered behaviour).
    fn partial() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("GTA6_TEXTURE_PARTIAL").is_some_and(|v| v == "1"))
    }

    /// Whether the named-pages check may run (`GTA6_TEX_PAGEHASH=1`; off by
    /// default: the whole paths stay the delivered behaviour). The write
    /// watch names the pages written since the last ask; a texture the
    /// title writes anew every frame with the same bytes (its own
    /// re-writes, or our landing's) is hashed whole for it at every
    /// refresh — 140 MB a frame hashed for a few changed. With the check,
    /// only the named pages are hashed against the map the last whole read
    /// recorded; all of them as they were: the texture is as it was, and
    /// the whole read, hash, detile and upload are passed over.
    fn pagehash() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("GTA6_TEX_PAGEHASH").is_some_and(|v| v == "1"))
    }

    /// The number of pages of the texture's watched memory.
    fn page_count(&self) -> usize {
        (self.layout.size as usize).div_ceil(crate::watch::PAGE)
    }

    /// The span of the texture's page `local` in its memory: the last page
    /// is as long as the memory left.
    fn page_span(&self, local: usize) -> (usize, usize) {
        let page = crate::watch::PAGE;
        let from = local * page;
        (from, (from + page).min(self.layout.size as usize))
    }

    /// Whether every page of `named` (global page numbers from the guard)
    /// still holds the bytes the map recorded, read in place — the caller
    /// holds title memory reading and the memory is committed. False at the
    /// first page that differs.
    fn named_pages_unchanged_inplace(&self, named: &[usize], last: &Last) -> bool {
        let base = (self.memory as usize) / crate::watch::PAGE;
        for &page in named {
            let local = page.saturating_sub(base);
            if local >= self.page_count() {
                continue;
            }
            let (from, to) = self.page_span(local);
            // SAFETY: committed memory of the texture's layout size, read
            // while title memory reading is held (the caller's `_mapped`).
            let bytes = unsafe {
                std::slice::from_raw_parts((self.memory as usize + from) as *const u8, to - from)
            };
            let hash = stepped(1, || blake3::hash(bytes));
            if last.pages.get(&local) != Some(&hash) {
                return false;
            }
        }
        true
    }

    /// Whether every page of `named` (global page numbers from the watch)
    /// still holds the bytes the map recorded: read through the kernel, one
    /// page at a time (a page that is not there reads as zeros, as the
    /// whole read would have it), hashed, held against `last`'s map. False
    /// at the first page that differs.
    fn named_pages_unchanged(&self, named: &[usize], last: &mut Last) -> bool {
        let base = (self.memory as usize) / crate::watch::PAGE;
        let mut same = true;
        for &page in named {
            let local = page.saturating_sub(base);
            if local >= self.page_count() {
                continue;
            }
            let (from, to) = self.page_span(local);
            with_read(to - from, |read| {
                crate::host::copy_mapped(
                    read.as_mut_ptr(),
                    (self.memory as usize + from) as *const u8,
                    to - from,
                    false,
                );
                let hash = stepped(1, || blake3::hash(read));
                if last.pages.get(&local) != Some(&hash) {
                    same = false;
                }
            });
            if !same {
                break;
            }
        }
        same
    }

    /// Records in `last`'s map the hashes of the pages the read buffer
    /// holds: the named pages anew (the map's other entries stay as the
    /// last whole read left them — pages not named since have not been
    /// written), and, while the map is not full, every page's (the first
    /// whole read under the switch fills it).
    fn record_pages(&self, read: &[u8], named: &[usize], last: &mut Last) {
        if !Self::pagehash() {
            return;
        }
        let base = (self.memory as usize) / crate::watch::PAGE;
        if last.pages.len() != self.page_count() {
            REFRESH_HASHED[4].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            last.pages.clear();
            for local in 0..self.page_count() {
                let (from, to) = self.page_span(local);
                last.pages.insert(local, blake3::hash(&read[from..to]));
            }
            return;
        }
        for &page in named {
            let local = page.saturating_sub(base);
            if local >= self.page_count() {
                continue;
            }
            let (from, to) = self.page_span(local);
            last.pages.insert(local, blake3::hash(&read[from..to]));
        }
    }

    /// Each subresource's byte span in the texture's watched memory, in
    /// subresource order, read from the console layout the way
    /// [`Staging::held_levels`] reads it: the tail block first (all the
    /// tail's mips share it, so their spans repeat and they dirty
    /// together), the other levels from the smallest up, level 0 last.
    /// `None`: the layout does not tile the slice into disjoint spans this
    /// reading can vouch for, and the whole path must stay.
    fn subresource_extents(&self) -> Option<Vec<(u64, u64)>> {
        let slice = self.layout.slice_size;
        let mut extents = Vec::with_capacity(self.footprints.len());
        for i in 0..self.footprints.len() {
            let (mip, s) = (i as u32 % self.mips, i as u32 / self.mips);
            let m = self.layout.mips.get(mip as usize)?;
            let span = if mip >= self.layout.first_tail_mip {
                0..self.layout.alignment.min(slice)
            } else {
                let end = if mip == 0 {
                    slice
                } else {
                    self.layout.mips.get(mip as usize - 1)?.offset
                };
                m.offset..end
            };
            if span.start >= span.end || span.end > slice {
                return None;
            }
            extents.push((
                u64::from(s) * slice + span.start,
                u64::from(s) * slice + span.end,
            ));
        }
        // The spans must not overlap once the tail's repeats are collapsed:
        // a layout this reading cannot name gets the whole path, never a
        // texture half-copied from a guessed span.
        let mut spans = extents.clone();
        spans.sort_unstable();
        spans.dedup();
        for pair in spans.windows(2) {
            if pair[0].1 > pair[1].0 {
                return None;
            }
        }
        Some(extents)
    }

    /// Marks subresource `i` as holding changed staging bytes.
    fn mark_dirty_sub(&self, i: usize) {
        let mut bits = self.dirty_sub.lock().unwrap_or_else(|e| e.into_inner());
        if bits.len() <= i {
            bits.resize(i + 1, false);
        }
        bits[i] = true;
    }

    /// Marks every subresource as unchanged.
    fn clear_dirty_sub(&self) {
        self.dirty_sub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fill(false);
    }

    /// Detiles subresource `i` of `tiled` - the texture's whole memory, as
    /// the watch's read stands it - into its place in the staging buffer.
    /// The whole [`Staging::detile`] is this same loop over every
    /// subresource; this is its one turn, the held-level check already
    /// made by the caller.
    fn detile_from(&self, tiled: &[u8], i: usize) -> bool {
        let (mip, slice) = (i as u32 % self.mips, i as u32 / self.mips);
        let placed = &self.footprints[i];
        let f = placed.Footprint;
        let pitch = f.RowPitch as usize;
        let len = pitch * self.rows[i] as usize * f.Depth as usize;
        let at = placed.Offset as usize;
        if at.checked_add(len).is_none_or(|end| end > tiled.len()) {
            return false;
        }
        // SAFETY: the subresource's part of the mapped staging buffer.
        let linear = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), len) };
        self.layout
            .detile(
                tiled,
                mip,
                slice,
                linear,
                pitch,
                pitch * self.rows[i] as usize,
            )
            .is_ok()
    }

    /// The title memory the texture is read from: address and bytes.
    pub(crate) fn memory(&self) -> (usize, usize) {
        (self.memory as usize, self.layout.size as usize)
    }

    /// Whether this staging buffer can be read by recorded texture compute.
    pub(crate) fn uses_gpu_detile(&self) -> bool {
        self.gpu.is_some() && crate::detile::compute_test()
    }

    /// Detiles the texture memory into the staging buffer if it changed
    /// since the last time (and is mapped at all).
    pub(crate) fn refresh(&self, batch: &mut Batch, list: &HostList) {
        use std::sync::atomic::Ordering::Relaxed;
        #[cfg(feature = "diagnostics")]
        if crate::detile::trace(22) {
            tracing::warn!(
                gpu = self.uses_gpu_detile(),
                "GPU detile stage 22: staging refresh entered"
            );
        }
        let started = std::time::Instant::now();
        self.ready.store(false, Relaxed);
        let read = if crate::detile::compute_test()
            && let Some(gpu) = &self.gpu
        {
            self.refresh_gpu(batch, list, gpu)
        } else {
            Some(self.refresh_now())
        };
        let read = if let Some(read) = read {
            self.ready.store(true, Relaxed);
            read
        } else {
            self.uploaded.store(false, Relaxed);
            self.dirty.store(true, Relaxed);
            0
        };
        let preparing = &crate::host::PREPARING;
        preparing[2].fetch_add(started.elapsed().as_micros() as u64, Relaxed);
        preparing[3].fetch_add(read as u64, Relaxed);
    }

    /// Refreshes the exact source shadow, hashes its mapped bytes, and records
    /// tiled-to-linear compute for the list that will copy the staging buffer.
    /// Unsupported or partially mapped contents keep the CPU path.
    fn refresh_gpu(&self, batch: &mut Batch, list: &HostList, gpu: &GpuTexture) -> Option<usize> {
        #[cfg(feature = "diagnostics")]
        if crate::detile::trace(23) {
            tracing::warn!("GPU detile stage 23: GPU refresh function entered");
        }
        let size = self.layout.size as usize;
        let address = self.memory as u64;
        let destination = self.buffer.as_raw() as usize;
        // Every list of a submission is prepared before any of them runs.
        // The batch therefore owns the pending-compute set across lists; the
        // list check also covers work already deferred by this list.
        let blocked =
            list.has_recorded_detile_for(&self.buffer) || batch.has_pending_detile(destination);
        #[cfg(feature = "diagnostics")]
        {
            if crate::detile::trace(0) {
                tracing::warn!(
                    address = format_args!("{address:#x}"),
                    size,
                    destination = format_args!("{destination:#x}"),
                    "GPU detile stage 0: compute refresh entered"
                );
            }
            if blocked && crate::detile::trace(1) {
                tracing::warn!(
                    destination = format_args!("{destination:#x}"),
                    "GPU detile stage 1: destination already has pending compute"
                );
            }
        }
        let fallback = || {
            #[cfg(feature = "diagnostics")]
            if crate::detile::trace(14) {
                tracing::warn!(
                    address = format_args!("{address:#x}"),
                    blocked,
                    "GPU detile stage 14: CPU texture fallback"
                );
            }
            if blocked {
                self.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
                None
            } else {
                Some(self.refresh_now())
            }
        };
        if blocked {
            // A dispatch already owns this destination. Do not refresh its
            // source again or let the CPU fallback overwrite the destination
            // before that dispatch runs; retry on the next submission.
            return fallback();
        }
        if !crate::detile::compute_test() {
            return fallback();
        }
        enum Prepared {
            Fallback,
            Hash(blake3::Hash),
            #[cfg(feature = "diagnostics")]
            Verify(blake3::Hash, Vec<u8>),
        }
        let prepared = 'prepare: {
            // The commitment check, exact-shadow refresh and hash all read
            // title memory. Keep remapping out until they are done, then drop
            // this guard before a CPU fallback takes the same lock.
            let mapped = if no_wait() {
                crate::watch::title_memory_reading_now()
            } else {
                Some(crate::watch::title_memory_reading())
            };
            let reason = if mapped.is_none() {
                Some(2)
            } else if gpu.source.writes_pending() {
                Some(3)
            } else if !committed(self.memory, size) {
                Some(4)
            } else {
                None
            };
            #[cfg(feature = "diagnostics")]
            if let Some(reason) = reason
                && crate::detile::trace(reason)
            {
                tracing::warn!(
                    reason,
                    "GPU detile stage 2-4: source preparation unavailable"
                );
            }
            if reason.is_some() {
                Prepared::Fallback
            } else {
                batch.flush_one(&gpu.source);
                // Writes through another mapping can evade both page guards
                // and GetWriteWatch. Match the CPU path's staggered periodic
                // whole-source reread so such textures cannot stay stale.
                if crate::detile::source_refresh_test()
                    && crate::frame::current()
                        .wrapping_add(address >> 16)
                        .is_multiple_of(8)
                {
                    gpu.source.refresh_all();
                }
                let Some(bytes) = gpu.source.bytes(address, self.layout.size) else {
                    #[cfg(feature = "diagnostics")]
                    if crate::detile::trace(5) {
                        tracing::warn!("GPU detile stage 5: source bytes unavailable");
                    }
                    break 'prepare Prepared::Fallback;
                };
                let hash = blake3::hash(bytes);
                {
                    let last = self.last.lock().unwrap_or_else(|e| e.into_inner());
                    if last.hash == Some(hash) {
                        #[cfg(feature = "diagnostics")]
                        if crate::detile::trace(6) {
                            tracing::warn!("GPU detile stage 6: source hash unchanged");
                        }
                        return Some(size);
                    }
                }
                #[cfg(feature = "diagnostics")]
                if crate::detile::verify_test()
                    && gpu.parts.iter().any(|(plan, _)| plan.written.len() > 1)
                    && claim_detile_verification()
                    && let Some(expected) = self.expected_detile(bytes)
                {
                    break 'prepare Prepared::Verify(hash, expected);
                }
                Prepared::Hash(hash)
            }
        };
        // Without the `diagnostics` feature the second half of the pair is the
        // unit value and nothing below reads it; with it, `schedule_detile_verification`
        // does (see the `Some(expected)` match further down).
        #[cfg_attr(not(feature = "diagnostics"), allow(unused_variables))]
        let (hash, verification) = match prepared {
            Prepared::Fallback => return fallback(),
            Prepared::Hash(hash) => {
                #[cfg(feature = "diagnostics")]
                {
                    (hash, None)
                }
                #[cfg(not(feature = "diagnostics"))]
                {
                    (hash, ())
                }
            }
            #[cfg(feature = "diagnostics")]
            Prepared::Verify(hash, expected) => (hash, Some(expected)),
        };
        let Some(pass) = host().and_then(|host| host.detile_pass()) else {
            #[cfg(feature = "diagnostics")]
            if crate::detile::trace(7) {
                tracing::warn!("GPU detile stage 7: compute pass unavailable");
            }
            return fallback();
        };
        let previous = gpu.state.swap(1, std::sync::atomic::Ordering::Relaxed);
        let state = if previous == 0 {
            D3D12_RESOURCE_STATE_COMMON
        } else {
            D3D12_RESOURCE_STATE_COPY_SOURCE
        };
        let work = crate::detile::Work::new(
            pass,
            gpu.source.buffer.clone(),
            self.buffer.clone(),
            gpu.parts.clone(),
            0,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            state,
        );
        let Ok(work) = work else {
            #[cfg(feature = "diagnostics")]
            if crate::detile::trace(8) {
                tracing::warn!(
                    parts = gpu.parts.len(),
                    destination = format_args!("{destination:#x}"),
                    "GPU detile stage 8: compute work rejected"
                );
            }
            gpu.state
                .store(previous, std::sync::atomic::Ordering::Relaxed);
            return fallback();
        };
        #[cfg(feature = "diagnostics")]
        if crate::detile::trace(9) {
            tracing::warn!(
                parts = gpu.parts.len(),
                runs = gpu.parts.iter().map(|(plan, _)| plan.runs).sum::<u32>(),
                "GPU detile stage 9: compute work prepared"
            );
        }
        #[cfg(feature = "diagnostics")]
        if !crate::detile::dispatch_test() {
            if crate::detile::trace(10) {
                tracing::warn!("GPU detile stage 10: dispatch disabled; using CPU fallback");
            }
            gpu.state
                .store(previous, std::sync::atomic::Ordering::Relaxed);
            return fallback();
        }
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if !commit_detile(&mut last, hash, || {
            self.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
            true
        }) {
            gpu.state
                .store(previous, std::sync::atomic::Ordering::Relaxed);
            return Some(0);
        }
        drop(last);
        // The deferred dispatch reads this mapped source. Later lists in the
        // same submission must not refresh it after the hash was committed.
        batch.freeze(&gpu.source);
        #[cfg(feature = "diagnostics")]
        if let Some(expected) = verification {
            self.schedule_detile_verification(address, hash, expected, gpu);
        }
        list.defer_detile(work);
        batch.detile_recorded(destination);
        #[cfg(feature = "diagnostics")]
        {
            if crate::detile::trace(11) {
                tracing::warn!(
                    address = format_args!("{address:#x}"),
                    size,
                    "GPU detile stage 11: compute work deferred"
                );
            }
            crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
            crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
        }
        Some(size)
    }

    #[cfg(feature = "diagnostics")]
    fn expected_detile(&self, tiled: &[u8]) -> Option<Vec<u8>> {
        // The console layout can be larger than D3D12's copyable allocation
        // (thick slices omit tail padding). Read only the mapped allocation.
        let size = usize::try_from(self.bytes).ok()?;
        // SAFETY: the mapped staging buffer is `self.bytes` bytes long.
        let mut expected = unsafe { std::slice::from_raw_parts(self.data, size) }.to_vec();
        let held = if self.on_demand {
            let judged = self.judgement();
            self.held_levels(judged)
        } else {
            u32::MAX
        };
        for (i, (footprint, &rows)) in self.footprints.iter().zip(&self.rows).enumerate() {
            let (mip, slice) = (i as u32 % self.mips, i as u32 / self.mips);
            let f = footprint.Footprint;
            let pitch = f.RowPitch as usize;
            let len = pitch * rows as usize * f.Depth as usize;
            let start = footprint.Offset as usize;
            let linear = expected.get_mut(start..start.checked_add(len)?)?;
            if mip < 32 && held & (1 << mip) == 0 {
                linear.fill(0);
            } else {
                self.layout
                    .detile(tiled, mip, slice, linear, pitch, pitch * rows as usize)
                    .ok()?;
            }
        }
        Some(expected)
    }

    #[cfg(feature = "diagnostics")]
    fn schedule_detile_verification(
        &self,
        address: u64,
        source_hash: blake3::Hash,
        expected: Vec<u8>,
        gpu: &GpuTexture,
    ) {
        let mut pending = PENDING_DETILE_VERIFICATION
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if pending.is_some() {
            return;
        }
        // Mark only the ranges the plan writes. Row padding and gaps belong
        // to neither the CPU nor the GPU detile and must keep their old bytes.
        // The sentinel still exposes a missing dispatch for all-zero texels.
        for (plan, base) in &gpu.parts {
            for &(offset, len) in &plan.written {
                let Some(start) = (*base).checked_add(offset) else {
                    return;
                };
                let Some(end) = start.checked_add(len) else {
                    return;
                };
                if expected.get(start as usize..end as usize).is_none() {
                    return;
                }
                // SAFETY: the checked range is inside this mapped buffer.
                unsafe { std::ptr::write_bytes(self.data.add(start as usize), 0xcd, len as usize) };
            }
        }
        *pending = Some(PendingDetileVerification {
            destination: self.data as usize,
            address,
            source_hash,
            expected,
        });
    }

    /// Returns the bytes of title memory read.
    fn refresh_now(&self) -> usize {
        let whole = std::time::Instant::now();
        let read = self.refresh_timed();
        let us = whole.elapsed().as_micros() as u64;
        REFRESH_WAITS[3].fetch_add(us, std::sync::atomic::Ordering::Relaxed);
        crate::framelog::add(crate::framelog::T::RefreshUs, us);
        read
    }

    fn refresh_timed(&self) -> usize {
        use std::sync::atomic::Ordering::Relaxed;
        let size = self.layout.size as usize;
        let start = self.memory as usize;
        let mut last = waited(0, || self.last.lock().unwrap_or_else(|e| e.into_inner()));
        let last = &mut *last;
        if let Some((now, written)) = waited(1, || crate::watch::writes(start, start + size, false))
        {
            let asked_before = last.asked;
            if asked_before != 0 && written.iter().all(|&(_, w)| w <= asked_before) {
                return 0;
            }
            last.asked = now;
            // Pages nommées (`GTA6_TEX_PAGEHASH=1`): the pages written since
            // the texture's last refresh, read one by one through the
            // kernel and hashed against the map the last whole read
            // recorded. All as they were: the texture is as it was — the
            // whole read, hash, detile and upload are passed over. One page
            // different (or the map not full): the whole path runs, and
            // records the named pages from its read.
            let named: Vec<usize> = if Self::pagehash() {
                written
                    .iter()
                    .filter(|&(_, w)| *w > asked_before)
                    .map(|&(p, _)| p)
                    .collect()
            } else {
                Vec::new()
            };
            if !named.is_empty()
                && last.pages.len() == self.page_count()
                && self.named_pages_unchanged(&named, last)
            {
                REFRESH_HASHED[3].fetch_add((named.len() * crate::watch::PAGE) as u64, Relaxed);
                return 0;
            }
            // Plages sales (`GTA6_TEXTURE_PARTIAL=1`): the watch names the
            // pages the title wrote, and only the subresources under them
            // are hashed, detiled and (by the upload) copied. The per-
            // subresource hashes fill at the whole path's detiles; until
            // they are all there, or the layout does not name disjoint
            // spans, the whole path runs, as before.
            if Self::partial()
                && !self.footprints.is_empty()
                && last.hashes.len() == self.footprints.len()
                && last.hashes.iter().all(|h| h.is_some())
                && let Some(extents) = self.subresource_extents()
            {
                let pages: Vec<usize> = written.iter().map(|&(p, _)| p).collect();
                let ranges = crate::footprint::page_ranges(&pages, crate::watch::PAGE as u64);
                let dirty = crate::footprint::dirty_subresources(&ranges, &extents);
                if dirty.is_empty() {
                    return 0;
                }
                // The whole read stays: the detile reads every mip's place
                // in the texture's memory, and only the volume after it is
                // cut by this path (hash, detile, upload per subresource).
                let due = with_read(size, |read| {
                    stepped(0, || {
                        crate::host::copy_mapped(read.as_mut_ptr(), self.memory, size, false)
                    });
                    #[cfg(feature = "diagnostics")]
                    crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
                    // The named pages' map, as the whole path keeps it: the
                    // partial path read the whole memory too.
                    if !named.is_empty() {
                        self.record_pages(read, &named, last);
                    }
                    let mut due = 0usize;
                    for &i in &dirty {
                        let (from, to) = extents[i as usize];
                        let (a, b) = (from as usize, to as usize);
                        let (mip, _) = (i % self.mips, i / self.mips);
                        if self.on_demand
                            && mip < 32
                            && self.detiled.load(Relaxed) & (1 << mip) == 0
                        {
                            // Not the title's: the staging buffer holds
                            // zeros for it and the upload copies into no
                            // memory. Nothing to refresh.
                            continue;
                        }
                        let hash = stepped(1, || blake3::hash(&read[a..b]));
                        if last.hashes[i as usize] == Some(hash) {
                            continue;
                        }
                        if stepped(2, || self.detile_from(read, i as usize)) {
                            last.hashes[i as usize] = Some(hash);
                            self.mark_dirty_sub(i as usize);
                            #[cfg(feature = "diagnostics")]
                            crate::copystat::add(crate::copystat::C::TexChanged, (b - a) as u64);
                            due += b - a;
                        } else {
                            // The staging buffer's part for this
                            // subresource is unknown: the whole path
                            // re-detiles everything next time.
                            last.hashes.clear();
                            self.dirty.store(true, Relaxed);
                            return due;
                        }
                    }
                    due
                });
                return due;
            }
            // Read through the copy, which stands unmapped pages: memory of
            // big pools is too slow to ask page by page.
            let changed = with_read(size, |read| {
                stepped(0, || {
                    crate::host::copy_mapped(read.as_mut_ptr(), self.memory, size, false)
                });
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
                REFRESH_HASHED[0].fetch_add(size as u64, Relaxed);
                // The named pages' hashes, from the bytes just read: the
                // map's other entries stay as the last whole read left them
                // (pages not named since have not been written); a map not
                // yet full fills whole (the first read under the switch).
                // Recorded before the hash is judged, so that a page read
                // torn (its hash differed, the whole read's did not) is
                // recorded as the whole read holds it, and the map does not
                // differ from the memory at the next refresh.
                if !named.is_empty() {
                    self.record_pages(read, &named, last);
                }
                let Some(hash) = hash_changed(last, read) else {
                    return false;
                };
                if !commit_detile(last, hash, || self.detile(read)) {
                    // The staging may mix old and new bytes: the map said
                    // the memory is as recorded, but the staging is not —
                    // the whole path must run again until the detile holds.
                    REFRESH_HASHED[5].fetch_add(1, Relaxed);
                    last.pages.clear();
                    return false;
                }
                if Self::partial()
                    && let Some(extents) = self.subresource_extents()
                {
                    // The per-subresource hashes the partial path goes by,
                    // taken from the same bytes this detile came from.
                    last.hashes = extents
                        .iter()
                        .map(|&(a, b)| Some(blake3::hash(&read[a as usize..b as usize])))
                        .collect();
                }
                #[cfg(feature = "diagnostics")]
                {
                    crate::copystat::add(crate::copystat::C::TexWatched, size as u64);
                    crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
                }
                true
            });
            let _ = changed;
            return size;
        }
        // View memory has no write-watch, and a texture there was hashed
        // whole at every check: 229 MB and 51 ms a frame in a gameplay view
        // where two textures change (run 58). It is guarded now, as buffers
        // in view memory are: a write of the title's to it faults once and
        // is noted, a mapping is announced by the runtime. While neither
        // happened the texture is as it was. What the guard cannot see (a
        // write to the same pages through another view) is still found by
        // the hash, which is taken every eighth frame only, by the
        // texture's address, so the textures take turns.
        // `GTA6_TEXTURE_GUARD=0` hashes at every check, as before.
        static GUARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let mut named: Vec<usize> = Vec::new();
        let mut turn = false;
        let mut watched = false;
        if *GUARD.get_or_init(|| std::env::var_os("GTA6_TEXTURE_GUARD").is_none_or(|v| v != "0"))
            && let Some((now, written)) =
                waited(1, || crate::watch::writes(start, start + size, true))
        {
            watched = true;
            let asked_before = last.asked;
            let unwritten = asked_before != 0 && written.iter().all(|&(_, w)| w <= asked_before);
            last.asked = now;
            turn = crate::frame::current()
                .wrapping_add((start >> 16) as u64)
                .is_multiple_of(hash_every());
            if unwritten && !turn {
                return 0;
            }
            // Pages nommées (`GTA6_TEX_PAGEHASH=1`): the pages the guard saw
            // written since the texture's last refresh. Checked in place
            // once title memory reading is held, against the map the last
            // whole read recorded; all as they were: the texture is as it
            // was. Off the turn only: the turn's whole hash is what finds
            // writes the guard cannot see.
            if Self::pagehash() {
                named.extend(
                    written
                        .iter()
                        .filter(|&(_, w)| *w > asked_before)
                        .map(|&(p, _)| p),
                );
            }
        }
        // From here on the texture's memory may be read in place. Held until
        // that read is done: the runtime changes what title memory shows
        // only with this taken alone, so what `committed` finds mapped
        // stays mapped (see `crate::watch::title_memory_reading`; without
        // it a page went between the asking and the read in runs 71 and
        // 74).
        let _mapped = if no_wait() {
            // Not waited for: while the runtime remaps title memory the
            // texture is read through the kernel instead, whole or not at
            // all (`no_wait`).
            let Some(mapped) = crate::watch::title_memory_reading_now() else {
                return self.refresh_unlocked(last, size);
            };
            mapped
        } else {
            waited(2, crate::watch::title_memory_reading)
        };
        let all_there = committed(self.memory, size);
        // Pages nommées (`GTA6_TEX_PAGEHASH=1`), the guard's: the texture
        // was written as the guard saw; if the pages it named still hold
        // the recorded bytes, the texture is as it was — the whole read,
        // hash, detile and upload are passed over. Fully mapped only: a
        // partly mapped texture's unnamed pages may have arrived.
        if !turn
            && !named.is_empty()
            && last.pages.len() == self.page_count()
            && all_there
            && self.named_pages_unchanged_inplace(&named, last)
        {
            REFRESH_HASHED[3].fetch_add((named.len() * crate::watch::PAGE) as u64, Relaxed);
            return 0;
        }
        // No detector at all (`watched` false: the memory is neither write
        // watched nor a view the guards hold — the title's own heaps): the
        // texture would be hashed whole at every refresh, 140 MB a frame
        // for bytes that do not change. `GTA6_TEX_TURN=1` hashes it at its
        // turn only, one frame in hash_every() by its address, as the views
        // are: a change is seen with at most that delay, and the standing
        // hash falls by as much.
        if !watched
            && turn_unwatched()
            && !crate::frame::current()
                .wrapping_add((start >> 16) as u64)
                .is_multiple_of(hash_every())
        {
            return 0;
        }
        if !all_there {
            // Partly mapped: a streamed texture with only some mips' pages
            // there, the usual state while it streams in. Read through the
            // copy, which stands unmapped pages (zeros), and upload what
            // is there; nothing at all mapped changes nothing.
            // shortcut: read again at most every 30 frames (reading around
            // unmapped pages is slow, and nothing tells us when pages
            // arrive): a mip that streams in shows up to 30 frames late.
            let frame = crate::frame::current();
            if last.partial.is_some_and(|at| frame < at + 30) {
                return 0;
            }
            last.partial = Some(frame);
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
            REFRESH_HASHED[2].fetch_add(size as u64, Relaxed);
            let changed = with_read(size, |read| {
                stepped(0, || {
                    crate::host::copy_mapped(read.as_mut_ptr(), self.memory, size, false)
                });
                commit_partial_detile(
                    last,
                    read,
                    || mapped_bytes(self.memory, size),
                    || self.detile(read),
                )
            });
            #[cfg(feature = "diagnostics")]
            if changed {
                crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
            }
            let _ = changed;
            return size;
        }
        if through_copy() {
            return with_title(self.memory, size, |tiled| {
                let hash = stepped(1, || blake3::hash(tiled));
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
                if last.hash == Some(hash) {
                    return size;
                }
                #[cfg(feature = "diagnostics")]
                if commit_detile(last, hash, || self.detile(tiled)) {
                    crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
                }
                #[cfg(not(feature = "diagnostics"))]
                let _ = commit_detile(last, hash, || self.detile(tiled));
                size
            });
        }
        // SAFETY: committed memory of the texture's layout size, and it
        // stays committed while `_mapped` is held.
        let tiled = unsafe { std::slice::from_raw_parts(self.memory, size) };
        // The named pages' hashes, from the bytes as read (the map's other
        // entries stay as the last whole read left them; a map not yet full
        // fills whole). Recorded before the hash is judged, so that the map
        // does not differ from the memory at the next refresh.
        if !named.is_empty() {
            self.record_pages(tiled, &named, last);
        }
        let hash = stepped(1, || blake3::hash(tiled));
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
        REFRESH_HASHED[1].fetch_add(size as u64, Relaxed);
        REFRESH_HASHED[6].fetch_add(1, Relaxed);
        if last.hash == Some(hash) {
            return size;
        }
        #[cfg(feature = "diagnostics")]
        if commit_detile(last, hash, || self.detile(tiled)) {
            crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
        } else {
            // The staging may mix old and new bytes: the map said the
            // memory is as recorded, but the staging is not — the whole
            // path must run again until the detile holds.
            REFRESH_HASHED[5].fetch_add(1, Relaxed);
            last.pages.clear();
        }
        #[cfg(not(feature = "diagnostics"))]
        if !commit_detile(last, hash, || self.detile(tiled)) {
            last.pages.clear();
        }
        size
    }

    /// A refresh while the runtime is remapping title memory ([`no_wait`]):
    /// the texture is read through the kernel, which fails if a page of it
    /// is not there at this moment. Then nothing is taken and the texture
    /// is looked at again at its next refresh (what was learnt about writes
    /// to it is forgotten, so that it is not passed over as unwritten).
    /// Returns the bytes read.
    fn refresh_unlocked(&self, last: &mut Last, size: usize) -> usize {
        use std::sync::atomic::Ordering::Relaxed;
        let read = with_read(size, |read| {
            if !stepped(0, || crate::host::read_into(self.memory, read)) {
                return false;
            }
            let hash = stepped(1, || blake3::hash(read));
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
            if last.hash != Some(hash) {
                #[cfg(feature = "diagnostics")]
                if commit_detile(last, hash, || self.detile(read)) {
                    crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
                }
                #[cfg(not(feature = "diagnostics"))]
                let _ = commit_detile(last, hash, || self.detile(read));
            }
            true
        });
        if read {
            UNLOCKED[0].fetch_add(1, Relaxed);
            size
        } else {
            UNLOCKED[1].fetch_add(1, Relaxed);
            last.asked = 0;
            0
        }
    }

    /// Detiles `tiled` (the texture's memory) into the staging buffer.
    /// `false` means a subresource failed and the buffer is only partial.
    fn detile(&self, tiled: &[u8]) -> bool {
        self.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
        // Levels on demand: which levels are the title's is judged here,
        // once, for what the staging buffer holds from now on. The step
        // that gives levels their memory goes by this answer.
        let held = if self.on_demand {
            use std::sync::atomic::Ordering::Relaxed;
            let judged = self.judgement();
            self.judged[0].store(judged[0], Relaxed);
            self.judged[1].store(judged[1], Relaxed);
            let held = self.held_levels(judged);
            self.detiled.store(held, Relaxed);
            held
        } else {
            u32::MAX
        };
        #[cfg(feature = "diagnostics")]
        if tiled.iter().all(|&b| b == 0) {
            tracing::debug!(
                memory = ?self.memory,
                desc = ?self.layout.desc,
                "a sampled texture's memory is all zero (not streamed yet, or a failed BCPack read)"
            );
        }
        for (i, (footprint, &rows)) in self.footprints.iter().zip(&self.rows).enumerate() {
            let (mip, slice) = (i as u32 % self.mips, i as u32 / self.mips);
            let f = footprint.Footprint;
            let pitch = f.RowPitch as usize;
            let len = pitch * rows as usize * f.Depth as usize;
            // SAFETY: the subresource's part of the mapped staging buffer.
            let linear = unsafe {
                std::slice::from_raw_parts_mut(self.data.add(footprint.Offset as usize), len)
            };
            if mip < 32 && held & (1 << mip) == 0 {
                // Not the title's: zeros, not what lies in that memory.
                linear.fill(0);
                continue;
            }
            if let Err(e) =
                self.layout
                    .detile(tiled, mip, slice, linear, pitch, pitch * rows as usize)
            {
                tracing::warn!(?e, mip, slice, "texture not detiled");
                return false;
            }
        }
        true
    }
}

/// Lets go of a title texture's staging buffer (lists that recorded an
/// upload from it hold it until they have run); the next upload makes one
/// anew.
pub(crate) fn unstage(resource: This) {
    let mut map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = map.as_mut() {
        map.remove(&(resource as usize));
    }
}

/// Where a staged title texture's memory is: address and bytes.
pub(crate) fn staged_memory(resource: This) -> Option<(u64, u64)> {
    let map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    let (at, len) = map.as_ref()?.get(&(resource as usize))?.memory();
    Some((at as u64, len as u64))
}

/// A fingerprint of the title memory `[at, at + len)`, never 0: of all of
/// it up to 48 KiB, else of 16 KiB at its start, its middle and its end
/// (a texture streams in whole mips; the small ones lie first). Read
/// through the kernel, so pages not there count as zeros.
pub(crate) fn fingerprint(at: u64, len: u64) -> u64 {
    const WINDOW: usize = 16 << 10;
    thread_local! {
        static READ: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let len = len as usize;
    let mut hasher = blake3::Hasher::new();
    READ.with(|read| {
        let mut read = read.borrow_mut();
        read.resize(3 * WINDOW, 0);
        let mut take = |from: usize, bytes: usize| {
            read[..bytes].fill(0);
            crate::host::copy_mapped(
                read.as_mut_ptr(),
                (at as usize + from) as *const u8,
                bytes,
                false,
            );
            hasher.update(&read[..bytes]);
        };
        if len <= 3 * WINDOW {
            take(0, len);
        } else {
            take(0, WINDOW);
            take((len / 2) & !0xfff, WINDOW);
            take(len - WINDOW, WINDOW);
        }
    });
    let hash = hasher.finalize();
    let mut first = [0u8; 8];
    first.copy_from_slice(&hash.as_bytes()[..8]);
    u64::from_le_bytes(first) | 1
}

/// Whether a title texture has a staging buffer: a list recorded its
/// upload, and the lists that sample it check it at submission.
/// For the frame listing: whether a list has uploaded `resource`'s staging
/// buffer, and whether it was detiled since. None: it has none.
#[cfg(feature = "diagnostics")]
pub(crate) fn staged_state(resource: This) -> Option<(bool, bool)> {
    use std::sync::atomic::Ordering::Relaxed;
    let map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    let staging = map.as_ref()?.get(&(resource as usize))?;
    Some((staging.uploaded.load(Relaxed), staging.dirty.load(Relaxed)))
}

pub(crate) fn is_staged(resource: This) -> bool {
    let map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    map.as_ref()
        .is_some_and(|map| map.contains_key(&(resource as usize)))
}

/// The bytes of a title texture's memory, and whether all of it is mapped,
/// if the texture has been staged for upload.
pub(crate) fn staged(resource: This) -> Option<(u64, bool)> {
    let s = {
        let map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
        map.as_ref()?.get(&(resource as usize))?.clone()
    };
    let size = s.layout.size as usize;
    Some((size as u64, committed(s.memory, size)))
}

/// Whether `[at, at + len)` is committed memory (streamed textures may be
/// unmapped until their pages arrive).
pub(crate) fn committed(at: *const u8, len: usize) -> bool {
    if by_query() {
        return committed_by_query(at, len);
    }
    if len == 0 {
        return true;
    }
    let (there, of) = readable(at as usize, len, true);
    there == of
}

/// Whether the two questions above and below are put to `VirtualQuery`, as
/// they were (`GTA6_COMMITTED_QUERY=1`). `VirtualQuery` answers with the
/// length of the run of pages in the same state, which it finds by walking
/// the page tables to the run's end: 8.8 ms for one question in the title's
/// 1.1 GB block (round 6). The pass over the heap's views asks three or
/// more of them for every texture slot that is due, 3,000 slots a frame
/// when the card has no room (run 75): that pass then ran 208-264 ms, and
/// while it ran the submitting thread's write-watch askings waited behind
/// the walks (run 76: 8-22 askings a frame of 6-21 ms each, 46-172 ms).
fn by_query() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_COMMITTED_QUERY").is_some_and(|v| v == "1"))
}

/// Of the kernel's pages that hold `[at, at + len)` (`len > 0`): how many
/// can be read, and how many there are; with `all`, it stops at the first
/// that cannot. One question to the kernel for up to 256 pages at once
/// (`QueryWorkingSetEx`: the state of each page asked about, no walk); a
/// page not in the working set may still be there (never touched, or
/// trimmed), and a one-byte read through the kernel says.
/// A page that is committed and may not be read counts as not there, which
/// is what the callers ask for: they read or write the memory next.
fn readable(at: usize, len: usize, all: bool) -> (usize, usize) {
    use windows_sys::Win32::System::ProcessStatus::{
        K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const KERNEL_PAGE: usize = 4096;
    let (first, last) = (at / KERNEL_PAGE, at.saturating_add(len - 1) / KERNEL_PAGE);
    let of = last - first + 1;
    let mut there = 0;
    // SAFETY: plain data.
    let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; 256] = unsafe { std::mem::zeroed() };
    let mut page = first;
    while page <= last {
        let n = (last - page + 1).min(info.len());
        for (i, entry) in info[..n].iter_mut().enumerate() {
            entry.VirtualAddress = ((page + i) * KERNEL_PAGE) as *mut _;
        }
        // SAFETY: `n` entries of the size given; our own process.
        let asked = unsafe {
            K32QueryWorkingSetEx(
                GetCurrentProcess(),
                info.as_mut_ptr().cast(),
                (n * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32,
            )
        } != 0;
        for (i, entry) in info[..n].iter().enumerate() {
            // Bit 0 of the answer: the page is in the working set.
            // SAFETY: plain data the query filled in.
            let valid = asked && unsafe { entry.VirtualAttributes.Flags } & 1 != 0;
            let mut byte = [0u8];
            if valid || crate::host::read_into(((page + i) * KERNEL_PAGE) as *const u8, &mut byte) {
                there += 1;
            } else if all {
                return (there, of);
            }
        }
        page += n;
    }
    (there, of)
}

fn committed_by_query(at: *const u8, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut p = at as usize;
    let end = p + len;
    while p < end {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(p as *const _, &mut info, size_of_val(&info)) };
        if n == 0 || info.State != MEM_COMMIT {
            return false;
        }
        p = info.BaseAddress as usize + info.RegionSize;
    }
    true
}

/// How many bytes of `[at, at + len)` are committed memory: all of a
/// texture that is there, some of one streaming in (its smaller mips lie
/// at the start of its memory, and their pages are mapped first), none of
/// one not there. With neither the first nor the last page committed the
/// answer is none without a look at the pages between (two queries for the
/// slots whose texture is away, which are asked again and again).
pub(crate) fn mapped_bytes(at: *const u8, len: usize) -> u64 {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    if len == 0 {
        return 0;
    }
    let start = at as usize;
    let end = start.saturating_add(len);
    if !committed(at, 1) && !committed((end - 1) as *const u8, 1) {
        return 0;
    }
    if !by_query() {
        static BY_PAGE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *BY_PAGE
            .get_or_init(|| std::env::var_os("GTA6_MAPPED_BY_PAGE").is_some_and(|v| v == "1"))
        {
            // By page, without the walk: whole pages, cut to the range.
            let (there, _) = readable(start, len, false);
            return (there as u64 * 4096).min(len as u64);
        }
        // By 64 KiB block, one page asked of each: the title's memory is
        // mapped in blocks of that size (the console's page), and the
        // answer is a measure of how much of a texture has arrived, not a
        // promise that every byte can be read (the upload reads through the
        // kernel). By page, a texture half there cost a failed kernel read
        // for each of its missing pages, every frame it stayed due: 1,663
        // textures "uploaded in part" kept the pass over the heap's views at
        // 90-160 ms a frame (run 81). `GTA6_MAPPED_BY_PAGE=1`: by page.
        const BLOCK: usize = 64 << 10;
        let mut there = 0u64;
        let mut block = start & !(BLOCK - 1);
        while block < end {
            let (lo, hi) = (block.max(start), block.saturating_add(BLOCK).min(end));
            if readable(lo, 1, true).0 == 1 {
                there += (hi - lo) as u64;
            }
            block = block.saturating_add(BLOCK);
        }
        return there;
    }
    let (mut p, mut there) = (start, 0u64);
    while p < end {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(p as *const _, &mut info, size_of_val(&info)) };
        let next = (info.BaseAddress as usize)
            .saturating_add(info.RegionSize)
            .min(end);
        if n == 0 || next <= p {
            break;
        }
        if info.State == MEM_COMMIT {
            there += (next - p) as u64;
        }
        p = next;
    }
    there
}

/// Diagnostics-only isolation gate for the compute destination heap.
#[cfg(feature = "diagnostics")]
fn detile_shared_buffer() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("GTA6_GPU_DETILE_SHARED_BUFFER_TEST").is_none_or(|v| v != "0")
    })
}

#[cfg(not(feature = "diagnostics"))]
const fn detile_shared_buffer() -> bool {
    true
}

/// The staging state of a title texture, made on first use.
fn staging(resource: This, texture: &ID3D12Resource) -> Option<Arc<Staging>> {
    // Asked before the table is locked: the sweep lets go of a staging
    // buffer with its texture's host side locked, in that order.
    let on_demand = crate::resource::host_tiled(resource).is_some();
    let mut map = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    let map = map.get_or_insert_with(HashMap::new);
    if let Some(s) = map.get(&(resource as usize)) {
        return Some(s.clone());
    }
    let (memory, desc) = crate::resource::texture_memory(resource)?;
    let Some(layout) = crate::resource::texture_layout(&desc).map(|t| t.planes[0].layout.clone())
    else {
        once!(
            ?desc,
            "texture contents without a console layout not uploaded"
        );
        return None;
    };
    if layout.desc.swizzle.xor() {
        once!(?desc, "texture contents in an XOR mode not uploaded");
        return None;
    }
    let host = host()?;
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    let count = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D {
        u32::from(d.MipLevels)
    } else {
        u32::from(d.MipLevels) * u32::from(d.DepthOrArraySize)
    };
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize];
    let mut rows = vec![0u32; count as usize];
    let mut total = 0;
    // SAFETY: outputs for `count` subresources.
    unsafe {
        host.device.GetCopyableFootprints(
            &d,
            0,
            count,
            0,
            Some(footprints.as_mut_ptr()),
            Some(rows.as_mut_ptr()),
            None,
            Some(&mut total),
        );
    }
    let gpu = if !on_demand && crate::detile::enabled() {
        (|| {
            #[cfg(feature = "diagnostics")]
            tracing::debug!(?desc, "texture GPU detile setup started");
            host.detile_pass()?;
            #[cfg(feature = "diagnostics")]
            tracing::debug!(?desc, "texture GPU detile pipeline ready");
            #[cfg(feature = "diagnostics")]
            if crate::detile::setup_stage() < 2 {
                return None;
            }
            let source = crate::shadow::owned(memory as u64, layout.size)?;
            #[cfg(feature = "diagnostics")]
            tracing::debug!(?desc, "texture GPU detile source ready");
            #[cfg(feature = "diagnostics")]
            if crate::detile::setup_stage() < 3 {
                // Retain only the private source. This distinguishes keeping
                // the shadow alive from merely creating and dropping it.
                return Some(GpuTexture {
                    source,
                    parts: Vec::new(),
                    state: std::sync::atomic::AtomicU8::new(0),
                });
            }
            let mut parts = Vec::with_capacity(footprints.len());
            for (i, footprint) in footprints.iter().enumerate() {
                #[cfg(feature = "diagnostics")]
                if !crate::detile::plans_test() {
                    break;
                }
                let pitch = footprint.Footprint.RowPitch as usize;
                let plan = layout
                    .plan_detile(
                        i as u32 % u32::from(d.MipLevels),
                        i as u32 / u32::from(d.MipLevels),
                        pitch,
                        pitch * rows[i] as usize,
                    )
                    .ok()?;
                let offset = u32::try_from(footprint.Offset).ok()?;
                parts.push((
                    crate::detile::plan_buffer(&host.device, &plan).ok()?,
                    offset,
                ));
            }
            #[cfg(feature = "diagnostics")]
            if crate::detile::setup_stage() < 4 {
                // The temporary plans have been created and dropped. Keep
                // only the source to isolate plan-buffer retention.
                return Some(GpuTexture {
                    source,
                    parts: Vec::new(),
                    state: std::sync::atomic::AtomicU8::new(0),
                });
            }
            #[cfg(feature = "diagnostics")]
            tracing::debug!(
                ?desc,
                total,
                parts = parts.len(),
                "texture GPU detile resources ready"
            );
            Some(GpuTexture {
                source,
                parts,
                state: std::sync::atomic::AtomicU8::new(0),
            })
        })()
    } else {
        None
    };
    let (buffer, data, pooled) = if gpu.is_some() && detile_shared_buffer() {
        let (buffer, data) = host.shared_buffer(total)?;
        // SAFETY: the newly mapped buffer is private and `total` bytes long.
        unsafe { std::ptr::write_bytes(data, 0, total as usize) };
        (buffer, data, 0)
    } else {
        staging_buffer(host, total)?
    };
    crate::host::name(&buffer, || {
        format!(
            "staging of {resource:?} {}x{}x{} f{}",
            d.Width, d.Height, d.DepthOrArraySize, d.Format.0
        )
    });
    tracing::debug!(?desc, total, "texture contents uploaded from title memory");
    STAGED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    STAGED[1].fetch_add(total, std::sync::atomic::Ordering::Relaxed);
    let s = Arc::new(Staging {
        buffer,
        #[cfg(feature = "diagnostics")]
        size: total,
        data,
        footprints,
        rows,
        layout,
        mips: u32::from(d.MipLevels),
        bytes: total,
        memory,
        last: Mutex::default(),
        dirty: std::sync::atomic::AtomicBool::new(true),
        uploaded: std::sync::atomic::AtomicBool::new(false),
        ready: std::sync::atomic::AtomicBool::new(false),
        used: std::sync::atomic::AtomicU64::new(crate::host::moment()),
        on_demand,
        detiled: std::sync::atomic::AtomicU32::new(0),
        judged: [const { std::sync::atomic::AtomicU64::new(0) }; 2],
        waiting: std::sync::atomic::AtomicU64::new(0),
        dirty_sub: Mutex::new(Vec::new()),
        pooled,
        gpu,
    });
    map.insert(resource as usize, s.clone());
    Some(s)
}

#[cfg(test)]
mod change_tests {
    use super::{Last, commit_detile, commit_partial_detile, hash_changed};

    #[test]
    fn repeated_write_watch_contents_do_not_detile_again() {
        let mut last = Last::default();
        let mut bytes = [0x5a; 128];
        let first = hash_changed(&last, &bytes).expect("new contents");
        assert_eq!(last.hash, None, "a failed detile must not commit the hash");
        assert!(commit_detile(&mut last, first, || true));
        assert_eq!(hash_changed(&last, &bytes), None);
        bytes[64] = 0xa5;
        let changed = hash_changed(&last, &bytes).expect("changed contents");
        assert_ne!(Some(changed), last.hash);
        assert!(commit_detile(&mut last, changed, || true));
        assert_eq!(hash_changed(&last, &bytes), None);
    }

    #[test]
    fn failed_detile_forgets_the_hash_and_retries_after_a_revert() {
        let old = blake3::hash(b"old contents");
        let new = blake3::hash(b"new contents");
        let mut last = Last {
            hash: Some(old),
            asked: 42,
            ..Last::default()
        };
        let mut calls = 0;
        assert!(!commit_detile(&mut last, new, || {
            calls += 1;
            false
        }));
        assert_eq!(calls, 1);
        assert_eq!(last.hash, None, "partial staging is not the old contents");
        assert_eq!(last.asked, 0);
        assert_eq!(hash_changed(&last, b"new contents"), Some(new));
        assert_eq!(
            hash_changed(&last, b"old contents"),
            Some(old),
            "a revert must repair the partially changed staging too"
        );
        assert!(commit_detile(&mut last, old, || {
            calls += 1;
            true
        }));
        assert_eq!(calls, 2);
        assert_eq!(last.hash, Some(old));
        assert_eq!(hash_changed(&last, b"old contents"), None);
    }

    #[test]
    fn unmapped_zero_pages_invalidate_staging_without_a_synthetic_commit() {
        let old = blake3::hash(b"old contents");
        let zeros = blake3::hash(&[0; 128]);
        let mut last = Last {
            hash: Some(old),
            asked: 42,
            ..Last::default()
        };
        let mut calls = 0;
        assert!(!commit_partial_detile(
            &mut last,
            &[0; 128],
            || 0,
            || {
                calls += 1;
                true
            }
        ));
        assert_eq!(calls, 0, "unmapped pages are not texture contents");
        assert_eq!(last.hash, None);
        assert_eq!(last.asked, 0);
        assert_eq!(hash_changed(&last, &[0; 128]), Some(zeros));
        assert!(commit_partial_detile(
            &mut last,
            &[0; 128],
            || 4096,
            || {
                calls += 1;
                true
            }
        ));
        assert_eq!(calls, 1, "real mapped zeros replace old staging");
        assert_eq!(last.hash, Some(zeros));
    }

    #[test]
    fn committed_zero_hash_is_forgotten_when_every_page_unmaps() {
        let zeros = [0; 128];
        let hash = blake3::hash(&zeros);
        let mut last = Last {
            hash: Some(hash),
            asked: 42,
            partial: Some(10),
            hashes: Vec::new(),
            pages: std::collections::HashMap::new(),
        };
        let mut calls = 0;
        assert!(!commit_partial_detile(
            &mut last,
            &zeros,
            || 0,
            || {
                calls += 1;
                true
            }
        ));
        assert_eq!(calls, 0, "equal synthetic zeros are still not title data");
        assert_eq!(last.hash, None);
        assert_eq!(last.asked, 0);
        assert_eq!(hash_changed(&last, &zeros), Some(hash));
        assert!(commit_partial_detile(
            &mut last,
            &zeros,
            || 4096,
            || {
                calls += 1;
                true
            }
        ));
        assert_eq!(calls, 1, "mapped zero bytes can be committed again");
        assert_eq!(last.hash, Some(hash));
    }

    #[test]
    fn failed_partial_detile_is_retried_without_the_thirty_frame_delay() {
        let new = blake3::hash(b"new contents");
        let mut last = Last {
            hash: Some(blake3::hash(b"old contents")),
            partial: Some(10),
            ..Last::default()
        };
        assert!(!commit_partial_detile(
            &mut last,
            b"new contents",
            || 4096,
            || false
        ));
        assert_eq!(last.hash, None);
        assert_eq!(last.partial, None);
        assert_eq!(hash_changed(&last, b"new contents"), Some(new));
    }
}

#[cfg(test)]
mod title_memory_tests {
    use super::with_title;

    /// Title memory whose tail is reserved and not committed reads through
    /// the copy as its bytes and then zeros, without a fault; so does
    /// memory a page of which is taken away between two reads, and the
    /// zeros are zeros whatever the read buffer held before.
    #[test]
    fn an_uncommitted_tail_reads_as_zeros() {
        use windows_sys::Win32::System::Memory::*;
        const HEAD: usize = 0xb_0000;
        const SIZE: usize = 0x20_0000;
        // SAFETY: a private reservation of our own; only committed pages
        // are written in place, and nothing else reads them in place.
        unsafe {
            // The read buffer holds something else first.
            let other = vec![0x77u8; SIZE];
            with_title(other.as_ptr(), SIZE, |bytes| {
                assert!(bytes.iter().all(|&b| b == 0x77))
            });
            let base =
                VirtualAlloc(std::ptr::null(), SIZE, MEM_RESERVE, PAGE_NOACCESS).cast::<u8>();
            assert!(!base.is_null());
            assert_eq!(
                VirtualAlloc(base.cast(), HEAD, MEM_COMMIT, PAGE_READWRITE),
                base.cast()
            );
            base.write_bytes(0x5a, HEAD);
            with_title(base, SIZE, |bytes| {
                assert!(bytes[..HEAD].iter().all(|&b| b == 0x5a), "what is mapped");
                assert!(bytes[HEAD..].iter().all(|&b| b == 0), "what is not: zeros");
            });
            // The title takes a page in the middle away: zeros from then
            // on, the rest as before.
            assert_ne!(
                VirtualFree(base.add(0x4_0000).cast(), 0x1_0000, MEM_DECOMMIT),
                0
            );
            with_title(base, SIZE, |bytes| {
                assert!(bytes[..0x4_0000].iter().all(|&b| b == 0x5a));
                assert!(bytes[0x4_0000..0x5_0000].iter().all(|&b| b == 0));
                assert!(bytes[0x5_0000..HEAD].iter().all(|&b| b == 0x5a));
                assert!(bytes[HEAD..].iter().all(|&b| b == 0));
            });
            assert_ne!(VirtualFree(base.cast(), 0, MEM_RELEASE), 0);
        }
    }

    /// The texture both device-loss runs named last (16 texels wide, 4 or 8
    /// high, format 10, layout 0x100, console flags 0x300000; its memory
    /// began 0x300 into a page in run 73 and 0x700 in run 72, and here also
    /// 0xf00, so that a page line runs through it): what the detiling is
    /// given and what it writes are the same read in place and read through
    /// the copy, and the rows it writes end where the staging buffer the
    /// host sizes for it ends (896 bytes for 4 rows of 128 bytes 256 apart,
    /// 1,920 for 8).
    #[test]
    fn the_small_texture_of_runs_72_and_73_detiles_the_same_both_ways() {
        use windows_sys::Win32::System::Memory::*;
        for (height, within) in [(4u32, 0x300usize), (8, 0x700), (4, 0xf00), (8, 0xf00)] {
            // The description as the log printed it, word for word.
            let words: [u32; 14] = [
                3, 0, 0, 0, 16, 0, height, 65537, 10, 1, 0, 256, 3_145_728, 0,
            ];
            // SAFETY: fourteen words are a resource description (56 bytes,
            // plain numbers).
            let desc: crate::resource::ResourceDesc = unsafe { std::mem::transmute(words) };
            let layout = crate::resource::texture_layout(&desc)
                .expect("a console layout")
                .planes[0]
                .layout
                .clone();
            let size = layout.size as usize;
            let (row, pitch) = (16 * 8, 256usize);
            assert!(
                size >= row * height as usize,
                "the layout holds every texel"
            );
            // Committed pages and a reserved one after them; the texture
            // begins `within` bytes into the first, as the title placed it.
            // SAFETY: our own reservation; the committed part is written
            // and read in place, by this thread alone.
            unsafe {
                let pages = size.div_ceil(4096) + 1;
                let base = VirtualAlloc(
                    std::ptr::null(),
                    (pages + 1) * 4096,
                    MEM_RESERVE,
                    PAGE_NOACCESS,
                )
                .cast::<u8>();
                assert!(!base.is_null());
                assert_eq!(
                    VirtualAlloc(base.cast(), pages * 4096, MEM_COMMIT, PAGE_READWRITE),
                    base.cast()
                );
                for i in 0..pages * 4096 {
                    base.add(i).write((i * 7 + i / 251) as u8);
                }
                let memory = base.add(within);
                let in_place = std::slice::from_raw_parts(memory, size);
                // The bytes: the same in place and through the copy.
                with_title(memory, size, |copied| assert_eq!(copied, in_place));
                // What the detiling writes: the same, and inside the bytes
                // the host's staging buffer for this texture has.
                let staged = (height as usize - 1) * pitch + row;
                assert_eq!(staged, if height == 4 { 896 } else { 1920 });
                let detile = |tiled: &[u8]| {
                    // The slice `Staging::detile` hands over: whole rows.
                    let mut linear = vec![0xeeu8; pitch * height as usize];
                    layout
                        .detile(tiled, 0, 0, &mut linear, pitch, pitch * height as usize)
                        .expect("detiled");
                    linear
                };
                let direct = detile(in_place);
                let through = with_title(memory, size, |copied| detile(copied));
                assert_eq!(direct, through);
                for y in 0..height as usize {
                    assert!(
                        direct[y * pitch..][..row].iter().any(|&b| b != 0xee),
                        "row {y} written"
                    );
                    assert!(
                        direct[y * pitch + row..(y + 1) * pitch]
                            .iter()
                            .all(|&b| b == 0xee),
                        "nothing past row {y}"
                    );
                }
                // A buffer of exactly the staged bytes is enough.
                let mut exact = vec![0u8; staged];
                layout
                    .detile(in_place, 0, 0, &mut exact, pitch, pitch * height as usize)
                    .expect("the staging buffer's bytes are enough");
                assert_ne!(VirtualFree(base.cast(), 0, MEM_RELEASE), 0);
            }
        }
    }
}
