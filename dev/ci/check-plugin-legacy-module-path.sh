#!/usr/bin/env bash
# module_path 互換入力（legacy）の使用件数を収集し、閾値超過を検査する。

set -euo pipefail

ROOT_DIR="$(pwd)"
WARN_ONLY=0
THRESHOLD=""
declare -a SCAN_PATHS=()

usage() {
  cat <<'USAGE'
Usage: dev/ci/check-plugin-legacy-module-path.sh [options]

Options:
  --root <path>        検査ルートを指定（既定: カレントディレクトリ）
  --path <path>        検査対象パスを追加（複数指定可）
  --threshold <count>  module_path 件数の閾値（超過時に NG）
  --warn-only          閾値超過時も失敗にせず警告のみ出力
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
    --threshold)
      shift
      THRESHOLD="${1:-}"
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
      echo "[check-plugin-legacy-module-path] Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if ! command -v rg >/dev/null 2>&1; then
  echo "[check-plugin-legacy-module-path] ripgrep (rg) が必要です" >&2
  exit 2
fi

if [[ -n "$THRESHOLD" ]] && ! [[ "$THRESHOLD" =~ ^[0-9]+$ ]]; then
  echo "[check-plugin-legacy-module-path] --threshold は 0 以上の整数で指定してください: $THRESHOLD" >&2
  exit 2
fi

if [[ ${#SCAN_PATHS[@]} -eq 0 ]]; then
  SCAN_PATHS=(
    "compiler"
    "examples"
    "dev"
    "tools"
    "runtime"
    "libraries/std"
    "tests"
    ".github/workflows"
  )
fi

cd "$ROOT_DIR"

declare -a EXCLUDE_GLOBS=(
  "!**/target/**"
  "!**/.git/**"
  "!**/node_modules/**"
  "!docs/**"
)

count_pattern() {
  local pattern="$1"
  local output
  output="$(rg -n --no-heading -e "$pattern" "${EXCLUDE_GLOBS[@]}" "${SCAN_PATHS[@]}" 2>/dev/null || true)"
  if [[ -z "$output" ]]; then
    echo "0"
    return
  fi
  printf '%s\n' "$output" | sed '/^$/d' | wc -l | tr -d ' '
}

JSON_MODULE_PATH_COUNT="$(count_pattern '"module_path"[[:space:]]*:')"
TOML_MODULE_PATH_COUNT="$(count_pattern '^[[:space:]]*module_path[[:space:]]*=')"
TOTAL_MODULE_PATH_COUNT="$((JSON_MODULE_PATH_COUNT + TOML_MODULE_PATH_COUNT))"

echo "[check-plugin-legacy-module-path] root: $ROOT_DIR"
echo "[check-plugin-legacy-module-path] paths: ${SCAN_PATHS[*]}"
echo "[check-plugin-legacy-module-path] json module_path keys: $JSON_MODULE_PATH_COUNT"
echo "[check-plugin-legacy-module-path] toml module_path keys: $TOML_MODULE_PATH_COUNT"
echo "[check-plugin-legacy-module-path] total module_path keys: $TOTAL_MODULE_PATH_COUNT"

if [[ -z "$THRESHOLD" ]]; then
  echo "[check-plugin-legacy-module-path] threshold 未指定のため収集のみ実施"
  exit 0
fi

if (( TOTAL_MODULE_PATH_COUNT > THRESHOLD )); then
  echo "[check-plugin-legacy-module-path] NG: module_path 件数が閾値を超過しました (count=$TOTAL_MODULE_PATH_COUNT, threshold=$THRESHOLD)" >&2
  if [[ "$WARN_ONLY" -eq 1 ]]; then
    echo "[check-plugin-legacy-module-path] WARN-ONLY のため終了コード 0 を返します" >&2
    exit 0
  fi
  exit 1
fi

echo "[check-plugin-legacy-module-path] OK: module_path 件数は閾値以内です (count=$TOTAL_MODULE_PATH_COUNT, threshold=$THRESHOLD)"
exit 0
