# 配布配置からの動作確認

[開発環境の準備](../../dev/guide/reorganization/reproduce.md)に従って C と Rust のランタイム、フロントエンド、LLVM バックエンドを構築します。LLVM 19 の `opt`、`llc`、`clang`、`mlir-opt`、`mlir-translate` を実行できるようにします。

```sh
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml --bin reml_mir_dap
cargo xtask distribution check
```

[検査処理](../../dev/xtask/src/distribution.rs)はソースツリーの外の一時領域に次の構成を用意し、検査後に片付けます。既存の配布物を使う場合は `REML_DISTRIBUTION_DIR` に `bin/` と `lib/` の親ディレクトリを指定します。必須ファイルの欠落や配布物の外へのリンクは失敗になります。

| 配置 | 自動配置の既定の入力 | 入力を指定する変数 |
| --- | --- | --- |
| `bin/reml` | `tools/reml/target/debug/reml` | `REML_CLI` |
| `bin/reml_mir_dap` | CLI と同じ場所 | `REML_MIR_DAP` |
| `bin/reml_frontend` | `compiler/frontend/target/debug/reml_frontend` | `REML_FRONTEND` |
| `bin/reml_backend` | `compiler/backend/llvm/target/debug/reml_backend` | `REML_BACKEND` |
| `lib/libreml_runtime_native.a` | `runtime/native/build/libreml_runtime.a` | `REML_RUNTIME_PATH` |
| `lib/libreml_runtime_rust.a` | `runtime/target/debug/libreml_runtime.a` | `REML_RUST_RUNTIME_PATH` |

`CARGO_TARGET_DIR` を設定している場合、Rust の成果物はその下の `debug/` から読みます。上表の個別指定が優先です。LLVM と MLIR は外部ツールを使うため、この試験で確認する範囲は Reml の配布配置です。署名や OS 固有のパッケージングは[配布手順](../../dev/release/README.md)で扱います。

1. CLI の版、デバッガの単独起動と `reml debug --dap` での初期化応答を確認します。
2. [MIR の入力](../examples/execution/scalar_zero.reml)を一時領域にコピーし、配布した CLI とフロントエンドで実行します。フロントエンドの指定を存在しないパスに変えたときは開発用バイナリに切り替わらず、起動不能の診断が返ることも検査します。
3. [公開例の比較](../../dev/xtask/mlir/README.md)の `public-smoke` と `replay` を使います。5例をそれぞれ同じ入力位置で直接 LLVM、MLIR 変換、MLIR 最適化の3条件で実行し、生成した MIR と実行結果、期待値を照合します。保存した結果を再判定します。
