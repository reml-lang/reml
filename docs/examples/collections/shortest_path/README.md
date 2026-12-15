# 幅優先探索で最短経路

隣接リストと `Queue` で経路を求める。

## この例で分かること

- 隣接リストでグラフを表す
- `Queue` を使う幅優先探索と、経路の復元
- 経路がない場合を `Option` で表す

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/collections/shortest_path/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
