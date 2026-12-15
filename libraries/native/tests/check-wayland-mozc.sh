#!/bin/sh
# Ubuntu の試験専用一般ユーザーで実行する。入力先は新しい Xvfb の中だけ。
set -eu
program=$(realpath "${1:?gui_events 実行物が必要です}")
out=${2:?未使用の試験ディレクトリが必要です}
test -x "$program"
test "$(id -u)" -ne 0
if pgrep -u "$(id -u)" -x mozc_server >/dev/null; then
    echo "Mozc が起動していない専用ユーザーで実行してください" >&2
    exit 1
fi
mkdir -m 700 "$out"
cd "$out"
mkdir -m 700 run
mkdir -p .config/fcitx5
cat > .config/fcitx5/profile <<'PROFILE'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=mozc

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=mozc
Layout=

[GroupOrder]
0=Default
PROFILE
printf 'xwayland disable\nfocus_follows_mouse no\noutput * resolution 1080x720\n' > config
exec env -i PATH=/usr/bin:/bin HOME="$PWD" XDG_RUNTIME_DIR="$PWD/run" LANG=C.UTF-8 \
    xvfb-run -a -s '-screen 0 1440x900x24' dbus-run-session -- sh -se -- "$program" \
    "${REML_GUI_RESKIA_BUILD_DIR:-}" <<'SESSION'
set -eu
export WLR_BACKENDS=x11 WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 XDG_SESSION_TYPE=wayland
sway -c "$HOME/config" >sway.log 2>&1 &
sw=$!
finish() {
    for pid in "${app:-}" "${fc:-}" "$sw"; do
        if [ -n "$pid" ]; then
            kill "$pid" 2>/dev/null || :
            wait "$pid" 2>/dev/null || :
        fi
    done
    if [ -e field.log ]; then cat field.log; fi
}
trap finish EXIT
wait_for() {
    for attempt in $(seq 1 120); do
        if "$@"; then return 0; fi
        sleep 0.05
    done
    echo "待ち時間を超えました $*" >&2
    exit 1
}
ready() {
    set -- "$XDG_RUNTIME_DIR"/wayland-*
    test -S "$1" || return 1
    WAYLAND_DISPLAY=$(basename "$1")
    set -- "$XDG_RUNTIME_DIR"/sway-ipc.*.sock
    test -S "$1" || return 1
    SWAYSOCK=$1
    export WAYLAND_DISPLAY SWAYSOCK
    swaymsg -t get_outputs >/dev/null
}
wait_for ready
xdotool mousemove 300 200
env -u DISPLAY fcitx5 >fcitx.log 2>&1 &
fc=$!
wait_for grep -q 'Loaded addon waylandim' fcitx.log
env -u DISPLAY REML_TEST_GUI_EVENTS=1 REML_TEST_GUI_MOZC=1 LD_LIBRARY_PATH="$2" "$1" >field.log 2>&1 &
app=$!
wait_for grep -q 入力開始 field.log
wait_for swaymsg '[title="^First$"] focus'
select_mozc() {
    fcitx5-remote -o && fcitx5-remote -s mozc || return 1
    test "$(fcitx5-remote -n)" = mozc
}
wait_for select_mozc
sleep 0.3
xdotool key --delay 140 n i h o n n g o
wait_for grep -q 再配置完了 field.log
xdotool key space
wait_for grep -q 候補を確認 field.log
xdotool key Return
wait_for grep -q '確定と Undo を確認' field.log
xdotool key a
wait_for grep -q 切替準備 field.log
swaymsg '[title="^Second$"] focus'
wait_for grep -q 別窓に移動 field.log
wait_for select_mozc
xdotool key --delay 150 i Return
wait "$app"
app=
grep -q '2窓の入力を確認' field.log
SESSION
