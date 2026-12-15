#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

run_case() {
  local name=$1 expected=$2 actual=0
  shift 2
  local out="$workspace/$name"
  mkdir "$out"
  (
    cd "$out"
    "$reml" run --engine aot --backend llvm --profile debug --timeout-ms 10000 \
      --capability process --capability filesystem --capability clock \
      --env "REML_EFFECT_LOG_PATH=$out/process.audit" \
      --env "REML_N100_SCOPE_DIR=$out" --env "REML_N100_DROP_DIR=$out" \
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
  sed -n 's/^\[audit\] process\.[^ ]* //p' "$1/process.audit" | jq -es "$2" > "$1/audit-check.json"
}

run_case system_child_drop 42
test -f system_child_drop/observed
run_case system_child_terminal 42

run_case system_child_scope 42
test -f system_child_scope/natural
process_audit system_child_scope '
  map(.envelope.metadata) as $e
  | ($e | map(select(.["event.kind"] == "process.spawn")) | length) == 3
    and ($e | map(select(.["event.kind"] == "process.kill")) | length) == 2
    and ($e | map(select(.["process.exit_status"] == -9)) | length) == 2
    and ($e | any(.["process.error_kind"] == "timed_out"))
    and ($e | any(.["process.exit_status"] == 0))
'

run_case system_child_scope_panic 1
printf '本体のdefer\n呼び出し側のdefer\n' | cmp - system_child_scope_panic/stdout
rg -q 'プロセス管理スコープの本体で中断' system_child_scope_panic/stderr
process_audit system_child_scope_panic 'map(.envelope.metadata) | any(.["process.exit_status"] == -9)'

run_case system_child_scope_cancel 42 --env REML_ASYNC_SCHEDULER=1 --env REML_ASYNC_WORKERS=3
printf '管理スコープの本体を退出\n管理スコープの本体を退出\n' | cmp - system_child_scope_cancel/stdout
process_audit system_child_scope_cancel '
  map(.envelope.metadata) as $e
  | ($e | map(select(.["event.kind"] == "process.kill")) | length) == 2
    and ($e | map(select(.["process.exit_status"] == -9)) | length) == 2
    and ($e | any(.["event.kind"] == "process.wait" and .["process.error_kind"] == "cancelled"))
'

run_case system_child_scope_escape 1
test "$(rg -c 'ownership.scoped_io.borrow_escape' system_child_scope_escape/stderr)" = 2
rg -q 'effects.contract.mismatch' system_child_scope_escape/stderr

if [[ $(uname -s) == Darwin ]]; then
  "${CC:-cc}" -Wall -Wextra -Werror -dynamiclib "$fixtures/system_child_scope_delay_stop.c" \
    -o "$workspace/delay-stop.dylib"
  run_case system_child_scope_incomplete 42 --env "DYLD_INSERT_LIBRARIES=$workspace/delay-stop.dylib"
  test -f system_child_scope_incomplete/reaped
  process_audit system_child_scope_incomplete '
    map(.envelope.metadata) | any(.["event.kind"] == "process.wait" and .["process.error_kind"] == "timed_out")
  '

  run_case system_child_scope_panic_incomplete 1 --env "DYLD_INSERT_LIBRARIES=$workspace/delay-stop.dylib"
  jq -e '
    .diagnostics | any(
      .message == "回収未完了より先に発生した中断"
      and (.details.cleanup_failures | any(.code == "process.cleanup_incomplete"))
    )
  ' system_child_scope_panic_incomplete/outcome.json > system_child_scope_panic_incomplete/diagnostic-check.json
fi
