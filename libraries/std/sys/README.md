# std.sys の OS の宣言

OS が標準で備えるライブラリの関数を、C の名前と型のまま宣言する。処理や確保は置かない。

[利用者向けの契約](reference.md) · [macOS の宣言](macos.reml) · [例](../../../tests/examples/runtime_smoke/std-sys-macos-foundation-nsstring-smoke.reml) · [型検査への登録](../../../compiler/analysis/src/typeck/driver/source_modules/embedded.rs) · [`@link` の検査](../../../dev/xtask/src/structure_check/library_layers/sources.rs)

宣言は使うものだけを手で書く。OS のヘッダーと、引数と戻り値の型、整数の幅を照らし合わせる。OS を加えるときは `linux.reml` か `windows.reml` を作り、型検査に登録する。

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path tools/reml/Cargo.toml --test runtime_samples
cargo xtask structure-check
```
