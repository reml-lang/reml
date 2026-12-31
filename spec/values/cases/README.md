# 値・式・型の適合例

規則上の期待値を入力と同じ分野で管理します。ルートで次のコマンドを実行してください。

```sh
python3 dev/examples/check_conformance.py --area values
```

規則の検査では、受理、拒否、警告を区別します。診断は規則が要求するコードを照合し、表示や行番号は固定しません。旧入力の終了状態と診断列は[別の手順](../../../tests/conformance/core.md)で比較します。

呼び出し例では、出力する `marked` に推論される効果が `io`、乗算だけの `scale` が空集合です。引数の評価順、終了値と標準出力の確認には実行コマンドも指定します。

実行時の結果も調べる場合は `--reml /path/to/reml` を追加します。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [式と評価](../expressions.md) | [calls](calls/calls.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [units](calls/units.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [text-builder-methods](calls/text-builder-methods.reml) | 受理 |
| [式と評価](../expressions.md) | [bnf-ifexpr-blocks-ok](core/control_flow/bnf-ifexpr-blocks-ok.reml) | 受理 |
| [式と評価](../expressions.md) | [bnf-loopexpr-break-value-ok](core/control_flow/bnf-loopexpr-break-value-ok.reml) | 受理 |
| [式と評価](../expressions.md) | [bnf-whileexpr-condition-bool-ok](core/control_flow/bnf-whileexpr-condition-bool-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-guard-ok](core/active_patterns/bnf-activepattern-guard-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-partial-ok](core/active_patterns/bnf-activepattern-partial-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-return-contract-error](core/active_patterns/bnf-activepattern-return-contract-error.reml) | 拒否 `pattern.active.return_contract_invalid` |
| [パターン](../patterns.md) | [bnf-match-binding-duplicate](core/match_expr/bnf-match-binding-duplicate.reml) | 拒否 `pattern.binding.duplicate_name` |
| [パターン](../patterns.md) | [bnf-match-range-bound-inverted](core/match_expr/bnf-match-range-bound-inverted.reml) | 拒否 `pattern.range.bound_inverted` |
| [パターン](../patterns.md) | [bnf-match-range-inclusive-ok](core/match_expr/bnf-match-range-inclusive-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-match-nested-tail-ok](core/match_expr/bnf-match-nested-tail-ok.reml) | 受理、終了値 42 |
| [パターン](../patterns.md) | [bnf-match-slice-multiple-rest](core/match_expr/bnf-match-slice-multiple-rest.reml) | 拒否 `pattern.slice.multiple_rest` |
| [パターン](../patterns.md) | [regex-units](patterns/regex-units.reml) | 受理、終了値 0 |
| [パターン](../patterns.md) | [regex-invalid](patterns/regex-invalid.reml) | 拒否 `pattern.regex.invalid_syntax` |
| [パターン](../patterns.md) | [regex-unsupported](patterns/regex-unsupported.reml) | 拒否 `pattern.regex.unsupported_feature` |
| [パターン](../patterns.md) | [regex-too-large](patterns/regex-too-large.reml) | 拒否 `pattern.regex.too_large` |
| [型推論](../type-inference.md) | [bnf-inference-let-generalization-ok](core/type_inference/bnf-inference-let-generalization-ok.reml) | 受理 |
| [型推論](../type-inference.md) | [bnf-inference-value-restriction-error](core/type_inference/bnf-inference-value-restriction-error.reml) | 拒否 `language.inference.value_restriction` |
| [型推論](../type-inference.md) | [bnf-fndecl-return-inference-error](core/type_inference/bnf-fndecl-return-inference-error.reml) | 拒否 `language.inference.return_conflict` |
| [式と評価](../expressions.md) | [constructor-value-ok](core/runtime/constructor-value-ok.reml) | 受理、終了値 43 |
| [式と評価](../expressions.md) | [main-result-err](core/runtime/main-result-err.reml) | 受理、終了値 1 |
| [式と評価](../expressions.md) | [unknown-member-error](core/runtime/unknown-member-error.reml) | 拒否 `language.scope.unresolved_ident` |
| [式と評価](../expressions.md) | [unknown-method-error](core/runtime/unknown-method-error.reml) | 拒否 `language.scope.unresolved_ident` |
| [式と評価](../expressions.md) | [function-duplicate-error](core/runtime/function-duplicate-error.reml) | 拒否 `language.function.duplicate` |
| [値と型](../values-and-types.md) | [float-remainder-ok](core/runtime/float-remainder-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [split-impl-ok](core/runtime/split-impl-ok.reml) | 受理、終了値 16 |
| [トレイト](../traits.md) | [inherent-method-duplicate-error](core/runtime/inherent-method-duplicate-error.reml) | 拒否 `language.impl.method_duplicate` |
| [値と型](../values-and-types.md) | [bytes-access-ok](core/runtime/bytes-access-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [bytes-access-write-error](core/runtime/bytes-access-write-error.reml) | 拒否 `language.collection.immutable_assignment` |
| [値と型](../values-and-types.md) | [keyed-access-ok](core/runtime/keyed-access-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [keyed-access-map-write-error](core/runtime/keyed-access-map-write-error.reml) | 拒否 `language.collection.immutable_assignment` |
| [値と型](../values-and-types.md) | [keyed-access-borrowed-write-error](core/runtime/keyed-access-borrowed-write-error.reml) | 拒否 `type.mismatch` |
| [値と型](../values-and-types.md) | [keyed-access-unique-value-error](core/runtime/keyed-access-unique-value-error.reml) | 拒否 `type.shareable.requires_owned_transfer` |
| [値と型](../values-and-types.md) | [keyed-access-untyped-error](core/runtime/keyed-access-untyped-error.reml) | 拒否 `type.index.annotation_required` |
| [値と型](../values-and-types.md) | [aggregate-copy-ok](core/runtime/aggregate-copy-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [aggregate-copy-error](core/runtime/aggregate-copy-error.reml) | 拒否 `typeclass.obligation.missing` |
| [型推論](../type-inference.md) | [integer-literal-as-float-ok](core/runtime/integer-literal-as-float-ok.reml) | 受理、終了値 0 |
| [型推論](../type-inference.md) | [integer-literal-as-float-variable-error](core/runtime/integer-literal-as-float-variable-error.reml) | 拒否 `type.mismatch` |
| [型推論](../type-inference.md) | [integer-literal-as-float-expression-error](core/runtime/integer-literal-as-float-expression-error.reml) | 拒否 `type.mismatch` |
| [型推論](../type-inference.md) | [integer-literal-as-float-inexact-error](core/runtime/integer-literal-as-float-inexact-error.reml) | 拒否 `language.literal.integer_inexact` |
| [値と型](../values-and-types.md) | [array-repeat-ok](core/runtime/array-repeat-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [array-repeat-copy-error](core/runtime/array-repeat-copy-error.reml) | 拒否 `language.collection.repeat_requires_copy` |
| [値と型](../values-and-types.md) | [array-repeat-length-error](core/runtime/array-repeat-length-error.reml) | 拒否 `comptime.length_unresolved` |
| [値と型](../values-and-types.md) | [float-grid-write-ok](core/runtime/float-grid-write-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [float-grid-write-bounds-error](core/runtime/float-grid-write-bounds-error.reml) | 拒否 `language.collection.index_out_of_bounds` |
| [トレイト](../traits.md) | [operator-impl-ok](core/runtime/operator-impl-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [operator-ambiguous-error](core/runtime/operator-ambiguous-error.reml) | 拒否 `typeclass.impl.ambiguous` |
| [トレイト](../traits.md) | [trait-argument-selection-ok](core/runtime/trait-argument-selection-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [operator-bound-ok](core/runtime/operator-bound-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [operator-bound-missing-error](core/runtime/operator-bound-missing-error.reml) | 拒否 `type.mismatch` |
| [トレイト](../traits.md) | [operator-bound-output-error](core/runtime/operator-bound-output-error.reml) | 拒否 `type.mismatch` |
| [型推論](../type-inference.md) | [operator-operand-undecided-error](core/runtime/operator-operand-undecided-error.reml) | 拒否 `type.mismatch` |
| [トレイト](../traits.md) | [operator-operand-error](core/runtime/operator-operand-error.reml) | 拒否 `type.mismatch` |
| [式と評価](../expressions.md) | [unannotated-return-ok](core/runtime/unannotated-return-ok.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [unannotated-return-error](core/runtime/unannotated-return-error.reml) | 拒否 `type.mismatch` |
| [パターン](../patterns.md) | [struct-pattern-ok](core/runtime/struct-pattern-ok.reml) | 受理、終了値 0 |
| [パターン](../patterns.md) | [struct-pattern-type-error](core/runtime/struct-pattern-type-error.reml) | 拒否 `type.mismatch` |
| [パターン](../patterns.md) | [pattern-constructor-type-error](core/runtime/pattern-constructor-type-error.reml) | 拒否 `type.mismatch` |
| [型推論](../type-inference.md) | [array-length-branch-error](core/runtime/array-length-branch-error.reml) | 拒否 `type.mismatch` |
| [トレイト](../traits.md) | [trait-borrowed-receiver-ok](core/runtime/trait-borrowed-receiver-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [trait-without-impl-ok](core/runtime/trait-without-impl-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [trait-without-impl-error](core/runtime/trait-without-impl-error.reml) | 拒否 `typeclass.obligation.missing` |
| [トレイト](../traits.md) | [operator-bound-right-ok](core/runtime/operator-bound-right-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [operator-bound-right-error](core/runtime/operator-bound-right-error.reml) | 拒否 `typeclass.obligation.missing` |
| [トレイト](../traits.md) | [generic-static-call-ok](core/runtime/generic-static-call-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [trait-static-call-ok](core/runtime/trait-static-call-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [trait-static-call-ambiguous-error](core/runtime/trait-static-call-ambiguous-error.reml) | 拒否 `typeclass.method.ambiguous` |
| [トレイト](../traits.md) | [conditional-impl-ok](core/runtime/conditional-impl-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [conditional-impl-forward-ok](core/runtime/conditional-impl-forward-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [where-unknown-trait-error](core/runtime/where-unknown-trait-error.reml) | 拒否 `typeclass.trait.unknown` |
| [トレイト](../traits.md) | [method-bound-ok](core/runtime/method-bound-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [method-bound-error](core/runtime/method-bound-error.reml) | 拒否 `typeclass.obligation.missing` |
| [トレイト](../traits.md) | [trait-self-item-ok](core/runtime/trait-self-item-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [trait-function-receiver-ok](core/runtime/trait-function-receiver-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [member-type-parameter-error](core/runtime/member-type-parameter-error.reml) | 拒否 `language.scope.unresolved_ident` |
| [トレイト](../traits.md) | [member-undecided-ok](core/runtime/member-undecided-ok.reml) | 受理、終了値 0 |
| [トレイト](../traits.md) | [member-undecided-error](core/runtime/member-undecided-error.reml) | 拒否 `language.scope.unresolved_ident` |
| [トレイト](../traits.md) | [trait-self-default-error](core/runtime/trait-self-default-error.reml) | 拒否 `typeclass.default.self_unavailable` |
| [トレイト](../traits.md) | [trait-const-default-error](core/runtime/trait-const-default-error.reml) | 拒否 `typeclass.default.const_unavailable` |
| [値と型](../values-and-types.md) | [borrowed-record-share-ok](core/runtime/borrowed-record-share-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [borrowed-record-unique-error](core/runtime/borrowed-record-unique-error.reml) | 拒否 `ownership.storage.borrowed_field_requires_copy` |
| [トレイト](../traits.md) | [trait-default-names-ok](core/runtime/trait-default-names-ok.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [lambda-forms-ok](core/runtime/lambda-forms-ok.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [lambda-bar-error](core/runtime/lambda-bar-error.reml) | 拒否 `language.lambda.bar_retired` |
| [式と評価](../expressions.md) | [lambda-bar-empty-error](core/runtime/lambda-bar-empty-error.reml) | 拒否 `language.lambda.bar_retired` |
| [式と評価](../expressions.md) | [lambda-typed-ok](core/runtime/lambda-typed-ok.reml) | 受理、終了値 0 |
| [式と評価](../expressions.md) | [lambda-typed-return-error](core/runtime/lambda-typed-return-error.reml) | 拒否 `type.mismatch` |
| [式と評価](../expressions.md) | [lambda-tuple-variable-error](core/runtime/lambda-tuple-variable-error.reml) | 拒否 `type.mismatch` |
| [式と評価](../expressions.md) | [lambda-fn-tuple-error](core/runtime/lambda-fn-tuple-error.reml) | 拒否 `type.mismatch` |
| [値と型](../values-and-types.md) | [json-literal-ok](core/literals/json-literal-ok.reml) | 受理、終了値 0 |
| [値と型](../values-and-types.md) | [json-literal-float-error](core/literals/json-literal-float-error.reml) | 拒否 `type.json.literal_value` |
| [値と型](../values-and-types.md) | [interpolation-quote-error](core/literals/interpolation-quote-error.reml) | 拒否 `language.string.quote_in_interpolation` |
| [値と型](../values-and-types.md) | [json-literal-key-error](core/literals/json-literal-key-error.reml) | 拒否 `type.record.literal.string_key` |
| [値と型](../values-and-types.md) | [json-literal-lone-shorthand-error](core/literals/json-literal-lone-shorthand-error.reml) | 拒否 `type.record.literal.lone_shorthand` |
| [値と型](../values-and-types.md) | [raw-string-ok](core/literals/raw-string-ok.reml) | 受理 |
| [値と型](../values-and-types.md) | [record-lone-shorthand-error](core/literals/record-lone-shorthand-error.reml) | 拒否 `type.record.literal.lone_shorthand` |
| [値と型](../values-and-types.md) | [json-literal-interpolated-key-error](core/literals/json-literal-interpolated-key-error.reml) | 拒否 `parser.record.interpolated_key` |
| [値と型](../values-and-types.md) | [map-literal-duplicate-error](core/literals/map-literal-duplicate-error.reml) | 拒否 `type.record.literal.duplicate_field` |
| [値と型](../values-and-types.md) | [json-scalar-error](core/literals/json-scalar-error.reml) | 拒否 `type.mismatch` |
| [トレイト](../traits.md) | [prop-ok](core/prop/prop-ok.reml) | 受理、終了値 50 |
| [トレイト](../traits.md) | [prop-impure-error](core/prop/prop-impure-error.reml) | 拒否 `effects.contract.mismatch` |
| [値と型](../values-and-types.md) | [generic-memory-layout-ok](core/runtime/generic-memory-layout-ok.reml) | 受理 |
| [値と型](../values-and-types.md) | [generic-record-alias-nested-ok](core/runtime/generic-record-alias-nested-ok.reml) | 受理、終了値 42 |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、値・式・型に移した旧基本例と規則別の入力 176 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
