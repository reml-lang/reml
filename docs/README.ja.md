# Reml ドキュメント

[English](README.md)

[概要と設計目標](overview/README.md) · [English overview](overview/en/README.md) · [現在の対応状況](site/status.ja.md)

## Reml を使う

- [はじめる](site/getting-started.ja.md)で `reml` をビルドし、最初のプログラムを実行します。
- [コード例](examples/README.ja.md)では、ソースと実行結果を見比べられます。
- [実務ガイド](guides/README.ja.md)では、CLI、エディター、外部ライブラリの使い方を調べられます。
- [書籍](books/README.md)では、[Reml のプログラミング](books/programming/README.md)と[コンパイラの実装](books/compiler/README.md)を順に学べます。[書籍の作例](books/programming/examples/README.md)も実行できます。

## 規則や API を調べる

| 知りたいこと | 参照先 |
| --- | --- |
| 構文、型、効果、評価規則 | [言語仕様書](../spec/README.ja.md) |
| 型名や関数名から API を探す | [標準 API 索引](reference/stdlib-api/README.md) |
| ライブラリ、プラグイン、配布の条件 | [参照資料](reference/README.ja.md) |
| 実行方式、成果物、権限 | [実行環境](reference/execution/README.ja.md) |
| 診断や実行結果のデータ形式 | [JSON Schema 一覧](schemas/README.md) |

## 文書を変更する

[貢献手順](../CONTRIBUTING.ja.md)に沿って原稿を編集し、`cargo xtask docs check` でリンク、作例、書籍を検査してください。サイトに掲載されるページは[生成手順](site/generator/README.ja.md)で表示も確認します。

- [サイトの原稿](site/README.ja.md)には、ホーム、導入手順、対応状況を置きます。
- 言語規則は `spec/` に、API の説明は提供元のモジュールに置きます。公開先は[参照資料の対応表](reference/pages.json)で管理します。
- 読者向けの例は [docs/examples](examples/README.ja.md)、処理系の検証用入力は [tests/examples](../tests/examples/README.md) に置きます。
