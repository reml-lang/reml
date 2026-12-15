//! Shared runtime collection implementations.
//!
//! Choose [`persistent`](crate::collections::persistent) or [`mutable`](crate::collections::mutable)
//! collections for the workload. Use [`audit_bridge`](crate::collections::audit_bridge)
//! to forward collection changes to the audit system.

/// Converts collection diffs for the audit system.
pub mod audit_bridge;
/// Mutable collections used by the runtime.
pub mod mutable;
/// Persistent data structures used by the runtime.
pub mod persistent;
