#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?未作成の出力先を指定してください}
reml=${2:?remlの実行ファイルを指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

"${CC:-cc}" -Wall -Wextra -Werror -dynamiclib "$fixtures/naming_resolver_probe.c" -o resolver-probe.dylib

actual=0
"$reml" run --engine aot --backend llvm --profile debug --timeout-ms 12000 \
  --capability net --capability filesystem --capability clock \
  --env REML_ASYNC_SCHEDULER=1 --env REML_ASYNC_WORKERS=1 \
  --env "DYLD_INSERT_LIBRARIES=$workspace/resolver-probe.dylib" \
  --keep-artifacts "$workspace/artifacts" --outcome "$workspace/outcome.json" \
  "$fixtures/naming_resolver.reml" >stdout 2>stderr || actual=$?
printf '%s\n' "$actual" >status

if [[ $actual != 42 ]]; then
  cat stderr stdout >&2
  printf '名前解決の公開対照は %s で終了しました。\n' "$actual" >&2
  exit 1
fi
test ! -s stderr
test ! -e unexpected-started
for event in async-started scheduler-peer async-returned async-release async-finished sync-finished \
             cancel-started cancel-release cancel-finished; do
  test -f "$event"
done
printf '%s\n' '開始前の拒否、非同期の期限切れと取消し、同期のOS完了待機、名前解決の失敗を照合しました。'
