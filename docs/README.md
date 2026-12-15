# Reml documentation

[日本語](README.ja.md)

[Overview and design goals (Japanese)](overview/README.md) · [English overview](overview/en/README.md) · [Current status](site/status.md)

## Using Reml

- [Getting started](site/getting-started.md) walks you through building `reml` and running your first program.
- [Examples](examples/README.md) show source code alongside its output.
- [Guides](guides/README.md) cover the CLI, editor setup, and external libraries.
- The [books](books/README.md) introduce [programming in Reml](books/programming/README.md) and [compiler implementation](books/compiler/README.md) step by step. You can also run the [book examples](books/programming/examples/README.md).

## Language rules and APIs

| Topic | Reference |
| --- | --- |
| Syntax, types, effects, and evaluation | [Language specification](../spec/README.md) |
| Look up a type or function | [Standard API index](reference/stdlib-api/README.md) |
| Libraries, plugins, and distribution requirements | [Reference](reference/README.md) |
| Execution modes, artifacts, and capabilities | [Execution environments](reference/execution/README.md) |
| Diagnostic and execution result formats | [JSON schemas](schemas/README.md) |

## Editing documentation

Follow the [contribution guide](../CONTRIBUTING.md) and run `cargo xtask docs check` to check links, examples, and books. For published pages, also [build and preview the site](site/generator/README.md).

- The [website sources](site/README.md) include the home page, setup instructions, and current status.
- Keep language rules in `spec/` and API descriptions with the modules that provide them. The [reference mapping](reference/pages.json) determines public paths.
- Put reader examples in [docs/examples](examples/README.md) and compiler test inputs in [tests/examples](../tests/examples/README.md).
