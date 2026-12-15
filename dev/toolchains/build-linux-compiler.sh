#!/usr/bin/env bash
# Linux ローカルで compiler をビルドし、public CLI の三つの engine を検証する。
set -euo pipefail

repository_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repository_root"
source dev/toolchains/setup-linux-toolchain.sh

make -C runtime/native runtime CC="$CC"
cargo build --locked --manifest-path runtime/Cargo.toml
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bins
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build --locked --manifest-path tools/reml/Cargo.toml --features orc-jit --bins

report_dir="$repository_root/reports/linux-bootstrap"
mkdir -p "$report_dir"
reml="${CARGO_TARGET_DIR:-$repository_root/tools/reml/target}/debug/reml"
runtime_target="${CARGO_TARGET_DIR:-$repository_root/runtime/target}"
export REML_RUNTIME_PATH="$repository_root/runtime/native/build/libreml_runtime.a"
export REML_RUST_RUNTIME_PATH="$(cd "$runtime_target" && pwd -P)/debug/libreml_runtime.a"
"$reml" engine inspect --output json > "$report_dir/engines.json"

run_sample() {
  local engine="$1" name="$2" expected_exit="$3"
  shift 3
  local outcome="$report_dir/$engine-$name.json"
  local actual_exit=0
  local -a capability=()
  if [[ "$engine" == llvm_jit ]]; then
    capability=(--capability jit)
  fi
  "$reml" run --engine "$engine" "${capability[@]}" \
    --outcome-contract-version 2 --outcome "$outcome" "$@" || actual_exit=$?
  if [[ "$actual_exit" != "$expected_exit" ]]; then
    printf '%s/%s: expected exit %s, got %s\n' "$engine" "$name" "$expected_exit" "$actual_exit" >&2
    return 1
  fi
  python3 - "$outcome" "$expected_exit" "$name" "$engine" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as stream:
    outcome = json.load(stream)
assert outcome["schema"] == "reml.execution.outcome/2", outcome
assert outcome["build_engine"] == sys.argv[4], outcome
assert outcome["termination"] == "exited", outcome
assert outcome["exit_status"] == int(sys.argv[2]), outcome
assert outcome["stdout"] == ("reml-jit-stdout\n" if sys.argv[3] == "println" else ""), outcome
assert outcome["stderr"] == "", outcome
if sys.argv[3] == "inline":
    assert outcome["provenance"]["source"]["logical_id"] == "<command-line>", outcome
PY
  printf '%s/%s: OK (exit %s)\n' "$engine" "$name" "$actual_exit"
}

for engine in mir aot llvm_jit; do
  run_sample "$engine" inline 0 -c 'fn main() -> Int { 0 }'
  run_sample "$engine" math 0 tests/examples/execution/std_math_runtime.reml
  run_sample "$engine" println 0 tests/examples/execution/println_runtime.reml
  run_sample "$engine" string-array 30 tests/examples/execution/string_array_runtime.reml
  run_sample "$engine" string-owner 10 -c 'fn main() -> Int { let message = "reml-" + "linux"; let copy = message; std.text.len(copy) }'
done
printf 'Linux compiler build and smoke checks passed. Reports: %s\n' "$report_dir"
