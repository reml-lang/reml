# 結果を返すスレッドとロック

クロージャを別のスレッドで動かし、結果を受け取ります。8本のスレッドが同じ合計に加算し、比較交換と OS の待機で作ったロックで守ります。C のコードは使いません。

## コード

[main.reml](main.reml)

- `start` は、クロージャを `hold` で番地に変えて `pthread_create` に渡します。スレッドの入口は `take_held` で取り戻して1回だけ呼びます。
- `acquire` は、ロックが空いていれば比較交換だけで取ります。使用中なら OS に頼んで眠ります。

普段のプログラムでは、`spawn` と [`std.concurrency.sync`](../../../../libraries/std/concurrency/reference.md) を使ってください。

## 実行する

macOS 14.4 以降の Apple Silicon で、リポジトリの最上位から実行します。

```bash
reml run --engine aot --capability ffi --capability native docs/examples/interop/worker_threads/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する資料

- [クロージャを C に渡す](../../../guides/ffi/ffi-build-integration-guide.md#クロージャを-c-に渡す)
- [C の領域のアトミック操作](../../../../spec/boundaries/native-interop.md#c-の領域のアトミック操作)
