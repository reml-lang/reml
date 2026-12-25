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
| [式と評価](../expressions.md) | [bnf-ifexpr-blocks-ok](core/control_flow/bnf-ifexpr-blocks-ok.reml) | 受理 |
| [式と評価](../expressions.md) | [bnf-loopexpr-break-value-ok](core/control_flow/bnf-loopexpr-break-value-ok.reml) | 受理 |
| [式と評価](../expressions.md) | [bnf-whileexpr-condition-bool-ok](core/control_flow/bnf-whileexpr-condition-bool-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-guard-ok](core/active_patterns/bnf-activepattern-guard-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-partial-ok](core/active_patterns/bnf-activepattern-partial-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-activepattern-return-contract-error](core/active_patterns/bnf-activepattern-return-contract-error.reml) | 拒否 `pattern.active.return_contract_invalid` |
| [パターン](../patterns.md) | [bnf-match-binding-duplicate](core/match_expr/bnf-match-binding-duplicate.reml) | 拒否 `pattern.binding.duplicate_name` |
| [パターン](../patterns.md) | [bnf-match-range-bound-inverted](core/match_expr/bnf-match-range-bound-inverted.reml) | 拒否 `pattern.range.bound_inverted` |
| [パターン](../patterns.md) | [bnf-match-range-inclusive-ok](core/match_expr/bnf-match-range-inclusive-ok.reml) | 受理 |
| [パターン](../patterns.md) | [bnf-match-slice-multiple-rest](core/match_expr/bnf-match-slice-multiple-rest.reml) | 拒否 `pattern.slice.multiple_rest` |
| [型推論](../type-inference.md) | [bnf-inference-let-generalization-ok](core/type_inference/bnf-inference-let-generalization-ok.reml) | 受理 |
| [型推論](../type-inference.md) | [bnf-inference-value-restriction-error](core/type_inference/bnf-inference-value-restriction-error.reml) | 拒否 `language.inference.value_restriction` |
| [型推論](../type-inference.md) | [bnf-fndecl-return-inference-error](core/type_inference/bnf-fndecl-return-inference-error.reml) | 拒否 `language.inference.return_conflict` |
| [式と評価](../expressions.md) | [constructor-value-ok](core/runtime/constructor-value-ok.reml) | 受理、終了値 43 |
| [式と評価](../expressions.md) | [main-result-err](core/runtime/main-result-err.reml) | 受理、終了値 1 |
| [式と評価](../expressions.md) | [unknown-member-error](core/runtime/unknown-member-error.reml) | 拒否 `language.scope.unresolved_ident` |
| [式と評価](../expressions.md) | [function-duplicate-error](core/runtime/function-duplicate-error.reml) | 拒否 `language.function.duplicate` |
| [トレイト](../traits.md) | [split-impl-ok](core/runtime/split-impl-ok.reml) | 受理、終了値 16 |
| [トレイト](../traits.md) | [inherent-method-duplicate-error](core/runtime/inherent-method-duplicate-error.reml) | 拒否 `language.impl.method_duplicate` |
| [トレイト](../traits.md) | [prop-ok](core/prop/prop-ok.reml) | 受理、終了値 50 |
| [トレイト](../traits.md) | [prop-impure-error](core/prop/prop-impure-error.reml) | 拒否 `effects.contract.mismatch` |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、値・式・型に移した旧基本例と規則別の入力 176 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
