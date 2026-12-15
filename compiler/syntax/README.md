# Parsing and IDE indexing

[日本語](README.ja.md)

The [analysis entry point](src/analysis.rs) takes source text, runs the [lexer](src/lexer/mod.rs) and [parser](src/parser/mod.rs), and returns a [syntax tree](src/parser/ast.rs) and [diagnostics](src/diagnostic/mod.rs). Batch and [streaming input](src/streaming/mod.rs) follow the same rules. The parser shares [text and position handling](../text-core/README.md) with the runtime.

The IDE uses the [index](src/index.rs) to find declaration names and locations across documents. The [index adapter and comparison tests](src/parser/index_adapter.rs) check the index against the syntax tree. The [language server](../../tools/lsp/README.md) manages open documents and UTF-16 positions. [Semantic analysis](../analysis/README.md) handles name resolution and type checking.

## Tests

Run the first command for the full syntax suite or the second to focus on the index.

```sh
cargo test --locked -p reml_syntax
cargo test --locked -p reml_syntax -- parser::index_adapter
cargo xtask structure-check
```

`structure-check` follows normal and build dependencies. It fails on direct or indirect dependencies on the full runtime, interpreter, LLVM, semantic analysis, or tools.
