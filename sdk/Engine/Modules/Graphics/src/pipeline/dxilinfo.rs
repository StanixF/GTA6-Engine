//! What a DXIL container handed to the driver actually holds.
//!
//! A refused pipeline is a property of the bytes, not of a race: the same
//! container is refused the same way in every run (measured on the seven
//! compute shaders of the 26/11/2026 control, refused identically in three
//! runs). So the refusal is described once, from the container itself, and
//! remembered (see `crate::pipeline::host`).
//!
//! This file only reads bytes: it never calls the driver, and what it reads is
//! the blob passed as `pShaderBytecode`. The layout is the DirectX container
//! format: a 32-byte header (fourcc `DXBC`, a 16-byte digest, a version pair,
//! the whole size, the part count), an offset table of one `u32` per part,
//! then the parts, each opening with a fourcc and a `u32` data length. The
//! emitted containers put parts on 4-byte boundaries. Nothing inside a part is
//! interpreted beyond the first two words of the `DXIL` part: the point is to
//! say whether the container the driver refused is well-formed, how big it is
//! and what it carries.

/// The header's size, and where the offset table starts.
pub(crate) const HEADER: usize = 32;
/// A part's fourcc and data length.
const PART_HEADER: usize = 8;

/// The container's own words, ready to log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Container {
    fourcc: String,
    digest: String,
    version: [u32; 2],
    declared: u32,
    parts: u32,
    offsets: Vec<u32>,
    names: Vec<(String, u32, bool)>,
    program: Option<[u32; 2]>,
    trouble: Option<String>,
}

impl Container {
    /// An empty container: what reading nothing at all answers.
    pub(crate) const fn empty() -> Container {
        Container {
            fourcc: String::new(),
            digest: String::new(),
            version: [0, 0],
            declared: 0,
            parts: 0,
            offsets: Vec::new(),
            names: Vec::new(),
            program: None,
            trouble: None,
        }
    }
}

/// The four tag bytes of a part or a header: NUL ends the tag (a container
/// writes `SFI` then a zero), and anything unprintable shows as a dot, so an
/// empty or broken slot is still visible in the log.
fn fourcc(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes.iter().take(4) {
        if b == 0 {
            break;
        }
        out.push(if b.is_ascii_graphic() || b == b' ' {
            b as char
        } else {
            '.'
        });
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
}

/// Reads a container without trusting it: every length is checked before it is
/// used, and a container that does not hold together is described by what
/// broke instead of panicking.
pub(crate) fn read(bytes: &[u8]) -> Container {
    let mut out = Container::empty();
    let mut trouble: Option<String> = None;
    let mut note = |why: String| {
        trouble = Some(match trouble.take() {
            Some(before) => format!("{before}; {why}"),
            None => why,
        });
    };
    if bytes.len() < HEADER {
        note(format!(
            "{} bytes, shorter than the {HEADER}-byte header",
            bytes.len()
        ));
        out.trouble = trouble;
        return out;
    }
    out.fourcc = fourcc(&bytes[..4]);
    if out.fourcc != "DXBC" {
        note(format!("fourcc {:?}", out.fourcc));
    }
    out.digest = bytes[4..20].iter().map(|b| format!("{b:02x}")).collect();
    // Read off a real refused blob (26/11/2026, saved by GTA6_SHADER_SAVE):
    // 0x14 the version (1), 0x18 the whole size, 0x1c the part count, and the
    // offset table at 0x20 — which lands the first part's fourcc exactly on
    // the first entry. The 44 bytes this file first assumed were 12 too many.
    out.version = [word(bytes, 20).unwrap_or(0), 0];
    out.declared = word(bytes, 24).unwrap_or(0);
    out.parts = word(bytes, 28).unwrap_or(0);
    if out.declared as usize != bytes.len() {
        note(format!(
            "declared {:#x} of {:#x} bytes",
            out.declared,
            bytes.len()
        ));
    }
    let count = out.parts as usize;
    if HEADER + count * 4 > bytes.len() {
        note(format!(
            "{} parts declared, no room for their table",
            out.parts
        ));
        out.trouble = trouble;
        return out;
    }
    out.offsets = (0..count)
        .map(|i| word(bytes, HEADER + i * 4).unwrap_or(0))
        .collect();
    for (i, &off) in out.offsets.iter().enumerate() {
        let at = off as usize;
        if at + PART_HEADER > bytes.len() {
            out.names.push((format!("#{i}?"), 0, false));
            note(format!("part {i} at {off:#x} runs past the end"));
            continue;
        }
        let name = fourcc(&bytes[at..at + 4]);
        let size = word(bytes, at + 4).unwrap_or(0);
        let aligned = at.is_multiple_of(4);
        out.names.push((name.clone(), size, aligned));
        if !aligned {
            note(format!("part {name} at {off:#x} is not 4-byte aligned"));
        }
        if (size as usize) < PART_HEADER || at + size as usize > bytes.len() {
            note(format!("part {name} of size {size:#x} does not fit"));
        }
        if name == "DXIL" {
            let p = at + PART_HEADER;
            if let (Some(a), Some(b)) = (word(bytes, p), word(bytes, p + 4)) {
                out.program = Some([a, b]);
            }
        }
    }
    out.trouble = trouble;
    out
}

impl Container {
    /// The one line that says what the driver was given.
    pub(crate) fn describe(&self, given: usize) -> String {
        let parts: Vec<String> = self
            .names
            .iter()
            .map(|(n, s, a)| format!("{n}/{s:#x}{}", if *a { "" } else { "!" }))
            .collect();
        format!(
            "given {given:#x} bytes, fourcc {}, digest {}, version {}.{}, declared {:#x}, {} part(s) [{}], dxil words {}, {}",
            self.fourcc,
            self.digest,
            self.version[0],
            self.version[1],
            self.declared,
            self.parts,
            parts.join(" "),
            self.program
                .map(|w| format!("{:#x}/{:#x}", w[0], w[1]))
                .unwrap_or_else(|| "-".to_string()),
            match &self.trouble {
                Some(t) => format!("trouble: {t}"),
                None => "holds together".to_string(),
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{HEADER, read};

    fn u32s(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }

    /// A container of two parts, `SFI` then `DXIL`, with the data lengths a
    /// well-formed file carries. `aligned=false` moves only the first part off
    /// a 4-byte boundary; the reader must name that, not demand 16 bytes.
    fn container(declared: u32, aligned: bool) -> Vec<u8> {
        let first = if aligned { 64 } else { 63 };
        let second = 84;
        let mut b: Vec<u8> = Vec::new();
        b.extend_from_slice(b"DXBC");
        b.extend_from_slice(&[0xab; 16]);
        u32s(&mut b, 1); // version, at 0x14
        u32s(&mut b, declared); // the whole size, at 0x18
        u32s(&mut b, 2); // part count, at 0x1c
        u32s(&mut b, first as u32); // the table starts at 0x20
        u32s(&mut b, second as u32);
        while b.len() < first {
            b.push(0);
        }
        b.extend_from_slice(b"SFI\0");
        u32s(&mut b, 12);
        b.resize(b.len() + 12, 0);
        while b.len() < second {
            b.push(0);
        }
        b.extend_from_slice(b"DXIL");
        u32s(&mut b, 20);
        u32s(&mut b, 0x0001_0006);
        u32s(&mut b, 4);
        b.resize(128, 0);
        b
    }

    fn whole() -> Vec<u8> {
        container(128, true)
    }

    /// The first 64 bytes of a container the driver actually refused, saved by
    /// `GTA6_SHADER_SAVE` on the 26/11/2026 diagnostic pass
    /// (`cache\diag\shaders67d58cc5a78d7.compute.dxil`). The header is
    /// read from reality here, not from this file's own assumptions: the whole
    /// size is 0xd144 and six parts are declared.
    #[test]
    fn the_header_of_a_refused_container_reads_as_it_was_measured() {
        let head: [u8; 64] = [
            0x44, 0x58, 0x42, 0x43, 0xea, 0xac, 0x19, 0xf2, 0xb0, 0x3c, 0xe2, 0xb8, 0x4c, 0x9d,
            0xf2, 0x38, 0x28, 0x58, 0x7c, 0x64, 0x01, 0x00, 0x00, 0x00, 0x44, 0xd1, 0x00, 0x00,
            0x06, 0x00, 0x00, 0x00, 0x38, 0x00, 0x00, 0x00, 0x48, 0x00, 0x00, 0x00, 0x58, 0x00,
            0x00, 0x00, 0x68, 0x00, 0x00, 0x00, 0x18, 0x01, 0x00, 0x00, 0x34, 0x01, 0x00, 0x00,
            0x53, 0x46, 0x49, 0x30, 0x08, 0x00, 0x00, 0x00,
        ];
        let c = read(&head);
        assert_eq!(c.fourcc, "DXBC");
        assert_eq!(c.version, [1, 0]);
        assert_eq!(c.declared, 0xd144, "the size the header carries");
        assert_eq!(c.parts, 6, "six parts declared");
        assert_eq!(c.offsets, vec![0x38, 0x48, 0x58, 0x68, 0x118, 0x134]);
        assert_eq!(c.names[0].0, "SFI0");
        assert_eq!(
            c.names[0].1, 8,
            "the word after the fourcc is the data length"
        );
        assert!(
            !c.trouble.as_deref().unwrap_or_default().contains("aligned"),
            "the measured parts are 4-byte aligned; 16-byte alignment is not required"
        );
        assert!(
            c.trouble.is_some(),
            "only 64 of 0xd144 bytes were given, and the reader says so"
        );
    }

    #[test]
    fn a_well_formed_container_is_read_through() {
        let bytes = whole();
        let c = read(&bytes);
        assert_eq!(c.fourcc, "DXBC");
        assert_eq!(c.declared, 128);
        assert_eq!(c.parts, 2);
        assert_eq!(c.offsets, vec![64, 84]);
        assert_eq!(c.names[0].0, "SFI");
        assert_eq!(c.names[0].1, 12);
        assert_eq!(c.names[1].0, "DXIL");
        assert_eq!(c.program, Some([0x0001_0006, 4]));
        assert_eq!(c.trouble, None, "{:?}", c.trouble);
    }

    #[test]
    fn a_short_buffer_is_reported_and_not_panicked() {
        assert!(read(b"DXBC").trouble.is_some());
        let mut bytes = whole();
        // Cut inside the DXIL part: its header is there, its bytes are not.
        bytes.truncate(96);
        let c = read(&bytes);
        assert!(
            c.trouble
                .as_deref()
                .unwrap_or_default()
                .contains("does not fit"),
            "{:?}",
            c.trouble
        );
    }

    #[test]
    fn a_lying_header_size_is_named() {
        let c = read(&container(4096, true));
        assert!(
            c.trouble
                .as_deref()
                .unwrap_or_default()
                .contains("declared"),
            "{:?}",
            c.trouble
        );
    }

    #[test]
    fn an_unaligned_part_is_flagged() {
        let c = read(&container(128, false));
        assert!(
            c.trouble.as_deref().unwrap_or_default().contains("aligned"),
            "{:?}",
            c.trouble
        );
    }

    #[test]
    fn the_description_names_what_the_driver_was_given() {
        let bytes = whole();
        let text = read(&bytes).describe(bytes.len());
        assert!(text.contains("DXBC"), "{text}");
        assert!(text.contains("2 part(s)"), "{text}");
        assert!(text.contains("SFI/0xc"), "{text}");
        assert!(text.contains("DXIL/0x14"), "{text}");
        assert!(text.contains("dxil words 0x10006/0x4"), "{text}");
        assert!(text.contains("holds together"), "{text}");
        assert_eq!(HEADER, 32);
    }
}
