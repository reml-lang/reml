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
  mkdir "$out"
  (
    cd "$out"
    "$reml" run --engine aot --backend llvm --profile debug --timeout-ms 12000 \
      --capability process --capability clock --env "REML_EFFECT_LOG_PATH=$out/process.audit" \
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

check_audit() {
  local out="$workspace/$1"
  sed -n 's/^\[audit\] [^ ]* //p' "$out/process.audit" | jq -es "$2" > "$out/audit-check.json"
}

run_case retry process_output_retry 42 --capability memory --capability filesystem
check_audit retry '
  map(.envelope.metadata | select(.["event.kind"] == "process.wait"))
  | map([.["process.pid"], .["process.error_kind"], .["process.exit_status"]]) as $waits
  | ($waits | length) == 5
    and $waits[0][0] == $waits[1][0] and $waits[1][0] == $waits[2][0]
    and $waits[3][0] == $waits[4][0] and $waits[2][0] != $waits[3][0]
    and ($waits | map(.[1:])) == [
      ["timed_out", null], ["timed_out", null], [null, 7], ["spawn_failed", null], [null, 23]
    ]
'

run_case unsupported process_output_unavailable 42 --capability memory
check_audit unsupported '
  map(.envelope.metadata | select(.["event.kind"] == "process.wait"))
  | map([.["process.error_kind"], .["process.exit_status"]]) == [["unsupported", null], [null, 7]]
'

run_case denied process_output_unavailable 43
check_audit denied '
  map(.envelope.metadata) as $events
  | ($events | map(select(.["event.kind"] == "process.wait") | [.["process.error_kind"], .["process.exit_status"]])) ==
    [["permission_denied", null], [null, 7]]
    and ($events | any(.["capability.id"] == "memory" and .["capability.error.code"] == "execution.capability.denied"))
'
