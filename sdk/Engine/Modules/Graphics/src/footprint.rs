//! Dirty bytes to partial copies: the maths the dirty-ranges step needs.
//!
//! [`crate::watch::writes`] names the 64 KiB pages the title has written
//! since the last take; a refresh today re-detiles and re-hashes the whole
//! staging buffer anyway (185 MB a hitch, measured 26/11). The missing piece
//! is pure arithmetic: a dirty byte range, laid over one subresource's
//! footprints, names whole block rows - and a copy of those rows, aligned
//! the way D3D12 asks, is all that has to move. The traps the README's
//! step-1 list records (a 4 KiB page never falls on a 4x4 block boundary in
//! BC1-BC7; row and depth pitch recomputed from the host's geometry) are the
//! reason this is stated and tested apart from any caller.
//!
//! Nothing here touches memory, the device, or the environment: the caller
//! hands byte ranges and one subresource's geometry, and receives copy boxes
//! in the subresource's texel grid, clamped to it, never empty.
//
// Not wired yet, like the copy-box maths of ce56c82 was not: the dirty-
// ranges step (README roadmap, step 1) adopts these with its slice, fed by
// `watch::writes`. Its own tests use everything, so the expectations hold
// only outside tests.
#![cfg_attr(not(test), expect(dead_code))]

/// Merge byte ranges that overlap or touch, dropping any contained in an
/// earlier one. Order of the input does not matter; the output is sorted and
/// disjoint, which is what the box mapping below assumes.
pub(crate) fn merge_ranges(ranges: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut sorted = ranges.to_vec();
    sorted.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(sorted.len());
    for &(start, end) in &sorted {
        if start >= end {
            continue;
        }
        match merged.last_mut() {
            // `end` is exclusive, so a range starting at the last one's end
            // touches it: two pages beside each other are one copy, not two.
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Dirty pages as byte ranges: consecutive page numbers coalesce, a gap
/// splits. `page` is the size the watcher reports in (64 KiB here, 4 KiB for
/// the kernel's own answer); a page number names `[n * page, (n + 1) * page)`.
pub(crate) fn page_ranges(pages: &[usize], page: u64) -> Vec<(u64, u64)> {
    let mut numbers: Vec<usize> = pages.to_vec();
    numbers.sort_unstable();
    numbers.dedup();
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for &n in &numbers {
        let (start, end) = (n as u64 * page, (n as u64 + 1) * page);
        match ranges.last_mut() {
            Some(last) if last.1 == start => last.1 = end,
            _ => ranges.push((start, end)),
        }
    }
    ranges
}

/// The geometry of one subresource inside the staging buffer - the numbers a
/// `D3D12_PLACED_SUBRESOURCE_FOOTPRINT` and the layout's row count already
/// hold (texture.rs detiles `row_pitch * rows * depth` bytes at `offset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Plane {
    /// Byte of the subresource's first row in the staging buffer.
    pub offset: u64,
    /// Bytes of one block row, 256-aligned as the footprint says.
    pub row_pitch: u64,
    /// Bytes of one depth slice: `row_pitch * rows` for the layouts the
    /// engine detiles (no inter-slice padding).
    pub depth_pitch: u64,
    /// Block rows of one depth slice.
    pub rows: u32,
    /// Depth slices the subresource spans (1 for 2D).
    pub depth: u32,
    /// Texels one block row covers vertically: 4 in BC1-BC7, 1 for plain
    /// formats.
    pub block_height: u32,
    /// Texel size of the subresource, the box's clamp.
    pub texel_width: u32,
    pub texel_height: u32,
}

/// The dirty byte ranges as copy boxes on the subresource's texel grid:
/// rows whole and block-aligned (`left` 0, `right` the full width - a dirty
/// page touches a row's middle far more often than its edges, and column
/// refinement would buy bytes at the price of one copy per run of rows),
/// `front`/`back` the depth slice each row set belongs to. Boxes are merged
/// where the rows touch. A range outside the subresource is not an error:
/// the buffer holds neighbours' bytes, and they are simply not this plane's.
pub(crate) fn dirty_boxes(dirty: &[(u64, u64)], plane: &Plane) -> Vec<[u32; 6]> {
    let Plane {
        offset,
        row_pitch,
        depth_pitch,
        rows,
        depth,
        block_height,
        texel_width,
        texel_height,
    } = *plane;
    let span = u64::from(depth) * depth_pitch;
    let rows = u64::from(rows);
    let block_height = u64::from(block_height.max(1));
    let mut boxes: Vec<[u32; 6]> = Vec::new();
    for (start, end) in merge_ranges(dirty) {
        // Clip to this subresource's bytes, then name whole block rows.
        let (a, b) = (start.max(offset), end.min(offset + span));
        if a >= b {
            continue;
        }
        let first = (a - offset) / row_pitch;
        let last = (b - 1 - offset) / row_pitch;
        let (slice, row) = (first / rows.max(1), first % rows.max(1));
        let last_slice = last / rows.max(1);
        let last_row = last % rows.max(1);
        if slice != last_slice {
            // Rows never straddle a depth slice: one box per slice touched.
            for s in slice..=last_slice {
                let (from, to) = (
                    if s == slice { row } else { 0 },
                    if s == last_slice { last_row } else { rows - 1 },
                );
                push(
                    &mut boxes,
                    s,
                    from,
                    to,
                    block_height,
                    texel_height,
                    texel_width,
                );
            }
        } else {
            push(
                &mut boxes,
                slice,
                row,
                last_row,
                block_height,
                texel_height,
                texel_width,
            );
        }
    }
    boxes
}

/// One box from a row range inside one depth slice, in texels: the near
/// edge is the first block row's own top (a block row starts on a block
/// boundary by construction), the far edge the last block row's bottom,
/// clamped to the texel grid so a ragged last row never overruns.
fn push(
    boxes: &mut Vec<[u32; 6]>,
    slice: u64,
    from: u64,
    to: u64,
    block_height: u64,
    texel_height: u32,
    texel_width: u32,
) {
    let top = (from * block_height) as u32;
    let bottom = (((to + 1) * block_height) as u32).min(texel_height.max(top));
    if bottom <= top {
        return;
    }
    let box_ = [0, top, texel_width, bottom, slice as u32, slice as u32 + 1];
    match boxes.last_mut() {
        // Rows beside each other in one slice are one copy.
        Some(last) if last[3] == box_[1] && last[4] == box_[4] && last[5] == box_[5] => {
            last[3] = box_[3];
        }
        _ => boxes.push(box_),
    }
}

/// The subresources a dirty byte range set touches: `extents` holds each
/// subresource's byte span in the watched memory, in subresource order.
/// Subresources that read the same bytes - the mip tail's shared block -
/// repeat the same span and dirty together. Ascending indices; a span of no
/// bytes is never dirty.
pub(crate) fn dirty_subresources(ranges: &[(u64, u64)], extents: &[(u64, u64)]) -> Vec<u32> {
    let dirty = merge_ranges(ranges);
    let mut out = Vec::new();
    for (i, &(start, end)) in extents.iter().enumerate() {
        if start < end && dirty.iter().any(|&(a, b)| a < end && start < b) {
            out.push(i as u32);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Plane, dirty_boxes, dirty_subresources, merge_ranges, page_ranges};

    fn plane(offset: u64, row_pitch: u64, rows: u32, depth: u32, block_height: u32) -> Plane {
        Plane {
            offset,
            row_pitch,
            depth_pitch: row_pitch * u64::from(rows),
            rows,
            depth,
            block_height,
            texel_width: 3840,
            texel_height: rows * block_height,
        }
    }

    #[test]
    fn touching_ranges_are_one_disjoint_gaps_are_two() {
        assert_eq!(merge_ranges(&[(0, 100), (100, 200)]), vec![(0, 200)]);
        assert_eq!(
            merge_ranges(&[(0, 100), (200, 300)]),
            vec![(0, 100), (200, 300)]
        );
        assert_eq!(
            merge_ranges(&[(200, 300), (0, 100), (50, 250)]),
            vec![(0, 300)],
            "order does not matter, a range inside another is absorbed"
        );
        assert_eq!(
            merge_ranges(&[(5, 5)]),
            Vec::new(),
            "an empty range is none"
        );
    }

    #[test]
    fn consecutive_pages_coalesce_a_gap_splits() {
        assert_eq!(
            page_ranges(&[7, 8, 9], 65_536),
            vec![(7 * 65_536, 10 * 65_536)]
        );
        assert_eq!(
            page_ranges(&[1, 3], 4096),
            vec![(4096, 8192), (12_288, 16_384)]
        );
        assert_eq!(
            page_ranges(&[4, 4], 65_536),
            vec![(262_144, 327_680)],
            "duplicates"
        );
        assert_eq!(page_ranges(&[], 65_536), Vec::new());
    }

    #[test]
    fn one_page_of_a_4k_rgba8_mip_is_five_rows() {
        // 3840x2160 RGBA8: pitch 15 360, one 64 KiB page covers 4.27 rows.
        let p = plane(0, 15_360, 2160, 1, 1);
        assert_eq!(
            dirty_boxes(&[(0, 65_536)], &p),
            vec![[0, 0, 3840, 5, 0, 1]],
            "65 536 bytes name block rows 0..=4, whole width"
        );
    }

    #[test]
    fn a_page_deep_in_the_mip_names_its_own_rows() {
        let p = plane(0, 15_360, 2160, 1, 1);
        let at = 1000 * 15_360; // row 1000, 5000 bytes in
        assert_eq!(
            dirty_boxes(&[(at, at + 65_536)], &p),
            vec![[0, 1000, 3840, 1005, 0, 1]]
        );
    }

    #[test]
    fn a_bc7_page_aligns_to_whole_block_rows_in_texels() {
        // 3840x2160 BC7: one block row is 4 texels and 960 blocks x 16 B =
        // 15 360 bytes; the 2160 texels are 540 block rows.
        let p = plane(0, 15_360, 540, 1, 4);
        assert_eq!(
            dirty_boxes(&[(0, 65_536)], &p),
            vec![[0, 0, 3840, 20, 0, 1]],
            "five block rows are twenty texels: the copy stays on block lines"
        );
    }

    #[test]
    fn a_ragged_last_block_row_never_overruns_the_grid() {
        // 2178 texels are 545 block rows of which the last holds 2 texels.
        let p = Plane {
            texel_height: 2178,
            ..plane(0, 15_360, 545, 1, 4)
        };
        let at = 544 * 15_360;
        assert_eq!(
            dirty_boxes(&[(at, at + 65_536)], &p),
            vec![[0, 2176, 3840, 2178, 0, 1]],
            "the last block row stops at 2178, not 2180"
        );
    }

    #[test]
    fn neighbours_bytes_are_not_this_planes_error() {
        let p = plane(1 << 20, 15_360, 2160, 1, 1);
        assert_eq!(dirty_boxes(&[(0, 1 << 20)], &p), Vec::<[u32; 6]>::new());
        assert_eq!(
            dirty_boxes(&[(0, (1 << 20) + 15_360)], &p),
            vec![[0, 0, 3840, 1, 0, 1]],
            "only the row that crosses into the subresource"
        );
        assert_eq!(
            dirty_boxes(&[(((1 << 20) + 2160 * 15_360) as u64, 1 << 30)], &p),
            Vec::<[u32; 6]>::new()
        );
    }

    #[test]
    fn two_pages_beside_each_other_are_one_copy_not_two() {
        let p = plane(0, 15_360, 2160, 1, 1);
        assert_eq!(
            dirty_boxes(&[(0, 65_536), (65_536, 131_072)], &p),
            vec![[0, 0, 3840, 9, 0, 1]],
            "131 072 bytes name block rows 0..=8"
        );
    }

    #[test]
    fn rows_never_straddle_a_depth_slice() {
        // A 3840x1080x4 3D texture, RGBA8: one slice is 1080 rows.
        let mut p = plane(0, 15_360, 1080, 4, 1);
        p.texel_height = 1080;
        let at = 1079 * 15_360; // the last row of slice 0
        assert_eq!(
            dirty_boxes(&[(at, at + 65_536)], &p),
            vec![[0, 1079, 3840, 1080, 0, 1], [0, 0, 3840, 4, 1, 2]],
            "the page crosses into slice 1: two boxes, each inside its slice"
        );
    }

    #[test]
    fn a_whole_dirty_subresource_is_one_box() {
        let p = plane(0, 15_360, 2160, 1, 1);
        assert_eq!(
            dirty_boxes(&[(0, 2160 * 15_360)], &p),
            vec![[0, 0, 3840, 2160, 0, 1]]
        );
    }

    #[test]
    fn no_dirty_bytes_no_boxes() {
        let p = plane(0, 15_360, 2160, 1, 1);
        assert_eq!(dirty_boxes(&[], &p), Vec::<[u32; 6]>::new());
    }

    #[test]
    fn only_the_subresources_under_the_dirty_pages() {
        // Three subresources side by side in the watched memory, the third
        // degenerate (no bytes): the dirty page touches the second only.
        let extents = [(0, 1000), (1000, 2000), (2000, 2000)];
        assert_eq!(dirty_subresources(&[(0, 500)], &extents), vec![0]);
        assert_eq!(dirty_subresources(&[(1500, 1600)], &extents), vec![1]);
        assert_eq!(
            dirty_subresources(&[(2000, 3000)], &extents),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn subresources_sharing_bytes_dirty_together() {
        // The mip tail's mips read the same first block; a page inside it
        // names all of them, and none outside.
        let extents = [(0, 65_536), (0, 65_536), (65_536, 1 << 20)];
        assert_eq!(
            dirty_subresources(&[(1000, 2000)], &extents),
            vec![0, 1],
            "the two tail mips, not the level beside them"
        );
        assert_eq!(dirty_subresources(&[(65_536, 70_000)], &extents), vec![2]);
    }

    #[test]
    fn a_range_across_two_subresources_names_both() {
        let extents = [(0, 1000), (1000, 2000)];
        assert_eq!(dirty_subresources(&[(900, 1100)], &extents), vec![0, 1]);
        assert_eq!(dirty_subresources(&[], &extents), Vec::<u32>::new());
    }
}
