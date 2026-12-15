# マンデルブロ集合を描く

`Par.generate` で画像の各行を生成し、行番号順に表示します。各行は `Text.generate` で作り、各点の値が発散したかどうかを空白または `#` で表します。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/parallel/mandelbrot/main.reml
reml run --engine aot --env REML_PARALLEL_WORKERS=4 docs/examples/parallel/mandelbrot/main.reml
```

## 出力

[expected.stdout](expected.stdout)

[並列処理の標準ライブラリ仕様](../../../../libraries/std/concurrency/reference.md)
