# 四則演算の電卓

標準入力の式をパーサコンビネータで計算する。

## この例で分かること

- `Parse.recursive` と演算子優先順位ビルダー
- `IO.with_stdin_lines` で一行ずつ読む
- 失敗はエラーメッセージとして標準エラーに出す

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/parsing/calculator/main.reml < docs/examples/parsing/calculator/stdin.txt
```

## 入力

一行に一つの式を書きます。`quit` で終了します。

[stdin.txt](stdin.txt)

## 出力

[expected.stdout](expected.stdout)

ゼロで割る式は、標準エラーに「エラー: ゼロで割れません」と出力します。

## 関連する文書

- [標準ライブラリ: 構文解析](../../../../libraries/std/parse/reference.md)
- [標準ライブラリ: 入出力](../../../../libraries/std/io/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [Go](compare/calculator.go)
- [JavaScript](compare/calculator.mjs)
- [OCaml](compare/calculator.ml)
- [Python](compare/calculator.py)
- [Rust](compare/calculator.rs)
