#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
headers=${3:?ネイティブランタイムのヘッダーディレクトリを指定してください}
native_archive=${REML_RUNTIME_PATH:?Cランタイムの絶対パスを指定してください}
rust_archive=${REML_RUST_RUNTIME_PATH:?Rustランタイムの絶対パスを指定してください}
pcre2_prefix=${PCRE2_PREFIX:-$(brew --prefix pcre2)}
fixtures="$(cd "$(dirname "$0")" && pwd -P)"
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

"$reml" build --keep-artifacts "$workspace/artifacts" --capability runtime.io \
  "$fixtures/ffi_resource_exit.reml" > build.stdout 2> build.stderr || {
  cat build.stderr >&2
  exit 1
}
# Cドライバーのmainから、公開ビルドが生成したReml関数へ資源を渡す。
sed 's/@main(/@reml_unused_main(/g' artifacts/module.ll > ffi_resource_exit.ll
clang -c ffi_resource_exit.ll -o ffi_resource_exit.o
clang -Wall -Wextra -Werror -I "$headers" "$fixtures/ffi_resource_exit.c" \
  ffi_resource_exit.o "$native_archive" "$rust_archive" \
  -L "$pcre2_prefix/lib" -lpcre2-8 \
  -framework CoreFoundation -framework CoreServices -framework Security -o ffi_resource_exit

run_case() {
  local case_id="$1" expected="$2" status=0
  ./ffi_resource_exit "$case_id" > "$case_id.stdout" 2> "$case_id.stderr" || status=$?
  printf '%s\n' "$status" > "$case_id.status"
  if [[ "$status" != "$expected" ]]; then
    cat "$case_id.stderr" >&2
    printf '%s の終了値は %s でした（期待値 %s）\n' "$case_id" "$status" "$expected" >&2
    exit 1
  fi
}

run_case register 42
run_case borrow-ok 42
run_case borrow-error 42
run_case transfer 42
run_case borrow-panic 1
run_case close-panic 1
for case_id in borrow-panic close-panic; do
  rg -qx 'caller defer' "$case_id.stdout"
done
rg -q 'public resource borrower panicked' borrow-panic.stderr
rg -q 'public resource release panicked' close-panic.stderr
printf '%s\n' '登録、借用のOk・Err・panic、移転失敗からの復旧、解放のpanicを照合しました。'
