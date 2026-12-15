# 二分探索木（その場で更新）

`&write` の借用で木を書き換える版。

## この例で分かること

- `&write Tree` を受け取って葉を書き換える
- `match` でバリアントを分解しながら可変借用を引き継ぐ
- 効果 `!{write}` の宣言

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/collections/binary_search_tree_in_place/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 束縛と所有](../../../../spec/control/bindings-and-ownership.md)
- [言語仕様: パターン](../../../../spec/values/patterns.md)
- [言語仕様: 値と型](../../../../spec/values/values-and-types.md)
