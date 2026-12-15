# Development tasks with cargo xtask

[日本語](README.ja.md)

Run `cargo xtask check` for the basic suite or pass a target to `cargo xtask test` to focus on one area. Run all commands from the repository root.

Routine checks require stable Rust, Node.js 24, and Python 3. See [storage settings](../storage/README.md) before changing output directories.

## Choose a check

| Command | Coverage |
| --- | --- |
| `cargo xtask check-local-info` | Personal paths, volume identifiers, and installation caches in tracked and staged files and link targets |
| `cargo xtask check` | Machine-specific information, layout, prohibited dependencies, documentation links, rule coverage, published examples, book synchronization, and default workspace tests |
| `cargo xtask test spec/effects` | Acceptance, rejection, and legacy IDs for effect rules in the [control flow suite](../../spec/control/cases/README.md) |
| `cargo xtask test spec/control` | The entire suite, including failure propagation and cleanup order |
| `cargo xtask test libraries/std/parse` | Declarations against execution records, plans, release criteria, completion, and positive and negative type checks. Add the full runtime suite with `REML_PARSE_RUNTIME=1`. |
| `cargo xtask test compiler/analysis`, `cargo xtask test tools/fmt`, `cargo xtask test tools/lsp` | Individual crate tests |
| `cargo xtask test tests/compatibility/documents`, `cargo xtask test compiler/frontend/tests/regression/documents` | Legacy IDs, diagnostics, and compatibility syntax from documentation |
| `cargo xtask test tests/parity` | MIR and AOT parity. Set `REML_PARITY_JIT=1` to require JIT too. |
| `cargo xtask distribution check` | CLI and debugger outside the source tree, LLVM and MLIR comparison and re-evaluation |
| `cargo xtask docs check` | Documentation, examples, books, and checker unit tests. Requires Pandoc. |
| `cargo xtask docs build` | Build and check the website after `npm ci --prefix docs/site/generator`. |
| `cargo xtask docs test` | Check published output and runnable book examples with the CLI. [Prepare the distribution](../guide/reorganization/reproduce.md) first. |

Other conformance targets include `spec/source`, `spec/grammar`, `spec/values`, `spec/boundaries`, and `spec/compile-time`. The runner selects related inputs even when only a rule changes. Unknown targets, empty test selections, and missing required tools cause failure.

### Prepare executables

Follow the [setup instructions](../../README.md) to build `reml_frontend` and `reml`. The runner searches `CARGO_TARGET_DIR/debug` or each crate's `target/debug` if unset. For other locations, set `REML_FRONTEND` and `REML_CLI` to absolute paths.

Parity and distribution checks also need [both runtimes and the backend](../guide/reorganization/reproduce.md) and the [MIR debugger](../../tools/reml/README.md). Point `REML_DISTRIBUTION_DIR` at an existing distribution. For just the [LLVM and MLIR comparison](mlir/README.md), run `cargo xtask mlir-compare smoke <new-directory>`.

## Inspect dependencies and generated files

- `cargo xtask structure-check` checks crate dependencies, source inclusion, and test input locations.
- `cargo xtask stdlib-contract check` compares [standard library](../../libraries/std/README.md) declarations with generated contracts, type checks, runtime implementations, and C headers. After changing declarations, run `cargo xtask stdlib-contract generate`, review the diff, and check again.
- `cargo xtask parse-evidence check` matches [public `std.parse` operations](../../libraries/std/parse/api/README.md) against test results.

To inspect symbols in a built library, specify the library path and output file. This example is for macOS.

```sh
cargo xtask stdlib-contract artifact-scan \
  --artifact runtime/target/debug/libreml_runtime.dylib \
  --output reports/build-artifacts/runtime-symbols.json
```

## Measure build outputs

`cargo xtask artifacts status` prints a JSON snapshot of Cargo outputs for all tracked manifests. Use `--previous <file>` to compare logical sizes. To include a dedicated run, add `--all-cargo --root run <id> <dir>`. Keep snapshots private because they contain local paths. See the [storage guide](../storage/README.md#artifact-status) for coverage and limitations.

## Register a one-off verification

Run `cargo xtask artifacts run --runs <existing-dir> --input Cargo.lock -- <command> [args...]` from a Git checkout. It creates a fresh directory, records the command and captures both output streams. Repeat `--input` for additional inputs and `--require` for results to verify outside the Cargo output. Use `--keep` to retain the output. Only the dedicated `target/` can become eligible. See the [verification example](../guide/reorganization/reproduce.md) and [completion rules](../storage/README.md#registered-run).

## Preview retention decisions

`cargo xtask clean-artifacts --expired --dry-run --ledger <file>` reports eligible outputs, retained items and reasons as JSON. Use `--as-of <RFC3339>` for a reproducible comparison. Without a ledger the list is empty. Manual ledgers only support previews.

Use `artifacts run --cache` to record a separate Cargo generation. Pass `--catalog <file>` to compare retired and active generations. Execution is for isolated tests only. It requires a registered run, an explicit parent and a verified device. It never invokes the bulk cleanup below. See the [retention rules](../storage/README.md#retention-preview) and [execution checks](../storage/README.md#expired-execution).

For isolated tests, add `--pressure --dry-run` to [check available space](../storage/README.md#space-pressure) after reservations and see the order of eligible runs. Each batch covers one verified parent.

## Clean up build artifacts

Review candidates with `cargo xtask clean-artifacts --dry-run`. Make sure none are in use before dropping `--dry-run`. Logs go to `reports/build-artifacts/`.

- Limit the scope with an option such as `--targets compiler/frontend,runtime`.
- `--target-total-gb` caps the combined size of local `target` directories at 30 GiB by default. Set it to 0 to skip measurement and size-based cleanup.
- Linked targets and shared output directories selected through Cargo environment variables are measured only. The log includes their size (`target_protected_bytes`) in the total. See [storage management](../storage/README.md) if the total exceeds the limit.
- `--sweep-days` sets the retention period for `cargo-sweep`, which defaults to seven days. If `cargo-sweep` is unavailable, cleanup falls back to `cargo clean`.

## Before saving test data

Stage new files and run `cargo xtask check-local-info`. Replace personal paths with repository-relative paths or fictional inputs. Keep installation caches in temporary directories.

When saving diagnostics or comparing them with LSP results, [normalize paths](../examples/fixture-paths.mjs) and check the text, location, code, and order. Leave user-facing diagnostics unchanged.
