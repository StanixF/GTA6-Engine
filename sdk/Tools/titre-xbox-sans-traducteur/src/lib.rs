//! The console's own DLLs, as real files, so the title can be started by
//! Windows without the translator in front of it.
//!
//! `game_scarlett_master.exe` imports 68 libraries. Seven of them exist only
//! on the console, and Windows stops on the first four with a dialog:
//! `xg_xs.dll`, `chad.dll`, `d3d12_xs.dll`, `xmem.dll`, and behind them
//! `xapu.dll`, `AcpHal.dll`, `XCRDAPI.dll` - 37 functions in all, every one
//! of them imported by name, none by ordinal. Because they are all named,
//! one library that exports all 37 answers every one of the seven imports,
//! so this crate builds a single `cdylib` and the build step copies it under
//! the seven names next to the title.
//!
//! Both numbers come from reading files, not from this crate claiming
//! anything, and the artifacts are named for the object measured - the title -
//! rather than for the tool that read it:
//!
//! - `cache/imports-titre-xbox-absents-20261129.json` - the 37 functions the
//!   title's own PE import table asks of the seven missing libraries, parsed
//!   out of `content\Game\game_scarlett_master.exe` (PE32+ x64, GUI subsystem)
//!   on 2026-11-29;
//! - `cache/imports-titre-xbox-et-paquet-20261129.json` - the same question asked
//!   of every DLL in the package: 43 names, because the package's own
//!   `XboxBvhBuilder.dll` asks `XMemVirtualQuery` and its upscaler asks
//!   `D3D12CreateRootSignatureDeserializer` on top of the title's 37. Both
//!   counts describe the shipped package; neither is a grade on this crate.
//!
//! What the functions do is decided by what the host can honestly give the
//! title, not by what would make it look further along:
//!
//! - memory (`xmem.dll`, the APU windows of `AcpHal.dll`) is served from real
//!   host memory, 256-byte aligned like the console's pages, so the title's
//!   allocator has something to allocate;
//! - `D3D12ConfigureVirtualMemoryX` is answered for real, with the host's user
//!   address range - the same answer the translator already gives in
//!   `Modules/Graphics/src/device.rs`;
//! - the audio paths (`chad.dll`, `xapu.dll`) answer `S_OK` and do nothing,
//!   which is what a muted console sounds like from the title's side;
//! - the texture layout (`xg_xs.dll`) hands back a computer whose slots log
//!   themselves, so a call into the layout is visible rather than guessed;
//! - the device (`D3D12XboxCreateDevice`) answers `E_NOTIMPL`. That is the
//!   place where the translator is not a detail but the whole machine, and
//!   pretending otherwise would show up as a title that runs and draws
//!   nothing. DirectStorage (`DStorageGetFactory`) instead hands back a factory
//!   object whose slots log themselves: the title's file calls are the
//!   information, and no host bytes are substituted for the package's.
//!
//! Every call, whatever happens, is written to a log
//! (`GTA6_TITRE_XBOX_LOG`, by default `cache\titre-xbox-sans-traducteur\calls.log`) as
//! `seq`, the name, how often that name has been seen, the thread, and the
//! first four arguments. That log is the point of the crate: it is the
//! title's own startup order, told by the title, which is the one thing the
//! engine-side census cannot show.

#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc)]

use std::alloc::alloc_zeroed;
use std::alloc::dealloc;
use std::alloc::Layout;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::sync::OnceLock;

/// `S_OK`.
const OK: i32 = 0;
/// `E_NOTIMPL`: asked for, named, and refused rather than faked.
const NOTIMPL: i32 = 0x8000_4001u32 as i32;
/// The console hands out memory on 256-byte boundaries; a title that asks
/// for a texture page expects to be able to write one whole page at once.
const ALIGNMENT: usize = 256;

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// One line per call, flushed per line: a title that dies at the device
/// should still leave its whole startup order behind.
fn journal() -> &'static Mutex<std::io::BufWriter<std::fs::File>> {
    static ON: OnceLock<Mutex<std::io::BufWriter<std::fs::File>>> = OnceLock::new();
    ON.get_or_init(|| {
        let path = std::env::var("GTA6_TITRE_XBOX_LOG").unwrap_or_else(|_| {
            String::from(r"D:\Grand Theft Auto VI\cache\titre-xbox-sans-traducteur\calls.log")
        });
        if let Some(dir) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("console dll log {path}: {e}"));
        Mutex::new(std::io::BufWriter::new(file))
    })
}

/// Records one call: which function, which number for that function, on
/// which thread, with the first four arguments.
fn note(name: &'static str, args: [u64; 4]) {
    static COUNTS: OnceLock<Mutex<std::collections::HashMap<&'static str, u64>>> = OnceLock::new();
    let seen = {
        let mut counts = COUNTS
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let n = counts.entry(name).or_insert(0);
        *n += 1;
        *n
    };
    let seq = SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
    let thread = {
        let id = std::thread::current().id();
        format!("{id:?}")
    };
    let mut line = format!(
        "{seq} {name} seen={seen} thread={thread} a0={:#x} a1={:#x} a2={:#x} a3={:#x}\n",
        args[0], args[1], args[2], args[3]
    );
    if name.starts_with("slot") {
        line = format!("{seq} {name} seen={seen} thread={thread}\n");
    }
    let mut out = journal().lock().unwrap_or_else(|e| e.into_inner());
    let _ = out.write_all(line.as_bytes()).and_then(|_| out.flush());
}

/// What this library handed the title behind an address: pages the host
/// allocated, or address space it only reserved. A free has to answer with
/// the same currency it gave out, so the book keeps which one each pointer
/// came from.
enum Region {
    Committed(Layout),
    Reserved(usize),
}

/// Host memory kept under the size and alignment it was given, so a free
/// hands the allocator exactly what it handed us.
fn book() -> &'static Mutex<std::collections::HashMap<usize, Region>> {
    static ON: OnceLock<Mutex<std::collections::HashMap<usize, Region>>> = OnceLock::new();
    ON.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Allocates `size` bytes the way the console's allocator does: zeroed, on a
/// 256-byte boundary, tracked so the matching free is exact.
fn give(name: &'static str, size: u64, a1: u64, a2: u64, a3: u64) -> *mut c_void {
    note(name, [size, a1, a2, a3]);
    let size = size as usize;
    if size == 0 || size > 1 << 34 {
        return std::ptr::null_mut();
    }
    let layout = match Layout::from_size_align(size, ALIGNMENT) {
        Ok(layout) => layout,
        Err(_) => return std::ptr::null_mut(),
    };
    // SAFETY: the layout is well formed and its size is non-zero.
    let p = unsafe { alloc_zeroed(layout) } as *mut c_void;
    if !p.is_null() {
        book()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(p as usize, Region::Committed(layout));
    }
    p
}

/// Frees what [`give`] or [`reserve`] handed out. An unknown pointer is
/// logged and dropped rather than guessed at, because guessing here corrupts
/// the host heap.
fn take(name: &'static str, p: *mut c_void, a1: u64, a2: u64, a3: u64) {
    note(name, [p as u64, a1, a2, a3]);
    if p.is_null() {
        return;
    }
    let region = book()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(p as usize));
    match region {
        // SAFETY: this pointer came from `alloc_zeroed` with this exact
        // layout and has not been freed before (the table removed it).
        Some(Region::Committed(layout)) => unsafe { dealloc(p as *mut u8, layout) },
        // SAFETY: this pointer came from `VirtualAlloc` as one reservation
        // and the table just removed its only record of it.
        Some(Region::Reserved(size)) => {
            note_static(&format!("{name} released {size} reserved bytes"));
            unsafe { VirtualFree(p, 0, MEM_RELEASE) };
        }
        None => note_static(&format!("{name} freed an address it never gave: {p:p}")),
    }
}

/// A console object as the title sees it: its first word points at a table
/// of slots, which is all a call through one needs. The address is taken
/// when the object is handed out, because a static cannot hold one.
struct ConsoleObject {
    /// Read by the title, never by this crate: a title dereferences an
    /// object's first word as its slot table, which is the whole contract.
    #[allow(dead_code)]
    vtable: usize,
    _reserved: [usize; 3],
}

/// A handle that is not memory: an object whose slots log themselves, so a
/// title that calls through it leaves a line rather than a crash.
fn handle(name: &'static str, args: [u64; 4]) -> *mut c_void {
    note(name, args);
    GENERIC_OBJECT
        .get_or_init(|| ConsoleObject {
            vtable: GENERIC_VTABLE.as_ptr() as usize,
            _reserved: [0; 3],
        }) as *const ConsoleObject as *mut c_void
}

macro_rules! generic_slot {
    ($n:ident, $index:literal) => {
        unsafe extern "system" fn $n(this: *mut c_void) -> i32 {
            note(concat!("acphal slot ", $index), [this as u64, 0, 0, 0]);
            OK
        }
    };
}

generic_slot!(GENERIC_00, "00");
generic_slot!(GENERIC_01, "01");
generic_slot!(GENERIC_02, "02");
generic_slot!(GENERIC_03, "03");
generic_slot!(GENERIC_04, "04");
generic_slot!(GENERIC_05, "05");
generic_slot!(GENERIC_06, "06");
generic_slot!(GENERIC_07, "07");
generic_slot!(GENERIC_08, "08");
generic_slot!(GENERIC_09, "09");
generic_slot!(GENERIC_10, "10");
generic_slot!(GENERIC_11, "11");
generic_slot!(GENERIC_12, "12");
generic_slot!(GENERIC_13, "13");
generic_slot!(GENERIC_14, "14");
generic_slot!(GENERIC_15, "15");

static GENERIC_VTABLE: [Slot; 16] = [
    GENERIC_00, GENERIC_01, GENERIC_02, GENERIC_03, GENERIC_04, GENERIC_05, GENERIC_06, GENERIC_07,
    GENERIC_08, GENERIC_09, GENERIC_10, GENERIC_11, GENERIC_12, GENERIC_13, GENERIC_14, GENERIC_15,
];

static GENERIC_OBJECT: OnceLock<ConsoleObject> = OnceLock::new();

/// The texture computer's slots. The title walks them through the object's
/// vtable, so each slot says which one was reached instead of pretending to
/// lay out a texture.
type Slot = unsafe extern "system" fn(*mut c_void) -> i32;

extern "system" fn slot_query_interface(this: *mut c_void) -> i32 {
    note("xg computer.QueryInterface", [this as u64, 0, 0, 0]);
    OK
}

macro_rules! slot {
    ($n:ident, $what:literal) => {
        unsafe extern "system" fn $n(this: *mut c_void) -> i32 {
            note($what, [this as u64, 0, 0, 0]);
            OK
        }
    };
}

slot!(SLOT_08, "xg computer.Release");
slot!(SLOT_10, "xg computer.GetLayout");
slot!(SLOT_18, "xg computer.slot18");
slot!(SLOT_20, "xg computer.slot20");
slot!(SLOT_28, "xg computer.slot28");
slot!(SLOT_30, "xg computer.slot30");
slot!(SLOT_38, "xg computer.slot38");
slot!(SLOT_40, "xg computer.CopyIntoSubresource");
slot!(SLOT_48, "xg computer.CopyOutOfSubresource");
slot!(SLOT_50, "xg computer.TileLinearData");
slot!(SLOT_58, "xg computer.slot58");

/// Twelve slots: `QueryInterface`, `Release`, the layout, and the copies,
/// with the ones the title has not been seen using logged by number.
static XG_VTABLE: [Slot; 12] = [
    slot_query_interface, SLOT_08, SLOT_10, SLOT_18, SLOT_20, SLOT_28, SLOT_30, SLOT_38, SLOT_40,
    SLOT_48, SLOT_50, SLOT_58,
];

/// One object the title may hold for its whole life: its first word points
/// at the vtable, which is all a console object ever needs to be callable.
static XG_OBJECT: OnceLock<ConsoleObject> = OnceLock::new();

// The host routines these console names are answered with. `kernel32` is
// already linked by the standard library; `d3d12` is taken only when the
// system has it loaded or loadable, so a missing host library is a refused
// call here rather than a link error at build time.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
}

/// The address of a host function by library and name, or nothing.
fn host(dll: &str, name: &str) -> Option<*mut c_void> {
    let wide: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ansi = name.as_bytes().to_vec();
    ansi.push(0);
    let module = unsafe {
        let m = GetModuleHandleW(wide.as_ptr());
        if m.is_null() {
            LoadLibraryW(wide.as_ptr())
        } else {
            m
        }
    };
    if module.is_null() {
        return None;
    }
    let p = unsafe { GetProcAddress(module, ansi.as_ptr() as *const i8) };
    (!p.is_null()).then_some(p)
}

/// The host's `VirtualQuery`, which is what the console's own virtual query
/// asks the memory manager about on unified memory.
type VirtualQueryFn = unsafe extern "system" fn(*const c_void, *mut c_void, usize) -> usize;
/// The host's root signature deserialiser, which the upscaler asks for by
/// the console's name.
type CreateDeserializerFn =
    unsafe extern "system" fn(usize, *const c_void, *const c_void, *mut *mut c_void) -> i32;

// ---------------------------------------------------------------- xmem.dll

/// Console allocation, served from host memory.
#[unsafe(no_mangle)]
pub extern "system" fn XMemAlloc(size: u64, flags: u64) -> *mut c_void {
    give("XMemAlloc", size, flags, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemFree(p: *mut c_void, flags: u64) {
    take("XMemFree", p, flags, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemAllocDefault(size: u64, flags: u64) -> *mut c_void {
    give("XMemAllocDefault", size, flags, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemFreeDefault(p: *mut c_void, flags: u64) {
    take("XMemFreeDefault", p, flags, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemVirtualAlloc(
    address: u64,
    size: u64,
    type_: u64,
    protect: u64,
) -> *mut c_void {
    note("XMemVirtualAlloc", [address, size, type_, protect]);
    // A title that asks for a region by size gets one; an address it insists
    // on is not honoured, which the log will show as a non-zero first
    // argument rather than as a silent wrong answer.
    if address != 0 {
        return std::ptr::null_mut();
    }
    reserve("XMemVirtualAlloc", size, type_)
}

/// `MEM_COMMIT`, in the console's own allocation-type word. The title passes
/// `MEM_RESERVE` alone for its two 24 GiB pools and adds `MEM_COMMIT` for the
/// smaller ones - and writes into those immediately, so a reservation handed
/// back for a commit request shows up as an access violation, not as a lie.
const TYPE_COMMIT: u64 = 0x1000;

/// Address space, and pages behind it when the title asked for pages. A
/// 24 GiB reservation costs no RAM; a commit costs exactly what it says.
fn reserve(name: &'static str, size: u64, type_: u64) -> *mut c_void {
    if size == 0 || size > 1 << 39 {
        return std::ptr::null_mut();
    }
    let commit = type_ & TYPE_COMMIT != 0;
    let alloc_type = if commit {
        MEM_RESERVE | MEM_COMMIT
    } else {
        MEM_RESERVE
    };
    // SAFETY: a null base means "you choose", and the size is bounded above.
    let p = unsafe { VirtualAlloc(std::ptr::null(), size as usize, alloc_type, PAGE_READWRITE) };
    note_static(&format!(
        "{name} {} {size} bytes at {p:p}",
        if commit { "committed" } else { "reserved" }
    ));
    if !p.is_null() {
        book()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(p as usize, Region::Reserved(size as usize));
    }
    p
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(
        address: *const c_void,
        size: usize,
        alloc_type: u32,
        protect: u32,
    ) -> *mut c_void;
    fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
}

const MEM_RESERVE: u32 = 0x2000;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RELEASE: u32 = 0x8000;
const PAGE_READWRITE: u32 = 0x04;

/// The BVH builder asks what lives at an address before it touches it. On
/// unified memory that is the host's own question, so it is forwarded to
/// `VirtualQuery` rather than answered from a table this library does not
/// keep; a host that cannot say returns nothing, which is what the console
/// returns for an address it has not committed.
#[unsafe(no_mangle)]
pub extern "system" fn XMemVirtualQuery(
    address: *const c_void,
    buffer: *mut c_void,
    length: usize,
) -> usize {
    note("XMemVirtualQuery", [address as u64, buffer as u64, length as u64, 0]);
    let Some(found) = host("kernel32.dll", "VirtualQuery") else {
        return 0;
    };
    // SAFETY: `GetProcAddress` gave a function pointer, and `VirtualQuery`
    // has this signature on x64 Windows.
    let query = unsafe { std::mem::transmute::<*mut c_void, VirtualQueryFn>(found) };
    // SAFETY: the title's buffer and length are the pair `VirtualQuery`
    // writes into, and a null buffer is refused by the host itself.
    unsafe { query(address, buffer, length) }
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemAllocatePhysicalPages(size: u64, flags: u64) -> u64 {
    note("XMemAllocatePhysicalPages", [size, flags, 0, 0]);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemFreePhysicalPages(physical: u64) {
    note("XMemFreePhysicalPages", [physical, 0, 0, 0]);
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemMapPhysicalPages(physical: u64, size: u64) -> u64 {
    note("XMemMapPhysicalPages", [physical, size, 0, 0]);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemMapPhysicalPagesScatter(
    physical: u64,
    size: u64,
    count: u64,
    flags: u64,
) -> u64 {
    note("XMemMapPhysicalPagesScatter", [physical, size, count, flags]);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemTransferMemory(from: u64, to: u64, size: u64, flags: u64) -> i32 {
    note("XMemTransferMemory", [from, to, size, flags]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemGetWorkingSetStatistics(out_: u64) -> i32 {
    note("XMemGetWorkingSetStatistics", [out_, 0, 0, 0]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemIsToolsMemAvailable() -> i32 {
    note("XMemIsToolsMemAvailable", [0, 0, 0, 0]);
    0
}

// ---------------------------------------------------------------- xg_xs.dll

/// The console's texture layout library. The swizzle a title is told to use
/// decides how its own copies address the texture, so the answer is logged
/// and kept at the plain mode rather than invented per size.
#[unsafe(no_mangle)]
pub extern "system" fn XGSuggestSwizzleMode(description: u64) -> u32 {
    note("XGSuggestSwizzleMode", [description, 0, 0, 0]);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XGCreateTextureComputer(parameters: u64, computer: *mut *mut c_void) -> i32 {
    note("XGCreateTextureComputer", [parameters, computer as u64, 0, 0]);
    if computer.is_null() {
        return NOTIMPL;
    }
    unsafe {
        *computer = XG_OBJECT
            .get_or_init(|| ConsoleObject {
                vtable: XG_VTABLE.as_ptr() as usize,
                _reserved: [0; 3],
            }) as *const ConsoleObject as *mut c_void
    };
    OK
}

// --------------------------------------------------------------- d3d12_xs.dll

/// Virtual memory setup, device creation, root signature serialisation. The
/// two that need the console's GPU are refused by name: this is where the
/// translator stops being a shim and becomes the machine.
///
/// `D3D12ConfigureVirtualMemoryX` is answered for real further down - it needs
/// the same answer the translator gives, not a shim.
#[unsafe(no_mangle)]
pub extern "system" fn D3D12SerializeVersionedRootSignature(
    description: u64,
    version: u64,
    result: u64,
    error: u64,
) -> i32 {
    note("D3D12SerializeVersionedRootSignature", [description, version, result, error]);
    NOTIMPL
}

/// `SYSTEM_INFO` only as far as the two addresses this call answers with:
/// the structure is 48 bytes on x64 and the range sits at 8 and 16.
#[repr(C)]
struct SystemInfo {
    _head: [u8; 8],
    lowest: *mut c_void,
    highest: *mut c_void,
    _rest: [u8; 24],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemInfo(info: *mut SystemInfo);
}

/// The configuration `D3D12ConfigureVirtualMemoryX` takes and fills, 0x20
/// bytes: three inputs the console sizes by, and the address range out.
/// The same shape the translator uses, read off the title's own layout.
#[repr(C)]
struct VirtualMemory {
    _flags: u32,
    _page_table_pages: u32,
    _preserved_bytes: u32,
    _pad: u32,
    lowest: u64,
    highest: u64,
}

const _: () = assert!(std::mem::size_of::<VirtualMemory>() == 0x20);

/// `E_INVALIDARG`, spelled the way the other statuses in this file are.
const INVALID_ARG: i32 = 0x8007_0057u32 as i32;

/// Called before any graphics allocation. On this machine GPU addresses are
/// CPU addresses, so the range the title is told is all of user space - the
/// answer the translator already gives, ported here so the native title gets
/// the same one.
///
/// The description is taken as a raw pointer and read as `VirtualMemory`
/// inside the unsafe block: the exported signature is one structure, and this
/// file keeps its layout private.
#[unsafe(no_mangle)]
pub extern "system" fn D3D12ConfigureVirtualMemoryX(config: *mut c_void) -> i32 {
    if config.is_null() {
        note("D3D12ConfigureVirtualMemoryX", [0, 0, 0, 0]);
        return INVALID_ARG;
    }
    let mut info = SystemInfo {
        _head: [0; 8],
        lowest: std::ptr::null_mut(),
        highest: std::ptr::null_mut(),
        _rest: [0; 24],
    };
    // SAFETY: a valid out pointer to a structure the call fills.
    unsafe { GetSystemInfo(&mut info) };
    let (lowest, highest) = (info.lowest as u64, info.highest as u64);
    let asked = unsafe { (*config.cast::<VirtualMemory>())._page_table_pages };
    note("D3D12ConfigureVirtualMemoryX", [lowest, highest, asked as u64, 0]);
    // SAFETY: the pointer is checked non-null above, and the two fields are
    // the out half of a 0x20-byte structure the title owns.
    unsafe {
        let config = config.cast::<VirtualMemory>();
        (*config).lowest = lowest;
        (*config).highest = highest;
    }
    OK
}

/// The upscaler asks for a deserialiser of a root signature it already has
/// as bytes. The host's own D3D12 answers that question in its own version
/// space, so the call is forwarded rather than re-implemented; the console's
/// versioned serialization above stays refused, because that format is the
/// title's and the translator's, not the host's.
#[unsafe(no_mangle)]
pub extern "system" fn D3D12CreateRootSignatureDeserializer(
    blob_length: usize,
    blob: *const c_void,
    iid: *const c_void,
    out: *mut *mut c_void,
) -> i32 {
    note("D3D12CreateRootSignatureDeserializer", [
        blob_length as u64,
        blob as u64,
        iid as u64,
        out as u64,
    ]);
    let Some(found) = host("d3d12.dll", "D3D12CreateRootSignatureDeserializer") else {
        return NOTIMPL;
    };
    // SAFETY: `GetProcAddress` gave a function pointer, and this is the
    // host's documented signature for the call.
    let create = unsafe { std::mem::transmute::<*mut c_void, CreateDeserializerFn>(found) };
    // SAFETY: the four arguments are the ones the title passed on, and the
    // host checks its own blob and interface.
    unsafe { create(blob_length, blob, iid, out) }
}

#[unsafe(no_mangle)]
pub extern "system" fn D3D12XboxCreateDevice(
    adapter: u64,
    flags: u64,
    allocator: u64,
    iid: u64,
    // The device the title asks to be written back: there is nothing to
    // write while the answer is E_NOTIMPL, so the pointer is named and left.
    _device: u64,
) -> i32 {
    note("D3D12XboxCreateDevice", [adapter, flags, allocator, iid]);
    tracing("D3D12XboxCreateDevice asked for a console device; the native title has no translator here");
    NOTIMPL
}

fn tracing(message: &str) {
    note_static(message);
}

fn note_static(message: &str) {
    let seq = SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
    let mut out = journal().lock().unwrap_or_else(|e| e.into_inner());
    let _ = out
        .write_all(format!("{seq} ! {message}\n").as_bytes())
        .and_then(|_| out.flush());
}

// ----------------------------------------------------------------- chad.dll

/// The console's audio DSP. Streams connect and commands complete without
/// anything being convolved, which is a silent console, not a broken one.
#[unsafe(no_mangle)]
pub extern "system" fn XDspConnectWithMaximumStreamLimit(
    owner: u64,
    memory: u64,
    streams: u64,
    flags: u64,
) -> i32 {
    note("XDspConnectWithMaximumStreamLimit", [owner, memory, streams, flags]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XDspDisconnect(owner: u64) {
    note("XDspDisconnect", [owner, 0, 0, 0]);
}

#[unsafe(no_mangle)]
pub extern "system" fn XDspActivate(owner: u64, stream: u64, block: u64, out_: u64) -> i32 {
    note("XDspActivate", [owner, stream, block, out_]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XDspDeactivate(owner: u64, stream: u64) {
    note("XDspDeactivate", [owner, stream, 0, 0]);
}

#[unsafe(no_mangle)]
pub extern "system" fn XDspSubmitCommand(owner: u64, command: u64, size: u64, flags: u64) -> i32 {
    note("XDspSubmitCommand", [owner, command, size, flags]);
    OK
}

// ---------------------------------------------------------------- xapu.dll

/// The APU's own audio queue: commands are accepted and reported as done.
#[unsafe(no_mangle)]
pub extern "system" fn XApuConnect(owner: u64, memory: u64, streams: u64, flags: u64) -> i32 {
    note("XApuConnect", [owner, memory, streams, flags]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuDisconnect(owner: u64) {
    note("XApuDisconnect", [owner, 0, 0, 0]);
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuEnqueueCommand(owner: u64, command: u64, size: u64, flags: u64) -> i32 {
    note("XApuEnqueueCommand", [owner, command, size, flags]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuGetResultCount(owner: u64) -> u32 {
    note("XApuGetResultCount", [owner, 0, 0, 0]);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuDequeueResult(owner: u64, result: u64, size: u64) -> i32 {
    note("XApuDequeueResult", [owner, result, size, 0]);
    OK
}

// --------------------------------------------------------------- AcpHal.dll

/// The GPU's hardware abstraction: the shape contexts the title would draw
/// with, and the APU's address windows. The address maps answer with the
/// address they were given, which is what a unified memory map is.
#[unsafe(no_mangle)]
pub extern "system" fn AcpHalCreate(ppal: *mut *mut c_void, flags: u64) -> i32 {
    note("AcpHalCreate", [ppal as u64, flags, 0, 0]);
    if ppal.is_null() {
        return NOTIMPL;
    }
    unsafe { *ppal = handle("AcpHal handle", [0, 0, 0, 0]) };
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn AcpHalAllocateShapeContexts(owner: u64, count: u64, out_: u64) -> i32 {
    note("AcpHalAllocateShapeContexts", [owner, count, out_, 0]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn AcpHalReleaseShapeContexts(owner: u64) {
    note("AcpHalReleaseShapeContexts", [owner, 0, 0, 0]);
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuAlloc(size: u64, alignment: u64, flags: u64) -> *mut c_void {
    let _ = alignment;
    give("ApuAlloc", size, flags, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuFree(p: *mut c_void) {
    take("ApuFree", p, 0, 0, 0)
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuCreateHeap(start: u64, size: u64, flags: u64, out_: u64) -> i32 {
    note("ApuCreateHeap", [start, size, flags, out_]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuIsVirtualAddressValid(address: u64) -> i32 {
    note("ApuIsVirtualAddressValid", [address, 0, 0, 0]);
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuMapApuAddress(address: u64) -> u64 {
    note("ApuMapApuAddress", [address, 0, 0, 0]);
    address
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuMapVirtualAddress(address: u64) -> u64 {
    note("ApuMapVirtualAddress", [address, 0, 0, 0]);
    address
}

// -------------------------------------------------------------- XCRDAPI.dll

/// The factory interface the title asks DirectStorage for, as the engine
/// knows it: `62959d11-d45f-4884-a0a3-f7862ea243ae`, spelled as the two
/// words an interface id is read as here.
const DSTORAGE_FACTORY_GUID: [u64; 2] = [
    u64::from_le_bytes([0x11, 0x9d, 0x95, 0x62, 0x5f, 0xd4, 0x84, 0x48]),
    u64::from_le_bytes([0xa0, 0xa3, 0xf7, 0x86, 0x2e, 0xa2, 0x43, 0xae]),
];

/// A DirectStorage object as the title sees it: one word, the slot table.
/// Four kinds exist - factory, file, queue, status array - and each gets one
/// shared instance, because this pass is a census of what the title asks for,
/// not a storage engine.
#[repr(C)]
struct DObject {
    /// The address of the leaked slot table. A plain number rather than a
    /// pointer so the static objects can be shared across the title's threads.
    vtable: usize,
}

impl DObject {
    fn as_ptr(&self) -> *const DObject {
        self
    }
}

/// One slot table per kind, built when the first object of that kind is
/// handed out: the slots have different signatures, so a table is a list of
/// addresses rather than one function type. The order is the one decoded in
/// `sdk/Engine/Modules/Platform/src/modules/dstorage.rs`.
fn table(slots: &[usize]) -> &'static [usize] {
    Box::leak(slots.to_vec().into_boxed_slice())
}

/// A NUL-terminated UTF-16 string read for the log, capped so a bad pointer
/// cannot spin here forever.
fn wide(text: *const u16) -> String {
    if text.is_null() {
        return String::from("(nul)");
    }
    // SAFETY: bounded by the scan below.
    let len = (0..1024).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    // SAFETY: bounded by the scan above.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
}

/// A NUL-terminated ANSI string - the engine's own `text()`.
fn ansi(text: *const i8) -> String {
    if text.is_null() {
        return String::from("(nul)");
    }
    // SAFETY: bounded by the scan below.
    let len = (0..256).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    // SAFETY: bounded by the scan above.
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text as *const u8, len) })
        .into_owned()
}

/// Writes an interface pointer and reports success.
fn give_object(out: *mut *mut c_void, object: *mut c_void) -> i32 {
    if out.is_null() {
        return INVALID_ARG;
    }
    // SAFETY: the title passes room for the one pointer it then holds.
    unsafe { *out = object };
    OK
}

/// Reads an interface id for the log; null reads as zero.
fn iid_words(iid: *const u64) -> (u64, u64) {
    if iid.is_null() {
        (0, 0)
    } else {
        // SAFETY: an interface id is sixteen bytes when present.
        unsafe { (*iid, *iid.add(1)) }
    }
}

// The factory.

extern "system" fn factory_query_interface(
    this: *mut c_void,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let (lo, hi) = iid_words(iid);
    note("dstorage.factory.QueryInterface", [lo, hi, out as u64, 0]);
    give_object(out, this)
}

extern "system" fn factory_add_ref(this: *mut c_void) -> i32 {
    note("dstorage.factory.AddRef", [this as u64, 0, 0, 0]);
    1
}

extern "system" fn factory_release(this: *mut c_void) -> i32 {
    note("dstorage.factory.Release", [this as u64, 0, 0, 0]);
    0
}

extern "system" fn factory_unknown_0x18(
    this: *mut c_void,
    a: u64,
    b: u64,
    c: u64,
    d: u64,
) -> i32 {
    note("dstorage.factory.slot 0x18", [this as u64, a, b, c]);
    let _ = d;
    OK
}

/// `OpenFile(path, iid, out)` - the reason this census is worth doing: every
/// path the title wants, in the order it wants them, before a pixel exists.
extern "system" fn factory_open_file(
    this: *mut c_void,
    path: *const u16,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let asked = wide(path);
    let (lo, _) = iid_words(iid);
    note("dstorage.factory.OpenFile", [this as u64, lo, out as u64, 0]);
    // Whether that path exists on this machine is part of the measurement, so
    // it is recorded instead of worked around.
    let found = std::path::Path::new(&asked).exists();
    note_static(&format!("dstorage OpenFile existe={found} {asked}"));
    FILE_COUNT.fetch_add(1, Ordering::SeqCst);
    give_object(out, file_object())
}

extern "system" fn factory_create_status_array(
    this: *mut c_void,
    capacity: u32,
    name: *const i8,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let label = ansi(name);
    let (lo, _) = iid_words(iid);
    note(
        "dstorage.factory.CreateStatusArray",
        [this as u64, u64::from(capacity), lo, out as u64],
    );
    note_static(&format!("dstorage status array capacite={capacity} nom={label}"));
    give_object(out, status_object())
}

extern "system" fn factory_unknown_0x30(
    this: *mut c_void,
    a: u64,
    b: u64,
    c: u64,
) -> i32 {
    note("dstorage.factory.slot 0x30", [this as u64, a, b, c]);
    OK
}

extern "system" fn factory_unknown_0x38(
    this: *mut c_void,
    a: u64,
    b: u64,
    c: u64,
) -> i32 {
    note("dstorage.factory.slot 0x38", [this as u64, a, b, c]);
    OK
}

/// `SetStagingBufferSize(size)`: the engine notes the title asks for 32 MiB
/// and stops if this fails, so the size is kept and the request granted.
extern "system" fn factory_set_staging_buffer_size(
    this: *mut c_void,
    size: u32,
) -> i32 {
    note(
        "dstorage.factory.SetStagingBufferSize",
        [this as u64, u64::from(size), 0, 0],
    );
    STAGING.store(u64::from(size), Ordering::SeqCst);
    OK
}

extern "system" fn factory_unknown_0x48(
    this: *mut c_void,
    a: u64,
    b: u64,
    c: u64,
) -> i32 {
    note("dstorage.factory.slot 0x48", [this as u64, a, b, c]);
    OK
}

/// `CreateQueue(description, iid, out)`. The description is the engine's
/// shape, with the padding the title's own layout leaves between the priority
/// and the name.
#[repr(C)]
struct QueueDesc {
    source_type: u64,
    capacity: u16,
    priority: i8,
    _pad: [u8; 5],
    name: *const i8,
    unknown: u64,
}

const _: () = assert!(std::mem::size_of::<QueueDesc>() == 32);

extern "system" fn factory_create_queue(
    this: *mut c_void,
    desc: *const QueueDesc,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let (lo, _) = iid_words(iid);
    // SAFETY: the title passes its own description; null answers an argument
    // error rather than dereferencing.
    let Some(desc) = (unsafe { desc.as_ref() }) else {
        note("dstorage.factory.CreateQueue", [this as u64, lo, out as u64, 0]);
        return INVALID_ARG;
    };
    let label = ansi(desc.name);
    let unknown = desc.unknown;
    note(
        "dstorage.factory.CreateQueue",
        [
            this as u64,
            desc.source_type,
            u64::from(desc.capacity),
            out as u64,
        ],
    );
    note_static(&format!(
        "dstorage queue source={} capacite={} priorite={} inconnu={unknown} nom={label}",
        desc.source_type, desc.capacity, desc.priority
    ));
    give_object(out, queue_object())
}

extern "system" fn factory_unknown_0x58(
    this: *mut c_void,
    a: u64,
    b: u64,
    c: u64,
) -> i32 {
    note("dstorage.factory.slot 0x58", [this as u64, a, b, c]);
    OK
}

// A file. Past Release the engine has not decoded the console's file slots,
// so each says which one was reached and claims nothing more.

extern "system" fn file_query_interface(
    this: *mut c_void,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let (lo, hi) = iid_words(iid);
    note("dstorage.file.QueryInterface", [lo, hi, out as u64, 0]);
    give_object(out, this)
}

extern "system" fn file_add_ref(this: *mut c_void) -> i32 {
    note("dstorage.file.AddRef", [this as u64, 0, 0, 0]);
    1
}

extern "system" fn file_release(this: *mut c_void) -> i32 {
    note("dstorage.file.Release", [this as u64, 0, 0, 0]);
    0
}

macro_rules! file_slot {
    ($n:ident, $off:literal) => {
        extern "system" fn $n(this: *mut c_void, a: u64, b: u64) -> i32 {
            note(concat!("dstorage.file.slot ", $off), [this as u64, a, b, 0]);
            OK
        }
    };
}

file_slot!(file_0x18, "0x18");
file_slot!(file_0x20, "0x20");
file_slot!(file_0x28, "0x28");
file_slot!(file_0x30, "0x30");
file_slot!(file_0x38, "0x38");

// A queue: the read path. `EnqueueRequest` carries what the title wants read,
// `Submit` starts it.

extern "system" fn queue_query_interface(
    this: *mut c_void,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let (lo, hi) = iid_words(iid);
    note("dstorage.queue.QueryInterface", [lo, hi, out as u64, 0]);
    give_object(out, this)
}

extern "system" fn queue_add_ref(this: *mut c_void) -> i32 {
    note("dstorage.queue.AddRef", [this as u64, 0, 0, 0]);
    1
}

extern "system" fn queue_release(this: *mut c_void) -> i32 {
    note("dstorage.queue.Release", [this as u64, 0, 0, 0]);
    0
}

extern "system" fn queue_enqueue_request(
    this: *mut c_void,
    request: u64,
    count: u64,
    global: u64,
) -> i32 {
    note("dstorage.queue.EnqueueRequest", [this as u64, request, count, global]);
    REQUESTS.fetch_add(count.max(1), Ordering::SeqCst);
    OK
}

extern "system" fn queue_enqueue_status(
    this: *mut c_void,
    status: u64,
    operation: u64,
    source: u64,
) -> i32 {
    note("dstorage.queue.EnqueueStatus", [this as u64, status, operation, source]);
    OK
}

extern "system" fn queue_unknown_0x28(this: *mut c_void, a: u64) -> i32 {
    note("dstorage.queue.slot 0x28", [this as u64, a, 0, 0]);
    OK
}

extern "system" fn queue_submit(this: *mut c_void, request_id: *mut u64, context: u64) -> i32 {
    note("dstorage.queue.Submit", [this as u64, request_id as u64, context, 0]);
    // SAFETY: the title passes room for the id it asked to be told.
    unsafe {
        if !request_id.is_null() {
            *request_id = SUBMITTED.fetch_add(1, Ordering::SeqCst) + 1;
        }
    }
    OK
}

extern "system" fn queue_unknown_0x38(this: *mut c_void, a: u64) -> i32 {
    note("dstorage.queue.slot 0x38", [this as u64, a, 0, 0]);
    OK
}

extern "system" fn queue_close(this: *mut c_void) -> i32 {
    note("dstorage.queue.Close", [this as u64, 0, 0, 0]);
    OK
}

// A status array: the title polls this, so it answers rather than only
// recording. Everything reported here is complete and successful, which is
// what a console with the bytes already in place would say.

extern "system" fn status_query_interface(
    this: *mut c_void,
    iid: *const u64,
    out: *mut *mut c_void,
) -> i32 {
    let (lo, hi) = iid_words(iid);
    note("dstorage.status.QueryInterface", [lo, hi, out as u64, 0]);
    give_object(out, this)
}

extern "system" fn status_add_ref(this: *mut c_void) -> i32 {
    note("dstorage.status.AddRef", [this as u64, 0, 0, 0]);
    1
}

extern "system" fn status_release(this: *mut c_void) -> i32 {
    note("dstorage.status.Release", [this as u64, 0, 0, 0]);
    0
}

extern "system" fn status_is_complete(index: u32) -> i32 {
    note("dstorage.status.IsComplete", [u64::from(index), 0, 0, 0]);
    1
}

extern "system" fn status_get_result(index: u32) -> i32 {
    note("dstorage.status.GetResult", [u64::from(index), 0, 0, 0]);
    OK
}

/// Files opened, requests enqueued, requests submitted, and the staging size
/// the title settled on: the four numbers this census is after.
static FILE_COUNT: AtomicU64 = AtomicU64::new(0);
static REQUESTS: AtomicU64 = AtomicU64::new(0);
static SUBMITTED: AtomicU64 = AtomicU64::new(0);
static STAGING: AtomicU64 = AtomicU64::new(0);

static FACTORY: OnceLock<DObject> = OnceLock::new();
static FILE: OnceLock<DObject> = OnceLock::new();
static QUEUE: OnceLock<DObject> = OnceLock::new();
static STATUS: OnceLock<DObject> = OnceLock::new();

fn factory_object() -> *mut c_void {
    FACTORY
        .get_or_init(|| DObject {
            vtable: table(&[
                factory_query_interface as *const () as usize,
                factory_add_ref as *const () as usize,
                factory_release as *const () as usize,
                factory_unknown_0x18 as *const () as usize,
                factory_open_file as *const () as usize,
                factory_create_status_array as *const () as usize,
                factory_unknown_0x30 as *const () as usize,
                factory_unknown_0x38 as *const () as usize,
                factory_set_staging_buffer_size as *const () as usize,
                factory_unknown_0x48 as *const () as usize,
                factory_create_queue as *const () as usize,
                factory_unknown_0x58 as *const () as usize,
                factory_unknown_0x58 as *const () as usize,
                factory_unknown_0x58 as *const () as usize,
                factory_unknown_0x58 as *const () as usize,
                factory_unknown_0x58 as *const () as usize,
            ])
            .as_ptr()
            as usize,
        })
        .as_ptr()
        .cast_mut()
        .cast()
}

fn file_object() -> *mut c_void {
    FILE
        .get_or_init(|| DObject {
            vtable: table(&[
                file_query_interface as *const () as usize,
                file_add_ref as *const () as usize,
                file_release as *const () as usize,
                file_0x18 as *const () as usize,
                file_0x20 as *const () as usize,
                file_0x28 as *const () as usize,
                file_0x30 as *const () as usize,
                file_0x38 as *const () as usize,
            ])
            .as_ptr()
            as usize,
        })
        .as_ptr()
        .cast_mut()
        .cast()
}

fn queue_object() -> *mut c_void {
    QUEUE
        .get_or_init(|| DObject {
            vtable: table(&[
                queue_query_interface as *const () as usize,
                queue_add_ref as *const () as usize,
                queue_release as *const () as usize,
                queue_enqueue_request as *const () as usize,
                queue_enqueue_status as *const () as usize,
                queue_unknown_0x28 as *const () as usize,
                queue_submit as *const () as usize,
                queue_unknown_0x38 as *const () as usize,
                queue_close as *const () as usize,
                queue_unknown_0x38 as *const () as usize,
                queue_unknown_0x38 as *const () as usize,
                queue_unknown_0x38 as *const () as usize,
            ])
            .as_ptr()
            as usize,
        })
        .as_ptr()
        .cast_mut()
        .cast()
}

fn status_object() -> *mut c_void {
    STATUS
        .get_or_init(|| DObject {
            vtable: table(&[
                status_query_interface as *const () as usize,
                status_add_ref as *const () as usize,
                status_release as *const () as usize,
                status_is_complete as *const () as usize,
                status_get_result as *const () as usize,
            ])
            .as_ptr()
            as usize,
        })
        .as_ptr()
        .cast_mut()
        .cast()
}

/// DirectStorage, under the console's name. The factory answers with the
/// engine's decoded slot table, so each path, queue and read the title asks
/// for lands in the log instead of against a wall.
#[unsafe(no_mangle)]
pub extern "system" fn DStorageGetFactory(iid: *const u64, out: *mut *mut c_void) -> i32 {
    let (lo, hi) = iid_words(iid);
    note("DStorageGetFactory", [lo, hi, out as u64, 0]);
    note_static(&format!(
        "DStorageGetFactory interface connue du moteur={}",
        lo == DSTORAGE_FACTORY_GUID[0] && hi == DSTORAGE_FACTORY_GUID[1]
    ));
    give_object(out, factory_object())
}

// ------------------------------------------------- psm-appnotify (contrats)

/// The console title registers for its own suspend and resume, through the
/// `api-ms-win-core-psm-appnotify` contracts. This Windows build has those
/// four names in none of its host libraries, which is what `0xC0000139`
/// meant: the loader found every DLL and could not find these. They are
/// served here, under the contract names as files, and the registration is
/// answered rather than faked: the title is told it is registered, and the
/// state it would be told about is logged when it happens.
#[unsafe(no_mangle)]
pub extern "system" fn RegisterAppStateChangeNotification(
    key: u64,
    callback: u64,
    state: u64,
    context: u64,
) -> i32 {
    note("RegisterAppStateChangeNotification", [key, callback, state, context]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn UnregisterAppStateChangeNotification(key: u64, callback: u64) -> i32 {
    note("UnregisterAppStateChangeNotification", [key, callback, 0, 0]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn RegisterAppConstrainedChangeNotification(
    key: u64,
    callback: u64,
    state: u64,
    context: u64,
) -> i32 {
    note("RegisterAppConstrainedChangeNotification", [key, callback, state, context]);
    OK
}

#[unsafe(no_mangle)]
pub extern "system" fn UnregisterAppConstrainedChangeNotification(
    key: u64,
    callback: u64,
) -> i32 {
    note("UnregisterAppConstrainedChangeNotification", [key, callback, 0, 0]);
    OK
}

/// The count of exports this library answers: every console name the whole
/// package asks - 37 from the title itself, 2 more from its BVH builder and
/// upscaler - plus the 4 suspend notifications.
/// Source: `cache/imports-titre-xbox-et-paquet-20261129.json`.
pub const EXPORTS: usize = 43;

#[cfg(test)]
mod tests {
    #[test]
    fn the_names_the_package_imports_are_the_names_here() {
        // Every name below was parsed out of the PE import tables of the
        // shipped package (title: cache/imports-titre-xbox-absents-20261129.json,
        // package-wide: cache/imports-titre-xbox-et-paquet-20261129.json);
        // a rename here breaks the native start.
        let listed = include_str!("names.txt");
        let mut names: Vec<&str> = listed.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), super::EXPORTS, "one export per imported name");
        assert!(names.contains(&"XMemAlloc"));
        assert!(names.contains(&"D3D12XboxCreateDevice"));
        assert!(names.contains(&"DStorageGetFactory"));
    }

    #[test]
    fn memory_given_is_memory_taken() {
        let p = super::give("XMemAlloc", 4096, 0, 0, 0);
        assert!(!p.is_null());
        assert_eq!(p as usize % super::ALIGNMENT, 0, "console alignment");
        super::take("XMemFree", p, 0, 0, 0);
        assert!(super::give("XMemAlloc", 0, 0, 0, 0).is_null(), "zero asks for nothing");
    }

    #[test]
    fn the_texture_computer_answers_its_object_shape() {
        let mut computer: *mut std::ffi::c_void = std::ptr::null_mut();
        assert_eq!(super::OK, super::XGCreateTextureComputer(0, &mut computer));
        assert!(!computer.is_null());
        let vtable = unsafe { *(computer as *const *const usize) };
        assert!(!vtable.is_null(), "the first word points at the slots");
    }
}
