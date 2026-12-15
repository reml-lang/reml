# `try` による失敗の伝播

[失敗と後始末の規則](../../failure-and-cleanup.md)と[移行ガイド](../../../../docs/guides/tooling/try.md)に対応する入力。[規則上の期待値](../expectations.json)には警告・終了値・後始末の出力順を収める。

| 入力 | 確かめること |
| --- | --- |
| [block-current.reml](block-current.reml) | 中間の失敗を自動伝播しない。警告 `migration.try_block.intermediate`、後始末の順序、終了値 11 |
| [block-expanded.reml](block-expanded.reml) | 明示的に失敗を伝播したときの後始末と終了値 42 |
| [loop-result.reml](loop-result.reml) | ループの結果を伝播したときの終了値 42 |
| [related-check.reml](related-check.reml) | MIR は `unsafe` を拒否する。安全な形では MIR でも、原文では AOT でも終了値 42 |

[解析と整形](../../../../compiler/frontend/tests/propagation_scope.rs)、[LSP](../../../../tools/lsp/src/server/propagation/tests.rs)、[MIR と AOT](../../../../tools/reml/tests/propagation_scope.rs) で同じ入力を利用する。
