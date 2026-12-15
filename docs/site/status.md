# Current status

[日本語](status.ja.md)

Reml and its APIs are under development. See [Getting started](getting-started.md) to build from source. The information below covers `reml` 0.1.0 as tested on macOS arm64. Linux has not been verified for this source release.

## Execution engines

| Engine | Behavior | Requirements |
| --- | --- | --- |
| `mir` | Interprets typed intermediate representation | Frontend and CLI |
| `aot` | Compiles native code ahead of time | Frontend, CLI, both runtimes, and LLVM backend |
| `llvm_jit` | Compiles at run time | [ORC JIT build](../guides/tooling/macos-development-setup.md#5-ビルドと実行を確認する) and `--capability jit` at run time |

Check which engines and commands your installed version supports.

```sh
reml engine inspect --output json
reml commands inspect --output json
```

## Commands and limitations

`run`, `lsp`, `engine inspect`, and `commands inspect` are stable. The interfaces for `new`, `add`, `build`, `fmt`, `check`, and `test` are experimental and may change.

- Pass `--experimental-effects` to execute effect operations.
- The `mir` engine does not support `async` or `await`.

See the [CLI guide](../guides/tooling/reml-cli-current.md) and [execution modes](../../compiler/execution/reference/execution-modes.md) for details.

## Licensing

You can use the Reml implementation, documentation, books, examples, and C libraries under either [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE). See the [license scope](../../LICENSE) and [third-party notices](../THIRD_PARTY_NOTICES.md).
