# Wasm コンポーネントの生成

[変換処理](src/lib.rs) は Core Wasm モジュールと WIT からライブラリと WASI コマンドを生成し、公開名とインポートを検査します。共有する [WASI コマンドの WIT](../../../runtime/abi/wit/reml-wasi-command/command.wit) を変更した場合は、公開名とアダプターの整合を確認します。

[Core モジュールのビルドとリンク](../../execution/src/engines/core_wasm.rs)、[ライブラリ実行](../../execution/src/engines/component_wasm.rs)、[WASI コマンド実行](../../execution/src/engines/wasi_component.rs)が変換の前後を担当します。変換の単独試験には Wasmtime や LLVM を使いません。

```sh
cargo test --locked -p reml_wasm_codegen
cargo test --locked --manifest-path compiler/execution/Cargo.toml --lib engines::component_wasm
```
