# std.math の数値演算

演算の宣言をここに置き、数値表現と統計計算は [数値処理](../numeric/README.md)で管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [ベクトルと行列のソース](linear.reml) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/math.json) · [実装](../numeric/src/) · [ABI](../../../runtime/src/stdlib/math/abi.rs) · [例](../../../tests/examples/practical/std_math/) · [型検査](../../../compiler/frontend/tests/example_sources.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。`std.math.linear` は契約データを持たず、[内蔵モジュール](../../../compiler/analysis/src/typeck/driver/source_modules/embedded.rs)としてソースのまま検査とリンクを行う。型は標準の定義として扱い、パッケージの成果物には宣言と実装を書き出さない。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples example_sources::
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_core typeck_embedded_modules::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test reliability_modules linear_
cargo test --locked --manifest-path tools/reml/Cargo.toml --test dependency_types
```
