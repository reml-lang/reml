//! Implements operations for the `std.os.signal` facade.
//!
//! Sending, subscribing, capability checks, and platform integration are here.
//! The POSIX bridge is in `platform/posix/signal.rs`, the runtime type is in
//! `runtime/signal.rs`, and capability metadata is in
//! `capability/signal.rs`.

use std::process;

use crate::platform;
use crate::runtime::api::guard_capability;
use crate::runtime::{Signal, SignalError, SignalErrorKind};
use crate::stage::{StageId, StageRequirement};

use super::process::ProcessId;
use super::signal::{SignalSubscription, CAP_SIGNAL, EFFECTS_SIGNAL, EFFECTS_SIGNAL_PROCESS};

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

/// Starts receiving the signals that reach this process.
pub(crate) fn subscribe(signals: Vec<Signal>) -> Result<SignalSubscription, SignalError> {
    ensure_signal_capability(EFFECTS_SIGNAL)?;
    #[cfg(unix)]
    return SignalSubscription::new(signals);
    #[cfg(not(unix))]
    {
        drop(signals);
        Err(SignalError::new(
            SignalErrorKind::Unsupported,
            "signal subscriptions are not available on this target",
        ))
    }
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
