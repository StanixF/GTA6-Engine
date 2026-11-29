//! FidelityFX entry points of the title's own loader.
//!
//! The checked title imports five names from `amd_fidelityfx_loader_xbox.dll`:
//! `ffxConfigure`, `ffxCreateContext`, `ffxDestroyContext`, `ffxDispatch` and
//! `ffxQuery`. Two of them decide the size the scene is rendered at, and one
//! draws the upscale back to the presentation size, so the delivered game
//! answers all five: the resolution queries with our own numbers and the rest
//! by forwarding to AMD's code, which runs here as an ordinary x64 dll once
//! [`crate::host`] maps the title's loader.
//!
//! Every entry point is logged. Whether the title drives its upscaler at all,
//! at which sizes, and with which return code is what decides the next lever,
//! and nothing else in the record says so.

#![allow(non_snake_case)]

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock};

use crate::{HleExport, HleModule};

const RETURN_OK: u32 = 0;
const RETURN_NO_PROVIDER: u32 = 4;
const RETURN_ERROR_PARAMETER: u32 = 6;

/// `FFX_API_MAKE_EFFECT_SUB_ID(FFX_API_EFFECT_ID_UPSCALE, n)` from the
/// FidelityFX api headers shipped with the Xbox kit.
const CREATE_UPSCALE: u64 = 0x0001_0000;
const DISPATCH_UPSCALE: u64 = 0x0001_0001;
const QUERY_RATIO: u64 = 0x0001_0002;
const QUERY_RENDER_SIZE: u64 = 0x0001_0003;

#[repr(C)]
struct Header {
    kind: u64,
    next: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Dimensions {
    width: u32,
    height: u32,
}

/// `FfxApiResourceDescription`: nine `uint32_t`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ResourceDescription {
    kind: u32,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    mip_count: u32,
    flags: u32,
    usage: u32,
    sample_count_or_alignment: u32,
}

/// `FfxApiResource`: a device resource, its description and a state.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Resource {
    resource: *mut c_void,
    description: ResourceDescription,
    state: u32,
}

impl Resource {
    fn empty(self) -> bool {
        self.resource.is_null()
    }
}

#[repr(C)]
struct RatioQuery {
    header: Header,
    quality_mode: u32,
    ratio: *mut f32,
}

#[repr(C)]
struct RenderSizeQuery {
    header: Header,
    display_width: u32,
    display_height: u32,
    quality_mode: u32,
    width: *mut u32,
    height: *mut u32,
}

/// `ffxCreateContextDescUpscale`: what the title asks the upscaler to be
/// sized for. `max_render_size` is the scene, `max_upscale_size` the display.
#[repr(C)]
struct CreateDesc {
    header: Header,
    flags: u32,
    max_render_size: Dimensions,
    max_upscale_size: Dimensions,
    message: *mut c_void,
}

/// `ffxDispatchDescUpscale`: one frame through the upscaler.
#[repr(C)]
struct DispatchDesc {
    header: Header,
    command_list: *mut c_void,
    color: Resource,
    depth: Resource,
    motion_vectors: Resource,
    exposure: Resource,
    reactive: Resource,
    transparency_and_composition: Resource,
    output: Resource,
    jitter_offset: [f32; 2],
    motion_vector_scale: [f32; 2],
    render_size: Dimensions,
    upscale_size: Dimensions,
    enable_sharpening: u8,
    sharpness: f32,
    frame_time_delta: f32,
    pre_exposure: f32,
    reset: u8,
    camera_near: f32,
    camera_far: f32,
    camera_fov_vertical: f32,
    view_space_to_meters: f32,
    flags: u32,
}

type Configure = unsafe extern "system" fn(*mut c_void, *const Header) -> u32;
type CreateContext =
    unsafe extern "system" fn(*mut *mut c_void, *const Header, *const c_void) -> u32;
type DestroyContext = unsafe extern "system" fn(*mut c_void, *const c_void) -> u32;
type Dispatch = unsafe extern "system" fn(*mut c_void, *const Header) -> u32;
type Query = unsafe extern "system" fn(*mut c_void, *mut Header) -> u32;

static NATIVE: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("GTA6_FSR_NATIVE").is_some_and(|value| value == "1"));

/// Replaces only the two resolution answers. Every other query still goes to
/// the title's FidelityFX implementation.
fn native_answer(header: &mut Header) -> Option<u32> {
    match header.kind {
        QUERY_RATIO => {
            let query = unsafe { &mut *(header as *mut Header).cast::<RatioQuery>() };
            if query.ratio.is_null() {
                return Some(RETURN_ERROR_PARAMETER);
            }
            // SAFETY: the query contract supplies a writable float; the null
            // check above rejects a missing output.
            unsafe { query.ratio.write(1.0) };
            Some(RETURN_OK)
        }
        QUERY_RENDER_SIZE => {
            let query = unsafe { &mut *(header as *mut Header).cast::<RenderSizeQuery>() };
            if query.width.is_null() || query.height.is_null() {
                return Some(RETURN_ERROR_PARAMETER);
            }
            // SAFETY: both outputs are writable under the query contract.
            unsafe {
                query.width.write(query.display_width);
                query.height.write(query.display_height);
            }
            Some(RETURN_OK)
        }
        _ => None,
    }
}

/// The loader's own exports, resolved once per name from the mapped title
/// image. `None` for a name no title image provides, which is the case while
/// `GTA6_FFX_TITLE_DLL` is off and nothing maps the loader.
#[cfg(windows)]
mod forward {
    use super::*;

    #[derive(Default)]
    pub(super) struct Slots {
        pub(super) configure: OnceLock<Option<usize>>,
        pub(super) create_context: OnceLock<Option<usize>>,
        pub(super) destroy_context: OnceLock<Option<usize>>,
        pub(super) dispatch: OnceLock<Option<usize>>,
        pub(super) query: OnceLock<Option<usize>>,
    }

    pub(super) static EXPORTS: LazyLock<Slots> = LazyLock::new(Slots::default);

    fn module() -> Option<usize> {
        static MODULE: OnceLock<Option<usize>> = OnceLock::new();
        *MODULE.get_or_init(|| {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

            let name: Vec<u16> = std::ffi::OsStr::new("amd_fidelityfx_loader_xbox.dll")
                .encode_wide()
                .chain(Some(0))
                .collect();
            // SAFETY: the name is NUL-terminated and no title code runs in the
            // lookup; a null handle only means nothing is mapped under it.
            let module = unsafe { GetModuleHandleW(name.as_ptr()) };
            (!module.is_null()).then_some(module as usize)
        })
    }

    pub(super) fn address(slot: &OnceLock<Option<usize>>, name: &'static CStr) -> Option<usize> {
        *slot.get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::GetProcAddress;

            let module = module()? as *const c_void;
            // SAFETY: `module` came from GetModuleHandleW and `name` is
            // NUL-terminated; `GetProcAddress` answers null for a name the
            // mapped image does not export.
            let address = unsafe { GetProcAddress(module as *mut c_void, name.as_ptr().cast()) }?;
            Some(address as *const () as usize)
        })
    }
}

/// Counts the calls per entry point so a per-frame dispatch stays readable in
/// the log: the first three are shown in full, then every 120th with its count.
struct Tally(AtomicU64);

impl Tally {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    fn next(&self) -> (u64, bool) {
        let calls = self.0.fetch_add(1, Ordering::Relaxed) + 1;
        (calls, calls <= 3 || calls.is_multiple_of(120))
    }
}

static CONFIGURE_CALLS: Tally = Tally::new();
static CREATE_CALLS: Tally = Tally::new();
static DISPATCH_CALLS: Tally = Tally::new();

#[cfg(windows)]
fn forwarded<T: Copy>(slot: &OnceLock<Option<usize>>, name: &'static CStr) -> Option<T> {
    let address = forward::address(slot, name)?;
    assert_eq!(
        std::mem::size_of::<T>(),
        std::mem::size_of::<usize>(),
        "a FidelityFX entry point is not a plain function pointer"
    );
    // SAFETY: GetProcAddress returned the exported function, whose signature
    // is the FidelityFX api contract mirrored by `T`, and the assert above
    // keeps `T` the size of the address it was read from.
    Some(unsafe { std::mem::transmute_copy::<usize, T>(&address) })
}

extern "system" fn ffxConfigure(context: *mut c_void, desc: *const Header) -> u32 {
    let (calls, show) = CONFIGURE_CALLS.next();
    if show {
        // SAFETY: a configure call without a descriptor is the caller's error,
        // and it is logged with a null type rather than read.
        let kind = if desc.is_null() {
            0
        } else {
            unsafe { (*desc).kind }
        };
        tracing::info!(calls, kind, "FidelityFX configure");
    }
    if desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Configure>(&forward::EXPORTS.configure, c"ffxConfigure") {
        // SAFETY: the caller supplied the context and descriptor AMD's loader
        // expects, and `original` is that loader's own `ffxConfigure`.
        return unsafe { original(context, desc) };
    }
    RETURN_NO_PROVIDER
}

extern "system" fn ffxCreateContext(
    context: *mut *mut c_void,
    desc: *const Header,
    allocation: *const c_void,
) -> u32 {
    let (calls, show) = CREATE_CALLS.next();
    if show {
        if desc.is_null() {
            tracing::warn!(calls, "FidelityFX create context without a descriptor");
        } else {
            // SAFETY: a non-null create descriptor is the FidelityFX contract,
            // whose header every variant starts with.
            let create = unsafe { &*desc.cast::<CreateDesc>() };
            if create.header.kind == CREATE_UPSCALE {
                tracing::info!(
                    calls,
                    flags = create.flags,
                    render = ?create.max_render_size,
                    display = ?create.max_upscale_size,
                    "FidelityFX create context"
                );
            } else {
                tracing::info!(
                    calls,
                    kind = create.header.kind,
                    "FidelityFX create context"
                );
            }
        }
    }
    if context.is_null() || desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    #[cfg(windows)]
    if let Some(original) =
        forwarded::<CreateContext>(&forward::EXPORTS.create_context, c"ffxCreateContext")
    {
        // SAFETY: `original` is the mapped loader's `ffxCreateContext` and the
        // three arguments are exactly what the title passed us.
        let result = unsafe { original(context, desc, allocation) };
        tracing::info!(
            calls,
            result,
            "FidelityFX create context answered by the title loader"
        );
        return result;
    }
    tracing::warn!(
        calls,
        "FidelityFX create context: no title loader is mapped, the upscaler is not running"
    );
    RETURN_NO_PROVIDER
}

extern "system" fn ffxDestroyContext(context: *mut c_void, allocation: *const c_void) -> u32 {
    #[cfg(windows)]
    if let Some(original) =
        forwarded::<DestroyContext>(&forward::EXPORTS.destroy_context, c"ffxDestroyContext")
    {
        // SAFETY: `original` is the mapped loader's `ffxDestroyContext`.
        return unsafe { original(context, allocation) };
    }
    let _ = (context, allocation);
    RETURN_NO_PROVIDER
}

extern "system" fn ffxDispatch(context: *mut c_void, desc: *const Header) -> u32 {
    let (calls, show) = DISPATCH_CALLS.next();
    if show {
        if desc.is_null() {
            tracing::warn!(calls, "FidelityFX dispatch without a descriptor");
        } else {
            // SAFETY: a non-null dispatch descriptor is the FidelityFX
            // contract, and the fields read here are plain values.
            let dispatch = unsafe { &*desc.cast::<DispatchDesc>() };
            if dispatch.header.kind != DISPATCH_UPSCALE {
                tracing::info!(calls, kind = dispatch.header.kind, "FidelityFX dispatch");
            } else {
                tracing::info!(
                    calls,
                    render = ?dispatch.render_size,
                upscale = ?dispatch.upscale_size,
                color = dispatch.color.description.width,
                depth = dispatch.depth.description.width,
                motion = dispatch.motion_vectors.description.width,
                motion_given = !dispatch.motion_vectors.empty(),
                output = dispatch.output.description.width,
                output_height = dispatch.output.description.height,
                command_list = !dispatch.command_list.is_null(),
                sharpen = dispatch.enable_sharpening,
                sharpness = dispatch.sharpness,
                frame_ms = dispatch.frame_time_delta,
                    reset = dispatch.reset,
                    "FidelityFX dispatch"
                );
            }
        }
    }
    if desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Dispatch>(&forward::EXPORTS.dispatch, c"ffxDispatch") {
        // SAFETY: `original` is the mapped loader's `ffxDispatch` and the
        // descriptor belongs to the calling thread's frame.
        return unsafe { original(context, desc) };
    }
    RETURN_NO_PROVIDER
}

extern "system" fn ffxQuery(context: *mut c_void, desc: *mut Header) -> u32 {
    if desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    // SAFETY: a non-null descriptor is the FidelityFX query contract.
    let header = unsafe { &mut *desc };
    let native = *NATIVE;
    tracing::info!(query_type = header.kind, native, "FidelityFX query");
    if native && let Some(result) = native_answer(header) {
        return result;
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Query>(&forward::EXPORTS.query, c"ffxQuery") {
        // SAFETY: the caller supplied the context and descriptor expected by
        // the original FidelityFX implementation.
        return unsafe { original(context, desc) };
    }
    #[cfg(not(windows))]
    {
        let _ = context;
        let _ = desc;
    }
    RETURN_NO_PROVIDER
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "fsr",
        dlls: &["amd_fidelityfx_loader_xbox.dll"],
        exports: vec![
            HleExport {
                name: "ffxConfigure",
                address: ffxConfigure as *const () as usize,
            },
            HleExport {
                name: "ffxCreateContext",
                address: ffxCreateContext as *const () as usize,
            },
            HleExport {
                name: "ffxDestroyContext",
                address: ffxDestroyContext as *const () as usize,
            },
            HleExport {
                name: "ffxDispatch",
                address: ffxDispatch as *const () as usize,
            },
            HleExport {
                name: "ffxQuery",
                address: ffxQuery as *const () as usize,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HleResolver, HostPolicy};
    use gta6_loader::Provenance;
    use gta6_pe::ImportSymbol;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn the_descriptions_match_the_fidelityfx_layout() {
        // The reads above are only honest while these sizes and offsets hold.
        assert_eq!(size_of::<Header>(), 16);
        assert_eq!(size_of::<ResourceDescription>(), 36);
        assert_eq!(size_of::<Resource>(), 48);
        assert_eq!(align_of::<Resource>(), 8);
        assert_eq!(size_of::<CreateDesc>(), 48);
        assert_eq!(offset_of!(CreateDesc, max_render_size), 20);
        assert_eq!(offset_of!(CreateDesc, max_upscale_size), 28);
        assert_eq!(offset_of!(DispatchDesc, render_size), 376);
        assert_eq!(offset_of!(DispatchDesc, upscale_size), 384);
        assert_eq!(offset_of!(DispatchDesc, output), 312);
        assert_eq!(offset_of!(DispatchDesc, motion_vectors), 120);
        assert_eq!(
            size_of::<DispatchDesc>(),
            432,
            "the upscaler's frame description changed shape"
        );
    }

    #[test]
    fn the_dispatch_descriptor_is_read_where_the_upscaler_writes() {
        // A frame at two-thirds of 3840x2160 presented at 3840x2160.
        let mut dispatch = DispatchDesc {
            header: Header {
                kind: DISPATCH_UPSCALE,
                next: std::ptr::null_mut(),
            },
            command_list: std::ptr::null_mut(),
            color: Resource::default(),
            depth: Resource::default(),
            motion_vectors: Resource::default(),
            exposure: Resource::default(),
            reactive: Resource::default(),
            transparency_and_composition: Resource::default(),
            output: Resource::default(),
            jitter_offset: [0.0, 0.0],
            motion_vector_scale: [0.0, 0.0],
            render_size: Dimensions {
                width: 2560,
                height: 1440,
            },
            upscale_size: Dimensions {
                width: 3840,
                height: 2160,
            },
            enable_sharpening: 1,
            sharpness: 0.2,
            frame_time_delta: 33.3,
            pre_exposure: 1.0,
            reset: 0,
            camera_near: 0.1,
            camera_far: 1000.0,
            camera_fov_vertical: 1.2,
            view_space_to_meters: 1.0,
            flags: 0,
        };
        let header = &raw mut dispatch as *mut Header;
        // SAFETY: `header` points at the same object, whose first field is the
        // kind the upscaler switches on.
        let kind = unsafe { (*header).kind };
        assert_eq!(kind, DISPATCH_UPSCALE);
        assert_eq!(dispatch.render_size.width, 2560);
        assert_eq!(dispatch.upscale_size.height, 2160);
        assert!(dispatch.color.empty());
        assert!(dispatch.motion_vectors.empty());
    }

    #[test]
    fn native_ratio_is_one() {
        let mut ratio = 0.5f32;
        let mut desc = RatioQuery {
            header: Header {
                kind: QUERY_RATIO,
                next: std::ptr::null_mut(),
            },
            quality_mode: 1,
            ratio: &mut ratio,
        };
        assert_eq!(native_answer(&mut desc.header), Some(RETURN_OK));
        assert_eq!(ratio, 1.0);
    }

    #[test]
    fn native_render_size_is_the_display_size() {
        let mut width = 0u32;
        let mut height = 0u32;
        let mut desc = RenderSizeQuery {
            header: Header {
                kind: QUERY_RENDER_SIZE,
                next: std::ptr::null_mut(),
            },
            display_width: 3840,
            display_height: 2160,
            quality_mode: 1,
            width: &mut width,
            height: &mut height,
        };
        assert_eq!(native_answer(&mut desc.header), Some(RETURN_OK));
        assert_eq!((width, height), (3840, 2160));
    }

    #[test]
    fn missing_outputs_are_rejected() {
        let mut desc = RatioQuery {
            header: Header {
                kind: QUERY_RATIO,
                next: std::ptr::null_mut(),
            },
            quality_mode: 1,
            ratio: std::ptr::null_mut(),
        };
        assert_eq!(
            native_answer(&mut desc.header),
            Some(RETURN_ERROR_PARAMETER)
        );
    }

    #[test]
    fn unrelated_queries_are_left_to_fidelityfx() {
        let mut header = Header {
            kind: 4,
            next: std::ptr::null_mut(),
        };
        assert_eq!(native_answer(&mut header), None);
    }

    #[test]
    fn every_title_entry_point_of_the_loader_is_ours_to_answer() {
        for name in [
            "ffxConfigure",
            "ffxCreateContext",
            "ffxDestroyContext",
            "ffxDispatch",
            "ffxQuery",
        ] {
            let symbol = ImportSymbol::Name {
                hint: 0,
                name: name.into(),
            };
            assert_eq!(
                HleResolver::new(HostPolicy::none())
                    .classify("amd_fidelityfx_loader_xbox.dll", &symbol),
                Some(Provenance::Hle),
                "{name} is not served"
            );
        }
    }
}
