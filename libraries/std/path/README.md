# std.path のパス操作

文字列の比較、パス展開、ルート制約を照合する。実ファイルの操作は [I/O](../io/README.md)も確認する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/path.json) · [実装](src/) · [ABI](../../../runtime/src/stdlib/path/abi.rs) · [例](../../../tests/examples/practical/std_path/) · [型検査](../../../compiler/frontend/tests/typeck_p30_ordinary_path_forwarders.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p30_ordinary_path_forwarders::
```
