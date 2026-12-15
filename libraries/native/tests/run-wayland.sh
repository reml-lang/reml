#!/bin/sh
# 検証専用のコンポジターを用意し、既存セッションには接続しない。
set -eu
build=${1:?CMake のビルド先を指定してください}
shift
if [ "$build" != --client ]; then
    cmake -S libraries/native/tests -B "$build" -DREML_TEST_WESTON=ON "$@"
    cmake --build "$build" --parallel 4
    exec ctest --test-dir "$build" --no-tests=error --output-on-failure -V
fi
if [ "${2:-}" = --seat ]; then
    # 検証用の X サーバーだけで Weston にキーボードを提供する。
    name=$1
    shift 2
    exec xvfb-run -a -s '-screen 0 1600x1000x24' sh "$0" --client "$name" --nested "$@"
fi
build=$PWD
name=$1
shift
XDG_RUNTIME_DIR=$(mktemp -d "$build/wayland.XXXXXXXX")
XDG_RUNTIME_DIR=$(cd "$XDG_RUNTIME_DIR" && pwd)
export XDG_RUNTIME_DIR WAYLAND_DISPLAY=wayland-test
unset WAYLAND_SOCKET
shell=kiosk-shell.so
mode=$1
case "$mode" in
    --desktop|--desktop-client|--nested) shell=desktop-shell.so; shift ;;
esac
log="$build/weston-$name.log"
if [ "$mode" = --nested ]; then
    weston --no-config --backend=x11-backend.so --shell="$shell" --socket="$WAYLAND_DISPLAY" \
        --width=640 --height=400 --scale=2 --idle-time=0 >"$log" 2>&1 &
else
    unset DISPLAY
    weston --no-config --backend=headless-backend.so --shell="$shell" --socket="$WAYLAND_DISPLAY" \
        --scale=2 --idle-time=0 >"$log" 2>&1 &
fi
compositor=$!
finish_wayland_test() {
    kill "$compositor" 2>/dev/null || :
    wait "$compositor" 2>/dev/null || :
    rmdir "$XDG_RUNTIME_DIR" 2>/dev/null || :
}
trap finish_wayland_test EXIT
attempt=0
until [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; do
    attempt=$((attempt + 1))
    if [ "$attempt" -ge 100 ] || ! kill -0 "$compositor" 2>/dev/null; then
        cat "$log"
        exit 1
    fi
    sleep 0.1
done
if [ "$mode" = --nested ]; then
    # Weston 13 は名前のない窓を作るため、起動した出力の ID で選ぶ。
    window=$(sed -n 's/^.*x11 output .*window id \([0-9][0-9]*\).*$/\1/p' "$log")
    case "$window" in ''|*[!0-9]*) cat "$log"; exit 1 ;; esac
    timeout 5 xdotool windowfocus --sync "$window"
    unset DISPLAY XAUTHORITY
fi
export REML_TEST_SCALE=2
if [ "$mode" = --desktop ]; then
    # 同じ出力上で窓を2つ作り、両方を閉じた後も次のクライアントを受け付ける。
    "$1" --two
    if [ "$#" -ge 2 ]; then
        "$2" --test-threads=1 --exact profile_gui::rust_canvas_on_wayland
        if [ -n "${REML_TEST_EGL:-}" ]; then
            "$2" --test-threads=1 --exact profile_gui::rust_gpu_on_wayland
        fi
    fi
    "$1"
else
    "$@"
fi
kill -0 "$compositor"
