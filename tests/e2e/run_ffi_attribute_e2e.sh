#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="$(mktemp -d "${TMPDIR:-/tmp}/reml-ffi-attribute-e2e.XXXXXX")"
trap 'rm -rf "${OUT_DIR}"' EXIT

MIR_PATH="${OUT_DIR}/native_sum.mir.json"
LLVM_PATH="${OUT_DIR}/native_sum.ll"
BIN_PATH="${OUT_DIR}/native_sum"
SOURCE_PATH="${ROOT}/tests/e2e/ffi_attribute_native_sum.reml"
C_PATH="${ROOT}/tests/e2e/ffi_attribute_native_sum.c"

if [[ -n "${REML_CLANG:-}" ]]; then
  CLANG="${REML_CLANG}"
elif [[ "$(uname -s)" == "Darwin" ]]; then
  CLANG="/usr/bin/clang"
elif command -v clang-19 >/dev/null 2>&1; then
  CLANG="clang-19"
else
  CLANG="clang"
fi

cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
  --emit-mir "${MIR_PATH}" \
  --output json \
  "${SOURCE_PATH}"

grep -q '"extern_binding": "sum"' "${MIR_PATH}"

cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
  --mir "${MIR_PATH}" \
  --emit-llvm "${LLVM_PATH}" \
  --target native

grep -q 'declare i64 @native_sum(i64, i64)' "${LLVM_PATH}"
grep -q 'call i64 @native_sum(i64 20, i64 22)' "${LLVM_PATH}"

"${CLANG}" "${LLVM_PATH}" "${C_PATH}" -o "${BIN_PATH}"

set +e
"${BIN_PATH}"
EXIT_CODE="$?"
set -e

if [[ "${EXIT_CODE}" -ne 42 ]]; then
  echo "FFI sentinel returned ${EXIT_CODE}; expected 42" >&2
  exit 1
fi

echo "FFI attribute E2E passed: check -> Typed -> MIR -> LLVM -> link -> call (exit 42)"
