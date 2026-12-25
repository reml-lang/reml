# std.text の文字列と Unicode

文字列操作、表示幅、正規化を実装する。構文解析と共有する文字判定、ロケール識別子、エラーの分類は [text-core](../../../compiler/text-core/README.md)で管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/text.json) · [実装](src/) · [ABI](../../../runtime/src/stdlib/text/abi.rs) · [例](../../../tests/examples/practical/std_text/) · [型検査](../../../compiler/frontend/tests/std_text_practical_samples.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_text_practical_samples::
```
