#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${REML_E2E_OUT_DIR:-${ROOT}/tmp/fiber-e2e}"

mkdir -p "${OUT_DIR}"

run_case() {
  local label="$1"
  local input="$2"
  local expected_exit="$3"
  local expected_diag="$4"
  local expected_audit="$5"
  shift 5

  local log_path="${OUT_DIR}/${label}.log"
  : >"${log_path}"

  local cmd="REML_E2E_INPUT=\"${input}\" REML_E2E_APPEND=\" \" REML_E2E_EXPECT_EXIT=${expected_exit} REML_E2E_USE_RUST_RUNTIME=1 REML_E2E_OP_LEVEL_SAMPLE=0 REML_E2E_HANDLER_ENV_SAMPLE=0 REML_E2E_OP_LEVEL_USE_RUST_RUNTIME=0 REML_EFFECT_LOG_PATH=\"${log_path}\" $* \"${ROOT}/tests/e2e/run_effects_e2e.sh\""
  echo "==> ${cmd}"
  bash -lc "${cmd}"

  if [[ -n "${expected_diag}" ]]; then
    if ! grep -Fq "[diagnostic] ${expected_diag}" "${log_path}"; then
      echo "${label} failed: expected diagnostic '${expected_diag}' not found" >&2
      echo "==> log (${log_path})" >&2
      cat "${log_path}" >&2
      exit 1
    fi
  fi

  if [[ -n "${expected_audit}" ]]; then
    if ! grep -Fq "${expected_audit}" "${log_path}"; then
      echo "${label} failed: expected audit pattern '${expected_audit}' not found" >&2
      echo "==> log (${log_path})" >&2
      cat "${log_path}" >&2
      exit 1
    fi
  fi
}

run_case \
  "thread_fiber_min" \
  "${ROOT}/tests/e2e/thread_fiber_min.reml" \
  0 \
  "" \
  "\"fiber.result_kind\":\"value\""

run_case \
  "thread_fiber_result_kind_null" \
  "${ROOT}/tests/e2e/thread_fiber_result_kind_null.reml" \
  0 \
  "" \
  "\"fiber.result_kind\":\"null\""

run_case \
  "thread_fiber_result_kind_unknown" \
  "${ROOT}/tests/e2e/thread_fiber_result_kind_unknown.reml" \
  0 \
  "" \
  "\"fiber.result_kind\":\"unknown\"" \
  "REML_FIBER_RESULT_KIND_UNKNOWN=1"

run_case \
  "thread_fiber_panic_unknown" \
  "${ROOT}/tests/e2e/thread_fiber_panic_unknown.reml" \
  1 \
  "" \
  "\"fiber.result_kind\":\"unknown\"" \
  "REML_THREAD_PANIC=1"

run_case \
  "thread_join_double" \
  "${ROOT}/tests/e2e/thread_join_double.reml" \
  1 \
  "effects.thread.join_invalid" \
  ""

run_case \
  "thread_spawn_fail" \
  "${ROOT}/tests/e2e/thread_spawn_fail.reml" \
  1 \
  "effects.thread.spawn_failed" \
  "" \
  "REML_THREAD_SPAWN_FAIL=1"

run_case \
  "thread_tls_mismatch" \
  "${ROOT}/tests/e2e/thread_tls_mismatch.reml" \
  0 \
  "effects.contract.stage_mismatch" \
  "" \
  "REML_FIBER_TLS_DISABLED=1"
