# std.net のネットワーク

アドレス、ソケット、HTTP の公開操作を宣言する。接続と待ち受けには、起動時の[権限](reference.md#4-効果タグと-capability)が要る。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/net.json) · [HTTP の実装](../../../runtime/src/net_http_abi.rs) · [ソケットの実装](../../../runtime/src/net_socket_abi.rs) · [ABI](../../../runtime/src/stdlib/net/abi.rs) · [例](../../../tests/examples/practical/std_net/) · [型検査](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p13_net_types::
cargo test --locked --manifest-path runtime/Cargo.toml --lib net_socket_abi::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_net_sockets
```
