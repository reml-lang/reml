#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: verify_packaged_toolchain.sh --app PATH

Verify that a packaged Reml IDE.app contains the runtime toolchain binaries required by
the current IDE.
USAGE
}

app_path=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app)
      app_path="$2"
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

if [[ -z "${app_path}" ]]; then
  usage >&2
  exit 2
fi

toolchain_dir="${app_path}/Contents/Resources/reml-toolchain"
repo_root="$(cd "$(dirname "$0")/../../.." && pwd)"
if [[ ! -d "${toolchain_dir}" ]]; then
  echo "missing packaged toolchain: ${toolchain_dir}" >&2
  exit 1
fi

required_executables=(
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
)

required_files=(
  "lib/libreml_runtime_native.a"
  "lib/libreml_runtime_rust.a"
  "lib/libreml_runtime.dylib"
  "manifest.json"
  "licenses/LLVM-NOTICE.txt"
)

for file in "${required_executables[@]}"; do
  path="${toolchain_dir}/${file}"
  if [[ ! -x "${path}" ]]; then
    echo "missing executable toolchain artifact: ${path}" >&2
    exit 1
  fi
done

for file in "${required_files[@]}"; do
  path="${toolchain_dir}/${file}"
  if [[ ! -e "${path}" ]]; then
    echo "missing toolchain artifact: ${path}" >&2
    exit 1
  fi
done

while IFS= read -r name; do
  cmp "${repo_root}/${name}" "${toolchain_dir}/licenses/${name}"
done <"${repo_root}/dev/release/licenses.txt"

verification_dir="$(mktemp -d "${TMPDIR:-/tmp}/reml-toolchain-verify.XXXXXX")"
trap 'rm -rf "${verification_dir}"' EXIT
verification_source="${verification_dir}/main.reml"
inspect_json="${verification_dir}/engine-inspect.json"
printf 'module Main\n\nfn main() -> Int {\n  0\n}\n' >"${verification_source}"

clean_path="${toolchain_dir}/bin:/usr/bin:/bin"
env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" --help >/dev/null
env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" engine inspect --output json >"${inspect_json}"
env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" commands inspect --output json >/dev/null

supported_count="$(grep -c '^      "support": "supported",$' "${inspect_json}" || true)"
run_supported_count="$(grep -c '^      "run_supported": true,$' "${inspect_json}" || true)"
if [[ "${supported_count}" -ne 3 || "${run_supported_count}" -ne 3 ]]; then
  echo "MIR, AOT, and LLVM JIT must all be supported and runnable" >&2
  cat "${inspect_json}" >&2
  exit 1
fi

env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" run --engine mir "${verification_source}" >/dev/null
env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" run --engine aot "${verification_source}" >/dev/null
env -i PATH="${clean_path}" "${toolchain_dir}/bin/reml" run --engine llvm_jit --capability jit "${verification_source}" >/dev/null

# 以下はpublic entryではなく、reml/LSP/debug adapterが使う同梱internal toolのhealth check。
"${toolchain_dir}/bin/reml_frontend" --help >/dev/null
"${toolchain_dir}/bin/remlc" --help >/dev/null
"${toolchain_dir}/bin/reml_backend" --help >/dev/null
"${toolchain_dir}/bin/reml_mir_dap" --help >/dev/null
"${toolchain_dir}/bin/clang" --version >/dev/null
"${toolchain_dir}/bin/llc" --version >/dev/null
"${toolchain_dir}/bin/opt" --version >/dev/null
"${toolchain_dir}/bin/lldb-dap" --help >/dev/null

if command -v otool >/dev/null 2>&1; then
  while IFS= read -r binary; do
    if otool -L "${binary}" 2>/dev/null | grep -E '/(opt/homebrew|usr/local)/opt/.*/lib/.*\.dylib' >/dev/null; then
      echo "packaged binary still references Homebrew dylibs: ${binary}" >&2
      otool -L "${binary}" >&2
      exit 1
    fi
  done < <(find "${toolchain_dir}/bin" "${toolchain_dir}/lib" -type f \( -perm -111 -o -name '*.dylib' \))
fi

echo "packaged toolchain verified: ${toolchain_dir}"
