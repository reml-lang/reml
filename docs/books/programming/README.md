# Remlプログラミング

Remlを初めて動かすところから、型、標準ライブラリ、CLI、DSL、相互運用、プログラム設計までを学ぶ全15巻の書籍です。[合本](book.md)で通読できます。初めてRemlを書く場合は第1巻から、特定の作業を学ぶ場合は下の巻別目次から進んでください。

- [実務ガイド](../../guides/README.md)で環境構築、コマンドの実行、ビルドや配布の手順を確認できます。
- [言語仕様書](../../../spec/README.md)と[参照資料](../../reference/README.md)で言語規則、公開API、実行環境の対応条件を確認できます。

## 巻別原稿

- [V01 Remlを動かす](volumes/V01-reml-first-program.md)
- [V02 値・式・制御](volumes/V02-values-expressions-control.md)
- [V03 関数とモジュール](volumes/V03-functions-modules.md)
- [V04 型でデータを設計する](volumes/V04-type-driven-data-design.md)
- [V05 失敗・効果・安全性](volumes/V05-failure-effects-safety.md)
- [V06 コレクションとイテレーター](volumes/V06-collections-iterators.md)
- [V07 Unicodeとテキスト](volumes/V07-unicode-text.md)
- [V08 テスト・診断・開発ツール](volumes/V08-testing-diagnostics-tooling.md)
- [V09 ファイルと実用CLI](volumes/V09-files-practical-cli.md)
- [V10 非同期・並行処理](volumes/V10-async-concurrency.md)
- [V11 Networkとデータ交換](volumes/V11-network-data-exchange.md)
- [V12 パーサコンビネータで小さな言語を作る](volumes/V12-parser-combinators.md)
- [V13 DSLと拡張機構を設計する](volumes/V13-dsl-extension.md)
- [V14 Interopと実行環境を設計する](volumes/V14-interop-execution.md)
- [V15 Remlプログラムを設計する](volumes/V15-program-design.md)

## 掲載例と版の記録

マーカー付きの掲載例は[教材一覧](examples/manifest.csv)と対応するfixtureで管理します。各例の検証範囲は一覧の `validation` と `evidence_scope` に記録しています。巻別原稿には2026年8月29日のStatic Traits v1刊行版以降の追補を含みます。

## 編集後の確認

巻別原稿を編集したら、合本を再生成して掲載例と文書を確認します。

```bash
node dev/books/build.mjs programming --write
node dev/books/check.mjs
node dev/book_examples/check.mjs --sync-only
```

PDFは `node dev/books/pdf.mjs programming --output /tmp/reml-programming.pdf` で一時生成できます。分冊は `--volume V01` のように指定します。
