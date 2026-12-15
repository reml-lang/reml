# Reml CLI and MIR debugger

[日本語](README.ja.md)

See the [`reml` guide](../../docs/guides/tooling/reml-cli-current.md) to run programs and create projects. The public command is [`reml`](src/main.rs). Internal commands such as `reml_frontend` support development and testing.

The CLI parses arguments, asks the [driver](../../compiler/driver/README.md) to check execution requirements, and displays results and diagnostics from the [execution engine](../../compiler/execution/README.md). Both `reml debug --dap` and the [standalone debugger](src/debug.rs) use the [same protocol implementation](src/mir_dap.rs).

## Build and test

From the repository root, build the CLI, debugger, and [auxiliary commands](src/bin/), then check the version and protocol.

```sh
cargo build --locked --manifest-path tools/reml/Cargo.toml --bins
cargo run --locked --manifest-path tools/reml/Cargo.toml --bin reml -- --version
cargo test --locked --manifest-path tools/reml/Cargo.toml --test reml_cli_shell --test mir_dap_protocol
```

## Engine parity and distribution checks

Follow the [setup guide](../../dev/guide/reorganization/reproduce.md) to prepare the frontend, LLVM backend, and C and Rust runtimes. Build the CLI and debugger as described above. Run the following commands from the repository root.

```sh
cargo xtask test tests/parity
cargo xtask distribution check
```

- [Failure propagation tests](../../tests/parity/README.md) compare exit statuses, output, and rejection reasons between MIR and AOT. To include LLVM JIT, build with `--features orc-jit --bins` and set `REML_PARITY_JIT=1`.
- [Distribution tests](../../tests/distribution/README.md) use LLVM 19 and MLIR. Set `REML_DISTRIBUTION_DIR` to the parent of the distribution's `bin/` and `lib/` directories. Otherwise the runner copies built files to a temporary location outside the source tree. It checks the CLI, both debugger entry points, and MIR, LLVM, and MLIR results.
- To specify individual artifacts, set `REML_CLI`, `REML_MIR_DAP`, `REML_FRONTEND`, `REML_BACKEND`, `REML_RUNTIME_PATH` (C), and `REML_RUST_RUNTIME_PATH` (Rust). With a shared `CARGO_TARGET_DIR`, the default Rust lookup directory is `debug/` under that path.

## Changing a command

Follow the [CLI entry point](src/cli/reml.rs) to the [dispatcher](src/cli/reml/dispatch.rs). Keep argument parsing and presentation in [`src/cli/reml/`](src/cli/reml/). Keep engine-specific logic in [each engine](../../compiler/execution/src/engines/) and avoid dependencies on the CLI.

| Area | Implementation notes |
| --- | --- |
| Run and build | Separate [arguments](src/cli/reml/run_build_arguments/) from [execution requests](src/cli/reml/run_build_command/). Clean up temporary files for inline input before displaying results. |
| Test selection and execution | [Listing tests](src/cli/reml/test_list/) does not run them. The [test command](src/cli/reml/test_command/) sends selected tests to [MIR](../../compiler/execution/src/testing.rs) or [AOT](src/cli/reml/aot_tests/). |
| Test results | Handle [exit status and timeouts](src/cli/reml/test_support/), [history](src/cli/reml/test_history.rs), and [JUnit output](src/cli/reml/junit_report/) separately. Save reproduction details before displaying results. |
| External tools | Use [tool discovery and I/O](src/cli/reml/subsystem/). Stop searching if an environment variable specifies an invalid executable. |
| Public commands | Check that [help](src/cli/reml/help/) and [completion](src/cli/reml/completion_command/) reflect each command's availability. |

After editing documented commands, run `ruby dev/scripts/audit_reml_cli_surface.rb` to check the [command inventory](cli-surface-baseline.json). If the differences are intentional, update it with `--write` and check again.
