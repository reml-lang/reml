# テンプレートの差し込み

[English](README.md)

`{{user}}さん、未読は {{count}} 件です。` の二つの名前に、`花子` と `3` を差し込みます。

`between` で `{{` と `}}` に囲まれた名前を読み、`take_while1` で地の文を読みます。解析結果を名前と地の文に分けておくと、値を差し込む処理をパーサーから切り離せます。

## コード

[main.reml](main.reml)

## 実行する

[はじめる](../../../site/getting-started.ja.md)で `reml` を用意し、リポジトリのルートで実行します。

```bash
reml run --engine mir docs/examples/parsing/template_expansion/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリの構文解析](../../../../libraries/std/parse/reference.md)
- [パターンの言語仕様](../../../../spec/values/patterns.md)
