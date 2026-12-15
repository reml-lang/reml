//! Defines `PlatformInfo` for the `std.platform.system.env.platform_info()` facade.
//!
//! Wave C Patch M-2 locates `PlatformInfo` and `PlatformInfo::from_current()`
//! here. `runtime/api.rs::platform_info()` bridges to the runtime,
//! and the FFI bridge supplies the native export.

use serde::{Deserialize, Serialize};

use crate::platform;

/// Platform information.
///
/// Holds the OS, architecture, and family names for operation context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformInfo {
    /// OS name.
    pub os: Option<String>,
    /// CPU architecture name.
    pub arch: Option<String>,
    /// OS family name.
    pub family: Option<String>,
}

impl PlatformInfo {
    /// Returns information about the current platform.
    pub fn from_current() -> Self {
        let target = platform::current_target();
        Self {
            os: Some(target.os.to_string()),
            arch: Some(target.arch.to_string()),
            family: Some(target.family.to_string()),
        }
    }
}
