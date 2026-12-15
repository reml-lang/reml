# 区間エラトステネスの篩

まず100未満の奇素数を不変の `List<int>` にまとめます。そのリストを共有しながら `Par.reduce_range` で奇数の範囲を分割し、各区間の合成数を64ビットの整数に記録します。最後に区間ごとの素数の個数を足し合わせます。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine aot --env REML_PARALLEL_WORKERS=4 docs/examples/parallel/segmented_sieve/main.reml
reml run --engine mir --timeout-ms 90000 docs/examples/parallel/segmented_sieve/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 他の言語との比較

- [C++](compare/sieve.cpp) — アトミックな添字と `std::async` で区間を配る
- [Go](compare/sieve.go) — チャネルで区間を配る
- [Julia](compare/sieve.jl) — `Threads.@threads` で区間を走査する
- [Python](compare/sieve.py) — `ProcessPoolExecutor.map` で区間を処理する
- [Rust](compare/sieve.rs) — スコープ付きスレッドで基底素数を借用する

[並列処理の標準ライブラリ仕様](../../../../libraries/std/concurrency/reference.md)
