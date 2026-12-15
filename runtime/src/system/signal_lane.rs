//! Implements operations for the `std.platform.system.signal` facade.
//!
//! Wave C Patch M-1 consolidates sending, receiving, capability checks, and platform integration here.
//! The POSIX bridge is in `platform/posix/signal.rs`, the runtime type is in
//! `runtime/signal.rs`, and capability metadata is in
//! `capability/signal.rs`.

use std::process;

use crate::platform;
use crate::runtime::api::guard_capability;
use crate::runtime::{Signal, SignalError, SignalErrorKind};
use crate::stage::{StageId, StageRequirement};

use super::process::ProcessId;
use super::signal::{
    SignalDetail, CAP_SIGNAL, EFFECTS_SIGNAL, EFFECTS_SIGNAL_BLOCKING, EFFECTS_SIGNAL_PROCESS,
};

#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::{Duration, Timestamp};
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::{Duration, SystemTime as Timestamp};

/// Sends a signal to the specified process.
pub fn send(pid: ProcessId, signal: Signal) -> Result<(), SignalError> {
    ensure_signal_capability(EFFECTS_SIGNAL_PROCESS)?;
    let pid_u32 = u32::try_from(pid).map_err(|_| {
        SignalError::new(
            SignalErrorKind::InvalidSignal,
            format!("invalid pid: {pid}"),
        )
    })?;

    if cfg!(unix) {
        let posix_signal = to_posix_signal(signal)?;
        return platform::posix::signal::send(pid_u32, posix_signal)
            .map_err(map_platform_signal_error);
    }

    Err(SignalError::new(
        SignalErrorKind::Unsupported,
        "signal send はこのターゲットで未対応です",
    ))
}

/// Waits for the specified signal.
pub fn wait(signals: &[Signal], timeout: Option<Duration>) -> Result<SignalDetail, SignalError> {
    ensure_signal_capability(EFFECTS_SIGNAL_BLOCKING)?;
    if signals.is_empty() {
        return Err(SignalError::new(
            SignalErrorKind::InvalidSignal,
            "wait 対象シグナルが空です",
        ));
    }
    if timeout.is_some_and(|value| value.is_zero()) {
        return Err(SignalError::new(
            SignalErrorKind::TimedOut,
            "timeout が経過しました",
        ));
    }

    Err(SignalError::new(
        SignalErrorKind::Unsupported,
        "signal wait backend is not available on this runtime",
    ))
}

/// Sends a signal to the current process.
pub fn raise(signal: Signal) -> Result<(), SignalError> {
    ensure_signal_capability(EFFECTS_SIGNAL)?;
    let pid = process::id() as ProcessId;
    send(pid, signal)
}

/// Checks the signal capability and converts failures to `SignalError`.
fn ensure_signal_capability(required_effects: &[&str]) -> Result<(), SignalError> {
    let requirement = StageRequirement::AtLeast(StageId::Experimental);
    guard_capability(CAP_SIGNAL, requirement, required_effects)
        .map(|_| ())
        .map_err(|err| {
            SignalError::new(SignalErrorKind::Unsupported, err.detail().to_string())
                .with_context(CAP_SIGNAL)
        })
}

/// Maps a `Signal` to its POSIX signal kind.
fn to_posix_signal(signal: Signal) -> Result<platform::posix::signal::PosixSignal, SignalError> {
    match signal {
        0 => Ok(platform::posix::signal::PosixSignal::Check),
        2 => Ok(platform::posix::signal::PosixSignal::Interrupt),
        9 => Ok(platform::posix::signal::PosixSignal::Kill),
        15 => Ok(platform::posix::signal::PosixSignal::Terminate),
        _ => Err(SignalError::new(
            SignalErrorKind::InvalidSignal,
            format!("unsupported signal number: {signal}"),
        )),
    }
}

/// Converts a platform signal error to `SignalError`.
fn map_platform_signal_error(error: platform::PlatformError) -> SignalError {
    let kind = match error.kind {
        platform::PlatformErrorKind::CapabilityDenied
        | platform::PlatformErrorKind::Unsupported => SignalErrorKind::Unsupported,
        platform::PlatformErrorKind::InvalidInput => SignalErrorKind::InvalidSignal,
        platform::PlatformErrorKind::SystemFailure => {
            if error
                .message
                .to_ascii_lowercase()
                .contains("permission denied")
            {
                SignalErrorKind::PermissionDenied
            } else {
                SignalErrorKind::RuntimeFailure
            }
        }
    };
    SignalError::new(kind, error.to_string())
}

/// Returns the current time.
pub(super) fn current_timestamp() -> Timestamp {
    #[cfg(any(feature = "time", feature = "metrics"))]
    {
        crate::time::now().unwrap_or_else(|_| Timestamp::unix_epoch())
    }
    #[cfg(not(any(feature = "time", feature = "metrics")))]
    {
        Timestamp::now()
    }
}
