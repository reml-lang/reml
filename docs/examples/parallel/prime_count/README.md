# 試し割りで素数を数える

10,000 未満の整数を区間に分け、`Par.generate` で各区間の素数の個数を求めます。最後に区間ごとの個数を合計します。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir --mir-max-steps 5000000 docs/examples/parallel/prime_count/main.reml
reml run --engine aot --env REML_PARALLEL_WORKERS=4 docs/examples/parallel/prime_count/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する例

- [区間エラトステネスの篩](../segmented_sieve/README.md)
