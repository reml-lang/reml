# std.errors のエラーと診断

エラーの構築子、診断の文脈、位置情報と公開順を照合する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/errors.json) · [実装](../../../runtime/src/diagnostics/) · [ABI](../../../runtime/src/stdlib/errors/abi.rs) · [例](../../../tests/examples/practical/std_system_diagnostics/) · [型検査](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_errors_second_boundaries::
```
