//! The correspondence between the title's grid and the host's smaller one.
//!
//! Two grids live side by side once [`crate::rtscale`] shrinks a render
//! target: the one the title names in its commands, and the one the host
//! resource actually holds. The maths of that correspondence is collected
//! here, stated apart from any caller, because its failures are silent - a
//! box copied beside the resource draws nothing, a row pitch told the
//! title's width writes past every row, and a texture-to-texture copy
//! between different grids is the invalid command the host refuses
//! (`a host command list did not close, 0x80070057`, 26/11).
//!
//! Nothing here reads the environment or the device: the functions take
//! every size they need, so the same maths serves the render scale today
//! and the partial uploads of the dirty-ranges step tomorrow.

/// The shrunk side of an axis: rounded down to an even number so a mip chain
/// and a half-size copy both land on whole texels, and never below two.
pub(crate) fn side(v: u32, factor: u32) -> u32 {
    if factor <= 1 {
        return v;
    }
    ((v / factor) & !1).max(2)
}

/// The size a title texture of `width` by `height` takes on the card, by the
/// divisor alone. The ceilings (`GTA6_RT_SCALE_WIDTH`/`_HEIGHT`) are not
/// applied here: a ceiling that shrank without a whole divisor would leave
/// the title's viewports undivided on a smaller target (the cropped frame of
/// 26/11), so the divisor they ask for is decided by
/// [`crate::rtscale::effective`] and arrives here already whole.
pub(crate) fn shrink(width: u64, height: u32, factor: u32) -> (u64, u32) {
    let w = side(width as u32, factor);
    let h = side(height, factor);
    (u64::from(w), h)
}

/// The mips a texture of `width` by `height` can carry: the full chain of
/// its largest side. A shrunk host texture keeps the title's mip count only
/// while this chain still holds it - the title's views and copies name
/// every mip, and a chain the shrunken side cannot carry is an invalid
/// resource (`MipLevels is 12 when Width is 1024`, the run of 20:25).
pub(crate) fn mips(width: u64, height: u32) -> u32 {
    let largest = width.max(u64::from(height)).max(1).min(u64::from(u32::MAX)) as u32;
    32 - largest.leading_zeros()
}

/// Bytes per row of a placed footprint, for the host's width and not the
/// title's (256-byte rows, `block` texels per `element` bytes). A copy told
/// the title's pitch while landing in a shrunk resource writes past every
/// row: at 3840 against a host 1920, 15 360 bytes where 7 680 exist.
pub(crate) fn row_pitch(width: u64, element: u64, block: u64) -> u64 {
    let row = (width / block.max(1)) * element.max(1);
    row.max(1).next_multiple_of(256)
}

/// Where a copy box the title asked for lands in the shrunk host resource:
/// the near corner floors, the far corner ceils (a region of title texels
/// must cover at least one host texel), both clamped to the host's own grid.
/// The depth range goes across untouched: the scale divides rows and columns,
/// not array slices. `factor` 1 is the identity.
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

/// The source region a texture-to-texture copy must use when the two sides
/// do not share a grid: D3D12 asks for identical regions, so the title's
/// whole-face copy (no box) is invalid the moment one side is shrunk, and
/// the only region that stays valid in both directions is the one both
/// hosts share - the smaller side, taken from each one's origin.
///
/// The box rides in the destination's own units: `block` is the width of a
/// compression block in texels (1 for a plain format), and a
/// block-compressed destination reads box coordinates in blocks. A
/// destination bigger than its source (the bake chains of the 20:41 run: a
/// render target shrunk, its block-compressed texture not) fills the
/// destination's corner with what the source holds.
///
/// `None` when the grids match - the title's box is already valid. Only the
/// mismatch of divisors calls for it: two hosts of different sizes on the
/// title's own grid (a level texture copied into an atlas subresource) is
/// a valid whole-face copy, and boxing it breaks it (the run of 20:49).
/// The region two grids share, in the destination's units (block-aligned):
/// the copy of a source and a destination living by different divisors.
/// Side-lined for now (the copy's own clamp covers the same-divisor case);
/// back the day a copy between two different divisors shows up.
#[allow(dead_code)]
pub(crate) fn between_grids(
    source_width: u64,
    source_height: u32,
    destination_width: u64,
    destination_height: u32,
    block: u32,
) -> Option<[u32; 6]> {
    let shared_w = source_width.min(destination_width);
    let shared_h = u64::from(source_height).min(u64::from(destination_height));
    if source_width == destination_width && source_height == destination_height {
        return None;
    }
    let block = u64::from(block.max(1));
    Some([
        0,
        0,
        shared_w.div_ceil(block) as u32,
        shared_h.div_ceil(block) as u32,
        0,
        1,
    ])
}

#[cfg(test)]
mod tests {
    use super::{between_grids, copy_box, mips, row_pitch, shrink, side};

    #[test]
    fn sides_land_on_whole_texels() {
        assert_eq!(side(3840, 2), 1920);
        assert_eq!(side(2160, 2), 1080);
        assert_eq!(side(2160, 3), 720, "an even number of texels");
        assert_eq!(side(1, 2), 2, "never below two texels");
        assert_eq!(side(3840, 1), 3840, "off means off");
    }

    #[test]
    fn shrink_applies_the_divisor_alone() {
        assert_eq!(shrink(3840, 2160, 2), (1920, 1080));
        assert_eq!(shrink(3440, 1440, 4), (860, 360));
        assert_eq!(shrink(3840, 2160, 1), (3840, 2160), "off means off");
    }

    #[test]
    fn a_mip_chain_counts_its_largest_side() {
        assert_eq!(
            mips(2048, 2048),
            12,
            "the texture the run of 20:25 asked for"
        );
        assert_eq!(mips(1024, 1024), 11, "what its shrunk side can carry");
        assert_eq!(mips(1920, 1080), 11);
        assert_eq!(mips(1, 1), 1);
        assert_eq!(mips(3840, 2160), 12);
    }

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

    #[test]
    fn the_same_grid_needs_no_replacement_box() {
        assert_eq!(
            between_grids(2560, 1440, 2560, 1440, 1),
            None,
            "the title's whole-face copy is already valid"
        );
    }

    #[test]
    fn a_shrunk_side_takes_the_destination_from_the_source_s_origin() {
        assert_eq!(
            between_grids(2560, 1440, 1280, 720, 1),
            Some([0, 0, 1280, 720, 0, 1]),
            "the cross-grid copy the host refused on 26/11"
        );
        assert_eq!(
            between_grids(3840, 2160, 1920, 1080, 1),
            Some([0, 0, 1920, 1080, 0, 1])
        );
    }

    #[test]
    fn a_source_smaller_than_its_destination_fills_the_corner() {
        assert_eq!(
            between_grids(1024, 1024, 2048, 2048, 1),
            Some([0, 0, 1024, 1024, 0, 1]),
            "the bake copy of the run of 20:41: the source is the shrunk side"
        );
        assert_eq!(
            between_grids(1024, 1024, 2048, 2048, 4),
            Some([0, 0, 256, 256, 0, 1]),
            "a block-compressed destination reads the box in blocks"
        );
    }
}
