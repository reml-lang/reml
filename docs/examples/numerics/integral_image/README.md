# 積分画像

長方形の合計を定数時間で求める。

## この例で分かること

- 画素の累積和を `Buffer` に作る
- 四隅の値の加減で長方形の合計を求める
- 範囲外の指定は `None` にする

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/integral_image/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/integral_image.cpp)
- [Go](compare/integral_image.go)
- [OCaml](compare/integral_image.ml)
- [Python](compare/integral_image.py)
- [Rust](compare/integral_image.rs)
