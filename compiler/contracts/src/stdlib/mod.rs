//! Version 2 standard library contract.
//!
//! Implementation-independent typed contract between family authoring data and compiler layers.

mod errors;
mod model;
mod pair_collection_audit;
mod signature;
pub mod v3;

pub use errors::StdlibContractValidationError;
pub use model::{
    validate_entries, AbiAdapterId, AbiDescriptor, Availability, AvailabilityContract,
    AvailabilityEvidence, BuiltinLoweringId, CallingConvention, CustomSchemeId, Engine,
    EngineAvailability, EvidencePolicy, ExecutionRoute, FrontendBinding, ImplementationOwner,
    NativeFallbackId, NativeFallbackPolicyV2, Stability, StdlibCategory, StdlibEntryV2,
    TargetAvailability,
};
pub use pair_collection_audit::PairCollectorKind;
mod iterator_collector_audit;
pub use iterator_collector_audit::IteratorCollectorAudit;
pub use signature::{
    EffectSet, Ownership, OwnershipContract, Parameter, PrimitiveType, Signature,
    StructuralRecordField, TypeExpr, TypeParameter,
};

/// stdlib contract v2 schema version.
pub const STDLIB_CONTRACT_SCHEMA_VERSION: &str = "reml.stdlib-contract/2";
