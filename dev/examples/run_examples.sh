#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

SPEC_CORE_REQUIRED_SOURCE_DIRS=(
  "spec/values/cases/core/control_flow"
  "spec/source/cases/core/literals"
  "spec/values/cases/core/lambda"
)

SPEC_CORE_REQUIRED_EXPECTED_DIRS=(
  "compiler/frontend/tests/golden/language/values/core/control_flow"
  "compiler/frontend/tests/golden/language/source/core/literals"
  "compiler/frontend/tests/golden/language/values/core/lambda"
)

usage() {
  cat <<'EOF'
usage: dev/examples/run_examples.sh --suite <name> [--with-audit] [--update-golden]

利用可能なスイート:
  spec_core       - 言語仕様書に由来する BNF サンプル（phase4-scenario-matrix 参照）
  practical       - docs/spec/3-x 由来の実務サンプル（phase4-scenario-matrix 参照）
  language_impl_samples - manifest管理された33件の言語処理系research sampleをAOT実行
  platform_layer  - Platform Layering 向け回帰サンプル（phase4-scenario-matrix 参照）
  std_io           - tests/examples/practical/std_io/ 以下の Reader/Writer サンプル
  std_path         - tests/examples/practical/std_path/ 以下のセキュリティサンプル
  std_net          - tests/examples/practical/std_net/ 以下の practical net サンプル
  std_system_runtime - tests/examples/practical/std_system_runtime/ 以下の runtime practical サンプル
  std_tools_test   - tests/examples/practical/std_tools_test/ 以下の test practical サンプル
  std_system_diagnostics - libraries/std/diagnostics/tests/examples/ 以下の監査パイプラインサンプル
  std_system_config - libraries/std/config/tests/examples/cli の Config CLI サンプル
  native           - native embedding frontend / LLVM verifier / compile-link-run
EOF
}

SUITE=""
WITH_AUDIT=false
UPDATE_GOLDEN=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --suite)
      SUITE="$2"
      shift 2
      ;;
    --with-audit)
      WITH_AUDIT=true
      shift
      ;;
    --update-golden)
      UPDATE_GOLDEN=true
      WITH_AUDIT=true
      shift
      ;;
    *)
      usage
      exit 1
      ;;
  esac
done

if [[ -z "${SUITE}" ]]; then
  usage
  exit 1
fi

if [[ "${SUITE}" == "native" ]]; then
  if [[ "${WITH_AUDIT}" == true || "${UPDATE_GOLDEN}" == true ]]; then
    echo "native スイートでは --with-audit / --update-golden オプションは未対応です。" >&2
    exit 1
  fi
  LLVM_OPT="${REML_LLVM_OPT:-opt}"
  LLVM_LLC="${REML_LLVM_LLC:-llc}"
  for tool in "${LLVM_OPT}" "${LLVM_LLC}"; do
    if ! command -v "${tool}" >/dev/null 2>&1; then
      echo "native スイートに必要な LLVM tool が見つかりません: ${tool}" >&2
      exit 1
    fi
    if ! "${tool}" --version | grep -q 'version 19\.'; then
      echo "native スイートは LLVM 19 を要求します: ${tool}" >&2
      exit 1
    fi
  done

  cargo test --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" --test language native_embedding_mir::
  cargo test --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" \
    --features native-unstable --test backend_cli compiles_links_and_runs -- --nocapture
  cargo test --manifest-path "${ROOT}/compiler/backend/llvm/Cargo.toml" \
    --features native-unstable --test backend_cli llvm_verifier_failure_blocks_publication

  NATIVE_SOURCES=(
    "${ROOT}/tests/integration/native/inputs/asm/inline_asm_scalar_output.reml"
    "${ROOT}/tests/integration/native/inputs/llvm_ir/llvm_ir_add_i32.reml"
  )
  if [[ "$(uname -m)" == "x86_64" ]]; then
    NATIVE_SOURCES+=("${ROOT}/tests/integration/native/inputs/asm/inline_asm_rdtsc.reml")
  fi
  for source in "${NATIVE_SOURCES[@]}"; do
    echo "==> checking ${source#${ROOT}/}"
    cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" \
      --bin reml_frontend -- \
      --output json \
      --effect-stage experimental \
      --runtime-capabilities native.inline_asm@experimental,native.llvm_ir@experimental \
      "${source}" >/dev/null
  done

  NATIVE_DIAGNOSTIC_LOG="$(mktemp "${TMPDIR:-/tmp}/reml-native-compile-fail.XXXXXX")"
  if cargo run --quiet --manifest-path "${ROOT}/compiler/frontend/Cargo.toml" \
    --bin reml_frontend -- \
    --output json \
    --effect-stage experimental \
    --runtime-capabilities native.inline_asm@experimental,native.llvm_ir@experimental \
    "${ROOT}/tests/integration/native/inputs/compile_fail/inline_asm_output_not_place.reml" \
    >"${NATIVE_DIAGNOSTIC_LOG}" 2>&1; then
    echo "compile-fail sample が成功してしまいました" >&2
    rm -f "${NATIVE_DIAGNOSTIC_LOG}"
    exit 1
  fi
  if ! grep -q 'native.inline_asm.output_invalid' "${NATIVE_DIAGNOSTIC_LOG}"; then
    echo "compile-fail sample の診断codeが一致しません" >&2
    sed -n '1,120p' "${NATIVE_DIAGNOSTIC_LOG}" >&2
    rm -f "${NATIVE_DIAGNOSTIC_LOG}"
    exit 1
  fi
  rm -f "${NATIVE_DIAGNOSTIC_LOG}"
  exit 0
fi

if [[ "${SUITE}" == "language_impl_samples" ]]; then
  if [[ "${WITH_AUDIT}" == true || "${UPDATE_GOLDEN}" == true ]]; then
    echo "${SUITE} スイートでは --with-audit / --update-golden オプションは未対応です。" >&2
    exit 1
  fi
  node "${ROOT}/dev/examples/run_language_impl_samples.mjs" \
    --engine aot \
    --output-dir reports/build-artifacts/language-impl-samples/current
  exit $?
fi

if [[ "${SUITE}" == "spec_core" || "${SUITE}" == "practical" || "${SUITE}" == "platform_layer" ]]; then
  if [[ "${SUITE}" == "spec_core" ]]; then
    missing=()
    for dir in "${SPEC_CORE_REQUIRED_SOURCE_DIRS[@]}"; do
      if [[ ! -d "${ROOT}/${dir}" ]]; then
        missing+=("${dir}")
      fi
    done
    for dir in "${SPEC_CORE_REQUIRED_EXPECTED_DIRS[@]}"; do
      if [[ ! -d "${ROOT}/${dir}" ]]; then
        missing+=("${dir}")
      fi
    done
    if [[ ${#missing[@]} -gt 0 ]]; then
      {
        echo "spec_core スイートに必要なディレクトリが不足しています。"
        for dir in "${missing[@]}"; do
          echo "  - ${dir}"
        done
        echo "tests/conformance/core.md に記載された入力と期待値の配置を確認してください。"
      } >&2
      exit 1
    fi
  fi
  if [[ "${WITH_AUDIT}" == true || "${UPDATE_GOLDEN}" == true ]]; then
    echo "${SUITE} スイートでは --with-audit / --update-golden オプションは未対応です。" >&2
    exit 1
  fi
  python3 "${ROOT}/dev/examples/run_phase4_suite.py" \
    --suite "${SUITE}" \
    --root "${ROOT}"
  if [[ "${SUITE}" == "platform_layer" ]]; then
    cargo test --manifest-path "${ROOT}/runtime/Cargo.toml" --test platform_layering_phase_f -- --nocapture
    cargo test --manifest-path "${ROOT}/runtime/Cargo.toml" --test platform_layering_phase_h_e2e -- --nocapture
  fi
  exit $?
fi

run_std_system_config_suite() {
  local frontend_dir="${ROOT}/compiler/frontend"
  local manifest_path="../../libraries/std/config/tests/examples/cli/reml.toml"
  local schema_path="../../libraries/std/config/tests/examples/cli/schema.json"
  local base_path="../../libraries/std/config/tests/examples/cli/config_old.json"
  local target_path="../../libraries/std/config/tests/examples/cli/config_new.json"
  local lint_expected="${ROOT}/libraries/std/config/tests/examples/cli/lint.expected.json"
  local diff_expected="${ROOT}/libraries/std/config/tests/examples/cli/diff.expected.json"

  if [[ "${UPDATE_GOLDEN}" == true ]]; then
    echo "==> updating remlc config lint golden"
    (
      cd "${frontend_dir}"
      cargo run --quiet --bin remlc -- \
        config lint \
        --manifest "${manifest_path}" \
        --schema "${schema_path}" \
        --format json
    ) >"${lint_expected}"

    echo "==> updating remlc config diff golden"
    (
      cd "${frontend_dir}"
      cargo run --quiet --bin remlc -- \
        config diff \
        "${base_path}" \
        "${target_path}" \
        --format json
    ) >"${diff_expected}"
    echo "    -> wrote ${lint_expected#${ROOT}/}"
    echo "    -> wrote ${diff_expected#${ROOT}/}"
  else
    echo "==> remlc config lint (human)"
    (
      cd "${frontend_dir}"
      cargo run --quiet --bin remlc -- \
        config lint \
        --manifest "${manifest_path}" \
        --schema "${schema_path}" \
        --format human
    )
    echo "==> remlc config diff (human)"
    (
      cd "${frontend_dir}"
      cargo run --quiet --bin remlc -- \
        config diff \
        "${base_path}" \
        "${target_path}" \
        --format human
    )
  fi
}

if [[ "${SUITE}" == "std_system_config" ]]; then
  run_std_system_config_suite
  exit 0
fi

declare -a FILES=()

case "$SUITE" in
  std_io)
    FILES=("practical/std_io/file_copy/canonical.reml")
    ;;
  std_path)
    FILES=("practical/std_path/security_check/relative_denied.reml")
    ;;
  std_net)
    FILES=(
      "practical/std_net/http_get/canonical.reml"
      "practical/std_net/http_post/canonical.reml"
      "practical/std_net/tcp_accept/canonical.reml"
      "practical/std_net/tcp_close/canonical.reml"
      "practical/std_net/tcp_connect/canonical.reml"
      "practical/std_net/tcp_listen/canonical.reml"
      "practical/std_net/tcp_listener_close/canonical.reml"
      "practical/std_net/udp_close/canonical.reml"
      "practical/std_net/udp_recv/canonical.reml"
      "practical/std_net/udp_send/canonical.reml"
    )
    ;;
  std_system_runtime)
    FILES=("practical/std_system_runtime/capability/stage_mismatch_runtime_bridge.reml")
    ;;
  std_tools_test)
    FILES=(
      "practical/std_tools_test/snapshot/basic_ok.reml"
      "practical/std_tools_test/table/basic_ok.reml"
      "practical/std_tools_test/fuzz/basic_ok.reml"
    )
    ;;
  std_system_diagnostics)
    FILES=("std_system_diagnostics/pipeline_success.reml" "std_system_diagnostics/pipeline_branch.reml")
    ;;
  *)
    echo "未対応のスイート: $SUITE" >&2
    usage
    exit 1
    ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo が見つかりません。Rust Toolchain をセットアップしてください。" >&2
  exit 1
fi

FRONTEND_DIR="${ROOT}/compiler/frontend"

# Stage mismatch を意図的に発生させるサンプルなど、非ゼロ終了を許容する
# 例はここで列挙する。
allows_failure() {
  local example="$1"
  case "$example" in
    practical/std_path/security_check/relative_denied.reml)
      return 0
      ;;
    std_system_diagnostics/pipeline_branch.reml)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

for example in "${FILES[@]}"; do
  if [[ "$SUITE" == std_system_diagnostics ]]; then
    target="${ROOT}/libraries/std/diagnostics/tests/examples/${example#*/}"
  else
    target="${ROOT}/tests/examples/${example}"
  fi
  if [[ ! -f "${target}" ]]; then
    echo "例が見つかりません: ${target}" >&2
    exit 1
  fi

  echo "==> running ${example}"
  allow_failure=false
  if allows_failure "${example}"; then
    allow_failure=true
  fi
  if [[ "${UPDATE_GOLDEN}" == true ]]; then
    diag_tmp="$(mktemp)"
    audit_tmp="$(mktemp)"
    (
      cd "${FRONTEND_DIR}"
      CMD=(cargo run --quiet --bin reml_frontend -- --output json)
      if [[ "${WITH_AUDIT}" == true ]]; then
        CMD+=(--emit-audit-log)
      fi
      CMD+=("${target}")
      if "${CMD[@]}" >"${diag_tmp}" 2>"${audit_tmp}"; then
        :
      else
        code=$?
        if [[ "${allow_failure}" == true ]]; then
          echo "    -> ${example} exited with status ${code} (allowed failure during --update-golden)" >&2
        else
          exit "${code}"
        fi
      fi
    )
    diag_path="${target%.reml}.expected.diagnostic.json"
    audit_path="${target%.reml}.expected.audit.jsonl"
    node "$ROOT/dev/examples/fixture-paths.mjs" "$diag_tmp" "$diag_path" "$audit_tmp" "$audit_path"
    rm -f "${diag_tmp}" "${audit_tmp}"
    echo "    -> updated ${diag_path#${ROOT}/}"
    echo "    -> updated ${audit_path#${ROOT}/}"
  else
    (
      cd "${FRONTEND_DIR}"
      CMD=(cargo run --quiet --bin reml_frontend --)
      if [[ "${WITH_AUDIT}" == true ]]; then
        CMD+=(--emit-audit-log)
      fi
      CMD+=("${target}")
      if "${CMD[@]}"; then
        :
      else
        code=$?
        if [[ "${allow_failure}" == true ]]; then
          echo "    -> ${example} exited with status ${code} (allowed failure)" >&2
        else
          exit "${code}"
        fi
      fi
    )
  fi
done
