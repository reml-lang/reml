# Reml WebAssembly build / run guide

## 1. Prerequisites

LLVM / Clang 19、LLD 19〜21と、repository内の frontend、backend、execution CLI を用いる。実versionはbuild前に検査され、成果物manifestへ保存される。

ネイティブ AOT と別の LLVM を使う場合は、`REML_WASM_LLC`、`REML_WASM_CLANG`、`REML_WASM_LD` に WebAssembly 用の実行ファイルを指定する。`REML_WASM_LLC` と `REML_WASM_CLANG` の省略時は従来の `REML_LLC` と `REML_CLANG` を参照する。環境変数で指定していない実行ファイルは PATH から解決する。`llc --version` と `clang --print-targets` に `wasm32` が表示される構成を使う。Windows 品質ゲートは Wasm 用に LLVM 19.1.3 の全ターゲット版を使用する。 Windows の検証記録

```bash
cargo build --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
cargo build --manifest-path tools/reml/Cargo.toml --bin reml
```

## 2. Core Wasm

pure programの portability確認には `wasm32-unknown-unknown` を使う。engineは既定の `aot`、入口はターゲットから決まる `reactor` を使える。

```bash
tools/reml/target/debug/reml run \
  --target wasm32-unknown-unknown \
  tests/examples/wasm/core_collections.reml
```

このtargetにはhost I/Oがない。`std.io.println` やnative FFIを使うとtarget diagnosticになる。

## 3. WIT library Component

```bash
tools/reml/target/debug/reml build \
  --engine aot \
  --target wasm32-wasip2 \
  --entry reactor \
  --keep-artifacts /tmp/reml-component-build \
  tests/examples/wasm/component_scalar_library.reml

tools/reml/target/debug/reml run \
  --engine aot \
  --target wasm32-wasip2 \
  --entry reactor \
  tests/examples/wasm/component_scalar_library.reml
```

`pub fn`だけがWIT公開候補である。公開名はlower `snake_case`、公開型は仕様のinitial WIT mappingへ収まる必要がある。

WITライブラリを継続してビルドするプロジェクトでは、`reml.toml` に次の設定を置き、`reml build .` や `reml run .` を使える。

```toml
[execution]
target = "wasm32-wasip2"
entry = "reactor"
```

## 4. WASI command: build

build はhost filesystemを開かない。成果物を確認する場合は明示 directoryを指定する。

WASIコマンドのプロジェクトでは、`[execution]` の `target` を `"wasm32-wasip2"`、`entry` を `"command"` にする。実行ホストは `reml run` で選ぶ。

```bash
tools/reml/target/debug/reml build \
  --engine aot \
  --target wasm32-wasip2 \
  --entry command \
  --keep-artifacts /tmp/reml-wasi-build \
  --capability wasi.args \
  --capability wasi.environment \
  --capability wasi.stdio \
  --capability wasi.exit \
  --capability wasi.clock.wall \
  --capability wasi.clock.monotonic \
  --capability wasi.random \
  --capability wasi.filesystem.preopen \
  tests/examples/wasm/wasi_file_transform.reml -- input.txt output.txt
```

主成果物は `module.component.wasm`、capabilityと実importの照合記録は `module.capabilities.json` である。保持するCore / Component buildには、target contract、toolchain、各段階のSHA-256、actual import / export、capability、validation、size、limitを収めた`manifest.json`（`reml.wasm-artifact/1`）も生成される。

## 5. WASI command: run

host grant はrun時だけ与える。`HOST::GUEST` の左右を省略しない。

```bash
tools/reml/target/debug/reml run \
  --engine aot \
  --target wasm32-wasip2 \
  --entry command \
  --host wasmtime \
  --wasi-preopen tests/examples/wasm/wasi-fixture::. \
  --wasi-stdin Z \
  --env REML_WASI_TEST=explicit \
  --capability wasi.args \
  --capability wasi.environment \
  --capability wasi.stdio \
  --capability wasi.exit \
  --capability wasi.clock.wall \
  --capability wasi.clock.monotonic \
  --capability wasi.random \
  --capability wasi.filesystem.preopen \
  tests/examples/wasm/wasi_file_transform.reml -- input.txt output.txt
```

`--inherit-env` はWASI commandで拒否される。network accessはinitial profileに存在しない。preopen外へ出る相対pathも拒否される。

## 6. Verification

`reml engine inspect --output json` の `wasm_targets` で、ターゲットと入口の組み合わせ、現在のツールチェーンで利用できない理由を確認できる。

```bash
dev/examples/run_wasm_examples.sh
cd tools/wasm-component-js && npm ci && ./run-component-interop.sh
```

前者はnative/Core differential、Core / library Component / WASI commandのartifact manifest、capability denial、preopen escape、resource limitを検証する。後者は同じlibrary Componentをjcoでtranspileし、Node.js hostとの相互運用を検証する。

## 7. Browser deployment

browser向けにはCore moduleをbuildし、bundler-neutral packageへ変換する。

```bash
cargo build --manifest-path tools/reml/Cargo.toml --bin reml
node tools/wasm-browser/package-browser.mjs \
  tests/examples/wasm/core_control.reml /tmp/reml-browser-package
```

出力は`module.wasm`、`loader.mjs`、`module.reml-source-map.json`、`package.json`である。targetは`wasm32-unknown-unknown`のままで、manifestの`deployment_profile`が`browser`になる。loaderはimport-free moduleだけを受理する。配信設定とChromium / WebKit E2Eは[browser profile README](../../../tools/wasm-browser/README.md)を参照する。

## 8. Current limitations

- Experimental supportである。
- commandのinitial `std.*` host bridgeは `std.io.println` とpractical command shimを中心とする。
- general WIT worldからのadapter自動生成は未実装である。
- network、threads、WASI 0.3 async、browser Web API guest importは未対応である。
