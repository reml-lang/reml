#!/bin/sh
# 起動時間と常駐メモリの基準値を測る。使い方:
#   measure_baseline.sh <reml-ide.app> [開くフォルダ]
# 設定と状態は使い捨ての場所に作り、利用者のものには触れない。
set -eu
app=${1:?usage: measure_baseline.sh <reml-ide.app> [folder]}
exe=$app/Contents/MacOS/reml-ide
work=$(mktemp -d "${TMPDIR:-/tmp}/ide-baseline.XXXXXX")
folder=${2:-$work/w}
mkdir -p "$work/w"
echo hi > "$work/w/a.txt"
trap 'rm -rf "$work"; defaults delete dev.reml.ide.baseline 2>/dev/null || true' EXIT
export REML_IDE_SETTINGS=dev.reml.ide.baseline REML_IDE_STATE=$work/state

echo "first frame without a window (seconds, 7 runs, sorted):"
for _ in 1 2 3 4 5 6 7; do
    /usr/bin/time -p "$exe" --snapshot "$work/s.png" "$work/w/a.txt" 2>&1 | awk '/^real/ {print $2}'
done | sort -n | tr '\n' ' '
echo

echo "idle after 4 s with $folder (3 runs):"
for _ in 1 2 3; do
    open -n --env REML_IDE_SETTINGS=$REML_IDE_SETTINGS --env REML_IDE_STATE=$REML_IDE_STATE "$app" --args "$folder"
    sleep 4
    pid=$(pgrep -f "$exe $folder\$" | tail -1)
    footprint=$(vmmap -summary "$pid" 2>/dev/null | awk '/^Physical footprint:/ {print $3; exit}')
    rss=$(( $(ps -o rss= -p "$pid") / 1024 ))
    threads=$(ps -M -p "$pid" | tail -n +2 | wc -l | tr -d ' ')
    echo "  footprint=$footprint rss=${rss}MB threads=$threads"
    kill "$pid"
    sleep 1
done
