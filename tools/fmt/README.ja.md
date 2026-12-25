# コードの整形

[English](README.md)

`reml fmt` と [LSP の文書整形](../lsp/src/server/formatting.rs)は[同じ整形処理](src/lib.rs)を使います。[CLI](src/cli.rs) はファイルと標準入力を受け付け、変更の有無の検査や JSON 形式の報告にも対応します。

整形の前後で[同じ解析処理](../../compiler/syntax/src/analysis.rs)を使い、コードの意味が保たれているかを検査します。

## 動作確認

リポジトリのルートで、整形の単体試験と標準入力からの実行を試せます。

```sh
cargo xtask test tools/fmt
printf 'fn answer() = 42\n' | cargo run --locked --manifest-path tools/fmt/Cargo.toml --bin reml-fmt -- --stdin
```

CLI の終了コードと標準出力、LSP が置き換える範囲は個別に検査します。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test command_line formatter_cli_contract::
cargo test --locked --manifest-path tools/lsp/Cargo.toml --test lsp_formatting
```
