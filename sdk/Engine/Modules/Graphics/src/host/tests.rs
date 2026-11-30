//! Tests of the host device and its command lists.
//!
//! Kept out of `host.rs` because that file had grown past the 512 KiB
//! source limit the repository policy enforces (`Builder/src/policy.rs`);
//! nothing here changed but its place.

use super::*;

#[test]
fn spare_reuses_exact_size_and_obeys_byte_bound() {
    let mut spare = Spare::new();
    assert!(spare.give((1, 64), 64, 128).is_none());
    assert!(spare.give((2, 64), 64, 128).is_none());
    assert_eq!(spare.give((3, 128), 128, 128), Some((3, 128)));
    assert_eq!(spare.bytes, 128);
    assert_eq!(spare.take(32), None);
    assert_eq!(spare.take(64), Some((2, 64)));
    assert_eq!(spare.bytes, 64);
    assert_eq!(spare.take(64), Some((1, 64)));
    assert_eq!(spare.bytes, 0);
    assert_eq!(spare.give((4, 256), 256, 128), Some((4, 256)));
    assert_eq!(spare.bytes, 0);
}

#[test]
fn submission_moves_steps_and_keeps_captured_resources_until_reset() {
    use std::sync::Arc;

    let held = Arc::new(std::sync::atomic::AtomicUsize::new(7));
    let deferred = Mutex::new(Deferred::default());
    deferred.lock().unwrap().copies = vec![
        Step::Run(Arc::new({
            let held = held.clone();
            move || {
                held.store(9, Ordering::Relaxed);
            }
        })),
        Step::Copy(20, 10, 4),
    ];
    let allocation = deferred.lock().unwrap().copies.as_ptr();
    assert_eq!(Arc::strong_count(&held), 2);
    {
        let copies = DeferredCopies::take(&deferred);
        assert_eq!(copies.len(), 2);
        assert_eq!(Arc::strong_count(&held), 2);
        assert!(deferred.lock().unwrap().copies.is_empty());
    }
    let restored = deferred.lock().unwrap();
    assert_eq!(restored.copies.as_ptr(), allocation);
    assert_eq!(Arc::strong_count(&held), 2);
    assert!(matches!(restored.copies[1], Step::Copy(20, 10, 4)));
    drop(restored);
    drop(deferred);
    assert_eq!(Arc::strong_count(&held), 1);
}

#[test]
fn submission_restores_originals_before_reentrant_steps_and_on_unwind() {
    let deferred = Mutex::new(Deferred::default());
    deferred.lock().unwrap().copies = vec![Step::Copy(1, 10, 1), Step::Copy(2, 20, 1)];
    {
        let _copies = DeferredCopies::take(&deferred);
        deferred.lock().unwrap().copies.push(Step::Copy(3, 30, 1));
    }
    let restored = deferred.lock().unwrap();
    assert!(matches!(
        restored.copies.as_slice(),
        [
            Step::Copy(1, 10, 1),
            Step::Copy(2, 20, 1),
            Step::Copy(3, 30, 1),
        ]
    ));
    drop(restored);

    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _copies = DeferredCopies::take(&deferred);
        panic!("submission interrupted");
    }));
    assert!(unwound.is_err());
    let restored = deferred.lock().unwrap();
    assert!(matches!(
        restored.copies.as_slice(),
        [
            Step::Copy(1, 10, 1),
            Step::Copy(2, 20, 1),
            Step::Copy(3, 30, 1),
        ]
    ));
}

#[test]
fn parallel_fills_allow_shared_sources_but_not_destination_aliases() {
    // Sources may overlap: every job only reads them.
    assert!(HostList::independent_fills(&[
        (100, 10, 8),
        (120, 12, 8),
        (140, 10, 8),
    ]));
    // A destination may not overlap another destination.
    assert!(!HostList::independent_fills(&[(100, 10, 8), (104, 30, 8),]));
    // Nor may it overlap a source, in either recording order.
    assert!(!HostList::independent_fills(
        &[(100, 10, 8), (120, 104, 8),]
    ));
    assert!(!HostList::independent_fills(
        &[(100, 104, 8), (120, 10, 8),]
    ));
    // Empty fills do not touch memory; overflow is rejected.
    assert!(HostList::independent_fills(&[(usize::MAX, 0, 0)]));
    assert!(!HostList::independent_fills(&[(usize::MAX, 0, 1)]));
}

#[cfg(windows)]
#[test]
fn parallel_fills_copy_every_byte_before_returning() {
    const N: usize = 8;
    const LEN: usize = 4 << 10;
    let sources: Vec<Vec<u8>> = (0..N)
        .map(|i| (0..LEN).map(|k| (i * 37 + k * 11) as u8).collect())
        .collect();
    let mut destination = vec![0; N * LEN];
    let fills: Vec<(usize, usize, usize)> = sources
        .iter()
        .enumerate()
        .map(|(i, source)| {
            (
                destination.as_mut_ptr() as usize + i * LEN,
                source.as_ptr() as usize,
                LEN,
            )
        })
        .collect();
    assert!(HostList::prepare_fills(&fills));
    for (i, source) in sources.iter().enumerate() {
        assert_eq!(&destination[i * LEN..(i + 1) * LEN], source);
    }
}

#[test]
fn joined_fetch_copies_joins_only_contiguous_pieces_of_one_copy() {
    const PIECE: usize = 64 << 10;
    let pieces = [
        (7, 0, PIECE, 0),
        (7, PIECE, 2 * PIECE, PIECE as u64),
        (7, 3 * PIECE, 4 * PIECE, 3 * PIECE as u64),
        (8, 0, PIECE, 4 * PIECE as u64),
    ];
    assert_eq!(
        joined_fetch_copies(&pieces, |a, b| a == b),
        vec![
            (7, 0, 2 * PIECE, 0),
            (7, 3 * PIECE, 4 * PIECE, 3 * PIECE as u64),
            (8, 0, PIECE, 4 * PIECE as u64),
        ]
    );
}

#[test]
fn joined_fetch_copies_keeps_source_and_destination_gaps_separate() {
    const PIECE: usize = 64 << 10;
    let source_gap = [(1, 0, PIECE, 0), (1, 2 * PIECE, 3 * PIECE, PIECE as u64)];
    assert_eq!(joined_fetch_copies(&source_gap, |a, b| a == b), source_gap);
    let destination_gap = [(1, 0, PIECE, 0), (1, PIECE, 2 * PIECE, PIECE as u64 + 1)];
    assert_eq!(
        joined_fetch_copies(&destination_gap, |a, b| a == b),
        destination_gap
    );
    assert!(joined_fetch_copies::<u32>(&[], |a, b| a == b).is_empty());
}

#[test]
fn presentation_geometry_preserves_source_aspect() {
    assert_eq!(
        present_viewport(3840, 2160, 2752, 1152),
        (352, 0, 2048, 1152)
    );
    assert_eq!(
        present_viewport(3840, 2160, 3440, 1440),
        (440, 0, 2560, 1440)
    );
    assert_eq!(present_viewport(3840, 2160, 3840, 2160), (0, 0, 3840, 2160));
    assert_eq!(
        present_viewport(1920, 1080, 1000, 1000),
        (0, 218, 1000, 563)
    );
    assert_eq!(present_viewport(0, 1080, 1000, 1000), (0, 0, 1000, 1000));
    assert_eq!(presentation_edge_guard(0, true), 0.0);
    assert_eq!(presentation_edge_guard(96, true), 0.0);
    assert_eq!(presentation_edge_guard(120, false), 0.0);
    assert_eq!(presentation_edge_guard(120, true), 1.0);
    assert_eq!(presentation_edge_guard(144, true), 1.0);
    assert_eq!(presentation_edge_guard(192, true), 0.0);
}

/// The 16:9 title on a 21:9 screen: the default covers the screen and
/// cuts the overflow from the top; bars remain available; stretch fills
/// without keeping the proportions.
#[test]
fn presentation_fill_covers_the_screen() {
    use PresentFill::{Bars, Center, Cover, Stretch};
    // Cover: the width fits, the height reaches past the top edge.
    assert_eq!(
        present_viewport_for(Cover, 3840, 2160, 3440, 1440),
        (0, -495, 3440, 1935)
    );
    // A narrower output than the source's shape: the height fits, the
    // width reaches past both sides.
    assert_eq!(
        present_viewport_for(Cover, 3840, 2160, 1000, 1000),
        (-389, 0, 1778, 1000)
    );
    // Center splits the same overflow evenly.
    assert_eq!(
        present_viewport_for(Center, 3840, 2160, 3440, 1440),
        (0, -247, 3440, 1935)
    );
    // Bars keeps the centred fit of the aspect test above.
    assert_eq!(
        present_viewport_for(Bars, 3840, 2160, 3440, 1440),
        (440, 0, 2560, 1440)
    );
    // Stretch fills the output exactly.
    assert_eq!(
        present_viewport_for(Stretch, 3840, 2160, 3440, 1440),
        (0, 0, 3440, 1440)
    );
    // Same size: every mode is the identity.
    for fill in [Cover, Center, Bars, Stretch] {
        assert_eq!(
            present_viewport_for(fill, 3440, 1440, 3440, 1440),
            (0, 0, 3440, 1440)
        );
    }
    // Degenerate sources fall back to the whole output.
    assert_eq!(
        present_viewport_for(Cover, 0, 1080, 3440, 1440),
        (0, 0, 3440, 1440)
    );
}

#[test]
fn presentation_views_name_typed_formats() {
    assert_eq!(
        present_source_format(27),
        Some((DXGI_FORMAT_R8G8B8A8_UNORM, false))
    );
    assert_eq!(
        present_source_format(28),
        Some((DXGI_FORMAT_R8G8B8A8_UNORM, false))
    );
    assert_eq!(
        present_source_format(29),
        Some((DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, true))
    );
    assert_eq!(
        present_source_format(90),
        Some((DXGI_FORMAT_B8G8R8X8_UNORM, false))
    );
    assert_eq!(
        present_source_format(92),
        Some((DXGI_FORMAT_B8G8R8X8_UNORM, false))
    );
    assert_eq!(
        present_source_format(87),
        Some((DXGI_FORMAT_B8G8R8A8_UNORM, false))
    );
    assert_eq!(
        present_source_format(91),
        Some((DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, true))
    );
    assert_eq!(
        present_source_format(88),
        Some((DXGI_FORMAT_B8G8R8X8_UNORM, false))
    );
    assert_eq!(
        present_source_format(93),
        Some((DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, true))
    );
    assert_eq!(
        present_source_format(23),
        Some((DXGI_FORMAT_R10G10B10A2_UNORM, false))
    );
    assert_eq!(
        present_source_format(24),
        Some((DXGI_FORMAT_R10G10B10A2_UNORM, false))
    );
    assert_eq!(
        present_source_format(9),
        Some((DXGI_FORMAT_R16G16B16A16_FLOAT, false))
    );
    assert_eq!(
        present_source_format(10),
        Some((DXGI_FORMAT_R16G16B16A16_FLOAT, false))
    );
    assert_eq!(present_source_format(71), None);
}

#[test]
fn presentation_omits_matching_source_barriers() {
    assert_eq!(
        present_source_steps(D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
        (false, false)
    );
    assert_eq!(
        present_source_steps(D3D12_RESOURCE_STATE_COPY_SOURCE),
        (true, true)
    );
    assert_eq!(
        present_source_steps(D3D12_RESOURCE_STATE_RENDER_TARGET),
        (true, true)
    );
}

#[test]
fn presentation_retires_source_views_before_descriptor_wrap() {
    assert!(!presentation_descriptor_wrap(0));
    assert!(!presentation_descriptor_wrap(PRESENT_VIEWS - 1));
    assert!(presentation_descriptor_wrap(PRESENT_VIEWS));
    assert!(presentation_descriptor_wrap(PRESENT_VIEWS * 2));
}

#[test]
fn presentation_shaders_compile() {
    use windows::core::s;
    assert!(
        !compile(PRESENT_CORNERS, s!("corner"), s!("vs_5_1"))
            .unwrap()
            .is_empty()
    );
    for srgb in [false, true] {
        let source = format!(
            "#define LINEAR_INPUT {}\n{}",
            u8::from(srgb),
            PRESENT_PIXELS
        );
        assert!(
            !compile(&source, s!("present"), s!("ps_5_1"))
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn presentation_pipelines_create_on_a_d3d12_device() {
    let Some(host) = host() else {
        return;
    };
    for (format, srgb) in [
        (DXGI_FORMAT_R8G8B8A8_UNORM, false),
        (DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, true),
    ] {
        if let Err(error) = PresentPass::make(&host.device, format, srgb) {
            let debug = host.log_messages();
            panic!(
                "presentation PSO {format:?}, sRGB={srgb}: {error}; debug layer: {}",
                debug.as_deref().unwrap_or("no message")
            );
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn presentation_pass_centers_source_and_guards_scaled_edges() {
    let Some(host) = host() else {
        return;
    };
    let device = &host.device;
    let default_heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let texture =
        |width: u32, height: u32, state: D3D12_RESOURCE_STATES, flags: D3D12_RESOURCE_FLAGS| {
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain 2D texture creation with our output.
            unsafe {
                device.CreateCommittedResource(
                    &default_heap,
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: u64::from(width),
                        Height: height,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Flags: flags,
                        ..Default::default()
                    },
                    state,
                    None,
                    &mut made,
                )?;
            }
            made.ok_or_else(windows::core::Error::empty)
        };
    let source = texture(
        16,
        9,
        D3D12_RESOURCE_STATE_COPY_DEST,
        D3D12_RESOURCE_FLAG_NONE,
    )
    .expect("source texture");
    let target = texture(
        44,
        18,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
    )
    .expect("target texture");
    let (upload, data) = host.upload_buffer(16 * 9 * 4).expect("upload buffer");
    // Vertical red, green and blue bands make a shifted or clamped UV
    // visible instead of merely testing that the target is non-black.
    // SAFETY: the mapped upload buffer spans exactly this many bytes.
    let bytes = unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), 16 * 9 * 4) };
    for y in 0..9 {
        for x in 0..16 {
            let color: [u8; 4] = if x < 5 {
                [255, 0, 0, 255]
            } else if x < 11 {
                [0, 255, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            bytes[(y * 16 + x) * 4..][..4].copy_from_slice(&color);
        }
    }

    let pass = PresentPass::new(device).expect("presentation descriptors");
    let (root, pipeline) = PresentPass::make(device, DXGI_FORMAT_R8G8B8A8_UNORM, false)
        .expect("presentation pipeline");
    let source_view = pass.view(device, &source, DXGI_FORMAT_R8G8B8A8_UNORM);
    let target_view = host.rtv(Some(&target), None);
    let work = host.new_list().expect("command list");
    let list = &work.list;
    // SAFETY: live textures and an upload buffer; the placed footprint
    // matches the tightly packed 16x9 RGBA rows written above.
    unsafe {
        list.CopyTextureRegion(
            &D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&source),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            },
            0,
            0,
            0,
            &D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&upload),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                            Width: 16,
                            Height: 9,
                            Depth: 1,
                            RowPitch: 64,
                        },
                    },
                },
            },
            None,
        );
        list.ResourceBarrier(&[
            transition(
                &source,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            ),
            transition(
                &source,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            ),
        ]);
        list.ClearRenderTargetView(target_view, &[0.0, 0.0, 0.0, 1.0], None);
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&root);
        let viewport_values = [6.0_f32, 0.0, 32.0, 18.0, 1.0];
        list.SetGraphicsRoot32BitConstants(0, 5, viewport_values.as_ptr().cast(), 0);
        list.SetPipelineState(&pipeline);
        list.SetGraphicsRootDescriptorTable(1, source_view);
        list.OMSetRenderTargets(1, Some(&target_view), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 6.0,
            TopLeftY: 0.0,
            Width: 32.0,
            Height: 18.0,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT {
            left: 6,
            top: 0,
            right: 38,
            bottom: 18,
        }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(
            4,
        ));
        list.DrawInstanced(3, 1, 0, 0);
        // The source started as COPY_SOURCE: presentation must put it
        // back there, with no matching-state restoration barrier.
        list.ResourceBarrier(&[
            transition(
                &source,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            ),
            transition(
                &target,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            ),
        ]);
    }
    // Keep every read-back resource alive through execution. Releasing it
    // while the submitted list still refers to it can remove the device.
    let (source_readback, _) =
        crate::capture::read_back(device, list, &source).expect("source readback");
    let (readback, footprint) =
        crate::capture::read_back(device, list, &target).expect("target readback");
    // SAFETY: all commands name live resources and the list is still open.
    unsafe { list.Close() }.expect("close command list");
    host.execute(&[&work]);
    assert_eq!(host.log_messages(), None, "the debug layer found an error");

    // SAFETY: execution finished; the mapping covers every footprint row.
    unsafe {
        let mut data = std::ptr::null_mut();
        readback
            .Map(0, None, Some(&mut data))
            .expect("map readback");
        let row = std::slice::from_raw_parts(
            data.cast::<u8>()
                .add(9 * footprint.Footprint.RowPitch as usize),
            footprint.Footprint.RowPitch as usize,
        );
        let pixel = |x: usize| [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]];
        for x in (0..6).chain(38..44) {
            assert_eq!(pixel(x), [0, 0, 0, 255], "black bar pixel {x}");
        }
        assert_eq!(pixel(6), [0, 0, 0, 255], "guarded left edge");
        assert_eq!(pixel(7), [255, 0, 0, 255], "source left band");
        assert_eq!(pixel(22), [0, 255, 0, 255], "source middle");
        assert_eq!(pixel(36), [0, 0, 255, 255], "source right band");
        assert_eq!(pixel(37), [0, 0, 0, 255], "guarded right edge");
        for x in 7..37 {
            assert!(
                pixel(x)[..3].iter().any(|&channel| channel != 0),
                "blank image pixel {x}"
            );
        }
        readback.Unmap(0, None);
    }
    drop(source_readback);
}

#[test]
fn sparse_copies_preserve_islands_and_observe_remaps() {
    use windows_sys::Win32::System::Memory::*;
    const N: usize = 5 << 16;
    // SAFETY: we reserve a private region, commit selected pages inside it,
    // and only directly access the pages while they are writable.
    unsafe {
        let base = VirtualAlloc(std::ptr::null(), N, MEM_RESERVE, PAGE_NOACCESS).cast::<u8>();
        assert!(!base.is_null());
        let mut expected = vec![0; N];
        for (offset, value) in [(0, 9), (2 << 16, 37), (N - 4096, 85)] {
            let at = base.add(offset);
            assert_eq!(
                VirtualAlloc(at.cast(), 4096, MEM_COMMIT, PAGE_READWRITE),
                at.cast()
            );
            at.write_bytes(value, 4096);
            expected[offset..offset + 4096].fill(value);
        }
        for remap in [false, true] {
            if remap {
                let mut old = 0;
                assert_ne!(
                    VirtualProtect(base.cast(), 4096, PAGE_NOACCESS, &mut old),
                    0
                );
                expected[..4096].fill(0);
                let at = base.add(1 << 16);
                assert_eq!(
                    VirtualAlloc(at.cast(), 4096, MEM_COMMIT, PAGE_READWRITE),
                    at.cast()
                );
                at.write_bytes(0xc7, 4096);
                expected[1 << 16..(1 << 16) + 4096].fill(0xc7);
            }
            let mut out = vec![0xee; N];
            super::copy_mapped(out.as_mut_ptr().add(27), base.add(27), N - 54, false);
            assert_eq!(out[27..N - 27], expected[27..N - 27]);
            assert!(out[..27].iter().chain(&out[N - 27..]).all(|&v| v == 0xee));
        }
        assert_ne!(VirtualFree(base.cast(), 0, MEM_RELEASE), 0);
    }
}

#[test]
fn warp_adapter_accepts_only_software() {
    // This probes DXGI without creating a D3D12 device or running a title.
    // SAFETY: plain DXGI adapter queries.
    let raw = unsafe {
        let Ok(factory) = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)) else {
            return;
        };
        factory.EnumWarpAdapter::<IDXGIAdapter>()
    };
    let Ok(raw) = raw else { return };
    // SAFETY: EnumWarpAdapter returns a DXGI adapter, which implements
    // IDXGIAdapter1; `raw` owns that interface.
    let desc = unsafe { raw.cast::<IDXGIAdapter1>().unwrap().GetDesc1().unwrap() };
    eprintln!(
        "EnumWarpAdapter: vendor={:#x}, flags={:#x}",
        desc.VendorId, desc.Flags
    );
    assert_eq!(
        warp_adapter().is_ok(),
        desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
    );
}
