# Developing and testing Reml

[日本語](README.ja.md)

Start with [setup and build instructions](../compiler/README.md). The [reproduction guide](guide/reorganization/reproduce.md) covers building the site and distribution from a fresh checkout. See [storage settings](storage/README.md) before changing output directories.

## Choose checks for your change

Run commands from the repository root. For implementation changes, run the basic checks and relevant tests. Run the [local review](ci/README.md) before sharing your work.

| Goal | Commands |
| --- | --- |
| [Pre-submission review](ci/README.md) | `bash dev/ci/check-local.sh review`, `bash dev/ci/check-local.sh --help` |
| [Basic checks](xtask/README.md) | `cargo xtask check` |
| [Tests affected by your changes](xtask/README.md#select-tests) | `cargo xtask test changed`, `cargo xtask test all` |
| Language rules, conformance, and standard library | `cargo xtask test spec/effects`, `cargo xtask test libraries/std/parse` |
| Engine parity and distribution | `cargo xtask test tests/parity`, `cargo xtask distribution check` |
| Documentation, books, and website | `cargo xtask docs check`, `cargo xtask docs build` |
| Compiler dependencies, [standard library layers](../libraries/std/layers.md), and test input locations | `cargo xtask structure-check` |
| Standard library declarations, implementations, and generated files | `cargo xtask stdlib-contract check` |
| [Verified std.parse operations](../libraries/std/parse/api/README.md) | `cargo xtask parse-evidence check` |
| Native libraries and provenance | `cargo xtask native-sources check` |

See [standard library maintenance](../libraries/std/maintenance.md), [native AOT verification](ci/native-aot/README.md), [LLVM and MLIR comparison](xtask/mlir/README.md), and [website generation](../docs/site/generator/README.md) for detailed instructions.

## Where to put test inputs

- Put language conformance examples in [`spec/<area>/cases/`](../spec/README.md#language-conformance-examples).
- Keep implementation-specific inputs in that implementation's `tests/fixtures/` directory.
- Put tests that combine features or engines in [`tests/`](../tests/README.md).

Keep the inputs needed for generation and testing in this repository along with the rationale for decisions. See the [handover notes](guide/maintenance.md) to resume earlier work.
