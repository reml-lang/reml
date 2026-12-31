# Local checks and distribution testing

[日本語](README.ja.md)

Run `review` from the repository root before sharing your changes. Install stable Rust, Git, and Node.js 24. Checks do not run automatically on pushes, pull requests, or a schedule.

```bash
bash dev/ci/check-local.sh review
bash dev/ci/check-local.sh --help
```

The `review` command checks for machine-specific information, large files, workflow references, and documentation links. It also tests the checkers. Link reports go to `reports/local-review/links/`. For implementation changes, add the [basic checks](../xtask/README.md) and relevant tests.

## Checks by area

Prepare the [workspace](../storage/README.md) and [tools](../guide/reorganization/reproduce.md), then specify a target such as `bash dev/ci/check-local.sh frontend`. A failed check returns a nonzero exit status.

| Target | Checks and prerequisites |
| --- | --- |
| `frontend`, `backend`, `runtime` | Formatting, tests, and Clippy for each crate. Use `features` to test runtime features individually and together. |
| `config` | Configuration differences, files and schemas, and standard parser types. |
| `examples` | Both [specification and practical suites](../examples/README.md) run even if one fails. |
| `mir`, `jit` | Build the CLI and install jq. Set `REML_CLI` to select a binary. JIT also requires LLVM 19, an ORC-enabled CLI and executor, and both runtimes. |
| `language` | Language implementation example registration, runners, engine differences, and additional tests. Use the same ORC setup as `jit`. |
| `reliability` | Combined examples, resource limits, and verification records. Build the frontend, backend, MIR interpreter, CLI, and both runtimes in their standard debug output directories. |
| `audio` | Set `REML_AUDIO_MINIAUDIO_DIR` for the [audio SDK](../../libraries/native/tests/audio/README.md) and point `REML_FRONTEND` to a built frontend. Tests synthesis, WAV, and GUI integration without opening an audio device. |
| `ide` | Run `npm ci --prefix tools/ide/desktop` before first use and after dependency updates. Checks types and startup. |

## Checks to run directly

| Area | Commands |
| --- | --- |
| Documentation and books | Install Pandoc and run `cargo xtask docs check`. Use `cargo xtask docs test` to run examples through the CLI. |
| [Website](../../docs/site/generator/README.md) | `npm ci --prefix docs/site/generator`, then `cargo xtask docs build` |
| Standard APIs | `cargo xtask stdlib-contract check`, `cargo xtask structure-check` |
| Fast regression tests | `node dev/scripts/quality_gate/run.mjs --lane fast --cleanup dry-run --target-total-gb 30` |
| Plugins | Install ripgrep and Python 3, then run `bash dev/ci/check-phase4-plugin-exit.sh`. |
| Asynchronous operations | `bash tests/e2e/verify_async_regression_matrix.sh`. For the full suite, prefix the command with `REML_E2E_MATRIX=full REML_E2E_MATRIX_RUNTIME=both`. |
| [Native libraries](../../libraries/native/tests/README.md) | Run `cargo xtask native-sources check`, then select graphics, input, and accessibility tests for the target OS. |
| AOT executable size (macOS) | `cargo build --locked --release --manifest-path runtime/Cargo.toml --lib`, then `python3 dev/ci/verify-executable-size.py` |
| Shared libraries loaded by AOT executables (macOS) | `cargo xtask structure-check executables` |
| C ABI | `bash dev/examples/run_examples.sh --suite native`, `bash tests/e2e/run_ffi_attribute_e2e.sh` |
| [Engine parity and distribution](../xtask/README.md) | `cargo xtask test tests/parity`, `cargo xtask distribution check`. Set `REML_PARITY_JIT=1` to include JIT. |
| [MLIR](../xtask/mlir/README.md) | `cargo xtask mlir-compare smoke <new-directory>`. Follow the link for the full suite and re-evaluation. |
| Wasm and WASI | `bash dev/examples/run_wasm_examples.sh`. For JavaScript interoperability, run `npm ci --prefix tools/wasm-component-js` followed by `bash tools/wasm-component-js/run-component-interop.sh`. |
| Browsers | `npm ci --prefix tools/wasm-browser`, `tools/wasm-browser/node_modules/.bin/playwright install chromium webkit`, `npm test --prefix tools/wasm-browser` |

## Verify a distribution on another system

If the target OS is unavailable locally or you want to check for build-machine dependencies before release, run [native AOT verification](../../.github/workflows/native-aot.yml) manually in GitHub Actions. Select a branch and one target.

- Choose `linux-x86-64` or `linux-arm64` for ELF, `macos-x86-64` for Mach-O on Intel Macs, or `windows-x86-64` for Windows PE files and distribution packages.
- The workflow builds on the target platform, restores the artifacts on another runner, and checks hashes and execution results. It retains test artifacts for three days without publishing or distributing them.
- Follow the [local verification guide](native-aot/README.md) if you have the target machine or use macOS arm64.
