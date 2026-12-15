#!/bin/bash
# macOS arm64 用。隣接リポジトリや既存のインストール先を変更しない。
set -euo pipefail
repo=${1:?サブモジュール取得済みの Reskia}
out=${2:?新しいビルド場所の絶対パス}
base=579b026e0c95cffa439bdd646de0e97a41c50ddb
case "$out" in /*) ;; *) exit 2 ;; esac
test "$(uname -sm)" = "Darwin arm64"
mkdir "$out"
src="$out/source"
mkdir -p "$src/third_party/src"
git -C "$repo" archive "$base" skia cmake LICENSE THIRD_PARTY_NOTICES.md \
    scripts/build_third_party.sh | tar -xf - -C "$src"
git -C "$repo" ls-tree "$base:third_party/src" > "$out/modules.txt"
while read -r mode type revision name; do
    test "$mode" = 160000 && test "$type" = commit || exit 1
    folder="third_party/src/$name"
    mkdir "$src/$folder"
    git -C "$repo/$folder" archive "$revision" | tar -xf - -C "$src/$folder"
done < "$out/modules.txt"
{
    echo "$base"
    sw_vers
    xcrun --show-sdk-version
    /usr/bin/clang --version
    cmake --version
    ninja --version
} > "$out/toolchain.txt"
export CMAKE_OSX_DEPLOYMENT_TARGET=15.0 CC=/usr/bin/clang CXX=/usr/bin/clang++
export CMAKE_POLICY_VERSION_MINIMUM=3.5
jobs=${REML_BUILD_JOBS:-4}
bash "$src/scripts/build_third_party.sh" --build-type Release --jobs "$jobs"
cmake -S "$src/skia" -B "$out/cpu" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DRESKIA_DEPS_MODE=source -DRESKIA_BUILD_TESTS=OFF
cmake --build "$out/cpu" --target reskia --parallel "$jobs"
(
    cd "$out"
    otool -L cpu/libreskia.dylib > links.txt
    shasum -a 256 cpu/libreskia.dylib modules.txt toolchain.txt links.txt \
        source/third_party/install/lib/*.a \
        source/third_party/install/lib/libz.1.dylib \
        source/third_party/install/lib/png.framework/Versions/1.8.0/png > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
)
