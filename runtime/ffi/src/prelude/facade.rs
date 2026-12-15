#![allow(dead_code)]

//! FFI facade for Reml's core prelude APIs, including Option, Result, Never, and Try.
//!
//! WBS 2.1a established the API types and module boundaries.
//! Method implementations and effect tag validation were scheduled for WBS 2.1b and later.
//! The Wave 1 follow-up renamed the old `mod.rs` file
//! while preserving the public path
//! `reml_runtime_ffi::prelude`.
//! Wave D N-3 established `reml_runtime_ffi::prelude` as the canonical internal facade.
//! This file houses the FFI facade at its historical file path.
//! The `prelude` declaration defines the public module.
//!
//! The canonical `Option` and `Result` types and the runtime crate's compatibility re-exports
//! retain their separate ownership. This phase documents that module boundary.
//! Further prelude restructuring is deferred.

/// Precondition validation APIs, including ensure helpers.
pub use reml_runtime_core::ensure;
/// Generator utilities.
pub use reml_runtime_core::generator;
/// Prelude collection APIs, including Collector types.
pub use reml_runtime_core::prelude::collectors;
/// Iteration APIs and effect labels.
pub use reml_runtime_core::prelude::iter;
/// Implementation of the `Never` type.
pub mod never;
/// Implementation of the `Option` type.
pub mod option;
/// Implementation of the `Result` type.
pub mod result;
/// Implementation of the `Try` contract types.
pub mod try_support;

/// Re-exports the Collector APIs.
pub use collectors::{
    map_from_iter, map_from_pairs, map_keys, table_load_csv, table_to_map, vec_to_list,
    CollectError, CollectErrorKind, CollectOutcome, Collector, CollectorAuditTrail, CollectorKind,
    CollectorStageProfile, CollectorStageSnapshot, List, ListCollector, Map, MapCollector, Set,
    SetCollector, StringCollector, Table, TableCollector, VecCollector, EFFECT_MARKER_FINISH,
    EFFECT_MARKER_RESERVE, EFFECT_MARKER_WITH_CAPACITY,
};
/// Re-exports the ensure APIs.
pub use ensure::{
    ensure, ensure_not_null, DiagnosticSeverity, EnsureError, EnsureErrorBuilder, GuardDiagnostic,
    IntoDiagnostic, PreludeGuardKind, PreludeGuardMetadata,
};
/// Re-exports the `Never` type.
pub use never::Never;
/// Re-exports the `Option` type.
pub use option::Option;
/// Re-exports the `Result` type.
pub use result::Result;
/// Re-exports the `Try` contract types.
pub use try_support::{ControlFlow, Try, TryContext};
