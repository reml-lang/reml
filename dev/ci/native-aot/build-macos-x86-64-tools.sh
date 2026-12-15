#!/usr/bin/env bash
# リポジトリルートから Intel Mac の AOT 検証用ツールを固定する。
set -euo pipefail

test "$(uname -s)" = Darwin
work=${1:?実行領域を指定してください}
mkdir -p "$work"/{build,downloads,logs,tmp,tools}
work=$(cd "$work" && pwd -P)
tools="$work/tools"
target=x86_64-apple-darwin
export TMPDIR="$work/tmp"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.94.1}"
export SDKROOT=$(xcrun --sdk macosx --show-sdk-path)
export MACOSX_DEPLOYMENT_TARGET=15.0
export PCRE2_PREFIX="$tools/pcre2"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/targets/$target/rust-1.94.1}"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
clang=$(xcrun --sdk macosx --find clang)
lld=$(command -v ld64.lld)
lld_prefix=$(cd "$(dirname "$(realpath "$lld")")/.." && pwd -P)
llc=$(command -v llc)
opt=$(command -v opt)
mc=$(command -v llvm-mc)
export CARGO_TARGET_X86_64_APPLE_DARWIN_LINKER="${CARGO_TARGET_X86_64_APPLE_DARWIN_LINKER:-$clang}"

manifests=(
  runtime/Cargo.toml
  compiler/frontend/Cargo.toml
  compiler/backend/llvm/Cargo.toml
  tools/reml/Cargo.toml
)
mkdir -p "$CARGO_TARGET_DIR"
{
  uname -a
  sw_vers
  df -Pk "$work" "$CARGO_TARGET_DIR"
  du -sk "$work" "$CARGO_TARGET_DIR"
  rustc -Vv
  printf 'SDK %s %s\n' "$SDKROOT" "$(xcrun --sdk macosx --show-sdk-version)"
  "$clang" --version
  "$llc" --version
  "$lld" --version
  for manifest in "${manifests[@]}"; do
    printf '%s\n' "$manifest"
    cargo metadata --locked --no-deps --format-version 1 --manifest-path "$manifest" |
      jq -er --arg path "$CARGO_TARGET_DIR" '
        select(.target_directory == $path and (.build_directory // .target_directory) == $path)
        | .target_directory, (.build_directory // .target_directory)'
  done
} > "$work/logs/build-placement.log"

fetch_release() {
  local url=$1 digest=$2 file="$work/downloads/${1##*/}"
  if ! test -f "$file"; then
    curl -fsSL --retry 2 "$url" -o "$file.partial"
    mv "$file.partial" "$file"
  fi
  printf '%s  %s\n' "$digest" "$file" | shasum -a 256 -c -
  tar -xf "$file" -C "$work/build"
}
fetch_release https://c9x.me/compile/release/qbe-1.3.tar.xz \
  d587905d620dc5e1d2bfa7c2cc642b9b837aa89a3188c6e37b53d756cf66e320
make -C "$work/build/qbe-1.3" -j "$CARGO_BUILD_JOBS"
fetch_release https://github.com/PCRE2Project/pcre2/releases/download/pcre2-10.47/pcre2-10.47.tar.bz2 \
  47fe8c99461250d42f89e6e8fdaeba9da057855d06eb7fc08d9ca03fd08d7bc7
cmake_args=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES=x86_64
  "-DCMAKE_OSX_SYSROOT=$SDKROOT" "-DCMAKE_OSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET")
cmake -S "$work/build/pcre2-10.47" -B "$work/build/pcre2" "${cmake_args[@]}" \
  "-DCMAKE_INSTALL_PREFIX=$PCRE2_PREFIX" -DBUILD_SHARED_LIBS=OFF \
  -DPCRE2_BUILD_TESTS=OFF -DPCRE2_BUILD_PCRE2GREP=OFF -DPCRE2_SUPPORT_JIT=OFF
cmake --build "$work/build/pcre2" --parallel "$CARGO_BUILD_JOBS"
cmake --install "$work/build/pcre2"
cmake -S runtime/native -B "$work/build/runtime" "${cmake_args[@]}" \
  "-DPCRE2_INCLUDE_DIR=$PCRE2_PREFIX/include" "-DPCRE2_LIBRARY=$PCRE2_PREFIX/lib/libpcre2-8.a" \
  -DBUILD_TESTING=OFF -DREML_RUNTIME_ENABLE_DEV_STUBS=OFF
cmake --build "$work/build/runtime" --target reml_runtime --parallel "$CARGO_BUILD_JOBS"

flags=(--locked --target "$target")
cargo build "${flags[@]}" --manifest-path runtime/Cargo.toml --lib
cargo build "${flags[@]}" --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build "${flags[@]}" --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build "${flags[@]}" --manifest-path tools/reml/Cargo.toml --bin reml
bin="$CARGO_TARGET_DIR/$target/debug"
cp "$bin/"{reml,reml_frontend,reml_backend} "$tools/"
cp "$bin/libreml_runtime.a" "$tools/libreml_runtime_rust.a"
cp "$work/build/runtime/libreml_runtime.a" "$tools/libreml_runtime_native.a"
cp "$work/build/qbe-1.3/qbe" "$tools/qbe"
mkdir -p "$tools/lld"/{bin,lib}
cp -L "$lld" "$tools/lld/bin/ld64.lld"
for library in "$lld_prefix"/lib/liblld*.dylib; do
  if test -f "$library"; then cp -L "$library" "$tools/lld/lib/"; fi
done
"$tools/lld/bin/ld64.lld" --version
otool -L "$tools/lld/bin/ld64.lld" > "$work/logs/lld-dependencies.log"
for file in reml reml_frontend reml_backend libreml_runtime_{rust,native}.a pcre2/lib/libpcre2-8.a; do
  xcrun lipo "$tools/$file" -verify_arch x86_64
done

(
  revision=331ac663668dc0b1f4949403854613b9b1913025
  source_dir="$work/build/mold"
  mkdir -p "$source_dir"
  if ! test -d "$source_dir/.git"; then git -C "$source_dir" init -q; fi
  git -C "$source_dir" fetch --depth=1 https://github.com/rui314/mold.git "$revision"
  test "$(git -C "$source_dir" rev-parse FETCH_HEAD)" = "$revision"
  git -C "$source_dir" checkout --detach "$revision"
  export RUSTUP_TOOLCHAIN=1.95.0
  export RUSTUP_HOME="$work/build/mold-rustup"
  export CARGO_TARGET_DIR="$work/build/mold-target"
  export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
  cd "$source_dir"
  rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --no-self-update
  rustc -Vv
  cargo build --locked --release -p mold --bin mold \
    --no-default-features --features macho-arm64,macho-x86_64
  cp "$CARGO_TARGET_DIR/release/mold" "$tools/ld64.mold"
  "$tools/ld64.mold" -v
)
(
  cd "$tools"
  shasum -a 256 reml reml_frontend reml_backend libreml_runtime_{rust,native}.a \
    qbe lld/bin/ld64.lld ld64.mold pcre2/lib/libpcre2-8.a
  find lld/lib -type f -exec shasum -a 256 {} +
) > "$work/logs/tools.sha256"

{
  printf 'export TMPDIR=%q SDKROOT=%q MACOSX_DEPLOYMENT_TARGET=%q PCRE2_PREFIX=%q\n' \
    "$TMPDIR" "$SDKROOT" "$MACOSX_DEPLOYMENT_TARGET" "$PCRE2_PREFIX"
  printf 'export REML_TEST_CLI=%q REML_FRONTEND=%q REML_BACKEND=%q\n' \
    "$tools/reml" "$tools/reml_frontend" "$tools/reml_backend"
  printf 'export REML_RUNTIME_PATH=%q REML_RUST_RUNTIME_PATH=%q\n' \
    "$tools/libreml_runtime_native.a" "$tools/libreml_runtime_rust.a"
  printf 'export REML_QBE=%q REML_LD64_LLD=%q REML_MOLD=%q\n' "$tools/qbe" "$tools/lld/bin/ld64.lld" "$tools/ld64.mold"
  printf 'export REML_CLANG=%q REML_LLC=%q REML_LLVM_OPT=%q REML_LLVM_MC=%q\n' "$clang" "$llc" "$opt" "$mc"
} > "$work/verify.env.sh"
