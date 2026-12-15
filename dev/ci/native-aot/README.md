# ネイティブ AOT の検証

[検証器](verify-macos.py) は公開 CLI の `build` と `run` で、[コード生成とリンカの組み合わせ](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)、実行結果、C ABI を照合する。ファイル名は初期の実行環境に由来し、Linux と Windows でも同じものを使う。`check-*.c` は検証器と一緒に置く。移譲の試験は [所有戻り値の入力](check-extern-owned.c) も読み込む。

## Linux と Intel Mac

[手動ワークフロー](../../../.github/workflows/native-aot.yml) の各ジョブに従って依存ツールを用意する。リポジトリのルートで、空き容量を確認した作業ディレクトリの絶対パスを `REML_NATIVE_AOT_RUN` に設定する。Linux では QBE 1.3 のアーカイブをその直下に置く。準備スクリプトはビルド先とツールの版を `logs/build-placement.log` に、固定したファイルのハッシュを `logs/tools.sha256` に残す。

| ホスト | 準備スクリプトと引数 | 検証器の引数 |
| --- | --- | --- |
| GNU/Linux x86-64 | [build-linux-native-aot-tools.sh](build-linux-native-aot-tools.sh) に実行先とアーカイブのパスを渡す | `--linux-x86-64-only` |
| GNU/Linux arm64 | 同上 | `--linux-arm64-only` |
| macOS x86-64 | [build-macos-x86-64-tools.sh](build-macos-x86-64-tools.sh) に実行先を渡す | `--macos-x86-64-only` |

Linux x86-64 の実行例

```bash
bash dev/ci/native-aot/build-linux-native-aot-tools.sh \
  "$REML_NATIVE_AOT_RUN" "$REML_NATIVE_AOT_RUN/qbe-1.3.tar.xz"
source "$REML_NATIVE_AOT_RUN/verify.env.sh"
python3 dev/ci/native-aot/verify-macos.py --linux-x86-64-only
```

検証器は `TMPDIR` 内の新しい作業先を表示する。Linux は `elf-matrix.tsv`、Intel Mac は `macho-matrix.tsv` に実行ファイルとキャッシュの比較を記録する。

## Windows x64

[Windows の手動検査](../../../.github/workflows/native-aot.yml) は [配布物](../../toolchains/package-windows-compiler.ps1) を使う。作業ディレクトリを切り替える前に検証器の絶対パスを取得する。試験ごとに未作成のディレクトリを `REML_VERIFY_WORK_DIR` に指定する。

1. `--windows-x86-64-package-smoke` で配布物の例を実行し、`--windows-x86-64-only` で PE と C ABI を照合する。後者の出力には `pe-matrix.tsv` と `pe-replay.json` が含まれる。
2. 別ジョブで復元した配布物を検査する。`--windows-x86-64-package-smoke` に初回の例の結果ディレクトリを、`--windows-x86-64-replay` に PE の検証結果ディレクトリを渡す。

## macOS arm64

[コンパイラの手順](../../../compiler/README.md) で用意した CLI、フロントエンド、バックエンド、C と Rust のランタイム、LLVM、QBE、LLD、mold を使う。リポジトリのルートから実行する。次の例は C のスカラー呼び出しだけを対象とする。

```bash
python3 dev/ci/native-aot/verify-macos.py --extern-c-scalars-only
```

ツールの実体は `REML_TEST_CLI`、`REML_FRONTEND`、`REML_BACKEND` で指定できる。C の対照試験には `REML_RUNTIME_PATH` に C ランタイムのアーカイブ、`REML_RUST_RUNTIME_PATH` に Rust ランタイムのアーカイブをそれぞれ絶対パスで指定する。

## C の同期コールバック

[同期コールバックの契約](../../../libraries/std/interop/reference.md#64-callback-と-trampoline) に従い、`bind_fn_ptr` に失敗時の代替値を渡す。コールバック中に `panic` が発生すると C 関数の呼び出しが `Err` を返す。ハンドルの解放結果は別に検査する。

QBE と Cranelift の[共通処理](../../../compiler/execution/src/native_aot/scalar/callback.rs)は、`fn_sig` の引数型一覧に現行 MIR の `List<FfiType>` と旧形式の配列を受け付ける。要素の型と入れ物の判定は以下の単体試験で確認できる。macOS arm64 では続けて C からの実際の呼び出し、異常終了時の後始末と解放後の借用拒否を検査できる。

```bash
cargo test --locked --manifest-path compiler/execution/Cargo.toml --lib native_aot::scalar::callback::tests
python3 dev/ci/native-aot/verify-macos.py --extern-c-callback-only
```
