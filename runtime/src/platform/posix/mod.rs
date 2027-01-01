//! Public entry point for `std.platform.posix`.

/// Minimal API for `std.platform.posix.libc`.
pub mod libc;
/// Minimal Rust-only process API; Reml programs use `std.os.process`.
pub mod process;
/// Minimal API for `std.platform.posix.signal`.
pub mod signal;
