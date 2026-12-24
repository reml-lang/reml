# Reml execution engine samples

`reml run --engine aot|llvm_jit`の共通fixture。AOTとJITの結果、stdout、diagnostic、auditを比較する。

- `scalar_zero.reml`: 最小entry / exit 0
- `string_array_runtime.reml`: String allocationとArray index。期待exitは30
- `println_runtime.reml`: runtime stdlib callとstdout capture。期待exitは0
- `std_math_runtime.reml`: `std.math` direct runtime symbol。AOT/JITとも期待exitは0

panic境界は、frontendのprelude解決に依存しないLLVM fixture
`tools/reml/tests/fixtures/orc-panic.ll`で検証する。executorはruntime panicを
`execution.program.panic`へ分類し、JIT compiler failureと分離する。

`llvm_jit`はfull distributionでsupportedであり、LLVM 19、host target、明示的な`jit` capabilityを必要とする。ORC featureや必要toolchainを含まないdeveloper buildでは`unavailable`と報告される。

```sh
reml run --engine aot tests/examples/execution/string_array_runtime.reml
reml run --engine llvm_jit --capability jit tests/examples/execution/string_array_runtime.reml
reml run --engine llvm_jit --jit-isolation in_process --inherit-env --capability jit tests/examples/execution/scalar_zero.reml
```

短い単一source unitは、fixture fileを作らず`-c`または同義の`--code`で実行できる。inline sourceもfile inputと同じfrontend・typed MIR・engine契約を通り、`--`以降はprogram argumentsとして保持される。

```sh
reml run --engine mir -c 'fn main() -> int { 0 }'
reml run --engine aot --code 'fn main() -> int { 0 }'
reml run --engine mir -c 'fn main() -> int { 0 }' -- arg1 -c
```

inline sourceの公開identityは`<command-line>`であり、outcomeには本文ではなくSHA-256を記録する。長いsource、複数module、package依存を持つprogramには従来どおりfileまたはprojectを使用する。詳細は[`reml` current guide](../../../docs/guides/tooling/reml-cli-current.ja.md#sourceの実行)を参照。

`llvm_jit`の既定はcrash/timeoutを隔離する`executor`である。external `lli`との比較時だけ`--jit-driver lli`を指定する。
