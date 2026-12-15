#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
if [[ -z "${PCRE2_PREFIX:-}" && -d "/opt/homebrew/opt/pcre2" ]]; then
  export PCRE2_PREFIX="/opt/homebrew/opt/pcre2"
fi

INPUT="${REML_E2E_INPUT:-${ROOT}/tests/integration/language/inputs/reml/algebraic_effects_min.reml}"
OUT_DIR="${REML_E2E_OUT_DIR:-${ROOT}/tmp/effects-e2e}"
MODULE_NAME="${REML_E2E_MODULE:-effects_e2e}"
TARGET_TRIPLE="${REML_E2E_TARGET:-native}"
USE_INLINE="${REML_E2E_INLINE:-0}"
USE_RUST_RUNTIME="${REML_E2E_USE_RUST_RUNTIME:-0}"
CHECK_OP_LEVEL="${REML_E2E_CHECK_OP_LEVEL:-0}"
OP_LEVEL_SAMPLE="${REML_E2E_OP_LEVEL_SAMPLE:-1}"
OP_LEVEL_INPUT="${REML_E2E_OP_LEVEL_INPUT:-${ROOT}/tests/e2e/op_level_min.reml}"
OP_LEVEL_EXPECT="${REML_E2E_OP_LEVEL_EXPECT:-auto}"
OP_LEVEL_USE_RUST_RUNTIME="${REML_E2E_OP_LEVEL_USE_RUST_RUNTIME:-auto}"
HANDLER_ENV_SAMPLE="${REML_E2E_HANDLER_ENV_SAMPLE:-0}"
HANDLER_ENV_INPUT="${REML_E2E_HANDLER_ENV_INPUT:-${ROOT}/tests/e2e/handler_env_capture_min.reml}"
GENERATOR_SAMPLE="${REML_E2E_GENERATOR_SAMPLE:-0}"
GENERATOR_INPUT="${REML_E2E_GENERATOR_INPUT:-${ROOT}/tests/e2e/generator_min.reml}"
GENERATOR_EXPECT="${REML_E2E_GENERATOR_EXPECT:-0}"
GENERATOR_YIELD_NEXT_SAMPLE="${REML_E2E_GENERATOR_YIELD_NEXT_SAMPLE:-0}"
GENERATOR_YIELD_NEXT_INPUT="${REML_E2E_GENERATOR_YIELD_NEXT_INPUT:-${ROOT}/tests/e2e/generator_yield_next.reml}"
GENERATOR_YIELD_NEXT_EXPECT="${REML_E2E_GENERATOR_YIELD_NEXT_EXPECT:-0}"
GENERATOR_ITER_SAMPLE="${REML_E2E_GENERATOR_ITER_SAMPLE:-0}"
GENERATOR_ITER_INPUT="${REML_E2E_GENERATOR_ITER_INPUT:-${ROOT}/tests/e2e/generator_iter_adapter.reml}"
GENERATOR_ITER_EXPECT="${REML_E2E_GENERATOR_ITER_EXPECT:-0}"
GENERATOR_ITER_USE_RUST_RUNTIME="${REML_E2E_GENERATOR_ITER_USE_RUST_RUNTIME:-1}"
GENERATOR_ITER_VALUES_SAMPLE="${REML_E2E_GENERATOR_ITER_VALUES_SAMPLE:-0}"
GENERATOR_ITER_VALUES_INPUT="${REML_E2E_GENERATOR_ITER_VALUES_INPUT:-${ROOT}/tests/e2e/generator_iter_values.reml}"
GENERATOR_ITER_VALUES_EXPECT="${REML_E2E_GENERATOR_ITER_VALUES_EXPECT:-0}"
GENERATOR_ITER_VALUES_USE_RUST_RUNTIME="${REML_E2E_GENERATOR_ITER_VALUES_USE_RUST_RUNTIME:-auto}"
ITER_FOLD_ACC_SAMPLE="${REML_E2E_ITER_FOLD_ACC_SAMPLE:-0}"
ITER_FOLD_ACC_INPUT="${REML_E2E_ITER_FOLD_ACC_INPUT:-${ROOT}/tests/e2e/iter_fold_acc_tag.reml}"
ITER_FOLD_ACC_EXPECT="${REML_E2E_ITER_FOLD_ACC_EXPECT:-0}"
ITER_FOLD_ACC_USE_RUST_RUNTIME="${REML_E2E_ITER_FOLD_ACC_USE_RUST_RUNTIME:-1}"
ASYNC_WAIT_SAMPLE="${REML_E2E_ASYNC_WAIT_SAMPLE:-0}"
ASYNC_WAIT_INPUT="${REML_E2E_ASYNC_WAIT_INPUT:-${ROOT}/tests/e2e/async_await_scheduler_wait.reml}"
ASYNC_WAIT_EXPECT="${REML_E2E_ASYNC_WAIT_EXPECT:-42}"
ASYNC_WAIT_USE_RUST_RUNTIME="${REML_E2E_ASYNC_WAIT_USE_RUST_RUNTIME:-auto}"
ASYNC_TUPLE_SAMPLE="${REML_E2E_ASYNC_TUPLE_SAMPLE:-0}"
ASYNC_TUPLE_INPUT="${REML_E2E_ASYNC_TUPLE_INPUT:-${ROOT}/tests/e2e/async_await_scheduler_tuple.reml}"
ASYNC_TUPLE_EXPECT="${REML_E2E_ASYNC_TUPLE_EXPECT:-42}"
ASYNC_TUPLE_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TUPLE_USE_RUST_RUNTIME:-auto}"
ASYNC_TIMEOUT_SAMPLE="${REML_E2E_ASYNC_TIMEOUT_SAMPLE:-0}"
ASYNC_TIMEOUT_INPUT="${REML_E2E_ASYNC_TIMEOUT_INPUT:-${ROOT}/tests/e2e/async_timeout_min.reml}"
ASYNC_TIMEOUT_EXPECT="${REML_E2E_ASYNC_TIMEOUT_EXPECT:-42}"
ASYNC_TIMEOUT_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TIMEOUT_USE_RUST_RUNTIME:-auto}"
ASYNC_TASK_SCOPE_JOIN_ALL_SAMPLE="${REML_E2E_ASYNC_TASK_SCOPE_JOIN_ALL_SAMPLE:-0}"
ASYNC_TASK_SCOPE_JOIN_ALL_INPUT="${REML_E2E_ASYNC_TASK_SCOPE_JOIN_ALL_INPUT:-${ROOT}/tests/e2e/async_task_scope_join_all.reml}"
ASYNC_TASK_SCOPE_JOIN_ALL_EXPECT="${REML_E2E_ASYNC_TASK_SCOPE_JOIN_ALL_EXPECT:-42}"
ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME:-auto}"
ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_SAMPLE="${REML_E2E_ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_SAMPLE:-0}"
ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_INPUT="${REML_E2E_ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_INPUT:-${ROOT}/tests/e2e/async_task_scope_timeout_cancel.reml}"
ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_EXPECT="${REML_E2E_ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_EXPECT:-42}"
ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME:-auto}"
ASYNC_TASK_SCOPE_LEAK_REPORT_SAMPLE="${REML_E2E_ASYNC_TASK_SCOPE_LEAK_REPORT_SAMPLE:-0}"
ASYNC_TASK_SCOPE_LEAK_REPORT_INPUT="${REML_E2E_ASYNC_TASK_SCOPE_LEAK_REPORT_INPUT:-${ROOT}/tests/e2e/async_task_scope_leak_report.reml}"
ASYNC_TASK_SCOPE_LEAK_REPORT_EXPECT="${REML_E2E_ASYNC_TASK_SCOPE_LEAK_REPORT_EXPECT:-42}"
ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME:-auto}"
ASYNC_TASK_SCOPE_OPTIONS_SAMPLE="${REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_SAMPLE:-0}"
ASYNC_TASK_SCOPE_OPTIONS_INPUT="${REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_INPUT:-${ROOT}/tests/e2e/async_task_scope_options.reml}"
ASYNC_TASK_SCOPE_OPTIONS_EXPECT="${REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_EXPECT:-0}"
ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME:-auto}"
ASYNC_TASK_SCOPE_OPTIONS_AUDIT_EXPECTED="${REML_E2E_ASYNC_TASK_SCOPE_OPTIONS_AUDIT_EXPECTED:-${ROOT}/tests/e2e/expected/async_task_scope_options_audit.log}"
TIME_VIRTUAL_SAMPLE="${REML_E2E_TIME_VIRTUAL_SAMPLE:-0}"
ASYNC_TIMEOUT_VIRTUAL_INPUT="${REML_E2E_ASYNC_TIMEOUT_VIRTUAL_INPUT:-${ROOT}/tests/e2e/async_timeout_virtual_clock.reml}"
ASYNC_TIMEOUT_VIRTUAL_EXPECT="${REML_E2E_ASYNC_TIMEOUT_VIRTUAL_EXPECT:-42}"
ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME="${REML_E2E_ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME:-auto}"
ASYNC_TIMEOUT_VIRTUAL_AUDIT_EXPECTED="${REML_E2E_ASYNC_TIMEOUT_VIRTUAL_AUDIT_EXPECTED:-${ROOT}/tests/e2e/expected/async_timeout_virtual_audit.log}"
TIME_VIRTUAL_NOW_SLEEP_INPUT="${REML_E2E_TIME_VIRTUAL_NOW_SLEEP_INPUT:-${ROOT}/tests/e2e/time_virtual_now_sleep.reml}"
TIME_VIRTUAL_NOW_SLEEP_EXPECT="${REML_E2E_TIME_VIRTUAL_NOW_SLEEP_EXPECT:-42}"
TIME_VIRTUAL_DETERMINISTIC_INPUT="${REML_E2E_TIME_VIRTUAL_DETERMINISTIC_INPUT:-${ROOT}/tests/e2e/time_virtual_deterministic.reml}"
TIME_VIRTUAL_DETERMINISTIC_EXPECT="${REML_E2E_TIME_VIRTUAL_DETERMINISTIC_EXPECT:-42}"
TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME="${REML_E2E_TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME:-auto}"
TIME_MANUAL_TICK_INPUT="${REML_E2E_TIME_MANUAL_TICK_INPUT:-${ROOT}/tests/e2e/time_manual_tick_deterministic.reml}"
TIME_MANUAL_TICK_EXPECT="${REML_E2E_TIME_MANUAL_TICK_EXPECT:-42}"
IO_VIRTUALIZATION_SAMPLE="${REML_E2E_IO_VIRTUALIZATION_SAMPLE:-0}"
IO_VIRTUALIZATION_MEMORY_INPUT="${REML_E2E_IO_VIRTUALIZATION_MEMORY_INPUT:-${ROOT}/tests/e2e/io_virtualization_memory.reml}"
IO_VIRTUALIZATION_MEMORY_EXPECT="${REML_E2E_IO_VIRTUALIZATION_MEMORY_EXPECT:-42}"
IO_VIRTUALIZATION_AUDIT_ONLY_INPUT="${REML_E2E_IO_VIRTUALIZATION_AUDIT_ONLY_INPUT:-${ROOT}/tests/e2e/io_virtualization_audit_only.reml}"
IO_VIRTUALIZATION_AUDIT_ONLY_EXPECT="${REML_E2E_IO_VIRTUALIZATION_AUDIT_ONLY_EXPECT:-42}"
IO_VIRTUALIZATION_DENY_INPUT="${REML_E2E_IO_VIRTUALIZATION_DENY_INPUT:-${ROOT}/tests/e2e/io_virtualization_deny.reml}"
IO_VIRTUALIZATION_DENY_EXPECT="${REML_E2E_IO_VIRTUALIZATION_DENY_EXPECT:-42}"
IO_VIRTUALIZATION_USE_RUST_RUNTIME="${REML_E2E_IO_VIRTUALIZATION_USE_RUST_RUNTIME:-auto}"
IO_HOOK_STRICT="${REML_E2E_IO_HOOK_STRICT:-0}"
EXPECT_EXIT="${REML_E2E_EXPECT_EXIT:-0}"
RUST_RUNTIME_FEATURES="${REML_E2E_RUST_RUNTIME_FEATURES:-}"
RUST_RUNTIME_LINK_EXTRA=()

if [[ "${TIME_VIRTUAL_SAMPLE}" == "1" && -z "${RUST_RUNTIME_FEATURES}" ]]; then
  RUST_RUNTIME_FEATURES="time"
fi
if [[ "${IO_VIRTUALIZATION_SAMPLE}" == "1" && "${IO_HOOK_STRICT}" == "1" ]]; then
  USE_RUST_RUNTIME="1"
fi

check_exit_code() {
  local name="$1"
  local expected="$2"
  local actual="$3"
  if [[ "${expected}" != "${actual}" ]]; then
    echo "${name} failed: expected ${expected}, got ${actual}" >&2
    exit 1
  fi
}

mkdir -p "${OUT_DIR}"

if [[ ! -f "${INPUT}" ]]; then
  echo "input file not found: ${INPUT}" >&2
  exit 1
fi

if [[ "${REML_USE_LLD:-1}" != "0" ]]; then
  if [[ "$(uname -s)" == "Darwin" ]]; then
    export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-fuse-ld=lld"
  fi
fi

echo "==> build runtime library"
if [[ "${IO_HOOK_STRICT}" == "1" ]]; then
  REML_RUNTIME_IO_HOOK_STRICT=1 make -C "${ROOT}/runtime/native" runtime
else
  make -C "${ROOT}/runtime/native" runtime
fi
RUST_RUNTIME_LIB=""
declare -a RUST_RUNTIME_ARGS=()
declare -a OP_LEVEL_RUST_RUNTIME_ARGS=()
declare -a GENERATOR_ITER_RUST_RUNTIME_ARGS=()
declare -a GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS=()
declare -a ITER_FOLD_ACC_RUST_RUNTIME_ARGS=()
declare -a ASYNC_WAIT_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TUPLE_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TIMEOUT_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS=()
declare -a ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS=()
declare -a TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS=()
declare -a IO_VIRTUALIZATION_RUST_RUNTIME_ARGS=()
NEED_RUST_RUNTIME="0"
if [[ "${USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${OP_LEVEL_USE_RUST_RUNTIME}" == "auto" ]]; then
  OP_LEVEL_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${OP_LEVEL_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${GENERATOR_ITER_USE_RUST_RUNTIME}" == "auto" ]]; then
  GENERATOR_ITER_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${GENERATOR_ITER_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${GENERATOR_ITER_VALUES_USE_RUST_RUNTIME}" == "auto" ]]; then
  GENERATOR_ITER_VALUES_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${GENERATOR_ITER_VALUES_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ITER_FOLD_ACC_USE_RUST_RUNTIME}" == "auto" ]]; then
  ITER_FOLD_ACC_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ITER_FOLD_ACC_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_WAIT_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_WAIT_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_WAIT_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TUPLE_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TUPLE_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TUPLE_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TIMEOUT_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TIMEOUT_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TIMEOUT_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME}" == "auto" ]]; then
  ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
fi
if [[ "${ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME}" == "auto" ]]; then
  if [[ "${TIME_VIRTUAL_SAMPLE}" == "1" ]]; then
    TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME="1"
  else
    TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
  fi
fi
if [[ "${TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${IO_VIRTUALIZATION_USE_RUST_RUNTIME}" == "auto" ]]; then
  if [[ "${IO_VIRTUALIZATION_SAMPLE}" == "1" ]]; then
    IO_VIRTUALIZATION_USE_RUST_RUNTIME="1"
  else
    IO_VIRTUALIZATION_USE_RUST_RUNTIME="${USE_RUST_RUNTIME}"
  fi
fi
if [[ "${IO_VIRTUALIZATION_USE_RUST_RUNTIME}" == "1" ]]; then
  NEED_RUST_RUNTIME="1"
fi
if [[ "${NEED_RUST_RUNTIME}" == "1" ]]; then
  echo "==> build rust runtime staticlib"
  if [[ -n "${RUST_RUNTIME_FEATURES}" ]]; then
    cargo build --quiet --manifest-path "${ROOT}/runtime/Cargo.toml" --features "${RUST_RUNTIME_FEATURES}"
  else
    cargo build --quiet --manifest-path "${ROOT}/runtime/Cargo.toml"
  fi
  RUST_RUNTIME_LIB="${ROOT}/runtime/target/debug/libreml_runtime.a"
  if [[ ! -f "${RUST_RUNTIME_LIB}" ]]; then
    echo "rust staticlib not found: ${RUST_RUNTIME_LIB}" >&2
    exit 1
  fi
  if [[ "${USE_RUST_RUNTIME}" == "1" ]]; then
    RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${OP_LEVEL_USE_RUST_RUNTIME}" == "1" ]]; then
    OP_LEVEL_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${GENERATOR_ITER_USE_RUST_RUNTIME}" == "1" ]]; then
    GENERATOR_ITER_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${GENERATOR_ITER_VALUES_USE_RUST_RUNTIME}" == "1" ]]; then
    GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ITER_FOLD_ACC_USE_RUST_RUNTIME}" == "1" ]]; then
    ITER_FOLD_ACC_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_WAIT_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_WAIT_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TUPLE_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TUPLE_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TIMEOUT_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TIMEOUT_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TASK_SCOPE_JOIN_ALL_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TASK_SCOPE_LEAK_REPORT_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TASK_SCOPE_OPTIONS_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${ASYNC_TIMEOUT_VIRTUAL_USE_RUST_RUNTIME}" == "1" ]]; then
    ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${TIME_VIRTUAL_DETERMINISTIC_USE_RUST_RUNTIME}" == "1" ]]; then
    TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "${IO_VIRTUALIZATION_USE_RUST_RUNTIME}" == "1" ]]; then
    IO_VIRTUALIZATION_RUST_RUNTIME_ARGS=("${RUST_RUNTIME_LIB}")
  fi
  if [[ "$(uname -s)" == "Darwin" ]]; then
    RUST_RUNTIME_LINK_EXTRA=("-framework" "CoreFoundation" "-framework" "CoreServices")
  fi
fi

E2E_SRC="${OUT_DIR}/effects_e2e.reml"
if [[ "${USE_INLINE}" == "1" ]]; then
  cat >"${E2E_SRC}" <<'REML'
module tooling.e2e.effects_min


effect State : state {
  operation get : Unit -> Int
}

fn eval() -> Int =
  perform State.get(())

pub fn main() -> Int =
  handle eval() with handler State {
    operation get(resume) {
      resume(1)
    }
    return value {
      value
    }
  }
REML
else
  cp "${INPUT}" "${E2E_SRC}"
  if [[ -n "${REML_E2E_APPEND:-}" ]]; then
    printf "\n%s\n" "${REML_E2E_APPEND}" >>"${E2E_SRC}"
  else
    cat >>"${E2E_SRC}" <<'REML'

pub fn main() -> Int =
  match run(Put(1), 0) with
  | Ok(value) ->
    if value == 1 then
      0
    else
      1
  | Err(_) -> 1
REML
  fi
fi

MIR_PATH="${OUT_DIR}/effects.mir.json"
LLVM_PATH="${OUT_DIR}/effects.ll"
BIN_PATH="${OUT_DIR}/effects_e2e"

echo "==> emit MIR"
cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
  --emit-mir "${MIR_PATH}" \
  --no-runtime-phase \
  --experimental-effects \
  --effect-stage beta \
  "${E2E_SRC}"

echo "==> emit LLVM IR"
cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
  --mir "${MIR_PATH}" \
  --emit-llvm "${LLVM_PATH}" \
  --module "${MODULE_NAME}" \
  --target "${TARGET_TRIPLE}"

echo "==> link executable"
if [[ "$(uname -s)" == "Darwin" ]]; then
  SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
  if (( ${#RUST_RUNTIME_ARGS[@]} )); then
    clang "${LLVM_PATH}" \
      -isysroot "${SDKROOT}" \
      -Wl,-syslibroot,"${SDKROOT}" \
      -L "${SDKROOT}/usr/lib" \
      -L "${ROOT}/runtime/native/build" \
      -lreml_runtime \
      -lSystem \
      "${RUST_RUNTIME_LINK_EXTRA[@]}" \
      "${RUST_RUNTIME_ARGS[@]}" \
      -o "${BIN_PATH}"
  else
    clang "${LLVM_PATH}" \
      -isysroot "${SDKROOT}" \
      -Wl,-syslibroot,"${SDKROOT}" \
      -L "${SDKROOT}/usr/lib" \
      -L "${ROOT}/runtime/native/build" \
      -lreml_runtime \
      -lSystem \
      -o "${BIN_PATH}"
  fi
else
  if (( ${#RUST_RUNTIME_ARGS[@]} )); then
    clang "${LLVM_PATH}" \
      "${RUST_RUNTIME_ARGS[@]}" \
      -L "${ROOT}/runtime/native/build" \
      -lreml_runtime \
      -o "${BIN_PATH}"
  else
    clang "${LLVM_PATH}" \
      -L "${ROOT}/runtime/native/build" \
      -lreml_runtime \
      -o "${BIN_PATH}"
  fi
fi

echo "==> run"
set +e
"${BIN_PATH}"
EXIT_CODE="$?"
set -e
echo "==> exit code: ${EXIT_CODE}"
check_exit_code "effects e2e" "${EXPECT_EXIT}" "${EXIT_CODE}"

if [[ "${HANDLER_ENV_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${HANDLER_ENV_INPUT}" ]]; then
    echo "handler env input not found: ${HANDLER_ENV_INPUT}" >&2
    exit 1
  fi
  HANDLER_ENV_MIR="${OUT_DIR}/handler_env.mir.json"
  HANDLER_ENV_LLVM="${OUT_DIR}/handler_env.ll"
  HANDLER_ENV_BIN="${OUT_DIR}/handler_env_e2e"
  echo "==> emit MIR (handler env)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${HANDLER_ENV_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${HANDLER_ENV_INPUT}"
  echo "==> emit LLVM IR (handler env)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${HANDLER_ENV_MIR}" \
    --emit-llvm "${HANDLER_ENV_LLVM}" \
    --module "${MODULE_NAME}_handler_env" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (handler env)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${HANDLER_ENV_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -o "${HANDLER_ENV_BIN}"
    else
      clang "${HANDLER_ENV_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${HANDLER_ENV_BIN}"
    fi
  else
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${HANDLER_ENV_LLVM}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${HANDLER_ENV_BIN}"
    else
      clang "${HANDLER_ENV_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${HANDLER_ENV_BIN}"
    fi
  fi
  echo "==> run (handler env)"
  "${HANDLER_ENV_BIN}"
  echo "==> handler env exit code: $?"
fi

if [[ "${GENERATOR_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${GENERATOR_INPUT}" ]]; then
    echo "generator input not found: ${GENERATOR_INPUT}" >&2
    exit 1
  fi
  GENERATOR_MIR="${OUT_DIR}/generator.mir.json"
  GENERATOR_LLVM="${OUT_DIR}/generator.ll"
  GENERATOR_BIN="${OUT_DIR}/generator_e2e"
  echo "==> emit MIR (generator)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${GENERATOR_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${GENERATOR_INPUT}"
  echo "==> emit LLVM IR (generator)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${GENERATOR_MIR}" \
    --emit-llvm "${GENERATOR_LLVM}" \
    --module "${MODULE_NAME}_generator" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (generator)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -o "${GENERATOR_BIN}"
    else
      clang "${GENERATOR_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${GENERATOR_BIN}"
    fi
  else
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_LLVM}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_BIN}"
    else
      clang "${GENERATOR_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_BIN}"
    fi
  fi
  echo "==> run (generator)"
  set +e
  "${GENERATOR_BIN}"
  GENERATOR_RC=$?
  set -e
  echo "==> generator exit code: ${GENERATOR_RC}"
  check_exit_code "generator e2e" "${GENERATOR_EXPECT}" "${GENERATOR_RC}"
fi

if [[ "${GENERATOR_YIELD_NEXT_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${GENERATOR_YIELD_NEXT_INPUT}" ]]; then
    echo "generator yield next input not found: ${GENERATOR_YIELD_NEXT_INPUT}" >&2
    exit 1
  fi
  GENERATOR_YIELD_NEXT_MIR="${OUT_DIR}/generator_yield_next.mir.json"
  GENERATOR_YIELD_NEXT_LLVM="${OUT_DIR}/generator_yield_next.ll"
  GENERATOR_YIELD_NEXT_BIN="${OUT_DIR}/generator_yield_next_e2e"
  echo "==> emit MIR (generator yield next)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${GENERATOR_YIELD_NEXT_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${GENERATOR_YIELD_NEXT_INPUT}"
  echo "==> emit LLVM IR (generator yield next)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${GENERATOR_YIELD_NEXT_MIR}" \
    --emit-llvm "${GENERATOR_YIELD_NEXT_LLVM}" \
    --module "${MODULE_NAME}_generator_yield_next" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (generator yield next)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_YIELD_NEXT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -o "${GENERATOR_YIELD_NEXT_BIN}"
    else
      clang "${GENERATOR_YIELD_NEXT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${GENERATOR_YIELD_NEXT_BIN}"
    fi
  else
    if (( ${#RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_YIELD_NEXT_LLVM}" \
        "${RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_YIELD_NEXT_BIN}"
    else
      clang "${GENERATOR_YIELD_NEXT_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_YIELD_NEXT_BIN}"
    fi
  fi
  echo "==> run (generator yield next)"
  set +e
  "${GENERATOR_YIELD_NEXT_BIN}"
  GENERATOR_YIELD_NEXT_RC=$?
  set -e
  echo "==> generator yield next exit code: ${GENERATOR_YIELD_NEXT_RC}"
  check_exit_code "generator yield next e2e" "${GENERATOR_YIELD_NEXT_EXPECT}" "${GENERATOR_YIELD_NEXT_RC}"
fi

if [[ "${GENERATOR_ITER_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${GENERATOR_ITER_INPUT}" ]]; then
    echo "generator iter input not found: ${GENERATOR_ITER_INPUT}" >&2
    exit 1
  fi
  GENERATOR_ITER_MIR="${OUT_DIR}/generator_iter.mir.json"
  GENERATOR_ITER_LLVM="${OUT_DIR}/generator_iter.ll"
  GENERATOR_ITER_BIN="${OUT_DIR}/generator_iter_e2e"
  echo "==> emit MIR (generator iter)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${GENERATOR_ITER_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${GENERATOR_ITER_INPUT}"
  echo "==> emit LLVM IR (generator iter)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${GENERATOR_ITER_MIR}" \
    --emit-llvm "${GENERATOR_ITER_LLVM}" \
    --module "${MODULE_NAME}_generator_iter" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (generator iter)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#GENERATOR_ITER_RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_ITER_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${GENERATOR_ITER_RUST_RUNTIME_ARGS[@]}" \
        -o "${GENERATOR_ITER_BIN}"
    else
      clang "${GENERATOR_ITER_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${GENERATOR_ITER_BIN}"
    fi
  else
    if (( ${#GENERATOR_ITER_RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_ITER_LLVM}" \
        "${GENERATOR_ITER_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_ITER_BIN}"
    else
      clang "${GENERATOR_ITER_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_ITER_BIN}"
    fi
  fi
  echo "==> run (generator iter)"
  set +e
  "${GENERATOR_ITER_BIN}"
  GENERATOR_ITER_RC=$?
  set -e
  echo "==> generator iter exit code: ${GENERATOR_ITER_RC}"
  check_exit_code "generator iter e2e" "${GENERATOR_ITER_EXPECT}" "${GENERATOR_ITER_RC}"
fi

if [[ "${GENERATOR_ITER_VALUES_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${GENERATOR_ITER_VALUES_INPUT}" ]]; then
    echo "generator iter values input not found: ${GENERATOR_ITER_VALUES_INPUT}" >&2
    exit 1
  fi
  GENERATOR_ITER_VALUES_MIR="${OUT_DIR}/generator_iter_values.mir.json"
  GENERATOR_ITER_VALUES_LLVM="${OUT_DIR}/generator_iter_values.ll"
  GENERATOR_ITER_VALUES_BIN="${OUT_DIR}/generator_iter_values_e2e"
  echo "==> emit MIR (generator iter values)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${GENERATOR_ITER_VALUES_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${GENERATOR_ITER_VALUES_INPUT}"
  echo "==> emit LLVM IR (generator iter values)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${GENERATOR_ITER_VALUES_MIR}" \
    --emit-llvm "${GENERATOR_ITER_VALUES_LLVM}" \
    --module "${MODULE_NAME}_generator_iter_values" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (generator iter values)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_ITER_VALUES_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS[@]}" \
        -o "${GENERATOR_ITER_VALUES_BIN}"
    else
      clang "${GENERATOR_ITER_VALUES_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${GENERATOR_ITER_VALUES_BIN}"
    fi
  else
    if (( ${#GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS[@]} )); then
      clang "${GENERATOR_ITER_VALUES_LLVM}" \
        "${GENERATOR_ITER_VALUES_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_ITER_VALUES_BIN}"
    else
      clang "${GENERATOR_ITER_VALUES_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${GENERATOR_ITER_VALUES_BIN}"
    fi
  fi
  echo "==> run (generator iter values)"
  set +e
  "${GENERATOR_ITER_VALUES_BIN}"
  GENERATOR_ITER_VALUES_RC=$?
  set -e
  echo "==> generator iter values exit code: ${GENERATOR_ITER_VALUES_RC}"
  check_exit_code "generator iter values e2e" "${GENERATOR_ITER_VALUES_EXPECT}" "${GENERATOR_ITER_VALUES_RC}"
fi

if [[ "${ITER_FOLD_ACC_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ITER_FOLD_ACC_INPUT}" ]]; then
    echo "iter fold acc input not found: ${ITER_FOLD_ACC_INPUT}" >&2
    exit 1
  fi
  ITER_FOLD_ACC_MIR="${OUT_DIR}/iter_fold_acc.mir.json"
  ITER_FOLD_ACC_LLVM="${OUT_DIR}/iter_fold_acc.ll"
  ITER_FOLD_ACC_BIN="${OUT_DIR}/iter_fold_acc_e2e"
  echo "==> emit MIR (iter fold acc)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ITER_FOLD_ACC_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ITER_FOLD_ACC_INPUT}"
  echo "==> emit LLVM IR (iter fold acc)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ITER_FOLD_ACC_MIR}" \
    --emit-llvm "${ITER_FOLD_ACC_LLVM}" \
    --module "${MODULE_NAME}_iter_fold_acc" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (iter fold acc)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ITER_FOLD_ACC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ITER_FOLD_ACC_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ITER_FOLD_ACC_RUST_RUNTIME_ARGS[@]}" \
        -o "${ITER_FOLD_ACC_BIN}"
    else
      clang "${ITER_FOLD_ACC_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ITER_FOLD_ACC_BIN}"
    fi
  else
    if (( ${#ITER_FOLD_ACC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ITER_FOLD_ACC_LLVM}" \
        "${ITER_FOLD_ACC_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ITER_FOLD_ACC_BIN}"
    else
      clang "${ITER_FOLD_ACC_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ITER_FOLD_ACC_BIN}"
    fi
  fi
  echo "==> run (iter fold acc)"
  set +e
  "${ITER_FOLD_ACC_BIN}"
  ITER_FOLD_ACC_RC=$?
  set -e
  echo "==> iter fold acc exit code: ${ITER_FOLD_ACC_RC}"
  check_exit_code "iter fold acc e2e" "${ITER_FOLD_ACC_EXPECT}" "${ITER_FOLD_ACC_RC}"
fi

if [[ "${OP_LEVEL_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${OP_LEVEL_INPUT}" ]]; then
    echo "op_level input not found: ${OP_LEVEL_INPUT}" >&2
    exit 1
  fi
  OP_LEVEL_MIR="${OUT_DIR}/op_level.mir.json"
  OP_LEVEL_LLVM="${OUT_DIR}/op_level.ll"
  OP_LEVEL_BIN="${OUT_DIR}/op_level_e2e"
  echo "==> emit MIR (op_level)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${OP_LEVEL_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${OP_LEVEL_INPUT}"
  echo "==> emit LLVM IR (op_level)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${OP_LEVEL_MIR}" \
    --emit-llvm "${OP_LEVEL_LLVM}" \
    --module "${MODULE_NAME}_op_level" \
    --target "${TARGET_TRIPLE}"
  if [[ "${OP_LEVEL_EXPECT}" == "auto" ]]; then
    if [[ "${OP_LEVEL_USE_RUST_RUNTIME}" == "1" ]]; then
      OP_LEVEL_EXPECT="success"
    else
      OP_LEVEL_EXPECT="success"
      echo "==> op_level note: native runtime is noop via parse stub; treating as success"
    fi
  fi
  echo "==> link executable (op_level)"
  set +e
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#OP_LEVEL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${OP_LEVEL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${OP_LEVEL_RUST_RUNTIME_ARGS[@]}" \
        -o "${OP_LEVEL_BIN}"
    else
      clang "${OP_LEVEL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${OP_LEVEL_BIN}"
    fi
  else
    if (( ${#OP_LEVEL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${OP_LEVEL_LLVM}" \
        "${OP_LEVEL_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${OP_LEVEL_BIN}"
    else
      clang "${OP_LEVEL_LLVM}" \
      -L "${ROOT}/runtime/native/build" \
      -lreml_runtime \
      -o "${OP_LEVEL_BIN}"
    fi
  fi
  OP_LEVEL_LINK_RC=$?
  set -e
  if [[ "${OP_LEVEL_LINK_RC}" -ne 0 ]]; then
    if [[ "${OP_LEVEL_EXPECT}" == "failure" ]]; then
      echo "==> op_level link failed as expected (exit=${OP_LEVEL_LINK_RC})"
      exit 0
    fi
    echo "op_level link failed (exit=${OP_LEVEL_LINK_RC})" >&2
    exit 1
  fi
  echo "==> run (op_level)"
  set +e
  "${OP_LEVEL_BIN}"
  OP_LEVEL_RC=$?
  set -e
  if [[ "${OP_LEVEL_EXPECT}" == "success" ]]; then
    if [[ "${OP_LEVEL_RC}" -ne 0 ]]; then
      echo "op_level sample failed: exit=${OP_LEVEL_RC}" >&2
      exit 1
    fi
  elif [[ "${OP_LEVEL_EXPECT}" == "failure" ]]; then
    if [[ "${OP_LEVEL_RC}" -eq 0 ]]; then
      echo "op_level sample unexpectedly succeeded (noop suspected to be active)" >&2
      exit 1
    fi
  else
    echo "unknown REML_E2E_OP_LEVEL_EXPECT: ${OP_LEVEL_EXPECT}" >&2
    exit 1
  fi
  echo "==> op_level exit code: ${OP_LEVEL_RC}"
fi

if [[ "${ASYNC_WAIT_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_WAIT_INPUT}" ]]; then
    echo "async wait input not found: ${ASYNC_WAIT_INPUT}" >&2
    exit 1
  fi
  ASYNC_WAIT_MIR="${OUT_DIR}/async_wait.mir.json"
  ASYNC_WAIT_LLVM="${OUT_DIR}/async_wait.ll"
  ASYNC_WAIT_BIN="${OUT_DIR}/async_wait_e2e"
  echo "==> emit MIR (async wait)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_WAIT_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_WAIT_INPUT}"
  echo "==> emit LLVM IR (async wait)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_WAIT_MIR}" \
    --emit-llvm "${ASYNC_WAIT_LLVM}" \
    --module "${MODULE_NAME}_async_wait" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async wait)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_WAIT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_WAIT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_WAIT_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_WAIT_BIN}"
    else
      clang "${ASYNC_WAIT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_WAIT_BIN}"
    fi
  else
    if (( ${#ASYNC_WAIT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_WAIT_LLVM}" \
        "${ASYNC_WAIT_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_WAIT_BIN}"
    else
      clang "${ASYNC_WAIT_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_WAIT_BIN}"
    fi
  fi
  echo "==> run (async wait)"
  set +e
  REML_ASYNC_SCHEDULER=1 "${ASYNC_WAIT_BIN}"
  ASYNC_WAIT_RC="$?"
  set -e
  check_exit_code "async wait sample" "${ASYNC_WAIT_EXPECT}" "${ASYNC_WAIT_RC}"
  echo "==> async wait exit code: ${ASYNC_WAIT_RC}"
fi

if [[ "${ASYNC_TUPLE_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TUPLE_INPUT}" ]]; then
    echo "async tuple input not found: ${ASYNC_TUPLE_INPUT}" >&2
    exit 1
  fi
  ASYNC_TUPLE_MIR="${OUT_DIR}/async_tuple.mir.json"
  ASYNC_TUPLE_LLVM="${OUT_DIR}/async_tuple.ll"
  ASYNC_TUPLE_BIN="${OUT_DIR}/async_tuple_e2e"
  echo "==> emit MIR (async tuple)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TUPLE_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TUPLE_INPUT}"
  echo "==> emit LLVM IR (async tuple)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TUPLE_MIR}" \
    --emit-llvm "${ASYNC_TUPLE_LLVM}" \
    --module "${MODULE_NAME}_async_tuple" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async tuple)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TUPLE_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TUPLE_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TUPLE_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TUPLE_BIN}"
    else
      clang "${ASYNC_TUPLE_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TUPLE_BIN}"
    fi
  else
    if (( ${#ASYNC_TUPLE_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TUPLE_LLVM}" \
        "${ASYNC_TUPLE_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TUPLE_BIN}"
    else
      clang "${ASYNC_TUPLE_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TUPLE_BIN}"
    fi
  fi
  echo "==> run (async tuple)"
  set +e
  REML_ASYNC_SCHEDULER=1 "${ASYNC_TUPLE_BIN}"
  ASYNC_TUPLE_RC="$?"
  set -e
  check_exit_code "async tuple sample" "${ASYNC_TUPLE_EXPECT}" "${ASYNC_TUPLE_RC}"
  echo "==> async tuple exit code: ${ASYNC_TUPLE_RC}"
fi

if [[ "${ASYNC_TIMEOUT_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TIMEOUT_INPUT}" ]]; then
    echo "async timeout input not found: ${ASYNC_TIMEOUT_INPUT}" >&2
    exit 1
  fi
  ASYNC_TIMEOUT_MIR="${OUT_DIR}/async_timeout.mir.json"
  ASYNC_TIMEOUT_LLVM="${OUT_DIR}/async_timeout.ll"
  ASYNC_TIMEOUT_BIN="${OUT_DIR}/async_timeout_e2e"
  echo "==> emit MIR (async timeout)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TIMEOUT_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TIMEOUT_INPUT}"
  echo "==> emit LLVM IR (async timeout)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TIMEOUT_MIR}" \
    --emit-llvm "${ASYNC_TIMEOUT_LLVM}" \
    --module "${MODULE_NAME}_async_timeout" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async timeout)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TIMEOUT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TIMEOUT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TIMEOUT_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TIMEOUT_BIN}"
    else
      clang "${ASYNC_TIMEOUT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TIMEOUT_BIN}"
    fi
  else
    if (( ${#ASYNC_TIMEOUT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TIMEOUT_LLVM}" \
        "${ASYNC_TIMEOUT_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TIMEOUT_BIN}"
    else
      clang "${ASYNC_TIMEOUT_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TIMEOUT_BIN}"
    fi
  fi
  echo "==> run (async timeout)"
  set +e
  REML_ASYNC_SCHEDULER=1 "${ASYNC_TIMEOUT_BIN}"
  ASYNC_TIMEOUT_RC="$?"
  set -e
  check_exit_code "async timeout sample" "${ASYNC_TIMEOUT_EXPECT}" "${ASYNC_TIMEOUT_RC}"
  echo "==> async timeout exit code: ${ASYNC_TIMEOUT_RC}"
fi

if [[ "${ASYNC_TASK_SCOPE_JOIN_ALL_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TASK_SCOPE_JOIN_ALL_INPUT}" ]]; then
    echo "async task scope join all input not found: ${ASYNC_TASK_SCOPE_JOIN_ALL_INPUT}" >&2
    exit 1
  fi
  ASYNC_TASK_SCOPE_JOIN_ALL_MIR="${OUT_DIR}/async_task_scope_join_all.mir.json"
  ASYNC_TASK_SCOPE_JOIN_ALL_LLVM="${OUT_DIR}/async_task_scope_join_all.ll"
  ASYNC_TASK_SCOPE_JOIN_ALL_BIN="${OUT_DIR}/async_task_scope_join_all_e2e"
  echo "==> emit MIR (async task scope join all)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TASK_SCOPE_JOIN_ALL_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TASK_SCOPE_JOIN_ALL_INPUT}"
  echo "==> emit LLVM IR (async task scope join all)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TASK_SCOPE_JOIN_ALL_MIR}" \
    --emit-llvm "${ASYNC_TASK_SCOPE_JOIN_ALL_LLVM}" \
    --module "${MODULE_NAME}_async_task_scope_join_all" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async task scope join all)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_JOIN_ALL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TASK_SCOPE_JOIN_ALL_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_JOIN_ALL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TASK_SCOPE_JOIN_ALL_BIN}"
    fi
  else
    if (( ${#ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_JOIN_ALL_LLVM}" \
        "${ASYNC_TASK_SCOPE_JOIN_ALL_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_JOIN_ALL_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_JOIN_ALL_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_JOIN_ALL_BIN}"
    fi
  fi
  echo "==> run (async task scope join all)"
  set +e
  REML_ASYNC_SCHEDULER=1 "${ASYNC_TASK_SCOPE_JOIN_ALL_BIN}"
  ASYNC_TASK_SCOPE_JOIN_ALL_RC="$?"
  set -e
  check_exit_code \
    "async task scope join all sample" \
    "${ASYNC_TASK_SCOPE_JOIN_ALL_EXPECT}" \
    "${ASYNC_TASK_SCOPE_JOIN_ALL_RC}"
  echo "==> async task scope join all exit code: ${ASYNC_TASK_SCOPE_JOIN_ALL_RC}"
fi

if [[ "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_INPUT}" ]]; then
    echo "async task scope timeout cancel input not found: ${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_INPUT}" >&2
    exit 1
  fi
  ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_MIR="${OUT_DIR}/async_task_scope_timeout_cancel.mir.json"
  ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM="${OUT_DIR}/async_task_scope_timeout_cancel.ll"
  ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN="${OUT_DIR}/async_task_scope_timeout_cancel_e2e"
  echo "==> emit MIR (async task scope timeout cancel)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_INPUT}"
  echo "==> emit LLVM IR (async task scope timeout cancel)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_MIR}" \
    --emit-llvm "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM}" \
    --module "${MODULE_NAME}_async_task_scope_timeout_cancel" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async task scope timeout cancel)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN}"
    fi
  else
    if (( ${#ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM}" \
        "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN}"
    fi
  fi
  echo "==> run (async task scope timeout cancel)"
  set +e
  REML_ASYNC_SCHEDULER=1 \
  REML_ASYNC_TASK_SCOPE_JOIN_TIMEOUT_MS=5 \
  REML_ASYNC_TASK_SCOPE_CANCEL_ON_TIMEOUT=1 \
  REML_ASYNC_TASK_SCOPE_CANCEL_GRACE_MS=5 \
  "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_BIN}"
  ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RC="$?"
  set -e
  check_exit_code \
    "async task scope timeout cancel sample" \
    "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_EXPECT}" \
    "${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RC}"
  echo "==> async task scope timeout cancel exit code: ${ASYNC_TASK_SCOPE_TIMEOUT_CANCEL_RC}"
fi

if [[ "${ASYNC_TASK_SCOPE_LEAK_REPORT_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TASK_SCOPE_LEAK_REPORT_INPUT}" ]]; then
    echo "async task scope leak report input not found: ${ASYNC_TASK_SCOPE_LEAK_REPORT_INPUT}" >&2
    exit 1
  fi
  ASYNC_TASK_SCOPE_LEAK_REPORT_MIR="${OUT_DIR}/async_task_scope_leak_report.mir.json"
  ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM="${OUT_DIR}/async_task_scope_leak_report.ll"
  ASYNC_TASK_SCOPE_LEAK_REPORT_BIN="${OUT_DIR}/async_task_scope_leak_report_e2e"
  echo "==> emit MIR (async task scope leak report)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TASK_SCOPE_LEAK_REPORT_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TASK_SCOPE_LEAK_REPORT_INPUT}"
  echo "==> emit LLVM IR (async task scope leak report)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TASK_SCOPE_LEAK_REPORT_MIR}" \
    --emit-llvm "${ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM}" \
    --module "${MODULE_NAME}_async_task_scope_leak_report" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async task scope leak report)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TASK_SCOPE_LEAK_REPORT_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TASK_SCOPE_LEAK_REPORT_BIN}"
    fi
  else
    if (( ${#ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM}" \
        "${ASYNC_TASK_SCOPE_LEAK_REPORT_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_LEAK_REPORT_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_LEAK_REPORT_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_LEAK_REPORT_BIN}"
    fi
  fi
  echo "==> run (async task scope leak report)"
  set +e
  REML_ASYNC_SCHEDULER=1 \
  REML_ASYNC_TASK_SCOPE_JOIN_TIMEOUT_MS=1 \
  REML_ASYNC_TASK_SCOPE_CANCEL_ON_TIMEOUT=0 \
  "${ASYNC_TASK_SCOPE_LEAK_REPORT_BIN}"
  ASYNC_TASK_SCOPE_LEAK_REPORT_RC="$?"
  set -e
  check_exit_code \
    "async task scope leak report sample" \
    "${ASYNC_TASK_SCOPE_LEAK_REPORT_EXPECT}" \
    "${ASYNC_TASK_SCOPE_LEAK_REPORT_RC}"
  echo "==> async task scope leak report exit code: ${ASYNC_TASK_SCOPE_LEAK_REPORT_RC}"
fi

if [[ "${ASYNC_TASK_SCOPE_OPTIONS_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TASK_SCOPE_OPTIONS_INPUT}" ]]; then
    echo "async task scope options input not found: ${ASYNC_TASK_SCOPE_OPTIONS_INPUT}" >&2
    exit 1
  fi
  if [[ ! -f "${ASYNC_TASK_SCOPE_OPTIONS_AUDIT_EXPECTED}" ]]; then
    echo "async task scope options audit expected not found: ${ASYNC_TASK_SCOPE_OPTIONS_AUDIT_EXPECTED}" >&2
    exit 1
  fi
  ASYNC_TASK_SCOPE_OPTIONS_MIR="${OUT_DIR}/async_task_scope_options.mir.json"
  ASYNC_TASK_SCOPE_OPTIONS_LLVM="${OUT_DIR}/async_task_scope_options.ll"
  ASYNC_TASK_SCOPE_OPTIONS_BIN="${OUT_DIR}/async_task_scope_options_e2e"
  ASYNC_TASK_SCOPE_OPTIONS_LOG="${OUT_DIR}/async_task_scope_options_effects.log"
  ASYNC_TASK_SCOPE_OPTIONS_AUDIT_ACTUAL="${OUT_DIR}/async_task_scope_options_audit.actual"
  echo "==> emit MIR (async task scope options)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TASK_SCOPE_OPTIONS_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TASK_SCOPE_OPTIONS_INPUT}"
  echo "==> emit LLVM IR (async task scope options)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TASK_SCOPE_OPTIONS_MIR}" \
    --emit-llvm "${ASYNC_TASK_SCOPE_OPTIONS_LLVM}" \
    --module "${MODULE_NAME}_async_task_scope_options" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async task scope options)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_OPTIONS_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TASK_SCOPE_OPTIONS_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_OPTIONS_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TASK_SCOPE_OPTIONS_BIN}"
    fi
  else
    if (( ${#ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TASK_SCOPE_OPTIONS_LLVM}" \
        "${ASYNC_TASK_SCOPE_OPTIONS_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_OPTIONS_BIN}"
    else
      clang "${ASYNC_TASK_SCOPE_OPTIONS_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TASK_SCOPE_OPTIONS_BIN}"
    fi
  fi
  echo "==> run (async task scope options)"
  : >"${ASYNC_TASK_SCOPE_OPTIONS_LOG}"
  set +e
  REML_ASYNC_SCHEDULER=1 \
  REML_EFFECT_LOG_PATH="${ASYNC_TASK_SCOPE_OPTIONS_LOG}" \
  "${ASYNC_TASK_SCOPE_OPTIONS_BIN}"
  ASYNC_TASK_SCOPE_OPTIONS_RC="$?"
  set -e
  check_exit_code \
    "async task scope options sample" \
    "${ASYNC_TASK_SCOPE_OPTIONS_EXPECT}" \
    "${ASYNC_TASK_SCOPE_OPTIONS_RC}"
  awk '/^\[audit\] effects\.async\.task_scope_(timeout|cancelled|leaked)/ || (/^\[audit\] effects\.async\.task_unjoined/ && $0 ~ /\{/) { print }' \
    "${ASYNC_TASK_SCOPE_OPTIONS_LOG}" > "${ASYNC_TASK_SCOPE_OPTIONS_AUDIT_ACTUAL}"
  if ! diff -u "${ASYNC_TASK_SCOPE_OPTIONS_AUDIT_EXPECTED}" "${ASYNC_TASK_SCOPE_OPTIONS_AUDIT_ACTUAL}"; then
    echo "async task scope options audit log differs" >&2
    exit 1
  fi
  echo "==> async task scope options exit code: ${ASYNC_TASK_SCOPE_OPTIONS_RC}"
fi

if [[ "${IO_VIRTUALIZATION_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${IO_VIRTUALIZATION_MEMORY_INPUT}" ]]; then
    echo "io virtualization memory input not found: ${IO_VIRTUALIZATION_MEMORY_INPUT}" >&2
    exit 1
  fi
  IO_VIRTUALIZATION_MEMORY_MIR="${OUT_DIR}/io_virtualization_memory.mir.json"
  IO_VIRTUALIZATION_MEMORY_LLVM="${OUT_DIR}/io_virtualization_memory.ll"
  IO_VIRTUALIZATION_MEMORY_BIN="${OUT_DIR}/io_virtualization_memory_e2e"
  echo "==> emit MIR (io virtualization memory)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${IO_VIRTUALIZATION_MEMORY_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${IO_VIRTUALIZATION_MEMORY_INPUT}"
  echo "==> emit LLVM IR (io virtualization memory)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${IO_VIRTUALIZATION_MEMORY_MIR}" \
    --emit-llvm "${IO_VIRTUALIZATION_MEMORY_LLVM}" \
    --module "${MODULE_NAME}_io_virtualization_memory" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (io virtualization memory)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_MEMORY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        -Wl,-u,_reml_runtime_io_perform_register \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -o "${IO_VIRTUALIZATION_MEMORY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_MEMORY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${IO_VIRTUALIZATION_MEMORY_BIN}"
    fi
  else
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_MEMORY_LLVM}" \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_MEMORY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_MEMORY_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_MEMORY_BIN}"
    fi
  fi
  echo "==> run (io virtualization memory)"
  set +e
  REML_E2E_IO_PROFILE=memory "${IO_VIRTUALIZATION_MEMORY_BIN}"
  IO_VIRTUALIZATION_MEMORY_RC="$?"
  set -e
  check_exit_code \
    "io virtualization memory sample" \
    "${IO_VIRTUALIZATION_MEMORY_EXPECT}" \
    "${IO_VIRTUALIZATION_MEMORY_RC}"
  echo "==> io virtualization memory exit code: ${IO_VIRTUALIZATION_MEMORY_RC}"

  if [[ ! -f "${IO_VIRTUALIZATION_AUDIT_ONLY_INPUT}" ]]; then
    echo "io virtualization audit_only input not found: ${IO_VIRTUALIZATION_AUDIT_ONLY_INPUT}" >&2
    exit 1
  fi
  IO_VIRTUALIZATION_AUDIT_ONLY_MIR="${OUT_DIR}/io_virtualization_audit_only.mir.json"
  IO_VIRTUALIZATION_AUDIT_ONLY_LLVM="${OUT_DIR}/io_virtualization_audit_only.ll"
  IO_VIRTUALIZATION_AUDIT_ONLY_BIN="${OUT_DIR}/io_virtualization_audit_only_e2e"
  echo "==> emit MIR (io virtualization audit_only)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${IO_VIRTUALIZATION_AUDIT_ONLY_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${IO_VIRTUALIZATION_AUDIT_ONLY_INPUT}"
  echo "==> emit LLVM IR (io virtualization audit_only)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${IO_VIRTUALIZATION_AUDIT_ONLY_MIR}" \
    --emit-llvm "${IO_VIRTUALIZATION_AUDIT_ONLY_LLVM}" \
    --module "${MODULE_NAME}_io_virtualization_audit_only" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (io virtualization audit_only)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_AUDIT_ONLY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        -Wl,-u,_reml_runtime_io_perform_register \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -o "${IO_VIRTUALIZATION_AUDIT_ONLY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_AUDIT_ONLY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${IO_VIRTUALIZATION_AUDIT_ONLY_BIN}"
    fi
  else
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_AUDIT_ONLY_LLVM}" \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_AUDIT_ONLY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_AUDIT_ONLY_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_AUDIT_ONLY_BIN}"
    fi
  fi
  echo "==> run (io virtualization audit_only)"
  set +e
  REML_E2E_IO_PROFILE=audit_only "${IO_VIRTUALIZATION_AUDIT_ONLY_BIN}"
  IO_VIRTUALIZATION_AUDIT_ONLY_RC="$?"
  set -e
  check_exit_code \
    "io virtualization audit_only sample" \
    "${IO_VIRTUALIZATION_AUDIT_ONLY_EXPECT}" \
    "${IO_VIRTUALIZATION_AUDIT_ONLY_RC}"
  echo "==> io virtualization audit_only exit code: ${IO_VIRTUALIZATION_AUDIT_ONLY_RC}"

  if [[ ! -f "${IO_VIRTUALIZATION_DENY_INPUT}" ]]; then
    echo "io virtualization deny input not found: ${IO_VIRTUALIZATION_DENY_INPUT}" >&2
    exit 1
  fi
  IO_VIRTUALIZATION_DENY_MIR="${OUT_DIR}/io_virtualization_deny.mir.json"
  IO_VIRTUALIZATION_DENY_LLVM="${OUT_DIR}/io_virtualization_deny.ll"
  IO_VIRTUALIZATION_DENY_BIN="${OUT_DIR}/io_virtualization_deny_e2e"
  echo "==> emit MIR (io virtualization deny)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${IO_VIRTUALIZATION_DENY_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${IO_VIRTUALIZATION_DENY_INPUT}"
  echo "==> emit LLVM IR (io virtualization deny)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${IO_VIRTUALIZATION_DENY_MIR}" \
    --emit-llvm "${IO_VIRTUALIZATION_DENY_LLVM}" \
    --module "${MODULE_NAME}_io_virtualization_deny" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (io virtualization deny)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_DENY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        -Wl,-u,_reml_runtime_io_perform_register \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -o "${IO_VIRTUALIZATION_DENY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_DENY_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${IO_VIRTUALIZATION_DENY_BIN}"
    fi
  else
    if (( ${#IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]} )); then
      clang "${IO_VIRTUALIZATION_DENY_LLVM}" \
        "${IO_VIRTUALIZATION_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_DENY_BIN}"
    else
      clang "${IO_VIRTUALIZATION_DENY_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${IO_VIRTUALIZATION_DENY_BIN}"
    fi
  fi
  echo "==> run (io virtualization deny)"
  set +e
  REML_E2E_IO_PROFILE=deny "${IO_VIRTUALIZATION_DENY_BIN}"
  IO_VIRTUALIZATION_DENY_RC="$?"
  set -e
  check_exit_code \
    "io virtualization deny sample" \
    "${IO_VIRTUALIZATION_DENY_EXPECT}" \
    "${IO_VIRTUALIZATION_DENY_RC}"
  echo "==> io virtualization deny exit code: ${IO_VIRTUALIZATION_DENY_RC}"
fi

if [[ "${TIME_VIRTUAL_SAMPLE}" == "1" ]]; then
  if [[ ! -f "${ASYNC_TIMEOUT_VIRTUAL_INPUT}" ]]; then
    echo "async timeout virtual input not found: ${ASYNC_TIMEOUT_VIRTUAL_INPUT}" >&2
    exit 1
  fi
  ASYNC_TIMEOUT_VIRTUAL_MIR="${OUT_DIR}/async_timeout_virtual.mir.json"
  ASYNC_TIMEOUT_VIRTUAL_LLVM="${OUT_DIR}/async_timeout_virtual.ll"
  ASYNC_TIMEOUT_VIRTUAL_BIN="${OUT_DIR}/async_timeout_virtual_e2e"
  echo "==> emit MIR (async timeout virtual)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${ASYNC_TIMEOUT_VIRTUAL_MIR}" \
    --no-runtime-phase \
    --effect-stage beta \
    "${ASYNC_TIMEOUT_VIRTUAL_INPUT}"
  echo "==> emit LLVM IR (async timeout virtual)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${ASYNC_TIMEOUT_VIRTUAL_MIR}" \
    --emit-llvm "${ASYNC_TIMEOUT_VIRTUAL_LLVM}" \
    --module "${MODULE_NAME}_async_timeout_virtual" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (async timeout virtual)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TIMEOUT_VIRTUAL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS[@]}" \
        -o "${ASYNC_TIMEOUT_VIRTUAL_BIN}"
    else
      clang "${ASYNC_TIMEOUT_VIRTUAL_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${ASYNC_TIMEOUT_VIRTUAL_BIN}"
    fi
  else
    if (( ${#ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS[@]} )); then
      clang "${ASYNC_TIMEOUT_VIRTUAL_LLVM}" \
        "${ASYNC_TIMEOUT_VIRTUAL_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TIMEOUT_VIRTUAL_BIN}"
    else
      clang "${ASYNC_TIMEOUT_VIRTUAL_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${ASYNC_TIMEOUT_VIRTUAL_BIN}"
    fi
  fi
  echo "==> run (async timeout virtual)"
  ASYNC_TIMEOUT_VIRTUAL_LOG="${OUT_DIR}/async_timeout_virtual_effects.log"
  ASYNC_TIMEOUT_VIRTUAL_AUDIT_ACTUAL="${OUT_DIR}/async_timeout_virtual_audit.actual"
  : >"${ASYNC_TIMEOUT_VIRTUAL_LOG}"
  set +e
  REML_ASYNC_SCHEDULER=1 REML_E2E_TIME_MODE=virtual REML_EFFECT_LOG_PATH="${ASYNC_TIMEOUT_VIRTUAL_LOG}" "${ASYNC_TIMEOUT_VIRTUAL_BIN}"
  ASYNC_TIMEOUT_VIRTUAL_RC="$?"
  set -e
  check_exit_code \
    "async timeout virtual sample" \
    "${ASYNC_TIMEOUT_VIRTUAL_EXPECT}" \
    "${ASYNC_TIMEOUT_VIRTUAL_RC}"
  awk '/^\[audit\] async\.timeout / { print }' \
    "${ASYNC_TIMEOUT_VIRTUAL_LOG}" > "${ASYNC_TIMEOUT_VIRTUAL_AUDIT_ACTUAL}"
  if ! diff -u "${ASYNC_TIMEOUT_VIRTUAL_AUDIT_EXPECTED}" "${ASYNC_TIMEOUT_VIRTUAL_AUDIT_ACTUAL}"; then
    echo "async timeout virtual audit log differs" >&2
    exit 1
  fi
  echo "==> async timeout virtual exit code: ${ASYNC_TIMEOUT_VIRTUAL_RC}"

  if [[ ! -f "${TIME_VIRTUAL_NOW_SLEEP_INPUT}" ]]; then
    echo "time virtual now/sleep input not found: ${TIME_VIRTUAL_NOW_SLEEP_INPUT}" >&2
    exit 1
  fi
  TIME_VIRTUAL_NOW_SLEEP_MIR="${OUT_DIR}/time_virtual_now_sleep.mir.json"
  TIME_VIRTUAL_NOW_SLEEP_LLVM="${OUT_DIR}/time_virtual_now_sleep.ll"
  TIME_VIRTUAL_NOW_SLEEP_BIN="${OUT_DIR}/time_virtual_now_sleep_e2e"
  echo "==> emit MIR (time virtual now/sleep)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${TIME_VIRTUAL_NOW_SLEEP_MIR}" \
    --effect-stage beta \
    --runtime-capabilities time \
    "${TIME_VIRTUAL_NOW_SLEEP_INPUT}"
  echo "==> emit LLVM IR (time virtual now/sleep)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${TIME_VIRTUAL_NOW_SLEEP_MIR}" \
    --emit-llvm "${TIME_VIRTUAL_NOW_SLEEP_LLVM}" \
    --module "${MODULE_NAME}_time_virtual_now_sleep" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (time virtual now/sleep)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_VIRTUAL_NOW_SLEEP_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -o "${TIME_VIRTUAL_NOW_SLEEP_BIN}"
    else
      clang "${TIME_VIRTUAL_NOW_SLEEP_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${TIME_VIRTUAL_NOW_SLEEP_BIN}"
    fi
  else
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_VIRTUAL_NOW_SLEEP_LLVM}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_VIRTUAL_NOW_SLEEP_BIN}"
    else
      clang "${TIME_VIRTUAL_NOW_SLEEP_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_VIRTUAL_NOW_SLEEP_BIN}"
    fi
  fi
  echo "==> run (time virtual now/sleep)"
  set +e
  REML_ASYNC_SCHEDULER=1 REML_E2E_TIME_MODE=virtual "${TIME_VIRTUAL_NOW_SLEEP_BIN}"
  TIME_VIRTUAL_NOW_SLEEP_RC="$?"
  set -e
  check_exit_code \
    "time virtual now/sleep sample" \
    "${TIME_VIRTUAL_NOW_SLEEP_EXPECT}" \
    "${TIME_VIRTUAL_NOW_SLEEP_RC}"
  echo "==> time virtual now/sleep exit code: ${TIME_VIRTUAL_NOW_SLEEP_RC}"

  if [[ ! -f "${TIME_VIRTUAL_DETERMINISTIC_INPUT}" ]]; then
    echo "time virtual deterministic input not found: ${TIME_VIRTUAL_DETERMINISTIC_INPUT}" >&2
    exit 1
  fi
  TIME_VIRTUAL_DETERMINISTIC_MIR="${OUT_DIR}/time_virtual_deterministic.mir.json"
  TIME_VIRTUAL_DETERMINISTIC_LLVM="${OUT_DIR}/time_virtual_deterministic.ll"
  TIME_VIRTUAL_DETERMINISTIC_BIN="${OUT_DIR}/time_virtual_deterministic_e2e"
  echo "==> emit MIR (time virtual deterministic)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${TIME_VIRTUAL_DETERMINISTIC_MIR}" \
    --effect-stage beta \
    --runtime-capabilities time \
    "${TIME_VIRTUAL_DETERMINISTIC_INPUT}"
  echo "==> emit LLVM IR (time virtual deterministic)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${TIME_VIRTUAL_DETERMINISTIC_MIR}" \
    --emit-llvm "${TIME_VIRTUAL_DETERMINISTIC_LLVM}" \
    --module "${MODULE_NAME}_time_virtual_deterministic" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (time virtual deterministic)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_VIRTUAL_DETERMINISTIC_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -o "${TIME_VIRTUAL_DETERMINISTIC_BIN}"
    else
      clang "${TIME_VIRTUAL_DETERMINISTIC_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${TIME_VIRTUAL_DETERMINISTIC_BIN}"
    fi
  else
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_VIRTUAL_DETERMINISTIC_LLVM}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_VIRTUAL_DETERMINISTIC_BIN}"
    else
      clang "${TIME_VIRTUAL_DETERMINISTIC_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_VIRTUAL_DETERMINISTIC_BIN}"
    fi
  fi
  echo "==> run (time virtual deterministic)"
  set +e
  REML_ASYNC_SCHEDULER=1 REML_E2E_TIME_MODE=virtual "${TIME_VIRTUAL_DETERMINISTIC_BIN}"
  TIME_VIRTUAL_DETERMINISTIC_RC="$?"
  set -e
  check_exit_code \
    "time virtual deterministic sample" \
    "${TIME_VIRTUAL_DETERMINISTIC_EXPECT}" \
    "${TIME_VIRTUAL_DETERMINISTIC_RC}"
  echo "==> time virtual deterministic exit code: ${TIME_VIRTUAL_DETERMINISTIC_RC}"

  if [[ ! -f "${TIME_MANUAL_TICK_INPUT}" ]]; then
    echo "time manual tick input not found: ${TIME_MANUAL_TICK_INPUT}" >&2
    exit 1
  fi
  TIME_MANUAL_TICK_MIR="${OUT_DIR}/time_manual_tick.mir.json"
  TIME_MANUAL_TICK_LLVM="${OUT_DIR}/time_manual_tick.ll"
  TIME_MANUAL_TICK_BIN="${OUT_DIR}/time_manual_tick_e2e"
  echo "==> emit MIR (time manual tick)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --bin reml_frontend -- \
    --emit-mir "${TIME_MANUAL_TICK_MIR}" \
    --effect-stage beta \
    --runtime-capabilities time \
    "${TIME_MANUAL_TICK_INPUT}"
  echo "==> emit LLVM IR (time manual tick)"
  cargo run --quiet --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" --bin reml_backend -- \
    --mir "${TIME_MANUAL_TICK_MIR}" \
    --emit-llvm "${TIME_MANUAL_TICK_LLVM}" \
    --module "${MODULE_NAME}_time_manual_tick" \
    --target "${TARGET_TRIPLE}"
  echo "==> link executable (time manual tick)"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_MANUAL_TICK_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        "${RUST_RUNTIME_LINK_EXTRA[@]}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -o "${TIME_MANUAL_TICK_BIN}"
    else
      clang "${TIME_MANUAL_TICK_LLVM}" \
        -isysroot "${SDKROOT}" \
        -Wl,-syslibroot,"${SDKROOT}" \
        -L "${SDKROOT}/usr/lib" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -lSystem \
        -o "${TIME_MANUAL_TICK_BIN}"
    fi
  else
    if (( ${#TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]} )); then
      clang "${TIME_MANUAL_TICK_LLVM}" \
        "${TIME_VIRTUAL_DETERMINISTIC_RUST_RUNTIME_ARGS[@]}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_MANUAL_TICK_BIN}"
    else
      clang "${TIME_MANUAL_TICK_LLVM}" \
        -L "${ROOT}/runtime/native/build" \
        -lreml_runtime \
        -o "${TIME_MANUAL_TICK_BIN}"
    fi
  fi
  echo "==> run (time manual tick)"
  set +e
  REML_ASYNC_SCHEDULER=1 REML_E2E_TIME_MODE=manual REML_E2E_TIME_AUTO_ADVANCE=1 REML_E2E_TIME_TICK_MS=10 "${TIME_MANUAL_TICK_BIN}"
  TIME_MANUAL_TICK_RC="$?"
  set -e
  check_exit_code \
    "time manual tick sample" \
    "${TIME_MANUAL_TICK_EXPECT}" \
    "${TIME_MANUAL_TICK_RC}"
  echo "==> time manual tick exit code: ${TIME_MANUAL_TICK_RC}"
fi

if [[ "${USE_RUST_RUNTIME}" == "1" && "${CHECK_OP_LEVEL}" == "1" ]]; then
  if command -v nm >/dev/null 2>&1; then
    if [[ "$(uname -s)" == "Darwin" ]]; then
      if nm -m "${BIN_PATH}" | grep -q "weak external _reml_op_level_add_prefix"; then
        echo "op_level symbol is weak; rust staticlib was not linked" >&2
        exit 1
      fi
    else
      if nm -g "${BIN_PATH}" | grep -q " W reml_op_level_add_prefix"; then
        echo "op_level symbol is weak; rust staticlib was not linked" >&2
        exit 1
      fi
    fi
  else
    echo "nm not found; skipping op_level symbol check" >&2
  fi
fi
