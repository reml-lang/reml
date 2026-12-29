//! Loads MIR JSON and produces backend diff snapshots.
//!
//! Reads MIR JSON emitted by the frontend and formats the LLVM backend's
//! output as a diff log. The main entry points are
//! [`generate_snapshot`], [`generate_snapshot_from_mir_json`],
//! [`load_mir_functions_from_json`], and [`generate_w3_snapshot`].
//!
//! # Policy responsibilities
//! - The runtime makes the final decisions on plugin policy and sandboxing.
//! - The backend preserves those decisions as metadata and
//!   formats them for audit and bridge output.

pub(crate) mod aggregate_ffi;
mod conversion;
mod effect_preflight;
mod function_preflight;
mod metadata_preflight;
pub mod mlir;
mod native_preflight;
mod pattern_preflight;
mod reader;
mod semantic_diagnostics;
mod snapshot;
mod type_tokens;
use type_tokens::parse_reml_type_with_diagnostics;
pub(crate) use type_tokens::{parse_reml_type, parse_reml_value_type};
mod snapshot_generation;
use snapshot_generation::generate_snapshot_with_run_config;
mod wire_preflight;
use native_preflight::is_pointer_contract_type;

use crate::codegen::{MirFunction, ModuleBindingInfo};
use crate::diagnostics::LoweringDiagnostic;
use crate::target_diagnostics::RunConfigTarget;
use crate::target_machine::TargetMachine;
use reml_mir::c_scalar::{
    borrowed_pointee, borrowed_pointer_row, borrowed_slice_pointee, COwnedPointer,
    CForeignPointee, CParameterType, CReturnType,
    CScalarType,
};
use reml_mir::native_io::NativeIoMethod;
use reml_contracts::target_layout::c_struct::CStructDeclaration;
use reml_mir::{
    MirActivePatternEnvelope as SharedActivePatternEnvelope, MirDebugInfo as SharedDebugInfo,
    MirDictRef as DictRefJson, MirEnvelopeHeader, MirExternBinding as SharedExternBinding,
    MirFunctionEnvelope, MirImplSpec as MirImplSpecJson, MirModuleBinding as MirModuleBindingJson,
    MirPilotSubsetError, MirPluginBootstrap as SharedPluginBootstrap,
    MirQualifiedCall as MirQualifiedCallJson, MirQualifiedCallKind as MirQualifiedCallKindJson,
    MirSchemaVersionError, MirSumType, MirWireExpr as MirExprJson,
    MirWireExprKind as MirExprKindJson,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::error::Error;
use std::{fmt, io, path::Path};

/// Plugin and bridge metadata keys passed through by the backend.
///
/// The backend preserves these keys as identifiers for audit and diff output.
/// They do not affect allow or deny decisions in the backend.
pub const BACKEND_METADATA_PASSTHROUGH_KEYS: &[&str] = &[
    "plugin.id",
    "plugin.bundle_id",
    "plugin.bundle_version",
    "plugin.bundle_hash",
    "plugin.module_path",
    "plugin.module_hash",
    "plugin.signature.status",
    "plugin.install.route",
    "plugin.install.locator",
    "plugin.capability.class",
    "plugin.policy.stage",
    "plugin.policy.mode",
    "plugin.sandbox.profile",
    "bridge.id",
    "bridge.stage.required",
    "bridge.stage.actual",
];

/// Diff record for a generated function.
///
/// Extracts information from `GeneratedFunction` and formats it for W3 diff output.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::BackendFunctionRecord;
///
/// let record = BackendFunctionRecord {
///     name: "demo".to_string(),
///     return_layout: "i64".to_string(),
///     calling_conv: "ccc".to_string(),
///     attributes: vec![],
///     lowered_calls: vec![],
///     branch_plans: vec![],
///     basic_blocks: vec![],
///     llvm_blocks: vec![],
///     llvm_instruction_debug_expr_ids: vec![],
///     llvm_ir: "; empty".to_string(),
/// };
/// assert_eq!(record.name, "demo");
/// ```
///
/// # Notes
///
/// - `BackendFunctionRecord` owns its strings and arrays.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct BackendFunctionRecord {
    /// Function name.
    pub name: String,
    /// Description of the return value layout.
    pub return_layout: String,
    /// Calling convention.
    pub calling_conv: String,
    /// LLVM attributes.
    pub attributes: Vec<String>,
    /// Formatted log of FFI calls.
    pub lowered_calls: Vec<String>,
    /// Diff log of match branch plans.
    pub branch_plans: Vec<String>,
    /// Diff log of basic blocks.
    pub basic_blocks: Vec<String>,
    /// Diff log of LLVM blocks.
    pub llvm_blocks: Vec<String>,
    /// MIR expression ID associated with each LLVM instruction.
    pub llvm_instruction_debug_expr_ids: Vec<Option<usize>>,
    /// Text representation of the LLVM IR.
    pub llvm_ir: String,
}

/// Diff snapshot for the W3 demonstration.
///
/// Contains generated LLVM output and diagnostic logs
/// for serialization as readable JSON.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::BackendDiffSnapshot;
///
/// let snapshot = BackendDiffSnapshot {
///     module_name: "demo".to_string(),
///     target_triple: "x86_64-unknown-linux-gnu".to_string(),
///     backend_abi: "system_v".to_string(),
///     data_layout: "e-m:e".to_string(),
///     windows_toolchain: None,
///     llvm_decls: vec![],
///     llvm_globals: vec![],
///     functions: vec![],
///     diagnostics: vec![],
///     lowering_diagnostics: vec![],
///     audit_entries: vec![],
///     bridge_metadata: vec![],
///     c_abi_source: None,
///     passed: true,
/// };
/// assert!(snapshot.passed);
/// ```
///
/// # Notes
///
/// - `BackendDiffSnapshot` owns its strings and arrays.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct BackendDiffSnapshot {
    /// Module name.
    pub module_name: String,
    /// Target triple.
    pub target_triple: String,
    /// Backend ABI name.
    pub backend_abi: String,
    /// Data layout string.
    pub data_layout: String,
    /// Windows toolchain name.
    pub windows_toolchain: Option<String>,
    /// LLVM declarations.
    pub llvm_decls: Vec<String>,
    /// LLVM globals.
    pub llvm_globals: Vec<String>,
    /// Function diff records.
    pub functions: Vec<BackendFunctionRecord>,
    /// Diagnostic log entries.
    pub diagnostics: Vec<String>,
    /// Structured diagnostics from MIR lowering.
    pub lowering_diagnostics: Vec<LoweringDiagnostic>,
    /// Audit log entries.
    pub audit_entries: Vec<String>,
    /// Bridge metadata entries.
    pub bridge_metadata: Vec<String>,
    /// C コンパイラに渡す値渡し・値返しの境界ソース。
    pub c_abi_source: Option<String>,
    /// Whether verification passed.
    pub passed: bool,
}

/// Module and MIR function structures read from JSON.
#[derive(Debug, Deserialize)]
struct MirModuleSpec {
    /// Stores the shared header, which is read before the full mirror.
    #[serde(skip)]
    envelope_header: MirEnvelopeHeader,
    #[serde(default)]
    graphics_profiles: BTreeMap<String, reml_contracts::stdlib::v3::GraphicsProfileProvider>,
    #[serde(default)]
    run_config: Option<Value>,
    #[serde(default)]
    debug: Option<SharedDebugInfo>,
    #[serde(default)]
    plugin_bootstrap: Vec<SharedPluginBootstrap>,
    #[serde(default)]
    test_descriptors: Vec<reml_contracts::testing::MirTestDescriptor>,
    module: Option<String>,
    #[serde(default)]
    metadata: Vec<String>,
    #[serde(default)]
    runtime_symbols: Vec<String>,
    functions: Vec<MirFunctionEnvelope<MirExprJson>>,
    #[serde(default)]
    sum_types: Vec<MirSumType>,
    #[serde(default)]
    c_structs: Vec<reml_contracts::target_layout::c_struct::CStructDeclaration>,
    #[serde(default)]
    sync_owner_types: Vec<String>,
    #[serde(default)]
    externs: Vec<SharedExternBinding>,
    #[serde(default)]
    active_patterns: Vec<SharedActivePatternEnvelope<MirExprJson>>,
    #[serde(default)]
    module_bindings: Vec<MirModuleBindingJson>,
    #[serde(default)]
    #[serde(rename = "dict_refs")]
    dict_refs: Vec<DictRefJson>,
    #[serde(default)]
    #[serde(rename = "impls")]
    _impls: BTreeMap<String, MirImplSpecJson>,
    #[serde(default)]
    qualified_calls: BTreeMap<String, MirQualifiedCallJson>,
    #[serde(default)]
    impl_registry_duplicates: Vec<String>,
    #[serde(default)]
    impl_registry_unresolved: Vec<String>,
}

/// Reason a type falls outside the minimal C scalar contract accepted by native FFI lowering.
fn unsupported_extern_contract_reason(
    binding: &SharedExternBinding,
    c_structs: &[CStructDeclaration],
) -> Option<&'static str> {
    if !matches!(binding.abi, reml_mir::MirExternAbi::C) {
        return Some("abi_unsupported");
    }
    if binding.varargs && (binding.params.is_empty() || binding.params.iter().enumerate().any(|(index, _)| {
        !matches!(extern_parameter(binding, index, c_structs), Some(CParameterType::Scalar(_) | CParameterType::BorrowedString))
    })) {
        return Some("varargs_unsupported");
    }
    if binding.ownership.is_some() {
        return Some("ownership_unsupported");
    }
    if !matches!(binding.calling_convention.as_deref(), None | Some("c")) {
        return Some("callconv_unsupported");
    }
    if aggregate_ffi::AggregateCall::describe(binding, c_structs).is_some() {
        return None;
    }
    for (index, param) in binding.params.iter().enumerate() {
        let ty = param.ty.as_str();
        let normalized = ty.trim();
        if is_pointer_contract_type(normalized) {
            let covered = binding.ownership_contracts.iter().any(|contract| {
                matches!(
                    contract.subject,
                    reml_mir::MirFfiOwnershipSubject::Parameter {
                        index: contract_index,
                        ..
                    } if contract_index == index
                ) && matches!(contract.mode.as_str(), "borrowed" | "transferred")
            });
            if !covered {
                return Some("pointer_ownership_missing");
            }
            if extern_parameter(binding, index, c_structs).is_none() {
                return Some("pointer_bridge_unsupported");
            }
        } else if extern_parameter(binding, index, c_structs).is_none() {
            return Some("type_shape_unsupported");
        }
    }
    if let Some(return_type) = binding.return_type.as_deref() {
        let normalized = return_type.trim();
        if is_pointer_contract_type(normalized) {
            let covered = binding.ownership_contracts.iter().any(|contract| {
                matches!(
                    contract.subject,
                    reml_mir::MirFfiOwnershipSubject::Return
                ) && contract.mode == "owned"
            });
            if !covered {
                return Some("pointer_ownership_missing");
            }
            if owned_extern_return(binding).is_none() {
                return Some("pointer_bridge_unsupported");
            }
        } else if CReturnType::from_type_token(normalized).is_none() {
            return Some("type_shape_unsupported");
        }
    }
    None
}

fn extern_parameter(
    binding: &SharedExternBinding,
    index: usize,
    c_structs: &[CStructDeclaration],
) -> Option<CParameterType> {
    let token = &binding.params.get(index)?.ty;
    if let Some(ty) = CScalarType::from_type_token(token) {
        return Some(CParameterType::Scalar(ty));
    }
    if let Some(address) = reml_mir::c_scalar::CObjectPointer::from_type_token(token) {
        let annotated = binding.ownership_contracts.iter().any(|contract| {
            matches!(contract.subject, reml_mir::MirFfiOwnershipSubject::Parameter { index: position, .. } if position == index)
        });
        return (!annotated).then_some(CParameterType::Address(address));
    }
    if let Some((signature, nullable)) =
        reml_mir::c_scalar::CFunctionPointer::from_address_type_token(token)
    {
        return Some(if nullable {
            CParameterType::NullableFunctionPointer(signature)
        } else {
            CParameterType::FunctionPointer(signature)
        });
    }
    if let Some(signature) =
        reml_mir::c_scalar::CFunctionPointer::from_callback_type_token(token)
    {
        let registration = binding.ownership_contracts.iter().find(|contract| {
            matches!(contract.subject, reml_mir::MirFfiOwnershipSubject::Parameter { index: position, .. } if index == position)
                && contract.lifetime.as_deref() == Some(reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME)
        });
        if let Some(contract) = registration {
            return (contract.mode == "borrowed" && !contract.nullable && contract.buffer.is_none()
                && contract.mutability.is_none() && signature.params.is_empty() && signature.result.is_none()
                && !binding.varargs).then_some(CParameterType::RetainedCallback);
        }
        return Some(CParameterType::BorrowedCallback(signature));
    }
    let contract = binding.ownership_contracts.iter().find(|contract| {
        matches!(
            contract.subject,
            reml_mir::MirFfiOwnershipSubject::Parameter { index: position, .. }
                if position == index
        )
    })?;
    if let Some(buffer) = &contract.buffer {
        let from_output = token == reml_contracts::stdlib::v3::C_OUTPUT_BUFFER_TYPE;
        let (scalar, row_length, from_array, mutable) = if let Some((scalar, row_length, mutable)) = borrowed_slice_pointee(token) {
            (scalar, row_length, true, mutable)
        } else if from_output {
            (CScalarType::from_type_token("u8")?, None, false, true)
        } else if let Some((scalar, row_length)) = borrowed_pointer_row(token) {
            (scalar, Some(row_length), false, false)
        } else {
            (borrowed_pointee(token)?.1, None, false, false)
        };
        return Some(CParameterType::BorrowedRegion {
            scalar,
            row_length,
            buffer: buffer.clone(),
            from_array,
            from_output,
            mutable,
        });
    }
    if contract.nullable {
        return None;
    }
    let foreign = CForeignPointee::from_type_token(token);
    match (contract.mode.as_str(), contract.lifetime.as_deref()) {
        ("transferred", None) => {
            owned_pointer_contract(foreign?, contract).map(CParameterType::Transferred)
        }
        ("borrowed", Some("call"))
            if matches!(foreign, Some(CForeignPointee::Opaque(_)))
                && matches!(contract.mutability.as_deref(), None | Some("const" | "mut"))
                && contract.allocator_domain.is_none()
                && contract.destructor_symbol.is_none() =>
        {
            let Some(CForeignPointee::Opaque(identity)) = foreign else { unreachable!() };
            Some(CParameterType::BorrowedOpaque {
                identity,
                mutable: contract.mutability.as_deref() == Some("mut"),
            })
        }
        ("borrowed", Some("call"))
            if contract
                .mutability
                .as_deref()
                .is_none_or(|kind| kind == "const") =>
        {
            if let Some(CForeignPointee::Scalar(pointee)) = foreign {
                Some(CParameterType::BorrowedForeign(pointee))
            } else if token == reml_contracts::stdlib::v3::C_STR_VIEW_TYPE
                && contract.mutability.as_deref() == Some("const")
                && contract.allocator_domain.is_none()
                && contract.destructor_symbol.is_none()
            {
                Some(CParameterType::BorrowedString)
            } else if let Some((_, scalar)) = borrowed_pointee(token) {
                Some(CParameterType::Borrowed(scalar))
            } else if contract.mutability.as_deref() == Some("const") {
                if let Some(name) = token.trim().strip_prefix('&').map(str::trim) {
                    if contract.allocator_domain.is_some() || contract.destructor_symbol.is_some() {
                        return None;
                    }
                    return c_structs
                        .iter()
                        .find(|declaration| declaration.name == name)
                        .map(|declaration| CParameterType::BorrowedStructValue(declaration.name.clone()));
                }
                let name = token.trim().strip_prefix("Ptr<")?.strip_suffix('>')?;
                c_structs
                    .iter()
                    .find(|declaration| declaration.name == name)
                    .map(|declaration| CParameterType::BorrowedStruct(declaration.name.clone()))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn owned_extern_return(binding: &SharedExternBinding) -> Option<COwnedPointer> {
    let pointee = CForeignPointee::from_type_token(binding.return_type.as_deref()?)?;
    let owner = binding.ownership_contracts.iter().find(|contract| {
        matches!(
            contract.subject,
            reml_mir::MirFfiOwnershipSubject::Return
        ) && contract.mode == "owned"
            && !contract.nullable
    })?;
    owned_pointer_contract(pointee, owner)
}

fn owned_pointer_contract(
    pointee: CForeignPointee,
    contract: &reml_mir::MirFfiOwnershipContract,
) -> Option<COwnedPointer> {
    let symbol = contract.destructor_symbol.as_deref()?;
    let domain = contract.allocator_domain.as_deref()?;
    let mut chars = symbol.chars();
    (chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && symbol != "main"
        && !symbol.starts_with("reml_pilot_")
        && !domain.trim().is_empty())
    .then(|| COwnedPointer {
        pointee,
        destructor: symbol.into(),
        allocator_domain: domain.into(),
        mutable: contract.mutability.as_deref() == Some("mut"),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirPatternEnvelopeError {
    code: &'static str,
    context: String,
}

impl MirPatternEnvelopeError {
    fn new(code: &'static str, context: impl Into<String>) -> Self {
        Self {
            code,
            context: context.into(),
        }
    }

    fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for MirPatternEnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.context)
    }
}

impl Error for MirPatternEnvelopeError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirEffectHandlerEnvelopeError {
    code: &'static str,
    context: String,
}

impl MirEffectHandlerEnvelopeError {
    fn new(code: &'static str, context: impl Into<String>) -> Self {
        Self {
            code,
            context: context.into(),
        }
    }

    fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for MirEffectHandlerEnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.context)
    }
}

impl Error for MirEffectHandlerEnvelopeError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirExternNativeEnvelopeError {
    code: &'static str,
    context: String,
}

impl MirExternNativeEnvelopeError {
    fn new(code: &'static str, context: impl Into<String>) -> Self {
        Self {
            code,
            context: context.into(),
        }
    }

    fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for MirExternNativeEnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.context)
    }
}

impl Error for MirExternNativeEnvelopeError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirMetadataEnvelopeError {
    code: &'static str,
    context: String,
}

impl MirMetadataEnvelopeError {
    fn new(code: &'static str, context: impl Into<String>) -> Self {
        Self {
            code,
            context: context.into(),
        }
    }

    fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for MirMetadataEnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.context)
    }
}

impl Error for MirMetadataEnvelopeError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirResidualWireError {
    code: &'static str,
    context: String,
}

impl MirResidualWireError {
    fn new(code: &'static str, context: impl Into<String>) -> Self {
        Self {
            code,
            context: context.into(),
        }
    }

    fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for MirResidualWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.context)
    }
}

impl Error for MirResidualWireError {}

fn valid_span(value: Option<&Value>) -> bool {
    value.and_then(Value::as_object).is_some_and(|span| {
        span.get("start").and_then(Value::as_u64).is_some()
            && span.get("end").and_then(Value::as_u64).is_some()
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirFunctionEnvelopeError {
    CallingConvUnsupported { function: String },
    ReturnAliasUnsupported { function: String },
    ReturnTypeMissing { function: String },
    BodyMissing { function: String },
    ExprsMissing { function: String },
    BodyUnresolved { function: String, body: usize },
    ExprIdDuplicate { function: String, expr_id: usize },
    ParameterBareUnsupported { function: String, index: usize },
    ParameterNameMissing { function: String, index: usize },
    ParameterSpanMissing { function: String, index: usize },
    ParameterTypeMissing { function: String, index: usize },
    AllocationSchemaMissing { function: String },
    AllocationSchemaUnsupported { function: String, schema: String },
    AllocationContractUnproven { function: String, summary: String },
    AllocationBodyDigestMissing { function: String },
    AllocationBodyDigestMismatch { function: String },
    AllocationEvidenceMismatch { function: String },
    AllocationEvidenceSchemaUnsupported { function: String, schema: String },
}

impl MirFunctionEnvelopeError {
    fn code(&self) -> &'static str {
        match self {
            Self::CallingConvUnsupported { .. } => "backend.mir.function.calling_conv.unsupported",
            Self::ReturnAliasUnsupported { .. } => "backend.mir.function.return_alias.unsupported",
            Self::ReturnTypeMissing { .. } => "backend.mir.function.return_type.missing",
            Self::BodyMissing { .. } => "backend.mir.function.body.missing",
            Self::ExprsMissing { .. } => "backend.mir.function.exprs.missing",
            Self::BodyUnresolved { .. } => "backend.mir.function.body.unresolved",
            Self::ExprIdDuplicate { .. } => "backend.mir.function.expr_id.duplicate",
            Self::ParameterBareUnsupported { .. } => "backend.mir.parameter.bare.unsupported",
            Self::ParameterNameMissing { .. } => "backend.mir.parameter.name.missing",
            Self::ParameterSpanMissing { .. } => "backend.mir.parameter.span.missing",
            Self::ParameterTypeMissing { .. } => "backend.mir.parameter.type.missing",
            Self::AllocationSchemaMissing { .. } => "backend.mir.allocation_summary.schema_missing",
            Self::AllocationSchemaUnsupported { .. } => {
                "backend.mir.allocation_summary.schema_unsupported"
            }
            Self::AllocationContractUnproven { .. } => {
                "backend.mir.allocation_summary.contract_unproven"
            }
            Self::AllocationBodyDigestMissing { .. } => {
                "backend.mir.allocation_summary.body_digest_missing"
            }
            Self::AllocationBodyDigestMismatch { .. } => {
                "backend.mir.allocation_summary.body_digest_mismatch"
            }
            Self::AllocationEvidenceMismatch { .. } => {
                "backend.mir.allocation_summary.evidence_mismatch"
            }
            Self::AllocationEvidenceSchemaUnsupported { .. } => {
                "backend.mir.allocation_source.schema_unsupported"
            }
        }
    }
}

impl fmt::Display for MirFunctionEnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CallingConvUnsupported { function }
            | Self::ReturnAliasUnsupported { function }
            | Self::ReturnTypeMissing { function }
            | Self::BodyMissing { function }
            | Self::ExprsMissing { function }
            | Self::AllocationSchemaMissing { function }
            | Self::AllocationBodyDigestMissing { function }
            | Self::AllocationEvidenceMismatch { function }
            | Self::AllocationBodyDigestMismatch { function } => write!(f, "function={function}"),
            Self::AllocationSchemaUnsupported { function, schema }
            | Self::AllocationEvidenceSchemaUnsupported { function, schema } => {
                write!(f, "function={function} schema={schema}")
            }
            Self::AllocationContractUnproven { function, summary } => {
                write!(f, "function={function} summary={summary}")
            }
            Self::BodyUnresolved { function, body } => {
                write!(f, "function={function} body={body}")
            }
            Self::ExprIdDuplicate { function, expr_id } => {
                write!(f, "function={function} expr_id={expr_id}")
            }
            Self::ParameterBareUnsupported { function, index }
            | Self::ParameterNameMissing { function, index }
            | Self::ParameterSpanMissing { function, index }
            | Self::ParameterTypeMissing { function, index } => {
                write!(f, "function={function} parameter={index}")
            }
        }
    }
}

impl Error for MirFunctionEnvelopeError {}

fn qualified_call_kind_label(kind: &MirQualifiedCallKindJson) -> &'static str {
    match kind {
        MirQualifiedCallKindJson::TypeMethod => "type_method",
        MirQualifiedCallKindJson::TypeAssoc => "type_assoc",
        MirQualifiedCallKindJson::TraitMethod => "trait_method",
        MirQualifiedCallKindJson::Unknown => "unknown",
    }
}

/// Errors from loading MIR JSON or generating a diff snapshot.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::MirSnapshotError;
/// use std::io;
///
/// let err = MirSnapshotError::Io(io::Error::new(io::ErrorKind::Other, "oops"));
/// let _ = err;
/// ```
///
/// # Notes
///
/// - `MirSnapshotError` owns its error value.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Debug)]
pub enum MirSnapshotError {
    /// File I/O error.
    Io(io::Error),
    /// JSON parsing error.
    Json(serde_json::Error),
    /// The MIR schema version falls outside the reader's compatibility policy.
    SchemaVersion(MirSchemaVersionError),
    /// The pilot subset contains an unknown or invalid variant.
    PilotSubset(MirPilotSubsetError),
    /// A function or parameter envelope violates its canonical shape.
    FunctionEnvelope(MirFunctionEnvelopeError),
    /// An active pattern or pattern-match envelope violates its canonical shape.
    PatternEnvelope(MirPatternEnvelopeError),
    /// An effect or handler envelope, or resume ownership, violates its canonical shape.
    EffectHandlerEnvelope(MirEffectHandlerEnvelopeError),
    /// An extern identity or native expression envelope violates its canonical shape.
    ExternNativeEnvelope(MirExternNativeEnvelopeError),
    /// A metadata envelope violates its canonical shape.
    MetadataEnvelope(MirMetadataEnvelopeError),
    /// A residual arbitrary payload or module binding violates its canonical shape.
    ResidualWire(MirResidualWireError),
    /// The native runtime has no provider for the typed I/O buffer.
    BufferIoUnsupported,
    /// この対象にデータ並列のワーカー実行系がない。
    ParallelUnsupported,
    /// この対象で Table の所有ハンドルと短期借用を実行できない。
    TableStorageUnsupported,
    /// この対象で Queue の所有ハンドルと短期借用を実行できない。
    QueueStorageUnsupported,
    /// shuffle の第2引数が書き込み可能な Buffer<T> ではない。
    ShuffleBufferContract(&'static str),
    /// 旧 MIR に廃止済みのコレクション API が含まれている。
    RetiredCollectionApi(&'static str),
    /// 格納要素の借用で受け手と結果の型が一致しない。
    StorageProjectionContract(&'static str),
    /// バイト切り出しが旧版の型付き MIR を使っている。
    TextByteSliceContract(&'static str),
    /// 旧 MIR が統合前の UTF-8 変換名を参照している。
    RetiredUtf8Conversion(&'static str),
}

impl MirSnapshotError {
    /// Stable error code used by the backend transport.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "backend.mir.io",
            Self::Json(_) => "backend.mir.json.invalid",
            Self::SchemaVersion(
                MirSchemaVersionError::MissingVersion | MirSchemaVersionError::InvalidFormat { .. },
            ) => "backend.mir.schema_version.invalid",
            Self::SchemaVersion(
                MirSchemaVersionError::UnsupportedFamily { .. }
                | MirSchemaVersionError::UnsupportedVersion { .. },
            ) => "backend.mir.schema_version.unsupported",
            Self::PilotSubset(_) => "backend.mir.subset.unsupported",
            Self::FunctionEnvelope(err) => err.code(),
            Self::PatternEnvelope(err) => err.code(),
            Self::EffectHandlerEnvelope(err) => err.code(),
            Self::ExternNativeEnvelope(err) => err.code(),
            Self::MetadataEnvelope(err) => err.code(),
            Self::ResidualWire(err) => err.code(),
            Self::ParallelUnsupported => "backend.parallel.unsupported_target",
            Self::BufferIoUnsupported => "backend.mir.io.buffer_unsupported",
            Self::TableStorageUnsupported => "backend.mir.collections.table_unsupported",
            Self::QueueStorageUnsupported => "backend.mir.collections.queue_unsupported",
            Self::ShuffleBufferContract(_) => "backend.mir.random.shuffle_buffer_contract",
            Self::RetiredCollectionApi(_) => "backend.mir.retired_collection_api",
            Self::StorageProjectionContract(_) => "backend.mir.storage_projection_contract",
            Self::TextByteSliceContract(_) => "backend.mir.text_byte_slice_contract",
            Self::RetiredUtf8Conversion(_) => "backend.mir.retired_utf8_conversion",
        }
    }
}

impl fmt::Display for MirSnapshotError {
    /// Formats the error message for display.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MirSnapshotError::Io(err) => write!(f, "I/O エラー: {}", err),
            MirSnapshotError::Json(err) => write!(f, "JSON パースエラー: {}", err),
            MirSnapshotError::SchemaVersion(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::PilotSubset(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::FunctionEnvelope(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::PatternEnvelope(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::EffectHandlerEnvelope(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::ExternNativeEnvelope(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::MetadataEnvelope(err) => {
                write!(f, "{}: {}", self.code(), err)
            }
            MirSnapshotError::ResidualWire(err) => write!(f, "{}: {}", self.code(), err),
            MirSnapshotError::BufferIoUnsupported => write!(
                f,
                "{}: この実行経路では指定された可変格納または標準 I/O の ABI を提供していません",
                self.code()
            ),
            MirSnapshotError::ParallelUnsupported => write!(
                f,
                "{}: データ並列処理にはネイティブ LLVM AOT が必要です",
                self.code()
            ),
            MirSnapshotError::TableStorageUnsupported => write!(
                f,
                "{}: この実行経路では Table の可変格納 ABI を提供していません",
                self.code()
            ),
            MirSnapshotError::QueueStorageUnsupported => write!(
                f,
                "{}: この実行経路では Queue の可変格納 ABI を提供していません",
                self.code()
            ),
            MirSnapshotError::ShuffleBufferContract(message) => {
                write!(f, "{}: {}", self.code(), message)
            }
            MirSnapshotError::RetiredCollectionApi(message) => {
                write!(f, "{}: {message}", self.code())
            }
            MirSnapshotError::StorageProjectionContract(message) => {
                write!(f, "{}: {}", self.code(), message)
            }
            MirSnapshotError::TextByteSliceContract(message)
            | MirSnapshotError::RetiredUtf8Conversion(message) => {
                write!(f, "{}: {message}", self.code())
            }
        }
    }
}

impl Error for MirSnapshotError {
    /// Returns a reference to the underlying error.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            MirSnapshotError::Io(err) => Some(err),
            MirSnapshotError::Json(err) => Some(err),
            MirSnapshotError::SchemaVersion(err) => Some(err),
            MirSnapshotError::PilotSubset(err) => Some(err),
            MirSnapshotError::FunctionEnvelope(err) => Some(err),
            MirSnapshotError::PatternEnvelope(err) => Some(err),
            MirSnapshotError::EffectHandlerEnvelope(err) => Some(err),
            MirSnapshotError::ExternNativeEnvelope(err) => Some(err),
            MirSnapshotError::MetadataEnvelope(err) => Some(err),
            MirSnapshotError::ResidualWire(err) => Some(err),
            MirSnapshotError::BufferIoUnsupported
            | MirSnapshotError::ParallelUnsupported
            | MirSnapshotError::TableStorageUnsupported
            | MirSnapshotError::QueueStorageUnsupported
            | MirSnapshotError::ShuffleBufferContract(_)
            | MirSnapshotError::StorageProjectionContract(_)
            | MirSnapshotError::TextByteSliceContract(_)
            | MirSnapshotError::RetiredUtf8Conversion(_)
            | MirSnapshotError::RetiredCollectionApi(_) => None,
        }
    }
}

impl From<io::Error> for MirSnapshotError {
    /// Converts an I/O error.
    fn from(err: io::Error) -> Self {
        MirSnapshotError::Io(err)
    }
}

impl From<serde_json::Error> for MirSnapshotError {
    /// Converts a JSON error.
    fn from(err: serde_json::Error) -> Self {
        MirSnapshotError::Json(err)
    }
}

impl From<MirSchemaVersionError> for MirSnapshotError {
    fn from(err: MirSchemaVersionError) -> Self {
        Self::SchemaVersion(err)
    }
}

impl From<MirPilotSubsetError> for MirSnapshotError {
    fn from(err: MirPilotSubsetError) -> Self {
        Self::PilotSubset(err)
    }
}

impl From<MirFunctionEnvelopeError> for MirSnapshotError {
    fn from(err: MirFunctionEnvelopeError) -> Self {
        Self::FunctionEnvelope(err)
    }
}

impl From<MirPatternEnvelopeError> for MirSnapshotError {
    fn from(err: MirPatternEnvelopeError) -> Self {
        Self::PatternEnvelope(err)
    }
}

impl From<MirEffectHandlerEnvelopeError> for MirSnapshotError {
    fn from(err: MirEffectHandlerEnvelopeError) -> Self {
        Self::EffectHandlerEnvelope(err)
    }
}

impl From<MirExternNativeEnvelopeError> for MirSnapshotError {
    fn from(err: MirExternNativeEnvelopeError) -> Self {
        Self::ExternNativeEnvelope(err)
    }
}

impl From<MirMetadataEnvelopeError> for MirSnapshotError {
    fn from(err: MirMetadataEnvelopeError) -> Self {
        Self::MetadataEnvelope(err)
    }
}

impl From<MirResidualWireError> for MirSnapshotError {
    fn from(err: MirResidualWireError) -> Self {
        Self::ResidualWire(err)
    }
}

/// Generates a diff snapshot from a list of MIR functions.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{generate_snapshot, MirFunction, RemlType, TargetMachineBuilder};
///
/// let target_machine = TargetMachineBuilder::new().build();
/// let entry = MirFunction::new("@main", "ccc").with_return(RemlType::I64);
/// let snapshot = generate_snapshot("demo", target_machine, vec![], vec![], vec![entry]);
/// assert_eq!(snapshot.module_name, "demo");
/// ```
///
/// # Notes
///
/// - Takes ownership of `target_machine` and each array from the caller.
/// - The returned snapshot holds no references and has no borrowed lifetime constraints.
/// - The returned snapshot is immutable through shared references and can be shared safely between threads.
pub fn generate_snapshot(
    module_name: impl Into<String>,
    target_machine: TargetMachine,
    runtime_symbols: Vec<String>,
    metadata: Vec<String>,
    functions: Vec<MirFunction>,
) -> BackendDiffSnapshot {
    generate_snapshot_with_run_config(
        module_name,
        target_machine,
        runtime_symbols,
        metadata,
        functions,
        SnapshotRunConfigOptions {
            module_bindings: HashMap::new(),
            module_init_name: None,
            run_config: None,
            plugin_bootstrap: Vec::new(),
            sum_types: Vec::new(),
            c_structs: Vec::new(),
            sync_owner_types: Vec::new(),
            source_map: None,
            logging_witnesses: Default::default(),
            native_test_harness: false,
            graphics_provider_mask: 0,
        },
    )
}

/// Generates a diff snapshot with the run configuration.
struct SnapshotRunConfigOptions {
    module_bindings: HashMap<String, ModuleBindingInfo>,
    module_init_name: Option<String>,
    run_config: Option<RunConfigTarget>,
    plugin_bootstrap: Vec<SharedPluginBootstrap>,
    sum_types: Vec<MirSumType>,
    c_structs: Vec<reml_contracts::target_layout::c_struct::CStructDeclaration>,
    sync_owner_types: Vec<String>,
    source_map: Option<SharedDebugInfo>,
    logging_witnesses: crate::codegen::LoggingWitnesses,
    native_test_harness: bool,
    graphics_provider_mask: u64,
}

/// Helper for generating a diff snapshot from MIR JSON.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{generate_snapshot_from_mir_json, MirSnapshotError, TargetMachineBuilder};
/// use std::env;
/// use std::fs;
///
/// let path = env::temp_dir().join("reml_mir_snapshot.json");
/// fs::write(&path, r#"{"schema_version":"frontend-mir/0.8","producer":{"name":"reml-frontend","version":"0.0.0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":[]}"#).unwrap();
/// let target_machine = TargetMachineBuilder::new().build();
/// let snapshot = generate_snapshot_from_mir_json(
///     &path,
///     target_machine,
///     vec![],
///     vec![],
///     "demo",
/// )?;
/// assert_eq!(snapshot.module_name, "demo");
/// let _ = fs::remove_file(&path);
/// Ok::<(), MirSnapshotError>(())
/// ```
///
/// # Errors
///
/// Returns `MirSnapshotError` if reading or parsing JSON fails.
///
/// # Notes
///
/// - Takes ownership of `target_machine` and each array from the caller.
/// - The returned snapshot holds no references and has no borrowed lifetime constraints.
/// - The returned snapshot is immutable through shared references and can be shared safely between threads.
pub fn generate_snapshot_from_mir_json<P: AsRef<Path>>(
    path: P,
    target_machine: TargetMachine,
    runtime_symbols: Vec<String>,
    metadata: Vec<String>,
    default_module_name: impl Into<String>,
) -> Result<BackendDiffSnapshot, MirSnapshotError> {
    let module_default = default_module_name.into();
    let profile = std::env::var_os("REML_CGU_CACHE_STATS").is_some();
    let t0 = std::time::Instant::now();
    let spec = MirModuleSpec::from_file(path)?;
    let t1 = std::time::Instant::now();
    validate_buffer_io_native_boundary(&spec, Some(&target_machine.triple))?;
    let t2 = std::time::Instant::now();
    let snapshot = snapshot_generation::generate_snapshot_from_spec(
        spec,
        target_machine,
        runtime_symbols,
        metadata,
        module_default,
    )?;
    if profile {
        let t3 = std::time::Instant::now();
        eprintln!(
            "[SNAPSHOT-PROFILE] parse_ms={:.2} validate_ms={:.2} codegen_ir_ms={:.2}",
            (t1 - t0).as_secs_f64() * 1000.0,
            (t2 - t1).as_secs_f64() * 1000.0,
            (t3 - t2).as_secs_f64() * 1000.0,
        );
    }
    Ok(snapshot)
}

// ABI が提供されないターゲットへ格納操作や借用を下ろさない。
fn validate_buffer_io_native_boundary(
    spec: &MirModuleSpec,
    target: Option<&crate::target_machine::Triple>,
) -> Result<(), MirSnapshotError> {
    use crate::target_machine::Triple;
    use reml_api_ids::StdApiId;
    use reml_contracts::stdlib::v3::{
        BUFFER_FREEZE, BUFFER_FROM_ITER, BUFFER_GENERATE, BUFFER_GET, BUFFER_LEN, BUFFER_NEW,
        BUFFER_MAX_BY_KEY, BUFFER_POP, BUFFER_PUSH, BUFFER_READ_AT, BUFFER_RESERVE, BUFFER_SET, BUFFER_SHARE,
        BUFFER_SHRINK_TO_FIT, BUFFER_SWAP, BUFFER_VIEW, BUFFER_WITH_CAPACITY, ITER_COLLECT_BUFFER,
        QUEUE_LEN, QUEUE_NEW, QUEUE_POP_FRONT, QUEUE_PUSH_BACK, READ_VIEW_GET, READ_VIEW_LEN,
        SLOT_FREEZE, SLOT_GET, SLOT_NEW, SLOT_SET, SLOT_SHARE, STORAGE_PROJECTIONS,
    };
    let bodies = spec.functions.iter().map(|function| &function.exprs).chain(
        spec.active_patterns
            .iter()
            .map(|pattern| &pattern.executable.exprs),
    );
    let supports_parallel = !matches!(
        target,
        None | Some(Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2)
    );
    let parallel_apis = [
        reml_contracts::stdlib::v3::PARALLEL_GENERATE,
        reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS,
        reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE,
    ]
    .map(StdApiId::from_canonical_path);
    for expressions in bodies.clone() {
        for call in expressions {
            if !supports_parallel && call.std_api_id.is_some_and(|id| parallel_apis.contains(&id)) {
                return Err(MirSnapshotError::ParallelUnsupported);
            }
            if let Some(message) = call
                .std_api_id
                .and_then(reml_contracts::stdlib_api::retired_collection_message)
            {
                return Err(MirSnapshotError::RetiredCollectionApi(message));
            }
            if let Some(message) = call
                .std_api_id
                .and_then(reml_contracts::stdlib_api::retired_utf8_conversion_message)
            {
                return Err(MirSnapshotError::RetiredUtf8Conversion(message));
            }
            reml_mir::validate_shuffle_buffer(call, |id| {
                expressions.iter().find(|expr| expr.id == id)
            })
            .map_err(MirSnapshotError::ShuffleBufferContract)?;
            reml_mir::validate_storage_projection(call, |id| {
                expressions.iter().find(|expr| expr.id == id)
            })
            .map_err(MirSnapshotError::StorageProjectionContract)?;
            reml_mir::validate_table_receiver(call, |id| {
                expressions.iter().find(|expr| expr.id == id)
            })
            .map_err(MirSnapshotError::RetiredCollectionApi)?;
            reml_mir::validate_text_byte_slice(call)
                .map_err(MirSnapshotError::TextByteSliceContract)?;
        }
    }
    if matches!(target, Some(Triple::AppleDarwinArm64)) {
        return Ok(());
    }
    let table_apis = [
        reml_contracts::stdlib::v3::TABLE_NEW,
        reml_contracts::stdlib::v3::TABLE_INSERT,
        reml_contracts::stdlib::v3::TABLE_REMOVE,
        reml_contracts::stdlib::v3::TABLE_GET,
        reml_contracts::stdlib::v3::TABLE_CONTAINS_KEY,
        reml_contracts::stdlib::v3::TABLE_LEN,
        reml_contracts::stdlib::v3::TABLE_UPDATE,
        reml_contracts::stdlib::v3::TABLE_ITER,
        reml_contracts::stdlib::v3::TABLE_FREEZE,
        reml_contracts::stdlib::v3::TABLE_SHARE,
        "std.collections.table.load_csv",
        "std.collections.table.load_csv_with_header",
        "std.collections.iter.collect_table",
        "std.db.migration.diff_to_table",
        "official.db.migration.diff_to_table",
    ]
    .map(StdApiId::from_canonical_path);
    let is_storage_loan = |ty: &str, name: &str| {
        ty.strip_prefix("&write ")
            .or_else(|| ty.strip_prefix('&'))
            .and_then(|ty| ty.split_once('<'))
            .is_some_and(|(constructor, args)| constructor == name && args.ends_with('>'))
    };
    let uses_table_loan = spec.functions.iter().any(|function| {
        function
            .params
            .iter()
            .any(|parameter| is_storage_loan(&parameter.ty, "Table"))
    });
    if uses_table_loan
        || bodies.clone().flatten().any(|expr| {
            is_storage_loan(&expr.ty, "Table")
                || expr.std_api_id.is_some_and(|api| table_apis.contains(&api))
        })
    {
        return Err(MirSnapshotError::TableStorageUnsupported);
    }
    let queue_apis = [QUEUE_NEW, QUEUE_PUSH_BACK, QUEUE_POP_FRONT, QUEUE_LEN]
        .map(StdApiId::from_canonical_path);
    if spec.functions.iter().any(|function| {
        function.params.iter().any(|parameter| is_storage_loan(&parameter.ty, "Queue"))
    }) || bodies.clone().flatten().any(|expr| {
        is_storage_loan(&expr.ty, "Queue")
            || expr.std_api_id.is_some_and(|api| queue_apis.contains(&api))
    }) {
        return Err(MirSnapshotError::QueueStorageUnsupported);
    }
    let native_apis = [
        "std.io.buffered",
        "std.io.read_line",
        "std.io.stream.read",
        "std.random.shuffle",
        BUFFER_GET,
        BUFFER_READ_AT,
        BUFFER_MAX_BY_KEY,
        BUFFER_NEW,
        BUFFER_WITH_CAPACITY,
        BUFFER_FROM_ITER,
        BUFFER_GENERATE,
        ITER_COLLECT_BUFFER,
        BUFFER_SET,
        BUFFER_SWAP,
        BUFFER_LEN,
        BUFFER_PUSH,
        BUFFER_POP,
        BUFFER_RESERVE,
        BUFFER_SHRINK_TO_FIT,
        BUFFER_FREEZE,
        BUFFER_SHARE,
        BUFFER_VIEW,
        READ_VIEW_GET,
        READ_VIEW_LEN,
        SLOT_FREEZE,
        SLOT_GET,
        SLOT_NEW,
        SLOT_SET,
        SLOT_SHARE,
    ]
    .into_iter()
    .chain(STORAGE_PROJECTIONS)
    .filter(|path| match target {
        // x86-64 ではリストからの構築、走査と借用終了後の更新を提供する。
        Some(Triple::LinuxGNU) => !matches!(*path, BUFFER_NEW | BUFFER_LEN | BUFFER_GET | BUFFER_SET),
        // arm64 のリスト生成節は内部の LIST_FINISH_SYMBOL で完成させる。
        Some(Triple::LinuxGNUArm64) => !matches!(*path, BUFFER_NEW | BUFFER_PUSH),
        _ => true,
    })
    .map(StdApiId::from_canonical_path)
    .collect::<Vec<_>>();
    let unsupported = bodies.flatten().any(|expr| {
        expr.std_api_id
            .is_some_and(|api| native_apis.contains(&api))
            || matches!(&expr.kind, MirExprKindJson::Identifier { ident }
                if ident.get("name").and_then(Value::as_str)
                    == Some("reml_std_io_buffered_with_reader_v2"))
    });
    let has_buffer_witness = spec
        .dict_refs
        .iter()
        .filter_map(|reference| reference.witness.as_ref())
        .flat_map(|witness| &witness.method_slots)
        .any(|slot| {
            slot.implementation == NativeIoMethod::Read.symbol()
                || slot.implementation == NativeIoMethod::FileRead.symbol()
        });
    if unsupported || has_buffer_witness {
        return Err(MirSnapshotError::BufferIoUnsupported);
    }
    Ok(())
}

/// Loads a list of MIR functions from a JSON file.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{load_mir_functions_from_json, MirSnapshotError};
/// use std::env;
/// use std::fs;
///
/// let path = env::temp_dir().join("reml_mir_functions.json");
/// fs::write(&path, r#"{"schema_version":"frontend-mir/0.8","producer":{"name":"reml-frontend","version":"0.0.0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":[]}"#).unwrap();
/// let functions = load_mir_functions_from_json(&path)?;
/// assert!(functions.is_empty());
/// let _ = fs::remove_file(&path);
/// Ok::<(), MirSnapshotError>(())
/// ```
///
/// # Errors
///
/// Returns `MirSnapshotError` if reading or parsing JSON fails.
///
/// # Notes
///
/// - The caller owns the returned list of functions.
/// - The returned list holds no references and has no borrowed lifetime constraints.
/// - It is immutable through shared references and can be shared safely between threads.
pub fn load_mir_functions_from_json<P: AsRef<Path>>(
    path: P,
) -> Result<Vec<MirFunction>, MirSnapshotError> {
    let spec = MirModuleSpec::from_file(path)?;
    Ok(spec.into_functions()?)
}

/// Input for alternative native AOT backends that has passed wire validation.
pub struct NativeAotModule {
    pub functions: Vec<MirFunctionEnvelope<MirExprJson>>,
    pub externs: BTreeMap<String, NativeAotExtern>,
    pub module_bindings: Vec<MirModuleBindingJson>,
    pub active_kinds: BTreeMap<String, reml_mir::MirActivePatternKind>,
    pub sum_types: Vec<MirSumType>,
    pub constructor_tags: BTreeMap<String, i32>,
    pub static_collector_methods: BTreeSet<String>,
    pub static_collector_calls: StaticCollectorCalls,
    pub native_io_methods: BTreeMap<String, BTreeMap<usize, NativeIoMethod>>,
}

fn native_io_calls(
    spec: &MirModuleSpec,
) -> Result<
    (
        BTreeMap<String, BTreeMap<usize, NativeIoMethod>>,
        BTreeSet<usize>,
    ),
    String,
> {
    let mut references = BTreeMap::new();
    for reference in &spec.dict_refs {
        if let Some(id) = reference.id {
            if references.insert(id, reference).is_some() {
                return Err("MIR witness ID が重複しています".into());
            }
        }
    }
    let mut methods = BTreeMap::<String, BTreeMap<usize, NativeIoMethod>>::new();
    let mut ids = BTreeSet::new();
    let mut sites = Vec::new();
    for (name, exprs) in spec
        .functions
        .iter()
        .map(|function| (function.name.clone(), &function.exprs))
        .chain(spec.active_patterns.iter().map(|pattern| {
            let executable = &pattern.executable;
            (
                reml_mir::active_pattern_symbol(&executable.name),
                &executable.exprs,
            )
        }))
    {
        let index: BTreeMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
        for call in exprs {
            if let Some((method, id)) = NativeIoMethod::validate_call(
                call,
                |id| index.get(&id).copied(),
                |id| references.get(&id).copied(),
            )? {
                methods
                    .entry(name.clone())
                    .or_default()
                    .insert(call.id, method);
                sites.push((name.clone(), call.id, call.span, method));
                ids.insert(id);
            }
        }
    }
    for (key, qualified) in &spec.qualified_calls {
        let matched = key.rsplit_once('#').is_some_and(|(owner, expr_id)| {
            let Ok(expr_id) = expr_id.parse::<usize>() else {
                return false;
            };
            let mut matches = sites.iter().filter(|(name, id, span, method)| {
                // Older multi-file packages carry the original unqualified function name here.
                (name == owner || name.rsplit('.').next() == Some(owner))
                    && *id == expr_id
                    && *span == qualified.span
                    && method.matches_qualified_call(qualified)
            });
            matches.next().is_some() && matches.next().is_none()
        });
        if !matched {
            return Err(format!(
                "代替バックエンドで未対応の修飾呼び出しです ({key})"
            ));
        }
    }
    Ok((methods, ids))
}

/// Scalar C ABI signature shared by alternative backends.
#[derive(Clone, Eq, PartialEq)]
pub struct NativeAotExtern {
    pub symbol: String,
    pub params: Vec<CParameterType>,
    pub result: CReturnType,
}

fn native_aot_externs(
    spec: &MirModuleSpec,
    target: crate::target_machine::Triple,
) -> Result<BTreeMap<String, NativeAotExtern>, String> {
    let mut diagnostics = spec.collect_extern_call_diagnostics();
    snapshot_generation::append_extern_target_diagnostics(spec, target, &mut diagnostics);
    semantic_diagnostics::collect_extern_contracts(&spec.externs, &[], &mut diagnostics);
    if !diagnostics.is_empty() {
        return Err(diagnostics.join("\n"));
    }

    let mut externs = BTreeMap::new();
    let mut symbols = BTreeMap::new();
    for binding in &spec.externs {
        let error = |reason: &str| {
            format!(
                "extern の呼出し契約 {} ({}): {reason}",
                binding.name, binding.symbol
            )
        };
        let mut chars = binding.symbol.chars();
        if !chars
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
            || !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            || binding.symbol == "main"
            || binding.symbol.starts_with("reml_pilot_")
        {
            return Err(error("この外部シンボルは未対応です"));
        }
        let params = binding
            .params
            .iter()
            .enumerate()
            .map(|(index, _)| extern_parameter(binding, index, &[]))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| error("スカラー以外の引数は未対応です"))?;
        let result = if let Some(owner) = owned_extern_return(binding) {
            CReturnType::OwnedForeign(owner)
        } else {
            binding
                .return_type
                .as_deref()
                .and_then(CReturnType::from_type_token)
                .ok_or_else(|| error("この戻り値型は未対応です"))?
        };
        let signature = NativeAotExtern {
            symbol: binding.symbol.clone(),
            params,
            result,
        };
        if let Some(previous) = symbols.insert(&binding.symbol, signature.clone()) {
            if previous != signature {
                return Err(error("同じ外部シンボルに異なる署名があります"));
            }
        }
        externs.insert(binding.name.clone(), signature);
    }
    Ok(externs)
}

#[derive(Clone, Copy)]
enum CollectorArgument {
    Selected(i128),
    Forwarded,
}

pub(crate) fn is_collector_dictionary_parameter(name: &str) -> bool {
    matches!(
        name,
        reml_mir::COLLECTOR_DICTIONARY_PARAMETER | "__dict__Collector"
    )
}

/// Collector call dictionary arguments and the callback for each instantiated dictionary.
#[derive(Clone, Default)]
pub struct StaticCollectorCalls {
    arguments: BTreeMap<String, BTreeMap<usize, CollectorArgument>>,
    callbacks: BTreeMap<String, BTreeMap<i128, BTreeMap<usize, String>>>,
}

impl StaticCollectorCalls {
    pub fn select(
        &self,
        caller: &str,
        site: usize,
        callee: &str,
        inherited: Option<i128>,
    ) -> Result<Option<(i128, &BTreeMap<usize, String>)>, &'static str> {
        let Some(argument) = self
            .arguments
            .get(caller)
            .and_then(|calls| calls.get(&site))
        else {
            return Ok(None);
        };
        let tag = match argument {
            CollectorArgument::Selected(tag) => *tag,
            CollectorArgument::Forwarded => {
                inherited.ok_or("転送する Collector witness がありません")?
            }
        };
        let callbacks = self
            .callbacks
            .get(callee)
            .and_then(|instances| instances.get(&tag))
            .ok_or("Collector witness に対応する単相化先がありません")?;
        Ok(Some((tag, callbacks)))
    }
}

fn static_try_collect_methods(
    spec: &MirModuleSpec,
    standard_witness_ids: &BTreeSet<usize>,
) -> Option<(BTreeSet<String>, StaticCollectorCalls)> {
    use reml_api_ids::StdApiId;
    use reml_mir::COLLECTOR_DICTIONARY_PARAMETER;
    let try_collect = StdApiId::from_canonical_path("std.collections.iter.try_collect");
    let mut prefixes = BTreeMap::new();
    let mut methods = BTreeSet::new();
    for reference in &spec.dict_refs {
        let id = reference.id?;
        if standard_witness_ids.contains(&id) {
            continue;
        }
        let witness = reference.witness.as_ref()?;
        let impl_id = reference.impl_id.as_deref()?;
        let implementation = spec._impls.get(impl_id)?;
        if witness.trait_identity
            != "stdlib::std.collections::Collector#std.collections::Collector@1"
            || witness.impl_identity != impl_id
            || !reference.requirements.is_empty()
            || !witness.substitution.is_empty()
            || implementation.trait_name.as_deref() != Some("Collector")
        {
            return None;
        }
        let target = implementation.target.as_deref()?;
        let (owner, local_impl) = if impl_id.starts_with("root.") {
            let (owner, local) = impl_id.split_once("::")?;
            (format!("{owner}."), local)
        } else {
            (String::new(), impl_id)
        };
        let label = local_impl.strip_suffix(&format!("::{target}"))?;
        let (name, arguments) = crate::codegen::split_generic_type_token(label)?;
        let [item, outcome] = arguments.as_slice() else {
            return None;
        };
        if name != "Collector" || !outcome.starts_with("CollectOutcome<") {
            return None;
        }
        let prefix = format!("{owner}impl__Collector__{item}__{outcome}__{target}__");
        if prefixes.insert(id, prefix.clone()).is_some() {
            return None;
        }
        for method in &implementation.methods {
            methods.insert(format!("{prefix}{method}"));
        }
    }

    let mut resolved = BTreeSet::new();
    let templates = spec
        .functions
        .iter()
        .filter(|function| conversion::collector_specialization(function))
        .map(|function| (function.name.as_str(), function))
        .collect::<BTreeMap<_, _>>();
    let mut callback_sites = BTreeMap::new();
    let mut audit_sites = BTreeMap::new();
    let functions = spec
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect::<BTreeMap<_, _>>();
    let audit_mode_for_push = |push: &str| {
        let (result, args) =
            crate::codegen::split_generic_type_token(&functions.get(push)?.return_type)?;
        let [_, error] = args.as_slice() else {
            return None;
        };
        (result == "Result").then(|| {
            i128::from(
                error == "CollectError" && !spec.sum_types.iter().any(|ty| ty.name == *error),
            )
        })
    };
    for function in &spec.functions {
        for expr in &function.exprs {
            let MirExprKindJson::Call { args, .. } = &expr.kind else {
                continue;
            };
            if expr.std_api_id != Some(try_collect) {
                continue;
            }
            let (push, finish, audit) = match args.as_slice() {
                [_, _, push, finish] => (*push, *finish, None),
                [_, _, push, finish, audit] => (*push, *finish, Some(*audit)),
                _ => return None,
            };
            if expr.dict_ref_ids.is_empty() && conversion::collector_specialization(function) {
                callback_sites
                    .entry(function.name.as_str())
                    .or_insert_with(Vec::new)
                    .extend([(push, "push"), (finish, "finish")]);
                if let Some(audit) = audit {
                    audit_sites
                        .entry(function.name.as_str())
                        .or_insert_with(Vec::new)
                        .push(audit);
                }
                continue;
            }
            let [id] = expr.dict_ref_ids.as_slice() else {
                return None;
            };
            let prefix = prefixes.get(id)?;
            for (operand, method) in [(push, "push"), (finish, "finish")] {
                let expected = format!("{prefix}{method}");
                let node = function.exprs.iter().find(|expr| expr.id == operand)?;
                let MirExprKindJson::Identifier { ident } = &node.kind else {
                    return None;
                };
                if ident.get("name").and_then(Value::as_str) != Some(expected.as_str())
                    || !methods.contains(&expected)
                    || !functions.contains_key(expected.as_str())
                {
                    return None;
                }
            }
            if let Some(audit) = audit {
                if collector_audit_literal(&function.exprs, audit)?
                    != audit_mode_for_push(&format!("{prefix}push"))?
                {
                    return None;
                }
            }
            resolved.insert(*id);
        }
    }

    let mut calls = StaticCollectorCalls::default();
    let mut forwarded = BTreeMap::<_, BTreeSet<_>>::new();
    let mut pending = VecDeque::new();
    for function in &spec.functions {
        for expr in &function.exprs {
            let MirExprKindJson::Call { callee, args, .. } = &expr.kind else {
                continue;
            };
            let Some(name) = mir_identifier(&function.exprs, *callee) else {
                continue;
            };
            let Some(template) = templates.get(name) else {
                continue;
            };
            if args.len() != template.params.len() {
                return None;
            }
            let operand = *args.last()?;
            let argument = match expr.dict_ref_ids.as_slice() {
                [id] => {
                    let prefix = prefixes.get(id)?;
                    let MirExprKindJson::Literal { value } =
                        &mir_node(&function.exprs, operand)?.kind
                    else {
                        return None;
                    };
                    if value.get("kind")?.as_str()? != "int" {
                        return None;
                    }
                    let tag = reml_mir::integer_literal_value(value.get("value")?)?;
                    pending.push_back((name, tag, prefix));
                    resolved.insert(*id);
                    CollectorArgument::Selected(tag)
                }
                [] if templates.contains_key(function.name.as_str())
                    && mir_identifier(&function.exprs, operand)
                        == Some(COLLECTOR_DICTIONARY_PARAMETER)
                    && function.params.last()?.name == COLLECTOR_DICTIONARY_PARAMETER =>
                {
                    forwarded
                        .entry(function.name.as_str())
                        .or_default()
                        .insert(name);
                    CollectorArgument::Forwarded
                }
                _ => return None,
            };
            calls
                .arguments
                .entry(function.name.clone())
                .or_default()
                .insert(expr.id, argument);
        }
    }

    // Compare the tag with the actual match arm in the function reached by the selected dictionary.
    let mut reached = BTreeMap::new();
    while let Some((name, tag, prefix)) = pending.pop_front() {
        if let Some(previous) = reached.insert((name, tag), prefix) {
            if previous != prefix {
                return None;
            }
            continue;
        }
        let mut selected = BTreeMap::new();
        let template = templates[name];
        let dictionary = &template.params.last()?.name;
        for &(lambda, method) in callback_sites.get(name).into_iter().flatten() {
            let expected = format!("{prefix}{method}");
            if !methods.contains(&expected)
                || !functions.contains_key(expected.as_str())
                || collector_arm(&template.exprs, lambda, tag, dictionary)? != expected
            {
                return None;
            }
            selected.insert(lambda, expected);
        }
        for &audit in audit_sites.get(name).into_iter().flatten() {
            let selected = collector_dispatch_result(&template.exprs, audit, tag, dictionary)?;
            if collector_audit_literal(&template.exprs, selected)?
                != audit_mode_for_push(&format!("{prefix}push"))?
            {
                return None;
            }
        }
        calls
            .callbacks
            .entry(name.into())
            .or_default()
            .insert(tag, selected);
        for &callee in forwarded.get(name).into_iter().flatten() {
            pending.push_back((callee, tag, prefix));
        }
    }
    (resolved.len() == prefixes.len()).then_some((methods, calls))
}

fn static_diagnostic_references(spec: &MirModuleSpec) -> Result<BTreeSet<usize>, String> {
    let path = "std.errors.diagnostic.from_error";
    let api = reml_api_ids::StdApiId::from_canonical_path(path);
    let identity = "stdlib::std.errors::IntoDiagnostic#std.errors::IntoDiagnostic@1";
    let implementation = "stdlib::std.errors::IntoDiagnostic<CollectError> for CollectError";
    let invalid =
        || "代替バックエンドでは CollectError の IntoDiagnostic witness が必要です".to_owned();
    let mut ids = BTreeSet::new();
    for function in &spec.functions {
        for expr in &function.exprs {
            let MirExprKindJson::Call { callee, args, .. } = &expr.kind else {
                continue;
            };
            if expr.std_api_id != Some(api) {
                continue;
            }
            let ([argument], [id]) = (args.as_slice(), expr.dict_ref_ids.as_slice()) else {
                return Err(invalid());
            };
            if mir_identifier(&function.exprs, *callee) != Some(path)
                || mir_node(&function.exprs, *callee).and_then(|node| node.std_api_id) != Some(api)
                || mir_node(&function.exprs, *argument).map(|node| node.ty.as_str())
                    != Some("CollectError")
                || expr.ty != "Diagnostic"
            {
                return Err(invalid());
            }
            let mut references = spec
                .dict_refs
                .iter()
                .filter(|reference| reference.id == Some(*id));
            let reference = references.next().ok_or_else(invalid)?;
            let witness = reference.witness.as_ref().ok_or_else(invalid)?;
            if references.next().is_some()
                || reference.impl_id.as_deref() != Some(implementation)
                || reference.ty.as_deref() != Some("CollectError")
                || !reference.requirements.is_empty()
                || witness.schema != "reml.trait-witness/1"
                || witness.trait_definition_package != "stdlib"
                || witness.trait_module_path != "std.errors"
                || witness.trait_declaration_name != "IntoDiagnostic"
                || witness.trait_declaration_id != "std.errors::IntoDiagnostic"
                || witness.trait_schema_version != 1
                || witness.trait_identity != identity
                || witness.impl_identity != implementation
                || witness.self_type != "CollectError"
                || witness.explicit_args != ["CollectError"]
                || !witness.substitution.is_empty()
                || !witness.nested_witnesses.is_empty()
                || !(witness.method_slots.is_empty()
                    && witness.const_slots.is_empty()
                    && witness.associated_type_slots.is_empty())
            {
                return Err(invalid());
            }
            ids.insert(*id);
        }
    }
    Ok(ids)
}

fn mir_node(exprs: &[MirExprJson], id: usize) -> Option<&MirExprJson> {
    exprs.iter().find(|expr| expr.id == id)
}

fn static_scoped_copy_references(spec: &MirModuleSpec) -> Result<BTreeSet<usize>, String> {
    let path = "std.io.stream.copy";
    let api = reml_api_ids::StdApiId::from_canonical_path(path);
    let invalid =
        || "代替バックエンドの copy には標準 Reader と Writer の witness が必要です".to_owned();
    let mut static_ids = BTreeSet::new();
    for function in &spec.functions {
        for expr in &function.exprs {
            let MirExprKindJson::Call {
                callee,
                args,
                extern_binding: None,
            } = &expr.kind
            else {
                continue;
            };
            if expr.std_api_id != Some(api) {
                continue;
            }
            if args.len() != 2
                || expr.dict_ref_ids.is_empty()
                || mir_identifier(&function.exprs, *callee) != Some(path)
                || mir_node(&function.exprs, *callee).and_then(|node| node.std_api_id) != Some(api)
            {
                return Err(invalid());
            }
            for (arg, (name, methods)) in args.iter().zip([
                ("Reader", ["read", "read_exact"]),
                ("Writer", ["write", "flush"]),
            ]) {
                if mir_node(&function.exprs, *arg).map(|node| node.ty.as_str()) != Some(name) {
                    return Err(invalid());
                }
                let mut references = spec.dict_refs.iter().filter(|reference| {
                    reference.ty.as_deref() == Some(name)
                        && reference
                            .id
                            .is_some_and(|id| expr.dict_ref_ids.contains(&id))
                });
                let reference = references.next().ok_or_else(invalid)?;
                let impl_id = format!("std.io.{name}.native_resource");
                let declaration_id = format!("std.io::{name}");
                let expected = reml_mir::MirTraitWitness {
                    schema: reml_analysis_model::TRAIT_WITNESS_SCHEMA.into(),
                    trait_definition_package: "stdlib".into(),
                    trait_module_path: "std.io".into(),
                    trait_declaration_name: name.into(),
                    trait_identity: format!("stdlib::{declaration_id}#{declaration_id}@1"),
                    trait_declaration_id: declaration_id,
                    trait_schema_version: 1,
                    impl_identity: impl_id.clone(),
                    self_type: name.into(),
                    explicit_args: Vec::new(),
                    substitution: Vec::new(),
                    method_slots: Vec::new(),
                    const_slots: Vec::new(),
                    associated_type_slots: Vec::new(),
                    nested_witnesses: Vec::new(),
                };
                let implementation = spec._impls.get(&impl_id).ok_or_else(invalid)?;
                if references.next().is_some()
                    || reference.impl_id.as_deref() != Some(impl_id.as_str())
                    || !reference.requirements.is_empty()
                    || reference.witness.as_ref() != Some(&expected)
                    || implementation.trait_name.as_deref() != Some(name)
                    || implementation.target.as_deref() != Some(name)
                    || implementation.methods != methods
                {
                    return Err(invalid());
                }
                static_ids.insert(reference.id.ok_or_else(invalid)?);
            }
        }
    }
    Ok(static_ids)
}

fn mir_identifier(exprs: &[MirExprJson], id: usize) -> Option<&str> {
    match &mir_node(exprs, id)?.kind {
        MirExprKindJson::Identifier { ident } => ident.get("name")?.as_str(),
        _ => None,
    }
}

fn collector_arm<'a>(
    exprs: &'a [MirExprJson],
    lambda: usize,
    tag: i128,
    dictionary: &str,
) -> Option<&'a str> {
    let MirExprKindJson::Lambda {
        params,
        body,
        captures,
    } = &mir_node(exprs, lambda)?.kind
    else {
        return None;
    };
    let [capture] = captures.as_slice() else {
        return None;
    };
    if capture.name != dictionary {
        return None;
    }
    let chosen = collector_dispatch_result(exprs, *body, tag, dictionary)?;
    let MirExprKindJson::Call {
        callee,
        args,
        extern_binding: None,
    } = &mir_node(exprs, chosen)?.kind
    else {
        return None;
    };
    if args.len() != params.len()
        || !args
            .iter()
            .zip(params)
            .all(|(arg, param)| mir_identifier(exprs, *arg) == Some(&param.name))
    {
        return None;
    }
    mir_identifier(exprs, *callee)
}

fn collector_audit_literal(exprs: &[MirExprJson], id: usize) -> Option<i128> {
    let MirExprKindJson::Literal { value } = &mir_node(exprs, id)?.kind else {
        return None;
    };
    if value.get("kind")?.as_str()? != "int" {
        return None;
    }
    reml_mir::integer_literal_value(value.get("value")?)
}

fn collector_dispatch_result(
    exprs: &[MirExprJson],
    id: usize,
    tag: i128,
    dictionary: &str,
) -> Option<usize> {
    use reml_mir::{MirPatternKind, MirScalarLiteral, MirTaggedPatternKind};
    let MirExprKindJson::Match { target, arms, .. } = &mir_node(exprs, id)?.kind else {
        return None;
    };
    if mir_identifier(exprs, *target)? != dictionary {
        return None;
    }
    let mut chosen = None;
    let mut tags = BTreeSet::new();
    for arm in arms {
        let MirPatternKind::Tagged(MirTaggedPatternKind::Literal {
            value: MirScalarLiteral::Int { value, .. },
        }) = &arm.pattern.kind
        else {
            return None;
        };
        if arm.guard.is_some() || arm.alias.is_some() || !tags.insert(*value) {
            return None;
        }
        if *value == tag {
            chosen = Some(arm.body);
        }
    }
    chosen
}

pub fn load_native_aot_module(
    path: &Path,
    target: crate::target_machine::Triple,
) -> Result<NativeAotModule, String> {
    let spec = MirModuleSpec::from_file(path).map_err(|error| error.to_string())?;
    if !spec.c_structs.is_empty() {
        return Err("backend.mir.c_struct.backend_unsupported: C 構造体のネイティブ実行には LLVM を指定してください".into());
    }
    validate_buffer_io_native_boundary(&spec, None).map_err(|error| error.to_string())?;
    let mut diagnostics = Vec::new();
    for function in &spec.functions {
        semantic_diagnostics::collect_capability_requirements(
            &function.name,
            &function.attributes,
            &function.capability_requirements,
            &mut diagnostics,
        );
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics.join("\n"));
    }
    let externs = native_aot_externs(&spec, target)?;
    if !spec.plugin_bootstrap.is_empty()
        || !spec.impl_registry_duplicates.is_empty()
        || !spec.impl_registry_unresolved.is_empty()
        || !spec.runtime_symbols.is_empty()
        || !spec.metadata.is_empty()
    {
        return Err("モジュールの ABI・効果または拡張メタデータが未対応です".into());
    }
    let unsupported_effect = spec
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .chain(
            spec.active_patterns
                .iter()
                .flat_map(|pattern| &pattern.executable.exprs),
        )
        .find(|expr| {
            matches!(
                expr.kind,
                MirExprKindJson::PerformCall { .. }
                    | MirExprKindJson::Handle { .. }
                    | MirExprKindJson::Resume { .. }
            )
        });
    if let Some(expr) = unsupported_effect {
        return Err(format!(
            "効果操作・ハンドラは未対応です (MIR ノード {})",
            expr.id
        ));
    }
    let mut standard_witness_ids = static_diagnostic_references(&spec)?;
    standard_witness_ids.extend(static_scoped_copy_references(&spec)?);
    let (native_io_methods, native_io_witness_ids) = native_io_calls(&spec)?;
    standard_witness_ids.extend(native_io_witness_ids);
    let (static_collector_methods, static_collector_calls) =
        static_try_collect_methods(&spec, &standard_witness_ids)
            .ok_or("代替バックエンドでは解決済みの try_collect witness が必要です")?;
    let static_ids = spec
        .dict_refs
        .iter()
        .filter_map(|reference| reference.id)
        .collect::<BTreeSet<_>>();
    use reml_mir::{
        active_pattern_symbol, MirActivePatternKind, MirActiveReturnCarrier, MirAllocationSummary,
    };
    let mut functions = spec.functions;
    // A validated static witness is handled by the runtime entry point or as an ordinary function value.
    for function in &mut functions {
        function.dict_ref_ids.retain(|id| !static_ids.contains(id));
        for expr in &mut function.exprs {
            expr.dict_ref_ids.retain(|id| !static_ids.contains(id));
        }
    }
    let mut active_kinds = BTreeMap::new();
    for active in spec.active_patterns {
        let executable = active.executable;
        let name = active_pattern_symbol(&executable.name);
        let expected_carrier = match active.kind {
            MirActivePatternKind::Partial => MirActiveReturnCarrier::OptionLike,
            MirActivePatternKind::Total => MirActiveReturnCarrier::Value,
        };
        if executable.params.len() != 1
            || active.return_carrier != expected_carrier
            || active.has_miss_path != (active.kind == MirActivePatternKind::Partial)
            || active_kinds.insert(name.clone(), active.kind).is_some()
        {
            return Err(format!(
                "アクティブパターン {} の呼び出し契約が不正です",
                executable.name
            ));
        }
        let return_type = executable
            .exprs
            .iter()
            .find(|expr| expr.id == executable.body)
            .ok_or_else(|| format!("アクティブパターン {} の本体がありません", executable.name))?
            .ty
            .clone();
        functions.push(MirFunctionEnvelope {
            definition: None,
            name,
            is_public: false,
            span: executable.span,
            attributes: Vec::new(),
            allocation_summary_schema: None,
            allocation_summary: MirAllocationSummary::Unknown,
            allocation_evidence: Vec::new(),
            allocation_body_sha256: None,
            capability_requirements: Vec::new(),
            declared_effects: Vec::new(),
            effects: None,
            effect_details: None,
            call_effects: None,
            params: executable.params,
            generic_layout_params: Vec::new(),
            varargs: false,
            return_type,
            is_async: false,
            is_unsafe: false,
            body: executable.body,
            exprs: executable.exprs,
            dict_ref_ids: executable.dict_ref_ids,
        });
    }
    let constructor_tags = if spec.sum_types.is_empty() {
        BTreeMap::new()
    } else {
        let functions = functions
            .iter()
            .cloned()
            .map(|function| conversion::function_envelope_into_mir(function, &[], &[]))
            .collect::<Vec<_>>();
        crate::codegen::native_constructor_tags(&functions, &spec.sum_types)
    };
    Ok(NativeAotModule {
        functions,
        externs,
        module_bindings: spec.module_bindings,
        active_kinds,
        sum_types: spec.sum_types,
        constructor_tags,
        static_collector_methods,
        static_collector_calls,
        native_io_methods,
    })
}

/// Generates the W3 diff snapshot.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::generate_w3_snapshot;
///
/// let snapshot = generate_w3_snapshot();
/// assert_eq!(snapshot.module_name, "reml_backend_module");
/// ```
///
/// # Notes
///
/// - The caller owns the returned snapshot.
/// - The returned snapshot holds no references and has no borrowed lifetime constraints.
/// - It is immutable through shared references and can be shared safely between threads.
pub fn generate_w3_snapshot() -> BackendDiffSnapshot {
    snapshot_generation::generate_w3_snapshot()
}

#[cfg(test)]
mod tests;
