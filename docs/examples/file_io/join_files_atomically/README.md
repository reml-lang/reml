# 成功したときだけ連結結果を保存する

外側の `with_atomic_writer` が一時ファイルを開き、内側の Reader を閉じるところまで成功すると、連結先を置き換えます。途中で失敗した場合は既存の連結先を保ち、原因を標準エラーに表示します。

## コードと入力

[main.reml](main.reml) · [first.txt](inputs/first.txt) · [second.txt](inputs/second.txt)

## 実行する

リポジトリの最上位から、一時ディレクトリで実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
repo=$PWD
work=$(mktemp -d)
cp docs/examples/file_io/join_files_atomically/inputs/*.txt "$work/"
printf 'previous\n' > "$work/joined.txt"
(cd "$work" && reml run --engine mir --capability filesystem "$repo/docs/examples/file_io/join_files_atomically/main.reml")
cat "$work/joined.txt"
```

## 出力

成功時の標準出力は空です。既存ファイルは [joined.txt](expected-files/joined.txt) の内容に置き換わります。

[入出力の標準ライブラリ仕様](../../../../libraries/std/io/reference.md)
