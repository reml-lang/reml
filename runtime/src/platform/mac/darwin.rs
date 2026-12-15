//! Minimal API for `std.platform.mac.darwin`.

use std::os::raw::c_int;

use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const MAC_LAYER: &str = "platform.mac";
const API_PROCESS_ID: &str = "std.platform.mac.darwin.process_id";
const CAP_DARWIN_PROCESS_ID: &str = "platform.mac.darwin.process.id";

/// Returns the current process ID.
pub fn process_id() -> PlatformResult<u32> {
    guard_platform_capability(CAP_DARWIN_PROCESS_ID, API_PROCESS_ID, MAC_LAYER)?;
    ensure_macos_target(API_PROCESS_ID)?;

    #[cfg(target_os = "macos")]
    {
        let pid = unsafe { getpid() };
        return Ok(pid as u32);
    }

    #[allow(unreachable_code)]
    Err(PlatformError::new(
        MAC_LAYER,
        API_PROCESS_ID,
        PlatformErrorKind::Unsupported,
        "std.platform.mac.darwin は macOS ターゲットでのみ利用できます",
    ))
}

/// Returns `Unsupported` outside macOS.
fn ensure_macos_target(api: &'static str) -> PlatformResult<()> {
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    Err(PlatformError::new(
        MAC_LAYER,
        api,
        PlatformErrorKind::Unsupported,
        "std.platform.mac.darwin は macOS ターゲットでのみ利用できます",
    ))
}

#[cfg(target_os = "macos")]
extern "C" {
    fn getpid() -> c_int;
}
