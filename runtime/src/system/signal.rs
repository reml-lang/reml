//! Signal operations for `std.system.Signal`.
//!
//! Checks capabilities for interprocess and self-directed signal delivery and for waiting.
//! The platform layer implements delivery. Waiting has a minimal implementation.
//! Use [`send`](crate::system::signal::send), [`wait`](crate::system::signal::wait), or [`raise`](crate::system::signal::raise).
//!
//! This module is the Rust facade for `std.platform.system.signal` during the source rename.
//! Wave C Patch M-1 moves the operations into `system/signal_lane.rs`.
//! The POSIX bridge remains in `platform/posix/signal.rs` and the runtime signal type
//! remains in `runtime/signal.rs`. Signal capability metadata is defined in
//! `capability/signal.rs`. The patch preserves existing paths and leaves further
//! signal separation for later work.

use crate::runtime::SignalInfo;
use serde_json::Value as Json;

use super::process::ProcessId;

#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::Timestamp;
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::SystemTime as Timestamp;

/// Capability identifier for signal checks.
pub(super) const CAP_SIGNAL: &str = "signal";
/// Tags for operations requiring only the `signal` effect.
pub(super) const EFFECTS_SIGNAL: &[&str] = &["signal"];
/// Tags for operations requiring `signal` and `process`.
pub(super) const EFFECTS_SIGNAL_PROCESS: &[&str] = &["signal", "process"];
/// Tags for operations requiring `signal` and `io.blocking`.
pub(super) const EFFECTS_SIGNAL_BLOCKING: &[&str] = &["signal", "io.blocking"];

/// Detailed information about a signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalDetail {
    /// Basic information about the received signal.
    pub info: SignalInfo,
    /// Time of receipt.
    pub timestamp: Option<Timestamp>,
    /// Associated payload.
    pub payload: Option<Json>,
    /// Sender process ID.
    pub source_pid: Option<ProcessId>,
    /// Raw operating system signal code.
    pub raw_code: Option<i64>,
}

/// Builds `SignalDetail` from runtime information.
///
/// Fills in the default details when only `SignalInfo` is known.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::SignalInfo;
/// use reml_runtime::system::signal;
///
/// let info = SignalInfo::new(2, 1234);
/// let detail = signal::from_runtime_info(info);
/// assert_eq!(detail.info, info);
/// assert_eq!(detail.source_pid, Some(1234));
/// ```
///
/// # Notes
///
/// - The caller owns the returned `SignalDetail`.
/// - The result holds no borrowed references and supports concurrent shared reads.
///
/// Initializes `timestamp` to the current time and leaves `payload` and `raw_code` absent.
pub fn from_runtime_info(info: SignalInfo) -> SignalDetail {
    SignalDetail {
        info,
        timestamp: Some(super::signal_lane::current_timestamp()),
        payload: None,
        source_pid: info.sender,
        raw_code: None,
    }
}

pub use super::signal_lane::{raise, send, wait};
