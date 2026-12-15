# 本体だけでの再現手順

[再編計画](README.md)の完了条件を macOS arm64 で確かめる。新規取得した本体のルートから実行する。研究用のリポジトリ、以前の成果物や専用の試験ログは使わない。ネイティブソースの検査は Git の HEAD を参照するため、対象の変更がそのコミットに入っていることを確認する。

## 作業領域と基本検査

[開発環境の準備](../../../docs/guides/tooling/macos-development-setup.md)に従い LLVM 19、MLIR、PCRE2 と Node.js 24 を用意する。以下は[作業領域](../../storage/README.md)を分ける例。作業用のシェルを開き、各段階を同じシェルで実行する。

```sh
export REML_WORK_ROOT="${REML_WORK_ROOT:-$PWD/build/work}"
mkdir -p "$REML_WORK_ROOT/runs" "$REML_WORK_ROOT/targets"
df -h "$REML_WORK_ROOT"
eval "$(dev/toolchains/setup-macos-toolchain.sh --env)"
work=$(mktemp -d "$REML_WORK_ROOT/runs/reml-check.XXXXXXXX")
export CARGO_TARGET_DIR="$work/target" TMPDIR="$work/tmp"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}" CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
mkdir -p "$CARGO_TARGET_DIR" "$TMPDIR" "$work/bin" "$work/lib"
cargo metadata --locked --no-deps --format-version 1 | jq '{target_directory, build_directory}'
test ! -e docs/notes && test ! -e docs/plans
cargo xtask check
cargo xtask docs check
cargo xtask native-sources check
cargo xtask test libraries/std/parse
cargo xtask stdlib-contract check
node dev/scripts/quality_gate/run.mjs --lane fast --cleanup dry-run
```

## 配布時のファイル配置と実行

新規取得した作業コピーでは、C ランタイムを `runtime/native/build/` に作る。このディレクトリは Cargo の出力先とは別に空き容量を確認する。以下ではデバッグ用バイナリで配布配置を検証する。署名や公開は含まない。

```sh
make -C runtime/native -j4 runtime
cargo build --locked --manifest-path runtime/Cargo.toml
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml --bin reml_mir_dap
cp "$CARGO_TARGET_DIR/debug/"{reml,reml_frontend,reml_backend,reml_mir_dap} "$work/bin/"
cp runtime/native/build/libreml_runtime.a "$work/lib/libreml_runtime_native.a"
cp "$CARGO_TARGET_DIR/debug/libreml_runtime.a" "$work/lib/libreml_runtime_rust.a"
cargo xtask clean-artifacts --dry-run
cargo xtask clean-artifacts
export REML_CLI="$work/bin/reml"
export REML_FRONTEND="$work/bin/reml_frontend" REML_BACKEND="$work/bin/reml_backend"
export REML_RUNTIME_PATH="$work/lib/libreml_runtime_native.a"
export REML_RUST_RUNTIME_PATH="$work/lib/libreml_runtime_rust.a"
"$REML_CLI" --version
"$REML_CLI" run --engine mir -c 'fn main() -> Int { 0 }'
cargo xtask test spec/effects
cargo xtask test spec/control
cargo xtask test tests/parity
REML_DISTRIBUTION_DIR="$work" cargo xtask distribution check
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test propagation_scope
cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope --test documented_arrays
cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope -- --ignored --exact propagation_aot
```

[配布検査](../../../tests/distribution/README.md)で CLI とデバッガを起動し、[比較試験](../../xtask/mlir/README.md)の5例それぞれで3条件が期待値と一致し、保存した結果の再判定にも成功することを確認する。最後の AOT 試験は通常の試験から除外されるので、実行件数が1件であることも確認する。

## 原稿と作例

```sh
npm ci --prefix docs/site/generator
cargo xtask docs build
cargo xtask docs test
```

`cargo xtask docs check` では Pandoc（`PANDOC` で指定可）を使う。`cargo xtask docs test` は既存の[未解決の問題](open-issues.md)も検出する。書籍の同期検査は原稿と作例を照合する。書籍のプログラム自体の実行結果は別に記録する。[公式サイト](../../../docs/site/generator/README.md)のビルドではページ、アンカー、原稿へのリンクを検査する。[GUI とゲームの例](../../../docs/examples/README.md)は描画ライブラリを準備した環境で検査し、省略された例は成功件数に含めない。
