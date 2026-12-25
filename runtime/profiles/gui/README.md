# profile.gui の実行プロファイル

ウィンドウ、入力、描画、イベントループを扱う。

[利用者向けの契約](../gpu-gui/reference.md) · [宣言](../gpu-gui/api/catalog.rs) · [権限と ABI](reml-profile-gui.json) · [実装](src/mod.rs) · [型検査](../../../compiler/frontend/tests/typeck_p50_profile_gpu_gui_boundaries.rs)

[検査の選び方](../README.md)に従い、まず機器を使わずに公開する型と権限を確認する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_profile_gpu_gui_boundaries::
```
