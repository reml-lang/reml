#!/usr/bin/env bash

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../../.." && pwd)"
FIXTURE_DIR="${REPO_ROOT}/tests/integration/native/inputs/embedding"
RUNTIME_DIR="${REPO_ROOT}/runtime"
OUTPUT_DIR="$(mktemp -d)"
trap 'rm -rf "${OUTPUT_DIR}"' EXIT

RUNTIME_OUTPUT="${CARGO_TARGET_DIR:-${RUNTIME_DIR}/target}/debug"
cargo build --locked --manifest-path "${RUNTIME_DIR}/Cargo.toml"

case "$(uname -s)" in
  Darwin)
    RUNTIME_ENV=(env "DYLD_LIBRARY_PATH=${RUNTIME_OUTPUT}")
    ;;
  Linux)
    RUNTIME_ENV=(env "LD_LIBRARY_PATH=${RUNTIME_OUTPUT}")
    ;;
  *)
    echo "unsupported host: $(uname -s)" >&2
    exit 1
    ;;
esac

for scenario in basic abi_mismatch unsupported_target; do
  cc \
    -D_POSIX_C_SOURCE=200809L \
    -std=c11 \
    -Wall \
    -Wextra \
    -I"${RUNTIME_DIR}/native/include" \
    "${FIXTURE_DIR}/${scenario}.c" \
    -L"${RUNTIME_OUTPUT}" \
    -lreml_runtime \
    -o "${OUTPUT_DIR}/${scenario}"
  "${RUNTIME_ENV[@]}" "${OUTPUT_DIR}/${scenario}" >"${OUTPUT_DIR}/${scenario}.stdout"
  diff -u "${FIXTURE_DIR}/${scenario}.expected.stdout" "${OUTPUT_DIR}/${scenario}.stdout"
done

echo "native embedding fixtures: ok"
