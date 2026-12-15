# 任意の長さの固定長配列を並べ替える

`&write int[]` で長さを問わない関数を書く。

## この例で分かること

- 一つの関数で `int[0]` から `int[5]` までを受け取る
- `len` で長さを調べ、添字で書き換える

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/sorting/fixed_slices/main.reml
```

## 出力

標準出力には何も出しません。終了コード 0 で終われば成功です。

## 関連する文書

- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
- [言語仕様: 束縛と所有](../../../../spec/control/bindings-and-ownership.md)
