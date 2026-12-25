# std.system の実行環境と監査

実行状態、構成、フラグ、監査の宣言を扱う。プロセスやシグナルの権限は [実行プロファイル](../../../runtime/profiles/system/README.md)に従う。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/system.json) · [実装](../../../runtime/src/system/) · [ABI](../../../runtime/src/stdlib/system/abi.rs) · [例](../../../tests/examples/practical/std_system_audit/) · [型検査](../../../compiler/frontend/tests/std_system_audit_practical_samples.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_system_audit_practical_samples::
```
