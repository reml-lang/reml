# ローカル検査と配布前の検証

[English](README.md)

共有前にリポジトリのルートで `review` を実行します。必要なツールは Rust stable、Git、Node.js 24 です。プッシュ時やプルリクエスト作成時の自動検査、定期実行はありません。

```bash
bash dev/ci/check-local.sh review
bash dev/ci/check-local.sh --help
```

`review` は端末固有の情報、大容量ファイル、ワークフローの参照先、文書リンクを確認し、検査ツールの試験も実行します。リンクの検査結果は `reports/local-review/links/` に保存します。実装の変更には[基本検査](../xtask/README.ja.md)と対象分野の試験を追加してください。

## 分野別の検査

[作業領域](../storage/README.md)と[ツール](../guide/reorganization/reproduce.md)を準備し、`bash dev/ci/check-local.sh frontend` のように対象を指定します。検査に失敗すると終了値は非ゼロになります。

| 対象 | 検査内容と準備 |
| --- | --- |
| `frontend`、`backend`、`runtime` | 各クレートの整形、試験、Clippy。ランタイムの機能別・全機能の確認には `features` を使う |
| `config` | 設定差分、設定ファイルとスキーマ、標準パーサーの型 |
| `examples` | [仕様と実用例](../examples/README.md)の両スイート。一方が失敗しても両方を実行する |
| `mir`、`jit` | ビルド済みの CLI と jq を使う。CLI は `REML_CLI` で指定できる。後者には LLVM 19 と ORC 対応の CLI・実行器、両ランタイムが必要 |
| `language` | 言語実装例の登録、実行器、方式間の差分と追加試験。ORC の準備は `jit` と同じ |
| `reliability` | 複合例、資源上限、検証記録。各クレートの通常の debug 出力にフロントエンド、バックエンド、MIR インタープリター、CLI、両ランタイムを用意する |
| `audio` | [音声 SDK](../../libraries/native/tests/audio/README.md)の `REML_AUDIO_MINIAUDIO_DIR` とビルド済みの `REML_FRONTEND` を用意する。機器を開かずに合成・WAV と GUI の組合せを確認する |
| `ide` | 初回と依存更新時に `npm ci --prefix tools/ide/desktop` で準備し、型と起動を確認する |

## 既存コマンドを直接使う検査

| 変更箇所 | コマンド |
| --- | --- |
| 文書・書籍 | Pandoc を用意して `cargo xtask docs check`。CLI で実行する場合は `cargo xtask docs test` |
| [公式サイト](../../docs/site/generator/README.ja.md) | `npm ci --prefix docs/site/generator` の後に `cargo xtask docs build` |
| 標準 API | `cargo xtask stdlib-contract check`、`cargo xtask structure-check` |
| 高速回帰試験 | `node dev/scripts/quality_gate/run.mjs --lane fast --cleanup dry-run --target-total-gb 30` |
| プラグイン | ripgrep と Python 3 を用意し、`bash dev/ci/check-phase4-plugin-exit.sh` |
| 非同期処理 | `bash tests/e2e/verify_async_regression_matrix.sh`。全件は先頭に `REML_E2E_MATRIX=full REML_E2E_MATRIX_RUNTIME=both` を付ける |
| [ネイティブライブラリ](../../libraries/native/tests/README.md) | `cargo xtask native-sources check` の後、対象 OS の描画・入力・支援技術の試験を選ぶ |
| AOT の実行ファイルの大きさ（macOS） | `cargo build --locked --release --manifest-path runtime/Cargo.toml --lib` の後に `python3 dev/ci/verify-executable-size.py` |
| AOT の実行ファイルが読み込む共有ライブラリ（macOS） | `cargo xtask structure-check executables` |
| C ABI | `bash dev/examples/run_examples.sh --suite native`、`bash tests/e2e/run_ffi_attribute_e2e.sh` |
| [方式比較と配布](../xtask/README.ja.md) | `cargo xtask test tests/parity`、`cargo xtask distribution check`。JIT を含めるときは `REML_PARITY_JIT=1` |
| [MLIR](../xtask/mlir/README.md) | `cargo xtask mlir-compare smoke <新規ディレクトリ>`。全例と再判定はリンク先を参照 |
| Wasm と WASI | `bash dev/examples/run_wasm_examples.sh`。JS 連携は `npm ci --prefix tools/wasm-component-js` の後に `bash tools/wasm-component-js/run-component-interop.sh` |
| ブラウザー | `npm ci --prefix tools/wasm-browser`、`tools/wasm-browser/node_modules/.bin/playwright install chromium webkit`、`npm test --prefix tools/wasm-browser` |

## 別環境で配布物を検証する

対象 OS が手元にないときや、配布前にビルド環境への依存を調べるときは GitHub Actions の[ネイティブ AOT の実機検証](../../.github/workflows/native-aot.yml)を手動で実行する。ブランチと対象を一つ選ぶ。

- `linux-x86-64` または `linux-arm64` で ELF、`macos-x86-64` で Intel Mac の Mach-O、`windows-x86-64` で Windows の PE と配布パッケージを検査する。
- 対象環境でビルドし、別のランナーに復元してハッシュと実行結果を照合する。検査用の成果物は3日間保管する。公開や配布は行わない。
- 対象 OS の実機がある場合と macOS arm64 は[ローカルでの検証手順](native-aot/README.md)を使う。
