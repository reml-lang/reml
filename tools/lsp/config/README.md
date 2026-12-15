## LSP 設定の入口（RunConfig 共有の下書き）

このディレクトリは、CLI と LSP が共通で利用する `RunConfig` 相当の設定を
LSP 側で読み込むための入口として使う。

### 目的

- `tools/lsp/config/default.json` を LSP 側の既定設定とする。
- CLI と同じ `RunConfig` の意味論で値を解釈し、診断/解析の差分を減らす。
- 仕様の `RunConfig` 例（`docs/spec/2-1-parser-type.md`）と整合させる。

### 読み込みの方針（実装メモ）

1. JSON を読み込み、`RunConfig` 相当の構造へマップする。
2. キーは camelCase -> snake_case に正規化する。
3. `extensions` はネームスペースごとの JSON を保持し、そのまま透過する。

### default.json のキー方針

- **現状**: `default.json` は camelCase のまま維持する。
- **理由**: 既存の LSP テスト用フィクスチャと整合させつつ、ローダ側で正規化するため。
- **出力**: `to_json()` は snake_case の正規化済み JSON を返す。

### フィールド対応（最小セット）

| JSON key | RunConfig フィールド | メモ |
| --- | --- | --- |
| `requireEof` | `require_eof` | CLI の `--require-eof` と同義 |
| `packrat` | `packrat` | CLI の `--no-packrat` と同義 |
| `leftRecursion` | `left_recursion` | `"off"|"on"|"auto"` |
| `trace` | `trace` | CLI の `--trace` と同義 |
| `mergeWarnings` | `merge_warnings` | CLI の `--merge-warnings` と同義 |
| `legacyResult` | `legacy_result` | CLI の `--legacy-result` と同義 |
| `experimentalEffects` | `extensions["effects"].experimental_effects` | CLI の `--experimental-effects` と同義 |
| `extensions.lex.profile` | `extensions["lex"].profile` | `ConfigTriviaProfile` に合わせる |
| `extensions.recover.*` | `extensions["recover"]` | `syncTokens` / `notes` など |

### 現状の制約

- LSP サーバー本体は未実装で、実行時に `default.json` を読み込む入口は未配線。
- CLI と LSP の RunConfig 型は別系統のため、最初は JSON をそのまま保持する方針。
