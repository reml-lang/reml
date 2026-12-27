# Reml

[English](home.md)

Reml（Readable & Expressive Meta Language）は、式を中心にプログラムを組み立てる、静的型付きの汎用プログラミング言語です。型の多くは推論され、入出力などの作用やリソースの所有権もコンパイル時に検査されます。標準ライブラリには、ファイル、通信、並列処理に加え、独自の文法を読み取るための構文解析の機能があります。

[はじめる](getting-started.ja.md) · [言語仕様を読む](../../spec/README.ja.md)

## コード例

標準ライブラリの `std.parse` を使って、文章や設定、入れ子になったデータを読み取ります。

### テンプレート

`{{user}}` のような差し込み箇所と地の文を別々のパーサーで読み、名前に対応する値を埋め込みます。

[テンプレートの差し込み](../examples/parsing/template_expansion/main.reml)

[出力](../examples/parsing/template_expansion/expected.stdout)

[この例の解説と実行方法](../examples/parsing/template_expansion/README.ja.md)

### エラー表示

`名前 = 整数` の形式で設定を読みます。形式に合わない行には、どこで何を期待していたかを表示します。

[解析エラーを伝える](../examples/parsing/error_messages/main.reml)

[出力](../examples/parsing/error_messages/expected.stdout)

[この例の解説と実行方法](../examples/parsing/error_messages/README.ja.md)

### 入れ子の配列

`recursive` で配列の中の配列を読み取り、入れ子の深さを求めます。

[入れ子の配列を読む](../examples/parsing/nested_arrays/main.reml)

[出力](../examples/parsing/nested_arrays/expected.stdout)

[この例の解説と実行方法](../examples/parsing/nested_arrays/README.ja.md)

## 特徴

### パーサーを値として組み立てる

小さなパーサーを組み合わせて、独自の文法を読み取ります。 [`std.parse` の契約](../../libraries/std/parse/reference.md)

### 関数の効果を調べる

入出力など、関数が外部に及ぼす作用を効果として追跡します。 [効果と Capability](../../spec/control/effects.md)

### 型を推論する

式の使い方から型を推論できる場合は、型注釈を省けます。 [型推論](../../spec/values/type-inference.md)

## 次に読む

- [コード例](../examples/README.ja.md) — 目的ごとの例を読んで動かす
- [書籍](../books/README.md) — 『Remlプログラミング』と『Reml コンパイラ・ソースコード完全解説』を読む
- [現在の状況](status.ja.md) — 使える範囲を確認する
- [参照資料](../reference/README.ja.md) — 標準ライブラリと実行環境を調べる
