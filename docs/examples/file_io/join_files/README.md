# 二つのファイルを連結する

複数の資源を並べる `with` で二つの入力と一つの出力を開き、`IO.stream.copy` で順に連結します。失敗した場合は `IO.eprintln_error` が操作名・パス・原因を一行で表示します。

## コードと入力

[main.reml](main.reml) · [first.txt](inputs/first.txt) · [second.txt](inputs/second.txt)

## 実行する

リポジトリの最上位から、一時ディレクトリで実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
repo=$PWD
work=$(mktemp -d)
cp docs/examples/file_io/join_files/inputs/*.txt "$work/"
(cd "$work" && reml run --engine mir --capability filesystem "$repo/docs/examples/file_io/join_files/main.reml")
cat "$work/joined.txt"
```

## 出力

成功時の標準出力は空です。結果は [joined.txt](expected-files/joined.txt) に書き込まれます。

[入出力の標準ライブラリ仕様](../../../../libraries/std/io/reference.md)
