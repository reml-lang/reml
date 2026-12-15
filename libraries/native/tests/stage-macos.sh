#!/bin/sh
# macOS arm64 の移設試験。元の実行物と SDK は変更しない。配布用の署名は行わない。
set -eu
mode=${1:?cli、cpu、gpu-source または gpu-test}
binary=${2:?コンパイル済みの実行物}
out=${3:?未作成の絶対パス}
case "$out" in /*) ;; *) exit 2 ;; esac
case "$mode" in
    cli) : "${LLVM_PREFIX:?LLVM 19}" "${PCRE2_PREFIX:?PCRE2}" "${ZSTD_PREFIX:?Zstandard}" ;;
    cpu|gpu-source|gpu-test) : "${REML_GUI_RESKIA_BUILD_DIR:?Reskia のビルド先}" "${REML_GUI_RESKIA_SOURCE_DIR:?Reskia の skia}" "${REML_GUI_ACCESSKIT_DIR:?AccessKit C}" ;;
    *) echo 'GPU の配布物は未選定です。試験用 ANGLE は組み込めません。' >&2; exit 2 ;;
esac
unset DYLD_LIBRARY_PATH DYLD_FRAMEWORK_PATH REML_GUI_EGL
# シンボルを保持した実行物に限定し、静的に組み込まれた GPU の有無を確認する。
if [ "$mode" != cli ]; then
    symbols=$(nm -g "$binary")
    printf '%s\n' "$symbols" | grep -Eq ' T _gh_open$'
    if printf '%s\n' "$symbols" | grep -Eq ' T _gp_open$'; then
        [ "$mode" != cpu ] || { echo 'GPU を含む実行物は CPU 構成として扱えません。' >&2; exit 2; }
    else
        [ "$mode" = cpu ] || { echo 'GPU の実装が必要です。' >&2; exit 2; }
    fi
    unset symbols
fi
angle_dir=
if [ "$mode" = gpu-source ]; then
    : "${REML_GUI_ANGLE_SDK:?固定ソースから作成した SDK}"
    test "$REML_GUI_ANGLE_INCLUDE_DIR" -ef "$REML_GUI_ANGLE_SDK/include"
    angle_dir="$REML_GUI_ANGLE_SDK/lib"
    pin=$(python3 -B libraries/native/tests/angle-source/build.py --verify "$REML_GUI_ANGLE_SDK")
elif [ "$mode" = gpu-test ]; then
    : "${REML_TEST_ANGLE_DIR:?試験用の EGL と GLES のディレクトリ}" "${REML_TEST_ANGLE_NOTICES:?試験用の表示ファイルのディレクトリ}"
    for name in libEGL.dylib libGLESv2.dylib; do
        codesign --verify --strict "$REML_TEST_ANGLE_DIR/$name"
    done
    angle_dir="$REML_TEST_ANGLE_DIR"
    pin=bundle:$(cd "$REML_TEST_ANGLE_DIR" && shasum -a 256 libEGL.dylib libGLESv2.dylib | awk '{print $1}' | paste -sd: -)
fi
if [ -n "$angle_dir" ]; then
    LC_ALL=C grep -aFq "$pin" "$binary" || { echo '試験用の組と実行物の固定値が異なります。' >&2; exit 2; }
fi
mkdir "$out"
mkdir "$out/lib" "$out/notices"
lipo "$binary" -verify_arch arm64
case "$mode" in cli) rust=cli ;; *) rust=gui ;; esac
cargo xtask native-notices "$rust" aarch64-apple-darwin "$out/notices/rust"
cp "$binary" "$out/program"
chmod u+w "$out/program"
# 既存の絶対検索先を外す。名前に空白を含むディレクトリにも対応する。
remove_rpaths() {
    otool -l "$1" | awk '/cmd LC_RPATH/{n=2;next} n>0 && --n==0{sub(/^ *path /,"");sub(/ \(offset [0-9]+\)$/,"");print}' |
    while IFS= read -r dir; do
        install_name_tool -delete_rpath "$dir" "$1"
    done
}
copy_library() {
    cp -L "$1" "$out/lib/$2"
    chmod u+w "$out/lib/$2"
    remove_rpaths "$out/lib/$2"
    install_name_tool -id "@loader_path/$2" "$out/lib/$2"
}
remove_rpaths "$out/program"
if [ "$mode" = cli ]; then
    copy_library "$LLVM_PREFIX/lib/libLLVM.dylib" libLLVM.dylib
    copy_library "$ZSTD_PREFIX/lib/libzstd.1.dylib" libzstd.1.dylib
    install_name_tool -change "$LLVM_PREFIX/lib/libLLVM.dylib" @loader_path/lib/libLLVM.dylib "$out/program"
    install_name_tool -change "$ZSTD_PREFIX/lib/libzstd.1.dylib" @loader_path/libzstd.1.dylib "$out/lib/libLLVM.dylib"
    cp "$LLVM_PREFIX/LICENSE.TXT" "$out/notices/LLVM.txt"
    cp "$ZSTD_PREFIX/LICENSE" "$out/notices/Zstandard.txt"
else
    gpu=OFF
    if [ "$mode" = gpu-source ]; then
        gpu=ON
        cp -R "$REML_GUI_ANGLE_SDK/notices" "$out/notices/angle"
        cp "$REML_GUI_ANGLE_SDK/SHA256SUMS" "$out/notices/angle/SDK-SHA256SUMS"
        echo '固定ソースの ANGLE を含む。開発用署名のみ。' > "$out/LOCAL-TEST-ONLY.txt"
    elif [ "$mode" = gpu-test ]; then
        gpu=ON
        mkdir "$out/notices/angle"
        cp "$REML_TEST_ANGLE_NOTICES"/LICENSE* "$out/notices/angle/"
        echo '試験専用 ANGLE を含む。配布不可。' > "$out/LOCAL-TEST-ONLY.txt"
    fi
    for flag in GLES GANESH; do
        grep -qx "RESKIA_ENABLE_GPU_${flag}:BOOL=$gpu" "$REML_GUI_RESKIA_BUILD_DIR/CMakeCache.txt"
    done
    root="$REML_GUI_RESKIA_SOURCE_DIR/.."
    if [ "$mode" = gpu-source ] || { [ "$mode" = cpu ] && [ -f "$root/../modules.txt" ]; }; then
        # build-reskia-macos.sh の記録と実際に使うビルドが同じ組であることを確認する。
        if [ "$mode" = gpu-source ]; then
            test "$REML_GUI_RESKIA_BUILD_DIR" -ef "$root/../gpu"
            (cd "$root/.." && shasum -a 256 -c GPU-SHA256SUMS)
            set -- gpu-links.txt GPU-SHA256SUMS
        else
            test "$REML_GUI_RESKIA_BUILD_DIR" -ef "$root/../cpu"
            set --
        fi
        (cd "$root/.." && shasum -a 256 -c SHA256SUMS)
        mkdir "$out/notices/reskia"
        for file in modules.txt toolchain.txt links.txt SHA256SUMS "$@"; do
            cp "$root/../$file" "$out/notices/reskia/"
        done
    fi
    copy_library "$REML_GUI_RESKIA_BUILD_DIR/libreskia.dylib" libreskia.dylib
    copy_library "$REML_GUI_ACCESSKIT_DIR/lib/macos/arm64/shared/libaccesskit.dylib" libaccesskit.dylib
    copy_library "$root/third_party/install/lib/png.framework/Versions/1.8.0/png" libpng.dylib
    install_name_tool -change @rpath/libreskia.dylib @loader_path/lib/libreskia.dylib \
        -change @rpath/libaccesskit.dylib @loader_path/lib/libaccesskit.dylib "$out/program"
    install_name_tool -change @rpath/png.framework/Versions/1.8.0/png @loader_path/libpng.dylib "$out/lib/libreskia.dylib"
    if otool -L "$out/lib/libpng.dylib" | grep -q '^[[:space:]]*@rpath/libz\.1\.dylib '; then
        copy_library "$root/third_party/install/lib/libz.1.dylib" libz.1.dylib
        install_name_tool -change @rpath/libz.1.dylib @loader_path/libz.1.dylib "$out/lib/libpng.dylib"
    fi
    cp "$root/skia/LICENSE" "$out/notices/Skia.txt"
    cp "$root/LICENSE" "$out/notices/Reskia.txt"
    cp "$root/THIRD_PARTY_NOTICES.md" "$out/notices/"
    grep -Eo 'third_party/src/[a-zA-Z0-9_./-]+' "$root/THIRD_PARTY_NOTICES.md" |
    while IFS= read -r notice; do
        mkdir -p "$out/notices/$(dirname "$notice")"
        cp "$root/$notice" "$out/notices/$notice"
    done
    cp "$REML_GUI_ACCESSKIT_DIR"/LICENSE* "$out/notices/"
    cp libraries/native/libraries/libcocoa/LICENSE "$out/notices/libcocoa.txt"
    mkdir -p "$out/notices/native"
    for license in LICENSE LICENSE-MIT LICENSE-APACHE; do
        cp "libraries/native/libraries/libimebridge/$license" "$out/notices/native/"
    done
fi
if otool -L "$out/program" | grep -q '/libpcre2-8.0.dylib '; then
    : "${PCRE2_PREFIX:?PCRE2 のインストール先}"
    copy_library "$PCRE2_PREFIX/lib/libpcre2-8.0.dylib" libpcre2-8.0.dylib
    install_name_tool -change "$PCRE2_PREFIX/lib/libpcre2-8.0.dylib" @loader_path/lib/libpcre2-8.0.dylib "$out/program"
    cp "$PCRE2_PREFIX/LICENCE.md" "$out/notices/PCRE2.md"
fi
for file in "$out"/lib/* "$out/program"; do
    codesign --force --sign - "$file"
    codesign --verify --strict "$file"
    otool -L "$file" | sed '1d' >> "$out/links.txt"
done
if [ -n "$angle_dir" ]; then
    # 固定値を維持するため試験用 ANGLE の署名と識別名は原本のままにする。
    for name in libEGL.dylib libGLESv2.dylib; do
        cp -L "$angle_dir/$name" "$out/lib/$name"
        codesign --verify --strict "$out/lib/$name"
        # dylib 自身の識別名を除き、依存先だけを記録する。
        otool -L "$out/lib/$name" | sed '1,2d' >> "$out/links.txt"
    done
    actual=$(cd "$out/lib" && shasum -a 256 libEGL.dylib libGLESv2.dylib | awk '{print $1}' | paste -sd: -)
    test "bundle:$actual" = "$pin"
fi
if grep -Ev '^[[:space:]]+(/usr/lib/|/System/Library/|@loader_path/)' "$out/links.txt" ||
    grep -Ei 'lib(EGL|GLES)' "$out/links.txt"; then
    echo '未処理の依存先があります' >&2
    exit 1
fi
echo '開発用の移設試験のみ。配布用の署名・公証と第三者表示の審査は未完了。' > "$out/README.txt"
printf '%s\n' "$mode" > "$out/mode.txt"
sh libraries/native/tests/check-macos.sh "$mode" "$out" --list > "$out/SHA256SUMS"
shasum -a 256 "$out/SHA256SUMS"
