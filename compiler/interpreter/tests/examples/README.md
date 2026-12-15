# typed MIR interpreter samples

`reml run --engine mir`のpractical subsetを検証するsample。

- `scalar_calls.reml`: scalar、if、direct call。期待exitは15
- `closure_capture.reml`: lambdaとimmutable capture。期待exitは42
- `pattern_match.reml`: literal / variable pattern。期待exitは42
- `recursion.reml`: direct recursionとcall-depth budget。期待exitは55
- `tests/examples/execution/string_array_runtime.reml`: String / Array。期待exitは30
- `tests/examples/execution/std_math_runtime.reml`: typed `StdApiId` operation。期待exitは0
- `tests/examples/execution/println_runtime.reml`: captured console。期待stdoutは`reml-jit-stdout`
- `unsupported/`: native、extern、pointer、asyncのfail-closed wire fixture

```sh
reml run --engine mir compiler/interpreter/tests/examples/scalar_calls.reml
reml run --engine mir --profile deterministic --mir-trace \
  --mir-break-expr 0 tests/examples/execution/scalar_zero.reml
```

resource limitは`--mir-max-steps`、`--mir-max-call-depth`、`--mir-max-allocation-bytes`、`--timeout-ms`で指定する。step実行は`--mir-step into|over|out`と`--mir-step-reference-depth`を使う。

async/effect、plugin bootstrap、FFI、pointer、`inline_asm`、`llvm_ir!`はsilent
fallbackせずstable diagnosticで拒否する。
