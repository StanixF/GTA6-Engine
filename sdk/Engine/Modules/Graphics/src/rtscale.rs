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

/// The divisor asked for: 1 (off) unless `GTA6_RT_SCALE` says 2, 3 or 4.
pub(crate) fn factor() -> u32 {
    static ON: OnceLock<u32> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("GTA6_RT_SCALE")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(1);
        let factor = asked.clamp(1, 4);
        if factor != 1 {
            tracing::info!(
                factor,
                "render targets made smaller for the card (GTA6_RT_SCALE)"
            );
        }
        factor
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

/// The size a title texture of `width` by `height` gets on the card.
pub(crate) fn shrink(width: u64, height: u32, factor: u32) -> (u64, u32) {
    (u64::from(side(width as u32, factor)), side(height, factor))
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
