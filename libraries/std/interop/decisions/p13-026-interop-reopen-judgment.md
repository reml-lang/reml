# P13-026 Interop `Ptr` separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判断

- `Ptr<T>`はnullable・immutable・non-owningなopaque raw pointer tokenとして維持する。公開fieldは持たず、利用者のrecord literal構築とfield projectionを拒否する。
- 型parameterは`T` 1件を必須とする。`Ptr`と`Ptr<T, U>`はarity errorでfail-closedにし、pointee型identityをMIRとLLVM loweringまで保持する。
- bitwise copyはポインタ値だけを複製し、pointeeや外部allocationのownerをretain/releaseしない。dropはno-opであり、`Ptr<T>`自体にallocator/destructorを付与しない。
- nullは有効な`Ptr<T>`値だが`Option<NonNullPtr<T>>`と同一視しない。`require_non_null`だけが検証済み`NonNullPtr<T>`へ昇格し、nullでは`UnsafeErrorKind::NullPointer`としてfail-closedにする。
- 生成経路はborrow寿命内の`addr_of`、`from_option`、`span_as_ptr`または検証済みraw providerに限定する。現行frontendでは`std.interop.c.raw.*`を一律`effect {unsafe}`境界とし、`addr_of`を含む生成、整数復元、型cast、pointer arithmetic、dereferenceをpure関数から呼ばせない。公開型がopaqueであることを危険操作の免許にしない。
- contractのlayout ownerは実carrierに合わせて`runtime/src/runtime/unsafe_ops.rs`へ固定する。backend ownerは`compiler/analysis/src/semantics/mir.rs`、`compiler/backend/llvm/src/integration.rs`、`compiler/backend/llvm/src/codegen.rs`のpointer loweringとして台帳へ反映する。
- `Ptr<T>`はnative ABIで使えるが、それだけで全target supportを意味しない。frontend/MIR/macOS aarch64 AOTを実証し、Wasmは検証したpointer-only経路だけを昇格する。JIT/Linux/Windowsは未監査のまま非昇格とする。

## findingの解決先

| finding | 解決checkpoint |
|---|---|
| IP01〜IP02 | E1 仕様・型意味論 |
| IP03 | E2 frontend authority |
| IP04〜IP05 | E3 provider・owner・lowering |
| IP06 | E4 AOT・target |

この判断は`Ptr` 1型のshape、authority、provider owner、lowering、target availabilityを同期する限定reopenである。raw addressの公開field化、暗黙整数変換、pointee所有権の推測、unsafe検証なしの操作昇格、未監査targetのsupported化は許可しない。
