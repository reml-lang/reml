# std.net のネットワーク

アドレス、ソケット、HTTP の公開操作を宣言する。実行権限は [ネットワークプロファイル](../../../runtime/profiles/net/README.md)で確認する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/net.json) · [実装](../../../runtime/src/net_http_abi.rs) · [ABI](../../../runtime/src/stdlib/net/abi.rs) · [例](../../../tests/examples/practical/std_net/) · [型検査](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p13_net_types::
```
