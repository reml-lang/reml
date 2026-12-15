#!/bin/bash
# CPU 構成と同じ固定ソース、同じ第三者依存物で Ganesh / GLES を有効にする。
set -euo pipefail
root=${1:?build-reskia-macos.sh の出力先の絶対パス}
case "$root" in /*) ;; *) exit 2 ;; esac
test "$(uname -sm)" = "Darwin arm64"
cd "$root"
for path in gpu gpu-links.txt GPU-SHA256SUMS; do
    if [ -e "$path" ] || [ -L "$path" ]; then
        echo "出力先が使用中です $path" >&2
        exit 2
    fi
done
test "$(head -1 toolchain.txt)" = 579b026e0c95cffa439bdd646de0e97a41c50ddb
export CMAKE_POLICY_VERSION_MINIMUM=3.5
export CC=/usr/bin/clang CXX=/usr/bin/clang++ OBJCXX=/usr/bin/clang++ MACOSX_DEPLOYMENT_TARGET=15.0
shasum -a 256 -c SHA256SUMS
cmake -S source/skia -B gpu -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 \
    -DRESKIA_DEPS_MODE=source -DRESKIA_BUILD_TESTS=OFF \
    -DRESKIA_ENABLE_GPU_GANESH=ON -DRESKIA_ENABLE_GPU_GLES=ON
cmake --build gpu --target reskia --parallel "${REML_BUILD_JOBS:-4}"
otool -L gpu/libreskia.dylib > gpu-links.txt
shasum -a 256 gpu/libreskia.dylib gpu-links.txt SHA256SUMS > GPU-SHA256SUMS
shasum -a 256 -c GPU-SHA256SUMS
