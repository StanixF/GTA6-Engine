//! FidelityFX entry points of the title's own loader, with an OptiScaler PC
//! bridge in front of it.
//!
//! The checked title imports five names from `amd_fidelityfx_loader_xbox.dll`:
//! `ffxConfigure`, `ffxCreateContext`, `ffxDestroyContext`, `ffxDispatch` and
//! `ffxQuery`. OptiScaler is preloaded before D3D12 and hooks the PC runtime's
//! same five exports. We translate the backend device, command list and each
//! texture to their real host objects; the Xbox resource description has one
//! more word than the PC ABI, so resources are rebuilt rather than copied.
//! The title loader remains the fallback. Every entry point is logged, which
//! is also how we establish whether the title drives its upscaler at all.

#![allow(non_snake_case)]

use std::collections::HashSet;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

use crate::{HleExport, HleModule};

const RETURN_OK: u32 = 0;
const RETURN_ERROR_RUNTIME_ERROR: u32 = 3;
const RETURN_NO_PROVIDER: u32 = 4;
const RETURN_ERROR_PARAMETER: u32 = 6;

/// `FFX_API_MAKE_EFFECT_SUB_ID(FFX_API_EFFECT_ID_UPSCALE, n)` from the
/// FidelityFX api headers shipped with the Xbox kit.
const CREATE_UPSCALE: u64 = 0x0001_0000;
const CREATE_BACKEND_DX12: u64 = 0x0000_0002;
const DISPATCH_UPSCALE: u64 = 0x0001_0001;
const QUERY_RATIO: u64 = 0x0001_0002;
const QUERY_RENDER_SIZE: u64 = 0x0001_0003;
const RESOURCE_BUFFER: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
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

/// The PC runtime's description has eight words, not the Xbox loader's nine.
/// Keeping a separate type prevents a raw copy from putting `state` four bytes
/// before the offset the PC runtime reads.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct PcResourceDescription {
    kind: u32,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    mip_count: u32,
    flags: u32,
    usage: u32,
}

impl From<ResourceDescription> for PcResourceDescription {
    fn from(source: ResourceDescription) -> Self {
        Self {
            kind: source.kind,
            format: source.format,
            width: source.width,
            height: source.height,
            // The PC union calls this `alignment` for buffers. Xbox carries
            // that value in its ninth word; preserve it when its third word
            // is unused. Textures use the ordinary depth field.
            depth: if source.kind == RESOURCE_BUFFER && source.depth == 0 {
                source.sample_count_or_alignment
            } else {
                source.depth
            },
            mip_count: source.mip_count,
            flags: source.flags,
            usage: source.usage,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PcResource {
    resource: *mut c_void,
    description: PcResourceDescription,
    state: u32,
}

impl From<Resource> for PcResource {
    /// Layout-only conversion. The live bridge replaces `resource` with the
    /// engine's real host texture before calling the PC runtime.
    fn from(source: Resource) -> Self {
        Self {
            resource: source.resource,
            description: source.description.into(),
            state: source.state,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BackendDesc {
    header: Header,
    device: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PcDispatchDesc {
    header: Header,
    command_list: *mut c_void,
    color: PcResource,
    depth: PcResource,
    motion_vectors: PcResource,
    exposure: PcResource,
    reactive: PcResource,
    transparency_and_composition: PcResource,
    output: PcResource,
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
#[derive(Clone, Copy)]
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

/// An owned PC create-descriptor chain. The Xbox and PC upscale descriptors
/// have the same shape; the backend gains our real device and every link is
/// redirected into storage that lives for the call.
#[cfg(windows)]
struct PcCreateChain {
    upscale: CreateDesc,
    backends: Vec<BackendDesc>,
    others: Vec<Header>,
}

#[cfg(windows)]
impl PcCreateChain {
    fn new(source: *const Header) -> Option<(Box<Self>, *const Header)> {
        if source.is_null() {
            return None;
        }
        let mut nodes = Vec::new();
        let mut node = source;
        for _ in 0..32 {
            if node.is_null() {
                break;
            }
            // SAFETY: each non-null link is a descriptor header under the
            // FidelityFX create contract; the bound rejects cycles.
            let header = unsafe { &*node };
            nodes.push(node);
            if header.kind == CREATE_UPSCALE {
                // The complete descriptor is read below, not just its header.
            }
            node = header.next.cast_const().cast::<Header>();
        }
        if !node.is_null() || nodes.is_empty() {
            return None;
        }
        let mut upscale = None;
        let mut backend_count = 0;
        let mut other_count = 0;
        for &node in &nodes {
            // SAFETY: collected from the contract's linked headers.
            match unsafe { (*node).kind } {
                CREATE_UPSCALE if upscale.is_none() => {
                    // SAFETY: this kind identifies the 48-byte upscale
                    // descriptor, whose layout is shared with the PC API.
                    upscale = Some(unsafe { *node.cast::<CreateDesc>() });
                }
                CREATE_UPSCALE => return None,
                CREATE_BACKEND_DX12 => backend_count += 1,
                _ => other_count += 1,
            }
        }
        let device = gta6_graphics::host_device_raw()?;
        let backends = vec![
            BackendDesc {
                header: Header {
                    kind: CREATE_BACKEND_DX12,
                    next: std::ptr::null_mut(),
                },
                device,
            };
            backend_count.max(1)
        ];
        let others = vec![
            Header {
                kind: 0,
                next: std::ptr::null_mut(),
            };
            other_count
        ];
        let mut chain = Box::new(Self {
            upscale: upscale?,
            backends,
            others,
        });
        let mut targets = Vec::with_capacity(nodes.len() + usize::from(backend_count == 0));
        if backend_count == 0 {
            targets.push(&mut chain.backends[0].header as *mut Header);
        }
        let mut backend_index = 0;
        let mut other_index = 0;
        for &node in &nodes {
            // SAFETY: the nodes were validated above and `chain` owns every
            // destination; no vector grows after these pointers are taken.
            let target = match unsafe { (*node).kind } {
                CREATE_UPSCALE => &mut chain.upscale.header as *mut Header,
                CREATE_BACKEND_DX12 => {
                    let target = &mut chain.backends[backend_index].header as *mut Header;
                    backend_index += 1;
                    target
                }
                _ => {
                    let target = &mut chain.others[other_index] as *mut Header;
                    chain.others[other_index].kind = unsafe { (*node).kind };
                    other_index += 1;
                    target
                }
            };
            targets.push(target);
        }
        for index in 0..targets.len() {
            // SAFETY: all targets are distinct fields of the live boxed chain.
            unsafe {
                (*targets[index]).next = targets
                    .get(index + 1)
                    .map_or(std::ptr::null_mut(), |next| (*next).cast::<c_void>());
            }
        }
        Some((chain, targets[0].cast_const()))
    }
}

/// OptiScaler's hooked PC FidelityFX runtime. It is loaded before the engine
/// creates D3D12, then its five exports are resolved after OptiScaler has
/// installed its hooks. Contexts created here are marked so a failed
/// translation can never send an OptiScaler context to the Xbox loader.
#[cfg(windows)]
mod pc {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };

    #[derive(Clone, Copy)]
    struct Slots {
        configure: Configure,
        create: CreateContext,
        destroy: DestroyContext,
        dispatch: Dispatch,
        query: Query,
    }

    static EXPORTS: OnceLock<Option<Slots>> = OnceLock::new();
    static CONTEXTS: LazyLock<Mutex<HashSet<usize>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    static SHARPEN: LazyLock<bool> = LazyLock::new(|| {
        std::env::var_os("GTA6_OPTISCALER_SHARPEN").is_some_and(|value| value == "1")
    });

    fn wide(name: &str) -> Vec<u16> {
        std::ffi::OsStr::new(name)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn module() -> Option<*mut c_void> {
        let name = wide("amd_fidelityfx_dx12.dll");
        // SAFETY: a NUL-terminated module name; null means it is not loaded.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        (!module.is_null()).then_some(module.cast())
    }

    fn load(dir: &std::path::Path, name: &str) -> Option<*mut c_void> {
        let path = dir.join(name);
        let path_text = path.to_string_lossy().into_owned();
        let path = wide(&path_text); // SAFETY: an absolute, NUL-terminated path. The altered search path
        // keeps OptiScaler's own DLL directory for its dependent runtimes.
        let module = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        if module.is_null() {
            let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            tracing::warn!(%error, file = %path_text, "OptiScaler runtime could not be loaded");
            return None;
        }
        Some(module.cast())
    }

    fn address(module: *mut c_void, name: &'static CStr) -> Option<usize> {
        // SAFETY: `module` is loaded and `name` is NUL-terminated.
        let address = unsafe { GetProcAddress(module.cast(), name.as_ptr().cast()) }?;
        Some(address as *const () as usize)
    }

    fn function<T: Copy>(address: usize) -> T {
        assert_eq!(
            std::mem::size_of::<T>(),
            std::mem::size_of::<usize>(),
            "a FidelityFX export is not a plain function pointer"
        );
        // SAFETY: the address came from the named export and `T` mirrors its
        // FidelityFX signature; the assert checks pointer size.
        unsafe { std::mem::transmute_copy::<usize, T>(&address) }
    }

    fn exports() -> Option<&'static Slots> {
        EXPORTS
            .get_or_init(|| {
                let module = module()?;
                Some(Slots {
                    configure: function(address(module, c"ffxConfigure")?),
                    create: function(address(module, c"ffxCreateContext")?),
                    destroy: function(address(module, c"ffxDestroyContext")?),
                    dispatch: function(address(module, c"ffxDispatch")?),
                    query: function(address(module, c"ffxQuery")?),
                })
            })
            .as_ref()
    }

    /// Loads the hook before any host D3D12 device exists. The source-controlled
    /// `OptiScaler.ini` beside the DLL fixes native 4K, ratio 1.0 and no FG.
    pub fn preload() -> bool {
        if std::env::var_os("GTA6_OPTISCALER").is_some_and(|value| value == "0") {
            tracing::info!("OptiScaler disabled by GTA6_OPTISCALER=0");
            return false;
        }
        let dir = std::env::var_os("GTA6_OPTISCALER_DIR")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
            });
        let Some(dir) = dir else {
            tracing::warn!("OptiScaler has no runtime directory");
            return false;
        };
        // Load the complete DX12 provider closure through Kernel32 before
        // OptiScaler's DllMain probes it. Its direct LdrLoadDll path cannot see
        // this package when the engine lives in a separate build directory;
        // already-loaded modules still take OptiScaler's hook and input path.
        if load(&dir, "amd_fidelityfx_dx12.dll").is_none()
            || load(&dir, "amd_fidelityfx_upscaler_dx12.dll").is_none()
            || load(&dir, "libxess.dll").is_none()
        {
            return false;
        }
        if load(&dir, "OptiScaler.dll").is_none() {
            return false;
        }
        if module().is_none() {
            return false;
        }
        if exports().is_some() {
            tracing::info!(directory = %dir.display(), "OptiScaler PC FidelityFX bridge ready");
            true
        } else {
            tracing::warn!("OptiScaler loaded but its hooked FidelityFX exports are unavailable");
            false
        }
    }

    pub fn ready() -> bool {
        exports().is_some()
    }

    fn handle(context: *mut c_void) -> usize {
        if context.is_null() {
            0
        } else {
            // SAFETY: the FidelityFX context parameter points to the caller's
            // context slot; a null slot is rejected and a live slot is read.
            (unsafe { *context.cast::<*mut c_void>() }) as usize
        }
    }

    pub fn owns(context: *mut c_void) -> bool {
        let handle = handle(context);
        handle != 0
            && CONTEXTS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&handle)
    }

    pub fn remember(context: *mut c_void) {
        let handle = handle(context);
        if handle != 0 {
            CONTEXTS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(handle);
        }
    }

    pub fn forget(context: *mut c_void) {
        let handle = handle(context);
        if handle != 0 {
            CONTEXTS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&handle);
        }
    }

    pub fn configure(context: *mut c_void, desc: *const Header) -> Option<u32> {
        let exports = exports()?;
        // SAFETY: this is an OptiScaler-owned context and a configure
        // descriptor, whose header-only shape is shared with the Xbox API.
        Some(unsafe { (exports.configure)(context, desc) })
    }

    pub fn create(
        context: *mut *mut c_void,
        desc: *const Header,
        allocation: *const c_void,
    ) -> Option<u32> {
        let exports = exports()?;
        let (_chain, root) = PcCreateChain::new(desc)?;
        // SAFETY: the caller supplied a writable context output.
        unsafe { context.write(std::ptr::null_mut()) };
        // SAFETY: `root` is the owned PC chain and all other arguments retain
        // the FidelityFX create contract.
        let result = unsafe { (exports.create)(context, root, allocation) };
        if result == RETURN_OK {
            remember(context.cast());
        }
        Some(result)
    }

    pub fn destroy(context: *mut c_void, allocation: *const c_void) -> Option<u32> {
        let exports = exports()?;
        // SAFETY: the marked context slot and allocation callback belong to
        // this provider; the runtime consumes the context through that slot.
        let result = unsafe { (exports.destroy)(context, allocation) };
        forget(context);
        Some(result)
    }

    fn resource(source: Resource) -> Result<PcResource, &'static str> {
        if source.empty() {
            return Ok(PcResource::default());
        }
        if source.description.kind == RESOURCE_BUFFER {
            return Err("buffer resources are not exposed by the host bridge");
        }
        let resource = gta6_graphics::host_resource_raw(source.resource.cast())
            .ok_or("a title texture has no host resource")?;
        Ok(PcResource {
            resource,
            description: source.description.into(),
            state: source.state,
        })
    }

    fn dispatch_descriptor(source: &DispatchDesc) -> Result<PcDispatchDesc, &'static str> {
        let command_list = gta6_graphics::host_command_list_raw(source.command_list.cast())
            .ok_or("the title command list has no host list")?;
        Ok(PcDispatchDesc {
            header: source.header,
            command_list,
            color: resource(source.color)?,
            depth: resource(source.depth)?,
            motion_vectors: resource(source.motion_vectors)?,
            exposure: resource(source.exposure)?,
            reactive: resource(source.reactive)?,
            transparency_and_composition: resource(source.transparency_and_composition)?,
            output: resource(source.output)?,
            jitter_offset: source.jitter_offset,
            motion_vector_scale: source.motion_vector_scale,
            render_size: source.render_size,
            upscale_size: source.upscale_size,
            // The first controlled run adds no sharpening. A later opt-in is
            // explicit so image comparisons isolate the upscaler itself.
            enable_sharpening: if *SHARPEN {
                source.enable_sharpening
            } else {
                0
            },
            sharpness: if *SHARPEN { source.sharpness } else { 0.0 },
            frame_time_delta: source.frame_time_delta,
            pre_exposure: source.pre_exposure,
            reset: source.reset,
            camera_near: source.camera_near,
            camera_far: source.camera_far,
            camera_fov_vertical: source.camera_fov_vertical,
            view_space_to_meters: source.view_space_to_meters,
            flags: source.flags,
        })
    }

    pub fn dispatch(context: *mut c_void, desc: *const Header) -> Result<u32, &'static str> {
        let exports = exports().ok_or("the PC FidelityFX provider is unavailable")?;
        // SAFETY: the caller marked this as an upscale dispatch.
        let source = unsafe { &*desc.cast::<DispatchDesc>() };
        let translated = dispatch_descriptor(source)?;
        // SAFETY: the marked context and the owned PC dispatch descriptor
        // match the runtime's ABI; every resource is a real host texture.
        Ok(unsafe { (exports.dispatch)(context, std::ptr::from_ref(&translated).cast()) })
    }

    pub fn query(context: *mut c_void, desc: *mut Header) -> Option<u32> {
        let exports = exports()?;
        // SAFETY: query descriptors contain no console resource pointers and
        // retain the API's shared layout and caller-owned outputs.
        Some(unsafe { (exports.query)(context, desc) })
    }
}

/// Loads OptiScaler before the first host D3D12 device is created.
pub fn preload() -> bool {
    #[cfg(windows)]
    {
        pc::preload()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Whether the hooked PC provider answered preload. Used by the runner's
/// startup line, not as a claim that the title has dispatched through it.
#[cfg(windows)]
pub fn pc_ready() -> bool {
    pc::ready()
}

#[cfg(not(windows))]
pub fn pc_ready() -> bool {
    false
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
static DESTROY_CALLS: Tally = Tally::new();
static DISPATCH_CALLS: Tally = Tally::new();
static QUERY_CALLS: Tally = Tally::new();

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
    // SAFETY: a configure call without a descriptor is the caller's error,
    // and it is logged with a null type rather than read.
    let kind = if desc.is_null() {
        0
    } else {
        unsafe { (*desc).kind }
    };
    if show {
        tracing::info!(calls, kind, "FidelityFX configure");
    }
    if desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    #[cfg(windows)]
    if pc::owns(context)
        && let Some(result) = pc::configure(context, desc)
    {
        if show {
            tracing::info!(
                calls,
                kind,
                result,
                provider = "optiscaler",
                "FidelityFX configure answered"
            );
        }
        return result;
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Configure>(&forward::EXPORTS.configure, c"ffxConfigure") {
        // SAFETY: the caller supplied the context and descriptor AMD's loader
        // expects, and `original` is that loader's own `ffxConfigure`.
        let result = unsafe { original(context, desc) };
        if show {
            tracing::info!(
                calls,
                kind,
                result,
                provider = "title",
                "FidelityFX configure answered"
            );
        }
        return result;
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
    if let Some(result) = pc::create(context, desc, allocation) {
        if result == RETURN_OK {
            tracing::info!(calls, "FidelityFX context created by OptiScaler");
            return result;
        }
        tracing::warn!(
            calls,
            result,
            "OptiScaler create failed; trying the title loader"
        );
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
    let (calls, show) = DESTROY_CALLS.next();
    #[cfg(windows)]
    if pc::owns(context) {
        let result = pc::destroy(context, allocation).unwrap_or(RETURN_NO_PROVIDER);
        if show {
            tracing::info!(
                calls,
                result,
                provider = "optiscaler",
                "FidelityFX context destroyed"
            );
        }
        return result;
    }
    #[cfg(windows)]
    if let Some(original) =
        forwarded::<DestroyContext>(&forward::EXPORTS.destroy_context, c"ffxDestroyContext")
    {
        // SAFETY: `original` is the mapped loader's `ffxDestroyContext`.
        let result = unsafe { original(context, allocation) };
        if show {
            tracing::info!(
                calls,
                result,
                provider = "title",
                "FidelityFX context destroyed"
            );
        }
        return result;
    }
    let _ = (calls, show, context, allocation);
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
    if pc::owns(context) {
        return match pc::dispatch(context, desc) {
            Ok(result) => {
                if show {
                    tracing::info!(
                        calls,
                        result,
                        provider = "optiscaler",
                        "FidelityFX dispatch answered"
                    );
                }
                result
            }
            Err(reason) => {
                if show {
                    tracing::warn!(
                        calls,
                        reason,
                        "OptiScaler dispatch could not translate the frame"
                    );
                }
                RETURN_ERROR_RUNTIME_ERROR
            }
        };
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Dispatch>(&forward::EXPORTS.dispatch, c"ffxDispatch") {
        // SAFETY: `original` is the mapped loader's `ffxDispatch` and the
        // descriptor belongs to the calling thread's frame.
        let result = unsafe { original(context, desc) };
        if show {
            tracing::info!(
                calls,
                result,
                provider = "title",
                "FidelityFX dispatch answered"
            );
        }
        return result;
    }
    RETURN_NO_PROVIDER
}

extern "system" fn ffxQuery(context: *mut c_void, desc: *mut Header) -> u32 {
    if desc.is_null() {
        return RETURN_ERROR_PARAMETER;
    }
    let (calls, show) = QUERY_CALLS.next();
    // SAFETY: a non-null descriptor is the FidelityFX query contract.
    let header = unsafe { &mut *desc };
    let native = *NATIVE;
    if show {
        tracing::info!(calls, query_type = header.kind, native, "FidelityFX query");
    }
    if native && let Some(result) = native_answer(header) {
        if show {
            tracing::info!(
                calls,
                result,
                provider = "native",
                "FidelityFX query answered"
            );
        }
        return result;
    }
    #[cfg(windows)]
    if (context.is_null() || pc::owns(context))
        && let Some(result) = pc::query(context, desc)
    {
        if show {
            tracing::info!(
                calls,
                result,
                provider = "optiscaler",
                "FidelityFX query answered"
            );
        }
        return result;
    }
    #[cfg(windows)]
    if let Some(original) = forwarded::<Query>(&forward::EXPORTS.query, c"ffxQuery") {
        // SAFETY: the caller supplied the context and descriptor expected by
        // the original FidelityFX implementation.
        let result = unsafe { original(context, desc) };
        if show {
            tracing::info!(
                calls,
                result,
                provider = "title",
                "FidelityFX query answered"
            );
        }
        return result;
    }
    #[cfg(not(windows))]
    {
        let _ = (calls, show, context, desc);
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
        assert_eq!(offset_of!(Resource, state), 44);
        assert_eq!(size_of::<Resource>(), 48);
        assert_eq!(align_of::<Resource>(), 8);
        assert_eq!(size_of::<PcResourceDescription>(), 32);
        assert_eq!(offset_of!(PcResource, state), 40);
        assert_eq!(size_of::<PcResource>(), 48);
        assert_eq!(align_of::<PcResource>(), 8);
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
        assert_eq!(size_of::<PcDispatchDesc>(), 432);
        assert_eq!(offset_of!(PcDispatchDesc, output), 312);
        assert_eq!(offset_of!(PcDispatchDesc, render_size), 376);
    }

    #[test]
    fn pc_resources_are_rebuilt_instead_of_copied() {
        let source = Resource {
            resource: std::ptr::without_provenance_mut(0x1234),
            description: ResourceDescription {
                kind: 2,
                format: 90,
                width: 3840,
                height: 2160,
                depth: 1,
                mip_count: 1,
                flags: 0,
                usage: 3,
                sample_count_or_alignment: 4,
            },
            state: 1 << 8,
        };
        let pc = PcResource::from(source);
        assert_eq!(pc.resource, source.resource);
        assert_eq!(pc.description.width, 3840);
        assert_eq!(pc.description.height, 2160);
        assert_eq!(pc.description.depth, 1);
        assert_eq!(pc.state, 1 << 8);
        assert_eq!(offset_of!(Resource, state), 44);
        assert_eq!(offset_of!(PcResource, state), 40);
    }

    #[test]
    fn pc_buffer_alignment_comes_from_the_xbox_ninth_word() {
        let source = ResourceDescription {
            kind: RESOURCE_BUFFER,
            depth: 0,
            sample_count_or_alignment: 64,
            ..ResourceDescription::default()
        };
        assert_eq!(PcResourceDescription::from(source).depth, 64);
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
