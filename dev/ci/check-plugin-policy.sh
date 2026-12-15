#!/usr/bin/env bash
# plugin policy の fail-closed 条件を grep ベースで検査する。

set -euo pipefail

WARN_ONLY=0
ROOT_DIR="$(pwd)"
declare -a SCAN_PATHS=()
LEGACY_MODULE_PATH_THRESHOLD=""

usage() {
  cat <<'USAGE'
Usage: dev/ci/check-plugin-policy.sh [options]

Options:
  --root <path>        検査ルートを指定（既定: カレントディレクトリ）
  --path <path>        検査対象パスを追加（複数指定可）
  --legacy-module-path-threshold <count>
                      module_path 互換入力件数の閾値
  --warn-only          検出時も失敗にせず警告のみを出力
  -h, --help           このヘルプを表示
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      shift
      ROOT_DIR="${1:-}"
      shift
      ;;
    --path)
      shift
      SCAN_PATHS+=("${1:-}")
      shift
      ;;
    --legacy-module-path-threshold)
      shift
      LEGACY_MODULE_PATH_THRESHOLD="${1:-}"
      shift
      ;;
    --warn-only)
      WARN_ONLY=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "[check-plugin-policy] Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if ! command -v rg >/dev/null 2>&1; then
  echo "[check-plugin-policy] ripgrep (rg) が必要です" >&2
  exit 2
fi
if [[ -n "$LEGACY_MODULE_PATH_THRESHOLD" ]] && ! [[ "$LEGACY_MODULE_PATH_THRESHOLD" =~ ^[0-9]+$ ]]; then
  echo "[check-plugin-policy] --legacy-module-path-threshold は 0 以上の整数で指定してください: $LEGACY_MODULE_PATH_THRESHOLD" >&2
  exit 2
fi

if [[ ${#SCAN_PATHS[@]} -eq 0 ]]; then
  SCAN_PATHS=(
    "compiler/frontend/src"
    "runtime/src"
    "dev/ci"
    ".github/workflows"
  )
fi

cd "$ROOT_DIR"

declare -a EXCLUDE_GLOBS=(
  "!**/target/**"
  "!**/.git/**"
  "!**/node_modules/**"
  "!dev/ci/check-plugin-policy.sh"
)

PROD_PERMISSIVE_PATTERN='PluginPolicyStage::Prod.{0,120}PluginPolicyMode::Permissive|PluginPolicyMode::Permissive.{0,120}PluginPolicyStage::Prod|--stage[[:space:]]+prod.{0,120}--policy[[:space:]]+permissive|--policy[[:space:]]+permissive.{0,120}--stage[[:space:]]+prod'
BUNDLE_PROD_PATTERN='--bundle.{0,120}--stage[[:space:]]+prod|--stage[[:space:]]+prod.{0,120}--bundle|PluginInstallRoute::Bundle.{0,120}PluginPolicyStage::Prod|PluginPolicyStage::Prod.{0,120}PluginInstallRoute::Bundle|PluginInstallRoute::Bundle.{0,120}PluginCliStage::Prod|PluginCliStage::Prod.{0,120}PluginInstallRoute::Bundle'

echo "[check-plugin-policy] root: $ROOT_DIR"
echo "[check-plugin-policy] paths: ${SCAN_PATHS[*]}"

STATUS=0

scan_pattern() {
  local label="$1"
  local pattern="$2"
  local output
  if output="$(rg -n --no-heading -e "$pattern" "${EXCLUDE_GLOBS[@]}" "${SCAN_PATHS[@]}" 2>/dev/null)"; then
    if [[ -n "$output" ]]; then
      echo "[check-plugin-policy] NG: ${label} が検出されました" >&2
      echo "$output" >&2
      STATUS=1
      return
    fi
  fi
  echo "[check-plugin-policy] OK: ${label} は未検出"
}

scan_pattern "prod + permissive" "$PROD_PERMISSIVE_PATTERN"
scan_pattern "bundle 本番導線" "$BUNDLE_PROD_PATTERN"

LEGACY_CHECK_SCRIPT="dev/ci/check-plugin-legacy-module-path.sh"
if [[ -x "$LEGACY_CHECK_SCRIPT" ]]; then
  legacy_cmd=("$LEGACY_CHECK_SCRIPT" --root "$ROOT_DIR")
  for path in "${SCAN_PATHS[@]}"; do
    legacy_cmd+=(--path "$path")
  done
  if [[ -n "$LEGACY_MODULE_PATH_THRESHOLD" ]]; then
    legacy_cmd+=(--threshold "$LEGACY_MODULE_PATH_THRESHOLD")
  fi
  if [[ "$WARN_ONLY" -eq 1 ]]; then
    legacy_cmd+=(--warn-only)
  fi
  echo "[check-plugin-policy] running: ${legacy_cmd[*]}"
  if ! "${legacy_cmd[@]}"; then
    STATUS=1
  fi
else
  echo "[check-plugin-policy] WARN: legacy check script が見つからないため件数収集をスキップします: $LEGACY_CHECK_SCRIPT" >&2
fi

if [[ "$STATUS" -ne 0 ]]; then
  if [[ "$WARN_ONLY" -eq 1 ]]; then
    echo "[check-plugin-policy] WARN-ONLY のため終了コード 0 を返します" >&2
    exit 0
  fi
  exit 1
fi

exit 0
