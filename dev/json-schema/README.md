# dev/json-schema

## 現状
- 監査・診断系の JSON Schema を集約
- `audit-diff.schema.json` / `diagnostic-v2.schema.json` と `package.json` を配置

## 用途
- 生成物の検証や外部ツール連携時のスキーマ参照に利用する
- 配布用メタデータ（`package.json`）を保持する
- `conductor-dependency-graph.schema.json` と diagnostic-v2 の `conductor.*` metadata は profile-2 成果物を読む履歴互換 fixture としてのみ保持する。現行 writer は `execution-graph.schema.json` と `reml.execution-graph/1` を使用し、compiler 実行経路は旧 graph を読まない

## 関連ドキュメント
- `tools/README.md`
