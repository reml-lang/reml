#!/usr/bin/env bash
set -u

repository_root=$(cd "$(dirname "$0")/../.." && pwd)
runner="${REML_EXAMPLE_RUNNER:-$repository_root/tools/reml/target/debug/reml}"

if [ ! -x "$runner" ]; then
  echo "execution.wasm.runner_unavailable: build tools/reml --bin reml first" >&2
  exit 2
fi

run_and_capture() {
  "$@" >/dev/null 2>/dev/null
  status=$?
  return "$status"
}

failed=0
for case in \
  core_control:0 \
  core_loop:0 \
  core_numeric:0 \
  core_collections:7 \
  core_record:6 \
  core_adt:9 \
  core_option_result:9 \
  core_closure:12 \
  core_string:0
do
  fixture=${case%%:*}
  expected=${case##*:}
  source="$repository_root/tests/examples/wasm/$fixture.reml"

  run_and_capture "$runner" run --engine aot "$source"
  native=$?
  run_and_capture "$runner" run --engine aot --target wasm32-unknown-unknown "$source"
  wasm=$?
  if [ "$native" -ne "$expected" ] || [ "$wasm" -ne "$expected" ]; then
    echo "FAIL $fixture expected=$expected native=$native wasm=$wasm" >&2
    failed=1
  else
    echo "PASS $fixture native=$native wasm=$wasm"
  fi
done

core_manifest_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-core-manifest.XXXXXX")
run_and_capture "$runner" build --engine aot --target wasm32-unknown-unknown \
  --keep-artifacts "$core_manifest_artifacts" \
  "$repository_root/tests/examples/wasm/core_collections.reml"
core_manifest_build=$?
if [ "$core_manifest_build" -ne 0 ] || \
  ! jq -e '.schema == "reml.wasm-artifact/1" and
    .target_contract.canonical_target == "wasm32-unknown-unknown" and
    .artifact_kind == "core_module" and .entry_model == "reactor" and
    .validation_passed == true and .imports == [] and
    (.digests.module | length) == 64' \
    "$core_manifest_artifacts/manifest.json" >/dev/null; then
  echo "FAIL Core artifact manifest" >&2
  failed=1
else
  echo "PASS Core artifact manifest"
fi

component_source="$repository_root/tests/examples/wasm/component_scalar_library.reml"
component_build_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-component-build.XXXXXX")
run_and_capture "$runner" build --engine aot --target wasm32-wasip2 --entry reactor \
  --keep-artifacts "$component_build_artifacts" "$component_source"
component_build=$?
if [ "$component_build" -ne 0 ] || \
  ! jq -e '.schema == "reml.wasm-artifact/1" and
    .target_contract.host_profile == "none" and
    .artifact_kind == "component" and .entry_model == "reactor" and
    .validation_passed == true and (.digests.component | length) == 64' \
    "$component_build_artifacts/manifest.json" >/dev/null; then
  echo "FAIL component library build" >&2
  failed=1
else
  echo "PASS component library build without host"
fi

component_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-component-manifest.XXXXXX")
run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry reactor \
  --keep-artifacts "$component_artifacts" "$component_source"
component=$?
if [ "$component" -ne 7 ] || \
  ! jq -e '.schema == "reml.wasm-artifact/1" and
    .target_contract.canonical_target == "wasm32-wasip2" and
    .artifact_kind == "component" and .entry_model == "reactor" and
    .validation_passed == true and .imports == [] and
    (.exports | index("echo-int")) != null and
    (.digests.component | length) == 64 and (.digests.wit | length) == 64' \
    "$component_artifacts/manifest.json" >/dev/null; then
  echo "FAIL component expected=7 actual=$component" >&2
  failed=1
else
  echo "PASS component library=7 with artifact manifest"
fi

generic_wasi_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-wasi-generic-build.XXXXXX")
run_and_capture "$runner" build --engine aot --target wasm32-wasip2 --entry command \
  --keep-artifacts "$generic_wasi_artifacts" \
  "$repository_root/tests/examples/wasm/core_control.reml"
generic_wasi=$?
if [ "$generic_wasi" -ne 0 ] || [ ! -f "$generic_wasi_artifacts/module.component.wasm" ] || \
  ! jq -e '.schema == "reml.wasm-artifact/1" and
    .target_contract.canonical_target == "wasm32-wasip2" and
    .artifact_kind == "component" and .entry_model == "command" and
    .validation_passed == true and
    .imports == ["wasi:cli/exit@0.2.12"] and
    .exports == ["wasi:cli/run@0.2.12"] and
    .capabilities == ["wasi.exit"] and
    .digests.effective_grant == null and
    .toolchain.wasi_preview1_component_adapter == null and
    (.digests.component | length) == 64' \
    "$generic_wasi_artifacts/manifest.json" >/dev/null; then
  echo "FAIL generic WASI command build without transform hook" >&2
  failed=1
else
  echo "PASS generic WASI command build without transform hook"
fi

wasi_source="$repository_root/tests/examples/wasm/wasi_file_transform.reml"
wasi_root=$(mktemp -d "${TMPDIR:-/tmp}/reml-wasi-fixture.XXXXXX")
wasi_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-wasi-artifacts.XXXXXX")
wasi_outcome="$wasi_artifacts/outcome-v2.json"
wasi_build_artifacts=$(mktemp -d "${TMPDIR:-/tmp}/reml-wasi-build-artifacts.XXXXXX")
cp "$repository_root/tests/examples/wasm/wasi-fixture/input.txt" "$wasi_root/input.txt"
wasi_capabilities=(--capability wasi.stdio --capability wasi.clock.wall)

run_and_capture "$runner" build --engine aot --target wasm32-wasip2 --entry command \
  --keep-artifacts "$wasi_build_artifacts" "${wasi_capabilities[@]}" \
  "$wasi_source" -- input.txt output.txt
wasi_build=$?
run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --host wasmtime --wasi-preopen "$wasi_root::." --wasi-stdin Z \
  --outcome "$wasi_outcome" --outcome-contract-version 2 \
  --keep-artifacts "$wasi_artifacts" "${wasi_capabilities[@]}" \
  "$wasi_source" -- input.txt output.txt
wasi_run=$?
if [ "$wasi_build" -ne 0 ] || [ "$wasi_run" -ne 0 ] || \
  ! grep -q 'HELLO, REML WASI 0.2!' "$wasi_root/output.txt" || \
  ! jq -e --slurpfile capability "$wasi_artifacts/module.capabilities.json" \
    --slurpfile manifest "$wasi_artifacts/manifest.json" \
    '.schema == "reml.execution.outcome/2" and
      .target_contract.entry_model == "command" and
      .execution_host == "wasmtime" and
      .output_capture.stdout.complete == true and
      .resources.ceilings.memory_bytes == 67108864 and
      (.provenance.request.sha256 | length) == 64 and
      (.provenance.profile.sha256 | length) == 64 and
      .provenance.effective_grant.sha256 == $capability[0].effective_grant_sha256 and
      .provenance.effective_grant.sha256 == $manifest[0].digests.effective_grant' \
    "$wasi_outcome" >/dev/null; then
  echo "FAIL WASI command build/run/file transform" >&2
  failed=1
else
  echo "PASS WASI command build/run/file transform with grant digest identity"
fi

wasi_status_outcome="$wasi_artifacts/exit-outcome.json"
stdin_source="$repository_root/tests/examples/runtime_smoke/p50-io-filesystem-path-portable-std-multi-layer-gap-002-read-stdin-wasm-smoke.reml"
run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --capability wasi.stdio --wasi-stdin Z --outcome "$wasi_status_outcome" "$stdin_source"
wasi_stdin=$?
if [ "$wasi_stdin" -ne 0 ] || ! jq -e '.audit[]
    | select(.event == "execution.wasi.component_validated")
    | .effective_grant.stdio_directions == ["stdin"] and
      .effective_grant.preopen_guest_paths == []' "$wasi_status_outcome" >/dev/null; then
  echo "FAIL WASI command explicit stdin" >&2
  failed=1
else
  echo "PASS WASI command explicit stdin without preopen"
fi

for expected in 1 7; do
  run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
    --host wasmtime --outcome "$wasi_status_outcome" \
    --code "fn main() -> Int = $expected"
  wasi_status=$?
  if [ "$wasi_status" -ne "$expected" ] || ! jq -e --argjson expected "$expected" \
    '.termination == "exited" and .exit_status == $expected and .diagnostics == []' \
    "$wasi_status_outcome" >/dev/null; then
    echo "FAIL WASI command exit status $expected" >&2
    failed=1
  else
    echo "PASS WASI command exit status $expected"
  fi
done

run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --host wasmtime --wasi-preopen "$wasi_root::." --outcome "$wasi_status_outcome" \
  "${wasi_capabilities[@]}" "$repository_root/tests/examples/wasm/core_trap_divide_by_zero.reml"
wasi_trap=$?
if [ "$wasi_trap" -ne 1 ] || ! jq -e \
  '.termination == "rejected" and .exit_status == null and .diagnostics[0].code == "execution.program.panic"' \
  "$wasi_status_outcome" >/dev/null; then
  echo "FAIL WASI command trap classification" >&2
  failed=1
else
  echo "PASS WASI command trap classification"
fi

run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --host wasmtime --outcome "$wasi_status_outcome" \
  "${wasi_capabilities[@]}" "$wasi_source" -- input.txt denied.txt
wasi_denied=$?
if [ "$wasi_denied" -ne 1 ] || [ -e "$wasi_root/denied.txt" ] || \
  ! jq -e '.diagnostics[0].code == "execution.wasi.grant_insufficient" and
    .diagnostics[0].details.missing_capabilities == ["wasi.filesystem.preopen"]' \
    "$wasi_status_outcome" >/dev/null; then
  echo "FAIL WASI missing preopen denial" >&2
  failed=1
else
  echo "PASS WASI missing preopen denial"
fi

run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --host wasmtime --wasi-preopen "$wasi_root::." --wasi-stdin Z \
  "${wasi_capabilities[@]}" "$wasi_source" -- ../AGENTS.md escaped.txt
wasi_escape=$?
if [ "$wasi_escape" -ne 1 ] || [ -e "$wasi_root/escaped.txt" ]; then
  echo "FAIL WASI preopen escape denial" >&2
  failed=1
else
  echo "PASS WASI preopen escape denial"
fi

wasi_native_outcome=$(mktemp "${TMPDIR:-/tmp}/reml-wasi-native-only.XXXXXX")
run_and_capture "$runner" build --engine aot --target wasm32-wasip2 --entry command \
  --outcome "$wasi_native_outcome" "${wasi_capabilities[@]}" \
  "$repository_root/tests/examples/wasm/wasi_native_only_rejected.reml"
wasi_native_only=$?
if [ "$wasi_native_only" -ne 1 ] || \
  ! grep -q 'target.wasm.runtime_symbol_unavailable' "$wasi_native_outcome" || \
  grep -q 'link_failed' "$wasi_native_outcome"; then
  echo "FAIL WASI native-only std API source diagnostic" >&2
  failed=1
else
  echo "PASS WASI native-only std API source diagnostic"
fi

wasi_limit_outcome=$(mktemp "${TMPDIR:-/tmp}/reml-wasi-limit.XXXXXX")
run_and_capture "$runner" run --engine aot --target wasm32-wasip2 --entry command \
  --host wasmtime --wasi-preopen "$wasi_root::." --wasi-stdin Z --timeout-ms 5000 \
  --outcome "$wasi_limit_outcome" "${wasi_capabilities[@]}" \
  "$repository_root/tests/examples/wasm/wasi_limit_fuel.reml" -- input.txt limit.txt
wasi_limit=$?
if [ "$wasi_limit" -ne 1 ] || \
  ! grep -q 'execution.wasm.resource_limit' "$wasi_limit_outcome"; then
  echo "FAIL WASI command resource limit" >&2
  failed=1
else
  echo "PASS WASI command resource limit"
fi

trap_outcome=$(mktemp "${TMPDIR:-/tmp}/reml-wasm-trap.XXXXXX")
limit_outcome=$(mktemp "${TMPDIR:-/tmp}/reml-wasm-limit.XXXXXX")
run_and_capture "$runner" run --engine aot --target wasm32-unknown-unknown \
  --outcome "$trap_outcome" "$repository_root/tests/examples/wasm/core_trap_divide_by_zero.reml"
trap_status=$?
run_and_capture "$runner" run --engine aot --target wasm32-unknown-unknown \
  --outcome "$limit_outcome" "$repository_root/tests/examples/wasm/core_limit_fuel.reml"
limit_status=$?

if [ "$trap_status" -ne 1 ] || ! grep -q 'execution.program.panic' "$trap_outcome"; then
  echo "FAIL divide-by-zero diagnostic" >&2
  failed=1
else
  echo "PASS divide-by-zero diagnostic"
fi
if [ "$limit_status" -ne 1 ] || ! grep -q 'execution.wasm.resource_limit' "$limit_outcome"; then
  echo "FAIL resource-limit diagnostic" >&2
  failed=1
else
  echo "PASS resource-limit diagnostic"
fi

rm -f "$trap_outcome" "$limit_outcome" "$wasi_native_outcome" "$wasi_limit_outcome"
rm -rf "$wasi_root" "$wasi_artifacts" "$wasi_build_artifacts" "$generic_wasi_artifacts" \
  "$core_manifest_artifacts" "$component_build_artifacts" "$component_artifacts"
exit "$failed"
