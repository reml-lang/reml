//! Type inference diagnostics and their constructors.
//! Constructs the code, message, span, and notes. The caller determines diagnostic order.
use crate::diagnostic::{ExpectedToken, ExpectedTokenCollector, ExpectedTokensSummary};
use crate::effects::diagnostics::CapabilityMismatch;
use crate::span::Span;
use crate::typeck::env::StageRequirement;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
mod aggregation;
pub(super) use aggregation::{
    compress_typecheck_violations, suppress_causally_derived_type_mismatches,
};
mod common;
mod effects;
pub(in crate::typeck::driver) use effects::EffectLimitSite;
mod native;
mod patterns;
mod traits;
mod types;
mod values;

/// Summary of the tokens expected in a top-level declaration.
static TOP_LEVEL_DECLARATION_SUMMARY: Lazy<ExpectedTokensSummary> = Lazy::new(|| {
    let mut collector = ExpectedTokenCollector::new();
    collector.extend([
        ExpectedToken::keyword("effect"),
        ExpectedToken::keyword("extern"),
        ExpectedToken::keyword("fn"),
        ExpectedToken::keyword("handler"),
        ExpectedToken::keyword("impl"),
        ExpectedToken::keyword("let"),
        ExpectedToken::keyword("pub"),
        ExpectedToken::keyword("trait"),
        ExpectedToken::keyword("type"),
        ExpectedToken::keyword("var"),
    ]);
    collector.push_token("@");
    collector.push(ExpectedToken::eof());
    collector.summarize()
});

/// Returns the expected-token summary for a top-level declaration.
pub(in crate::typeck::driver) fn top_level_declaration_summary() -> ExpectedTokensSummary {
    TOP_LEVEL_DECLARATION_SUMMARY.clone()
}

/// A diagnostic code. The alias keeps the derived `Deserialize` from borrowing it from the input.
pub type DiagnosticCode = &'static str;

/// Restores a diagnostic code. The set of codes is fixed, so each is allocated at most once.
fn deserialize_code<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<&'static str, D::Error> {
    static CODES: Lazy<std::sync::Mutex<std::collections::HashSet<&'static str>>> =
        Lazy::new(Default::default);
    let code = String::deserialize(deserializer)?;
    let mut codes = CODES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = codes.get(code.as_str()) {
        return Ok(known);
    }
    let code: &'static str = Box::leak(code.into_boxed_str());
    codes.insert(code);
    Ok(code)
}

/// A violation detected during type inference.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TypecheckViolation {
    pub kind: TypecheckViolationKind,
    #[serde(deserialize_with = "deserialize_code")]
    pub code: DiagnosticCode,
    pub message: String,
    pub span: Option<Span>,
    pub notes: Vec<ViolationNote>,
    pub capability: Option<String>,
    pub function: Option<String>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(in crate::typeck::driver) expected: Option<ExpectedTokensSummary>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub recover: Option<TypecheckRecoverHint>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub iterator_stage: Option<IteratorStageViolationInfo>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub capability_mismatch: Option<CapabilityMismatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_missing_variants: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_missing_ranges: Option<Vec<PatternRangeInfo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_range: Option<PatternRangeInfo>,
}

/// Details of a pattern range.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PatternRangeInfo {
    pub start: String,
    pub end: String,
    pub inclusive: bool,
}

/// Hint for error recovery.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TypecheckRecoverHint {
    pub mode: Option<String>,
    pub action: Option<String>,
    pub sync: Option<String>,
    pub context: Option<String>,
}

/// Category of type inference violation.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum TypecheckViolationKind {
    UnsupportedUnionType,
    ConditionLiteralBool,
    AstUnavailable,
    ReturnConflict,
    PropagateOperandInvalid,
    PropagateOutsideBoundary,
    PropagateReturnContainerIncompatible,
    PropagateErrorTypeIncompatible,
    UnicodeShadowing,
    ExperimentalEffectsFeatureRequired,
    ResidualLeak,
    MustUseUnused,
    PropagationLint,
    SafetyContractViolation,
    SafetyAttributeUnsupported,
    ExpectInRelease,
    TestContractViolation,
    TestLint,
    DeprecatedStdlibField,
    DeprecatedAlias,
    EffectMetadataInvalid,
    HandlesUnknownEffect,
    HandlesContractMismatch,
    HandlerUnknownEffect,
    HandlerOperationMissing,
    HandlerOperationUnknown,
    HandlerOperationSignatureMismatch,
    HandlerResumeTypeMismatch,
    HandlerResumeInReturn,
    HandlerReturnInClause,
    HandlerResumeAlreadyUsed,
    InvalidYieldContext,
    ActivePatternReturnContract,
    ActivePatternEffectViolation,
    ActivePatternNameConflict,
    PatternExhaustivenessMissing,
    PatternUnreachableArm,
    PatternVariantBinding,
    PatternBindingDuplicate,
    PatternAlternativeBinding,
    PatternConstructorOwnerRequired,
    PatternTupleArityMismatch,
    PatternRegexInvalidSyntax,
    PatternRegexTooLarge,
    PatternRegexUnsupportedFeature,
    PatternRegexUnsupportedTarget,
    PatternRangeTypeMismatch,
    PatternRangeBoundInverted,
    PatternSliceTypeMismatch,
    PatternSliceMultipleRest,
    StageMismatch,
    IteratorStageMismatch,
    ValueRestriction,
    ImmutableAssignment,
    ImportedNameRebinding,
    CastInvalidTarget,
    CastUnsupportedConversion,
    StringInterpolationNotStringifiable,
    FormatLiteralRequired,
    FormatInvalidPlaceholder,
    FormatArgumentCountMismatch,
    FormatUnsupportedSpecifier,
    FormatTypeMismatch,
    RecursionInfinite,
    PurityViolation,
    FunctionDuplicate,
    ImplDuplicate,
    ImplOverlap,
    ImplUnconstrainedGeneric,
    ImplOrphan,
    InherentImplOwnerNotLocal,
    TraitUnknown,
    TraitGenericArityMismatch,
    TraitImplMethodMissing,
    TraitImplMethodExtra,
    TraitImplMethodDuplicate,
    TraitImplSignatureMismatch,
    TraitImplAssociatedConst,
    TraitSupertrait,
    TraitAssociatedType,
    TraitObligationMissing,
    TraitDictionaryUnavailable,
    TraitObligationAmbiguous,
    TraitImplMissing,
    TraitImplAmbiguous,
    TraitSolverFailure,
    TraitMethodMissing,
    TraitMethodAmbiguous,
    ParseRecoverBranch,
    IteratorExpected,
    ControlFlowUnreachable,
    LoopControl,
    DeferControlEscape,
    OpBuilderLevelConflict,
    OpBuilderFixityMissing,
    ExecutionGraphContractViolation,
    UniqueOwnedUseAfterMove,
    ScopedIoBorrowEscape,
    IntrinsicMissingEffect,
    IntrinsicInvalidType,
    FfiContractSymbolMissing,
    FfiContractUnsupportedAbi,
    FfiContractPrivateRepresentation,
    FfiContractSequenceLayoutRequired,
    FfiCallBoundary,
    VarargsInvalidAbi,
    VarargsMissingFixedParam,
    UnsafeInPureContext,
    UnsafeCallRequired,
    IoMissingEffect,
    IoBlockingMissingEffect,
    NativeAsmMissingEffect,
    NativeAsmMissingCfg,
    NativeAsmUnstableAnnotationMissing,
    NativeAsmInvalid,
    NativeLlvmIrMissingEffect,
    NativeLlvmIrMissingCfg,
    NativeLlvmIrUnstableAnnotationMissing,
    NativeLlvmIrInvalidType,
    NativeUnstableAnnotationInvalid,
    NativeTargetCfgInvalid,
    NativeTargetCfgUnsupported,
    NativeCapabilityDenied,
    NativeUnsafeRequired,
    LambdaCaptureUnsupported,
    LambdaCaptureMutUnsupported,
    NamedArgDuplicate,
    NamedArgUnknown,
    NamedArgIndirect,
    DefaultArgumentCycle,
    RecUnresolvedIdent,
    ValueUnresolvedIdent,
    CfgExcludedName,
    CapabilityAttribute,
    ModuleItemUnresolved,
    ModuleInitializationCycle,
    TypeUnresolvedIdent,
    TypeGenericArityMismatch,
    TypeAliasCycle,
    TypeAliasExpansionLimit,
    ConstructorArityMismatch,
    TypeMismatch,
}

/// Details of an iterator stage violation.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct IteratorStageViolationInfo {
    pub required: StageRequirement,
    pub actual: StageRequirement,
    pub capability: Option<String>,
    pub kind: String,
    pub source: String,
}

/// A note attached to a violation.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ViolationNote {
    pub label: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_module: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trait_requirement: Option<TraitRequirementDiagnosticInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trait_candidates: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trait_cause: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic_extension: Option<(String, serde_json::Value)>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TraitRequirementDiagnosticInfo {
    pub schema_version: u16,
    pub trait_module: String,
    pub trait_name: String,
    pub trait_arguments: Vec<String>,
    pub target: String,
}

impl ViolationNote {
    /// Creates a note without a label.
    pub(in crate::typeck::driver) fn plain(message: impl Into<String>) -> Self {
        Self {
            label: None,
            message: message.into(),
            span: None,
            source_module: None,
            trait_requirement: None,
            trait_candidates: None,
            trait_cause: None,
            diagnostic_extension: None,
        }
    }

    pub(in crate::typeck::driver) fn with_extension(
        message: impl Into<String>,
        key: impl Into<String>,
        value: serde_json::Value,
    ) -> Self {
        let mut note = Self::plain(message);
        note.diagnostic_extension = Some((key.into(), value));
        note
    }

    /// Creates a labeled note.
    #[allow(dead_code)]
    pub(in crate::typeck::driver) fn labeled(
        label: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        let mut note = Self::plain(message);
        note.label = Some(label.into());
        note
    }

    pub(in crate::typeck::driver) fn trait_context(
        message: impl Into<String>,
        trait_name: &str,
        target: &str,
        candidates: Vec<String>,
        cause: &str,
    ) -> Self {
        Self {
            label: Some("trait.contract".to_string()),
            message: message.into(),
            span: None,
            source_module: None,
            trait_requirement: Some(TraitRequirementDiagnosticInfo {
                schema_version: 1,
                trait_module: "<current>".to_string(),
                trait_name: trait_name.to_string(),
                trait_arguments: vec![target.to_string()],
                target: target.to_string(),
            }),
            trait_candidates: Some(candidates),
            trait_cause: Some(cause.to_string()),
            diagnostic_extension: None,
        }
    }
}

pub(in crate::typeck::driver) fn test_contract_violation(
    code: &'static str,
    message: String,
    span: Span,
) -> TypecheckViolation {
    TypecheckViolation {
        kind: TypecheckViolationKind::TestContractViolation,
        code,
        message,
        span: Some(span),
        notes: Vec::new(),
        capability: None,
        function: None,
        expected: None,
        recover: None,
        iterator_stage: None,
        capability_mismatch: None,
        pattern_missing_variants: None,
        pattern_missing_ranges: None,
        pattern_range: None,
    }
}

pub(in crate::typeck::driver) fn test_lint(
    code: &'static str,
    message: String,
    span: Span,
) -> TypecheckViolation {
    let mut violation = test_contract_violation(code, message, span);
    violation.kind = TypecheckViolationKind::TestLint;
    violation
}
