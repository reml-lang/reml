//! Root module for type inference.
//!
//! The initial W3 implementation established configuration, metrics, and basic
//! inference ahead of the extensions to `types.rs` and `constraint.rs`.

/// Runtime capability definitions and checks.
mod capability;
/// Public API for generating and solving constraints.
pub mod constraint;
/// Names shared by trait dispatch lowering and dictionary linking.
pub mod dictionary_link;
/// Driver for type checking and report generation.
mod driver;
/// Type inference environment and configuration API.
pub mod env;
/// Serialization of maps with structured keys.
pub(crate) mod map_entries;
/// Type-checking metrics collection.
mod metrics;
/// Type scheme representation.
mod scheme;
/// Types for telemetry output.
pub mod telemetry;
/// Exports package artifacts for traits and implementations.
mod trait_artifact;
/// Identity, conformance, and resolution for user-defined traits.
mod traits;
/// Type representations and utilities.
pub mod types;

/// Public runtime capability API.
pub use capability::RuntimeCapability;
/// Public iterator constraint-solving API.
pub use constraint::iterator::{
    solve_iterator, IteratorDictInfo, IteratorKind, IteratorStageProfile, IteratorStageSnapshot,
};
/// Public constraint and substitution API.
pub use constraint::{Constraint, ConstraintSolver, ConstraintSolverError, Substitution};
pub use driver::{
    artifacts_use_embedded_modules, embedded_module_declares_trait, is_embedded_module_item,
    resolve_source_module_path, source_visible_name, uses_embedded_module, visit_typed_expr,
    EditorImport, EditorImportQuery, EditorLocalSymbols,
};
/// Public API for running type checks and reading reports.
pub use driver::{
    ImportedAllocationBinding, ImportedAllocationContractError, IteratorStageViolationInfo,
    LockedPackageArtifact, PackageReexports, PackageTypecheckOutput, ResolvedPackageContext,
    SourceModuleInput, SourceModuleTypecheckError, SourcePackageExports, TypecheckDriver,
    TypecheckRecoverHint, TypecheckReport, TypecheckStatus, TypecheckViolation,
    TypecheckViolationKind, TypedFunctionSummary,
};
/// Public type inference environment and configuration API.
pub use env::{
    config, install_config, Binding, ComptimeCacheOptions, DualWriteGuards, InstallConfigError,
    NativeTargetContext, RecoverConfig, StageContext, StageId, StageRequirement, StageTraceStep,
    TypeEnv, TypeRowMode, TypecheckConfig, TypecheckConfigBuilder,
};
/// Public type-checking metrics API.
pub use metrics::TypecheckMetrics;
pub use reml_contracts::trait_environment::{PackageCodeKind, PackageCodeReference};
/// Public type scheme API.
pub use scheme::Scheme;
pub use trait_artifact::{
    export_checked_source_trait_environment, export_checked_trait_environment,
    export_source_trait_environment, export_trait_code, export_trait_code_from_report,
    export_trait_environment, export_trait_environment_with_source,
    export_trait_environment_with_source_and_dependencies, TraitArtifactExportError,
    TraitArtifactFingerprints,
};
/// Public type representations and utilities.
pub use types::{
    BuiltinType, CapabilityContext, ExecutionGraphCaptureContract, ExecutionGraphType, Type,
    TypeKind, TypeVarGen, TypeVariable,
};

#[cfg(test)]
mod assignment_tests;
#[cfg(test)]
mod env_sharing_tests;

/// 評価器へ渡す制限値。キャッシュのキーにも同じ値を用いる。
#[derive(Clone, Copy, Debug)]
pub struct EvaluationLimits {
    pub max_steps: u64,
    pub max_cleanup_steps: u64,
    pub max_call_depth: usize,
    pub max_allocation_bytes: u64,
    pub wall_time: std::time::Duration,
    pub cleanup_wall_time: std::time::Duration,
}

/// MIR、入口、結果の型、式の位置、制限から埋め込み可能な値を返す。
pub type EvaluateComptime = fn(
    &[u8],
    &str,
    &str,
    crate::Span,
    EvaluationLimits,
) -> Result<crate::semantics::typed::TypedExpr, TypecheckViolation>;

/// 評価の規則が異なる呼び出し元で保存値を共有しないよう、実装と版を組にする。
#[derive(Debug, Clone, Copy)]
pub struct ComptimeEvaluator {
    pub version: &'static str,
    pub evaluate: EvaluateComptime,
}
