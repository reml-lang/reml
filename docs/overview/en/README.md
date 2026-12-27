# Reml

[日本語](../ja/README.md) | [Back to overview](../README.md)

## Overview

Reml (Readable & Expressive Meta Language) is a statically typed, general-purpose programming language. Its syntax is expression-oriented: `if`, `match`, and blocks produce values. The language provides type inference, pattern matching, and traits.

In addition to types, the compiler checks how functions interact with the outside world and who owns each resource. It tracks I/O and state updates as effects. Reml has no exceptions. Failures are `Option` or `Result` values, and `try` passes them to the caller.

The standard library covers collections, Unicode text, files, networking, and parallel processing. With `std.parse`, you can combine small parsers to read configuration files or the grammar of a domain-specific language (DSL). Official packages support GUIs, 2D games, 3D graphics, and audio.

You can run programs in an interpreter or compile them to native code. Available features depend on the execution mode and environment. See the [current status](../../site/status.md).

Reml aims to combine concise, readable code with strong compile-time guarantees and actionable diagnostics. The language and its toolchain are developed together so that parsers, compilers, editors, and other developer tools can share a consistent, unified model.

## Design goals

- **Readable and expressive code:** keep common programs concise without obscuring their intent.
- **Parsing in the standard library:** build and compose parsers naturally with the parser combinators in `std.parse`.
- **Static safety:** catch issues before runtime through type inference, explicit error handling, and effect tracking.
- **Actionable diagnostics:** provide precise locations, clear explanations, and actionable guidance when issues arise.
- **Unicode by design:** properly distinguish raw bytes, Unicode scalar values, and user-perceived characters (grapheme clusters) where precision matters.
- **DSL development:** support the design of focused languages tailored to specific problem domains and facilitate their seamless integration.

## Implementation

The current compiler and related toolchain are implemented primarily in Rust. The project actively advances work across the language core, standard library, runtime, compiler, language server (LSP), and supporting developer tools.

Reml is under active development. Its syntax, APIs, and tooling are subject to change as the design and implementation mature.

