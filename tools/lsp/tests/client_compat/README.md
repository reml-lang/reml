# LSP 互換テスト（ドラフト）

Phase 2-4 で導入する診断 V2 フィールドを CLI/LSP 双方で検証するための試験クライアント雛形。

## ディレクトリ構成

- `client-v1.ts` — 既存クライアント互換性チェック。V2 追加フィールドを安全に無視できるか確認する。
- `client-v2.ts` — 旧形式の保存例は `draft.ts` で読み替え、メッセージ、重要度、コード配列、座標を検査する。現行 CLI の v4 スキーマとは区別する。
- `fixtures/` — CLI から出力した診断 JSON のサンプル。`diagnostic-v2-ffi-sample.json` や `diagnostic-v2-ffi-macos-sample.json`、`diagnostic-v2-effects-sample.json` などプラットフォーム／効果診断ケースを含む。

## 実行方法

```bash
cd tools/lsp/tests/client_compat
npm ci
npm test
```

Vitest が `tests/` 以下のシナリオを実行し、V1/V2 両方のフィクスチャ読み込みと JSON Schema 検証を行う。

## 今後のタスク

1. Windows/macOS 向けの CLI 出力を fixtures に追加し、プラットフォーム差異をレビューできるようにする。
2. `npm run ci` を GitHub Actions（`diagnostic-json` ジョブ）へ組み込み、JSON Schema 検証とプラットフォーム別フィクスチャの自動チェックを行う。
