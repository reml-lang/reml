# std.encode のデータの符号化

値の変換とサイズ上限の検査をライブラリで行う。ランタイムはハンドルの寿命と ABI バッファの受け渡しを管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/encode.json) · [実装](src/mod.rs) · [ABI](../../../runtime/src/encode_codec.rs) · [例](../../../tests/examples/practical/std_encode/) · [型検査](../../../compiler/frontend/tests/std_encode_practical_samples.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_encode_practical_samples::
```
