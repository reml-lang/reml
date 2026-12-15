# 複素数の基本演算

四則、共役、ゼロ除算の扱い。

## この例で分かること

- `std.math.complex` の生成と演算子
- `checked_div` で割れない場合を受け取る

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/complex_numbers/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/complex_numbers.cpp)
- [Go](compare/complex_numbers.go)
- [OCaml](compare/complex_numbers.ml)
- [Python](compare/complex_numbers.py)
- [Rust](compare/complex_numbers.rs)
