# MIR engine unsupported fixtures

loader/preflightが実行前にfail-closedとなることを固定するwire fixture。

| fixture | expected stable code |
| --- | --- |
| `dead_native.mir.json` | `execution.mir.native_unsupported` |
| `extern.mir.json` | `execution.mir.ffi_unsupported` |
| `pointer.mir.json` | `execution.mir.pointer_unsupported` |
| `async.mir.json` | `execution.mir.variant_unsupported` |

未到達branchのnative codeも許可しない。これらをnativeへ暗黙委譲する変更は禁止し、将来必要なら別engine IDのhybrid実行計画を作る。
