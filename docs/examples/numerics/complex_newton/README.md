# 複素数のニュートン法

z³ − 1 = 0 の三つの根を求める。

## この例で分かること

- 実数と複素数が混ざる演算
- 両端を含む範囲 `0..=limit`
- 失敗の理由を `Result` で返す

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/complex_newton/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
- [言語仕様: 式](../../../../spec/values/expressions.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/complex_newton.cpp)
- [Go](compare/complex_newton.go)
- [JavaScript](compare/complex_newton.js)
- [Python](compare/complex_newton.py)
- [Rust](compare/complex_newton.rs)
