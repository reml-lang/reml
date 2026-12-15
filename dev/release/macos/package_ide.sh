#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: package_ide.sh [--arch arm64|x86_64|universal] [--skip-toolchain-build] [--toolchain-build-dir DIR]

Build Reml IDE as macOS .dmg and .zip packages.

Environment:
  CSC_NAME                         Optional Developer ID Application identity.
  APPLE_ID                         Optional Apple ID for electron-builder notarization.
  APPLE_APP_SPECIFIC_PASSWORD      Optional app-specific password for notarization.
  APPLE_TEAM_ID                    Optional Apple team ID for notarization.
  LLVM_PREFIX                      LLVM prefix used by build_toolchain.sh.
  ELECTRON_CACHE                   Optional Electron download cache. Defaults to the caller user's cache.
  SKIP_X86_64=1                    Build arm64-only toolchain when universal is requested.
USAGE
}

repo_root="$(cd "$(dirname "$0")/../../.." && pwd)"
ide_dir="${repo_root}/tools/ide/desktop"
product_name="Reml IDE"
artifact_prefix="${product_name}"
timestamp="$(date -u '+%Y%m%dT%H%M%SZ')"
release_dir="${repo_root}/reports/build-artifacts/macos-distribution/${timestamp}"
toolchain_build_dir="${release_dir}/toolchain-build"
toolchain_stage_dir="${ide_dir}/build/reml-toolchain"
electron_gyp_dir="${release_dir}/electron-gyp"
electron_home_dir="${release_dir}/home"
caller_home="${HOME}"
arch_mode="universal"
skip_toolchain_build=0
external_toolchain_build_dir=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      arch_mode="$2"
      shift 2
      ;;
    --skip-toolchain-build)
      skip_toolchain_build=1
      shift
      ;;
    --toolchain-build-dir)
      external_toolchain_build_dir="$2"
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

mkdir -p "${release_dir}/logs" "${electron_gyp_dir}" "${electron_home_dir}"

if [[ -n "${external_toolchain_build_dir}" ]]; then
  toolchain_build_dir="${external_toolchain_build_dir}"
fi

log() {
  printf '[package-ide] %s\n' "$*"
}

record_signing_policy() {
  {
    echo "timestamp=${timestamp}"
    echo "arch=${arch_mode}"
    if [[ -n "${CSC_NAME:-}" ]]; then
      echo "codesign=enabled"
      echo "codesign_identity=${CSC_NAME}"
    else
      echo "codesign=disabled"
      echo "codesign_reason=CSC_NAME is not set; unsigned artifacts were intentionally produced."
    fi

    if [[ -n "${APPLE_ID:-}" && -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
      echo "notarization=enabled"
    else
      echo "notarization=disabled"
      echo "notarization_reason=APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD, or APPLE_TEAM_ID is not set."
    fi
  } >"${release_dir}/signing-policy.txt"
}

if [[ "${skip_toolchain_build}" == "0" ]]; then
  log "building bundled toolchain"
  "${repo_root}/dev/release/macos/build_toolchain.sh" \
    --out "${toolchain_build_dir}" \
    --arch "${arch_mode}" \
    >"${release_dir}/logs/build-toolchain.log" 2>&1
else
  log "skipping toolchain build; using ${toolchain_build_dir}"
fi

log "staging bundled toolchain"
"${repo_root}/dev/release/macos/stage_toolchain.sh" \
  --build-dir "${toolchain_build_dir}" \
  --stage-dir "${toolchain_stage_dir}" \
  >"${release_dir}/logs/stage-toolchain.log" 2>&1

record_signing_policy

log "building Electron app"
(
  cd "${ide_dir}"
  npm run typecheck
  npm run build
) >"${release_dir}/logs/electron-build.log" 2>&1

log "packaging dmg and zip"
electron_builder_env=()
if [[ -z "${CSC_NAME:-}" ]]; then
  electron_builder_env+=(CSC_IDENTITY_AUTO_DISCOVERY=false)
fi
electron_builder_arch=()
case "${arch_mode}" in
  universal) electron_builder_arch+=(--universal) ;;
  arm64) electron_builder_arch+=(--arm64) ;;
  x86_64) electron_builder_arch+=(--x64) ;;
  *)
    echo "unsupported arch: ${arch_mode}" >&2
    exit 2
    ;;
esac

(
  cd "${ide_dir}"
  env \
    "HOME=${electron_home_dir}" \
    "ELECTRON_CACHE=${ELECTRON_CACHE:-${caller_home}/Library/Caches/electron}" \
    "npm_config_devdir=${electron_gyp_dir}" \
    "npm_config_python=/usr/bin/python3" \
    "PYTHON=/usr/bin/python3" \
    "${electron_builder_env[@]}" \
    npx electron-builder --mac dmg zip "${electron_builder_arch[@]}" --publish never
) >"${release_dir}/logs/electron-builder.log" 2>&1

app_path="${ide_dir}/dist/mac-${arch_mode}/${product_name}.app"
if [[ "${arch_mode}" == "arm64" ]]; then
  app_path="${ide_dir}/dist/mac-arm64/${product_name}.app"
elif [[ "${arch_mode}" == "x86_64" ]]; then
  app_path="${ide_dir}/dist/mac/${product_name}.app"
fi
if [[ ! -d "${app_path}" ]]; then
  resolved_app_path="$(find "${ide_dir}/dist" -maxdepth 2 -type d -name "${product_name}.app" -print -quit)"
  if [[ -n "${resolved_app_path}" ]]; then
    app_path="${resolved_app_path}"
  fi
fi

if [[ -z "${CSC_NAME:-}" ]]; then
  log "ad-hoc signing unsigned app bundle"
  version="$(cd "${ide_dir}" && node -p "require('./package.json').version")"
  zip_path="${ide_dir}/dist/${artifact_prefix}-${version}-${arch_mode}-mac.zip"
  dmg_path="${ide_dir}/dist/${artifact_prefix}-${version}-${arch_mode}.dmg"
  if [[ "${arch_mode}" == "x86_64" ]]; then
    zip_path="${ide_dir}/dist/${artifact_prefix}-${version}-x64-mac.zip"
    dmg_path="${ide_dir}/dist/${artifact_prefix}-${version}-x64.dmg"
  fi

  {
    find "${app_path}/Contents/Resources/reml-toolchain/bin" \
      "${app_path}/Contents/Resources/reml-toolchain/lib" \
      -type f \( -perm -111 -o -name '*.dylib' \) -print0 |
      while IFS= read -r -d '' code_path; do
        codesign --force --sign - "${code_path}"
      done
    codesign --force --deep --sign - "${app_path}"
  } >"${release_dir}/logs/codesign-adhoc.log" 2>&1
  ditto -c -k --keepParent "${app_path}" "${zip_path}"
  hdiutil create -volname "${product_name}" -srcfolder "${app_path}" -ov -format UDZO "${dmg_path}" \
    >"${release_dir}/logs/hdiutil-create.log" 2>&1
  rm -f "${ide_dir}/dist/"*.blockmap
fi

log "verifying packaged toolchain"
"${repo_root}/dev/release/macos/verify_packaged_toolchain.sh" \
  --app "${app_path}" \
  >"${release_dir}/logs/verify-packaged-toolchain.log" 2>&1

mkdir -p "${release_dir}/dist"
find "${ide_dir}/dist" -maxdepth 1 -type f \( \
  -name "${artifact_prefix}-*.dmg" \
  -o -name "${artifact_prefix}-*.zip" \
  -o -name "${artifact_prefix}-*.blockmap" \
  -o -name '*.yml' \
  \) -exec cp {} "${release_dir}/dist/" \;

log "writing verification metadata"
{
  echo "# Reml IDE macOS distribution"
  echo
  echo "- timestamp: ${timestamp}"
  echo "- arch: ${arch_mode}"
  echo "- output: ${release_dir}/dist"
  echo
  echo "## signing"
  cat "${release_dir}/signing-policy.txt"
  echo
  echo "## artifacts"
  find "${release_dir}/dist" -maxdepth 1 -type f -print | sort
} >"${release_dir}/summary.md"

(
  cd "${release_dir}/dist"
  shasum -a 256 * > SHA256SUMS
)

log "packages written to ${release_dir}/dist"
