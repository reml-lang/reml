# 実行方式の比較

`cargo xtask test tests/parity` は[失敗伝播の比較表](propagation.json)にある入力をそれぞれ一つの一時ファイルへコピーし、同じファイルを MIR とネイティブ AOT で実行します。表にある終了値と標準出力を両方で確認し、警告や拒否が必要なときは診断コードも照合します。[CLI の統合試験](../../tools/reml/tests/propagation_scope.rs)の `propagation_mir` と `propagation_aot` もこの表を読みます。

| 条件 | 判定 |
| --- | --- |
| `try.expanded`、`try.block`、`try.pipe`、`try.loop` | 終了値 42、標準出力なし |
| `try.cleanup` | 終了値 11、後始末の順序と移行警告が一致 |
| `try.control` | 終了値 42、内側から外側へ後始末を実行 |
| `try.unsafe` | MIR は `execution.mir.unsafe_policy_denied` で拒否、AOT は引数を出力して 42 で終了 |
| `jit: true` の行 | ORC が有効なときに LLVM JIT でも照合。能力指定がないときは `execution.capability.denied` を検査 |

[配布検査の準備](../distribution/README.md)を使います。比較だけならデバッガは不要です。LLVM JIT は任意で、実行には LLVM 19 と ORC 対応の CLI・補助プロセスが必要です。必須ファイルの欠落、読み取れない入力、空の表、ID の重複は失敗になります。

```sh
cargo xtask test tests/parity
cargo build --locked --manifest-path tools/reml/Cargo.toml --features orc-jit --bins
REML_PARITY_JIT=1 cargo xtask test tests/parity
```
