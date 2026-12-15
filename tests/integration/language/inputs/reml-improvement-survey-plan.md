# Reml 改善点調査計画

## 目的
- `reml-improvement-matrix.md` を最新のサンプル構成に合わせて更新し、Reml 仕様の改善余地を明確化する。
- 追加済みの小規模言語実装から得られる知見を整理し、仕様書の参照先を明確にする。

## 調査フロー
1. **仕様確認**: 章 `1-1` / `1-3` / `3-1` / `3-2` / `3-3` / `3-6` / `3-8` / `3-9` の現状を読み、該当機能の記述範囲を把握する。
2. **サンプル棚卸し**: `tests/integration/language/inputs/` 配下の Reml 実装を対象に、以下のカテゴリ別に観点を整理する。
   - 構造化データパーサー（JSON/TOML/YAML/SQL/Markdown）
   - 効果・ランタイム（`algebraic_effects`, `regex_engine`）
   - 拡張フォーマット（`json_extended`, `template_engine`）
   - パーサー技法（手続き型 vs. `std.parse` コンビネーター）
3. **改善観点の抽出**: Reml 実装で課題が現れている箇所を洗い出し、仕様で補強すべき論点を観点ごとに列挙する。
4. **マトリクス更新案作成**: 観点ごとに「参考実装/根拠」「Reml 現状」「改善着眼点」「関連章」を整理し、旧マトリクスとのギャップを評価する。
5. **整合チェック**: `tests/integration/language/inputs/README.md` や関連ノート（`docs/notes/language/reml-language-influences-analysis.md` 等）との記述整合を確認し、必要なリンク更新を検討する。

## 調査メモ指針
- 各観点で引用するコードは `reml/` ディレクトリをベースに整理する。
- Unicode / 診断 / 効果 / 標準ライブラリ / 並行性 など、仕様章に跨る論点は優先的に抽出する。
- 既存マトリクスに無い観点（例: Grapheme 処理、テンプレート DSL、設定ファイルの型安全性）を追加候補として検討する。
