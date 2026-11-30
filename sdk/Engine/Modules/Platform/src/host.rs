//! Pass-through to the host's own implementation of shared APIs.

use gta6_pe::ImportSymbol;

/// Which DLLs may be satisfied by the host's own implementation.
///
/// Console titles link mostly against Windows API sets that behave the same
/// on PC. Passing those through lets bring-up focus on what really differs.
/// Anything whose semantics differ on console (memory, files, threads) is
/// overridden in `modules`, which always wins over the host.
#[derive(Debug, Clone)]
pub struct HostPolicy {
    /// Lower-case patterns; a trailing `*` matches a prefix.
    pub allow: Vec<String>,
}

/// Console DLLs the host has for real, with the same ordinal and the same
/// signature, so its own code can stand in for our emulation.
///
/// `GameInput.dll` is the case in point: the title imports ordinal 1, and
/// System32's `GameInput.dll` exports `GameInputCreate` as ordinal 1, so the
/// address the title gets is Microsoft's device manager rather than ours.
const REAL_HOST_DLLS: &[&str] = &["gameinput.dll"];

/// What `GTA6_HOST_REAL` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forward {
    /// Follow the machine: forward only while a pad is connected.
    Auto,
    /// `GTA6_HOST_REAL=1`: forward even with no pad to be found.
    Forced,
    /// `GTA6_HOST_REAL=0`: our emulation stays in charge.
    Refused,
}

/// The delivered default is `Auto`, so nothing has to be configured per
/// machine: `1` and `0` are the only values that override it, and any other
/// value (or none) keeps the hardware in charge of the choice.
fn choice(value: Option<std::ffi::OsString>) -> Forward {
    let Some(value) = value else {
        return Forward::Auto;
    };
    if value == "0" {
        Forward::Refused
    } else if value == "1" {
        Forward::Forced
    } else {
        Forward::Auto
    }
}

/// True when the host's own library should answer, for one switch value and
/// one reading of the pads.
fn wants_host(value: Option<std::ffi::OsString>, pad_connected: bool) -> bool {
    match choice(value) {
        Forward::Forced => true,
        Forward::Refused => false,
        Forward::Auto => pad_connected,
    }
}

/// The forwarding decision for one switch value and one reading of the pads,
/// kept apart from the environment so it can be tested every way round.
#[cfg(test)]
fn forwards_for(value: Option<std::ffi::OsString>, pad_connected: bool, dll: &str) -> bool {
    wants_host(value, pad_connected) && REAL_HOST_DLLS.iter().any(|d| d.eq_ignore_ascii_case(dll))
}

/// Whether the host's genuine library answers for [`REAL_HOST_DLLS`] now.
///
/// A title left with no input device is worse than a title with our emulation,
/// and our emulation is what has been played so far: it hands the keyboard and
/// mouse to the title as a stand-in pad while no pad answers. So the automatic
/// choice forwards only when a controller is really there.
fn host_real_enabled() -> bool {
    let pad = pad_reading();
    let enabled = wants_host(std::env::var_os("GTA6_HOST_REAL"), pad == Pad::Present);
    // Said once per process, and visible in every run log: which input provider
    // the title got, and what the pad reading was when it was decided.
    static SAID: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    SAID.get_or_init(|| {
        tracing::info!(
            input = if enabled { "host library" } else { "our emulation" },
            pad = pad.name(),
            switch = ?std::env::var_os("GTA6_HOST_REAL"),
            "input provider chosen"
        );
    });
    enabled
}

/// What the host's pad slots say when asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pad {
    /// No slot answers.
    Absent,
    /// A slot answers, but not as a gamepad could: a driver's virtual pad.
    /// Forwarding to the host's library for this would leave the title with a
    /// dead device and no keyboard stand-in.
    Virtual,
    /// A slot answers as a pad with the buttons a pad must report.
    Present,
}

impl Pad {
    fn name(self) -> &'static str {
        match self {
            Pad::Absent => "none",
            Pad::Virtual => "virtual",
            Pad::Present => "connected",
        }
    }
}

/// The reading of the host's pads, asked once per process (import binding
/// happens at start, so a pad plugged in mid-session changes nothing until the
/// next run).
///
/// XInput is the documented Windows pad API, and every pad it sees the host's
/// `GameInput.dll` sees too. A pad only DirectInput reports keeps our stand-in,
/// which is the safe direction to be wrong in; `GTA6_HOST_REAL=1` forwards it
/// anyway.
fn pad_reading() -> Pad {
    #[cfg(windows)]
    {
        static ASKED: std::sync::OnceLock<Pad> = std::sync::OnceLock::new();
        *ASKED.get_or_init(imp::pad_reading)
    }
    #[cfg(not(windows))]
    {
        Pad::Absent
    }
}

/// The capability bits `XINPUT_CAPABILITIES::Flags` is documented to use
/// (force feedback, wireless, voice, vibration, no navigation).
const XINPUT_CAPS_DOCUMENTED: u32 = 0x1F;

/// The ten buttons every XInput gamepad reports in its capability mask.
const XINPUT_PAD_BUTTONS: u16 = 0x03FF;

pub(crate) fn believable_pad(kind: u8, flags: u32, buttons: u16) -> bool {
    kind == 1
        && flags & !XINPUT_CAPS_DOCUMENTED == 0
        && buttons & XINPUT_PAD_BUTTONS == XINPUT_PAD_BUTTONS
}

/// What one slot's answers mean.
///
/// A pad says it is a gamepad, sets no undocumented capability bit, and reports
/// the full button mask. A driver that answers `XInputGetState` without being a
/// pad — measured on this machine: undocumented bits set, no dpad, no Start, no
/// Back — gets `Virtual`, which keeps the keyboard stand-in rather than handing
/// the title a device it cannot move.
fn classify_pad(state_ok: bool, kind: u8, flags: u32, buttons: u16) -> Pad {
    if !state_ok {
        return Pad::Absent;
    }
    if believable_pad(kind, flags, buttons) {
        Pad::Present
    } else {
        Pad::Virtual
    }
}

/// True when `dll` should be answered by the host's real library instead of one
/// of our modules: the host loads it, and our names for it stay unused.
pub fn forwarded(dll: &str) -> bool {
    host_real_enabled() && REAL_HOST_DLLS.iter().any(|d| d.eq_ignore_ascii_case(dll))
}

impl Default for HostPolicy {
    fn default() -> Self {
        let mut allow = vec![
            "api-ms-win-core-*",
            "api-ms-win-eventing-*",
            "api-ms-win-security-*",
            "api-ms-win-crt-*",
            "kernel32.dll",
            "kernelbase.dll",
            "ntdll.dll",
            "ucrtbase.dll",
            "vcruntime140*",
            "msvcp140*",
            // Off-machine traffic is refused in `modules::net`.
            "ws2_32.dll",
            "bcrypt.dll",
            // ProcessPrng (the host random generator); an unbound call ended a run.
            "bcryptprimitives.dll",
            "crypt32.dll",
            "ncrypt.dll",
            "winhttp.dll",
            "sspicli.dll",
            "cabinet.dll",
            "avrt.dll",
            // Window, message and shell APIs: the host's desktop window
            // stands in for the console's single core window.
            "ext-ms-win-rtcore-ntuser-*",
            "api-ms-win-shcore-*",
            "msvcp_win.dll",
            "ole32.dll",
            "advapi32.dll",
            "iphlpapi.dll",
            // The title's crash handler writes minidumps with it (loaded by name).
            "dbghelp.dll",
            // Same APIs as the console's (XAudio2 ordinal 1 is XAudio2Create
            // on both); Media Foundation reads local media files.
            "xaudio2_9.dll",
            "mfplat.dll",
            "mfreadwrite.dll",
        ];
        if host_real_enabled() {
            allow.extend(REAL_HOST_DLLS.iter().copied());
        }
        HostPolicy {
            allow: allow.iter().map(|d| (*d).to_string()).collect(),
        }
    }
}

impl HostPolicy {
    /// No pass-through at all: shows the full surface a title needs.
    pub fn none() -> Self {
        HostPolicy { allow: Vec::new() }
    }

    pub fn allows(&self, dll: &str) -> bool {
        let dll = dll.to_ascii_lowercase();
        self.allow
            .iter()
            .any(|pattern| match pattern.strip_suffix('*') {
                Some(prefix) => dll.starts_with(prefix),
                None => dll == *pattern,
            })
    }

    pub(crate) fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Option<usize> {
        if !self.allows(dll) {
            return None;
        }
        imp::resolve(dll, symbol)
    }
}

/// The host's own `name` from the System32 DLL `dll`: what a title import
/// of it is bound to when we do not override it.
pub(crate) fn function(dll: &str, name: &str) -> Option<usize> {
    let name = ImportSymbol::Name {
        hint: 0,
        name: name.into(),
    };
    imp::resolve(dll, &name)
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::sync::{LazyLock, Mutex};

    use gta6_pe::ImportSymbol;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA,
    };

    /// Module handles by lower-case DLL name (stored as usize: Send + Sync).
    static MODULES: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);

    pub(super) fn resolve(dll: &str, symbol: &ImportSymbol) -> Option<usize> {
        let module = module(dll)?;
        let proc = match symbol {
            ImportSymbol::Name { name, .. } => {
                let name = CString::new(name.as_str()).ok()?;
                // SAFETY: valid module handle, NUL-terminated name.
                unsafe { GetProcAddress(module as _, name.as_ptr().cast()) }
            }
            // SAFETY: MAKEINTRESOURCE-style ordinal lookup on a valid module.
            ImportSymbol::Ordinal(o) => unsafe { GetProcAddress(module as _, *o as usize as _) },
        };
        proc.map(|f| f as *const () as usize)
    }

    /// Asks the host's own XInput — the documented pad API — what is plugged in.
    ///
    /// A slot that answers `XInputGetState` is then asked what it is
    /// (`XInputGetCapabilities`), because a driver's virtual pad answers the
    /// first question without being a pad the title could move. Missing XInput
    /// and no slot answering both mean the same thing: nothing is connected.
    pub(super) fn pad_reading() -> super::Pad {
        let both = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"]
            .iter()
            .find_map(|dll| {
                super::function(dll, "XInputGetState")
                    .zip(super::function(dll, "XInputGetCapabilities"))
            });
        let Some((state, caps)) = both else {
            return super::Pad::Absent;
        };
        // SAFETY: both addresses come from System32's XInput and are bound to the
        // published signatures `DWORD XInputGetState(DWORD, XINPUT_STATE*)` and
        // `DWORD XInputGetCapabilities(DWORD, DWORD, XINPUT_CAPABILITIES*)`.
        // `XINPUT_STATE` is 16 bytes and `XINPUT_CAPABILITIES` 20, so the buffers
        // are large enough, and only the bytes named below are read.
        let state: extern "system" fn(u32, *mut u8) -> u32 =
            unsafe { std::mem::transmute::<usize, _>(state) };
        let caps: extern "system" fn(u32, u32, *mut u8) -> u32 =
            unsafe { std::mem::transmute::<usize, _>(caps) };
        for slot in 0..4 {
            let mut status = [0u8; 16];
            if state(slot, status.as_mut_ptr()) != 0 {
                continue;
            }
            let mut capabilities = [0u8; 20];
            caps(slot, 0, capabilities.as_mut_ptr());
            // `XINPUT_CAPABILITIES`: Type at 0, Flags at 4, and the pad's button
            // mask at 8 (`XINPUT_GAMEPAD::wButtons`).
            let kind = capabilities[0];
            let flags = u32::from_le_bytes(capabilities[4..8].try_into().unwrap());
            let buttons = u16::from_le_bytes(capabilities[8..10].try_into().unwrap());
            return super::classify_pad(true, kind, flags, buttons);
        }
        super::Pad::Absent
    }

    fn module(dll: &str) -> Option<usize> {
        let key = dll.to_ascii_lowercase();
        let mut cache = MODULES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&m) = cache.get(&key) {
            return Some(m);
        }
        let name = CString::new(key.as_str()).ok()?;
        // System32 only: never pick up a same-named DLL from the current folder
        // or PATH. Only host-pass-through DLLs and the pad probe get here.
        // SAFETY: NUL-terminated DLL name; only allow-listed system DLLs get here.
        let handle = unsafe {
            LoadLibraryExA(
                name.as_ptr().cast(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        } as usize;
        (handle != 0).then(|| *cache.entry(key).or_insert(handle))
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn resolve(_dll: &str, _symbol: &gta6_pe::ImportSymbol) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(v: &str) -> Option<std::ffi::OsString> {
        Some(std::ffi::OsString::from(v))
    }

    #[test]
    fn a_pad_that_says_what_it_is_is_the_only_reading_that_forwards_alone() {
        // A gamepad with the documented capability bits and the full button mask.
        assert_eq!(classify_pad(true, 1, 0x09, 0x03FF), Pad::Present);
        // Measured on this machine from a driver's virtual pad: it answers the
        // state query while describing nothing a pad would report.
        assert_eq!(classify_pad(true, 1, 0xFFFF_F3FF, 0xFFC0), Pad::Virtual);
        // A silent slot is simply nothing connected, and a slot that answers as
        // something other than a gamepad is not a pad either.
        assert_eq!(classify_pad(false, 1, 0x09, 0x03FF), Pad::Absent);
        assert_eq!(classify_pad(true, 0, 0x09, 0x03FF), Pad::Virtual);
    }

    #[test]
    fn auto_forwards_only_while_a_pad_answers() {
        // Nothing configured: the hardware decides, so no pad keeps the
        // emulation (and with it the keyboard stand-in) in charge.
        assert!(!forwards_for(None, false, "gameinput.dll"));
        assert!(forwards_for(None, true, "gameinput.dll"));
    }

    #[test]
    fn the_switch_overrides_the_reading_of_the_pads() {
        assert!(!forwards_for(value("0"), true, "gameinput.dll"));
        assert!(forwards_for(value("1"), false, "gameinput.dll"));
        // Any other value is not a switch position but the default again.
        assert!(forwards_for(value("true"), true, "gameinput.dll"));
        assert!(!forwards_for(value("true"), false, "gameinput.dll"));
    }

    #[test]
    fn the_forward_moves_only_dlls_verified_against_the_host() {
        assert!(forwards_for(None, true, "gameinput.dll"));
        assert!(forwards_for(value("1"), false, "GameInput.dll"));
        // Nothing else moves: these have no host implementation with the same
        // names and ordinals.
        assert!(!forwards_for(value("1"), true, "xgameruntime.dll"));
        assert!(!forwards_for(value("1"), true, "d3d12_xs.dll"));
        assert!(!forwards_for(value("1"), true, "xmem.dll"));
    }

    #[test]
    fn strict_policy_forwards_nothing() {
        // `--strict` shows the surface a title needs; a forwarded DLL would
        // hide it.
        assert!(!HostPolicy::none().allows("gameinput.dll"));
    }
}
