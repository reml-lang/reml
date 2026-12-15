#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
workspace=$(cd "$workspace" && pwd -P)

run_case() {
  local name=$1 fixture=$2 expected=$3 actual=0
  shift 3
  local out="$workspace/$name"
  (
    cd "$out"
    "$reml" run --engine aot --backend llvm --profile debug --timeout-ms 15000 \
      --capability memory --capability filesystem --capability process \
      --env "REML_EFFECT_LOG_PATH=$out/memory.audit" \
      --keep-artifacts "$out/artifacts" --outcome "$out/outcome.json" \
      "$@" "$fixtures/$fixture.reml" > stdout 2> stderr
  ) || actual=$?
  printf '%s\n' "$actual" > "$out/status"
  if [[ "$actual" != "$expected" ]]; then
    cat "$out/stderr" "$out/stdout" >&2
    printf '%s の終了値は %s でした（期待値 %s）。\n' "$name" "$actual" "$expected" >&2
    return 1
  fi
  printf '%s の終了値 %s を照合しました。\n' "$name" "$actual"
}

mkdir "$workspace/ownership" "$workspace/rejected"
printf 'backing' > "$workspace/ownership/backing"
run_case ownership platform_memory_ownership 42 --env "REML_N181_SHM=/reml-n181-$$"
printf 'backing' | cmp - "$workspace/ownership/backing"
sed -n 's/^\[audit\] memory\.[^ ]* //p' "$workspace/ownership/memory.audit" | jq -es '
  map(.envelope.metadata) as $events
  | ($events | map(select(.["event.kind"] == "memory.remap") | .["memory.error_kind"])) ==
    ["invalid_argument", null, "unsupported"]
    and ($events | map(select(.["event.kind"] == "memory.transfer") | [.["memory.operation"], .["memory.error_kind"]])) ==
      [["into_shared", "unsupported"], ["into_mapped", null], ["into_shared", null]]
    and ($events | map(select(.["event.kind"] == "memory.release") | .["memory.operation"])) ==
      ["munmap", "unmap", "shared_close", "shared_close"]
' > "$workspace/ownership/audit-check.json"
run_case rejected platform_memory_rejected 1
test "$(rg -c 'ownership.unique.use_after_move' "$workspace/rejected/stderr")" = 3

if [[ $(uname -s) == Darwin ]]; then
  mkdir "$workspace/fault"
  printf 'mapped' > "$workspace/fault/release-target"
  "${CC:-cc}" -std=c11 -D_DARWIN_C_SOURCE -Wall -Wextra -Werror -dynamiclib \
    "$fixtures/platform_memory_release_failure.c" -o "$workspace/release-failure.dylib"
  run_case fault platform_memory_release_failure 42 \
    --env "DYLD_INSERT_LIBRARIES=$workspace/release-failure.dylib"
  printf 'close_backing\nunmap\n' | cmp - "$workspace/fault/release-trace"
  sed -n 's/^\[audit\] memory\.[^ ]* //p' "$workspace/fault/memory.audit" | jq -es '
    map(.envelope.metadata | select(.["event.kind"] == "memory.release"))
    | length == 1 and all(
      .["memory.operation"] == "unmap" and .["memory.stage"] == "close_backing"
      and .["memory.error_kind"] == "system_failure"
    )
  ' > "$workspace/fault/audit-check.json"
fi
