//! Low-level target metadata for `TargetInfo` and `current_target()`.
//!
//! Wave C Patch M-2 moves the implementation here from `platform/mod.rs`.
//! The `PlatformInfo` facade and runtime bridge remain in their own modules.

/// Execution information for the current target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetInfo {
    /// OS name.
    pub os: &'static str,
    /// CPU architecture.
    pub arch: &'static str,
    /// OS family.
    pub family: &'static str,
}

/// Returns target information for the current process.
pub fn current_target() -> TargetInfo {
    TargetInfo {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        family: std::env::consts::FAMILY,
    }
}
