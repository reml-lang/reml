#!/bin/sh
# 画面の見た目が変わっていないかを、窓なしの描画で確かめる（編集欄だけの --snapshot と、
# 窓ぜんたいの --window-snapshot）。使い方:
#   snapshot_baseline.sh record <reml-ide.app> <出力先>    基準の画像を作る
#   snapshot_baseline.sh compare <reml-ide.app> <出力先>   基準と比べる（違えば 1 で終わる）
# 設定と状態は使い捨てで、利用者のものには触れない。
set -eu
mode=${1:?record|compare}; app=${2:?app}; dir=${3:?directory}
exe=$app/Contents/MacOS/reml-ide
work=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/ide-snapshot.XXXXXX")" && pwd -P)
trap 'rm -rf "$work"; defaults delete dev.reml.ide.snapshot 2>/dev/null || true' EXIT
export REML_IDE_SETTINGS=dev.reml.ide.snapshot REML_IDE_STATE=$work/state
mkdir -p "$dir" "$work/w/sub"
cat > "$work/w/sample.reml" <<'REML'
module sample

fn add(a: Int, b: Int) -> Int = a + b

fn main() -> Int {
  let x = add(1, 2)
  x
}
REML
echo "plain text" > "$work/w/a.txt"
echo "nested" > "$work/w/sub/b.txt"

shoot() { # 名前 引数...
    name=$1; shift
    perl -e 'alarm 60; exec @ARGV' "$exe" "$@" >/dev/null 2>&1 || { echo "FAILED   $name"; failed=1; return 0; }
    out=$work/$name.png
    if [ "$mode" = record ]; then cp "$out" "$dir/$name.png"; echo "recorded $name"; return 0; fi
    if cmp -s "$out" "$dir/$name.png"; then echo "same     $name"; else echo "DIFFERENT $name"; cp "$out" "$dir/$name.new.png"; failed=1; fi
}
failed=0
shoot reml --snapshot "$work/reml.png" "$work/w/sample.reml"
shoot reml-plain --snapshot "$work/reml-plain.png" --highlight 0 --line-numbers 0 "$work/w/sample.reml"
shoot text --snapshot "$work/text.png" "$work/w/a.txt"
shoot long --snapshot "$work/long.png" --lines 300 "$work/w/a.txt"
shoot win-folder --window-snapshot "$work/win-folder.png" "$work/w"
shoot win-file --window-snapshot "$work/win-file.png" "$work/w/sample.reml"
shoot win-select --window-snapshot "$work/win-select.png" --select "$work/w/a.txt,$work/w/sample.reml" "$work/w"
shoot win-focus --window-snapshot "$work/win-focus.png" --select "$work/w/a.txt,$work/w/sample.reml" --focus 1 "$work/w"
exit $failed
