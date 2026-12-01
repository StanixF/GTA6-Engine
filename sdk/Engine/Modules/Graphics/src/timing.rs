//! Fine-grained waits, read-back mappings and presentation calls.
//!
//! These counters complement the broader frame log. A fence wait can run on
//! the submit thread while another thread presents, so the per-present line
//! separates waits in the frame's path from waits on background helper threads.
//! Durations are still wall time summed across threads, not a serial critical
//! path: overlapping waits must not be added to the frame's length.

use crate::framelog::{self, T};

/// What a host fence wait was for. The distinction keeps the card clock and
/// landing helpers from looking like stalls of the thread preparing a frame.
#[derive(Clone, Copy)]
pub(crate) enum FenceWait {
    /// A direct-queue submission or a settle on its submitting thread.
    Submit,
    /// Fetching shader-written bytes before they are handed to the title.
    Readback,
    /// The helper that settles flights sent ahead, off the frame's path.
    Settle,
    /// A caller waiting for the relay to land the flights it needs.
    Relay,
    /// The relay thread waiting for a flight to reach the card.
    RelayWorker,
    /// A copy-lane fence wait other than a read-back fetch.
    CopyQueue,
    /// The card-clock helper used only to attribute idle time.
    CardClock,
    /// A diagnostic verification that deliberately waits for one submission.
    /// Only a `#[cfg(feature = "diagnostics")]` wait site constructs it.
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    Verification,
}

impl FenceWait {
    fn time(self) -> T {
        match self {
            Self::Submit => T::FenceSubmitUs,
            Self::Readback => T::FenceReadbackUs,
            Self::Settle => T::FenceSettleUs,
            Self::Relay => T::FenceRelayUs,
            Self::RelayWorker => T::FenceRelayWorkerUs,
            Self::CopyQueue => T::FenceCopyUs,
            Self::CardClock => T::FenceClockUs,
            Self::Verification => T::FenceVerificationUs,
        }
    }

    fn frame_path(self) -> bool {
        matches!(
            self,
            Self::Submit | Self::Readback | Self::Relay | Self::CopyQueue | Self::Verification
        )
    }
}

/// Times one blocking host fence wait, including a condition-variable wait
/// whose completion is published by a fence-backed relay.
///
/// The generic is the wait's own return value; `T` stays the frame-log counter
/// enum, so the two must never share a name here.
pub(crate) fn fence<R>(kind: FenceWait, wait: impl FnOnce() -> R) -> R {
    let started = std::time::Instant::now();
    let result = wait();
    let us = started.elapsed().as_micros() as u64;
    framelog::add(T::FenceWaitUs, us);
    framelog::add(T::FenceWaits, 1);
    framelog::add(kind.time(), us);
    if kind.frame_path() {
        framelog::add(T::FenceBlockingUs, us);
        framelog::add(T::FenceBlockingWaits, 1);
    } else {
        framelog::add(T::FenceBackgroundUs, us);
        framelog::add(T::FenceBackgroundWaits, 1);
    }
    result
}

/// Whether a read-back mapping belongs to the title's normal runtime or to a
/// diagnostic capture/probe. Probes stay visible without being mistaken for
/// the game's normal read-back cost.
#[derive(Clone, Copy)]
pub(crate) enum Readback {
    Runtime,
    /// Only the diagnostic capture and stamp sites construct it.
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    Probe,
}

/// Times one `ID3D12Resource::Map` of a READBACK buffer. The closure is the
/// original Map call, so its range, pointer and error behavior are unchanged.
pub(crate) fn readback<R>(kind: Readback, map: impl FnOnce() -> R) -> R {
    let started = std::time::Instant::now();
    let result = map();
    let us = started.elapsed().as_micros() as u64;
    framelog::add(T::ReadbackMapUs, us);
    framelog::add(T::ReadbackMaps, 1);
    match kind {
        Readback::Runtime => {
            framelog::add(T::ReadbackRuntimeMapUs, us);
            framelog::add(T::ReadbackRuntimeMaps, 1);
        }
        Readback::Probe => {
            framelog::add(T::ReadbackProbeMapUs, us);
            framelog::add(T::ReadbackProbeMaps, 1);
        }
    }
    result
}

/// Times the raw DXGI Present separately from command-list preparation and the
/// title's own Present wrapper.
pub(crate) fn present<R>(present: impl FnOnce() -> R) -> R {
    let started = std::time::Instant::now();
    let result = present();
    framelog::add(T::DxgiPresentUs, started.elapsed().as_micros() as u64);
    framelog::add(T::DxgiPresents, 1);
    result
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn only_frame_path_waits_are_blocking() {
        assert!(FenceWait::Submit.frame_path());
        assert!(FenceWait::Readback.frame_path());
        assert!(FenceWait::Relay.frame_path());
        assert!(FenceWait::CopyQueue.frame_path());
        assert!(FenceWait::Verification.frame_path());
        assert!(!FenceWait::Settle.frame_path());
        assert!(!FenceWait::RelayWorker.frame_path());
        assert!(!FenceWait::CardClock.frame_path());
    }
}
