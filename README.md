# Reml

[日本語](README.ja.md) · [Language specification](spec/README.md) · [Examples](docs/examples/README.md) · [Contribution policy](CONTRIBUTING.md)

Reml is a statically typed, expression-oriented, general-purpose programming language. The compiler infers most types and checks effects, such as I/O, and resource ownership at compile time. The standard library covers files, networking, and parallel processing, and includes parsing tools for reading your own grammars.

The language and its APIs are under active development. See the [current status](docs/site/status.md). The Japanese specification defines the language rules.

## Run your first program

This development version is available as source code. For the MIR example below, use an Apple Silicon Mac with stable Rust, a C toolchain, and `lld`. See the [macOS instructions](docs/site/getting-started.md). The [Linux setup](compiler/README.md#linux-on-x86_64-ubuntu-and-linux-mint) is unverified for this version.

Build the frontend and CLI from the repository root. These commands use Cargo's default output directories.

```sh
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
export PATH="$PWD/tools/reml/target/debug:$PATH"
reml run --engine mir -c 'fn main() -> int { let _ = println("hello"); 0 }'
```

The program should print `hello` and exit with status 0. If you set a shared `CARGO_TARGET_DIR`, both binaries are in its `debug/` directory.

Next, try [template expansion](docs/examples/parsing/template_expansion/README.md) to parse names in a string and replace them with values.

```sh
reml run --engine mir docs/examples/parsing/template_expansion/main.reml
```

[CLI guide](docs/guides/tooling/reml-cli-current.md) · [Choosing an execution mode](docs/reference/execution/README.md) · [Books](docs/books/README.md)

## Repository layout

| Directory | Contents |
| --- | --- |
| [spec/](spec/README.md) | Language rules and conformance examples |
| [compiler/](compiler/README.md) | Parsing, type checking, MIR, code generation, and engine selection |
| [runtime/](runtime/README.md) | Runtime values, ABI, hosts, and profiles |
| [libraries/](libraries/README.md) | Standard APIs, packages, and native libraries |
| [tools/](tools/README.md) | CLI, language server, formatter, IDE, and binding generator |
| [docs/](docs/README.md) | Guides, examples, books, and website |
| [tests/](tests/README.md) | Cross-component tests, inputs, expected results, and benchmarks |
| [dev/](dev/README.md) | Development, checks, code generation, and distribution |

## Rust workspace

`cargo test --locked` tests the [default workspace members](Cargo.toml) without LLVM, audio devices, or graphics hardware. The Wasm converter and end-to-end test runner share the root lockfile but run separately.

Semantic analysis, the frontend, CLI, formatter, and language server are independent crates. Pass the crate's manifest path to test it.

```sh
cargo test --locked
cargo test --locked --manifest-path tools/fmt/Cargo.toml
```

For everyday checks, install Node.js 24 and Python 3 and run `cargo xtask check`. See [development instructions](dev/README.md) and [targeted checks](dev/xtask/README.md).

## Contributing and licensing

GitHub Issues is disabled. Only repository collaborators can open pull requests. We are not accepting external bug reports or contributions at this time.

[Changelog](CHANGELOG.md) · [Collaborator guide](CONTRIBUTING.md) · [Security policy](SECURITY.md)

You can use the Reml implementation, documentation, books, examples, and C libraries under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). See the [license scope](LICENSE) and [third-party notices](THIRD_PARTY_LICENSES.md).
