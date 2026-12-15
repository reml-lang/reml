# 組み合わせの列挙

ビット列で部分集合を選ぶ。

## この例で分かること

- 整数のビットで選ぶ要素を表す
- `enumerate`、`filter`、`map` を `|>` でつなぐ
- `Text.join` で要素を一行にする

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/collections/combinations/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
- [標準ライブラリ: 文字列](../../../../libraries/std/text/reference.md)
- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
