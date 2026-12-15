#!/bin/sh
# 移設した自動試験用の3例を、開発用の環境変数なしで起動する。
set -eu
src=${1:?移設した CPU または GPU 試験用ディレクトリ}
: "${XDG_RUNTIME_DIR:?検証用の Wayland セッションが必要です}"
: "${WAYLAND_DISPLAY:?検証用の表示先が必要です}"
case "$src" in /*) ;; *) exit 2 ;; esac
(cd "$src" && sha256sum --quiet -c SHA256SUMS)
if [ -x "$src/measure" ]; then
    exec timeout -k 2 40 env -i PATH=/usr/bin:/bin HOME="$HOME" LANG=C.UTF-8 \
        REML_TEST_GUI_EVENTS=1 XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
        WAYLAND_DISPLAY="$WAYLAND_DISPLAY" "$src/measure"
fi
run_example() {
    expected=$1
    grant=$2
    display=$3
    status=0
    timeout -k 2 30 env -i PATH=/usr/bin:/bin HOME="$HOME" LANG=C.UTF-8 \
        REML_LAUNCH_CAPABILITIES="$grant" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
        WAYLAND_DISPLAY="$display" "$src/$name" || status=$?
    printf '%s 終了値 %s（期待値 %s）\n' "$name" "$status" "$expected"
    test "$status" -eq "$expected"
}
for name in canvas tickets game; do
    # 存在しないソケットでも、権限のない場合には OS への接続より先に拒否する。
    run_example 43 '' "$XDG_RUNTIME_DIR/missing-$$"
    run_example 1 gui@experimental "$XDG_RUNTIME_DIR/missing-$$"
    run_example 0 gui@experimental "$WAYLAND_DISPLAY"
done
