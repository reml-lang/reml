#!/bin/sh
# 開発用ツールを使わず、移設済みの計測用実行物を起動する。
set -eu
mode=${1:?cli、cpu、gpu-source または gpu-test}
bundle=${2:?移設済みのフォルダ}
out=${3:?新しい記録先の絶対パス}
case "$mode" in cli|cpu|gpu-source|gpu-test) ;; *) exit 2 ;; esac
case "$out" in /*) ;; *) exit 2 ;; esac
base=$(cd "$bundle" && pwd -P)
mkdir "$out"
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
sh "$(dirname "$0")/check-macos.sh" "$mode" "$base" > "$out/integrity.log" 2>&1
{
    sw_vers
    uname -m
    sysctl hw.model hw.memsize machdep.cpu.brand_string
    echo "$mode"
} > "$out/machine.txt"
set -- "PATH=/usr/bin:/bin" "HOME=$HOME" "TMPDIR=${TMPDIR:-/tmp}"
if [ "$mode" = cli ]; then
    set -- "$@" "$base/program" --version
else
    set -- "$@" REML_GUI_MEASURE=1 REML_TEST_GUI_EVENTS=1
    if [ "$mode" != cpu ]; then
        test -f "$base/LOCAL-TEST-ONLY.txt"
        test -f "$base/lib/libEGL.dylib" && test -f "$base/lib/libGLESv2.dylib"
    fi
    set -- "$@" "$base/program"
fi
cd "$out"
for trial in 1 2 3; do
    log="run-$trial.log"
    /usr/bin/time -l /usr/bin/env -i "$@" > "$log" 2>&1 || { cat "$log"; exit 1; }
    if [ "$mode" = cli ]; then
        grep '^reml ' "$log"
    else
        case "$mode" in cpu) renderer=Cpu ;; gpu-source|gpu-test) renderer=Gpu ;; esac
        grep -q "ゲーム窓 Selection { renderer: $renderer," "$log"
        grep -q '終了通知を確認' "$log"
        grep '^計測 ' "$log"
    fi
    grep -E ' real |maximum resident set size' "$log"
done
