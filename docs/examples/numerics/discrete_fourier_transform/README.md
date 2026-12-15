# 離散フーリエ変換

定義どおりの DFT。

## この例で分かること

- `Buffer.generate` で各周波数の値を作る
- `Iter.enumerate` と `from_polar` で和を取る

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/discrete_fourier_transform/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/dft.cpp)
- [Go](compare/dft.go)
- [OCaml](compare/dft.ml)
- [Python](compare/dft.py)
- [Rust](compare/dft.rs)
