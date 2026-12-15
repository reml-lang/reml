# 解析エラーを伝える

[English](README.md)

`width = 80` のような設定を一行ずつ読み、書式が違う行に行番号と理由を添えます。たとえば `height 24` では、`24` の前に `=` が必要です。

`parse_all` が失敗すると、結果の `value` は `None` になります。`diagnostics_first_message` で最初の診断を取り出し、次の行の解析に進みます。

## コード

[main.reml](main.reml)

## 実行する

[はじめる](../../../site/getting-started.ja.md)で `reml` を用意し、リポジトリのルートで実行します。

```bash
reml run --engine mir docs/examples/parsing/error_messages/main.reml
```

## 出力

[expected.stdout](expected.stdout)

診断の文面と位置の表し方は、実行エンジンによって異なります。上の出力は `mir` のものです。`at 7..8` は、行の先頭から数えた UTF-8 バイトの範囲です。

## 関連する文書

- [標準ライブラリの構文解析](../../../../libraries/std/parse/reference.md)
