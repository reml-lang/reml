#!/usr/bin/env bash
# plugin エラーコードの層別衝突（frontend 入力系 vs runtime 最終判定系）を検査する。

set -euo pipefail

ROOT_DIR="$(pwd)"
WARN_ONLY=0

usage() {
  cat <<'USAGE'
Usage: dev/ci/check-plugin-error-codes.sh [options]

Options:
  --root <path>   検査ルートを指定（既定: カレントディレクトリ）
  --warn-only     検出時も失敗にせず警告のみ出力
  -h, --help      このヘルプを表示
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      shift
      ROOT_DIR="${1:-}"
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
      echo "[check-plugin-error-codes] Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if ! command -v rg >/dev/null 2>&1; then
  echo "[check-plugin-error-codes] ripgrep (rg) が必要です" >&2
  exit 2
fi

FRONTEND_MODEL="compiler/syntax/src/diagnostic/model.rs"
RUNTIME_PLUGIN="runtime/src/runtime/plugin.rs"

cd "$ROOT_DIR"

if [[ ! -f "$FRONTEND_MODEL" ]]; then
  echo "[check-plugin-error-codes] missing file: $FRONTEND_MODEL" >&2
  exit 2
fi
if [[ ! -f "$RUNTIME_PLUGIN" ]]; then
  echo "[check-plugin-error-codes] missing file: $RUNTIME_PLUGIN" >&2
  exit 2
fi

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

frontend_codes="$tmp_dir/frontend_input_codes.txt"
runtime_codes="$tmp_dir/runtime_codes.txt"
overlap_codes="$tmp_dir/overlap_codes.txt"

rg -o --no-filename -e 'plugin\.input\.[a-z0-9_]+' "$FRONTEND_MODEL" \
  | sort -u > "$frontend_codes"
rg -o --no-filename -e 'runtime\.plugin\.[a-z0-9_]+' "$RUNTIME_PLUGIN" \
  | sort -u > "$runtime_codes"
comm -12 "$frontend_codes" "$runtime_codes" > "$overlap_codes"

echo "[check-plugin-error-codes] frontend input codes: $(wc -l < "$frontend_codes" | tr -d ' ')"
echo "[check-plugin-error-codes] runtime decision codes: $(wc -l < "$runtime_codes" | tr -d ' ')"

if [[ -s "$overlap_codes" ]]; then
  echo "[check-plugin-error-codes] NG: 層別エラーコードが衝突しています" >&2
  cat "$overlap_codes" >&2
  if [[ "$WARN_ONLY" -eq 1 ]]; then
    echo "[check-plugin-error-codes] WARN-ONLY のため終了コード 0 を返します" >&2
    exit 0
  fi
  exit 1
fi

echo "[check-plugin-error-codes] OK: 層別エラーコード衝突はありません"
exit 0
