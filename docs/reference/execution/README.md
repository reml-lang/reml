# Reml execution environments

[日本語](README.ja.md)

Use this index to choose an execution mode and check which features your environment supports. See the [CLI guide](../../guides/tooling/reml-cli-current.md) for examples.

## Execution modes and artifacts

[Execution modes](../../../compiler/execution/reference/execution-modes.md) compares the requirements for interpreting MIR, compiling native code ahead of time (AOT), and compiling at run time with LLVM (JIT).

| Topic | Reference |
| --- | --- |
| Choosing a mode and its settings | [Engines and execution profiles](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile) |
| Exit status, audit data, and results | [Execution requests and results](../../../compiler/execution/reference/execution-modes.md#3-実行要求と結果), [outcome and availability formats](../../../compiler/execution/reference/execution-modes.md#10-descriptor--outcome-v2) |
| Choosing a Core Wasm module, WIT library, or WASI 0.2 command | [WebAssembly targets and artifacts](../../../compiler/backend/wasm/reference.md#2-target-model) |
| Shipping Core Wasm to browsers | [Browser deployment](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile) |
| Unreleased WASI 0.3 target | [Asynchronous operations and release criteria](../../../runtime/hosts/wasi/async-semantics.md) |

## Runtime profiles

[Execution profiles](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile) such as `normal` and `deterministic` control engine behavior. Runtime profiles package features such as audio and networking. Check platform support and required capabilities before use.

| Namespace | Features |
| --- | --- |
| [`profile.host`](../../../runtime/profiles/host/reference.md) | Requesting, granting, and querying host capabilities, event loops |
| [`profile.web`](../../../runtime/profiles/web/reference.md) | Fetch and storage for testing, structured cloning, URL resolution |
| [`profile.package`](../../../runtime/profiles/package/reference.md) | Dependency resolution, locking, artifact retrieval and verification |
| [`profile.net`](../../../libraries/std/net/reference.md#72-profilenetlocal--profilenettcp-正準契約) | Local sockets and TCP. For UDP, see [migration and operating requirements](../../../libraries/std/net/reference.md#81-profilenetudp-への製品境界). |
| [Root `std.platform` API in `reml-profile-platform`](../../../libraries/std/platform/reference.md#28-runtime-profile-root-api) | Portable adapters and capability queries |
| [`profile.gpu`, `profile.gui`, `profile.media`](../../../runtime/profiles/gpu-gui/reference.md) | GPU devices, windows, events, and media decoding |
| [`profile.audio`](../../../runtime/profiles/audio/reference.md) | Audio sessions, scheduling notes, recording, WAV, timbres, waveform processing, and device permissions |
| [`profile.service.*`](../../../runtime/profiles/service/reference.md) | HTTP servers, shutdown, and child task management |
| [`profile.system`](../../../runtime/profiles/system/reference.md) | Subscribing to OS signals, cancellation, and restoring signal masks |

Core Wasm for browsers does not import host Web APIs. The native test API in `profile.web` and the browser loader each have their own contract. See [browser deployment and `profile.web`](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile).

## Inspecting the implementation

[How language features map to the implementation](../../../compiler/execution/reference/language-implementation.md) covers target resolution, type checker settings, values and effect rows in the typed AST and MIR, native value representations, and execution graphs. When checking output, verify the format version and which execution path produced it.
