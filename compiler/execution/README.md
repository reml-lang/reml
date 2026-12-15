# 実行エンジン

[ドライバー](../driver/README.md)が選択した実行方式に従い、AOT、LLVM JIT、型付き MIR、Core Wasm、WASI の実行を制御します。[公開 CLI とデバッガ](../../tools/reml/README.md)は別パッケージです。エンジンからコマンド本体への依存はありません。

## 内部構成

- [各エンジン](src/engines/) が生成物の準備、起動、実行結果の取得を担当します。WIT と Core Wasm の変換は [Wasm バックエンド](../backend/wasm/src/lib.rs) に渡します。
- [ライブラリの入口](src/lib.rs) はタイムアウト、シグナル、出力上限を管理し、共通形式で結果を返します。
- [プロジェクト](src/project.rs)、[キャッシュ](src/cache.rs)、[ツールチェーン](src/toolchain.rs) は複数の実行方式と CLI が共有します。
- [ビルドスクリプト](build.rs) は ORC ブリッジをコンパイルします。最終リンクで必要な引数は Cargo の依存メタデータから [CLI のビルド](../../tools/reml/build.rs) に渡します。

## ビルドと検証

リポジトリルートから実行します。

```bash
cargo build --manifest-path tools/reml/Cargo.toml --bin reml
cargo test --manifest-path compiler/execution/Cargo.toml
cargo fmt --manifest-path compiler/execution/Cargo.toml -- --check
cargo clippy --manifest-path compiler/execution/Cargo.toml --all-targets -- -D warnings
```

LLVM ORCを含むbuildには`--features orc-jit`とLLVM 19 toolchainが必要です。利用可能なengineはbuild後に次で確認できます。

```bash
tools/reml/target/debug/reml engine inspect --output json
```

## Sourceの実行

source fileを実行する場合:

```bash
tools/reml/target/debug/reml run --engine mir tests/examples/execution/scalar_zero.reml
```

短い単一source unitは`-c`または同義の`--code`で直接実行できます。

```bash
tools/reml/target/debug/reml run --engine mir -c 'fn main() -> Int { 0 }'
tools/reml/target/debug/reml run --engine aot --code 'fn main() -> Int { 0 }'
tools/reml/target/debug/reml run --engine mir -c 'fn main() -> Int { 0 }' -- arg1 -c
```

入力はsource path、`-c`、`--code`のうち一つだけを指定します。`--`以降の値はprogram argumentsであり、そこに現れる`-c`はCLI optionとして再解釈されません。

inline sourceもfile inputと同じfrontend、typed MIR、engine、Capability、outcome契約を通ります。公開identityは`<command-line>`、content identityは受理したUTF-8 bytesのSHA-256です。inline sourceはprocess引数とshell historyに残り得るため、シークレットを含めないでください。長いsource、複数module、package依存を持つprogramにはfileまたはprojectを使います。

## 正準ドキュメント

- [Public `reml` current guide](../../docs/guides/tooling/reml-cli-current.ja.md#sourceの実行)
- [実行モード仕様](reference/execution-modes.md#21-source入力)
- [package / CLI仕様](../../tools/reml/reference/package-manager-cli.md#311-reml-run--reml-engine--reml-cache)
- [インライン入力の回帰試験](../../tools/reml/tests/reml_cli_shell.rs) では、入力の排他制御と準備後に失敗したときの一時ファイルの整理を確認します。実行例は `reml run --engine mir -c 'fn main() -> int { 0 }'` です。
- [実行engine samples](../../tests/examples/execution/README.md)
