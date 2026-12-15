#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: stage_toolchain.sh --build-dir DIR --stage-dir DIR

Create the reml-toolchain directory consumed by electron-builder extraResources.
USAGE
}

repo_root="$(cd "$(dirname "$0")/../../.." && pwd)"
build_dir=""
stage_dir=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --build-dir)
      build_dir="$2"
      shift 2
      ;;
    --stage-dir)
      stage_dir="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ -z "${build_dir}" || -z "${stage_dir}" ]]; then
  usage >&2
  exit 2
fi

required_files=(
  "bin/reml_frontend"
  "bin/remlc"
  "bin/reml_backend"
  "bin/reml"
  "bin/reml_orc_executor"
  "bin/reml_mir_dap"
  "bin/reml_ide_backend"
  "bin/clang"
  "bin/llc"
  "bin/opt"
  "bin/ld64.lld"
  "bin/lldb-dap"
  "lib/libreml_runtime_native.a"
  "lib/libreml_runtime_rust.a"
  "lib/libreml_runtime.dylib"
  "manifest.json"
)

for file in "${required_files[@]}"; do
  if [[ ! -e "${build_dir}/${file}" ]]; then
    echo "missing build artifact: ${build_dir}/${file}" >&2
    exit 1
  fi
done

rm -rf "${stage_dir}"
mkdir -p "${stage_dir}/bin" "${stage_dir}/lib" "${stage_dir}/include" "${stage_dir}/licenses"

rsync -a "${build_dir}/bin/" "${stage_dir}/bin/"
rsync -a "${build_dir}/lib/" "${stage_dir}/lib/"
cp "${build_dir}/manifest.json" "${stage_dir}/manifest.json"

rsync -a "${repo_root}/runtime/native/include/" "${stage_dir}/include/"

while IFS= read -r name; do
  cp "${repo_root}/${name}" "${stage_dir}/licenses/${name}"
done <"${repo_root}/dev/release/licenses.txt"

cat >"${stage_dir}/licenses/LLVM-NOTICE.txt" <<'NOTICE'
LLVM, Clang, llc, lld, and lldb-dap are distributed under the Apache License 2.0 with LLVM exceptions.
When replacing the bundled LLVM tools, keep the corresponding LLVM license and notice files
with the redistributed binaries.
NOTICE

cat >"${stage_dir}/README.md" <<'README'
# Reml IDE Bundled Toolchain

This directory is packaged into `Reml IDE.app/Contents/Resources/reml-toolchain`.

The IDE backend resolves Reml compiler binaries, LLVM tools, and runtime static libraries from
this directory before falling back to developer-machine paths.
The debugger adapter is bundled as `bin/lldb-dap`; user settings may still override it.

Reml の許諾と第三者の表示は `licenses/` に同梱しています。

`bin/reml` is the only public CLI entry point. `reml_frontend`, `remlc`, and `reml_backend` are
bundled internal tools for LSP/compiler-stage subprocesses; guides and IDE user actions must not
invoke them directly. They can be removed from the package only after `reml` exposes equivalent
versioned subprocess modes and the LSP/debug/package smoke tests no longer resolve their paths.

Apple macOS SDK files are not bundled by default. Native linking requires `SDKROOT` or an
installed Xcode / Command Line Tools SDK unless a legally permitted SDK is staged separately.
README

find "${stage_dir}/bin" -type f -exec chmod 755 {} \;
find "${stage_dir}/lib" -type f \( -name '*.a' -o -name '*.dylib' \) -exec chmod 644 {} \;

echo "staged toolchain: ${stage_dir}"
