//! The title's clock.
//!
//! By default the title reads the machine. Its import table (census:
//! `cache/perf-test/title-time-imports.py`, output kept in
//! `cache/perf-test/title-imports-census.txt`) asks ten clock names of four
//! DLLs — `QueryPerformanceCounter` and `QueryPerformanceFrequency` of
//! `api-ms-win-core-profile-l1-1-0.dll`; `GetTickCount64`,
//! `GetSystemTimeAsFileTime`, `GetSystemTime`, `GetLocalTime` of
//! `api-ms-win-core-sysinfo-l1-1-0.dll` and `GetSystemTimePreciseAsFileTime` of
//! `api-ms-win-core-sysinfo-l1-2-0.dll`; `_Query_perf_counter`,
//! `_Query_perf_frequency`, `_Xtime_get_ticks` of `MSVCP140.dll` — and none of
//! them was implemented here, so each went straight to Windows. Two runs of the
//! same binary over the same save therefore show the same scene at different
//! presentation numbers and at different wall times, and no image comparison
//! can say whether a change altered the picture.
//!
//! `GTA6_CLOCK_STEP` hands the title one clock of our own instead: from the
//! frame its play begins at, every name below advances by a fixed number of
//! microseconds per presented frame. Wall time is still what the title sees
//! until then, so loading keeps its timeouts, and the switch happens once: the
//! grid continues from what the machine answered at that moment, so the title
//! sees a rate change and never a jump — a jump is what killed the title when
//! this module first anchored the grid at a constant instead.
//! `GTA6_CLOCK_WALL=0` leaves the calendar doors on the machine while the
//! monotonic ones stay steered, and without `GTA6_CLOCK_STEP` every function
//! calls the host's, which is what happened before this module existed.
//!
//! Each name can also count its own calls and log them, so a run says which
//! doors the title reads every frame instead of leaving that to the import
//! table. That census is asked for with `GTA6_CLOCK_CENSUS=1` and is off
//! otherwise, because of what it was measured doing on 30/11: one 320 s course
//! read the clock 4 303 767 714 times and wrote 430 377 lines of log, and a
//! counted read pays two atomic updates on cache lines every thread writes.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::atomic::{AtomicI8, AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock};

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Performance::{
    QueryPerformanceCounter as host_query_performance_counter,
    QueryPerformanceFrequency as host_query_performance_frequency,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime as host_get_local_time, GetSystemTime as host_get_system_time,
    GetSystemTimeAsFileTime as host_get_system_time_as_file_time,
    GetSystemTimePreciseAsFileTime as host_get_system_time_precise_as_file_time,
    GetTickCount64 as host_get_tick_count_64,
};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

use crate::{HleModule, hle_export};

/// Every clock the title imports, for the counters below.
const DOORS: [&str; 10] = [
    "QueryPerformanceCounter",
    "QueryPerformanceFrequency",
    "GetTickCount64",
    "GetSystemTimeAsFileTime",
    "GetSystemTimePreciseAsFileTime",
    "GetSystemTime",
    "GetLocalTime",
    "_Query_perf_counter",
    "_Query_perf_frequency",
    "_Xtime_get_ticks",
];

const QPC: usize = 0;
const QPF: usize = 1;
const TICK64: usize = 2;
const AS_FILETIME: usize = 3;
const PRECISE_FILETIME: usize = 4;
const SYSTEM_TIME: usize = 5;
const LOCAL_TIME: usize = 6;
const PERF_COUNTER: usize = 7;
const PERF_FREQUENCY: usize = 8;
const XTIME: usize = 9;

static CALLS: [AtomicU64; DOORS.len()] = [const { AtomicU64::new(0) }; DOORS.len()];
static TOTAL: AtomicU64 = AtomicU64::new(0);

/// Whether a read feeds the census. `-1` asks the environment at the first read
/// and remembers; `1` counts; `0` returns before touching a counter. A cell
/// rather than a constant because `the_price_of_one_clock_read` measures both
/// states in one process.
static CENSUS: AtomicI8 = AtomicI8::new(-1);

/// The census is asked for with `GTA6_CLOCK_CENSUS=1` and paid for by nothing
/// else: an ordinary run counts no read and writes no line.
fn counting() -> bool {
    match CENSUS.load(Ordering::Relaxed) {
        1 => true,
        0 => false,
        _ => {
            let asked = census_of(&std::env::var("GTA6_CLOCK_CENSUS").unwrap_or_default());
            CENSUS.store(i8::from(asked), Ordering::Relaxed);
            asked
        }
    }
}

/// Reading of the variable: only `1` counts. Pure, so the switch can be tested
/// without racing the process-wide cell.
fn census_of(raw: &str) -> bool {
    raw.trim() == "1"
}

/// The doors' counts as one line, the shape `note` writes every ten thousand
/// reads. Kept apart from `note` so the price bench measures it directly.
fn census_line() -> String {
    DOORS
        .iter()
        .zip(CALLS.iter())
        .map(|(name, c)| format!("{name}={}", c.load(Ordering::Relaxed)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Records one read of one clock: the first of each name is logged, then a
/// snapshot every ten thousand reads, so a log says how hot each door is.
fn note(door: usize) {
    if !counting() {
        return;
    }
    if CALLS[door].fetch_add(1, Ordering::Relaxed) == 0 {
        tracing::info!(
            door = DOORS[door],
            frame = gta6_graphics::queue::presented_frames(),
            "the title reads this clock"
        );
    }
    if (TOTAL.fetch_add(1, Ordering::Relaxed) + 1).is_multiple_of(10_000) {
        tracing::info!(
            frame = gta6_graphics::queue::presented_frames(),
            doors = %census_line(),
            "clock reads so far"
        );
    }
}

/// Microseconds the title's clock advances per presented frame, `None` when it
/// reads the machine. `GTA6_CLOCK_STEP=0` freezes it at the anchor; `off` and
/// `real` ask for the machine's clock back.
static STEP_US: LazyLock<Option<u64>> = LazyLock::new(|| {
    std::env::var("GTA6_CLOCK_STEP")
        .ok()
        .and_then(|raw| step_of(&raw))
});

/// Reading of the variable's value, kept out of the lazy so it can be tested:
/// a number of microseconds, or `None` for the machine's clock. Anything that
/// is neither says so in the log rather than silently steering wrong.
fn step_of(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("off") || raw.eq_ignore_ascii_case("real") {
        return None;
    }
    match raw.parse::<u64>() {
        Ok(step) => Some(step),
        Err(_) => {
            tracing::warn!(
                value = raw,
                "GTA6_CLOCK_STEP is not a number of microseconds; the title keeps the machine's clock"
            );
            None
        }
    }
}

/// Ticks per second of the machine's counter, read once so a steered clock and
/// the host's frequency agree.
static FREQUENCY: LazyLock<i64> = LazyLock::new(|| {
    let mut freq = 0;
    // SAFETY: an out parameter of eight bytes.
    unsafe { host_query_performance_frequency(&mut freq) };
    if freq <= 0 { 10_000_000 } else { freq }
});

/// The machine's FILETIME (100-nanosecond steps since 1601) as one integer.
fn host_filetime() -> i64 {
    let mut at = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: an out parameter of eight bytes.
    unsafe { host_get_system_time_precise_as_file_time(&mut at) };
    ((u64::from(at.dwHighDateTime) << 32) | u64::from(at.dwLowDateTime)) as i64
}

/// Where the title's machine clock stood when the grid took over, and which
/// presentation that was. Every door continues from its own reading, so the
/// switch changes the clock's rate and never its value.
///
/// The value matters as much as the rate: anchoring the grid at a constant one
/// hour (3 600 000 000 µs) — which is what this module did first, so that two
/// runs would hand the title the same absolute number — moved every clock forward
/// by an hour at the first presentation. The title stalled 34 s later and died of
/// a write to address zero inside its own `victory-image` module (run
/// `20261130-215801-aa-capture-preflight`, 78 frame lines, no gameplay entry).
/// The same binary, same cache, same script with the switch off reached frame
/// 1859 with gameplay and both captures (`20261130-213147-aa-capture-preflight`).
/// A clock that jumps is therefore worse than a clock whose absolute value differs
/// between runs, and what the grid guarantees is the step between two frames.
struct Grid {
    /// Presentation number the grid counts from.
    frame: u64,
    /// `QueryPerformanceCounter` as the machine answered it then.
    perf: i64,
    /// `GetTickCount64` as the machine answered it then.
    tick_ms: u64,
    /// The machine's FILETIME then, for the calendar doors.
    filetime: i64,
}

/// The machine's counter, read straight from the host.
fn host_perf() -> i64 {
    let mut perf = 0;
    // SAFETY: an out parameter of eight bytes the host fills.
    unsafe { host_query_performance_counter(&mut perf) };
    perf
}

/// The grid, established once, on the first clock read after the first
/// presentation.
static GRID: OnceLock<Grid> = OnceLock::new();

/// Where the grid stands at this presentation: `None` while the title still
/// reads the machine. The machine is what the title needs until its play begins
/// — a loading screen waits on wall time, and a clock that only moves once a
/// frame stops the title dead. Two runs with `GTA6_CLOCK_STEP=33333` steered
/// from the first presented frame both died around frame 80, in the middle of
/// shader translation, on the same exception in the title's own
/// `victory-image` module (`20261130-215801-aa-capture-preflight` and
/// `20261130-221752-aa-capture-preflight`); the same binary unsteered reached
/// play and both captures.
fn steered(step: u64) -> Option<(&'static Grid, u64)> {
    let entry = gta6_graphics::queue::play_entry()?;
    let frames = gta6_graphics::queue::presented_frames();
    let grid = GRID.get_or_init(|| {
        let perf = host_perf();
        // SAFETY: a host call returning a count.
        let tick_ms = unsafe { host_get_tick_count_64() };
        tracing::info!(
            step_us = step,
            entry,
            frame = frames,
            perf,
            tick_ms,
            "the title's clock now advances by frame (GTA6_CLOCK_STEP)"
        );
        Grid {
            frame: entry,
            perf,
            tick_ms,
            filetime: host_filetime(),
        }
    });
    Some((grid, grid_us(grid.frame, frames, step)))
}

/// Grid microseconds at `frames`: one per presentation since the anchor and a
/// function of the presentation count alone, which is what makes two runs tick
/// the same way. Never backwards, because a clock that turns back stops the
/// title (measured 30/11).
fn grid_us(anchor: u64, frames: u64, step: u64) -> u64 {
    frames.saturating_sub(anchor).saturating_mul(step)
}

/// Whether the calendar doors — the two FILETIME ones, the two SYSTEMTIME ones
/// and msvcp140's `_Xtime_get_ticks` — follow the grid. `GTA6_CLOCK_WALL=0`
/// leaves them on the machine while the monotonic doors stay steered, which is
/// how a run that dies on a date is told apart from one that dies on a delta.
/// The census above is a separate question: it counts reads only when asked for.
static WALL: LazyLock<bool> = LazyLock::new(|| wall_of(std::env::var("GTA6_CLOCK_WALL").ok()));

/// Reading of the variable's value, kept out of the lazy so it can be tested:
/// only an explicit `0` refuses the steered calendar doors.
fn wall_of(raw: Option<String>) -> bool {
    !matches!(raw, Some(v) if v.trim() == "0")
}

/// The clock a calendar door should answer with.
fn calendar_steered() -> bool {
    STEP_US.is_some() && *WALL
}

/// Grid microseconds in the units of a counter running at `frequency` ticks a
/// second.
fn ticks(us: u64, frequency: i64) -> i64 {
    // A frequency of zero or less means the host never reported one. Windows'
    // counter runs at 10 MHz, and a counter that never advances would freeze
    // the title's clock — worse than assuming the documented rate.
    let per_second = u64::try_from(frequency).unwrap_or(0);
    let per_second = if per_second == 0 {
        10_000_000
    } else {
        per_second
    };
    i64::try_from((us as u128 * per_second as u128) / 1_000_000).unwrap_or(i64::MAX)
}

/// The machine's counter, or the machine's counter continued by the grid once
/// `GTA6_CLOCK_STEP` is set: the value at the anchor is the machine's own, so the
/// title sees a rate and never a step.
fn perf_counter() -> i64 {
    let Some(step) = *STEP_US else {
        return host_perf();
    };
    match steered(step) {
        Some((grid, us)) => grid.perf.saturating_add(ticks(us, *FREQUENCY)),
        None => host_perf(),
    }
}

/// `QueryPerformanceCounter` for the title.
pub extern "system" fn QueryPerformanceCounter(count: *mut i64) -> i32 {
    note(QPC);
    if count.is_null() {
        return 0;
    }
    // SAFETY: not null, so the title gave us its variable.
    unsafe { *count = perf_counter() };
    1
}

/// `QueryPerformanceFrequency`: always the machine's, so the steered clock and
/// the host's units agree.
pub extern "system" fn QueryPerformanceFrequency(frequency: *mut i64) -> i32 {
    note(QPF);
    if frequency.is_null() {
        return 0;
    }
    // SAFETY: not null, so the title gave us its variable.
    unsafe { *frequency = *FREQUENCY };
    1
}

/// `GetTickCount64` in milliseconds, continued by the grid the same way.
pub extern "system" fn GetTickCount64() -> u64 {
    note(TICK64);
    let Some(step) = *STEP_US else {
        // SAFETY: a host call returning a count.
        return unsafe { host_get_tick_count_64() };
    };
    match steered(step) {
        Some((grid, us)) => grid.tick_ms.saturating_add(us / 1_000),
        // SAFETY: a host call returning a count.
        None => unsafe { host_get_tick_count_64() },
    }
}

/// msvcp140's `_Query_perf_counter`, which the CRT builds on the same counter.
pub extern "system" fn _Query_perf_counter() -> i64 {
    note(PERF_COUNTER);
    perf_counter()
}

/// msvcp140's `_Query_perf_frequency`.
pub extern "system" fn _Query_perf_frequency() -> i64 {
    note(PERF_FREQUENCY);
    *FREQUENCY
}

/// msvcp140's `_Xtime_get_ticks`, the 100-nanosecond steps `std::chrono` reads.
pub extern "system" fn _Xtime_get_ticks() -> i64 {
    note(XTIME);
    filetime_now()
}

/// The 100-nanosecond steps since 1601 to hand the title: the machine's own date
/// at the anchor, advanced by the grid, so a steered run still stamps a real day
/// and sees no step. Without the step, or with `GTA6_CLOCK_WALL=0`, this is the
/// machine's answer.
fn filetime_now() -> i64 {
    let Some(step) = *STEP_US else {
        return host_filetime();
    };
    if !*WALL {
        return host_filetime();
    }
    match steered(step) {
        Some((grid, us)) => grid.filetime.saturating_add((us as i64).saturating_mul(10)),
        None => host_filetime(),
    }
}

fn as_filetime(ticks: i64) -> FILETIME {
    FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    }
}

/// `GetSystemTimeAsFileTime` — the door engines commonly take their delta from.
pub extern "system" fn GetSystemTimeAsFileTime(at: *mut FILETIME) {
    note(AS_FILETIME);
    if at.is_null() {
        return;
    }
    if !calendar_steered() {
        // SAFETY: not null, and the host fills what it is given.
        return unsafe { host_get_system_time_as_file_time(at) };
    }
    // SAFETY: not null, and `as_filetime` returns one FILETIME.
    unsafe { *at = as_filetime(filetime_now()) };
}

/// `GetSystemTimePreciseAsFileTime`, the same clock at counter precision.
pub extern "system" fn GetSystemTimePreciseAsFileTime(at: *mut FILETIME) {
    note(PRECISE_FILETIME);
    if at.is_null() {
        return;
    }
    if !calendar_steered() {
        // SAFETY: not null, and the host fills what it is given.
        return unsafe { host_get_system_time_precise_as_file_time(at) };
    }
    // SAFETY: not null, and `as_filetime` returns one FILETIME.
    unsafe { *at = as_filetime(filetime_now()) };
}

/// The calendar split of a FILETIME, through the host's own conversion.
fn system_time_of(ticks: i64) -> Option<SYSTEMTIME> {
    let at = as_filetime(ticks);
    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: both operands are ours and live for the call.
    if unsafe { FileTimeToSystemTime(&at, &mut st) } == 0 {
        return None;
    }
    Some(st)
}

/// The machine's local offset in 100-nanosecond steps, read once, so a steered
/// `GetLocalTime` keeps this zone instead of answering in UTC.
static LOCAL_BIAS: LazyLock<i64> = LazyLock::new(|| {
    let blank = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let mut utc = blank;
    let mut local = blank;
    // SAFETY: two live SYSTEMTIMEs the host fills.
    let both = unsafe {
        host_get_system_time(&mut utc);
        host_get_local_time(&mut local);
        (to_filetime(&utc), to_filetime(&local))
    };
    match both {
        (Some(u), Some(l)) => l.saturating_sub(u),
        // No usable reading: answer in UTC rather than shift the date wrong.
        _ => 0,
    }
});

/// A SYSTEMTIME back to 100-nanosecond steps (the host refuses an out-of-range
/// date, which is why this can answer `None`).
fn to_filetime(st: &SYSTEMTIME) -> Option<i64> {
    let mut at = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: both operands are live for the call.
    if unsafe { SystemTimeToFileTime(st, &mut at) } == 0 {
        return None;
    }
    Some(((u64::from(at.dwHighDateTime) << 32) | u64::from(at.dwLowDateTime)) as i64)
}

/// `GetSystemTime`: the steered date broken into fields.
pub extern "system" fn GetSystemTime(st: *mut SYSTEMTIME) {
    note(SYSTEM_TIME);
    if st.is_null() {
        return;
    }
    if !calendar_steered() {
        // SAFETY: not null, and the host fills what it is given.
        return unsafe { host_get_system_time(st) };
    }
    match system_time_of(filetime_now()) {
        // SAFETY: not null, and one SYSTEMTIME was converted.
        Some(v) => unsafe { *st = v },
        // The conversion has no business failing on this date; if it does, the
        // host's own answer is better than a zeroed one.
        None => unsafe { host_get_system_time(st) },
    }
}

/// `GetLocalTime`: the same, shifted by the machine's own offset.
pub extern "system" fn GetLocalTime(st: *mut SYSTEMTIME) {
    note(LOCAL_TIME);
    if st.is_null() {
        return;
    }
    if !calendar_steered() {
        // SAFETY: not null, and the host fills what it is given.
        return unsafe { host_get_local_time(st) };
    }
    match system_time_of(filetime_now().saturating_add(*LOCAL_BIAS)) {
        // SAFETY: not null, and one SYSTEMTIME was converted.
        Some(v) => unsafe { *st = v },
        None => unsafe { host_get_local_time(st) },
    }
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "clock",
        dlls: &[
            "api-ms-win-core-profile-*",
            "api-ms-win-core-sysinfo-*",
            "msvcp140.dll",
            "msvcp140d.dll",
        ],
        exports: vec![
            hle_export!(QueryPerformanceCounter),
            hle_export!(QueryPerformanceFrequency),
            hle_export!(GetTickCount64),
            hle_export!(GetSystemTimeAsFileTime),
            hle_export!(GetSystemTimePreciseAsFileTime),
            hle_export!(GetSystemTime),
            hle_export!(GetLocalTime),
            hle_export!(_Query_perf_counter),
            hle_export!(_Query_perf_frequency),
            hle_export!(_Xtime_get_ticks),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads of one door so far. The module keeps no public counter API: a run
    /// reports through the log lines `note` writes.
    fn count(door: usize) -> u64 {
        CALLS[door].load(Ordering::Relaxed)
    }

    #[test]
    fn ticks_keep_the_counters_ratios() {
        // The common 10 MHz counter: one tick per tenth of a microsecond.
        assert_eq!(ticks(1_000_000, 10_000_000), 10_000_000);
        assert_eq!(ticks(1, 10_000_000), 10);
        // A coarse counter cannot report less than one tick: 1 µs of a 1 kHz
        // counter is nothing, and a whole millisecond is one.
        assert_eq!(ticks(1, 1_000), 0);
        assert_eq!(ticks(1_000, 1_000), 1);
        // A 3.5 MHz counter over an hour, without overflowing u64 microseconds.
        assert_eq!(ticks(3_600_000_000, 3_500_000), 12_600_000_000);
    }

    #[test]
    fn an_absurd_frequency_still_names_a_counter() {
        assert_eq!(ticks(5, 0), 50);
        assert_eq!(ticks(5, -1), 50);
    }

    /// What each spelling of the variable does to the title's clock.
    #[test]
    fn only_a_number_of_microseconds_steers_the_clock() {
        assert_eq!(step_of("33333"), Some(33333));
        assert_eq!(step_of(" 33333 "), Some(33333), "spaces are ours");
        assert_eq!(step_of("0"), Some(0), "zero freezes, it does not unset");
        assert_eq!(step_of(""), None);
        assert_eq!(step_of("off"), None);
        assert_eq!(step_of("REAL"), None, "the words are case-insensitive");
        assert_eq!(step_of("33ms"), None, "not a number, so not a step");
        assert_eq!(step_of("-1"), None, "the clock has no negative step");
    }

    /// The link between the census and the code: every clock the title imports
    /// is served by this module, under the DLL name it imports it from.
    #[test]
    fn the_clock_answers_every_door_the_title_imports() {
        let m = module();
        for dll in [
            "api-ms-win-core-profile-l1-1-0.dll",
            "api-ms-win-core-sysinfo-l1-1-0.dll",
            "api-ms-win-core-sysinfo-l1-2-0.dll",
            "MSVCP140.dll",
            "msvcp140d.dll",
        ] {
            assert!(
                m.serves(dll),
                "{dll} imports a clock this module does not serve"
            );
        }
        for name in DOORS {
            assert!(
                m.exports.iter().any(|e| e.name == name),
                "{name} is imported by the title and not exported here"
            );
        }
        // Through the registry itself, which is how an import is bound.
        assert_eq!(
            crate::registry::lookup("MSVCP140.dll", "_Xtime_get_ticks"),
            Some(_Xtime_get_ticks as *const () as usize)
        );
        assert_eq!(
            crate::registry::lookup(
                "api-ms-win-core-sysinfo-l1-2-0.dll",
                "GetSystemTimePreciseAsFileTime"
            ),
            Some(GetSystemTimePreciseAsFileTime as *const () as usize)
        );
    }

    /// A read is counted while the census is on. Off — the shipped default —
    /// `note` returns before a counter, which is what the price bench below
    /// measures.
    #[test]
    fn each_clock_read_is_counted() {
        CENSUS.store(1, Ordering::Relaxed);
        let before = count(TICK64);
        let ms = GetTickCount64();
        assert!(
            ms > 0,
            "unsteered, the door still answers the host's own count"
        );
        assert_eq!(count(TICK64), before + 1, "the door counts its own read");
        let mut at = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        GetSystemTimeAsFileTime(&mut at);
        assert_eq!(count(AS_FILETIME), 1, "first read of that door is counted");
        assert!(at.dwHighDateTime > 0, "the host still answers a real date");
    }

    /// The claim the determinism gate rests on: the grid advances with the
    /// presentation number, so two runs give the title the same deltas at the
    /// same frame whatever the machine's clock was doing.
    #[test]
    fn the_steered_clock_follows_frames_and_never_turns_back() {
        let step = 33_333;
        assert_eq!(
            grid_us(1, 500, step),
            499 * step,
            "499 presentations name 499 steps, not a value that depends on wall time"
        );
        assert_eq!(
            grid_us(30, 530, step),
            grid_us(1, 501, step),
            "the same number of frames after the anchor reads the same clock"
        );
        assert_eq!(
            grid_us(30, 130, step) - grid_us(30, 30, step),
            100 * step,
            "one step per presentation"
        );
        assert_eq!(
            grid_us(130, 30, step),
            0,
            "a frame count below the anchor cannot move time backwards"
        );
        assert_eq!(
            grid_us(0, u64::MAX, u64::MAX),
            u64::MAX,
            "an absurd step saturates instead of wrapping the clock behind itself"
        );
    }

    /// Only an explicit `0` leaves the calendar doors on the machine; anything
    /// else, including nothing at all, keeps the delivered behaviour.
    #[test]
    fn only_a_zero_returns_the_calendar_doors_to_the_machine() {
        assert!(wall_of(None), "unset: the doors follow the grid");
        assert!(wall_of(Some("1".into())));
        assert!(wall_of(Some("true".into())));
        assert!(
            wall_of(Some(String::new())),
            "an empty value is not a position"
        );
        assert!(!wall_of(Some("0".into())));
        assert!(!wall_of(Some(" 0 ".into())), "spaces are ours");
    }

    /// A steered calendar door is only usable if the number it hands the title
    /// converts: an hour past the machine's own date must still read as a date,
    /// and survive the FILETIME -> SYSTEMTIME -> FILETIME round trip.
    #[test]
    fn a_grid_date_still_names_a_real_day() {
        let now = host_filetime();
        let ahead = now.saturating_add(3_600_000_000i64.saturating_mul(10));
        let _ = system_time_of(now).expect("the machine's own date converts");
        let st = system_time_of(ahead).expect("a date an hour ahead converts");
        // Ten blocks of 3_600_000_000 ticks are one hour (a tick is 100 ns).
        // FILETIME counts those ticks since 1601, so one day is a fixed number of
        // them and a day boundary is a tick quotient. Comparing the raw `wDay`
        // numbers instead failed at midnight between the 30th of November and the
        // 1st of December, where an hour apart reads 29, and it would fail again on
        // the 31st of December for the year.
        const TICKS_PER_DAY: i64 = 86_400_000_000;
        let days = (ahead / TICKS_PER_DAY) - (now / TICKS_PER_DAY);
        assert!(
            (0..=1).contains(&days),
            "one hour cannot move the day by more than one, it moved it by {days}"
        );
        assert!(st.wDay >= 1 && st.wDay <= 31, "the split names a real day");
        let back = to_filetime(&st).expect("the split converts back");
        assert!(
            (back - ahead).abs() <= 10_000,
            "the round trip keeps the date to the millisecond, got {} vs {ahead}",
            back
        );
    }

    /// Only `1` asks for the census; a value that merely looks like a position
    /// does not, because a misspelled switch that silently counted reads would
    /// price a course nobody meant to instrument.
    #[test]
    fn only_a_one_asked_for_the_census() {
        assert!(census_of("1"));
        assert!(census_of(" 1 "), "spaces are ours");
        assert!(!census_of(""), "unset reads as off");
        assert!(!census_of("0"));
        assert!(
            !census_of("true"),
            "the census is not switched on by a word"
        );
        assert!(!census_of("2"));
    }

    /// Prices one clock read the way the title pays it, in seconds of processor.
    ///
    /// The scale comes from a measured course: run 20261130-225120 ended with
    /// `clock reads so far` at 4 303 767 714 reads over 320 s, and 430 377 census
    /// lines in a 181 454 835-byte stderr.log. `COURSE` reads is what the phases
    /// below are multiplied up to.
    ///
    /// Run it alone and out loud:
    /// `cargo test -p gta6-platform --features diagnostics -- --ignored --test-threads=1 --nocapture`
    ///
    /// What this is not: a loop of reads is not the title's access pattern. It
    /// prices the shape of the cost — the host call, two atomic updates per read
    /// on lines every thread writes, and one line of text per ten thousand
    /// reads — not the rest of a frame.
    #[test]
    #[ignore = "bench: le prix d'une lecture d'horloge, ~30 s"]
    fn the_price_of_one_clock_read() {
        use std::io::Write;
        use std::time::Instant;

        /// Reads one 320 s course of the title was counted making.
        const COURSE: u64 = 4_303_767_714;
        /// Reads per thread, one right after the other: worst contention.
        const BURST: u64 = 20_000_000;
        /// Reads per thread at the title's own spacing.
        const SPACED: u64 = 3_000_000;
        /// Nanoseconds to leave between two reads on one thread: `COURSE` reads
        /// over 320 s across twelve threads is one read every ~890 ns. The chain
        /// below is calibrated to land there rather than assumed.
        const TARGET_GAP: f64 = 890.0;
        /// Threads, the count the game's own CPU time was measured at.
        const THREADS: usize = 12;
        /// Census lines `note` builds for `COURSE` reads: one per ten thousand.
        const LINES: u64 = COURSE / 10_000;
        // Processor-seconds the 30/11 courses actually burned, read from their own
        // `samples.csv` (1 897,8 and 2 027,0). This, not the wall clock, is what the
        // census has to fit inside: ~7 cores ran at once, so fitting every read into
        // 320 s of wall time proves nothing about the price of one read.
        const BUDGET_S: f64 = 2_027.0;

        assert!(
            STEP_US.is_none(),
            "GTA6_CLOCK_STEP must be unset: a steered door reads a grid, not the machine"
        );

        /// Seconds of processor the threads spend on `threads * per_thread`
        /// reads. Each thread sums its own elapsed span, so a thread waiting on
        /// a cache line is charged for waiting, which is what the title pays.
        fn price(threads: usize, per_thread: u64, work: &(impl Fn(u64) -> u64 + Sync)) -> f64 {
            let seconds = AtomicU64::new(0);
            let sink = AtomicU64::new(0);
            std::thread::scope(|space| {
                for _ in 0..threads {
                    space.spawn(|| {
                        let at = Instant::now();
                        let mut acc = 0u64;
                        for i in 0..per_thread {
                            acc = acc.wrapping_add(work(i));
                        }
                        sink.store(acc, Ordering::Relaxed);
                        seconds.fetch_add(at.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    });
                }
            });
            std::hint::black_box(sink.load(Ordering::Relaxed));
            seconds.load(Ordering::Relaxed) as f64 / 1e9
        }

        /// One reading of the host's own counter: what this module replaced, and
        /// the floor a door of ours cannot beat.
        fn host_door(_i: u64) -> u64 {
            let mut at = 0i64;
            // SAFETY: an out parameter of eight bytes the host fills.
            unsafe { host_query_performance_counter(&mut at) };
            at as u64
        }

        /// One reading of our door. Whether it also counts the read is the
        /// `CENSUS` cell set around each phase, so both prices come from one body.
        fn our_door(_i: u64) -> u64 {
            let mut at = 0i64;
            QueryPerformanceCounter(&mut at);
            at as u64
        }

        /// `work` followed by `steps` dependent multiplies: the read the title
        /// makes, then the frame work that keeps its threads apart.
        fn chain_after<W: Fn(u64) -> u64 + Sync>(
            work: W,
            steps: u64,
        ) -> impl Fn(u64) -> u64 + Sync {
            move |i| {
                let mut x = work(i);
                for _ in 0..steps {
                    x = x
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                }
                x
            }
        }

        // The gap, measured rather than assumed: how many dependent multiplies
        // put `TARGET_GAP` nanoseconds between two reads on this machine.
        let probe_reads = 200_000;
        let probe_steps = 1_000;
        let probe = price(1, probe_reads, &chain_after(|i| i, probe_steps));
        let ns_per_step = probe * 1e9 / (probe_reads * probe_steps) as f64;
        let steps = (TARGET_GAP / ns_per_step) as u64;
        println!(
            "Un pas de chaine vaut {ns_per_step:.2} ns, donc {steps} visent ~{TARGET_GAP:.0} ns entre \
             deux lectures — le rythme mesure d'une course."
        );

        // The switch, checked before it is priced: an uncounted read must not
        // touch a counter, or the phases below would not be the two states.
        CENSUS.store(0, Ordering::Relaxed);
        let before = count(QPC);
        let mut at = 0i64;
        QueryPerformanceCounter(&mut at);
        assert_eq!(count(QPC), before, "census off: the door counts nothing");
        CENSUS.store(1, Ordering::Relaxed);
        QueryPerformanceCounter(&mut at);
        assert_eq!(count(QPC), before + 1, "census on: the door counts itself");

        // Back to back: twelve threads on the same two cache lines without pause.
        let host_burst = price(THREADS, BURST, &host_door);
        CENSUS.store(0, Ordering::Relaxed);
        let off_burst = price(THREADS, BURST, &our_door);
        CENSUS.store(1, Ordering::Relaxed);
        let on_burst = price(THREADS, BURST, &our_door);
        // At the course's own rhythm: the shape the measurement says the title
        // has, and the one the census's price is read from.
        let host_gap = chain_after(host_door, steps);
        let our_gap = chain_after(our_door, steps);
        let host_spaced = price(THREADS, SPACED, &host_gap);
        CENSUS.store(0, Ordering::Relaxed);
        let off_spaced = price(THREADS, SPACED, &our_gap);
        CENSUS.store(1, Ordering::Relaxed);
        let on_spaced = price(THREADS, SPACED, &our_gap);
        // One thread, back to back: the same read with no other thread wanting
        // the two lines — the floor the census cannot go below.
        CENSUS.store(0, Ordering::Relaxed);
        let host_one = price(1, BURST, &host_door);
        let off_one = price(1, BURST, &our_door);
        CENSUS.store(1, Ordering::Relaxed);
        let on_one = price(1, BURST, &our_door);

        // The line itself, priced on its own. Seeded with the counts a real
        // course reached, so the digits cost what they cost in the log, then
        // built and written one line at a time the way `note` does: unbuffered,
        // because the fmt layer of this project writes each event as it comes.
        for (door, seen) in
            CALLS
                .iter()
                .zip([4_303_700_000u64, 40, 900, 60, 20, 5, 5, 300, 30, 120])
        {
            door.store(seen, Ordering::Relaxed);
        }
        let build = |_: u64| -> u64 { census_line().len() as u64 };
        let path = std::env::temp_dir().join("gta6-clock-census-price.log");
        let mut file = std::fs::File::create(&path).expect("a temp log to price");
        let at = Instant::now();
        for _ in 0..LINES {
            let line = census_line();
            file.write_all(line.as_bytes())
                .expect("write the census line");
            file.write_all(b"\n").expect("end the census line");
        }
        file.flush().expect("flush the census log");
        let bytes = file.metadata().expect("the census log has a size").len();
        drop(file);
        std::fs::remove_file(&path).expect("the priced census log goes away");
        let written = at.elapsed().as_secs_f64();
        let built = price(1, LINES, &build);

        // Prices per read, and the same prices carried up to one course.
        let ns = |seconds: f64, reads: u64| seconds * 1e9 / reads as f64;
        let per_course = |per_read: f64| per_read * COURSE as f64 / 1e9;
        let say = |name: &str, per_read: f64| {
            println!(
                "{name:32} {:>7.1} ns la lecture  {:>7.0} s par course",
                per_read,
                per_course(per_read)
            );
        };
        let burst = (THREADS as u64) * BURST;
        let rhythm = (THREADS as u64) * SPACED;
        let host_burst_ns = ns(host_burst, burst);
        let off_burst_ns = ns(off_burst, burst);
        let on_burst_ns = ns(on_burst, burst);
        let host_ns = ns(host_spaced, rhythm);
        let off_ns = ns(off_spaced, rhythm);
        let on_ns = ns(on_spaced, rhythm);
        let host_one_ns = ns(host_one, BURST);
        let off_one_ns = ns(off_one, BURST);
        let on_one_ns = ns(on_one, BURST);
        println!();
        println!(
            "Une course = {COURSE} lectures comptees, {BUDGET_S:.0} s de processeur mesurees le \
             30/11 (1 897,8 et 2 027,0 dans ses samples.csv)."
        );
        println!("Une thread seule (le plancher sans contention) :");
        say("- la porte de Windows", host_one_ns);
        say("- notre porte, eteint", off_one_ns);
        say("- notre porte, allume", on_one_ns);
        println!("Douze threads, lectures collees (pire contention possible) :");
        say("- la porte de Windows", host_burst_ns);
        say("- notre porte, eteint", off_burst_ns);
        say("- notre porte, allume", on_burst_ns);
        println!();
        println!(
            "Douze threads au rythme de la course ({TARGET_GAP:.0} ns entre deux lectures, chaine de \
             travail comprise dans les trois) : Windows {host_ns:.0} ns, eteint {off_ns:.0} ns, allume \
             {on_ns:.0} ns."
        );
        println!(
            "Le recensement coute {:+.1} ns la lecture seul sur une thread = {:+.0} s par course \
             ({:.1} % du budget) ; {:+.0} ns colle sur douze threads = {:+.0} s par course \
             ({:.0} %) ; {:+.0} ns au rythme de la course = {:+.0} s ({:.0} %).",
            on_one_ns - off_one_ns,
            per_course(on_one_ns - off_one_ns),
            per_course(on_one_ns - off_one_ns) / BUDGET_S * 100.0,
            on_burst_ns - off_burst_ns,
            per_course(on_burst_ns - off_burst_ns),
            per_course(on_burst_ns - off_burst_ns) / BUDGET_S * 100.0,
            on_ns - off_ns,
            per_course(on_ns - off_ns),
            per_course(on_ns - off_ns) / BUDGET_S * 100.0
        );
        // No arithmetic ceiling is claimed here. 4.3 billion reads fitting into 320 s
        // of wall time says nothing about processor-seconds per read, because ~7 cores
        // ran at once. The course's own rate is the paced shape above, so the paced
        // price is the honest upper estimate and the single-thread price is the floor.
        // Which one the title pays depends on how many of its threads read the clock at
        // the same instant — not measured here. A paired course with GTA6_CLOCK_CENSUS=1
        // against GTA6_CLOCK_CENSUS=0 settles it, and cannot move a pixel because
        // counting writes nothing to the image.
        println!(
            "Aucun plafond arithmetique n'est pose : le budget mesure de {:.0} s pour {COURSE} \
             lectures ne plafonne que {:.0} ns la lecture pour TOUT le travail du procede. La course \
             lit {:.1} millions de fois par seconde de mur sur ~7 coeurs, ce qui est le rythme du \
             banc calibre : son prix est l'estimation haute, le prix d'un fil seul est le plancher. \
             Ce qui departage n'est pas mesure ici : combien de fils du titre lisent l'horloge au \
             meme instant. Une paire appariee avec et sans recensement tranche, et ne peut changer \
             un pixel parce que compter n'ecrit rien dans l'image.",
            BUDGET_S,
            BUDGET_S * 1e9 / COURSE as f64,
            COURSE as f64 / 320.0 / 1e6
        );
        println!(
            "Les {LINES} lignes d'une course entiere, sur une thread : {built:.1} s pour les batir, \
             {written:.1} s pour les batire et les ecrire ({bytes} octets). Le stderr.log du 30/11 \
             pesait 181 454 835 octets pour 430 377 lignes, parce que chaque ligne porte aussi \
             l'horodatage, le niveau et la cible."
        );

        // The claim the change rests on, kept as a gate: counting must cost more
        // than not counting on both shapes, or the toggle does nothing.
        assert!(
            on_burst > off_burst,
            "a counted read must cost more than an uncounted one, back to back"
        );
        assert!(on_ns > off_ns, "same at the course's own rhythm");
        assert!(on_one_ns > off_one_ns, "same on one thread alone");
        assert!(
            off_ns <= host_ns * 1.5,
            "uncounted, our door stays near the host's own price: {off_ns} vs {host_ns} ns"
        );
    }
}
