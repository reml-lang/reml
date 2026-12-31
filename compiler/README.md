# Reml compiler

[日本語](README.ja.md)

To try Reml, see [Getting started](../docs/site/getting-started.md). This guide follows a program from source to execution and explains how to set up a compiler development environment.

## From source to execution

| Stage | Implementation |
| --- | --- |
| Read source | The [frontend](frontend/README.md) manages input and output. The [parser](syntax/README.md) builds the syntax tree and IDE index. |
| Check the program | [Semantic analysis](analysis/README.md) resolves names, checks types, effects, and ownership, and lowers the program to a typed [intermediate representation (MIR)](mir/README.md). |
| Choose an engine | The [CLI](../tools/reml/README.md) sends a request to the [driver](driver/README.md), which checks the target and execution requirements. |
| Run the program | The [execution layer](execution/README.md) uses the [MIR interpreter](interpreter/README.md) or a [backend](backend/README.md). It also supports [Wasm](backend/wasm/README.md) generation. |

[Shared contracts](contracts/ownership.md) define data formats used across layers. [text-core](text-core/README.md) defines character representations and the [runtime core](../runtime/core/README.md) defines runtime values and operations. [pattern-table](pattern-table/README.md) converts regular expression patterns of `match` into tables that all engines share. All engines use the [same execution plan](../libraries/std/parse/plan/README.md) for `std.parse`.

## Choose tests

Install stable Rust and run these commands from the repository root. The first tests the [default workspace members](../README.md#rust-workspace). Semantic analysis and the frontend have separate tests.

```sh
cargo test --locked
cargo xtask test compiler/analysis
cargo test --locked --manifest-path compiler/frontend/Cargo.toml
cargo xtask structure-check
```

To compare execution modes, set up the tools for your OS below and follow the [CLI and runtime checks](../tools/reml/README.md).

## macOS on Apple Silicon

Install Homebrew and the macOS SDK from Xcode or Command Line Tools. On first use, `--install` installs Rust, LLVM/Clang 19, LLD, CMake, and Ninja. Use `--check` to verify an existing installation.

```bash
dev/toolchains/setup-macos-toolchain.sh --install
reml_env="$(dev/toolchains/setup-macos-toolchain.sh --env)" && eval "$reml_env"
dev/toolchains/setup-macos-toolchain.sh --smoke
```

The `--smoke` option builds the compiler and runs programs with MIR, AOT, and LLVM JIT. Repeat the `--env` line in each new shell. For the `ld64.lld` linker used by the [Cargo configuration](../.cargo/config.toml), see [macOS setup](../docs/guides/tooling/macos-development-setup.md).

## Linux on x86_64 (Ubuntu and Linux Mint)

Install stable Rust, rustfmt, and Clippy. On Ubuntu 24.04 or Linux Mint 22, install the dependencies with these commands.

```bash
sudo apt-get update
sudo apt-get install -y build-essential clang-19 llvm-19-dev lld-19 \
  cmake ninja-build python3
```

In Bash, configure LLVM 19 and build the runtimes, frontend, backend, and CLI.

```bash
source dev/toolchains/setup-linux-toolchain.sh
bash dev/toolchains/build-linux-compiler.sh
```

The script saves MIR, AOT, and LLVM JIT results in `reports/linux-bootstrap/`.

## Windows x64 (MSVC)

On Windows 11 x64, install the Rust `x86_64-pc-windows-msvc` toolchain, Visual Studio 2022, LLVM 19.1.x, CMake, and Ninja. Check the environment and build in PowerShell 7.

```powershell
. .\dev\toolchains\setup-windows-toolchain.ps1 -NoCheck
.\dev\toolchains\check-windows-bootstrap-env.ps1 -FailOnMissing
.\dev\toolchains\build-windows-compiler.ps1
```

The last script checks MIR, AOT, and ORC JIT. Use [package-windows-compiler.ps1](../dev/toolchains/package-windows-compiler.ps1) to try the distribution layout.

## Native AOT configuration

`reml build` and `reml run --engine aot` default to LLVM and the platform's standard link settings. Use `--backend` to choose LLVM, QBE, or Cranelift and `--linker` to choose the default linker, LLD, or mold.

- Check [alternative backends and linkers](execution/reference/execution-modes.md#cli-で選ぶ代替ネイティブ-aot) for supported platforms and required tools. Set `REML_QBE` and `REML_LLVM_MC` to specify QBE and the assembler.
- LLVM defaults to `--llvm-route direct`. Select the [experimental MLIR route](backend/llvm/decisions/mlir-support.md) with `--llvm-route mlir` and [compare the outputs](../dev/xtask/mlir/README.md).
- To test a distribution on another system, follow the [native AOT verification guide](../dev/ci/native-aot/README.md).
