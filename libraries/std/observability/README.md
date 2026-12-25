# std.observability の構造化ログ

ログ値の検証と秘匿化をライブラリで行い、キューや実行中の購読状態は [ログ出力](../../../runtime/src/observability/logging.rs)で管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/observability.json) · [実装](src/logging_value.rs) · [ABI](../../../runtime/src/stdlib/observability/abi.rs) · [例](../../../tests/examples/runtime_smoke/p50-observability-portable-first-aot-smoke.reml) · [型検査](../../../compiler/frontend/tests/typeck_p50_portable_observability.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_portable_observability::
```
