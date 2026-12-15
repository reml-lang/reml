# WebAssembly examples

`wasm32-unknown-unknown` Core module、`wasm32-wasip2` WIT library、WASI 0.2 commandのtarget別fixed-pipeline sampleを置く。

- `core_collections.reml`: ゲスト内でタプルと配列を構築し、標準Listから先頭と残りを取り出す。host importは0件で、Core reactorは7を返す。
- `core_control.reml`: branch / call / recursion / integer arithmeticの結果をexit statusで検証するCore reactor smoke。
- `core_loop.reml`: mutable localとwhile loopを検証する。
- `core_numeric.reml`: float、boolean、比較、branchを検証する。
- `core_trap_divide_by_zero.reml`: integer divide-by-zeroをstructured Wasmtime trapとして扱うnegative smoke。
- `core_limit_fuel.reml`: 終了しない再帰をrunnerのfuel上限で停止するnegative smoke。
- `core_adt.reml`: constructor / payload / pattern matchをportable guest runtimeで検証する。
- `core_record.reml`: record allocation、field metadata、projectionを検証する。
- `core_option_result.reml`: option/result相当のvariant payload往復を検証する。
- `core_closure.reml`: closure environmentとindirect callを検証する。
- `core_string.reml`: target-sized string layoutとportable concatを検証する。
- `component_scalar_library.reml`: `pub fn`のscalar / string / list / record / variant / option / resultをWIT libraryとして公開する。
- `wasi_file_transform.reml`: Remlのbyte変換と`std.io.println`を使い、preopen内のfile transformを行うpractical command。
- `wasi-fixture/input.txt`: practical commandの追跡入力。`output.txt`は生成物であり追跡しない。
- `wasi_native_only_rejected.reml`: native-only `std.interop.c`がcompile-time target diagnosticになるnegative fixture。
- `wasi_limit_fuel.reml`: WASI commandのfuel / stack limitを検証するnegative fixture。

実行:

```bash
tools/reml/target/debug/reml run \
  --engine aot \
  --target wasm32-unknown-unknown \
  tests/examples/wasm/core_collections.reml
```

WASI commandのファイル変換には、公開するディレクトリと、adapterが使う標準ストリームおよび壁時計の権限を指定します。

```bash
tools/reml/target/debug/reml run \
  --engine aot \
  --target wasm32-wasip2 \
  --entry command \
  --host wasmtime \
  --wasi-preopen tests/examples/wasm/wasi-fixture::. \
  --capability wasi.stdio \
  --capability wasi.clock.wall \
  tests/examples/wasm/wasi_file_transform.reml -- input.txt output.txt
```

全sample / denial / resource limitの検証は `dev/examples/run_wasm_examples.sh` を使う。
