# `std.testing` 仕様

まず[§1](#1-適用範囲)で標準ライブラリ・言語構文・独立packageの担当を読み分け、[§2](#2-公開型)で共通の型と所有権を確認する。操作ごとの条件は[§3のassertion](#3-assertion-api)、[§4のfixture](#4-fixture-api)、[§5のrunner](#5-test-runner-api)へ進む。実行経路ごとのABI・所有権・提供範囲は[§6](#6-abi所有権availability)を参照する。

## 1. 適用範囲

本章は、移植的なassertionと決定的なtest fixtureの正準公開面を定義する。関連する機能の担当は、次のように読み分ける。

| 担当 | 扱うもの | 境界・参照先 |
| --- | --- | --- |
| `std.testing` | 移植的なassertion・決定的fixtureと本章のvalue API | 公開型・操作の契約を本章で定める |
| `std.tools.test` | 既存の互換面 | [std.tools §5](../tools/reference.md#5-stdtoolstest)を参照する |
| 言語構文 | 第一級 `test` 宣言、`expect` / `require` 文 | [第一級テスト](../../../spec/boundaries/tests.md)でテスト本体と失敗後の制御を定める |
| `official.testing` | benchmark・property・fuzz・doctest・snapshot | 独立package `reml-official-testing`が所有する。`official.testing`は本章の型や実行providerを暗黙にaliasしない。[公式テストパッケージ](../../plugins/testing/reference.md)を参照する |

**既存互換面とfailureのidentity。**

`std.tools.test.assert_eq`は`std.testing.assert_equal`へのlogical compatibility edgeを持つ。既存名を削除せず、呼出規約と診断情報を失う単純なsymbol aliasにもしてはならない。先行公開・互換終了の条件は[std.tools §5.1.1](../tools/reference.md#511-assert_eq-compatibility境界)を参照する。

言語構文とvalue APIは別だが、failure carrierは本章のcanonical `TestFailure`を共有する。test bodyの`Result`終了型も`std.testing.TestFailure` identityへ解決する。構文側が同名の別型や、情報を失う文字列failureを合成してはならない。

第一級テストから `Err(TestFailure)` が返ると、そのテストを失敗とする。通常のヘルパーは `try Testing.assert(condition, message)` を使って失敗を呼び出し元へ渡せる。テストが受け取った失敗を処理した場合は、テスト本体が実際に返した結果と `expect`・`require` の検査記録で合否を判定する。 [第一級test宣言](../../../spec/boundaries/tests.md#b01-第一級test宣言)

**advanced testingとattachment。**

advanced testingの正準ownerは`official.testing`である。property / table / fuzz / snapshotのためにcore構文へ個別DSLを増やさず、`<test-id>#<case-id>`と`reml.test-event/2` attachmentへ接続する。

| attachment | 保持できる情報 |
| --- | --- |
| property | seed・generator・shrunk input・shrink trace |
| fuzz | corpus candidate・最小化入力・budget・coverage metadata |
| snapshot | verify差分・candidate |

通常runはverify専用とする。updateは明示操作で、かつCI外の場合だけ許す。

## 2. 公開型

以下は公開型の宣言断片である。まず役割を読み分け、宣言の後で構築・所有・境界条件を確認する。

| 型のまとまり | 主な役割 |
| --- | --- |
| `TestFailure` / `TestSkip` | failureのcode・message・診断と、skip理由を表す |
| `TestContext` / `CaptureLimits` / `TestOptions` | seed・出力上限・期限などを明示する |
| `Pattern<T>` | assertionが値を観測するcallbackを表す |
| `Fixture<T>` / `CapturedStdio` / `FakeClock` / `FakeNetwork` | fixtureのownerと、capture・仮想clock/networkで扱う型を表す |
| `TestCase` / `TestGroup` / `TestReport` / `TestCaseResult` / `TestAttempt` | runnerへ渡すcase・groupと、ケース・試行の結果を表す |
| `TestCaseStatus` / `ReportFormat` | ケースの状態と表示形式を表す |
| `Instant` | `std.time`が所有する単調時刻点のidentityを参照する |

```reml
pub record TestFailure {
  code: string,
  message: string,
  diagnostic: Option<Diagnostic>,
}

pub type Pattern<T> = (T) -> bool

pub record TestContext {
  seed: uint,
  output_byte_limit: USize,
  deadline: Deadline,
}

pub record CaptureLimits {
  stdout_bytes: int,
  stderr_bytes: int,
}

pub opaque Fixture<T>

pub record CapturedStdio {
  stdout: bytes,
  stderr: bytes,
  stdout_truncated: bool,
  stderr_truncated: bool,
}

pub opaque FakeClock
pub opaque FakeNetwork

// callbackを保持するcopy不能なrunner owner。
pub opaque TestCase
pub opaque TestGroup

pub record TestOptions {
  seed: uint,
  case_limit: USize,
  output_byte_limit: USize,
  deadline: Deadline,
}

pub record TestSkip {
  reason: string,
}

pub record TestReport {
  discovered: USize,
  passed: USize,
  failed: USize,
  skipped: USize,
  failures: List<TestFailure>,
  skips: List<TestSkip>,
  not_run: USize,
  excluded: USize,
  error: Option<TestFailure>,
  cases: List<TestCaseResult>,
}

pub enum TestCaseStatus { Passed, Failed, Skipped, NotRun, Excluded }

pub record TestCaseResult {
  id: string,
  name: string,
  status: TestCaseStatus,
  reason: Option<string>,
  attempts: List<TestAttempt>,
}

pub record TestAttempt {
  attempt: USize,
  status: TestCaseStatus,
  seed: uint,
  failure: Option<TestFailure>,
  reason: Option<string>,
}

pub enum ReportFormat {
  Human,
  Json,
}

// `std.time` が所有する単調時刻点。wall-clock timestamp とは別 identity。
pub opaque Instant
```

**callbackとfixtureの所有。**

`Pattern<T>`は値をborrow相当で一度観測して真偽を返すrefcounted closureであり、assertionはclosureを保持しない。panic、foreign closure、ABI不一致は`TestFailure`へ写像する。

`Fixture<T>`はcopy不能な一意ownerである。生成成功から`cleanup`またはscope cleanupまでliveであり、二重cleanup、foreign/stale handle、部分構築失敗を成功として扱わない。payloadとcleanup actionは同じownerに束縛し、cleanup完了前にpayloadだけを分離してはならない。payloadへのborrowed accessは[§4の`fixture.use`](#4-fixture-api)で行う。unchecked payload getterは追加しない。

> **先行sliceの説明の履歴:** 以前は、先行4 APIの説明で`fixture.use`を「次slice」の操作として案内していた。現在は§4に公開署名と所有権の規則がある。借用アクセスの追加を、unchecked getterの公開として扱わない。

**明示するrecordと上限。**

`TestContext`と`CaptureLimits`は利用者が明示的に構築するreadonly recordである。frontendは省略引数やambient defaultを合成しない。

`output_byte_limit`、`stdout_bytes`、`stderr_bytes`は0を拒否する。実装上限を超える値は有限上限へ黙って切り詰めず、`TestFailure`を返す。

`TestOptions`もすべての項目を明示指定し、`case_limit`と`output_byte_limit`は0または実装上限超過を拒否する。公開recordの整数型・範囲、型付きfailureと各consumerの対応は実行台帳F523で照合する。

**既存の型identityを再利用する。**

`Instant`は`std.time`所有の公開opaque型であり、単調clock上の時刻点を表す。`Timestamp`へのaliasではなく、wall-clock値との暗黙変換を許さない。このsliceでは`fake_clock`の開始点としてborrowするだけで、layoutや整数表現を公開しない。

`Rng`は`std.random`、`TempDir`は`std.io`の既存正準identityを再利用する。`std.testing`内に同名型やlayout aliasを再定義しない。

**runnerのownerとreport。**

`TestCase`はnameとtyped body callback、`TestGroup`はnameと入力順のcase列を保持するopaque unique ownerである。runtime layoutとcallback descriptorを公開しない。

`TestReport` のケース列、failure列、skip列は入力順を保持する。`discovered = passed + failed + skipped + not_run + excluded` を満たす。ケースを検証する前の入力エラーは、各ケースの失敗数と区別し `error` に保持する。開始した試行は1始まりの番号、実際に使ったシード、診断を含む失敗またはスキップ理由を持つ。未実行・選択対象外のケースでは試行列が空になる。

shared closureとunique owner、payloadの借用・cleanupと全終了経路、callback結果の型・情報保存は実行台帳F524で照合する。ここにある宣言や登録だけで、各engine / targetの実装適合が確認できたとは扱わない。

## 3. Assertion API

以下は4操作の宣言断片である。比較やcallbackの実行回数、成功・失敗時に返すものを、宣言に続く表で確認する。

```reml
fn assert(condition: bool, message: string) -> Result<(), TestFailure> !{test}

fn assert_equal<T: Eq + Debug>(
  actual: T,
  expected: T,
) -> Result<(), TestFailure> !{test}

fn assert_error<T, E: Debug>(
  result: Result<T, E>,
) -> Result<E, TestFailure> !{test}

fn assert_match<T: Debug>(
  value: T,
  pattern: Pattern<T>,
) -> Result<(), TestFailure> !{test}
```

| 操作 | 成功・失敗と値の扱い |
| --- | --- |
| `assert` | 真なら`Ok(Unit)`、偽ならcode `testing.assertion_failed`のfailureを返す |
| `assert_equal` | 通常の `==` と同じ `Eq` witnessで一度だけ比較する。不一致の分岐で、選ばれた `Debug` witnessからactualとexpectedの表示を生成する |
| `assert_error` | `Err(error)`のpayloadをowned resultへ移送する。`Ok(value)`はvalueを一度だけ解放してfailureを返し、errorを捏造しない |
| `assert_match` | patternを一度だけ呼ぶ。falseまたはcallback failureをtyped failureへする |

`assert`のmessageは明示引数であり、manifest draftのdefault文字列をfrontendで補わない。

`assert_equal` は両引数を一度ずつ評価し、通常の `==` と同じ実装の `Eq.eq` を一度呼ぶ。利用者定義型でも、型検査で決めた実装を使う。型パラメーターに対しては、呼び出し元が型制約を満たすために渡した実装を使う。`Eq` または `Debug` の証明が得られない場合は、対象型と不足する実装を型検査で診断する。比較が真なら `Ok(())` を返す。偽なら、選択した `Debug.debug` を引数ごとに一度呼ぶ。

関数値として取り出した `assert_equal` にも、この比較・表示の規則を適用する。具体型の関数値にしたときは選択した実装を保持する。型制約付きの関数で関数値を作る場合は、渡された辞書を保持して呼び出しに使う。

レコードやタプルに格納した `assert_equal` も、外側の構造値を引数として渡すときや、戻り値・束縛の型を指定したときに具体化できる。外側の値は一度評価し、アサーションを具体化する位置以外のフィールドや要素の値を引き継ぐ。型が後続の処理によって決まる場合は、その型で比較と表示の実装を選ぶ。

`assert_equal` の不一致は `testing.assertion_failed` を返す。`TestFailure.diagnostic` の `extensions` に、文字列の `actual` と `expected`、真偽値の `actual_truncated` と `expected_truncated` を記録する。表示はそれぞれUTF-8で256バイト以内とする。上限を超える場合は文字境界で切り詰めて末尾に `…` を付け、対応する省略フラグを真にする。

既存`std.tools.test.assert_eq`の`Diagnostic`は、code、message、補助情報を失わず`TestFailure.diagnostic`へ保持する。互換面の保持条件は[std.tools §5.1.1](../tools/reference.md#511-assert_eq-compatibility境界)、callbackとowned値の共通条件は[§2](#2-公開型)を参照する。

witnessによる比較・表示、genericな結果の移送と失敗情報の保存は実行台帳F525で照合する。

## 4. Fixture API

以下は`std.testing.fixture`の7操作の宣言断片である。生成する状態の条件を確認した後で、`use`による借用とcleanupの規則を読む。fixtureの一意所有と明示recordは[§2](#2-公開型)を参照する。

```reml
fn capture_stdio(
  context: TestContext,
  limits: CaptureLimits,
) -> Result<Fixture<CapturedStdio>, TestFailure> !{io, test}

fn cleanup<T>(fixture: Fixture<T>) -> Result<(), TestFailure> !{test}

fn fake_clock(
  context: TestContext,
  start: Instant,
) -> Fixture<FakeClock> !{test, time}

fn fake_network(
  context: TestContext,
) -> Fixture<FakeNetwork> !{test, net}

fn seeded_random(
  context: TestContext,
  seed: uint,
) -> Fixture<Rng> !{test, random}

fn temp_dir(
  context: TestContext,
) -> Result<Fixture<TempDir>, TestFailure> !{io, test}

fn use<T, U>(
  fixture: Fixture<T>,
  run: (T) -> Result<U, TestFailure>,
) -> Result<U, TestFailure> !{test}
```

**stdioのcaptureと復元。**

`capture_stdio`はstdout / stderrの復元actionをfixture ownerに登録し、各streamを独立上限までbyte列として保持する。UTF-8への暗黙変換は行わない。上限到達はtruncated flagで観測可能にする。

cleanup、failure、panic、cancellation、deadline expiryの全経路で、元のstreamを一度だけ復元する。同一processの同時captureは決定的に拒否する。

**仮想状態・乱数・一時directoryの生成。**

| 操作 | 生成するもの | 条件 |
| --- | --- | --- |
| `fake_clock` | `start`から始まる単調なvirtual clock | wall clockを読まない |
| `fake_network` | 実socketを開かないin-process finite network | queue・endpoint・payloadの実装上限を持つ |
| `seeded_random` | 明示seedからの決定的な`Rng`状態 | OS entropyやprocess-wide generatorを読まない |
| `temp_dir` | runtime所有rootの下に作る、衝突しない有限長path | absolute path・traversal・symlink escapeを受理しない。生成途中の失敗でも部分作成物を除去する |

`fake_clock`と`fake_network`の両fixtureは、`TestContext.seed`以外のambient randomnessを使わない。deadlineはfinite操作境界で検査する。

独立したcapture上限、virtual stateの有限境界とdeadline、runtime所有rootと部分失敗の扱いは実行台帳F526で照合する。

**`use`による借用とcleanup。**

| 場面 | 規則 |
| --- | --- |
| 呼び出しと借用 | `Fixture<T>`をconsumeし、payloadをcallbackへ一度だけborrow相当で渡す。payloadをcallback外へescapeさせない |
| 終了とcleanup | callbackの成功・typed failure・panic・cancellation・deadline expiryのいずれでも、cleanupを一度だけ実行する |
| 失敗の合成と解放 | callback結果とcleanupがともに失敗した場合、callback failureを主failureとし、cleanup failureをdiagnosticへ連結する。payload・callback・戻り値のrelease順は固定する |

payloadの型付き借用、全終了経路のcleanupと失敗時の情報・解放順は実行台帳F524で追跡する。

## 5. Test runner API

caseとgroupの構築、case列の実行、reportの表示に使う操作を示す。

```reml
fn test(
  name: string,
  body: (TestContext) -> Result<(), TestFailure>,
) -> TestCase

fn test_with_id(
  id: string,
  name: string,
  body: (TestContext) -> Result<Option<TestSkip>, TestFailure>,
) -> TestCase

fn group(name: string, tests: List<TestCase>) -> TestGroup

fn skip(reason: string) -> Result<(), TestSkip>

fn run(
  tests: List<TestCase>,
  options: TestOptions,
) -> TestReport !{test}

fn run_with(
  tests: List<TestCase>,
  options: TestOptions,
  selected_ids: Option<List<string>>,
  retries: uint,
) -> TestReport !{test}

fn render(report: TestReport, format: ReportFormat) -> string
```

**caseとgroupの構築。**

| 操作 | 所有と構築条件 |
| --- | --- |
| `test` | nameとbody callbackを一つのunique ownerへ移送する。空名・過長名・invalid callback descriptorを拒否する |
| `test_with_id` | 表示名とは別にcase IDを保持する。同じIDを複数渡した実行は、本体を開始する前に `testing.invalid_input` を返す |
| `group` | case owner列を入力順で取り込む。同名caseを暗黙に併合・上書きしない |

現行`run`はcase列を直接受け取る。`TestGroup`はdiscovery / tooling用の構造化単位であり、groupを暗黙にflattenして`run`へ渡さない。

`test` のケースには `std.testing:case/<入力順の0始まり位置>` を割り当てる。実行経路をまたいで同じケースを識別する場合は、`test_with_id` に共通IDまたは対応付けに使うIDを渡す。自動採番の接頭辞 `std.testing:case/` は明示IDに使えない。表示名は重複できる。

**実行順・seed・結果の分類。**

`run`は最大`case_limit`件を入力順に実行する。各caseの`TestContext.seed`は`TestOptions.seed`と安定したcase indexから導出し、ambient entropy、wall clock、process schedulingで変化させない。

`run_with` の `selected_ids` はケースIDの完全一致で選ぶ。`None` の場合はすべてを選び、`Some` の場合は渡した一覧にあるケースを選ぶ。選択されなかったケースは `Excluded`、理由は `selection` とする。ケースの入力順とシード導出に使う位置は選択後も同じであり、件数上限は選択したケースに適用する。

`retries` には0から10までの追加試行回数を指定する。上限を超えた値は本体を開始する前に `TestReport.error` に `testing.invalid_limit` を記録する。失敗したケースだけを同じシードで再試行する。成功または明示スキップでそのケースの試行を終える。集計には最終試行の状態を反映し、全試行のシード、型付き失敗、スキップ理由を `attempts` に開始順で保持する。再試行の開始前に期限が切れた場合は、それまでの失敗と試行を保持し、ケースの理由に `deadline` を記録する。`run` は `None` と追加試行0を指定した場合に相当する。

panic、実行中の期限切れ、resource leak、invalid callbackは`TestFailure`へ変換する。`test_with_id` の本体は `Ok(None)` で成功し、`Ok(Some(TestSkip))` で指定した理由とともに明示スキップし、`Err(TestFailure)` で失敗する。件数上限または期限のために最初の試行を開始できなかったケースは `NotRun` とし、理由に `case_limit` または `deadline` を記録する。

残るcase、captured output、failure message、report列は有限上限を持つ。reportの入力順と件数の条件は[§2](#2-公開型)、実行済み・未実行caseの解放は[§6](#6-abi所有権availability)を参照する。

**reportの表示。**

`render`はreportだけを読む。表示形式は次のとおりである。

| 形式 | 返す内容 |
| --- | --- |
| `Human` | ケースのIDと状態、理由、失敗を安定した行順で示す可読text |
| `Json` | 集計、ケース別の試行・シード・失敗と診断のコード、メッセージ、拡張情報を示す固定field順のUTF-8 JSON |

表示はlocale、terminal幅、色設定、時刻、path環境に依存してはならない。`run` と `run_with` は、`Human` と `Json` の完全な表示を、それぞれエスケープ後の UTF-8 バイト数で測る。いずれかが `output_byte_limit` を超えた場合は、`TestReport.error` に `testing.output_limit` を記録し、診断の `extensions.output_byte_limit` に指定値を保持する。集計、ケース、各試行とその診断はレポート値から参照できる。

上限超過を記録したレポートの表示には、集計と上限超過の失敗を使う。JSON の `cases` は空になる。この表示が収まらない場合、`Human` は診断コードのみ、`Json` は `error.code` のみを返す。診断コードを含む表示も収まらない場合は空文字列を返す。呼び出し側が表示の後に付ける改行はこの上限に含まない。frontendは`TestOptions`や`ReportFormat`のdefaultを合成しない。

typed bodyとskip、case件数・seed・実行結果、bounded reportと表示情報の対応は実行台帳F527で照合する。

## 6. ABI・所有権・availability

**carrierと所有権。**

generic値、`Result<T, E>`、`Pattern<T>`、`Fixture<T>`はtype-erased carrierと型witnessを用いる。ABIはretain / release / callbackを明示し、値のlayout推測、整数handleの偽造、panic越境を許さない。

| 対象 | 所有権の規則 |
| --- | --- |
| `Fixture<T>` | unique owner |
| `Pattern<T>` | shared closure |
| readonly record / failure result | owned aggregate |
| `TestCase` / `TestGroup` | type-erased unique owner。所有するcallback / caseを一度だけreleaseする |

`run` と `run_with` は入力case列をconsumeし、すべてのケースのownerを解放する。

**tagとABIの検証。**

`ReportFormat`はABI v1で`Human = 0`、`Json = 1`の明示tagを持つ。未知tag、stale / foreign owner、ABI version不一致はfail closedとする。

ケースを含む `run` と `render` はnative v2のレポートを使う。v1のエクスポートは従来の6フィールドのレポートを受け渡す。`ReportFormat` のタグはv2でも共通とする。

**engine / targetごとの提供範囲。**

frontend、direct runtime、LLVM AOT、各targetのavailabilityは個別証拠で昇格する。初期実装でnative providerだけを実証した場合、Wasm/WASIは同等providerとfixtureが追加されるまでstable unsupported diagnosticでfail closedとし、portableという名前だけでsupportedへ昇格しない。

公開MIRとmacOS arm64のLLVM AOTで、`test`、`run`、`render` の組み合わせを確認している。回帰試験は `TestContext` のケース別シード、`TestFailure` の診断、パニック後の続行、同じレポートのJSONと可読形式を照合する。 [公開CLIの回帰入力](../../../tools/reml/tests/fixtures/std-testing-value-runner.reml)

型witness・callback descriptorとunique ownerの実接続、ABI検証、生成されたrouteと過去のnative検証記録・現在のavailabilityの対応は実行台帳F528で追跡する。型ごとの条件は[§2](#2-公開型)、fixtureの全終了経路は[§4](#4-fixture-api)も読み合わせる。
