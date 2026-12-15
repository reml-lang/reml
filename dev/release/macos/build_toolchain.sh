#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: build_toolchain.sh [--out DIR] [--arch arm64|x86_64|universal]

Build Reml IDE macOS toolchain artifacts.

Environment:
  LLVM_PREFIX       LLVM installation prefix containing bin/clang, bin/llc, bin/opt, bin/ld64.lld.
  LLDB_PREFIX       Optional LLDB installation prefix containing bin/lldb-dap.
  PCRE2_PREFIX      Optional PCRE2 prefix for native runtime builds.
  SKIP_X86_64=1     Build arm64-only even when --arch universal is requested.
USAGE
}

repo_root="$(cd "$(dirname "$0")/../../.." && pwd)"
out_dir="${repo_root}/reports/build-artifacts/macos-distribution/toolchain-build"
arch_mode="universal"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out)
      out_dir="$2"
      shift 2
      ;;
    --arch)
      arch_mode="$2"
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

case "${arch_mode}" in
  arm64|x86_64|universal) ;;
  *)
    echo "--arch must be arm64, x86_64, or universal" >&2
    exit 2
    ;;
esac

if [[ "${out_dir}" != /* ]]; then
  out_dir="${repo_root}/${out_dir}"
fi

mkdir -p "${out_dir}/bin" "${out_dir}/lib" "${out_dir}/logs"

log() {
  printf '[build-toolchain] %s\n' "$*"
}

host_arch="$(uname -m)"
archs=()
if [[ "${arch_mode}" == "universal" ]]; then
  archs=(arm64 x86_64)
  if [[ "${SKIP_X86_64:-0}" == "1" ]]; then
    archs=(arm64)
  fi
elif [[ "${arch_mode}" == "arm64" ]]; then
  archs=(arm64)
else
  archs=(x86_64)
fi

target_for_arch() {
  case "$1" in
    arm64) echo "aarch64-apple-darwin" ;;
    x86_64) echo "x86_64-apple-darwin" ;;
    *) echo "unsupported arch: $1" >&2; exit 2 ;;
  esac
}

lipo_or_copy() {
  local output="$1"
  shift
  if [[ $# -gt 1 ]]; then
    lipo -create "$@" -output "${output}"
  else
    cp "$1" "${output}"
  fi
  chmod 755 "${output}" || true
}

resolve_pcre2_prefix() {
  if [[ -n "${PCRE2_PREFIX:-}" && -f "${PCRE2_PREFIX}/include/pcre2.h" ]]; then
    echo "${PCRE2_PREFIX}"
    return
  fi
  if command -v brew >/dev/null 2>&1; then
    local brewed
    brewed="$(brew --prefix pcre2 2>/dev/null || true)"
    if [[ -n "${brewed}" && -f "${brewed}/include/pcre2.h" ]]; then
      echo "${brewed}"
      return
    fi
  fi
  for candidate in /opt/homebrew/opt/pcre2 /usr/local/opt/pcre2 /opt/homebrew /usr/local; do
    if [[ -f "${candidate}/include/pcre2.h" ]]; then
      echo "${candidate}"
      return
    fi
  done
}

build_rust_bin() {
  local manifest="$1"
  local bin_name="$2"
  local features="${3:-}"
  local manifest_dir
  manifest_dir="$(cd "$(dirname "${manifest}")" && pwd)"
  local -a built=()

  for arch in "${archs[@]}"; do
    local target
    target="$(target_for_arch "${arch}")"
    log "cargo build ${bin_name} (${target})"
    if [[ -n "${features}" ]]; then
      cargo build --locked --release --target "${target}" --manifest-path "${manifest}" --bin "${bin_name}" --features "${features}" \
        >"${out_dir}/logs/${bin_name}-${target}.log" 2>&1
    else
      cargo build --locked --release --target "${target}" --manifest-path "${manifest}" --bin "${bin_name}" \
        >"${out_dir}/logs/${bin_name}-${target}.log" 2>&1
    fi
    built+=("${CARGO_TARGET_DIR:-${manifest_dir}/target}/${target}/release/${bin_name}")
  done

  lipo_or_copy "${out_dir}/bin/${bin_name}" "${built[@]}"
}

build_execution_bin() {
  local bin_name="$1"
  local manifest="${repo_root}/tools/reml/Cargo.toml"
  local -a built=()

  for arch in "${archs[@]}"; do
    local target
    target="$(target_for_arch "${arch}")"
    log "cargo build ${bin_name} with ORC (${target})"
    REML_ORC_NATIVE_ARCHIVE="${out_dir}/native-runtime-${arch}/libreml_runtime.a" \
    REML_ORC_RUNTIME_DYNAMIC="${CARGO_TARGET_DIR:-${repo_root}/runtime/target}/${target}/release/libreml_runtime.dylib" \
    REML_ORC_RUNTIME_RPATH='@loader_path/../lib' \
      cargo build --locked --release --target "${target}" --manifest-path "${manifest}" --bin "${bin_name}" --features orc-jit \
      >"${out_dir}/logs/${bin_name}-${target}.log" 2>&1
    built+=("${CARGO_TARGET_DIR:-${repo_root}/tools/reml/target}/${target}/release/${bin_name}")
  done

  lipo_or_copy "${out_dir}/bin/${bin_name}" "${built[@]}"
}

build_rust_sidecar() {
  local manifest="tools/ide/desktop/rust/Cargo.toml"
  local bin_name="reml_ide_backend"
  local -a built=()

  for arch in "${archs[@]}"; do
    local target
    target="$(target_for_arch "${arch}")"
    log "cargo build ${bin_name} (${target})"
    cargo build --locked --release --target "${target}" --manifest-path "${repo_root}/${manifest}" \
      >"${out_dir}/logs/${bin_name}-${target}.log" 2>&1
    built+=("${CARGO_TARGET_DIR:-${repo_root}/tools/ide/desktop/rust/target}/${target}/release/${bin_name}")
  done

  lipo_or_copy "${out_dir}/bin/${bin_name}" "${built[@]}"
}

build_native_runtime() {
  local -a built=()
  local pcre2_prefix
  pcre2_prefix="$(resolve_pcre2_prefix || true)"

  for arch in "${archs[@]}"; do
    local obj_dir="${out_dir}/native-runtime-${arch}"
    local -a make_args=(
      runtime
      "OBJ_DIR=${obj_dir}"
      "CC=clang"
      "AR=ar"
      "RANLIB=ranlib"
      "MACOS_ARCH=${arch}"
    )
    if [[ -n "${pcre2_prefix}" ]]; then
      make_args+=("PCRE2_PREFIX=${pcre2_prefix}")
    fi

    log "make native runtime (${arch})"
    make -C "${repo_root}/runtime/native" clean OBJ_DIR="${obj_dir}" >/dev/null 2>&1 || true
    make -C "${repo_root}/runtime/native" "${make_args[@]}" \
      >"${out_dir}/logs/native-runtime-${arch}.log" 2>&1
    built+=("${obj_dir}/libreml_runtime.a")
  done

  if [[ ${#built[@]} -gt 1 ]]; then
    lipo -create "${built[@]}" -output "${out_dir}/lib/libreml_runtime_native.a"
  else
    cp "${built[0]}" "${out_dir}/lib/libreml_runtime_native.a"
  fi
}

build_rust_runtime() {
  local manifest="${repo_root}/runtime/Cargo.toml"
  local -a built=()
  local -a dynamic=()

  for arch in "${archs[@]}"; do
    local target
    target="$(target_for_arch "${arch}")"
    log "cargo build reml_runtime staticlib (${target})"
    cargo build --locked --release --target "${target}" --manifest-path "${manifest}" \
      >"${out_dir}/logs/reml-runtime-${target}.log" 2>&1
    built+=("${CARGO_TARGET_DIR:-${repo_root}/runtime/target}/${target}/release/libreml_runtime.a")
    dynamic+=("${CARGO_TARGET_DIR:-${repo_root}/runtime/target}/${target}/release/libreml_runtime.dylib")
  done

  if [[ ${#built[@]} -gt 1 ]]; then
    lipo -create "${built[@]}" -output "${out_dir}/lib/libreml_runtime_rust.a"
  else
    cp "${built[0]}" "${out_dir}/lib/libreml_runtime_rust.a"
  fi
  if [[ ${#dynamic[@]} -gt 1 ]]; then
    lipo -create "${dynamic[@]}" -output "${out_dir}/lib/libreml_runtime.dylib"
  else
    cp "${dynamic[0]}" "${out_dir}/lib/libreml_runtime.dylib"
  fi
}

resolve_llvm_prefix() {
  if [[ -n "${LLVM_PREFIX:-}" && -x "${LLVM_PREFIX}/bin/clang" ]]; then
    echo "${LLVM_PREFIX}"
    return
  fi
  if command -v brew >/dev/null 2>&1; then
    local brewed
    brewed="$(brew --prefix llvm 2>/dev/null || true)"
    if [[ -n "${brewed}" && -x "${brewed}/bin/clang" ]]; then
      echo "${brewed}"
      return
    fi
  fi
  for candidate in /opt/homebrew/opt/llvm /usr/local/opt/llvm /opt/homebrew/opt/llvm@18 /usr/local/opt/llvm@18; do
    if [[ -x "${candidate}/bin/clang" ]]; then
      echo "${candidate}"
      return
    fi
  done
  local clang_path
  clang_path="$(command -v clang || true)"
  if [[ -n "${clang_path}" ]]; then
    cd "$(dirname "${clang_path}")/.." && pwd
    return
  fi
  echo "LLVM prefix could not be resolved. Set LLVM_PREFIX." >&2
  exit 1
}

resolve_lld_prefix() {
  if [[ -n "${LLD_PREFIX:-}" && -x "${LLD_PREFIX}/bin/ld64.lld" ]]; then
    echo "${LLD_PREFIX}"
    return
  fi
  if command -v brew >/dev/null 2>&1; then
    local brewed
    brewed="$(brew --prefix lld 2>/dev/null || true)"
    if [[ -n "${brewed}" && -x "${brewed}/bin/ld64.lld" ]]; then
      echo "${brewed}"
      return
    fi
    brewed="$(brew --prefix lld@21 2>/dev/null || true)"
    if [[ -n "${brewed}" && -x "${brewed}/bin/ld64.lld" ]]; then
      echo "${brewed}"
      return
    fi
  fi
  for candidate in /opt/homebrew/opt/lld /usr/local/opt/lld /opt/homebrew/opt/lld@21 /usr/local/opt/lld@21; do
    if [[ -x "${candidate}/bin/ld64.lld" ]]; then
      echo "${candidate}"
      return
    fi
  done
  local lld_path
  lld_path="$(command -v ld64.lld || true)"
  if [[ -n "${lld_path}" ]]; then
    cd "$(dirname "${lld_path}")/.." && pwd
    return
  fi
}

resolve_lldb_dap_path() {
  if [[ -n "${LLDB_PREFIX:-}" && -x "${LLDB_PREFIX}/bin/lldb-dap" ]]; then
    echo "${LLDB_PREFIX}/bin/lldb-dap"
    return
  fi
  if [[ -n "${LLVM_PREFIX:-}" && -x "${LLVM_PREFIX}/bin/lldb-dap" ]]; then
    echo "${LLVM_PREFIX}/bin/lldb-dap"
    return
  fi
  if command -v brew >/dev/null 2>&1; then
    local brewed
    brewed="$(brew --prefix llvm 2>/dev/null || true)"
    if [[ -n "${brewed}" && -x "${brewed}/bin/lldb-dap" ]]; then
      echo "${brewed}/bin/lldb-dap"
      return
    fi
  fi
  for candidate in /opt/homebrew/opt/llvm /usr/local/opt/llvm /opt/homebrew/opt/llvm@18 /usr/local/opt/llvm@18; do
    if [[ -x "${candidate}/bin/lldb-dap" ]]; then
      echo "${candidate}/bin/lldb-dap"
      return
    fi
  done
  local path_candidate
  path_candidate="$(command -v lldb-dap || true)"
  if [[ -n "${path_candidate}" && -x "${path_candidate}" ]]; then
    echo "${path_candidate}"
    return
  fi
  echo "missing lldb-dap. Set LLDB_PREFIX or LLVM_PREFIX to an install containing bin/lldb-dap." >&2
  exit 1
}

copy_lldb_dap() {
  local lldb_dap_path
  lldb_dap_path="$(resolve_lldb_dap_path)"
  local lldb_prefix
  lldb_prefix="$(cd "$(dirname "${lldb_dap_path}")/.." && pwd)"
  log "copy lldb-dap from ${lldb_dap_path}"

  cp "${lldb_dap_path}" "${out_dir}/bin/lldb-dap"
  chmod 755 "${out_dir}/bin/lldb-dap"

  # ORC/AOTはLLVM 19を使う一方、Homebrewのlldb-dapはより新しいLLVMへ
  # 追従することがある。両者のlibLLVM.dylibを同じlib/へ置くとbasenameが
  # 衝突するため、LLDBの依存物だけを専用rpath namespaceへ隔離する。
  local lldb_lib_dir="${out_dir}/lib/lldb"
  mkdir -p "${lldb_lib_dir}"
  if [[ -d "${lldb_prefix}/lib" ]]; then
    find "${lldb_prefix}/lib" -maxdepth 1 \( -name 'liblldb*.dylib' -o -name 'libLLVM*.dylib' -o -name 'libclang*.dylib' \) -print0 2>/dev/null |
      while IFS= read -r -d '' dylib; do
        cp "${dylib}" "${lldb_lib_dir}/${dylib##*/}"
      done
  fi
  install_name_tool -delete_rpath "@loader_path/../lib" "${out_dir}/bin/lldb-dap" 2>/dev/null || true
  install_name_tool -add_rpath "@loader_path/../lib/lldb" "${out_dir}/bin/lldb-dap"
}

copy_llvm_tools() {
  local llvm_prefix
  llvm_prefix="$(resolve_llvm_prefix)"
  local lld_prefix
  lld_prefix="$(resolve_lld_prefix || true)"
  log "copy LLVM tools from ${llvm_prefix}"

  for tool in clang llc opt; do
    if [[ ! -x "${llvm_prefix}/bin/${tool}" ]]; then
      echo "missing LLVM tool: ${llvm_prefix}/bin/${tool}" >&2
      exit 1
    fi
    cp "${llvm_prefix}/bin/${tool}" "${out_dir}/bin/${tool}"
    chmod 755 "${out_dir}/bin/${tool}"
  done

  local lld_path=""
  for candidate in "${lld_prefix}/bin/ld64.lld" "${llvm_prefix}/bin/ld64.lld" "${llvm_prefix}/bin/lld" "$(command -v ld64.lld || true)"; do
    if [[ -n "${candidate}" && -x "${candidate}" ]]; then
      lld_path="${candidate}"
      break
    fi
  done
  if [[ -z "${lld_path}" ]]; then
    echo "missing ld64.lld/lld. Set LLVM_PREFIX to an LLVM install with lld." >&2
    exit 1
  fi
  cp "${lld_path}" "${out_dir}/bin/ld64.lld"
  chmod 755 "${out_dir}/bin/ld64.lld"

  if [[ -d "${llvm_prefix}/lib/clang" ]]; then
    mkdir -p "${out_dir}/lib"
    rsync -a --delete "${llvm_prefix}/lib/clang" "${out_dir}/lib/"
  fi
  find "${llvm_prefix}/lib" -maxdepth 1 \( -name 'libLLVM*.dylib' -o -name 'libclang*.dylib' -o -name 'liblldb*.dylib' \) \
    -exec cp {} "${out_dir}/lib/" \; 2>/dev/null || true
  if [[ -n "${lld_prefix}" && -d "${lld_prefix}/lib" ]]; then
    find "${lld_prefix}/lib" -maxdepth 1 -name 'liblld*.dylib' \
      -exec cp {} "${out_dir}/lib/" \; 2>/dev/null || true
  fi
  copy_homebrew_dylib_dependencies
  rewrite_bundled_macho_paths
}

copy_homebrew_dylib_dependencies() {
  local iteration
  for iteration in 1 2 3; do
    local copied=0
    while IFS= read -r dependency; do
      local name="${dependency##*/}"
      if [[ -f "${dependency}" && ! -f "${out_dir}/lib/${name}" ]]; then
        cp "${dependency}" "${out_dir}/lib/${name}"
        copied=1
      fi
    done < <(
      find "${out_dir}/bin" "${out_dir}/lib" -type f \( -perm -111 -o -name '*.dylib' \) -print0 |
        while IFS= read -r -d '' candidate; do
          otool -L "${candidate}" 2>/dev/null |
            awk '/\/(opt\/homebrew|usr\/local)\/opt\/.*\/lib\/.*\.dylib/ { print $1 }'
        done |
        sort -u
    )
    [[ "${copied}" == "1" ]] || break
  done
}

rewrite_bundled_macho_paths() {
  find "${out_dir}/lib" -type f -name '*.dylib' -print0 |
    while IFS= read -r -d '' dylib; do
      install_name_tool -id "@rpath/${dylib##*/}" "${dylib}" 2>/dev/null || true
    done

  find "${out_dir}/bin" "${out_dir}/lib" -type f \( -perm -111 -o -name '*.dylib' \) -print0 |
    while IFS= read -r -d '' candidate; do
      install_name_tool -add_rpath "@loader_path/../lib" "${candidate}" 2>/dev/null || true
      otool -L "${candidate}" 2>/dev/null |
        awk '/\/(opt\/homebrew|usr\/local)\/opt\/.*\/lib\/.*\.dylib/ { print $1 }' |
        while IFS= read -r dependency; do
          install_name_tool -change "${dependency}" "@rpath/${dependency##*/}" "${candidate}" 2>/dev/null || true
        done
      otool -L "${candidate}" 2>/dev/null |
        awk '$1 ~ /libreml_runtime\.dylib$/ && $1 !~ /^@rpath\// { print $1 }' |
        while IFS= read -r dependency; do
          install_name_tool -change "${dependency}" "@rpath/libreml_runtime.dylib" "${candidate}" 2>/dev/null || true
        done
      if file "${candidate}" 2>/dev/null | grep -q 'Mach-O'; then
        codesign --force --sign - "${candidate}" >/dev/null 2>&1 || true
      fi
    done

  if [[ -d "${out_dir}/lib/lldb" ]]; then
    find "${out_dir}/lib/lldb" -type f -name '*.dylib' -print0 |
      while IFS= read -r -d '' dylib; do
        install_name_tool -add_rpath "@loader_path" "${dylib}" 2>/dev/null || true
        codesign --force --sign - "${dylib}" >/dev/null 2>&1 || true
      done
  fi
}

write_manifest() {
  local commit
  commit="$(git -C "${repo_root}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
  local built_at
  built_at="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  cat >"${out_dir}/manifest.json" <<JSON
{
  "name": "reml-ide-macos-toolchain",
  "arch": "${arch_mode}",
  "builtArchs": [$(printf '"%s",' "${archs[@]}" | sed 's/,$//')],
  "hostArch": "${host_arch}",
  "gitCommit": "${commit}",
  "builtAt": "${built_at}",
  "includesLldbDap": true,
  "includesExecutionCli": true,
  "includesOrcExecutor": true,
  "includesMirDap": true,
  "sdkPolicy": "Apple macOS SDK is not bundled unless an explicitly permitted SDK is staged separately."
}
JSON
}

build_rust_bin "${repo_root}/compiler/frontend/Cargo.toml" "reml_frontend"
build_rust_bin "${repo_root}/compiler/frontend/Cargo.toml" "remlc"
build_rust_bin "${repo_root}/compiler/backend/llvm/Cargo.toml" "reml_backend"
build_native_runtime
build_rust_runtime
build_execution_bin "reml"
build_execution_bin "reml_orc_executor"
build_rust_bin "${repo_root}/tools/reml/Cargo.toml" "reml_mir_dap"
build_rust_sidecar
copy_llvm_tools
copy_lldb_dap
copy_homebrew_dylib_dependencies
rewrite_bundled_macho_paths
write_manifest

log "toolchain artifacts written to ${out_dir}"
