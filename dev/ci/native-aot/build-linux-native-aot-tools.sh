#!/usr/bin/env bash
# リポジトリルートから GNU 系 Linux のネイティブ AOT 検証用ツールを固定する。
set -euo pipefail

arch=$(uname -m)
case "$(uname -s) $arch" in
  'Linux x86_64'|'Linux aarch64') ;;
  *) printf '%s\n' 'Linux x86-64 または arm64 が必要です' >&2; exit 1 ;;
esac
work=${1:?実行領域を指定してください}
qbe_release=${2:?QBE 1.3 のソースアーカイブを指定してください}
mkdir -p "$work"/{build,logs,tmp,tools}
work=$(realpath "$work")
export TMPDIR="$work/tmp"
toolchain=$(rustc --version | awk '{print $2}')
target=$arch-unknown-linux-gnu
export CARGO_TARGET_DIR="$work/targets/linux-$arch/$target/rust-$toolchain"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export CMAKE_BUILD_PARALLEL_LEVEL="$CARGO_BUILD_JOBS"
export LLVM_CONFIG=$(command -v llvm-config-19)
export CXX=$(command -v clang++-19)
export CC=$(command -v clang-19)
linker_env="CARGO_TARGET_${arch^^}_UNKNOWN_LINUX_GNU_LINKER"
export "$linker_env=$CC"
lld=$(command -v ld.lld-19)
mold=$(command -v mold)
export RUSTFLAGS="-C link-arg=--ld-path=$lld"

manifests=(
  runtime/Cargo.toml
  compiler/frontend/Cargo.toml
  compiler/backend/llvm/Cargo.toml
  tools/reml/Cargo.toml
  dev/xtask/Cargo.toml
)
mkdir -p "$CARGO_TARGET_DIR"
{
  uname -a
  cat /etc/os-release
  df -Pk "$work" "$CARGO_TARGET_DIR" "$TMPDIR"
  du -sk "$work" "$CARGO_TARGET_DIR"
  rustc -Vv
  "$LLVM_CONFIG" --version
  "$CC" --version
  "$lld" --version
  "$mold" --version
  pkg-config --modversion libffi libpcre2-8
  for manifest in "${manifests[@]}"; do
    printf '%s\n' "$manifest"
    cargo metadata --locked --no-deps --format-version 1 --manifest-path "$manifest" |
      jq -er --arg output "$CARGO_TARGET_DIR" '
        if .target_directory == $output and (.build_directory // .target_directory) == $output
        then .target_directory, (.build_directory // .target_directory)
        else error("Cargo の実効出力先が実行領域の設定と一致しません") end'
  done
} > "$work/logs/build-placement.log"

printf '%s  %s\n' d587905d620dc5e1d2bfa7c2cc642b9b837aa89a3188c6e37b53d756cf66e320 "$qbe_release" |
  sha256sum -c -
tar -xf "$qbe_release" -C "$work/build"
make -C "$work/build/qbe-1.3" -j "$CARGO_BUILD_JOBS"
cmake -S runtime/native -B "$work/build/cmake-native" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF -DREML_RUNTIME_ENABLE_DEV_STUBS=OFF
cmake --build "$work/build/cmake-native" --target reml_runtime

cargo build --locked --manifest-path runtime/Cargo.toml --lib
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build --locked --manifest-path tools/reml/Cargo.toml --features orc-jit --bin reml

tools="$work/tools"
cp "$CARGO_TARGET_DIR/debug/"{reml,reml_frontend,reml_backend} "$tools/"
cp "$CARGO_TARGET_DIR/debug/libreml_runtime.a" "$tools/libreml_runtime_rust.a"
cp "$work/build/cmake-native/libreml_runtime.a" "$tools/libreml_runtime_native.a"
cp "$work/build/qbe-1.3/qbe" "$tools/qbe"
cp -L "$lld" "$tools/ld.lld"
cp -L "$mold" "$tools/mold"
(cd "$tools" && sha256sum reml reml_frontend reml_backend libreml_runtime_{rust,native}.a qbe ld.lld mold) > "$work/logs/tools.sha256"

{
  printf 'export TMPDIR=%q\n' "$TMPDIR"
  printf 'export REML_TEST_CLI=%q\n' "$tools/reml"
  printf 'export REML_FRONTEND=%q REML_BACKEND=%q\n' "$tools/reml_frontend" "$tools/reml_backend"
  printf 'export REML_RUNTIME_PATH=%q REML_RUST_RUNTIME_PATH=%q\n' \
    "$tools/libreml_runtime_native.a" "$tools/libreml_runtime_rust.a"
  printf 'export REML_QBE=%q REML_LD_LLD=%q REML_MOLD=%q\n' "$tools/qbe" "$tools/ld.lld" "$tools/mold"
  printf 'export REML_CLANG=%q REML_LLC=%q REML_LLVM_OPT=%q REML_LLVM_MC=%q\n' \
    "$CC" "$(command -v llc-19)" "$(command -v opt-19)" "$(command -v llvm-mc-19)"
} > "$work/verify.env.sh"

{
  printf 'export CARGO_TARGET_DIR=%q CARGO_BUILD_BUILD_DIR=%q TMPDIR=%q\n' \
    "$CARGO_TARGET_DIR" "$CARGO_BUILD_BUILD_DIR" "$TMPDIR"
  printf 'export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=%q CMAKE_BUILD_PARALLEL_LEVEL=%q\n' \
    "$CARGO_BUILD_JOBS" "$CMAKE_BUILD_PARALLEL_LEVEL"
  printf 'export LLVM_CONFIG=%q CXX=%q CC=%q\n' "$LLVM_CONFIG" "$CXX" "$CC"
  printf 'export %s=%q RUSTFLAGS=%q\n' "$linker_env" "$CC" "$RUSTFLAGS"
} > "$work/build.env.sh"
