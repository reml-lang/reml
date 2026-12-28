//! Public API for Reml's LLVM backend.
//!
//! The backend lowers frontend MIR to LLVM IR and prepares executable artifacts.
//! It provides target information, type layouts, FFI lowering, code generation, verification, and diagnostics.
//! The main entry points are [`TargetMachineBuilder`], [`TypeMappingContext`], [`FfiLowering`], and [`CodegenContext`].
//! Helper APIs such as [`generate_snapshot`] are also available.

/// Metadata types and conversions used at the LLVM boundary.
pub mod asm_diagnostics;
pub mod bridge_metadata;
/// Lowers MIR to LLVM IR.
pub mod codegen;
/// Crate-private implementation of LLVM debug metadata generation.
mod debug_metadata;
/// Structured diagnostics and outcomes for lowering.
pub mod diagnostics;
/// Converts ABI types and prepares arguments for FFI calls.
pub mod ffi_lowering;
/// Integration helpers for existing tools and snapshot generation.
pub mod integration;
/// Manages LLVM intrinsic declarations and usage.
pub mod intrinsics;
/// Collects target-dependent diagnostics.
mod native_fragment;
/// Links LLVM-generated artifacts with the runtime.
pub mod runtime_link;
pub mod target_diagnostics;
/// Builds and configures LLVM target machines.
pub mod target_machine;
/// Maps Reml types to LLVM types.
pub mod type_mapping;
/// Tracks unstable feature availability and usage.
pub mod unstable;
/// Verifies backend artifacts and records audit logs.
pub mod verify;

/// Re-exports the main code generation context and IR wrappers.
pub use codegen::{CodegenContext, GeneratedFunction, MirFunction, ModuleIr};
/// Re-exports the types for lowering diagnostics and publication decisions.
pub use diagnostics::{LoweringDiagnostic, LoweringOutcome, LoweringSeverity, LoweringSourceSpan};
/// Re-exports FFI call signatures and lowering results.
pub use ffi_lowering::{FfiCallSignature, FfiLowering, LoweredFfiCall};
/// Re-exports helpers for generating snapshots and reading MIR.
pub use integration::{
    generate_snapshot, generate_snapshot_from_mir_json, generate_w3_snapshot,
    load_mir_functions_from_json, BackendDiffSnapshot, BackendFunctionRecord, MirSnapshotError,
};
/// Re-exports LLVM intrinsic usage information.
pub use intrinsics::{IntrinsicSignature, IntrinsicStatus, IntrinsicUse};
/// Re-exports runtime linking and its platform information.
pub use runtime_link::{
    compile_ir_with_llc, find_runtime_library, generate_link_command, link_object_with_runtime,
    link_with_runtime, LinkCommand, Platform, RuntimeLinkError,
};
/// Re-exports the main target diagnostic types.
pub use target_diagnostics::{PlatformInfo, RunConfigTarget, TargetDiagnosticContext};
/// Re-exports types for building and configuring target machines.
pub use target_machine::{
    CodeModel, DataLayoutSpec, OptimizationLevel, RelocModel, TargetMachine, TargetMachineBuilder,
    Triple, WindowsToolchainConfig,
};
/// Re-exports Reml layouts and LLVM type mappings.
pub use type_mapping::{RemlType, TypeLayout, TypeMappingContext};
/// Re-exports unstable feature availability and usage information.
pub use unstable::{UnstableKind, UnstableStatus, UnstableUse};
/// Re-exports the main verification result and audit log types.
pub use verify::{AuditEntry, AuditLog, Diagnostic, VerificationResult, Verifier};
