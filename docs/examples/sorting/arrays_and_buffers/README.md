# 固定長配列と Buffer の挿入ソート

同じ手順を二種類の列に適用する。

## この例で分かること

- 固定長配列 `int[5]` を `&write` で並べ替える
- 長さが変わる `int[*]` を `swap` で並べ替える
- 空と一要素の場合も確かめる

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/sorting/arrays_and_buffers/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
