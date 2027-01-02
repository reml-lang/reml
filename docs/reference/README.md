# Reml reference

[日本語](README.ja.md)

Find the APIs, capabilities, and execution environments a feature requires. See the [language specification](../../spec/README.md) for syntax and types and the [guides](../guides/README.md) for setup and usage.

## Introduction and design

Start with the overview and glossary if you are new to Reml.

- [Reml overview](project/overview.md)
- [Project goals and design principles](project/project-purpose.md)
- [Glossary](project/glossary.md)
- [Reml style guide](project/code-style-guide.md)

## Execution environments

Start with the overview to choose an execution mode. The individual references describe output formats and host requirements.

- [Execution environments at a glance](execution/README.md)
- [Execution modes](../../compiler/execution/reference/execution-modes.md)
- [How language features map to the implementation](../../compiler/execution/reference/language-implementation.md)
- [WebAssembly targets, artifacts, and capabilities](../../compiler/backend/wasm/reference.md)
- [WASI 0.3 asynchronous operations and release criteria](../../runtime/hosts/wasi/async-semantics.md)
- [Audio profile](../../runtime/profiles/audio/reference.md)
- [Host capabilities and event loop profile](../../runtime/profiles/host/reference.md)
- [Package management profile](../../runtime/profiles/package/reference.md)
- [HTTP service profile](../../runtime/profiles/service/reference.md)
- [OS signal profile](../../runtime/profiles/system/reference.md)
- [Web profile](../../runtime/profiles/web/reference.md)
- [GUI profile](../../runtime/profiles/gpu-gui/reference.md)

## Standard library

Each module documents its types, operations, effects, ownership rules, and error handling.

- [Standard library overview](../../libraries/std/stdlib-overview.md)
- [Selection criteria and layers](../../libraries/std/stdlib-selection-and-layering.md)
- [Standard APIs and execution contracts for language features](../../libraries/std/language-api-context.md)
- [`base`](../../libraries/base/README.md)
- [Standard library internals](../../libraries/std/internal.md)
- [`std.cli`](../../libraries/std/cli/reference.md)
- [`std.collections`](../../libraries/std/collections/reference.md)
- [`std.concurrency`](../../libraries/std/concurrency/reference.md)
- [`std.crypto` / `std.identity` / `std.random`](../../libraries/std/crypto-identity/reference.md)
- [`std.db`](../../libraries/std/db/reference.md)
- [`std.encode`](../../libraries/std/encode/reference.md)
- [`std.errors`](../../libraries/std/errors/reference.md)
- [`base.builtin`](../../libraries/base/builtin/reference.md)
- [`base.intrinsics`](../../libraries/base/intrinsics/reference.md)
- [`base.runtime`](../../libraries/base/runtime/reference.md)
- [`std.c`](../../libraries/std/c/reference.md)
- [`std.io`](../../libraries/std/io/reference.md)
- [`std.math`](../../libraries/std/math/reference.md)
- [`std.net`](../../libraries/std/net/reference.md)
- [`std.gpu`](../../libraries/std/gpu/reference.md)
- [`std.image`](../../libraries/std/image/reference.md)
- [`std.log` specification](../../libraries/std/log/reference.md)
- [`std.os`](../../libraries/std/os/reference.md)
- [`std.parse`](../../libraries/std/parse/reference.md)
- [`std.path`](../../libraries/std/path/reference.md)
- [`std.platform`](../../libraries/std/platform/reference.md)
- [`std.sys`](../../libraries/std/sys/reference.md)
- [`std.test` specification](../../libraries/std/test/reference.md)
- [`std.text`](../../libraries/std/text/reference.md)
- [`std.time`](../../libraries/std/time/reference.md)

## API index

Look up a type or function to find its definition and visibility across the standard library, runtime profiles, and official packages.

- [API index](stdlib-api/README.md)
- [Search APIs](stdlib-api/index.html)

## Ecosystem

These documents cover command requirements, dependencies, distribution, and community operations. Each distinguishes implemented features from proposals.

- [Reml ecosystem](ecosystem/ecosystem-overview.md)
- [Package management and CLI](../../tools/reml/reference/package-manager-cli.md)
- [Registry and distribution](../../tools/reml/reference/registry-distribution.md)
- [Community and content](ecosystem/community-content.md)
- [Reml community handbook (draft)](ecosystem/community-handbook.md)
- [Developer toolchain](../../tools/reference/developer-toolchain.md)
- [Risk and governance](ecosystem/risk-governance.md)
- [Roadmap and metrics](ecosystem/roadmap-metrics.md)
- [Package management profile](ecosystem/runtime-profile-package.md)

## Official plugins and packages

Find installation and execution instructions, required capabilities, and specifications for separately distributed packages.

- [Official plugins and packages](../../libraries/plugins/official-plugins-overview.md)
- [Shared runtime contract for extension plugins](../../libraries/plugins/extension-plugin-runtime.md)
- [Parse Plugin and DSL extensions](../../libraries/plugins/core-parse/reference.md)
- [Capabilities for hardware information and CPU counters](../../libraries/plugins/hardware/reference.md)
- [Capabilities for virtual and shared memory](../../libraries/plugins/memory/reference.md)
- [Packages for archives, MIME, and TOML](../../libraries/plugins/encoding/reference.md)
- [Locale support in `official.locale`](../../libraries/plugins/locale/reference.md)
- [Arrays and statistics in `official.math`](../../libraries/plugins/math/reference.md)
- [HTTP, TLS, and WebSocket in `official.net`](../../libraries/plugins/net/reference.md)
- [Diagnostics, logging, metrics, and tracing in `official.observe`](../../libraries/plugins/observe/reference.md)
- [Test execution and results in `official.testing`](../../libraries/plugins/testing/reference.md)
- [Calendar dates and time conversions in `official.time`](../../libraries/plugins/time/reference.md)
- [Process and thread capabilities](../../libraries/plugins/process/reference.md)
- [Real-time control and high-resolution timer capabilities](../../libraries/plugins/realtime/reference.md)
- [Signal and handler capabilities](../../libraries/plugins/signal/reference.md)
- [System call and platform capabilities](../../libraries/plugins/system/reference.md)

## Contracts across components

| Topic | Suggested reading order |
| --- | --- |
| Inputs, engines, and exit status for `reml run` | Start with the [CLI guide](../guides/tooling/reml-cli-current.md), then read about [execution requests and results](../../compiler/execution/reference/execution-modes.md). |
| Adding dependencies, locating artifacts, and installing plugins | Start with [package management](../../tools/reml/reference/package-manager-cli.md), then see [registry and distribution](../../tools/reml/reference/registry-distribution.md) or the [extension plugin contract](../../libraries/plugins/extension-plugin-runtime.md). Use [`profile.package`](../../runtime/profiles/package/reference.md) to manage dependencies from Reml. |
| Available APIs and execution requirements | Choose among [standard modules](../../libraries/std/stdlib-overview.md#2-章ガイド), [optional runtime profiles](execution/README.md#runtime-profiles), and [separately distributed official packages](../../libraries/plugins/official-plugins-overview.md#独立配布の公式パッケージ). |
| Publishing DSLs, parsing, and registering extensions | See [DSL declarations](../../spec/boundaries/dsl.md), the [standard parser API](../../libraries/std/parse/reference.md#13-stdparseplugin), and [plugin registration requirements](../../libraries/plugins/core-parse/reference.md). |
| Diagnostics, structured logs, and auditing | See [shared diagnostic and audit types](../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査), [structured logging](../../libraries/std/log/reference.md), and the [official observability package](../../libraries/plugins/observe/reference.md). |

## Language conformance examples

- [Lexical rules and name resolution](../../spec/source/cases/README.md)
- [Grammar](../../spec/grammar/cases/README.md)
- [Values, expressions, and types](../../spec/values/cases/README.md)
- [Control flow, ownership, and effects](../../spec/control/cases/README.md)
- [Attributes and compile-time evaluation](../../spec/compile-time/cases/README.md)
- [Interoperability](../../spec/boundaries/cases/README.md)
