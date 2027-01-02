# std.os の OS の操作

環境変数、端末、子プロセス、シグナル、メモリの操作を扱う。引数の解析は [std.cli](../cli/README.md)にある。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/os.json) · [環境変数の ABI](../../../runtime/src/system_env_abi.rs) · [端末の ABI](../../../runtime/src/system_terminal_abi.rs) · [プロセスの ABI](../../../runtime/src/system_process_abi.rs) · [実装](../../../runtime/src/system/) · [例](../../../tests/examples/runtime_smoke/) · [適合例と期待値](tests/) · [採用した判断](decisions/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples example_sources::
cargo test --locked --manifest-path runtime/Cargo.toml --lib system_process_abi::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_os_signal
```
