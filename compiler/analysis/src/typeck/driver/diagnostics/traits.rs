//! Diagnostics for trait contracts and candidate selection.
use super::{TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::span::Span;
use crate::typeck::traits::conformance::ConformanceIssue;
use crate::typeck::traits::conformance::ConformanceIssueKind;
use crate::typeck::Type;
use reml_contracts::trait_environment::ForeignImplOwnershipError;

impl TypecheckViolation {
    /// Builds a diagnostic for duplicate implementations.
    pub(in crate::typeck::driver) fn impl_duplicate(
        span: Span,
        trait_name: String,
        target: String,
        previous_span: Span,
    ) -> Self {
        let message = format!(
            "`{}` への `{}` impl が重複定義されています。",
            target, trait_name
        );
        Self {
            kind: TypecheckViolationKind::ImplDuplicate,
            code: "typeclass.impl.duplicate",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "最初の impl は {previous_span} にあります"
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

    /// Builds a diagnostic for implementation heads that can both match the same goal.
    pub(in crate::typeck::driver) fn impl_overlap(
        span: Span,
        trait_name: &str,
        target: &Type,
        arguments: &[Type],
        left: &str,
        right: &str,
    ) -> Self {
        let trait_display = if arguments.is_empty() {
            trait_name.to_owned()
        } else {
            let arguments = arguments
                .iter()
                .map(Type::label)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{trait_name}<{arguments}>")
        };
        let target = target.label();
        Self {
            kind: TypecheckViolationKind::ImplOverlap,
            code: "typeclass.impl.overlap",
            message: format!("`{target}` に対する `{trait_display}` の実装が重複しています。"),
            span: Some(span),
            notes: vec![
                ViolationNote::plain(format!("競合する実装の一方は {left} にあります。")),
                ViolationNote::plain(format!("もう一方は {right} にあります。")),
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

    /// Rejects a generic parameter absent from the implementation head.
    pub(in crate::typeck::driver) fn impl_unconstrained_generic(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::ImplUnconstrainedGeneric,
            code: "typeclass.impl.unconstrained_generic",
            message: format!("impl generic parameter `{name}` はimpl headから決定できません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "generic parameterはtrait引数またはfor targetに現れる必要があります。where節やmethodだけでは制約済みになりません。",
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

    /// Builds a diagnostic for an orphan implementation.
    pub(in crate::typeck::driver) fn impl_orphan(
        span: Span,
        trait_name: String,
        target: String,
        reason: ForeignImplOwnershipError,
    ) -> Self {
        let detail = match reason {
            ForeignImplOwnershipError::NoLocalConstructor => {
                "対象型と明示型引数に、自パッケージで定義した最外の型コンストラクターが必要です。"
            }
            ForeignImplOwnershipError::UncoveredGeneric => {
                "自パッケージの型が初めて現れる入力より前に、未被覆の型変数があります。"
            }
        };
        Self {
            kind: TypecheckViolationKind::ImplOrphan,
            code: "typeclass.impl.orphan",
            message: format!("`{target}` への `{trait_name}` impl は所有条件を満たしていません。"),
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

    /// Builds a diagnostic for an inherent implementation outside a local nominal or newtype declaration.
    pub(in crate::typeck::driver) fn inherent_impl_owner_not_local(
        span: Span,
        target: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::InherentImplOwnerNotLocal,
            code: "typeclass.inherent.owner_not_local",
            message: format!(
                "`{target}` はこのmoduleで定義されたnominal型ではないため、固有implを定義できません。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "primitive、alias、structural record、dependency型ではなく、local type/newtypeの宣言側へimplを置いてください。",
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

    /// Builds a diagnostic for failure to conform to the trait declaration.
    pub(in crate::typeck::driver) fn trait_conformance(issue: ConformanceIssue) -> Self {
        let item = issue.item_name.as_deref().unwrap_or("<impl>");
        let (kind, code, message) = match issue.kind {
            ConformanceIssueKind::UnknownTrait => (
                TypecheckViolationKind::TraitUnknown,
                "typeclass.trait.unknown",
                format!("トレイト `{}` は定義されていません。", issue.trait_name),
            ),
            ConformanceIssueKind::GenericArity { expected, actual } => (
                TypecheckViolationKind::TraitGenericArityMismatch,
                "typeclass.trait.generic_arity_mismatch",
                format!(
                    "トレイト `{}` の型引数は {} 個必要ですが、{} 個指定されています。",
                    issue.trait_name, expected, actual
                ),
            ),
            ConformanceIssueKind::MissingMethod => (
                TypecheckViolationKind::TraitImplMethodMissing,
                "typeclass.impl.method_missing",
                format!(
                    "`{}` impl に必須メソッド `{}` がありません。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::ExtraMethod => (
                TypecheckViolationKind::TraitImplMethodExtra,
                "typeclass.impl.method_extra",
                format!(
                    "メソッド `{}` はトレイト `{}` に宣言されていません。",
                    item, issue.trait_name
                ),
            ),
            ConformanceIssueKind::DuplicateMethod => (
                TypecheckViolationKind::TraitImplMethodDuplicate,
                "typeclass.impl.method_duplicate",
                format!(
                    "`{}` impl でメソッド `{}` が重複しています。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::SignatureMismatch { expected, actual } => (
                TypecheckViolationKind::TraitImplSignatureMismatch,
                "typeclass.impl.signature_mismatch",
                format!(
                    "`{}` impl のメソッド `{}` はtraitシグネチャと一致しません。期待: `{}`、実際: `{}`。",
                    issue.trait_name, item, expected, actual
                ),
            ),
            ConformanceIssueKind::ArgumentLabelMismatch { expected, actual } => (
                TypecheckViolationKind::TraitImplSignatureMismatch,
                "typeclass.impl.argument_label_mismatch",
                match expected {
                    Some(expected) => format!(
                        "`{}` のメソッド `{item}` の呼び出し名は `{expected}` です。実装でも同じラベルを使用してください（現在は `{actual}`）。",
                        issue.trait_name
                    ),
                    None => format!(
                        "`{}` のメソッド `{item}` のこの仮引数は位置で指定します。実装のラベル `{actual}` を外してください。",
                        issue.trait_name
                    ),
                },
            ),
            ConformanceIssueKind::MissingAssociatedConst => (
                TypecheckViolationKind::TraitImplAssociatedConst,
                "typeclass.impl.associated_const_missing",
                format!(
                    "`{}` impl に必須の関連定数 `{}` がありません。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::ExtraAssociatedConst => (
                TypecheckViolationKind::TraitImplAssociatedConst,
                "typeclass.impl.associated_const_extra",
                format!(
                    "関連定数 `{}` はトレイト `{}` に宣言されていません。",
                    item, issue.trait_name
                ),
            ),
            ConformanceIssueKind::DuplicateAssociatedConst => (
                TypecheckViolationKind::TraitImplAssociatedConst,
                "typeclass.impl.associated_const_duplicate",
                format!(
                    "`{}` impl で関連定数 `{}` が重複しています。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::AssociatedConstStageMismatch { comptime } => (
                TypecheckViolationKind::TraitImplAssociatedConst,
                "comptime.associated_stage_mismatch",
                format!(
                    "`{}` impl の関連値 `{}` は `{}` で宣言してください。",
                    issue.trait_name, item, if comptime { "comptime let" } else { "const" }
                ),
            ),
            ConformanceIssueKind::AssociatedConstTypeMismatch { expected, actual } => (
                TypecheckViolationKind::TraitImplAssociatedConst,
                "typeclass.impl.associated_const_type_mismatch",
                format!(
                    "`{}` impl の関連定数 `{}` はtrait型と一致しません。期待: `{}`、実際: `{}`。",
                    issue.trait_name, item, expected, actual
                ),
            ),
            ConformanceIssueKind::MissingAssociatedType => (
                TypecheckViolationKind::TraitAssociatedType,
                "typeclass.impl.associated_type_missing",
                format!(
                    "`{}` impl に必須の関連型 `{}` がありません。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::ExtraAssociatedType => (
                TypecheckViolationKind::TraitAssociatedType,
                "typeclass.impl.associated_type_extra",
                format!(
                    "関連型 `{}` はトレイト `{}` に宣言されていません。",
                    item, issue.trait_name
                ),
            ),
            ConformanceIssueKind::DuplicateAssociatedType => (
                TypecheckViolationKind::TraitAssociatedType,
                "typeclass.impl.associated_type_duplicate",
                format!(
                    "`{}` impl で関連型 `{}` が重複しています。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::DefaultSelfUnavailable => (
                TypecheckViolationKind::TraitAssociatedType,
                "typeclass.default.self_unavailable",
                format!(
                    "メソッド `{}.{}` は `self` を受け取らないため、既定の引数で `Self` の項目を使えません。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::DefaultConstUnavailable(name) => (
                TypecheckViolationKind::TraitAssociatedType,
                "typeclass.default.const_unavailable",
                format!(
                    "メソッド `{}.{}` の既定の引数では、関連定数 `{}` を使えません。既定の本体の中で使ってください。",
                    issue.trait_name, item, name
                ),
            ),
            ConformanceIssueKind::SupertraitUnknown => (
                TypecheckViolationKind::TraitSupertrait,
                "typeclass.supertrait.unknown",
                format!(
                    "トレイト `{}` の上位トレイト `{}` は定義されていません。",
                    issue.trait_name, item
                ),
            ),
            ConformanceIssueKind::SupertraitCycle { path } => (
                TypecheckViolationKind::TraitSupertrait,
                "typeclass.supertrait.cycle",
                format!(
                    "トレイト `{}` の上位トレイト関係が循環しています: `{}`。",
                    issue.trait_name, path
                ),
            ),
        };
        let mut notes = issue
            .related_span
            .map(|span| vec![ViolationNote::plain(format!("関連する宣言: {span}"))])
            .unwrap_or_default();
        notes.push(ViolationNote::trait_context(
            "trait/impl declaration contract",
            issue.trait_name.as_str(),
            "_",
            Vec::new(),
            code,
        ));
        Self {
            kind,
            code,
            message,
            span: Some(issue.span),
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

    pub(in crate::typeck::driver) fn associated_type_projection_missing(
        span: Span,
        projection: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitAssociatedType,
            code: "typeclass.associated_type.projection_missing",
            message: format!("関連型projection `{projection}` を正規化できません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "一意に選択できるtrait implと、そのimplの関連型定義を用意してください。",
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

    pub(in crate::typeck::driver) fn associated_type_projection_ambiguous(
        span: Span,
        projection: &str,
        candidates: Vec<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitAssociatedType,
            code: "typeclass.associated_type.ambiguous",
            message: format!("関連型projection `{projection}` の正規化候補が複数あります。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "候補impl: {}",
                candidates.join(", ")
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

    pub(in crate::typeck::driver) fn associated_type_projection_cycle(
        span: Span,
        chain: Vec<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitAssociatedType,
            code: "typeclass.associated_type.cycle",
            message: format!("関連型projectionが循環しています: {}。", chain.join(" -> ")),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "関連型defaultまたはimpl定義の循環を解消してください。",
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

    /// Builds a diagnostic for an unprovable where obligation at the call site.
    pub(in crate::typeck::driver) fn trait_obligation_missing(
        span: Span,
        trait_name: &str,
        target: &str,
        source_type: &Type,
    ) -> Self {
        let source_type = source_type.source_display();
        let mut violation = Self {
            kind: TypecheckViolationKind::TraitObligationMissing,
            code: "typeclass.obligation.missing",
            message: format!(
                "呼び出しに必要な `{trait_name}<{source_type}>` obligationを証明できません。"
            ),
            span: Some(span),
            notes: vec![
                ViolationNote::trait_context(
                    "callee obligationに適合するcandidateがありません。",
                    trait_name,
                    target,
                    Vec::new(),
                    "missing_witness",
                ),
                ViolationNote::plain(
                    "calleeのwhere節を満たすimplを追加するか、callerのwhere節へ制約を伝播してください。",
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
        };
        if trait_name == "CollectionKey" {
            violation.code = "type.collection_key.unstable";
            violation.message = format!(
                "キーの型 `{source_type}` に安定した値比較を証明できません（`CollectionKey`）。"
            );
            violation.notes = vec![ViolationNote::plain(
                "具体型では安定した値比較を持つ値をキーにします。型引数 K で比較するときは where K: CollectionKey が必要です。",
            )];
        }
        if trait_name == "Shareable" {
            violation.code = "type.shareable.requires_owned_transfer";
            violation.message = format!(
                "型 `{source_type}` の値を保持したまま、別の所有者に渡せることを証明できません（`Shareable`）。"
            );
            violation.notes = vec![ViolationNote::plain(
                "一意所有の値は消費する操作で取り出します。型引数の値を共有する関数には where T: Shareable を指定します。",
            )];
        }
        if trait_name == "AtomicValue" {
            violation.code = "type.atomic.value_unsupported";
            violation.message =
                format!("型 `{source_type}` はアトミックに読み書きできません（`AtomicValue`）。");
            violation.notes = vec![ViolationNote::plain(
                "整数、bool、C ポインタ、関数ポインタを使います。型引数の参照先を扱う関数には where T: AtomicValue を指定します。",
            )];
        }
        if trait_name == "HeldValue" {
            violation.code = "type.c_pointer.held_not_shareable";
            violation.message =
                format!("型 `{source_type}` の値は、預けたまま読み出せません（`HeldValue`）。");
            violation.notes = vec![ViolationNote::plain(
                "一意に所有する値は take_held で1回だけ取り出します。型引数の値を読み出す関数には where T: HeldValue を指定します。",
            )];
        }
        if trait_name == "AtomicInteger" {
            violation.code = "type.atomic.value_unsupported";
            violation.message = format!(
                "型 `{source_type}` はアトミックに加算やビット演算ができません（`AtomicInteger`）。"
            );
            violation.notes = vec![ViolationNote::plain(
                "整数を使います。型引数の参照先を計算する関数には where T: AtomicInteger を指定します。",
            )];
        }
        if trait_name == "CValue" {
            violation.code = "type.c_pointer.pointee_unsupported";
            violation.message =
                format!("型 `{source_type}` は C ポインタの読み書きや移動に使用できません（`CValue`）。");
            violation.notes = vec![ViolationNote::plain(
                "数値、bool、C 互換の構造体、C ポインタを使います。型引数の参照先を扱う関数には where T: CValue を指定します。",
            )];
        }
        violation
    }

    /// 条件付きの実装が必要とする辞書を、呼び出し側が受け取っていない。
    pub(in crate::typeck::driver) fn conditional_dictionary_unavailable(
        span: Span,
        implementation: &str,
    ) -> Self {
        let head = implementation.rsplit("::").next().unwrap_or(implementation);
        let target = head.split('<').next().unwrap_or(head);
        let target = target.rsplit('.').next().unwrap_or(target);
        Self {
            message: format!(
                "`{target}` の条件付きの実装に必要な辞書を、この呼び出しから渡せません。型引数の制約を関数の `where` に書いてください。"
            ),
            ..Self::trait_dictionary_unavailable(span, target)
        }
    }

    pub(in crate::typeck::driver) fn trait_dictionary_unavailable(
        span: Span,
        callee: &str,
    ) -> Self {
        let callee = if let Some((owner, _)) = callee.split_once("$default$") {
            let name = owner
                .strip_prefix("pkg__")
                .and_then(|symbol| symbol.split_once("__"))
                .map_or(owner, |(_, name)| name);
            name.rsplit('.').next().unwrap_or(name)
        } else {
            callee
        };
        Self {
            kind: TypecheckViolationKind::TraitDictionaryUnavailable,
            code: "typeclass.dictionary.unavailable",
            message: format!("`{callee}` の呼出しに必要なトレイト実装を実行コードへ渡せません。"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "呼び出すコードが対応しているトレイト実装を確認してください。",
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

    /// Builds a diagnostic for a where obligation with multiple candidates at the call site.
    pub(in crate::typeck::driver) fn trait_obligation_ambiguous(
        span: Span,
        trait_name: &str,
        target: &str,
        source_type: &Type,
        candidates: &[String],
    ) -> Self {
        let source_type = source_type.source_display();
        Self {
            kind: TypecheckViolationKind::TraitObligationAmbiguous,
            code: "typeclass.obligation.ambiguous",
            message: format!(
                "呼び出しに必要な `{trait_name}<{source_type}>` obligationの候補が複数あります。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::trait_context(
                format!("候補: {}", candidates.join(", ")),
                trait_name,
                target,
                candidates.to_vec(),
                "ambiguous_witness",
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

    /// Builds a diagnostic when no trait implementation can be resolved.
    pub(in crate::typeck::driver) fn trait_impl_missing(
        span: Span,
        trait_name: &str,
        method: &str,
        target: &str,
        blocked: Vec<String>,
    ) -> Self {
        let message = format!(
            "`{}` に対する `{}` の `{}` 実装が見つかりません。",
            target, trait_name, method
        );
        let notes = vec![ViolationNote::trait_context(
            if blocked.is_empty() {
                "適合するimpl candidateがありません。".to_string()
            } else {
                format!("where 制約を満たさず除外された候補: {}", blocked.join(", "))
            },
            trait_name,
            target,
            blocked,
            "impl_requirements_unsatisfied",
        )];
        Self {
            kind: TypecheckViolationKind::TraitImplMissing,
            code: "typeclass.impl.missing",
            message,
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

    /// Builds a diagnostic for ambiguous trait implementations.
    pub(in crate::typeck::driver) fn trait_impl_ambiguous(
        span: Span,
        trait_name: &str,
        method: &str,
        target: &str,
        impls: Vec<String>,
    ) -> Self {
        let message = format!(
            "`{}` に対する `{}` の `{}` 実装が複数存在します。",
            target, trait_name, method
        );
        let notes = vec![ViolationNote::trait_context(
            format!("候補: {}", impls.join(", ")),
            trait_name,
            target,
            impls,
            "ambiguous_impl",
        )];
        Self {
            kind: TypecheckViolationKind::TraitImplAmbiguous,
            code: "typeclass.impl.ambiguous",
            message,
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

    /// Builds a diagnostic when the canonical solver reaches a soundness limit or detects recursion.
    pub(in crate::typeck::driver) fn trait_solver_failure(
        span: Span,
        code: &'static str,
        reason: &str,
        goal: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitSolverFailure,
            code,
            message: format!("トレイトgoal `{goal}` の証明を安全に完了できませんでした。"),
            span: Some(span),
            notes: vec![ViolationNote::with_extension(
                "候補の切り捨てやmissingへの読み替えは行わず、solverはfail-closeしました。",
                "trait_solver_failure",
                serde_json::json!({
                    "schema": "reml.trait-solver/1",
                    "code": code,
                    "reason": reason,
                    "goal": goal,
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

    /// Builds a diagnostic for an unresolved trait method.
    pub(in crate::typeck::driver) fn trait_method_missing(
        span: Span,
        method: &str,
        target: &str,
        blocked: Vec<String>,
        traits: Vec<String>,
    ) -> Self {
        let message = format!(
            "`{}` に対する `{}` メソッドのトレイト実装が見つかりません。",
            target, method
        );
        let mut notes = Vec::new();
        if !traits.is_empty() {
            notes.push(ViolationNote::plain(format!(
                "候補トレイト: {}",
                traits.join(", ")
            )));
        }
        if !blocked.is_empty() {
            notes.push(ViolationNote::plain(format!(
                "where 制約を満たさず除外された候補: {}",
                blocked.join(", ")
            )));
        }
        Self {
            kind: TypecheckViolationKind::TraitMethodMissing,
            code: "typeclass.method.missing",
            message,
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

    /// Builds a diagnostic for an ambiguous trait method.
    pub(in crate::typeck::driver) fn trait_method_ambiguous(
        span: Span,
        method: &str,
        target: &str,
        traits: Vec<String>,
    ) -> Self {
        let message = format!(
            "`{}` に対する `{}` メソッドのトレイトが複数存在します。",
            target, method
        );
        let notes = if traits.is_empty() {
            Vec::new()
        } else {
            vec![ViolationNote::plain(format!(
                "候補トレイト: {}",
                traits.join(", ")
            ))]
        };
        Self {
            kind: TypecheckViolationKind::TraitMethodAmbiguous,
            code: "typeclass.method.ambiguous",
            message,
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

    pub(in crate::typeck::driver) fn inherent_method_ambiguous(
        span: Span,
        member: &str,
        target: &str,
        candidates: Vec<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitMethodAmbiguous,
            code: "typeclass.inherent.method_ambiguous",
            message: format!("\u{60}{target}.{member}()\u{60} に一致する固有メソッドが複数あります。"),
            span: Some(span),
            notes: candidates.into_iter().map(ViolationNote::plain).collect(),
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

    /// `prop` の宣言や参照の誤り。
    pub(in crate::typeck::driver) fn function_duplicate(span: Span, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::FunctionDuplicate,
            code: "language.function.duplicate",
            message: format!("関数 `{name}` が重複しています。"),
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

    pub(in crate::typeck::driver) fn inherent_method_duplicate(span: Span, owner: &str, name: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitImplMethodDuplicate,
            code: "language.impl.method_duplicate",
            message: format!("型 `{owner}` の固有メソッド `{name}` が重複しています。"),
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

    pub(in crate::typeck::driver) fn property(
        span: Span,
        code: &'static str,
        message: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitMethodAmbiguous,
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

    pub(in crate::typeck::driver) fn field_method_ambiguous(
        span: Span,
        member: &str,
        target: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::TraitMethodAmbiguous,
            code: "language.member.field_method_ambiguous",
            message: format!(
                "`{target}.{member}()` はcallable fieldとinherent methodの両方に一致します。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "field値の呼出しかmethod dispatchかをformatterに選択させず、明示static callまたはfield束縛へ分離してください。",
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
