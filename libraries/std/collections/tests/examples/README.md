# Core Collections サンプル

[usage.reml](usage.reml) では、不変の設定を `List` と `Map` で扱い、作業中の履歴を `Buffer` に格納します。履歴が揃ったら `freeze` で `List` として取得します。二か所から同じカウンターを観測するときは `Slot.share` でハンドルを共有します。

```sh
reml run --engine mir libraries/std/collections/tests/examples/usage.reml
```

[可変格納の標準 API](../../reference.md#20-slot-と-buffer-の試験提供)
