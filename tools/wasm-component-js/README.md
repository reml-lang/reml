# WebAssembly Component JavaScript interop

Remlの`wasm32-wasip2` componentを`jco`でJavaScript moduleへ変換し、Node.js hostから呼び出すinterop smokeを保持します。生成componentと一時transpile出力は追跡せず、実行時に一時ディレクトリへ作成します。

```bash
cargo build --manifest-path tools/reml/Cargo.toml --bin reml
npm --prefix tools/wasm-component-js ci
tools/wasm-component-js/run-component-interop.sh
```

入力例は[`tests/examples/wasm/component_scalar_library.reml`](../../tests/examples/wasm/component_scalar_library.reml)、host処理は`run-interop.mjs`です。
