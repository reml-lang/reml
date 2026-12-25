# 数値処理

[数値表現、精度、統計、金融計算](src/)を実装する。公開名は [std.math の宣言](../math/api/)と[生成した契約](../../../compiler/contracts/data/stdlib/v3/families/math.json)に従う。[固定幅整数の規則](../../../compiler/analysis/model/src/fixed_integer_semantics.rs)は定数評価と実行時に共有し、[変換 ABI](../../../runtime/src/numeric/checked_convert.rs)でエラーを処理する。

[利用例](../../../tests/examples/practical/std_math/) · [適合例](tests/matrix/) · [期待値](tests/expected/) · [数値型の試験](../../../compiler/frontend/tests/canonical_numeric_identity.rs) · [生成と検査](../README.md)

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test language canonical_numeric_identity::
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- numeric::
```
