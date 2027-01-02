//! Runtime entry points for `std.system.*`.
//!
//! Provides environment variable, process, signal, and daemon operations
//! together with audit metadata for those operations.
//! Entry points are [`env`](crate::system::env), [`process`](crate::system::process), [`signal`](crate::system::signal), and [`daemon`](crate::system::daemon).
//!
//! Each submodule reports unsupported operations when the implementation is unavailable.
//!
//! Wave 3 Phase G-4 split the system family internally into
//! `process_lane`, `signal_lane`, and `daemon_lane`.
//! Wave C Patch M-1 moves the operation implementations into those modules.
//! Public entry points stay in `process`, `signal`, and `daemon`.
//! The POSIX, capability, and runtime signal modules keep their existing responsibilities.
//! Wave 3 Phase G-5 similarly split environment functionality into
//! `platform_info_lane` and `env_lane`.
//! Wave C Patch M-2 moves environment operations into `env_lane`
//! and the `PlatformInfo` type into `platform_info_lane`.
//! The public API stays in `env`, with separate runtime and FFI bridges.

/// Builds audit metadata for `std.system.*` operations.
pub mod audit;
/// Daemonization and PID file management.
pub mod daemon;
/// Environment variables and platform information.
pub mod env;
/// Process startup, waiting, termination, and capability checks.
pub mod process;
/// Signal sending, receiving, and waiting.
pub mod signal;

mod daemon_lane;
mod env_lane;
mod platform_info_lane;
mod process_lane;
mod signal_lane;
#[cfg(unix)]
mod signal_subscription;
