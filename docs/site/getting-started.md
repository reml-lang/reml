# Getting started

[日本語](getting-started.ja.md)

Build `reml` on an Apple Silicon Mac and print `hello`. For Linux and Windows, see the [compiler README](../../compiler/README.md). Linux has not been verified for this source release.

## 1. Set up the development environment

Install the macOS 15 SDK or later, Git, and Homebrew. See [macOS development setup](../guides/tooling/macos-development-setup.md) for instructions.

```bash
git clone https://github.com/reml-lang/reml.git
cd reml
```

If you already have the source, switch to the repository root. The following commands install Rust, LLVM, and other dependencies and load the settings into your current shell.

```bash
dev/toolchains/setup-macos-toolchain.sh --install
reml_env="$(dev/toolchains/setup-macos-toolchain.sh --env)" && eval "$reml_env"
```

## 2. Build the tools

Build the frontend that analyzes your program and the CLI that runs it.

```bash
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
export PATH="$PWD/tools/reml/target/debug:$PATH"
```

These commands assume Cargo's default output directories. In a new terminal, return to the repository root, repeat the line containing `--env` from step 1, and run both `export` commands again.

## 3. Run a program

Pass a short program to `-c`. The `mir` engine interprets the intermediate representation after type checking.

```bash
reml run --engine mir -c 'fn main() -> Int { let _ = println("hello"); 0 }'
```

You should see `hello`. Next, try [reading a configuration file](../examples/parsing/settings_file/README.md). The output shows the theme, font size, and wrapping settings with their types in Japanese.

```bash
reml run --engine mir docs/examples/parsing/settings_file/main.reml
```

```text
theme: 文字列 dark
font_size: 整数 14
wrap: 真偽値 true
```

## 4. Try native code (optional)

To compile ahead of time (AOT), also build the C and Rust runtimes and the LLVM backend.

```bash
make -C runtime/native runtime CC="$CC"
cargo build --locked --manifest-path runtime/Cargo.toml
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
reml run --engine aot docs/examples/parsing/settings_file/main.reml
```

The output should match step 3. If the build runs out of memory, see [limiting build parallelism](../guides/tooling/macos-development-setup.md#5-ビルドと実行を確認する).

## Next steps

- [Examples](../examples/README.md) — find a program to try
- [CLI guide](../guides/tooling/reml-cli-current.md) — run a project and grant capabilities
- [Current status](status.md) — check feature support and limitations
- [Language specification](../../spec/README.md) — look up syntax and typing rules
