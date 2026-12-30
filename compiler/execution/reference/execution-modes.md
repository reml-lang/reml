# Reml 実行モード契約

AOT（事前コンパイル）、LLVM JIT（実行時コンパイル）、型付き MIR インタープリタは、共通の入力と実行結果の形式を使う。以下ではこの三つの実行方式をエンジンと呼ぶ。エンジンごとの実装と共有契約に差がある場合は、本書と `reml_contracts::execution` の版付き契約を優先する。

- 実行方式と入力は[エンジンと実行条件](#2-engineとprofile)、[ソース入力](#21-source入力)を参照する。
- 実行前の照会や実行後の監査には、[実行結果の形式](#10-descriptor--outcome-v2)、[診断カタログ](#8-実行診断カタログ)、[有界測定](#11-有界測定report)を使う。
- 方式ごとの制約は、[AOT](#4-aot基準レーン)、[LLVM JIT](#7-llvm-jit境界)、[型付き MIR インタープリタ](#9-typed-mir-interpreter契約)を参照する。Wasm の成果物とホストの組み合わせは[WebAssembly ターゲット](../../backend/wasm/reference.md)に従う。

配布構成で選べるエンジンと、選んだエンジンで使える機能は、それぞれの対応範囲を確認する。独立パッケージが提供する `profile.*` の API は[ランタイムプロファイルの一覧](../../../docs/reference/execution/README.ja.md#ランタイムプロファイル)から参照できる。

<a name="2-engineとprofile"></a>

## エンジンと実行条件

engineは実行方式、execution profileは実行時の条件を選ぶ。正準engine IDは次の3つである。

| engine ID | 実行方式 |
| --- | --- |
| `aot` | AOT。事前にコンパイルした成果物を実行する |
| `llvm_jit` | LLVM JIT。LLVM moduleを実行時にコンパイルする |
| `cranelift_jit` | Cranelift JIT（オプトイン `--features cranelift-jit`）。LLVM非依存・子プロセス分離で型付きMIRの対応サブセットを実行時にコンパイル・実行する |
| `mir` | typed MIR interpreter。型検査済みMIRを解釈実行する |

利用者向けCLIは `reml`、engineを明示する正準構文は `reml run --engine <ID>` とする。

ローカル実行で省略した場合は、targetが `native`、engineが `aot`、execution profileが `normal` になる。選んだengineが利用できない場合は、必要なツールや配布構成を診断して実行を止める。Wasmの入口は [Wasmのtarget契約](../../backend/wasm/reference.md#2-target-model) に従う。

Phase 1の検証入口 `reml_execution_aot` は内部toolとしての位置付けであり、現在の公開入口は `reml run` である（実行モード拡張closeout）。

`reml run` の正準 execution profile ID は `normal`、`deterministic`、`debug`、`const` とする。パッケージの公開 API を有効にする `profile.*` の条件は、[ランタイムプロファイルの各文書](../../../docs/reference/execution/README.ja.md#ランタイムプロファイル)に従う。

package buildの `--profile dev|release|custom` はビルド設定を選ぶ別の型である。同じ `--profile` というoption名でも、異なるcommand contextの値へ暗黙変換してはならない。

test用コードを生成するかどうかも、実行時のprofile選択とは区別する。

実行要求には選択した値を使う。outcome v2の `selection` と、両版のoutcomeの監査イベント `execution.selection` には、target、engine、execution profile、入口、hostの値と出所を保持する。出所は `default`、`cli`、`project`、`target` のいずれかで、`target` はターゲットから決まった値を表す。実行前に組み合わせを拒否する場合は診断の `details.options` に関連する指定を記録する。

ビルド・実行のoutcomeに含まれる `execution.target_resolution` は、照会と共通のターゲット解決結果を保持する。同イベントの `build_profile` と `execution_profile` はコンパイル条件と実行条件を表す。 `execution.toolchain.versions` はCLI自身の版に加え、利用したエンジンで取得できたツールの版を示す。プロファイルの `runtime_revision` と `stdlib_version` は選んだ定義の値として保持する。 [ターゲットの探索順と出所](../../../tools/reml/reference/package-manager-cli.md#13-クロスコンパイル支援)

### 配布構成と利用可否

full distributionでは、3 engineをいずれも `support=supported` かつ `run_supported=true` として提供する。

最小developer buildなど、ORC featureや必要なtoolchainを含まない構成では、該当engineを `unavailable` とし、`unavailable_reason` とstable codeを返す。

descriptor v2では利用不能の理由をproblem集合として表し、v1への射影では最初のproblemから理由とcodeを得る（[データ形式](#10-descriptor--outcome-v2)）。利用不能なengineから別のengineへのsilent fallbackは禁止する。

このengine単位の利用可否と、個々の機能・targetの対応範囲は別に確認する。たとえばengineが利用可能でも、第一級testの選択中のlaneや実行対象が未対応なら、その拒否を成功や別engineの実行へ置き換えてはならない。

### 第一級テストの実行

`TestDecl` は、言語の `test` 宣言を表す。

全engineは同じdiscovery descriptorとstable test IDを入力とする。第一級test laneの既定execution profileは `deterministic` とし、`normal` は利用者が明示した場合にだけ選ぶ。

通常buildはtest本体とhidden harnessを生成しない。test profileでだけ、testの内部呼出し入口であるharnessを `__reml_test_<stable-id-sha256-prefix>` というprivate internal symbolとして生成する。利用者が書いたtest identifierをそのままlinker symbolとして公開してはならない。

ここでのtest profileはtest用MIRを生成する文脈であり、上記4つのexecution profile IDに5つ目のIDを加えるものではない。

IDとharnessの詳細は[第一級testの確定契約§3](../../../spec/boundaries/decisions/first-class-testing.md#3-stable-idpathharness)を参照する。

新規出力のハーネス名には、安定したテストIDのSHA-256先頭128 bitを小文字の16進数32桁で使う。`reml.test-discovery/1` のSchemaは過去に保存された24桁形式の一覧も受け付ける。失敗テストの再選択には、保存されたテストIDを使う。 ハーネス名の照合

test timeout、suite timeout、runner infrastructure timeout、cleanup timeoutは別々の予算として扱う。

deterministic hostは、seed付き乱数、virtual monotonic clock、seed固有のvirtual temp root、明示environment allowlistをtestごとに初期化する。MIR laneはstep・allocation・recursion・wall-timeの予算を持ち、native AOT laneはtestごとにprocessを分ける。

利用できないエンジンまたはターゲットは、テストの v2 結果で `unsupported` と安定した診断コードを返す。対象の選択、安定したテスト ID の構成、結果を受け取る形式は[第一級テストの発見・選択・実行結果](../../../tools/reml/reference/package-manager-cli.md#7-reml-test-第一級test選択契約)に従う。

<a name="21-source入力"></a>

### ソース入力

`reml run` は次のうち一つをソース入力として受け付ける。

| 入力 | 実行する対象 |
| --- | --- |
| ソースファイル | 指定したソースを入口とする。 |
| プロジェクトディレクトリ | `reml.toml` を読み込み、解決したプロジェクトのエントリーとモジュールを使う。 [マニフェストの検証順](../../../tools/reml/reference/package-manager-cli.md#21-ロードシーケンス) |
| `-c <code>` または `--code <code>` | 渡した一つのソース単位を実行する。 |

入力の省略、パスとインラインソースの併用、インライン指定の重複、オプションの値の欠落は、終了値 `2` の使用法エラーとする。

`--` 以降はprogramの引数なので、その中の `-c` をsource指定として解釈してはならない。

`reml build` はinline sourceを受理しない。

inline sourceにも、通常のfrontend、typed MIR、選択したengine、Capability、outcomeの契約を適用する。

専用parserや簡易type checkerを設けたり、別のengineへfallbackしたりしてはならない。

空文字列や不正なsourceかどうかの判定もfrontendへ委ねる（[inline入力の確定契約](../decisions/inline-source.md)）。

engineへ渡す際には、inline sourceを管理対象の一時fileへ物理化する。この一時fileは実行要求の処理に必要な期間だけ保持し、処理後に解放する。

利用者に示す名前や識別情報は、物理pathと分けて次のように定める。

| 用途 | inline sourceの扱い |
| --- | --- |
| 表示名・debug source・outcome v2の `logical_id` | `<command-line>` |
| content identity | 受理したUTF-8 bytesのSHA-256。改行やUnicode表現を正規化してから計算するものではない |
| project metadataの探索起点 | 起動時のworkspace。一時fileのdirectoryを起点にしない |
| 診断・breakpointの位置 | frontend診断は `<command-line>:line:column`、MIR source breakpointは `<command-line>:LINE` |

一時pathとinline source本文は、outcome、event stream、audit、cache metadataへ記録してはならない。

file入力については、既存のpath、identity、cacheの契約を変更しない。

<a name="22-実行時の資源制限"></a>

### 実行時の資源制限

`reml run` の `--memory-limit` には正のバイト数（例 `536870912`）、MiB単位（例 `512MiB`）、物理メモリに対する割合（例 `25%physical`）、実行環境の上限に対する割合（例 `25%effective`）を指定できる。実行環境の分母は、物理容量とコンテナなどの上限の小さい方である。`--cpu-quota 25%` はスケジューラの並列幅を分母とし、端数を切り上げた枠数を上限とする。指定可能な割合はメモリが1〜100%、CPUが5〜100%である。CPU時間のOS制限は別の量として扱う。

```sh
reml run --engine mir --memory-limit 25%effective --cpu-quota 25% app.reml
```

MIRではメモリ上限を計上した割り当ての合計に適用する。`--mir-max-allocation-bytes` も明示した場合は小さい方が適用される。Wasmtimeではゲストの各線形メモリに適用する。いずれもホストプロセス全体のメモリ量とは別に計る。現在のMIRとWasmtimeの実行経路は単一枠で動作する。ネイティブ LLVM AOT の実行時には `--cpu-quota` を [標準ライブラリの並列処理](../../../libraries/std/concurrency/reference.md#18-添字と区間を使った並列処理) のコールバック実行枠に適用する。LLVM JIT、ビルドのみ、その他のネイティブ AOT 経路で資源制限を指定した場合と、ネイティブ LLVM AOT でメモリ制限を指定した場合は `execution.resources.unsupported` を返す。

監査イベント `execution.resource_limits` は、宣言、使用した基準値と出所、正規化結果、実際に適用した上限を示す。分母が取得できない場合は `execution.resources.missing_baseline` と型付きの理由 `MissingBaseline` を返す。macOSの物理容量には `hw.memsize`、Linuxには `/proc/meminfo` を使う。Linuxの環境上限にはプロセスに適用されるcgroupメモリ上限を使う。型付きの資源宣言と計画内での適用は[標準ライブラリの資源API](../../../libraries/std/concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)を参照する。

<a name="1-共有境界"></a>

## 共通の入力と互換性

すべてのengineは、通常のfrontendのparser・type checkerを通って生成されたtyped MIRを入力とする。

JITやinterpreterが別の型検査を定義したり、標準API ID、effect operation ID、runtime operation IDを独自に定めたりしてはならない。engineで未対応の機能を、別の意味やIDを割り当てて実行することはできない。

実行時に照合する互換性情報は次の4項目である。schemaやABIの初期正準値と、その処理系のcompiler versionを組み合わせて使う。

| 項目 | 正準値・照合対象 |
| --- | --- |
| MIR schema | `frontend-mir/0.8` |
| execution contract | `reml-execution/0.1` |
| checked runtime ABI | version `1` |
| compiler version | 実行側が期待するcompiler versionとの一致 |

コンパイラと実行側は、この4項目を `ExecutionCompatibility` として共有する。

MIR 本体はターゲット契約 `reml-backend-mir` 0.4 を持つ。処理系は読み込み時に MIR の版とターゲット契約を照合する。依存コード成果物の内包 MIR にも同じ版を適用する。

いずれか一つでも実行側の期待値と異なる場合、処理系は後続段階を起動せず拒否する（fail-closed）。値の欠落や不一致を推測で補い、実行を続けてはならない。

### 互換性の診断

不一致を検出した項目に応じて、対応する診断コードを返す。

| 条件 | code |
| --- | --- |
| execution contract不一致 | `execution.contract.version_mismatch` |
| compiler version不一致 | `execution.compiler.version_mismatch` |
| MIR schema不一致 | `execution.mir.schema_unsupported` |
| runtime ABI不一致 | `execution.runtime.abi_mismatch` |

<a name="3-実行要求と結果"></a>

## 実行要求と結果

実行要求は、少なくとも[互換性の版情報](#1-共有境界)、engine、execution profile、target、typed MIRの所在、programの引数、明示的な環境変数を持つ。

何をどの条件で実行するかを、engine側の暗黙の選択だけに依存させない。

実行結果は、少なくとも次の情報を持つ。

- engine、execution profile、target、互換性version組
- 終了種別とexit status
- stdout、stderr
- stable codeを持つdiagnostic
- engine/profileと段階完了を含むaudit
- frontend、backend、object生成、link、executeの時間内訳

### 終了種別と CLI の終了値

終了種別は次の5つから選び、CLIのprocess終了値へ対応付ける。

program自身の非0終了とcompiler/toolの失敗は、同じ終了種別にしてはならない。

| 終了種別 | CLIのprocess終了値 |
| --- | --- |
| `exited` | programのexit statusを保持する。非0でもprogram自身の終了として扱う |
| `signaled` | `128 + signal` |
| `timed_out` | `124` |
| `rejected` | `1` |
| `internal_failure` | `1` |

同じCLI終了値1でも、programの非0終了、実行前の拒否、内部失敗はoutcomeの終了種別とdiagnosticで区別する。

source指定の不備によるusage errorの終了値2は[ソース入力](#21-source入力)の規則に従う。失敗の診断分類は[実行診断カタログ](#8-実行診断カタログ)を参照する。

### プログラム出力とプロトコル

プログラムの標準出力・標準エラーと、CLI の機械可読出力は別の経路で受け取る。

| 受け取る情報 | 出力先 |
| --- | --- |
| プログラム自身の出力 | プログラムの標準出力・標準エラー |
| 最終結果の `ExecutionOutcome` | `--outcome PATH` で指定したファイル |
| 実行イベントの `ExecutionEvent` | `--event-stream PATH` で指定したファイル |

構造化した終了種別や診断は、対応する出力ファイルを読む。プログラムの標準出力に CLI の JSON を混在させてはならない。

<a name="10-descriptor--outcome-v2"></a>

## 利用可否と実行結果のデータ形式

### エンジン情報（descriptor）

`reml.execution.engine-descriptors/2` は、engineを利用できない原因を `availability_problems` の集合として返す。単一のmessageへまとめず、検出段階を示す `phase`、stable `code`、担当component、利用者が再試行できるかを返す。

共有型とwire形式は[descriptor v2 Schema](../schemas/execution-engine-descriptors-v2.schema.json)と[確定したv2移行契約](../decisions/RIECH-D002-execution-schema-v2.md)を参照する。

`engine inspect` と `run` は、同じ担当による実行前検査（preflight）を使わなければならない。ORC feature未組込み、executor不在、LLVM/toolchain不在、Capability拒否を、`orc_unavailable` 一種類へ丸めてはならない。

現行の共有型は problem 集合から `support` と `run_supported` を導出し、v1投影では先頭problemのcodeとmessageを保持する。

`engine inspect --output json` は、既存の `std.parse` 提供表を `std_parse_availability` に投影する。Schema では任意フィールドとし、この投影を含まない既存の v2 出力も受理する。投影の出所と操作別の状態は `std.parse` の提供契約に従う。 [公開提供範囲](../../../libraries/std/parse/reference.md#01-current-engine-availability)

`wasm_targets` には、AOTが扱うWasmのターゲット・成果物・入口と `run` のホストを示す。環境に必要なツールやバージョンの不足は `availability_problems` に記録する。実行前検査も同じWasmツールのバージョン判定を使う。

> **実装との照合。** 現行の共有型と Schema の項目は `phase`、`code`、`component`、`message`、`required`、`actual` である。再試行の可否を表す方法は課題 F157で確認する。

### 実行結果（outcome）

`reml.execution.outcome/2` は、次の軸を別fieldで保持する。実行方式、実行先、入力と成果物の同一性、実行結果、観測の完全性を、一つの成功・失敗値へまとめない。

wire形式は[outcome v2 Schema](../schemas/execution-outcome-v2.schema.json)に従う。

| 軸 | 保持する情報 |
| --- | --- |
| 実行方式とprofile | engineとexecution profile |
| 実行先と成果物の形式 | target contract、artifact kind、entry model、host profile |
| content identity | request、source/MIR、artifact、manifest、execution/Capability profile、effective grantのidentity |
| 実行結果と段階 | termination、diagnostic、stage duration |
| stdout/stderrの取得状態 | captured byte数、discarded byte数、完全性、適用上限 |
| 資源の制限と観測 | memory、timeout等のresource ceiling、観測値、非適用の場合の理由 |

native subprocessのstdout/stderrは、既定で**それぞれ1 MiB**までを保持する。上限に達した後もpipeをEOFまで読み続ける。

超過分を破棄した場合は、そのbyte数と `complete=false` を記録する。この出力制限だけを理由にprogramの終了状態を書き換えてはならない。

完全な出力の一致が必要なtestは、`complete=true` も確認する（[出力取得の確定契約](../decisions/RIECH-D003-grant-capture-component-promotion.md#2-output-capture)）。

### v1 との互換

v1 readerとprojectionは互換用に維持する。

ただし、v1に存在しないidentityを推測して補ってはならない。v1からv2へ移す場合、不在のidentityや取得状態はunknownとして保持する。

v2からv1への投影では情報が失われるため、その投影だけから元のv2の情報を復元できるとは扱わない。

<a name="6-初期support環境"></a>

## ネイティブツールチェーンと配布

本節は、compile-runとLLVM JITの初期native実行環境を定める。

| 環境 | 初期の扱い |
| --- | --- |
| x86_64 Linux・aarch64 macOS | support対象 |
| x86_64 macOS・Windows | 評価対象。上記と同じ対応完了を意味しない |
| cross targetの実行 | この初期native実行契約では未対応 |
| LLVM | major 19。正準 ORC の最低バージョンは [LLVM JIT](#7-llvm-jit境界) に従う |

LLVM majorの不一致や必要なtoolの欠落は、test skipで隠さず、構造化されたenvironment failureとして返す。対応方針と、現在のhost・binary・toolchainで利用できるかの検査は区別する。

WebAssemblyのtarget・artifact・host条件は[WebAssembly ターゲット](../../backend/wasm/reference.md)で扱う。

配布toolchainでは、`reml` と同じ `bin/` にfrontend、backend、`opt`、`llc`、linker、ORC executorを置く。native/Rust runtimeは隣接する `lib/` に置く。

公開CLIの探索優先順位は次のとおりである。

1. 環境変数による利用者の明示override。
2. 実行中の `reml` の位置を起点とする同梱配置（self-relative配置）。
3. repository内の開発用配置。
4. system tool。

`engine inspect` と `run` は同じ探索・preflightの結果を使用し、見つけたpathだけを対応完了の証拠としてはならない。

配布構成と利用可否の条件は[公開engine対応の確定契約](../decisions/engine-support.md)も参照する。

<a name="5-mir意味論とruntime-operation"></a>

## MIR の意味とランタイム操作

MIRの各variantについて、意味を担当するowner、導入phase、MIR engineの対応区分を `reml_contracts::execution::MIR_EXECUTION_SEMANTICS` に定める。

engineごとに別の対応表を正本としてはならない。

| 対応表のfield | 意味 |
| --- | --- |
| `node` | 対象となるMIRの式・文のvariant |
| `owner` | そのvariantの実行意味論を担当する共有機能またはnative policy/backend |
| `first_phase` | 実行モード実装計画での導入phase。execution profileとは異なる |
| `mir_engine` | MIR engineの対応区分。`required`、`experimental`、`unsupported`、`reject`を区別する |

対応表の区分は、すべての機能・targetの実行検証が済んだことを示す印ではない。

`unknown` は実行せず拒否する。

`unsafe`、`asm`、`llvm_ir` は初期MIR engineでは未対応とし、AOT/JITではnative policyとbackendが担当する。

明示した多相関数型では、MIRの `callable_layout_types` にラムダが束縛する型変数と、間接呼び出しで具体化した型引数を宣言順に記録する。生成時に固定した型のレイアウト表はクロージャの環境が保持し、呼び出し時の表は呼び出し中に借用する。実行する各ツールは、この情報を含むMIRを同じ版の共有契約で読む。 [関数型の型パラメータ](../../../spec/values/type-inference.md#a3-型変数とスコープジェネリクス)

注釈のない `let` で生成結果を一般化する場合、MIRの `factory_layout` は、生成時に空けておく型引数の位置を生成呼び出しに記録する。利用位置では、空けた位置につき具体化した型を記録する。位置は生成関数の型引数の宣言順に従う。同じ関数値を複数の型で利用でき、単相の引数や束縛に渡す場合も生成処理の評価は一回である。

runtime operationのIDは、正準manifest keyから `RuntimeCallId` を導出する。

標準APIを識別する `StdApiId` は正準pathから導出し、direct native symbolへの対応は同じ共有契約で解決する。runtime symbolと標準APIのdirect native symbol表の正本は `reml_contracts::execution` であり、engineごとの数値ID表を新設してはならない。

対応表の導入phaseと、現在のfeature capability・実行対応の表示は区別する。effect昇格後の表示の同期は、SRR台帳F156で照合を継続する。

## エンジンごとの実行契約

<a name="4-aot基準レーン"></a>

### AOT の基準経路

実行まで行うAOTの正準順序は `frontend -> backend -> llvm_object -> link -> execute` である。入力をfrontendで検査し、backendからLLVM object生成・linkを経て、得た成果物を実行する。

差分検証ではAOTの結果を基準とし、他のengineも同じ結果envelopeへ正規化して比較する。

AOT実行計画のコンパイル部分は、先頭の4段階 `frontend`、`backend`、`llvm_object`、`link` をこの順で持つ。`execute` はその後のprogram実行段階である。

固定段階の欠落、余剰、順序変更は `execution.aot.pipeline_invalid` で拒否し、無効な計画の段階を起動してはならない。

版や ABI の不一致は[互換性の診断](#互換性の診断)に従う。

<a name="41-cli-で選ぶ代替ネイティブ-aot"></a>

#### CLI で選ぶ代替ネイティブ AOT

`reml build` と `reml run --engine aot` のネイティブ対象では、コード生成を `--backend llvm|qbe|cranelift`、リンカを `--linker default|lld|mold` で独立して選べる。省略値はそれぞれ `llvm` と `default`。既定値の組み合わせには [AOT の正準段階](#4-aot基準レーン)と既存のプラットフォーム別リンク設定を適用する。

QBE の段階は `frontend -> backend -> qbe -> assemble -> link` で、`assemble` は `llvm-mc` を使う。Cranelift の段階は `frontend -> backend -> link` で、`backend` がホスト用のオブジェクトを直接出力する。選択は CLI が内部で構築する計画に適用し、外部から読み込む AOT 実行計画には [AOT 計画の固定順序](#4-aot基準レーン)を適用する。各段階を outcome の監査に記録し、既定値以外の選択は `execution.native_aot_toolchain` として記録する。

`--target native` は macOS と GNU 系 Linux の x86-64・arm64、および Windows MSVC x64 のホストを対象とする。macOS の選択構成は最小 OS 15.0 の Mach-O を使い、x86-64 の選択構成ではリンカに ad hoc 署名を要求する。Linux は ELF64 を使い、x86-64 の C 呼び出しは System V AMD64 ABI、arm64 は AAPCS64 に従う。Linux の代替構成の実行ファイルは PIE としてリンクする。Windows の選択構成は Microsoft x64 ABI の COFF オブジェクトと PE 実行ファイルを使い、ASLR と NX を要求する。Windows の同期 C コールバックはコード生成時に拒否する。

macOS では `--linker lld` が `ld64.lld`、`--linker mold` が `ld64.mold` を選ぶ。Linux ではそれぞれ `ld.lld` と `mold` を選ぶ。Windows の既定リンカは clang-cl が選ぶ `lld-link.exe` で、明示した `--linker lld` は優先する探索先を指定する。Windows の `--linker mold` はコンパイル前に拒否する。キャッシュは選択したコード生成・リンカを既定経路から区別する。Windows で vcpkg または `reml.exe` の配置先から PCRE2 のインポートライブラリを選んだ場合は、その内容をキャッシュキーに含める。取得した DLL は実行ファイルとともに成果物とキャッシュへ保存し、キャッシュ再利用時に内容を照合する。エンジンの通常の利用可否表示は既定経路を基準とし、代替経路のツールは選択した時点で確認する。 [探索用の変数と導入手順](../../README.md)

##### LLVM IR への経路

ネイティブ AOT の `--backend llvm` では `--llvm-route direct|mlir` を指定できる。既定の `direct` は型付き MIR から直接 LLVM IR を生成する。`mlir` は macOS arm64 と GNU/Linux x86-64 向けの実験経路で、`backend` 段階内で MLIR を経由する。後続の `llvm_object` と `link` は共通。MLIR のみ `--mlir-passes conversion|optimize` を受け付ける。既定の `conversion` は標準変換を行い、`optimize` はその前に追加パスを適用する。両方でループの取消しを確認する。

MLIR で受理する範囲は[対応表](../../backend/llvm/decisions/mlir-support.md)にまとめる。公開 Reml 関数では `i32`、`u32`、`i64`、`u64`、`f64` の署名と単位型の戻り値を扱い、単位型は直接 LLVM と同じ null ポインタを返す。対応する C 呼び出しは0〜2引数で、単位型の戻り値は C の `void` になる。関数値の捕捉や効果ハンドラは対応表の条件を満たす入力に限る。効果構文の有効化と借用検査はフロントエンドで共通に行う。

`--llvm-route` と他バックエンド・非 AOT・Wasm の組み合わせ、および直接経路の `--mlir-passes` は `execution.target.combination_unsupported` で拒否する。MLIR ツールの欠落・版不一致、[未対応の入力](../../backend/llvm/decisions/mlir-support.md)で経路を切り替えない。MLIR のツール探索は明示選択時に限る。実行計画の選択は既定も含めて outcome の `execution.native_aot_toolchain` に記録し、LLVM の場合は `llvm_route` を含める。MLIR ではツールのパス・版とパス列、取消し確認の有無も記録する。実行キャッシュは経路、MLIR ツールの実体と版、パス列、取消し確認の有無を区別する。直接経路の明示と省略は同じキーになる。経路を含める以前の LLVM AOT キャッシュは初回に作り直す。

##### 対応する型と式

入力は既存の型付き MIR とし、代替コード生成は `fn main() -> i64`、`i8`〜`i64`・`u8`〜`u64`・`f32`・`f64`・`string`・`char`・真偽値・単位値、検査付き整数演算、浮動小数点の四則演算と単項負号、比較、局所束縛と代入、条件分岐と `while`、直接呼び出しを対象とする。範囲外の MIR は `execution.aot.backend_unsupported` として拒否し、リンクを起動しない。標準 API は型検査が確定した正準 ID で識別する。

固定幅整数では `+`、`-`、`*`、`/`、`%` と比較に、型の幅と符号を用いる。整数・`f32`・`f64`・`bool` の間と、整数から `char` への明示変換は、[数値型の変換規則](../../../spec/README.ja.md#値式型) に従う。範囲外の整数変換は `E7101`、浮動小数点から整数への変換で NaN・無限大・範囲外の場合は `E7102`、不正な `char` への変換は `E7103` を報告する。浮動小数点の比較では、NaN との `!=` が真になり、等値と順序の比較は偽になる。

型付き MIR の整数リテラルは `kind: "int"` と数値の `value` を使う。`value` は `i64` の最小値から `u64` の最大値までを正確に表し、式の型が幅と符号を指定する。ソースの値域違反は frontend で診断する。

`string` はリテラル、`+` による連結、`==` と `!=` による比較、`std.io.println` の引数に使える。ランタイム境界では UTF-8 のデータポインタとバイト長を渡す。Microsoft x64 ABI で値渡しする `reml_string_t` の引数と戻り値には、呼び出し側が確保した一時領域を使う。直接呼び出しの文字列引数は借用し、文字列の戻り値の所有権は呼び出し側へ渡す。局所束縛のコピー、代入、スコープの終了時には既存の文字列 retain／release ABI を使う。

対応する型を要素とするタプルは、構築、番号による射影、局所束縛・代入、条件分岐の結果、直接呼び出しの引数・戻り値に使える。タプル要素はソース順に評価する。型付き MIR では `kind: "tuple"` の `elements` が各要素の式 ID を順に保持する。タプルのランタイム表現は要素の所有権を持つ参照カウント付きの値で、文字列や入れ子のタプルの射影結果も独立した所有権を持つ。`let (key, _) = pair` のようなタプル分解では、束縛した要素の所有参照を保持し、`_` で省略した要素はタプルとともに手放す。

対応する型をフィールドに持つレコードは、構築、名前による射影、局所束縛・代入、条件分岐の結果、直接呼び出しで扱える。同じ入力内で型付き構築式を持つ名前付きレコードと、型にフィールドが含まれる構造レコードが対象となる。初期化式はソース順に評価し、ランタイムにはフィールド名の昇順で格納する。文字列、タプル、レコードを射影した結果は独立した参照を保つ。

`&&` と `||` は左辺を先に評価し、結果が確定していないときに右辺を評価する。

##### パターン照合と配列

型引数のない利用者定義の直和型は、コンストラクタの直接呼び出し、ペイロードを持たないバリアント、関数間の受け渡しに使える。`match` はタグを検査してからペイロードを取り出し、ガードを含めて腕をソース順に評価する。ペイロードの変数束縛、ワイルドカード、入れ子のコンストラクタを扱う。複数の型に同名のコンストラクタがあるときは型名で修飾する。

対応する型をペイロードとする `Option<T>` と `Result<T, E>` も、構築、局所束縛・代入、直接呼び出しの引数・戻り値、ガード付きの `match` に使える。入れ子のコンストラクタと単位値パターンを照合できる。`match` は `None` と空のペイロードを持つ `Some` を区別し、合流後に使用するペイロードの参照を保持する。

`match` はタプルを位置、レコードをフィールド名で分解し、コンストラクタのペイロード内でも同じ規則を使う。整数、浮動小数点、文字、文字列、真偽値、単位値のリテラルを照合できる。フィールドの略記束縛、残余の省略、ガードを組み合わせられる。型情報が確定したパターンは、型付き MIR の `ty` に照合対象の型を記録する。

固定幅整数の範囲パターンは、照合対象の幅と符号で比較する。整数リテラルの下限を含み、上限は `..` が除外し `..=` が含める。省略した側には制限を加えない。選択パターンは全選択肢で束縛名と型がそろう場合に対応し、最初に一致した選択肢の値をガードと腕の本体へ渡す。ガードが偽なら次の腕へ進む。範囲と選択はタプル、レコード、コンストラクタの内側にも置ける。

`string` の正規表現パターンは、LLVM AOT と同じ PCRE2 ランタイムで入力全体を照合する。入力とパターンはバイト長を保持し、埋め込み NUL も照合する。タプル、レコード、コンストラクタに入った文字列にも適用できる。QBE と Cranelift で `bytes` を照合する入力は、オブジェクト生成の前に対応外として診断する。

対応型の配列は、要素をソース順に評価して構築し、局所束縛・代入、添字アクセス、直接呼び出しで扱える。配列の型付き MIR は `kind: "array"` の `elements` に要素の式 ID を並べる。スライスパターンは長さを検査し、前方と後方の要素をソース順に照合する。`..rest` は両端を除いた中央部分を独立した配列に束縛し、各要素の参照を保持する。空の中央部分、入れ子、選択パターンおよびガードとの組み合わせにも対応する。

固定幅整数の `T[N]` は、局所の `var` または `&write T[N]` を通した添字代入に対応する。LLVM は具体的な配列を `[N x iW]` で表し、型の幅に従って要素を連続配置する。型消去や既存の実行時 ABI が必要な境界では、配列値を実行時表現に変換する。QBE と Cranelift は配列値に実行時表現を使い、独立したコピーを保持しながら借用元の束縛を更新する。 [配列の型とコピー](../../../spec/values/values-and-types.md#a2-合成型データ構造の表現) · 生成コードと実測

固定幅整数の `T[N]` を Reml 関数の `&write [T]` 引数へ渡すとき、LLVM は要素数と元の配列のアドレスを渡す。借用の作成で配列の確保や要素のコピーは起きない。代入は範囲検査を行い、そのアドレスから計算した書き込み先へ値を格納する。`len(a)` はスライスの要素数を読み取る。固定長配列に対しては引数の評価を保った上で、型から得た長さを使う。 [固定長配列のソート例](../../../docs/examples/sorting/fixed_slices/main.reml)

LLVM・QBE・Cranelift のネイティブ AOT で、配列の添字が負または要素数以上なら `execution.program.panic` で終了する。失敗時は要素を取り出す処理や書き込みを中止し、到達済みの `defer` を実行し、一時的な配列も解放する。範囲内のアクセスで得た文字列や集約値は、元の配列が解放された後も有効な参照を保つ。単位値や `None` の要素も範囲内なら成功する。

QBE と Cranelift は、対応型を引数と結果に持つ単一引数のアクティブパターンを `match` で扱う。変換は実際に照合する位置で一度だけ呼び出す。部分パターンの `None` と変換結果のパターン不一致は次の腕へ進む。束縛した値はガードと腕の本体から参照できる。アクティブパターン本体から直接または通常の関数を経由して生じる `io`、`unsafe`、ソースの `panic` は、代替バックエンドではオブジェクト生成の前に診断する。

##### 関数値、モジュール、型の具体化

QBE と Cranelift は、対応型の引数と戻り値を持つ関数値を間接呼び出しできる。名前付き関数と、不変の局所値を捕捉するラムダを引数、戻り値、局所束縛、集約値に保持できる。関数値を先に評価し、その後に引数を左から右へ評価する。クロージャの環境・引数・戻り値は既存ランタイムの `reml_closure_new` と `reml_call` が定める ABI を使う。間接呼び出しを経由するアクティブパターンは、効果を確定できない場合にオブジェクト生成前の診断となる。

プロジェクト入力では、frontend が各ソースの参照を解決し、型付き MIR を結合する。別モジュールの `pub fn` を呼び出せる。QBE と Cranelift が生成する実行ファイル用オブジェクトでは `main` を定義済みの外部シンボルとし、残りの関数をオブジェクト内に閉じる。同名の直和型とコンストラクタは定義元のモジュールで区別する。対応型に確定するジェネリック関数は呼び出しごとに必要な型の組み合わせで具体化し、同じ型への再帰では生成済みの関数を参照する。型を変える再帰で新たな具体化が必要な場合と、辞書やコピーの証拠引数を必要とする場合は、オブジェクト生成前に診断する。

ネイティブ LLVM AOT でも、辞書や `Copy` の証拠を必要としない通常のジェネリック関数へ `string` や対応する集約値を渡せる。型付き MIR の具体的な関数型ごとにオブジェクト内用の関数を生成し、同じ型の再帰や具体化した関数値から再利用する。文字列や集約値の引数・戻り値は、それぞれの具体型と通常の所有権規則で受け渡す。raw メモリ操作が要求するレイアウトと ABI は [std.interop の仕様](../../../libraries/std/interop/reference.md#932-p31-raw-memory境界) に従う。

LLVM AOT の型消去されたジェネリック呼び出しで、ボックス化されたスカラー引数は呼び出し側が保持する。関数から持ち出す戻り値には独立した所有参照を確保する。呼び出し側は戻り値からスカラーを取り出した後、その戻り値のボックスを解放する。

Windows MSVC 向けの LLVM AOT では、利用者定義の非公開関数を COFF オブジェクト内に閉じる。リンク時に同名の DLL インポートが含まれる場合も、Reml の呼び出しはそのオブジェクト内の定義を参照する。`main` と公開関数の定義はリンカから参照できる。

##### 関数の退出と後始末

LLVM・QBE・Cranelift のネイティブ AOT では、`return` の値を確定した経路から現在の関数やラムダを退出する。条件式、`if` の枝、ループ、`match`、呼び出しの引数から退出した経路は、残る式の評価を打ち切る。戻り値の所有参照を保ち、退出するスコープで到達済みの `defer` を内側から逆順に実行して、局所値と未消費の一時値を解放する。`defer` の登録と実行順序は [効果と安全性の仕様](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer) に従う。

ネイティブ AOT の `try` は、そのオペランドを一度評価し、`Some`・`Ok` ではペイロードの所有参照を保って次の式へ進む。`None`・`Err` では評価中の関数やラムダを退出する。既に登録した `defer` を内側から逆順に実行し、局所値と未消費の一時値を解放してから、元の `None`・`Err` を呼び出し元へ返す。

`defer` から外側の関数やラムダへ脱出する `return`・`try` は frontend が診断する。既存の型付き MIR を直接読む場合、MIR インタープリタは事前検査で `execution.mir.defer_control_escape` を返す。 [後始末の制御境界](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)

LLVM・QBE・Cranelift のネイティブ AOT では、ソースの `panic`、失敗した `assert`、固定幅整数のオーバーフロー・ゼロ除算・ゼロ剰余、`E7101`・`E7102`・`E7103` の変換失敗で、Reml の直接呼び出しとクロージャ呼び出しをまたいで登録済みの後始末を実行する。到達した `defer` を内側から逆順に評価し、失敗した処理の結果を使う前に現在の関数を退出する。大域値の初期化が失敗した場合はその値を公開せず、先に保持した値を解放する。レーンの入口へ戻ると、保持していた理由を標準エラーに出力し、`execution.program.panic` として終了値1を返す。

##### イテレータとコレクション

MIR インタープリタとネイティブ AOT の LLVM・QBE・Cranelift では、`Generator.from_fn` と `std.collections.iter.from_generator`、または `std.collections.list.iter` で作った列に、`map`・`filter`・`take` を連結して `fold` または `try_fold` に渡せる。QBE と Cranelift は対応する要素型の `List` を `empty`、`singleton`、`push_front` で構築できる。生成器の `None` は列の終端、`Some(None)` は値が `None` の1要素を表す。`try_fold` は最初の `Err` で走査を止め、その値を返す。畳み込みで列を走査する間に生成器、変換関数、選別の判定関数、畳み込み関数のいずれかが panic すると、後続のコールバックや次の要素の取得を行う前に走査を終える。ネイティブランタイムは一時要素と蓄積値の所有参照を解放し、呼び出し元の `defer` へ失敗を伝える。

同じ列を `collect_list` や `collect_buffer` に渡すと、訪問順の独立したコレクションと監査情報を `CollectOutcome` として受け取れる。上流の panic では列の走査を止め、収集済みの要素を解放して、呼び出し元の `defer` へ失敗を伝える。`collect_buffer` の実行は公開 MIR と macOS arm64 の LLVM AOT・LLVM JIT（`lli`）で確認している。 [List の収集結果と所有権](../../../libraries/std/collections/reference.md#511-collect_list-current-runtime-abi)、[Buffer の収集結果と所有権](../../../libraries/std/collections/reference.md#512-collect_buffer-の収集結果と所有権)

GNU/Linux x86-64 の LLVM AOT は、`Buffer` のリストからの構築、`for` での直接走査、走査用の借用が終わった後の添字更新に対応する。直接 LLVM と MLIR のいずれでも `new`、`len`、`get`、`set` を利用できる。この範囲に `push`、`freeze`、`generate`、標準 I/O のバッファは含まない。通常退出と panic 時の実行記録

Linux GNU arm64 の LLVM AOT は、リスト生成節の一時領域に必要な `std.collections.buffer.new` と `std.collections.buffer.push` を提供する。完成したリストの取り出しには一時領域専用の内部操作を使う。公開の `freeze`、`set`、他の格納操作や標準 I/O の対応範囲は個別に判定する。[対象別の検査](../../backend/llvm/src/integration/tests/reader.rs)

`Buffer.generate` と Buffer の直接走査、および `Reader.read_into` と `Reader.read_up_to` は、公開 MIR と macOS arm64 の LLVM AOT・LLVM JIT（`lli`）で実行できる。既存の可変格納・標準 I/O の ABI を利用し、QBE、Cranelift、WASI Preview 2 では `backend.mir.io.buffer_unsupported` を報告する。 実行記録

`collect_set` は対応する要素型の同値要素をまとめた `Set` と監査情報を返す。`set.len`・`set.contains`・`set.to_list` で件数、値の有無、昇順を観測できる。上流の panic は取得済みの要素を解放して呼び出し元の `defer` へ伝わる。[Set の収集結果と対応型](../../../libraries/std/collections/reference.md#513-collect_set-current-runtime-abi)

`collect_map` は最初のキー衝突で列の取得を止め、衝突キーを含む `CollectError` を返す。成功時は `map.contains_key` と `map.to_list` でキーの有無と昇順を確認できる。上流の panic では保持したキー・値を解放し、呼び出し元の `defer` を実行する。[Map の収集結果と対応するキー型](../../../libraries/std/collections/reference.md#514-collect_map-current-runtime-abi)

`collect_table` は同じ短絡・解放規則を使い、成功した Table に入力の訪問順を保持する。`table.iter` でその順序を観測できる。Table の格納操作は公開 MIR と macOS arm64 の LLVM AOT・LLVM JIT（`lli`）で提供する。QBE・Cranelift は、Table を生成する収集や CSV 読み込みを含めて、オブジェクト生成前に診断する。 [Table の収集結果と順序](../../../libraries/std/collections/reference.md#515-collect_table-current-runtime-abi)

Map と Table の収集では、公開の監査フィールドから collector 名、成功時の順序、または重複時の失敗種別と表示用キーを読める。`Map.from_pairs` でも重複時に同じ Map の監査情報を返す。QBE と Cranelift は、比較に対応するキーと `Json` 値を持つ `Map` の `std.collections.map.get` と、取得した `Option<Json>` の `std.encode.json.stringify` を扱う。 [監査メタデータのキーと値](../../../libraries/std/system/reference.md#111-監査メタデータの最低要件)

QBE と Cranelift の `std.errors.diagnostic.from_error` は、標準 `IntoDiagnostic<CollectError>` が解決された直接呼び出しを扱う。診断の `message`・`code`・`audit`・`audit_metadata` を読み取れる。未対応の辞書やフィールド型はオブジェクト生成前に診断する。 [収集エラーの診断への変換](../../../libraries/std/errors/reference.md#32-from_error-と文字列互換入口)

`try_collect` は具体的な Collector の `push` と `finish` が解決された呼び出しを扱う。同じソースプロジェクトのジェネリック関数を具体的な Collector で直接呼ぶ経路では、呼び出し時の witness から関連 Error と二つの callback が確定する。別モジュールにある同じ制約のジェネリック関数へ直接呼び出しを重ねる場合も、最初に選んだ witness を渡す。同名の実装は定義元のモジュールで区別する。MIR とネイティブ AOT の LLVM・QBE・Cranelift は、最初の項目エラーまたは `push` の失敗で取得を止め、失敗元を表す `TryCollectError` を返す。成功時に返すのは `CollectOutcome.value`。生成器、`push`、`finish` の panic は、取得済みの値と builder の解放を伴って呼び出し元の `defer` まで伝わる。QBE・Cranelift は未解決の witness や未対応の型をオブジェクト生成前に診断する。[収集結果・失敗型・所有権](../../../libraries/std/collections/reference.md#191-stdcollectionsitertry_collect)

三つのネイティブ AOT は共通の callback ABI を使う。Rust 由来のイテレータから列自体の障害が届くと、`TryCollectError::Iter` に詳細と監査情報を保持する。この入力境界を ABI 試験で照合した。公開ソースから生成器の正常終端を共有カーソルで二度観測する試験も行った。 [列の障害と正常終端](../../../libraries/std/collections/reference.md#191-stdcollectionsitertry_collect)

成功時の `CollectOutcome.audit` は MIR と共通ネイティブランタイムで列の内部状態に合流する。Reml の名前付きリテラルで `CollectOutcome` を組み立てる場合も、QBE と Cranelift は標準ランタイム由来の値と同じフィールド配置を使う。 [成功時の監査情報](../../../libraries/std/collections/reference.md#191-stdcollectionsitertry_collect)

標準 `CollectError` を返す Collector が失敗した場合にも、元の失敗を公開結果へ保持し、その監査を列の内部状態に合流させる。関数の直接呼び出しとジェネリック関数への転送では、監査を読む経路を `push` と同じ witness が選ぶ。 [失敗時の監査情報](../../../libraries/std/collections/reference.md#191-stdcollectionsitertry_collect)

##### 標準 I/O と後始末の診断

公開 CLI で後始末の失敗が主診断になったときは、`details.failure_origin` に `"cleanup"` を記録する。主診断に続く後始末の失敗は、`details.cleanup_failures` に発生順の `{code, message}` として記録する。ネイティブ AOT の `std.io.with_reader`・`with_writer` はファイルスコープのコールバックが報告した panic を受け取り、ファイルを閉じてから呼び出し元の後始末を実行する。ホストランタイムの呼び出し元への伝播は ABI ごとに照合する。 [後始末の実行順と診断](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer) [scoped I/O の ABI](../../../libraries/std/io/reference.md#65-scoped-readerwriterの現行物理abi)

MIR とネイティブ AOT の LLVM・QBE・Cranelift では、ファイルスコープ内で標準の `Reader.read_exact` と `Writer.flush` を呼び出せる。配布パッケージの関数を経由する場合も、ソースで解決した標準実装の呼び出し契約を使う。読み取った `bytes` はコールバックの外へ返せる。続く `std.io.stream.copy` は同じファイルの現在位置から読み取る。 [MIR のスコープ付き I/O](../../../libraries/std/io/reference.md#10-公開mir-scoped-copy-slice)

##### 効果、unsafe、C ABI

MIR で値の操作と配置問い合わせを扱う。macOS arm64 の LLVM AOT で同じ値の操作と配置問い合わせを照合しており、C に呼び出し中だけ有効な読み取り専用借用を渡せる。値渡し・値返しは macOS arm64、Linux x86-64、Windows x64 の LLVM AOT で扱う。QBE、Cranelift、LLVM JIT、Wasm は構造体を含むモジュールを実行前に診断する。 [配置と提供範囲](../../../libraries/std/interop/reference.md#73-レイアウト契約) · 実機の照合記録

QBE と Cranelift は、frontend が受理した `effect {…}` と `unsafe {…}` の字句スコープで、対応型と既存の対応演算を実行できる。対応演算には `std.io.println` と、スカラーまたは読み取り専用の借用引数を持つ `extern "C"` の直接呼び出しを含む。`std.interop.c.raw.addr_of` では固定幅の対応スカラーを登録し、生成したブロック内の `defer` が終わるまで借用を保持する。スコープの本体を一度評価し、条件分岐では選ばれた枝だけを実行する。宣言や純粋性の違反は frontend が診断する。その他の raw ポインタ操作、選定範囲外の extern 契約、代数的効果の操作とハンドラ、`async/await`、インラインアセンブリ、LLVM IR 埋め込みは、代替バックエンドではオブジェクト生成前に `execution.aot.backend_unsupported` となる。実行されない枝や呼び出されないジェネリック関数に含まれる未対応の操作も検査する。 [FFI の選定範囲](../../../spec/boundaries/native-interop.md#45-ffi)

macOS arm64 の LLVM・QBE・Cranelift は、`extern "C"` の `ForeignPtr<T>` 所有戻り値を通常の参照カウントに接続する。対象となる固定幅スカラーと destructor の ABI は FFI の契約に従う。 [所有戻り値の選定条件](../../../spec/boundaries/native-interop.md#45-ffi)

##### モジュールの初期化

QBE と Cranelift は、対応型を持つモジュール直下の `let`・`const` を扱う。結合した MIR は値の名前、型、初期化関数を保持する。起動時に依存先を先に評価し、初期化式はそれぞれの値について一度だけ実行する。別モジュールの公開値は通常の import 規則で参照できる。局所束縛はスコープ内で同名のモジュール値より優先される。キャッシュが文字列や集約値を所有し、読み出し結果にも必要な所有参照を持たせ、通常終了時にキャッシュの参照を解放する。対応外の型や式を含む初期化は、オブジェクト生成前に `execution.aot.backend_unsupported` として診断する。

静的に確定する初期化循環は `language.module.initialization_cycle` として frontend で拒否する。実行時に初めて循環が確定した場合、MIR インタープリタとネイティブ AOT の LLVM・QBE・Cranelift は、再び参照した束縛名を含む同コードの診断を標準エラーへ出力し、終了値 `1` で終了する。

<a name="7-llvm-jit境界"></a>

### LLVM JIT

`llvm_jit` は、利用者が明示した `jit` Capabilityを要求する。

正準実装はLLVM major 19のORC LLJITであり、最低versionは19.1.0とする。「19.1以上」をLLVM 20以降の受理と読んではならない（LLVM integration ADR）。

### Cranelift JIT

`cranelift_jit` は `--features cranelift-jit` で有効化されるオプトイン実行エンジンであり、LLVMツールチェインに依存せず `reml_runtime` とリンクして動作する。

実行時は `reml __cranelift-jit-run` による子プロセス分離を行い、タイムアウト・終了コード・パニック時の `REML_PANIC_DIAGNOSTIC_V1` 出力を親プロセスから隔離する。未対応の型や標準API（例: `Buffer<T>`、`std.collections.list.to_iter`、`std.math.round_to`）を含むプログラムは明示的に拒否する。

external `lli` はfeasibility・診断用driverに限定する。

macOSのexternal `lli` は、Rustとnativeのランタイムをシステムリンカーで一つの共有ライブラリにしてから読み込む。共有ライブラリの生成に失敗した場合は `jit_runtime_link` 段階の `execution.jit.symbol_unresolved` を返す。 macOSの公開CLIでの検証

backendが生成する完成LLVM module、`main: i32(i32, ptr)` wrapper、runtime bootstrapの順序はAOTと共有する。

JIT用の別のloweringでこれらの契約を変えてはならない。

#### シンボルと ABI の検査

runtime symbolの既定allowlistは `reml_contracts::execution::jit_runtime_symbols` を正本とする。正準stdlib surfaceが宣言するruntime symbolも、共有manifestから合成する。

未知symbol、entry ABI不一致、target/DataLayout不一致は、codeを実行する前に拒否する（fail-closed）。

利用者が指定するnative symbol、FFI、dynamic libraryは既定allowlistに含めず、個別のCapabilityとauditを要求する。

現行Rustでは、明示symbolの追加には `native` または `ffi` を要求し、`dynamic_library` はpath・ABI・hashの契約が確定するまで `execution.jit.dynamic_library_unsupported` で拒否する。

`jit` Capabilityだけで任意の外部symbolを許可するものではない。

> 実装照合上の残件: 現行Rustのsymbol検査は行ごとの `declare ` を収集する。同じ未許可symbolの宣言でも、`declare` 直後を改行すると収集から漏れ、構造APIを通る。この宣言はLLVM 19のparserでも受理される。拒否規則を維持し、最終経路との接続をSRR台帳F152へ引き継ぐ。実ORCでの受理・実行は今回確認していない。

#### プロセス分離

JIT codeはsandboxではない。

通常のCLI実行はexecutor process分離を既定とし、timeout、signal、panic、native crashが親CLIを終了させないようにする。

pure codeと正準runtime allowlistだけのmoduleでは、利用者の明示によるin-process実行を許可できる。

in-process実行はhost環境を分離できない。そのため、`--inherit-env` による明示同意を要求し、`--env` によるprocess単位の上書きを拒否する。

現行の明示symbolの追加条件と、このpure/既定allowlistの利用条件との対応は照合を要し、個別Capabilityがあればin-processでも任意symbolを使えるという新しい許可は定めない（SRR台帳F153）。

#### 実行コードを用意する方式

LLVM moduleから実行codeを用意する工程の既定方式は `eager` とする。`lazy` は利用者が明示的に選べる。

どちらも同じ完成module、entry ABI、symbol policyを使い、選択した方式をauditへ記録する。

lazyを選んでも、code実行前の検査を省略してはならない。

<a name="9-typed-mir-interpreter契約"></a>

### 型付き MIR インタープリタ

#### 実行前の検査

`mir` engineは通常frontendのtyped MIRを直接prelinkし、独自parser/type checkerやnative fallbackを持たない。

すべてのfunction・expressionを実行前に検査し、選択中のengineが未対応のvariantを拒否する。

実行時に通らないbranchにあることは、async、native embedding、unsafe、externなどの未対応要素を許可する理由にならない。

Frontendは `async` ブロックを `Future<T>` 型のラムダに、`await`、`spawn`、`join` を組込み効果呼出しに変換する。`mir` engineはこの形の非同期構文を実行し、変換前の `async`、`await` のMIRノードは `execution.mir.variant_unsupported` で拒否する。

`main` が `Future<T>` を返す場合、Frontendは元の関数を `__reml_async_main` に改名し、それを呼んで `await` する `main` を公開MIRに加える。どのengineも、この `main` を通常の入口として実行する。

`main` が `string` を返す場合、`mir` engineもAOTと同じく、その文字列と改行を標準出力に加える。回収していないタスクの扱いは[並行処理のリファレンス](../../../libraries/std/concurrency/reference.md)に従う。

`reml test` では試験のハーネスが入口の `main` になる。試験や関数から参照されるソースの `main` は、AOT向けの公開MIRに `__reml_source_main`（`Future` を返す場合は `__reml_async_main`）として残し、参照をその名前に書き換える。

#### 評価と資源制限

MIR評価は、容量に上限を設けた専用のhost stack上で行う。MIRのcall frame数はexecution resource budgetで先に制限し、host stack overflowやprocess abortを利用者入力の停止方法にしてはならない。

depth・step・allocation・wall-timeの超過は `execution.mir.budget_exhausted` を返す。

失敗したrunの後も、同じartifactを新しい実行状態で再実行できなければならない。

現行の公開 `mir` runと補助CLI `reml_mir_run` は、64 MiBの専用thread stackを用いる（資源制御の追補）。

libraryの `ExecutableMirProgram::run` 自体は呼出元threadで動くため、これを直接使う第一級test等の呼出経路と上記要件の接続は、SRR台帳F155へ引き継ぐ。

library APIの存在だけで、呼出元にも専用stackが割り当てられるとは扱わない。

整数演算とcastは、MIR型が指定する固定幅でchecked評価する。hostの整数幅へ依存してはならない。

また、aggregateやclosureのRust pointer identityをRemlのequalityとして使ってはならない。

標準操作は、正準pathから再導出した `StdApiId` と一致する場合にだけdispatchし、名前だけを使うfallbackは禁止する。

resource budgetにはstep、call depth、allocation bytes、wall timeを持たせる。cancellationはsafe pointで検査する。

すでに登録された `defer` は、budget超過やcancellationの後も専用cleanup laneでLIFO実行する。

cleanupには独立したstepとwall-timeの予算を使い、cleanup自身の失敗を元の失敗と区別できる診断にする。

MIR では、cleanup 中の関数呼び出しや入れ子の `defer` も同じ cleanup 予算を使う。内側の処理から戻った後も、外側の cleanup が終わるまで開始時刻と消費ステップを引き継ぐ。専用予算も尽きた場合は、未着手の後始末を開始せずに終了する。本体の失敗があれば主診断に残し、cleanup の予算超過を追加する。

#### ホストとの境界

`deterministic` profileは、virtual filesystem、明示environment、fixed clock、seeded random、captured consoleを使う。これはすべてのhost APIを仮想実装するという意味ではなく、明示したhost入力と許可操作の範囲で実行する契約である。

Capability拒否はhost APIを呼ぶ前に行い、auditにはoperation名を記録する。秘密の引数・戻り値を既定でauditへ含めてはならない。

`const` profileはhost effect、native、FFIを拒否する。

#### デバッグ

breakpointはexpr IDとsource spanへ対応付け、call stackとlocal/capture/aggregateの表示をsnapshotとして返す。step into/over/out、read-onlyな条件付きbreakpoint、trace eventの上限を提供する。

inspectionやtraceの有無によって、programのoutcomeを変えてはならない。

#### 非同期構文と効果継続

初期MIR engineではasync/awaitとalgebraic effectをExperimental unsupportedとした。その後、Phase 3の確定結果で `effect.continuation.v1@1` をsupportedへ昇格し、perform/resume/return・非resume時のhandle境界へのabort等を検証した。

公開CLIでは `reml run --engine mir --experimental-effects` で一回限りの効果継続を実行できる。生成器の `yield` による中断と再開は通常の `reml run --engine mir` で実行できる。async/awaitも通常の `reml run --engine mir` で実行できる。

旧inventoryの `ExperimentalUnsupported` 表示と現在のfeature capabilityの対応はSRR台帳F156で照合する。

`asm`、`llvm_ir!`、raw pointer、arbitrary extern callは未対応である。

将来nativeへ委譲する場合も、別のengine IDを持つ明示hybrid engineとして設計する。現在の `mir` からnativeへ暗黙fallbackする許可を与えるものではない。

### コンパイル時評価

フロントエンドが同じ MIR 評価器で値を確定し、成果物へ引き継ぐ範囲を示す。

<a name="91-コンパイル時ブロック"></a>

#### コンパイル時ブロック

フロントエンドは、型が確定したブロックを MIR の `const` プロファイルで評価し、結果を実行用 MIR に埋め込みます。凍結したリストは要素値を含む実行用 MIR に変換し、評価に使った可変な格納領域は破棄します。確定した `bytes` は、MIR と公開値の成果物の `bytes` 項目に、順序付きの整数列として保存します。 [コンパイル時ブロックの評価規則](../../../spec/compile-time/comptime.md#1-コンパイル時ブロック) 移行計画の評価範囲

<a name="92-名前付きコンパイル時値"></a>

#### 名前付きコンパイル時値

公開する `comptime let` の結果は、型とともに依存成果物の `comptime_value` に記録します。公開型、関数署名、トレイト署名に含まれる固定長配列の長さは、宣言元で確定した整数として発行します。確定値が変わると成果物のハッシュが変わります。 [名前付きコンパイル時値の規則](../../../spec/compile-time/comptime.md#2-名前付きコンパイル時値)

<a name="93-トレイトのコンパイル時関連値"></a>

#### トレイトのコンパイル時関連値

モジュールと実装のコンパイル時宣言は、同じ MIR 評価器を使います。公開実装の関連値は、実装の項目に確定データとして記録します。実装ヘッドの固定長配列は確定済みの長さを含む型として記録します。公開トレイトのコンパイル時既定値は、トレイトの成果物に記録します。 [トレイトのコンパイル時関連値の規則](../../../spec/compile-time/comptime.md#3-トレイトのコンパイル時関連値)

<a name="94-コンパイル時評価結果の再利用"></a>

#### コンパイル時評価結果の再利用

公開 MIR と AOT の `--cache-dir` を指定すると、型検査と依存解決を済ませたコンパイル時評価の確定値を、そのディレクトリの `comptime/` に保存します。frontend を直接使う場合は `--comptime-cache-dir` で保存先を指定できます。

再利用キーは、名前参照を確定値に置換した評価用 MIR、結果の型、検証済み依存環境のハッシュ、対象ターゲットと評価ホスト、MIR・標準 API・評価器の版、資源上限を含みます。評価に参照した Unicode データ版も記録します。現在の文字・バイト変換は UTF-8 の転記で行うため、参照した Unicode データ版の一覧は空です。

保存するのは埋め込み可能な確定値です。読み込み時にキーの入力、値のチェックサム、結果型を照合し、照合できなければ評価をやり直します。評価失敗や資源超過は保存しません。同じ結果を複数の処理が同時に生成する場合も、書き込みを完了したファイルだけを公開します。

<a name="8-実行診断カタログ"></a>

## 実行診断カタログ

実装は、次の分類に対応するstable codeを使用する。

codeは失敗の種類を識別し、messageまたはcauseは下位toolの詳細を保持する。詳細を残すためにcodeを別の失敗分類へ置き換えたり、異なる失敗を一つの分類へ丸めたりしてはならない。

| 分類 | stable code |
| --- | --- |
| AOT入力・段階 | `execution.aot.source_unavailable`, `execution.aot.pipeline_invalid`, `execution.aot.frontend_failed`, `execution.aot.backend_failed`, `execution.aot.object_failed`, `execution.aot.link_plan_failed`, `execution.aot.link_failed` |
| AOTでの `asm` 式の命令 | `native.asm.instruction`。組み立てられない命令を、元のソースの行で示す。続けて `execution.aot.object_failed` などの段階のcodeも出る |
| AOT実行・artifact | `execution.aot.launch_failed`, `execution.aot.timed_out`, `execution.aot.artifact_directory_invalid`, `execution.aot.keep_artifacts_denied`, `execution.aot.executable_unavailable` |
| cache | `execution.cache.fingerprint_failed`, `execution.cache.read_failed`, `execution.cache.publish_failed` |
| JIT環境・入力 | `execution.jit.source_unavailable`, `execution.jit.compiler_unavailable`, `execution.jit.llvm_version_mismatch`, `execution.jit.frontend_failed`, `execution.jit.backend_failed`, `execution.jit.compile_timed_out`, `execution.jit.module_unavailable` |
| JIT policy・materialization | `execution.capability.denied`, `execution.jit.environment_isolation_required`, `execution.jit.dynamic_library_unsupported`, `execution.jit.symbol_denied`, `execution.jit.entry_abi_mismatch`, `execution.jit.materialization_failed`, `execution.jit.symbol_unresolved` |
| JIT executor | `execution.jit.executor_unavailable`, `execution.jit.lli_unavailable`, `execution.jit.timed_out`, `execution.jit.compiler_crashed` |
| MIR入力・prelink | `execution.mir.source_unavailable`, `execution.mir.frontend_unavailable`, `execution.mir.frontend_timed_out`, `execution.mir.frontend_failed`, `execution.mir.schema_unsupported`, `execution.mir.function_unresolved`, `execution.mir.expr_unresolved`, `execution.mir.control_invalid`, `execution.mir.type_contract_missing` |
| MIRパターンと後始末 | `execution.mir.regex_pattern_invalid`, `execution.mir.defer_control_escape` |
| MIR policy・resource | `execution.mir.variant_unsupported`, `execution.mir.budget_exhausted`, `execution.mir.operation_unsupported`, `execution.mir.operation_unresolved`, `execution.mir.native_unsupported`, `execution.mir.ffi_unsupported`, `execution.mir.pointer_unsupported`, `execution.mir.unsafe_policy_denied`, `execution.mir.internal_failure` |
| program | `execution.program.panic` |

### 操作の未対応と ID の不整合

manifestに操作が存在することと、その操作を選択中のengineが実装していることは別である。

操作名と `StdApiId` の不整合も、単なる未対応とは区別する。

| primary code | 意味と、本章の `reml test` への対応ラベル |
| --- | --- |
| `execution.mir.operation_unsupported` | canonical manifestに存在する操作を、選択中のMIR engineが実装していない。対応ラベルは `unsupported_operation` |
| `execution.mir.operation_unresolved` | 操作名と `StdApiId` がcanonical entryとして一致しない場合に限定する。対応ラベルは `registry_error` |
| `execution.capability.denied` | 利用者がauthorityを明示していないpolicy拒否。対応ラベルは `capability_denied` |
| `execution.mir.type_contract_missing` | 実行中に、型検査済みMIRとengineの値モデルの内部契約不一致を検出した。対応ラベルは `engine_error` |

最初の2診断はJSONの `details` に `operation_path`、`std_api_id`、`engine`、`stage`、`expected_owner` を保持する。

名前だけを見て原因を推測せず、対象操作・ID・engine・検出段階・担当を読み取れるようにする。

入力artifactの構造不正を示す `artifact_invalid` と、runnerの起動失敗やoutcomeの読込失敗を示す `infrastructure_error` も区別する。

これらを上表の分類と相互に代用してはならない。

> test報告の適用範囲: 現行のcompat-main smokeは上記ラベルを `case_status` に使う。一方、第一級testのv2報告は `status`、`failure_phase`、`diagnostic_code` を別の軸で持つ。本章の対応要求をどの軸へ適用するかはSRR台帳F154で照合する。旧ラベルをそのまま新しい `status` 値として追加したり、異なる原因を同一視したりしない。

### 診断と終了種別

`source_unavailable`、Capability違反、未知symbol、entry ABI不一致など、実行前のpolicy違反は `rejected` とする。

compiler/tool/ORCの内部失敗は `internal_failure`、programのsignal終了は `signaled`、wall-clock timeoutは `timed_out` とする。

CLI終了値への射影は[実行要求と結果](#3-実行要求と結果)に従い、同じprocess終了値であっても失敗分類を失わないようにする。

<a name="11-有界測定report"></a>

## 有界測定レポート

### 実行範囲

公開測定入口は `reml measure` である。既存の公開 `reml run` を有界回数だけ反復し、`reml.execution.outcome/2` を `reml.measurement-report/1` へ集約するread-only commandである。

実行するprogramには、`reml run` と同じprofileとCapabilityの条件が適用される。profilerやproduction load generatorとしての保証は与えない。

契約は[測定入口の確定判断](../decisions/measurement.md#d003-bounded-measurement)、wire形式は[measurement report Schema](../../../tools/reml/schemas/measurement-report.schema.json)を参照する。

```text
reml measure --scenario NAME --warmup 1 --samples 5 --expect-exit 0 -- --engine mir SOURCE
```

例の最初の `--` は、測定用の引数と実行対象の指定を区切る。後ろの `--engine mir SOURCE` で実行方式とsourceを指定する。

sampleは1〜100回、warm-upは0〜10回とする。

現行CLIの既定はwarm-up 1回、sample 5回であり、この例では正常に採取できれば合計6回の `reml run` を起動する。

### サンプルの採否

各sampleは、source、request、profile、artifact、engine、host、targetのidentityと、wall time、outcome全体、stdout SHA-256、correctness判定を保持する。

現行CLIが採取するwall timeは、各 `reml run` subprocessの起動と終了・出力回収を含む。program本体の計算時間やoutcome内のstage durationとは区別する。

採否を決める期待値（oracle）にはexit statusと、指定された場合はstdout digestを使う。両方が期待値に一致したsampleだけをacceptedとする。

digest照合から出力の完全性まで推測せず、完全な出力が必要な場合は[実行結果の取得状態](#実行結果outcome)も確認する。

warm-upは分位点（percentile）の計算から除外する。

identityが異なるsampleを一つのseriesへ混ぜてはならない。clock分解能未満の値、未観測resource、not-applicableを0として補完してはならない。

> 集約の照合上の残件: 現行Rustはidentity不一致をreportのfailとして返すが、correctness判定がtrueのsampleは、その不一致があってもsummaryのaccepted数と分位点へ入る。失敗したreportにsummaryがあることを、同一identityでの測定が成立した証拠にしてはならない。集計対象と失敗時の表示の同期はSRR台帳F159へ引き継ぐ。

### 測定結果の比較

reportのmin/median/p95/p99は、当該host、binary、scenario、sample集合だけの観測であり、一般性能保証ではない。

cross-engine比較では、先に観測可能な結果が一致すること（parity）を検査し、その後で別seriesの数値を比較する。

利用不能engineは、0時間のsampleへ変換せず、availability診断として扱う。

## 関連するランタイムプロファイル

<a name="12-reml-profile-host-runtime-profile"></a>

[`reml-profile-host` の契約](../../../runtime/profiles/host/reference.md)

<a name="13-reml-profile-web-runtime-profile"></a>

[`reml-profile-web` の契約](../../../runtime/profiles/web/reference.md)
