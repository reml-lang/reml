# ランタイムの検査と生成

## Capability 一覧

[ランタイム](../../runtime/README.md) の [reml_capability](../../runtime/src/bin/reml_capability.rs) を使います。リポジトリ直下で次のコマンドを実行すると、登録済みの Capability を JSON に保存し、Markdown 表を標準出力に表示します。

```sh
python3 dev/runtime/capability_list.py
```

既定の実行ファイルは `runtime/target/debug/reml_capability` です。他のビルドを確認する場合は `--cli` で実行ファイルを指定します。既定の保存先は `reports/build-artifacts/runtime-capabilities/capability_list-<日付>.json` で、`--json-output` で変更できます。

文書の表を書き換える場合は `--spec` または `--readme` にその文書のパスを渡します。両方の指定もできます。[表の生成処理](capabilities/generate_md.py) は `<!-- capability-table:start -->` と `<!-- capability-table:end -->` の間だけを書き換えます。履歴は `--log` で指定した場合に追記します。

## 関連する検査

- [Capability の検査](validate-runtime-capabilities.sh) と [既定の構成](capabilities/default.json)
- [監査データのスキーマ](audit-schema.json)
- [C API の宣言生成](generate-runtime-ffi-bindings.sh) と [FFI の照合手順](../../runtime/ffi/README.md)
