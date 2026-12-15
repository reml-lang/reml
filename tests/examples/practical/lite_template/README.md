# Lite テンプレート回帰サンプル

学習・試作用の小さな設定パーサーです。入力の全体を解析し、整数と文字列の設定項目を入力順に表示します。

## 実行

このディレクトリで `reml run --engine mir .` または `reml run --engine aot .` を実行すると、組み込みの入力から `port=8080` を表示します。表形式テストとスナップショットを実行するには、作業用コピーの `[build].entry` を `src/dsl_test.reml` に変更します。結果は `table:ok` と `snapshot:ok` です。

## ファイル入力

作業用コピーで `templates/main_io.reml` を `src/main_io.reml` にコピーし、`[build].entry` を `src/main_io.reml` に変えます。`reml run --engine aot --capability filesystem .` は、カレントディレクトリの `templates/sample.input` を上限64 KiBで読み、設定項目を3行表示します。`sample.invalid` の内容を同じ入力ファイルに渡すと、`parse:error` を表示して終了コード2を返します。
