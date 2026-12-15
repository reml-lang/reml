# Semantic analysis

[日本語](README.ja.md)

Semantic analysis resolves names in the [syntax tree](../syntax/README.md) and checks types, effects, and ownership. Editors can use the same checks because the default configuration has no dependency on the interpreter, full runtime, LLVM, or tools.

| Topic | Starting points |
| --- | --- |
| Modules and names | [Resolver](src/resolver/mod.rs), [project sources](src/project_sources.rs) |
| Types, effects, and ownership | [Type checker](src/typeck/driver.rs), [effects](src/effects/mod.rs) |
| Editor queries | [Queries](src/semantic_query.rs), [references and symbols](src/typeck/driver/source_modules/editor.rs) |
| Evaluating and storing values | [Compile-time evaluation](src/typeck/driver/comptime.rs), [cache](src/typeck/driver/comptime/cache.rs) |
| Preparing for execution | [Typed syntax tree](src/semantics/typed.rs), [MIR lowering](src/semantics/mir.rs), [format and validation](../mir/README.md) |

## Compile-time evaluation

Pass the evaluator function and its version to `TypecheckConfig::comptime_evaluator`. With `comptime` enabled, the development frontend defaults to the [MIR evaluator](src/typeck/driver/comptime/interpreter.rs). Without an evaluator, an expression requiring evaluation produces a diagnostic.

Cache keys include the evaluator version and execution limits. Bump the version when evaluation rules change.

## Tests

Run `cargo xtask test compiler/analysis` for unit tests. Only evaluation tests use the interpreter as a development dependency. Check the default dependencies with `cargo xtask structure-check`.
