#!/usr/bin/env bash

set -u

repo_root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$repo_root"

evidence="tests/reliability/self-host/cases.json"
out_dir="reports/build-artifacts/reml-rust-compiler-reliability-20260924/c00"
runtime_native="$repo_root/runtime/native/build-rrcr-c00/libreml_runtime.a"
runtime_rust="$repo_root/runtime/target/debug/libreml_runtime.a"
frontend="$repo_root/compiler/frontend/target/debug/reml_frontend"
backend="$repo_root/compiler/backend/llvm/target/debug/reml_backend"

for required in "$evidence" "$runtime_native" "$runtime_rust" "$frontend" "$backend"; do
  if [[ ! -f "$required" ]]; then
    echo "required input is missing: $required" >&2
    exit 2
  fi
done

mkdir -p "$out_dir"
status_file="$out_dir/process-status.ndjson"

export REML_RUNTIME_PATH="$runtime_native"
export REML_RUST_RUNTIME_PATH="$runtime_rust"
export REML_FRONTEND="$frontend"
export REML_BACKEND="$backend"

jq -n \
  --arg captured_at "$(date -Iseconds)" \
  --arg commit "$(git rev-parse HEAD)" \
  --arg status "$(git status --short)" \
  --arg rustc "$(rustc -Vv)" \
  --arg cargo "$(cargo -V)" \
  --arg cmake "$(cmake --version | head -1)" \
  --arg ninja "$(ninja --version)" \
  --arg clang "$(clang --version | head -1)" \
  --arg llvm "$(llvm-config --version)" \
  --arg target "$(rustc -vV | sed -n 's/^host: //p')" \
  --arg runtime_native "$runtime_native" \
  --arg runtime_native_sha256 "$(shasum -a 256 "$runtime_native" | awk '{print $1}')" \
  --arg runtime_rust "$runtime_rust" \
  --arg runtime_rust_sha256 "$(shasum -a 256 "$runtime_rust" | awk '{print $1}')" \
  --arg frontend "$frontend" \
  --arg frontend_sha256 "$(shasum -a 256 "$frontend" | awk '{print $1}')" \
  --arg backend "$backend" \
  --arg backend_sha256 "$(shasum -a 256 "$backend" | awk '{print $1}')" \
  --arg reml "$repo_root/tools/reml/target/debug/reml" \
  --arg reml_sha256 "$(shasum -a 256 "$repo_root/tools/reml/target/debug/reml" | awk '{print $1}')" \
  '{
    schema: "reml.rrcr-c00-environment/1",
    captured_at: $captured_at,
    source: {commit: $commit, working_tree: $status},
    target: $target,
    profile: {cargo: "dev", cmake: "Debug", rust_opt_level: 0, native_rust_embedded: true},
    toolchain: {rustc: $rustc, cargo: $cargo, cmake: $cmake, ninja: $ninja, clang: $clang, llvm: $llvm},
    provider: {
      native: {path: $runtime_native, sha256: $runtime_native_sha256},
      rust: {path: $runtime_rust, sha256: $runtime_rust_sha256}
    },
    tools: [
      {role: "frontend", path: $frontend, sha256: $frontend_sha256},
      {role: "backend", path: $backend, sha256: $backend_sha256},
      {role: "public_cli", path: $reml, sha256: $reml_sha256}
    ],
    build_commands: [
      ["cmake", "-S", "runtime/native", "-B", "runtime/native/build-rrcr-c00", "-G", "Ninja", "-DCMAKE_BUILD_TYPE=Debug", "-DBUILD_TESTING=OFF", "-DREML_RUNTIME_RUST_EMBEDDED=ON"],
      ["cmake", "--build", "runtime/native/build-rrcr-c00", "--config", "Debug", "--target", "reml_runtime"],
      ["cargo", "build", "--offline", "--manifest-path", "runtime/Cargo.toml", "--lib"],
      ["cargo", "build", "--offline", "--manifest-path", "compiler/frontend/Cargo.toml", "--bin", "reml_frontend"],
      ["cargo", "build", "--offline", "--manifest-path", "tools/reml/Cargo.toml", "--bin", "reml"],
      ["cargo", "build", "--offline", "--manifest-path", "compiler/backend/llvm/Cargo.toml", "--bin", "reml_backend"]
    ]
  }' >"$out_dir/environment.json"

mode="${1:-}"
if [[ "$mode" == "--environment-only" ]]; then
  echo "C00 environment captured: $out_dir/environment.json"
  exit 0
fi

if [[ "$mode" != "--assemble-only" ]]; then
  : > "$status_file"
  while IFS= read -r case_json; do
    case_name=$(jq -r '.case' <<<"$case_json")
    command_text=$(jq -r \
      --arg old "reports/build-artifacts/self-host-readiness-20260923/fresh/" \
      --arg new "$out_dir/" \
      '.command | map(if startswith($old) then sub($old; $new) else . end) | @sh' \
      <<<"$case_json")
    outcome_path=$(jq -r \
      --arg old "reports/build-artifacts/self-host-readiness-20260923/fresh/" \
      --arg new "$out_dir/" \
      '.command | map(if startswith($old) then sub($old; $new) else . end) | .[index("--outcome") + 1]' \
      <<<"$case_json")

    echo "[C00] $case_name"
    set +e
    eval "$command_text" >"$out_dir/$case_name.stdout" 2>"$out_dir/$case_name.stderr"
    process_status=$?
    set -e

    jq -cn \
      --argjson baseline "$case_json" \
      --arg outcome_path "$outcome_path" \
      --arg stdout_path "$out_dir/$case_name.stdout" \
      --arg stderr_path "$out_dir/$case_name.stderr" \
      --argjson process_status "$process_status" \
      '{case: $baseline.case, baseline: $baseline, fresh: {process_status: $process_status, outcome_path: $outcome_path, stdout_path: $stdout_path, stderr_path: $stderr_path}}' \
      >>"$status_file"
  done < <(jq -c '.cases[]' "$evidence")
fi

comparison_file="$out_dir/comparison.ndjson"
: > "$comparison_file"
while IFS= read -r status_json; do
  outcome_path=$(jq -r '.fresh.outcome_path' <<<"$status_json")
  if [[ -f "$outcome_path" ]]; then
    jq -cn --argjson status "$status_json" --slurpfile outcome "$outcome_path" \
      '$status | .fresh.outcome = $outcome[0]' >>"$comparison_file"
  else
    jq -cn --argjson status "$status_json" \
      '$status | .fresh.outcome_missing = true' >>"$comparison_file"
  fi
done < "$status_file"

jq -s \
  --arg captured_at "$(date -Iseconds)" \
  --arg commit "$(git rev-parse HEAD)" \
  --arg runtime_native "$runtime_native" \
  --arg runtime_native_sha256 "$(shasum -a 256 "$runtime_native" | awk '{print $1}')" \
  --arg runtime_rust "$runtime_rust" \
  --arg runtime_rust_sha256 "$(shasum -a 256 "$runtime_rust" | awk '{print $1}')" \
  --arg frontend "$frontend" \
  --arg frontend_sha256 "$(shasum -a 256 "$frontend" | awk '{print $1}')" \
  --arg backend "$backend" \
  --arg backend_sha256 "$(shasum -a 256 "$backend" | awk '{print $1}')" \
  --arg reml "$repo_root/tools/reml/target/debug/reml" \
  --arg reml_sha256 "$(shasum -a 256 "$repo_root/tools/reml/target/debug/reml" | awk '{print $1}')" \
  '{
    schema: "reml.rrcr-c00-reproduction/1",
    captured_at: $captured_at,
    commit: $commit,
    provider: {
      native: {path: $runtime_native, sha256: $runtime_native_sha256},
      rust: {path: $runtime_rust, sha256: $runtime_rust_sha256}
    },
    tools: [
      {role: "frontend", path: $frontend, sha256: $frontend_sha256},
      {role: "backend", path: $backend, sha256: $backend_sha256},
      {role: "public_cli", path: $reml, sha256: $reml_sha256}
    ],
    cases: .
  }' "$comparison_file" >"$out_dir/reproduction.json"

echo "C00 reproduction complete: $out_dir/reproduction.json"
