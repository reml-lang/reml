#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
workspace=$(cd "$workspace" && pwd -P)

run_case() {
  local name=$1 expected=$2 actual=0
  shift 2
  local out="$workspace/$name"
  mkdir "$out"
  (
    cd "$out"
    "$reml" run --engine aot --backend llvm --profile debug --timeout-ms 10000 \
      --env "REML_EFFECT_LOG_PATH=$out/process.audit" \
      --keep-artifacts "$out/artifacts" --outcome "$out/outcome.json" \
      "$@" "$fixtures/$name.reml" > stdout 2> stderr
  ) || actual=$?
  printf '%s\n' "$actual" > "$out/status"
  if [[ "$actual" != "$expected" ]]; then
    cat "$out/stderr" "$out/stdout" >&2
    printf '%s の終了値は %s でした（期待値 %s）。\n' "$name" "$actual" "$expected" >&2
    return 1
  fi
  printf '%s の終了値 %s を照合しました。\n' "$name" "$actual"
}

process_audit() {
  local out="$workspace/$1"
  sed -n 's/^\[audit\] process\.[^ ]* //p' "$out/process.audit" | jq -es "$2" > "$out/audit-check.json"
}

run_case system_process_status 42 --capability process \
  --capability platform.posix.process.spawn --capability platform.posix.process.wait
process_audit system_process_status '
  map(.envelope.metadata | select(.["event.kind"] == "process.wait") | .["process.exit_status"])
  == [7, -15, -9]
'

run_case platform_process_transfer 42 --capability process --capability clock \
  --capability platform.posix.process.wait
process_audit platform_process_transfer '
  map(.envelope.metadata) as $events
  | ($events | map(select(.["event.kind"] == "process.transfer"))) as $transfers
  | ($events | map(.["process.pid"]) | unique | length) == 1
    and ($events | all(.["process.pid"] > 0 and .["process.command"] == "/bin/sleep"))
    and ($events | any(.["event.kind"] == "process.wait" and .["process.error_kind"] == "timed_out"))
    and ($transfers | map(.["process.operation"])) == [
      "std.platform.system.process.into_child", "std.platform.system.process.from_child",
      "std.platform.system.process.into_child", "std.platform.system.process.from_child"
    ]
    and ($transfers | map(.["process.exit_status"])) == [null, -9, -9, -9]
    and ($transfers | all(has("process.error_kind") | not))
'

run_case platform_process_transfer_denied 42 --capability platform.posix.process.spawn \
  --capability platform.posix.process.wait
process_audit platform_process_transfer_denied '
  map(.envelope.metadata) | length == 1 and all(
    .["event.kind"] == "process.transfer"
    and .["process.operation"] == "std.platform.system.process.into_child"
    and .["process.error_kind"] == "permission_denied"
    and .["process.command"] == "/bin/sh"
    and .["process.pid"] > 0
  )
'

run_case platform_process_transfer_rejected 1 --capability process
test "$(rg -c 'ownership.unique.use_after_move' "$workspace/platform_process_transfer_rejected/stderr")" = 2
rg -q 'ownership.scoped_io.borrow_escape' "$workspace/platform_process_transfer_rejected/stderr"
