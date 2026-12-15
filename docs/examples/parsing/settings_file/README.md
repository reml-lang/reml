# 設定ファイルを読む

コメントと三種類の値を持つ設定を読み取る。

## この例で分かること

- 空白と `//` コメントを読み飛ばすパーサーを作り、各部分で共有する
- `or` で文字列、整数、真偽値を選び、直和型にする
- `then` と `many` で `キー = 値` の並びを読む
- `map` の中ではバリアントの型が決まらないので、戻り値の型を書いた関数を渡す

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/parsing/settings_file/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [標準ライブラリ: 構文解析](../../../../libraries/std/parse/reference.md)
- [言語仕様: パターン](../../../../spec/values/patterns.md)
