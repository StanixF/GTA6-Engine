//! Lower the card's work by rendering the title's big targets smaller.
//!
//! The title asks for what it asks for: the game's own settings and the
//! console's mode list do not move its internal size (measured 26/11/2026:
//! with `GTA6_DISPLAY_MODE=1920x1080` declared, the title still presented a
//! 3840x2160 texture). The last place that decides how many texels the card
//! shades is the host resource made for a title texture, so the scale lives
//! there: [`crate::resource::host_texture_as`] shrinks the big render
//! targets, and [`crate::draw`] divides the viewports and the scissors of
//! the passes that write into them. The pixels the title means to draw are
//! all drawn, on a smaller grid; the present stretches the result to the
//! window, as it already does for a 16:9 source on a 21:9 screen.
//!
//! `GTA6_RT_SCALE` is the divisor: unset or `1` keeps every target at the
//! title's size (the delivered default), `2` halves each side (a quarter of
//! the texels), `3` and `4` go further. Nothing else changes about a frame:
//! no format, no sample count, no mip count.
//!
//! What this does not do yet, and what the next slice has to: a copy the
//! title records *inside* one of these textures names its pixels in the
//! title's grid, and nothing here moves those boxes. Until that is done the
//! switch stays off, and a run with it on shows the passes that copy a
//! scaled target in the wrong place.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::OnceLock;

/// The divisor asked for: 1 (off) unless `GTA6_RT_SCALE` says otherwise. Both
/// spellings work - a multiplier of the title's grid (`0,5` = half the sides,
/// `0,25` = a quarter) or a plain divisor (`2`, `3`, `4`) - because the plan
/// was written in multipliers and the code thinks in divisors.
pub(crate) fn factor() -> u32 {
    static ON: OnceLock<u32> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("GTA6_RT_SCALE")
            .ok()
            .map(|v| v.trim().replace(',', "."));
        // "0.5" halves the sides: the divisor is its reciprocal. A value
        // between 0 and 1 that is not a clean reciprocal still lands on the
        // closest divisor, and anything else leaves the title's grid alone.
        let factor = match asked.as_deref().and_then(|v| v.parse::<f64>().ok()) {
            Some(scale) if (0.0..1.0).contains(&scale) => (1.0 / scale).round() as u32,
            Some(whole) => whole as u32,
            // The older integer spelling, kept working.
            None => asked
                .as_deref()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1),
        }
        .clamp(1, 4);
        if factor != 1 {
            let (cap_w, cap_h) = caps();
            tracing::info!(
                factor,
                cap_width = cap_w,
                cap_height = cap_h,
                "render targets made smaller for the card (GTA6_RT_SCALE)"
            );
        }
        factor
    })
}

/// `GTA6_RT_SCALE_WIDTH` / `_HEIGHT`: a ceiling in texels the divisor alone
/// cannot say ("never wider than 1920, never taller than 1080"), so a 4K and a
/// 2560-wide target land on the same grid. Zero means no ceiling.
pub(crate) fn caps() -> (u64, u32) {
    static ON: OnceLock<(u64, u32)> = OnceLock::new();
    *ON.get_or_init(|| {
        let read = |name: &str| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        (
            read("GTA6_RT_SCALE_WIDTH"),
            read("GTA6_RT_SCALE_HEIGHT") as u32,
        )
    })
}

/// The console's resource flags: 1 colour target, 2 depth target.
const TARGET: u32 = 1;
const DEPTH: u32 = 2;
/// `D3D12_RESOURCE_DIMENSION_TEXTURE2D` in the console's numbering.
const TEXTURE2D: u32 = 3;
/// Only plain 2D targets of at least this size are shrunk: below it a target
/// is a mask, a shadow or a UI element, and those lose more from softening
/// than the frame gains from the texels saved.
const SMALLEST_WIDTH: u64 = 1920;
const SMALLEST_HEIGHT: u32 = 1080;

/// Whether a title texture of this shape is worth shrinking.
pub(crate) fn eligible(
    dimension: u32,
    flags: u32,
    sample_count: u32,
    width: u64,
    height: u32,
) -> bool {
    dimension == TEXTURE2D
        && sample_count <= 1
        && flags & (TARGET | DEPTH) != 0
        && width >= SMALLEST_WIDTH
        && height >= SMALLEST_HEIGHT
}

/// The shrunk side of an axis: rounded down to an even number so a mip chain
/// and a half-size copy both land on whole texels, and never below two.
pub(crate) fn side(v: u32, factor: u32) -> u32 {
    if factor <= 1 {
        return v;
    }
    ((v / factor) & !1).max(2)
}

/// The size a title texture of `width` by `height` gets on the card: the
/// divisor, then the ceiling asked for by `GTA6_RT_SCALE_WIDTH`/`_HEIGHT`.
pub(crate) fn shrink(width: u64, height: u32, factor: u32) -> (u64, u32) {
    let (cap_w, cap_h) = caps();
    let w = side(width as u32, factor);
    let h = side(height, factor);
    let w = if cap_w > 0 {
        w.min(cap_w.max(2) as u32)
    } else {
        w
    };
    let h = if cap_h > 0 { h.min(cap_h.max(2)) } else { h };
    (u64::from(w), h)
}

/// The textures made smaller, and by how much, keyed by the host resource.
static SCALED: OnceLock<Mutex<HashMap<usize, u32>>> = OnceLock::new();

fn table() -> &'static Mutex<HashMap<usize, u32>> {
    SCALED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records that a host resource stands for a texture the title believes
/// `factor` times bigger.
pub(crate) fn note(resource: usize, factor: u32) {
    if factor <= 1 || resource == 0 {
        return;
    }
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(resource, factor);
}

/// Forgets a host resource the title has released, so its address cannot be
/// read as the divisor of the next texture placed there.
pub(crate) fn forget(resource: usize) {
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&resource);
}

/// The divisor of a host resource: 1 when it keeps the title's size.
pub(crate) fn of(resource: usize) -> u32 {
    *table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&resource)
        .unwrap_or(&1)
}

/// The divisor of a pass that binds several targets at once: one grid when
/// they all share it, the title's own grid the moment one of them differs,
/// because writing two targets of different sizes in one pass would split
/// the frame between two grids.
pub(crate) fn bound_factor(factors: &[u32]) -> u32 {
    let mut best = 1u32;
    let mut plain = false;
    for &f in factors {
        if f == 1 {
            plain = true;
        } else if best != 1 && f != best {
            return 1;
        } else if best == 1 {
            best = f;
        }
    }
    if plain && best != 1 { 1 } else { best }
}

// The grid of the pass being recorded. A command list is recorded by one
// thread, and binding the targets comes before the viewports of the pass, so
// a thread-local cell carries the answer from `crate::draw::State::set_targets`
// to the setters.
thread_local! {
    static CURRENT: Cell<u32> = const { Cell::new(1) };
}

/// Says which grid the pass now being recorded writes on.
pub(crate) fn set_current(factor: u32) {
    CURRENT.with(|c| c.set(factor.max(1)));
}

/// The grid of the pass now being recorded: 1 when nothing was shrunk.
pub(crate) fn current() -> u32 {
    CURRENT.with(Cell::get)
}

/// A viewport of the title, moved onto the smaller grid. A viewport that
/// would vanish is kept one texel wide rather than closed: a pass that draws
/// nothing is a bug, a pass that draws one column is only ugly.
pub(crate) fn viewport(x: f32, y: f32, w: f32, h: f32, factor: u32) -> (f32, f32, f32, f32) {
    if factor <= 1 {
        return (x, y, w, h);
    }
    let f = factor as f32;
    (
        x / f,
        y / f,
        (w / f).max(if w > 0.0 { 1.0 } else { 0.0 }),
        (h / f).max(if h > 0.0 { 1.0 } else { 0.0 }),
    )
}

/// A scissor rectangle of the title, moved onto the smaller grid.
pub(crate) fn rect(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    factor: u32,
) -> (i32, i32, i32, i32) {
    if factor <= 1 {
        return (left, top, right, bottom);
    }
    let down = |v: i32| (i64::from(v) / i64::from(factor)) as i32;
    (down(left), down(top), down(right), down(bottom))
}

/// Bytes per row of a placed footprint, for the host's width and not the
/// title's (256-byte rows, `block` texels per `element` bytes). A copy told
/// the title's pitch while landing in a shrunk resource writes past every
/// row: at 3840 against a host 1920, 15 360 bytes where 7 680 exist.
///
/// Used by piece 2 in `list.rs::read_back`, where a shrunk source must be
/// read at the host's rows rather than the title's (26/11).
pub(crate) fn row_pitch(width: u64, element: u64, block: u64) -> u64 {
    let row = (width / block.max(1)) * element.max(1);
    row.max(1).next_multiple_of(256)
}

/// Where a copy box the title asked for lands in the shrunk host resource:
/// the near corner floors, the far corner ceils (a region of title texels
/// must cover at least one host texel), both clamped to the host's own grid.
/// The depth range goes across untouched: the scale divides rows and columns,
/// not array slices. `factor` 1 is the identity, and this is the maths piece 2
/// of `GTA6_RT_SCALE` needs - stated and tested apart from the copy call,
/// because a box copied beside the resource is invisible until it is seen.
pub(crate) fn copy_box(box_: [u32; 6], host_width: u32, host_height: u32, factor: u32) -> [u32; 6] {
    let [left, top, right, bottom, front, back] = box_;
    if factor <= 1 {
        return box_;
    }
    let f = i64::from(factor);
    let keep = |lo: u32, hi: u32, span: u32| -> (u32, u32) {
        let mut lo = ((i64::from(lo) / f) as u32).min(span);
        let mut hi = hi.div_ceil(factor).min(span);
        if hi <= lo {
            lo = lo.min(span.saturating_sub(1));
            hi = (lo + 1).min(span);
        }
        (lo, hi)
    };
    let (left, right) = keep(left, right, host_width);
    let (top, bottom) = keep(top, bottom, host_height);
    [left, top, right, bottom, front, back]
}

/// Counts the copies whose destination is a target the scale would shrink,
/// so piece 2 is sized by what the title actually copies rather than by a
/// guess (`GTA6_COPY_CENSUS=1`; diagnostics; changes nothing when off).
///
/// `texels` is the box's area and `element` the bytes a texel takes, so the
/// running total is the volume a re-derived footprint would have to place.
/// Only `copy_texture_region` is counted, not its `_x` sibling.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn census(width: u64, height: u32, flags: u32, samples: u32, texels: u64, element: u64) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("GTA6_COPY_CENSUS").is_some_and(|v| v == "1")) {
        return;
    }
    if !eligible(3, flags, samples, width, height) {
        return;
    }
    static COPIES: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    static TARGETS: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let copies = COPIES.fetch_add(1, Ordering::Relaxed) + 1;
    let bytes = BYTES.fetch_add(texels.saturating_mul(element), Ordering::Relaxed)
        + texels.saturating_mul(element);
    let named = {
        let mut seen = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
        seen.insert(format!("{width}x{height}"));
        seen.len()
    };
    if copies <= 4 || copies.is_multiple_of(4096) {
        tracing::info!(
            copies,
            frame = crate::frame::current(),
            mb_total = bytes >> 20,
            targets = named,
            largest = format!("{width}x{height}"),
            "copies land in a target the render scale would shrink"
        );
    }
}

#[cfg(test)]
mod tests_copy_geometry {
    use super::{copy_box, row_pitch};

    #[test]
    fn a_box_off_the_scale_is_the_title_s_own() {
        assert_eq!(
            copy_box([10, 20, 30, 40, 0, 1], 1920, 1080, 1),
            [10, 20, 30, 40, 0, 1]
        );
    }

    #[test]
    fn a_whole_frame_shrinks_to_the_whole_host_target() {
        assert_eq!(
            copy_box([0, 0, 3840, 2160, 0, 1], 1920, 1080, 2),
            [0, 0, 1920, 1080, 0, 1],
            "the colour copy of a present-sized target"
        );
        assert_eq!(
            copy_box([0, 0, 3840, 2160, 0, 1], 960, 540, 4),
            [0, 0, 960, 540, 0, 1]
        );
    }

    #[test]
    fn a_part_of_the_frame_covers_at_least_what_it_touched() {
        // 100..1100 columns: texels 100-1099 belong to host columns 50-549,
        // and 50..551 (an odd far edge) still needs its last column.
        assert_eq!(
            copy_box([100, 50, 1100, 551, 0, 1], 1920, 1080, 2),
            [50, 25, 550, 276, 0, 1]
        );
        assert_eq!(
            &copy_box([0, 0, 7, 7, 0, 1], 1920, 1080, 4)[..4],
            &[0, 0, 2, 2],
            "seven texels at a quarter are two, not one: the far edge rounds up"
        );
    }

    #[test]
    fn a_single_texel_never_closes_a_copy() {
        assert_eq!(
            copy_box([101, 101, 102, 102, 0, 1], 1920, 1080, 4),
            [25, 25, 26, 26, 0, 1]
        );
        assert_eq!(
            copy_box([99, 99, 100, 100, 0, 1], 1920, 1080, 2)[2],
            50,
            "an empty far corner keeps one column"
        );
    }

    #[test]
    fn a_box_beyond_the_title_is_clamped_to_the_host_grid() {
        assert_eq!(
            copy_box([4000, 2200, 4100, 2300, 0, 1], 1920, 1080, 2),
            [1919, 1079, 1920, 1080, 0, 1],
            "clamped, never outside the resource"
        );
    }

    #[test]
    fn rows_follow_the_host_not_the_title() {
        assert_eq!(row_pitch(1920, 4, 1), 7_680, "RGBA8 at half the width");
        assert_eq!(
            row_pitch(3840, 4, 1),
            15_360,
            "the title's own row - twice as far"
        );
        assert_eq!(row_pitch(1365, 4, 1), 5_632, "a ragged width rounds to 256");
        assert_eq!(
            row_pitch(256, 8, 4),
            512,
            "a 4x4 block format counts blocks"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{bound_factor, eligible, forget, note, of, rect, shrink, side, viewport};

    #[test]
    fn only_big_single_sample_targets_are_shrunk() {
        assert!(
            eligible(3, 1, 1, 3840, 2160),
            "the colour target of the frame"
        );
        assert!(eligible(3, 2, 1, 3840, 2160), "its depth target");
        assert!(eligible(3, 5, 1, 2560, 1440), "a colour target with UAV");
        assert!(!eligible(3, 1, 4, 3840, 2160), "MSAA keeps its own grid");
        assert!(
            !eligible(3, 0, 1, 3840, 2160),
            "a sampled texture is not a target"
        );
        assert!(!eligible(3, 1, 1, 1280, 720), "a small target stays sharp");
        assert!(!eligible(3, 1, 1, 3840, 800), "a short target stays sharp");
        assert!(!eligible(4, 1, 1, 3840, 2160), "only 2D textures");
    }

    #[test]
    fn sides_land_on_whole_texels() {
        assert_eq!(side(3840, 2), 1920);
        assert_eq!(side(2160, 2), 1080);
        assert_eq!(side(2160, 3), 720, "an even number of texels");
        assert_eq!(side(1, 2), 2, "never below two texels");
        assert_eq!(side(3840, 1), 3840, "off means off");
        assert_eq!(shrink(3840, 2160, 2), (1920, 1080));
        assert_eq!(shrink(3440, 1440, 4), (860, 360));
    }

    #[test]
    fn a_pass_between_two_grids_is_left_alone() {
        assert_eq!(bound_factor(&[]), 1);
        assert_eq!(bound_factor(&[1, 1]), 1);
        assert_eq!(bound_factor(&[2, 2, 2]), 2);
        assert_eq!(bound_factor(&[1, 2]), 1, "a full-size target mixed in");
        assert_eq!(bound_factor(&[3, 3, 1]), 1, "the same, the other way round");
        assert_eq!(
            bound_factor(&[2, 3]),
            1,
            "two different grids cannot share a pass"
        );
    }

    #[test]
    fn viewports_and_scissors_follow_the_grid() {
        assert_eq!(
            viewport(0.0, 0.0, 3840.0, 2160.0, 2),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!(
            viewport(640.0, 360.0, 1280.0, 720.0, 2),
            (320.0, 180.0, 640.0, 360.0)
        );
        assert_eq!(
            viewport(0.0, 0.0, 1.0, 1.0, 2),
            (0.0, 0.0, 1.0, 1.0),
            "one texel stays one texel"
        );
        assert_eq!(
            viewport(0.0, 0.0, 3840.0, 2160.0, 1),
            (0.0, 0.0, 3840.0, 2160.0),
            "off means off"
        );
        assert_eq!(rect(0, 0, 3840, 2160, 2), (0, 0, 1920, 1080));
        assert_eq!(rect(100, 200, 300, 400, 2), (50, 100, 150, 200));
        assert_eq!(rect(100, 200, 300, 400, 1), (100, 200, 300, 400));
    }

    #[test]
    fn a_released_resource_stops_naming_a_grid() {
        let address = std::ptr::from_ref(&0usize) as usize;
        note(address, 2);
        assert_eq!(of(address), 2);
        note(address, 1);
        assert_eq!(of(address), 2, "a full-size note does not overwrite one");
        forget(address);
        assert_eq!(of(address), 1, "the address is free again");
    }
}
