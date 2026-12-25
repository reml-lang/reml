# std.testing の試験とアサーション

試験の判定、失敗時の診断、フィクスチャの扱いを照合する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/testing-tooling.json) · [実装](../../../runtime/src/testing.rs) · [ABI](../../../runtime/src/testing.rs) · [例](tests/matrix/) · [型検査](../../../compiler/frontend/tests/typeck_p50_testing_portable_boundaries.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_testing_portable_boundaries::
```
