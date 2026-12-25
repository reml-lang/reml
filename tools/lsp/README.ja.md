# Reml の言語サーバー

[English](README.md)

[エディターの設定](../../docs/guides/lsp/lsp-integration.md)で起動コマンドに `reml lsp --stdio` を指定します。Rust からは `reml_lsp` として利用できます。ソースの解析には CLI やフォーマッタと[共通の処理](../../compiler/syntax/src/analysis.rs)を使います。

| 担当 | 参照先 |
| --- | --- |
| JSON-RPC の読み書きとセッション | [フレーム](src/frame.rs)、[応答](src/protocol.rs)、[文書状態](src/session.rs) |
| 診断、定義、補完、リネーム | [リクエスト処理](src/server.rs)、[プロジェクトのソース](src/server/project.rs) |
| 標準 API の表示 | [補完とホバー](src/server/standard_api.rs)、[宣言から署名を確認する手順](../../libraries/std/parse/README.md)、[候補と割り当て量の比較](tests/public_protocol.rs) |
| 整形 | [LSP の編集範囲](src/server/formatting.rs)、[共通の整形](../fmt/README.ja.md) |
| 既定の設定 | [設定ファイル](config/default.json)、[読み込み](../../compiler/frontend/src/bin/reml_frontend/lsp_settings.rs) |

## 動作確認

サーバーを単独で起動すると、標準入力からのリクエストを待ちます。

```sh
cargo run --locked --manifest-path tools/lsp/Cargo.toml --bin reml-lsp
```

試験は全体を実行するか、文書の読み込みと通信に絞って実行できます。

```sh
cargo xtask test tools/lsp
cargo test --locked --manifest-path tools/lsp/Cargo.toml --test public_protocol --test lsp_dispatch_documents
```

試験に時間がかかる場合は `CARGO_PROFILE_TEST_OPT_LEVEL=1 cargo xtask test tools/lsp` で試験用ビルドを最適化できます。

[クライアント互換試験](tests/client_compat/README.md)は JSON のサンプルを使います。CLI と LSP の診断を比較するには、各ケースの `# lsp-fixture:` に比較先のファイル名を指定し、一覧を[差分生成スクリプト](tests/client_compat/scripts/report-fixture-diff.mjs)の第3引数に渡します。
