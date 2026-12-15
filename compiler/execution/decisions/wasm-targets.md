# Target / ABI decision record

現在の対応範囲は仕様・API 参照資料を優先します。

## 状態

- 更新日時: 2026-08-04 07:13 JST
- decision status: D1-D8採用
- 適用範囲: Reml sourceから生成するWasm guest artifact
- 非適用: 既存plugin hostの`reml.bytes.v1` private ABI

## D1. target contractを五軸に分離する（採用）

`compiler/contracts`に次の型を追加する。

- `ExecutionTargetArchitecture`
- `ExecutionTargetEnvironment`
- `ExecutionArtifactKind`
- `ExecutionEntryModel`
- `ExecutionHostProfile`
- `ExecutionTargetContract`

canonical build targetは`wasm32-unknown-unknown`と`wasm32-wasip2`である。LLVM内部ではp2を`wasm32-unknown-wasip2`として扱う。`browser`と`wasmtime`はbuild tripleではなくhost profileである。

既存`ExecutionRequest.target`はwire compatibilityの移行期間だけ残し、new pipelineは`target_contract`を正本にする。`target_contract=None`を恒久状態にせず、WP-02でbuild/run入口を移行する。

## D2. initial Wasm feature baseline（採用）

M1はLLVM 19の`wasm32-unknown-unknown` generic CPUで生成できるCore moduleを使い、追加`+feature`を既定有効にしない。

- memory32
- linear memory
- MVP-compatible scalar/control/function baseline
- linkerが必要とする最小table/memoryだけ
- LLVMのfunction pointer / closure loweringに必要なreference typesとbulk memory

reference types / bulk memoryはclosure fixtureが必要とするためinitial allowlistへ明示追加する。暗黙のtoolchain既定値にはせず、post-link feature auditを通す。SIMD、threads、EH、tail call、GC、memory64はinitial allowlist外とする。

## D3. DataLayoutをlayout正本にする（採用）

pointer size/alignmentは`DataLayoutSpec`から読む。LLVM DataLayoutでdefault pointer specificationが省略された場合はLLVM specificationのdefault 64/64を使う。

初期Wasm32内部表現:

- pointer: `ptr`, 4-byte size/alignment
- target-sized length: `i32`
- internal string: `{ptr, i32}`, 8-byte size、4-byte alignment
- parse result pair: `{ptr, ptr}`, 8-byte size、4-byte alignment
- runtime opaque handle: pointer-sized

Canonical ABIの`string` / `list` layoutとは別契約であり、component adapterがlift/lowerする。

## D4. Core reactor private export contract（採用）

M1のCore moduleは`--no-entry` reactorとする。初期bring-up exportはversioned allowlistで管理し、user-facing stable ABIとしない。

- user/library entry export
- linear memory（必要な場合だけ）
- adapterが必要とするallocator/reallocator（M2で確定）

compiler/runtime内部symbol、record/string/closure layoutをguideやsampleのpublic APIとして記述しない。

## D5. panic/unwindとnative escape hatch（採用）

- M1/M2のpanicはabort/trapへ変換する。
- native unwind ABIをWasmへ持ち込まない。
- `inline_asm`、arbitrary LLVM IR、native C FFI、dynamic linkingはcompile-time fail-closedにする。
- unsupported pathをhost/native executionへfallbackしない。

## D6. guest allocator / RC（採用）

既存native C runtimeからportable subsetを明示manifestで抽出し、wasm32 objectとしてbuildする。allocator / RC / pure value primitiveはlinear memory上で動作させ、WASIやbrowserのhost serviceは別import層とする。

Rust runtime crateのWasmtime plugin hostは`wasm_plugin_host` featureへ隔離し、guest buildは`--no-default-features`でhost engine dependencyを持たない。portable C subsetにlibc / PCRE2 / OS symbolが残る場合はlinkを許さず、必要なprimitiveだけをno-host実装へ置換する。

Gateはhost import 0、Wasmtime dependency 0、OS/libc/PCRE2 symbol 0、RC stress通過、binary size記録である。条件を満たせないprimitiveはM1のsurfaceから除外し、native実装をguestへ暗黙fallbackしない。

## D7. WIT package/world/toolchain（採用）

WIT package rootは`reml:program@0.1.0`とし、`command` worldと`library` worldを分ける。repository内の`.wit`を正本とし、generated bindingはsource digestとtool versionをartifact provenanceへ記録する。

初期exact pinはWasmtime 47.0.3、`wasm-tools` 1.255.0、`wit-component` 0.255.0とする。host runnerはWasmtimeの`component-model` / `runtime` / `cranelift`を必要最小featureで使う。component validation/metadata処理は同世代の`wasm-tools` crate群に揃え、version浮動を許さない。

p1 adapter経路は内部bring-upとしてのみ許可し、public targetを`wasm32-wasip1`へ固定しない。

## D8. debug/optimization/determinism（採用）

- debug: LLVM debug metadataとname sectionを保持する。source mapはM2必須条件にせず、未対応をmetadataへ明記する。
- release: LLVM optimizationを正準段とする。post-link optimizerは初期既定で無効にし、有効化時はtool/version/flagsを別段として記録する。
- deterministic: toolchain、flags、WIT、adapter、runtime、Core moduleのdigestをartifact provenanceへ保存し、timestampやhost絶対pathを成果物identityへ含めない。

debug/release双方でvalidationとimport auditを省略しない。size/startupの測定値はpromotion判断に使うが、ABIやvalidation policyを測定結果で切り替えない。
