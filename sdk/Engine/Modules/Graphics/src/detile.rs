//! Tiled-to-linear compute for title textures. The runtime path is opt-in
//! (`GTA6_GPU_DETILE=1`): the source shadow is refreshed at submission, the
//! compute is recorded in the list's prelude, and the texture copy follows it.

use std::sync::Arc;

use gta6_formats::texture::DetilePlan;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, s};

#[cfg(test)]
use windows::Win32::Foundation::HANDLE;
#[cfg(test)]
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
#[cfg(test)]
use windows::Win32::Graphics::Dxgi::*;
#[cfg(test)]
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=3, b0), DescriptorTable(SRV(t0)), DescriptorTable(SRV(t1)), DescriptorTable(UAV(u0))"
cbuffer Record : register(b0) {
    uint src_base;
    uint dst_base;
    uint run_count;
};
struct Run {
    uint2 offsets;
    uint bytes;
    uint pad;
};
ByteAddressBuffer src : register(t0);
StructuredBuffer<Run> runs : register(t1);
RWByteAddressBuffer dst : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 at : SV_DispatchThreadID) {
    uint i = at.x;
    if (i >= run_count) return;
    Run run = runs[i];
    uint from = src_base + run.offsets.x;
    uint to = dst_base + run.offsets.y;
    for (uint b = 0; b < run.bytes; b += 4) {
        dst.Store(to + b, src.Load(from + b));
    }
}
"#;

pub(crate) struct Pass {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: D3D12 devices, root signatures and pipeline states are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

pub(crate) struct GpuPlan {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) runs: u32,
    pub(crate) tiled_len: u64,
    pub(crate) linear_len: u64,
    #[cfg(feature = "diagnostics")]
    pub(crate) written: Vec<(u32, u32)>,
}

// SAFETY: the immutable upload buffer is retained until every reader finishes.
unsafe impl Send for GpuPlan {}
// SAFETY: as above.
unsafe impl Sync for GpuPlan {}

/// One list-owned dispatch group. Its descriptor heap is never reused by
/// another in-flight list; the immutable plans may be shared by the staging.
pub(crate) struct Work {
    pass: Arc<Pass>,
    src: ID3D12Resource,
    dst: ID3D12Resource,
    parts: Vec<(Arc<GpuPlan>, u32)>,
    src_base: u32,
    src_state: D3D12_RESOURCE_STATES,
    dst_state: D3D12_RESOURCE_STATES,
    views: ID3D12DescriptorHeap,
    step: u32,
}

// SAFETY: D3D12 objects are free-threaded. Descriptor writes happen only while
// recording this list, before its private heap can be read by the GPU.
unsafe impl Send for Work {}
// SAFETY: as above.
unsafe impl Sync for Work {}

fn checked(plan: &DetilePlan) -> bool {
    // One compute group handles 64 runs; D3D12 accepts at most 65,535 groups.
    const MAX_RUNS: usize = 65_535 * 64;
    !plan.runs.is_empty()
        && plan.runs.len() <= MAX_RUNS
        && plan.tiled_len <= u32::MAX as usize
        && plan.linear_len <= u32::MAX as usize
        && plan.runs.iter().all(|run| {
            run.bytes != 0
                && run.bytes != u32::MAX - 3
                && run.bytes.is_multiple_of(4)
                && run.tiled.is_multiple_of(4)
                && run.linear.is_multiple_of(4)
                && run.tiled <= u64::from(u32::MAX)
                && run.linear <= u64::from(u32::MAX)
                && run.tiled + u64::from(run.bytes) <= plan.tiled_len as u64
                && run.linear + u64::from(run.bytes) <= plan.linear_len as u64
        })
}

pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("GTA6_GPU_DETILE").is_some_and(|v| v == "1");
        #[cfg(feature = "diagnostics")]
        tracing::info!(enabled = on, "GPU texture detile switch");
        on
    })
}

/// Diagnostics-only setup stages: 1 = pipeline, 2 = source shadow,
/// 3 = plan buffers, 4 = complete GPU staging. Later stages keep the
/// normal CPU texture-refresh path until compute is enabled separately.
#[cfg(feature = "diagnostics")]
pub(crate) fn setup_stage() -> u8 {
    static STAGE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *STAGE.get_or_init(|| {
        std::env::var("GTA6_GPU_DETILE_SETUP_TEST")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4)
            .clamp(1, 4)
    })
}

/// Diagnostics-only gate for retaining per-subresource plan buffers.
#[cfg(feature = "diagnostics")]
pub(crate) fn plans_test() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_GPU_DETILE_PLANS_TEST").is_none_or(|v| v != "0"))
}

/// Diagnostics-only isolation gate. Resource preparation still runs with
/// `GTA6_GPU_DETILE_COMPUTE_TEST=0`, while texture refresh uses the CPU.
#[cfg(feature = "diagnostics")]
pub(crate) fn compute_test() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_GPU_DETILE_COMPUTE_TEST").is_none_or(|v| v != "0"))
}

#[cfg(not(feature = "diagnostics"))]
pub(crate) const fn compute_test() -> bool {
    true
}

/// Diagnostics-only gate that waits for one submitted dispatch and compares
/// its mapped write-back destination with the CPU detile result.
#[cfg(feature = "diagnostics")]
pub(crate) fn verify_test() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_GPU_DETILE_VERIFY_TEST").is_some_and(|v| v == "1"))
}

/// Diagnostics-only gate for scheduling the exact-source refresh. Keeping it
/// separate from `compute_test` distinguishes source updates from compute
/// preparation in title runs.
#[cfg(feature = "diagnostics")]
pub(crate) fn source_refresh_test() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("GTA6_GPU_DETILE_SOURCE_REFRESH_TEST").is_none_or(|v| v != "0")
    })
}

#[cfg(not(feature = "diagnostics"))]
pub(crate) const fn source_refresh_test() -> bool {
    true
}

/// Diagnostics-only gate for deferring prepared work. Resource preparation and
/// hashing still run when this is off, but texture bytes stay on the CPU path.
#[cfg(feature = "diagnostics")]
pub(crate) fn dispatch_test() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_GPU_DETILE_DISPATCH_TEST").is_none_or(|v| v != "0"))
}

/// Reports each bounded diagnostic stage once, even with `GTA6_LOG=info`.
#[cfg(feature = "diagnostics")]
pub(crate) fn trace(stage: u8) -> bool {
    static SAID: [std::sync::atomic::AtomicBool; 24] =
        [const { std::sync::atomic::AtomicBool::new(false) }; 24];
    SAID.get(stage as usize)
        .is_some_and(|said| !said.swap(true, std::sync::atomic::Ordering::Relaxed))
}

pub(crate) fn make(device: &ID3D12Device) -> windows::core::Result<Arc<Pass>> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; out pointers are ours.
    let compiled = unsafe {
        D3DCompile(
            SOURCE.as_ptr().cast(),
            SOURCE.len(),
            s!("texture-detile"),
            None,
            None,
            s!("main"),
            s!("cs_5_1"),
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = compiled {
        if let Some(errors) = errors {
            // SAFETY: the blob's own bytes.
            let text = unsafe {
                std::slice::from_raw_parts(
                    errors.GetBufferPointer().cast::<u8>(),
                    errors.GetBufferSize(),
                )
            };
            tracing::warn!("texture detile: {}", String::from_utf8_lossy(text));
        }
        return Err(e);
    }
    let code = code.ok_or_else(windows::core::Error::empty)?;
    // SAFETY: the root signature is inside the shader; plain creations.
    unsafe {
        let bytes =
            std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
        let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: bytes.as_ptr().cast(),
                BytecodeLength: bytes.len(),
            },
            ..Default::default()
        };
        let created = device.CreateComputePipelineState(&desc);
        // SAFETY: the descriptor owned this cloned COM reference and has not
        // released it yet; the PSO retains its own reference on success.
        std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
        let pso = created?;
        Ok(Arc::new(Pass {
            device: device.clone(),
            root,
            pso,
        }))
    }
}

pub(crate) fn plan_buffer(
    device: &ID3D12Device,
    plan: &DetilePlan,
) -> windows::core::Result<Arc<GpuPlan>> {
    if !checked(plan) {
        return Err(windows::core::Error::empty());
    }
    let mut bytes = Vec::with_capacity(plan.runs.len() * 16);
    for run in &plan.runs {
        bytes.extend_from_slice(&(run.tiled as u32).to_le_bytes());
        bytes.extend_from_slice(&(run.linear as u32).to_le_bytes());
        bytes.extend_from_slice(&run.bytes.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes.len() as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain upload-buffer creation and a mapping held for its lifetime.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
            &mut buffer,
        )?;
        let buffer = buffer.ok_or_else(windows::core::Error::empty)?;
        let mut mapped = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut mapped))?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
        let written = D3D12_RANGE {
            Begin: 0,
            End: bytes.len(),
        };
        buffer.Unmap(0, Some(&written));
        Ok(Arc::new(GpuPlan {
            buffer,
            runs: plan.runs.len() as u32,
            tiled_len: plan.tiled_len as u64,
            linear_len: plan.linear_len as u64,
            #[cfg(feature = "diagnostics")]
            written: plan
                .runs
                .iter()
                .map(|run| (run.linear as u32, run.bytes))
                .collect(),
        }))
    }
}

fn size(resource: &ID3D12Resource) -> u64 {
    // SAFETY: a live resource.
    unsafe { resource.GetDesc() }.Width
}

fn ranges_overlap(
    a: &ID3D12Resource,
    a_base: u64,
    a_len: u64,
    b: &ID3D12Resource,
    b_base: u64,
    b_len: u64,
) -> bool {
    // SAFETY: both resources are live for this call.
    let a_start = unsafe { a.GetGPUVirtualAddress() } + a_base;
    let b_start = unsafe { b.GetGPUVirtualAddress() } + b_base;
    a_start < b_start + b_len && b_start < a_start + a_len
}

impl Work {
    pub(crate) fn new(
        pass: Arc<Pass>,
        src: ID3D12Resource,
        dst: ID3D12Resource,
        parts: Vec<(Arc<GpuPlan>, u32)>,
        src_base: u32,
        src_state: D3D12_RESOURCE_STATES,
        dst_state: D3D12_RESOURCE_STATES,
    ) -> windows::core::Result<Self> {
        // SAFETY: both resources are live for this call.
        let dst_desc = unsafe { dst.GetDesc() };
        if src.as_raw() == dst.as_raw()
            || !src_base.is_multiple_of(4)
            || parts.is_empty()
            || size(&src) / 4 > u64::from(u32::MAX)
            || size(&dst) / 4 > u64::from(u32::MAX)
            || dst_desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER
            || dst_desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
                == D3D12_RESOURCE_FLAG_NONE
        {
            return Err(windows::core::Error::empty());
        }
        for (index, (plan, dst_base)) in parts.iter().enumerate() {
            let Some(source) = u64::from(src_base).checked_add(plan.tiled_len) else {
                return Err(windows::core::Error::empty());
            };
            let Some(destination) = u64::from(*dst_base).checked_add(plan.linear_len) else {
                return Err(windows::core::Error::empty());
            };
            if *dst_base % 4 != 0
                || source > size(&src)
                || destination > size(&dst)
                || source > u64::from(u32::MAX)
                || destination > u64::from(u32::MAX)
                || ranges_overlap(
                    &src,
                    u64::from(src_base),
                    plan.tiled_len,
                    &dst,
                    u64::from(*dst_base),
                    plan.linear_len,
                )
                || plan.runs == 0
                || size(&plan.buffer) != u64::from(plan.runs) * 16
                || parts[..index].iter().any(|(other, base)| {
                    ranges_overlap(
                        &dst,
                        u64::from(*base),
                        other.linear_len,
                        &dst,
                        u64::from(*dst_base),
                        plan.linear_len,
                    )
                })
            {
                return Err(windows::core::Error::empty());
            }
        }
        let Ok(part_count) = u32::try_from(parts.len()) else {
            return Err(windows::core::Error::empty());
        };
        let Some(descriptors) = 2u32.checked_add(part_count) else {
            return Err(windows::core::Error::empty());
        };
        let heap = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: descriptors,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        // SAFETY: the private heap is not visible to the GPU until recording.
        let views: ID3D12DescriptorHeap = unsafe { pass.device.CreateDescriptorHeap(&heap)? };
        // SAFETY: a valid descriptor heap.
        let step = unsafe {
            pass.device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
        };
        Ok(Self {
            pass,
            src,
            dst,
            parts,
            src_base,
            src_state,
            dst_state,
            views,
            step,
        })
    }

    pub(crate) fn writes_to(&self, resource: &ID3D12Resource) -> bool {
        self.dst.as_raw() == resource.as_raw()
    }

    pub(crate) fn record(&self, list: &ID3D12GraphicsCommandList) {
        #[cfg(feature = "diagnostics")]
        if trace(13) {
            tracing::warn!(
                parts = self.parts.len(),
                "GPU detile stage 13: compute recording entered"
            );
        }
        #[cfg(feature = "diagnostics")]
        static REPORTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        #[cfg(feature = "diagnostics")]
        REPORTED.get_or_init(|| {
            let runs = self.parts.iter().map(|(plan, _)| plan.runs).sum::<u32>();
            tracing::debug!(
                parts = self.parts.len(),
                runs,
                "texture detile compute recorded on the GPU"
            );
        });
        // SAFETY: all objects and descriptors live until this list retires.
        unsafe {
            let cpu = self.views.GetCPUDescriptorHandleForHeapStart();
            let gpu = self.views.GetGPUDescriptorHandleForHeapStart();
            let at = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: cpu.ptr + (i * self.step) as usize,
            };
            let table = |i: u32| D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: gpu.ptr + u64::from(i * self.step),
            };
            self.pass.device.CreateShaderResourceView(
                &self.src,
                Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: 0,
                            NumElements: (size(&self.src) / 4) as u32,
                            StructureByteStride: 0,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                        },
                    },
                }),
                at(0),
            );
            self.pass.device.CreateUnorderedAccessView(
                &self.dst,
                None::<&ID3D12Resource>,
                Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_UAV {
                            FirstElement: 0,
                            NumElements: (size(&self.dst) / 4) as u32,
                            StructureByteStride: 0,
                            CounterOffsetInBytes: 0,
                            Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                        },
                    },
                }),
                at(1),
            );
            let mut barriers = Vec::with_capacity(2);
            if self.src_state != D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE {
                barriers.push(crate::host::transition(
                    &self.src,
                    self.src_state,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                ));
            }
            if self.dst_state != D3D12_RESOURCE_STATE_UNORDERED_ACCESS {
                barriers.push(crate::host::transition(
                    &self.dst,
                    self.dst_state,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                ));
            }
            list.ResourceBarrier(&barriers);
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.pass.root);
            list.SetPipelineState(&self.pass.pso);
            list.SetComputeRootDescriptorTable(1, table(0));
            list.SetComputeRootDescriptorTable(3, table(1));
            for (part, (plan, dst_base)) in self.parts.iter().enumerate() {
                self.pass.device.CreateShaderResourceView(
                    &plan.buffer,
                    Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                        Format: DXGI_FORMAT_UNKNOWN,
                        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                            Buffer: D3D12_BUFFER_SRV {
                                FirstElement: 0,
                                NumElements: plan.runs,
                                StructureByteStride: 16,
                                Flags: D3D12_BUFFER_SRV_FLAG_NONE,
                            },
                        },
                    }),
                    at(2 + part as u32),
                );
                let constants = [self.src_base, *dst_base, plan.runs];
                list.SetComputeRoot32BitConstants(0, 3, constants.as_ptr().cast(), 0);
                list.SetComputeRootDescriptorTable(2, table(2 + part as u32));
                list.Dispatch(plan.runs.div_ceil(64), 1, 1);
            }
            barriers.clear();
            if self.src_state != D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE {
                barriers.push(crate::host::transition(
                    &self.src,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    self.src_state,
                ));
            }
            // Dispatch always leaves the destination in UNORDERED_ACCESS,
            // including when it arrived in COPY_SOURCE from an earlier work.
            barriers.push(crate::host::transition(
                &self.dst,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            ));
            list.ResourceBarrier(&barriers);
        }
    }
}

#[cfg(test)]
fn record(
    list: &ID3D12GraphicsCommandList,
    pass: &Arc<Pass>,
    src: &ID3D12Resource,
    dst: &ID3D12Resource,
    plan: &Arc<GpuPlan>,
    src_base: u32,
    dst_base: u32,
) -> windows::core::Result<Work> {
    let work = Work::new(
        pass.clone(),
        src.clone(),
        dst.clone(),
        vec![(plan.clone(), dst_base)],
        src_base,
        D3D12_RESOURCE_STATE_COPY_DEST,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    work.record(list);
    Ok(work)
}

#[cfg(any())]
fn obsolete_record(
    list: &ID3D12GraphicsCommandList,
    pass: &Pass,
    src: &ID3D12Resource,
    dst: &ID3D12Resource,
    plan: &GpuPlan,
    src_base: u32,
    dst_base: u32,
) -> windows::core::Result<()> {
    let src_base = u64::from(src_base);
    let dst_base = u64::from(dst_base);
    let (Some(src_end), Some(dst_end)) = (
        src_base.checked_add(plan.tiled_len),
        dst_base.checked_add(plan.linear_len),
    ) else {
        return Err(windows::core::Error::empty());
    };
    if src.as_raw() == dst.as_raw()
        || src_base % 4 != 0
        || dst_base % 4 != 0
        || src_end > size(src)
        || dst_end > size(dst)
        || u64::from(u32::MAX) < src_end
        || u64::from(u32::MAX) < dst_end
        || ranges_overlap(
            src,
            src_base,
            plan.tiled_len,
            dst,
            dst_base,
            plan.linear_len,
        )
    {
        return Err(windows::core::Error::empty());
    }
    let _gate = pass.gate.lock().unwrap_or_else(|e| e.into_inner());
    let cpu = unsafe { pass.views.GetCPUDescriptorHandleForHeapStart() };
    let gpu = unsafe { pass.views.GetGPUDescriptorHandleForHeapStart() };
    let at = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
        ptr: cpu.ptr + (i * pass.step) as usize,
    };
    let table = |i: u32| D3D12_GPU_DESCRIPTOR_HANDLE {
        ptr: gpu.ptr + u64::from(i * pass.step),
    };
    // SAFETY: an open list and live buffers. This prototype has one descriptor
    // triplet and is therefore only safe for one recorded dispatch at a time;
    // runtime integration must give each in-flight list its own triplet.
    // The caller leaves src in COPY_DEST and dst in COMMON.
    unsafe {
        pass.device.CreateShaderResourceView(
            src,
            Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: 0,
                        NumElements: (size(src) / 4).min(u64::from(u32::MAX)) as u32,
                        StructureByteStride: 0,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                    },
                },
            }),
            at(0),
        );
        pass.device.CreateShaderResourceView(
            &plan.buffer,
            Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_UNKNOWN,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: 0,
                        NumElements: plan.runs,
                        StructureByteStride: 16,
                        Flags: D3D12_BUFFER_SRV_FLAG_NONE,
                    },
                },
            }),
            at(1),
        );
        pass.device.CreateUnorderedAccessView(
            dst,
            None::<&ID3D12Resource>,
            Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: (size(dst) / 4).min(u64::from(u32::MAX)) as u32,
                        StructureByteStride: 0,
                        CounterOffsetInBytes: 0,
                        Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                    },
                },
            }),
            at(2),
        );
        list.ResourceBarrier(&[
            crate::host::transition(
                src,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            ),
            crate::host::transition(
                dst,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            ),
        ]);
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetComputeRootSignature(&pass.root);
        list.SetPipelineState(&pass.pso);
        let constants = [src_base as u32, dst_base as u32, plan.runs];
        list.SetComputeRoot32BitConstants(0, 3, constants.as_ptr().cast(), 0);
        // Root constants consume parameter zero; t0, t1 and u0 are 1, 2, 3.
        list.SetComputeRootDescriptorTable(1, table(0));
        list.SetComputeRootDescriptorTable(2, table(1));
        list.SetComputeRootDescriptorTable(3, table(2));
        list.Dispatch(plan.runs.div_ceil(64), 1, 1);
        list.ResourceBarrier(&[
            crate::host::transition(
                src,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            ),
            crate::host::transition(
                dst,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            ),
        ]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    static GPU_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct Rig {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
        allocator: ID3D12CommandAllocator,
        list: ID3D12GraphicsCommandList,
        fence: ID3D12Fence,
        event: HANDLE,
        messages: Option<ID3D12InfoQueue>,
        // Keep the serialization guard alive until every D3D12 object has
        // dropped; debug messages are process-global.
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    impl Rig {
        fn new() -> Option<Self> {
            let serial = GPU_TEST.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: plain WARP and D3D12 test setup.
            unsafe {
                let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                    .expect("the DXGI factory must be available for the detile test");
                let hardware = std::env::var_os("GTA6_D3D12_HARDWARE").is_some();
                let adapter: IDXGIAdapter = if hardware {
                    factory.EnumAdapters(0).ok()?
                } else {
                    factory.EnumWarpAdapter().ok()?
                };
                let desc = adapter
                    .cast::<IDXGIAdapter1>()
                    .expect("the adapter must expose IDXGIAdapter1")
                    .GetDesc1()
                    .expect("the adapter description must be readable");
                if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0) != hardware {
                    return None;
                }
                let debug = std::env::var_os("GTA6_D3D12_DEBUG").is_some();
                if debug {
                    let mut debug_layer: Option<ID3D12Debug> = None;
                    D3D12GetDebugInterface(&mut debug_layer)
                        .expect("GTA6_D3D12_DEBUG requires the D3D12 debug layer");
                    debug_layer
                        .iter()
                        .for_each(|layer| layer.EnableDebugLayer());
                }
                let mut device: Option<ID3D12Device> = None;
                D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device)
                    .expect("the selected adapter must create a D3D12 device");
                let device = device.expect("D3D12CreateDevice returned no device");
                let messages = debug.then(|| {
                    device
                        .cast::<ID3D12InfoQueue>()
                        .expect("GTA6_D3D12_DEBUG requires ID3D12InfoQueue")
                });
                let queue: ID3D12CommandQueue = device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                    .expect("the detile test command queue must be created");
                let allocator: ID3D12CommandAllocator = device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .expect("the detile test allocator must be created");
                let list: ID3D12GraphicsCommandList = device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .expect("the detile test command list must be created");
                let fence: ID3D12Fence = device
                    .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                    .expect("the detile test fence must be created");
                let event = CreateEventW(None, false, false, None)
                    .expect("the detile test event must be created");
                Some(Self {
                    device,
                    queue,
                    allocator,
                    list,
                    fence,
                    event,
                    messages,
                    _serial: serial,
                })
            }
        }

        fn buffer(
            &self,
            size: u64,
            heap: D3D12_HEAP_TYPE,
            state: D3D12_RESOURCE_STATES,
            flags: D3D12_RESOURCE_FLAGS,
        ) -> ID3D12Resource {
            let properties = D3D12_HEAP_PROPERTIES {
                Type: heap,
                CPUPageProperty: if heap == D3D12_HEAP_TYPE_CUSTOM {
                    D3D12_CPU_PAGE_PROPERTY_WRITE_BACK
                } else {
                    D3D12_CPU_PAGE_PROPERTY_UNKNOWN
                },
                MemoryPoolPreference: if heap == D3D12_HEAP_TYPE_CUSTOM {
                    D3D12_MEMORY_POOL_L0
                } else {
                    D3D12_MEMORY_POOL_UNKNOWN
                },
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: size,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut buffer: Option<ID3D12Resource> = None;
            // SAFETY: plain committed-buffer creation.
            unsafe {
                self.device
                    .CreateCommittedResource(
                        &properties,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        state,
                        None,
                        &mut buffer,
                    )
                    .unwrap();
            }
            buffer.unwrap()
        }

        fn drain_messages(&self, stage: &str) -> Option<String> {
            let queue = self.messages.as_ref()?;
            let mut first_error = None;
            // SAFETY: each message is copied into owned storage before its
            // variable-length description pointer is read.
            unsafe {
                let stored = queue.GetNumStoredMessages();
                for i in 0..stored {
                    let mut size = 0;
                    if queue.GetMessage(i, None, &mut size).is_err() || size == 0 {
                        continue;
                    }
                    let mut buffer = vec![0u64; size.div_ceil(8)];
                    let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                    if queue.GetMessage(i, Some(message), &mut size).is_ok() {
                        let message = &*message;
                        let text = std::slice::from_raw_parts(
                            message.pDescription,
                            message.DescriptionByteLength,
                        );
                        let text = String::from_utf8_lossy(text);
                        let text = text.trim_end_matches('\0');
                        eprintln!(
                            "D3D12 {stage} [id={} severity={}]: {text}",
                            message.ID.0, message.Severity.0,
                        );
                        if message.Severity.0 <= D3D12_MESSAGE_SEVERITY_ERROR.0
                            && first_error.is_none()
                        {
                            first_error = Some(text.to_owned());
                        }
                    }
                }
                queue.ClearStoredMessages();
            }
            first_error
        }

        fn list(&self, allocator: &ID3D12CommandAllocator) -> ID3D12GraphicsCommandList {
            // SAFETY: a live device and a reset allocator.
            unsafe {
                self.device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, None)
                    .expect("the detile test command list must be created")
            }
        }

        fn submit_and_wait(&mut self) {
            // SAFETY: an open list and a live queue.
            unsafe {
                self.list.Close().expect("the detile list must close");
                self.queue
                    .ExecuteCommandLists(&[Some(self.list.clone().cast().unwrap())]);
            }
            self.finish();
        }

        fn submit_two_and_wait(
            &mut self,
            other: &ID3D12GraphicsCommandList,
            other_allocator: &ID3D12CommandAllocator,
        ) {
            // Both lists are submitted before the fence is signalled, so both
            // descriptor heaps and plan buffers must remain live concurrently.
            // SAFETY: open lists and a live queue/fence/event.
            unsafe {
                self.list.Close().expect("the first list must close");
                other.Close().expect("the second list must close");
                self.queue.ExecuteCommandLists(&[
                    Some(self.list.clone().cast().unwrap()),
                    Some(other.clone().cast().unwrap()),
                ]);
            }
            self.finish();
            unsafe {
                other_allocator
                    .Reset()
                    .expect("the second allocator must reset after completion");
            }
        }

        fn finish(&mut self) {
            // SAFETY: executed lists and a live queue/fence/event.
            unsafe {
                let completed = self.fence.GetCompletedValue();
                if completed == u64::MAX {
                    let _ = self.drain_messages("before fence");
                    let reason = self.device.GetDeviceRemovedReason();
                    panic!("D3D12 device was removed before the detile fence: {reason:?}");
                }
                let next = completed.checked_add(1).unwrap();
                self.queue.Signal(&self.fence, next).unwrap();
                self.fence.SetEventOnCompletion(next, self.event).unwrap();
                let waited = WaitForSingleObject(self.event, INFINITE);
                assert_eq!(
                    waited,
                    windows::Win32::Foundation::WAIT_OBJECT_0,
                    "the detile fence wait failed: {:#x}",
                    waited.0
                );
                let reason = self.device.GetDeviceRemovedReason();
                if reason.is_err() {
                    let _ = self.drain_messages("after device removal");
                    panic!("D3D12 device was removed after the detile fence: {reason:?}");
                }
                let error = self.drain_messages("after completion");
                assert!(
                    error.is_none(),
                    "the D3D12 debug layer reported an error: {}",
                    error.unwrap_or_default()
                );
                self.allocator.Reset().unwrap();
                self.list.Reset(&self.allocator, None).unwrap();
            }
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            // SAFETY: our event handle.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.event);
            }
        }
    }

    fn copy_upload(
        list: &ID3D12GraphicsCommandList,
        dst: &ID3D12Resource,
        upload: &ID3D12Resource,
        bytes: &[u8],
        dst_offset: u64,
    ) {
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the upload buffer is CPU-visible and large enough for bytes;
        // the open list copies it before any later CPU write.
        unsafe {
            upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
            let written = D3D12_RANGE {
                Begin: 0,
                End: bytes.len(),
            };
            upload.Unmap(0, Some(&written));
            list.CopyBufferRegion(dst, dst_offset, upload, 0, bytes.len() as u64);
        }
    }

    fn read_buffer(buffer: &ID3D12Resource) -> Vec<u8> {
        let size = size(buffer) as usize;
        let mut bytes = vec![0; size];
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the readback resource belongs to a completed queue fence.
        unsafe {
            buffer.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(mapped.cast::<u8>(), bytes.as_mut_ptr(), size);
            buffer.Unmap(0, None);
        }
        bytes
    }

    fn reverse_plan(bytes: usize, source_base: usize, destination_base: usize) -> DetilePlan {
        let mut runs: Vec<_> = (0..bytes / 4)
            .map(|i| gta6_formats::texture::DetileRun {
                tiled: (source_base + i * 4) as u64,
                linear: (destination_base + (bytes - 4 - i * 4)) as u64,
                bytes: 4,
            })
            .collect();
        runs.reverse();
        DetilePlan {
            rows: vec![],
            runs,
            tiled_len: source_base + bytes,
            linear_len: destination_base + bytes,
        }
    }

    #[test]
    fn warp_records_multiple_subresources_with_distinct_plans() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let first = reverse_plan(32, 0, 0);
        let second = reverse_plan(32, 32, 0);
        let first_gpu = plan_buffer(&rig.device, &first).expect("first plan upload");
        let second_gpu = plan_buffer(&rig.device, &second).expect("second plan upload");
        let src_upload = rig.buffer(
            64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let readback = rig.buffer(
            64,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let tiled: Vec<u8> = (0..64).map(|i| (i * 7 + 3) as u8).collect();
        let mut expected = vec![0; 64];
        first.detile(&tiled, &mut expected[..32]).unwrap();
        second.detile(&tiled, &mut expected[32..]).unwrap();
        copy_upload(&rig.list, &src, &src_upload, &tiled, 0);
        let work = Work::new(
            pass,
            src,
            dst.clone(),
            vec![(first_gpu, 0), (second_gpu, 32)],
            0,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COMMON,
        )
        .expect("two disjoint subresource plans must be accepted");
        work.record(&rig.list);
        // SAFETY: the recorded work leaves dst in COPY_SOURCE.
        unsafe {
            rig.list.CopyBufferRegion(&readback, 0, &dst, 0, 64);
        }
        rig.submit_and_wait();
        assert_eq!(read_buffer(&readback), expected);
        let _ = work;
    }

    #[test]
    fn warp_keeps_two_in_flight_lists_descriptor_plans_and_bytes_distinct() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let other_allocator = unsafe {
            rig.device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .expect("the second allocator must be created")
        };
        let other = rig.list(&other_allocator);
        let plan_a = reverse_plan(64, 0, 0);
        let plan_b = reverse_plan(64, 0, 0);
        let gpu_a = plan_buffer(&rig.device, &plan_a).expect("first list plan");
        let gpu_b = plan_buffer(&rig.device, &plan_b).expect("second list plan");
        let bytes_a: Vec<u8> = (0..64).map(|i| (i * 3 + 11) as u8).collect();
        let bytes_b: Vec<u8> = (0..64).map(|i| (255 - i * 5) as u8).collect();
        let upload_a = rig.buffer(
            64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let upload_b = rig.buffer(
            64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src_a = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src_b = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst_a = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let dst_b = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let readback_a = rig.buffer(
            64,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let readback_b = rig.buffer(
            64,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        copy_upload(&rig.list, &src_a, &upload_a, &bytes_a, 0);
        copy_upload(&other, &src_b, &upload_b, &bytes_b, 0);
        let work_a = Work::new(
            pass.clone(),
            src_a,
            dst_a.clone(),
            vec![(gpu_a, 0)],
            0,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COMMON,
        )
        .expect("first in-flight work");
        let work_b = Work::new(
            pass,
            src_b,
            dst_b.clone(),
            vec![(gpu_b, 0)],
            0,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COMMON,
        )
        .expect("second in-flight work");
        assert_ne!(work_a.views.as_raw(), work_b.views.as_raw());
        work_a.record(&rig.list);
        work_b.record(&other);
        // SAFETY: each recorded work leaves its destination in COPY_SOURCE.
        unsafe {
            rig.list.CopyBufferRegion(&readback_a, 0, &dst_a, 0, 64);
            other.CopyBufferRegion(&readback_b, 0, &dst_b, 0, 64);
        }
        rig.submit_two_and_wait(&other, &other_allocator);
        let mut expected_a = vec![0; 64];
        let mut expected_b = vec![0; 64];
        plan_a.detile(&bytes_a, &mut expected_a).unwrap();
        plan_b.detile(&bytes_b, &mut expected_b).unwrap();
        assert_eq!(read_buffer(&readback_a), expected_a);
        assert_eq!(read_buffer(&readback_b), expected_b);
        let _ = (work_a, work_b);
    }

    #[test]
    fn warp_reuses_a_destination_after_a_previous_detile() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let plan = reverse_plan(64, 0, 0);
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let first_upload = rig.buffer(
            64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let second_upload = rig.buffer(
            64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let readback = rig.buffer(
            64,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let first_bytes: Vec<u8> = (0..64).map(|i| (i + 1) as u8).collect();
        let second_bytes: Vec<u8> = (0..64).map(|i| (191 - i) as u8).collect();
        copy_upload(&rig.list, &src, &first_upload, &first_bytes, 0);
        let first_work = Work::new(
            pass.clone(),
            src.clone(),
            dst.clone(),
            vec![(gpu_plan.clone(), 0)],
            0,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COMMON,
        )
        .expect("first destination use");
        first_work.record(&rig.list);
        copy_upload(&rig.list, &src, &second_upload, &second_bytes, 0);
        let second_work = Work::new(
            pass,
            src,
            dst.clone(),
            vec![(gpu_plan, 0)],
            0,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )
        .expect("destination reuse from COPY_SOURCE");
        second_work.record(&rig.list);
        // SAFETY: the second work leaves dst in COPY_SOURCE.
        unsafe {
            rig.list.CopyBufferRegion(&readback, 0, &dst, 0, 64);
        }
        rig.submit_and_wait();
        let mut expected = vec![0; 64];
        plan.detile(&second_bytes, &mut expected).unwrap();
        assert_eq!(read_buffer(&readback), expected);
        let _ = (first_work, second_work);
    }

    #[test]
    fn unaligned_or_out_of_range_runs_are_rejected() {
        let base = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![gta6_formats::texture::DetileRun {
                tiled: 0,
                linear: 0,
                bytes: 4,
            }],
            tiled_len: 4,
            linear_len: 4,
        };
        assert!(checked(&base));
        assert!(!checked(&gta6_formats::texture::DetilePlan {
            runs: vec![gta6_formats::texture::DetileRun {
                bytes: 2,
                ..base.runs[0]
            }],
            ..base.clone()
        }));
        for run in [
            gta6_formats::texture::DetileRun {
                tiled: 1,
                ..base.runs[0]
            },
            gta6_formats::texture::DetileRun {
                linear: 2,
                ..base.runs[0]
            },
            gta6_formats::texture::DetileRun {
                tiled: 4,
                ..base.runs[0]
            },
            gta6_formats::texture::DetileRun {
                linear: 4,
                ..base.runs[0]
            },
        ] {
            assert!(!checked(&gta6_formats::texture::DetilePlan {
                runs: vec![run],
                ..base.clone()
            }));
        }
        assert!(!checked(&gta6_formats::texture::DetilePlan {
            tiled_len: 0,
            ..base.clone()
        }));
        assert!(!checked(&gta6_formats::texture::DetilePlan {
            tiled_len: u32::MAX as usize + 1,
            ..base.clone()
        }));
        assert!(!checked(&gta6_formats::texture::DetilePlan {
            linear_len: u32::MAX as usize + 1,
            ..base.clone()
        }));
        let longest = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![gta6_formats::texture::DetileRun {
                bytes: u32::MAX - 7,
                ..base.runs[0]
            }],
            tiled_len: u32::MAX as usize,
            linear_len: u32::MAX as usize,
        };
        assert!(checked(&longest));
        assert!(!checked(&gta6_formats::texture::DetilePlan {
            runs: vec![gta6_formats::texture::DetileRun {
                bytes: u32::MAX - 3,
                ..base.runs[0]
            }],
            ..longest
        }));
    }

    #[test]
    fn overlapping_or_out_of_range_buffers_are_rejected() {
        let Some(rig) = Rig::new() else {
            return;
        };
        let plan = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![gta6_formats::texture::DetileRun {
                tiled: 0,
                linear: 0,
                bytes: 4,
            }],
            tiled_len: 4,
            linear_len: 4,
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let shared = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let other = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        assert!(record(&rig.list, &pass, &shared, &shared, &gpu_plan, 0, 0).is_err());
        assert!(record(&rig.list, &pass, &shared, &shared, &gpu_plan, 0, 8).is_err());
        assert!(record(&rig.list, &pass, &shared, &other, &gpu_plan, 1, 0).is_err());
        assert!(record(&rig.list, &pass, &shared, &other, &gpu_plan, 64, 0).is_err());
        let _ = rig.drain_messages("after rejection checks");
    }

    #[test]
    fn a_destination_without_uav_support_is_rejected() {
        let Some(rig) = Rig::new() else {
            return;
        };
        let plan = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![gta6_formats::texture::DetileRun {
                tiled: 0,
                linear: 0,
                bytes: 4,
            }],
            tiled_len: 4,
            linear_len: 4,
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let source = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let destination = rig.buffer(
            64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_NONE,
        );
        assert!(
            record(&rig.list, &pass, &source, &destination, &gpu_plan, 0, 0).is_err(),
            "a RAW UAV cannot target a resource without ALLOW_UNORDERED_ACCESS"
        );
        let _ = rig.drain_messages("after non-UAV rejection check");
    }

    #[test]
    fn warp_dispatches_multiple_groups() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        let count = 70usize;
        let bytes = count * 4;
        let plan = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: (0..count)
                .map(|i| gta6_formats::texture::DetileRun {
                    tiled: (i * 4) as u64,
                    linear: ((count - 1 - i) * 4) as u64,
                    bytes: 4,
                })
                .collect(),
            tiled_len: bytes,
            linear_len: bytes,
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let source_bytes: Vec<u8> = (0..bytes).map(|i| i as u8).collect();
        let mut expected = vec![0xCD; bytes];
        plan.detile(&source_bytes, &mut expected).unwrap();
        let upload = rig.buffer(
            bytes as u64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src = rig.buffer(
            bytes as u64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst = rig.buffer(
            bytes as u64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let readback = rig.buffer(
            bytes as u64,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let mut mapped = std::ptr::null_mut();
        unsafe {
            upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(source_bytes.as_ptr(), mapped.cast::<u8>(), bytes);
            let written = D3D12_RANGE {
                Begin: 0,
                End: bytes,
            };
            upload.Unmap(0, Some(&written));
            rig.list.CopyBufferRegion(&src, 0, &upload, 0, bytes as u64);
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            rig.list.CopyBufferRegion(&dst, 0, &upload, 0, bytes as u64);
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COMMON,
            )]);
        }
        let _work = record(&rig.list, &pass, &src, &dst, &gpu_plan, 0, 0)
            .expect("the multi-group dispatch must record");
        unsafe {
            rig.list
                .CopyBufferRegion(&readback, 0, &dst, 0, bytes as u64);
        }
        rig.submit_and_wait();
        let mut actual = vec![0; bytes];
        unsafe {
            let mut mapped = std::ptr::null_mut();
            readback.Map(0, None, Some(&mut mapped)).unwrap();
            actual.copy_from_slice(std::slice::from_raw_parts(mapped.cast::<u8>(), bytes));
            readback.Unmap(0, None);
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn warp_copies_the_same_bytes_as_the_cpu_plan() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        let plan = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![
                gta6_formats::texture::DetileRun {
                    tiled: 0,
                    linear: 256,
                    bytes: 64,
                },
                gta6_formats::texture::DetileRun {
                    tiled: 64,
                    linear: 0,
                    bytes: 64,
                },
                gta6_formats::texture::DetileRun {
                    tiled: 512,
                    linear: 512,
                    bytes: 128,
                },
            ],
            tiled_len: 1024,
            linear_len: 1024,
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let src_upload = rig.buffer(
            1024,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src = rig.buffer(
            1024,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst = rig.buffer(
            1024,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let dst_upload = rig.buffer(
            1024,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        // Destination, source, run-plan and the original upload land in one
        // readback so a failure names the first stage that lost the bytes.
        let readback = rig.buffer(
            1024 + 1024 + 64 + 1024,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let tiled: Vec<u8> = (0..1024).map(|i| (i % 251) as u8).collect();
        let mut expected = vec![0xCD; 1024];
        plan.detile(&tiled, &mut expected).unwrap();
        let mut mapped = std::ptr::null_mut();
        // Give the destination the same known initial bytes as the CPU plan,
        // so bytes outside every detile run are compared too.
        unsafe {
            dst_upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::slice::from_raw_parts_mut(mapped.cast::<u8>(), 1024).fill(0xCD);
            let written = D3D12_RANGE {
                Begin: 0,
                End: 1024,
            };
            dst_upload.Unmap(0, Some(&written));
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            rig.list.CopyBufferRegion(&dst, 0, &dst_upload, 0, 1024);
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COMMON,
            )]);
        }
        // SAFETY: populate the upload buffer, publish it, then copy it into the
        // device-local source that the compute shader reads.
        unsafe {
            src_upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(tiled.as_ptr(), mapped.cast::<u8>(), tiled.len());
            assert_eq!(
                std::slice::from_raw_parts(mapped.cast::<u8>(), tiled.len()),
                tiled,
                "the mapped upload pointer did not receive the CPU bytes"
            );
            let written = D3D12_RANGE {
                Begin: 0,
                End: tiled.len(),
            };
            src_upload.Unmap(0, Some(&written));
            rig.list.CopyBufferRegion(&src, 0, &src_upload, 0, 1024);
        }
        let _work = record(&rig.list, &pass, &src, &dst, &gpu_plan, 0, 0)
            .expect("the detile dispatch must record");
        // SAFETY: an open list; move the source out of COPY_DEST for its
        // diagnostic readback. dst is already COPY_SOURCE and the upload
        // plan is GENERIC_READ.
        unsafe {
            rig.list.ResourceBarrier(&[crate::host::transition(
                &src,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            rig.list.CopyBufferRegion(&readback, 0, &dst, 0, 1024);
            rig.list.CopyBufferRegion(&readback, 1024, &src, 0, 1024);
            rig.list
                .CopyBufferRegion(&readback, 2048, &gpu_plan.buffer, 0, 48);
            rig.list
                .CopyBufferRegion(&readback, 2112, &src_upload, 0, 1024);
        }
        rig.submit_and_wait();
        let mut upload_after = vec![0; 1024];
        // SAFETY: remap the completed upload buffer to check that the runtime
        // retained the CPU publication before reading the GPU copy.
        unsafe {
            src_upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(
                mapped.cast::<u8>(),
                upload_after.as_mut_ptr(),
                upload_after.len(),
            );
            src_upload.Unmap(0, None);
        }
        assert_eq!(
            upload_after, tiled,
            "the upload buffer lost its CPU bytes after submission"
        );
        let mut actual = vec![0; 1024 + 1024 + 64 + 1024];
        // SAFETY: the completed readback buffer is mapped for its whole size.
        unsafe {
            readback.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(mapped.cast::<u8>(), actual.as_mut_ptr(), actual.len());
        }
        let first_difference = |got: &[u8], want: &[u8]| {
            got.iter()
                .zip(want)
                .position(|(&got, &want)| got != want)
                .map(|at| (at, got[at], want[at]))
        };
        assert_eq!(
            first_difference(&actual[1024..2048], &tiled),
            None,
            "the GPU source copy did not publish the input"
        );
        let mut expected_runs = Vec::with_capacity(plan.runs.len() * 16);
        for run in &plan.runs {
            expected_runs.extend_from_slice(&(run.tiled as u32).to_le_bytes());
            expected_runs.extend_from_slice(&(run.linear as u32).to_le_bytes());
            expected_runs.extend_from_slice(&run.bytes.to_le_bytes());
            expected_runs.extend_from_slice(&0u32.to_le_bytes());
        }
        assert_eq!(
            first_difference(&actual[2048..2048 + expected_runs.len()], &expected_runs),
            None,
            "the run plan did not publish its structured records"
        );
        assert_eq!(
            first_difference(&actual[..1024], &expected),
            None,
            "the compute shader did not detile the published input"
        );
        assert_eq!(
            first_difference(&actual[2112..3136], &tiled),
            None,
            "the CPU upload buffer did not publish the input"
        );
    }

    #[test]
    fn warp_honors_nonzero_source_and_destination_offsets() {
        let Some(mut rig) = Rig::new() else {
            return;
        };
        const SRC_BASE: u32 = 256;
        const DST_BASE: u32 = 128;
        const RUN_BYTES: usize = 64;
        let plan = gta6_formats::texture::DetilePlan {
            rows: vec![],
            runs: vec![gta6_formats::texture::DetileRun {
                tiled: 0,
                linear: 0,
                bytes: RUN_BYTES as u32,
            }],
            tiled_len: RUN_BYTES,
            linear_len: RUN_BYTES,
        };
        let pass = make(&rig.device).expect("detile shader must compile on WARP");
        let gpu_plan = plan_buffer(&rig.device, &plan).expect("plan upload");
        let src_upload = rig.buffer(
            512,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let src = rig.buffer(
            512,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let dst = rig.buffer(
            512,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        );
        let dst_upload = rig.buffer(
            512,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let readback = rig.buffer(
            256,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        );
        let tiled: Vec<u8> = (0..512).map(|i| (i % 251) as u8).collect();
        let source = &tiled[SRC_BASE as usize..][..RUN_BYTES];
        let mut expected = vec![0xCD; 512];
        plan.detile(source, &mut expected[DST_BASE as usize..])
            .unwrap();
        let mut mapped = std::ptr::null_mut();
        unsafe {
            dst_upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::slice::from_raw_parts_mut(mapped.cast::<u8>(), 512).fill(0xCD);
            let written = D3D12_RANGE { Begin: 0, End: 512 };
            dst_upload.Unmap(0, Some(&written));
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            rig.list.CopyBufferRegion(&dst, 0, &dst_upload, 0, 512);
            rig.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COMMON,
            )]);

            src_upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(tiled.as_ptr(), mapped.cast::<u8>(), tiled.len());
            let written = D3D12_RANGE {
                Begin: 0,
                End: tiled.len(),
            };
            src_upload.Unmap(0, Some(&written));
            rig.list.CopyBufferRegion(
                &src,
                u64::from(SRC_BASE),
                &src_upload,
                u64::from(SRC_BASE),
                RUN_BYTES as u64,
            );
        }
        let _work = record(&rig.list, &pass, &src, &dst, &gpu_plan, SRC_BASE, DST_BASE)
            .expect("the offset detile dispatch must record");
        unsafe {
            rig.list.ResourceBarrier(&[crate::host::transition(
                &src,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            rig.list
                .CopyBufferRegion(&readback, 0, &dst, u64::from(DST_BASE), RUN_BYTES as u64);
            rig.list
                .CopyBufferRegion(&readback, 64, &src, u64::from(SRC_BASE), RUN_BYTES as u64);
            rig.list
                .CopyBufferRegion(&readback, 128, &gpu_plan.buffer, 0, 16);
            rig.list.CopyBufferRegion(
                &readback,
                192,
                &src_upload,
                u64::from(SRC_BASE),
                RUN_BYTES as u64,
            );
        }
        rig.submit_and_wait();
        let mut actual = vec![0; 256];
        unsafe {
            readback.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(mapped.cast::<u8>(), actual.as_mut_ptr(), actual.len());
        }
        let first_difference = |got: &[u8], want: &[u8]| {
            got.iter()
                .zip(want)
                .position(|(&got, &want)| got != want)
                .map(|at| (at, got[at], want[at]))
        };
        assert_eq!(
            first_difference(
                &actual[..RUN_BYTES],
                &expected[DST_BASE as usize..][..RUN_BYTES]
            ),
            None,
            "the offset destination did not receive the detiled run"
        );
        assert_eq!(
            first_difference(&actual[64..128], source),
            None,
            "the offset source did not publish the input"
        );
        assert_eq!(
            first_difference(&actual[192..256], source),
            None,
            "the offset upload did not publish the input"
        );
    }
}
