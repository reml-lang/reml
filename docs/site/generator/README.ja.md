# Reml 公式サイト（試作）

[English](README.md)

[入口ページの原稿](../README.ja.md)と仕様・参照資料・コード例を直接読み込み、Astro で静的な HTML を生成します。配信するページは JavaScript を使いません。公開するファイルは `docs/site/generator/dist/` の中身です。

## 目次と URL

| 保存場所 | 公開 URL |
| --- | --- |
| `docs/site/home.md` | `/` |
| `docs/site/` 直下の目次にあるほかの原稿 | `/getting-started/`、`/status/` など |
| `docs/examples/` | `/examples/` 以下 |
| `spec/`（移行中は `docs/spec/` も対象） | `/spec/` 以下 |
| [参照資料の対応表](../../reference/pages.json)に登録した各モジュールの原稿と目次 | `/reference/` 以下 |
| `docs/books/`（入口、各書籍の目次、`volumes/`） | `/books/` 以下 |

[生成処理](src/lib/docs.mjs)は、仕様の目次と各分野の直下にある章を読み込みます。適合例は[対応表](../../reference/pages.json)に登録したものだけを参照資料として公開します。

参照資料では対応表のキーが公開パス、値がリポジトリから見た原稿の場所です。たとえば `docs/reference/stdlib/std-text.md` に対応する原稿は [libraries/std/text/reference.md](../../../libraries/std/text/reference.md) です。生成したページは `/reference/stdlib/std-text/` で読めます。原稿を移動するときはキーを保ち、対応表の値と原稿への相対リンクを更新します。新しい章には [参照資料の目次](../../reference/README.ja.md) からもリンクを張ります。

## README を英訳するとき

1. 日本語の原稿を同じディレクトリの `README.ja.md` に移し、英語版を `README.md` にします。
2. [対応表](../../reference/pages.json)には従来の `README.md` だけを登録します。日本語の見出しに直接リンクしている文書は、GitHub でも見出しに移動できるようにリンク先を `README.ja.md#見出し` に変更します。
3. `cargo xtask docs check` と `cargo xtask docs build` でリンクと表示を確認します。

日本語サイトと仕様・作例の検査は `README.ja.md` を優先し、なければ `README.md` を読みます。サイト上ではどちらの名前も同じ URL を指し、英語版のページは増えません。

`docs/site/` 直下の原稿も同様です。たとえば `home.ja.md` が日本語のホームページ `/` の原稿になります。日本語版の表題の直後に、前後を空行で区切って `English` というラベルで英語版へのリンクを置きます。この言語切り替えはサイトでは表示しません。

## 表示の規則

- 目次は各セクションの日本語の README から作ります。`##` と `###` の見出しが分類、箇条書きのリンクがページの順序、` — ` の後の文が説明になります。
- ホームでは、`##` の下の `###` がコードを含むとタブになり、含まないと横並びになります。タブはラジオボタンと CSS で切り替え、5個までです。
- コード例は [docs/examples/](../../examples/README.ja.md) にあります。`.reml`、`.c`、`.stdout`、`.txt` へのリンクだけの段落は、中身を埋め込みます。各例のページでは、その例のフォルダ内（`compare/` を除く）の同じ種類のファイルへのリンクが文章中にあれば、段落の直後にも中身を表示します。仕様や参照資料から読み込む `tests/conformance/documents/` も生成に必要です。
- 右の目次が入らない幅（1180px 以下）では、長い文書の見出しを本文の先頭に折りたたんで表示し、そこへ戻るリンクを出します。コード例には出しません。
- ページの説明文は本文の最初の段落から作ります。存在しない URL には `404.html` を返します。アイコンは `public/favicon.svg` です。
- サイト外の相対リンクと原稿へのリンクはビルド時のコミットを参照します。既定の `reml-lang/reml` 以外で生成する場合は `GITHUB_REPOSITORY` に `所有者名/リポジトリ名` を指定できます。GitHub Actions ではこの値が自動で設定されます。
- 未登録の作例や Git 管理外の `reports/` はリンクの代わりにラベルを表示します。Git のない配布用ソースでも原稿と作例を読み込めます。その場合は更新日を省略し、原稿のパスだけを表示します。初期コミットで取り込んだ原稿の更新日は、その後のコミットで原稿が変更されたときから表示します。

## 実行

Node.js 24 が必要です（[macOS の開発環境](../../guides/tooling/macos-development-setup.md)）。以下はリポジトリのルートで実行します。

```bash
npm ci --prefix docs/site/generator
```

既定では `docs/site/generator` 配下に `.astro` と `dist` を作ります。出力先を変更する場合は両方を同じファイルシステムに置き、生成先からも依存パッケージを解決できるようにします。

ページの更新日を取得できるように Git の全履歴がある作業コピーを使います。公開前にローカルで次の生成と検査を行います。

```bash
npm run build --prefix docs/site/generator
```

開発中の表示は `npm run dev --prefix docs/site/generator` で確認します。参照資料の対応表、各モジュールの原稿、埋め込む作例を変更したときは開発サーバーを起動し直します。[生成物の検査](scripts/check-dist.mjs)はページ、アンカー、スクリプト要素と、同じコミットの Git ツリーにあるリンク先を調べます。外部サービスへの接続は行いません。

原稿や生成処理の配置を変えるときは移動前の `dist/` を別に保存します。移動後に次のコマンドで、ページ、アンカー、原稿リンク、コード、埋め込み例と出力の差を調べます。

```bash
node docs/site/generator/scripts/compare-dist.mjs "$before" docs/site/generator/dist
```

## 試作で扱っていないもの

検索、英語版、リリース版の切り替え、「学ぶ」の教材、`docs/guides/` の掲載、コード例の実行検査。
