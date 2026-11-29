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
//! `GTA6_RT_SCALE` is the divisor: 1 by default, which keeps every eligible
//! target at the title's own resolution; `2` puts every eligible target at
//! half a side, a quarter of the texels; `3` and `4` go further. Nothing else
//! changes about a frame: no format, no sample count, no mip count.
//!
//! A copy the title records *inside* one of these textures names its pixels
//! through the grids of the two ends, and `list::copy_texture_region` works
//! them out per mip (the cross-grid box), so a shrunk target's copies land
//! where they should; the presented pair (the window's colour and depth,
//! 3840×2160) never shrinks, which is what keeps the picture whole and true
//! to the title's proportions.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::OnceLock;

/// The divisor asked for: 1 by default, so the title's targets keep their
/// full resolution. `GTA6_RT_SCALE=2` makes each eligible target half a side
/// (a quarter of the texels). Both spellings work - a multiplier of the
/// title's grid (`0,5` = half the sides, `0,25` = a quarter) or a plain
/// divisor (`1`, `2`, `3`, `4`) - because the plan was written in multipliers
/// and the code thinks in divisors.
pub(crate) fn factor() -> u32 {
    static ON: OnceLock<u32> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("GTA6_RT_SCALE").ok();
        let factor = requested_factor(asked.as_deref());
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

/// The requested divisor without the process-wide cache, so the native
/// resolution default and both accepted spellings can be tested directly.
fn requested_factor(asked: Option<&str>) -> u32 {
    let asked = asked.map(|v| v.trim().replace(',', "."));
    let asked = asked.as_deref();
    // "0.5" halves the sides: the divisor is its reciprocal. A value
    // between 0 and 1 that is not a clean reciprocal still lands on the
    // closest divisor, and anything else leaves the title's grid alone.
    let factor = match asked.and_then(|v| v.parse::<f64>().ok()) {
        Some(scale) if (0.0..1.0).contains(&scale) => (1.0 / scale).round() as u32,
        Some(whole) => whole as u32,
        // The older integer spelling, kept working.
        None => asked.and_then(|v| v.parse::<u32>().ok()).unwrap_or(1),
    };
    factor.clamp(1, 4)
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

/// The divisor the ceilings ask for, on a texture of this size: the smallest
/// whole divisor that lands both sides under them. A ceiling that cannot be
/// met by a whole divisor (2560 wide capped to 1920 asks for a third, and a
/// third is not whole) is refused with a word - a smaller target that is not
/// on a whole divisor would carry the title's undivided viewports, and that
/// is the cropped frame of 26/11, not a feature. 0: no ceiling asked, or it
/// is already met at the title's own size.
pub(crate) fn caps_divisor(width: u64, height: u32) -> u32 {
    let (cap_w, cap_h) = caps();
    caps_divisor_from(width, height, cap_w, cap_h)
}

/// The same, with the ceilings given - the testable form.
fn caps_divisor_from(width: u64, height: u32, cap_w: u64, cap_h: u32) -> u32 {
    if cap_w == 0 && cap_h == 0 {
        return 0;
    }
    if width <= cap_w.max(2) && height <= cap_h.max(2) {
        return 0;
    }
    for divisor in 2..=4u32 {
        let (w, h) = crate::grid::shrink(width, height, divisor);
        if (cap_w == 0 || w <= cap_w) && (cap_h == 0 || h <= cap_h) {
            return divisor;
        }
    }
    static SAID: OnceLock<()> = OnceLock::new();
    SAID.get_or_init(|| {
        tracing::warn!(
            width,
            height,
            cap_width = cap_w,
            cap_height = cap_h,
            "no whole divisor meets GTA6_RT_SCALE_WIDTH/HEIGHT; the title's size stays"
        );
    });
    0
}

/// The divisor a texture of this size must live by: the render scale asked
/// for, or the one the ceilings demand - whichever divides more. This, and
/// not the ceilings applied to the size alone, is what a shrunk resource
/// records, because every other step (viewports, scissors, copy boxes, read
/// backs) keys on the divisor: a target made smaller without it is the
/// cropped frame of 26/11.
pub(crate) fn effective(width: u64, height: u32) -> u32 {
    let asked = factor();
    let ceilings = caps_divisor(width, height);
    ceilings.max(asked)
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
        // The presented pair (the title's final colour at its display size
        // and the depth it pairs with) never shrinks: the zoomed frame of
        // 26/11 came from a smaller presented source. Only the passes whose
        // result never reaches the screen - shadows, GI, volumetrics -
        // give texels back.
        && !presented(width, height)
}

/// The title's display size, whose colour and depth targets the present
/// reads: the console's own output, whatever the window is.
fn presented(width: u64, height: u32) -> bool {
    (width, height) == (DISPLAY_WIDTH, DISPLAY_HEIGHT)
}

const DISPLAY_WIDTH: u64 = 3840;
const DISPLAY_HEIGHT: u32 = 2160;

/// The size a title texture of `width` by `height` gets on the card, by the
/// divisor [`crate::rtscale::effective`] decided. The ceilings live there
/// too: applied to the size alone they would shrink without a whole divisor
/// and leave the title's viewports undivided.
pub(crate) fn shrink(width: u64, height: u32, factor: u32) -> (u64, u32) {
    crate::grid::shrink(width, height, factor)
}

/// The textures made smaller, and by how much, keyed by the host resource.
/// The value carries the title's size the host resource stands for, so a
/// pass naming its targets can say which grids it mixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(crate) factor: u32,
    pub(crate) width: u64,
    pub(crate) height: u32,
}

static SCALED: OnceLock<Mutex<HashMap<usize, Grid>>> = OnceLock::new();

fn table() -> &'static Mutex<HashMap<usize, Grid>> {
    SCALED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records that a host resource stands for a texture the title believes
/// `factor` times bigger, of `width` by `height` on the title's grid.
pub(crate) fn note(resource: usize, factor: u32, width: u64, height: u32) {
    if factor <= 1 || resource == 0 {
        return;
    }
    table().lock().unwrap_or_else(|e| e.into_inner()).insert(
        resource,
        Grid {
            factor,
            width,
            height,
        },
    );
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
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&resource)
        .map_or(1, |grid| grid.factor)
}

/// The whole grid of a host resource: its divisor and the title's size it
/// stands for. `None` when the resource keeps the title's size or is gone.
pub(crate) fn shape(resource: usize) -> Option<Grid> {
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&resource)
        .copied()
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
/// title's. The maths lives in [`crate::grid::row_pitch`]; this wrapper
/// keeps the call sites of piece 2 (`list.rs::read_back`) on one module.
pub(crate) fn row_pitch(width: u64, element: u64, block: u64) -> u64 {
    crate::grid::row_pitch(width, element, block)
}

/// Where a copy box the title asked for lands in the shrunk host resource.
/// The maths lives in [`crate::grid::copy_box`]; this wrapper keeps the
/// call sites of piece 2 (`list.rs::copy_texture_region`) on one module.
pub(crate) fn copy_box(box_: [u32; 6], host_width: u32, host_height: u32, factor: u32) -> [u32; 6] {
    crate::grid::copy_box(box_, host_width, host_height, factor)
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

// The copy-box and row-pitch tests moved with their maths to `grid.rs`.

#[cfg(test)]
mod tests {
    use super::{
        bound_factor, eligible, forget, note, of, rect, requested_factor, shape, viewport,
    };

    #[test]
    fn the_default_keeps_the_title_grid_and_scaling_stays_opt_in() {
        assert_eq!(requested_factor(None), 1, "native resolution by default");
        assert_eq!(requested_factor(Some("1")), 1);
        assert_eq!(requested_factor(Some("2")), 2);
        assert_eq!(requested_factor(Some("0.5")), 2);
        assert_eq!(requested_factor(Some("0,25")), 4);
        assert_eq!(requested_factor(Some("0.125")), 4, "the divisor is capped");
        assert_eq!(requested_factor(Some("not a number")), 1);
    }

    #[test]
    fn only_big_single_sample_targets_are_shrunk() {
        assert!(
            !eligible(3, 1, 1, 3840, 2160),
            "the presented colour target never shrinks"
        );
        assert!(
            !eligible(3, 2, 1, 3840, 2160),
            "the depth the present pairs with neither"
        );
        assert!(eligible(3, 5, 1, 2560, 1440), "a colour target with UAV");
        assert!(
            eligible(3, 2, 1, 4096, 4096),
            "a shadow map of another size"
        );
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
        note(address, 2, 3840, 2160);
        assert_eq!(of(address), 2);
        assert_eq!(
            shape(address).map(|g| (g.factor, g.width, g.height)),
            Some((2, 3840, 2160)),
            "the grid carries the title's size for the logs"
        );
        note(address, 1, 3840, 2160);
        assert_eq!(of(address), 2, "a full-size note does not overwrite one");
        forget(address);
        assert_eq!(of(address), 1, "the address is free again");
        assert_eq!(shape(address), None);
    }

    #[test]
    fn a_ceiling_becomes_a_whole_divisor_or_is_refused() {
        use super::caps_divisor_from as from;
        // 4K capped to 1920x1080: the divisor 2 lands exactly on the caps.
        assert_eq!(from(3840, 2160, 1920, 1080), 2);
        // 2560x1440 capped to 1920x1080: a third is not whole; the divisor
        // 2 gives 1280x720, under the caps and on whole texels.
        assert_eq!(from(2560, 1440, 1920, 1080), 2);
        // 2560x1440 capped to 2000: divisor 2 gives 1280, under 2000.
        assert_eq!(from(2560, 1440, 2000, 0), 2);
        // A width ceiling alone.
        assert_eq!(from(3840, 2160, 1920, 0), 2);
        // Already under the caps: nothing to divide.
        assert_eq!(from(1920, 1080, 1920, 1080), 0);
        assert_eq!(from(1280, 720, 1920, 1080), 0);
        // No ceiling asked.
        assert_eq!(from(3840, 2160, 0, 0), 0);
        // 5120 wide capped to 1920: divisor 3 gives 1706, under; 4 gives
        // 1280. The smallest whole divisor that meets the cap is 3.
        assert_eq!(from(5120, 2160, 1920, 1080), 3);
        // Beyond the divisor range the ceilings are refused, not faked.
        assert_eq!(
            from(7680, 4320, 640, 360),
            0,
            "no divisor 12 exists to give"
        );
    }
}
