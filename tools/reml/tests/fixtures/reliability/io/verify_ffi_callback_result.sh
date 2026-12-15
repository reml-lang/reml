#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
native_archive=${REML_RUNTIME_PATH:?Cランタイムの絶対パスを指定してください}
fixtures="$(cd "$(dirname "$0")" && pwd -P)"
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

cp "$native_archive" "$workspace/libreml_callback_fixture.a"
clang -Wall -Wextra -Werror -c "$fixtures/ffi_callback_result.c" -o "$workspace/ffi_callback_result.o"
ar -r "$workspace/libreml_callback_fixture.a" "$workspace/ffi_callback_result.o"
export REML_RUNTIME_PATH="$workspace/libreml_callback_fixture.a"

for backend in llvm qbe cranelift; do
  status=0
  "$reml" run --engine aot --backend "$backend" --profile debug \
    --capability ffi --capability c-ffi --capability runtime.io \
    --keep-artifacts "$workspace/$backend-artifacts" --outcome "$workspace/$backend.json" \
    "$fixtures/ffi_callback_result.reml" > "$backend.stdout" 2> "$backend.stderr" || status=$?
  printf '%s\n' "$status" > "$backend.status"
  if [[ "$status" != 42 ]]; then
    cat "$backend.stderr" >&2
    printf '%s の終了値は %s でした（期待値42）\n' "$backend" "$status" >&2
    exit 1
  fi
  test "$(rg -c '^callback defer$' "$backend.stdout")" = 3
  test "$(rg -c 'ffi\.callback\.call_failed' "$backend.stderr")" = 9
  printf '%s の型付き戻り値、C側の中断と継続、後始末、監査、再利用、入れ子、void、所有戻り値を照合しました。\n' "$backend"
done
