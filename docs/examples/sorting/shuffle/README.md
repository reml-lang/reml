# データのシャッフル

標準の `shuffle` と手書きの Fisher–Yates。

## この例で分かること

- シード付きの乱数で、毎回同じ結果になるシャッフルをする
- Fisher–Yates の手順を自分で書いた版と並べて読む

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/sorting/shuffle/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
