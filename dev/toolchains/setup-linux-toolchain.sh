#!/usr/bin/env bash
# リポジトリルートで source dev/toolchains/setup-linux-toolchain.sh を実行する。
# system package と、同じpackageをユーザー領域へ展開した環境の両方に対応する。

_reml_setup_linux_toolchain() {
  if [[ "$(uname -s)" != Linux ]]; then
    printf '%s\n' 'Linux 用のセットアップです。' >&2
    return 1
  fi

  local prefix="${REML_LINUX_PREFIX:-$HOME/.local/opt/reml-linux}"
  local library_dir="$prefix/usr/lib/x86_64-linux-gnu"
  if [[ -d "$prefix/usr/lib/llvm-19/bin" ]]; then
    export PATH="$prefix/usr/lib/llvm-19/bin:$prefix/usr/bin:$PATH"
    export LD_LIBRARY_PATH="$library_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export LIBRARY_PATH="$library_dir${LIBRARY_PATH:+:$LIBRARY_PATH}"
    export CMAKE_PREFIX_PATH="$prefix/usr${CMAKE_PREFIX_PATH:+:$CMAKE_PREFIX_PATH}"
    export PCRE2_PREFIX="${PCRE2_PREFIX:-$prefix/usr}"
    # ORC executor は既定で環境をクリアするため、user-local の LLVM を
    # LD_LIBRARY_PATH だけに依存せずロードできるようにする。
    local rpath="-C link-arg=-Wl,-rpath,$library_dir"
    if [[ "${RUSTFLAGS:-}" != *"$rpath"* ]]; then
      export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$rpath"
    fi
  elif [[ -d /usr/lib/llvm-19/bin ]]; then
    export PATH="/usr/lib/llvm-19/bin:$PATH"
  fi
  if [[ -f "$HOME/.cargo/env" ]]; then
    source "$HOME/.cargo/env"
  fi

  local tool
  for tool in cargo rustc cmake ninja make python3 clang clang++ llvm-config llc opt; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      printf '不足しているツール: %s（compiler/README.md の Linux 手順を参照）\n' "$tool" >&2
      return 1
    fi
  done
  export LLVM_CONFIG="${LLVM_CONFIG:-$(command -v llvm-config)}"
  if [[ "$("$LLVM_CONFIG" --version)" != 19.1.* ]]; then
    printf '%s\n' 'LLVM 19.1.x が必要です。LLVM_CONFIG を確認してください。' >&2
    return 1
  fi
  export CC="${CC:-$(command -v clang)}"
  export CXX="${CXX:-$(command -v clang++)}"
  export REML_CLANG="${REML_CLANG:-$(command -v clang)}"
  export REML_LLC="${REML_LLC:-$(command -v llc)}"
  export REML_LLVM_OPT="${REML_LLVM_OPT:-$(command -v opt)}"
  if command -v wasm-ld >/dev/null 2>&1; then
    export REML_WASM_LD="${REML_WASM_LD:-$(command -v wasm-ld)}"
  fi
  # 大きい frontend / Wasmtime のコンパイルでメモリを使い切らないようにする。
  # debugger 用の型情報が必要な場合は CARGO_PROFILE_{DEV,TEST}_DEBUG=2 を指定する。
  export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
  export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
  export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG:-0}"
  export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
  export CMAKE_BUILD_PARALLEL_LEVEL="${CMAKE_BUILD_PARALLEL_LEVEL:-2}"
  rustc --version
  printf 'LLVM %s (%s)\n' "$("$LLVM_CONFIG" --version)" "$LLVM_CONFIG"
}

_reml_setup_linux_toolchain
