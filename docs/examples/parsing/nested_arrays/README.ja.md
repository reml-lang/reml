# 入れ子の配列を読む

[English](README.md)

`[1, [true, null], [["reml"]], []]` を読み、配列が最も深く入れ子になった箇所の深さを求めます。外側の配列を 1 と数えると、答えは 3 です。

`recursive` で配列の要素に配列を許し、`between` と `sep_by` で角括弧とカンマを扱います。解析後は値の木をたどって深さを数えます。この例が扱うのは JSON の一部です。

## コード

[main.reml](main.reml)

## 実行する

[はじめる](../../../site/getting-started.ja.md)で `reml` を用意し、リポジトリのルートで実行します。

```bash
reml run --engine mir docs/examples/parsing/nested_arrays/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリの構文解析](../../../../libraries/std/parse/reference.md)
- [パターンの言語仕様](../../../../spec/values/patterns.md)
