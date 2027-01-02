//! Signal operations of `std.os.signal`.
//!
//! [`send`] and [`raise`] deliver a signal. `subscribe` receives the signals of this process.

/// Capability identifier for signal checks.
pub(super) const CAP_SIGNAL: &str = "signal";
/// Tags for operations requiring only the `signal` effect.
pub(super) const EFFECTS_SIGNAL: &[&str] = &["signal"];
/// Tags for operations requiring `signal` and `process`.
pub(super) const EFFECTS_SIGNAL_PROCESS: &[&str] = &["signal", "process"];

/// Signals that ask a process to stop.
pub(crate) const TERMINATION_SIGNALS: [crate::runtime::Signal; 2] = [2, 15];

pub(crate) use super::signal_lane::subscribe;
pub use super::signal_lane::{raise, send};
#[cfg(unix)]
pub(crate) use super::signal_subscription::SignalSubscription;

/// Targets without Unix signals cannot create a subscription.
#[cfg(not(unix))]
pub(crate) enum SignalSubscription {}
