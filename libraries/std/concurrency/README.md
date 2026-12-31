# std.concurrency のタスクとチャネル

タスク、チャネル、並列処理の効果を宣言し、スケジューラと実行状態を実行基盤で管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/concurrency.json) · [実装](../../../runtime/src/runtime/) · [ABI](../../../runtime/src/stdlib/concurrency/abi.rs) · [例](../../../tests/examples/practical/std_concurrency/) · [型検査](../../../compiler/frontend/tests/example_sources.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples example_sources::
```

## 保留している判断

`TaskScope` で同時に動かすタスクの数と期限には、既定の上限がない。取消しの途中でタスクが増え続ける例が見つかったら、`TaskScopeOptions` に上限を加える。
