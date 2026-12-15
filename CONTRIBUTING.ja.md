# Reml への貢献

[English](CONTRIBUTING.md)

不具合の報告、質問、変更の提案には日本語と英語のどちらも使えます。言語の動作を変える場合は、先に[日本語の仕様書](spec/README.ja.md)の該当箇所と、期待する動作が分かる短い例を示してください。

脆弱性や機密情報の扱いは [SECURITY.md](SECURITY.ja.md) を確認してください。

## コミットメッセージ

件名と本文は原則として英語で書きます。日本語の文書を変更した場合も、たとえば `Clarify the Japanese installation guide` のように要点をまとめます。引用や診断メッセージは必要に応じて原文を残せます。プルリクエストを一つのコミットにまとめる場合は、マージ前に最終的なメッセージを確認してください。

## 最初の変更

文書の改善から始めるなら、[制御・所有権・効果の適合例](spec/control/cases/README.ja.md)で、説明と入力の対応を確認してみてください。リンクはリポジトリ内の相対パスを使います。

[開発環境](README.ja.md#rust-workspace)に Pandoc を加え、リポジトリのルートで次の検査を実行します。Pandoc のパスは `PANDOC` でも指定できます。

```sh
cargo xtask docs check
git diff --check
```

効果の規則や入力を変えた場合は、`reml_frontend` と `reml` を用意して `cargo xtask test spec/effects` も実行します。期待値は仕様から決め、受理・拒否、診断コード、実行結果をそれぞれ照合してください。

## 変更箇所に応じた検査

| 変更 | 正本 | 追加の確認 |
| --- | --- | --- |
| 構文 | [字句・構文解析](compiler/syntax/README.ja.md) | `cargo test --locked -p reml_syntax` |
| 推論、効果、所有権 | [意味解析](compiler/analysis/README.ja.md) | `cargo xtask test compiler/analysis` |
| 標準 API | [生成元と保守条件](libraries/std/README.ja.md) | `cargo xtask stdlib-contract check`、`cargo xtask test libraries/std/parse` |
| 整形と補完 | [整形](tools/fmt/README.ja.md)・[LSP](tools/lsp/README.ja.md) | `cargo xtask test tools/fmt`、`cargo xtask test tools/lsp` |
| サイト | [文書と原稿](docs/README.ja.md) | `npm ci --prefix docs/site/generator`、`cargo xtask docs build` |

生成物を変えるときは、生成元を修正してから再生成します。処理系の変更では `cargo xtask check` も実行してください。[開発コマンド](dev/xtask/README.ja.md)と[ローカル検査](dev/ci/README.ja.md)に対象別の手順があります。

## プルリクエスト

一つの変更に目的を一つ決め、変更の理由、利用者への影響、実行した検査と結果を記載します。実行できなかった検査があれば、その理由も添えてください。

利用者に影響する変更は[変更履歴](CHANGELOG.md)に追記します。寄稿するコードや資料には[本体のライセンス](LICENSE)を適用できることを確認し、第三者の権利表示を残してください。
