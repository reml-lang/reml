#!/bin/sh
# 移設後は OS 標準のコマンドだけで、全ファイルの集合と署名を再確認する。
set -eu
mode=${1:?cli、cpu、gpu-source または gpu-test}
bundle=${2:?移設先}
export PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C
cd "$bundle"
special=$(find . ! -type d ! -type f -print)
if [ -n "$special" ]; then
    echo "リンクまたは特殊ファイルが含まれます" >&2
    exit 1
fi
test "$(cat mode.txt)" = "$mode" || { echo "移設した構成が異なります" >&2; exit 1; }
test -x program && test -s links.txt && test -s README.txt && test -s notices/rust/index.json || exit 1
case "$mode" in
    cli|cpu)
        test ! -e LOCAL-TEST-ONLY.txt && test ! -e lib/libEGL.dylib && test ! -e lib/libGLESv2.dylib || exit 1 ;;
    gpu-source|gpu-test)
        test -s LOCAL-TEST-ONLY.txt && test -s lib/libEGL.dylib && test -s lib/libGLESv2.dylib || exit 1
        if [ "$mode" = gpu-source ]; then test -s notices/angle/SDK-SHA256SUMS; fi ;;
    *) exit 2 ;;
esac
# 記録済みの一覧からファイル名を受け取らず、追加分も検出する。
entries=$(find . -type f ! -path ./SHA256SUMS -exec shasum -a 256 {} +)
if [ "${3:-}" = --list ]; then
    printf '%s\n' "$entries" | sort
    exit 0
fi
printf '%s\n' "$entries" | sort | cmp - SHA256SUMS || {
    echo '移設後のファイル一覧または SHA-256 が一致しません' >&2
    exit 1
}
for file in program lib/*; do
    codesign --verify --strict "$file"
done
shasum -a 256 SHA256SUMS
