# インポートの別名とパイプ

`use` の別名指定と `|>` の組み合わせ。

## この例で分かること

- 波括弧でまとめて取り込み、`as` で別名を付ける
- `|>` で左の値を次の呼び出しに渡す
- 名前付き引数と `try` をパイプの中で使う

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/basics/path_member_import_pipe/main.reml
```

## 出力

標準出力には何も出しません。終了コード 0 で終われば成功です。

## 関連する文書

- [言語仕様: 式](../../../../spec/values/expressions.md)
- [標準ライブラリ: コレクション](../../../../libraries/std/collections/reference.md)
