//! Diagnostics for patterns and parser configuration.
use super::super::ActiveReturnKind;
use super::{
    PatternRangeInfo, TypecheckRecoverHint, TypecheckViolation, TypecheckViolationKind,
    ViolationNote,
};
use crate::parser::ast::FixityKind;
use crate::span::Span;
use crate::typeck::types::Type;

impl TypecheckViolation {
    /// Builds a diagnostic for an active pattern's return type contract violation.
    pub(in crate::typeck::driver) fn active_pattern_return_contract(
        span: Span,
        name: &str,
        is_partial: bool,
        actual: ActiveReturnKind,
    ) -> Self {
        let message = "Active Pattern の戻り値は Option<T>（部分）または T（完全）のみ許可されます。Result など別の型は使用できません。".to_string();
        let mut notes = Vec::new();
        let expected_label = if is_partial { "Option<T>" } else { "T" };
        notes.push(ViolationNote::plain(format!(
            "期待される戻り値: {expected_label}"
        )));
        let actual_label = actual.label();
        notes.push(ViolationNote::plain(format!(
            "検出した戻り値の形: {}",
            actual_label
        )));
        if matches!(actual, ActiveReturnKind::Result) {
            notes.push(ViolationNote::plain(
                "Result を返す場合は Option へ変換するか通常の関数として呼び出してください",
            ));
        }
        Self {
            kind: TypecheckViolationKind::ActivePatternReturnContract,
            code: "pattern.active.return_contract_invalid",
            message,
            span: Some(span),
            notes,
            capability: None,
            function: Some(name.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an active pattern name collision.
    pub(in crate::typeck::driver) fn active_pattern_name_conflict(
        span: Span,
        name: &str,
        other_span: Span,
        other_kind: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ActivePatternNameConflict,
            code: "pattern.active.name_conflict",
            message: format!(
                "Active Pattern `{}` は既存の {} と同名のため利用できません。",
                name, other_kind
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "最初に定義された {} は {} にあります",
                other_kind, other_span
            ))],
            capability: None,
            function: Some(name.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a duplicate binding in a pattern.
    pub(in crate::typeck::driver) fn pattern_binding_duplicate(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternBindingDuplicate,
            code: "pattern.binding.duplicate_name",
            message: format!("パターン内で識別子 `{}` が重複しています。", name),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`as` と `@` の併用や同名の束縛を見直してください。",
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

    pub(in crate::typeck::driver) fn pattern_alternative_binding(
        span: Span,
        code: &'static str,
        message: impl Into<String>,
        detail: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternAlternativeBinding,
            code,
            message: message.into(),
            span: Some(span),
            notes: vec![ViolationNote::plain(detail)],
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

    /// Builds a diagnostic for a tuple pattern arity mismatch.
    pub(in crate::typeck::driver) fn pattern_tuple_arity_mismatch(
        span: Span,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternTupleArityMismatch,
            code: "pattern.tuple.arity_mismatch",
            message: "タプルパターンと対象値の要素数が一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "対象値は {expected} 要素ですが、パターンは {actual} 要素です"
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

    /// Builds a diagnostic for a regex pattern applied to an incompatible type.
    pub(in crate::typeck::driver) fn pattern_regex_unsupported_target(
        span: Span,
        actual: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternRegexUnsupportedTarget,
            code: "pattern.regex.unsupported_target",
            message: "正規表現パターンは文字列またはバイト列にのみ適用できます。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!("対象の型: {}", actual))],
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

    /// Builds a diagnostic for a regex pattern that cannot become a transition table.
    pub(in crate::typeck::driver) fn pattern_regex_rejected(
        span: Span,
        pattern: &str,
        error: &reml_pattern_table::Error,
    ) -> Self {
        use reml_pattern_table::ErrorKind;
        let (kind, code, message) = match error.kind {
            ErrorKind::Syntax => (
                TypecheckViolationKind::PatternRegexInvalidSyntax,
                "pattern.regex.invalid_syntax",
                "正規表現パターンの構文が不正です。",
            ),
            ErrorKind::Unsupported => (
                TypecheckViolationKind::PatternRegexUnsupportedFeature,
                "pattern.regex.unsupported_feature",
                "正規表現パターンでは、後方参照、先読み、後読みを使えません。",
            ),
            ErrorKind::TooLarge => (
                TypecheckViolationKind::PatternRegexTooLarge,
                "pattern.regex.too_large",
                "正規表現パターンの照合表が大きすぎます。",
            ),
        };
        let mut notes = Vec::new();
        if let Some((start, end)) = error.range {
            let position = pattern.get(..start).map_or(0, |text| text.chars().count()) + 1;
            let found = pattern.get(start..end).unwrap_or_default();
            notes.push(ViolationNote::plain(format!(
                "パターンの {position} 文字目 `{found}`: {}",
                error.detail
            )));
        }
        if error.kind == ErrorKind::TooLarge {
            notes.push(ViolationNote::plain(
                "繰り返しの上限を外すか、`\\p{...}` の代わりに狭い範囲を書いてください。長さは `when` で調べられます。",
            ));
        }
        Self {
            kind,
            code,
            message: message.to_string(),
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

    /// Builds a diagnostic for a range pattern type mismatch.
    pub(in crate::typeck::driver) fn pattern_range_type_mismatch(
        span: Span,
        target: Option<Type>,
        start: Option<Type>,
        end: Option<Type>,
    ) -> Self {
        let mut notes = Vec::new();
        if let Some(target) = target {
            notes.push(ViolationNote::plain(format!(
                "対象の型: {}",
                target.label()
            )));
        }
        if let Some(start) = start {
            notes.push(ViolationNote::plain(format!(
                "開始境界の型: {}",
                start.label()
            )));
        }
        if let Some(end) = end {
            notes.push(ViolationNote::plain(format!(
                "終了境界の型: {}",
                end.label()
            )));
        }
        Self {
            kind: TypecheckViolationKind::PatternRangeTypeMismatch,
            code: "pattern.range.type_mismatch",
            message: "範囲パターンの型が一致しません。数値など比較可能な同一型を使用してください。"
                .to_string(),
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

    /// Builds a diagnostic for reversed range pattern bounds.
    pub(in crate::typeck::driver) fn pattern_range_bound_inverted(
        span: Span,
        start: String,
        end: String,
        inclusive: bool,
    ) -> Self {
        let pattern_range = PatternRangeInfo {
            start,
            end,
            inclusive,
        };
        Self {
            kind: TypecheckViolationKind::PatternRangeBoundInverted,
            code: "pattern.range.bound_inverted",
            message: "範囲パターンの下限と上限が逆転しています。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "開始: {} / 終了: {}",
                pattern_range.start, pattern_range.end
            ))],
            capability: None,
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: Some(pattern_range),
        }
    }

    /// Builds a diagnostic for a slice pattern applied to an incompatible type.
    pub(in crate::typeck::driver) fn pattern_slice_type_mismatch(
        span: Span,
        actual: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternSliceTypeMismatch,
            code: "pattern.slice.type_mismatch",
            message: "スライスパターンは [T] など反復可能な型にのみ適用できます。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!("対象の型: {actual}"))],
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

    /// Builds a diagnostic for duplicate `..` entries in a slice pattern.
    pub(in crate::typeck::driver) fn pattern_slice_multiple_rest(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternSliceMultipleRest,
            code: "pattern.slice.multiple_rest",
            message: "スライスパターンで `..` を複数回使用することはできません。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`[head, ..tail]` のように `..` は 1 回に絞ってください。",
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

    /// 引数のないコンストラクタを照合する書き方を案内する。
    pub(in crate::typeck::driver) fn pattern_constructor_owner_required(
        span: Span,
        owner: &str,
        name: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternConstructorOwnerRequired,
            code: "pattern.constructor.owner_required",
            message: "引数なしのコンストラクタの照合には所属型を指定してください".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{}.{name}` と書くと、このコンストラクタを照合できます。",
                owner.replace("::", "."),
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

    /// Builds a diagnostic for a refutable value binding.
    pub(in crate::typeck::driver) fn pattern_binding_refutable(span: Span) -> Self {
        let mut violation = Self::pattern_exhaustiveness_missing(span, None, None);
        violation.code = "pattern.binding.refutable";
        violation.message = "束縛パターンが初期化式のすべての値を網羅していません".to_string();
        violation.notes = vec![ViolationNote::plain(
            "パターンに合わない値も扱うには `match` を使ってください。",
        )];
        violation
    }

    /// Builds a diagnostic for a non-exhaustive match.
    pub(in crate::typeck::driver) fn pattern_exhaustiveness_missing(
        span: Span,
        missing_variants: Option<Vec<String>>,
        missing_ranges: Option<Vec<PatternRangeInfo>>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternExhaustivenessMissing,
            code: "pattern.exhaustiveness.missing",
            message: "この match はすべての入力を網羅していません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`_` もしくは完全一致するパターンを追加してください。",
            )],
            capability: None,
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: missing_variants,
            pattern_missing_ranges: missing_ranges,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn pattern_variant_binding(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternVariantBinding,
            code: "pattern.binding.variant_name",
            message: format!("単独の `{name}` は任意の値を束縛します。バリアント `.{name}` を照合しますか。"),
            span: Some(span),
            notes: vec![ViolationNote::plain("値を束縛する場合は別の名前を選べます。")],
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

    /// Builds a diagnostic for an unreachable pattern.
    pub(in crate::typeck::driver) fn pattern_unreachable_arm(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::PatternUnreachableArm,
            code: "pattern.unreachable_arm",
            message: "このパターンには到達できません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "前段で常にマッチするパターンが存在するか、guard が不要か確認してください。",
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

    /// Builds a diagnostic for a Parse.recover branch recovery violation.
    pub(in crate::typeck::driver) fn parse_recover_branch(
        span: Span,
        recover: Option<TypecheckRecoverHint>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ParseRecoverBranch,
            code: "parse.recover.branch",
            message: "`Parse.recover` が `let` 文の識別子位置で分岐回復を実施しました。"
                .to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`let name = value` の `name` を補完するか、`run_with_recovery` のログを確認してください。",
            )],
            capability: None,
            function: None,
            expected: None,
            recover,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for conflicting OpBuilder precedence levels.
    pub(in crate::typeck::driver) fn opbuilder_level_conflict(
        span: Span,
        priority: i64,
        existing: FixityKind,
        next: FixityKind,
    ) -> Self {
        let message = format!(
            "優先度 {priority} に複数の fixity (`{}` と `{}`) が登録されました。",
            existing.label(),
            next.label()
        );
        Self {
            kind: TypecheckViolationKind::OpBuilderLevelConflict,
            code: "parse.opbuilder.level_conflict",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "各レベルにつき 1 種類の fixity のみを指定してください。",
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

    /// Builds a diagnostic for a missing OpBuilder fixity token.
    pub(in crate::typeck::driver) fn opbuilder_fixity_missing(
        span: Span,
        fixity: FixityKind,
        reason: impl Into<String>,
    ) -> Self {
        let message = format!(
            "`{}` fixity のトークン定義が無効です: {}",
            fixity.keyword(),
            reason.into()
        );
        Self {
            kind: TypecheckViolationKind::OpBuilderFixityMissing,
            code: "parse.opbuilder.fixity_missing",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`builder.level(priority, :fixity, [\"token\"])` の形式でトークンを指定してください。",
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
