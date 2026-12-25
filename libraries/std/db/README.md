# std.db のデータベース

スキーマ移行の標準操作と公式パッケージが提供する実行機能を区別する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/db.json) · [実装](../../../runtime/src/official_db.rs) · [ABI](../../../runtime/src/stdlib/db/abi.rs) · [例](../../../tests/examples/practical/std_db_migration/) · [型検査](../../../compiler/frontend/tests/std_db_migration_practical_samples.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_db_migration_practical_samples::
```
