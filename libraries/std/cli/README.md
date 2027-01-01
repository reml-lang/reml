# std.cli の引数解析

コマンドライン引数を型付きの値に変換するデコーダを扱う。環境変数と端末は [std.os](../os/README.md)、子プロセスは [std.os](../os/README.md) にある。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/cli.json) · [引数列の照合](../../../compiler/contracts/src/cli_decoder.rs) · [ABI](../../../runtime/src/cli_abi.rs) · [例](../../../tests/examples/practical/std_system_flags/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_standard typeck_std_system_flags_bindings::
```
