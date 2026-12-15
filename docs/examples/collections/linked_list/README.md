# 連結リストを `for` で走査する

自作型に `IntoIter` を実装する。

## この例で分かること

- 直和型で連結リストを定義する
- `IntoIter` を実装して `for` に渡せるようにする
- `Iter.unfold` で反復子を組み立てる

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/collections/linked_list/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: trait](../../../../spec/values/traits.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
- [言語仕様: 式](../../../../spec/values/expressions.md)
