# 契約・Gate・受入matrix

現在の対応範囲は仕様・API 参照資料を優先します。

## 1. 公開契約

### 1.1 `reml test`

`reml test --engine <ID> SOURCE`は、SOURCEをfrontendで検査しただけでは合格にしない。少なくとも次を区別する。

- `source_checked`: frontend検査が完了したか。
- `harness_accepted`: 入力を実行対象として受理したか。
- `main_executed`: main実行へ到達したか。
- `executed_count`: 実際に実行したsource/test case数。
- `assertion_count`: 観測できた表明数。観測不能な場合は0とし、推測で増やさない。
- `operation_count`: 観測できたテスト操作数。観測不能な場合は0とし、推測で増やさない。

mainをsmoke caseとして扱う段階では、source一件につき`discovered_count=1`、main終了まで到達した場合だけ`executed_count=1`とする。将来`std.tools.test` eventを回収できる場合は同じfieldへ実数を投影する。

### 1.2 engine availability

`support=supported`は、現在のhost・binary・toolchainでそのengineの公開run入口が利用可能であることを表す。全source-level feature、debug、traceが利用可能であることは意味しない。

`run_supported=true`でも要求Capabilityは免除しない。LLVM JITは`jit` capabilityを引き続き要求する。

### 1.3 配布profile

- `developer-minimal`: ORCを含まなくてよい。不足は`unavailable`として報告する。
- `distribution-full`: AOT、LLVM JIT、MIRの必要物を同梱し、三方式を`supported`として検証する。
- `book-validation`: `distribution-full`と同じfeature集合を使い、書籍fixtureと証拠を固定する。

## 2. RPE-G1 matrix

| case | engine | 期待 |
| --- | --- | --- |
| 正しいminimal main | MIR | check・harness・main実行、exit 0、executed 1 |
| 構文誤り | MIR | source check失敗、main未実行、executed 0 |
| main非0終了 | MIR | main実行、failed、program exit保持 |
| 利用不能engine | AOT/JIT | infrastructure error、main未実行、executed 0 |
| 存在しない入力 | 任意 | infrastructure error、executed 0 |
| filterで0件 | 任意 | `test.input.missing`、成功禁止 |

## 3. RPE-G2〜G4 matrix

| axis | positive | negative/boundary |
| --- | --- | --- |
| discovery | self-relative `bin/`・`lib/` | 明示envが非file、同梱物欠落 |
| AOT | minimal main exit 0 | runtime/llc/linker欠落 |
| ORC | isolated eager exit 0 | executor欠落、capability拒否、symbol拒否 |
| materialization | eager/lazyの共有結果 | materialization failure |
| inspect/run | 同じpreflightでavailable | 同じ不足code・phase集合 |
| build profile | distribution-full | developer-minimal feature off |
| host | aarch64 macOS、x86_64 Linux | 対象外hostは明示unavailable |

## 4. 書籍Gate

- V01の受理済みunitは実装Gate完了前にreopenしない。
- 通常の三engine成功と、意図的にruntimeを欠落させたAOT失敗を別fixtureとして保存する。
- 「三方式とも使える」と「本書ではMIRを使う」を別の主張にする。
- `reml test`の教材証拠はRPE-G1通過後に取り直す。
