# Miller–Rabin 素数判定

`u64` 全域の素数判定。

## この例で分かること

- `std.math.modular` の剰余付きの累乗と積
- 末尾のゼロを数えて n − 1 を分解する
- `Iter.all` で全ての底を確かめる

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/numerics/miller_rabin/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)

## 他の言語との比較

同じ題材を他の言語で書いたものです。出力が一致するかは、自動では照合していません。

- [C++](compare/miller_rabin.cpp)
- [Go](compare/miller_rabin.go)
- [JavaScript](compare/miller_rabin.js)
- [Python](compare/miller_rabin.py)
- [Rust](compare/miller_rabin.rs)
