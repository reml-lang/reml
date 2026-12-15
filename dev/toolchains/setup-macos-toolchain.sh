#!/bin/bash
# Apple Silicon の macOS で Reml の開発環境を準備する。
set -euo pipefail

usage() {
  cat <<'EOF'
使い方: setup-macos-toolchain.sh [--install | --check | --env | --smoke]
  --install  Homebrew の必須依存と Rust stable を導入して確認する
  --check    インストール済みのツールを確認する（既定）
  --env      現在の zsh / bash で読み込む export コマンドを出力する
  --smoke    コンパイラをビルドし、MIR・AOT・LLVM JIT を実行する
EOF
}

fail() {
  printf 'エラー: %s\n' "$*" >&2
  exit 1
}

mode=${1:---check}
[[ $# -le 1 ]] || fail 'オプションは一つ指定してください。'
case "$mode" in
  -h|--help) usage; exit 0 ;;
  --install|--check|--env|--smoke) ;;
  *) usage >&2; exit 2 ;;
esac

repository_root=$(cd "$(dirname "$0")/../.." && pwd -P)
cd "$repository_root"

[[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] || \
  fail 'Apple Silicon の arm64 シェルで実行してください。Rosetta で起動している場合は通常のターミナルで開き直してください。'
sdk_path=$(xcrun --sdk macosx --show-sdk-path 2>/dev/null) && [[ -d "$sdk_path" ]] || \
  fail 'macOS SDK が見つかりません。xcode-select --install を実行し、インストール完了後に再実行してください。'
sdk_version=$(xcrun --sdk macosx --show-sdk-version) || fail 'macOS SDK のバージョンを取得できません。'
[[ "${sdk_version%%.*}" -ge 15 ]] || \
  fail "macOS 15 以降の SDK が必要です（検出: $sdk_version）。Command Line Tools を更新するか、新しい Xcode を選択してください。"

brew_bin=/opt/homebrew/bin/brew
[[ -x "$brew_bin" ]] || fail 'Homebrew を https://brew.sh/ の手順で /opt/homebrew に導入してください。'
cargo_bin=${CARGO_HOME:-$HOME/.cargo}/bin
packages=(llvm@19 lld@21 cmake ninja pcre2)

if [[ "$mode" == --install ]]; then
  missing=()
  for package in "${packages[@]}"; do
    if ! "$brew_bin" list --versions "$package" >/dev/null; then
      missing+=("$package")
    fi
  done
  if [[ ${#missing[@]} -gt 0 ]]; then
    "$brew_bin" install "${missing[@]}"
  fi
  if [[ ! -x "$cargo_bin/rustup" ]]; then
    curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | \
      sh -s -- -y --no-modify-path --profile minimal --default-host aarch64-apple-darwin \
        --default-toolchain none
  fi
  "$cargo_bin/rustup" toolchain install stable-aarch64-apple-darwin \
    --profile minimal --component rustfmt --component clippy --no-self-update
fi

llvm_prefix=$("$brew_bin" --prefix llvm@19)
lld_prefix=$("$brew_bin" --prefix lld@21)
pcre2_prefix=$("$brew_bin" --prefix pcre2)
tool_path="$cargo_bin:$llvm_prefix/bin:$lld_prefix/bin:${brew_bin%/*}"
case "$PATH" in
  "$tool_path"|"$tool_path:"*) ;;
  *) export PATH="$tool_path:$PATH" ;;
esac
export LLVM_CONFIG="$llvm_prefix/bin/llvm-config"
# CMake の C ランタイムは Apple Clang で選択中の SDK にリンクする。
# ORC ブリッジは Homebrew LLVM と同じ版の Clang++ でコンパイルする。
export CC=/usr/bin/clang CXX="$llvm_prefix/bin/clang++"
export PCRE2_PREFIX="$pcre2_prefix"
export SDKROOT="$sdk_path"

for tool in rustup cargo rustc cmake ninja make python3 llvm-config clang clang++ llc opt ld64.lld wasm-ld; do
  command -v "$tool" >/dev/null || fail "${tool} が見つかりません。--install を実行してください。"
done
[[ -x "$cargo_bin/rustup" && -x "$LLVM_CONFIG" && -x "$llvm_prefix/bin/clang" && -x "$CXX" \
  && -x "$lld_prefix/bin/ld64.lld" && -x "$lld_prefix/bin/wasm-ld" \
  && -r "$PCRE2_PREFIX/include/pcre2.h" && -r "$PCRE2_PREFIX/lib/libpcre2-8.dylib" ]] || \
  fail 'rustup、LLVM 19、LLD 21、PCRE2 の配置を確認してください。'

if [[ "$mode" == --env ]]; then
  for name in PATH LLVM_CONFIG CC CXX PCRE2_PREFIX SDKROOT; do
    printf 'export %s=%q\n' "$name" "${!name}"
  done
  exit 0
fi

# 確認・ビルド時の rustup による暗黙のダウンロードを防ぐ。
export RUSTUP_AUTO_INSTALL=0
rust_version=$(rustc -vV) || fail 'Rust stable を使用できません。--install または rustup の override 設定を確認してください。'
[[ "$rust_version" == *$'\nhost: aarch64-apple-darwin\n'* ]] || \
  fail 'Rust のホストが aarch64-apple-darwin になるよう rustup の設定を確認してください。'
llvm_version=$("$LLVM_CONFIG" --version)
[[ "$llvm_version" == 19.1.* ]] || fail "LLVM 19.1.x が必要です。検出: $llvm_version"
printf 'macOS %s (arm64) / SDK %s (%s)\n' "$(sw_vers -productVersion)" "$sdk_version" "$sdk_path"
printf '%s\n' "${rust_version%%$'\n'*}"
cargo --version
cargo fmt --version
cargo clippy --version
printf 'LLVM %s (%s)\n' "$llvm_version" "$LLVM_CONFIG"
ld64.lld --version
cmake --version
ninja --version
printf 'PCRE2: %s\n' "$PCRE2_PREFIX"

if [[ "$mode" == --smoke ]]; then
  make -C runtime/native runtime CC="$CC"
  cargo build --locked --manifest-path runtime/Cargo.toml
  cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bins
  cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
  cargo build --locked --manifest-path tools/reml/Cargo.toml --features orc-jit \
    --bin reml --bin reml_orc_executor

  runtime_target=${CARGO_TARGET_DIR:-runtime/target}
  execution_target=${CARGO_TARGET_DIR:-tools/reml/target}
  export REML_RUNTIME_PATH="$repository_root/runtime/native/build/libreml_runtime.a"
  export REML_RUST_RUNTIME_PATH="$(cd "$runtime_target" && pwd -P)/debug/libreml_runtime.a"
  reml="$execution_target/debug/reml"

  run_sample() {
    local engine=$1 output
    shift
    output=$("$reml" run --engine "$engine" "$@" tests/examples/execution/println_runtime.reml) || \
      fail "$engine の実行に失敗しました。"
    [[ "$output" == reml-jit-stdout ]] || fail "$engine の出力が期待値と一致しません: $output"
    printf '%s: OK (%s)\n' "$engine" "$output"
  }
  run_sample mir
  run_sample aot
  run_sample llvm_jit --capability jit
  printf '%s\n' 'ビルドと実行確認が完了しました。成果物の整理はガイドの手順を参照してください。'
fi
