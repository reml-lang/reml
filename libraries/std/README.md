# Developing the standard library

[日本語](README.ja.md)

Find public features in the [standard API index](../../docs/reference/stdlib-api/README.md). Each module below links to declarations, implementations, examples, and tests. Check the [maintenance criteria](maintenance.md) before changing compatibility features or resuming deferred work.

| Area | Modules |
| --- | --- |
| Basic types and data structures | [Basic types and iteration](prelude/README.md), [collections](collections/README.md), [errors](errors/README.md) |
| Text and syntax | [Strings](text/README.md), [parsing](parse/README.md), [encoding](encode/README.md) |
| Computation | [Math](math/README.md), [numeric types](numeric/README.md), [time](time/README.md), [randomness, cryptography, and identifiers](crypto-identity/README.md) |
| Input and output | [I/O](io/README.md), [paths](path/README.md), [networking](net/README.md), [databases](db/README.md) |
| Execution environment | [Concurrency](concurrency/README.md), [system](system/README.md), [platform](platform/README.md), [foreign functions](interop/README.md), [audio](audio/README.md) |
| Development support | [Logging](observability/README.md), [testing](testing/README.md), [tools](tools/README.md) |

## Declarations and generated files

Describe types, values, effects, ownership, and execution paths in each module's `api/` directory. The [contract builder](../../compiler/contracts/src/stdlib/v3/mod.rs) validates declarations in a common format. Preserve Rust module names and public types and share implementations across crates.

| Inputs to edit | Generated files | Generate and check |
| --- | --- | --- |
| Rust declarations in each module, [type semantics](../../compiler/contracts/data/stdlib_type_semantic_contract_authoring.json), [value lifetimes](../../compiler/contracts/data/stdlib_runtime_type_lifecycle_authoring.json), [runtime sources](../../runtime/rust-sources.txt) | [Contracts and indexes](../../compiler/contracts/data/stdlib/v3/), [implementation inventory](../../compiler/contracts/data/stdlib_implementation_inventory.json), [public symbols](../../compiler/contracts/data/stdlib_source_symbol_inventory.json), [type checking](../../compiler/analysis/src/typeck/driver/stdlib_surface/generated/v3/), [LLVM](../../compiler/backend/llvm/src/generated/stdlib_v3/), [Rust](../../runtime/src/stdlib/generated/v3/), [C headers](../../runtime/native/include/reml/stdlib/v3/), [C implementation](../../runtime/native/generated/v3/) | `cargo xtask stdlib-contract generate` and `cargo xtask stdlib-contract check` |
| [Parser declarations and test inputs](parse/api/README.md) | [Public declarations](parse/api/declarations.json) and [operation-to-test mapping](parse/api/surface-fixture-matrix.csv) | `cargo xtask parse-evidence generate` and `cargo xtask parse-evidence check` |
| [Maintenance inputs](api/README.md), [official plugins](../plugins/), [execution profiles](../../runtime/profiles/README.md), [path ownership mapping](../../dev/stdlib_api/owner-paths.json) | [Public index](../../docs/reference/stdlib-api/README.md) | `python3 dev/stdlib_api/generate_p70_stdlib_reference.py`, then repeat with `--check` |

After generation, [verify execution results](../../dev/stdlib_api/README.md). Use the relevant conformance examples, diagnostics, and ownership tests to check behavior on real devices and the order of resource release.
