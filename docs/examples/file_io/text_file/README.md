# テキストファイルを書いて行ごとに読む

`IO.write_text` で最初の行を書き、`IO.append_text` で次の行を追記します。`IO.with_lines` で開き直し、行を順番に表示します。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位から、一時ディレクトリで実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
repo=$PWD
work=$(mktemp -d)
(cd "$work" && reml run --engine mir --capability filesystem "$repo/docs/examples/file_io/text_file/main.reml")
```

## 出力

[標準出力](expected.stdout)と[保存したファイル](expected-files/example-notes.txt)の内容が一致します。

[入出力の標準ライブラリ仕様](../../../../libraries/std/io/reference.md)
