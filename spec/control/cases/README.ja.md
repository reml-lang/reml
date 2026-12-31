# 制御・所有権・効果の適合例

[English](README.md)

表の入力をフロントエンドに渡し、受理・警告・拒否の区別と診断コードを確認します。終了値がある例は `reml` で実行します。

```sh
cargo xtask test spec/control
```

効果の宣言、操作、ハンドラ、純粋性に絞るには `cargo xtask test spec/effects` を使います。実験的な効果構文を使う例には、検査時に `--experimental-effects` が付きます。

## 結果の読み方

- [失敗と後始末](try/README.md)では、戻り値と処理の順序を確認します。二つの `defer` を登録した例は、後から登録した処理を先に実行するので、終了値は `2 × 10 + 1 = 21` です。
- バッファの更新競合を検出するのは実行時です。型検査では二つの例をどちらも受理します。
- 診断の文面や行番号は判定に使いません。過去の入力との比較方法は[適合例の実行手順](../../../tests/conformance/core.md)を参照してください。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [束縛と所有権](../bindings-and-ownership.md) | [buffer-generate-and-for](buffer/buffer-generate-and-for.reml) | 受理 |
| [束縛と所有権](../bindings-and-ownership.md) | [buffer-iteration-conflict](buffer/buffer-iteration-conflict.reml) | 受理 |
| [束縛と所有権](../bindings-and-ownership.md) | [bnf-valdecl-let-simple-ok](core/let_binding/bnf-valdecl-let-simple-ok.reml) | 受理 |
| [束縛と所有権](../bindings-and-ownership.md) | [S1-1-B4a-E04-var-reassign](matrix/S1-1-B4a-E04-var-reassign.reml) | 受理 |
| [束縛と所有権](../bindings-and-ownership.md) | [module-var-assign-ok](core/let_binding/module-var-assign-ok.reml) | 受理、終了値 5 |
| [効果と Capability](../effects.md) | [S1-1-B5-E01-effect-decl-basic](matrix/S1-1-B5-E01-effect-decl-basic.reml) | 受理 |
| [効果と Capability](../effects.md) | [bnf-handleexpr-missing-with](core/effect_handlers/bnf-handleexpr-missing-with.reml) | 拒否 `effects.handler.missing_with` |
| [効果と Capability](../effects.md) | [handler-shared-state-ok](core/effect_handlers/handler-shared-state-ok.reml) | 受理、終了値 42 |
| [効果と Capability](../effects.md) | [bnf-attr-pure-perform-error](core/effects/bnf-attr-pure-perform-error.reml) | 拒否 `effects.purity.violated` |
| [効果と Capability](../effects.md) | [effect-limit-ok](core/effects/effect-limit-ok.reml) | 受理、終了値 42 |
| [効果と Capability](../effects.md) | [effect-limit-exceeded-error](core/effects/effect-limit-exceeded-error.reml) | 拒否 `effects.contract.mismatch` |
| [失敗と後始末](../failure-and-cleanup.md) | [block-current](try/block-current.reml) | 警告 `migration.try_block.intermediate`、終了値 11 |
| [失敗と後始末](../failure-and-cleanup.md) | [block-expanded](try/block-expanded.reml) | 受理、終了値 42 |
| [失敗と後始末](../failure-and-cleanup.md) | [loop-result](try/loop-result.reml) | 受理、終了値 42 |
| [失敗と後始末](../failure-and-cleanup.md) | [related-check](try/related-check.reml) | 受理 |
| [失敗と後始末](../failure-and-cleanup.md) | [S1-1-C6-E04-block-defer-lifo](matrix/S1-1-C6-E04-block-defer-lifo.reml) | 受理、終了値 21 |
| [非同期処理とジェネレータ](../suspended-computation.md) | [scope-ok](core/async/scope-ok.reml) | 受理、終了値 7 |
| [非同期処理とジェネレータ](../suspended-computation.md) | [try-spawn-err](core/async/try-spawn-err.reml) | 受理、終了値 1 |
| [非同期処理とジェネレータ](../suspended-computation.md) | [spawn-unjoined-ok](core/async/spawn-unjoined-ok.reml) | 受理、終了値 0 |
| [非同期処理とジェネレータ](../suspended-computation.md) | [braceless-ok](core/async/braceless-ok.reml) | 受理、終了値 42 |
| [非同期処理とジェネレータ](../suspended-computation.md) | [race-with-nested-error](core/async/race-with-nested-error.reml) | 拒否 `parser.syntax.expected_tokens` |
| [非同期処理とジェネレータ](../suspended-computation.md) | [S1-1-B8-E01-conductor-basic](matrix/S1-1-B8-E01-conductor-basic.reml) | 受理 |

## 検査に使う期待値

[旧 ID との対応表](../../../tests/conformance/cases.json)で、以前の試験名から入力を探せます。次のファイルには各入力の期待値を記録しています。

[機械可読の期待値](expectations.json)
