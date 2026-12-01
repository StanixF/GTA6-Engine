//! Which title memory the title wrote since a host copy took it (decision
//! 0007, "Copies of title memory"). The runtime reserves title GPU memory
//! with write watching (`gta6-platform` xmem), so the kernel keeps a dirty bit
//! per 4 KiB page; asking for a range's written pages also clears them. Host
//! copies of the same memory can overlap (nested buffers, textures in
//! buffers), so what one asks is kept here for the others: a journal of
//! each page's last write, numbered by the asking.
//!
//! Physical-page views (xmem's sections) cannot be write-watched. There a
//! copy leaves each 64 KiB block it took read-only, and our vectored handler
//! takes the first write to it: it notes the block as written and gives the
//! write access back. The runtime tells us when it maps or unmaps views
//! ([`title_memory_remapped`]), which resets their protection. Blocks found
//! wholly uncommitted are skipped while they remain so; one query can
//! confirm a whole region, including ordinary reservations between views.
//!
//! Writes into physical pages through another view are seen too: the
//! runtime tells us the views of the pages it wrote itself ([`writing`],
//! xmem's `write_physical` and DirectStorage's page destinations), and a
//! write by the title through any view of a guarded page faults like one
//! at the guarded address (the guard makes every view of the page
//! read-only, [`open`] gives them all back; not a page of more than
//! [`MANY_VIEWS`] views). A
//! system call writing into a guarded block fails (none is known to).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// The unit tracked and copied: 64 KiB, the console's page (the kernel's
/// 4 KiB pages fold into it). Finer units made the checks of the world's
/// big buffers cost more than the copies they saved.
pub(crate) const PAGE: usize = 64 << 10;
/// The kernel's page, the unit of its answers.
const KERNEL_PAGE: usize = 4096;

/// A title-memory range whose changed pages another subsystem needs to read.
pub(crate) struct Tracked {
    start: usize,
    end: usize,
    seen: Mutex<BTreeMap<usize, u64>>,
}

/// Tracks a runtime GPU-memory range, including physical-page views when
/// `views` is true. Other process memory is not tracked.
pub(crate) fn track(start: usize, len: usize, views: bool) -> Option<Tracked> {
    let end = start.checked_add(len)?;
    if len == 0 || writes(start, end, views).is_none() {
        return None;
    }
    Some(Tracked {
        start,
        end,
        seen: Mutex::default(),
    })
}

#[derive(Default)]
struct Journal {
    /// Numbers the askings; 0 is "never".
    asked: u64,
    /// Page number → the asking that last found it written.
    written: BTreeMap<usize, u64>,
    /// Room for the kernel's answer.
    found: Vec<usize>,
    /// Page ranges asked ahead for a submission's refreshes ([`ask_ahead`])
    /// and the asking that did: `writes` answers for a range inside one
    /// from the journal, without another kernel call.
    ahead: Vec<(usize, usize)>,
    ahead_asked: u64,
    /// The ahead asking stands for a whole submission ([`ask_once`]): no
    /// other ahead asking is made, and `ahead` stays, until
    /// [`ask_once_end`].
    kept: bool,
    /// Diagnostics (`GTA6_REFRESH_SPLIT=1`): the frame whose kernel askings
    /// are recorded below, and that frame's askings merged into page windows
    /// (start → end). A window found inside one of them is an answer paid for
    /// twice, and a page found inside one is work a wider asking could have
    /// covered in the same call.
    #[cfg(feature = "diagnostics")]
    ask_frame: u64,
    #[cfg(feature = "diagnostics")]
    ask_windows: BTreeMap<usize, usize>,
    /// Diagnostics (`GTA6_REFRESH_SPLIT=1`): the frame whose reset windows are
    /// recorded below, and those windows merged and disjoint (start → end and
    /// the asking that reset them). Only a *successful* asking is recorded: the
    /// kernel cleared those bits, so a later asking of a window inside one is
    /// asking for writes that landed since, and answering it from the journal
    /// would miss whatever arrived in between. That "in between" is what the
    /// counters beside these windows weigh before any grouping is written.
    #[cfg(feature = "diagnostics")]
    ask_reset_frame: u64,
    #[cfg(feature = "diagnostics")]
    ask_reset: BTreeMap<usize, (usize, u64)>,
}

/// A journal for the tests: the fields they set, the rest empty. A function
/// rather than a literal because the diagnostic fields below exist in only
/// one build flavour, and a literal with `#[cfg]` on its fields would read
/// worse in every test.
#[cfg(test)]
fn test_journal(
    asked: u64,
    written: BTreeMap<usize, u64>,
    ahead: Vec<(usize, usize)>,
    ahead_asked: u64,
    kept: bool,
) -> Journal {
    Journal {
        asked,
        written,
        found: Vec::new(),
        ahead,
        ahead_asked,
        kept,
        #[cfg(feature = "diagnostics")]
        ask_frame: 0,
        #[cfg(feature = "diagnostics")]
        ask_windows: BTreeMap::new(),
        #[cfg(feature = "diagnostics")]
        ask_reset_frame: 0,
        #[cfg(feature = "diagnostics")]
        ask_reset: BTreeMap::new(),
    }
}

static JOURNAL: RwLock<Journal> = RwLock::new(Journal {
    asked: 0,
    written: BTreeMap::new(),
    found: Vec::new(),
    ahead: Vec::new(),
    ahead_asked: 0,
    kept: false,
    #[cfg(feature = "diagnostics")]
    ask_frame: 0,
    #[cfg(feature = "diagnostics")]
    ask_windows: BTreeMap::new(),
    #[cfg(feature = "diagnostics")]
    ask_reset_frame: 0,
    #[cfg(feature = "diagnostics")]
    ask_reset: BTreeMap::new(),
});

/// Mirror of `Journal::kept` for the title-copy hot path. A copy made while
/// no asking stands has nothing to tell the journal; checking this first
/// avoids thousands of exclusive lock acquisitions a frame. The journal is
/// still rechecked under its lock whenever the flag says an asking stands.
static ASKING_STANDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Title copies that saw no asking and are still running. An asking publishes
/// its flag first, then waits for this count to reach zero before its first
/// kernel call. A copy that arrives after the publication takes the journal's
/// lock instead. Together the two atomics close the start-of-asking race.
static COPYING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether title copies use the lock-free "no asking stands" check
/// (`GTA6_JOURNAL_WROTE_FAST=1`; off until an in-game A/B proves it). The
/// submission-wide asking must be on: without it, a kernel asking can start
/// without publishing [`ASKING_STANDS`].
fn wrote_fast() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("GTA6_JOURNAL_WROTE_FAST").is_some_and(|v| v == "1") && once()
    })
}

/// Enters the title-copy fast path. True means the caller may skip the journal
/// if no asking stands when the copy ends. False means it must use the lock.
fn copy_enter(
    asking: &std::sync::atomic::AtomicBool,
    copying: &std::sync::atomic::AtomicUsize,
) -> bool {
    use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
    copying.fetch_add(1, AcqRel);
    if asking.load(Acquire) {
        copying.fetch_sub(1, Release);
        return false;
    }
    true
}

/// Publishes an asking and waits for copies that entered while idle. Copies
/// that arrive after the publication do not increment the count and note
/// themselves under the journal lock.
fn asking_enter(asking: &std::sync::atomic::AtomicBool, copying: &std::sync::atomic::AtomicUsize) {
    use std::sync::atomic::Ordering::{Acquire, Release};
    asking.store(true, Release);
    while copying.load(Acquire) != 0 {
        std::thread::yield_now();
    }
}

/// A title copy in progress. Dropping it lets a waiting asking start.
pub(crate) struct TitleCopy {
    idle: bool,
}

impl TitleCopy {
    /// Whether the copy entered before an asking was published.
    pub(crate) fn idle(&self) -> bool {
        self.idle
    }
}

impl Drop for TitleCopy {
    fn drop(&mut self) {
        if self.idle {
            COPYING.fetch_sub(1, std::sync::atomic::Ordering::Release);
        }
    }
}

/// An asking published to title copies. It stays published only when the
/// journal keeps it for the submission; otherwise dropping it clears the flag.
struct Asking {
    kept: bool,
}

impl Asking {
    fn enter() -> Self {
        asking_enter(&ASKING_STANDS, &COPYING);
        Self { kept: false }
    }

    fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if !self.kept {
            ASKING_STANDS.store(false, std::sync::atomic::Ordering::Release);
        }
    }
}

/// Must be called before a copy into title memory and kept until [`wrote`]
/// has run. With the fast path off it does nothing.
pub(crate) fn title_copy_begin() -> TitleCopy {
    TitleCopy {
        idle: wrote_fast() && copy_enter(&ASKING_STANDS, &COPYING),
    }
}

fn journal_write() -> RwLockWriteGuard<'static, Journal> {
    JOURNAL.write().unwrap_or_else(|e| e.into_inner())
}

fn journal_read() -> RwLockReadGuard<'static, Journal> {
    JOURNAL.read().unwrap_or_else(|e| e.into_inner())
}

/// Whether journal-only reads may share the lock (`GTA6_JOURNAL_SHARED=1`).
/// Kernel asking, guard fallback and every mutation stay exclusive. The off
/// arm remains in the same binary for an isolated A/B.
fn shared_reads() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_JOURNAL_SHARED").is_some_and(|v| v == "1"))
}

/// Since the last frame line, with [`shared_reads`]: shared acquisitions,
/// answers found under them, and answers found after the write-lock recheck.
#[cfg(feature = "diagnostics")]
static JOURNAL_READS: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

#[cfg(feature = "diagnostics")]
pub(crate) fn journal_read_stats() -> [u64; 3] {
    [0, 1, 2].map(|i| JOURNAL_READS[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// Since the last frame line, with `GTA6_REFRESH_SPLIT=1`: `[askings fully
/// re-asked, askings, pages asked, pages already asked in the frame, separate
/// windows asked]`. A call
/// that resets the write watch costs the same whatever its range, so the only
/// saving a grouping can make is fewer calls, which is what these count:
/// an asking whose whole window was already asked is one call too many, a
/// page asked twice is a piece of a call that could have joined another, and
/// the separate windows are what a per-window asking would make calls of.
#[cfg(feature = "diagnostics")]
static REPEAT_ASKS: [std::sync::atomic::AtomicU64; 5] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// [`REPEAT_ASKS`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn repeat_asks() -> [u64; 5] {
    [0, 1, 2, 3, 4].map(|i| REPEAT_ASKS[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// Records that a kernel asking of `[first, last)` ran in frame `frame`, and
/// how much of it that frame had already asked (the caller holds the journal's
/// lock; only called while `GTA6_REFRESH_SPLIT=1`).
#[cfg(feature = "diagnostics")]
fn note_asking(j: &mut Journal, frame: u64, first: usize, last: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    if j.ask_frame != frame {
        j.ask_frame = frame;
        // The frame being closed keeps its window count: that is how many
        // calls a per-window asking would have made instead.
        REPEAT_ASKS[4].fetch_add(j.ask_windows.len() as u64, Relaxed);
        j.ask_windows.clear();
    }
    // Pages of this window inside a window the frame already asked (which is
    // merged and disjoint, so each page counts once).
    let mut covered = 0usize;
    for (start, end) in j
        .ask_windows
        .range(..last)
        .map(|(start, end)| (*start, *end))
    {
        if end > first {
            covered += end.min(last) - first.max(start);
        }
    }
    REPEAT_ASKS[0].fetch_add(u64::from(covered == last - first), Relaxed);
    REPEAT_ASKS[1].fetch_add(1, Relaxed);
    REPEAT_ASKS[2].fetch_add((last - first) as u64, Relaxed);
    REPEAT_ASKS[3].fetch_add(covered as u64, Relaxed);
    // Merge [first, last) into the frame's windows, touching ones included.
    let merged: Vec<usize> = j
        .ask_windows
        .iter()
        .filter(|(start, end)| **start <= last && **end >= first)
        .map(|(start, _)| *start)
        .collect();
    let (mut low, mut high) = (first, last);
    for start in merged {
        if let Some(end) = j.ask_windows.remove(&start) {
            low = low.min(start);
            high = high.max(end);
        }
    }
    j.ask_windows.insert(low, high);
}

/// Since the last frame line, with `GTA6_REFRESH_SPLIT=1`: for the askings
/// whose whole window a successful asking of the same frame already reset,
/// `[those askings, pages this call found that that reset had not, askings that
/// found nothing new, pages those calls returned]`.
///
/// These weigh the cost of the saving before it is written. Answering a repeat
/// asking from the journal instead of the kernel is only lossless when nothing
/// arrived in the window between the two askings — a page this call finds whose
/// journal entry predates the covering reset is exactly a page such a skip would
/// hand a copy as unwritten. If that count is nil, the repeat calls are pure
/// waste and skipping them cannot change an image; if it is not, the grouping
/// has to keep the call and the 25 ms of r66 stays spent.
#[cfg(feature = "diagnostics")]
static REPEAT_LOSS: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// [`REPEAT_LOSS`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn repeat_loss() -> [u64; 4] {
    [0, 1, 2, 3].map(|i| REPEAT_LOSS[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// Kernel price of the successful refresh askings since the last frame line,
/// per window size, as pairs `[calls, microseconds]` for the ranges
/// `[1, 2-4, 5-16, 17-64, 65-256, 257+]` of 64 KiB pages
/// (`GTA6_REFRESH_SPLIT=1`).
///
/// The grouping's whole case rests on this shape. If a call costs the same
/// whatever its window, joining windows into one call is free and the saving is
/// the calls the repeats take. If the price follows the pages, one wide call
/// costs what the narrow ones cost and only skipping a call ever saves — which
/// is what [`REPEAT_LOSS`] says whether the image can afford.
#[cfg(feature = "diagnostics")]
static ASK_SIZE_COST: [std::sync::atomic::AtomicU64; 12] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 12];

/// [`ASK_SIZE_COST`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn ask_size_cost() -> [u64; 12] {
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
        .map(|i| ASK_SIZE_COST[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// The same shape for the askings the submissions make ahead ([`ask_kernel`]),
/// which are the bulk of the calls and walk other windows than the refreshes
/// do: two populations of sizes against one price curve is what settles whether
/// the kernel charges for the call or for the pages.
#[cfg(feature = "diagnostics")]
static AHEAD_SIZE_COST: [std::sync::atomic::AtomicU64; 12] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 12];

/// [`AHEAD_SIZE_COST`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn ahead_size_cost() -> [u64; 12] {
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
        .map(|i| AHEAD_SIZE_COST[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// Files one answered kernel asking of `pages` 64 KiB pages that took `us`
/// microseconds into `cost`, by window size.
#[cfg(feature = "diagnostics")]
fn note_cost(cost: &[std::sync::atomic::AtomicU64; 12], pages: usize, us: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    let bucket = match pages {
        0..=1 => 0,
        2..=4 => 1,
        5..=16 => 2,
        17..=64 => 3,
        65..=256 => 4,
        _ => 5,
    };
    cost[bucket * 2].fetch_add(1, Relaxed);
    cost[bucket * 2 + 1].fetch_add(us, Relaxed);
}

/// The asking that reset a window covering all of `[first, last)` in this
/// frame, if one did (the caller holds the journal's lock).
#[cfg(feature = "diagnostics")]
fn reset_covering(j: &Journal, first: usize, last: usize) -> Option<u64> {
    // The recorded windows are disjoint, so only the one starting latest at or
    // below `first` can reach across the whole window.
    j.ask_reset
        .range(..=first)
        .next_back()
        .and_then(|(_, &(end, asking))| (end >= last).then_some(asking))
}

/// Records that the asking `now` reset `[first, last)` in frame `frame`,
/// joined with the windows it touches (they reset at the same asking, so one
/// number covers the join) (the caller holds the journal's lock).
#[cfg(feature = "diagnostics")]
fn note_reset(j: &mut Journal, frame: u64, first: usize, last: usize, now: u64) {
    if j.ask_reset_frame != frame {
        j.ask_reset_frame = frame;
        j.ask_reset.clear();
    }
    let touched: Vec<usize> = j
        .ask_reset
        .iter()
        .filter(|(start, (end, _))| **start <= last && *end >= first)
        .map(|(start, _)| *start)
        .collect();
    let (mut low, mut high) = (first, last);
    for start in touched {
        if let Some((end, _)) = j.ask_reset.remove(&start) {
            low = low.min(start);
            high = high.max(end);
        }
    }
    j.ask_reset.insert(low, (high, now));
}

#[cfg(feature = "diagnostics")]
static WROTE_FAST: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// Title copies that took the no-asking fast path, and those that still had
/// to recheck the journal under its write lock.
#[cfg(feature = "diagnostics")]
pub(crate) fn wrote_fast_stats() -> [u64; 2] {
    [0, 1].map(|i| WROTE_FAST[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// Ranges of one submission closer than this are asked about together:
/// walking the pages between them costs less than another kernel call (a
/// call that resets written pages costs 30-70 microseconds whatever the
/// range).
const AHEAD_GAP: usize = (8 << 20) / PAGE;
/// The most one asking covers (its answer needs 8 bytes per 4 KiB page).
const AHEAD_MAX: usize = (1 << 30) / PAGE;

/// Asks the kernel about many ranges `(start, end)` at once, before the
/// [`writes`] of each: ranges close together are one asking, and `writes`
/// then answers from the journal until [`ask_ahead_done`]. The world's
/// submissions refresh thousands of host copies (6,664 askings a frame,
/// 456 ms, in run 14). Ranges that are not write-watched, or lie alone, are
/// left to `writes`.
pub(crate) fn ask_ahead(ranges: &[(usize, usize)]) {
    let mut pieces: Vec<(usize, usize)> = ranges
        .iter()
        .filter(|r| r.0 < r.1)
        .map(|&(start, end)| (start / PAGE, end.div_ceil(PAGE)))
        .collect();
    if pieces.len() < 2 {
        return;
    }
    pieces.sort_unstable();
    let mut j = journal_write();
    let j = &mut *j;
    // The submission's one asking stands ([`ask_once`]): what it does not
    // hold is left to `writes`.
    if j.kept {
        return;
    }
    // View memory the guards hold is left to `writes`, which answers it
    // from the guards ([`known_view`]): the kernel's write watch can only
    // fail there. Asked here with the others, a run holding such a range
    // failed, was asked again by halves down to single ranges, failing
    // each time, and the range then went to `writes` all the same (after
    // triippywhale d0581a55). `GTA6_VIEW_ASK=1` asks as before.
    #[cfg(feature = "diagnostics")]
    let all = pieces.len();
    pieces.retain(|&(first, _)| !known_view(first * PAGE));
    #[cfg(feature = "diagnostics")]
    AHEAD_VIEWS.fetch_add(
        (all - pieces.len()) as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    j.asked += 1;
    j.ahead_asked = j.asked;
    j.ahead.clear();
    let mut i = 0;
    while i < pieces.len() {
        let first = pieces[i].0;
        let mut last = pieces[i].1;
        let mut k = i + 1;
        while k < pieces.len()
            && pieces[k].0 <= last + AHEAD_GAP
            && last.max(pieces[k].1) - first <= AHEAD_MAX
        {
            last = last.max(pieces[k].1);
            k += 1;
        }
        ask_run(j, &pieces[i..k]);
        i = k;
    }
}

/// Since the last frame line: the kernel askings that took a millisecond
/// or more, their microseconds, and the longest asking's. An asking walks
/// page tables, some ten microseconds for most ranges; in run 75 the 2,644
/// askings of a frame took 219 ms in the lines where the pass over the
/// heap's views ran long, 25-50 ms in the others. These numbers say
/// whether a few askings wait for something or all of them are slow.
#[cfg(feature = "diagnostics")]
static SLOW: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

#[cfg(feature = "diagnostics")]
fn slow(us: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    if us >= 1000 {
        SLOW[0].fetch_add(1, Relaxed);
        SLOW[1].fetch_add(us, Relaxed);
    }
    SLOW[2].fetch_max(us, Relaxed);
}

/// Since the last frame line: ranges of view memory the guards hold that a
/// submission's askings ahead ([`ask_ahead`], [`ask_once`]) left out. Each
/// was a kernel asking that failed, or several, before.
#[cfg(feature = "diagnostics")]
pub(crate) static AHEAD_VIEWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// [`SLOW`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn slow_asks() -> [u64; 3] {
    [0, 1, 2].map(|i| SLOW[i].swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// The submission's refreshes are done: `writes` asks the kernel again.
pub(crate) fn ask_ahead_done() {
    let mut j = journal_write();
    if !j.kept {
        j.ahead.clear();
    }
}

/// Whether a submission asks the kernel once, before its first refresh,
/// about every range its lists refresh (`GTA6_ASK_ONCE=1`, the default;
/// `GTA6_ASK_ONCE=0` restores per-range asking).
///
/// A submission's refreshes are done in groups, between the title's own
/// buffer copies (each copy flushes the refreshes recorded before it), and
/// every group asked the kernel again: 2,644 askings a frame, 70 a
/// submission. With the switch the journal answers all of them from one
/// asking made when the submission starts.
///
/// What changes: memory the title's other threads write while the
/// submission is being prepared is seen by the next submission's asking,
/// not by this one's later groups. What this submission's lists read was
/// written before they were submitted, so before the asking. Our own
/// writes into title memory while preparing are told to the journal
/// ([`wrote`]) or end the asking ([`ask_once_end`]).
pub(crate) fn once() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // On by default since run 81 (with card buffers: 375-450 ms a frame
    // against 573-647, the picture unchanged over four minutes);
    // `GTA6_ASK_ONCE=0` asks per range, as before.
    *ON.get_or_init(|| std::env::var_os("GTA6_ASK_ONCE").is_none_or(|v| v != "0"))
}

/// With [`once`]: asks about `ranges` (everything a submission's lists
/// refresh) as [`ask_ahead`] does, and lets that asking stand until
/// [`ask_once_end`].
pub(crate) fn ask_once(ranges: &[(usize, usize)]) {
    if !once() {
        return;
    }
    ask_once_end();
    // Publish before the first kernel call and wait for copies that entered
    // while idle. A copy arriving after publication notes itself under the
    // journal lock, so it cannot be cleared by this asking without a trace.
    let asking = Asking::enter();
    ask_ahead(ranges);
    let mut j = journal_write();
    let j = &mut *j;
    if j.ahead.is_empty() {
        // `ask_ahead` asked nothing (fewer than two ranges).
        j.asked += 1;
        j.ahead_asked = j.asked;
    }
    // `ask_ahead` leaves a range that lies alone to `writes`, which asks
    // once per flush: with one asking for the submission that was every
    // such range asked again at each of its 70 flushes (run 76: 2,300
    // askings a frame with the switch on, as without it). They are asked
    // here, once; what is not write-watched stays with `writes`.
    for &(start, end) in ranges {
        if start >= end {
            continue;
        }
        // View memory the guards hold is not asked about: the asking can
        // only fail there, one failed kernel call for each such copy at
        // every submission, and `writes` answers it from the guards
        // (after triippywhale cc368c7c).
        if known_view(start) {
            #[cfg(feature = "diagnostics")]
            AHEAD_VIEWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            continue;
        }
        let (first, last) = (start / PAGE, end.div_ceil(PAGE));
        if !j.ahead.iter().any(|&(a, b)| a <= first && last <= b) && ask_kernel(j, first, last) {
            j.ahead.push((first, last));
        }
    }
    j.kept = !j.ahead.is_empty();
    if j.kept {
        asking.keep();
    }
}

/// The submission's one asking stands no longer: its refreshes are done,
/// or title memory was written in a way the journal was not told.
pub(crate) fn ask_once_end() {
    let mut j = journal_write();
    if j.kept {
        j.kept = false;
        j.ahead.clear();
    }
    // The published asking no longer stands. A copy that enters after this
    // store is before the next asking's kernel call.
    ASKING_STANDS.store(false, std::sync::atomic::Ordering::Release);
}

/// Records a title copy for a standing asking, or for the asking currently
/// being prepared on another thread. The caller holds the journal's write
/// lock, so a prepared asking cannot clear the copy's write-watch bits in the
/// gap between its kernel calls and publishing `kept`.
fn journal_wrote(j: &mut Journal, at: usize, len: usize, asking: bool) {
    if len == 0 || (!j.kept && !asking) {
        return;
    }
    j.asked += 1;
    let now = j.asked;
    // The asking that stands moves with it: `asked` and `writes` give it as
    // "now", and a page noted written after "now" stays stale for every
    // copy that takes it (copied at `now`, written at `now + 1`): copied
    // again at every refresh, and a reason to settle flights
    // (fxceless/victory-fork#410).
    j.ahead_asked = now;
    for page in at / PAGE..at.saturating_add(len).div_ceil(PAGE) {
        j.written.insert(page, now);
    }
}

/// We wrote title memory `[at, at + len)` while a submission's one asking
/// stands (the title's buffer copies, done at submission): its pages count
/// as written after that asking, so the refreshes that follow copy them.
/// `idle` says the copy entered before an asking was published; such a copy
/// may skip the lock when none stands, because a new asking waits for it.
pub(crate) fn wrote(at: usize, len: usize, idle: bool) {
    if len == 0 {
        return;
    }
    if idle && !ASKING_STANDS.load(std::sync::atomic::Ordering::Acquire) {
        #[cfg(feature = "diagnostics")]
        if wrote_fast() {
            WROTE_FAST[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    }
    #[cfg(feature = "diagnostics")]
    if wrote_fast() && idle {
        WROTE_FAST[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let mut j = journal_write();
    let asking = ASKING_STANDS.load(std::sync::atomic::Ordering::Acquire);
    journal_wrote(&mut j, at, len, asking);
}

/// We wrote the 64 KiB page numbered `page` of title memory through a
/// view of our own (`crate::inplace::write_own`): no guard was opened and
/// no kernel write-watch bit set, so the journal is told here. The page,
/// and the same physical page at its other title addresses (`others`,
/// page numbers), count as written at a new asking, which every host copy
/// that holds them takes at its next refresh. Returns the asking that had
/// last found `page` written (0: never) and the new one, for the copy
/// that wrote to note itself current.
pub(crate) fn wrote_own(page: usize, others: &[usize]) -> (u64, u64) {
    let mut j = journal_write();
    let j = &mut *j;
    j.asked += 1;
    let now = j.asked;
    // As in [`wrote`]: an asking that stands for a submission, or for a
    // flush, moves with it, or a copy taking the page at the standing
    // asking would find it written "later" at every refresh.
    if j.kept || !j.ahead.is_empty() {
        j.ahead_asked = now;
    }
    let before = j.written.insert(page, now).unwrap_or(0);
    for &other in others {
        if other != page {
            j.written.insert(other, now);
        }
    }
    (before, now)
}

/// One kernel asking for `pieces` (page ranges in order); by halves if it
/// fails, as a run across two reservations or into memory that is not
/// write-watched does. A piece alone is left to [`writes`].
fn ask_run(j: &mut Journal, pieces: &[(usize, usize)]) {
    if pieces.len() < 2 {
        return;
    }
    let first = pieces[0].0;
    let last = pieces.iter().map(|p| p.1).max().unwrap_or(first);
    if ask_kernel(j, first, last) {
        j.ahead.push((first, last));
        return;
    }
    let (a, b) = pieces.split_at(pieces.len() / 2);
    ask_run(j, a);
    ask_run(j, b);
}

/// Asks the kernel for the written pages of pages `[first, last)` and notes
/// them in the journal under the ahead asking; false (and nothing changed)
/// if the range is not write-watched memory of one reservation.
fn ask_kernel(j: &mut Journal, first: usize, last: usize) -> bool {
    use windows_sys::Win32::System::Memory::GetWriteWatch;
    const WRITE_WATCH_FLAG_RESET: u32 = 1;
    let mut count = (last - first) * PAGE / KERNEL_PAGE;
    j.found.resize(count.max(j.found.len()), 0);
    let mut granularity = 0;
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    // SAFETY: the answer buffer holds `count` entries.
    let failed = unsafe {
        GetWriteWatch(
            WRITE_WATCH_FLAG_RESET,
            (first * PAGE) as *const _,
            (last - first) * PAGE,
            j.found.as_mut_ptr().cast(),
            &mut count,
            &mut granularity,
        )
    } != 0;
    if failed {
        return false;
    }
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::Watches, 1);
        add(C::WatchUs, started.elapsed().as_micros() as u64);
        slow(started.elapsed().as_micros() as u64);
        if crate::shadow::refresh_split() {
            note_cost(
                &AHEAD_SIZE_COST,
                last - first,
                started.elapsed().as_micros() as u64,
            );
        }
    }
    let now = j.ahead_asked;
    for k in 0..count {
        let page = j.found[k] / PAGE;
        j.written.insert(page, now);
    }
    true
}

/// The journal's answer when `[first, last)` lies in one standing ahead
/// range. The caller holds either kind of journal lock.
fn ahead_answer(j: &Journal, first: usize, last: usize) -> Option<(u64, Vec<(usize, u64)>)> {
    j.ahead
        .iter()
        .any(|&(a, b)| a <= first && last <= b)
        .then(|| {
            (
                j.ahead_asked,
                j.written
                    .range(first..last)
                    .map(|(&p, &w)| (p, w))
                    .collect(),
            )
        })
}

/// What [`writes`] would say of `[start, end)` from the journal alone, if
/// the range lies in one asked ahead ([`ask_ahead`], [`ask_once`]): the
/// pages written since tracking began and the asking that last found each
/// written, with the number of the asking that stands (as [`writes`] gives
/// it). `None` if the kernel would have to be asked.
pub(crate) fn asked(start: usize, end: usize) -> Option<(u64, Vec<(usize, u64)>)> {
    let (first, last) = (start / PAGE, end.div_ceil(PAGE));
    if shared_reads() {
        #[cfg(feature = "diagnostics")]
        JOURNAL_READS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let j = journal_read();
        let answer = ahead_answer(&j, first, last);
        #[cfg(feature = "diagnostics")]
        if answer.is_some() {
            JOURNAL_READS[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return answer;
    }
    let j = journal_write();
    ahead_answer(&j, first, last)
}

/// The pages of `[start, end)` (whole pages) as last written, for pages
/// written since tracking began: `(page number, asking)` in page order, and
/// this asking's number, which is higher than any in the list but those the
/// kernel just reported. `None` if the memory is not write-watched (nor,
/// with `guarded`, view memory, which is then guarded).
pub(crate) fn writes(start: usize, end: usize, guarded: bool) -> Option<(u64, Vec<(usize, u64)>)> {
    use windows_sys::Win32::System::Memory::GetWriteWatch;
    const WRITE_WATCH_FLAG_RESET: u32 = 1;
    let (first, last) = (start / PAGE, end.div_ceil(PAGE));
    if shared_reads() {
        #[cfg(feature = "diagnostics")]
        JOURNAL_READS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let j = journal_read();
        if let Some(answer) = ahead_answer(&j, first, last) {
            #[cfg(feature = "diagnostics")]
            JOURNAL_READS[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Some(answer);
        }
        // The read guard is gone before the upgrade. A standing asking may
        // have been installed meanwhile, so the fast path is checked again
        // under the write lock rather than making a redundant kernel call.
    }
    let mut j = journal_write();
    let j = &mut *j;
    // Asked ahead with the submission's other ranges: the journal has it.
    if let Some(answer) = ahead_answer(j, first, last) {
        #[cfg(feature = "diagnostics")]
        if shared_reads() {
            JOURNAL_READS[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return Some(answer);
    }
    let mut count = (last - first) * PAGE / KERNEL_PAGE;
    j.found.resize(count.max(j.found.len()), 0);
    let mut granularity = 0;
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    // View memory the guards already hold cannot be write-watched: the
    // kernel asking would only fail. Copies of it are flushed many times a
    // frame, each time paying that failed call before the guards answer.
    let known_view = guarded && known_view(first * PAGE);
    #[cfg(feature = "diagnostics")]
    let asking_frame = crate::frame::current();
    // Diagnostics: of the askings that really reach the kernel here, how many
    // ask again about a window already asked in this frame, and which asking
    // reset that window last. Nothing changes for the copy, and with
    // `GTA6_REFRESH_SPLIT=1` off this is one atomic read on a path that is about
    // to call the kernel.
    #[cfg(feature = "diagnostics")]
    let reset_since = if crate::shadow::refresh_split() && !known_view {
        note_asking(j, asking_frame, first, last);
        reset_covering(j, first, last)
    } else {
        None
    };
    // SAFETY: the answer buffer holds `count` entries.
    let failed = known_view
        || unsafe {
            GetWriteWatch(
                WRITE_WATCH_FLAG_RESET,
                (first * PAGE) as *const _,
                (last - first) * PAGE,
                j.found.as_mut_ptr().cast(),
                &mut count,
                &mut granularity,
            )
        } != 0;
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        if known_view {
            crate::copystat::C::WatchKnownView
        } else {
            crate::copystat::C::WatchFailed
        },
        failed as u64,
    );
    #[cfg(feature = "diagnostics")]
    if failed && !known_view && guarded {
        failed_asking(first * PAGE, last * PAGE);
    }
    let guarded = if failed {
        count = 0;
        if !guarded {
            return None;
        }
        #[cfg(feature = "diagnostics")]
        let guarding = std::time::Instant::now();
        let written = guard(first * PAGE, last * PAGE);
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(
            crate::copystat::C::GuardUs,
            guarding.elapsed().as_micros() as u64,
        );
        written?
    } else {
        Vec::new()
    };
    // Diagnostics, on the calls that answered: what the kernel charged for the
    // window it walked, and what a skip of a repeat asking would have left the
    // copy unseen. `started` has not been read since the call, so the price here
    // is the call's, and the pages below are the ones this call found.
    #[cfg(feature = "diagnostics")]
    if !failed && crate::shadow::refresh_split() {
        use std::sync::atomic::Ordering::Relaxed;
        note_cost(
            &ASK_SIZE_COST,
            last - first,
            started.elapsed().as_micros() as u64,
        );
        if let Some(since) = reset_since {
            let mut missed = 0usize;
            for &at in &j.found[..count] {
                if j.written.get(&(at / PAGE)).copied().unwrap_or(0) < since {
                    missed += 1;
                }
            }
            REPEAT_LOSS[0].fetch_add(1, Relaxed);
            REPEAT_LOSS[1].fetch_add(missed as u64, Relaxed);
            REPEAT_LOSS[2].fetch_add(u64::from(missed == 0), Relaxed);
            REPEAT_LOSS[3].fetch_add(count as u64, Relaxed);
        }
    }
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::Watches, 1);
        add(C::WatchUs, started.elapsed().as_micros() as u64);
        slow(started.elapsed().as_micros() as u64);
    }
    j.asked += 1;
    let now = j.asked;
    // Diagnostics: this call cleared the window's bits, so `now` is the asking a
    // repeat of this window in the frame would have to be answered from.
    #[cfg(feature = "diagnostics")]
    if !failed && crate::shadow::refresh_split() {
        note_reset(j, asking_frame, first, last, now);
    }
    let pages = j.found[..count].iter().map(|&at| at / PAGE).chain(guarded);
    for page in pages.collect::<Vec<_>>() {
        j.written.insert(page, now);
    }
    Some((
        now,
        j.written
            .range(first..last)
            .map(|(&p, &w)| (p, w))
            .collect(),
    ))
}

/// Diagnostics: one in 2,048 of the askings the kernel's write watch
/// refused for memory the guards did not know (some 200 a frame in the
/// first rooms, each followed by a question to Windows about the memory):
/// what the memory is and what the guards hold of its first block.
#[cfg(feature = "diagnostics")]
fn failed_asking(start: usize, end: usize) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if !N
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .is_multiple_of(2048)
    {
        return;
    }
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery(start as *const _, &mut info, size_of_val(&info)) };
    let (protected, clean, absent, viewed, aliased) = {
        let g = guards();
        let b = start / BLOCK;
        (
            g.protected.contains(&b),
            g.clean.contains(&b),
            g.absent.contains(&b),
            g.viewed.contains(&b),
            g.aliased.contains(&b),
        )
    };
    tracing::info!(
        "a failed write-watch asking (one in 2048): {start:#x}+{:#x}; Windows says (answered {n}): base {:#x} region {:#x} state {:#x} type {:#x} protect {:#x} allocation protect {:#x}; \
         the guards of its first block: protected {protected} clean {clean} absent {absent} viewed {viewed} aliased {aliased}; is a view: {}",
        end - start,
        info.BaseAddress as usize,
        info.RegionSize,
        info.State,
        info.Type,
        info.Protect,
        info.AllocationProtect,
        is_view(start, end)
    );
}

impl Tracked {
    /// Takes changed pages of `[from, to)`, cut to the tracked range. A
    /// partial page stays changed so a later take can read its other bytes.
    pub(crate) fn take(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let (from, to) = (from.max(self.start), to.min(self.end));
        if from >= to {
            return Vec::new();
        }
        let Some((_, pages)) = writes(from, to, true) else {
            return Vec::new();
        };
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for (page, write) in pages {
            if seen.get(&page).is_some_and(|&last| last >= write) {
                continue;
            }
            let (start, end) = ((page * PAGE).max(from), ((page + 1) * PAGE).min(to));
            if start >= end {
                continue;
            }
            // Keep partial pages dirty: the caller has not taken the rest.
            if (page * PAGE).max(self.start) >= from && ((page + 1) * PAGE).min(self.end) <= to {
                seen.insert(page, write);
            }
            match ranges.last_mut() {
                Some((_, last)) if *last == start => *last = end,
                _ => ranges.push((start, end)),
            }
        }
        ranges
    }
}

/// Guarded blocks of view memory.
const BLOCK: usize = PAGE;

/// Whether the block holding `start` is view memory the guards already
/// hold (read-only by our hand, or noted absent): asking the kernel's write
/// watch about it can only fail. `GTA6_VIEW_ASK=1` (or
/// `GTA6_GUARD_ASK=1`) asks the kernel anyway, as before.
fn known_view(start: usize) -> bool {
    static ASK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let ask = *ASK.get_or_init(|| {
        ["GTA6_VIEW_ASK", "GTA6_GUARD_ASK"]
            .iter()
            .any(|n| std::env::var_os(n).is_some_and(|v| v == "1"))
    });
    if ask {
        return false;
    }
    let g = guards();
    let first = start / BLOCK;
    g.protected.contains(&first)
        || g.absent.contains(&first)
        || (view_known() && g.viewed.contains(&first))
}

struct Guards {
    /// Blocks we made read-only.
    protected: BTreeSet<usize>,
    /// Of those, the ones not written since a copy took them.
    clean: BTreeSet<usize>,
    /// Blocks already copied as zeros. While they remain wholly uncommitted,
    /// the copy can skip hundreds of MB of failing kernel reads per world frame.
    absent: BTreeSet<usize>,
    /// Blocks whose physical page was guarded together with its other views
    /// (those views' blocks are in it too): a write to one opens them all.
    /// A write range can be huge (`fread`), so only these are looked up.
    aliased: BTreeSet<usize>,
    /// With [`view_known`]: blocks made read-only at least once since the
    /// runtime last mapped or unmapped them. They are view memory whether
    /// their guard stands now or a write has opened it.
    viewed: BTreeSet<usize>,
}

/// Whether a block once guarded stays known as view memory while its
/// guard is open (`GTA6_VIEW_KNOWN=1`; off by default).
///
/// A range whose first block the title wrote since the last check has
/// that block neither read-only nor noted absent, so nothing says it is a
/// view: the kernel's write watch is asked and fails, and then Windows is
/// asked what the memory is (`is_view`), a walk of the page tables to the
/// end of the pages that share the first one's state. In runs 222 and 225
/// that was 338-450 failed askings a frame and 6.5-7.8 ms a frame of the
/// submitting thread in `VirtualQuery`. With the switch the block is
/// remembered from the time it was first made read-only until the runtime
/// maps or unmaps it ([`title_memory_remapped`]).
///
/// `GTA6_VIEW_KNOWN=alt`: twenty seconds with, twenty without, in turn,
/// each change said in the log, for measuring it in one scene. (Blocks
/// noted in one phase are forgotten at a remapping in either.)
fn view_known() -> bool {
    /// 0 off, 1 on, 2 in turn.
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    match *MODE.get_or_init(|| match std::env::var("GTA6_VIEW_KNOWN").as_deref() {
        Ok("1") => 1,
        Ok("alt") => 2,
        _ => 0,
    }) {
        0 => false,
        1 => true,
        _ => {
            static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let on = (EPOCH
                .get_or_init(std::time::Instant::now)
                .elapsed()
                .as_secs()
                / 20)
                % 2
                == 1;
            static LAST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
            if LAST.swap(u8::from(on), std::sync::atomic::Ordering::Relaxed) != u8::from(on) {
                tracing::info!(
                    "view memory stays known while its guard is open from now (GTA6_VIEW_KNOWN=alt): {}",
                    if on { "ON" } else { "off, as usual" }
                );
            }
            on
        }
    }
}

static GUARDS: Mutex<Guards> = Mutex::new(Guards {
    protected: BTreeSet::new(),
    clean: BTreeSet::new(),
    absent: BTreeSet::new(),
    aliased: BTreeSet::new(),
    viewed: BTreeSet::new(),
});

fn guards() -> std::sync::MutexGuard<'static, Guards> {
    GUARDS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the block `page` is read-only by our hand and unwritten since a
/// copy took it (diagnostics of `GTA6_BACK_OWN_CHECK`).
pub(crate) fn clean(page: usize) -> bool {
    guards().clean.contains(&page)
}

/// For view memory: the pages of `[start, end)`'s blocks written since
/// they were last guarded (all of a block's pages), guarding them again
/// before the caller copies them. `None` if the memory is not a view.
fn guard(start: usize, end: usize) -> Option<Vec<usize>> {
    // A range whose first block the guards hold already (read-only by our
    // hand, or noted absent) is a view: no question to Windows. The
    // question walks the page tables to the end of the pages that share the
    // first one's state, and a guarded view is one long run of read-only
    // pages: 0.6 ms for the title's 174 MB heap, 16 times a frame, and most
    // of the 68 ms a frame of "guards" (run 58).
    // `GTA6_GUARD_ASK=1` asks every time, as before.
    static ASK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let known = !*ASK.get_or_init(|| std::env::var_os("GTA6_GUARD_ASK").is_some_and(|v| v == "1"))
        && {
            let g = guards();
            let first = start / BLOCK;
            g.protected.contains(&first)
                || g.absent.contains(&first)
                || (view_known() && g.viewed.contains(&first))
        };
    if !known && !is_view(start, end) {
        return None;
    }
    install();
    let mut g = guards();
    let mut written = Vec::new();
    let mut run: Option<usize> = None;
    let (first, last) = (start / BLOCK, end.div_ceil(BLOCK));
    // The range's clean blocks, in order: read off the set in one pass,
    // not looked up one block at a time. A frame asks about some 10 GB of
    // view memory, 150,000 blocks, nearly all clean: the lookups were most
    // of the 60-90 ms a frame of "guards" (run 54). What the loop adds to
    // the set meanwhile is the block it stands at or ones before it.
    let clean: Vec<usize> = g.clean.range(first..last).copied().collect();
    if clean.len() == last - first {
        // Nothing written, mapped or new since the range was last taken.
        return Some(written);
    }
    let mut next_clean = 0;
    let mut uncommitted_until = first;
    for block in first..=last {
        while next_clean < clean.len() && clean[next_clean] < block {
            next_clean += 1;
        }
        let is_clean = next_clean < clean.len() && clean[next_clean] == block;
        let mut open = block < last && !is_clean;
        if open && g.absent.contains(&block) {
            // Ordinary commits need no runtime mapping notification. Reuse
            // this asking's query for the following blocks in the same region.
            if block >= uncommitted_until {
                uncommitted_until = uncommitted_end(block);
            }
            open = block >= uncommitted_until;
            if open {
                g.absent.remove(&block);
            }
        }
        if open {
            written.extend(block * BLOCK / PAGE..(block + 1) * BLOCK / PAGE);
            if g.protected.contains(&block) {
                // Written through the runtime, still read-only.
                g.clean.insert(block);
            } else {
                run.get_or_insert(block);
                continue;
            }
        }
        if let Some(from) = run.take() {
            protect(&mut g, from, block);
        }
    }
    Some(written)
}

/// Whether `[start, end)` is view memory. The title's views lie in
/// placeholders, mapped and unmapped block by block as it streams, so a
/// range can begin in a block that is not mapped right now: the first
/// pages of the range that are there decide. A range with nothing there
/// counts as a view (its blocks are noted absent, and looked at again when
/// the runtime maps them).
///
/// Looking at the first address only took such a range for "not a view":
/// its copy was marked not watched for good and copied whole at every
/// refresh, around its unmapped pages (run 54: 300 such ranges, 570 MB
/// copied a frame for them, 255 copies a frame reading around holes).
/// `GTA6_GUARD_HOLES=0` looks at the first address only, as before.
fn is_view(start: usize, end: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery,
    };
    static HOLES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let holes =
        *HOLES.get_or_init(|| std::env::var_os("GTA6_GUARD_HOLES").is_none_or(|v| v != "0"));
    let mut at = start;
    loop {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
        if n == 0 {
            return false;
        }
        if info.Type == MEM_MAPPED {
            return true;
        }
        // Committed memory that is no view (the title's heaps, ours), or
        // the answer as it was before.
        if info.State == MEM_COMMIT || !holes {
            return false;
        }
        // A hole (a placeholder, or free): on to what follows it.
        let next = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if next <= at || next >= end {
            return true;
        }
        at = next;
    }
}

/// Makes blocks `[from, to)` read-only and notes them guarded and clean;
/// block by block if they span views, leaving out any that fail, and
/// noting those not committed (unmapped) absent. The same physical pages
/// at every other view of them are made read-only too: a write through
/// one of those is this memory written, and only a fault can say so.
/// `GTA6_VIEW_GUARD=0` leaves the other views as they are, as before.
fn protect(g: &mut Guards, from: usize, to: usize) {
    protect_here(g, from, to);
    if !view_guard() {
        return;
    }
    for (base, bytes) in
        crate::inplace::views_between(from.saturating_mul(BLOCK), to.saturating_mul(BLOCK))
    {
        let first = (base / BLOCK).max(from);
        let last = (base.saturating_add(bytes).div_ceil(BLOCK)).min(to);
        for block in first..last {
            let shown = crate::inplace::pages_of(block * BLOCK);
            // One view (nothing else to guard), or the page the title shows
            // wherever it has nothing (thousands of views): each view of
            // that one is guarded by itself.
            if shown.len() < 2 || shown.len() > MANY_VIEWS {
                continue;
            }
            #[cfg(feature = "diagnostics")]
            ALIASES[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            for alias in shown {
                let alias = alias / BLOCK;
                g.aliased.insert(alias);
                if alias != block {
                    protect_alias(g, alias);
                }
            }
        }
    }
}

/// Views of one page past which its views are not guarded together.
pub(crate) const MANY_VIEWS: usize = 64;

/// Whether all the views of a guarded page are guarded together
/// (`GTA6_VIEW_GUARD`).
fn view_guard() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_VIEW_GUARD").is_none_or(|v| v != "0"))
}

/// Diagnostics: blocks guarded together with their other views, blocks
/// opened because another view of theirs was written, and blocks opened
/// because a view of theirs was mapped; since the start.
#[cfg(feature = "diagnostics")]
pub(crate) static ALIASES: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Makes `block` read-only: another view of pages a copy has just taken
/// through its own view, so that a write through this one faults too. It is
/// not noted clean. The copies of title memory at this view have not taken
/// the pages: noted clean, the block would not be reported written at their
/// next check and they would keep the bytes from before the write (`guard`
/// reports a block that is read-only and not clean as written, then notes it
/// clean). A block that is clean stays so: had the pages been written since
/// its copies took them, `open` would have opened it.
fn protect_alias(g: &mut Guards, block: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_READONLY, VirtualProtect};
    if g.protected.contains(&block) {
        return;
    }
    let mut old = 0;
    // SAFETY: title view memory; only its protection changes.
    if unsafe { VirtualProtect((block * BLOCK) as *const _, BLOCK, PAGE_READONLY, &mut old) } != 0 {
        g.protected.insert(block);
        if view_known() {
            g.viewed.insert(block);
        }
    }
}

/// [`protect`] for one range, without the other views of its pages.
fn protect_here(g: &mut Guards, from: usize, to: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_READONLY, VirtualProtect};
    let set = |from: usize, to: usize| {
        let mut old = 0;
        // SAFETY: title view memory; only its protection changes.
        unsafe {
            VirtualProtect(
                (from * BLOCK) as *const _,
                (to - from) * BLOCK,
                PAGE_READONLY,
                &mut old,
            ) != 0
        }
    };
    let note = |g: &mut Guards, from: usize, to: usize| {
        g.protected.extend(from..to);
        g.clean.extend(from..to);
        if view_known() {
            g.viewed.extend(from..to);
        }
    };
    if set(from, to) {
        note(g, from, to);
        return;
    }
    for block in from..to {
        if set(block, block + 1) {
            note(g, block, block + 1);
        } else {
            #[cfg(feature = "diagnostics")]
            let error = std::io::Error::last_os_error();
            if block < uncommitted_end(block) {
                g.absent.insert(block);
            } else {
                // Diagnostics: a committed block that will not be made
                // read-only is reported written at every asking and never
                // known to the guards (one in 1,024 said).
                #[cfg(feature = "diagnostics")]
                {
                    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                        .is_multiple_of(1024)
                    {
                        tracing::info!(
                            "a block of title memory could not be made read-only (one in 1024): {:#x}: {error}",
                            block * BLOCK
                        );
                    }
                }
            }
        }
    }
}

/// The end (exclusive) of the whole uncommitted blocks starting at `block`.
fn uncommitted_end(block: usize) -> usize {
    use windows_sys::Win32::System::Memory::{
        MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, VirtualQuery,
    };
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery((block * BLOCK) as *const _, &mut info, size_of_val(&info)) };
    if n != 0 && matches!(info.State, MEM_RESERVE | MEM_FREE) {
        (info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK
    } else {
        block
    }
}

/// Gives write access back to the guarded blocks of `[start, end)` and
/// notes them written; true if any was guarded. The same physical pages at
/// every other view of them are opened too: the write that faulted (or is
/// ours, `crate::host::copy_mapped`) goes through one view, and every
/// guard over the pages must copy them again.
fn open(g: &mut Guards, start: usize, end: usize) -> bool {
    let any = open_here(g, start, end);
    if start >= end || g.aliased.is_empty() {
        return any;
    }
    let aliased: Vec<usize> = g
        .aliased
        .range(start / BLOCK..end.div_ceil(BLOCK))
        .copied()
        .collect();
    for block in aliased {
        g.aliased.remove(&block);
        for alias in crate::inplace::pages_of(block * BLOCK) {
            if alias / BLOCK != block && open_here(g, alias, alias.saturating_add(BLOCK)) {
                #[cfg(feature = "diagnostics")]
                ALIASES[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            g.aliased.remove(&(alias / BLOCK));
        }
    }
    any
}

/// [`open`] for one range, without the other views of its pages.
fn open_here(g: &mut Guards, start: usize, end: usize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let blocks: Vec<usize> = g
        .protected
        .range(start / BLOCK..end.div_ceil(BLOCK))
        .copied()
        .collect();
    for &block in &blocks {
        g.protected.remove(&block);
        g.clean.remove(&block);
        let mut old = 0;
        // SAFETY: a block we made read-only.
        unsafe { VirtualProtect((block * BLOCK) as *const _, BLOCK, PAGE_READWRITE, &mut old) };
    }
    !blocks.is_empty()
}

/// Before our own write into title memory `[at, at + len)` through the
/// kernel (which does not fault into our handler): opens its guarded blocks.
/// The runtime calls it (as `kernel_will_write`) before the title's kernel
/// reads into its own memory.
pub fn writing(at: usize, len: usize) {
    // The length is the title's (`fread`'s size times count, saturated).
    open(&mut guards(), at, at.saturating_add(len));
    // A placed texture there changes with no descriptor written.
    crate::descriptor::host::remapped(at, len);
}

/// What `GTA6_PAGE_WRITES` asks to be done with a write the guards do
/// not see once its bytes are there ([`title_memory_written`]), as bits:
/// 1, the guarded blocks under it are opened and count as written (host
/// copies of buffers and textures read through tables take them again);
/// 2, the placed textures picked by index that lie under it are due again;
/// 4, both also for reads to plain addresses when they have finished.
/// Unset or `guards`: bit 1 alone. `0`: nothing, counted only (the default
/// until run 199). `1`: bits 1 and 2. `slots`: bit 2 alone. `all`:
/// everything.
/// (Bit 1 by default: in every run 10,000 to 50,000 guarded blocks of host
/// copies lay under such writes and kept the bytes from before; runs 197
/// and 198 opened them, 9,766 and 10,796 blocks, with nothing worse for
/// it. Bit 2 makes texture slots due and is the one that flooded the
/// queue in an earlier form: still asked for by name.)
pub(crate) fn page_writes() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(
        || match std::env::var("GTA6_PAGE_WRITES").as_deref().map(str::trim) {
            Ok("0") => 0,
            Ok("1") => 3,
            Ok("slots") => 2,
            Ok("all") => 7,
            _ => 1,
        },
    )
}

/// Since the start: writes into physical pages through the runtime's own
/// views that landed at addresses the title has mapped (one for each run
/// of addresses); their bytes; guarded blocks that lay under them (host
/// copies that would otherwise keep the bytes from before); reads to
/// plain addresses that finished.
pub(crate) static WRITTEN: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// The bytes of a write the guards do not see are there: title memory
/// `[at, at + len)`. `pages`: DirectStorage wrote them into physical pages
/// through a view of the runtime's own, and this is an address where the
/// title has those pages mapped (no title address faulted, nothing was
/// mapped or unmapped; the shortcut this file's header names). Otherwise a
/// read to a plain address has finished, of which [`writing`] was told
/// before it began.
///
/// Upstream's c75fdba does the same for its trackers (its `Writing` marks
/// the pages once more when dropped; page destinations are reported at
/// each address showing them). Here it is counted always and acted on as
/// [`page_writes`] says. Called without the runtime's page-table lock;
/// takes the guards' lock, then, alone, the lock of the ranges kept for
/// the texture pass.
pub fn title_memory_written(at: usize, len: usize, pages: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if len == 0 {
        return;
    }
    let mode = page_writes();
    let end = at.saturating_add(len);
    if pages {
        WRITTEN[0].fetch_add(1, Relaxed);
        WRITTEN[1].fetch_add(len as u64, Relaxed);
    } else {
        WRITTEN[3].fetch_add(1, Relaxed);
        if mode & 4 == 0 {
            return;
        }
    }
    {
        let mut g = guards();
        let guarded = g.protected.range(at / BLOCK..end.div_ceil(BLOCK)).count() as u64;
        if pages {
            WRITTEN[2].fetch_add(guarded, Relaxed);
        }
        if mode & 1 != 0 && guarded != 0 {
            open(&mut g, at, end);
        }
    }
    // A placed texture there changed with no descriptor written.
    crate::descriptor::host::page_written(at, len);
}

/// The runtime mapped a view of the physical bytes `[offset, offset + len)`
/// of `section` (`crate::inplace::title_memory_view`): the view is
/// writable, so the same bytes guarded at another view must be checked
/// again — and are, the pages noted written, which also has the next check
/// guard the new view (`protect`).
pub(crate) fn views_mapped(section: usize, offset: u64, len: usize) {
    if !view_guard() {
        return;
    }
    let ranges = crate::inplace::views_of_section(section, offset, len);
    if ranges.is_empty() {
        return;
    }
    let mut g = guards();
    for &(at, n) in &ranges {
        if open_here(&mut g, at, at.saturating_add(n)) {
            #[cfg(feature = "diagnostics")]
            ALIASES[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Held shared by a read of title memory in place, and alone by the runtime
/// while it changes what title memory shows.
///
/// The runtime does not change a mapping in one step. To unmap one page of
/// a view it unmaps the whole view and maps what stays again
/// (`xmem.rs` `unmap`), and a view it maps is a reservation until the next
/// call commits it (`map`, then `commit`). For that moment pages the title
/// never gave up are "reserved, never committed", and a thread reading
/// them in place takes an access violation: run 71 in `Layout::detile`,
/// run 74 in the hash before it, both under `Staging::refresh_now`, which
/// had asked whether the texture was all mapped and been told yes. Asking
/// cannot help; not changing the mapping while such a read is under way
/// does.
static MAPPING: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// What the runtime holds while it changes what title memory shows
/// ([`title_memory_remapping`]).
pub struct Remapping(
    #[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>,
    std::time::Instant,
);

impl Drop for Remapping {
    fn drop(&mut self) {
        // From asking for the lock until it is let go (the frame log).
        crate::framelog::add(
            crate::framelog::T::RemapUs,
            self.1.elapsed().as_micros() as u64,
        );
    }
}

/// The runtime is about to map, unmap or move physical pages of title
/// memory: until what it returns is dropped, no read of title memory in
/// place is under way and none begins ([`title_memory_reading`]). Taken
/// around the whole change, the unmapping and the mapping again.
pub fn title_memory_remapping() -> Remapping {
    let asked = std::time::Instant::now();
    let held = MAPPING.write().unwrap_or_else(|e| e.into_inner());
    crate::framelog::add(crate::framelog::T::Remaps, 1);
    crate::framelog::add(
        crate::framelog::T::RemapWaitUs,
        asked.elapsed().as_micros() as u64,
    );
    Remapping(held, asked)
}

/// What a read of title memory in place holds ([`title_memory_reading`]).
pub struct Reading(#[allow(dead_code)] std::sync::RwLockReadGuard<'static, ()>);

/// For reading title memory in place: until what it returns is dropped,
/// the runtime changes no mapping, so memory found mapped stays mapped.
/// Not to be taken twice by one thread, nor held across anything that
/// maps title memory.
pub fn title_memory_reading() -> Reading {
    // Whether a frame's own readers stall behind a remap. The writer totals
    // say writers never queue; they say nothing about this side, and this side
    // is what a submission waits on. Two instants, ~5 ns, on a path that is
    // already taking a lock.
    let asked = std::time::Instant::now();
    let guard = MAPPING.read().unwrap_or_else(|e| e.into_inner());
    let waited = asked.elapsed().as_micros() as u64;
    crate::framelog::add(crate::framelog::T::ReadWaits, 1);
    if waited > 0 {
        crate::framelog::add(crate::framelog::T::ReadStalls, 1);
        crate::framelog::add(crate::framelog::T::ReadWaitUs, waited);
    }
    Reading(guard)
}

/// [`title_memory_reading`] if it can be had at once: `None` while the
/// runtime changes a mapping (or waits to), for a caller that has another
/// way to read and would rather not wait.
pub fn title_memory_reading_now() -> Option<Reading> {
    match MAPPING.try_read() {
        Ok(guard) => Some(Reading(guard)),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(Reading(e.into_inner())),
        // Turned away by a remap in progress: this reader takes the slower way
        // instead of waiting. How often that happens is part of the price of
        // remapping, so it is counted.
        Err(std::sync::TryLockError::WouldBlock) => {
            crate::framelog::add(crate::framelog::T::ReadTurned, 1);
            None
        }
    }
}

/// The runtime mapped or unmapped title memory `[at, at + len)`: what it
/// shows is new and read-write, so it is no longer guarded (nor known
/// unmapped).
pub fn title_memory_remapped(at: usize, len: usize) {
    // A placed texture there arrives, goes or changes with no descriptor
    // written.
    crate::descriptor::host::remapped(at, len);
    // The views the runtime told us of there are no longer what it shows.
    crate::inplace::views_gone(at, len);
    // And nothing stays in place over it.
    crate::inplace::title_memory_freeing(at, len);
    let mut g = guards();
    let range = at / BLOCK..at.saturating_add(len).div_ceil(BLOCK);
    let absent: Vec<usize> = g.absent.range(range.clone()).copied().collect();
    for block in absent {
        g.absent.remove(&block);
    }
    let blocks: Vec<usize> = g.protected.range(range).copied().collect();
    for block in blocks {
        g.protected.remove(&block);
        g.clean.remove(&block);
    }
    let aliased: Vec<usize> = g
        .aliased
        .range(at / BLOCK..at.saturating_add(len).div_ceil(BLOCK))
        .copied()
        .collect();
    for block in aliased {
        g.aliased.remove(&block);
    }
    if view_known() {
        // The runtime calls this for two things only (`xmem`: `map` and
        // `unmap`): a range it has just mapped a section's pages into,
        // and a view it is about to make a placeholder again. Either way
        // what stands there is view memory or a hole in it, which is what
        // `is_view` would answer for a range that begins there; and the
        // write watch's asking can only fail there. The title remaps some
        // 83 times a frame, and each time the blocks were forgotten, so
        // that the next asking about each range went to the kernel twice
        // (run 235: 266 to 565 failed askings a frame with the blocks
        // remembered from their guards alone, no fewer than without).
        g.viewed
            .extend(at / BLOCK..at.saturating_add(len).div_ceil(BLOCK));
        return;
    }
    // What the range shows is new: no longer known to be a view.
    let viewed: Vec<usize> = g
        .viewed
        .range(at / BLOCK..at.saturating_add(len).div_ceil(BLOCK))
        .copied()
        .collect();
    for block in viewed {
        g.viewed.remove(&block);
    }
}

/// Registers the handler that takes writes to guarded blocks, once, ahead
/// of the crash reporter's.
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
        EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_write(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        const WRITE: usize = 1;
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS
            || r.NumberParameters < 2
            || r.ExceptionInformation[0] != WRITE
        {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let at = r.ExceptionInformation[1];
        // Held across both checks: another thread may have opened the block
        // since this one faulted, and a copy may have guarded it again since
        // (then it is ours again, not read-only for some other reason).
        let mut g = guards();
        if open(&mut g, at, at + 1) {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::GuardFaults, 1);
            crate::framelog::add(crate::framelog::T::GuardFaults, 1);
            return EXCEPTION_CONTINUE_EXECUTION;
        }
        if writable(at) {
            EXCEPTION_CONTINUE_EXECUTION
        } else {
            EXCEPTION_CONTINUE_SEARCH
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler only touches our guard state and protections.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_write));
    });
}

/// Whether `at` is committed read-write memory now.
fn writable(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery,
    };
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
    n != 0 && info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
    };
    const MEM_WRITE_WATCH: u32 = 0x20_0000;

    #[test]
    fn ahead_answer_keeps_the_standing_asking_and_page_order() {
        let j = test_journal(
            9,
            BTreeMap::from([(12, 4), (14, 9), (20, 3)]),
            vec![(10, 16)],
            8,
            true,
        );
        assert_eq!(ahead_answer(&j, 11, 15), Some((8, vec![(12, 4), (14, 9)])));
        assert_eq!(ahead_answer(&j, 10, 16), Some((8, vec![(12, 4), (14, 9)])));
        assert_eq!(ahead_answer(&j, 9, 15), None);
        assert_eq!(ahead_answer(&j, 11, 17), None);
    }

    #[test]
    fn an_asking_waits_for_a_copy_that_entered_while_idle() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        let asking = AtomicBool::new(false);
        let copying = AtomicUsize::new(0);
        assert!(copy_enter(&asking, &copying));
        let done = Arc::new(AtomicBool::new(false));
        let finished = done.clone();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                asking_enter(&asking, &copying);
                finished.store(true, Ordering::Release);
            });
            while !asking.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            assert_eq!(copying.load(Ordering::Acquire), 1);
            assert!(!done.load(Ordering::Acquire), "the asking must still wait");
            copying.fetch_sub(1, Ordering::Release);
        });
        assert!(done.load(Ordering::Acquire));
    }

    #[test]
    fn a_copy_after_the_asking_is_published_takes_the_locked_path() {
        use std::sync::atomic::{AtomicBool, AtomicUsize};

        let asking = AtomicBool::new(true);
        let copying = AtomicUsize::new(0);
        assert!(!copy_enter(&asking, &copying));
        assert_eq!(copying.load(std::sync::atomic::Ordering::Acquire), 0);
    }

    #[test]
    fn title_copy_notes_respect_a_standing_or_prepared_asking() {
        let mut j = test_journal(9, BTreeMap::from([(12, 4)]), vec![(10, 16)], 8, false);
        // No asking stands or is being prepared: a title copy needs no note.
        journal_wrote(&mut j, 11 * PAGE + 7, PAGE + 3, false);
        assert_eq!(j.asked, 9);
        assert_eq!(j.written, BTreeMap::from([(12, 4)]));

        // The kernel asking has started but `kept` is not published yet. A
        // copy finishing now must still be noted, across both touched pages.
        journal_wrote(&mut j, 11 * PAGE + 7, PAGE + 3, true);
        assert_eq!(j.asked, 10);
        assert_eq!(j.ahead_asked, 10);
        assert_eq!(j.written, BTreeMap::from([(11, 10), (12, 10)]));

        // The journal remains authoritative when the fast path is off or a
        // recheck sees a standing asking.
        j.kept = true;
        journal_wrote(&mut j, 14 * PAGE, PAGE, false);
        assert_eq!(j.asked, 11);
        assert_eq!(j.ahead_asked, 11);
        assert_eq!(j.written.get(&14), Some(&11));

        // An empty copy never creates an asking or a page note.
        journal_wrote(&mut j, 15 * PAGE, 0, true);
        assert_eq!(j.asked, 11);
        assert!(!j.written.contains_key(&15));
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn a_re_asked_window_is_noted_with_the_pages_it_repeats() {
        let mut j = Journal::default();
        note_asking(&mut j, 7, 10, 20);
        // The same window again: one call too many, all of its pages repeated.
        note_asking(&mut j, 7, 10, 20);
        // A window overlapping the merged one by three pages.
        note_asking(&mut j, 7, 17, 30);
        assert_eq!(
            repeat_asks(),
            [1, 3, 33, 13, 0],
            "1 fully re-asked of 3 askings, 13 of 33 pages, the frame not closed yet"
        );
        // The frame's windows stay merged and disjoint.
        assert_eq!(j.ask_frame, 7);
        assert_eq!(j.ask_windows, BTreeMap::from([(10, 30)]));
        // The next frame starts over: the same window is a fresh ask, and the
        // closed frame hands over its one merged window.
        note_asking(&mut j, 8, 10, 20);
        assert_eq!(repeat_asks(), [0, 1, 10, 0, 1]);
        assert_eq!(j.ask_windows, BTreeMap::from([(10, 20)]));
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn a_reset_window_is_the_asking_a_repeat_of_it_answers_against() {
        let mut j = Journal::default();
        // Some asking of frame 7 reset the window [10, 20) and was asking 41.
        note_reset(&mut j, 7, 10, 20, 41);
        assert_eq!(reset_covering(&j, 10, 20), Some(41));
        assert_eq!(reset_covering(&j, 12, 18), Some(41));
        // A window reaching outside that reset was not cleared by it, so the
        // asking that made it answers nothing about the pages beyond.
        assert_eq!(reset_covering(&j, 10, 21), None);
        assert_eq!(reset_covering(&j, 9, 20), None);
        // A reset touching an earlier one joins it, and the join answers at the
        // asking that made it: both windows were cleared together.
        note_reset(&mut j, 7, 18, 26, 42);
        assert_eq!(j.ask_reset, BTreeMap::from([(10, (26, 42))]));
        assert_eq!(reset_covering(&j, 10, 26), Some(42));
        // The next frame's resets are other windows: nothing stands from before.
        note_reset(&mut j, 8, 30, 31, 43);
        assert_eq!(j.ask_reset, BTreeMap::from([(30, (31, 43))]));
        assert_eq!(reset_covering(&j, 10, 20), None);
    }

    #[test]
    fn written_pages_are_reported_to_every_asker() {
        // SAFETY: a fresh write-watched allocation, freed at the end.
        let p = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                4 * PAGE,
                MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH,
                PAGE_READWRITE,
            )
        } as usize;
        assert_ne!(p, 0);
        let (start, end) = (p, p + 4 * PAGE);
        let (_, before) = writes(start, end, false).expect("watched");
        assert!(before.is_empty());
        // SAFETY: committed pages of ours.
        unsafe { ((p + PAGE + 8) as *mut u8).write(1) };
        let (now, after) = writes(start, end, false).expect("watched");
        assert_eq!(after, [(p / PAGE + 1, now)]);
        // Another asker after the kernel's bit was cleared still sees it.
        let (later, again) = writes(p + PAGE, p + 2 * PAGE, false).expect("watched");
        assert!(later > now);
        assert_eq!(again, [(p / PAGE + 1, now)]);
        let mut plain = vec![0u8; PAGE];
        assert!(
            writes(
                plain.as_mut_ptr() as usize,
                plain.as_ptr() as usize + PAGE,
                true
            )
            .is_none()
        );
        // SAFETY: our allocation.
        unsafe { VirtualFree(p as *mut _, 0, MEM_RELEASE) };
    }

    /// A kernel read into a guarded view block fails; opened first, it
    /// lands and the block counts as written.
    #[test]
    fn kernel_reads_into_guarded_blocks_after_opening() {
        use std::io::{Read, Seek, Write};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, UnmapViewOfFile,
        };
        // SAFETY: a pagefile section of two blocks, mapped read-write.
        let view = unsafe {
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (2 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 2 * BLOCK).Value as usize
        };
        assert_ne!(view, 0);
        assert!(guard(view, view + 2 * BLOCK).is_some()); // now read-only
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"from the disk").unwrap();
        // `ReadFile` inside: the kernel writes the view.
        let read = |file: &mut std::fs::File| {
            file.rewind().unwrap();
            // SAFETY: 13 bytes of our view, nothing else refers to them.
            let into = unsafe { std::slice::from_raw_parts_mut((view + 100) as *mut u8, 13) };
            file.read(into).is_ok_and(|n| n == 13)
        };
        assert!(
            !read(&mut file),
            "the kernel does not fault into our handler"
        );
        writing(view + 100, 13);
        assert!(read(&mut file));
        // SAFETY: the bytes just read.
        let landed = unsafe { std::slice::from_raw_parts((view + 100) as *const u8, 13) };
        assert_eq!(landed, b"from the disk");
        assert_eq!(
            guard(view, view + 2 * BLOCK),
            Some((view / PAGE..view / PAGE + 1).collect())
        );
        // SAFETY: our view.
        unsafe {
            UnmapViewOfFile(
                windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: view as *mut _,
                },
            )
        };
        title_memory_remapped(view, 2 * BLOCK);
    }

    /// The width the kernel's watch really tracks at, by size of the
    /// write-watched commit (`GTA6_TEX_PAGEHASH` decides unit by unit, so a
    /// commit watched coarser than my 64 KiB unit would name one unit for a
    /// write that landed in another, and a refresh would pass over bytes it
    /// was never told about).
    ///
    /// The delivered path cannot be hurt by this: any named unit sends it
    /// over the whole texture, and the whole hash sees the un-named bytes of
    /// the same block. Only the page-by-page check trusts the width.
    ///
    /// Play it out loud:
    /// `cargo test -p gta6-graphics --release --features diagnostics -- --ignored --test-threads=1 --nocapture the_write_watch_granularity`
    #[test]
    #[ignore = "bench: la largeur vraie du surveillant du noyau, par taille de commit"]
    fn the_write_watch_granularity_by_commit_size() {
        use windows_sys::Win32::System::Memory::GetWriteWatch;
        const WRITE_WATCH_FLAG_RESET: u32 = 1;
        // 16 KiB (the unit test's size) up to 2 GiB (xmem commits heaps by
        // the gigabyte: r70's course asked over 4 772 MB an image).
        for kib in [16usize, 1024, 65_536, 524_288, 2_097_152] {
            let size = kib * 1024;
            // SAFETY: our own write-watched commit, released below.
            let at = unsafe {
                VirtualAlloc(
                    std::ptr::null(),
                    size,
                    MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH,
                    PAGE_READWRITE,
                )
            } as usize;
            if at == 0 {
                println!("  commit {size:>12} o : VirtualAlloc a échoué");
                continue;
            }
            // One write, deep in the commit and off a page edge.
            let off = (size / 2) & !(4096 - 1);
            // SAFETY: committed memory of ours.
            unsafe { ((at + off + 8) as *mut u8).write(7) };
            let mut found = vec![0usize; 64];
            let mut count = found.len();
            let mut granularity = 0;
            // SAFETY: `found` holds `count` entries and the range is this commit.
            let failed = unsafe {
                GetWriteWatch(
                    WRITE_WATCH_FLAG_RESET,
                    at as *const _,
                    size,
                    found.as_mut_ptr().cast(),
                    &mut count,
                    &mut granularity,
                )
            } != 0;
            if failed {
                println!("  commit {size:>12} o : le surveillant a refusé cette mémoire");
            } else {
                // What the asking answers in my unit, and whether the written
                // unit is among it.
                let named: Vec<usize> = found[..count].iter().map(|&a| (a - at) / PAGE).collect();
                println!(
                    "  commit {size:>12} o ({:>5} KiB) : granularite {:>7} o ({:>4} KiB), \
                     {:>2} adresse(s), ecart {} o | unite ecrite {:>6}, designee(s) {named:?}",
                    size / 1024,
                    granularity,
                    granularity / 1024,
                    count,
                    found
                        .first()
                        .map_or(0, |&a| a as isize - at as isize - off as isize),
                    off / PAGE,
                );
            }
            // SAFETY: our allocation.
            unsafe { VirtualFree(at as *mut _, 0, MEM_RELEASE) };
        }
    }

    #[test]
    fn writes_in_partly_committed_view_blocks_are_reported() {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            SEC_RESERVE, UnmapViewOfFile,
        };

        const SIZE: usize = 3 * BLOCK;
        struct View(MEMORY_MAPPED_VIEW_ADDRESS);
        impl Drop for View {
            fn drop(&mut self) {
                title_memory_remapped(self.0.Value as usize, SIZE);
                // SAFETY: our view is still mapped.
                unsafe { UnmapViewOfFile(self.0) };
            }
        }
        // SAFETY: a new reserved pagefile section. The view holds its own
        // reference after we close the handle, including on assertion failure.
        let view = unsafe {
            let section = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE | SEC_RESERVE,
                0,
                SIZE as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            let view = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, SIZE);
            CloseHandle(section);
            assert!(!view.Value.is_null());
            View(view)
        };
        let start = view.0.Value as usize;
        let commit = |at: usize, len| {
            // SAFETY: these pages belong to our reserved view.
            let committed = unsafe { VirtualAlloc(at as _, len, MEM_COMMIT, PAGE_READWRITE) };
            assert_eq!(committed as usize, at);
        };
        let early = start + BLOCK + 3 * KERNEL_PAGE;
        let late = start + 2 * BLOCK + 3 * KERNEL_PAGE;
        commit(start, BLOCK);
        commit(early, KERNEL_PAGE);
        let refresh = || guard(start, start + SIZE).unwrap();
        assert_eq!(refresh(), [start / PAGE, early / PAGE, late / PAGE]);
        // The last block is still entirely reserved.
        assert!(!refresh().contains(&(late / PAGE)));

        commit(late, KERNEL_PAGE); // Ordinary commit, without a runtime mapping notification.
        for at in [early, late] {
            assert!(writable(at));
            // SAFETY: each address is inside its committed read-write page.
            unsafe { (at as *mut u8).write_volatile(1) };
        }
        assert_eq!(refresh(), [early / PAGE, late / PAGE]);
    }

    /// A range of view memory whose first block is not mapped is a view
    /// all the same: its blocks are reported once, then the ones written
    /// or mapped since.
    #[test]
    fn a_range_that_begins_in_an_unmapped_block_is_guarded() {
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER,
            MEM_RESERVE_PLACEHOLDER, MapViewOfFile3, PAGE_NOACCESS, UnmapViewOfFile2,
            VirtualAlloc2,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: a fresh placeholder of three blocks and a pagefile
        // section of three; the middle block is mapped first.
        let (p, section) = unsafe {
            let p = VirtualAlloc2(
                GetCurrentProcess(),
                std::ptr::null(),
                3 * BLOCK,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            ) as usize;
            assert_ne!(p, 0);
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (3 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            (p, section)
        };
        let map = |block: usize| {
            // SAFETY: splits the placeholder at the block and maps the
            // section's block there.
            let view = unsafe {
                VirtualFree(
                    (p + block * BLOCK) as *mut _,
                    BLOCK,
                    MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
                );
                MapViewOfFile3(
                    section,
                    GetCurrentProcess(),
                    (p + block * BLOCK) as *const _,
                    (block * BLOCK) as u64,
                    BLOCK,
                    MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(view.Value as usize, p + block * BLOCK);
            view
        };
        let pages = |block: usize| (p + block * BLOCK) / PAGE..(p + (block + 1) * BLOCK) / PAGE;
        let all: Vec<usize> = (0..3).flat_map(pages).collect();
        // Nothing mapped at all: a view with every block absent.
        assert!(is_view(p, p + 3 * BLOCK));
        let middle = map(1);
        title_memory_remapped(p + BLOCK, BLOCK);
        // The range begins in the placeholder, its middle block is a view.
        assert!(is_view(p, p + 3 * BLOCK));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(all));
        assert_eq!(
            guard(p, p + 3 * BLOCK),
            Some(Vec::new()),
            "nothing written since"
        );
        // SAFETY: inside the mapped middle block.
        unsafe { ((p + BLOCK + 8) as *mut u8).write_volatile(1) };
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(1).collect()));
        let first = map(0);
        title_memory_remapped(p, BLOCK);
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(0).collect()));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(Vec::new()));
        // Memory of ours that is no view stays none.
        let mut local = [0u8; 16];
        let at = local.as_mut_ptr() as usize;
        assert!(!is_view(at, at + local.len()));
        // SAFETY: our views and placeholder.
        unsafe {
            UnmapViewOfFile2(GetCurrentProcess(), first, MEM_PRESERVE_PLACEHOLDER);
            UnmapViewOfFile2(GetCurrentProcess(), middle, MEM_PRESERVE_PLACEHOLDER);
            for block in 0..3 {
                VirtualFree((p + block * BLOCK) as *mut _, 0, MEM_RELEASE);
            }
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
        title_memory_remapped(p, 3 * BLOCK);
    }

    /// Blocks of a placeholder between views are reported once, then not
    /// again (they cannot be guarded) until the runtime maps them.
    #[test]
    fn unmapped_blocks_are_reported_once_until_mapped() {
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER,
            MEM_RESERVE_PLACEHOLDER, MapViewOfFile3, PAGE_NOACCESS, UnmapViewOfFile2,
            VirtualAlloc2,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: a fresh placeholder of three blocks and a pagefile
        // section of two; block 0 shows the section's first block, as the
        // runtime maps physical pages.
        let (p, section) = unsafe {
            let p = VirtualAlloc2(
                GetCurrentProcess(),
                std::ptr::null(),
                3 * BLOCK,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            ) as usize;
            assert_ne!(p, 0);
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (2 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            (p, section)
        };
        let map = |block: usize| {
            // SAFETY: splits the placeholder at the block and maps the
            // section's block there.
            let view = unsafe {
                VirtualFree(
                    (p + block * BLOCK) as *mut _,
                    BLOCK,
                    MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
                );
                MapViewOfFile3(
                    section,
                    GetCurrentProcess(),
                    (p + block * BLOCK) as *const _,
                    (block * BLOCK) as u64,
                    BLOCK,
                    MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(view.Value as usize, p + block * BLOCK);
            view
        };
        let first = map(0);
        let pages = |block: usize| (p + block * BLOCK) / PAGE..(p + (block + 1) * BLOCK) / PAGE;
        let all: Vec<usize> = (0..3).flat_map(pages).collect();
        assert_eq!(guard(p, p + 3 * BLOCK), Some(all));
        assert_eq!(
            guard(p, p + 3 * BLOCK),
            Some(Vec::new()),
            "nothing written since"
        );
        let second = map(1);
        title_memory_remapped(p + BLOCK, BLOCK);
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(1).collect()));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(Vec::new()));
        // SAFETY: our views and placeholder.
        unsafe {
            UnmapViewOfFile2(GetCurrentProcess(), first, MEM_PRESERVE_PLACEHOLDER);
            UnmapViewOfFile2(GetCurrentProcess(), second, MEM_PRESERVE_PLACEHOLDER);
            for block in 0..3 {
                VirtualFree((p + block * BLOCK) as *mut _, 0, MEM_RELEASE);
            }
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
        title_memory_remapped(p, 3 * BLOCK);
    }

    /// A pagefile section mapped twice: two views of the same physical
    /// pages, the second left for the test; the section handle, the two
    /// addresses.
    fn two_views(bytes: usize) -> (usize, usize, usize) {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile,
        };
        // SAFETY: a fresh pagefile section, mapped twice; the views keep
        // the section alive and the handle is closed by the caller.
        unsafe {
            let section = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                bytes as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            let one = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, bytes).Value as usize;
            let two = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, bytes).Value as usize;
            assert_ne!(one, 0);
            assert_ne!(two, 0);
            crate::inplace::title_memory_view(one, bytes, section as usize, 0);
            crate::inplace::title_memory_view(two, bytes, section as usize, 0);
            (section as usize, one, two)
        }
    }

    /// The section of [`two_views`] is closed and its views unmapped; the
    /// guard is told they are gone first.
    fn drop_views(section: usize, views: &[usize], bytes: usize) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
        for &view in views {
            title_memory_remapped(view, bytes);
            // SAFETY: a view of the section mapped by `two_views`.
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: view as *mut _,
                })
            };
        }
        // SAFETY: the section's last reference.
        unsafe { CloseHandle(section as *mut std::ffi::c_void) };
    }

    /// The title wrote the pages of a guarded texture through another view
    /// of them: the fault at that view is the guard's to see, and the
    /// guarded view's next check reports the pages written.
    #[test]
    fn a_write_through_another_view_is_reported_at_the_guarded_one() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        // The first check takes it in (and every view of its pages).
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(vec![pages(0), pages(1)])
        );
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(Vec::new()),
            "nothing written yet"
        );
        // Writing through the other view faults into the handler, which
        // opens that view and the guarded one: the next check sees it.
        // SAFETY: the second view, read-write once the handler has opened it.
        unsafe { ((other + BLOCK + 8) as *mut u8).write(1) };
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        drop_views(section, &[guarded, other], SIZE);
    }

    /// A view of guarded pages is mapped anew: it is writable, so the
    /// guarded view checks its pages again (and guards the new view).
    #[test]
    fn a_view_mapped_beside_a_guarded_one_makes_it_check_again() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(vec![pages(0), pages(1)])
        );
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(Vec::new()),
            "nothing written yet"
        );
        title_memory_remapped(other, SIZE);
        crate::inplace::title_memory_view(other, SIZE, section, 0);
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(vec![pages(0), pages(1)])
        );
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        drop_views(section, &[guarded, other], SIZE);
    }

    /// A write of the runtime's own, told at one view of the pages
    /// (`writing`): the other views' next checks report the pages written.
    #[test]
    fn a_write_told_at_one_view_is_reported_at_the_others() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(vec![pages(0), pages(1)])
        );
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(Vec::new()),
            "nothing written yet"
        );
        writing(other + BLOCK, BLOCK);
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        // Half a page and the next: both blocks, not just the first's.
        writing(other + BLOCK / 2, BLOCK);
        assert_eq!(
            guard(guarded, guarded + SIZE),
            Some(vec![pages(0), pages(1)])
        );
        drop_views(section, &[guarded, other], SIZE);
    }

    /// Both views of the pages are checked, each for a copy of its own
    /// (the title shows one physical page at several addresses, and each
    /// address has its host copy): a write through either is reported at
    /// both, whichever is checked first. Guarding the pages for the first
    /// view's check must not note the second view clean, or its copy would
    /// keep the bytes from before the write.
    #[test]
    fn a_write_is_reported_at_every_checked_view() {
        const SIZE: usize = 2 * BLOCK;
        let (section, one, two) = two_views(SIZE);
        let pages = |view: usize, block: usize| (view + block * BLOCK) / PAGE;
        assert_eq!(
            guard(one, one + SIZE),
            Some(vec![pages(one, 0), pages(one, 1)])
        );
        assert_eq!(
            guard(two, two + SIZE),
            Some(vec![pages(two, 0), pages(two, 1)]),
            "the second view's first check"
        );
        assert_eq!(
            guard(one, one + SIZE),
            Some(Vec::new()),
            "nothing written yet"
        );
        assert_eq!(
            guard(two, two + SIZE),
            Some(Vec::new()),
            "nothing written yet"
        );
        // SAFETY: the second view, read-write once the handler has opened it.
        unsafe { ((two + BLOCK + 8) as *mut u8).write(1) };
        assert_eq!(guard(one, one + SIZE), Some(vec![pages(one, 1)]));
        assert_eq!(
            guard(two, two + SIZE),
            Some(vec![pages(two, 1)]),
            "written through this view, checked second"
        );
        // SAFETY: the first view, as above.
        unsafe { ((one + 8) as *mut u8).write(1) };
        assert_eq!(guard(two, two + SIZE), Some(vec![pages(two, 0)]));
        assert_eq!(
            guard(one, one + SIZE),
            Some(vec![pages(one, 0)]),
            "written through this view, checked second"
        );
        assert_eq!(guard(one, one + SIZE), Some(Vec::new()));
        assert_eq!(guard(two, two + SIZE), Some(Vec::new()));
        drop_views(section, &[one, two], SIZE);
    }

    /// A page shown in more than `MANY_VIEWS` views is guarded at each by
    /// itself: the others stay writable, and nothing looks through them all.
    #[test]
    fn a_page_of_many_views_is_guarded_one_view_at_a_time() {
        let (section, one, two) = two_views(BLOCK);
        let filler = one + (1 << 45);
        for n in 0..MANY_VIEWS {
            crate::inplace::title_memory_view(filler + n * BLOCK, BLOCK, section, 0);
        }
        assert_eq!(guard(one, one + BLOCK), Some(vec![one / PAGE]));
        assert!(writable(two), "another view of it is left alone");
        // SAFETY: the guarded view, opened by the handler.
        unsafe { ((one + 8) as *mut u8).write(1) };
        assert_eq!(guard(one, one + BLOCK), Some(vec![one / PAGE]));
        title_memory_remapped(filler, MANY_VIEWS * BLOCK);
        drop_views(section, &[one, two], BLOCK);
    }

    /// A write or mapping that runs past the end of the address space (a
    /// title's `fread` with a huge count) covers up to the end; the sum used
    /// to overflow. Up there no test has guarded blocks.
    #[test]
    fn ranges_past_the_address_space_end_do_not_overflow() {
        let top = usize::MAX - 16;
        writing(top, PAGE);
        title_memory_remapped(top, usize::MAX);
    }

    /// The price of one write fault, and of one bare protection call, on this
    /// machine — the number my next march stands or falls on. The guards of run
    /// r70 already took **253 faults an image** while the same image paid **1 047
    /// write-watch askings for 27.19 ms** to learn that **4 656.0 of 4 772.3 MB
    /// were unchanged**, and 30.9 ms of hashing to follow that answer. Deciding a
    /// refresh by fault instead of by asking is only a gain if a fault plus its
    /// re-arm costs less than what it replaces, and the window is the lever: my
    /// guarded unit is already `PAGE` (64 KiB, not the kernel's 4 KiB), so the
    /// only directions left are 256 KiB and 1 MiB — fewer faults per write, more
    /// bytes re-armed when one lands.
    ///
    /// Play it out loud:
    /// `cargo test -p gta6-graphics --features diagnostics -- --ignored --test-threads=1 --nocapture the_price_of_one_write_fault`
    ///
    /// What this is not: a stride of faults is not the title's access pattern,
    /// and one re-arm is not my handler's. Run r70 counted 15 811 blocks guarded
    /// and 81 263 views opened by a write in one 60-second window — about two
    /// views per fault — so the price printed here is a floor for the real path,
    /// not its measurement.
    #[test]
    #[ignore = "bench: le prix d'une faute et d'une protection, ~30 s"]
    fn the_price_of_one_write_fault_and_protect() {
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
        use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, GetLastError, NTSTATUS};
        use windows_sys::Win32::System::Diagnostics::Debug::{
            AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
            EXCEPTION_POINTERS, RemoveVectoredExceptionHandler,
        };
        use windows_sys::Win32::System::Memory::{
            MEMORY_BASIC_INFORMATION, PAGE_READONLY, VirtualProtect, VirtualQuery,
        };

        static BASE: AtomicUsize = AtomicUsize::new(0);
        static EDGE: AtomicUsize = AtomicUsize::new(0);
        static WINDOW: AtomicUsize = AtomicUsize::new(4096);
        static FAULTS: AtomicU64 = AtomicU64::new(0);
        /// 0 = the fault re-arms its whole window (the shape my guards use);
        /// 1 = the fault re-arms the 8 bytes written (the trap's own floor).
        static MINIMAL: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn on_write(info: *mut EXCEPTION_POINTERS) -> i32 {
            // SAFETY: the system passes the exception being dispatched.
            let r = unsafe { &*(*info).ExceptionRecord };
            const WRITE: usize = 1;
            if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS
                || r.NumberParameters < 2
                || r.ExceptionInformation[0] != WRITE
            {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let at = r.ExceptionInformation[1];
            let base = BASE.load(Ordering::Relaxed);
            let edge = EDGE.load(Ordering::Relaxed);
            if at < base || at >= edge {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let window = WINDOW.load(Ordering::Relaxed);
            let from = at & !(window - 1);
            let len = if MINIMAL.load(Ordering::Relaxed) == 1 {
                8
            } else {
                window.min(edge - from)
            };
            let mut old = 0u32;
            // SAFETY: `from..from + len` stands inside this test's own allocation.
            if unsafe { VirtualProtect(from as *const _, len, PAGE_READWRITE, &mut old) } == 0 {
                let err = unsafe { GetLastError() };
                eprintln!(
                    "bench: handler could not re-arm {from:#x} over {len} bytes to                      {from:#x}+{len:#x}, edge {edge:#x}, base {base:#x}, after {} faults, error {err}",
                    FAULTS.load(Ordering::Relaxed)
                );
                return EXCEPTION_CONTINUE_SEARCH;
            }
            FAULTS.fetch_add(1, Ordering::Relaxed);
            EXCEPTION_CONTINUE_EXECUTION
        }

        const MB: usize = 1 << 20;
        const REGION: usize = 256 * MB;
        const ALIGN: usize = 1048576;
        /// What the guards of my r70 course asked about for one image, and what
        /// it cost: `1047 watches 27.19 ms, 4772.3 MB checked, 4656.0 MB
        /// unchanged` and `253 guard faults`. `WROTE_PCT` is the share those
        /// watches found changed — the fraction of the guarded volume a fault
        /// would have to cover.
        const ASKED_MB: f64 = 4772.3;
        const WROTE_PCT: f64 = (4772.3 - 4656.0) * 100.0 / 4772.3;
        const FAULTS_IMAGE: f64 = 253.0;
        /// The whole cost a fault-known-clean would replace: the asking plus the
        /// hashing it feeds (`30.9 ms hashing` on the same course).
        const REPLACED_MS: f64 = 27.19 + 30.9;

        // One allocation for the bare-call loops; the walks get their own,
        // because re-arming a few bytes splits a wide read-only range, and a
        // later wide call across a split answers ERROR_INVALID_ADDRESS (487).
        let alloc = |need: usize| -> *mut core::ffi::c_void {
            // SAFETY: a plain private allocation of this process.
            let at = unsafe {
                VirtualAlloc(
                    std::ptr::null(),
                    need,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_READWRITE,
                )
            };
            assert!(!at.is_null(), "the bench needs {need} bytes to protect");
            at
        };
        // SAFETY: our own range, and the handler only touches the cells above.
        let hook = unsafe { AddVectoredExceptionHandler(1, Some(on_write)) };
        assert!(!hook.is_null(), "the bench needs its handler installed");

        println!("prix d'une faute d'ecriture et d'une protection (poste reel, 256 Mio)");
        println!(
            "  ce que la marche 14 doit battre : {REPLACED_MS:.1} ms par image \
             (27,2 ms de demandes + 30,9 ms de hachage)"
        );
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let mut old = 0u32;
        for window in [4096usize, 65536, 262144, 1048576] {
            WINDOW.store(window, Ordering::Relaxed);
            let faults_now = |minimal: usize| -> f64 {
                // Aligned up to the largest window I price: the kernel aligns
                // allocations only to 64 KiB, and rounding a fault down at 256
                // KiB or 1 MiB would reach below the region and answer 487.
                let raw = alloc(REGION + ALIGN);
                let base = (raw as usize + (ALIGN - 1)) & !(ALIGN - 1);
                BASE.store(base, Ordering::Relaxed);
                EDGE.store(base + REGION, Ordering::Relaxed);
                let mut prior = 0u32;
                // SAFETY: the whole region belongs to this walk.
                let armed =
                    unsafe { VirtualProtect(base as *const _, REGION, PAGE_READONLY, &mut prior) };
                assert_ne!(
                    armed, 0,
                    "the bench must be able to protect the region read-only"
                );
                MINIMAL.store(minimal, Ordering::Relaxed);
                FAULTS.store(0, Ordering::Relaxed);
                let walked = std::time::Instant::now();
                for at in (0..REGION).step_by(window) {
                    // SAFETY: `at` is inside the region; the write is what faults.
                    unsafe { std::ptr::write_volatile((base + at) as *mut usize, 1) };
                }
                let ns = walked.elapsed().as_nanos() as f64
                    / FAULTS.load(Ordering::Relaxed).max(1) as f64;
                MINIMAL.store(0, Ordering::Relaxed);
                BASE.store(0, Ordering::Relaxed);
                EDGE.store(0, Ordering::Relaxed);
                // SAFETY: the walk is over and nothing reads the region after.
                unsafe { VirtualFree(raw, 0, MEM_RELEASE) };
                ns
            };
            // What my guards really do: the fault re-arms its whole block.
            let full = faults_now(0);
            // The floor under that: the same trap with the smallest possible
            // re-arm, which prices the trap apart from the size of my call.
            let trap = faults_now(1);
            FAULTS.store(0, Ordering::Relaxed);

            // The same protection calls with no fault behind them: what a
            // re-arm after every copy costs on its own.
            let calls = 2048f64;
            let probe = alloc(REGION) as usize;
            let bare = std::time::Instant::now();
            for i in 0..2048usize {
                let at = probe + (i * window) % REGION;
                let want = if i % 2 == 0 {
                    PAGE_READONLY
                } else {
                    PAGE_READWRITE
                };
                // SAFETY: inside the region.
                unsafe { VirtualProtect(at as *const _, window, want, &mut old) };
            }
            let bare = bare.elapsed().as_nanos() as f64 / calls;

            let queries = std::time::Instant::now();
            for i in 0..2048usize {
                let at = probe + (i * window) % REGION;
                // SAFETY: plain out data.
                unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
            }
            let query = queries.elapsed().as_nanos() as f64 / calls;
            // SAFETY: the loops above are done with it.
            unsafe { VirtualFree(probe as *mut _, 0, MEM_RELEASE) };

            // The decision: faulting every block of the volume my guards ask
            // about today, but only the share the kernel says was written.
            let asked = ASKED_MB * (WROTE_PCT / 100.0) * MB as f64 / window as f64;
            let by_fault = asked * full / 1e6;
            let today = FAULTS_IMAGE * full / 1e6;
            let break_even = REPLACED_MS * 1e3 / asked.max(1.0);
            println!(
                "  fenetre {:>4} Ko : {:>6.0} fautes pour 256 Mio | {:>6.2} us la faute avec sa \
                 protection, {:>6.2} us le piege seul, {:>6.2} us la protection seule, {:>6.2} us la requete",
                window / 1024,
                REGION as f64 / window as f64,
                full / 1e3,
                trap / 1e3,
                bare / 1e3,
                query / 1e3,
            );
            println!(
                "     {:>7.0} fautes par image si {WROTE_PCT:.1} % des {ASKED_MB:.0} Mio sont ecrits \
                 : {:>6.1} ms au lieu de {REPLACED_MS:.1} ; mes {FAULTS_IMAGE:.0} fautes du jour \
                 ne coutent que {:>5.2} ms ; la faute a le droit de couter jusqu'a {:>6.1} us",
                asked, by_fault, today, break_even,
            );
        }

        // SAFETY: the hook is ours, and every walk freed its own region.
        unsafe {
            RemoveVectoredExceptionHandler(hook);
        }
        BASE.store(0, Ordering::Relaxed);
        EDGE.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod mapping_tests {
    use super::{title_memory_reading, title_memory_remapping};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    /// A change of mapping waits for a read in place that is under way, and
    /// a read in place waits for a change of mapping.
    #[test]
    fn reads_in_place_and_remappings_wait_for_each_other() {
        // A reader holds; the change does not begin until it lets go.
        let changed = Arc::new(AtomicBool::new(false));
        let reading = title_memory_reading();
        let (began, wait) = mpsc::channel();
        let change = {
            let changed = changed.clone();
            std::thread::spawn(move || {
                began.send(()).unwrap();
                let _changing = title_memory_remapping();
                changed.store(true, Ordering::SeqCst);
            })
        };
        wait.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !changed.load(Ordering::SeqCst),
            "the mapping changed under a read in place"
        );
        drop(reading);
        change.join().unwrap();
        assert!(changed.load(Ordering::SeqCst));
        // A change holds; the read does not begin until it is done.
        let read = Arc::new(AtomicBool::new(false));
        let changing = title_memory_remapping();
        let (began, wait) = mpsc::channel();
        let reader = {
            let read = read.clone();
            std::thread::spawn(move || {
                began.send(()).unwrap();
                let _reading = title_memory_reading();
                read.store(true, Ordering::SeqCst);
            })
        };
        wait.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !read.load(Ordering::SeqCst),
            "a read in place began during a change of mapping"
        );
        drop(changing);
        reader.join().unwrap();
        assert!(read.load(Ordering::SeqCst));
    }
}
