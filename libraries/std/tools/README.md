# std.tools の言語開発ツール

LSP、構文木、ツール向けの試験 API を宣言する。サーバーそのものは [LSP](../../../tools/lsp/README.md)で開発する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/tools.json) · [実装](../../../runtime/src/lsp/) · [ABI](../../../runtime/src/stdlib/tools/abi.rs) · [例](../../../tests/examples/practical/std_tools_lsp/) · [型検査](../../../compiler/frontend/tests/std_tools_lsp_practical_samples.rs) · [構文の例](../../../tests/examples/practical/std_tools_syntax/) · [試験の例](../../../tests/examples/practical/std_tools_test/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test standard_samples std_tools_lsp_practical_samples::
```
