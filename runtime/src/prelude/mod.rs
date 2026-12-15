//! Prelude for the Reml runtime.
//!
//! Re-exports collectors, iterators, generators, and guard utilities
//! through their canonical runtime module.
//! Includes async APIs when the `async` feature is enabled.

#[cfg(feature = "async")]
/// Async primitives.
///
/// Available with the `async` feature.
pub mod r#async;
#[cfg(feature = "async")]
/// Re-exports task scope APIs from the prelude.
///
/// Available with the `async` feature.
pub use crate::runtime::task_scope;
/// Guard and diagnostic utilities.
pub use reml_runtime_core::ensure;
/// Generator implementation and utilities.
pub use reml_runtime_core::generator;
/// Collector traits and audit metadata.
pub use reml_runtime_core::prelude::collectors;
/// Iterator types and utilities.
pub mod iter;
