# std.platform の資源の提供元

提供元を実行プロファイルで選ぶ資源を扱う。宣言、権限、実装は [実行プロファイル](../../../runtime/profiles/platform/README.md)にある。環境変数、プロセス、シグナル、メモリの操作は [std.os](../os/README.md) にある。

[利用者向けの契約](reference.md) · [型検査](../../../compiler/frontend/tests/typeck_p50_profile_platform_boundaries.rs) · [適合例と期待値](tests/) · [採用した判断](decisions/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples example_sources::
```
