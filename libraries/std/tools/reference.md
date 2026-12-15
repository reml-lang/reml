# `std.tools`

> 正準名: `std.tools`, `std.tools.syntax`, `std.tools.test`, `std.tools.lsp`
>
> 目的: `std.tools.syntax`、`std.tools.test`、`std.tools.lsp` の責務境界を定義し、derive、DSL 向け test 支援、editor support の正本を一冊へ統合する。

まず[§1の責務分担](#1-位置付け)を確認し、[§1.1の読み方](#11-本章の読み方)から必要な領域へ進む。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.tools`, `std.tools.syntax`, `std.tools.test`, `std.tools.lsp` |
| 効果タグ | `effect {runtime}`, `effect {memory}`, `effect {io.async}`, `effect {io}`, `effect {audit}` |
| 契約参照モジュール | `std.parse`, `std.errors`, `std.system.runtime`, `std.system.diagnostics`, `std.system.audit`, `std.system.config`, `std.encode.manifest` |
| 相互参照 | [`std.parse`](../parse/reference.md), [`std.system`](../system/reference.md), [`std.encode`](../encode/reference.md), [`std.concurrency`](../concurrency/reference.md), [`internal`](../internal.md) |

「正式仕様」は文書の成熟度を示す。個別 API の提供状況、engine / target ごとの対応と検証範囲は、各節の注記と実装・検証記録で確認する。

効果タグは本章で扱う操作の分類であり、すべての API に5種類を一律に要求するものではない。必要な効果は個別の署名・条件に従う。`memory` と `mem` などの効果語彙の対応は、実行台帳の F87 で照合する。

契約参照モジュールは、型・診断・実行条件などの定義を読み合わせる先である。利用者の import や、実装の link 依存の一覧とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章は `std.tools` 系列の統合正本章である。3つの専門領域を、次のように分ける。

| 系列 | 扱う責務 | 参照先 |
| --- | --- | --- |
| `std.tools.syntax` | parser metadata からの derive、syntax tree 解析、導出補助 | [§4](#4-stdtoolssyntax) |
| `std.tools.test` | 既存のテスト支援と、DSL・パーサーの期待値を検証する補助 API | [§5](#5-stdtoolstest) |
| `std.tools.lsp` | DSL 向け LSP 基本型、JSON-RPC helper、editor support 支援 | [§6](#6-stdtoolslsp) |

埋め込み DSL の通常利用 API と、manifest / capability / stage / execution plan への接続は [`std.parse`](../parse/reference.md) の `std.parse.embedded` を正本とする。

**実装範囲の記録（2026-08-04）:** 当時は `std.tools.syntax` / `std.tools.lsp` に加えて、`std.tools.test` の basic assertion、source-level matcher、typed parser expectation を fixed pipeline owner としていた。この記録は同日時点の範囲を示す。

テスト支援の責務を読み分ける場合は、移植的な assertion / fixture は [`std.testing`](../testing/reference.md)、benchmark / property / fuzz / doctest / snapshot の独立 package 契約は [`official.testing`](../../plugins/testing/reference.md)を参照する。本章§5の既存面とこれらの正本の対応、実装・移行の時点は実行台帳F516で照合する。

### 1.1 本章の読み方

目的に応じて、次の節へ進む。各系列の具体的な型・署名・所有権・利用条件は、参照先の本文で確認する。

| 確認したいこと | 系列・位置付け | 参照先 |
| --- | --- | --- |
| derive と syntax tree 解析の責務境界 | `std.tools.syntax` | [§4](#4-stdtoolssyntax) |
| DSL・パーサーの期待値の検証や、既存のテスト支援との互換 | `std.tools.test` | [§5](#5-stdtoolstest) |
| LSP 基本型、JSON-RPC helper、diagnostic 変換 helper | `std.tools.lsp` | [§6](#6-stdtoolslsp) |
| 公開標準面に含めない reference kit 群の扱い | 内部実装・教育用の例示 | [§7](#7-内部実装注記-reference-kit-の例示) |

## 2. 初期 API 範囲

本章が最初に整理する範囲を示す。全 API の一覧や、全 engine / target の提供状況は、個別の契約と実装記録を参照する。

| 対象 | 本章で扱う内容 | 参照先 |
| --- | --- | --- |
| parser metadata | derive 補助 | [§4 `std.tools.syntax`](#4-stdtoolssyntax) |
| syntax tree | 解析と export signature への接続 | [§4 `std.tools.syntax`](#4-stdtoolssyntax) |
| DSL のテスト | snapshot / golden / fuzz / parser test 支援 | [§5 `std.tools.test`](#5-stdtoolstest) |
| DSL の editor support | LSP 基本型と JSON-RPC helper | [§6 `std.tools.lsp`](#6-stdtoolslsp) |
| reference kit | 公開面からの退避方針 | [§7の内部実装注記](#7-内部実装注記-reference-kit-の例示) |

reference kit の行は、公開範囲を整理する方針を示す。§7の例示だけを根拠に、kit の型や操作を安定した公開 API として扱わない。

<a name="31-stdtools-共通型"></a>

## 3. 共通の公開型

以下は、共通型と構築関数の宣言断片である。宣言の後で、公開構築経路、値の所有、実装範囲を確認する。

```reml
type ContextBridge

fn ContextBridge.inherit(keys: List<string>) -> ContextBridge // `@pure`

type DslStageBounds = {
  minimum: Option<Stage>,
  maximum: Option<Stage>,
  current: Option<Stage>,
}

type DslExportSignature<T> = {
  name: string,
  category: Option<string>,
  allows_effects: Set<EffectTag>,
  requires_capabilities: List<CapabilityId>,
  stage_bounds: Option<DslStageBounds>,
  extra: Map<string, T>,
}

enum OutputFormat =
  | Json
  | Markdown
  | Human
```

**`ContextBridge`の構築と所有。**

`ContextBridge` は型引数を取らないopaque型である。公開構築には、例えば `use std.tools as Tools` で標準モジュールを導入し、`Tools.ContextBridge.inherit(keys)` を使う。返却値は `keys` の内容を所有し、呼び出し側listへのborrowを保持しない。

**実装注記:** `ContextBridge`の現時点の実行保証はfrontend bindingまでである。native providerとbackend loweringは未接続としてfail-closeする。

**利用者が構築するrecord。**

`DslStageBounds`と`DslExportSignature<T>`は利用者構築可能なreadonly recordである。`DslExportSignature<T>`の正準fieldは6件で、`T`は`extra: Map<string, T>`の値型を表す。

wire descriptorの`schema_version`、`declaration_kind`、`public`、`version`は、source recordのfieldではない。source上のrecordと、出力するdescriptorの項目を区別する。

**`OutputFormat`のcaseと互換表記。**

`OutputFormat::Json`、`OutputFormat::Markdown`、`OutputFormat::Human`を正準constructorとし、tagは順に0、1、2とする。unqualifiedおよびdot表記は互換aliasであり、別の意味caseとして数えない。不明tagを`Human`へ丸めない。

## 4. `std.tools.syntax`

parser metadata からの derive、syntax tree 解析、manifest / export signature と接続する補助は `std.tools.syntax` を正本とする。本節は derive と埋め込み DSL 利用面との接点を示す。DSL 実行本体は [`std.parse`](../parse/reference.md) を参照する。

導出と診断通知の入力を確認するには、[parser metadataからの導出例](../../../tests/examples/practical/std_tools_syntax/auto_derive_basic.reml)と[診断のJSON-RPC通知を作る例](../../../tests/examples/practical/std_tools_lsp/basic_diagnostics_ok.reml)を参照する。

**公開型と所有。**

`DeriveModel`と`LspCapabilities`は、公開syntax関数間で受け渡す正式なopaque型である。利用者は公開factory / transformerを通して構築し、内部fieldや配置を組み立てない。lifecycle ownerはそれぞれ`type:DeriveModel`と`type:LspCapabilities`であり、producer functionを型ownerとして代用しない。

`DeriveModel`、`LspCapabilities`、`LspServer`は不変な共有DTOであり、runtime carrierはpersistent typed ARCとする。`collect_with_source`が返したmodel、`standard_capabilities`が返したcapabilities、`apply_standard_capabilities`が返したserverは、lexical scopeの終了まで所有される。copyはretain、最後のownerの破棄はreleaseとする。

**実装・検証記録（2026-04-09）。**

当時のfrontend側のownerは [typeck_std_tools_syntax_bindings.rs](../../../compiler/frontend/tests/typeck_std_tools_syntax_bindings.rs) と [std_tools_syntax_practical_samples.rs](../../../compiler/frontend/tests/std_tools_syntax_practical_samples.rs)、practical representativeは [auto_derive_basic.reml](../../../tests/examples/practical/std_tools_syntax/auto_derive_basic.reml) である。fixed pipelineの契約は、次の2つのlaneに分けて読む。

| lane | 確認する接続 | 代表例 |
| --- | --- | --- |
| minimal | `collect_with_source` + `standard_capabilities` | [std-canonical-tools-syntax-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-tools-syntax-smoke.reml) |
| richer / apply | `apply_standard_capabilities(..., Lsp.server)` | [std-canonical-tools-syntax-apply-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-tools-syntax-apply-smoke.reml) |

2026-04-09時点では、この2面を別laneとして維持し、1本のsmokeに直列で束ねない。

parser由来のmetadata収集、native ABI入口とRustライブラリ本体の対応、consumerが得る内容と所有の照合は実行台帳F517で追跡する。公開型の登録や代表laneの通過を、全経路で同じderive内容が得られることの証明へ広げない。

## 5. `std.tools.test`

次の9操作の現行physical ownerは`std.tools.test`とする。目的に応じて詳細へ進む。

| 操作 | 扱う支援 | 詳細 |
| --- | --- | --- |
| `check`、`fail`、`assert_eq`、`assert_eq_case`、`assert_round_trip_case` | basic assertionとcase event | [§5.1](#51-basic-assertionとcase-event) |
| `table_test`、`test_parser` | table / parser expectation | [§5.2](#52-parser-expectation) |
| `assert_snapshot`、`fuzz_bytes` | snapshot / fuzz | [§5.3](#53-snapshotとgoldencase) |

このうち`assert_eq`の論理移行先だけは`std.testing.assert_equal`である。[§5.1.1の先行公開条件](#511-assert_eq-compatibility境界)が閉じるまでは、現行名を削除・縮退しない。各操作の値グラフと所有権は[§5.4](#54-値グラフと所有権)で確認する。

`SnapshotMismatch`、`SnapshotMissing`、`FuzzCrash`は、DSL向けtest failureの正準バリアントである。

`DslExpectation::Ast`と`DslExpectation::Error`のようなparse意味論に属する語彙は、[`std.parse`](../parse/reference.md)の`std.parse.embedded`を参照する。

### 5.1 basic assertionとcase event

以下は5操作の宣言断片である。値グラフと所有権の共通契約は[§5.4](#54-値グラフと所有権)を参照する。

```reml
fn check(condition: bool, case: string) -> bool
fn fail(case: string) -> int
fn assert_eq<T>(actual: T, expected: T) -> Result<(), Diagnostic>
fn assert_eq_case<T>(case: string, actual: T, expected: T) -> Result<(), Diagnostic>
fn assert_round_trip_case<T>(case: string, original: T, reparsed: T) -> Result<(), Diagnostic>
```

**既存sampleの段階移行。**

`check`と`fail`は、case名を伴うassertionとして既存sampleの移行を支援する。

| 操作 | 移行元のsample | 返値とcaseの扱い |
| --- | --- | --- |
| `check` | 真偽値を合成する形式 | 結果をそのまま返す。falseの場合だけcase名を表示する |
| `fail` | 失敗数を合算する形式 | case failure eventを記録して`1`を返す |

新規コードではtypedな`assert_*`を優先する。

**named caseと差分比較。**

named caseは [test-event.schema.json](../../../tools/reml/schemas/test-event.schema.json)に従うcase eventを生成する。failureは最低限`case`、`engine`、`diagnostic_code`、`actual`、`expected`を持ち、位置を伴う場合は`span`を持つ。

互換 `main` のv1個別イベントには、上記Schemaのフィールドを記録する。公開MIRが取得したテーブル検査などの補助情報は実行結果に保持し、互換runnerが集約レポートの `assertions[].details` に載せる。個別イベントと実行結果の両方に同じ検査があるときは、集約レポートの観測件数に一度だけ加える。

engine differentialは、case event projectionとexecution projectionの両方を比較する。成功eventに含まれるengine固有の表示詳細は比較対象にしない。

本節が参照するcase eventは、`schema_version: 1`を持つ形式である。第一級`test`の`reml.test-event/2`との接続は、[`std.testing`](../testing/reference.md)と各runnerの契約を読み合わせる。Schemaによる受理、writerが記録する内容、差分比較が用いる項目は、それぞれ確認する。

**実装との照合:** failure情報の必須条件、writer間の形式、event sinkが失敗した場合の返値・診断は実行台帳F518で追跡する。既存Schemaや一部のprojection検査が通ることを、本節の全条件への適合とは扱わない。

#### 5.1.1 `assert_eq` compatibility境界

**現行sourceの型と所有。**

現行physical sourceは`std.tools.test.assert_eq<T>(actual: T, expected: T) -> Result<(), Diagnostic>`とする。2引数は同じ`T`であり、呼出中だけborrowする。成功・失敗とも、返却`Result`とそのpayloadは入力値graphから独立したowned値である。

**構造比較と失敗時の表示。**

比較はBool、Int、Float、Char、Str、Unitなどのscalarだけでなく、同じconstructor tagとpayloadを持つADT、同じfield数と順序を持つrecord、list/tuple相当のaggregateへ再帰する。比較対象のADT / record / list / tupleでは、source constructor名・record field名を保持する。不一致の`Diagnostic.extensions` には、`actual` と `expected` の表示を文字列として保持する。

**正準targetとsourceの保持条件。**

logical canonical targetは`std.testing.assert_equal`であり、公開契約は[`std.testing`](../testing/reference.md)に置く。2026-11-04に照合したcatalog / frontendには、`Eq + Debug` constraintと`TestFailure`を使うtargetの正準登録がある。登録の存在と、engineごとの提供・情報保存変換・移行同値性の完了は分けて確認する（F516）。

sourceは、次の条件がすべて揃うまで互換面として保持する。

1. targetのphysical contract、frontend、LLVM/direct runtime、MIRが先行利用可能になっている。
2. sourceとtargetの意味同値性。
3. 正確なfix-it。
4. 利用観測。
5. 移行期間。
6. 明示的なremoval authorization。

sourceもtargetもpreludeへ浅く再exportしない。testing capability IDは判断由来であり、個別engineのavailabilityを代替しない。

自動修正を提示するには、その呼び出しで選ばれる `Eq.eq` が旧構造比較と同じ合否を返すこと、型制約を満たすこと、呼び出し側が読んでいる診断情報を修正後も取得できることを確認する。たとえば、IDで比較するレコードの名前も検査したい場合は、`std.testing.assert_equal` でIDと名前をそれぞれ比較する。エラーを処理する場合は、`Result<(), Diagnostic>` から `Result<(), TestFailure>` への変更に合わせ、必要なコード・メッセージ・補助情報を `TestFailure.diagnostic` から取得できるかを個別に確認する。 [移行判断N135](decisions/rationale.md#n135-構造比較アサーションの移行)

LSPは、組み込みの整数・真偽値・文字・文字列を比較し、`Ok(_)` と `Err(_)` の分岐で両ペイロードを捨てる直接呼び出しを対象に置換を提示する。置換後のソースを再解析・型検査し、参照が標準の `assert_equal` に解決されることを確認する。比較の同等性、トレイト、または診断の利用に確認が必要な場合は、該当する理由と確認方法を案内する。

> **先行公開条件の履歴:** 以前は target を draft とし、`Eq + Debug` constraint、公開 `TestFailure` owner、`Diagnostic -> TestFailure` の情報保存変換が未閉鎖であるため、target を physical surface または frontend alias として公開しないと記していた。現在の正準登録と、この先行条件の完了・source の互換終了は、それぞれ照合する。

### 5.2 parser expectation

以下は公開操作の宣言断片である。続いて、factoryが作るopaque値、検証する内容、不正入力の拒否条件を確認する。

```reml
fn expectation.error<T>(expectation: ParserErrorExpectation) -> ParserExpectation<T>
fn table_test<T>(cases: List<{ input: T, expected: string }>, render: fn(T) -> string) -> Result<(), Diagnostic> where T: Shareable
fn test_parser<T>(parser: Parser<T>, cases: List<ParserCase<T>>) -> Result<(), Diagnostic>
```

**公開型とfactory。**

`TestMatcher<T>`は、Any / Exact / Pattern / List / Recordの閉じた意味shapeを持つopaque型である。利用者は`matcher.any/exact/pattern/list/record`を使い、raw constructorやfieldを組み立てない。runtime tag番号やnumeric record keyは公開契約に含めない。

`ParserExpectation<T>`は、Ast / Error / AstRest / AstSpan / Recovered / Metrics / Goldenの閉じた意味shapeを持つ。各factoryが検証対象とする内容を、次の表で読み分ける。

| factory | 検証する内容 | 条件・参照先 |
| --- | --- | --- |
| `expectation.ast` | 値だけを検証する短縮形 | 値のmatcherを使う |
| `expectation.ast_rest` | 値と未消費入力 | 期待するrestを指定する |
| `expectation.ast_span` | 値とbyte span | 負のstart / end、start > endを拒否する |
| `expectation.recovered` | 値とrecoveryの有無 | 期待するrecovery有無を指定する |
| `expectation.metrics` | 値と最小recovery回数 | 負の最小回数を拒否する |
| `expectation.error` | `error_expectation(code, at, message)`が表す診断条件 | codeと位置を表示文より優先し、messageは任意の部分一致条件とする |
| `expectation.golden` | `golden_case`が表すfixture | [§5.3](#53-snapshotとgoldencase)の検証専用の条件に従う |

`ParserCase<T>`はname / source / expectationを一組として保持する。`ParserErrorExpectation`と`ParserGoldenCase`は、それぞれのfactory引数を保持する不変値graphである。これらと`ParserExpectation<T>`は、いずれもsource上はopaqueである。raw tag、field、存在しないgetterや`with_*` modifierを公開しない。

`ParserCase<T>`の構築経路は`case(name, source, expectation)`であり、`RunConfig`をfieldに持たない。値グラフの所有は[§5.4](#54-値グラフと所有権)を参照する。

**位置・回数の不正値。**

`TestAt`は、UTF-8の非負byte offsetを表すopaque型である。`at.offset(offset: int) -> Result<TestAt, Diagnostic>` は、負の位置を構築時に拒否する。

`expectation.ast_span` と `expectation.metrics` は `Result<ParserExpectation<T>, Diagnostic>` を返す。`ast_span` は負の始点・終点と逆転した範囲を、`metrics` は負の最小回復回数を構築時に拒否する。これらの制約がないファクトリは値を直接返す。呼び出し側は前置の `try` または明示的なエラー処理で構築結果を扱う。有効な期待条件と解析結果の不一致は `test_parser` の実行時に報告する。

拒否する段階、診断、MIRとLLVM AOTの検証条件は、[採用仕様N137](decisions/rationale.md#n137-パーサーの期待条件の構築と参照ファイルの検証)を参照する。

### 5.3 snapshotとGoldenCase

**検証と更新を分ける。**

| 対象 | 通常実行での条件 |
| --- | --- |
| source-level `assert_snapshot` | 通常実行とCIで読み取り専用。missing snapshotを暗黙記録しない |
| `golden_case` / `expectation.golden` | `REML_TEST_FIXTURE_ROOT` 配下の既存の通常ファイルを読み取り専用で参照する。相対パスはこのルートから解決する。参照途中のシンボリックリンクは拒否する |

通常のMIRとLLVM AOTで `assert_snapshot` を検証するときは、`REML_SNAPSHOT_ROOT` で指定したディレクトリから `<name>.snap` を読む。指定がないときは作業ディレクトリの `snapshots` を参照する。UTF-8テキストの改行を揃えて比較する。スナップショットとGoldenはいずれも、参照ファイルの欠落、読み取り失敗、比較結果の不一致を区別して診断する。

`reml test --compat-main` も `REML_SNAPSHOT_ROOT` を実行側へ渡す。指定がない場合は、プロジェクトの `snapshots` を既定の参照先とする。

snapshotの変更候補は `reml test --update-snapshots --id TEST_ID --snapshot-name NAME --candidate FILE SOURCE` で作る。第一級テスト1件を使い、指定した名前の観測を1回だけ収集する。LLVM AOTでは公開MIRとネイティブ実行で観測が一致した場合に候補を保存する。候補にはケースID、保存先、更新前の内容、提案内容と差分を含める。候補ファイルは保存領域の外に作る。

レビュー後は `reml test --apply-snapshot FILE --approve-digest SHA256` で適用する。候補ファイルのダイジェスト、設定済みの保存先、更新前の内容を照合し、保存領域内の1ファイルを原子的に置き換える。同じ内容がすでに適用済みの場合はその結果を返す。候補の生成と適用はCIで拒否する。 [CLIの終了状態と結果](../../../tools/reml/reference/package-manager-cli.md#34-reml-test)

**fuzzの失敗と再現情報。**

`fuzz_bytes`のfailureは、seedと縮小済みbyte列を診断contextへ保存し、fixtureへ昇格できるようにする。

**public MIRとreportへの投影。**

public MIR実行では、`assert_snapshot`、`table_test`、`fuzz_bytes`を正準operation identityのままdispatchする。第一級testでは、`table_test` の行と `fuzz_bytes` が生成した候補を、親テストに結び付けた子ケースとして報告する。最初の呼び出しでは `row-0`、`fuzz-case-0` のように入力順の番号を使う。同じ操作を繰り返し呼ぶ場合は、`table-1-row-0`、`fuzz-1-case-0` のように呼び出し順を含める。失敗で後続の評価を中止した場合は `not_run`、子ケースIDで選択した対象以外は `excluded` とする。

`reml.test-report/2` の添付は、表と生成入力では該当する子ケースの試行に、snapshotでは実行したテストの試行に記録する。

| 操作 | attachmentへ残す情報 |
| --- | --- |
| table | 行番号、比較した値 |
| fuzz | seedまたはそのハッシュ、候補番号、case budgetとbyte budget。失敗時はseed、元の生成入力、縮小済み入力、コールバックの診断 |
| snapshot | ID・検証モード・観測した値のダイジェスト |

`--compat-main`のsource-`main`互換laneだけは、移行期間中`reml.test-report/1`を維持する。table mismatch、fuzz property failure、snapshot missing/mismatchは成功reportへ丸めず、該当operationと再現情報を保持する。

大きな子ケースの添付は、ソースに隣接する `target/reml/test-attachments` に完全な内容を保存する。レポートはファイルのパスとSHA-256を持つ。

fixtureの読取境界、更新経路とCI禁止、fuzz再現情報とreport世代ごとの保存範囲は実行台帳F520で照合する。登録されたoperationやattachmentの存在と、各経路で必要な内容が保持されることを分けて確認する。

### 5.4 値グラフと所有権

**値グラフの構築と解放。**

`TestMatcher<T>`、`TestAt`、`ParserErrorExpectation`、`ParserGoldenCase`、`ParserExpectation<T>`、`ParserCase<T>`のruntime表現はReml ARCで管理する。constructorが返すowned値と、呼び出し側が渡す入力の所有を次のように区別する。

| 段階 | 所有権の規則 |
| --- | --- |
| constructor呼び出し中 | 引数をborrowする |
| 返却ownerの構築 | matcher、expectation、case payload、list、recordを自身のnested ownerとしてretainする。構築後、呼び出し側は元ownerをdropできる |
| 最終ownerのdrop | 最終caseまたはexpectationをdropするまでnested payloadを有効に保ち、最後のownerのdropで各nested payloadを一度だけ再帰解放する |

**consumerとcallbackの所有。**

`assert_eq`、`assert_eq_case`、`assert_round_trip_case`、`assert_snapshot`、`table_test`、`fuzz_bytes`、`test_parser`は入力を呼び出し中だけborrowする。成功・失敗とも、入力から独立したowned `Result<(), Diagnostic>`を返す。

callbackやparserを呼び出す操作には、次の規則も適用する。

- `table_test` は各行の `Shareable` な入力を保持し、レンダラーに渡して得た文字列を期待値と比較します。レンダラーが同じ文字列を返す場合も、新しい文字列を返す場合も、呼び出し後にケースを再利用できます。
- `fuzz_bytes`はcallbackへ渡したbyte arrayをcall後に解放し、callbackが返すowned `Result`を全constructor経路で消費する。
- `test_parser`はparserとcase graphをborrowする。`Exact(int)`の期待値はcase graph内の値を実行中だけ参照し、再boxingした所有者不明値を生成しない。

**caseの公開形と構築経路。**

`table_test`のcaseは公開型を増やさず、`input: T`と`expected: string`を持つ構造recordとする。余分なfieldは許容しない。`test_parser`の正準構築経路はopaque `ParserCase<T>` factoryである。従来の構造的case入力はP30-016で公開型検査から除外し、`List<ParserCase<T>>`へ収束する。

§5.2のgenericなrenderer署名と本節の一時文字列の扱い、callback返却値とnested ownerの解放経路は実行台帳F521で照合する。collection型の時点差はF519に残す。

**過去の統合代表。**

2026-08-04時点のfixed pipeline代表は[authoring-test-source-projection-smoke.reml](../../../tests/examples/runtime_smoke/authoring-test-source-projection-smoke.reml)とし、Mini Lisp / JSONの言語処理系sampleをcase eventの統合代表とする。この時点の代表例と、現在の各経路の所有権・失敗情報の適合は分けて確認する。

## 6. `std.tools.lsp`

DSL向けのLSP基本型、JSON-RPC helper、diagnostic変換helperは`std.tools.lsp`を正本とする。parser metadataからのderive本体は[§4 `std.tools.syntax`](#4-stdtoolssyntax)を、diagnostic transport一般のschemaは[`std.system`](../system/reference.md)を参照する。

**DTOの所有とseverityの構築。**

`LspPosition`、`LspRange`、`LspDiagnostic`は不変な共有DTOとし、runtime carrierはpersistent typed ARCとする。

| 操作 | 所有権の規則 |
| --- | --- |
| DTOの構築 | `range`は構築時のposition値を、`diagnostic` / `diagnostic_related`はrange、message、関連情報を自身のowned nested payloadとして保持する。入力ownerを借用したまま保持してはならない |
| 代入・引数受け渡し・解放 | retainによるowner copyを行い、scope終了と未使用temporaryはreleaseする |
| consumerの呼び出し | `encode_publish`等はDTOをborrowする。呼び出し完了後も元ownerは有効である |

`List<LspDiagnostic>` と `Array<LspDiagnostic>` は、格納した診断の共有参照を所有する。コンストラクターから受け取った参照を解放した後も、コレクションを使って通知を構築できる。

`LspDiagnosticSeverity`は`Error`、`Warning`、`Information`、`Hint`の4値を持つ。`use std.tools.lsp as Lsp` で導入した場合、例えば `Lsp.DiagnosticSeverity.Warning` と書く。runtime carrierはpersistent typed ARCとする。copyはretain、最後のownerのdropはreleaseであり、providerが返したowned値を未解放のBoxとして残してはならない。

`encode_publish` と `encode_publish_versioned` は、その4値をJSON-RPC通知の `severity` で順に整数 `1`、`2`、`3`、`4` として出力する。診断コードがない場合は `code`、文書版を指定していない場合は `version` を省略する。 [LSP 3.17のDiagnostic](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#diagnosticSeverity) [PublishDiagnosticsParams](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#publishDiagnosticsParams)

DTOの型・位置の単位と失敗変換、consumerが保持する診断情報、各実行経路の所有権は実行台帳F522で照合する。raw ABIの補正やfallbackを、この公開契約に新しく追加する規則として扱わない。

**過去の実装確認と最小代表。**

| 確認時点と範囲 | owner・代表例・証跡 |
| --- | --- |
| 2026-04-04 frontend | ownerは[typeck_std_tools_lsp_bindings.rs](../../../compiler/frontend/tests/typeck_std_tools_lsp_bindings.rs)と[std_tools_lsp_practical_samples.rs](../../../compiler/frontend/tests/std_tools_lsp_practical_samples.rs)。[basic_diagnostics_ok.reml](../../../tests/examples/practical/std_tools_lsp/basic_diagnostics_ok.reml)を`range` / `diagnostic` / `encode_publish` / `DiagnosticSeverity::*`の最小代表として読む |
| 2026-04-09 fixed pipeline | ownerは[std-canonical-tools-lsp-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-tools-lsp-smoke.reml)。当時のcurrent contractは`Lsp.range` / `Lsp.DiagnosticSeverity::Warning` / `Lsp.diagnostic` / `Lsp.encode_publish`の最小閉路とし、当時の出力名は[LSP 診断の符号化の記録](../decisions/smoke-history.md#stdtools)を参照する |

これらの日付付き記録と、現在のsourceから構築した処理系による検証は区別する。

### 6.1 `official.parse.tooling.diagnostics` への製品境界

| API | 役割と入出力 |
| --- | --- |
| `std.tools.lsp.diagnostic`（`IAPI-AA16EF027160`） | 範囲・重要度・メッセージから単一の `LspDiagnostic` を構築する。標準ライブラリだけで呼び出せる |
| `official.parse.tooling.diagnostics`（`IAPI-F7C5B56FED4C`） | `ToolingParse<T>` を借用し、独立して所有できる `List<Diagnostic>` を返す。解決済みの `reml-official-parse` artifact を必要とする |

パーサーから取得した `Diagnostic` は、その解析に使った版のソースを参照してLSP用に変換する。元のUTF-8バイト範囲を合意した位置符号化で表し、重要度、メッセージ、診断コード、関連情報を対応するLSPフィールドへ移す。 [公式パーサーの公開署名](../parse/reference.md#182-公開型と署名) [診断の座標](../errors/reference.md#81-diagnostic-完全構造)

同じサーバーから同じ文書・同じ版へ通知するときは、構文の診断と、その版について構築した独自の診断を一つの一覧にまとめる。一部が解消した版では残りの診断を送り、すべて解消した版では空の一覧を送る。 [N138の採用仕様](decisions/rationale.md#n138-診断の構築と取得をlsp通知へつなぐ)

`official.parse.tooling.encode_publish_diagnostics` は、解析時の `source_id` をLSPのURIに、`version` を通知の文書版に使う。呼び出し元は、`additional` にその文書版の `LspDiagnostic` を渡す。解析で付いた診断の後に追加診断を並べる。診断が他の文書を参照する場合は、解析時の関連文書を `related_documents` に渡す。関係先の本文を取得できない場合、同じ `source_id` が重複する場合、または範囲が指定した本文のUTF-8文字境界と一致しない場合は `ToolingError.InvalidDocument` を返す。 [公開署名](../parse/reference.md#182-公開型と署名)

両方のAPI ID、標準コンストラクターの `Lsp_u002Ediagnostic` エントリーと所有権、公式パッケージの有効化条件を維持する。2026-09-13の独立Darwin arm64 C consumerの結果は当時の提供記録として参照できる。 実行台帳F343

## 7. 内部実装注記: reference kit の例示

旧reference kit群は、reference implementationと教育用サンプルとして有用である。次の宣言断片は、その設計を理解するための例示として読む。

object model、GC strategy、actor bridge、VM実装ループを公開標準面として固定するのは早いため、本章では詳細仕様を持たない。以下の型名やfieldの例から、利用者向けの構築APIやruntime ABIを導かない。

```reml
enum GcStrategy =
  | Arena
  | RefCount
  | MarkAndSweep

type GcHeap = { strategy: GcStrategy }
type GcRef<T> = { heap: GcHeap, ptr: int }
type RootScope = { heap: GcHeap, roots: List<int> }

type GcError = { kind: GcErrorKind, message: string }

enum GcErrorKind =
  | AllocationFailed
  | CollectFailed
```

長期保守の正本は[`internal`](../internal.md)またはguides / examples側へ退避する。公開契約と内部実装の区分は[internalの読み分けの原則](../internal.md#読み分けの原則)を参照する。

この例の`RootScope`と、[std.interop §9.6の公開`RootGuard`](../interop/reference.md#96-代表ユースケースと-gc-連携)の型・所有権を、同名のRust実装や似た役割だけで同一視しない。公開GC連携と内部の保持・解除の対応は実行台帳F498で確認する。

<a name="3-互換注記"></a>

## 互換と移行

旧 DSL 系列の説明は、責務ごとに次の担当先へ読み替える。通常利用の埋め込み DSL API は、§1に示した `std.parse.embedded` を参照する。

| 旧系列で扱っていたもの | 担当先・退避先 | 詳細 |
| --- | --- | --- |
| parser metadata からの derive | `std.tools.syntax` | [§4](#4-stdtoolssyntax) |
| DSL・パーサーの期待値の検証や、既存のテスト支援との互換 | `std.tools.test` | [§5](#5-stdtoolstest) |
| LSP 基本型、JSON-RPC helper、editor support | `std.tools.lsp` | [§6](#6-stdtoolslsp) |
| reference kit 群 | 内部実装層または guides / examples | [§7](#7-内部実装注記-reference-kit-の例示) |

reference kit 群は公開 stdlib の安定 surface としては範囲が広すぎるため、上記の退避先で扱う。対応表は責務の配置を示すものであり、旧名の現在の受理や削除を一括して決めるものではない。個別の互換契約と、[標準ライブラリの選定・階層化 §9の互換性原則](../stdlib-selection-and-layering.md#9-互換性原則)を確認する。`assert_eq` の移行は[§5.1.1](#511-assert_eq-compatibility境界)、LSP 診断と公式 parse package の境界は[§6.1](#61-officialparsetoolingdiagnostics-への製品境界)を参照する。

**実装範囲の履歴（2026-04-09）:** [ツール群の確認範囲の記録](../decisions/smoke-history.md#stdtools) は、当時の `syntax` / `lsp` の fixed pipeline と、`test` の frontend practical の範囲を閉じた記録である。その後の P80 完了・maintenance と、新しい追補計画を起票する条件は、[current handoff](../maintenance.md)と[P80最終handoff](../maintenance.md)で確認する。4月時点の未接続箇所を、そのまま現在の実装状況として扱わない。
