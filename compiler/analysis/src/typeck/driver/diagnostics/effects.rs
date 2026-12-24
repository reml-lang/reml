//! Diagnostics for effects and capability boundaries.
use super::top_level_declaration_summary;
use super::{
    IteratorStageViolationInfo, TypecheckViolation, TypecheckViolationKind, ViolationNote,
};
use crate::effects::diagnostics::CapabilityMismatch;
use crate::span::Span;
use crate::typeck::constraint::iterator;
use crate::typeck::env::StageRequirement;
use crate::typeck::types::Type;
use serde::Serialize;

#[derive(Serialize)]
pub(in crate::typeck::driver) struct EffectLimitSite<'a> {
    pub span: Span,
    pub required: Vec<&'a str>,
    pub excess: Vec<&'a str>,
}

impl EffectLimitSite<'_> {
    fn message(&self) -> String {
        let required = self.required.join(", ");
        let excess = self.excess.join(", ");
        format!("この処理に必要な効果 `!{{{required}}}` は上限を超えています（超過 `{excess}`）。")
    }
}

impl TypecheckViolation {
    /// 明示した効果集合を本体または呼び出し先の効果が超えた箇所を示す。
    pub(in crate::typeck::driver) fn effect_annotation_exceeded(
        annotation: Span,
        owner: &str,
        declared: &[String],
        first: &EffectLimitSite<'_>,
        other: &[EffectLimitSite<'_>],
    ) -> Self {
        let bound = declared.join(", ");
        let required = first.required.join(", ");
        let excess = first.excess.join(", ");
        let mut violation = Self::effect_contract(
            first.span,
            owner,
            "effects.contract.mismatch",
            format!(
                "関数 `{owner}` のこの処理に必要な効果 `!{{{required}}}` は注釈 `!{{{bound}}}` の上限を超えています（超過 `{excess}`）。"
            ),
        );
        let sites = std::iter::once(first).chain(other).collect::<Vec<_>>();
        let mut note = ViolationNote::with_extension(
            format!("この効果注釈で上限 `!{{{bound}}}` を宣言しています。"),
            "effects.contract.limit",
            serde_json::json!({ "declared_upper_bound": declared, "annotation": annotation, "sites": sites }),
        );
        note.span = Some(annotation);
        violation.notes.push(note);
        violation.notes.extend(other.iter().map(|site| {
            let mut note = ViolationNote::plain(site.message());
            note.span = Some(site.span);
            note
        }));
        violation.notes.push(ViolationNote::plain(
            "上限を広げるか、上限を超える効果が発生する処理を変更してください。".to_string(),
        ));
        violation
    }
    /// `effect {タグ}` で指定した上限を、その中の処理が超えた場合の診断。
    pub(in crate::typeck::driver) fn effect_limit_exceeded(
        limit: Span,
        owner: &str,
        declared: &[String],
        first: &EffectLimitSite<'_>,
        other: &[EffectLimitSite<'_>],
    ) -> Self {
        let bound = declared.join(", ");
        let required = first.required.join(", ");
        let excess = first.excess.join(", ");
        let mut violation = Self::effect_contract(
            first.span,
            owner,
            "effects.contract.mismatch",
            format!(
                "この処理に必要な効果 `!{{{required}}}` は `effect {{{bound}}}` の上限を超えています（超過 `{excess}`）。"
            ),
        );
        let sites = std::iter::once(first).chain(other).collect::<Vec<_>>();
        let mut note = ViolationNote::with_extension(
            format!("ここで上限 `effect {{{bound}}}` を指定しています。"),
            "effects.contract.limit",
            serde_json::json!({ "declared_upper_bound": declared, "annotation": limit, "sites": sites }),
        );
        note.span = Some(limit);
        violation.notes.push(note);
        violation.notes.extend(other.iter().map(|site| {
            let mut note = ViolationNote::plain(site.message());
            note.span = Some(site.span);
            note
        }));
        violation.notes.push(ViolationNote::plain(
            "上限を広げるか、超える効果が発生する処理を範囲の外へ移してください。".to_string(),
        ));
        violation
    }
    /// Builds a diagnostic for an unhandled residual effect.
    pub(in crate::typeck::driver) fn residual_leak(
        span: Option<Span>,
        capability: Option<String>,
    ) -> Self {
        let note_message = capability
            .as_ref()
            .map(|cap| format!("`{cap}` のハンドラが宣言されていません"))
            .unwrap_or_else(|| "宣言された効果集合が残余集合を包含していません".to_string());
        Self {
            kind: TypecheckViolationKind::ResidualLeak,
            code: "effects.contract.residual_leak",
            message: "残余効果が閉じていません".to_string(),
            span,
            notes: vec![ViolationNote::plain(note_message)],
            capability,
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

    /// Builds a diagnostic for discarding an unawaited Future or Task.
    pub(in crate::typeck::driver) fn must_await_unused(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let note_message = function
            .as_ref()
            .map(|name| format!("`{name}` の戻り値は await してください。"))
            .unwrap_or_else(|| "Future/Task の戻り値は await してください。".to_string());
        Self {
            kind: TypecheckViolationKind::MustAwaitUnused,
            code: "effects.contract.must_await",
            message: "未 await の Future/Task が破棄されました".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(note_message)],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for discarding a value subject to a type or function's `@must_use` contract.
    pub(in crate::typeck::driver) fn must_use_unused(
        span: Span,
        owner: Option<String>,
        ty: &str,
    ) -> Self {
        let mut notes = vec![ViolationNote::plain(
            "値を使用するか、意図的に破棄する場合は `let _ = expr` と書いてください。",
        )];
        if let Some(function) = &owner {
            notes.push(ViolationNote::plain(format!(
                "関数 `{function}` に `@must_use` が付いています。"
            )));
        }
        if !ty.trim().is_empty() {
            notes.push(ViolationNote::plain(format!("破棄された値の型: `{ty}`")));
        }
        Self {
            kind: TypecheckViolationKind::MustUseUnused,
            code: "effects.contract.must_use",
            message: "使用が必要な戻り値が暗黙に破棄されました".to_string(),
            span: Some(span),
            notes,
            capability: None,
            function: owner,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an effect forbidden by a safety attribute or a callee without proof.
    pub(in crate::typeck::driver) fn safety_contract_violation(
        span: Span,
        function: &str,
        attribute: &str,
        cause: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::SafetyContractViolation,
            code: match attribute {
                "pure" => "effects.purity.violated",
                "no_panic" => "effects.contract.no_panic",
                "no_alloc" => "effects.contract.no_alloc",
                "async_free" => "effects.contract.async_free",
                "no_blocking" => "effects.contract.no_blocking",
                "no_timer" => "effects.contract.no_timer",
                _ => "effects.contract.safety_violation",
            },
            message: format!("`@{attribute}` 関数 `{function}` の安全契約を証明できません"),
            span: Some(span),
            notes: vec![ViolationNote::plain(cause.to_string())],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a lint diagnostic for using expect in a release or production profile.
    pub(in crate::typeck::driver) fn expect_in_release(
        span: Span,
        function: &str,
        callee: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ExpectInRelease,
            code: "effects.lint.expect_in_release",
            message: "release/production profileで`expect`が使用されています".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{function}` から `{callee}` を呼ばず、Result/Optionを明示処理してください。"
            ))],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn effect_metadata_invalid(
        span: Span,
        effect: &str,
        cause: impl Into<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::EffectMetadataInvalid,
            code: "effects.declaration.metadata_invalid",
            message: format!("effect `{effect}` のstage/realm metadataが不正です"),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                cause.into(),
                "effects",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "declaration": effect,
                    "provenance": serde_json::Value::Null,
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

    /// Builds a diagnostic for an unknown effect in `@handles`.
    pub(in crate::typeck::driver) fn handles_unknown_effect(
        span: Span,
        effect: String,
        owner: Option<String>,
    ) -> Self {
        let mut notes = vec![ViolationNote::plain(format!(
            "`effect {}` を宣言するか、既存の効果名を指定してください。",
            effect
        ))];
        if let Some(owner) = owner {
            notes.push(ViolationNote::plain(format!("対象: {owner}")));
        }
        Self {
            kind: TypecheckViolationKind::HandlesUnknownEffect,
            code: "effects.handles.undefined",
            message: format!("`@handles` で指定された効果 `{effect}` が見つかりません。"),
            span: Some(span),
            notes,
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

    pub(in crate::typeck::driver) fn handles_contract_mismatch(
        span: Span,
        owner: String,
        message: String,
        expected: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlesContractMismatch,
            code: "effects.handles.contract_mismatch",
            message,
            span: Some(span),
            notes: vec![
                ViolationNote::plain(format!("対象: {owner}")),
                ViolationNote::plain(format!("期待される契約: {expected}")),
            ],
            capability: None,
            function: Some(owner),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn effect_contract(
        span: Span,
        owner: &str,
        code: &'static str,
        message: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::SafetyContractViolation,
            code,
            message,
            span: Some(span),
            notes: Vec::new(),
            capability: None,
            function: Some(owner.to_owned()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a reference to an undefined handler.
    pub(in crate::typeck::driver) fn handler_unknown_effect(span: Span, handler: String) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerUnknownEffect,
            code: "effects.handler.undefined",
            message: format!(
                "`handler {handler}` に対応する `effect {handler}` が見つかりません。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`effect {handler}` を宣言するか、handler 名を修正してください。"
            ))],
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

    /// Builds a diagnostic for an unknown operation in a handler.
    pub(in crate::typeck::driver) fn handler_operation_unknown(
        span: Span,
        handler: String,
        operation: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerOperationUnknown,
            code: "effects.handler.operation_unknown",
            message: format!(
                "`handler {handler}` に存在しない operation `{operation}` が定義されています。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`effect {handler}` の operation 定義と一致させてください。"
            ))],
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

    /// Builds a diagnostic for an operation missing from a handler.
    pub(in crate::typeck::driver) fn handler_operation_missing(
        span: Span,
        handler: String,
        mut missing: Vec<String>,
    ) -> Self {
        missing.sort();
        let missing_list = missing.join(", ");
        Self {
            kind: TypecheckViolationKind::HandlerOperationMissing,
            code: "effects.handler.operation_missing",
            message: format!("`handler {handler}` に未実装の operation があります。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!("不足: {missing_list}"))],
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

    /// Builds a diagnostic when a handler's payload or resume binder count differs from the operation signature.
    pub(in crate::typeck::driver) fn handler_operation_signature_mismatch(
        span: Span,
        handler: &str,
        operation: &str,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerOperationSignatureMismatch,
            code: "effects.handler.operation_signature_mismatch",
            message: format!(
                "`handler {handler}` の operation `{operation}` のparameter数が宣言と一致しません。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "payload parameterと末尾のresume binderを合わせて{expected}個必要ですが、{actual}個です。"
            ))],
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

    /// Builds a diagnostic for a mismatch in a handler's resume return type.
    pub(in crate::typeck::driver) fn handler_resume_type_mismatch(
        span: Span,
        expected: Type,
        actual: Type,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerResumeTypeMismatch,
            code: "effects.handler.resume_type_mismatch",
            message: "resume の戻り値型が handler の戻り型と一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "期待: {} / 実際: {}",
                expected.label(),
                actual.label()
            ))],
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

    /// 同じ継続に対する二回目の呼び出しを報告する。
    pub(in crate::typeck::driver) fn handler_resume_already_used(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerResumeAlreadyUsed,
            code: "effects.handler.invalid_resume",
            message: "同じ継続を二回以上再開することはできません".into(),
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

    /// Builds a diagnostic for calling resume inside a return handler.
    pub(in crate::typeck::driver) fn handler_resume_in_return(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::HandlerResumeInReturn,
            code: "effects.handler.resume_in_return",
            message: "return ハンドラ内で resume は呼び出せません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "return ハンドラでは継続が存在しないため、resume は無効です。",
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

    /// Builds a diagnostic for gated experimental algebraic effect syntax.
    pub(in crate::typeck::driver) fn experimental_effects_feature_required(
        span: Span,
        construct: &'static str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ExperimentalEffectsFeatureRequired,
            code: "effects.syntax.experimental_feature_required",
            message: format!("`{construct}` は experimental algebraic effects 構文です"),
            span: Some(span),
            notes: vec![
                ViolationNote::plain(
                    "`--experimental-effects` を有効にして再実行してください。",
                ),
                ViolationNote::plain(
                    "`fn ... -> Type !{effects}` の効果注釈自体は current syntax であり、この feature gate の対象外です。",
                ),
            ],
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

    /// Builds a diagnostic for using yield outside a generator.
    pub(in crate::typeck::driver) fn invalid_yield_context(
        span: Span,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::InvalidYieldContext,
            code: "effects.handler.invalid_yield_context",
            message: "yield は generator 関数内でのみ使用できます".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "async 関数や handler 内では yield を使用できません。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an unsatisfied stage requirement.
    pub(in crate::typeck::driver) fn stage_mismatch(
        span: Option<Span>,
        capability: String,
        required: StageRequirement,
        actual: StageRequirement,
    ) -> Self {
        let message = format!(
            "`{capability}` を呼び出すにはステージ `{}` が必要ですが、実行時ステージ `{}` では許可されていません",
            required.label(),
            actual.label()
        );
        let note_message = format!(
            "要求: `{}` / 実行時: `{}`",
            required.label(),
            actual.label()
        );
        let capability_label = capability.clone();
        Self {
            kind: TypecheckViolationKind::StageMismatch,
            code: "effects.contract.stage_mismatch",
            message,
            span,
            notes: vec![ViolationNote::plain(note_message)],
            capability: Some(capability_label.clone()),
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: Some(CapabilityMismatch::new(
                capability_label,
                required.clone(),
                actual.clone(),
            )),
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
        .with_expected_summary(top_level_declaration_summary())
    }

    /// Builds a diagnostic for an iterator stage mismatch.
    pub(in crate::typeck::driver) fn iterator_stage_mismatch(
        span: Option<Span>,
        snapshot: iterator::IteratorStageSnapshot,
        actual: StageRequirement,
    ) -> Self {
        let capability = snapshot
            .capability
            .clone()
            .map(|cap| cap.to_string())
            .unwrap_or_else(|| "iter.custom".to_string());
        let required_label = snapshot.required.label();
        let actual_label = actual.label();
        let message = format!(
            "Iterator `{}` はステージ `{}` を要求しますが、実行時ステージ `{}` では利用できません",
            snapshot.source, required_label, actual_label
        );
        let kind_label = snapshot.kind.clone().to_string();
        let note_message = format!(
            "Iterator kind `{}` / capability `{}`",
            kind_label, capability
        );
        Self {
            kind: TypecheckViolationKind::IteratorStageMismatch,
            code: "typeclass.iterator.stage_mismatch",
            message,
            span,
            notes: vec![ViolationNote::plain(note_message)],
            capability: Some(capability.clone()),
            function: None,
            expected: None,
            recover: None,
            iterator_stage: Some(IteratorStageViolationInfo {
                required: snapshot.required.clone(),
                actual,
                capability: Some(capability),
                kind: kind_label.clone(),
                source: snapshot.source,
            }),
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
        .with_expected_summary(top_level_declaration_summary())
    }

    /// Builds a diagnostic for a `@pure` violation.
    pub(in crate::typeck::driver) fn purity_violation(
        span: Span,
        function: Option<String>,
        effect: String,
    ) -> Self {
        let message = match function.as_ref() {
            Some(name) => {
                format!(
                    "`@pure` 関数 `{}` で `perform {}` が検出されました。",
                    name, effect
                )
            }
            None => format!("`@pure` ブロックで `perform {}` が検出されました。", effect),
        };
        Self {
            kind: TypecheckViolationKind::PurityViolation,
            code: "effects.purity.violated",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`@pure` を外すか `{}` をハンドラで捕捉してください。",
                effect
            ))],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an active pattern's `@pure` violation.
    pub(in crate::typeck::driver) fn active_pattern_effect_violation(
        span: Span,
        name: Option<String>,
        effect: String,
    ) -> Self {
        let message = match name.as_ref() {
            Some(label) => format!(
                "`@pure` Active Pattern `{}` で副作用 `{}` が検出されました。",
                label, effect
            ),
            None => format!(
                "`@pure` Active Pattern 本体で副作用 `{}` が検出されました。",
                effect
            ),
        };
        Self {
            kind: TypecheckViolationKind::ActivePatternEffectViolation,
            code: "pattern.active.effect_violation",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`@pure` を外すか副作用を伴う処理を通常の関数へ移動してください。",
            )],
            capability: None,
            function: name,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn active_pattern_call_effect_violation(
        span: Span,
        caller: &str,
        pattern: &str,
        effect: &str,
    ) -> Self {
        let mut violation =
            Self::active_pattern_effect_violation(span, Some(caller.to_owned()), effect.to_owned());
        violation.message = format!("`@pure` 関数 `{caller}` が効果 `{effect}` を持つアクティブパターン `{pattern}` を呼び出しています。");
        violation
    }

    /// Builds a diagnostic for an effect missing from an intrinsic.
    pub(in crate::typeck::driver) fn intrinsic_missing_effect(
        span: Span,
        name: Option<String>,
        function: Option<String>,
    ) -> Self {
        let label = name.unwrap_or_else(|| "unknown".to_string());
        let message = format!(
            "`@intrinsic` 関数 `{}` は `!{{native}}` を必ず指定する必要があります。",
            label
        );
        Self {
            kind: TypecheckViolationKind::IntrinsicMissingEffect,
            code: "native.intrinsic.missing_effect",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `fn sqrt(x: Int) !{native} = ...` のように効果注釈を追加してください。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for unsafe use in a `@pure` context.
    pub(in crate::typeck::driver) fn unsafe_in_pure_context(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let message = match function.as_ref() {
            Some(name) => format!("`@pure` 関数 `{name}` で `unsafe` が検出されました。"),
            None => "`@pure` ブロックで `unsafe` が検出されました。".to_string(),
        };
        Self {
            kind: TypecheckViolationKind::UnsafeInPureContext,
            code: "effects.unsafe.pure_violation",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`unsafe` を取り除くか、`@pure` を外してください。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn unsafe_call_required(
        span: Span,
        name: &str,
        piped: bool,
    ) -> Self {
        let hint = if piped {
            "パイプで完成する呼び出しを `unsafe (...)` または `unsafe { ... }` で囲んでください。"
        } else {
            "`unsafe f(x)` のように、呼び出しの位置で安全性の前提を示してください。"
        };
        Self {
            kind: TypecheckViolationKind::UnsafeCallRequired,
            code: "effects.unsafe.call_required",
            message: format!("`{name}` の呼び出しには `unsafe` 式または `unsafe {{ ... }}` が必要です。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(hint)],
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

    /// Builds a diagnostic for a missing audit effect annotation.
    pub(in crate::typeck::driver) fn audit_missing_effect(span: Span, function: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::AuditMissingEffect,
            code: "effects.audit.missing_effect",
            message: format!(
                "`{function}` は監査 API/効果を利用しているため `effect {{audit}}` が必要です。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "関数シグネチャに `!{audit}` を追加してください。",
            )],
            capability: Some("audit".to_string()),
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing I/O effect annotation.
    pub(in crate::typeck::driver) fn io_missing_effect(span: Span, function: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::IoMissingEffect,
            code: "effects.io.missing_effect",
            message: format!(
                "`{function}` は `std.io` API を利用しているため `effect {{io}}` が必要です。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "関数シグネチャに `!{io}` を追加してください。",
            )],
            capability: Some("io".to_string()),
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing effect annotation on synchronous blocking I/O.
    pub(in crate::typeck::driver) fn io_blocking_missing_effect(
        span: Span,
        function: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::IoBlockingMissingEffect,
            code: "effects.io.blocking.missing_effect",
            message: format!(
                "`{function}` は同期ブロッキング `std.io` API を利用しているため `effect {{io.blocking}}` が必要です。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "関数シグネチャに `!{io.blocking}` を追加してください。",
            )],
            capability: Some("io.blocking".to_string()),
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a runtime bridge stage mismatch.
    pub(in crate::typeck::driver) fn runtime_bridge_stage_mismatch(
        span: Span,
        bridge: Option<String>,
        required: String,
        provided: String,
    ) -> Self {
        let bridge_label = bridge.unwrap_or_else(|| "bridge".to_string());
        let message = format!(
            "Bridge `{}` は Stage::{} で、要求 Stage::{} を満たしていません。",
            bridge_label, provided, required
        );
        Self {
            kind: TypecheckViolationKind::RuntimeBridgeStageMismatch,
            code: "runtime.bridge.stage_mismatch",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`reml.toml` の stage_bounds を更新するか、要求レベルを下げてください。",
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
}
