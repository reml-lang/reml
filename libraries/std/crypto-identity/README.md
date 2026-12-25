# std.random / std.crypto / std.identity の乱数・暗号・識別子

std.random、std.crypto、std.identity の生成・変換に使う権限と失敗時の扱いを照合する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/random-crypto-identity.json) · [実装](../../../runtime/src/crypto_digest.rs) · [ABI](../../../runtime/src/stdlib/random_crypto_identity/abi.rs) · [例](../../../tests/examples/runtime_smoke/authoring-random-crypto-identity-first-smoke.reml) · [型検査](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_p50_random_crypto_identity_third::
```
