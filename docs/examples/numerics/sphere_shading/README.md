# 球の陰影を文字で描く

法線と光の内積から明るさを決める。

## この例で分かること

- レコードでベクトルを表す
- `Math.sqrt` の `Result` を使って球の外側を判定する
- `Text.generate` で一行ずつ作る

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/sphere_shading/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
- [標準ライブラリ: 文字列](../../../../libraries/std/text/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/sphere_shading.cpp)
- [Go](compare/sphere_shading.go)
- [OCaml](compare/sphere_shading.ml)
- [Python](compare/sphere_shading.py)
- [Rust](compare/sphere_shading.rs)
