//! Diagnostics for values, control flow, and bindings.
use super::{TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::span::Span;
use crate::typeck::types::Type;
use reml_contracts::stdlib_api::moved_library_path;

impl TypecheckViolation {
    /// Builds a diagnostic when a condition has a type other than Bool.
    pub(in crate::typeck::driver) fn condition_literal_bool(
        span: Span,
        actual: Type,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ConditionLiteralBool,
            code: "E7006",
            message: "条件式は Bool 型である必要があります".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "この条件式の型は {} です",
                actual.label()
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

    /// Builds a diagnostic for if branches that return incompatible types.
    pub(in crate::typeck::driver) fn return_conflict(
        span: Span,
        function: Option<String>,
        then_ty: Type,
        else_ty: Type,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ReturnConflict,
            code: "language.inference.return_conflict",
            message: "if 式の then/else の戻り値型が一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "then: {} / else: {}",
                then_ty.label(),
                else_ty.label()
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

    /// Builds a diagnostic for a `try` operand with a type other than Option or Result.
    pub(in crate::typeck::driver) fn propagate_operand_invalid(
        span: Span,
        actual: Type,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PropagateOperandInvalid,
            code: "type.propagate.operand_invalid",
            message: "`try` は Option または Result にだけ適用できます".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                format!(
                    "operandの型は `{}` です。Option/Resultへ明示的に変換してください。",
                    actual.label()
                ),
                "type.propagate",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "operand": actual.label(),
                    "required_container": serde_json::Value::Null,
                    "boundary": function,
                }),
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

    /// Builds a diagnostic for `try` outside a function boundary that supports propagation.
    pub(in crate::typeck::driver) fn propagate_outside_boundary(
        span: Span,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PropagateOutsideBoundary,
            code: "type.propagate.outside_boundary",
            message: "`try` で失敗を返せる関数境界がありません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                "OptionまたはResultを返す関数・ラムダの内側で使用してください。",
                "type.propagate",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "boundary": serde_json::Value::Null,
                }),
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

    /// Builds a diagnostic when the `try` carrier differs from the function return container.
    pub(in crate::typeck::driver) fn propagate_return_container_incompatible(
        span: Span,
        operand_container: &str,
        return_ty: Type,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PropagateReturnContainerIncompatible,
            code: "type.propagate.return_container_incompatible",
            message: "`try` の失敗形と関数の戻り値containerが一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                format!(
                    "operandは `{operand_container}`、関数の戻り値は `{}` です。",
                    return_ty.label()
                ),
                "type.propagate",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "required_container": operand_container,
                    "actual_return": return_ty.label(),
                    "boundary": function,
                }),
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

    /// Builds a diagnostic when the error type of a propagated Result differs from the function's return error type.
    pub(in crate::typeck::driver) fn propagate_error_type_incompatible(
        span: Span,
        operand_error: Type,
        return_error: Type,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::PropagateErrorTypeIncompatible,
            code: "type.propagate.error_type_incompatible",
            message: "`try` で伝播する Result のerror型が一致しません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                format!(
                    "operand errorは `{}`、関数 errorは `{}` です。map_err等で明示変換してください。",
                    operand_error.label(),
                    return_error.label()
                ),
                "type.propagate",
                serde_json::json!({
                    "schema_version": "1.0.0",
                    "required_container": "Result",
                    "required_error": operand_error.label(),
                    "actual_error": return_error.label(),
                    "boundary": function,
                }),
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

    /// Builds a diagnostic for rebinding a Unicode identifier.
    pub(in crate::typeck::driver) fn unicode_shadowing(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::UnicodeShadowing,
            code: "language.shadowing.unicode",
            message: "Unicode 識別子の再束縛は `let` セクションの警告ポリシーにより拒否されます。"
                .to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` を 1 回のみ束縛するか、別名に変更してください。"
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

    /// Builds a diagnostic for violating the value restriction.
    pub(in crate::typeck::driver) fn value_restriction(span: Span, binding: String) -> Self {
        Self {
            kind: TypecheckViolationKind::ValueRestriction,
            code: "language.inference.value_restriction",
            message: format!("`var {binding}` は汎化できない式を共有しようとしました。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "可変セルを共有する場合は `fn` で包むか、明示的な型を指定してください。",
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

    /// Builds a diagnostic for reassigning a `let` binding.
    pub(in crate::typeck::driver) fn immutable_assignment(span: Span, binding: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::ImmutableAssignment,
            code: "language.binding.immutable_assignment",
            message: format!("`let {binding}` は不変束縛のため `=` による再代入はできません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`var` を使用するか、代入ではなく新しい束縛を導入してください。",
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

    pub(in crate::typeck::driver) fn mutable_local_borrow_required(span: Span) -> Self {
        let mut violation = Self::immutable_assignment(span, "引数");
        violation.code = "ownership.borrow.mutable_local_required";
        violation.message =
            "この引数には、`var` で宣言した局所束縛か、可変参照を渡してください。".into();
        violation
    }

    /// Builds a diagnostic for rebinding a name introduced by `use`.
    pub(in crate::typeck::driver) fn imported_name_rebinding(span: Span, binding: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::ImportedNameRebinding,
            code: "language.use.rebinding_imported_name",
            message: format!(
                "`{binding}` は `use` で導入された名前のため、値束縛として再定義できません。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "別名を使うか、`use ... as ...` で衝突しない名前へ変更してください。",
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

    /// Builds a diagnostic for an unbound value identifier.
    pub(in crate::typeck::driver) fn value_unresolved_ident(span: Span, name: &str) -> Self {
        // `use std.math as Math` のような別名から、移したモジュールをたどった場合。
        if let Some(moved) = moved_library_path(name) {
            return Self::library_module_moved(span, name, &moved);
        }
        Self {
            kind: TypecheckViolationKind::ValueUnresolvedIdent,
            code: "language.scope.unresolved_ident",
            message: reml_contracts::stdlib_api::retired_operation_message(name).map_or_else(
                || format!("識別子 `{name}` はこのスコープで束縛されていません。"),
                str::to_owned,
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "ブロック内で宣言した束縛はブロック外へは漏れません。継続して使う場合は外側で束縛してください。",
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

    /// 値の型にない欄やメソッドを参照した診断。名前空間の参照と読み違えない文面にする。
    pub(in crate::typeck::driver) fn value_unknown_member(
        span: Span,
        type_label: &str,
        member: &str,
    ) -> Self {
        let mut violation = Self::value_unresolved_ident(span, member);
        violation.message =
            format!("型 `{type_label}` には `{member}` という欄もメソッドもありません。");
        violation.notes = Vec::new();
        violation
    }

    pub(in crate::typeck::driver) fn cfg_excluded_name(
        span: Span,
        name: &str,
        env: &crate::typeck::env::TypeEnv,
    ) -> Option<Self> {
        Self::cfg_excluded_reference(
            span,
            name,
            env.cfg_exclusions(span, name)
                .filter(|excluded| excluded.kind.is_value_or_type()),
        )
    }

    pub(in crate::typeck::driver) fn cfg_excluded_reference<'a>(
        span: Span,
        name: &str,
        exclusions: impl Iterator<Item = &'a crate::cfg::CfgExclusion>,
    ) -> Option<Self> {
        let notes = exclusions
            .map(|condition| {
                let mut message = format!(
                    "コンパイル時の採用条件 `@cfg({})` が偽でした。",
                    condition.predicate
                );
                if condition.uses_capability {
                    message.push_str(" `capability` はビルド時の採用に使う集合を参照します。");
                }
                let mut note = ViolationNote::labeled("language.cfg.condition", message);
                note.span = Some(condition.attribute_span);
                note.source_module = condition.source_module.clone();
                note
            })
            .collect::<Vec<_>>();
        if notes.is_empty() {
            return None;
        }
        let mut violation = Self::value_unresolved_ident(span, name);
        violation.kind = TypecheckViolationKind::CfgExcludedName;
        violation.code = "language.cfg.excluded_name";
        violation.message =
            format!("`{name}` の宣言は `@cfg` によりこのビルドから除外されました。");
        violation.notes = notes;
        Some(violation)
    }

    /// Builds a diagnostic for an import member missing from the source module graph.
    pub(in crate::typeck::driver) fn module_item_unresolved(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::ModuleItemUnresolved,
            code: "language.module.item_unresolved",
            message: format!("module item `{name}` を解決できません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "source module graphでmoduleと公開itemを解決してからcodegenしてください。",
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

    /// 別の層へ移した標準モジュールを、古い名前で参照したことを報告する。
    pub(in crate::typeck::driver) fn library_module_moved(
        span: Span,
        path: &str,
        moved: &str,
    ) -> Self {
        let mut violation = Self::module_item_unresolved(span, path);
        violation.code = "language.module.moved";
        violation.message =
            format!("`{path}` は `{moved}` に移りました。新しい名前で書いてください。");
        violation.notes = vec![ViolationNote::plain("古い名前は別名として使えません。")];
        violation
    }

    /// 独立プロファイルの導入に必要な依存パッケージを報告する。
    pub fn profile_artifact_required(span: Span, path: &str, package: &str) -> Self {
        let mut violation = Self::module_item_unresolved(span, path);
        violation.code = "profile.artifact.required";
        violation.message =
            format!("`{path}` を導入するには依存パッケージ `{package}` の成果物が必要です。");
        violation.notes = vec![ViolationNote::plain(
            "依存を解決し、対応する成果物を依存ロックとともに指定してください。",
        )];
        violation
    }

    /// 型登録を始める前に確定したプロファイル成果物の不一致。
    pub fn profile_artifact_rejected(
        error: &reml_contracts::trait_environment::TraitEnvironmentError,
    ) -> Self {
        let mut violation = Self::module_item_unresolved(Span::new(0, 0), "");
        violation.span = None;
        violation.code = error.diagnostic_code();
        let message = error.to_string();
        violation.message = message
            .strip_prefix(violation.code)
            .and_then(|message| message.strip_prefix(": "))
            .unwrap_or(&message)
            .to_owned();
        violation
    }

    /// Reports an initialization cycle among statically resolved module bindings.
    pub(in crate::typeck::driver) fn module_initialization_cycle(
        span: Option<Span>,
        cycle: &[&str],
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::ModuleInitializationCycle,
            code: reml_mir::MODULE_INITIALIZATION_CYCLE,
            message: format!(
                "モジュール束縛の初期化が循環しています。{}",
                cycle.join(" -> ")
            ),
            span,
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

    /// Builds a diagnostic for an infinitely recursive reference.
    pub(in crate::typeck::driver) fn recursion_infinite(span: Span, binding: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::RecursionInfinite,
            code: "parse.recursion.infinite",
            message: "rec による再帰参照が無限再帰になります".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{binding}` は rec で自身を直接参照しています"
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

    /// Builds a diagnostic for an iterator type mismatch in a for expression.
    pub(in crate::typeck::driver) fn for_iterator_expected(span: Span, actual: Type) -> Self {
        Self {
            kind: TypecheckViolationKind::IteratorExpected,
            code: "language.iterator.expected",
            message: "for 式の `in` 右辺には固定長配列、List、整数の範囲、Iter など走査可能な値が必要です"
                .to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "実際の型: {}",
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

    pub(in crate::typeck::driver) fn defer_control_escape(
        span: Span,
        operator: &str,
        function: Option<&str>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::DeferControlEscape,
            code: "language.control_flow.defer_escape",
            message: format!("`defer` の後始末を `{operator}` で抜けることはできません"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "後始末の中で結果を処理するか、関数またはラムダを呼び出してください。",
            )],
            capability: None,
            function: function.map(str::to_owned),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// `let ... else` の `else` が通常の完了をできる場合の診断。
    pub(in crate::typeck::driver) fn let_else_falls_through(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::ControlFlowUnreachable,
            code: "language.let_else.must_diverge",
            message: "`let ... else` の `else` は、すべての経路で処理を抜ける必要があります。"
                .to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`return`、`break`、`continue`、`panic` などで終えてください。",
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

    /// Builds a diagnostic for unreachable code.
    pub(in crate::typeck::driver) fn control_flow_unreachable(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::ControlFlowUnreachable,
            code: "language.control_flow.unreachable",
            message: "このコードには制御フロー上到達できません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`return` や `break` の後に続くコードを削除するか、条件分岐を見直してください。",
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

    /// Builds a diagnostic for an unsupported lambda with captures.
    #[allow(dead_code)]
    pub(in crate::typeck::driver) fn lambda_capture_unsupported(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::LambdaCaptureUnsupported,
            code: "typeck.lambda.capture_unsupported",
            message: "キャプチャ付きラムダは未実装です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` は外側の束縛です。引数として渡してください。"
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

    /// Builds a diagnostic for an unsupported mutable capture.
    pub(in crate::typeck::driver) fn lambda_capture_mut_unsupported(
        span: Span,
        name: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::LambdaCaptureMutUnsupported,
            code: "typeck.lambda.capture_mut_unsupported",
            message: "可変キャプチャは未実装です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{name}` を更新する場合は明示的に引数で渡してください。"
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

    /// Builds a diagnostic for an unresolved rec reference.
    pub(in crate::typeck::driver) fn rec_unresolved_ident(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::RecUnresolvedIdent,
            code: "typeck.rec.unresolved_ident",
            message: "`rec` 参照が未解決です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`rec {name}` の参照先が見つかりません。"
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

    /// Builds a diagnostic for reusing a uniquely owned value after consumption.
    pub(in crate::typeck::driver) fn unique_owned_use_after_move(
        span: Span,
        binding: &str,
        operation: &str,
    ) -> Self {
        Self::unique_ownership(
            span,
            "ownership.unique.use_after_move",
            format!(
                "一意所有値 `{binding}` は既に消費されているため `{operation}` で再利用できません"
            ),
            vec![ViolationNote::plain(
                "処理が新しい所有値を返す場合は、その値を束縛して以降の処理に渡してください。",
            )],
        )
    }

    pub(in crate::typeck::driver) fn unique_ownership(
        span: Span,
        code: &'static str,
        message: impl Into<String>,
        notes: Vec<ViolationNote>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::UniqueOwnedUseAfterMove,
            code,
            message: message.into(),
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

    pub(in crate::typeck::driver) fn loop_control(
        span: Span,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::LoopControl,
            code,
            message: message.into(),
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

    pub(in crate::typeck::driver) fn scoped_io_borrow_escape(span: Span, message: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::ScopedIoBorrowEscape,
            code: "ownership.scoped_io.borrow_escape",
            message: message.into(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "借用したリソースは、借用を受け取ったコールバックの中で使用してください。",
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

    /// Builds a diagnostic for a duplicate named argument.
    pub(in crate::typeck::driver) fn named_arg_duplicate(
        span: Span,
        name: impl Into<String>,
    ) -> Self {
        let name = name.into();
        Self {
            kind: TypecheckViolationKind::NamedArgDuplicate,
            code: "call.named_arg.duplicate",
            message: format!("名前付き引数 `{name}` が重複しています"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "同じ引数名は 1 回だけ指定してください。",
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

    /// Builds a diagnostic for an undeclared named argument.
    pub(in crate::typeck::driver) fn named_arg_unknown(
        span: Span,
        name: impl Into<String>,
        available: &[String],
    ) -> Self {
        let name = name.into();
        let mut notes = Vec::new();
        if !available.is_empty() {
            notes.push(ViolationNote::plain(format!(
                "利用可能な引数名: {}",
                available.join(", ")
            )));
        }
        Self {
            kind: TypecheckViolationKind::NamedArgUnknown,
            code: "call.named_arg.unknown",
            message: format!("未宣言の名前付き引数 `{name}` です"),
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

    pub(in crate::typeck::driver) fn named_arg_indirect(span: Span, name: &str) -> Self {
        let mut violation = Self::named_arg_unknown(span, name, &[]);
        violation.kind = TypecheckViolationKind::NamedArgIndirect;
        violation.code = "call.named_arg.indirect";
        violation.message = format!("関数値の呼び出しには名前付き引数「{name}」を使用できません");
        violation
    }

    pub(in crate::typeck::driver) fn backward_pipe_no_parameter(span: Span) -> Self {
        Self::record_field_error(
            span,
            "call.backward_pipe.no_parameter",
            "逆向きパイプで指定できる最後の仮引数がありません".into(),
        )
    }

    pub(in crate::typeck::driver) fn default_argument_cycle(span: Span) -> Self {
        Self {
            kind: TypecheckViolationKind::DefaultArgumentCycle,
            code: "call.default_argument.cycle",
            message: "省略した引数の既定式が循環して参照しています".into(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "循環に含まれる引数の値を明示してください。",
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
