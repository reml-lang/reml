# 勾配降下法で直線を当てはめる

平均二乗誤差を小さくする傾きと切片。

## この例で分かること

- レコードとその更新 `{ ..r, x }`
- `List.fold` で二つの勾配の和を一度に求める
- `Math.mean` で誤差を平均する

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/gradient_descent_line_fit/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/gradient_descent_line_fit.cpp)
- [Go](compare/gradient_descent_line_fit.go)
- [OCaml](compare/gradient_descent_line_fit.ml)
- [Python](compare/gradient_descent_line_fit.py)
- [Rust](compare/gradient_descent_line_fit.rs)
