# 実行プロファイル

各プロファイルの `reml-profile-*.json` は、権限、対象環境、上限、ABI と実装の所在を定める入力である。パッケージを解決してから有効化する。操作を宣言しても、OS やブラウザーへのアクセス権は付与しない。

| 分野 | 契約・実装・試験 |
| --- | --- |
| 描画・音声 | [GPU](gpu/README.md)、[GUI](gui/README.md)、[画像](media/README.md)、[音声](audio/README.md) |
| 実行環境 | [ホスト](host/README.md)、[プラットフォーム](platform/README.md)、[シグナル](system/README.md)、[パッケージ](package/README.md) |
| 通信 | [ネットワーク](net/README.md)、[サービス](service/README.md)、[Web](web/README.md) |

[描画系の型と経路](gpu-gui/api/catalog.rs)と[描画実装の選択](gpu-gui/src/mod.rs)は GPU、GUI、画像が共有する。[権限状態](shared/src/mod.rs)はホストとプラットフォームが共有する。各プロファイルの実体と解放処理は個別の `src/` に置く。

## 機器を使わない確認

[定義元の試験](../../compiler/contracts/tests/jit_runtime_symbol_providers.rs)は権限の既定値、公開操作と ABI 経路の一対一対応、シンボルと実装ディレクトリを照合する。各プロファイルの型検査、計算と所有権の単体試験も個別に実行できる。音声には [専用の準備](audio/README.md)がある。

```sh
cargo test --locked -p reml_contracts --test jit_runtime_symbol_providers
cargo test --locked --manifest-path runtime/Cargo.toml --test api abi_symbol_contract::
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- profile_gpu:: profile_gui:: profile_media:: profile_service::
```

パッケージの整合性試験は、[公開 CLI](../../tools/reml/) の実行ファイルを `REML_PACKAGE_RESOLUTION_CLI` に絶対パスで指定し、`cargo test --locked --manifest-path runtime/Cargo.toml --lib -- profile_package::cli_parity:: --ignored` で実行する。

## 実機を使う確認

環境が一致する試験だけを選ぶ。macOS arm64 の Metal デバイスでは [実機向けの計算試験](gpu/src/metal.rs)を明示して実行する。ウィンドウを開く [GUI イベントの試験](../tests/gui_events.rs)には [描画のビルド構成](../../libraries/native/README.md)が必要になる。

```sh
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- profile_gpu:: --ignored
REML_TEST_GUI_EVENTS=1 cargo test --locked --manifest-path runtime/Cargo.toml --test gui_events
```

該当試験が未登録・省略された場合は実機の成功に数えない。対象 OS、機器、権限、結果を記録し、機器なしの結果と分けて扱う。
