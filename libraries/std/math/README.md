# std.math の数値演算

演算の宣言をここに置き、数値表現と統計計算は [数値処理](../numeric/README.md)で管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/math.json) · [実装](../numeric/src/) · [ABI](../../../runtime/src/stdlib/math/abi.rs) · [例](../../../tests/examples/practical/std_math/) · [型検査](../../../compiler/frontend/tests/std_math_practical_samples.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_math_practical_samples::
```
