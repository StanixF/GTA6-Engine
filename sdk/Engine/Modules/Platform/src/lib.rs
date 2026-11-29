//! Our implementation of the Xbox system API surface.
//!
//! A title imports from three kinds of DLLs, and each gets its own policy:
//!
//! | kind | examples | handled by |
//! |------|----------|------------|
//! | Windows API sets the console shares with PC | `api-ms-win-core-synch-*`, `ws2_32.dll` | host pass-through, overridden here where console behaviour differs (paths, memory) |
//! | console-only system APIs | `xgameruntime.dll`, `xmem.dll`, `d3d12_xs.dll` | implemented here, in [`modules`] |
//! | anything else | | an unimplemented-import stub from the loader |
//!
//! Resolution order for every import: an implementation in [`modules`],
//! then the host if [`HostPolicy`] allows that DLL, then `Missing`.
//! One exception: a DLL `host::forwarded` names goes straight to the host's
//! genuine implementation, so our emulation of it stays unused. That is decided
//! per run by the machine (`host`), not by anything installed on it.

mod host;
pub mod modules;
mod registry;
pub mod runtime;

pub use gta6_graphics::console;
pub use host::{HostPolicy, forwarded};
pub use registry::{HleExport, HleModule, registry};

use gta6_loader::{ImportResolver, Provenance, Resolution};
use gta6_pe::ImportSymbol;

/// Resolves a title's imports against our runtime and the host.
#[derive(Debug, Default)]
pub struct HleResolver {
    pub host: HostPolicy,
}

impl HleResolver {
    pub fn new(host: HostPolicy) -> Self {
        HleResolver { host }
    }

    /// Where an import would come from, without binding anything.
    pub fn classify(&self, dll: &str, symbol: &ImportSymbol) -> Option<Provenance> {
        match self.resolve(dll, symbol) {
            Resolution::Found { provenance, .. } => Some(provenance),
            Resolution::Missing => None,
        }
    }
}

impl ImportResolver for HleResolver {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        // Ordinal imports look up `#n`.
        if !host::forwarded(dll)
            && let Some(address) = registry::lookup(dll, &symbol.to_string())
        {
            return Resolution::Found {
                address,
                provenance: Provenance::Hle,
            };
        }
        match self.host.resolve(dll, symbol) {
            Some(address) => Resolution::Found {
                address,
                provenance: Provenance::Host,
            },
            None => Resolution::Missing,
        }
    }
}

// The registry is code-only, so the "Missing" outcome can be checked on any
// host; host pass-through itself needs Windows.
#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> ImportSymbol {
        ImportSymbol::Name {
            hint: 0,
            name: n.into(),
        }
    }

    #[test]
    fn console_api_resolves_to_hle() {
        let r = HleResolver::new(HostPolicy::none());
        assert_eq!(
            r.classify("XGameRuntime.dll", &name("XGameRuntimeInitialize")),
            Some(Provenance::Hle)
        );
    }

    #[test]
    fn strict_policy_reports_missing() {
        let r = HleResolver::new(HostPolicy::none());
        assert_eq!(
            r.classify(
                "api-ms-win-core-synch-l1-1-0.dll",
                &name("WaitForSingleObject")
            ),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn shared_api_sets_pass_through_to_host() {
        let r = HleResolver::default();
        assert_eq!(
            r.classify(
                "api-ms-win-core-synch-l1-2-0.dll",
                &name("WaitForSingleObject")
            ),
            Some(Provenance::Host)
        );
        // Console-only DLLs never pass through.
        assert_eq!(
            r.classify("xmem.dll", &name("XMemSetAllocationHooks")),
            None
        );
    }

    #[test]
    fn input_resolves_from_the_registry_when_nothing_is_forwarded() {
        // The title imports GameInput.dll ordinal 1. Under the strict policy it
        // is our emulation; the default policy hands it to the host's own export
        // of the same ordinal when a pad answers, which is a decision about the
        // machine and so is tested in `host`, not here.
        let r = HleResolver::new(HostPolicy::none());
        assert_eq!(
            r.classify("GameInput.dll", &ImportSymbol::Ordinal(1)),
            Some(Provenance::Hle)
        );
    }

    #[test]
    fn only_the_verified_dlls_are_ever_forwarded() {
        for dll in ["xgameruntime.dll", "xuser.dll", "xmem.dll", "d3d12_xs.dll"] {
            assert!(
                !forwarded(dll),
                "{dll} has no host implementation with the same names and ordinals"
            );
        }
    }

    #[test]
    fn sleep_is_hle_on_every_supported_api_set() {
        let r = HleResolver::new(HostPolicy::none());
        for dll in [
            "kernel32.dll",
            "kernelbase.dll",
            "api-ms-win-core-synch-l1-1-0.dll",
            "api-ms-win-core-synch-l1-2-0.dll",
        ] {
            assert_eq!(r.classify(dll, &name("Sleep")), Some(Provenance::Hle));
            assert_eq!(r.classify(dll, &name("SleepEx")), Some(Provenance::Hle));
        }
    }

    #[cfg(windows)]
    #[test]
    fn overrides_win_over_host() {
        let r = HleResolver::default();
        assert_eq!(
            r.classify(
                "api-ms-win-core-libraryloader-l1-2-0.dll",
                &name("GetModuleHandleW")
            ),
            Some(Provenance::Hle)
        );
    }
}
