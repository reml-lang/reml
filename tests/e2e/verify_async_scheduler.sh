#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

run_async_suite() {
  local label="$1"
  shift
  echo "==> async scheduler verify (${label})"
  env \
    REML_E2E_OP_LEVEL_SAMPLE=0 \
    REML_E2E_HANDLER_ENV_SAMPLE=0 \
    REML_E2E_ASYNC_WAIT_SAMPLE=1 \
    REML_E2E_ASYNC_TUPLE_SAMPLE=1 \
    REML_E2E_TIME_VIRTUAL_SAMPLE=1 \
    "$@" \
    "$ROOT/tests/e2e/run_effects_e2e.sh"
}

run_async_suite "native" \
  REML_E2E_USE_RUST_RUNTIME=0 \
  REML_E2E_ASYNC_WAIT_USE_RUST_RUNTIME=0 \
  REML_E2E_ASYNC_TUPLE_USE_RUST_RUNTIME=0 \
  REML_E2E_ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME=0

run_async_suite "rust" \
  REML_E2E_USE_RUST_RUNTIME=1 \
  REML_E2E_ASYNC_WAIT_USE_RUST_RUNTIME=1 \
  REML_E2E_ASYNC_TUPLE_USE_RUST_RUNTIME=1 \
  REML_E2E_ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME=1
