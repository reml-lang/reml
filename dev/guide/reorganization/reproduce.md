# 本体だけでの再現手順

[再編計画](README.md)の完了条件を macOS arm64 で確かめる。新規取得した本体のルートから実行する。研究用のリポジトリ、以前の成果物や専用の試験ログは使わない。ネイティブソースの検査は Git の HEAD を参照するため、対象の変更がそのコミットに入っていることを確認する。

## 作業領域と基本検査

[開発環境の準備](../../../docs/guides/tooling/macos-development-setup.md)に従い LLVM 19、MLIR、PCRE2 と Node.js 24 を用意する。以下は[作業領域](../../storage/README.md)を分ける例。作業用のシェルを開き、各段階を同じシェルで実行する。

```sh
export REML_WORK_ROOT="${REML_WORK_ROOT:-$PWD/build/work}"
mkdir -p "$REML_WORK_ROOT/runs" "$REML_WORK_ROOT/targets"
df -h "$REML_WORK_ROOT"
eval "$(dev/toolchains/setup-macos-toolchain.sh --env)"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}" CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
work=$(cargo xtask artifacts run --runs "$REML_WORK_ROOT/runs" \
  --input Cargo.lock --input dev/xtask/Cargo.lock --input dev/ci/reproduce.sh \
  --require outputs.jsonl -- bash dev/ci/reproduce.sh check) || exit 1
cat "$work/transcript.log"
cargo xtask clean-artifacts --expired --dry-run --ledger "$work/ledger.json"
```

[再現スクリプト](../../ci/reproduce.sh)の `check` は jq で Cargo の出力先を照合し、`cargo xtask check` を実行する。起動用の xtask は通常の Cargo 出力を使用する。子プロセスの専用出力は新しい実行領域の `target/` に限定する。実行中と失敗時は標準エラーに表示された場所の `transcript.log` を確認する。失敗した実行を再利用せず、新しい領域でやり直す。

[登録と完了の条件](../../storage/README.md#registered-run)に従い、正常終了と証跡の保存を確認した実行だけに期限が付く。保存したい場合は起動時に `--keep` を指定する。

## 配布時のファイル配置と実行

新規取得した作業コピーでは、C ランタイムを `runtime/native/build/` に作る。Cargo の出力先とは別に空きを確認する。`distribution` は基本検査に加えて文書、ネイティブソース、標準ライブラリ、品質検査を実行し、デバッグ用バイナリで配布配置を検証する。署名や公開は含まない。

```sh
mode=distribution
work=$(cargo xtask artifacts run --runs "$REML_WORK_ROOT/runs" \
  --input Cargo.lock --input dev/xtask/Cargo.lock --input dev/ci/reproduce.sh \
  --input runtime/Cargo.lock --input compiler/frontend/Cargo.lock \
  --input compiler/backend/llvm/Cargo.lock --input tools/reml/Cargo.lock \
  --require outputs.jsonl --require bin/reml --require bin/reml_frontend \
  --require bin/reml_backend --require bin/reml_mir_dap \
  --require lib/libreml_runtime_native.a --require lib/libreml_runtime_rust.a \
  -- bash dev/ci/reproduce.sh "$mode") || exit 1
export REML_CLI="$work/bin/reml"
export REML_FRONTEND="$work/bin/reml_frontend" REML_BACKEND="$work/bin/reml_backend"
export REML_RUNTIME_PATH="$work/lib/libreml_runtime_native.a"
export REML_RUST_RUNTIME_PATH="$work/lib/libreml_runtime_rust.a"
"$REML_CLI" run --engine mir -c 'fn main() -> int { 0 }'
```

[配布検査](../../../tests/distribution/README.md)で CLI とデバッガを起動し、[比較試験](../../xtask/mlir/README.md)の5例それぞれで3条件が期待値と一致し、保存した結果の再判定にも成功することを確認する。最後の AOT 試験は通常の試験から除外されるので、実行件数が1件であることも確認する。

## 原稿と作例

配布検査と同じ実行で原稿と作例も検証する場合は、上の `mode=distribution` を `mode=all` に変更する。配布検査に続けてサイトの依存関係を導入し、`cargo xtask docs build` と `cargo xtask docs test` を実行する。

`cargo xtask docs check` では Pandoc（`PANDOC` で指定可）を使う。`cargo xtask docs test` は既存の[未解決の問題](open-issues.md)も検出する。書籍の同期検査は原稿と作例を照合する。書籍のプログラム自体の実行結果は別に記録する。[公式サイト](../../../docs/site/generator/README.md)のビルドではページ、アンカー、原稿へのリンクを検査する。[GUI とゲームの例](../../../docs/examples/README.md)は描画ライブラリを準備した環境で検査し、省略された例は成功件数に含めない。
