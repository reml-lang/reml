# std.collections の永続・可変コンテナ

値はコレクションが保持し、ネイティブ呼び出し時の参照数と解放は ABI が管理する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/collections.json) · [実装](src/) · [ABI](../../../runtime/src/stdlib/collections/abi.rs) · [例](../../../tests/examples/practical/std_collections/) · [型検査](../../../compiler/frontend/tests/std_collections_practical_samples.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_collections_practical_samples::
```
