# Reml

[日本語](../ja/README.md) | [Back to overview](../README.md)

## Overview

Reml (Readable & Expressive Meta Language) is a statically typed programming language designed to make language-oriented programming clear, safe, and practical. Its central focus is composing small parsers into larger parsers, developer tools, and domain-specific languages (DSLs).

Reml aims to combine concise, readable code with strong compile-time guarantees and actionable diagnostics. The language and its toolchain are developed together so that parsers, compilers, editors, and other developer tools can share a consistent, unified model.

## Design goals

- **Readable and expressive code:** keep common programs concise without obscuring their intent.
- **Parser combinators as a core capability:** build and compose parsers naturally and intuitively as first-class language constructs.
- **Static safety:** catch issues before runtime through type inference, explicit error handling, and effect tracking.
- **Actionable diagnostics:** provide precise locations, clear explanations, and actionable guidance when issues arise.
- **Unicode by design:** properly distinguish raw bytes, Unicode scalar values, and user-perceived characters (grapheme clusters) where precision matters.
- **DSL-oriented development:** support the design of focused languages tailored to specific problem domains and facilitate their seamless integration.

## Implementation

The current compiler and related toolchain are implemented primarily in Rust. The project actively advances work across the language core, standard library, runtime, compiler, language server (LSP), and supporting developer tools.

Reml is under active development. Its syntax, APIs, and tooling are subject to change as the design and implementation mature.

