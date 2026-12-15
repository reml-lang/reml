#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

MATRIX="${REML_E2E_MATRIX:-fast}"
RUNTIME_MODE="${REML_E2E_MATRIX_RUNTIME:-rust}"
JOBS="${REML_E2E_JOBS:-1}"

if [[ "${MATRIX}" != "fast" && "${MATRIX}" != "full" ]]; then
  echo "unknown matrix: ${MATRIX} (expected: fast|full)" >&2
  exit 1
fi

runtime_modes=()
case "${RUNTIME_MODE}" in
  rust) runtime_modes=("rust") ;;
  native) runtime_modes=("native") ;;
  both) runtime_modes=("native" "rust") ;;
  *)
    echo "unknown runtime mode: ${RUNTIME_MODE} (expected: rust|native|both)" >&2
    exit 1
    ;;
esac

commands=()

add_test_cmd() {
  local label="$1"
  local input="$2"
  local expected="$3"
  local use_rust="$4"
  local scheduler="$5"

  local cmd="REML_E2E_INPUT=\"${input}\" REML_E2E_APPEND=\" \" REML_E2E_EXPECT_EXIT=${expected} REML_E2E_USE_RUST_RUNTIME=${use_rust} REML_E2E_OP_LEVEL_SAMPLE=0 REML_E2E_HANDLER_ENV_SAMPLE=0 REML_ASYNC_SCHEDULER=${scheduler} \"${ROOT}/tests/e2e/run_effects_e2e.sh\""
  commands+=("${cmd}")
}

add_suite() {
  local use_rust="$1"
  local scheduler="${2:-1}"

  add_test_cmd "async_await_capture" "${ROOT}/tests/e2e/async_await_capture.reml" 42 "${use_rust}" "${scheduler}"
  add_test_cmd "async_spawn_join_min" "${ROOT}/tests/e2e/async_spawn_join_min.reml" 42 "${use_rust}" "${scheduler}"
  add_test_cmd "async_await_scheduler_wait" "${ROOT}/tests/e2e/async_await_scheduler_wait.reml" 42 "${use_rust}" "${scheduler}"
  add_test_cmd "async_await_scheduler_tuple" "${ROOT}/tests/e2e/async_await_scheduler_tuple.reml" 42 "${use_rust}" "${scheduler}"
  add_test_cmd "async_task_scope_join_all" "${ROOT}/tests/e2e/async_task_scope_join_all.reml" 42 "${use_rust}" "${scheduler}"

  if [[ "${MATRIX}" == "full" ]]; then
    add_test_cmd "async_await_scheduler_chain" "${ROOT}/tests/e2e/async_await_scheduler_chain.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_await_scheduler_sequence" "${ROOT}/tests/e2e/async_await_scheduler_sequence.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_await_scheduler_parallel" "${ROOT}/tests/e2e/async_await_scheduler_parallel.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_await_scheduler_fanout_10" "${ROOT}/tests/e2e/async_await_scheduler_fanout_10.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_await_scheduler_fanout_100" "${ROOT}/tests/e2e/async_await_scheduler_fanout_100.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_await_scheduler_fanout_1000" "${ROOT}/tests/e2e/async_await_scheduler_fanout_1000.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_task_scope_timeout_cancel" "${ROOT}/tests/e2e/async_task_scope_timeout_cancel.reml" 42 "${use_rust}" "${scheduler}"
    add_test_cmd "async_task_scope_leak_report" "${ROOT}/tests/e2e/async_task_scope_leak_report.reml" 42 "${use_rust}" "${scheduler}"
    commands+=("REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_SAMPLE=1 REML_E2E_APPEND=\" \" REML_E2E_USE_RUST_RUNTIME=${use_rust} REML_E2E_OP_LEVEL_SAMPLE=0 REML_E2E_HANDLER_ENV_SAMPLE=0 REML_ASYNC_SCHEDULER=${scheduler} \"${ROOT}/tests/e2e/run_effects_e2e.sh\"")
  fi
}

for mode in "${runtime_modes[@]}"; do
  if [[ "${mode}" == "rust" ]]; then
    add_suite 1 1
  else
    add_suite 0 1
  fi
done

if [[ "${#commands[@]}" -eq 0 ]]; then
  echo "no tests selected" >&2
  exit 1
fi

run_all() {
  local job_count="$1"
  if [[ "${job_count}" -le 1 ]]; then
    for cmd in "${commands[@]}"; do
      echo "==> ${cmd}"
      bash -lc "${cmd}"
    done
    return 0
  fi

  local tmp_dir
  tmp_dir="${TMPDIR:-/tmp}/reml-async-matrix-$$"
  mkdir -p "${tmp_dir}"
  local queue="${tmp_dir}/queue"
  local fail="${tmp_dir}/fail"
  : >"${queue}"
  : >"${fail}"
  for cmd in "${commands[@]}"; do
    printf '%s\n' "${cmd}" >>"${queue}"
  done

  worker() {
    while true; do
      local cmd
      cmd=""
      if ! cmd=$(perl -e 'use Fcntl qw(:flock); open my $fh, "+<", $ARGV[0] or exit 1; flock($fh, LOCK_EX) or exit 1; my @lines = <$fh>; if (!@lines) { exit 2; } my $next = shift @lines; seek($fh, 0, 0); truncate($fh, 0); print $fh @lines; close $fh; print $next;' "${queue}"); then
        return 1
      fi
      if [[ -z "${cmd}" ]]; then
        return 0
      fi
      echo "==> ${cmd}"
      if ! bash -lc "${cmd}"; then
        echo "${cmd}" >>"${fail}"
      fi
    done
  }

  local p
  for ((p = 0; p < job_count; p++)); do
    worker &
  done
  wait

  if [[ -s "${fail}" ]]; then
    echo "failed commands:" >&2
    cat "${fail}" >&2
    exit 1
  fi
}

run_all "${JOBS}"
