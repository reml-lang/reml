# Reml CLI と MIR デバッガ

[English](README.md)

プログラムの実行やプロジェクトの作成は [`reml` の使い方](../../docs/guides/tooling/reml-cli-current.ja.md)を参照してください。公開コマンドは [`reml`](src/main.rs) です。`reml_frontend` などの内部コマンドは開発と検査に使います。

CLI は引数を読み取り、[ドライバー](../../compiler/driver/README.md)に実行条件の判定を依頼し、[実行エンジン](../../compiler/execution/README.md)から受け取った結果と診断を表示します。`reml debug --dap` と[単独のデバッガ](src/debug.rs)は[同じ通信処理](src/mir_dap.rs)を使います。

## ビルドと試験

リポジトリのルートで CLI、デバッガ、[補助コマンド](src/bin/)をビルドし、バージョンと通信手順を確認します。

```sh
cargo build --locked --manifest-path tools/reml/Cargo.toml --bins
cargo run --locked --manifest-path tools/reml/Cargo.toml --bin reml -- --version
cargo test --locked --manifest-path tools/reml/Cargo.toml --test reml_cli_shell --test mir_dap_protocol
```

## 実行方式の比較と配布検査

[開発環境の準備](../../dev/guide/reorganization/reproduce.md)に従ってフロントエンド、LLVM バックエンド、C と Rust のランタイムを用意し、上の手順で CLI とデバッガをビルドします。ルートから次のコマンドを実行します。

```sh
cargo xtask test tests/parity
cargo xtask distribution check
```

- [失敗伝播の比較](../../tests/parity/README.md)では MIR と AOT の終了値・出力・拒否理由を照合します。LLVM JIT を含める場合は `--features orc-jit --bins` でビルドし、`REML_PARITY_JIT=1` を設定します。
- [配布配置の検査](../../tests/distribution/README.md)では LLVM 19 と MLIR を使います。`REML_DISTRIBUTION_DIR` に配布物の `bin/` と `lib/` の親を指定できます。未指定ならビルド済みのファイルをソースツリー外の一時領域にコピーし、CLI、デバッガの両起動経路、MIR、LLVM と MLIR の実行結果を検査します。
- 成果物を個別に指定する場合は `REML_CLI`、`REML_MIR_DAP`、`REML_FRONTEND`、`REML_BACKEND`、`REML_RUNTIME_PATH`（C）、`REML_RUST_RUNTIME_PATH`（Rust）を使います。共通の `CARGO_TARGET_DIR` を使っている場合、Rust の既定の探索先はその下の `debug/` です。

## コマンドを変更するとき

[CLI の入口](src/cli/reml.rs)から[振り分け処理](src/cli/reml/dispatch.rs)をたどります。各コマンドの引数と表示は [`src/cli/reml/`](src/cli/reml/) で管理します。実行方式に固有の処理は[各エンジン](../../compiler/execution/src/engines/)に置き、CLI への依存を避けます。

| 変更する処理 | 実装と注意点 |
| --- | --- |
| 実行とビルド | [引数](src/cli/reml/run_build_arguments/)と[実行要求](src/cli/reml/run_build_command/)を分けます。インライン入力の一時ファイルは結果を表示する前に片付けます。 |
| 試験の選択と実行 | [一覧](src/cli/reml/test_list/)は試験を実行しません。[試験コマンド](src/cli/reml/test_command/)は選んだ試験を [MIR](../../compiler/execution/src/testing.rs) や [AOT](src/cli/reml/aot_tests/) に渡します。 |
| 試験結果 | [終了状態と制限時間](src/cli/reml/test_support/)、[履歴](src/cli/reml/test_history.rs)、[JUnit 出力](src/cli/reml/junit_report/)を個別に扱います。再現に必要な情報を保存してから結果を表示します。 |
| 外部ツールの起動 | [探索と入出力](src/cli/reml/subsystem/)を使います。環境変数で指定した実行ファイルが無効なら探索を打ち切ります。 |
| 公開コマンド | [ヘルプ](src/cli/reml/help/)と[補完](src/cli/reml/completion_command/)が提供段階に合っているか確認します。 |

文書中のコマンドを変えたときは `ruby dev/scripts/audit_reml_cli_surface.rb` で[掲載箇所の一覧](cli-surface-baseline.json)を照合します。意図した差分だけなら `--write` を付けて更新し、再度照合してください。
