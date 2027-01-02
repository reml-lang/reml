# 実行プロファイル

各プロファイルの `reml-profile-*.json` は、権限、対象環境、上限、ABI と実装の所在を定める入力である。パッケージを解決してから有効化する。操作を宣言しても、OS やブラウザーへのアクセス権は付与しない。

| 分野 | 契約・実装・試験 |
| --- | --- |
| 音声 | [音声](audio/README.md) |
| 実行環境 | [ホスト](host/README.md)、[プラットフォーム](platform/README.md)、[パッケージ](package/README.md) |
| 通信 | [サービス](service/README.md)、[Web](web/README.md) |

各プロファイルの実体と解放処理は個別の `src/` に置く。GPU、画像、GUI は標準ライブラリの [`std.gpu`](../../libraries/std/gpu/README.md)、[`std.image`](../../libraries/std/image/README.md)、[`std.gui`](../../libraries/std/gui/README.md) に移した。

<a name="artifact-identity"></a>

## パッケージの照合

プロファイルの名前を使うには、対応するパッケージをロックで解決する。フロントエンドは、解決したパッケージの識別情報、対応する版、チェックサム、成果物の SHA-256、ABI の名前を確かめた後に、型と関数を登録する。合わなければ、パッケージ名、期待した条件、実際の値を診断に書く。

公開するときは `reml_frontend --emit-trait-artifact` の `--package-identity` に、識別情報と `runtime_profile` を渡す。例えば、音声の仮想の機器を選ぶ場合は `{"abi_variant":"reml-profile-audio-0.1-v1","provider":"conformance"}` とする。ロックには、この宣言を含む成果物の SHA-256 を書く。別のプロファイルや仮想の提供元に黙って切り替えることはない。

## 機器を使わない確認

[定義元の試験](../../compiler/contracts/tests/jit_runtime_symbol_providers.rs)は権限の既定値、公開操作と ABI 経路の一対一対応、シンボルと実装ディレクトリを照合する。各プロファイルの型検査、計算と所有権の単体試験も個別に実行できる。音声には [専用の準備](audio/README.md)がある。

```sh
cargo test --locked -p reml_contracts --test jit_runtime_symbol_providers
cargo test --locked --manifest-path runtime/Cargo.toml --test api abi_symbol_contract::
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- profile_service::
```

パッケージの整合性試験は、[公開 CLI](../../tools/reml/) の実行ファイルを `REML_PACKAGE_RESOLUTION_CLI` に絶対パスで指定し、`cargo test --locked --manifest-path runtime/Cargo.toml --lib -- profile_package::cli_parity:: --ignored` で実行する。

## 実機を使う確認

環境が一致する試験だけを選ぶ。macOS arm64 の Metal デバイスでは [実機向けの計算試験](../../libraries/std/gpu/src/metal.rs)を明示して実行する。ウィンドウを開く試験の手順は [`std.gui`](../../libraries/std/gui/README.md) にある。

```sh
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- std_gpu:: --ignored
```

該当試験が未登録・省略された場合は実機の成功に数えない。対象 OS、機器、権限、結果を記録し、機器なしの結果と分けて扱う。
