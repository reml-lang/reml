//! Entry point for `std.errors.diagnostic` and `std.system.diagnostics`.
//!
//! Exposes the diagnostic model, transport facade, metric integration,
//! and Gate 5 compatibility shim through one runtime module.
//!
//! The implementation is split across these modules.
//!
//! - `errors_api.rs` defines construction for `std.errors.diagnostic`.
//! - `system_api.rs` defines transport and registration for `std.system.diagnostics`.
//! - `diagnostic_api.rs` provides the internal RuntimeAbi compatibility and C ABI bridge.

/// Internal formatting for audit metadata.
#[cfg(feature = "metrics")]
mod audit_bridge;
/// RuntimeAbi compatibility shim.
mod diagnostic_api;
#[cfg(test)]
pub(crate) use diagnostic_api::static_diagnostic_code;
/// Internal support for attaching DSL diagnostic metadata.
#[cfg(feature = "metrics")]
mod dsl;
/// Construction API for `std.errors.diagnostic`.
mod errors_api;
/// Internal implementation of the metrics API.
#[cfg(feature = "metrics")]
mod metric_point;
/// Stage requirement validation and related metadata.
#[cfg(feature = "metrics")]
mod stage_guard;
/// Transport and registry API for `std.system.diagnostics`.
mod system_api;

/// Re-exports the RuntimeAbi compatibility shim.
#[doc(inline)]
pub use diagnostic_api::*;
/// Attaches DSL diagnostic metadata to a `GuardDiagnostic`.
///
/// Adds `dsl_id` and `parent_id` to diagnostics extensions and audit metadata,
/// and records the span as JSON.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::apply_dsl_metadata;
/// use reml_runtime::parse::{InputPosition, Span};
/// use reml_runtime::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
/// use serde_json::Map;
///
/// let mut diagnostic = GuardDiagnostic {
///     code: "diagnostics.sample",
///     domain: "runtime",
///     severity: DiagnosticSeverity::Warning,
///     message: "sample".to_string(),
///     notes: Vec::new(),
///     extensions: Map::new(),
///     audit_metadata: Map::new(),
/// };
/// let span = Span::new(
///     InputPosition {
///         byte: 0,
///         line: 1,
///         column: 1,
///     },
///     InputPosition {
///         byte: 1,
///         line: 1,
///         column: 2,
///     },
/// );
/// let graph = reml_runtime::parse::embedded::EmbeddedDslGraph::from_parent_path(&[], "dsl-core");
/// apply_dsl_metadata(&mut diagnostic, "dsl-core", None, &graph, span);
/// assert!(diagnostic.extensions.contains_key("dsl"));
/// ```
///
/// # Notes
///
/// - Appends to diagnostic extensions and audit metadata.
/// - Serializes `span` to JSON without retaining a borrow.
#[cfg(feature = "metrics")]
pub use dsl::apply_dsl_metadata;
/// Re-exports the core public `std.errors.diagnostic` API.
#[doc(inline)]
pub use errors_api::*;
/// Re-exports the public metric types and functions.
#[cfg(feature = "metrics")]
#[doc(inline)]
pub use metric_point::*;
/// Re-exports stage validation helpers for internal callers.
#[cfg(feature = "metrics")]
#[allow(unused_imports)]
pub(crate) use stage_guard::{
    metric_required_effects, MetricsStageGuard, METRIC_CAPABILITY_ID, METRIC_STAGE_REQUIREMENT,
};
/// Re-exports the `std.system.diagnostics` system facade.
#[doc(inline)]
pub use system_api::*;
