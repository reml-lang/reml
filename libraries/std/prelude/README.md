# std.prelude の基本の型と反復

基本型と構築子の宣言、反復処理と収集処理を置く。ランタイムと機器に依存しない処理は reml_runtime_core から利用する。

[宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/prelude.json) · [実装](src/) · [ABI](../../../runtime/src/prelude/iter_ffi.rs) · [例](../../../tests/examples/practical/std_iter/) · [型検査](../../../compiler/frontend/tests/typeck_p13_prelude_types.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p13_prelude_types::
```
