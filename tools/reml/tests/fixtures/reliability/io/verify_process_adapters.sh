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

run_case system_process_status 42 --capability process
process_audit system_process_status '
  map(.envelope.metadata) as $events
  | ($events | map(select(.["event.kind"] == "process.wait") | .["process.exit_status"]))
      == [0, 7, -15, -9, 7, -15, -9]
    and ($events | map(select(.["event.kind"] == "process.spawn")) | length) == 7
'
