# 行列の累乗でフィボナッチ数

固定長の二次元配列と繰り返し二乗法。

## この例で分かること

- `int[2][2]` の型別名とパターンによる分解
- 指数を二進数として処理する繰り返し二乗法
- `int` に収まらない番号は `None` にする

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/fibonacci_matrix/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
- [言語仕様: パターン](../../../../spec/values/patterns.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/fibonacci_matrix.cpp)
- [Go](compare/fibonacci_matrix.go)
- [OCaml](compare/fibonacci_matrix.ml)
- [Python](compare/fibonacci_matrix.py)
- [Rust](compare/fibonacci_matrix.rs)
