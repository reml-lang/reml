//! Canonical Rust facade for `std.system.env`.
//!
//! Re-exports environment operations and `PlatformInfo`.
//! Their implementations and low-level target metadata are provided by separate modules.
//! The runtime bridge for `std.system.runtime.platform_info()` and the FFI bridge
//! for `reml_runtime_platform_info()` also have separate implementations.
//! Wave C Patch M-2 moves environment operations into `system/env_lane.rs`
//! and the platform information type into `system/platform_info_lane.rs`.
//! This module preserves the public import path.
//!
//! Use [`get_env`](crate::system::env::get_env), [`set_env`](crate::system::env::set_env), and [`remove_env`](crate::system::env::remove_env)
//! for environment operations. [`PlatformInfo`](crate::system::env::PlatformInfo) describes the platform.

pub use super::env_lane::{
    cache_dir, config_dir, current_dir, current_exe, get_env, home_dir, remove_env, set_env,
    temp_dir, EnvContext, EnvError, EnvErrorKind, EnvResult,
};
pub use super::platform_info_lane::PlatformInfo;
