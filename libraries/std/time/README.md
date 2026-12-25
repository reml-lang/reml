# std.time の時刻と時間

時刻の計算と書式処理を実装する。レコードの所有権と変換は [ランタイム](../../../runtime/src/stdlib/time/)で扱う。ロケール表は [CSV](time-format-locale-map.csv) から [更新ツール](../../../dev/maintenance/update_time_locale_table.py)で生成する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/time.json) · [実装](src/) · [ABI](../../../runtime/src/stdlib/time/abi.rs) · [例](../../../tests/examples/runtime_smoke/authoring-time-duration-lifecycle-smoke.reml) · [型検査](../../../compiler/frontend/tests/typeck_p30_ordinary_time_boundary.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p30_ordinary_time_boundary::
```
