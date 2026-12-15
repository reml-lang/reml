# Reml runtime

[日本語](README.ja.md)

The runtime manages values, memory ownership, and communication with external systems. When passing values between Rust and C, check which side calls the other and who releases each value.

## Components and call direction

- [src](src/lib.rs) is the entry point for `reml_runtime`. It incorporates standard API implementations and exports C ABI types and symbols.
- [core](core/README.md) defines values and operations shared by the runtime and FFI. Its standalone tests run without linking native libraries.
- [native](native/README.md) contains the C implementation, public headers, and tests used by [build.rs](build.rs), Make, and CMake.
- [ffi](ffi/README.md) is the independent `reml_runtime_ffi` crate for calling the C runtime from Rust.
- [abi/wit](abi/wit/) defines WebAssembly component boundaries. [wasm](wasm/) contains C support code and Rust crates for observing behavior.
- [hosts/adapter](hosts/adapter/README.md) handles host operations such as environment variables, files, and networking.
- [profiles](profiles/README.md) contains contracts and implementations for each execution profile. You can test [audio](profiles/audio/README.md) without input or output devices.
- [third_party](third_party/README.md) records differences between local dependency versions and those used by the current build.
- `examples/`, `benches/`, and `tests/` contain runnable examples, benchmarks, and integration tests respectively.

The runtime exposes APIs through `src/ffi/`. The separate `ffi/` crate calls C from Rust. The `src/native/` directory handles `std.interop.native` intrinsics and auditing, while `native/` contains the C runtime.

## Build and test

Run these commands from the repository root. The [default feature](Cargo.toml) is `iter_ffi_exports`. Enabling `metrics` excludes some ABI tests, so check both configurations.

```sh
cargo build --locked --manifest-path runtime/Cargo.toml
cargo test --locked --manifest-path runtime/Cargo.toml -- --test-threads=1
cargo test --locked --manifest-path runtime/Cargo.toml --features metrics --lib -- --test-threads=1
cargo xtask structure-check
```

If CMake still refers to an old source location, follow the [storage guide](../dev/storage/README.md), set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` to fresh output paths, and retry.

## Standard API responsibilities

The [standard library](../libraries/std/README.md) handles declarations, composition, conversion, and computation. The runtime manages [execution state and scheduling](src/runtime/), [ABI and ownership](src/stdlib/), [file operations](hosts/io/src/), and [profile permissions](profiles/README.md).

- When including external Rust sources, add repository-relative paths to the [source list](rust-sources.txt). Contract generation, duplicate ABI symbol checks, and JIT definition checks use this list. Exclude test copies and declarations.
- Generate `native/generated/` and `native/include/reml/stdlib/v3/` from contracts and track them in Git. Keep temporary build output in `native/build*`.

## Changing the C ABI

Keep shared types, constants, declarations, and re-exports in the [public entry point](src/lib.rs). Preserve public names, signatures, types, and feature conditions. Add implementations to the modules below. Avoid normal and build dependencies from the runtime to the frontend, backend, interpreter, or execution engines.

| Area | Implementation | What to check |
| --- | --- | --- |
| Value inspection and permissions | [inspect_abi](src/inspect_abi.rs), [schema_abi](src/schema_abi.rs), [capability_abi_decode](src/capability_abi_decode.rs), [runtime_bridge_abi](src/runtime_bridge_abi.rs) | Separate handle registration, data conversion, and permission checks. |
| Native values | [native_value_ownership](src/native_value_ownership.rs), [native_value_access](src/native_value_access.rs), [native_value_codec](src/native_value_codec.rs) | Separate retaining and releasing references, field access, and byte conversion. |
| Strings, numbers, and collections | [text_conversion_abi](src/text_conversion_abi.rs), [text_bytes_abi](src/text_bytes_abi.rs), [lowering_scalar_abi](src/lowering_scalar_abi.rs), [collections_iter_owner](src/collections_iter_owner.rs) | Preserve the order in which iterators and private state are released. |
| Diagnostics and auditing | [diagnostic_payload_abi](src/diagnostic_payload_abi.rs), [audit_context_abi](src/audit_context_abi.rs), [diagnostics](src/diagnostics/mod.rs), [diagnostics_fallback](src/diagnostics/diagnostic_api.rs) | Separate event recording from diagnostic construction. Test both feature configurations. |
| System, I/O, and concurrency | `src/*_abi.rs` | Manage tasks, processes, and streams on the host side. |
| Tests | [runtime_tests](src/runtime_tests/), module unit tests | Check ownership, release, and rejection behavior. |

## std.parse and FFI

See the [library implementation and tests](../libraries/std/parse/README.md) for composition, recovery, and execution plans. The runtime handles [FFI and handles](src/parse/ffi.rs) and [writing profiling results to files](hosts/io/src/parse_profile.rs). The [existing Rust module](src/parse/mod.rs) exposes public types.

Preserve public paths, type layouts, exported symbols, and rejection and panic conditions at the [FFI entry point](src/parse/ffi.rs). Put private implementations in the following modules.

| Area | Implementation | What to check |
| --- | --- | --- |
| Handles | [parser_handles](src/parse/ffi/parser_handles.rs), [registered_handles](src/parse/ffi/registered_handles.rs) | Track registration and ownership separately. The last owner releases the execution plan. |
| Execution plans | [runtime_plans](src/parse/ffi/runtime_plans.rs), [runtime_plan_execution](src/parse/ffi/runtime_plan_execution.rs) | Manage IDs during registration and check inputs and limits at run time. |
| Callbacks | [callback_carriers](src/parse/ffi/callback_carriers.rs), [callback_host](src/parse/ffi/callback_host.rs), [plan_value_projection](src/parse/ffi/plan_value_projection.rs) | Preserve call order, cleanup order, and output type checks. |
| Results and diagnostics | [result_ownership](src/parse/ffi/result_ownership.rs), [error_ownership](src/parse/ffi/error_ownership.rs), [span_codec](src/parse/ffi/span_codec.rs), [result_records](src/parse/ffi/result_records.rs) | Separate result and diagnostic ownership, position conversion, and record construction. |
| Settings and input | [run_config](src/parse/ffi/run_config.rs), [config_profiles](src/parse/ffi/config_profiles.rs), [lexer_output](src/parse/ffi/lexer_output.rs), [stream_runtime](src/parse/ffi/stream_runtime.rs) | Manage lexer caches and stream state separately. |
| Parser construction and execution | `*_parsers.rs`, [operator_builder](src/parse/ffi/operator_builder.rs), [recursive_parser](src/parse/ffi/recursive_parser.rs), `*_runner.rs` | Preserve input order, commit points, and return value ownership. |
| Tests | Module `*_tests.rs` files, [public FFI tests](ffi/tests/), [runtime tests](tests/) | Run tests that share a registry serially. |

Run `cargo xtask structure-check` to check file placement and dependencies. Pass only the required values, callbacks, and settings through the FFI. Avoid directly including private implementations from other crates.
