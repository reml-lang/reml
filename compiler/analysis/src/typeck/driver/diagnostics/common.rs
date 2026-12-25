//! Common diagnostic classification and accessors.
use super::{TypecheckRecoverHint, TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::diagnostic::ExpectedTokensSummary;
use crate::span::Span;

impl TypecheckViolation {
    /// Returns whether this is a warning that permits publication.
    pub(in crate::typeck::driver) fn is_warning(&self) -> bool {
        matches!(
            self.kind,
            TypecheckViolationKind::MustAwaitUnused
                | TypecheckViolationKind::MustUseUnused
                | TypecheckViolationKind::PropagationLint
                | TypecheckViolationKind::PatternVariantBinding
                | TypecheckViolationKind::ExpectInRelease
                | TypecheckViolationKind::TestLint
                | TypecheckViolationKind::DeprecatedStdlibField
                | TypecheckViolationKind::DeprecatedAlias
        )
    }

    /// Reports a resolved compatibility name and its canonical target.
    pub(in crate::typeck::driver) fn deprecated_alias(
        span: Span,
        old: &str,
        canonical: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::DeprecatedAlias,
            code: "api.deprecated_alias",
            message: format!("互換表記 `{old}` は非推奨です。正準名は `{canonical}` です。"),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                format!("正準名 `{canonical}` を使用してください。"),
                "stdlib.migration",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "deprecated": old,
                    "replacement": canonical,
                }),
            )],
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

    /// Warns when a time-limited compatibility alias for a standard library record field is used.
    pub(in crate::typeck::driver) fn deprecated_stdlib_field(
        span: Span,
        owner: &str,
        old: &str,
        replacement: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::DeprecatedStdlibField,
            code: "stdlib.field.deprecated",
            message: format!("`{owner}.{old}` は非推奨です"),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                format!("`{replacement}`へ置換してください。互換aliasはM4で削除予定です。"),
                "stdlib.migration",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "owner": owner,
                    "deprecated": old,
                    "replacement": replacement,
                    "removal_gate": "M4-major-review",
                }),
            )],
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

    /// Builds a diagnostic for a missing AST.
    pub(in crate::typeck::driver) fn ast_unavailable() -> Self {
        Self {
            kind: TypecheckViolationKind::AstUnavailable,
            code: "typeck.aborted.ast_unavailable",
            message: "AST 生成に失敗したため型推論を実行できませんでした".to_string(),
            span: None,
            notes: vec![ViolationNote::plain(
                "パーサ診断を確認し、構文エラーを解消したうえで再実行してください",
            )],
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

    /// Returns the violation's domain label.
    pub fn domain(&self) -> &'static str {
        match self.kind {
            TypecheckViolationKind::ConditionLiteralBool
            | TypecheckViolationKind::AstUnavailable
            | TypecheckViolationKind::ReturnConflict
            | TypecheckViolationKind::PropagateOperandInvalid
            | TypecheckViolationKind::PropagateOutsideBoundary
            | TypecheckViolationKind::PropagateReturnContainerIncompatible
            | TypecheckViolationKind::PropagateErrorTypeIncompatible
            | TypecheckViolationKind::UnicodeShadowing
            | TypecheckViolationKind::ActivePatternReturnContract
            | TypecheckViolationKind::ActivePatternNameConflict
            | TypecheckViolationKind::PatternBindingDuplicate
            | TypecheckViolationKind::PatternAlternativeBinding
            | TypecheckViolationKind::PatternTupleArityMismatch
            | TypecheckViolationKind::PatternRegexUnsupportedTarget
            | TypecheckViolationKind::PatternSliceTypeMismatch
            | TypecheckViolationKind::PatternSliceMultipleRest
            | TypecheckViolationKind::ValueRestriction
            | TypecheckViolationKind::ImmutableAssignment
            | TypecheckViolationKind::ImportedNameRebinding
            | TypecheckViolationKind::CastInvalidTarget
            | TypecheckViolationKind::CastUnsupportedConversion
            | TypecheckViolationKind::FunctionDuplicate
            | TypecheckViolationKind::ImplDuplicate
            | TypecheckViolationKind::ImplOverlap
            | TypecheckViolationKind::ImplUnconstrainedGeneric
            | TypecheckViolationKind::ImplOrphan
            | TypecheckViolationKind::InherentImplOwnerNotLocal
            | TypecheckViolationKind::TraitUnknown
            | TypecheckViolationKind::TraitGenericArityMismatch
            | TypecheckViolationKind::TraitImplMethodMissing
            | TypecheckViolationKind::TraitImplMethodExtra
            | TypecheckViolationKind::TraitImplMethodDuplicate
            | TypecheckViolationKind::TraitImplSignatureMismatch
            | TypecheckViolationKind::TraitImplAssociatedConst
            | TypecheckViolationKind::TraitSupertrait
            | TypecheckViolationKind::TraitAssociatedType
            | TypecheckViolationKind::TraitObligationMissing
            | TypecheckViolationKind::TraitDictionaryUnavailable
            | TypecheckViolationKind::TraitObligationAmbiguous
            | TypecheckViolationKind::TraitImplMissing
            | TypecheckViolationKind::TraitImplAmbiguous
            | TypecheckViolationKind::TraitSolverFailure
            | TypecheckViolationKind::TraitMethodMissing
            | TypecheckViolationKind::TraitMethodAmbiguous
            | TypecheckViolationKind::IteratorExpected
            | TypecheckViolationKind::ControlFlowUnreachable
            | TypecheckViolationKind::LoopControl
            | TypecheckViolationKind::DeferControlEscape
            | TypecheckViolationKind::IntrinsicInvalidType
            | TypecheckViolationKind::NativeInlineAsmInvalidType
            | TypecheckViolationKind::NativeInlineAsmOutputInvalid
            | TypecheckViolationKind::NativeLlvmIrInvalidType
            | TypecheckViolationKind::NativeTargetCfgInvalid
            | TypecheckViolationKind::NativeTargetCfgUnsupported
            | TypecheckViolationKind::FfiContractSymbolMissing
            | TypecheckViolationKind::FfiContractUnsupportedAbi
            | TypecheckViolationKind::FfiContractPrivateRepresentation
            | TypecheckViolationKind::FfiContractSequenceLayoutRequired
            | TypecheckViolationKind::FfiCallBoundary
            | TypecheckViolationKind::VarargsInvalidAbi
            | TypecheckViolationKind::VarargsMissingFixedParam
            | TypecheckViolationKind::RecursionInfinite
            | TypecheckViolationKind::LambdaCaptureUnsupported
            | TypecheckViolationKind::LambdaCaptureMutUnsupported
            | TypecheckViolationKind::NamedArgDuplicate
            | TypecheckViolationKind::NamedArgUnknown
            | TypecheckViolationKind::NamedArgIndirect
            | TypecheckViolationKind::DefaultArgumentCycle
            | TypecheckViolationKind::RecUnresolvedIdent
            | TypecheckViolationKind::ValueUnresolvedIdent
            | TypecheckViolationKind::CfgExcludedName
            | TypecheckViolationKind::ModuleItemUnresolved
            | TypecheckViolationKind::ModuleInitializationCycle
            | TypecheckViolationKind::TypeUnresolvedIdent
            | TypecheckViolationKind::TypeGenericArityMismatch
            | TypecheckViolationKind::UnsupportedUnionType
            | TypecheckViolationKind::StringInterpolationNotStringifiable
            | TypecheckViolationKind::FormatLiteralRequired
            | TypecheckViolationKind::FormatInvalidPlaceholder
            | TypecheckViolationKind::FormatArgumentCountMismatch
            | TypecheckViolationKind::FormatUnsupportedSpecifier
            | TypecheckViolationKind::FormatTypeMismatch
            | TypecheckViolationKind::TypeAliasCycle
            | TypecheckViolationKind::TypeAliasExpansionLimit
            | TypecheckViolationKind::ConstructorArityMismatch
            | TypecheckViolationKind::DeprecatedStdlibField
            | TypecheckViolationKind::DeprecatedAlias
            | TypecheckViolationKind::TypeMismatch => "type",
            TypecheckViolationKind::ExperimentalEffectsFeatureRequired
            | TypecheckViolationKind::ResidualLeak
            | TypecheckViolationKind::StageMismatch
            | TypecheckViolationKind::CapabilityAttribute
            | TypecheckViolationKind::IteratorStageMismatch
            | TypecheckViolationKind::PurityViolation
            | TypecheckViolationKind::MustAwaitUnused
            | TypecheckViolationKind::MustUseUnused
            | TypecheckViolationKind::PropagationLint
            | TypecheckViolationKind::SafetyContractViolation
            | TypecheckViolationKind::SafetyAttributeUnsupported
            | TypecheckViolationKind::ExpectInRelease
            | TypecheckViolationKind::EffectMetadataInvalid
            | TypecheckViolationKind::HandlesUnknownEffect
            | TypecheckViolationKind::HandlesContractMismatch
            | TypecheckViolationKind::HandlerUnknownEffect
            | TypecheckViolationKind::HandlerOperationMissing
            | TypecheckViolationKind::HandlerOperationUnknown
            | TypecheckViolationKind::HandlerOperationSignatureMismatch
            | TypecheckViolationKind::HandlerResumeTypeMismatch
            | TypecheckViolationKind::HandlerResumeInReturn
            | TypecheckViolationKind::HandlerResumeAlreadyUsed
            | TypecheckViolationKind::InvalidYieldContext
            | TypecheckViolationKind::ActivePatternEffectViolation
            | TypecheckViolationKind::IntrinsicMissingEffect
            | TypecheckViolationKind::NativeInlineAsmMissingEffect
            | TypecheckViolationKind::NativeInlineAsmMissingCfg
            | TypecheckViolationKind::NativeInlineAsmUnstableAnnotationMissing
            | TypecheckViolationKind::NativeLlvmIrMissingEffect
            | TypecheckViolationKind::NativeLlvmIrMissingCfg
            | TypecheckViolationKind::NativeLlvmIrUnstableAnnotationMissing
            | TypecheckViolationKind::NativeUnstableAnnotationInvalid
            | TypecheckViolationKind::NativeCapabilityDenied
            | TypecheckViolationKind::NativeUnsafeRequired
            | TypecheckViolationKind::ExecutionGraphContractViolation
            | TypecheckViolationKind::UnsafeInPureContext
            | TypecheckViolationKind::UnsafeCallRequired
            | TypecheckViolationKind::AuditMissingEffect
            | TypecheckViolationKind::IoMissingEffect
            | TypecheckViolationKind::IoBlockingMissingEffect => "effects",
            TypecheckViolationKind::ParseRecoverBranch
            | TypecheckViolationKind::PatternExhaustivenessMissing
            | TypecheckViolationKind::PatternUnreachableArm
            | TypecheckViolationKind::PatternVariantBinding
            | TypecheckViolationKind::PatternConstructorOwnerRequired
            | TypecheckViolationKind::PatternRangeTypeMismatch
            | TypecheckViolationKind::PatternRangeBoundInverted
            | TypecheckViolationKind::OpBuilderLevelConflict
            | TypecheckViolationKind::OpBuilderFixityMissing => "parser",
            TypecheckViolationKind::UniqueOwnedUseAfterMove
            | TypecheckViolationKind::ScopedIoBorrowEscape => "ownership",
            TypecheckViolationKind::RuntimeBridgeStageMismatch => "runtime",
            TypecheckViolationKind::TestContractViolation => "typecheck",
            TypecheckViolationKind::TestLint => "typecheck",
        }
    }

    /// Returns a copy with an expected-token summary.
    pub(in crate::typeck::driver) fn with_expected_summary(
        mut self,
        summary: ExpectedTokensSummary,
    ) -> Self {
        self.expected = Some(summary);
        self
    }

    /// Returns the expected-token summary for recovery.
    pub fn expected_summary(&self) -> Option<&ExpectedTokensSummary> {
        self.expected.as_ref()
    }

    /// Returns the recovery hint.
    pub fn recover_hint(&self) -> Option<&TypecheckRecoverHint> {
        self.recover.as_ref()
    }
}
