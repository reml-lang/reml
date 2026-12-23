# 二分探索木

値を作り直しながら挿入する版。

## この例で分かること

- 再帰する直和型とレコードの更新 `{ ..r, x }`
- `compare` が返す `Ordering` での分岐
- `impl` で型にメソッドを付ける

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/collections/binary_search_tree/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
- [言語仕様: パターン](../../../../spec/values/patterns.md)
