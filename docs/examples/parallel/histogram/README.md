# ヒストグラムを集計する

画素の配列を `Par.reduce_chunks` で区間に分けます。各区間の頻度を固定長配列で数え、画素値ごとに足し合わせます。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/parallel/histogram/main.reml
reml run --engine aot --env REML_PARALLEL_WORKERS=4 docs/examples/parallel/histogram/main.reml
```

## 出力

[expected.stdout](expected.stdout)

[並列処理の標準ライブラリ仕様](../../../../libraries/std/concurrency/reference.md)
