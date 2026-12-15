# Practical guides

[日本語](README.ja.md)

New to Reml? Start with [Getting started](../site/getting-started.md). See the [specification](../../spec/README.md) for language rules and the [reference](../reference/README.md) for APIs and execution requirements.

## Setup and everyday tasks

- [Set up a macOS development environment](tooling/macos-development-setup.md)
- [Run programs from the command line](tooling/reml-cli-current.md)
- [Add a package dependency to a project](../../tools/reml/reference/package-manager-cli.md#32-reml-add)
- [Connect an editor to the language server](lsp/lsp-integration.md)
- [Choose a diagnostic output format](tooling/diagnostic-format.md)
- [Run tests and update snapshots](tooling/testing.md)

## Parsers and extensions

- [Choose a parser execution mode and resource limits](compiler/std-parse-practical-guide.md)
- [Handle failure propagation and recovery](tooling/try.md)
- [Measure DSL performance](dsl/dsl-performance-playbook.md)
- [Verify a plugin development bundle](dsl/plugin-authoring.md)
- [Migrate legacy `conductor` syntax to typed execution graphs](dsl/conductor-pattern.md)

## Platforms and interoperability

- [Try audio playback, recording, and GUI integration](sound.md)
- [Run GUI applications and 2D games on macOS](runtime/gui.md)
- [Try HTTP, UDP, and TCP locally](runtime/std-net-basics.md)
- [Build for Core Wasm, WIT libraries, and WASI](compiler/webassembly.md)
- [Choose cross-compilation targets and tools](runtime/cross-compilation.md)
- [Generate declarations from C headers](../../tools/bindgen/README.md) · [Build with C code](ffi/ffi-build-integration-guide.md) · [Check the ABI and ownership rules](ffi/reml-ffi-handbook.md)

## Measurement and verification

- [Benchmarks](tooling/benchmarks.md) · [Audit logs and metrics](tooling/audit-metrics.md)
- [Check dependencies, measure performance, and verify releases](tooling/program-design-evidence.md)
- [Local checks](../../dev/ci/README.md) · [Developer commands and build cleanup](../../dev/xtask/README.md)
