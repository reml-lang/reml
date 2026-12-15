#!/bin/sh
# 自動終了する例を別の場所から実行し、権限なしの場合と比較する。
set -eu
mode=${1:?cpu、gpu-source または gpu-test}
examples=${2:?自動終了する実行物の場所}
base=${3:?未使用の絶対パス}
case "$mode" in cpu|gpu-source|gpu-test) ;; *) exit 2 ;; esac
case "$base" in /*) ;; *) exit 2 ;; esac
case "${4:-baseline}" in
    baseline) set -- canvas tickets game ;;
    high) set -- tickets_high timing_high ;;
    *) exit 2 ;;
esac
mkdir "$base"
for name do
    sh libraries/native/tests/stage-macos.sh "$mode" "$examples/$name" "$base/$name" > "$base/$name.log" 2>&1 ||
        { tail -20 "$base/$name.log"; exit 1; }
    dest="$base/Moved $name"
    before=$(cd "$base/$name" && shasum -a 256 SHA256SUMS)
    mv "$base/$name" "$dest"
    after=$(sh libraries/native/tests/check-macos.sh "$mode" "$dest")
    test "$before" = "$after" || { echo "移設前後で同梱一覧が変化しました" >&2; exit 1; }
    echo "$after"
    python3 - "$dest" "$name" "$mode" <<'PY'
import os, pathlib, subprocess, sys
folder = pathlib.Path(sys.argv[1])
name, mode = sys.argv[2:]
env = dict(PATH="/usr/bin:/bin", HOME=os.environ["HOME"], TMPDIR=os.environ["TMPDIR"])
def launch(expected, **options):
    result = subprocess.run([folder / "program"], cwd=folder.parent, env={**env, **options}, timeout=60)
    if result.returncode != expected:
        sys.exit(f"{name} の終了値が {result.returncode} でした。期待値は {expected} です")
    print(f"{name} 期待した終了値 {expected} を確認", flush=True)
launch(43)
grant = dict(REML_LAUNCH_CAPABILITIES="gui@experimental")
launch(0, **grant)
if name == "canvas" and mode != "cpu":
    gles = folder / "lib/libGLESv2.dylib"
    hidden = folder / "GLES.saved"
    gles.rename(hidden)
    try:
        # GUI 権限の拒否を優先する。権限ありのときだけ同梱物の欠落を検出する。
        launch(43)
        launch(1, **grant)
    finally:
        hidden.rename(gles)
    launch(0, **grant)
PY
done
