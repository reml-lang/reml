#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="$(mktemp -d "${TMPDIR:-/tmp}/reml-ffi-attribute-e2e.XXXXXX")"
trap 'rm -rf "${OUT_DIR}"' EXIT

MIR_PATH="${OUT_DIR}/native_sum.mir.json"
LLVM_PATH="${OUT_DIR}/native_sum.ll"
PACKAGE_DIR="${OUT_DIR}/package"
mkdir -p "${PACKAGE_DIR}/src"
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

"${CLANG}" -c "${C_PATH}" -o "${PACKAGE_DIR}/native_sum.o"
cp "${SOURCE_PATH}" "${PACKAGE_DIR}/src/main.reml"
cat > "${PACKAGE_DIR}/reml.toml" <<'EOF'
[package]
name = "ffi-attribute-native-sum"
version = "0.1.0"

[build]
entry = "src/main.reml"

[ffi]
objects = ["native_sum.o"]
EOF

set +e
cargo run --quiet --manifest-path "${ROOT}/tools/reml/Cargo.toml" --bin reml -- \
  run --engine aot --capability ffi --capability native "${PACKAGE_DIR}"
EXIT_CODE="$?"
set -e

if [[ "${EXIT_CODE}" -ne 42 ]]; then
  echo "FFI sentinel returned ${EXIT_CODE}; expected 42" >&2
  exit 1
fi

echo "FFI attribute E2E passed: check -> Typed -> MIR -> LLVM -> link -> call (exit 42)"
