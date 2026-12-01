//! `GTA6_POOL_NO_ASSERT=1`: the title's fixed-size pool allocators stop the
//! game with an `int3` when a pool has no free slot. In the opening cinematic
//! the `INSTANCE_LIST` pool fills (45000/45000) at a fixed point about 6-8
//! minutes in, and every worker thread stops at once (VIctory issue #698).
//! The code right after each of those `int3`s is `xor reg, reg` on the way to
//! the allocator's own null return, so writing a NOP over the `int3` makes the
//! allocation fail with null instead.
//!
//! Approach by WalliceCariasPerussio (VIctory #698, gist 3f344d52): 17+
//! minutes in the world on an RTX 5060 with every such site disarmed. This
//! version finds the sites itself in the mapped image (no list derived from
//! the title is shipped): every allocator copy pops its free list with a
//! 17-bit index (`and r32, 0x1ffff`) next to a `lock cmpxchg`; every jump
//! near it that lands on `int3` + `xor r, r` (same register) is a site.
//!
//! A diagnostic workaround, off by default: a caller that does not expect
//! null may fault later.

use gta6_pe::ImageInfo;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub(crate) const ENV: &str = "GTA6_POOL_NO_ASSERT";

/// The build the scan was checked on (1.0.2.1; BLAKE3 prefix).
const BUILD: &str = "b99f876b74d4a77f";

/// `int3` followed by `xor r32, r32` / `xor r64, r64` of one register.
fn null_return_int3(code: &[u8], at: usize) -> bool {
    let Some(&[cc, mut op, mut modrm, next]) = code.get(at..at + 4) else {
        return false;
    };
    if cc != 0xCC {
        return false;
    }
    if (0x40..=0x4F).contains(&op) {
        op = modrm;
        modrm = next;
    }
    (op == 0x31 || op == 0x33) && modrm >> 6 == 3 && (modrm >> 3) & 7 == modrm & 7
}

/// Offsets (in `code`) of the pool-empty `int3`s.
pub(crate) fn sites(code: &[u8]) -> Vec<usize> {
    const IMM: [u8; 4] = [0xFF, 0xFF, 0x01, 0x00];
    let mut out = std::collections::BTreeSet::new();
    for i in 2..code.len().saturating_sub(24) {
        if code[i..i + 4] != IMM
            || code[i - 2] != 0x81
            || (code[i - 1] >> 3) & 7 != 4
            || code[i - 1] >> 6 != 3
        {
            continue;
        }
        let w = &code[i..i + 24];
        if !w.contains(&0xF0) || !w.windows(2).any(|p| p == [0x0F, 0xB1]) {
            continue;
        }
        let (lo, hi) = (
            i.saturating_sub(0xA0),
            (i + 0x1C0).min(code.len().saturating_sub(8)),
        );
        for p in lo..hi {
            let b = code[p];
            let target = match b {
                0x70..=0x7F | 0xEB => (p + 2).checked_add_signed(code[p + 1] as i8 as isize),
                0x0F if (0x80..=0x8F).contains(&code[p + 1]) => (p + 6).checked_add_signed(
                    i32::from_le_bytes(code[p + 2..p + 6].try_into().unwrap()) as isize,
                ),
                0xE9 => (p + 5).checked_add_signed(i32::from_le_bytes(
                    code[p + 1..p + 5].try_into().unwrap(),
                ) as isize),
                _ => None,
            };
            if let Some(t) = target
                && null_return_int3(code, t)
            {
                out.insert(t);
            }
        }
    }
    out.into_iter().collect()
}

/// Writes a NOP over each pool-empty `int3` of the mapped image's `.text`.
/// Returns how many were disarmed (0 for another build).
///
/// # Safety
/// `base` is the just-mapped image described by `info`, and no title code
/// has run yet.
pub(crate) unsafe fn disarm(base: usize, info: &ImageInfo, hash: &blake3::Hash) -> usize {
    if !hash.to_hex().starts_with(BUILD) {
        tracing::warn!("{ENV}: not the build this was checked on; nothing changed");
        return 0;
    }
    let Some(text) = info.sections.iter().find(|s| s.name == ".text") else {
        return 0;
    };
    let start = base + text.rva as usize;
    // SAFETY: the section is mapped and readable for its virtual size.
    let code =
        unsafe { std::slice::from_raw_parts(start as *const u8, text.virtual_size as usize) };
    let found = sites(code);
    let done = unsafe { nop_pads(start, &found) };
    tracing::info!(
        found = found.len(),
        disarmed = done,
        "{ENV}: pool-empty int3s now return null"
    );
    done
}

/// Writes a NOP over each `int3` of `found`, one byte at a time, and returns
/// how many took the write.
///
/// # Safety
/// `start` is the mapped start of `.text`, and every offset in `found` was
/// read out of that same mapped section.
unsafe fn nop_pads(start: usize, found: &[usize]) -> usize {
    let mut done = 0;
    for off in found.iter().copied() {
        let at = (start + off) as *mut u8;
        let mut old = 0;
        // SAFETY: one byte inside the mapped `.text`; protection restored below.
        if unsafe { VirtualProtect(at.cast(), 1, PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            continue;
        }
        // SAFETY: writable now, and the byte is an int3 checked by the caller's scan.
        unsafe {
            *at = 0x90;
            VirtualProtect(at.cast(), 1, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), at.cast(), 1);
        }
        done += 1;
    }
    done
}

/// `GTA6_NOTFOUND_NOP=1`: the title also stops on a second kind of `int3`,
/// one no pool allocator owns. A search loop walks a table and, when it
/// walks off the end, *falls through* into `int3`. The pad behind the trap
/// is `xor eax, eax` / `ret`, so with the trap a NOP the lookup returns null
/// instead of stopping a thread. The caller measured at 0x5034c15 shows what
/// it does with that null: `add rdi, rax` then `mov [rsi], rdi` — a zero
/// offset, not a dereference.
///
/// Keyed on shape, not on a list of title addresses: the four bytes must be
/// `cc 31 c0 c3`, and the instruction before them must be a short `jcc` whose
/// displacement points backwards, which is the loop's own end test. That is
/// two sites in 1.0.2.1 (RVA 0x4da6315 and 0x19f79c8) out of 17 pads of the
/// shape — and neither is a site of `sites`, which follows jumps that *land*
/// on a pad and so cannot see one reached by falling out of a loop.
///
/// A diagnostic workaround, off by default: a caller that does not expect
/// null may fault later.
pub(crate) const NOTFOUND_ENV: &str = "GTA6_NOTFOUND_NOP";

/// Offsets (in `code`) of the search-failure `int3`s a loop falls into.
pub(crate) fn notfound_sites(code: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut p = 2;
    while let Some(hit) = code[p..].iter().position(|&b| b == 0xCC) {
        let i = p + hit;
        if i + 4 > code.len() {
            break;
        }
        if code[i + 1] == 0x31
            && code[i + 2] == 0xC0
            && code[i + 3] == 0xC3
            && (0x70..=0x7F).contains(&code[i - 2])
            && (code[i - 1] as i8).is_negative()
        {
            out.push(i);
        }
        p = i + 1;
    }
    out
}

/// Writes a NOP over each search-failure `int3` of the mapped image's
/// `.text`. Returns how many were disarmed (0 for another build).
///
/// # Safety
/// `base` is the just-mapped image described by `info`, and no title code
/// has run yet.
pub(crate) unsafe fn disarm_notfound(base: usize, info: &ImageInfo, hash: &blake3::Hash) -> usize {
    if !hash.to_hex().starts_with(BUILD) {
        tracing::warn!("{NOTFOUND_ENV}: not the build this was checked on; nothing changed");
        return 0;
    }
    let Some(text) = info.sections.iter().find(|s| s.name == ".text") else {
        return 0;
    };
    let start = base + text.rva as usize;
    // SAFETY: the section is mapped and readable for its virtual size.
    let code =
        unsafe { std::slice::from_raw_parts(start as *const u8, text.virtual_size as usize) };
    let found = notfound_sites(code);
    let names: Vec<String> = found
        .iter()
        .map(|o| format!("{:#x}", text.rva as usize + o))
        .collect();
    let done = unsafe { nop_pads(start, &found) };
    tracing::info!(
        found = found.len(),
        disarmed = done,
        sites = %names.join(" "),
        "{NOTFOUND_ENV}: search-failure int3s now return null"
    );
    done
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_jump_target_after_a_17_bit_pop() {
        // and eax, 0x1ffff; lock cmpxchg [rcx], edx; jz +2; ret; ret; int3; xor edi, edi
        let mut code = vec![0x90; 0xC0];
        code.extend([
            0x81, 0xE0, 0xFF, 0xFF, 0x01, 0x00, 0xF0, 0x0F, 0xB1, 0x11, 0x74, 0x02, 0xC3, 0xC3,
            0xCC, 0x31, 0xFF, 0xC3,
        ]);
        code.extend(vec![0x90; 0x40]);
        assert_eq!(super::sites(&code), vec![0xC0 + 14]);
    }

    #[test]
    fn ignores_int3_without_a_null_return() {
        let mut code = vec![0x90; 0xC0];
        code.extend([
            0x81, 0xE0, 0xFF, 0xFF, 0x01, 0x00, 0xF0, 0x0F, 0xB1, 0x11, 0x74, 0x02, 0xC3, 0xC3,
            0xCC, 0x31, 0xC7, 0xC3,
        ]);
        code.extend(vec![0x90; 0x40]);
        assert!(super::sites(&code).is_empty());
    }

    #[test]
    fn finds_a_search_pad_a_loop_falls_into() {
        // cmp rax, r9 ; jne -39 (the loop test) ; int3 ; xor eax, eax ; ret
        let mut code = vec![0x90; 0x80];
        code.extend([0x4C, 0x39, 0xC8, 0x75, 0xD9, 0xCC, 0x31, 0xC0, 0xC3]);
        assert_eq!(super::notfound_sites(&code), vec![0x80 + 5]);
    }

    #[test]
    fn ignores_a_pad_that_a_forward_jump_targets() {
        // test cl,cl ; je +4 ; int3 — the pad is jumped to, not fallen into.
        let mut code = vec![0x90; 0x80];
        code.extend([0x84, 0xC9, 0x74, 0x04, 0xCC, 0x31, 0xC0, 0xC3]);
        assert!(super::notfound_sites(&code).is_empty());
    }

    #[test]
    fn ignores_a_loop_pad_without_the_null_return() {
        let mut code = vec![0x90; 0x80];
        code.extend([0x4C, 0x39, 0xC8, 0x75, 0xD9, 0xCC, 0x31, 0xC7, 0xC3]);
        assert!(super::notfound_sites(&code).is_empty());
    }

    #[test]
    fn the_pool_scan_cannot_see_a_loop_pad() {
        // A 17-bit pop next to the same fall-through pad: `sites` follows
        // jumps that land on a pad, so it reports nothing and only the
        // loop-exit scan sees this one. The two sets are disjoint by shape.
        let mut code = vec![0x90; 0xC0];
        code.extend([
            0x81, 0xE0, 0xFF, 0xFF, 0x01, 0x00, 0xF0, 0x0F, 0xB1, 0x11, 0x4C, 0x39, 0xC8, 0x75,
            0xD9, 0xCC, 0x31, 0xC0, 0xC3,
        ]);
        code.extend(vec![0x90; 0x40]);
        assert!(super::sites(&code).is_empty());
        assert_eq!(super::notfound_sites(&code), vec![0xC0 + 15]);
    }
}
