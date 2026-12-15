//! Public entry point for direct platform APIs.
//!
//! Provides direct OS access for `std.platform.*` and compatibility entry points.
//! Currently implements minimal Win32, Cocoa, and POSIX APIs.
//! During the source rename, the platform module exposes `TargetInfo`
//! and `current_target()`.
//! The `PlatformInfo` facade and runtime bridge have separate responsibilities.
//! Wave C Patch M-2 puts low-level target metadata in `target_lane`
//! and keeps this module as the public re-export facade.
//! The platform information facade and runtime bridge remain in their respective modules.

/// Error types.
pub mod error;
/// Minimal macOS APIs.
pub mod mac;
/// Direct POSIX APIs.
pub mod posix;
/// Minimal Windows APIs.
pub mod windows;

mod target_lane;

pub use error::{PlatformError, PlatformErrorKind, PlatformResult};
#[cfg(any(unix, windows))]
pub(crate) mod memory;
pub(crate) mod process;
#[cfg(unix)]
mod resource_provider;
pub use target_lane::{current_target, TargetInfo};
