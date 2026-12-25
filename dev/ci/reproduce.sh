#!/usr/bin/env bash
# dev/guide/reorganization/reproduce.md から artifacts run 経由で呼び出す。
set -euo pipefail
work=${REML_RUN_DIR:?artifacts run で実行してください}
case "${1:-}" in
  check|distribution|all) ;;
  *) echo 'usage: reproduce.sh check|distribution|all' >&2; exit 2 ;;
esac
test -f "$work/ledger.json"
test ! -e "$work/result.json"
test ! -e docs/notes
test ! -e docs/plans
test "$CARGO_TARGET_DIR" = "$work/target"
test "$CARGO_BUILD_BUILD_DIR" = "$work/target"
rustc -Vv
cargo -V
node -v
manifests=(Cargo.toml dev/xtask/Cargo.toml)
if [[ $1 != check ]]; then
  manifests+=(runtime/Cargo.toml compiler/frontend/Cargo.toml compiler/backend/llvm/Cargo.toml tools/reml/Cargo.toml)
fi
for manifest in "${manifests[@]}"; do
  cargo metadata --locked --no-deps --format-version 1 --manifest-path "$manifest" |
    jq -ce --arg path "$manifest" --arg target "$CARGO_TARGET_DIR" '
      select(.target_directory == $target and (.build_directory // .target_directory) == $target)
      | {manifest: $path, target_directory, build_directory}' >> "$work/outputs.jsonl"
done
cargo xtask check
if [[ $1 == check ]]; then exit 0; fi

cargo xtask docs check
cargo xtask native-sources check
cargo xtask test libraries/std/parse
cargo xtask stdlib-contract check
node dev/scripts/quality_gate/run.mjs --lane fast --cleanup dry-run

make -C runtime/native -j4 runtime
cargo build --locked --manifest-path runtime/Cargo.toml
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml --bin reml_mir_dap
cp "$CARGO_TARGET_DIR/debug/"{reml,reml_frontend,reml_backend,reml_mir_dap} "$work/bin/"
cp runtime/native/build/libreml_runtime.a "$work/lib/libreml_runtime_native.a"
cp "$CARGO_TARGET_DIR/debug/libreml_runtime.a" "$work/lib/libreml_runtime_rust.a"
cargo xtask clean-artifacts --dry-run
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
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test language propagation_scope::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope --test documented_arrays
cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope -- --ignored --exact propagation_aot
if [[ $1 == distribution ]]; then exit 0; fi

npm ci --prefix docs/site/generator
cargo xtask docs build
cargo xtask docs test
