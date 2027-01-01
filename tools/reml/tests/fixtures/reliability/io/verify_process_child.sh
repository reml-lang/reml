#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

run_case() {
  local case_name=$1 status=0
  shift
  "$reml" run --engine aot --backend llvm --profile debug --capability process --capability signal --capability clock \
    --keep-artifacts "$workspace/$case_name-artifacts" --outcome "$workspace/$case_name.json" \
    "$@" "$fixtures/$case_name.reml" > "$case_name.stdout" 2> "$case_name.stderr" || status=$?
  printf '%s\n' "$status" > "$case_name.status"
  if [[ "$status" != 42 ]]; then
    cat "$case_name.stderr" >&2
    printf '%s の終了値は %s でした（期待値42）。\n' "$case_name" "$status" >&2
    return 1
  fi
}

run_case process_child_kill --env "REML_EFFECT_LOG_PATH=$workspace/process.audit"
sed 's/^\[audit\] [^ ]* //' process.audit | jq -es '
  map(.envelope.metadata | select(.["event.kind"] | startswith("process."))) as $events
  | ($events | length) == 8
    and ($events | all(has("process.pid") and has("process.command") and has("process.exit_status")))
    and ($events | any(.["event.kind"] == "process.wait" and .["process.error_kind"] == "timed_out"))
    and ($events | any(.["event.kind"] == "process.kill" and .["process.signal"] == 9 and (has("process.error_kind") | not)))
    and ($events | any(.["event.kind"] == "process.kill" and .["process.error_kind"] == "spawn_failed"))
    and ($events | map(select(.["process.exit_status"] == -9)) | length) == 2
    and ($events | any(.["process.exit_status"] == 0))
' > process.audit-check.json
printf '待機の期限切れ、停止、再待機、終了状態と監査を照合しました。\n'

run_case process_child_drop --env "REML_N132_DROP_DIR=$workspace"
test -f observed
printf 'ハンドルのスコープ終了後も子が処理を続け、自然終了することを照合しました。\n'
