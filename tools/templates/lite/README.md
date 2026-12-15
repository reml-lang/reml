# Lite テンプレート回帰サンプル

学習・試作用の小さな設定パーサーです。

```sh
reml new demo --template lite
cd demo
reml run --engine mir .
```

組み込みの入力 `config { port = 8080 }` を解析し、`port=8080` を表示します。パーサーは入力を末尾まで検査し、文字列と整数を受理します。

## テスト

`reml.toml` の `[build].entry` を `src/dsl_test.reml` に変更して同じコマンドを実行します。表形式テストは有効な設定、値を欠いた設定、閉じ括弧の後ろに余分な入力がある設定を照合します。スナップショットは `snapshots/lite-config.snap` を使います。両方が通ると `table:ok`、`snapshot:ok` の2行を表示します。
