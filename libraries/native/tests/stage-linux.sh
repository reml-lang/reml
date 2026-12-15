#!/bin/sh
# Linux GNU arm64 の CLI と公開例3件を移設する開発用試験。配布物の作成には使わない。
set -eu
mode=${1:?cli、cpu、gpu-source または gpu-test}
src=${2:?CLI または公開例の保存先}
out=${3:?未使用の移設先}
test "$(uname -m)" = aarch64
getconf GNU_LIBC_VERSION >/dev/null
unset LD_LIBRARY_PATH
collector="$PWD/libraries/native/tests/collect-linux-notices.py"
stage_rust_notices() {
    if [ -n "${REML_RUST_NOTICES:-}" ]; then
        cp -R "$REML_RUST_NOTICES" "$out/notices/rust"
    else
        cargo xtask native-notices "$1" aarch64-unknown-linux-gnu "$out/notices/rust"
    fi
    verify_rust_notices "$out/notices/rust" "$2" "$3"
}
verify_rust_notices() {
    python3 - "$1" "$2" "$3" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1]).resolve()
data = json.loads((root / 'index.json').read_text())
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
if (data['target'] != 'aarch64-unknown-linux-gnu' or data['component'] != sys.argv[2]
        or data['missing'] or not data['packages']
        or data['lock_sha256'] != digest(pathlib.Path(sys.argv[3]))):
    sys.exit('Rust の依存一覧の構成が一致しません')
for package in data['packages'].values():
    if not package['files']:
        sys.exit('依存パッケージの表示文書がありません')
    for entry in package['files']:
        path = (root / entry['path']).resolve()
        if root not in path.parents or digest(path) != entry['sha256']:
            sys.exit(f'表示文書の検査に失敗しました {path}')
PY
}
verify_stage() {
    if [ "${REML_DEBIAN_NOTICES:-0}" = 1 ]; then
        python3 "$collector" . notices/system
    fi
    find notices -type f -exec sha256sum {} + >> SHA256SUMS
    LC_ALL=C sort -o SHA256SUMS SHA256SUMS
    sha256sum --quiet -c SHA256SUMS
}
if [ "$mode" = cli ]; then
    test -x "$src"
    mkdir "$out"
    mkdir "$out/notices"
    stage_rust_notices cli execution tools/reml/Cargo.lock
    cp "$src" "$out/reml"
    (
        cd "$out"
        patchelf --remove-rpath reml
        readelf -d reml > links.txt
        if grep -E 'NEEDED.*(\[[^]]*/|\[lib(reskia|EGL|GLESv2|wayland|vulkan|accesskit))' links.txt; then exit 1; fi
        sha256sum reml links.txt > SHA256SUMS
        verify_stage
        env -i PATH=/usr/bin:/bin HOME="$HOME" LANG=C.UTF-8 ./reml --version
    )
    exit
fi
: "${REML_GUI_RESKIA_BUILD_DIR:?Reskia のビルド先}"
case "$mode" in
    cpu) gpu=OFF ;;
    gpu-test|gpu-source)
        gpu=ON
        : "${REML_GUI_EGL:?検証用の libEGL.so の絶対パス}"
        case "$REML_GUI_EGL" in /*/libEGL.so) ;; *) exit 2 ;; esac
        angle=$(dirname "$REML_GUI_EGL")
        if [ "$mode" = gpu-source ]; then
            : "${REML_GUI_ANGLE_SDK:?固定ソースから作成した SDK}"
            test "$angle" -ef "$REML_GUI_ANGLE_SDK/lib"
            test "$REML_GUI_ANGLE_INCLUDE_DIR" -ef "$REML_GUI_ANGLE_SDK/include"
            pin=$(python3 -B libraries/native/tests/angle-source/wayland.py --verify "$REML_GUI_ANGLE_SDK")
        fi
        egl=$(sha256sum < "$angle/libEGL.so" | cut -d' ' -f1)
        loader=$(sha256sum < "$angle/libvulkan.so.1" | cut -d' ' -f1)
        gles=$(sha256sum < "$angle/libGLESv2.so" | cut -d' ' -f1)
        ;;
    *) exit 2 ;;
esac
for flag in GANESH GLES; do
    grep -qx "RESKIA_ENABLE_GPU_${flag}:BOOL=$gpu" "$REML_GUI_RESKIA_BUILD_DIR/CMakeCache.txt"
done
if [ -f "$src/measure" ]; then
    set -- measure
else
    set -- canvas tickets game
fi
sdk=${REML_GUI_ACCESSKIT_DIR:-}
if [ -n "$sdk" ]; then
    cmake "-Dsdk=$sdk" -Darch=aarch64 -P libraries/native/accesskit-linux.cmake
fi
for name do
    test -x "$src/$name"
    deps=$(readelf -d "$src/$name")
    if ! echo "$deps" | grep -Fq '[libreskia.so]'; then
        echo "$src/$name は Reskia をリンクしていません。ビルド設定と実行物の更新日時を確認してください" >&2
        exit 1
    fi
    if echo "$deps" | grep -Fq '[libaccesskit.so]'; then
        test -n "$sdk" || { echo "AccessKit C のビルド先が必要です" >&2; exit 1; }
    elif [ -n "$sdk" ]; then
        echo "AccessKit C の指定と $name の依存が一致しません" >&2
        exit 1
    fi
    if echo "$deps" | grep -Eq 'NEEDED.*\[lib(EGL|GLESv2)\.'; then exit 1; fi
    if echo "$deps" | grep -Fq '[libwayland-egl.so.'; then
        test "$gpu" = ON
        LC_ALL=C grep -aFq "bundle:$egl:$gles:$loader" "$src/$name"
    else
        test "$gpu" = OFF
    fi
done
mkdir "$out"
mkdir "$out/lib" "$out/notices"
: "${REML_GUI_RESKIA_SOURCE_DIR:?Reskia の skia}"
root="$REML_GUI_RESKIA_SOURCE_DIR/.."
cp "$root/LICENSE" "$out/notices/Reskia.txt"
cp "$root/skia/LICENSE" "$out/notices/Skia.txt"
cp "$root/THIRD_PARTY_NOTICES.md" "$out/notices/"
grep -Eo 'third_party/src/[a-zA-Z0-9_./-]+' "$root/THIRD_PARTY_NOTICES.md" |
while IFS= read -r notice; do
    install -Dm644 "$root/$notice" "$out/notices/$notice"
done
mkdir -p "$out/notices/native"
for license in LICENSE LICENSE-MIT LICENSE-APACHE; do
    cp "libraries/native/libraries/libimebridge/$license" "$out/notices/native/"
done
stage_rust_notices gui runtime runtime/Cargo.lock
if [ -n "$sdk" ]; then
    dir="$sdk/lib/linux/aarch64/shared"
    cp "$dir/libaccesskit.so" "$out/lib/"
    ax="$out/notices/accesskit"
    mkdir "$ax"
    cp "$sdk/LICENSE-MIT" "$sdk/LICENSE-APACHE" "$sdk/LICENSE.chromium" "$sdk/Cargo.lock" "$dir/build.sha256" "$ax/"
    if [ -n "${REML_ACCESSKIT_NOTICES:-}" ]; then
        cp -R "$REML_ACCESSKIT_NOTICES" "$ax/rust"
    else
        cargo xtask native-notices accesskit aarch64-unknown-linux-gnu "$ax/rust" \
            "$sdk/accesskit-c-99023c87eca49531a8e1efc4657e35779257a463"
    fi
    verify_rust_notices "$ax/rust" accesskit-c "$ax/Cargo.lock"
fi
cp "$REML_GUI_RESKIA_BUILD_DIR/libreskia.so" "$out/lib/"
patchelf --remove-rpath "$out/lib/libreskia.so"
if [ "$gpu" = ON ]; then
    cp "$angle/libEGL.so" "$angle/libGLESv2.so" "$angle/libvulkan.so.1" "$out/lib/"
    echo '試験用 ANGLE と Vulkan ローダーを含む。配布不可。' > "$out/notices/LOCAL-TEST-ONLY.txt"
    if [ "$mode" = gpu-source ]; then
        actual=$(cd "$out/lib" && sha256sum libEGL.so libGLESv2.so libvulkan.so.1 | awk '{print $1}' | paste -sd: -)
        test "bundle:$actual" = "$pin"
        cp -R "$REML_GUI_ANGLE_SDK/notices" "$out/notices/angle"
        cp "$REML_GUI_ANGLE_SDK/SHA256SUMS" "$out/notices/angle/SDK-SHA256SUMS"
    else
        cp "$angle/LICENSE" "$angle/LICENSES.chromium.html" "$out/"
    fi
fi
for name do
    cp "$src/$name" "$out/"
    patchelf --set-rpath '$ORIGIN/lib' "$out/$name"
    test "$(patchelf --print-rpath "$out/$name")" = '$ORIGIN/lib'
done
(
    cd "$out"
    for file in "$@" lib/*.so*; do
        echo "$file"
        readelf -d "$file"
    done > links.txt
    if grep -E 'NEEDED.*\[[^]]*/|(RUNPATH|RPATH).*\[/' links.txt; then exit 1; fi
    sha256sum "$@" lib/*.so* links.txt > SHA256SUMS
    if [ "$mode" = gpu-test ]; then sha256sum LICENSE LICENSES.chromium.html >> SHA256SUMS; fi
    verify_stage
)
