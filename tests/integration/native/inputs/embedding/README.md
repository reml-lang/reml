# native embedding contract fixture

このディレクトリでは `reml_embed.h` の C 呼び出し契約を検証します。C source と expected stdout が正本であり、コンパイル済み executable は追跡しません。

## 実行

```bash
tests/integration/native/inputs/embedding/build_and_run.sh
```

スクリプトは `runtime` の `cdylib` をビルドし、一時ディレクトリに次の3プログラムを生成して実行します。`CARGO_TARGET_DIR` を設定した場合は、その下の `debug/` をリンクと起動の両方に使います。

- `basic.c`: context作成、module load、entrypoint実行、破棄
- `abi_mismatch.c`: ABI version不一致
- `unsupported_target.c`: テスト用環境変数によるunsupported target

出力は同名の `*.expected.stdout` と比較します。一時executableは終了時に削除されます。Cargo build後のrepository artifact整理は、リポジトリrootから次を実行してください。

```bash
cargo xtask clean-artifacts --dry-run
cargo xtask clean-artifacts
```
