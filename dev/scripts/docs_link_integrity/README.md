# 本体の Markdown リンクを検査する

リポジトリのルートから実行します。出力先は `--output-dir` で指定できます。

```sh
node --test dev/scripts/tests/docs_link_integrity.test.mjs
node dev/scripts/docs_link_integrity/check.mjs --check --output-dir reports/docs-link-integrity/current
```

`link-integrity.json` の `activeFiles` は検査したファイル、`excludedFiles` は除外したファイルと理由、`activeFindings` は参照元・行番号・リンク先・不一致の種類です。ローカルの参照先の欠落、大文字・小文字の違い、Markdown の見出しの欠落、本体の外への相対リンクは `--check` で失敗します。外部 URL には接続しません。

Git 管理下の `.md` と、無視設定に該当しない未追跡の `.md` を階層によらず調べます。作業ツリーから削除した原稿は一覧に理由を残し、他の原稿がそのパスを指していれば欠落として報告します。Git 情報のないコピーでは生成ディレクトリを除いて走査します。参照先だけを移動した場合も、共有前に [ローカル検査](../../ci/README.md) の `review` を実行します。

| 対象から外す原稿 | 検査方法 |
| --- | --- |
| 書籍本文と合本 | 単独の章からは他章の見出しを解決できないため、[書籍検査](../../books/check.mjs)が Pandoc で合本を照合します。各書籍の README は本検査に含めます。 |
| ネイティブライブラリの同期元 | [同期手順](../../../libraries/native/README.md)の `cargo xtask native-sources check` でツリーを照合します。 |
| 外部から取り込んだ yyjson と proc_macro_crate の README | 取り込み時に配布元の版、許諾と内容を照合します。配布元のリポジトリ内のリンクは本体で解決できません。 |
| API 照合用の一時コピー、サイトの依存と生成物 | 公開用の原稿を本検査に含め、サイトは生成時に検証します。 |

## 検査範囲を広げたときの比較

本体の `c67e644c` で調べた追跡対象 504 文書のうち、作業ツリーから削除済みの 7 件、書籍 35 件、同期元 29 件、外部資料 2 件を除く 431 件を検査しました。従来の 354 件をすべて含み、リンク数は 8,179 から 8,464 になりました。修正前に検出した 20 件の内訳は次の通りです。

| 参照元 | 件数 | 修正内容 |
| --- | ---: | --- |
| compiler/contracts | 2 | 標準 API の保守条件と、旧証明属性を撤去した後の値の検査を分けて案内 |
| compiler/execution | 1 | インライン入力の実行例と回帰試験を併記 |
| compiler/frontend、compiler/text-core | 各 1 | 構文と診断、共有型と利用側の担当を明記 |
| tests/data/unicode | 1 | 新旧 6 ファイルのハッシュと更新手順を同梱 |
| tools/bindgen | 1 | [生成結果の対照](../../ci/interop/README.md)に列挙、文字の符号、ビットフィールド、関数ポインタの試験を復帰 |
| tools/ide/native | 7 | 構成とビルドの現行手順を案内し、各実験の出典を記録 |
| docs/migration | 1 | 本体の再現手順と移行時の記録を区別 |
| tests/expected | 5 | 組み込み DSL の未実装部分の扱いを明記し、ネットワーク試験の入力への相対パス 4 件を修正 |
