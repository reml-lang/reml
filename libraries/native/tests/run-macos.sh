#!/bin/sh
# リポジトリ直下、macOS arm64 のデスクトップセッションで使用する。
set -eu
out=${1:?書き込み可能な作業場所を指定してください}
case "$out" in /*) ;; *) echo '絶対パスを指定してください' >&2; exit 2 ;; esac
mode=${2:-all}
case "$mode" in all|ci) ;; *) exit 2 ;; esac
: "${REML_GUI_ACCESSKIT_DIR:?AccessKit C の固定版}"
unset DYLD_LIBRARY_PATH
if [ "$mode" = all ]; then
    : "${REML_GUI_RESKIA_SOURCE_DIR:?Reskia の skia ディレクトリ}"
    : "${REML_GUI_RESKIA_BUILD_DIR:?Ganesh と GLES 対応の Reskia}"
    : "${REML_GUI_ANGLE_INCLUDE_DIR:?ANGLE ヘッダー}"
    : "${REML_GUI_EGL:?試験専用 EGL の絶対パス}"
    : "${REML_IDE_BUILD_DIR:?試験可能な IDE の構成済みビルド先}"
    : "${REML_IDE_BASELINE:?変更前の IDE スナップショット}"
    cargo xtask native-sources check
    if [ -n "${REML_GUI_ANGLE_SDK:-}" ]; then
        test "$REML_GUI_ANGLE_INCLUDE_DIR" -ef "$REML_GUI_ANGLE_SDK/include"
        test "$REML_GUI_EGL" -ef "$REML_GUI_ANGLE_SDK/lib/libEGL.dylib"
        python3 -B libraries/native/tests/angle-source/build.py --verify "$REML_GUI_ANGLE_SDK"
        python3 -B libraries/native/tests/angle-source/test_sdk.py
    fi
fi

check_cmake() {
    source_dir=$1
    dest_dir=$2
    shift 2
    cmake -S "$source_dir" -B "$dest_dir" -G Ninja -DCMAKE_BUILD_TYPE=Debug \
        -DCMAKE_PREFIX_PATH="$out/prefix" "$@"
    cmake --build "$dest_dir" --parallel 4
    ctest --test-dir "$dest_dir" --output-on-failure --no-tests=error
}
check_lib() {
    name=$1
    shift
    check_cmake "libraries/native/libraries/$name" "$out/$name" "$@"
}
check_lib libcocoa -DLIBCOCOA_BUILD_TESTS=ON
cmake --install "$out/libcocoa" --prefix "$out/prefix"
check_lib libwindowhost
check_lib libuisurface -DUISURFACE_MACOS=ON -DUISURFACE_BUILD_TESTS=ON
check_lib libimebridge -DIME_BUILD_TESTS=ON -DIME_BUILD_EXAMPLES=ON -DIME_TEST_MACOS_GUI=ON
check_lib libaccessibilitybridge -DACCESSIBILITYBRIDGE_MACOS=ON "-Daccesskit_DIR=$REML_GUI_ACCESSKIT_DIR"
for library in libuicomponents libatomicwrite libfiledialogbridge libpathwatch; do
    check_lib "$library"
done
if [ "$mode" = ci ]; then
    : "${REML_GUI_ANGLE_SDK:?Metal 用 SDK}"
    python3 -B libraries/native/tests/angle-source/test_sdk.py
    check_cmake libraries/native/tests "$out/window" -DREML_TEST_MACOS_RESKIA=OFF \
        "-DANGLE_INCLUDE_DIR=$REML_GUI_ANGLE_SDK/include"
    for library in processbridge textbuffer; do
        check_cmake "tools/ide/native/lib/$library" "$out/$library"
    done
    exit 0
fi
check_cmake libraries/native/tests "$out/window-gpu" -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 \
    "-DRESKIA_SOURCE_DIR=$REML_GUI_RESKIA_SOURCE_DIR" "-DRESKIA_BUILD_DIR=$REML_GUI_RESKIA_BUILD_DIR" \
    "-DANGLE_INCLUDE_DIR=$REML_GUI_ANGLE_INCLUDE_DIR" "-DANGLE_EGL_LIBRARY=$REML_GUI_EGL"

cmake -S libraries/native -B "$out/draw-memory" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 -DREML_GUI_GPU=ON -DREML_TEST_DRAW_MEMORY=ON \
    "-DRESKIA_SOURCE_DIR=$REML_GUI_RESKIA_SOURCE_DIR" "-DRESKIA_BUILD_DIR=$REML_GUI_RESKIA_BUILD_DIR" \
    "-DANGLE_INCLUDE_DIR=$REML_GUI_ANGLE_INCLUDE_DIR"
cmake --build "$out/draw-memory" --target draw_memory --parallel 4
ctest --test-dir "$out/draw-memory" -R '^draw_memory$' --no-tests=error --output-on-failure

# IDE の言語サーバーを基準画像と同じ構成でビルドする。
# GUI 試験用の共有ライブラリをリンクすると、画像比較時に起動できない。
without_gui_sdk() {
    unset REML_GUI_EGL REML_GUI_ANGLE_SDK REML_GUI_ANGLE_INCLUDE_DIR REML_GUI_RESKIA_SOURCE_DIR REML_GUI_RESKIA_BUILD_DIR REML_GUI_ACCESSKIT_DIR
}
(
    without_gui_sdk
    cmake --build "$REML_IDE_BUILD_DIR" --parallel 4
    ctest --test-dir "$REML_IDE_BUILD_DIR" --no-tests=error --output-on-failure
    sh tools/ide/native/snapshot_baseline.sh compare "$REML_IDE_BUILD_DIR/reml-ide.app" "$REML_IDE_BASELINE"
)

# Rust の実窓試験だけが読み込む共有ライブラリ。
export DYLD_FALLBACK_LIBRARY_PATH="$REML_GUI_ACCESSKIT_DIR/lib/macos/arm64/shared:$REML_GUI_RESKIA_BUILD_DIR:$(dirname "$REML_GUI_EGL"):${DYLD_FALLBACK_LIBRARY_PATH:-/usr/local/lib:/usr/lib}"
export DYLD_FRAMEWORK_PATH="$REML_GUI_RESKIA_SOURCE_DIR/third_party/externals${DYLD_FRAMEWORK_PATH:+:$DYLD_FRAMEWORK_PATH}"
cargo test --offline --locked --manifest-path runtime/Cargo.toml --lib profile_gui:: -- --test-threads=1
cargo test --offline --locked --manifest-path runtime/Cargo.toml --test gui_frame_gpu
REML_TEST_GUI_EVENTS=1 cargo test --offline --locked --manifest-path runtime/Cargo.toml --test gui_events
# フロントエンドの型検査は GUI をリンクせずに行う。
without_gui_sdk
cargo test --offline --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_profile_gpu_gui_boundaries::
