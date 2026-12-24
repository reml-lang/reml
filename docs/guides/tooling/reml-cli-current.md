# Using the reml CLI

[日本語](reml-cli-current.ja.md)

Follow [Getting started](../../site/getting-started.md) to set up `reml`. Run the examples below from the repository root. Use `reml run` to execute a program.

## Run code

Pass a short program with `-c` or `--code`. In Bash, Zsh, and PowerShell, enclose the entire program in single quotes.

```sh
reml run --engine mir -c 'fn main() -> int { let _ = println("hello"); 0 }'
```

Arguments after `--` go to the program. Avoid putting secrets on the command line because your shell may record them in its history. Diagnostics identify inline input as `<command-line>`.

To run a file, pass its path.

```sh
reml run --engine mir docs/examples/parsing/settings_file/main.reml
```

Check which engines are available before choosing one. The `mir` engine interprets intermediate representation. The `aot` engine generates native code before running it. The `llvm_jit` engine requires an ORC JIT build and `--capability jit`.

```sh
reml engine inspect --output json
```

If an engine is unavailable, check `unavailable_reason`. See [execution modes and requirements](../../../compiler/execution/reference/execution-modes.md) for prerequisites and exit statuses.

## Create a project

Choose an unused directory name. Use `new` with `--dry-run` to preview the files, then omit `--dry-run` to create them.

```sh
reml new ./demo --template minimal --dry-run --output json
reml new ./demo --template minimal
reml run --engine mir ./demo
```

Both `run` and `build` accept a directory containing `reml.toml`. Once you have set up AOT, you can run the project or build it for later use.

```sh
reml run --engine aot ./demo
reml build --engine aot ./demo
```

### Use multiple files

In `reml.toml`, `entry` specifies the entry file and `source_root` sets the source search directory. Both paths are relative to `reml.toml`.

```toml
[build]
entry = "src/bin/main.reml"
source_root = "src"
```

This configuration loads `src/helpers.reml` alongside `src/bin/main.reml`. The default `source_root` is `src`. Set it to `"."` to search from the project root. The search skips hidden directories, `build`, `target`, and `node_modules`.

In a project with multiple files, each file needs a declaration such as `module app.math`. Module names are case-sensitive. Make sure the entry file lies within the search directory and each module name is unique.

## Allow file access

Grant the filesystem capability at run time when calling `std.io.read_text` or `write_text` under MIR.

```sh
reml run --engine mir --capability filesystem ./demo
```

Without permission, execution stops with `execution.capability.denied` before accessing the file. Support for reading and writing text differs from support for directory operations and file watching.

## Discover available commands

```sh
reml --help
reml --version
reml commands inspect --output json
reml completion bash
```

The `stage` field describes command availability. An `experimental` interface may change. Commands marked `planned` or `deferred` are unavailable even if they appear in help.

- Use `reml lsp --stdio` for [editor integration](../lsp/lsp-integration.md).
- For [design checks and measurement](program-design-evidence.md), use `reml architecture check`, `reml measure`, and `reml release verify`. The last command evaluates verification records without distributing or publishing anything.
- Check the source and permission requirements for the [toolchain](../../../tools/reference/developer-toolchain.md#取得検証更新コマンド) and [package publishing](../../../tools/reml/reference/registry-distribution.md#公開と版の管理).
