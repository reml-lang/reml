//! Value types and algorithms shared by the runtime and its FFI without native linking.

/// Lightweight structured errors for the runtime.
pub mod anyhow;
/// Audit envelope model shared by the runtime and FFI.
pub mod audit;
/// Delays between attempts of `Task.retry`.
pub mod backoff;
/// Shared capability model and registry.
pub mod capability;
/// Minimal contract for connecting to a consumer-owned capability registry.
pub mod capability_gate;
/// Shared persistent and mutable collections and their audit diffs.
#[path = "../../../libraries/std/collections/src/mod.rs"]
pub mod collections;
/// Shared configuration and manifest models.
#[path = "config/facade.rs"]
pub mod config;
/// Shared CSV decoding for the codec and table loader.
pub mod csv;
/// Data schema and quality models shared by the runtime and its FFI.
pub mod data;
pub mod ensure;
pub mod file_changes;
pub mod generator;
pub mod golden_reference;
pub mod io_error;
/// Shared guard for validating stages in the metrics and audit APIs.
#[cfg(feature = "metrics")]
pub mod metrics_stage;
pub mod package_resolution;
/// POSIX と Windows の字句パス操作。
pub mod path;
/// Shared prelude collectors and iterators.
#[path = "../../../libraries/std/prelude/src/mod.rs"]
pub mod prelude;
pub mod random;
pub mod resource_limits;
pub mod rooted_io;
pub mod snapshot_review;
/// Stage evaluation model shared by the runtime and its consumers.
pub mod stage;
pub mod test_io;
/// Audit metadata queue connecting text processing to the collector.
pub mod text_audit;

pub use stage::{StageId, StageParseError, StageRequirement};

pub mod diagnostic_catalog;
