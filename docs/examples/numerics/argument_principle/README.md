# 偏角の原理で零点を数える

円の中にある多項式の零点の個数。

## この例で分かること

- ホーナー法で複素多項式を評価する
- 像が原点を回る回数を、正の実軸との交差で数える
- 精度が足りない場合は判定しない（`None`）

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/argument_principle/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/argument_principle.cpp)
- [Go](compare/argument_principle.go)
- [JavaScript](compare/argument_principle.js)
- [Python](compare/argument_principle.py)
- [Rust](compare/argument_principle.rs)
