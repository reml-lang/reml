# `official.testing` のテスト実行と結果

<a name="reml-official-testing-package-specification"></a>

プロパティテスト、ファズ、ベンチマーク、doctest、スナップショットの実行結果を扱う。共通の[公開 API](#3-values)に加え、用途ごとに実行条件、上限、失敗時に残す情報を確認できる。 [標準のテスト API](../../std/testing/reference.md)

<a name="1-package-identity-and-activation"></a>

## パッケージの有効化

`official.testing` は、独立して版を管理する `reml-official-testing@0.1.x` package に属する。

| 項目 | 値 |
| --- | --- |
| package | `reml-official-testing@0.1.x` |
| namespace | `official.testing` |
| ABI family | `reml-official-testing-0.1-v1` |

namespace・型・constructor・値は、依存解決器が一致する package artifact を検証した後に限り利用できる。core 標準ライブラリへの登録と、暗黙の代替経路（ambient fallback）は禁止する。

初期実装の対象と、他の環境の扱いを次のように分ける。

| 対象 | 対応の範囲 |
| --- | --- |
| Darwin arm64 | 初期実装の対象。 |
| Linux、Windows、JIT、interpreter | 未監査。 |
| Wasm / WASI | 互換 package provider が提供されるまでは、`official.testing.unsupported_target` で拒否する（fail-close）。 |

引数の省略と明示的な options / policy は[公開 API](#公開-api)、所有権と ABI の失敗境界は[所有権と ABI](#所有権と-abi)を参照する。登録・artifact 検証と対応環境の照合事項は実行台帳F831へ引き継ぐ。

<a name="2-types"></a>

## 公開型

| 型 | 役割・条件 |
| --- | --- |
| `Arbitrary` | fuzz target が使う、生成と縮小のための型付き証拠（witness）。 |
| `Snapshot` | 決定的な構造 snapshot renderer が受け入れる値を示す marker。 |
| `BenchmarkContext` | `warmup_iterations`、`sample_iterations`、`sample_time_limit` を持つ、読み取り専用（readonly）の record。 |
| `Benchmark` | 名前、反復回数、実行順に並んだ `Duration` sample を持つ、所有される readonly の結果。 |
| `DocTest` | `path`、`name`、`source`、1始まりの `line` を持つ、不変の source snapshot。 |
| `FuzzTarget`、`PropertyTest` | 不変で一意の package owner。artifact で検証済みの型付き callback / witness descriptor を保持する。コピーは禁止し、解放には版を持つ操作を使う。 |
| `PropertyOptions` | `seed`、`cases`、`max_shrinks`、`size_limit` を明示する。 |
| `PropertyReport` | seed、実行した case 数と縮小回数、および省略可能な所有された `official.testing.TestFailure` を持つ。 |
| `official.testing.CasePolicy` | ケースIDの接頭辞 `id_prefix`、対象ID列 `selected_ids: Option<List<string>>`、件数上限 `case_limit`、追加試行の上限 `retries` を持つ。 |
| `official.testing.CaseReport` | `seed`、入力順の `cases: List<official.testing.CaseResult>`、実行全体の `error: Option<official.testing.TestFailure>` を持つ。 |
| `official.testing.CaseResult` | `id`、表示名 `name`、標準と同じ `TestCaseStatus` の `status`、省略可能な `reason`、順序付きの `attempts` を持つ。 |
| `official.testing.CaseAttempt` | 1始まりの `attempt`、`status`、`seed`、省略可能な `failure` と `counterexample` を持つ。 |
| `official.testing.Counterexample` | 省略可能な `original: Option<string>` と `shrunk: Option<string>`、縮小候補を評価した回数 `shrink_attempts`、添付を取得できなかった場合の `evidence_error: Option<string>` を持つ。doctestでは固定ソースを `original` に持つ。 |
| `SnapshotPolicy` | `Check` または `Update` からなる閉じた sum。 |
| `official.testing.TestFailure` | 安定した `code`、人が読む `message`、省略可能な構造化 `Diagnostic` を持つ readonly record。 |
| `official.testing.TestOptions` | `seed`、`case_limit`、`output_byte_limit`、`deadline` を明示する。 |
| `official.testing.TestReport` | 発見・成功・失敗の件数と、順序を保った failure 列を持つ。 |

`Generator<T>`、`List<T>`、`Path`、`Deadline`、`Duration`、`Diagnostic`、`Option`、`Result`、`string`、`uint`、`int`、`Unit` は、既存の正準 identity を再利用する。

`TestFailure`、`TestOptions`、`TestReport` のパッケージ側の型は `official.testing` で修飾する。同じモジュールで `std.testing.TestReport` と `official.testing.TestReport` を使うと、それぞれの公開フィールドを参照できる。

seed・case 数・縮小と上限は[プロパティテストとファズ](#プロパティテストとファズ)、`SnapshotPolicy` の読取りと更新は[スナップショットの比較と更新](#スナップショットの比較と更新)、入力の借用・所有権移動・解放は[所有権と ABI](#所有権と-abi)を参照する。portable testing との境界は[std.testing](../../std/testing/reference.md)と読み合わせる。型 identity・構築・readonly の照合は実行台帳F832、型付き descriptor と一意所有・解放の照合はF833へ引き継ぐ。

<a name="3-values"></a>

## 公開 API

```reml
fn official.testing.benchmark.benchmark(
  name: string,
  context: BenchmarkContext,
  run: (BenchmarkContext) -> Unit,
) -> Result<Benchmark, official.testing.TestFailure> !{test}

fn official.testing.doctest.discover(
  paths: List<Path>,
  options: official.testing.TestOptions,
) -> Result<List<DocTest>, official.testing.TestFailure> !{io}

fn official.testing.doctest.run(
  tests: List<DocTest>,
  options: official.testing.TestOptions,
) -> official.testing.TestReport !{test}

fn official.testing.doctest.run_cases(
  tests: List<DocTest>,
  options: official.testing.TestOptions,
  policy: official.testing.CasePolicy,
  evaluate: (DocTest) -> Result<string, official.testing.TestFailure>,
) -> official.testing.CaseReport !{test}

fn official.testing.fuzz.target<Input: Arbitrary>(
  name: string,
  check: (Input) -> Result<Unit, official.testing.TestFailure>,
) -> FuzzTarget

fn official.testing.property.property<T>(
  name: string,
  generator: Generator<T>,
  check: (T) -> Result<Unit, official.testing.TestFailure>,
) -> PropertyTest

fn official.testing.property.property_with_shrink<T>(
  name: string,
  generator: Generator<T>,
  check: (T) -> Result<Unit, official.testing.TestFailure>,
  shrink: (T) -> List<T>,
) -> PropertyTest

fn official.testing.property.run(
  test: PropertyTest,
  options: PropertyOptions,
) -> PropertyReport !{test}

fn official.testing.property.run_cases(
  test: PropertyTest,
  options: PropertyOptions,
  policy: official.testing.CasePolicy,
) -> official.testing.CaseReport !{test}

fn official.testing.snapshot.assert_snapshot<T: Snapshot>(
  name: string,
  value: T,
  policy: SnapshotPolicy,
) -> Result<Unit, official.testing.TestFailure> !{io}
```

frontend は default 引数を補わない。呼び出し境界では、options と snapshot policy を常に明示する。

`doctest.run_cases` の呼び出し効果には、`test` と `evaluate` の呼び出し効果を含む。

利用条件は[パッケージの有効化](#パッケージの有効化)、公開型は[公開型](#公開型)、入力の借用と所有権移動・ABI は[所有権と ABI](#所有権と-abi)を参照する。従来の宣言と各 consumer の署名・型効果・明示引数の照合事項は実行台帳F834を参照する。

<a name="4-determinism-and-limits"></a>

## プロパティテストとファズ

property と fuzz の実行では、seed を明示し、case の順序を安定させ、決定的な幅優先探索によって縮小する。

| 項目 | 範囲 |
| --- | --- |
| `cases` | `1..=100000` |
| `max_shrinks` | `0..=10000` |
| `size_limit` | `1..=1048576` bytes |

通知した case または benchmark sample ごとに、callback をちょうど1回呼ぶ。provider の障害は `official.testing.TestFailure` とし、黙って成功へ変換してはならない。

`PropertyTest` は、所有権を移された `Generator<T>` を次の順序で使う。

| 段階 | Generator から得る列 |
| --- | --- |
| 最初の失敗まで | 主となる case の列。 |
| 最初の失敗後 | 残りの値を、決定的な幅優先の縮小候補列として、`max_shrinks` を上限に消費する。 |

この規約は ABI v1 の一部であり、隠れた暗黙の縮小 provider（ambient shrink provider）を使わずに済む。

<a name="41-ケース別プロパティレポート"></a>

### ケース別プロパティレポート

`run_cases` は主入力列の0始まりの位置を使い、`<id_prefix>#case-<index>` をケースIDとする。同じ表示名でも接頭辞または位置が異なればIDを区別できる。呼び出し側が他経路との対応を管理するときは、その経路の安定IDを接頭辞に使える。`seed` は実行条件として各試行とレポートに記録する。入力列は渡した `Generator<T>` が決める。

| 条件 | 結果 |
| --- | --- |
| ID選択の対象外 | `Excluded`、理由 `selection`、試行は空。 |
| 選択されたが件数上限に到達 | `NotRun`、理由 `case_limit`、試行は空。 |
| 先行するケースがすべての試行で失敗 | 後続の対象ケースは `NotRun`、理由 `earlier_case_failed`。 |
| 生成器が対象位置より前に終端 | 実行全体の `error` を設定し、未実行の対象ケースに `generator_exhausted` を記録する。 |
| 追加試行 | 同じ入力で最大 `retries` 回繰り返す。最終試行からケースの成否を決め、先行する失敗の診断と反例を保持する。 |

`case_limit` は0〜100,000、`retries` は0〜10。IDで後方のケースを実行するときは、その位置まで入力を進める。対象外の入力には検査コールバックを呼ばない。

縮小には `property_with_shrink` で束縛した同じ型のコールバックを使う。最終試行で失敗した入力を起点に、返された候補を列順・幅優先で検査する。元と同じ失敗コードを返す候補から次の候補列を得る。検査した候補数が `max_shrinks` に達した時点で終了し、同じ失敗を返した最後の候補を保持する。別のコードの失敗を初回の診断に上書きすることはない。`max_shrinks` が0の場合も元の反例を取得する。

反例は既存の構造レンダラーで描画する。1値につき `size_limit` UTF-8バイト、実行全体で16 MiBを上限とする。描画できなかった値は省略し、理由コードを `evidence_error` に記録する。`failure` は保持する。

<a name="42-ベンチマークとdoctest"></a>

## ベンチマークと doctest

### ベンチマークの計測

ベンチマークでは、ウォームアップの反復と計測結果を次のように扱う。

| sample | 返却する sample 列での扱い |
| --- | --- |
| warmup | 含めない。 |
| 計測した sample | 実行順を保つ。計測には単調時計を使う。 |

反復回数0、overflow、期限切れ、不正な callback descriptor は、型付きエラーで失敗する。

### doctest の発見と実行

doctest のソースは発見時に固定する。実行時はそのソースを評価器へ渡す。

| 対象 | 規則 |
| --- | --- |
| 発見時の入力 | path は最大4096件。 |
| 発見結果の順序 | path / name / line の順で安定させる。 |
| source text | 発見時に snapshot として固定する。実行時に周囲のファイルを読み直さない。 |
| output | `output_byte_limit` を上限とする。 |

<a name="43-ケース別doctestレポート"></a>

### ケース別 doctest レポート

`doctest.run_cases` は入力リストの順にケースを返す。同じ文書内の例を `<id_prefix>#doc:<path>:<line>` で識別する。`path` は `DocTest.path` の表記、`line` はコード片の1始まりの開始行である。入力順や表示名から独立したIDであり、IDの重複は評価前にエラーにする。

実行時は `DocTest` が持つ固定ソースを `evaluate` に渡す。評価器は成功時に取得した出力を `Ok(string)` として返し、構文・型・実行上の失敗を `Err(TestFailure)` として返す。評価器は利用者が選び、コンパイラ・実行方式・評価中の時間制限を設定する。

| 条件 | 結果 |
| --- | --- |
| IDが選択対象外 | `Excluded`、理由 `selection`。 |
| コード片の先頭にあるコメント列に `// doctest:skip 理由` がある | `Skipped`、指定理由を保持する。空の理由と複数の指定は入力エラー。 |
| 開始時点で期限切れ | `NotRun`、理由 `deadline`。 |
| 件数上限に到達 | `NotRun`、理由 `case_limit`。 |
| 評価器が成功を返した | `Passed`。呼び出しから戻った時点で期限切れなら、その試行を `official.testing.deadline_exceeded` で失敗とする。 |
| 評価器が失敗を返した | 診断と固定ソースを試行に残す。期限内であれば `retries` の上限まで同じ入力を評価する。 |

除外・スキップ・開始前の未実行には試行を作らない。実行ケースの上限は `TestOptions.case_limit` と `CasePolicy.case_limit` の小さい方とする。実行全体で、評価器が返した成功出力と失敗に添付する固定ソースのUTF-8バイト数を `output_byte_limit` に収める。上限を超える成功出力は `official.testing.output_limit` の失敗に変換する。添付を格納できない場合は `evidence_error` に理由コードを記録し、元の失敗は保持する。

seed・case / 縮小列・上限と callback の照合は実行台帳F835、benchmark の計測と失敗はF836、doctest の発見・source 固定・実行はF837を参照する。snapshot の filesystem 規則は[スナップショットの比較と更新](#スナップショットの比較と更新)、借用と所有権・解放は[所有権と ABI](#所有権と-abi)に続く。

<a name="5-snapshot-filesystem-policy"></a>

## スナップショットの比較と更新

snapshot policy による filesystem 操作は、次のとおりである。

| policy | 操作 |
| --- | --- |
| `Check` | 読取り専用。snapshot を作成せず、変更もしない。 |
| `Update` | ローカルでレビュー用の候補を生成する。保存済みスナップショットの置換は、別途承認を指定した CLI 操作で行う。 |

保存領域は `REML_OFFICIAL_SNAPSHOT_ROOT` で指定する。既定は実行時一時ディレクトリの `reml-official-testing-v1/snapshots` とする。

`Update` の実行には `REML_SNAPSHOT_CANDIDATE` に既存ファイルと重ならない候補のパス、`REML_SNAPSHOT_CASE_ID` に対象ケースIDを指定する。候補は保存領域の外に作る。承認後、同じ保存領域を設定して `reml test --apply-snapshot FILE --approve-digest SHA256` を実行する。適用時は候補のダイジェストと保存領域内の現状を照合し、原子的にファイルを置換する。CIでは候補生成と適用を拒否する。 [候補と適用結果のCLI契約](../../../tools/reml/reference/package-manager-cli.md#34-reml-test)

空の名前、絶対 path、traversal segment、root の外へ抜ける separator、実装上限を超える名前は拒否する。filesystem へアクセスする前に、上限を持つ所有された文字列へ描画を完了する。

erased ABI v1 の境界では、provider が対応する primitive・tuple・record・list・sum carrier を構造に従って描画する。順序は安定させ、深さと byte 数の上限を明示する。

`Snapshot` の実装は、その型をこの閉じた renderer 契約へ参加させる。暗黙の callback を登録したり、source level の3引数を変更したりするものではない。

portable な `std.tools.test.assert_snapshot` と内部アルゴリズムを共有してもよい。ただし、この package API の frontend alias ではなく、package が有効になったことの証拠にもならない。

`SnapshotPolicy` と `Snapshot` の役割は[公開型](#公開型)、3引数の宣言は[公開 API](#公開-api)を参照する。filesystem の閉じ込めと更新の照合は実行台帳F838、構造描画と上限・型対応の照合はF839へ引き継ぐ。

<a name="6-ownership-and-abi"></a>

## 所有権と ABI

入力と返却値の所有権は、次のように分ける。

| 対象 | 所有権・寿命 |
| --- | --- |
| 入力 collection・options・名前・snapshot value | 呼び出しの間だけ借用する。 |
| `Generator<T>` | `PropertyTest` へ所有権を移す。 |
| `FuzzTarget`、`PropertyTest` | opaque な package carrier を通じて、型付き callback / witness descriptor を所有する。 |
| report と failure | 所有される値であり、入力から独立する。 |

公開値のABIと解放操作は、次のとおりである。

| 対象 | 名前 |
| --- | --- |
| 版を持つ symbol | `reml_official_testing_*_v1` |
| opaque carrier | `reml_official_testing_value_v1` |
| 所有された値の解放 | `reml_official_testing_value_release_v1` |

LLVM AOT はパッケージ ABI から受け取った record を Reml の配置へ変換し、変換元を `reml_official_testing_value_release_v1` で解放する。変換後の record は Reml の参照カウントで管理する。一意な `FuzzTarget` と `PropertyTest` はパッケージの解放操作を使う。

`property_with_shrink` と `run_cases` は `reml_official_testing_property_with_shrink_v1` と `reml_official_testing_property_run_cases_v1` を使う。従来の `reml_official_testing_property_run_v1` は生成器の残りを縮小候補として使い、従来の集約レポートを返す。

`doctest.run_cases` は `reml_official_testing_doctest_run_cases_v1` を使う。評価器は呼び出し中だけ借用し、返却値は既存のケース別レポートと同じ配置を使う。`doctest.run` は従来の集約ABIを使う。

未知の ABI 版、witness の不一致、失効した owner、不正な上限、未対応 target は、すべて fail-close で拒否する。

対応環境は[パッケージの有効化](#パッケージの有効化)、一意の owner とコピー禁止は[公開型](#公開型)、公開宣言は[公開 API](#公開-api)を参照する。ABI・所有権と拒否の照合は実行台帳F840、章内の残件と再訪条件は実行台帳「4.14 Testing の章内確認と引継ぎ」へ引き継ぐ。
