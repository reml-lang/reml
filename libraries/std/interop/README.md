# std.interop の外部関数との連携

外部関数のシグネチャと受け渡す値の所有権を宣言する。ポインタの操作は実行基盤で扱う。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/interop.json) · [実装](../../../runtime/src/native/) · [ABI](../../../runtime/src/stdlib/interop/abi.rs) · [例](../../../tests/examples/runtime_smoke/authoring-interop-ffi-signature-aot-smoke.reml) · [型検査](../../../compiler/frontend/tests/typeck_p13_interop_first_types.rs) · [適合例と期待値](tests/) · [外部呼び出しの契約](../../../compiler/contracts/data/stdlib/v3/families/interop-platform.json)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p13_interop_first_types::
```
