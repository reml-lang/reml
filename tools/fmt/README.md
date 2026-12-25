# Formatting Reml code

[日本語](README.ja.md)

`reml fmt` and [LSP document formatting](../lsp/src/server/formatting.rs) share the [formatter](src/lib.rs). The [CLI](src/cli.rs) accepts files or standard input and supports checking for changes and reporting results in JSON.

The formatter runs the [same analysis](../../compiler/syntax/src/analysis.rs) before and after formatting to check that the code retains its meaning.

## Try the formatter

Run the unit tests and format input from stdin at the repository root.

```sh
cargo xtask test tools/fmt
printf 'fn answer() = 42\n' | cargo run --locked --manifest-path tools/fmt/Cargo.toml --bin reml-fmt -- --stdin
```

Separate tests check the CLI exit status and standard output and the range of text replaced by the language server.

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test command_line formatter_cli_contract::
cargo test --locked --manifest-path tools/lsp/Cargo.toml --test lsp_formatting
```
