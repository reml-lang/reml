//! Diagnostics for types and conversions.
use super::{TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::semantics::typed;
use crate::span::Span;
use crate::typeck::types::BuiltinType;
use crate::typeck::types::Type;

impl TypecheckViolation {
    /// Reports an anonymous union that the current type checker cannot represent.
    pub(in crate::typeck::driver) fn unsupported_union_type(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::UnsupportedUnionType,
            code: "type.union.unsupported",
            message: "この無名 union 型は現在の型検査で扱えません。".into(),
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

    pub(in crate::typeck::driver) fn cast_invalid_target(span: Span, target: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::CastInvalidTarget,
            code: "language.cast.invalid_target",
            message: format!("`as {target}` は cast target として使用できません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "キャスト先には整数、浮動小数点数、`bool`、`char` を指定できます。",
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

    pub(in crate::typeck::driver) fn cast_unsupported_conversion(
        span: Span,
        source: &Type,
        target: &typed::CastTarget,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::CastUnsupportedConversion,
            code: "language.cast.unsupported_conversion",
            message: format!(
                "型 `{}` から `{}` への `as` キャストは仕様上サポートされません。",
                source.source_display(),
                super::super::cast_target_canonical_type(target).source_display()
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "明示キャストは数値型、`bool`、`char` の変換に使います。",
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

    /// Builds a diagnostic when an interpolated expression cannot be converted to a string.
    pub(in crate::typeck::driver) fn string_interpolation_not_stringifiable(
        span: Span,
        actual: &Type,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::StringInterpolationNotStringifiable,
            code: "language.string.interpolation_not_stringifiable",
            message: "文字列補間に使用した式を文字列化できません。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "この式の型 `{}` は MVP の文字列補間対象に含まれません。",
                actual.source_display()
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

    /// Builds a diagnostic when the first format argument is not a literal.
    pub(in crate::typeck::driver) fn format_literal_required(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::FormatLiteralRequired,
            code: "language.format.literal_required",
            message: "`format` と `printf` の第1引数には文字列リテラルを指定してください。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "MVP では compile-time に検査できる literal template のみ受理します。",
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

    pub(in crate::typeck::driver) fn format_invalid_placeholder(span: Span, raw: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::FormatInvalidPlaceholder,
            code: "language.format.invalid_placeholder",
            message: format!("`format` 文字列内の placeholder `{raw}` を解釈できません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`{}` / `{:?}` / `{:x}` / `{:04}` などの MVP 書式のみを使用してください。",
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

    pub(in crate::typeck::driver) fn format_argument_count_mismatch(
        span: Span,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FormatArgumentCountMismatch,
            code: "language.format.argument_count_mismatch",
            message: "format の placeholder 数と引数数が一致しません。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "placeholder: {expected} / 引数: {actual}"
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

    pub(in crate::typeck::driver) fn format_unsupported_specifier(span: Span, spec: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::FormatUnsupportedSpecifier,
            code: "language.format.unsupported_specifier",
            message: format!("format specifier `:{spec}` は current MVP では未対応です。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "対応するのは `?`, `x`, `X`, `b`, `o`, `0N`, `<N`, `>N`, `^N`, `.N` です。",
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

    pub(in crate::typeck::driver) fn format_type_mismatch(
        span: Span,
        spec: &str,
        actual: &Type,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FormatTypeMismatch,
            code: "language.format.type_mismatch",
            message: format!(
                "format specifier `:{spec}` は型 `{}` に適用できません。",
                actual.label()
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "整数向けの specifier と汎用表示用の `{}` / `{:?}` を使い分けてください。",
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

    /// Builds a diagnostic for an invalid type in an intrinsic.
    pub(in crate::typeck::driver) fn intrinsic_invalid_type(
        span: Span,
        name: Option<String>,
        ty_label: String,
        function: Option<String>,
    ) -> Self {
        let label = name.unwrap_or_else(|| "unknown".to_string());
        let message = format!(
            "`@intrinsic` 関数 `{}` の型 `{}` は ABI 安全/Copy 制約に違反しています。",
            label, ty_label
        );
        Self {
            kind: TypecheckViolationKind::IntrinsicInvalidType,
            code: "native.intrinsic.invalid_type",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "Int/Bool/Unit およびそれらのみで構成される Tuple のみ許可されます。",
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

    /// Builds a diagnostic for an unresolved type reference.
    pub(in crate::typeck::driver) fn type_unresolved_ident(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::TypeUnresolvedIdent,
            code: "type.unresolved_ident",
            message: "型参照が未解決です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` に対応する型宣言が見つかりません。"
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

    /// Builds a diagnostic for a type constructor with the wrong number of generic arguments.
    pub(in crate::typeck::driver) fn type_generic_arity_mismatch(
        span: Span,
        name: &str,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TypeGenericArityMismatch,
            code: "type.generic_arity_mismatch",
            message: "型コンストラクタのジェネリック引数数が一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` は {expected} 個の型引数を必要としますが、{actual} 個が指定されました"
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

    /// Builds a diagnostic for a cycle in type aliases.
    pub(in crate::typeck::driver) fn type_alias_cycle(span: Span, chain: Vec<String>) -> Self {
        let chain_label = chain.join(" -> ");
        Self {
            kind: TypecheckViolationKind::TypeAliasCycle,
            code: "type.alias.cycle",
            message: "型エイリアスが循環参照しています".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!("循環経路: {chain_label}"))],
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

    /// Builds a diagnostic for reaching the type alias expansion limit.
    pub(in crate::typeck::driver) fn type_alias_expansion_limit(
        span: Span,
        name: &str,
        limit: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TypeAliasExpansionLimit,
            code: "type.alias.expansion_limit",
            message: "型エイリアスの展開が上限に達しました".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` の展開が {limit} 回を超えています"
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

    /// Builds a diagnostic for a constructor arity mismatch.
    pub(in crate::typeck::driver) fn constructor_arity_mismatch(
        span: Span,
        name: &str,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ConstructorArityMismatch,
            code: "type.sum.constructor_arity_mismatch",
            message: "合成型コンストラクタの引数数が一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` は {expected} 個の引数を受け取りますが、{actual} 個が渡されました"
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

    /// Builds a diagnostic for invalid record labels.
    pub(in crate::typeck::driver) fn record_field_error(
        span: Span,
        code: &'static str,
        message: String,
    ) -> Self {
        let mut violation = Self::type_mismatch(
            span,
            Type::builtin(BuiltinType::Unknown),
            Type::builtin(BuiltinType::Unknown),
            None,
        );
        violation.code = code;
        violation.message = message;
        violation
    }

    /// Builds a diagnostic for a type mismatch.
    pub(in crate::typeck::driver) fn integer_literal_out_of_range(
        span: Span,
        ty: &str,
        raw: &str,
    ) -> Self {
        let ty =
            reml_contracts::canonical_language_profile::builtin_type_source_name(ty).unwrap_or(ty);
        Self {
            kind: TypecheckViolationKind::TypeMismatch,
            code: "language.literal.integer_out_of_range",
            message: format!("整数リテラル `{raw}` は `{ty}` の範囲外です"),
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

    /// 整数リテラルを浮動小数点型として読むと値が変わる。
    pub(in crate::typeck::driver) fn integer_literal_inexact(
        span: Span,
        ty: &str,
        raw: &str,
    ) -> Self {
        let mut violation = Self::integer_constant_overflow(span, ty);
        let ty =
            reml_contracts::canonical_language_profile::builtin_type_source_name(ty).unwrap_or(ty);
        violation.code = "language.literal.integer_inexact";
        violation.message = format!("整数リテラル `{raw}` を `{ty}` で正確に表せません");
        violation.notes = vec![ViolationNote::plain(
            "丸めた値でよければ、小数点か指数を付けて浮動小数点数として書いてください。",
        )];
        violation
    }

    pub(in crate::typeck::driver) fn integer_constant_overflow(span: Span, ty: &str) -> Self {
        let ty =
            reml_contracts::canonical_language_profile::builtin_type_source_name(ty).unwrap_or(ty);
        Self {
            kind: TypecheckViolationKind::TypeMismatch,
            code: "language.constant.integer_overflow",
            message: format!("整数の定数式の結果が `{ty}` の範囲外です"),
            span: Some(span),
            notes: Vec::new(),
            capability: None,
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_range: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
        }
    }

    pub(in crate::typeck::driver) fn integer_constant_count_error(
        span: Span,
        ty: &str,
        error: reml_analysis_model::fixed_integer_semantics::ArithmeticError,
    ) -> Self {
        use reml_analysis_model::fixed_integer_semantics::ArithmeticError;
        let mut diagnostic = Self::integer_constant_overflow(span, ty);
        match error {
            ArithmeticError::NegativeExponent => {
                diagnostic.code = "language.constant.negative_exponent";
                diagnostic.message = "整数のべき乗の指数は0以上にしてください".into();
            }
            ArithmeticError::InvalidShiftCount => {
                diagnostic.code = "language.constant.invalid_shift_count";
                diagnostic.message = "シフト量は0以上かつ左辺のビット幅未満にしてください".into();
            }
            _ => {}
        }
        diagnostic
    }

    pub(in crate::typeck::driver) fn type_mismatch(
        span: Span,
        expected: Type,
        actual: Type,
        note: Option<String>,
    ) -> Self {
        let mut notes = Vec::new();
        if let Some(note) = note {
            notes.push(ViolationNote::plain(note));
        }
        Self {
            kind: TypecheckViolationKind::TypeMismatch,
            code: "type.mismatch",
            message: format!(
                "期待する型は `{}` ですが、実際の型は `{}` です。{}",
                expected.source_display(),
                actual.source_display(),
                array_length_hint(&expected, &actual)
                    + tuple_parameter_hint(&expected, &actual)
                    + numeric_cast_hint(&expected, &actual)
                    + function_pointer_hint(&expected, &actual)
            ),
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
}

/// 整数と浮動小数点数は自動では変換しない。
fn numeric_cast_hint(expected: &Type, actual: &Type) -> &'static str {
    let is_int = |ty: &Type| matches!(ty, Type::Builtin(builtin) if builtin.is_integer());
    let is_float = |ty: &Type| matches!(ty, Type::Builtin(BuiltinType::Float));
    if is_int(expected) && is_float(actual) || is_float(expected) && is_int(actual) {
        "整数と浮動小数点数は自動では変換しません。`値 as float` か `値 as int` と書いてください。"
    } else {
        ""
    }
}

/// `[1]` と `[]` は長さの違う固定長配列として推論されるため、`List` の注釈を勧める。
fn array_length_hint(expected: &Type, actual: &Type) -> String {
    match (expected, actual) {
        (
            Type::FixedArray { element, length },
            Type::FixedArray {
                element: other,
                length: found,
            },
        ) if length != found => format!(
            "長さの変わる値には `List<{}>` の注釈を付けてください。",
            if *length == 0 { other } else { element }.source_display()
        ),
        _ => String::new(),
    }
}

/// タプル1個を渡す場所に、要素と同じ個数の引数を取る関数があれば、分解する書き方を勧める。
fn function_pointer_hint(expected: &Type, actual: &Type) -> &'static str {
    match (expected, actual) {
        (Type::App { constructor, .. }, Type::Arrow { .. })
            if constructor.as_str() == reml_mir::c_scalar::C_FUNCTION_POINTER =>
        {
            "C の関数ポインタになるのは、この位置に直接書いたトップレベルの関数の名前です。変数に入れるときは `let f: FnPtr<...> = 関数名` と型を書いてください。引数と戻り値は C のスカラーかポインタに限ります。"
        }
        _ => "",
    }
}

fn tuple_parameter_hint(expected: &Type, actual: &Type) -> &'static str {
    let (
        Type::Arrow { parameters, .. },
        Type::Arrow {
            parameters: found, ..
        },
    ) = (expected, actual)
    else {
        return "";
    };
    match parameters.as_slice() {
        [Type::App {
            constructor,
            arguments,
        }] if found.len() > 1
            && constructor.as_str() == "Tuple"
            && arguments.len() == found.len() =>
        {
            "タプル1個を受け取るラムダは、引数を `((a, b)) => 式` のように二重の括弧で囲みます。"
        }
        _ => "",
    }
}
