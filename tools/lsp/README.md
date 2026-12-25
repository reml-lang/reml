# Reml language server

[日本語](README.ja.md)

Configure [your editor](../../docs/guides/lsp/lsp-integration.md) to start `reml lsp --stdio`. Rust applications can use `reml_lsp` directly. The server shares [source analysis](../../compiler/syntax/src/analysis.rs) with the CLI and formatter.

| Area | References |
| --- | --- |
| JSON-RPC and sessions | [Frames](src/frame.rs), [responses](src/protocol.rs), [document state](src/session.rs) |
| Diagnostics, definitions, completion, and rename | [Request handling](src/server.rs), [project sources](src/server/project.rs) |
| Standard API information | [Completion and hover](src/server/standard_api.rs), [checking signatures against declarations](../../libraries/std/parse/README.md), [comparing candidates and allocations](tests/public_protocol.rs) |
| Formatting | [LSP edit ranges](src/server/formatting.rs), [shared formatter](../fmt/README.md) |
| Defaults | [Configuration file](config/default.json), [loader](../../compiler/frontend/src/bin/reml_frontend/lsp_settings.rs) |

## Run and test

When you start the server on its own, it waits for requests on standard input.

```sh
cargo run --locked --manifest-path tools/lsp/Cargo.toml --bin reml-lsp
```

Run the full suite or focus on document loading and transport.

```sh
cargo xtask test tools/lsp
cargo test --locked --manifest-path tools/lsp/Cargo.toml --test public_protocol --test lsp_dispatch_documents
```

If the suite runs slowly, optimize the test build with `CARGO_PROFILE_TEST_OPT_LEVEL=1 cargo xtask test tools/lsp`.

[Client compatibility tests](tests/client_compat/README.md) use JSON samples. To compare CLI and LSP diagnostics, set `# lsp-fixture:` to the comparison file in each case and pass the case list as the third argument to the [diff script](tests/client_compat/scripts/report-fixture-diff.mjs).
