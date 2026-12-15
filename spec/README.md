# Reml language specification

[日本語](README.ja.md)

This specification defines Reml's syntax, types, effects, and evaluation rules. The Japanese text is authoritative. See the [reference](../docs/reference/README.md) for the standard library and execution environments.

To understand a short program, start with [tokens](source/source-text.md), then read about [expressions](values/expressions.md), [values and types](values/values-and-types.md), and [patterns](values/patterns.md).

| Topic | Frequently used rules |
| --- | --- |
| Writing code | [Introducing and re-exporting names](source/modules.md#可視性インポート再公開), [`match`](values/patterns.md#match-式パターンマッチ), [`@cfg`](compile-time/attributes.md#cfg_attribute), [operator precedence](values/expressions.md#d-演算子と優先順位) |
| Evaluation | [Call evaluation order](values/expressions.md#c2-関数の呼び出しと引数), [matching and exhaustiveness](values/patterns.md#d2-網羅性exhaustivenessの保証), [failure and cleanup](control/failure-and-cleanup.md), [string comparison](values/text-and-unicode.md#既定の等値順序ハッシュ) |
| Syntax, checks, and execution | [Formal grammar](grammar/grammar.md), [attribute catalog](compile-time/attributes.md#属性カタログ), [requesting and granting capabilities](control/effects.md#42-capability-identity), [execution environments](../docs/reference/README.md#execution-environments) |

## Source and names

- [Source text and tokens](source/source-text.md) — UTF-8, names, literals, line breaks, statement boundaries, and diagnostic locations
- [Modules and name resolution](source/modules.md) — source units, imports, visibility, name resolution, and initialization

## Values, expressions, and types

- [Values and types](values/values-and-types.md) — primitive and composite types, construction, access, arithmetic, and conversions
- [Text and Unicode](values/text-and-unicode.md) — bytes, scalar values, graphemes, comparison, and character boundaries
- [Expressions and evaluation](values/expressions.md) — functions, lambdas, evaluation order, branches, loops, operators, and pipes
- [Patterns](values/patterns.md) — matching, destructuring, bindings, guards, and exhaustiveness
- [Type inference](values/type-inference.md) — annotations, type variables, unification, generalization, and the value restriction
- [Traits](values/traits.md) — declarations, implementations, bounds, associated items, and implementation resolution

## State, control flow, and capabilities

- [Bindings and ownership](control/bindings-and-ownership.md) — local names, reassignment, moves, and borrows
- [Failure and cleanup](control/failure-and-cleanup.md) — `try`, `panic`, `Never`, and `defer`
- [Effects and capabilities](control/effects.md) — effect rows, purity, operations, handlers, and permissions
- [Asynchronous code and generators](control/suspended-computation.md) — `async`, `await`, `spawn`, `join`, and `yield`

## Compile-time rules

- [Attributes](compile-time/attributes.md) — `@` syntax, catalog, check order, `@cfg`, warnings, and compatibility
- [Compile-time evaluation](compile-time/comptime.md) — `comptime` blocks, named values, and associated compile-time values

## Language boundaries

- [Native interoperability](boundaries/native-interop.md) — external functions, C-compatible structs, `unsafe`, and native effects
- [First-class tests](boundaries/tests.md) — `test`, `expect`, and `require`
- [Publishing and extending DSLs](boundaries/dsl.md) — public declarations, type, effect, and capability requirements, and interaction with core syntax

## Formal grammar

- [Formal grammar (EBNF)](grammar/grammar.md) — productions for source units, declarations, expressions, patterns, type expressions, tokens, and tests

## Language conformance examples

- [Lexical rules and name resolution](source/cases/README.md)
- [Grammar](grammar/cases/README.md)
- [Values, expressions, and types](values/cases/README.md)
- [Control flow, ownership, and effects](control/cases/README.md)
- [Attributes and compile-time evaluation](compile-time/cases/README.md)
- [Interoperability](boundaries/cases/README.md)

See [running conformance tests](../tests/conformance/core.md) and the [legacy ID mapping](../tests/conformance/cases.json) for rule coverage, recorded output, and instructions for running individual tests.
