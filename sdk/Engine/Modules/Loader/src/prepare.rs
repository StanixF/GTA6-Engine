//! Turns a title's image into something the Windows loader maps but does
//! not run. Pure byte manipulation, so it is testable on any host.

use gta6_pe::layout::{self, dir, dll_flags, file_flags};
use gta6_pe::{ImageInfo, PeError};

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Pe(#[from] PeError),
    #[error("cannot patch image: {0}")]
    Patch(&'static str),
}

/// A patched copy of an image plus everything we need from the original.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Parsed from the *original* bytes: imports, TLS callbacks and entry
    /// point as the title expects them.
    pub info: ImageInfo,
    /// The patched bytes to hand to the Windows loader.
    pub bytes: Vec<u8>,
    /// BLAKE3 of the original bytes: identifies the exact build.
    pub original_hash: blake3::Hash,
}

impl PreparedImage {
    /// File name for the patched copy, unique per original build.
    pub fn file_name(&self) -> String {
        format!("victory-image-{}.dll", &self.original_hash.to_hex()[..16])
    }
}

/// Produces the patched copy. The changes are:
///
/// * `IMAGE_FILE_DLL` set, entry point cleared: the OS maps it like a DLL
///   and calls nothing;
/// * import directory points to its empty terminator and the bound-import
///   directory is cleared: we bind the original slots using `info.imports`;
/// * TLS callback pointer cleared: the OS still allocates static TLS for
///   the image, but callbacks only run when we call them (after binding);
///   its base relocation is made a no-op so the 0 survives a rebase;
/// * `FORCE_INTEGRITY` cleared, checksum zeroed: the copy is unsigned.
pub fn prepare(original: &[u8]) -> Result<PreparedImage, PrepareError> {
    let info = ImageInfo::parse(original)?;
    let mut bytes = original.to_vec();

    let fh = layout::file_header_offset(&bytes).ok_or(PrepareError::Patch("no file header"))?;
    let opt =
        layout::optional_header_offset(&bytes).ok_or(PrepareError::Patch("no optional header"))?;

    let characteristics = info.characteristics | file_flags::DLL;
    write_u16(
        &mut bytes,
        fh + layout::FILE_HEADER_CHARACTERISTICS,
        characteristics,
    )?;
    write_u32(&mut bytes, opt + layout::OPT_ADDRESS_OF_ENTRY_POINT, 0)?;
    write_u32(&mut bytes, opt + layout::OPT_CHECKSUM, 0)?;
    let dll_characteristics = info.dll_characteristics & !dll_flags::FORCE_INTEGRITY;
    write_u16(
        &mut bytes,
        opt + layout::OPT_DLL_CHARACTERISTICS,
        dll_characteristics,
    )?;

    // Windows 10 assigns static TLS to the prepared DLL when its empty
    // import table is present. The parser has already walked one descriptor
    // per module up to the null terminator, regardless of the recorded Size.
    if let Some(at) = layout::data_directory_offset(&bytes, dir::IMPORT) {
        let rva = layout::read_u32(&bytes, at).ok_or(PrepareError::Patch("no import RVA"))?;
        if rva != 0 {
            let terminator = u32::try_from(info.imports.len())
                .ok()
                .and_then(|count| count.checked_mul(IMPORT_DESCRIPTOR_SIZE))
                .and_then(|offset| rva.checked_add(offset))
                .ok_or(PrepareError::Patch("import terminator RVA overflow"))?;
            write_u32(&mut bytes, at, terminator)?;
            write_u32(&mut bytes, at + 4, IMPORT_DESCRIPTOR_SIZE)?;
        }
    }
    if let Some(at) = layout::data_directory_offset(&bytes, dir::BOUND_IMPORT) {
        write(&mut bytes, at, &[0; layout::DATA_DIRECTORY_SIZE])?;
    }

    if let Some(tls) = &info.tls
        && tls.callbacks_va != 0
    {
        let at = info
            .rva_to_file_offset(tls.directory_rva)
            .ok_or(PrepareError::Patch("TLS directory is not file-backed"))?;
        write_u64(
            &mut bytes,
            at as usize + layout::TLS64_ADDRESS_OF_CALLBACKS,
            0,
        )?;
        // The field's base relocation would turn the 0 into `delta` whenever
        // the loader maps the copy away from its preferred base (Wine always
        // does for DYNAMIC_BASE images), and the loader then reads callbacks
        // from there. Make that entry a no-op.
        let field_rva = tls.directory_rva + layout::TLS64_ADDRESS_OF_CALLBACKS as u32;
        for (entry, target) in dir64_relocations(&bytes, &info) {
            if target == field_rva {
                write_u16(&mut bytes, entry, 0)?; // IMAGE_REL_BASED_ABSOLUTE
            }
        }
    }

    Ok(PreparedImage {
        info,
        bytes,
        original_hash: blake3::hash(original),
    })
}

/// The checked title build (1.0.2.1) whose internal upscale-ratio helper was
/// traced. The full hash is intentional: an RVA alone is not a build check.
const NATIVE_FSR_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `0x003e3fbf0`: `(qualityMode + 1) -> (numerator, denominator)`.
/// The game calls this itself before creating its render targets; its
/// FidelityFX query wrapper is not on that path.
const NATIVE_FSR_RATIO_RVA: u32 = 0x003e_3fbf0;
const NATIVE_FSR_RATIO_ORIGINAL: &[u8] = &[
    0xFF, 0xC9, 0xB8, 0x01, 0x00, 0x00, 0x00, 0x41, 0xB9, 0x01, 0x00, 0x00, 0x00, 0x83, 0xF9, 0x0E,
    0x77, 0x17, 0x89, 0xC9, 0x48, 0x8D, 0x05, 0x6D, 0xC0, 0x71, 0x02, 0x4C, 0x8D, 0x0D, 0xA2, 0xC0,
    0x71, 0x02, 0x8B, 0x04, 0x88, 0x45, 0x8B, 0x0C, 0x89, 0x89, 0x02, 0x45, 0x89, 0x08, 0xC3,
];

/// Same ABI, always 1:1:
/// `mov eax,1; mov r9d,1; mov [rdx],eax; mov [r8],r9d; ret`.
/// The untouched tail is unreachable after `ret`.
const NATIVE_FSR_RATIO_NATIVE: &[u8] = &[
    0xB8, 0x01, 0x00, 0x00, 0x00, 0x41, 0xB9, 0x01, 0x00, 0x00, 0x00, 0x89, 0x02, 0x45, 0x89, 0x08,
    0xC3,
];

/// `0x0028f1e78`: `mov dword ptr [rcx + 0x90], 0.6666667`.
/// The resolution object's virtual size methods (`0x7e9440` and `0x7e9380`)
/// multiply the scene dimensions by this field. The title refreshes it on
/// every resolution update, after its initial ratio calculation, so patching
/// only the ratio helper still leaves the world at two-thirds resolution.
const NATIVE_RENDER_SCALE_RVA: u32 = 0x0028_f1e78;
const NATIVE_RENDER_SCALE_ORIGINAL: &[u8] =
    &[0xC7, 0x81, 0x90, 0x00, 0x00, 0x00, 0xAB, 0xAA, 0x2A, 0x3F];

/// Same instruction and field, with the dynamic-resolution floor at 1.0. The
/// existing `vmaxss` and 1.0 ceiling then keep the scene at native size. The
/// code writes it through [`resolution_floor_assignment`]; the bytes are kept
/// here to check that the two agree.
#[cfg(test)]
const NATIVE_RENDER_SCALE_NATIVE: &[u8] =
    &[0xC7, 0x81, 0x90, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3F];

/// Pool 2 in the hardware-variant descriptor selected on the checked NVIDIA
/// host. The initializer copies this qword into its runtime size table before
/// allocating the pool, so both `XMemVirtualAlloc` and the allocator's internal
/// constructor receive the enlarged size. The descriptor is a u64 although the
/// allocator itself uses 32-bit offsets, which still fit after the growth.
const NATIVE_FSR_POOL_SIZE_RVA: u32 = 0x0061_862b8;
const NATIVE_FSR_POOL_SIZE_ORIGINAL: &[u8] = &[0x00, 0x00, 0x70, 0x89, 0x00, 0x00, 0x00, 0x00];
const NATIVE_FSR_POOL_SIZE_NATIVE: &[u8] = &[0x00, 0x00, 0x70, 0xC9, 0x00, 0x00, 0x00, 0x00];

/// The checked host selects a 0x2c60 * 64 KiB texture-residency budget. Its
/// full native-resolution texture set needs 0x50d40000 bytes during startup,
/// so give this path the same 1 GiB of headroom as the allocator pool.
const NATIVE_FSR_TEXTURE_BUDGET_RVA: u32 = 0x01d4_88b2;
const NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL: &[u8] = &[0x60, 0x2C, 0x00, 0x00];
const NATIVE_FSR_TEXTURE_BUDGET_NATIVE: &[u8] = &[0x60, 0x6C, 0x00, 0x00];

/// `XMemAllocatePhysicalPages` writes one `usize` per 64 KiB page. The title's
/// original static output array has room for 0x4000 entries; the native budget
/// needs 0x6c60 and would overwrite the globals and ticket table after it.
/// Keep the call passing the array's address, but make its three consumers
/// load a host-owned, correctly sized array through that same slot. The host
/// recognises this exact slot only when the native texture budget is active.
const NATIVE_FSR_PAGE_TABLE_SLOT_RVA: u32 = 0x0075_eaee0;
const NATIVE_FSR_PAGE_TABLE_READERS: &[(u32, &[u8], &[u8])] = &[
    (
        0x0247_3fa1,
        &[0x4C, 0x8D, 0x1D, 0x38, 0x6F, 0x17, 0x05],
        &[0x4C, 0x8B, 0x1D, 0x38, 0x6F, 0x17, 0x05],
    ),
    (
        0x0247_4079,
        &[0x4C, 0x8D, 0x1D, 0x60, 0x6E, 0x17, 0x05],
        &[0x4C, 0x8B, 0x1D, 0x60, 0x6E, 0x17, 0x05],
    ),
    (
        0x0247_40ec,
        &[0x4C, 0x8D, 0x1D, 0xED, 0x6D, 0x17, 0x05],
        &[0x4C, 0x8B, 0x1D, 0xED, 0x6D, 0x17, 0x05],
    ),
];

/// Which native-resolution changes are applied to the checked title.
/// All are enabled by default; the individual switches exist so a failing
/// startup can be attributed to one change without rebuilding the engine.
///
/// `render_floor` is the opposite request: not native pixels, but fewer of
/// them. It moves the title's own dynamic-resolution floor (the two-thirds it
/// ships with) somewhere else, and leaves everything else of the frame to the
/// title, including the upscaler that rebuilds the presented image. It is
/// ignored while the native-resolution changes are on, which already put the
/// floor at 1.0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeFsrOptions {
    pub ratio: bool,
    pub render_scale: bool,
    pub pool_size: bool,
    pub texture_budget: bool,
    pub render_floor: Option<f32>,
}

impl Default for NativeFsrOptions {
    fn default() -> Self {
        Self {
            ratio: true,
            render_scale: true,
            pool_size: true,
            texture_budget: true,
            render_floor: None,
        }
    }
}

/// [`prepare`], plus the opt-in native-render ratio, resolution floor and
/// allocator capacity for the checked title.
///
/// The display size still comes from the running title, so the result follows
/// its output resolution rather than hard-coding 3840x2160.
pub fn prepare_with_native_fsr(
    original: &[u8],
    native_fsr: bool,
) -> Result<PreparedImage, PrepareError> {
    prepare_with_native_fsr_options(original, native_fsr, NativeFsrOptions::default())
}

/// [`prepare_with_native_fsr`] with individually selectable changes.
pub fn prepare_with_native_fsr_options(
    original: &[u8],
    native_fsr: bool,
    options: NativeFsrOptions,
) -> Result<PreparedImage, PrepareError> {
    let mut prepared = prepare(original)?;
    if native_fsr {
        let checked = patch_native_fsr_ratio(&mut prepared, options.ratio)?;
        if checked {
            if options.render_scale {
                patch_native_render_scale(&mut prepared)?;
            }
            if options.pool_size {
                patch_native_fsr_pool_size(&mut prepared)?;
            }
            if options.texture_budget {
                patch_native_fsr_texture_budget(&mut prepared)?;
            }
            if options == NativeFsrOptions::default() {
                tracing::info!(
                    "GTA6_FSR_NATIVE: title render ratio and dynamic-resolution floor forced to 1:1; allocator pool and texture budget enlarged by 1 GiB"
                );
            } else {
                tracing::info!(
                    ratio = options.ratio,
                    render_scale = options.render_scale,
                    pool_size = options.pool_size,
                    texture_budget = options.texture_budget,
                    "GTA6_FSR_NATIVE: selected native-resolution changes applied"
                );
            }
        }
    } else if let Some(floor) = options.render_floor {
        if checked_build(&prepared) {
            patch_render_scale_floor(&mut prepared, floor)?;
            tracing::info!(
                floor,
                "GTA6_RENDER_SCALE: the title's dynamic-resolution floor moved off its own two-thirds; the scene renders on that grid and the title rebuilds the presented image"
            );
        } else {
            tracing::warn!("GTA6_RENDER_SCALE: unchecked title build; resolution floor left alone");
        }
    }
    Ok(prepared)
}

/// The one title build whose upscaling internals were traced.
fn checked_build(prepared: &PreparedImage) -> bool {
    prepared.original_hash.to_hex().as_str() == NATIVE_FSR_BUILD
}

fn patch_native_fsr_ratio(
    prepared: &mut PreparedImage,
    enabled: bool,
) -> Result<bool, PrepareError> {
    if !checked_build(prepared) {
        tracing::warn!("GTA6_FSR_NATIVE: unchecked title build; render ratio left unchanged");
        return Ok(false);
    }
    if !enabled {
        return Ok(true);
    }
    let at = prepared
        .info
        .rva_to_file_offset(NATIVE_FSR_RATIO_RVA)
        .ok_or(PrepareError::Patch(
            "native FSR ratio helper is not file-backed",
        ))? as usize;
    patch_ratio_helper(&mut prepared.bytes, at).map(|()| true)
}

fn patch_ratio_helper(bytes: &mut [u8], at: usize) -> Result<(), PrepareError> {
    let original =
        bytes
            .get(at..at + NATIVE_FSR_RATIO_ORIGINAL.len())
            .ok_or(PrepareError::Patch(
                "native FSR ratio helper outside of file",
            ))?;
    if original != NATIVE_FSR_RATIO_ORIGINAL {
        return Err(PrepareError::Patch(
            "native FSR ratio helper signature does not match",
        ));
    }
    write(bytes, at, NATIVE_FSR_RATIO_NATIVE)
}

fn patch_native_render_scale(prepared: &mut PreparedImage) -> Result<(), PrepareError> {
    patch_resolution_floor(prepared, 1.0)
}

/// Writes the asked `GTA6_RENDER_SCALE` where the title writes its own.
fn patch_render_scale_floor(prepared: &mut PreparedImage, floor: f32) -> Result<(), PrepareError> {
    patch_resolution_floor(prepared, floor)
}

/// The title's `mov dword ptr [rcx + 0x90], <float>`: the instruction and the
/// field stay, only the immediate moves.
fn patch_resolution_floor(prepared: &mut PreparedImage, floor: f32) -> Result<(), PrepareError> {
    let at = prepared
        .info
        .rva_to_file_offset(NATIVE_RENDER_SCALE_RVA)
        .ok_or(PrepareError::Patch(
            "native render-scale assignment is not file-backed",
        ))? as usize;
    patch_render_scale_assignment(&mut prepared.bytes, at, floor)
}

fn patch_native_fsr_pool_size(prepared: &mut PreparedImage) -> Result<(), PrepareError> {
    let at = prepared
        .info
        .rva_to_file_offset(NATIVE_FSR_POOL_SIZE_RVA)
        .ok_or(PrepareError::Patch(
            "native allocator pool descriptor is not file-backed",
        ))? as usize;
    patch_pool_size(&mut prepared.bytes, at)
}

fn patch_pool_size(bytes: &mut [u8], at: usize) -> Result<(), PrepareError> {
    let original = bytes
        .get(at..at + NATIVE_FSR_POOL_SIZE_ORIGINAL.len())
        .ok_or(PrepareError::Patch(
            "native allocator pool descriptor outside of file",
        ))?;
    if original != NATIVE_FSR_POOL_SIZE_ORIGINAL {
        return Err(PrepareError::Patch(
            "native allocator pool descriptor signature does not match",
        ));
    }
    write(bytes, at, NATIVE_FSR_POOL_SIZE_NATIVE)
}

fn patch_native_fsr_texture_budget(prepared: &mut PreparedImage) -> Result<(), PrepareError> {
    let at = prepared
        .info
        .rva_to_file_offset(NATIVE_FSR_TEXTURE_BUDGET_RVA)
        .ok_or(PrepareError::Patch(
            "native texture-memory budget is not file-backed",
        ))? as usize;
    patch_texture_budget_units(&mut prepared.bytes, at)?;
    for &(rva, original, native) in NATIVE_FSR_PAGE_TABLE_READERS {
        let target = rva
            .wrapping_add(original.len() as u32)
            .wrapping_add(
                i32::from_le_bytes([original[3], original[4], original[5], original[6]]) as u32,
            );
        if target != NATIVE_FSR_PAGE_TABLE_SLOT_RVA {
            return Err(PrepareError::Patch(
                "native texture page-table reader does not address its pointer slot",
            ));
        }
        let at = prepared
            .info
            .rva_to_file_offset(rva)
            .ok_or(PrepareError::Patch(
                "native texture page-table reader is not file-backed",
            ))? as usize;
        patch_page_table_reader(&mut prepared.bytes, at, original, native)?;
    }
    Ok(())
}

fn patch_page_table_reader(
    bytes: &mut [u8],
    at: usize,
    original: &[u8],
    native: &[u8],
) -> Result<(), PrepareError> {
    let found = bytes
        .get(at..at + original.len())
        .ok_or(PrepareError::Patch(
            "native texture page-table reader outside of file",
        ))?;
    if found != original {
        return Err(PrepareError::Patch(
            "native texture page-table reader signature does not match",
        ));
    }
    write(bytes, at, native)
}

fn patch_texture_budget_units(bytes: &mut [u8], at: usize) -> Result<(), PrepareError> {
    let original = bytes
        .get(at..at + NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL.len())
        .ok_or(PrepareError::Patch(
            "native texture-memory budget outside of file",
        ))?;
    if original != NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL {
        return Err(PrepareError::Patch(
            "native texture-memory budget signature does not match",
        ));
    }
    write(bytes, at, NATIVE_FSR_TEXTURE_BUDGET_NATIVE)
}

fn patch_render_scale_assignment(
    bytes: &mut [u8],
    at: usize,
    floor: f32,
) -> Result<(), PrepareError> {
    let original = bytes
        .get(at..at + NATIVE_RENDER_SCALE_ORIGINAL.len())
        .ok_or(PrepareError::Patch(
            "native render-scale assignment outside of file",
        ))?;
    if original != NATIVE_RENDER_SCALE_ORIGINAL {
        return Err(PrepareError::Patch(
            "native render-scale assignment signature does not match",
        ));
    }
    write(bytes, at, &resolution_floor_assignment(floor))
}

/// The same instruction and the same field of the resolution object, with the
/// asked floor as its immediate.
fn resolution_floor_assignment(floor: f32) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..6].copy_from_slice(&[0xC7, 0x81, 0x90, 0x00, 0x00, 0x00]);
    bytes[6..].copy_from_slice(&floor.to_le_bytes());
    bytes
}

#[cfg(test)]
mod ratio_patch_tests {
    use super::*;

    #[test]
    fn native_ratio_keeps_the_abi_and_changes_only_the_entry() {
        let mut bytes = vec![0xCC; 64];
        bytes[7..7 + NATIVE_FSR_RATIO_ORIGINAL.len()].copy_from_slice(NATIVE_FSR_RATIO_ORIGINAL);
        let before = bytes.clone();
        patch_ratio_helper(&mut bytes, 7).unwrap();
        assert_eq!(
            &bytes[7..7 + NATIVE_FSR_RATIO_NATIVE.len()],
            NATIVE_FSR_RATIO_NATIVE
        );
        assert_eq!(
            &bytes[7 + NATIVE_FSR_RATIO_NATIVE.len()..7 + NATIVE_FSR_RATIO_ORIGINAL.len()],
            &before[7 + NATIVE_FSR_RATIO_NATIVE.len()..7 + NATIVE_FSR_RATIO_ORIGINAL.len()]
        );
        assert_eq!(&bytes[..7], &before[..7]);
    }

    #[test]
    fn a_different_helper_is_never_patched() {
        let mut bytes = vec![0x90; 64];
        assert!(patch_ratio_helper(&mut bytes, 7).is_err());
        assert_eq!(bytes, vec![0x90; 64]);
    }

    #[test]
    fn native_render_scale_changes_only_the_float_immediate() {
        let mut bytes = vec![0xCC; 64];
        bytes[11..11 + NATIVE_RENDER_SCALE_ORIGINAL.len()]
            .copy_from_slice(NATIVE_RENDER_SCALE_ORIGINAL);
        let before = bytes.clone();
        patch_render_scale_assignment(&mut bytes, 11, 1.0).unwrap();
        assert_eq!(
            &bytes[11..11 + NATIVE_RENDER_SCALE_NATIVE.len()],
            NATIVE_RENDER_SCALE_NATIVE
        );
        assert_eq!(&bytes[..11], &before[..11]);
        assert_eq!(
            &bytes[11 + NATIVE_RENDER_SCALE_NATIVE.len()..],
            &before[11 + NATIVE_RENDER_SCALE_NATIVE.len()..]
        );
    }

    #[test]
    fn a_floor_is_written_as_the_same_instructions_own_immediate() {
        let mut bytes = vec![0xCC; 64];
        bytes[11..11 + NATIVE_RENDER_SCALE_ORIGINAL.len()]
            .copy_from_slice(NATIVE_RENDER_SCALE_ORIGINAL);
        let before = bytes.clone();
        patch_render_scale_assignment(&mut bytes, 11, 0.5).unwrap();
        // The instruction and the field of the resolution object stay put.
        assert_eq!(&bytes[11..17], &NATIVE_RENDER_SCALE_ORIGINAL[..6]);
        assert_eq!(
            f32::from_le_bytes(bytes[17..21].try_into().unwrap()),
            0.5,
            "the asked floor is what the title reads"
        );
        assert_eq!(&bytes[..11], &before[..11]);
        assert_eq!(&bytes[21..], &before[21..]);
    }

    #[test]
    fn the_native_floor_is_the_title_instruction_at_one() {
        assert_eq!(
            resolution_floor_assignment(1.0),
            NATIVE_RENDER_SCALE_NATIVE,
            "the native change and the asked floor are the same patch"
        );
        assert_eq!(
            f32::from_le_bytes(NATIVE_RENDER_SCALE_ORIGINAL[6..].try_into().unwrap()),
            0.666_666_7,
            "the title ships a two-thirds floor, which is what a floor below it moves"
        );
    }

    #[test]
    fn the_delivered_game_moves_no_floor() {
        assert_eq!(
            NativeFsrOptions::default().render_floor,
            None,
            "the title's own grid stands until a measure says otherwise"
        );
    }

    #[test]
    fn a_different_scale_assignment_is_never_patched() {
        let mut bytes = vec![0x90; 64];
        assert!(patch_render_scale_assignment(&mut bytes, 11, 0.5).is_err());
        assert_eq!(bytes, vec![0x90; 64]);
    }

    #[test]
    fn native_pool_descriptor_changes_only_the_checked_size() {
        let mut bytes = vec![0xCC; 64];
        bytes[7..7 + NATIVE_FSR_POOL_SIZE_ORIGINAL.len()]
            .copy_from_slice(NATIVE_FSR_POOL_SIZE_ORIGINAL);
        let before = bytes.clone();
        patch_pool_size(&mut bytes, 7).unwrap();
        assert_eq!(
            &bytes[7..7 + NATIVE_FSR_POOL_SIZE_NATIVE.len()],
            NATIVE_FSR_POOL_SIZE_NATIVE
        );
        assert_eq!(&bytes[..7], &before[..7]);
        assert_eq!(
            &bytes[7 + NATIVE_FSR_POOL_SIZE_NATIVE.len()..],
            &before[7 + NATIVE_FSR_POOL_SIZE_NATIVE.len()..]
        );
        assert_eq!(
            u64::from_le_bytes(NATIVE_FSR_POOL_SIZE_ORIGINAL.try_into().unwrap()),
            0x8970_0000
        );
        assert_eq!(
            u64::from_le_bytes(NATIVE_FSR_POOL_SIZE_NATIVE.try_into().unwrap()),
            0xc970_0000
        );
        assert!(0xc970_0000_u64 < u64::from(u32::MAX));
    }

    #[test]
    fn a_different_pool_descriptor_is_never_patched() {
        let mut bytes = vec![0x90; 64];
        assert!(patch_pool_size(&mut bytes, 7).is_err());
        assert_eq!(bytes, vec![0x90; 64]);
    }

    #[test]
    fn native_texture_budget_changes_only_the_checked_immediate() {
        let mut bytes = vec![0xCC; 64];
        bytes[7..7 + NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL.len()]
            .copy_from_slice(NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL);
        let before = bytes.clone();
        patch_texture_budget_units(&mut bytes, 7).unwrap();
        assert_eq!(
            &bytes[7..7 + NATIVE_FSR_TEXTURE_BUDGET_NATIVE.len()],
            NATIVE_FSR_TEXTURE_BUDGET_NATIVE
        );
        assert_eq!(&bytes[..7], &before[..7]);
        assert_eq!(
            &bytes[7 + NATIVE_FSR_TEXTURE_BUDGET_NATIVE.len()..],
            &before[7 + NATIVE_FSR_TEXTURE_BUDGET_NATIVE.len()..]
        );
        let original = u32::from_le_bytes(NATIVE_FSR_TEXTURE_BUDGET_ORIGINAL.try_into().unwrap());
        let native = u32::from_le_bytes(NATIVE_FSR_TEXTURE_BUDGET_NATIVE.try_into().unwrap());
        assert_eq!(original, 0x2c60);
        assert_eq!(native, 0x6c60);
        assert_eq!(u64::from(native - original) * 0x1_0000, 0x4000_0000);
        assert!(u64::from(native) * 0x1_0000 > 0x50d4_0000);
    }

    #[test]
    fn a_different_texture_budget_is_never_patched() {
        let mut bytes = vec![0x90; 64];
        assert!(patch_texture_budget_units(&mut bytes, 7).is_err());
        assert_eq!(bytes, vec![0x90; 64]);
    }

    #[test]
    fn native_texture_page_table_readers_use_the_host_pointer_slot() {
        assert_eq!(NATIVE_FSR_PAGE_TABLE_READERS.len(), 3);
        for &(rva, original, native) in NATIVE_FSR_PAGE_TABLE_READERS {
            assert_eq!(original.len(), native.len());
            assert_eq!(&original[..3], &[0x4C, 0x8D, 0x1D]);
            assert_eq!(&native[..3], &[0x4C, 0x8B, 0x1D]);
            assert_eq!(&original[3..], &native[3..]);
            let displacement = i32::from_le_bytes(original[3..].try_into().unwrap());
            assert_eq!(
                rva + 7 + displacement as u32,
                NATIVE_FSR_PAGE_TABLE_SLOT_RVA
            );

            let mut bytes = vec![0xCC; 64];
            bytes[7..7 + original.len()].copy_from_slice(original);
            let before = bytes.clone();
            patch_page_table_reader(&mut bytes, 7, original, native).unwrap();
            assert_eq!(&bytes[7..7 + native.len()], native);
            assert_eq!(&bytes[..7], &before[..7]);
            assert_eq!(&bytes[7 + native.len()..], &before[7 + native.len()..]);
        }
    }

    #[test]
    fn a_different_texture_page_table_reader_is_never_patched() {
        let mut bytes = vec![0x90; 64];
        let (_, original, native) = NATIVE_FSR_PAGE_TABLE_READERS[0];
        assert!(patch_page_table_reader(&mut bytes, 7, original, native).is_err());
        assert_eq!(bytes, vec![0x90; 64]);
    }
}

/// Size of an IMAGE_IMPORT_DESCRIPTOR in the PE file.
const IMPORT_DESCRIPTOR_SIZE: u32 = 20;

/// Every `IMAGE_REL_BASED_DIR64` base relocation: (file offset of its entry,
/// RVA it patches). Empty if the image has no readable relocation table.
fn dir64_relocations(bytes: &[u8], info: &ImageInfo) -> Vec<(usize, u32)> {
    const DIR64: u16 = 10;
    let mut out = Vec::new();
    let Some(d) = layout::data_directory_offset(bytes, dir::BASERELOC) else {
        return out;
    };
    let (Some(rva), Some(size)) = (layout::read_u32(bytes, d), layout::read_u32(bytes, d + 4))
    else {
        return out;
    };
    let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
        return out;
    };
    let (mut at, end) = (start as usize, start as usize + size as usize);
    while at + 8 <= end {
        let (Some(page), Some(block)) =
            (layout::read_u32(bytes, at), layout::read_u32(bytes, at + 4))
        else {
            break;
        };
        let block = block as usize;
        if block < 8 || at + block > end {
            break;
        }
        for entry in (at + 8..at + block).step_by(2) {
            let Some(e) = bytes.get(entry..entry + 2) else {
                break;
            };
            let e = u16::from_le_bytes([e[0], e[1]]);
            if e >> 12 == DIR64 {
                out.push((entry, page + u32::from(e & 0xFFF)));
            }
        }
        at += block;
    }
    out
}

fn write_u16(bytes: &mut [u8], at: usize, v: u16) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u32(bytes: &mut [u8], at: usize, v: u32) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u64(bytes: &mut [u8], at: usize, v: u64) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write(bytes: &mut [u8], at: usize, v: &[u8]) -> Result<(), PrepareError> {
    bytes
        .get_mut(at..at + v.len())
        .ok_or(PrepareError::Patch("header field outside of file"))?
        .copy_from_slice(v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_own_test_binary() {
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let prepared = prepare(&original).unwrap();
        assert!(!prepared.info.is_dll(), "info describes the original");
        assert!(prepared.info.import_count() > 0);

        let patched = ImageInfo::parse(&prepared.bytes).unwrap();
        assert!(patched.is_dll());
        assert_eq!(patched.entry_rva, 0);
        assert!(patched.imports.is_empty());
        assert_eq!(patched.dll_characteristics & dll_flags::FORCE_INTEGRITY, 0);
        if let Some(tls) = &patched.tls {
            assert_eq!(tls.callbacks_va, 0);
            let field = tls.directory_rva + layout::TLS64_ADDRESS_OF_CALLBACKS as u32;
            assert!(
                dir64_relocations(&prepared.bytes, &patched)
                    .iter()
                    .all(|&(_, target)| target != field),
                "the cleared callback pointer must not be relocated"
            );
        }
        // Nothing else moved: same sections, same size.
        assert_eq!(patched.sections.len(), prepared.info.sections.len());
        assert_eq!(prepared.bytes.len(), original.len());
    }

    #[test]
    fn keeps_iat_slots_when_import_size_excludes_the_terminator() {
        let mut original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let info = ImageInfo::parse(&original).unwrap();
        let directory = layout::data_directory_offset(&original, dir::IMPORT).unwrap();
        // This linker layout counts the descriptors for real modules only.
        let descriptor_bytes = u32::try_from(info.imports.len()).unwrap() * IMPORT_DESCRIPTOR_SIZE;
        write_u32(&mut original, directory + 4, descriptor_bytes).unwrap();
        let prepared = prepare(&original).unwrap();
        let empty = layout::read_u32(&prepared.bytes, directory).unwrap();
        assert_eq!(
            empty,
            layout::read_u32(&original, directory).unwrap() + descriptor_bytes
        );
        assert_eq!(
            layout::read_u32(&prepared.bytes, directory + 4),
            Some(IMPORT_DESCRIPTOR_SIZE)
        );
        let at = info.rva_to_file_offset(empty).unwrap() as usize;
        assert_eq!(
            &prepared.bytes[at..at + IMPORT_DESCRIPTOR_SIZE as usize],
            &[0; 20]
        );
        let iat = layout::data_directory_offset(&original, dir::IAT).unwrap();
        assert_eq!(
            &prepared.bytes[iat..iat + layout::DATA_DIRECTORY_SIZE],
            &original[iat..iat + layout::DATA_DIRECTORY_SIZE]
        );
        assert_eq!(prepared.info.import_count(), info.import_count());
        for module in &prepared.info.imports {
            for entry in &module.entries {
                let at = info.rva_to_file_offset(entry.iat_slot_rva).unwrap() as usize;
                assert_eq!(&prepared.bytes[at..at + 8], &original[at..at + 8]);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_assigns_static_tls_to_a_prepared_dll() {
        // Model a title DLL using our own linked image. Loading a DLL leaves
        // its assigned index intact; the executable-specific redirect resets it.
        let mut original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let flags =
            layout::file_header_offset(&original).unwrap() + layout::FILE_HEADER_CHARACTERISTICS;
        let characteristics =
            ImageInfo::parse(&original).unwrap().characteristics | file_flags::DLL;
        write_u16(&mut original, flags, characteristics).unwrap();
        let prepared = prepare(&original).unwrap();
        let info = &prepared.info;
        let tls = info.tls.as_ref().expect("the test binary uses static TLS");
        let directory = info.rva_to_file_offset(tls.directory_rva).unwrap() as usize;
        let index_va = layout::read_u64(&original, directory + 16).unwrap();
        let index_rva = index_va.checked_sub(info.image_base).unwrap();
        assert!(index_rva + 4 <= u64::from(info.size_of_image));

        let folder = tempfile::tempdir().unwrap();
        let image = crate::load(&prepared, folder.path()).unwrap();
        // SAFETY: the mapped test image contains the checked DWORD above.
        let assigned =
            unsafe { ((image.base() + index_rva as usize) as *const u32).read_unaligned() };
        // SAFETY: the prepared DLL has never been attached or given to a caller.
        unsafe { image.unload() };
        assert_ne!(
            assigned, 0,
            "the process executable already owns TLS slot zero"
        );
    }

    #[test]
    fn file_name_is_stable_per_build() {
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let a = prepare(&original).unwrap();
        let b = prepare(&original).unwrap();
        assert_eq!(a.file_name(), b.file_name());
    }
}
