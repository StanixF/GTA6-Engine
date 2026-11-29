//! A console wave64 compute program on a host of 32-lane waves: a wave reduction inside a
//! per-lane branch, with that branch taken wave-wide ([`crate::structure::structure_wide`])
//! so that the two host waves can exchange their halves inside it. Lowered, validated by
//! `dxil.dll` when present, and run on the host GPU when it takes waves of 32.

use std::collections::HashSet;

use super::host::{Dispatch, Host, Root, View};
use super::{HostShader, lower, validator};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{ShaderError, io, ir, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;

/// 64 threads in one console wave. Each thread t holds the bit `1 << (t >> 1)`; the threads
/// below s0 (a root constant) OR theirs over the wave inside `if (t < s0) { ... }` and store
/// the result to dword 0 of the raw UAV.
/// `skip`: the branch past the body when no thread is below s0: `s_cbranch_execz`, or
/// `s_cbranch_scc0` on the SCC `s_and_saveexec` sets ("some lane is left").
fn program(skip: u32) -> NativeProgram {
    let mut words = vec![
        0x7E0A_0281, // v_mov_b32 v5, 1
        0x2C0C_0081, // v_lshrrev_b32 v6, 1, v0
        0x340E_0B06, // v_lshlrev_b32 v7, v6, v5
        0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
        skip | 23,   // the branch to the restore of EXEC
    ];
    words.extend_from_slice(&super::wave::WAVE_OR_V7_TO_S7);
    words.extend_from_slice(&[
        0x7E00_0207, // v_mov_b32 v0, s7
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
        0xBEFE_040C,          // s_mov_b64 exec, s[12:13]
    ]);
    native(&words)
}

/// A wave64 compute program of 64 threads (one console wave; the thread index in v0) with 4
/// root constants in s0..s3 and a raw UAV's descriptor in s[8:11], then `body`.
fn native(body: &[u32]) -> NativeProgram {
    native_of(body, true, 64)
}

/// The same for a console of 32-lane waves when `wave64` is not set, with `threads` threads.
fn native_of(body: &[u32], wave64: bool, threads: u32) -> NativeProgram {
    let mut words = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
        125 << 25, // s_load_dwordx4 s[8:11], s[4:5], 0
    ];
    words.extend_from_slice(body);
    words.push(S_ENDPGM);
    NativeProgram {
        stage: HwStage::Cs,
        wave64,
        vgprs: 16,
        layout: vec![
            RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            },
            RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 4,
                slot: 1,
            },
        ],
        used: vec![UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1, // 5 user SGPRs: s0..s4
            threads: [threads, 1, 1],
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// `program()` for a host of 32-lane waves, with the branches closing `wide` taken wave-wide.
fn lowered(
    native: &NativeProgram,
    p: &ir::Program,
    wide: &HashSet<usize>,
) -> Result<HostShader, ShaderError> {
    lowered_on(native, p, wide, 32)
}

/// [`lowered`] for a host whose waves have at most `host_wave` lanes.
fn lowered_on(
    native: &NativeProgram,
    p: &ir::Program,
    wide: &HashSet<usize>,
    host_wave: u32,
) -> Result<HostShader, ShaderError> {
    let (lowered, root_indexed_views) = lowered_result_on(native, p, wide, host_wave)?;
    Ok(HostShader {
        stage: HwStage::Cs,
        dxil: lowered.dxil,
        user_data: lowered.user_data,
        samplers: lowered.samplers,
        static_samplers: Vec::new(),
        root_cbvs: lowered.root_cbvs,
        root_srvs: lowered.root_srvs,
        root_uavs: lowered.root_uavs,
        root_indexed_views,
    })
}

/// [`lowered_on`] before the host binding is packed, for allocation assertions.
fn lowered_result_on(
    native: &NativeProgram,
    p: &ir::Program,
    wide: &HashSet<usize>,
    host_wave: u32,
) -> Result<(lower::Lowered, Vec<crate::resource::RootIndexedView>), ShaderError> {
    let st = structure::structure_wide(p, wide).expect("structure");
    let res = resource::track(p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let io = io::raise(p, native).expect("io::raise");
    let was = lower::TEST_HOST_WAVE.replace(Some(host_wave));
    let lowered = lower::lower(&lower::Parts {
        native,
        p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
        group_x_scale: 1,
    });
    lower::TEST_HOST_WAVE.set(was);
    lowered.map(|l| (l, res.root_indexed_views))
}

#[test]
fn local_waves_select_32_when_lds_exchanges_cannot_be_made_safe() {
    // One console wave of 64 threads. The lanes below s0 write and read one LDS dword inside
    // their per-lane branch. Two host waves cannot order that read and write with barriers, so
    // the exact split keeps WaveSize(64); the local fallback must nevertheless select 32 and
    // leave the LDS accesses without inserted exchange barriers.
    let mut words = vec![
        0x7E0A_0285, // v_mov_b32 v5, 0
        0x7E0C_0200, // v_mov_b32 v6, s0
        0x7DA8_0000, // v_cmpx_gt_u32 exec, s0, v0
        0,           // s_cbranch_execz past the body (filled in below)
        0xD834_0000,
        0x0000_0605, // ds_write_b32 v5, v6
        0xD8D8_0000,
        0x0000_0005, // ds_read_b32 v0, v5
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ];
    words[3] = 0xBF88_0000 | (words.len() as u32 - 4);
    let mut native = native(&words);
    if let StageIo::Cs(cs) = &mut native.io {
        cs.rsrc2 |= 1 << 15; // 512 bytes of LDS
    }
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let translate = |local| {
        let st = structure::structure(&p).expect("structure");
        let res =
            resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let parts = lower::Parts {
            native: &native,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
            group_x_scale: 1,
        };
        let was = lower::TEST_HOST_WAVE.replace(Some(32));
        let lowered = if local {
            lower::with_local_waves(|| lower::lower(&parts))
        } else {
            lower::lower(&parts)
        };
        lower::TEST_HOST_WAVE.set(was);
        lowered.expect("lower")
    };
    assert_eq!(translate(false).wave_size, Some(64));
    let local = translate(true);
    assert_eq!(local.wave_size, Some(32));
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = local.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
}

#[test]
fn full_32_kib_lds_borrows_a_dword_without_losing_thread_identity() {
    // A 1024-thread console wave64 group declares all 32 KiB. The swizzle makes thread ids follow
    // console waves; the last original LDS dword is written and read after the borrowed counter's
    // prologue. Each thread then stores its own id, which also checks relabelling on GPUs whose
    // host waves do not hold consecutive flattened thread ids.
    let words = [
        0x7E0C_0200, // v_mov_b32 v6, s0
        0x7E08_0201, // v_mov_b32 v4, s1 (32764: the last LDS dword)
        0x340A_0082, // v_lshlrev_b32 v5, 2, v0 (output byte offset)
        0xD8D4_001F,
        0x0700_0006, // ds_swizzle_b32 v7, v6, 0x1f
        0xD834_0000,
        0x0000_0704, // ds_write_b32 v4, v7
        0xBF8A_0000, // s_barrier
        0xD8D8_0000,
        0x0700_0004, // ds_read_b32 v7, v4
        0xE070_1000,
        0x8002_0005, // buffer_store_dword v0, v5, s[8:11], 0 offen
    ];
    let mut native = native_of(&words, true, 1024);
    if let StageIo::Cs(cs) = &mut native.io {
        cs.rsrc2 |= 64 << 15; // 64 * 512 bytes = 32 KiB
    }
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    if std::env::var_os("GTA6_EMIT_DUMP").is_some() {
        eprintln!("{p:#?}");
    }
    let (translated, root_indexed_views) =
        lowered_result_on(&native, &p, &HashSet::new(), 32).expect("lower");
    assert_eq!(translated.wave_size, Some(32));
    assert_eq!(
        translated.lds_dwords, 8192,
        "the wave counter must fit in the original LDS"
    );
    if let Ok(out) = std::env::var("GTA6_EMIT_DUMP") {
        std::fs::write(format!("{out}/full-32-kib-lds.cs.dxil"), &translated.dxil).unwrap();
    }
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        v.validate(&mut translated.dxil.clone())
            .expect("DXIL validation failed");
    }
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil: translated.dxil,
        user_data: translated.user_data,
        samplers: translated.samplers,
        static_samplers: Vec::new(),
        root_cbvs: translated.root_cbvs,
        root_srvs: translated.root_srvs,
        root_uavs: translated.root_uavs,
        root_indexed_views,
    };
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return;
    };
    let (root, pso) = host
        .compute_pipeline(&shader)
        .expect("the full-LDS pipeline must be accepted");
    let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
    for u in &shader.user_data {
        if let (RootType::Constants, 0, d @ 0..=1) = (u.root, u.slot, u.dword) {
            ud[u.index as usize] = [0x1357, 32764][d as usize];
        }
    }
    let out = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![(0, Root::Constants(ud))],
                views: &[View::RawUav(1024)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .expect("dispatch failed");
    assert_eq!(out[0], (0..1024).collect::<Vec<_>>());
}

#[test]
fn a_sum_of_halves_over_the_wave_is_the_consoles_tree_bit_for_bit() {
    // thread t holds the 16-bit float with bits 0x3C00 + 37 t (1.0 and up, with odd
    // mantissas, so that additions round); all of them store the wave's sum
    let mut words = vec![
        0x340C_0085, // v_lshlrev_b32 v6, 5, v0
        0x340E_0082, // v_lshlrev_b32 v7, 2, v0
        0x4A0E_0F06, // v_add_nc_u32 v7, v6, v7
        0x4A0E_0F00, // v_add_nc_u32 v7, v0, v7
        0x4A0E_0EFF,
        0x0000_3C00, // v_add_nc_u32 v7, 0x3c00, v7
    ];
    // (the wave OR's words with v_add_f16 for v_or_b32: opcode 50 for 28)
    words.extend(super::wave::WAVE_OR_V7_TO_S7.iter().map(|&w| {
        if w >> 25 == 28 {
            w & 0x01FF_FFFF | 50 << 25
        } else {
            w
        }
    }));
    words.extend_from_slice(&[
        0x7E00_0207, // v_mov_b32 v0, s7
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ]);
    let native = native(&words);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    assert_eq!(
        p.blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| i.name() == "v_add_f16")
            .count(),
        6
    );
    let shader = lowered(&native, &p, &HashSet::new()).expect("lower");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    // the console's sum: lanes 2k and 2k+1, then pairs, ... each addition rounded to 16 bits
    // (to nearest, ties to even); values here are normal numbers
    let wide =
        |h: u16| f32::from_bits((u32::from(h >> 10) + 112) << 23 | u32::from(h & 0x3FF) << 13);
    let narrow = |f: f32| {
        let b = f.to_bits();
        let h = ((b >> 23) - 112) << 10 | (b >> 13 & 0x3FF);
        let rest = b & 0x1FFF;
        (h + u32::from(rest > 0x1000 || rest == 0x1000 && h & 1 == 1)) as u16
    };
    let add = |a: u16, b: u16| narrow(wide(a) + wide(b));
    let terms: Vec<u16> = (0..64u16).map(|t| 0x3C00 + 37 * t).collect();
    let mut tree = terms.clone();
    while tree.len() > 1 {
        tree = tree.chunks(2).map(|c| add(c[0], c[1])).collect();
    }
    let in_a_row = terms.iter().copied().reduce(add).unwrap();
    assert_ne!(
        tree[0], in_a_row,
        "these terms tell the tree from another order"
    );
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return;
    };
    let (root, pso) = match host.compute_pipeline(&shader) {
        Ok(x) => x,
        Err(e) => {
            eprintln!(
                "the hardware device does not take this program (waves of 32?): {e}; not run"
            );
            return;
        }
    };
    let ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
    let out = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![(0, Root::Constants(ud))],
                views: &[View::RawUav(1)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .unwrap_or_else(|e| panic!("dispatch failed: {e}"));
    // (the high half is lane 0's term's: zero)
    assert_eq!(
        out[0][0],
        u32::from(tree[0]),
        "tree {:#x}, in a row {in_a_row:#x}",
        tree[0]
    );
    eprintln!(
        "ran on the hardware device: the sum {:#x} of the console's tree",
        tree[0]
    );
}

/// The console's 16-bit wave sum where the lanes at or past s0 have left the program (a
/// thread past the end of the data): on the console they add +0, and after each step of the
/// tree they hold their run's partial sum all the same. On a host of 64-lane waves (AMD) the
/// lanes that are here read each partner run's sum from a lane of it that is here.
#[test]
fn a_sum_of_halves_where_lanes_have_left_is_the_consoles_tree_bit_for_bit() {
    let mut words = vec![
        0x7DA8_0000, // v_cmpx_gt_u32 exec, s0, v0: the lanes below s0 stay
        0,           // s_cbranch_execz to the end (filled in below)
        0x340C_0085, // v_lshlrev_b32 v6, 5, v0
        0x340E_0082, // v_lshlrev_b32 v7, 2, v0
        0x4A0E_0F06, // v_add_nc_u32 v7, v6, v7
        0x4A0E_0F00, // v_add_nc_u32 v7, v0, v7
        0x4A0E_0EFF,
        0x0000_3C00, // v_add_nc_u32 v7, 0x3c00, v7
    ];
    words.extend(super::wave::WAVE_OR_V7_TO_S7.iter().map(|&w| {
        if w >> 25 == 28 {
            w & 0x01FF_FFFF | 50 << 25
        } else {
            w
        }
    }));
    words.extend_from_slice(&[
        0x7E00_0207, // v_mov_b32 v0, s7
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ]);
    // past every word after it, to the program's end
    words[1] = 0xBF88_0000 | (words.len() as u32 - 2);
    let native = native(&words);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let shader = lowered_on(&native, &p, &HashSet::new(), 64).expect("lower");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    let wide = |h: u16| {
        if h == 0 {
            0.0
        } else {
            f32::from_bits((u32::from(h >> 10) + 112) << 23 | u32::from(h & 0x3FF) << 13)
        }
    };
    let narrow = |f: f32| {
        if f == 0.0 {
            return 0;
        }
        let b = f.to_bits();
        let h = ((b >> 23) - 112) << 10 | (b >> 13 & 0x3FF);
        let rest = b & 0x1FFF;
        (h + u32::from(rest > 0x1000 || rest == 0x1000 && h & 1 == 1)) as u16
    };
    let add = |a: u16, b: u16| narrow(wide(a) + wide(b));
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ran = false;
    for stay in [64u32, 63, 40, 33, 32, 17, 5, 1] {
        let terms: Vec<u16> = (0..64u32)
            .map(|t| {
                if t < stay {
                    (0x3C00 + 37 * t) as u16
                } else {
                    0
                }
            })
            .collect();
        let mut tree = terms.clone();
        while tree.len() > 1 {
            tree = tree.chunks(2).map(|c| add(c[0], c[1])).collect();
        }
        let Some(got) = on_the_card(&shader, [stay, 0]) else {
            return;
        };
        ran = true;
        // (the high half is lane 0's term's: zero)
        assert_eq!(
            got,
            u32::from(tree[0]),
            "{stay} lanes stay: got {got:#x}, the console's tree {:#x}",
            tree[0]
        );
    }
    if ran {
        eprintln!("ran on the hardware device: the console's tree with lanes gone, in every case");
    }
}

/// One `v_add_f16` whose exact result lies between two halves: 1 + 3/1024 (0x3C03) plus 2
/// (0x4000) is 3 + 1.5 steps of that range, which the console rounds up to 0x4202. The
/// host's `f32tof16` may give 0x4201 (toward zero); with `GTA6_F16_NEAREST=1` the
/// translation gives the console's whatever the host does.
#[test]
fn a_16_bit_sum_rounds_to_nearest_when_asked_to() {
    let words = [
        0x7E0E_02FF,
        0x0000_3C03, // v_mov_b32 v7, 0x3c03
        0x7E0C_02FF,
        0x0000_4000, // v_mov_b32 v6, 0x4000
        0x6400_0D07, // v_add_f16 v0, v7, v6
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ];
    let native = native(&words);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    assert!(
        p.blocks
            .iter()
            .flat_map(|b| &b.insts)
            .any(|i| i.name() == "v_add_f16")
    );
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for nearest in [false, true] {
        let was = lower::TEST_F16_NEAREST.replace(Some(nearest));
        let shader = lowered(&native, &p, &HashSet::new());
        lower::TEST_F16_NEAREST.set(was);
        let shader = shader.expect("lower");
        if let Ok(mut v) =
            validator::Validator::load(validator::Validator::default_path().as_deref())
        {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        let Ok(host) = Host::new(false) else {
            eprintln!("no SM 6.6 hardware device; not run");
            return;
        };
        let Ok((root, pso)) = host.compute_pipeline(&shader) else {
            eprintln!("the hardware device does not take this program; not run");
            return;
        };
        let ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
        let out = host
            .dispatch(
                &root,
                &pso,
                &Dispatch {
                    roots: vec![(0, Root::Constants(ud))],
                    views: &[View::RawUav(1)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .unwrap_or_else(|e| panic!("dispatch failed: {e}"));
        let got = out[0][0] & 0xFFFF;
        eprintln!("v_add_f16 0x3c03 + 0x4000 on the hardware device, nearest {nearest}: {got:#x}");
        if nearest {
            assert_eq!(got, 0x4202);
        } else {
            assert!(got == 0x4201 || got == 0x4202, "{got:#x}");
        }
    }
}

#[test]
fn a_wave_or_inside_a_lane_branch_needs_the_branch_wave_wide() {
    for (skip, name) in [
        (0xBF88_0000, "s_cbranch_execz"),
        (0xBF84_0000, "s_cbranch_scc0"),
    ] {
        a_wave_or_inside(skip, name);
    }
}

fn a_wave_or_inside(skip: u32, name: &str) {
    let native = program(skip);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let branch = (0..p.blocks.len())
        .find(|&b| p.blocks[b].insts.last().is_some_and(|i| i.name() == name))
        .expect("the branch");
    // per lane, the two host waves cannot meet inside the branch
    lower::take_needs();
    let per_lane = lowered(&native, &p, &HashSet::new());
    assert!(
        matches!(&per_lane, Err(ShaderError::Unsupported { what, .. }) if *what == "a wave reduction where not every lane runs"),
        "{:?}",
        per_lane.err()
    );
    // ... and the lowering names the block, around which that branch is the one to widen
    let needs = lower::take_needs();
    let st = structure::structure(&p).expect("structure");
    assert_eq!(lower::branches_around(&st, &needs), Some(vec![branch]));
    // (taken, past the body, when every lane's bit is clear)
    assert_eq!(st.wave_any[branch], Some(false));
    // wave-wide, every lane runs the reduction (EXEC stays a guard on what it does there)
    let wide = HashSet::from([branch]);
    let st = structure::structure_wide(&p, &wide).expect("structure");
    let inside = match p.blocks[branch].exit {
        ir::Exit::Branch { not_taken, .. } => not_taken,
        _ => unreachable!(),
    };
    assert!(st.guards[inside].iter().any(Option::is_some));
    let shader = lowered(&native, &p, &wide).expect("lower");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    // On a GPU that takes waves of 32 (two host waves for the console's one): the OR is of
    // both halves, whichever half's lanes take the branch.
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return;
    };
    let (root, pso) = match host.compute_pipeline(&shader) {
        Ok(x) => x,
        Err(e) => {
            eprintln!(
                "the hardware device does not take this program (waves of 32?): {e}; not run"
            );
            return;
        }
    };
    // (threads below s0 take the branch; thread t gives bit t >> 1)
    for (below, expected) in [
        (64u32, u32::MAX),
        (40, 0x000F_FFFF),
        (33, 0x0001_FFFF),
        (10, 0x1F),
        (1, 1),
    ] {
        let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
        for u in &shader.user_data {
            if let (RootType::Constants, 0, 0) = (u.root, u.slot, u.dword) {
                ud[u.index as usize] = below;
            }
        }
        let out = host
            .dispatch(
                &root,
                &pso,
                &Dispatch {
                    roots: vec![(0, Root::Constants(ud))],
                    views: &[View::RawUav(1)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .unwrap_or_else(|e| panic!("dispatch failed: {e}"));
        assert_eq!(out[0][0], expected, "{name}: {below} threads in the branch");
    }
    eprintln!("ran on the hardware device ({name}): the OR of both halves in every case");
}

/// Runs `shader` on the hardware device with the root constants `s0`, `s1` and gives dword 0
/// of the UAV; None (and a line) without a device that takes it.
fn on_the_card(shader: &HostShader, constants: [u32; 2]) -> Option<u32> {
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return None;
    };
    let Ok((root, pso)) = host.compute_pipeline(shader) else {
        eprintln!("the hardware device does not take this program; not run");
        return None;
    };
    let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
    for u in &shader.user_data {
        if let (RootType::Constants, 0, d @ 0..=1) = (u.root, u.slot, u.dword) {
            ud[u.index as usize] = constants[d as usize];
        }
    }
    let out = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![(0, Root::Constants(ud))],
                views: &[View::RawUav(1)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .unwrap_or_else(|e| panic!("dispatch failed: {e}"));
    Some(out[0][0])
}

/// A 32-lane console wave. A register holds a lane mask on one path (the lanes below s0)
/// and a number on the other, and is read as a number after the join, as the trace programs
/// keep their lanes' masks and their node numbers on one stack
/// (`deferred_tiled:CS_LaserLightShadowRaytracing`, s46 at 0x104, 0x75c and 0x188). The
/// mask arrives as the ballot of its lanes.
#[test]
fn a_lane_mask_joined_with_a_number_is_read_as_the_number_it_is() {
    let words = [
        0x7D88_0000, // v_cmp_gt_u32 vcc_lo, s0, v0
        0xBE94_036A, // s_mov_b32 s20, vcc_lo
        0xBF06_8001, // s_cmp_eq_u32 s1, 0
        0xBF85_0001, // s_cbranch_scc1 over the next
        0xBE94_0385, // s_mov_b32 s20, 5
        0x7E00_0214, // v_mov_b32 v0, s20
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ];
    let native = native_of(&words, false, 32);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let shader = lowered(&native, &p, &HashSet::new()).expect("lower");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for (below, other, expected) in [
        (32u32, 0u32, u32::MAX),
        (10, 0, 0x3FF),
        (0, 0, 0),
        (10, 1, 5),
    ] {
        let Some(got) = on_the_card(&shader, [below, other]) else {
            return;
        };
        assert_eq!(got, expected, "{below} lanes in the mask, s1 = {other}");
    }
    eprintln!("ran on the hardware device: the mask's bits, or the number");
}

/// A 32-lane console wave. `if (t < s0) { ... SCC = (s1 == 7) }` and a branch on SCC after
/// the join: the skip brings the SCC of `s_and_saveexec` ("some lane is left") along
/// (`rtdirectionalshadows:CS_RTShadowTrace32HQ_TiledFarOnly`, 0x360-0x39c). On the console
/// the skip is taken by the wave, so with some lane inside every lane sees the inner test.
/// A lane that skipped on its own would see "some lane is left" instead: refused per lane,
/// right with the branch taken wave-wide. Lane 31 stores what it saw.
#[test]
fn scc_of_a_mask_operation_joined_with_a_scalar_test_needs_the_skip_wave_wide() {
    let words = [
        0x7D88_0000, // v_cmp_gt_u32 vcc_lo, s0, v0
        0xBE8D_3C6A, // s_and_saveexec_b32 s13, vcc_lo
        0xBF88_0001, // s_cbranch_execz over the next
        0xBF06_8701, // s_cmp_eq_u32 s1, 7
        0xBEFE_030D, // s_mov_b32 exec_lo, s13
        0xBF85_0002, // s_cbranch_scc1 to "seven"
        0x7E0A_0281, // v_mov_b32 v5, 1
        0xBF82_0001, // s_branch over the next
        0x7E0A_0282, // seven: v_mov_b32 v5, 2
        0x7DA4_009F, // v_cmpx_eq_u32 exec_lo, 31, v0
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16 | 5 << 8, // buffer_store_dword v5, off, s[8:11], 0
    ];
    let native = native_of(&words, false, 32);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let branch = (0..p.blocks.len())
        .find(|&b| {
            p.blocks[b]
                .insts
                .last()
                .is_some_and(|i| i.name() == "s_cbranch_execz")
        })
        .expect("the skip");
    lower::take_needs();
    let per_lane = lowered(&native, &p, &HashSet::new());
    assert!(
        matches!(&per_lane, Err(ShaderError::Unsupported { what, .. }) if *what == "a lane mask read as data"),
        "{:?}",
        per_lane.err()
    );
    let st = structure::structure(&p).expect("structure");
    assert_eq!(
        lower::branches_around(&st, &lower::take_needs()),
        Some(vec![branch])
    );
    let shader = lowered(&native, &p, &HashSet::from([branch])).expect("lower");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // (lanes below s0 inside, s1) -> what lane 31 stores: 2 if SCC was set at the branch
    for (below, s1, expected) in [
        (0u32, 7u32, 1u32),
        (10, 7, 2),
        (10, 3, 1),
        (32, 3, 1),
        (32, 7, 2),
    ] {
        let Some(got) = on_the_card(&shader, [below, s1]) else {
            return;
        };
        assert_eq!(got, expected, "{below} lanes inside, s1 = {s1}");
    }
    eprintln!(
        "ran on the hardware device: the inner test's SCC for every lane once some lane is inside"
    );
}

#[test]
fn thread_id_components_share_one_console_thread_identity() {
    // One host wave, so no group counter is needed. Reading both x and y still asks for the same
    // relabelled console thread: its wave base must be computed once in the entry block, not once
    // per component. The counter is test-only and proves the generated value is shared.
    let words = [
        0xD765_0003, // v_mbcnt_lo_u32_b32 v3, exec_lo, 0
        0x0001_007E,
        0x3408_0200 | (0x80 + 3), // v_lshlrev_b32 v4, 8, v1
        0x4A08_0104,              // v_add_nc_u32 v4, v4, v0
        0x3408_0882,              // v_lshlrev_b32 v4, 2, v4
        0x7E0A_0281,              // v_mov_b32 v5, 1
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | 2 << 16 | 5 << 8 | 4, // buffer_store_dword v5, v4, s[8:11], 0
    ];
    let mut native = native_of(&words, false, 32);
    native.io = StageIo::Cs(ComputeIo {
        rsrc2: 5 << 1 | 1 << 11,
        threads: [8, 4, 1],
    });
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let ticket = lower::TEST_THREAD_TICKET.replace(Some(false));
    lower::TEST_CONSOLE_THREAD_BUILDS.set(0);
    let shader = lowered_on(&native, &p, &HashSet::new(), 32);
    let builds = lower::TEST_CONSOLE_THREAD_BUILDS.get();
    lower::TEST_CONSOLE_THREAD_BUILDS.set(0);
    lower::TEST_THREAD_TICKET.set(ticket);
    let shader = shader.expect("lower");
    assert_eq!(builds, 1, "x and y must share one console thread identity");
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        v.validate(&mut shader.dxil.clone())
            .expect("DXIL validation failed");
    }
}

/// A console wave32 program with console lanes (`v_mbcnt`) in a 2-D group: thread (x, y)
/// stores 1 at dword `x * 2^shift + y * x`. Every dword must be written once. NVIDIA fills
/// some 2-D groups from 16 x 2 tiles, so rounding a wave's first flat id down to 32 can give
/// two waves the same console ids; the group counter gives each thread exactly once. The
/// 16 x 3 case also exercises a partial last host wave.
#[test]
fn the_console_threads_of_a_two_dimensional_group_are_each_given_once() {
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return;
    };
    for (x, y, shift) in [(32u32, 2u32, 5u32), (16, 3, 4)] {
        let words = [
            0xD765_0003, // v_mbcnt_lo_u32_b32 v3, exec_lo, 0
            0x0001_007E,
            0x3408_0200 | (0x80 + shift), // v_lshlrev_b32 v4, 2^shift, v1
            0x4A08_0104,                  // v_add_nc_u32 v4, v4, v0
            0x3408_0882,                  // v_lshlrev_b32 v4, 2, v4
            0x7E0A_0281,                  // v_mov_b32 v5, 1
            0x38 << 26 | 0x1C << 18 | 1 << 12,
            0x80 << 24 | 2 << 16 | 5 << 8 | 4, // buffer_store_dword v5, v4, s[8:11], 0 offen
        ];
        let mut native = native_of(&words, false, x * y);
        native.io = StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1 | 1 << 11, // 5 user SGPRs, thread ids x and y in v0, v1
            threads: [x, y, 1],
        });
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let lower_with = |ticket: bool| {
            let was = lower::TEST_THREAD_TICKET.replace(Some(ticket));
            let shader = lowered_on(&native, &p, &HashSet::new(), 32);
            lower::TEST_THREAD_TICKET.set(was);
            shader.expect("lower")
        };
        let shader = lower_with(true);
        let old = lower_with(false);
        assert_ne!(shader.dxil, old.dxil, "the counter is used for {x} x {y}");
        if let Ok(mut v) =
            validator::Validator::load(validator::Validator::default_path().as_deref())
        {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        let run = |shader: &HostShader| -> Vec<u32> {
            let (root, pso) = host
                .compute_pipeline(shader)
                .unwrap_or_else(|e| panic!("pipeline failed for {x} x {y}: {e}"));
            let ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
            let out = host
                .dispatch(
                    &root,
                    &pso,
                    &Dispatch {
                        roots: vec![(0, Root::Constants(ud))],
                        views: &[View::RawUav(x * y)],
                        samplers: &[],
                        groups: [1, 1, 1],
                    },
                )
                .unwrap_or_else(|e| panic!("dispatch failed for {x} x {y}: {e}"));
            out[0][..(x * y) as usize].to_vec()
        };
        let got = run(&shader);
        let missing: Vec<usize> = (0..(x * y) as usize).filter(|&i| got[i] != 1).collect();
        assert!(
            missing.is_empty(),
            "{x} x {y}: dwords not written once: {missing:?}"
        );
        let before = run(&old);
        let written = before.iter().filter(|&&d| d == 1).count();
        eprintln!(
            "the old rounding for {x} x {y}: {written} of {} dwords written",
            x * y
        );
    }
    eprintln!("ran on the hardware device: every 2-D group thread written once");
}

/// A console wave64 program where a uniform branch skips an SCC-setting operation and the SCC is
/// then read as data. The exact local fallback must refuse this wave reduction; `local waves any`
/// may answer it per host wave. Each thread stores the answer, so the second half's independent
/// answer is checked too.
#[test]
fn local_waves_any_reduces_a_skipped_scc_per_host_wave() {
    let words = [
        0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
        0xBF06_8701, // s_cmp_eq_u32 s1, 7
        0xBF84_0001, // s_cbranch_scc0 over the SCC-setting operation
        0x878C_6A6A, // s_and_b64 s[12:13], vcc, vcc
        0x8702_02FD, // s_and_b32 s2, s2, scc: inline SCC is operand 253, not vcc_hi (107)
        0x7E0A_0202, // v_mov_b32 v5, s2
        0x340C_0082, // v_lshlrev_b32 v6, 2, v0
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | 2 << 16 | 5 << 8 | 6, // buffer_store_dword v5, v6, s[8:11], 0 offen
    ];
    let native = native_of(&words, true, 64);
    let mut p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    // An ordinary scalar read of SCC does not make `ir::build` join the values around this
    // uniform skip. Make that data-flow join explicit to exercise `scc_some` in the lowering.
    let join = p
        .blocks
        .iter()
        .position(|b| b.insts.iter().any(|i| i.name() == "s_and_b32"))
        .expect("the SCC read");
    let skipped = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .find(|i| i.name() == "s_cbranch_scc0")
        .and_then(|i| i.read(ir::Reg::Scc))
        .expect("the skipped SCC");
    let incoming = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .find(|i| i.name() == "s_and_b64")
        .and_then(|i| i.writes.iter().find(|(r, _)| *r == ir::Reg::Scc))
        .map(|(_, v)| *v)
        .expect("the taken SCC");
    let next = p
        .blocks
        .iter()
        .flat_map(|b| b.insts.iter().flat_map(|i| i.reads.iter().chain(&i.writes)))
        .map(|(_, v)| v.0)
        .max()
        .unwrap_or(0)
        + 1;
    let joined = ir::Value(next);
    p.blocks[join].phis.push(ir::Phi {
        reg: ir::Reg::Scc,
        value: joined,
        args: vec![skipped, incoming],
    });
    eprintln!(
        "SCC join block {join}, preds {:?}, phi args {:?} (skipped {skipped:?}, incoming {incoming:?})",
        p.blocks[join].preds,
        p.blocks[join]
            .phis
            .last()
            .expect("the SCC phi just added")
            .args,
    );
    for inst in &mut p.blocks[join].insts {
        for (reg, value) in &mut inst.reads {
            if *reg == ir::Reg::Scc {
                *value = joined;
            }
        }
    }
    let st = structure::structure(&p).expect("structure");
    if std::env::var_os("GTA6_EMIT_DUMP").is_some() {
        eprintln!("{p:#?}\n{st:#?}");
    }
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource");
    let io = io::raise(&p, &native).expect("io::raise");
    let parts = lower::Parts {
        native: &native,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
        group_x_scale: 1,
    };
    let lower_local = |any| {
        lower::TEST_SCC_SOME_CALLS.set(0);
        let was = lower::TEST_HOST_WAVE.replace(Some(32));
        let missing = lower::TEST_MISSING_VALUE.replace(Some(incoming));
        let r = if any {
            lower::with_local_waves_any(|| lower::lower(&parts))
        } else {
            lower::with_local_waves(|| lower::lower(&parts))
        };
        eprintln!(
            "local lowering (any={any}) SCC reduction calls: {}",
            lower::TEST_SCC_SOME_CALLS.get()
        );
        lower::TEST_MISSING_VALUE.set(missing);
        lower::TEST_HOST_WAVE.set(was);
        r
    };
    let strict = lower_local(false);
    assert!(
        matches!(&strict, Err(ShaderError::Unsupported { what, .. }) if *what == "a lane mask read as data"),
        "the exact local fallback must refuse this control flow"
    );
    assert!(
        lower::TEST_SCC_SOME_CALLS.get() > 0,
        "the strict fallback test must reach the SCC reduction"
    );
    let translated = lower_local(true).expect("local waves any");
    assert!(
        lower::TEST_SCC_SOME_CALLS.get() > 0,
        "the local-any fallback must reach the SCC reduction"
    );
    assert_eq!(translated.wave_size, Some(32));
    assert_eq!(
        lower::TEST_SCC_SOME_CALLS.get(),
        1,
        "the local-any fallback must reduce the skipped SCC once"
    );
    if let Ok(out) = std::env::var("GTA6_EMIT_DUMP") {
        std::fs::write(format!("{out}/local-any-scc.cs.dxil"), &translated.dxil).unwrap();
    }
    // DXIL stores the numeric opcode, not the textual name `waveAnyTrue`; the dump above can be
    // checked with `dxc -dumpbin`. The counter proves this lowering took the SCC reduction path.
    assert!(
        translated.wave_ops,
        "the local-any lowering must emit wave operations"
    );
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        v.validate(&mut translated.dxil.clone())
            .expect("DXIL validation failed");
    }
    // The hardware oracle below uses the exact two-half exchange. `local waves any` is the
    // approximate fallback: its translation is checked above, not treated as the console's
    // whole-wave answer.
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let missing = lower::TEST_MISSING_VALUE.replace(Some(incoming));
    lower::TEST_SCC_SOME_CALLS.set(0);
    let exact = lower::lower(&parts).expect("exact split-wave lowering");
    let exact_calls = lower::TEST_SCC_SOME_CALLS.get();
    eprintln!("exact lowering SCC reduction calls: {exact_calls}");
    assert!(exact_calls > 0, "the exact lowering must reduce SCC too");
    lower::TEST_MISSING_VALUE.set(missing);
    lower::TEST_HOST_WAVE.set(was);
    if let Ok(out) = std::env::var("GTA6_EMIT_DUMP") {
        std::fs::write(format!("{out}/exact-scc.cs.dxil"), &exact.dxil).unwrap();
    }
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil: exact.dxil,
        user_data: exact.user_data,
        samplers: exact.samplers,
        static_samplers: Vec::new(),
        root_cbvs: exact.root_cbvs,
        root_srvs: exact.root_srvs,
        root_uavs: exact.root_uavs,
        root_indexed_views: res.root_indexed_views.clone(),
    };
    let _one = super::valu_tests::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return;
    };
    let (root, pso) = host.compute_pipeline(&shader).expect("pipeline");
    let mut failures = Vec::new();
    for (below, other, expected) in [
        (64, 7, vec![1; 64]),
        (32, 7, vec![1; 64]),
        (10, 7, vec![1; 64]),
        (0u32, 7u32, vec![0; 64]),
        (10, 3, vec![0; 64]),
    ] {
        let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
        for u in &shader.user_data {
            if let (RootType::Constants, 0, d @ 0..=2) = (u.root, u.slot, u.dword) {
                ud[u.index as usize] = [below, other, 1][d as usize];
            }
        }
        let out = host
            .dispatch(
                &root,
                &pso,
                &Dispatch {
                    roots: vec![(0, Root::Constants(ud))],
                    views: &[View::RawUav(64)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .expect("dispatch failed");
        if out[0] != expected {
            failures.push((below, other, out[0].clone()));
        }
    }
    assert!(failures.is_empty(), "SCC cases: {failures:#?}");
    eprintln!("ran on the hardware device: the exact whole-wave SCC answer");
}
