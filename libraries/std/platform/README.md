# std.platform のプラットフォーム連携

プラットフォーム別の情報と操作を宣言する。権限の委譲は [実行プロファイル](../../../runtime/profiles/platform/README.md)で扱う。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/platform.json) · [実装](../../../runtime/src/platform/) · [ABI](../../../runtime/src/stdlib/platform/abi.rs) · [例](../../../tests/examples/practical/std_platform_system_env/) · [型検査](../../../compiler/frontend/tests/std_platform_system_env_practical_samples.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_platform_system_env_practical_samples::
```
