//! Minimal API for `std.platform.posix.signal`.

use std::os::raw::c_int;

use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const POSIX_LAYER: &str = "platform.posix";
const API_SIGNAL_SEND: &str = "std.platform.posix.signal.send";
const CAP_POSIX_SIGNAL_SEND: &str = "platform.posix.signal.send";

/// POSIX signal kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum PosixSignal {
    /// Checks whether the target exists without sending a signal.
    Check = 0,
    /// Interrupt.
    Interrupt = 2,
    /// Forced termination.
    Kill = 9,
    /// Graceful termination request.
    Terminate = 15,
}

/// Sends a signal to the specified process.
pub fn send(pid: u32, signal: PosixSignal) -> PlatformResult<()> {
    guard_platform_capability(CAP_POSIX_SIGNAL_SEND, API_SIGNAL_SEND, POSIX_LAYER)?;
    ensure_posix_target(API_SIGNAL_SEND)?;
    if pid == 0 {
        return Err(PlatformError::new(
            POSIX_LAYER,
            API_SIGNAL_SEND,
            PlatformErrorKind::InvalidInput,
            "pid=0 には送信できません",
        ));
    }

    #[cfg(unix)]
    {
        let result = unsafe { kill(pid as c_int, signal as c_int) };
        if result == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        return Err(PlatformError::new(
            POSIX_LAYER,
            API_SIGNAL_SEND,
            PlatformErrorKind::SystemFailure,
            format!("kill(2) に失敗しました: {err}"),
        )
        .with_code(err.raw_os_error().unwrap_or(-1)));
    }

    #[allow(unreachable_code)]
    Err(PlatformError::new(
        POSIX_LAYER,
        API_SIGNAL_SEND,
        PlatformErrorKind::Unsupported,
        "std.platform.posix.signal は unix ターゲットでのみ利用できます",
    ))
}

/// Returns `Unsupported` on non-POSIX targets.
fn ensure_posix_target(api: &'static str) -> PlatformResult<()> {
    if cfg!(unix) {
        return Ok(());
    }
    Err(PlatformError::new(
        POSIX_LAYER,
        api,
        PlatformErrorKind::Unsupported,
        "std.platform.posix.signal は unix ターゲットでのみ利用できます",
    ))
}

#[cfg(unix)]
extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
}
