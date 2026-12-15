#!/bin/sh
# Cargo の実窓試験を一時アプリとして前面に出す。ほかの試験は直接実行する。
set -eu
case "${1##*/}" in
    gui_events-*) ;;
    *) exec "$@" ;;
esac

work=$(mktemp -d "${REML_WORK_ROOT:?}/runs/gui-events.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
app="$work/GuiEvents.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>GuiEvents</string>
<key>CFBundleIdentifier</key><string>dev.reml.tests.GuiEvents</string>
<key>CFBundleName</key><string>GuiEvents</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
</dict></plist>
PLIST
exe="$app/Contents/MacOS/GuiEvents"
cp "$1" "$exe"
cmp "$1" "$exe"
shift
# open 自体の終了値を試験結果にしない。起動済みの窓を選んで元の子プロセスを待つ。
"$exe" "$@" &
job=$!
sleep 0.7
if kill -0 "$job" 2>/dev/null; then
    open -a "$app" || echo "試験窓を前面にしてください" >&2
fi
wait "$job"
