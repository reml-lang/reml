# 仕様書から取り出した作例

[作例の索引](manifest.json) の `id` は旧章とファイル名、`path` は実際の入力です。[共通作例の対応表](shared.json) で同じ入力を使う場合は、一度の実行で複数の ID を確認できます。出典の状態と現在の試験の目的は別々に記録しています。

- `current_source_matched` は現行の本文に一致する例です。部分一致を含みます。
- `promoted_test_fixture` は独立した試験入力です。`test_owners` に実際に参照している試験を記録します。
- `historical_snapshot` は旧文書から受け継いだ例です。現行の規則に使えるかどうかは別途確認します。

旧版 451 ID のうち互換表記を含む 316 ID は[互換性試験](../../compatibility/README.md)の 315 ファイル、残りの 135 ID は[フロントエンドの構文回帰試験](../../../compiler/frontend/tests/regression/documents/)の 134 ファイルに対応します。すべての入力を検査で使うため、保管だけにしたファイルはありません。現在の本文に一致する 59 ID と独立した試験の 84 ID を合わせ、索引には 594 ID と実体 591 ファイルがあります。

```sh
node dev/scripts/examples_audit/docs_examples.mjs --check
node dev/scripts/examples_audit/document_cases.mjs
```

最初の検査では本文と試験の参照、入力のハッシュ、ID の共有を照合します。次の検査では互換性と構文の回帰を別に確認します。索引を更新する場合は最初のコマンドから `--check` を外して実行し、差分を確認してください。この操作では試験の期待値を変更しません。
