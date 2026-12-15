# `std.parse`

`std.parse`は、パーサーの型、入力と位置、実行設定、基本combinator、lexerとの接続を定める。本章は、その基礎面と`std.parse.*`の各領域、処理系支援を担う`std.tools.*`との境界を読むための正本である。

まず§1・§2で担当範囲と読む順序を確認し、型・入力・設定から個別APIへ進む。engine別の提供状況は、以下のメタデータと§0.1を参照する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式設計 / experimental availability |
| 効果タグ | `@pure`, `effect {diagnostic}`, `effect {trace}` |
| 正準名 | `std.parse` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.diagnostics`, `std.system.runtime`, `std.text`, `std.text.unicode` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.errors`](../errors/reference.md), [`std.system`](../system/reference.md), [`std.concurrency`](../concurrency/reference.md), [`std.tools`](../tools/reference.md) |

ステータスは、本章の設計と提供に関する位置付けを示す。個別操作のengine別の提供範囲は[§0.1](#01-current-engine-availability)、experimentalな機能の利用条件やopt-inは各節で確認する。

効果タグは、本章で扱う操作の分類である。必要な効果は個別の署名・条件で確認する。契約参照モジュールは型・診断・実行条件を読み合わせる先であり、利用者のimportや実装のlink依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

### 0.1 current engine availability

以下の生成blockは、[public E2Eの対応表](api/surface-fixture-matrix.csv)をengine別の提供契約へ射影した要約である。routeの登録だけから提供済みと判断しない。

| 表の項目 | 読み方 |
| --- | --- |
| `source SHA-256` | 生成元の対応表のdigest。コンパイラの実行ファイルや、今回の実行結果のdigestではない |
| `operation count` | この対応表が対象にする操作数 |
| `status` | engine全体の提供判定 |
| `evidence stage` / `coverage` | 根拠となる検証の段階と、対象操作のうち証拠を持つ操作数 |
| `reason code` / `tracking` | 判定理由の安定コードと追跡項目 |
| `fallback` | 別engineへの暗黙の切替の扱い。全engineで禁止する |

操作別の同じ契約情報は、CLI `reml engine inspect --output json`の`std_parse_availability.operations`と、LSPのcompletion / hoverから確認する。

<!-- BEGIN GENERATED STD.PARSE AVAILABILITY -->
schema: `reml.std.parse.availability/1`<br>
source SHA-256: `e6cd1a901894af5a26a01db70408af0f04b761ece944be7bea5e1f52cf3d4f03`<br>
operation count: `209`

| engine | status | evidence stage | coverage | reason code | tracking | fallback |
| --- | --- | --- | ---: | --- | --- | --- |
| `mir` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH1-PH6` | prohibited |
| `native_aot` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH1-PH6` | prohibited |
| `llvm_jit` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH7-J` | prohibited |
| `wasm` | `unsupported` | `public_e2e` | 4 / 209 | `target.wasm.partial_provider_coverage` | `PH7-W` | prohibited |
<!-- END GENERATED STD.PARSE AVAILABILITY -->

Wasmの`4 / 209`は、一部の操作に証拠があることを示す。engine全体の判定は`unsupported`のままであり、個別操作の判定と読み分ける。

`run`、`run_partial`、`spanned`はこの対応表に含まれる。[ランナー API](#83-ランナー-api)の`parse_all`・`parse_prefix`と既定上限の`parse_limits.default`は表の対象外で、`209 / 209`の判定は適用されない。また、検証時に記録した`std.parse.op.OpBuilder.new`の行は当時の表記を保持している。現行の公開カタログでは`std.parse.op.op_builder.new`が正準名である。

検証時点と再検証条件は、[production hardeningのhandoff](maintenance.md)と、CLIの`last_verified_run` / `reopen_condition`で確認する。対応表やowner実装、JITのprovider image・lowering ABIが変わった場合は、そこで定める再検証を行う。対応表のdigestが一致することだけでは、現在の実行ファイルで全操作を再検証した証拠にはならない。

提供契約と、利用環境に必要なtoolchainが揃っているかも分けて確認する。CLIのengine情報の読み方は[公開CLIガイド](../../../docs/guides/tooling/reml-cli-current.md)を参照する。生成元・生成block・CLI/LSPとの照合と、今回確認した範囲は実行台帳F308へ記録する。

## 1. 位置付け

本章は`std.parse`の正本章である。パーサー型、入力と位置、実行設定、基本combinator、lexer境界の最小sugarを基礎面として定める。`stream` / `plugin` / `embedded` / `recovery` / `op` / `cst`は、本章後半の`std.parse.*`の各節で扱う。

| 関心 | 正本・担当 |
| --- | --- |
| 基礎パーサーと各`std.parse.*`領域 | 本章。型・入力・実行と、下位領域の契約を読む |
| embedded DSLの通常利用 | 本章の`std.parse.embedded` |
| derive / test / LSPなどの処理系支援 | `std.tools.*`（[`std.tools`](../tools/reference.md)） |
| 診断の基本モデル | `std.errors.diagnostic`（[`std.errors`](../errors/reference.md)） |
| 診断の提示・report / transport | `std.system.diagnostics`（[`std.system`](../system/reference.md)） |
| 監査の相関 | `std.system.audit`（[`std.system`](../system/reference.md)） |

解析結果や診断値を得ることと、その結果をツールへ提示・送出することは、上記の担当に従って読み分ける。

## 2. 本章の読み方

前半で共通の型・入力・設定と実行の契約を読み、後半で必要な領域へ進む。目的に応じて、次の節を参照する。

| 確認したいこと | 読む範囲 |
| --- | --- |
| パーサーと結果を表す型 | [§5 主要型](#5-主要型) |
| 入力と位置、token入力 | [§6 入力モデルとスパン](#6-入力モデルとスパン) |
| 実行設定、上限、profile、観測 | [§7 実行設定](#7-実行設定) |
| パーサーの組立て、消費・commit、実行 | [§8 基本combinatorとrunner](#8-基本-combinator-と-runner) |
| lexerとの受け渡しと空白profile | [§9 lexer境界](#9-lexer-境界と空白プロファイル共有) |
| regexとの責務・位置・版の対応 | [§10 Regex連携](#10-regex-連携の境界) |
| stream / plugin / embedded / recovery / op / CST | [§11の見取り図](#11-stdparse-高度節の見取り図)から§12〜§17へ進む |
| tooling用の公式package | [§18 `reml-official-parse`](#18-reml-official-parse-tooling-package) |

後半の各領域も、基礎面と同じ章内の`std.parse.*`の契約として読む。旧advanced parser系列という呼称は移行前の出自を示す。現在の提供状況やexperimentalな利用条件は、§0.1と各節の条件を確認する。

## 3. 初期 API 範囲

初期の対象を、役割ごとにまとめる。これは型・機能・sugarの案内であり、短い名前だけで無修飾の呼出しや同名の公開入口を決めない。公開パス、完全な署名、効果・所有権・失敗は、個別契約と対応付けて確認する。

| 目的 | 型・機能・表記 |
| --- | --- |
| パーサーと結果を表す | `Parser<T>`, `Reply<T>`, `ParseResult<T>` |
| 入力と解析位置を扱う | `State`, `Input`, `Span`, `SpanTrace` |
| 実行を設定する | `RunConfig`, `RunConfigExtensions` |
| 解析単位に名前を付け、実行する | `rule`, `label`, `parse`, `parse_all` |
| パーサーを合成する | `map`, `and_then`, `or`, `many`, `optional` |
| lexer境界のsugarを使う | `lexeme`, `symbol`, `padded`, `with_space`, `space_id` |
| 下位領域の契約を読む | `std.parse.stream`, `std.parse.plugin`, `std.parse.embedded`, `std.parse.recovery`, `std.parse.op`, `std.parse.cst` |

選択combinatorの正準operationは`std.parse.or`である。これは[portable parseの確定済み判断](decisions/p50-parse-portable-std-multi-layer-gap-001-architecture-decision.md)と、§8.3.1の名前互換表に従う。旧説明の`or_else`はこの正準名へ同期する。旧名の互換aliasや移行の扱いは実行台帳F82へ残し、ここで新しいaliasを追加したり、既存入口の廃止を決めたりしない。

`parse` / `optional` / `with_space` / `space_id`など、一覧の表記と公開登録・sugarとの対応は実行台帳F309で照合する。生成された209操作のavailabilityは、その生成元が対象とする操作集合の情報であり、この一覧の全表記が同名で呼び出せるという保証にはしない。

## 5. 主要型

パーサーそのもの、解析中の応答、runnerが返す結果、診断、観測値を分ける。次は型の宣言であり、単独で実行するプログラムではない。宣言後の表と説明で、生成する主体、公開情報、所有権を確認する。

```reml
type Parser<T>

type ParserId

type ParseError

type ParseFixIt

type Reply<T> =
  | Ok(value: T, rest: Input, span: Span, consumed: bool, committed: bool)
  | Err(error: ParseError, consumed: bool, committed: bool)

type ParseResult<T> = {
  value: Option<T>,
  span: Option<Span>,
  diagnostics: List<Diagnostic>,
  recovered: bool,
  legacy_error: Option<ParseError>
}

type ParserProfile = {
  packrat_hits: int,
  packrat_misses: int,
  backtracks: int,
  recoveries: int,
  left_recursion_guard_hits: int,
  memo_entries: int,
}
```

| 型 | 役割・公開情報 |
| --- | --- |
| `Parser<T>` | 成功値の型が`T`であるパーサー。実行closureとidentityを共有所有するopaque値 |
| `ParserId` | providerが生成するopaqueなidentity。内部の整数表現を公開しない |
| `ParseError` | parserが生成するopaqueな診断owner |
| `ParseFixIt` | `ParseError`が内部で所有するsealed値 |
| `Reply<T>` | 解析中の成功・失敗を表すclosed sum。宣言の`Ok` / `Err`とpayloadを持つ |
| `ParseResult<T>` | 解析値と診断を同時に返す正準結果。公開fieldは宣言の5件 |
| `ParserProfile` | runnerが生成する観測値。宣言の6 counterを公開する |

**パーサーとidentityの所有。** `Parser<T>`は関数pointerの公開aliasではない。`ParserId`と実行closureを共有所有するopaque generic値であり、copyは同じparser identityを保持する。parser/combinatorへの引数は呼出し中だけ借用し、temporaryとscope ownerは対応するreleaseで閉じる。

`ParserId`はproviderだけが生成するopaque copy値であり、raw整数からの構築を公開しない。同じparserのcloneと`space_id`は同じidentityを返す。rule由来IDの安定性とfresh IDの一意性は、内部整数表現とは分けて定める。`space_id`の公開入口との対応はF309で照合する。

**応答・結果・診断。** `Reply<T>`はparser/providerだけが生成するowned closed sumである。パターンの `Reply.Ok(value, rest, span, consumed, committed)` と `Reply.Err(error, consumed, committed)` から宣言のpayloadを読み、`cut`境界を扱う。Rust hot-path layoutとraw tag/payloadによる偽造は公開ABIにしない。

`ParseResult<T>`はrunnerだけが生成するreadonly aggregateである。解析値、診断、`span`などは、それぞれ宣言の型で読み取る。公開fieldは5件に固定し、runtimeのprofile sidecarやnative 2-pointer carrierを公開field/ABIとして扱わない。nested value、diagnostic、spanのownerは結果ownerとともに保持する。同じ値を返した複数の実行でも、`span`は各結果の範囲を表す。

`ParseError`はparser生成のopaque diagnostic owner、`ParseFixIt`はその内部で所有するsealed値とする。利用者によるraw構築やruntime固有metadataのfield公開は行わず、観測には共通`Diagnostic`への投影とmatcher APIを使う。

**プロファイルと検証。** `ParserProfile`はrunner生成専用のreadonly recordであり、literal構築を許可しない。6 counterは非負`int`として観測し、収集無効時はprofile自体を返さない。Rustの`u64` / `usize`表現とJSON出力先は公開ABIではない。

parser testのtyped expectationはこの結果を投影し、正常値、未消費入力、`span`、診断code / position、`recovered`、profile metricsを独立に検証できなければならない。公開matcherはruntime tag番号、numeric record key、pointer表現を観測してはならない。具体的なtest builderは[`std.tools`](../tools/reference.md)を正本とする。

**公開型・生成制限と実装の照合（F310）:** 7型の形、provider/runnerだけが生成する規則、所有・借用・解放、結果と診断への投影は実行台帳F310で追跡する。選定prebuilt frontendでの名前付き`ParserProfile`構築やtyped `Reply` constructorの受理を、公開の生成制限を緩める根拠にはしない。Rust内部のfieldやnative carrier、型の受理、一部の実行値は、公開情報・全owner/consumer・各engineの適合と分けて確認する。現在のsourceとprebuiltのbuild同一性もF286へ残す。

## 6. 入力モデルとスパン

`Input`は解析を進める入力のview、`InputPosition`は一つの位置、`Span`は開始位置と終了位置の組を表す。入力bufferの所有と、位置値から読み取れる情報を分けて確認する。

```reml
type Input
type InputPosition = { byte: int, line: int, column: int }
type Span = { start: InputPosition, end: InputPosition }
```

| 型 | 公開する情報 | 生成・所有の規則 |
| --- | --- | --- |
| `Input` | fieldは非公開。source identity、入力bytes、現在offset、line / column、任意のcode-point / grapheme index cacheを意味上保持する | parser/providerだけが生成する共有input view。copyは同じ入力bufferのownerを保持する |
| `InputPosition` | `byte` / `line` / `column`の3 field | fieldを読み取れるimmutable value。readonly record literalでも構築できる |
| `Span` | `start` / `end`の2 field。どちらも`InputPosition` | fieldを読み取れるimmutable value。成功断片の半開区間を保持する |

`Input`は入力bufferを共有所有する。意味上保持する情報をraw record fieldやRust layoutとして公開しない。利用者向けtyped constructorが必要な場合は、関数実装sliceで別判断する。

`InputPosition`と`Span`のfield名と意味は公開契約である。パーサーが元の入力から求める `Span` は、先頭を0とするUTF-8バイトの半開範囲 `[start, end)` とする。行と列は1始まりで、列は行頭からUnicodeスカラ値で数える。`CRLF` は1回の改行として数え、UTF-8バイト位置には両方のバイトを含める。`LexerOutput` のトークンで解析するときも、元のソースの位置を使う。EOFの空範囲は `[len, len)` とし、位置が得られない場合は `ParseResult.span` の `Option.None` などで表す。

位置値を受け取るconsumerは、負値とtargetの`usize`範囲外値を副作用前に拒否する。内部変換の失敗をwraparoundやsentinelへ置き換えない。record literalで型を構築できることと、consumerに渡す座標が妥当であることは、別に確認する。

`Span`はASTの位置付けの基本単位になる。parser / lexerが生成する通常のspanはUTF-8 byte境界を`InputPosition.byte`へ保持し、`start.byte <= end.byte`を満たす。元sourceのidentityを含む診断・LSP envelopeと、parser値としての`Span`を同じrecord形状だと仮定しない。文字の単位と診断表示は[Unicodeモデル](../../../spec/values/text-and-unicode.md)と読み合わせる。

`Position`は`std.parse`の別型または別名ではない。LSPの位置型などとの衝突を避け、parse公開面では`InputPosition`を正準名とする。互換factory `std.parse.span`によるraw数値構築の検証済みerror envelopeへの移行は、破壊的signature判断と分離する。

### 6.1 Generic input と token parser

parser planは入力種別を`text`、`bytes`、`tokens`のcapabilityとして明示する。解析中の進行位置と、公開するspan・diagnosticの位置を区別する。

| 入力種別 | 進行位置・checkpoint | 公開位置・入力の扱い |
| --- | --- | --- |
| `text` | UTF-8 byte offset | spanとdiagnosticを元sourceのUTF-8 byte offsetで表す |
| `tokens` | semantic token index | spanとdiagnosticを元sourceのUTF-8 byte offsetへ戻す。`LexerOutput`を再tokenizeしない |
| `bytes` | byte cursor | byte primitive、bounded substream、batch/streaming byte cursorを使い、text/token入力と分離する |

入力種別に適合しないprimitiveは、実行開始前に`parse.plan.input_kind_mismatch`で拒否する。token入力の`attempt`はtokenのcheckpointを復元し、診断offsetは元sourceのbyte位置へ投影する。

次はtoken入力を扱う公開値・関数の宣言である。

```reml
let token_any: Parser<string>
fn token_kind(kind: int) -> Parser<string>
fn token_lexeme(text: string) -> Parser<string>
let token_position: Parser<Span>
fn run_tokens(parser: Parser<T>, input: LexerOutput, config: RunConfig) -> ParseResult<T>
```

| 値・関数 | 役割 |
| --- | --- |
| `token_any` | semantic streamのtokenを消費し、元source上のlexemeを返す |
| `token_kind` | 指定kindのtokenを消費し、元source上のlexemeを返すparserを作る |
| `token_lexeme` | 指定lexemeのtokenを消費し、元source上のlexemeを返すparserを作る |
| `token_position` | 現在tokenのsource spanを消費せず返す |
| `run_tokens` | `LexerOutput`を入力としてparserを実行し、`ParseResult<T>`を返す |

`token_any`と`token_position`は、providerが生成するimmutableな`Parser`値であり、引数なし関数としては定義しない。上の宣言でも、関数の`fn`と値の`let`を分けている。公開値と処理系内部の生成関数・登録署名の対応はF311で照合する。

### 6.2 レイアウトプロファイル

`LayoutProfile`は、インデント・デデント・改行を表すtoken名と、レイアウトの扱いを指定する設定値である。次の宣言は5 fieldの型と、それを受け取るparser生成関数を示す。

```reml
type LayoutProfile = {
  indent_token: string,
  dedent_token: string,
  newline_token: string,
  offside: bool,
  allow_mixed_tabs: bool,
}

fn layout(profile: LayoutProfile) -> Parser<()>
fn layout_token(profile: LayoutProfile, token: string) -> Parser<()>
```

| field | 意味 |
| --- | --- |
| `indent_token` | インデントを表すtoken名 |
| `dedent_token` | デデントを表すtoken名 |
| `newline_token` | 改行を表すtoken名 |
| `offside` | `false`ならlayout tokenを生成しない |
| `allow_mixed_tabs` | `false`なら、行頭のspaceとtabの混在を`lex.layout.*`診断として記録する |

`LayoutProfile`は公開5 fieldを持つimmutable config recordであり、record literalで構築する。候補API面に存在しない`layout_profile.new`やwith_* factoryを前提にしない。field名・型・意味は公開契約、field順序とRust/Cメモリlayoutは非契約である。

token名は完全一致で比較し、Unicode正規化やcase変換を暗黙に行わない。入力のLFとCRLFは同じnewline eventへ正規化し、`newline_token`を生成する。行頭のspaceとtabは、それぞれ1単位としてindent幅を数える。

`layout`はprofileを呼出し中だけ借用し、生成するparserが必要な文字列とflagを内部へsnapshotする。parserは元recordの生存期間に依存しない。profileは正確な5 field型を要求し、3 token名の空文字列と重複を拒否する。不正carrierやfieldを既定profileへ丸めない。

`layout_token`もprofileを呼出し中だけ借用する。指定tokenが`indent_token` / `dedent_token` / `newline_token`のいずれかに完全一致することを確認し、空または未登録tokenには安定した非消費失敗parserを返す。

**入力・位置・設定の照合（F311）:** 生成APIごとの位置の起点・単位、token入力から元sourceへの投影、公開parser値と登録署名、設定の公開形状・生成・検証は実行台帳F311で追跡する。処理系での型の受理や内部carrierを、そのまま位置の妥当性・公開の生成権限・全owner/engineの適合とは扱わない。公開型と生成制限はF310、sourceとprebuiltのbuild同一性はF286とも照合する。

## 7. 実行設定

`RunConfig`はparserを実行するときの共通設定である。基本parserでも参照するため、`std.parse`に置く。streaming / recovery / pluginの個別設定は、本章後半の`std.parse.*`各節で扱う。

```reml
opaque type RunConfig
opaque type RunConfigBuilder
```

正準の既定値は次の8項目である。各項目は設定の意味を表し、公開recordのfield一覧やraw literalの構築権限を表すものではない。

| 設定項目 | 既定値 |
| --- | --- |
| `require_eof` | テキストの `run` では `true` |
| `packrat` | `false` |
| `left_recursion` | `"auto"` |
| `trace` | `false` |
| `merge_warnings` | `true` |
| `legacy_result` | `false` |
| `locale` | `None` |
| `extensions` | 空の拡張設定 |

値を生成する入口は、`run_config.default`、型付きmodifier、`RunConfigBuilder.finish`に限る。default singletonのretain/releaseはno-opである。更新後の値は共有owned snapshotとして保持する。opaque型の内部recordやRust structを、公開の構築方法やABIとして使わない。

### 7.1 `RunConfig` ユーティリティ

次の宣言は、拡張設定をマップからマップへの関数で更新する`RunConfig`の操作を示す。

```reml
impl RunConfig {
  fn with_extension(self, key: string, update: fn(Map<string, Any>) -> Map<string, Any>) -> RunConfig
}
```

`with_extension`は、`key`に対応する拡張設定をイミュータブルに更新する。更新する値は次のように決まる。

| 段階 | 渡す値・返す値 |
| --- | --- |
| 現在値を用意する | 該当エントリがあればその値、未登録なら空の`Map<string, Any>`を用いる |
| `update`で変換する | 現在値を受け取り、更新後のマップを返す |
| 設定を返す | 該当エントリを更新した新しい`RunConfig`を返す。元の設定は書き換えない |

この操作は、CLI / LSP / streaming runnerが同じ`RunConfig`を共有するための基本操作とする。同名の`RunConfigBuilder.with_extension`がpayloadを追加する経路と、上のマップ更新callbackの宣言との対応はF312で照合する。同じメソッド名だけを根拠に、一方の引数を他方へ置き換えない。

### 7.2 公式スイッチと既定値

既定値は§7の表に従う。主なスイッチの働きは次のとおりである。

| スイッチ | 働き |
| --- | --- |
| `require_eof` | 全消費を要求する。最初の未消費位置を診断に含める |
| `packrat` / `left_recursion` | 性能と安全弁を切り替える。左再帰を通常運用する前提ではない |
| `trace` | span traceとイベント列の観測を有効化する |
| `merge_warnings` | recover系警告の集約を制御する |
| `locale` | `std.system.diagnostics`と`std.text.pretty`側の表示ロケール解決にも使う |

`trace`の設定と、§7.4の明示APIによる観測reportの取得は分けて読む。通常runner、trace、観測APIそれぞれの出力対象・生成条件はF312で照合する。

**実行設定の照合（F312）:** 既定値8項目、opaque型の生成とsnapshotの所有、拡張更新の公開署名・callback/payload、設定が各runner・診断・観測へ反映される条件は実行台帳F312で追跡する。型の受理や既定設定での解析成功を、すべてのスイッチの実効やcallback・owner・全engineの適合とは扱わない。主要型の生成制限はF310、sourceとprebuiltのbuild同一性はF286とも照合する。

### 7.3 標準拡張ネームスペース

拡張設定は、扱う関心事ごとに名前空間を分ける。

| 名前空間 | 担当する設定 |
| --- | --- |
| `extensions["effects"]` | 値制限やhandler深度などのparser周辺設定 |
| `extensions["stream"]` | checkpoint、resume hint、streaming統計 |
| `extensions["lsp"]` | syntax highlight、semantic tokens |
| `extensions["runtime"]` | metrics、audit、GCなどの実行時設定 |

標準の字句・回復・resource limitには、§7.4の型付きAPIを使う。`extensions["lex"]` / `extensions["recover"]` / `extensions["limits"]`は互換decodeと第三者bridgeの内部表現であり、通常のRemlコードから文字列keyを直接操作しない。関心事の分類を示す上の表と、通常コードで使う正準の入口を区別する。

### 7.4 opt-in execution observation

この節では、観測report、grammarの静的解析、型付き設定を扱う。目的に応じて次の契約を確認する。

| 目的 | 確認する契約 |
| --- | --- |
| 実行を観測する | `observe` / `observe_bytes`の明示呼出し、JSONの情報、上限・失敗・取り扱い |
| grammarを調べる | 静的解析の3値判定、CLI/LSPへの投影、実行への非干渉 |
| 字句・回復・上限を設定する | 型付きの生成・更新関数と、公開field/内部carrierの境界 |
| 値を保持・共有する | 型ごとの所有・借用・解放、上限の0/省略とengine ceiling |

**実行の観測。**

通常の`run`系は観測用のplan dumpやevent列を生成しない。利用者が明示的に次のAPIを呼んだ場合だけ、検証、実行trace、rule timing、backtrack、retained allocation estimateをversioned JSONとして返す。

```reml
fn observe(parser: Parser<T>, input: string, config: RunConfig) -> string
fn observe_bytes(parser: Parser<T>, input: bytes, config: RunConfig) -> string
```

返却schemaは`reml.std-parse-observation/1`である。少なくとも次の情報を持つ。

| 情報 | JSONの項目 |
| --- | --- |
| planの検証 | `plan_valid`、`validation_code` |
| planの識別・内容 | `plan_identity`、`plan_serialized_bytes`、`plan_dump` |
| 実行結果 | `execution`。`execution.metrics`はstep、maximum call depth、callback、backtrack、recovery件数を含む |
| 時間 | `elapsed_nanos`、`rule_timings` |
| trace | `trace`、`dropped_trace_events` |
| 結果が保持する量の推定 | `retained_allocations` |
| 上限の設定と採用値 | `limits`。項目ごとに型付き指定、互換指定、選択値と選択元、実行環境の上限、実効上限とその設定元を示す |

- traceは10,000 eventをhard maximumとし、超過分は`dropped_trace_events`へ飽和加算する。
- timingはwall-clock nanosecondであり、engine間のbyte-identical値や決定性を保証しない。
- `plan_dump`はliteral、rule名、source mappingを含み得る。secretを含むgrammarへ適用したreportを無加工で外部送信してはならない。
- `retained_allocations`は結果graphが保持する値件数とowned byte数の決定的な推定値であり、process allocator全体の計測値ではない。
- invalid plan、budget超過、入力種別不一致はsilent fallbackせず、同じstable diagnostic codeを`validation_code`または`execution.diagnostics`へ保持する。

**grammarの静的解析とCLI/LSP。**

grammar authoring向けの静的解析は`reml.std-parse-grammar-analysis/1`を返し、nullable、consumes-at-least-one、can-succeed、text / byte / token別FIRST、cycle path、ordered choice overlap、predictive candidate、attempt hotspotを含む。真偽は`yes | no | unknown`であり、dynamic / opaque callbackをsafeへ丸めない。解析はplanを変更せず、runtime choice最適化を暗黙に有効化しない。

CLI `reml_parse_analyze`とLSP `reml/parseAnalyze`は同じreport ownerを使う。LSP projectionはrule ID、severity、source mapを保持し、source editを一意に証明できないcode actionはguidance dataだけを返す。

**型付き設定の生成・更新。** 次の宣言では、字句・回復・上限の設定と、それらを`RunConfig`へ反映する入口をまとめる。宣言片を単独の実行プログラムとしては扱わない。

```reml
type IdentifierProfile
type RecoveryMode
type LexProfile
type RecoveryProfile
type ParseLimits

fn identifier_profile.unicode() -> IdentifierProfile
fn identifier_profile.ascii_compat() -> IdentifierProfile
fn recovery_mode.fail_fast() -> RecoveryMode
fn recovery_mode.collect() -> RecoveryMode
fn lex_profile.new(space: Parser<()>, identifier: IdentifierProfile) -> LexProfile
fn recovery_profile.new(mode: RecoveryMode, max_diagnostics: int) -> RecoveryProfile
fn recovery_profile.with_sync_token(profile: RecoveryProfile, token: string) -> RecoveryProfile
fn parse_limits.new(
  max_input_bytes: int,
  max_depth: int,
  max_backtracks: int,
  max_memo_entries: int,
  max_ast_nodes: int,
) -> ParseLimits
fn parse_limits.default() -> ParseLimits
fn run_config.builder() -> RunConfigBuilder
fn run_config.default() -> RunConfig
fn run_config.with_lex(config: RunConfig, profile: LexProfile) -> RunConfig
fn run_config.with_recovery(config: RunConfig, profile: RecoveryProfile) -> RunConfig
fn run_config.with_limits(config: RunConfig, limits: ParseLimits) -> RunConfig
```

**上限設定 `ParseLimits`。**

- `ParseLimits`はfield非公開のimmutable configであり、公開literal構築を許可しない。`parse_limits.new`は5軸の明示値を持つ型を生成し、`parse_limits.default`（`ParseLimits.default`）は5軸すべての指定を省略した型を生成する。`run_config.with_limits`は上限設定をconfigへsnapshotする。
- `parse_limits.new` の5軸はすべて0以上の明示値を要求する。既定の `ParseLimits` は5軸の指定を省略する。ランナーは解析を始める前に設定を検証し、負値や実行対象で表現できない値を `parse.plan.resource_limit_invalid` として返す。
- `ParseLimits`のnative carrierはlive handle registryで検証する共有ownerである。foreign pointerとlast release後のstale pointerはArc復元前に拒否し、`run_config.with_limits`も有効なborrowed handleだけをsnapshotする。

**回復設定 `RecoveryMode` / `RecoveryProfile`。**

- `RecoveryMode`は文字列aliasではなくclosed sum `FailFast | Collect`である。公開生成面は既存の`recovery_mode.fail_fast()` / `recovery_mode.collect()`だけとし、独立した公開pattern constructorやconstructor aliasは追加しない。runtime ABIではそれぞれtag `0` / `1`のpayloadなしADTとして表現し、未知tag、文字列、整数からの暗黙変換を拒否する。tag値とメモリlayout自体は公開契約ではない。値は通常のReml ARCでcopy・move・dropする。
- `RecoveryProfile`はfield非公開のimmutable configであり、現行公開面は`new`と`with_sync_token`だけである。未承認のgetterや公開literal構築を契約へ先取りしない。`max_diagnostics`は0以上でなければならない。`with_sync_token`は元のprofileを変更せず新しいprofileを返し、同一tokenの再追加は順序を保ったまま重複を作らない。負値などをReml上のchecked `Result`へするかは関数実装slice `P50-parse-portable-std-test-only-015`で判断し、この型契約ではsentinelを新設しない。
- `RecoveryProfile`のnative carrierは共有所有とする。Reml上の束縛コピーではretain、returnではmove、正常終了・早期return・parse failureを含むlexical scope退出では各ownerを一度releaseする。retain/release symbolはcompiler/runtime間の非公開ABIであり、利用者が明示closeを呼ぶ公開APIにはしない。

**字句設定 `IdentifierProfile` / `LexProfile`。**

- `IdentifierProfile`は`identifier_profile.unicode()`と`identifier_profile.ascii_compat()`だけが生成するfield非公開のsealed profileであり、意味状態は`Unicode | AsciiCompat`の2件に閉じる。pattern constructorは公開せず、未知値や文字列からの暗黙変換を拒否する。runtime ABIは2つの不変な常駐値をborrowed singletonとして返し、利用者側のretain/releaseを要求しない。
- `LexProfile`はfield非公開のimmutable configであり、構築時に`space` parserの共有ownerを保持する。native carrierは共有所有とし、Reml上の束縛コピーではretain、returnではmove、lexical scope退出では各ownerを一度releaseする。`run_config.with_lex`は設定をsnapshotし、元profileの生存期間に依存しない。

**結果の共有と解放。**

- `RunConfig`の`default`は不変な常駐singletonをborrowして返し、retain/releaseはno-opとする。`with_lex`、`with_recovery`、`with_limits`およびbuilder完了値は元設定を変更せず、独立した共有ownerを返す。compiler/runtime間の非公開retain/release ABIは両carrierを同じ型規則で扱い、owned値だけを最終ownerで解放する。
- `ParseLimits`のnative carrierは共有所有とし、Reml上の束縛コピーではretain、所有値のreturnではmove、正常終了・早期return・通常のparse failureを含むlexical scope退出では各ownerを一度releaseする。retain/release symbolはcompiler/runtime間の非公開ABIであり、利用者が明示closeを呼ぶ公開APIにはしない。
- `Parser<T>`のnative carrierも共有所有とする。新規parserをparse/combinator callへ直接渡す場合、consumerは呼び出し中だけborrowし、compilerはconsumer call完了後にtemporary ownerを一度releaseする。新規parserを未使用の式文として捨てる場合は評価直後にreleaseする。束縛済みparserを引数へ渡すだけでは所有権を移さず、その束縛のlexical dropまで生存させる。
- `Parser<T>`をReml RC管理のclosure環境またはtyped tupleへ格納する場合、compilerはraw native pointerを直接RC対象として扱わず、parserをretainしたうえでallocator固有releaseを保持するforeign-owner carrierへ包む。型付き取り出しではpayloadをborrowし、新しい束縛ownerを作る場合だけparserをretainする。aggregateの最終dropはforeign ownerを介してparser ownerを一度releaseする。

**上限値と設定の優先。**

- `0` は該当する資源の使用を0件まで許可する。入力上限0は空入力を受け入れ、長さが1バイト以上の入力を拒否する。バックトラック上限0では、次の候補への切り替えや消費した入力の巻き戻しが必要になった時点で失敗する。
- 項目ごとに `ParseLimits` の明示値、互換設定、実行環境の既定値の順で選ぶ。選んだ値が実行環境の上限を超えると、実行環境の上限を適用する。解析計画がより小さい上限を宣言した場合は、その上限も適用する。型付き指定と互換指定の優先順位は登録順に依存しない。
- `RunConfigBuilder.with_extension` の予約キー `limits.max_input_bytes` / `limits.max_steps` / `limits.max_depth` / `limits.max_backtracks` / `limits.max_memo_entries` / `limits.max_ast_nodes` / `limits.max_diagnostics` / `limits.max_expected_items` / `limits.max_context_depth` / `limits.max_recovery_scan` は非負の `int` を受け取る。非整数や負値を含む設定は、他の指定が優先される場合もランナーが設定エラーとして返す。
- 入力、実行ステップ、深さ、バックトラック、メモ化項目、解析ノードの超過はそれぞれ `parser.budget.input_bytes`、`parse.resource.step_limit`、`parse.resource.depth_limit`、`parser.budget.backtracks`、`parser.budget.memo_entries`、`parser.budget.ast_nodes` を返す。診断には資源名、使用量、実効上限、その設定元を含める。`max_ast_nodes` は解析中に評価したノードを数え、同じノードを繰り返し評価した場合も加算する。メモ化項目はメモ表を使う経路で数える。
- `observe` と `observe_bytes` の `limits` は、競合した値を `typed` と `compatibility`、選択値を `selected`、適用値を `effective` に出す。`selected_source` と `source` で値が選ばれた段階を確認できる。
- `stream` / plugin固有項目の詳細は `std.parse.stream` / `std.parse.plugin` 側を正本とする。

指定を省略した場合も実行環境の上限が適用される。

**観測・型付き設定の照合（F313）:** JSONの必須情報と失敗時の形、trace上限・時間・保持量、grammar解析の非干渉とCLI/LSP投影、型付き設定の生成/上限/所有とengine別の実効は実行台帳F313で追跡する。宣言の受理、reportの生成、一部の境界値、source上のowner処理は、それぞれ確認範囲を分ける。全Schema適合・callback/consumer・last-drop・全targetの検証済み状態へ広げない。通常runner/traceとの関係はF312、型の生成制限はF310、build同一性はF286とも照合する。

## 8. 基本 combinator と runner

この節では、parserを組み合わせる基本面と、それを実行するrunnerを扱う。

| 対象 | 基本となる契約 |
| --- | --- |
| 基本combinator | `map`, `and_then`, `or`, `many`, `optional`を正準面とする |
| runner | `run` と `parse_all` は全消費を既定とし、`parse_prefix` と `run_partial` は未消費入力を返す |
| `commit` / `cut` | 詳細な意味論を[§15 `std.parse.recovery`](#15-stdparserecovery)と整合させる |

表中の表記と公開登録・runnerのsugarとの対応はF309/F314で照合する。たとえば`optional` / `opt`、`parse` / `parse_prefix`を、名前だけを根拠に置き換えたり、互換aliasとして追加したりしない。

### 8.1 基本 combinator の最小面

次は基本面の宣言である。引数と結果の型を示す断片であり、単独で実行するプログラムではない。使う操作を探してから、宣言後の消費・失敗・所有の規則を確認する。

| 目的 | 操作 |
| --- | --- |
| 成功・失敗・入力終端を表す | `ok` / `fail` / `eof` |
| ruleと診断名・再帰を扱う | `rule` / `label` / `recursive` |
| 順番に組み合わせる | `then_` / `then_with` / `and_then` / `between` / `preceded` / `terminated` / `skip_l` / `skip_r` |
| 選択・省略・反復を扱う | `or` / `optional` / `many` / `many1` |
| 入力の状態を検査・復元する | `peek` / `position` / `bol` / `attempt` |
| 値と位置を保持・変換する | `spanned` / `located` / `location.map` / `location.merge` |
| 失敗から回復する | `recover` / `recover_until` / `recover_with_context` / `recover_with_default` |

```reml
fn ok<T>(v: T) -> Parser<T>
fn fail(msg: string = "") -> Parser<Never>
fn eof() -> Parser<()>
fn rule<T>(name: string, p: Parser<T>) -> Parser<T>
fn label<T>(name: string, p: Parser<T>) -> Parser<T>
fn recursive<T>(name: string, build: fn(Parser<T>) -> Parser<T>) -> Parser<T>

fn then_<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<(A, B)>
fn then_with<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<(A, B)>
fn and_then<A, B>(p: Parser<A>, f: A -> Parser<B>) -> Parser<B>
fn attempt<A>(p: Parser<A>) -> Parser<A>
fn between<L, A, R>(left: Parser<L>, body: Parser<A>, right: Parser<R>) -> Parser<A>
fn preceded<A, B>(prefix: Parser<A>, parser: Parser<B>) -> Parser<B>
fn terminated<A, B>(parser: Parser<A>, terminator: Parser<B>) -> Parser<A>
fn skip_l<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<B>
fn skip_r<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<A>
fn or<A>(p: Parser<A>, q: Parser<A>) -> Parser<A>

fn optional<A>(p: Parser<A>) -> Parser<Option<A>>
fn peek() -> Parser<Option<char>>
fn many<A>(p: Parser<A>) -> Parser<List<A>>
fn many1<A>(p: Parser<A>) -> Parser<List<A>>
fn spanned<A>(p: Parser<A>) -> Parser<(A, Span)>
fn located<A>(p: Parser<A>) -> Parser<Located<A>>
fn position() -> Parser<Span>
fn bol() -> Parser<()>

fn recover<A>(parser: Parser<A>, until: Parser<()>, fallback: A) -> Parser<A>
fn recover_until<A>(parser: Parser<A>, until: Parser<()>, fallback: A) -> Parser<A>
fn recover_with_context<A>(parser: Parser<A>, until: Parser<()>, message: string, fallback: A) -> Parser<A>
fn recover_with_default<A>(parser: Parser<A>, until: Parser<()>, fallback: A) -> Parser<A>
```

`then_`は予約語との衝突を避けるfree function表記、`.then(...)`はparser method表記である。両者は同じcanonical operation identity `std.parse.then`へlowerし、診断、MIR、availability matrixでは`std.parse.then`を正本とする。

```reml
type Located<T> = {
  value: T,
  span: Span,
  synthetic: bool,
}

fn location.map<A, B>(item: Located<A>, map: fn(A) -> B) -> Located<B>
fn location.merge<A>(item: Located<A>, other: Span) -> Located<A>
```

**ruleと再帰。**

- `rule` は安定 `ParserId` と文脈名を与える。
- `label` は期待集合の公開名を差し替える。
- `recursive` は構築中ruleのplaceholderを `build` へ一度だけ渡し、完成parserへ結び付ける。初期化前実行は `parser.recursive.uninitialized` で失敗する。
- 相互再帰するparser-producing functionはarity別cell APIを公開せず、compiler生成のrule referenceを使う。construction cycleのmemo化が利用できないengineでは事前にunsupportedと判定する。
- portableな直接・相互再帰は`parse-rule-plan/1`のstable `RuleId`、entry rule、共有node arena、
  `RuleRef`で表す。rule欠落、重複、未初期化参照、nullableなzero-consumption cycleは実行前に
  `parse.plan.*`診断で拒否する。対応planへ変換できたparserをlegacy evaluatorへsilent fallbackしない。
- rule callは通常nodeと同じstep／call-depth budget、callback host、診断集合、metricsを共有する。
  上限超過は`parse.resource.step_limit`／`parse.resource.depth_limit`で返し、host stack overflowを
  resource制御として扱わない。rule callbackはbody成功後に一度だけ呼び、返却値はplan破棄後も
  独立したownerとして有効である。

**入力の制御と合成。**

- `peek`と`position`は入力を消費しない。`peek`はEOFで`None`、それ以外は次のUnicode scalarを`Some(char)`で返す。`position`は現在位置をzero-width `Span`として返す。
- `preceded`は`prefix`の成功値を破棄して右parserの値だけを返す。左失敗時は右を実行せず、consumed / committed状態を保持する。
- `many`系は、本体parserが空成功した場合に安定失敗とし、無限ループを防ぐ。
- `attempt`は未commitの失敗についてだけ入力checkpointを復元し、期待のoffsetと期待集合を保持する。`cut`後のcommitted failureは復元しない。
- `between`は`left`、`body`、`right`の順に実行して`body`の値だけを返す。3 parserを呼出し中だけ借用し、生成parserが各ownerを保持する。
- `bol`はsource先頭または正準line ending直後でだけ空成功し、CRLFの途中や通常文字位置では入力を消費せず失敗する。

**回復。**

- 回復4面は元parserの失敗後に`until`へ同期し、callerからborrowした`fallback`の独立snapshotを返す。`recover_with_context`だけが`message`を診断contextへ追加する。同期parserの空成功、同期点未到達、EOF、診断上限超過は無限反復せずfail-closedにする。

**LocatedとSpanの所有。**

- `located` は通常の成功では `synthetic=false` とし、recoveryが挿入した値だけを `true` にする。`location.map` はspanとmarkerを保持し、`location.merge` は両範囲を覆うspanへ広げる。
- `Located<T>`は`located`、recovery、`location.map`、`location.merge`だけが生成するoperation-generated readonly recordであり、利用者のraw literal構築を許可しない。`value`、`span`、`synthetic`は公開fieldとして読み取れる。
- `location.map`と`location.merge`は入力`Located`、`Span`、callbackを呼出し中だけ借用し、nested fieldを保持した新しいowned `Located`を返す。返却値のcopyは共有ownerを増やし、各lexical ownerのdropで再帰的に解放する。
- tuple版 `spanned` は互換の基本面として残し、値とspanの両方を必ず保持する。

**基本面の照合（F314）:** 公開名と完全署名・既定引数、消費/commit/期待情報、再帰の構築・検証と実行資源、回復と位置付き結果の生成・所有は実行台帳F314で追跡する。名称や型の受理と、一部の解析値・span・空成功の拒否は、確認した範囲を分ける。未決定の名前互換・既定値や生成権限を、一部の処理系へ合わせて変更しない。公開入口はF309、生成制限はF310、engineの証拠はF308、build同一性はF286とも照合する。

### 8.1.1 拡張combinatorの正準名

次のAPIは基本面と同じ`std.parse` ownerに置き、lower snakeを正準名とする。camelCase綴りは正準名ではない。

操作は、次の目的から探す。宣言片の後で、空成功・消費・commit・所有とengineの条件を確認する。

| 目的 | 操作 |
| --- | --- |
| 左右の値を選ぶ | `skip_l_with` / `skip_r_with` |
| 区切り・終端・破棄を伴って反復する | `sep_by` / `sep_by1` / `many_till` / `skip_many` |
| 先読み・終端までの走査を行う | `not_followed_by` / `till` |
| predicateに従って走査する | `take_while` / `take_while1` |
| 空白・trivia・commentを扱う | `space` / `token` / `comment_line` / `comment_block` |
| 長さを指定して取り出す | `take` / `take_codepoints` |

```reml
fn skip_l_with<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<B>
fn skip_r_with<A, B>(p: Parser<A>, q: Parser<B>) -> Parser<A>
fn sep_by<A, S>(p: Parser<A>, separator: Parser<S>) -> Parser<List<A>>
fn sep_by1<A, S>(p: Parser<A>, separator: Parser<S>) -> Parser<List<A>>
fn space() -> Parser<()>
fn many_till<A, E>(p: Parser<A>, end: Parser<E>) -> Parser<List<A>>
fn not_followed_by<A>(p: Parser<A>) -> Parser<()>
fn take_while(predicate: char -> bool) -> Parser<string>
fn take_while1(predicate: char -> bool) -> Parser<string>
fn till<E>(terminator: Parser<E>) -> Parser<string>
fn token<A>(parser: Parser<A>, space: Parser<()>) -> Parser<(A, Span)>
fn comment_line(prefix: string) -> Parser<()>
fn comment_block(open: string, close: string, nested: bool) -> Parser<()>
fn skip_many<T>(p: Parser<T>) -> Parser<()>
fn take(n_bytes: int) -> Parser<string>
fn take_codepoints(count: int) -> Parser<string>
```

**反復と進捗。**

- `sep_by`は空列を許容し、`sep_by1`は要素を1個以上要求する。
- `sep_by` / `sep_by1`は末尾separatorを許容しない。要素またはseparatorが空成功する場合は無限反復せず失敗する。
- `skip_many`は各要素値を保持せず`Unit`を返し、要素parserの空成功を無限反復せず失敗する。
- `many_till`は`end`を結果へ含めず、空成功する`p`を拒否する。

**左右の値と順序。**

- `terminated`は左右順に実行し、右の成功値を破棄して左の値を返す。`then_`と`then_with`は両方の値を順序どおりowned tupleへ保持する。入力parserは呼出し中だけborrowし、生成parserが必要なownerを保持する。

**先読みと終端までの走査。**

- `not_followed_by`は入力を消費せず、`p`が成功した場合に失敗する。
- `till`はterminatorをlookaheadとして実行し、terminator直前までをowned `string`で返す。terminator自体は消費せず、不一致ごとにUnicode scalar単位で必ず前進する。EOFまで見つからない場合は走査済みなら`consumed=true`、開始点EOFなら`consumed=false`で失敗する。

**predicateによる走査。**

- `take_while`と`take_while1`はpredicateを呼出し中だけborrowし、生成parserがcallback ownerをretainする。Unicode scalarごとに左から1回だけ呼び、最初のfalseで停止する。`take_while`は0文字をowned空`string`で成功し、`take_while1`は0文字時に非消費失敗する。callbackはshared planに保持しbatch canonical evaluatorで共用するが、opaque callback実行capabilityを持たないstreaming engineは`unsupported_plan`でfail-closeする。

**空白・trivia・comment。**

- `space`はUnicode White_Spaceを1文字以上消費して`Unit`を返す。`ascii-compat` lex profileではASCII空白だけを受理し、空入力または非空白先頭では非消費・非commitで失敗する。
- `token`はtext parserの値とその成功spanをowned tupleにした後、`space: Parser<()>`を後続triviaとして実行する。spaceの非消費・非commit失敗はtriviaなしとして成功を保持し、消費済みまたはcommit失敗は全体の失敗にする。tupleのnested value / `Span`はtuple ownerが保持する。このwrapperはbatch text実行の正本であり、span付きshared-plan nodeがないengineはstreamingで黙示fallbackせず`unsupported_plan`でfail-closeする。`token_any`はこれと異なりtoken-input primitiveである。
- `comment_line`、`comment_block`は本章§9のlexer境界に属する。
- `comment_line`の`prefix`と`comment_block`の`open` / `close`は空文字列を許さない。`comment_block`の`nested=true`は同じ非空`open` / `close`による入れ子だけを数え、終端欠落を消費済み失敗として返す。

**長さの単位と境界。**

- `take`はtext入力のUTF-8 byte数を指定し、指定位置がcode point境界である場合だけ、その範囲を新しいowned `string`として返す。binary入力のbyte取得は`std.parse.bytes.take`を使う。`take_codepoints`はUnicode scalar数を指定してowned `string`を返す。両APIとも0は空`string`による非消費成功、負値・入力不足・`take`の非UTF-8境界は非消費失敗であり、負値を0へ丸めない。

**互換表記と廃止手続き。**

- `skip_l_with` / `skip_r_with`はそれぞれ`skip_l` / `skip_r`と同じtyped loweringおよびruntime ownerへ収束する互換spellingである。
- `_with` variantは将来の追加引数用別APIではなく、現行2引数combinatorの互換surfaceを正準caseへ揃えるため保持する。意味差が不要になった場合は通常のdeprecation手続きを経る。

### 8.1.2 commit・終端・診断補助 API

ここでは、commit境界、終端・文字列の検査、builder callback、診断の取り出しを扱う。消費とcommitの関係は§8.2、回復との整合は§15に従う。

| 目的 | 操作 |
| --- | --- |
| commit境界を扱う | `cut` / `cut_here` |
| 前後のparserでbodyを囲む | `delimited` |
| builder callbackでparserを組み立てる | `do_notation` |
| 入力終端・正準改行を検査する | `eof` / `eol` |
| 期待する文字列へ完全一致する | `expect_keyword` |
| 最初の診断messageを取り出す | `diagnostics_first_message` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn cut<T>(parser: Parser<T>) -> Parser<T>
fn cut_here() -> Parser<()>
fn delimited<A, B, C>(open: Parser<A>, body: Parser<B>, close: Parser<C>) -> Parser<B>
fn diagnostics_first_message<T>(result: ParseResult<T>) -> string
fn do_notation<T, U>(build: fn(fn(Parser<T>) -> T) -> Parser<U>) -> Parser<U>
fn eof() -> Parser<()>
fn eol() -> Parser<()>
fn expect_keyword(text: string) -> Parser<()>
```

**共有とbuilderの返却値。**

- parser、`ParseResult`、文字列、`do_notation`のbuilder callbackは呼出し中だけborrowする。生成されたparserは実行に必要なparserとcallbackを共有所有し、呼出し元ownerの解放後も有効である。
- `do_notation`のbuilderが返すparserはcallback返却時のowned temporaryである。runtimeは内部parser ownerへcloneした直後にtemporary ownerを一度だけ解放し、null返却とbind途中の失敗をそれぞれ安定診断にする。

**入力の検査。**

- `eof`は入力終端だけで、入力を消費せず`Unit`成功する。
- `eol`はLFとCRLFをそれぞれ1つの正準line endingとして受理し、CRLFの途中では成功しない。`expect_keyword`の空文字列は空成功し、それ以外は完全一致だけをUnit成功として返す。

**診断からの文字列取得。**

- `diagnostics_first_message`は入力resultを保持せず、最初の診断messageを独立したowned `string`として返す。診断がなければ空文字列を返す。

**拡張名・入力制御・診断の照合（F315）:** 正準名と互換route、反復/走査の進捗・byte/scalar境界、commit/終端・完全一致、callback/temporary ownerと診断文字列の投影は実行台帳F315で追跡する。型の受理と、一部の失敗/成功・span・文字列は、確認した範囲を分ける。全callback一回性・所有収支・診断/engine対応へ広げない。選定MIRでは、CRLFを消費してbyte位置2へ進む比較と、診断がない場合の空文字列比較が期待結果と一致しなかった。上の規則は維持し、処理系・provider・consumerの対応をF315で照合する。基本面はF314、公開名はF309、入力位置はF311、build同一性はF286とも照合する。

### 8.1.3 failure・字句・Unicode補助 API

文字列への一致、診断内容を持つ失敗、数値字句、Unicodeと水平空白の操作を扱う。`float`が返す字句と、`parse_f64`による数値変換を区別する。

| 目的 | 操作 |
| --- | --- |
| 指定文字列に一致する | `expect_symbol` |
| 診断内容を持つ失敗parserを作る | `fail` / `fail_error` / `fail_with_expectations` |
| 浮動小数点の字句を取り出す | `float` |
| 残余入力の双方向制御文字を検査する | `forbid_bidi_controls` |
| 先頭の拡張書記素を取り出す | `grapheme` |
| 0文字以上の水平空白を読む | `hspace0` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn expect_symbol(text: string) -> Parser<()>
fn fail<T>(message: string) -> Parser<T>
fn fail_error<T>(error: ParseError) -> Parser<T>
fn fail_with_expectations<T>(message: string, expected: List<string>, unexpected: string) -> Parser<T>
fn float() -> Parser<string>
fn forbid_bidi_controls() -> Parser<()>
fn grapheme() -> Parser<string>
fn hspace0() -> Parser<()>
```

**文字列への一致と失敗。**

- `expect_symbol`は指定文字列へ完全一致し、Unitを返す。空文字列は明示的な空成功であり、入力を消費しない。
- failure 3 APIは常に非消費・非commitで失敗する。入力文字列、`List<string>`、`ParseError`は呼出し中だけborrowし、生成parserは必要な診断内容を独立所有する。`fail_with_expectations`は不正list carrierや非文字列要素を空期待集合へ丸めない。

**浮動小数点の字句。**

- `float`は符号、省略不可の整数部と小数部、任意の指数部を含む字句を`string`として返す。数値への変換は`parse_f64`の責務であり、このparserは浮動小数点値を返さない。

**残余入力の検査。**

- `forbid_bidi_controls`は現在位置以降を消費せず検査し、U+200E、U+200F、U+202A〜U+202E、U+2066〜U+2069を含む入力を失敗させる。

**書記素と水平空白。**

- `grapheme`は先頭の拡張grapheme clusterを1件消費して独立owned `string`を返す。`hspace0`はspaceとtabだけを0文字以上消費し、改行を含めないUnit parserである。

### 8.1.4 識別子・indent・整数字句 API

字句を取り出すparserと、入力を消費しない列の検査を分けて読む。識別子のprofileの型と実行設定への接続は[§7.4](#74-opt-in-execution-observation)を参照する。

| 目的 | 操作 |
| --- | --- |
| 1文字以上の水平空白を読む | `hspace1` |
| 設定に従って識別子の字句を取り出す | `identifier` |
| 識別子の文字集合を選ぶ | `identifier_profile.ascii_compat` / `identifier_profile.unicode` |
| 現在の列を入力消費なしで比較する | `indent_eq` / `indent_gt` |
| 基数を指定して整数の字句を取り出す | `int` / `int10` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn hspace1() -> Parser<()>
fn identifier() -> Parser<string>
fn identifier_profile.ascii_compat() -> IdentifierProfile
fn identifier_profile.unicode() -> IdentifierProfile
fn indent_eq(column: int) -> Parser<()>
fn indent_gt(column: int) -> Parser<()>
fn int(radix: int) -> Parser<string>
fn int10() -> Parser<string>
```

**水平空白。**

- `hspace1`はASCII spaceまたはtabを1文字以上消費してUnitを返し、改行と全角空白を含めない。先頭が水平空白でなければ非消費・非commitで失敗する。

**識別子とprofileの所有。**

- `identifier`は`RunConfig`の`IdentifierProfile`に従って先頭文字と継続文字を検査し、字句を独立owned `string`として返す。`unicode`はUnicode識別子を、`ascii_compat`はASCII互換識別子だけを許す。
- `identifier_profile.ascii_compat()`と`identifier_profile.unicode()`は不変な常駐borrowed singletonを返す。呼出し側はretain、release、dropを行わない。

**列の非消費検査。**

- `indent_eq`と`indent_gt`は現在の1始まりcolumnをそれぞれ等値・より大きい条件で非消費検査する。`column <= 0`は丸めず、安定した非消費失敗parserを返す。

**整数の字句。**

- `int(radix)`は2〜36の基数でASCII digitを1文字以上読み、`int10()`は10進ASCII digitを1文字以上読む。いずれも数値変換を行わず字句をowned `string`として返し、不正基数または先頭digit不在は非消費失敗とする。

**字句・Unicode・列検査の照合（F316）:** failureの診断内容と所有、数値字句と変換、文字集合・書記素、profile、列の非消費検査は実行台帳F316で追跡する。選定MIRでは、`indent_gt(0)`が非消費失敗することを期待した比較が一致しなかった。`column <= 0`を丸めず失敗させる規則を維持し、処理系・provider・consumerの対応を照合する。一部の字句・拒否・位置の確認を、全profile・診断投影・所有収支・engine対応の実証へ広げない。入力位置はF311、基本/拡張面はF314/F315、build同一性はF286とも照合する。

### 8.1.5 keyword・label・layout wrapper API

引数順の異なる互換面、空白を読む順序、成功値と失敗診断の扱いを確認する。`int_auto`の返値は、基数と字句を組にした値である。

| 目的 | 操作 |
| --- | --- |
| 基数を自動判定して字句を取り出す | `int_auto` |
| keywordの境界と後続空白を扱う | `keyword` / `keyword_with` |
| 失敗時の期待値へ名前を付ける | `label` / `label_with` |
| 空白を先に読みbody値を返す | `leading` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn int_auto() -> Parser<(int, string)>
fn keyword<S>(space: Parser<S>, text: string) -> Parser<()>
fn keyword_with<S>(text: string, space: Parser<S>) -> Parser<()>
fn label<T>(name: string, parser: Parser<T>) -> Parser<T>
fn label_with<T>(parser: Parser<T>, name: string) -> Parser<T>
fn leading<T>(space: Parser<()>, parser: Parser<T>) -> Parser<T>
```

**基数と字句。**

- `int_auto`は`0b` / `0o` / `0x`をそれぞれ2 / 8 / 16進、それ以外を10進として読み、基数とseparatorを含む字句をowned tuple `(int, string)`で返す。prefixだけ、先頭・連続・末尾separator、基数外digit、Unicode digitは有効字句へ丸めず、成功時の`string`はtupleから独立したowned値である。

**引数順と共有所有。**

- `keyword`と`keyword_with`、`label`と`label_with`はそれぞれ引数順だけが異なる同一意味面である。文字列と入力parserはcall中だけborrowし、生成parserが必要な内容とparser ownerを保持する。

**keywordの境界と後続空白。**

- keywordは空文字列を拒否し、完全一致後にidentifier継続文字があれば非消費失敗する。成功後は指定space parserを適用する。

**labelの成功値と失敗診断。**

- labelは入力parserの成功値・消費・commitを変更せず、非commit失敗の期待値をlabel名へ置換する。

**先行空白。**

- `leading`はspaceを先に実行してそのUnitを捨て、body parserの値を返す。

### 8.1.6 lex profile・lexer bridge・location API

字句設定、後続空白、lexerの入出力、改行、位置付き値の生成と変換を扱う。profileの型と実行設定への接続は[§7.4](#74-opt-in-execution-observation)を参照する。

| 目的 | 操作 |
| --- | --- |
| 空白と識別子の設定を保持する | `lex_profile.new` |
| bodyの後で空白を試す | `lexeme` / `lexeme_with` |
| lexer仕様を読み込む | `lexer_spec.decode` |
| lexer出力を文字列へ投影する | `lexer_output.to_json` |
| LFまたはCRLFを1単位で読む | `line_ending` |
| 成功値へ位置を付ける | `located` |
| 位置とmarkerを保って値を変換する | `location.map` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn lex_profile.new(whitespace: Parser<()>, identifier: IdentifierProfile) -> LexProfile
fn lexeme<S, T>(space: Parser<S>, parser: Parser<T>) -> Parser<T>
fn lexeme_with<T, S>(parser: Parser<T>, space: Parser<S>) -> Parser<T>
fn lexer_output.to_json(output: LexerOutput, lossless: bool) -> string
fn lexer_spec.decode(specification: string) -> Result<LexerSpec, string>
fn line_ending() -> Parser<()>
fn located<T>(parser: Parser<T>) -> Parser<Located<T>>
fn location.map<A, B>(item: Located<A>, map: fn(A) -> B) -> Located<B>
```

**字句設定の所有。**

- `lex_profile.new`はwhitespace parserとidentifier profileを呼出し中だけborrowし、whitespace parserの共有ownerとprofile snapshotを保持するowned `LexProfile`を返す。

**bodyの後続空白。**

- `lexeme`と`lexeme_with`は引数順だけが異なる同一意味面であり、bodyの成功後にspace parserを試してbody値を返す。spaceの非消費・非commit失敗は空白なしとして許容し、消費またはcommit後の失敗は伝播する。生成parserは借用したspace/body parserの共有ownerを保持し、caller ownerを消費しない。

**lexerの入出力。**

- `lexer_spec.decode`は入力`string`をborrowし、UTF-8、schema、compileの失敗をowned `Err(string)`、成功をowned `Ok(LexerSpec)`として返す。
- `lexer_output.to_json`はborrowed `LexerOutput`から独立owned `string`を生成し、`lossless=false`はsemantic射影、`true`はhidden以外のtriviaを含むlossless射影とする。不正または失効したcarrierを有効な空出力へ丸めない。

**改行の消費。**

- `line_ending`はLFまたはCRLFを1単位として消費しUnitを返す。裸CRと通常文字は非消費・非commitで失敗し、CRLFをLFと残余CRへ分割しない。

**位置付き値の生成と変換。**

- `located`は入力parserをborrowして共有保持し、成功値、span、`synthetic=false`を保持するowned `Located<T>`を返す。
- `location.map`は正準3-field Located carrierとcallbackを呼出し中だけborrowし、spanとmarkerを保持した新しいowned `Located<B>`を返す。carrier、Span、Bool marker、closure tagが不正ならfieldを先読みせずfail closeし、callbackは有効入力につき一度だけ呼ぶ。

**実行経路と検証境界。**

- native direct routeは有効な登録済みopaque carrierだけを受理する。macOS arm64ではLLVM AOTを実行保証し、full parser provider未接続のWasmではnative FFIへ暗黙fallbackせず`target.wasm.native_ffi_unsupported`で拒否する。Linux、Windows、JIT、interpreterへの同値性は別証拠なしに外挿しない。

**wrapper・bridge・位置変換の照合（F317）:** 正準署名と引数順、字句・空白の消費、診断、opaque carrierとnested ownerは実行台帳F317で追跡する。選定MIRでは、`int_auto`の字句と不正境界、keyword、lexemeの比較が期待結果と一致しなかった。返却Strのprefix保持は本文だけでは明瞭でなく、prefixを含むと仮定した補助比較を意味の確定には使わない。公開宣言のgenericなspace型、名前付き関数値のcallback、入れ子のfield accessにも選定処理系との差がある。規則を実測に合わせて狭めず、対照入力とsource/provider/consumerを照合する。上のtarget記述は今回の新しいnative検証を意味しない。基本面はF314、終端・診断はF315、字句・列はF316、生成と入力位置はF310/F311、build同一性はF286とも照合する。

### 8.1.7 lookahead・反復・map・文字除外 API

位置付き値の範囲合成、入力を復元する先読み、進捗を要求する反復、callback変換、文字集合による除外を扱う。

| 目的 | 操作 |
| --- | --- |
| 位置付き値の範囲を合成する | `location.merge` |
| 値を調べて入力位置を復元する | `lookahead` |
| 0回以上または1回以上反復する | `many` / `many1` |
| 終端まで反復する | `many_till` |
| 成功値をcallbackで変換する | `map` / `map_with` |
| 文字集合に含まれないscalarを読む | `none_of` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn location.merge<T>(item: Located<T>, span: Span) -> Located<T>
fn lookahead<T>(parser: Parser<T>) -> Parser<T>
fn many<T>(parser: Parser<T>) -> Parser<List<T>>
fn many1<T>(parser: Parser<T>) -> Parser<List<T>>
fn many_till<T, U>(parser: Parser<T>, end: Parser<U>) -> Parser<List<T>>
fn map<T, U>(parser: Parser<T>, map: fn(T) -> U) -> Parser<U>
fn map_with<T, U>(parser: Parser<T>, map: fn(T) -> U) -> Parser<U>
fn none_of(characters: string) -> Parser<char>
```

**位置付き値の範囲。**

- `location.merge`はLocatedと追加Spanをborrowし、両spanの最小開始byteから最大終了byteまでを覆うspan、元の`synthetic`、元の値を保持する新しいowned `Located<T>`を返す。Locatedの正準3-field schema、Span、Bool markerが不正ならfield値を既定値へ丸めずfail closeする。

**先読みとcommit。**

- `lookahead` は成功・失敗のどちらでも入力位置を開始位置へ戻し、`consumed=false` とする。成功時は子parserの値とspanを返し、失敗時は元の失敗位置と期待集合を診断に残す。

- `lookahead` の成功時は `committed=false` とする。子parserが候補を確定した後で先読み自体が失敗した場合は `committed=true` を保持する。

**反復と進捗。**

- `many`は0回以上、`many1`は1回以上の成功値をowned `List<T>`へ格納する。反復本体が入力を消費せず成功した場合は無限反復せず、開始位置で安定失敗する。消費またはcommit後の失敗は伝播し、停止に使う空失敗だけを正常終了として扱う。
- `many_till`は各反復の前にend parserを試し、end成功時はその値をListへ含めず、endが消費した位置まで進めて成功する。endの消費・commit失敗は伝播し、本体の空成功は安定失敗する。

**callbackと結果の所有。**

- `map`と`map_with`は同じ意味面であり、入力parserとcallbackを共有保持する。parser成功ごとにcallbackを一度だけ呼び、そのowned返却値を結果とする。nullまたはclosureでないcallbackをUnit変換へ丸めずfail closeする。

**文字集合による除外。**

- `none_of`は入力`string`をcall中だけborrowして除外Unicode scalar集合をsnapshotし、集合に含まれない次の1 scalarをowned `char`として返す。除外文字またはEOFは非消費・非commit失敗である。

### 8.1.8 否定先読み・観測・値・数値診断・旧演算子builder API

否定先読み、数値診断、観測JSON、値と文字集合のparser、旧演算子builderを扱う。観測文字列と通常のparse結果を区別し、設定の型とlimitは[§7.4](#74-opt-in-execution-observation)も参照する。

| 目的 | 操作 |
| --- | --- |
| 後続parserの成功を禁止する | `not_followed_by` |
| 数値診断を構築する | `numeric_overflow_error` / `numeric_parse_error` |
| textまたはbytes入力を観測する | `observe` / `observe_bytes` |
| 入力を消費せず値を返す | `ok` |
| 文字集合に含まれるscalarを読む | `one_of` |
| 旧演算子builderを作る | `op.op_builder.new` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn not_followed_by<T>(parser: Parser<T>) -> Parser<()>
fn numeric_overflow_error(digits: string, min: string, max: string, target: string, radix: int, span: Span) -> ParseError
fn numeric_parse_error(repr: string, cause: string, span: Span) -> ParseError
fn observe<T>(parser: Parser<T>, input: string, config: RunConfig) -> string
fn observe_bytes<T>(parser: Parser<T>, input: bytes, config: RunConfig) -> string
fn ok<T>(value: T) -> Parser<T>
fn one_of(characters: string) -> Parser<char>
fn op.op_builder.new() -> OpBuilder
```

**否定先読みの失敗境界。**

- `not_followed_by`は入力parserを共有保持する。子parserが非commit失敗した場合だけzero-width Unit成功し、子parserが成功した場合は開始位置で非消費失敗する。子parserがcommitした失敗は隠さない。

**数値診断の入力検査と所有。**

- numeric error constructorは入力文字列と正準`Span`を呼出し中だけborrowし、内容を複製したowned `ParseError` graphを返す。overflowの`radix`は2〜36に限り、不正文字列carrier、不正Span、範囲外radixを空文字列、zero span、端値へsilent補正しない。

**観測JSONと資源上限。**

- `observe`と`observe_bytes`はparser plan、入力、`RunConfig`をborrowし、`reml.std-parse-observation/1`のowned JSON `string`を返す。traceは最大10,000 event、入力・step・depth・diagnostic・repeat・recoveryはconfigまたは既定hard limitで有界化する。不正parser、入力、plan、callback、limit、serializationは安定したerror codeを持つJSONへfail closeし、通常のparse結果へfallbackしない。返却文字列は正準raw-string releaseで一度だけ解放する。

**保持した値とrunごとの所有。**

- `ok`は入力値をborrowして生成parserへretainし、caller owner解放後も有効である。各runは入力を消費せず、同じ意味値の独立ownerとzero-width spanを返す。nullをUnitとして推測しない。

**文字集合による選択。**

- `one_of`は文字集合`string`をsnapshotし、集合に含まれる次のUnicode scalarをowned `char`として返す。集合外文字とEOFは非消費・非commit失敗であり、成功値をUnitへ縮退しない。

**旧builderのsnapshotと互換名。**

- `op.op_builder.new`は空のimmutable `OpBuilder` ownerを返す。`level`は元builderを変更せず新snapshotを返し、`build`はbuilderとatom parserをborrowする。native境界は登録済みlive handleだけを参照し、foreignまたはrelease済みhandleをdereferenceしない。互換綴り`op.OpBuilder.new`は同じ正準identityへforwardする。

**実行証拠とtargetの境界。**

- 8 APIはmacOS arm64 LLVM AOTでfresh実行証拠を要求する。full parser provider未接続のWasmはnative FFIへfallbackせず、artifact公開前にfail closeする。

**先読み・反復・観測・旧builderの照合（F318）:** 規則と、選定処理系で確認した型・値・位置は実行台帳F318で区別する。lookahead成功時の非commitはP50-011の既決契約を補足した。否定先読みでは、子が消費後に非commit失敗した入力の比較が期待結果と一致しなかった。診断、callback一回性、List/Located/保持値のnested owner、数値constructorと観測JSON、旧builderの失効handle・targetを含む全適合は未実証であり、上の規則と要求を維持して追補する。基本/拡張面はF314/F315、字句・列はF316、wrapper/bridgeはF317、観測はF313、build同一性はF286とも照合する。

### 8.1.9 profile更新・再帰・有界反復・rule・NFC API

profileの永続更新、再帰の構築、有界反復、rule context、NFC検査、predicateによる文字取得を扱う。反復回数の指定と処理系の資源上限は区別し、設定とlimitは[§7.4](#74-opt-in-execution-observation)も参照する。

| 目的 | 操作 |
| --- | --- |
| 同期tokenを加えたprofileを作る | `recovery_profile.with_sync_token` |
| placeholderを使ってparserを構築する | `recursive` |
| 最小・最大回数を指定して反復する | `repeat` |
| rule contextを付ける | `rule` / `rule_with` |
| 正規化せずNFCか検査する | `require_nfc` |
| predicateに合うscalarを読む | `satisfy` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn recovery_profile.with_sync_token(profile: RecoveryProfile, token: string) -> RecoveryProfile
fn recursive<T>(name: string, build: fn(Parser<T>) -> Parser<T>) -> Parser<T>
fn repeat<T>(parser: Parser<T>, min: int, max: Option<int>) -> Parser<List<T>>
fn require_nfc(value: string) -> Result<string, StringError>
fn rule<T>(name: string, parser: Parser<T>) -> Parser<T>
fn rule_with<T>(parser: Parser<T>, name: string) -> Parser<T>
fn satisfy(predicate: fn(char) -> bool) -> Parser<char>
```

**共通の借用と生成値。**

- 生成Parser、RecoveryProfile、Resultはcaller-ownedである。入力parser、profile、文字列、builder closureはcall中だけborrowし、生成値が必要とするparser・文字列・callback状態だけを独立して保持する。

**profileのsnapshot更新。**

- `with_sync_token`はprofileとtokenをcall中だけborrowし、元profileを変更しないowned snapshotを返す。同一tokenは再追加せず、最初の挿入順を保持する。

**再帰の構築とplaceholder。**

- `recursive`はbuilderを構築時に一度だけ呼び、placeholderを完成parserへ一度だけ固定する。完成parserがportable shared planを持つ場合はrule contextを付けた同じplanを返却placeholderへ保存する。自己参照を含み現行plan形式で表現できない場合はlegacy parserとして保持し、別の非再帰planへsilent置換しない。null builderはnull、未初期化placeholderの実行は`parser.recursive.uninitialized`でfail closeする。

**反復回数と空成功。**

- `repeat`の`min`は0以上、`Some(max)`は`max >= min`を要求する。`None`だけが無制限を表し、native ABIでは`-1`だけをそのsentinelとして使う。それ以外の負値や逆転範囲はnullで拒否する。`Some(0)`と`min=0`は本体を実行せず空Listで成功し、反復本体の空成功は有限・無制限とも`parse.repeat.empty_success`で停止する。

**rule contextと引数順。**

- `rule`と`rule_with`は引数順だけが異なる同一意味面である。入力parserとnameをborrowし、成功値・消費・commitを変えず、rule contextとshared planを保持するowned parserを返す。

**NFCの検査。**

- `require_nfc`は入力をborrowし、ASCIIおよびNFC文字列を独立owned `Ok(string)`として返す。非NFC入力は正規化して成功させず、owned `Err(StringError)`を返す。

**predicateと異常終了。**

- `satisfy`はpredicateを生成parserが共有保持し、次のUnicode scalarを一度だけ渡す。`true`なら一文字を消費して返し、`false`または入力末尾なら非消費失敗とする。callback panic、null、不正なBool返却はprocess外へ伝播させず安定診断でfail closeする。

### 8.1.10 空白・Span・stream終端 factory API

空白の0文字成功、位置範囲の生成、位置付き成功値、streamの互換factoryと取消しを扱う。Spanの不正入力と、streamの世代・一回終端を別々に確認する。

| 目的 | 操作 |
| --- | --- |
| 0文字以上の空白を読む | `spaces0` |
| 位置範囲を作る | `span` / `span.empty` |
| 成功値と実際の範囲を組にする | `spanned` |
| 既定の入力要求を作る | `stream.DemandHint` |
| 互換v1完了outcomeを作る | `stream.StreamOutcome` |
| 対応世代のsessionを取り消す | `stream.cancel` / `stream.cancel_v2` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn spaces0() -> Parser<()>
fn span(start_byte: int, start_line: int, start_column: int, end_byte: int, end_line: int, end_column: int) -> Span
fn span.empty() -> Span
fn spanned<T>(parser: Parser<T>) -> Parser<(T, Span)>
fn stream.DemandHint() -> DemandHint
fn stream.StreamOutcome<T>(value: T) -> StreamOutcome<T>
fn stream.cancel<T>(continuation: Continuation<T>) -> StreamOutcome<T>
fn stream.cancel_v2<T>(continuation: Continuation<T>) -> StreamOutcome<T>
```

**共通の返却値と解放。**

- Span、Parser、DemandHint、StreamOutcomeの返却値はcaller-ownedである。nested値、位置record、session、診断は最後のownerのdropで一度だけ解放する。

**0文字以上の空白。**

- `spaces0`は0文字以上のUnicode White_Spaceを消費する。空入力または非空白先頭ではzero-width Unit成功し、`space`の1文字以上契約とは区別する。`RunConfig`のlex profileが`ascii-compat`ならASCII whitespaceだけを対象にする。

**Spanの生成と検査。**

- `span`は互換6整数factoryである。6値はすべて非負かつ`start_byte <= end_byte`でなければならず、native境界は不正値をnull carrierでfail closeし、wraparound、絶対値化、zero spanへの補正を行わない。検証済みerror envelopeへの破壊的signature移行は別判断とする。
- `span.empty` はバイト範囲 `[0, 0)` のowned `Span` を返す。両端の行・列は1行1列とする。旧版で0行0列を検査していたコードは1行1列へ移行する。

**成功値と実際の範囲。**

- `spanned`は入力parserをborrowして共有保持し、成功値と実際に消費した半開区間をnested ownerとして保持するowned tuple parserを返す。

**streamの互換factory。**

- `stream.DemandHint()`は既定`More`を表すsealed opaque owned factoryであり、private fieldやraw tagを公開しない。
- `stream.StreamOutcome(value)`は互換synthetic-complete factoryで、入力値をborrowしてretainし、独立したowned v1 outcomeを返す。

**世代に対応した取消し。**

- `stream.cancel`と`stream.cancel_v2`はcontinuationをcall中だけborrowし、対応するv1またはv2 sessionを同期的に一度だけ`cancelled`へ終端してretained bufferを回収する。version違い、foreign/stale handle、二重終端は成功へ丸めずstable failure outcomeへfail closeする。

**profile・再帰・反復・Span・stream生成の照合（F319）:** 正準署名、生成条件、空成功・不正入力、snapshotとnested ownerは実行台帳F319で追跡する。選定MIRではrepeat・NFC・rule・predicate・完成再帰parser・空白・Spanの限定比較を確認した。profile更新の重複排除/挿入順、再帰builder一回性/temporary解放、NFCのerror graph、不正Spanとstreamの世代・二重終端・buffer回収/lastdropは別の検証を要する。型受理や正常値を全生成権限・所有収支・target対応へ広げず、既決契約を維持して追補する。基本面はF314、設定はF312/F313、生成と位置はF310/F311、先読み等はF318、build同一性はF286とも照合する。

### 8.1.11 trace・trim・Unicode class・confusable warning API

通常runへの観測副作用、前後の空白、Unicode名とscalar、改行、監査warningを分けて読む。warn_confusableの呼出し契約と、現在のeffect検査の限界も区別する。

| 目的 | 操作 |
| --- | --- |
| 値と入力状態を保ってtraceを付ける | `trace` |
| 本体の前後で空白を読む | `trim` / `trim_with` |
| Unicode categoryでscalarを選ぶ | `unicode_category` |
| Unicode propertyでscalarを選ぶ | `unicode_property` |
| Unicode scriptでscalarを選ぶ | `unicode_script` |
| 0文字以上のCR/LFを読む | `vspace0` |
| 混在scriptを監査sinkへ警告する | `warn_confusable` |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn trace<T>(parser: Parser<T>) -> Parser<T>
fn trim<T>(space: Parser<()>, parser: Parser<T>) -> Parser<T>
fn trim_with<T>(parser: Parser<T>, space: Parser<()>) -> Parser<T>
fn unicode_category(name: string) -> Parser<char>
fn unicode_property(name: string) -> Parser<char>
fn unicode_script(name: string) -> Parser<char>
fn vspace0() -> Parser<()>
fn warn_confusable(identifier: string) -> () !{audit}
```

**traceと通常run。**

- `trace`は入力parserをborrowして共有保持し、成功値、span、入力消費、commit、失敗診断を変更しないowned parserを返す。shared planは子planと同一であり、trace sinkまたは明示的な観測実行がない通常runへ副作用を加えない。

**前後の空白と本体値。**

- `trim`と`trim_with`は引数順だけが異なる同一意味面である。`space`、本体、`space`の順に実行し、本体の値だけを返す。両parserをborrowして共有保持し、shared planでも`SkipRight(SkipLeft(space, parser), space)`として前後の空白、消費、commit、診断をbatch実行と一致させる。

**Unicode名と判定単位。**

- Unicode名はASCII英数字だけを残して大小を無視する。categoryは`Lu | Upper | UppercaseLetter`、`Ll | Lower | LowercaseLetter`、`Nd | DecimalNumber`、propertyは`White_Space | WhiteSpace | Space`、scriptは`Han | Hiragana | Katakana | Latin | Arabic`を受理する。区切りのspace、`_`、`-`は同値である。
- Unicode parserは次のUnicode scalarを一つだけ調べ、正準Unicode rangeに一致すればその`char`を消費して返す。EOF、不一致、未知名はいずれも開始位置で非消費・非commit失敗とし、未知名を空集合やASCII近似へ丸めない。batchとshared planは同じ正準range tableを使う。

**垂直空白と改行位置。**

- `vspace0`はCRまたはLFを0文字以上消費する。空入力と非vertical文字先頭ではzero-width Unit成功する。CRLFは2 scalarを消費する一方、位置更新では1改行として扱う。Unicode White_Space全般は`spaces0`の責務であり、`vspace0`へ暗黙に含めない。

**監査warningの内容。**

- `warn_confusable`はidentifierをcall中だけborrowし、Latin、Greek、Cyrillicを含む複数script混在、または純和文以外の複数script混在に`unicode.confusable` warningを監査sinkへ送る。Han・Hiragana・Katakanaだけの混在は警告しない。診断payloadはidentifier原文とscript集合を含むため秘密値を渡してはならない。返却Unitはcopyで、warningの有無によらず同じである。

**effectの宣言と検査限界。**

- 現行frontendは完全署名に`audit` effectを登録するが、標準関数呼出しからcallerのeffect rowへ不足を逆伝播する検査は未接続である。したがって呼出し側は`!{audit}`を宣言し、effect欠落の静的拒否はfrontend effect-row統合の完了条件として別途追跡する。

**所有とtargetの境界。**

- 生成Parserはcaller-ownedである。入力parserと文字列はborrowedであり、必要なplan、文字列、range、callback ownerは生成値が独立保持する。8 APIはmacOS arm64 LLVM AOTでfresh実行証拠を要求し、full parser provider未接続のWasmはnative FFIへfallbackせずfail closeする。

### 8.1.12 空白 parser API

空白parserは、対象文字の集合と最小文字数から選ぶ。字句設定は一括解析では `run_config.with_lex`、逐次解析では `stream.with_lex` で指定する。 [逐次解析の設定](#123-初期-api-範囲)

| parser | 対象文字 | 最小文字数 |
| --- | --- | ---: |
| `whitespace` | profileに従うUnicode White_SpaceまたはASCII whitespace | 1 |
| `spaces0` | `whitespace`と同じprofile依存集合 | 0 |
| `hspace0` | spaceとtab | 0 |
| `vspace0` | CRとLF | 0 |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn whitespace() -> Parser<()>
```

**1文字以上の契約とprofile。**

- `whitespace`は既定profileでUnicode White_Spaceを1文字以上まとめて消費し、Unitを返す。空入力または非空白先頭では開始位置で非消費・非commit失敗する。
- `RunConfig`のlex profileが`ascii-compat`ならASCII whitespaceだけを対象にし、全角空白などUnicode固有の空白を消費しない。batch parserとshared `Whitespace { class: Any, min: 1 }` planは同じprofile snapshot、成功span、残入力、消費・commit、失敗位置を使う。

**0文字以上のparserとの違い。**

- `spaces0`は同じprofile依存集合を0文字以上、`hspace0`はspace/tabだけを0文字以上、`vspace0`はCR/LFだけを0文字以上消費する。これらを`whitespace`の1文字以上契約へ暗黙に読み替えない。

**所有とstreamingの境界。**

- 一括・逐次解析とも、字句設定を省略した場合はUnicode集合を使う。同じ `LexProfile` を渡すと `whitespace` と `spaces0` に同じ空白集合が適用される。返却Parserはcaller-ownedである。

**実行証拠とtarget。**

- macOS arm64 LLVM AOTでfresh実行証拠を要求する。full parser provider未接続のWasmはnative FFIへfallbackせずfail closeする。

**trace・Unicode・空白の照合（F320）:** 値・消費commit・診断の保持、Unicode名の受理範囲、空白の集合と最小文字数、監査effectとsinkは実行台帳F320で追跡する。選定MIRでは、限定されたscript名の集合外としてGreekを拒否する比較と、Unicode空白後のbyte位置4を期待する比較が一致しなかった。空入力と非空白入力の拒否は単独対照で確認した。規則を受理範囲や位置の実測へ合わせず、provider/consumerとsource buildを照合する。audit不足を逆伝播して拒否する検査、実warning payload/sink、ASCII profileとstreaming・所有収支・全targetは別の検証を要する。観測はF313、位置はF311、字句等はF316/F319、build同一性はF286とも照合する。

### 8.2 消費・コミットの意味論

消費とcommitは別の情報である。まず左枝の成否を確認し、失敗した場合に2つのflagを読む。逐次合成では、後続parserだけのflagで判断しない。

- `consumed` は入力を 1 byte 以上前進したかを示す。
- `committed` は `cut` 境界を越えたかを示し、消費の有無とは独立する。
- `or` は左枝が空失敗 (`consumed=false`, `committed=false`) のときだけ右枝を試す。
- `attempt` は未確定の失敗に限り、入力位置を開始位置へ戻して空失敗にする。診断は元の失敗位置と期待集合を保持する。候補確定後の失敗は、外側の `attempt` まで伝わり、そこで候補選択を打ち切る。
- `then_` / `and_then` は `consumed` を合成し、後続失敗時は `committed` を保ったまま返す。

ネイティブ ABI で `choice` に Reml 配列を渡すと、ランタイムは配列と要素の管理ボックスを借用する。生成した `Parser` は各候補と必要な解析計画を独立して保持するため、呼び出し元は戻り後に配列を解放できる。

**左枝が失敗したときの選択条件。**

表は、この2つのflagから分かる制限を示す。資源上限やcallback異常などの失敗分類と選択の対応は、F321の照合範囲に含める。

| consumed | committed | 2つのflagによる制限 |
| --- | --- | --- |
| false | false | この2flagによる制限はない（空失敗） |
| true | false | 右枝を試さない |
| false | true | 右枝を試さない |
| true | true | 右枝を試さない |

### 8.3 ランナー API

入力の種類、実行設定、未消費入力が必要かを分けて入口を選ぶ。`RunConfig`と`ParseLimits`の型・資源上限は[§7.4](#74-opt-in-execution-observation)を参照する。

| 入口 | 入力と設定 | 返値と使い分け |
| --- | --- | --- |
| `run` | `string` / `RunConfig` | `ParseResult<T>`。既定で入力をすべて消費する |
| `run_bytes` | `bytes` / `RunConfig` | `ParseResult<T>`。byte入力を実行する |
| `run_partial` | `string` / `RunConfig` | `ParseResultWithRest<T>`。未消費入力も返す |
| `run_tokens` | `LexerOutput` / `RunConfig` | `ParseResult<T>`。token入力を実行する |
| `parse_all` | `string` / `ParseLimits` | `ParseResult<T>`。EOFを必須にする |
| `parse_prefix` | `string` / `ParseLimits` | `ParseResultWithRest<T>`。部分入力のportable sugar |

次は型と引数を示す宣言であり、単独の実行プログラムではない。

```reml
fn run<T>(parser: Parser<T>, input: string, config: RunConfig) -> ParseResult<T>
fn run_bytes<T>(parser: Parser<T>, input: bytes, config: RunConfig) -> ParseResult<T>
fn run_partial<T>(parser: Parser<T>, input: string, config: RunConfig) -> ParseResultWithRest<T>
fn run_tokens<T>(parser: Parser<T>, input: LexerOutput, config: RunConfig) -> ParseResult<T>
fn parse_all<T>(p: Parser<T>, src: string, limits: ParseLimits = ParseLimits.default()) -> ParseResult<T>
fn parse_prefix<T>(p: Parser<T>, src: string, limits: ParseLimits = ParseLimits.default()) -> ParseResultWithRest<T>

type ParseResultWithRest<T> = {
  result: ParseResult<T>,
  rest: Option<Input>,
}
```

**結果と入力種別。**

- `run` は解析の成否にかかわらず `ParseResult<T>` を返す。既定の設定では文法が消費した直後に入力の終わりを確認する。余りがあると `value` は `None` となり、`diagnostics` に最初の未消費位置を含める。末尾の空白やコメントは文法が消費した場合に受理する。
- `run_bytes` は byte input capability を要求する parser を同じ canonical evaluator で実行する。text parserとの混在は実行前に `parse.plan.input_kind_mismatch` で拒否する。
- `run`もbyte parserを同じ`parse.plan.input_kind_mismatch`で拒否する。両runnerはparser、入力、`RunConfig`をcall中だけborrowし、configを実行開始時のsnapshotとして読み、成功・失敗とも独立したowned `ParseResult<T>` graphを返す。

**部分入力とtoken入力。**

- `run_partial` は `RunConfig` を使う先頭解析の入口である。成功時は解析値と、未消費入力を表す不透明な `Input` を `rest` に返す。失敗時は `rest=None` を返す。
- `run_tokens`は`LexerOutput`をborrowし、token入力用shared planだけを実行する。text/byte parserやforeign/stale lexer outputをsilent fallbackせず、owned diagnosticを持つ失敗結果へ正規化する。

**portable sugarとlimits。**

- `parse_all` は設定ファイルなど入力全体を検査する入口で、`ParseLimits` を省略できる。`require_eof = true` の `run` と同じ評価器・結果型・診断を使う。
- `parse_prefix` は先頭だけを読み、`run_partial` と同じ `ParseResultWithRest<T>` を返す。例えば `string("x")` を `"xy"` に適用すると値は `"x"`、残りの入力は `"y"` となる。同じ入力を `parse_all` または既定の `run` に渡すと、`"y"` が始まるUTF-8バイト位置1で失敗する。 [N57の採用仕様](decisions/rationale.md#n57-全消費の既定と部分解析)
- `limits` の省略は、ソースの呼出しで `ParseLimits.default()` を補う規則である。native ABIでは `Parser<T>`、`string`、`ParseLimits` の3引数を常に渡し、null、異なるcarrier、無効なlimitを `parse.plan.resource_limit_invalid` でfail closedする。

**返却値の所有とtarget。**

- `parse_all` / `parse_prefix` は `Parser<T>`、入力、上限設定を呼出し中に借用する。戻り値は独立した所有値で、成功時の `rest` は残りの入力を参照できる所有権を保持する。
- 現行の配布targetではDarwin arm64 native AOTを実行保証する。`wasm32-wasip2`はhost capabilityを必要としないpure候補だが、full `Parser<T>` / result carrier providerが未接続の間は `target.wasm.native_ffi_unsupported` でartifact公開前にfail closedする。限定的な`parse_wasm_session_*` providerをこのrunnerの実装証拠へ代用しない。
- `ParseResultWithRest<T>`はrunner生成専用readonly aggregateであり、`result`と`rest`を別のnested ownerとして保持する。`rest`はopaque shared `Input` viewであり、旧7-field Input recordを正準provider出力にしない。

**streamingへの導線。**

- streaming / continuation / feeder 契約は本章後半の `std.parse.stream` 節を参照する。

**消費・commitとrunnerの照合（F321）:** 通常の失敗による選択、資源/callback異常による中断、入力種別・EOF/limit、結果とrestの生成・所有は実行台帳F321で追跡する。上限を省略した呼出しと明示した呼出しは、MIRとDarwin arm64 LLVM AOTで検証した。検証した上限・targetはC66の実施記録を参照する。公開名とsugarはF309、結果の生成はF310、消費commitはF315/F318、availability/build同一性はF308/F286とも照合する。

### 8.3.1 `parser.*` 名前互換

次の階層名は新しいoperation ownerやnative symbolを作らず、右辺の既存 `std.parse` 正準operationへ解決する。

この表は、互換名から正準名への対応を読むためのものである。型と引数は右列の署名に従い、実行時の規則は対応する正準operationと共有する。

| 互換綴り | 正準operation | 正準署名 |
|---|---|---|
| `std.parse.parser.cut` | `std.parse.cut` | `fn cut<T>(parser: Parser<T>) -> Parser<T>` |
| `std.parse.parser.map` | `std.parse.map` | `fn map<A, B>(parser: Parser<A>, map: fn(A) -> B) -> Parser<B>` |
| `std.parse.parser.or` | `std.parse.or` | `fn or<T>(left: Parser<T>, right: Parser<T>) -> Parser<T>` |
| `std.parse.parser.pure` | `std.parse.ok` | `fn ok<T>(value: T) -> Parser<T>` |
| `std.parse.parser.recover` | `std.parse.recover` | `fn recover<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>` |
| `std.parse.parser.repeat` | `std.parse.repeat` | `fn repeat<T>(parser: Parser<T>, min: int, max: Option<int>) -> Parser<List<T>>` |
| `std.parse.parser.then` | `std.parse.then` | `fn then<A, B>(first: Parser<A>, second: Parser<B>) -> Parser<(A, B)>` |

`Recovery<T>`、`Range<usize>`、2引数版 `recover` はこの互換面の型ではない。

互換綴りは型検査後に正準operation identityへ正規化し、contract、MIR、backend route、availability、diagnostic、lifecycleを二重登録しない。

### 8.3.2 Binary parser API

`bytes.*`はbyte入力を解析するparserを構築する。[§8.3の`run_bytes`](#83-ランナー-api)で実行し、text入力用の`run`とは入力種別を区別する。長さと位置をbyteで扱う操作と、primitive内でbitを読む操作を分けて選ぶ。

| 目的 | APIと返値 |
| --- | --- |
| 1 byteを読む | `any`、`byte`、`byte_range`、`u8`。値を`int`で返す |
| 指定長を取り出す | `take`。内容を`bytes`で返す |
| 固定幅整数を読む | `u16_be` / `u16_le`、`u32_be` / `u32_le`、`signed`。値を`int`で返す |
| wide整数を保持する | `unsigned_wide`、`varint_wide`。値とbit幅を`BinaryUInt`で返す |
| bit単位で読む・照合する | `bit_fields`は`List<int>`、`bit_pattern`は`()`を返す |
| 可変長整数を読む | `varint`、`zigzag`。値を`int`で返す |
| 固定内容・checksumを検査する | `magic`、`crc32`。一致した内容・検査したpayloadを`bytes`で返す |
| 長さ付きの範囲を解析する | `length_prefixed_u8`、`length_prefixed_u16_be` / `length_prefixed_u16_le`。bodyの値`T`を返す |
| 残りの長さを調べる | `remaining`。入力を消費せずbyte数を`int`で返す |

次は公開型と署名の宣言であり、単独の実行プログラムではない。引数の単位・許容値と失敗条件は宣言の後に示す。

```reml
type BinaryUInt = {
  bit_width: int,
  bytes_be: bytes,
}

fn bytes.any() -> Parser<int>
fn bytes.byte(expected: int) -> Parser<int>
fn bytes.byte_range(min: int, max: int) -> Parser<int>
fn bytes.take(length: int) -> Parser<bytes>
fn bytes.u8() -> Parser<int>
fn bytes.u16_be() -> Parser<int>
fn bytes.u16_le() -> Parser<int>
fn bytes.u32_be() -> Parser<int>
fn bytes.u32_le() -> Parser<int>
fn bytes.remaining() -> Parser<int>
fn bytes.signed(width: int, endian: string) -> Parser<int>
fn bytes.unsigned_wide(width: int, endian: string) -> Parser<BinaryUInt>
fn bytes.bit_fields(widths: bytes, order: string, require_zero_padding: bool) -> Parser<List<int>>
fn bytes.bit_pattern(pattern: bytes, width: int, order: string) -> Parser<()>
fn bytes.varint(max_bytes: int) -> Parser<int>
fn bytes.varint_wide(max_bytes: int) -> Parser<BinaryUInt>
fn bytes.zigzag(max_bytes: int) -> Parser<int>
fn bytes.magic(expected: bytes) -> Parser<bytes>
fn bytes.crc32(payload_length: int, endian: string) -> Parser<bytes>
fn bytes.length_prefixed_u8<T>(body: Parser<T>, max_length: int) -> Parser<T>
fn bytes.length_prefixed_u16_be<T>(body: Parser<T>, max_length: int) -> Parser<T>
fn bytes.length_prefixed_u16_le<T>(body: Parser<T>, max_length: int) -> Parser<T>
```

**単位と設定。**

- `signed` はwidth 1 / 2 / 4 / 8 byteのtwo's-complement値をsign extensionする。`endian`は`big | be | little | le`だけを受ける。
- `byte_range` は構築時に `0 <= min <= max <= 255` を検証する。`remaining` は現在位置から入力終端までのbyte数を、入力を消費せずに返す。
- `bit_fields`と`bit_pattern`は1回のprimitive内で最大64 bitを消費し、`order`は`msb_first | msb | lsb_first | lsb`である。暗黙paddingは行わず、要求したzero paddingの不一致は`parse.binary.non_zero_padding`になる。

**整数の返値と正準表現。**

- `BinaryUInt` は `unsigned_wide` / `varint_wide` だけが生成する nominal readonly record であり、利用者による raw record literal 構築は拒否する。`bytes_be` は record owner が保持する owned `bytes` であり、field を独立 retain した後は親 record を drop しても有効である。
- `unsigned_wide`と`varint_wide`は`int`上限をwrap / truncateせず、`BinaryUInt { bit_width: int, bytes_be: bytes }`のleading-zero-free canonical big-endian表現を返す。値0だけは`bytes_be = [0]`、`bit_width = 0`である。非0値では `bit_width > 0` かつ先頭byteは0ではなく、`bit_width` は `bytes_be` が表す最上位1 bitの位置と一致しなければならない。
- `varint`はcanonical protobuf LEB128を1..=10 byteの明示上限で読み、incomplete / too-long / overflow / non-canonicalを別のstable codeで失敗させる。`zigzag`はそのcanonical unsigned値を`int`全域へchecked decodeする。

**内容の検査と入力範囲。**

- `magic`は完全一致、`crc32`はIEEE CRC32と指定endianの4-byte checksumを検証し、成功時は検査対象payloadを返す。
- length-prefixed parser は prefix を checked arithmetic で読み、`max_length` 以下の bounded substream だけを body へ公開する。body が substream を完全消費しない場合は `parse.binary.substream_remaining` で失敗する。

**所有と入力不足。**

- `bytes`、`string`、子 `Parser<T>` は構築call中borrowされ、生成されたparserは必要な値とplanのsnapshotを保持する。呼出側は構築後に入力ownerを解放でき、返却 `Parser<T>` と成功値はcaller-ownedである。`max_length` は正でなければならない。
- 入力終端前の不足は streaming の `need_more`、`finish` 後または batch の不足は `parse.binary.incomplete` である。長さ上限、offset / length overflow、整数 overflow はそれぞれ安定した `parse.binary.*` code で fail-closed にする。

**互換名・binaryの照合（F322）**: 名前の正規化、公開型の生成権限、bit境界・上限、失敗と所有の照合範囲は実行台帳F322に記録する。選定frontendでは7互換名と正準名のMIR識別子が一致した一方、`BinaryUInt`の名前付きrecord構築を受理した。利用者による構築を拒否する上記の契約を維持し、受理を生成権限の追加へ読み替えない。限定した値・成否の一致を、全診断コード、streaming、所有権収支、全targetの適合へ広げない。公開名はF309、結果の生成はF310、byte入力ランナーはF321とも照合する。

### 8.4 プラグイン連携の境界

基本parserの利用と、parserを拡張するための登録・capability管理を分ける。ここでいう基本面と、[§13 `std.parse.plugin`](#13-stdparseplugin)で扱う拡張面は、次の方針で読み分ける。

- `std.parse` 自体は plugin 登録 API を持たない。
- parser 拡張点や capability 管理が必要な場合のみ本章後半の `std.parse.plugin` 節を opt-in で利用する。
- これにより基本 parser 面を小さく維持する。

## 9. lexer 境界と空白プロファイル共有

`std.parse` は parser combinator と lexer の責務境界をまたぐ最小 sugar を保持する。

**`std.parse.lex` のような新章は設けず**、日常的に使う API は `std.parse` の基礎面として本章に含める。

### 9.1 受け先の決定

- `lexeme`, `symbol`, `padded` は parser 側で最も頻用されるため `std.parse` に置く。

使い方や規則を確認する際は、次の入口から個別契約へ進む。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 文字列tokenを数値・文字列の値へ変換する | [§9.2 literal変換helper](#92-literal変換helper) |
| 空白を処理するparserを組み合わせる | [空白を扱うコンビネータ](#空白を扱うコンビネータ) |
| 空白profileと実行設定を結び付ける | [§9.3 `RunConfig.extensions["lex"]`](#93-runconfigextensionslex-との関係) |
| 宣言的なlexer specificationとtoken化を確認する | [§9.5 宣言的lexer specification](#95-宣言的-lexer-specification) |

各表記の公開パスと署名は[§3 初期API範囲](#3-初期-api-範囲)と個別契約に従う。配置の方針、公開名・sugarとの対応、処理系で確認した実行範囲は、それぞれを区別して読む。

### 9.2 literal変換helper

文字列tokenを値へ変換するhelperは次を正準名とする。

| 入口 | 入力・設定 | 返値 |
| --- | --- | --- |
| `parse_i64` | `string` と明示する基数 | `Result<int, StringError>`。符号付き整数へ変換する |
| `parse_u64` | `string` と明示する基数 | `Result<uint, StringError>`。符号なし64ビット整数へ変換する |
| `parse_f64` | `string` | `Result<float, StringError>`。有限の浮動小数へ変換する |
| `string_lit` | 通常の文字列リテラル | `Parser<string>`。エスケープを復号する |
| `string_raw` | `r"..."` で囲んだ入力 | `Parser<string>`。内容を変換せず返す |
| `string_raw_hash` | `#` の個数 `level` を指定した生文字列リテラル | `Parser<string>`。対応する開始・終了記号を使う |
| `string_multiline` | 三重引用符の入力と `dedent` の設定 | `Parser<string>`。設定に従って共通のインデントを除く |

数値変換は値または変換エラーを直接返す。4つの文字列literal用入口はparserを構築し、runnerで解析すると文字列値を返す。次は公開署名の宣言であり、単独の実行プログラムではない。

```reml
fn parse_i64(text: string, radix: int) -> Result<int, StringError>
fn parse_u64(text: string, radix: int) -> Result<uint, StringError>
fn parse_f64(text: string) -> Result<float, StringError>
fn string_lit() -> Parser<string>
fn string_raw() -> Parser<string>
fn string_raw_hash(level: int) -> Parser<string>
fn string_multiline(dedent: bool) -> Parser<string>
```

**数値への変換。**

- 現行frontendは既定引数を表現しないため、`parse_i64`の`radix`は明示する。`radix`は2〜36とし、入力byte列全体を消費する。範囲外radix、桁不正、embedded NUL、overflowを`StringError`へ正規化する。旧decimal-only 1引数native ABIは`*_v1`の明示互換providerとして残し、無suffixと`*_v2`はともに`string, int`の2引数ABIとする。
- `parse_u64` は2〜36の基数を明示し、入力全体を変換する。成功値は `0` から `18446744073709551615` までの `uint` で、`u64` と同じ型を使う。負号、不正な基数や桁、末尾の余分な文字、値域超過では `StringError` を返す。
- `StringError.detail` に理由を、`offset` と `byte` に最初に失敗したバイト位置とバイト値を格納する。入力末尾では `offset` が入力のバイト長、`byte` が0になる。基数が無効な場合は両方を0とする。 [StringErrorの型](../text/reference.md#41-契約)
- 呼び出し先で `int` が必要なときは、成功値を `std.math.convert.try_into` で範囲検査して変換する。例えば `9223372036854775808` は `uint` への解析が成功し、続く `int` への変換が `Err(OutOfRange)` になる。 [検査付き数値変換](../math/reference.md#42-検査付き演算変換と三角関数)
- `parse_f64`の字句規則は本章の数値literal profileに従い、locale依存表記を受理しない。成功するのは有限値だけであり、NaNや無限大へ変換される入力は`StringError`を返す。
- `parse_f64`の成功・失敗はともに独立したowned `Result` graphであり、matchの成功枝・失敗枝・合流後を問わず外側ownerのdropがpayloadを再帰的に解放する。

整数の全入力消費と有限floatの条件は[P50-013の設計記録](decisions/p50-parse-portable-std-test-only-013-architecture-decision.md)と[P50-028の設計記録](decisions/p50-parse-portable-std-test-only-028-architecture-decision.md)に由来する。符号なし整数の公開結果型と値域は[N64の採用仕様](decisions/rationale.md#n64-符号なし64ビット整数の文字列変換)に従う。

**文字列literalの開始・終了記号と復号。**

- `string_lit`はReml文字列literalを解析し、escape後の`string`を返す。
- `string_lit`は`\"`、`\'`、`\\`、`\/`、`\b`、`\f`、`\n`、`\r`、`\t`、`\0`、`\u{1〜6桁のhex}`をdecodeする。未知・未完了escape、不正Unicode scalar、literal内の生改行、終端欠落は失敗し、開始quote不一致だけが非消費失敗である。
- `string_raw`は`r"..."`のbodyをescape変換せず返す。`string_raw_hash(level)`は`r` + `level`個の`#` + `"`と対応する終端を使い、`level`は0〜255とする。負値または256以上を0へ丸めず、安定した非消費失敗にする。
- `string_multiline(dedent)`は`"""..."""`を解析する。`dedent=false`はbodyをそのまま返し、`true`は空でない各行の先頭ASCII space/tab数の最小値を全非空行から除き、空白だけの行を空行として保持する。開始delimiter不一致は非消費失敗、開始後の未終端は消費済み失敗とする。

ここで示す開始・終了記号は、parserへ渡す入力中の表記である。rawとmultilineの引用符にバックスラッシュは含まない。Remlの文字列表記は[ソーステキストと字句の文字・文字列](../../../spec/source/source-text.md#a4-データリテラル)、literal parserの既決条件は[P50-023確定判断](decisions/p50-parse-portable-std-test-only-023-architecture-decision.md)も参照する。

**成功文字列の所有と実行経路。**

- 4 literal parserの成功値は入力やparser handleから独立したowned `string`である。batchとv1共有planは同じdelimiter、escape、hash上限、dedent規則を使う。literal bodyは非有界なのでbounded-window v2は`unsupported_plan`へfail-closeし、batchやv1へ黙示fallbackしない。

**空白profileとconfig bridge。**

- `with_space` と `space_id` も、`RunConfig.extensions["lex"]` と直接接続する基本境界なので `std.parse` に置く。
- Unicode 識別子規則、comment / trivia profile、regex ベース token 化の詳細は別章へ分離してよいが、その呼び出し口は本章で維持する。
- config bridge から共有する trivia shape は次の user-constructible readonly record を正準面とする。field 順は runtime の serde / carrier 投影と同じであり、`CommentPair.start` / `end` は空文字列を許さない。`block` の重複や曖昧なprefixは設定検証で診断し、別profileへ黙示fallbackしない。

```reml
type CommentPair = {
  start: string,
  end: string,
  nested: bool,
}

type ConfigTriviaProfile = {
  line: List<string>,
  block: List<CommentPair>,
  shebang: bool,
  hash_inline: bool,
  doc_comment: Option<string>,
}
```

- したがって、旧 `2-5-core-parser.md` の lexer 境界は **新章追加ではなく `std.parse` 基礎面への吸収**で閉じる。

**literal変換とprofileの照合（F323）:** 公開署名と既定引数、数値の境界、文字列入力の表記・復号、trivia recordの構築・投影と所有は実行台帳F323で追跡する。本文の全入力消費・有限値・開始/終了記号を既存決定へ同期し、選定処理系の受理や失敗だけから公開契約を変更しない。検証用文字列のloweringとliteral parser自体の動作、値・成否と`StringError` graph/owner・stream/targetの確認範囲を区別する。

<a name="92-api-面"></a>

### 空白を扱うコンビネータ

空白を処理する位置と、返す値を分けて入口を選ぶ。`space`には`Parser<()>`を渡す。

| 入口 | 空白処理・設定の役割 | 返値 |
| --- | --- | --- |
| `padded` | 本体の前後に空白parserを組み合わせる | 本体の値`A` |
| `lexeme` | 本体の後に空白parserを試す | 本体の値`A` |
| `symbol` | 固定記号の後に空白parserを実行する | `()` |
| `symbol_with` | `symbol`と同じ操作を引数順違いで指定する | `()` |
| `with_space` | parser全体へ既定の空白parserを紐付ける | 設定を紐付けた`Parser<A>` |
| `space_id` | 空白parserの安定IDを得る | `ParserId` |

次は公開署名とメソッドの宣言であり、単独の実行プログラムではない。

```reml
fn padded<A>(p: Parser<A>, space: Parser<()>) -> Parser<A>
fn lexeme<A>(space: Parser<()>, p: Parser<A>) -> Parser<A>
fn symbol(space: Parser<()>, s: string) -> Parser<()>
fn symbol_with(s: string, space: Parser<()>) -> Parser<()>

impl<A> Parser<A> {
  fn with_space(self, space: Parser<()>) -> Parser<A>
}

impl Parser<()> {
  fn space_id(self) -> ParserId
}
```

- `padded` は前後空白をまとめて吸収する最小糖衣である。
- `lexeme` は後置空白だけを処理し、字句境界の標準 API とする。本体成功後に空白parserを試し、本体の値だけを返す。空白parserが非消費・非commitで失敗した場合は空白なしとして許容し、消費またはcommit後の失敗は伝播する。
- `symbol` と `symbol_with` は引数順だけが異なる。記号をbyte-exactに消費した後で`space`を実行し、両方が成功した場合だけ`Unit`を返す。`space`の非消費・非commit失敗も、記号を消費した後の失敗として伝播する。入力parserと文字列は構築時に借用し、生成したowned parserが必要な状態を保持する。nullまたは不正parserを通常の空白parserとして黙示採用しない。
- `with_space` は parser 全体に既定空白 parser を紐付ける。
- `space_id` は空白 parser の安定 ID を返し、CLI / LSP / streaming / testing の間で同じ空白プロファイルを共有する。

各操作の根拠は、[`lexeme`のP50-010確定判断](decisions/p50-parse-portable-std-test-only-010-architecture-decision.md)、[`symbol`のP50-023確定判断](decisions/p50-parse-portable-std-test-only-023-architecture-decision.md)、[`padded`のP50-013確定判断](decisions/p50-parse-portable-std-test-only-013-architecture-decision.md)を参照する。

### 9.3 `RunConfig.extensions["lex"]` との関係

空白parserの紐付けを、実行設定側ではIDとprofileで共有する。IDの対応、空白・commentの設定、識別子境界の設定は、次の役割に分けて読む。

- `extensions["lex"].space_id` は `with_space` で紐付けた parser と同じ `ParserId` を共有する。
- `extensions["lex"].profile` は comment / whitespace / layout の詳細設定を保持し、本章の `lexeme` / `symbol` はそれを消費する入口として振る舞う。
- `extensions["lex"].identifier_profile` は識別子境界判定に使ってよいが、識別子仕様そのものは lexer / text / unicode 側の正本に従う。

**将来の自動化。**

- `autoWhitespace` のような高水準自動注入は将来的に追加し得るが、正準の基本操作は `with_space` と `lexeme` の組である。

### 9.4 下位章へ分離しない理由

- `lexeme` / `symbol` は recovery や streaming と違い、学習初期から使う基本 API である。
- これらを `std.parse` から切り出すと、単純な式 parser や DSL サンプルでも下位章を前提にすることになる。
- 一方で、plugin / embedded / recovery / streaming のような opt-in 機能は、本章後半の `std.parse.*` 各節へ分ける方が公開面の層分けに合致する。

この配置は[§2 本章の読み方](#2-本章の読み方)と[§11 高度節の見取り図](#11-stdparse-高度節の見取り図)に従う。基本の空白APIから必要な拡張領域へ進む際は、それぞれの節の利用条件を確認する。

**空白APIと共有設定の照合（F324）:** `lexeme`の空失敗許容と`symbol`の空白成功の要件は§9.2に記載した。公開名・メソッド表記、設定のID/profile共有、所有と診断の照合は実行台帳F324で追跡する。全consumerでのID一致・効果・owner・targetの確認範囲は同台帳を参照する。F309の公開名、F317の字句境界、F312の設定、F323のliteral入力とも照合する。

### 9.5 宣言的 lexer specification

lexer specificationは、どのruleがどのtokenを生成し、modeをどう遷移させるかを表す。定義・検証、入力上での選択、出力の射影を分けて読む。

**ruleの定義と選択。**

実装内部の正準 lexer specification は versioned owned data とし、engine pointer や host closure を含めない。rule は一意な rule name、再利用可能な token kind、pattern、priority、channel、active mode、mode action を持つ。v1 pattern は literal、任意 scalar、scalar range class、Unicode property、sequence、choice、repeat を表現する。

token 選択は最長一致、同長なら高い priority の順とする。それでも決まらない rule は宣言順で選ばず ambiguity として拒否する。空文字へ成功する rule / loop、事前検証で特定できる曖昧 rule、到達不能 rule / mode、未知 pattern は tokenization 開始前に構造化診断へする。入力を照合して初めて曖昧だと分かった場合は、その入力位置に `parse.lexer.rule_ambiguous` を付け、`complete: false` の出力を返す。

同じ入力位置で複数ruleが一致した場合の選択順は、次のとおりである。

| 順序 | 判断 |
| --- | --- |
| 1 | 一致する入力が最も長いruleを残す |
| 2 | 長さが同じなら、priorityが最も高いruleを残す |
| 3 | それでも決まらなければ、宣言順で選ばずambiguityとして拒否する |

**channelとmode。**

channel は `main`、`trivia`、`hidden`、`named` を持つ。semantic stream は既定で trivia を除外できるが、lossless stream は trivia を保持しなければならない。`hidden` は仕様作成者が明示的に不可逆破棄を選ぶ場合だけ使う。mode は `stay`、`push`、`pop`、`replace` を持ち、nested comment は同一 mode への push/pop で表現できる。stack underflow / overflow は失敗である。

通常tokenのchannelと、後述する`to_json`の射影との対応は次のとおりである。invalid tokenの扱いはbootstrap APIの説明も参照する。

| channel | `to_json(..., false)` | `to_json(..., true)` |
| --- | --- | --- |
| `main` | 含む | 含む |
| `trivia` | 含めない | 含む |
| `named` | 含めない | 含む |
| `hidden` | 含めない | 含めない |

**位置、Unicode、資源上限。**

token span は UTF-8 byte offset の 0-origin half-open range、line / column は 1-origin、column は Unicode scalar 単位とし、CRLF は一つの改行として数える。text lexer は invalid UTF-8、invalid character、unterminated token、oversized token を安定した `parse.lexer.*` code で報告する。

Unicode propertyは`general_category`、`script`、`binary`を受け、Unicode 16.0.0 tableに固定する。propertyはcompile時にscalar rangeへ展開し、未知valueは実行開始前に拒否する。既定上限はmode depth 64、単一token 16 MiB、rule 4096件、compiled pattern state 65,536件である。

**bootstrap API。**

入力する仕様を復号してからtoken化し、同じ出力から必要な射影を得る。

| 順序 | 入口 | 役割 |
| --- | --- | --- |
| 1 | `lexer_spec.decode` | 仕様を復号・検証し、成功または`Err(string)`を返す |
| 2 | `tokenize` | 仕様、source id、source textから`LexerOutput`を得る |
| 3 | `lexer_output.to_json` | 出力のsemantic / lossless射影を`string`で得る |

G5の公開bootstrap APIは次である。

```text
std.parse.lexer_spec.decode : Str -> Result<LexerSpec, Str>
std.parse.tokenize : LexerSpec -> Str -> Str -> LexerOutput
std.parse.lexer_output.to_json : LexerOutput -> Bool -> Str
```

`lexer_spec.decode`は入力文字列を呼出し中だけ借用し、成功・失敗とも独立したowned `Result` graphを返す。`lexer_output.to_json`は`LexerOutput`を借用してowned `string` bufferを返し、呼出し側の通常の文字列lifecycleで解放する。native ABIの対称解放操作は`reml_parse_string_release`である。

`tokenize`は`LexerSpec`、source id、source textを呼出し中だけ借用し、sourceに依存しないowned `LexerOutput`を返す。null / stale spec、invalid string carrier、compile拒否は部分的なoutputを返さずfail-closeする。

compiled spec cacheは最大256件の非意味的最適化であり、cache収容可否によってtoken列や診断を変えない。

`LexerOutput`は共有retain/releaseを持ち、semantic/lossless射影と`run_tokens`が借用しても元ownerのlast-dropまでtoken、source、診断を保持する。

`to_json(..., false)`はmain tokenとinvalid tokenのsemantic射影、`true`はhidden以外のtrivia/named tokenを含むlossless射影を返す。両者は同一`LexerOutput`から射影する。

`lossless` が保持するのは公開tokenの範囲である。JSONにはtokenの位置とsource idが入り、元のsource文字列は `LexerOutput` が別に保持する。`hidden` を含む入力では、lossless射影のtokenを元のsourceから切り出して順につないでも、hiddenに対応する範囲が欠ける。formatter等で入力全体の再現を求めるときは、[CSTのsource保持契約](#174-設計補足)も参照する。

`LexerSpec`と`LexerOutput`はopaque型である。JSONはG5で導入したversioned bootstrap/inspection境界として読む。G5/G6は実用化計画の段階名であり、[G6の判断](decisions/G6-token-input.md)はtoken parserの接続とtyped lexer builderの未実装を区別している。現在のtyped token射影は[§9.6](#96-typed-token-projection)を参照する。

**lexer契約と実装の照合（F325）:** 選択順と事前拒否、channel/mode、位置・Unicode・上限、bootstrapの入力表記・opaque型・所有は実行台帳F325で追跡する。G5/G6の履歴と現在の公開面、JSON入力のloweringとlexer本体の結果、部分的な射影確認と全診断・cache・owner・targetの適合を区別する。

### 9.6 Typed token projection

tokenの字句だけが必要なら従来の`string`を返す入口を使い、kind・字句・位置・channelをまとめて扱うなら`TokenView`を使う。さらに値`T`へ復号する場合は、`token_decode`が`TypedToken<T>`へ結果をまとめる。

**型と生成権限。** 次の型記述は、生成された値から読めるfieldを示す。利用者が同じ形のrecordを構築できることを意味しない。

```reml
type TokenView = { kind: Option<int>, lexeme: string, span: Span, channel: string }
type TypedToken<T> = { token: TokenView, value: Option<T>, diagnostic: Option<LexDiagnostic> }

let token_view_any: Parser<TokenView>
fn token_view_kind(kind: int) -> Parser<TokenView>
fn token_view_lexeme(lexeme: string) -> Parser<TokenView>
fn token_decode<T>(parser: Parser<TokenView>, decoder: TokenView -> T) -> Parser<TypedToken<T>>
```

`LexDiagnostic`はlexerが生成する`code: string`と`message: string`のoperation-generated readonly recordであり、利用者のraw literal構築を許可しない。source identityと位置は`TokenView.span`または上位diagnostic envelopeが所有し、この2-field型へ暗黙追加しない。

`TokenView`と`TypedToken<T>`はtoken parserだけが生成するoperation-generated readonly recordであり、利用者のraw literal構築を許可しない。

| 型 | 読める情報 | 生成・利用の境界 |
| --- | --- | --- |
| `TokenView` | `kind` / `lexeme` / `span` / `channel` | token parserが生成するownedな射影 |
| `TypedToken<T>` | `token` / `value` / `diagnostic` | token parserが生成し、復号結果と診断を保持する |
| `LexDiagnostic` | `code` / `message` | operationが生成する診断。source identityや位置のfieldを暗黙に加えない |

**tokenの選択と入力の条件。**

`token_view_any`は引数なし関数ではなくproviderが生成するimmutable `Parser<TokenView>`値である。`token_view_any` / `token_view_kind` / `token_view_lexeme`は成功時に一tokenを消費し、`token_position`だけは現在tokenのsource spanを非消費で返す。kindは非負`u32`範囲へchecked変換し、範囲外、lexeme不一致、EOFは入力を消費せず失敗する。これらはtoken入力専用であり、text / bytes runnerは実行開始前にfail-closeする。

| 入口 | 選択・取得するもの | 成功時の入力消費 |
| --- | --- | --- |
| `token_view_any` | 現在のtokenの`TokenView` | 一token |
| `token_view_kind(kind)` | 指定kindに一致するtokenの`TokenView` | 一token |
| `token_view_lexeme(lexeme)` | 指定字句に一致するtokenの`TokenView` | 一token |
| `token_position`（[§6.1](#61-generic-input-と-token-parser)） | 現在tokenの元source span | 非消費 |

`TokenView`はsource借用をpublic ABIへ漏らさないowned projectionで、kind / lexeme / span / channelは同一token occurrenceからatomicに作る。invalid tokenは`kind = None`とlexer diagnosticを維持する。

**decoderと生成parserの所有。**

`token_decode`は入力parserとdecoderを呼出し中だけ借用し、生成parserが両者のplan / callback ownerを保持する。decoderは子parser成功ごとに一度だけ呼び、失敗、panic、返却型不一致を既定値へ変換せず`TypedToken.value = None`とowned `LexDiagnostic`へ射影する。

復号の失敗は、子parserによるtoken選択の失敗と分けて読む。`TypedToken.value`は復号した値を表し、[実行結果の`ParseResult.value`](#5-主要型)とは別のfieldである。

`TokenView`はowned `channel` / `lexeme`と`Span`を保持し、`TypedToken<T>`は`TokenView`、`Option<T>`、`Option<LexDiagnostic>`のnested ownerをlast-dropまで保持する。field順、pointer、runtime record carrierは公開ABIではない。

既存の`token_any` / `token_kind` / `token_lexeme`が返す`string`は互換経路として維持する。

**typed token契約と実装の照合（F326）:** 公開型の生成権限、kind範囲外・入力kind不一致の拒否段階、invalid tokenの診断保持先、decoderの失敗・panic・型不一致とnested ownerを実行台帳F326で追跡する。型の受理、値の射影、callbackの実行、所有と全targetの適合をそれぞれ区別する。

## 10. Regex 連携の境界

`std.parse` は regex engine 自体を定義しないが、`RegexHandle` を受け取って parser へ接続する最小境界は保持する。regex engine の正本を `std.text.regex`、parser 側の接続面を `std.parse` として読む。

接続先の仕様とparserとしての契約を、次の順に確認する。

| 確認すること | 参照先 |
| --- | --- |
| regexの最小API、型、現在のデータ版 | [`std.text`](../text/reference.md)の[§10.3 current APIと型](../text/reference.md#103-current-api-と型)と[§10.4 Unicode profile運用](../text/reference.md#104-unicode-profile-運用) |
| parse連携で計画する条件・責務 | [`std.text`](../text/reference.md)の[§10.5 planned parse連携](../text/reference.md#105-planned-parse-連携) |
| parser側が保持する契約と、engine側へ委ねる詳細 | 本節の§10.1〜§10.3 |

この接続の契約と、公開pathの登録・実行方式ごとの提供状況を区別する。対応するregex側の説明はplanned連携として置かれており、そこで挙げる設定やprofileの参照点を、現在使える公開fieldやAPIだと仮定しない。

### 10.1 parse 側に残すもの

- `RegexHandle` を入力として受ける派生 combinator の存在
- `Reply` / `Span` / `consumed` / `committed` に正規化する責務
- `RunConfig.extensions["regex"]` を通じた最小設定入口
- `regex.unicode.mismatch` のような parser 側診断名との接続

### 10.2 parse 側に残さないもの

- regex パターン構文
- オートマトン構築
- Unicode class profile の完全定義
- JIT / NFA / DFA など engine 実装詳細
- regex engine 固有の memo policy の詳細

これらは [`std.text`](../text/reference.md) を通じて `std.text.regex` を正本とする。

### 10.3 派生 parser 面

次は接続面の宣言であり、単独で実行するプログラムではない。返す値の型で3入口を読み分ける。

公開フロントエンドでは、以下の3入口は現在、名前解決の対象外です。`RegexHandle`とparserを接続する計画上の宣言として参照してください。 公開入口での照合

```reml
fn regex(handle: RegexHandle) -> Parser<string>
fn regex_capture(handle: RegexHandle) -> Parser<List<string>>
fn regex_token(handle: RegexHandle, to_token: string -> Token) -> Parser<Token>
```

| 入口 | 受け取るもの | parserの成功値の型 |
| --- | --- | --- |
| `regex` | `RegexHandle` | `string` |
| `regex_capture` | `RegexHandle` | `List<string>` |
| `regex_token` | `RegexHandle`と`string -> Token`の変換 | `Token` |

- これらは **派生 combinator** であり、`std.parse` の最小公理系には含めない。
- 実装は `position()` と `std.text.regex` 側の match / run 契約の合成で表現してよい。
- `regex_token` は lexer / token 化との接続面として使えるが、token engine の詳細仕様は parse 側に持ち込まない。

**regex接続の照合（F327）:** 3入口の公開登録と`RegexHandle` / `Token`の型、成功値・位置・失敗の対応、callback・借用・結果の所有は実行台帳F327で追跡する。先頭位置での一致と検索の関係、captureの順序・不参加group、空一致・入力消費・commit、変換callbackの失敗や効果など、宣言だけでは決まらない条件を暗黙に補わない。設定と版不一致時の扱いは、続く§10.4とF302を読み合わせる。

### 10.4 `RunConfig` と Unicode 整合

接続設定、版不一致時の扱い、メモ化の責務を分けて確認する。regex側の現在のデータ版は[std.text §10.4](../text/reference.md#104-unicode-profile-運用)、計画する接続条件は[std.text §10.5](../text/reference.md#105-planned-parse-連携)を参照する。

- `RunConfig.extensions["regex"].unicode_profile` は parse と regex engine の接続設定である。
- `RegexHandle` 側の `UnicodeClassProfile` と入力側の Unicode version が不整合な場合、parse 側は `regex.unicode.mismatch` を診断化して実行を止めてよい。
- Packrat や cache 昇格の詳細ポリシーは regex 章または runtime 章で扱い、parse 側では「必要に応じてメモ化要求を昇格し得る」という境界注記に留める。

**版整合の判断境界（F302）:** regex側のplanned連携には不一致時に診断を生成する規則があり、本節は診断化して停止することを許している。検査主体・段階・継続条件の対応は実行台帳F302で照合する。profileの公開形、未指定時の値、停止の義務化、メモ化昇格の条件は暗黙に補わない。`extensions`の設定名があることと、現在の公開field・builder・実行方式でその設定を扱えることも区別する。接続面の型・値・位置・所有は§10.3のF327、`RunConfig`の生成・更新は§7のF312と読み合わせる。

## 11. `std.parse.*` 高度節の見取り図

本章後半は、旧高度 parser 系列を `std.parse` の一冊へ吸収した統合節として読む。

目的に応じて、各namespaceの正本へ進む。

| namespace・参照先 | 担当する契約 |
| --- | --- |
| [`std.parse.stream`（§12）](#12-stdparsestream) | 分割入力、継続、backpressure、incremental reparse |
| [`std.parse.plugin`（§13）](#13-stdparseplugin) | parser plugin の登録モデル、capability model、hook 契約 |
| [`std.parse.embedded`（§14）](#14-stdparseembedded) | 埋め込み DSL の通常利用 API、部分文法の合成、manifest / capability / stage 連携 |
| [`std.parse.recovery`（§15）](#15-stdparserecovery) | `recover`、同期点、FixIt、recover metadata |
| [`std.parse.op`（§16）](#16-stdparseop) | precedence builder、committed / cut、operator-level semantics |
| [`std.parse.cst`（§17）](#17-stdparsecst) | CST node、trivia、lossless parse、AST linking 規約 |

この表は契約の置き場所を案内する。各節の公開型、入口、効果、所有、失敗、targetごとの提供は、それぞれの本文と照合する。Rustの内部module名や再公開の形を、同じ綴りのReml公開namespace・APIの提供証拠にはしない。

## 12. `std.parse.stream`

この節は、分割された入力の供給と、解析状態の継続・終了を扱う。バッチ解析と共有する基本契約を踏まえ、streaming固有の状態、入力供給の手掛かりである`DemandHint`、flow制御を確認する。

| 確認したいこと | 参照先 |
| --- | --- |
| 公開入口、互換綴り、v1 / v2の読み分け | [§12.3 初期API範囲](#123-初期-api-範囲) |
| 状態遷移、所有、上限、診断、対応範囲 | [§12.4 設計補足](#124-設計補足) |
| runtimeとの共有キー、flow、監査・非同期実行の接続 | [std.system §31 Parse Streaming Runtime契約](../system/reference.md#31-stdsystemruntime-parse-streaming-runtime-契約) |

### 12.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {trace}`, `effect {diagnostic}`, `effect {audit}` |
| 契約参照モジュール | `std.parse`, `std.system.runtime`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.parse`](reference.md), [`std.system`](../system/reference.md), [`std.concurrency`](../concurrency/reference.md) |

正式仕様という区分、効果タグの記載、各入口の公開署名・実装状況・対応targetは別々に確認する。個別操作の効果・失敗・所有は、後続の契約と照合する。

### 12.2 位置付け

- `std.parse.stream` は分割入力、継続、DemandHint、backpressure、incremental reparse を扱う正本である。
- バッチ解析の基本契約は `std.parse` に残し、本節は streaming 経路に固有の state と flow 制御に集中する。
- runtime 共有キーや flow control は `std.system.runtime` と接続し、表示・transport は `std.system.diagnostics` へ委譲する。

**stream契約と接続の照合（F328）:** 分割入力・継続とincremental reparseの範囲、各入口への効果タグの適用、runtime共有設定・非同期供給・表示/transportとの接続は実行台帳F328で追跡する。v1 / v2の状態・上限・所有やproviderの正準経路を、正式仕様の表示や内部symbol名だけから同一視しない。

### 12.3 初期 API 範囲

設定と入力供給を用意し、実行結果から継続または終端結果を取り出す。以下は入口の一覧であり、完全署名、世代の整合、失敗・所有の条件は名前だけから推測せず、§12.4と読み合わせる。

**v1の設定と入力供給。**

- `config(max_retained_bytes, max_chunk_bytes, max_backtrack_bytes, max_token_bytes, max_diagnostics)`
- `feeder(initial_chunk, finished)`
- `feeder_bytes(initial_chunk, finished)`

**v1の実行・継続・観測。** 初回リリースの標準経路はv1とする。入力終端まで受理した入力を保持し、最後のバイトまで文法が消費できたときに成功する。

- `run_stream(parser, feeder, config)`
- `take_continuation(outcome)`, `resume(continuation, chunk)`, `resume_bytes(continuation, chunk)`, `finish(continuation)`, `cancel(continuation)`
- `state(outcome)`
- `DemandHint`, `StreamOutcome`

**名前互換。**

`start`と`feed`は新しいstate carrierを作らない名前互換である。

| 互換綴り | 正準operation | 正準署名 |
|---|---|---|
| `std.parse.stream.start` | `std.parse.stream.run_stream` | `fn start<T>(parser: Parser<T>, feeder: Feeder, config: StreamingConfig) -> StreamOutcome<T>` |
| `std.parse.stream.feed` | `std.parse.stream.resume` | `fn feed<T>(continuation: Continuation<T>, chunk: string) -> StreamOutcome<T>` |

互換綴りは型検査後に右辺のoperation identityへ正規化する。旧draftのmutable `StreamParser<T>`、`Text`、`Result<List<T>, ParseError>`は公開面へ導入しない。stream state、診断、上限、所有権、target availabilityはそれぞれ`run_stream`と`resume`の正本を共有し、新しいnative symbolを作らない。

**実験的なv2。** `config_v2` と `run_stream_v2` を明示して選ぶ。入力供給の `feeder` / `feeder_bytes` はv1とv2で共用する。`require_eof = true` で入力末尾までの確認を要求し、`false` で早期完了と読み残しの取得を選ぶ。

- `config_v2(window_bytes, max_pending_chunk_bytes, max_diagnostic_excerpt_bytes, max_total_bytes, require_eof)`
- `run_stream_v2(parser, feeder, config)`
- `take_continuation_v2(outcome)`, `resume_v2(continuation, chunk)`, `resume_bytes_v2(continuation, chunk)`
- `finish_v2(continuation)`, `cancel_v2(continuation)`, `feeder_error_v2(continuation)`
- `state_v2(outcome)`
- `received_bytes_v2(outcome)`, `reclaimed_bytes_v2(outcome)`

**v1 / v2共通の字句設定。**

```reml
fn with_lex(config: StreamingConfig, profile: LexProfile) -> StreamingConfig
```

`std.parse.stream.with_lex` は、設定の世代と上限を引き継ぎ、字句プロファイルのUnicode / ASCII互換の選択を反映した新しい設定を返す。繰り返し指定した場合は最後のプロファイルを使う。v2が選択した文法を指定のウィンドウで実行できない場合は、開始時に `parse.stream.v2.unsupported_plan` で失敗し、指定したプロファイル名を診断に含める。例えば無制限に空白を読む `whitespace()` と `spaces0()` は現行のv2では開始時に拒否される。

**v2の位置と未消費入力。**

`state_v2` の `Ok(StreamState.Complete(parsed, rest))` から、解析結果と読み残しを取得できる。`parsed.span` のバイト位置は入力全体を基準とし、先頭部分の回収後も変わらない。`rest` は早期完了時の未消費バイト列を所有し、元の結果を解放した後も利用できる。

**stream入口の照合（F329）:** v1 / v2の完全署名・公開型、`start` / `feed`の正準operationへの正規化、世代・入力mode・状態と返値の対応、absolute位置とowned restは実行台帳F329で追跡する。同じ公開型名の受理や一部の実行値を、世代間の互換性、continuationの一意性、全owner・targetの適合とは扱わない。

### 12.4 設計補足

状態、値の所有、継続を取得する権限を分けて読む。sessionの状態と、公開outcomeのstatusは別の集合である。

**型付き状態と操作エラー。** `state` はv1の結果、`state_v2` はv2の結果を照会する。各関数は結果を借用して `Result<StreamState<T>, StreamAccessError>` を返す。

| `Ok` に含まれる状態 | 意味 |
| --- | --- |
| `StreamState.NeedMore` | 追加入力を待つ |
| `StreamState.Complete(parsed, rest)` | 完了した `ParseResult<T>` と、独立して所有する余りの `bytes`。v1と余りのないv2では空のバイト列を返す |
| `StreamState.Failed(parsed)` | 解析が失敗した結果と診断 |
| `StreamState.Cancelled` | 解析が取り消された |
| `StreamState.Backpressure` | v2のチャンクが未受理。上限内で再送できる |

照会した結果や直前の操作が無効なら `Err` を返す。`StreamAccessError.WrongGeneration(expected, actual)` の値は、呼び出した入口が要求する世代と、渡した値の世代をこの順で示す。継続の入力モードが違う場合は `InputModeMismatch`、終端後に同じ継続を使った場合は `StaleContinuation`、登録されていないハンドルには `InvalidHandle` を返す。入力モード違いで拒否されたときは、開始時のモードに対応する入口を使って再試行できる。 [公開回帰例](../../../tests/examples/runtime_smoke/std-parse-stream-state-smoke.reml)

設定の値が上限条件を満たさない場合や、実行入口と設定の世代が異なる場合は、開始結果の状態照会で `Err(StreamAccessError.InvalidArgument)` を返す。 [設定と操作エラーの回帰例](../../../tests/examples/runtime_smoke/authoring-parse-portable-test-twentieth-smoke.reml)

**正本と連携先。**

- 旧 parser 章の streaming 節を `std.parse.stream` へ移す。
- `RunConfig.extensions["stream"]` に関する詳細は本節の正本とする。
- 非同期供給や flow control の実装面は `std.concurrency` と `std.system.runtime` を参照する。

**sessionとoutcomeの状態。**

- session state は `open -> finished | cancelled | failed` の一方向、公開outcome statusはv1では`need_more | complete | failed | cancelled`、v2ではこれに`backpressure`を加えたsealed集合である。terminal 後の feed / resume / finish / cancel は `parse.stream.stale_continuation` または `parse.stream.state_invalid` で拒否し、session を再利用しない。

| 対象 | 状態の集合・遷移 |
| --- | --- |
| session | `open -> finished / cancelled / failed`の一方向 |
| v1の公開outcome | `need_more` / `complete` / `failed` / `cancelled` |
| v2の公開outcome | v1の集合に`backpressure`を加える |

**不変共有値と生成権限。**

- `StreamingConfig`、`Feeder`、`LexerOutput` は内容を更新せずに共有する。最後の所有者を破棄したときに内部の値を解放する。`StreamOutcome<T>` が保持する解析結果や診断は繰り返し読める。継続を取得できる結果を共有した場合、取得権も共有し、一度だけ行使できる。
- `StreamingConfig`と`StreamOutcome<T>`のfield、version tag、native handleは非公開である。`config` / `config_v2` で生成した設定に `with_lex` で字句設定を適用できる。outcomeは上記の世代に対応するqueryで参照する。

**一意handleと入力供給の値。**

- `Continuation<T>` はコピーできない一意所有のハンドルである。`resume` 系はハンドルを短期借用する。`NeedMore` または v2 の `Backpressure` の間は再利用でき、終端結果を返した後はセッションが無効になる。`finish`、`cancel`、`finish_v2`、`cancel_v2`、`feeder_error_v2` はハンドルの所有権を消費する。移動後の束縛の利用は型検査で拒否する。未終端のハンドルを破棄した場合はセッションも解放される。
- `Feeder` は `feeder` / `feeder_bytes` だけが生成する opaque な不変共有値である。copy は同じ typed-ARC owner を retain し、最後の owner の drop で初期chunkとprivate feeder stateを一度だけ解放する。公開fieldやcallback record literalは持たない。
- `DemandHint` は runtime provider が生成する sealed opaque value であり、現行の引数なし `DemandHint()` は既定値 factory としてのみ扱う。`min_bytes`、`preferred_bytes`、frame分類を公開record fieldとして固定せず、詳細queryとchecked factoryはP50のstream関数sliceで決定する。

**継続取得権と未取得session。**

- `take_continuation(outcome)` と `take_continuation_v2(outcome)` はそれぞれ v1 と v2 の結果を借用し、`Result<Continuation<T>, StreamAccessError>` を返す。開始時の `NeedMore` と v2 の `Backpressure` には取得権がある。同じ結果をコピーしても取得権は共有され、最初に取得した呼び出しだけが `Ok(continuation)` を受け取る。
- 取得済みなら `Err(StreamAccessError.ContinuationAlreadyTaken)` を返す。終端状態や、既存の継続で再開した操作の結果には `Err(StreamAccessError.ContinuationUnavailable)` を返す。世代違いと直前の操作エラーは `state` と同じ型付きの理由を返す。世代違いで拒否された場合は正しい入口から取得できる。
- 取得前に結果の最後の所有者が解放されると、セッションも回収される。取得後のセッションは継続が所有する。 `Ok` を開かずに捨てた場合も、この継続が解放される。 [公開回帰例](../../../tests/examples/runtime_smoke/std-parse-stream-take-continuation-smoke.reml)

共有outcomeをcopyすることと、一意なcontinuationを取得することは別の操作である。取得権の共有・一回移譲、move後の拒否、未取得sessionの回収、opaque型の生成制限は実行台帳F330で照合する。`DemandHint`のfactoryや将来の詳細queryを、公開record fieldの許可と読み替えない。

**入力chunkと終端の意味。**

バイト入力の `feeder_bytes`、`resume_bytes`、`resume_bytes_v2` は不変の `bytes` を受け取る。解析結果に含まれるバイト列と、`StreamState.Complete`・`rest_v2` から取得する未消費分も不変の所有値である。 [v1・v2 の公開実行例](../../../tests/examples/runtime_smoke/std-parse-stream-bytes-smoke.reml)

- `feed` はチャンクをsessionのバッファへコピーする。呼出し側は復帰後に元のチャンクを解放できる。公開テキスト入口の `feeder` / `resume` には `string` を渡し、`feeder_bytes` / `resume_bytes` はバイナリ解析に使う。共有テキスト実行器にバイト単位で入力する場合は、UTF-8の文字の途中で分割しても続きのバイトを待つ。入力終了時に文字が不完全ならUTF-8の診断を返す。
- v1では初期チャンクの `finished = true` または `finish` で入力終端を確定する。例えば `string("ok")` に `"ok-rest"` を供給すると、終端の確定時に余りの先頭で失敗する。文法が余りを消費する場合は成功する。チャンク境界の位置が変わっても、先読み、再試行、コミット、任意項目、末尾確認の結果は同じになる。
- 空チャンクは入力終端を確定しない。空入力が確定すると、`whitespace()` は非消費で失敗し、`spaces0()` は0バイトで成功する。
- `line_ending()` はLFまたはCRLFを1改行として扱う。`"\r"` まで受け取った段階では `NeedMore` で、続くLFを合わせて2バイト消費すると行が1進む。CRの直後に入力が終わった場合は一括解析と同じ位置で失敗する。成功範囲のバイト位置は元のUTF-8入力を基準とし、終端を含まない。

v2の早期完了は、[§12.3の位置と未消費入力](#123-初期-api-範囲)と本節後半のv2契約を参照する。`NeedMore`を失敗扱いしないことと、どの時点で終端結果を返せるかを分けて読む。

**上限とconfigの生成失敗。**

- 既定 retained window は 8 MiB、hard maximum は 64 MiB である。chunk、backtrack、token buffer は retained window 以下、diagnostic 上限は正数でなければならない。超過は `parse.stream.retained_window_exceeded` として terminal failure になる。
- v2 configはwindow、pending chunk、logical totalが正で、pending chunkがwindow以下、diagnostic excerptがengine上限以下、windowが64 MiB hard maximum以下でなければならない。constructorの互換checked failureは[P50-020](decisions/p50-parse-portable-std-test-only-020-architecture-decision.md)、queryの互換sentinelは[P50-021](decisions/p50-parse-portable-std-test-only-021-architecture-decision.md)で固定した。後続の操作別規則と読み合わせる。
- 現行互換署名を保つ`config` / `config_v2`は、上限不正時にopaque `StreamingConfig`を生成せずnull carrierでfail-closeする。backendはnullを有効なconfigとして使用してはならず、`run_stream` / `run_stream_v2`で`parse.stream.argument_invalid`へ正規化する。将来の明示`Result` factory追加まではこの境界を互換checked failureとする。
- `config`の5上限はすべて正数で、chunk、backtrack、tokenはretained window以下、retained windowは64 MiB以下でなければならない。`config_v2`のdiagnostic excerptは0を許すが、他の3数値上限は正数である。

| 制約 | v1の`config` | v2の`config_v2` |
| --- | --- | --- |
| 正数である値 | 5上限すべて | window / pending chunk / logical total |
| 0を許す値 | なし | diagnostic excerpt |
| windowとの大小 | chunk / backtrack / tokenはretained window以下 | pending chunkはwindow以下 |
| 上限 | retained windowは64 MiB以下 | windowは64 MiB以下、diagnostic excerptはengine上限以下 |

**Feederと継続の操作境界。**

- `feeder` / `feeder_bytes`は入力を呼出し中だけborrowしてprivate bufferへcopyし、返却後は元の`string` / `bytes` ownerから独立する。`feeder`はtext mode、`feeder_bytes`はbyte modeを固定し、textのUTF-8完全性はchunk単位ではなく`finish`時に判定する。
- 継続の取得には `take_continuation` / `take_continuation_v2` を使う。取得権をすでに使った場合、別の世代の結果を渡した場合、継続を持たない状態の場合は `StreamAccessError` で理由を受け取る。
- 終端操作は対応する世代のセッションを一度だけ終端し、継続を解放する。終端操作へ異なる世代の継続を渡した場合、世代違いを失敗結果に記録し、渡された継続とそのセッションを解放する。

入力のcopyと元ownerからの独立、UTF-8検証の段階、configのnullによる失敗とrunnerの診断への変換、継続の世代・終端時の返値は実行台帳F331で照合する。下層のbyte供給と公開`string` / `bytes`入口、一部の拒否診断と規定の失敗outcomeを区別する。

**再開とv2の終端。**

- `resume` / `resume_bytes`はv1、`resume_v2` / `resume_bytes_v2`はv2のContinuationを呼出し中だけborrowする。text sessionには`string`入口、byte sessionには`bytes`入口だけを許し、入力mode違いはsessionを消費せず`parse.stream.input_mode_mismatch`へfail-closeする。chunkは呼出し中だけborrowし、sessionのprivate bufferへcopyした後に呼出し側から独立する。resumeが`NeedMore`またはv2 `Backpressure`を返す間は同じContinuationを再利用でき、terminal outcome後は`parse.stream.stale_continuation`になる。
- `finish_v2`はv2の`NeedMore`または`Backpressure` sessionを一度だけterminalへ遷移させる。v1 handleは`parse.stream.argument_invalid`、終端済みhandleは`parse.stream.stale_continuation`としてv2 failed outcomeを返し、retained input、parser state、diagnostic rootを回収する。

**v2のバイト数。**

- `received_bytes_v2` / `reclaimed_bytes_v2` はv2の結果を借用し、0以上の累計バイト数を `Result<int, StreamAccessError>` で返す。未受理の初回チャンクや空入力の受信数は `Ok(0)`。`int` で表現できない累計値は `Err(StreamAccessError.CounterOutOfRange)` を返す。

**開始と終了。**

- `run_stream` / `run_stream_v2` はparser、feeder、対応世代configを呼出し中だけ借用し、内部の解析状態を所有する新しい `StreamOutcome<T>` を返す。初期チャンクを受理して追加入力を待つ状態になり、`finished = true` が指定されている場合は、その呼出しで終端評価する。v2で初期チャンクが `Backpressure` になった場合は、`take_continuation_v2` で継続を取得して上限内のチャンクを再送し、入力の終わりに `finish_v2` を呼ぶ。初期チャンクの `finished = true` も受理前には適用しない。世代違い、null、不正configは `parse.stream.argument_invalid`、v2で有限の保持上限を証明できない文法は `parse.stream.v2.unsupported_plan` で失敗する。後続の入力は、開始時と同じテキスト用またはバイナリ用の入口に渡す。

**旧照会の移行とネイティブABI。**

状態文字列を読んでいた箇所は `state` または `state_v2` を呼び、`Ok` に含まれる状態と `Err` の理由を照合する。完了時の `Complete` が解析結果と読み残しを保持し、解析失敗時の `Failed` が診断を保持する。

| 旧照会 | ネイティブABIの有効時の返値 | ネイティブABIの無効時の返値 |
| --- | --- | --- |
| `rest_v2` | 未消費バイト列を所有する `bytes`。読み残しがなければ空 | null |
| `status` / `status_v2` | 対応世代の状態を表す `string` | `"failed"` |
| `to_result` / `to_result_v2` | 終端結果から独立して所有する `ParseResult<T>` | 値と診断がともにnull |

ネイティブABIの旧照会は元の結果を借用する。`to_result` 系は完了または解析失敗の結果を受け取る。

**文字列parserの照合とstreamability。**

- `string(text)`は`text`を呼出し中だけborrowして独立したowned `Parser<string>`へcopyし、UTF-8 byte-exactな入力prefixを消費して期待literalを返す。empty literalは非消費成功、mismatchは入力を消費せず期待literalを診断へ保持する。
- `string_case_insensitive(text)`は`text`を呼出し中だけborrowして独立したowned `Parser<string>`へcopyし、NFKC正規化後のsimple casefoldで入力prefixを照合する。成功値は期待綴りでなく入力側の実表記とし、`ß`/`ẞ`から`ss`への展開と結合文字列から合成文字への正規化を含む。emptyは非消費成功、mismatchは非消費failureである。exact `string`は有限prefixとしてv1/v2 streaming planに使用できる。case-insensitive literalは正規化前の入力幅を有限に証明できないため、batchとretained-window型v1では利用できるが、v2 openは`parse.stream.v2.unsupported_plan`へfail-closeする。

再開時のmode・世代とsessionの保持、queryの返値・独立した所有、文字列照合の空入力・正規化とstreamabilityは実行台帳F332で照合する。runner / status / resultとliteralの既決契約は[P50-022](decisions/p50-parse-portable-std-test-only-022-architecture-decision.md)も参照する。選定engineの受理・値だけから、失敗carrierや所有権、全Unicode入力の適合を推定しない。

**cancelとv1の保持境界。**

- cancel は同期的に 1 state-machine step で観測し、retained buffer を解放する。同じ continuation に対する cancel race は一方だけが session を終端し、他方は stale failure になる。
- 現行 v1 は finish までの入力を configured retained window 内に保持する bounded streaming であり、prefix discard や parser 実行中の early success は提供しない。text は `feeder` / `resume`、binary は `feeder_bytes` / `resume_bytes` で入力型を明示する。byte primitive と length-bounded substream は batch と streaming で同じ evaluator を使う。64 MiB を超える単一 stream は引き続き unsupported である。

**v2の対象planと保持する位置。**

- stream v2はopt-in experimental capabilityとして、absolute byte offset、commit / reclaim watermark、owned rest、非消費backpressure、feeder error、logical input総量上限を持つ。
- streamability認定は有限prefixの`Literal` / `TakeText` / `TakeBytes` / byte primitive / unsigned primitive / `line_ending`、これらのsequence、bounded choice / `attempt` / `cut` / label / context、および実行時`max_recovery_scan`から上限を計算できるrecoveryを対象とする。EOFで終わるfixed-width `skip_many`相当のdiscard repeatはrecordごとにprefixをreclaimする専用経路を使う。
- bounded choiceは全候補の有限最大幅までcheckpointを保持し、recoveryはscan start、同期parser、未確定diagnostic spanをretention rootとする。必要windowが`window_bytes`を超えるplan、入力種別が混在するplan、上限を静的に証明できないplanはopen時に`parse.stream.v2.unsupported_plan`で拒否し、v1またはbatchへsilent fallbackしない。

prefixのreclaimは、入力先頭の不要になった部分を保持bufferから破棄することをいう。公開spanは、破棄前のprefixも含む入力全体でのabsolute byte offsetを使う。commit watermarkは今後backtrackしないことが確定した位置、reclaim watermarkはliveな借用・診断などの保持対象も考慮して破棄できる位置であり、両者は一致するとは限らない。位置と保持対象の詳細は[PH3 contractのretention roots](decisions/0-4-stream-v2-contract.md#3-retention-roots)を参照する。

**textのchunk境界。**

- text feederはUTF-8 scalar途中のbyte splitを保持し、`line_ending`はCRLF途中のsplitを`NeedMore`として扱う。finish後の不完全UTF-8はlexical failureとなる。

**診断のexcerpt。**

- structured diagnosticの`extensions.stream_excerpt`は`available | snapshot | unavailable`を必ず明示する。`available`はretained window、`snapshot`はdiscard前のowned copyから各最大256 bytesをhexで返し、合計copy量は`max_diagnostic_excerpt_bytes`以下とする。保存しない場合は空文字列で代用せず、`unavailable.reason`を返す。

excerptの状態は、診断に対応する入力をどこから取得できるかを示す。copy量の上限と、取得できない場合の明示は、どの状態にも関係する。

| 状態 | 入力の所在 | 返す情報 |
| --- | --- | --- |
| `available` | retained window | 最大256 bytesのhex |
| `snapshot` | discard前のowned copy | 最大256 bytesのhex |
| `unavailable` | 保存していない場合など | 空文字列の代わりに`reason` |

合計copy量は`max_diagnostic_excerpt_bytes`以下に収める。状態名だけで、元入力全体や任意の位置を取得できるとは扱わない。

**v2の既定値とresource failure。**

- v2の既定windowは8 MiB、window overheadは64 KiB、pending chunkは64 KiB、logical input上限は1 TiBである。reclaim不能、logical total超過、repeat resource limitはそれぞれstable resource diagnosticでterminal failureにする。v1 ABIは維持し、v2 session / continuation / outcomeを混在させない。

| v2の項目 | 既定値・定められた量 |
| --- | --- |
| window | 8 MiB |
| window overhead | 64 KiB |
| pending chunk | 64 KiB |
| logical input上限 | 1 TiB |

windowとlogical input総量は別の上限である。recordごとのprefix回収を使えるv2の経路と、finishまで保持するv1の境界を区別する。

**production昇格の要件と履歴。**

- v2のproduction昇格には、MIR / native AOT parity、text / bytes各3 scheduleの1 GiB logical fixture、all-split / lifecycle property、sanitizerを要求する。これらが完了するまでv2を既定経路にしない。


上の昇格要件に対する当時の実施結果は[PH3判断](decisions/PH3-sliding-window-stream-v2.md)に記録されている。同判断でもv2はversioned APIによるopt-in experimental capabilityである。履歴にある認定範囲・対象sourceと、後続変更に必要な再認定を分けて参照する。

cancelの競合・回収、plan認定とprefix回収後の絶対位置、excerptの状態・上限・失敗経路、既定値と昇格条件の対応は実行台帳F333で照合する。選定した小fixtureの結果を、1 GiB・全split・所有権・sanitizerや全targetの検証済みへ広げない。

## 13. `std.parse.plugin`

本節は、parser pluginの登録、capabilityによる使用条件、parser・字句解析のhookを扱う。DSLを利用する側の入口と、pluginを配布・導入する共通処理の参照先を分けて示す。

### 13.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `effect {plugin}`, `effect {diagnostic}`, `effect {audit}` |
| 契約参照モジュール | `std.parse`, `std.system.runtime`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.parse`](reference.md), [`std.tools`](../tools/reference.md), [`std.system`](../system/reference.md), [`std.encode`](../encode/reference.md), [`std.concurrency`](../concurrency/reference.md) |

### 13.2 位置付け

- `std.parse.plugin` は parser plugin の登録モデル、capability model、hook 契約の正本である。
- build / package / toolchain 契約は `std.tools.*` に置き、本節は parser 側の拡張点に集中する。
- diagnostics の意味論は `std.errors.diagnostic`、監査 event 命名は `std.system.audit` を参照する。

本節の責務と、詳細を参照する章は次のとおりである。

| 確認する内容 | 参照先 |
| --- | --- |
| parser固有の登録・capability・hook | 本節と[Parse Plugin と DSL 拡張の登録契約](../../plugins/core-parse/reference.md#2-登録-api-とランタイム契約) |
| 配布・導入判定・Capability/Sandbox・共通監査 | [Extension Plugin Runtime](../../plugins/extension-plugin-runtime.md) |
| build / package / toolchainと開発支援 | [`std.tools`](../tools/reference.md) |
| 診断の意味と表現 | [`std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) |
| 監査eventの命名、capability gateとstage条件 | [`std.system.audit` / `std.system.runtime`](../system/reference.md) |
| 埋め込みDSLの利用 | [§14 `std.parse.embedded`](#14-stdparseembedded) |

[Parse Plugin と DSL 拡張](../../plugins/core-parse/reference.md)は parse 固有の契約、[拡張プラグインの共通ランタイム契約](../../plugins/extension-plugin-runtime.md)は共通の契約を扱う。いずれもドラフトである。本節の正式仕様という位置付けと、参照先の成熟度・適用範囲を区別する。参照先の構造体やcallbackの例と、本節に列挙する型・hookの完全署名との対応は、下の照合事項に含める。

### 13.3 初期 API 範囲

以下は、本節で扱う型名・登録操作・設定入口の一覧である。

- `ParserPlugin`
- `register_rule_hook`, `register_lex_hook`
- `RunConfig.extensions["plugin"]`
- plugin diagnostics・capability 宣言

### 13.4 設計補足

**移管方針と連携先。**

- 旧 parser 章の plugin / extension 記述を `std.parse.plugin` へ移す。
- DSL 利用面は `std.parse.embedded`、開発支援は `std.tools.*` へ分ける。
- capability gate と stage 条件は `std.system.runtime` と整合させる。

型とhookの完全署名、所有権・効果・失敗、登録の権限、`RunConfig.extensions["plugin"]`の設定形状、関連Draftとの適用関係は実行台帳F334で照合する。Rust側の登録・capability検証、Remlからの公開名の解決、pluginの実行・監査は、それぞれの証拠を確認する。

## 14. `std.parse.embedded`

本節は、埋め込みDSLを利用する側のparser合成、境界の解析情報、公開条件と実行条件を扱う。通常のparser combinatorを使う部分と、DSLとして接続するために必要な契約を読み分ける。

### 14.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {plugin}`, `effect {diagnostic}`, `effect {audit}` |
| 契約参照モジュール | `std.parse`, `std.parse.plugin`, `std.system.runtime`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.parse`](reference.md), [`std.tools`](../tools/reference.md), [`std.system`](../system/reference.md) |

### 14.2 位置付け

- `std.parse.embedded` は埋め込み DSL の通常利用 API、部分文法の合成、manifest / capability / stage 連携の正本である。
- 単独 parser の基本 combinator からは分離し、DSL 利用時に必要な最小契約に集中する。
- editor support、JSON-RPC helper、test kit、syntax derive は `std.tools.*` 側へ分ける。

**詳細を確認する順序。**

| 確認する内容 | 本章内の参照先 |
| --- | --- |
| 実行mode、結果snapshotとCSTの境界 | [§14.4 設計補足](#144-設計補足) |
| `@dsl_export`、manifestと公開signature | [§14.5 Manifest / 型システム連携](#145-manifest--型システム連携) |
| capabilityとstageの互換性 | [§14.6 Capability / Stage 連携](#146-capability--stage-連携) |
| execution planとresource limit | [§14.7 実行計画連携](#147-実行計画連携) |
| DSL利用面と開発支援の分離 | [§14.8 利用面の固定方針](#148-利用面の固定方針) |
| 実行metadata、診断と監査、最小メトリクス | [§14.9 可観測性と監査の最小契約](#149-可観測性と監査の最小契約) |

pluginの登録は[§13 `std.parse.plugin`](#13-stdparseplugin)、editor support・JSON-RPC helper・test kit・syntax deriveは[`std.tools`](../tools/reference.md)へ進む。

### 14.3 初期 API 範囲

以下は、型・操作の名と、連携すべき契約の一覧である。


**型と境界操作。**

- `EmbeddedMode`
- `embed_parser`
- `enter_embedded`, `leave_embedded`

**境界に伴う解析情報。**

- 埋め込み境界の `Span` / diagnostics 統合

**公開条件と実行条件。**

- `@dsl_export` と manifest 連携
- capability / stage 互換判定
- execution plan / resource limit 接続

**実行の観測。**

- DSL 実行 metadata と最小 observability key

型・操作の完全署名と公開名、所有権・効果・失敗、modeとsnapshot、manifest / capability / stage / execution planの接続、実行metadataの対応は実行台帳F335で照合する。対象名の一覧、既存builderの静的受理、DSLの実行・監査の証拠をそれぞれ確認する。

### 14.4 設計補足

実行modeのidentity、結果snapshotの生成・所有、他の正本へ委ねる範囲を分けて読む。


**移管方針。**

- 旧 parser 章の embedded / mixed grammar 記述を `std.parse.embedded` へ移す。

**実行modeのconstructor。**

- `EmbeddedMode` の構築とパターン照合には、表のドット表記を使う。

| 正準constructor | tag |
| --- | --- |
| `EmbeddedMode.ParallelSafe` | 0 |
| `EmbeddedMode.SequentialOnly` | 1 |
| `EmbeddedMode.Exclusive` | 2 |

**結果snapshotの生成と所有。**

- `EmbeddedNode<T>` は `embedded_dsl` / `with_embedded` の実行結果だけが生成する opaque owned snapshot である。runtime内部のfield layoutはprivateであり、raw literal構築やfield index ABIを公開しない。snapshotは値、span、DSL identity、診断・metadataを所有し、nested ownerのcopy/dropはprovider checkpointで検証する。

[P13-017の判断](decisions/p13-017-parse-reopen-judgment.md)は、providerのある経路でのAST/CST/diagnosticsの再帰所有と、未接続経路の安定したunsupported・成果物非公開を定めている。型の受理、Rust内部の構造、Remlからsnapshotを生成・利用できる経路を、それぞれ確認する。

**CSTと実行・開発支援の境界。**

- CST / Trivia / `run_with_cst` の正本は本章後半の `std.parse.cst` 節に分離する。
- 実行戦略と制約は `std.system.runtime`、開発支援は `std.tools.*` と整合させる。

CST取得の詳細は[§17 `std.parse.cst`](#17-stdparsecst)、実行戦略と制約は[`std.system.runtime`](../system/reference.md)、開発支援は[`std.tools`](../tools/reference.md)を参照する。

modeの正準constructorと旧aliasのidentity、closed sumとtag、snapshotの生成権限・非公開field・nested owner、`with_embedded`の返値とsnapshot生成の関係は実行台帳F336で照合する。本文の互換契約を、現在のsourceで旧表記が拒否されることだけを理由に変更しない。

### 14.5 Manifest / 型システム連携

sourceのexport署名とmanifestに記した期待を照合し、公開時に整合した状態を保つ。manifest本体のモデル・load / validateと、署名を導出する補助の責務を分ける。

- `@dsl_export` と `reml.toml` の `dsl.<name>.expect_effects` は [`std.encode`](../encode/reference.md) の `std.encode.manifest` に従って同期する。
- 埋め込み DSL を提供する実装は `DslExportSignature.requires_capabilities` を更新し、`manifest.dsl.effect_mismatch` / `manifest.dsl.category_mismatch` を解消した状態で公開する。
- manifest 本体のモデルと load / validate 規約は `std.encode.manifest` を参照する。
- parser metadata から export signature へ接続する derive 補助は [`std.tools`](../tools/reference.md) を参照する。

`@dsl_export`の属性契約は[属性契約](../../../spec/compile-time/attributes.md)、DSLとmanifestの同期は[std.encodeのDSL・manifest連携](../encode/reference.md#5-dslmanifest-連携)も参照する。

### 14.6 Capability / Stage 連携

profileの登録と互換判定、非互換時の実行前拒否、失敗の表示・transportを順に確認する。

- DSL プロファイル登録と互換判定は `std.system.runtime` の capability 契約を使用する。
- `analyze_dsl_compatibility` 相当の結果が非互換なら `dsl.compatibility.failed` を生成し、CLI / LSP は実行前に失敗として扱う。
- 失敗の表示・transport は `std.system.diagnostics` を、editor support の事前表示は [`std.tools`](../tools/reference.md) を参照する。

互換判定で用いるprofileとreportは[std.systemのDSL Capability Utility](../system/reference.md#27-stdsystemruntime-dsl-capability-utility)、CLI / LSPへの表示は[std.systemの診断統合](../system/reference.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)を参照する。

### 14.7 実行計画連携

planとresource limitの検証結果をDSL実行へ反映し、計画の不整合をDSL / execution graphのissueへ接続する。

- actor / VM を含む DSL 実行は `with_execution_plan` / `with_resource_limits`（[`std.concurrency`](../concurrency/reference.md)）の検証結果を反映する。
- `ExecutionPlan` 不整合は `async.plan.invalid` として返し、DSL / execution graph の issue へ接続する。
- execution plan の意味論は `std.concurrency` と `std.system.runtime` を参照し、具体 kit 実装そのものは本章の正本範囲に含めない。

**3つの検証と失敗時の扱い。**

| 検証する面 | 確認すること | 失敗時の契約 |
| --- | --- | --- |
| export署名とmanifest | `@dsl_export`と期待の同期、capability署名の更新 | `manifest.dsl.effect_mismatch` / `manifest.dsl.category_mismatch`を解消してから公開する |
| capability / stage | runtime契約によるprofile登録と互換判定 | 非互換なら`dsl.compatibility.failed`を生成し、CLI / LSPは実行前に失敗とする |
| execution plan / resource limit | 検証結果をactor / VMを含むDSL実行へ反映する | `ExecutionPlan`不整合を`async.plan.invalid`で返し、DSL / graphのissueへ接続する |

各行は上の個別規則に対応する。descriptorの同期、互換判定、実行ownerへのplan・上限の反映は、それぞれの証拠を確認する。

診断codeの正準名と発生段階、`analyze_dsl_compatibility`相当の公開経路、`with_execution_plan`と関連するstream操作の適用関係、CLI / LSPの実行前拒否と実際のDSL実行への反映は実行台帳F337で照合する。

### 14.8 利用面の固定方針

埋め込みDSLを利用する入口と、DSLを開発するための支援APIを分ける。旧利用面の移行先は、次の方針に従う。

- 旧 DSL 利用面は、主に `std.parse.embedded` へ移す。
- test 支援、LSP 支援、reference kit は別の移行先を明記し、単一入口のまま再現しない。
- 新規仕様・新規サンプルでは `std.parse.embedded` を利用面の正準入口とし、開発支援 API は `std.tools.*` を参照する。

| 調べたいこと | 参照先 | 参照先で扱う範囲 |
| --- | --- | --- |
| 埋め込みDSLの利用 | [本節の初期API範囲](#143-初期-api-範囲) | `std.parse.embedded`の利用面 |
| test / LSPによる開発支援 | [`std.tools.test`](../tools/reference.md#5-stdtoolstest)、[`std.tools.lsp`](../tools/reference.md#6-stdtoolslsp) | parserの検証、editor向け支援 |
| reference kitの例示 | [std.tools §7](../tools/reference.md#7-内部実装注記-reference-kit-の例示) | 内部実装・教育用サンプルとしての位置付け |

### 14.9 可観測性と監査の最小契約

この節では、DSL実行を追跡する共有名と相互参照の要求を定める。収集・表示の運用と区別して、次の4項を読む。

- DSL オーケストレーションの可観測性は、本節では名前空間と最小 metadata だけを固定し、具体的な監視ベースラインやダッシュボード運用は guides / tooling に委ねる。
- `execution_graph.id`, `execution_graph.node`, `execution_graph.capabilities`, `execution_graph.resources`, `execution_graph.edges` は DSL 実行を監査・診断・メトリクスで横断する共有キーである。
- `AuditReference.audit_id` と `AuditReference.events` により、DSL 実行中の診断と監査イベントを相互参照できなければならない。
- `dsl.latency`, `dsl.throughput`, `dsl.error_rate`, `dsl.in_flight` は graph 実行可観測性の最小メトリクス名として予約し、しきい値や収集周期はガイド側で定義する。

**契約と運用の読み分け。** 共有キーは、監査・診断・メトリクスを横断して情報を関連付ける名前である。`AuditReference`の2つの項目は診断と監査イベントの相互参照を要求し、4つのメトリクス名はgraph実行の可観測性のために予約する。

診断の内容モデルは[std.errors §8](../errors/reference.md#8-stderrorsdiagnostic)、監査の内容モデルと相関IDは[std.system §6](../system/reference.md#6-stdsystemaudit-auditenvelope)を参照する。data / order edgeを持つ実行依存グラフの機械可読形状は[`execution-graph.schema.json`](../../../compiler/execution/schemas/execution-graph.schema.json)を参照する。

具体的な監視方法は[DSLパフォーマンスプレイブック](../../../docs/guides/dsl/dsl-performance-playbook.md#2-モニタリングとアラート)を参照する。同ガイドの表にある数値はしきい値の例であり、本節で固定する既定値ではない。

共有キーのpayloadと実行グラフへの写像、`AuditReference`の型・生成・保持方法、メトリクスの発行とconsumerへの接続は実行台帳F338で照合する。

## 15. `std.parse.recovery`

回復解析（recovery）は、入力の誤りを診断として残しながら、同期点や補完値を用いて解析を続けるための仕組みである。本節では、回復操作、回復を制御する設定、回復結果に残す診断情報を扱う。

| 調べたいこと | 参照先 | 扱う内容 |
| --- | --- | --- |
| 他モジュールとの責務分担 | [§15.2](#152-位置付け) | 回復の意味論、診断モデル、表示・監査の境界 |
| 操作と設定項目 | [§15.3](#153-初期-api-範囲) | 回復parserの構築、同期点・上限、警告集約・失敗位置 |
| 結果と安全条件 | [§15.4](#154-構造化診断契約) | 診断envelope、回復strategy、進捗・上限・所有権 |
| 旧仕様からの移行 | [§15.5](#155-設計補足) | error / recovery / diagnostic integrationの移行先 |

### 15.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `effect {diagnostic}`, `effect {trace}`, `effect {audit}` |
| 契約参照モジュール | `std.parse`, `std.errors.diagnostic`, `std.system.diagnostics`, `std.system.audit` |
| 相互参照 | [`std.parse`](reference.md), [`std.system`](../system/reference.md) |

### 15.2 位置付け

回復する条件と結果は本節で定め、完成した診断の内容モデル、出力、監査の共通規約は、それぞれの正本へ接続する。

- `std.parse.recovery` は `recover`、同期点、回復糖衣、FixIt、recover metadata の正本である。
- IDE / LSP と build / CI で mode を切り替える契約を扱う。
- 回復解析の意味論は本節に残し、診断モデルの最終正本は `std.errors.diagnostic` を参照する。
- transport / render は `std.system.diagnostics`、監査 event / metadata naming は `std.system.audit` を参照する。

診断の内容モデルは[std.errors §8](../errors/reference.md#8-stderrorsdiagnostic)、CLI / LSPへの出力は[std.system §4](../system/reference.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)、監査の内容モデルと命名は[std.system §6](../system/reference.md#6-stdsystemaudit-auditenvelope)を参照する。IDE / LSPとbuild / CIでのmode切替は、これらの出力先の違いと区別して読む。

### 15.3 初期 API 範囲

この一覧は、parserを組み立てる操作と、回復を制御・観測する項目を含む。役割ごとに分けて示す。

**回復parserを組み立てる操作。** 署名中の`T`は、入力parserの結果、`fallback`、生成parserの結果に共通する値型である。各strategyの動作、同期parserの空成功や上限超過の扱い、生成値の所有権は[§15.4](#154-構造化診断契約)で定める。

- `recover`
- `recover_with_insert<T>(parser: Parser<T>, until: Parser<()>, token: string, fallback: T) -> Parser<T>`
- `recovery.recover_missing<T>(parser: Parser<T>, until: Parser<()>, token: string, fallback: T) -> Parser<T>`
- `recovery.panic_until<T>(parser: Parser<T>, until: Parser<()>, fallback: T) -> Parser<T>`
- `recovery.panic_block<T>(parser: Parser<T>, open: Parser<()>, close: Parser<()>, fallback: T) -> Parser<T>`
- `recovery.sync_to(sync: Parser<()>) -> Parser<()>`

**同期点と上限。**

- `sync_tokens`, `max_diagnostics`, `max_resync_bytes`, `max_recoveries`

一括解析では `run_config.with_recovery` に渡した `RecoveryProfile` が回復の有無を決める。設定を省略した場合と `recovery_mode.fail_fast()` を指定した場合は、文法に回復操作が含まれていても元の失敗を返す。`recovery_mode.collect()` を指定すると設定上限内で回復を試み、診断を保持する。繰り返し設定した場合は最後のプロファイルを使う。 [公開回帰例](../../../tests/examples/runtime_smoke/authoring-parse-portable-test-twenty-eighth-smoke.reml)

**警告集約と失敗位置。**

- `merge_warnings`
- `farthest_error_offset`

共通設定と`merge_warnings`は[§7](#7-実行設定)、同期tokenを追加する`RecoveryProfile`の更新は[§8.1.9](#819-profile更新再帰有界反復rulenfc-api)を参照する。上の項目名の列挙を、公開recordのfield一覧やgetterの署名として扱わない。

一覧の各名の公開形状・設定経路、mode切替と回復parserへの反映、失敗位置・警告集約と診断出力の対応は実行台帳F339で照合する。

### 15.4 構造化診断契約

この節では、実行結果に保持する診断情報、失敗診断の統合、回復の安全条件、出力への写像を順に定める。結果envelopeのversionと、parser plan自体のformat versionや公開`Diagnostic`のrecordは分けて扱う。

**結果envelopeと診断情報。**

parser planの結果envelopeはversion 2とし、診断ごとに次を保持する。

- stable code、`error | warning | info` severity、`lexical | syntactic | resource | contract | callback` cause
- input上のprimary byte spanと、grammar source等を指すsource identity付きsecondary span
- unexpected、順序を正規化したexpected set、外側から内側のcontext stack
- `default | insert | delete | skip` recovery actionと、inserted/deleted/skipped範囲
- notesと、適用範囲・replacement・machine-applicable可否を持つfix

**失敗診断の統合と上限。**

`or` と `choice` で試した候補がすべて再試行可能な失敗に終わった場合は、元の入力で最も先の失敗を報告する。同じ位置の期待項目は重複を除いて統合する。たとえば `a` を読んでから後続の `b` と `c` を選ぶ文法に `ax` を渡すと、`x` の位置で `b` または `c` を期待したことを示す。消費または確定によって候補選択が打ち切られた場合は、その候補の診断を返す。`label` は期待集合を置換し、contextは失敗を包むたびに先頭へ追加する。

期待集合、context深度、診断数には実行上限を適用し、上限超過を表示文字列の切り詰めだけで隠さない。

**回復strategyと実行budget。**

回復strategyはskip-until、insert、delete、delimiter-aware scanを持つ。skip/deleteはcursorを必ず前進させ、insertは同一位置で一度だけ成功する明示actionとして扱う。delimiter-aware scanはnestingを追跡する。

一回のscan量、診断数、context深度をbudgetで制限し、超過時は`parse.resource.*`診断で停止する。

**操作ごとの回復と同期。**

`recover_with_insert`と`recovery.recover_missing`は同じinsert recovery意味論を持つ。

`recovery.panic_until`は同期点までskipし、`recovery.panic_block`はopen/closeのnestingを追跡して対応するcloseまでskipする。

`recovery.sync_to`は同期parserが成功した範囲を消費してUnitを返す。

同期parserの空成功、同期点未到達、EOF、scanまたはrecovery上限超過は成功へ読み替えずfail closeする。

**生成値の所有と借用。**

生成Parserはowned、入力parser、fallback、tokenはcall限定borrowとし、fallbackを結果へ採用する場合だけ結果graphへcloneする。

**入力種別をまたぐ診断と出力。**

lexer、text parser、token parserは同じ診断schemaを使い、token parserのprimary spanは元sourceのUTF-8 byte spanへ戻す。human rendererとJSONは同じ構造から生成し、文言変更はschema変更とみなさない。

`ParseResult.diagnostics`は複数件を順序どおり保持する。

位置の起点と単位は[§6.1](#61-generic-input-と-token-parser)、診断モデル・出力・監査の責務分担は[§15.2](#152-位置付け)も参照する。結果schemaと各出力の対応、上限超過の診断、回復の進捗・所有権、入力種別間の投影は実行台帳F340で照合する。

**Remlソースの構文検査と編集支援。**

`reml check --emit-diagnostics` は、元の入力を末尾まで解析でき、回復もエラーもなかった場合に成功する。警告だけの場合は既定で成功し、`--fail-on-warning` を指定した場合は失敗する。JSONの `summary.stats.parse_result.syntax_accepted` は構文の合否を表す。警告を失敗にするオプションと診断の表示フィルターは、この値に影響しない。

`--syntax-recovery collect` は既定の設定で、補完できる箇所の後も解析して診断を集める。`--syntax-recovery fail-fast` は最初のエラーで止める。診断にはそのエラーと、その位置までの警告・情報を含める。確かな修正があれば修正候補を含める。どちらの設定でも構文検査に同じ合否基準を使う。`--emit-tokens` は、その解析で得られたトークンを出力する。

`--syntax-max-diagnostics N` は一つのソースで保持する診断数の上限を設定し、警告や情報も数える。`--syntax-max-recoveries N` は適用できる構文回復の回数を制限する。どちらも0以上の整数を受け付ける。上限の範囲内で解析を終えられる場合に打ち切りは発生しない。次の診断や回復が上限を超える場合は検査を失敗とし、元の入力上の打ち切り位置、理由、それまでの診断と修正候補を返す。打ち切り理由の診断は件数に含めず、JSONの `summary.stats.parse_result.syntax_cutoff` にも理由と位置を保持する。

LSPでは `initializationOptions.reml.syntaxLimits` に `maxDiagnostics` と `maxRecoveries` を指定できる。上限は開いている文書ごとに適用し、文書版を更新するたびに新しい入力に対して判定する。打ち切った場合も、保持した診断の修正候補をその文書版に対して提示する。同じ位置に複数の区切りを補う場合は、まとめて適用できる一つの編集を提示する。

例えば閉じ丸括弧の欠落を補って後続の宣言を解析した場合、構文木の `inserted_delimiters` に補った文字と元の入力上の挿入位置を保持する。CLIとLSPは同じ診断コード、重大度、修正内容を共有する。挿入位置は元のUTF-8バイト位置で保持し、LSPで診断や編集を返す際にUTF-16座標へ変換する。利用者は現在の文書版に紐づいた修正候補を選んで適用できる。回復した構文木の取得とは独立に、構文検査は失敗する。

### 15.5 設計補足

旧parser章の内容は、回復解析・診断・出力・監査の責務に分けて参照する。移行後の正本は次のとおりである。

- 旧 parser 章の error / recovery / diagnostic integration を `std.parse.recovery` へ移す。
- diagnostics の最終公開面は `std.errors.diagnostic` と `std.system.diagnostics` を参照する。
- audit 相関や recovery event naming は `std.system.audit` と整合させる。

回復操作の範囲は[§15.3](#153-初期-api-範囲)、診断情報・進捗・上限・所有権は[§15.4](#154-構造化診断契約)を参照する。診断の内容、出力、監査それぞれの正本への導線は[§15.2](#152-位置付け)にまとめる。

## 16. `std.parse.op`

`std.parse.op`は、式parserの演算子優先順位と結合性、失敗を確定する境界を扱う。基本combinatorの規則を参照しながら、演算子parserの構築とその利用条件を読む。

| 調べたいこと | 参照先 | 扱う内容 |
| --- | --- | --- |
| モジュールの責務 | [§16.2](#162-位置付け) | 式parser・優先順位表と診断生成の分担 |
| builderの署名と利用条件 | [§16.3](#163-初期-api-範囲) | 正準`PrecedenceBuilder`と互換`OpBuilder` |
| recovery / CSTとの接点 | [§16.4](#164-設計補足) | 関連契約と旧token-table builderの扱い |
| 基本的なcommit境界 | [§8.1.2](#812-commit終端診断補助-api) | `cut` / `cut_here`などの基本操作 |

### 16.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {diagnostic}` |
| 契約参照モジュール | `std.parse`, `std.errors.diagnostic`, `std.system.diagnostics` |
| 相互参照 | [`std.parse`](reference.md), [`std.text`](../text/reference.md) |

### 16.2 位置付け

式parserの構築とoperator-level semanticsを本節で扱い、診断の提示・report生成は共通の診断契約へ接続する。

- `std.parse.op` は precedence builder、committed / cut、operator-level semantics の正本である。
- 一般利用者向けの基本 combinator からは切り離し、式 parser と演算子優先順位表に集中する。
- diagnostic integration は parse 章に残すが、report 生成そのものは `std.system.diagnostics` を参照する。

`PrecedenceBuilder`と互換`OpBuilder`の適用範囲・所有権・公開名は[§16.3](#163-初期-api-範囲)、消費とcommitの一般規則は[§8.2](#82-消費コミットの意味論)を参照する。診断の内容モデルは[std.errors §8](../errors/reference.md#8-stderrorsdiagnostic)、提示・transportは[std.system §2](../system/reference.md#2-stdsystemdiagnostics-diagnostic-ハイライト統合)を参照する。

### 16.3 初期 API 範囲

この節では、2種類のbuilderを扱う。入力の表現と利用目的を確認してから、署名、snapshot、所有権、失敗・互換性の条件を読む。

| builder | 入力の表現 | 利用目的 |
| --- | --- | --- |
| 正準`PrecedenceBuilder<A>` | 値に適用する関数を返すoperator parser | 式の評価値を組み立てる |
| 互換`OpBuilder` | priority・fixity・token列 | 旧token-table DSLを利用する |

```reml
fn precedence<A, C>(atom: Parser<A>, config: C) -> PrecedenceBuilder<A>

// 値を返す正準 builder。level は登録順に強い優先順位から弱い優先順位へ積む。
fn PrecedenceBuilder<A>.level(
  configure: OpLevel<A> -> OpLevel<A>,
) -> PrecedenceBuilder<A>
fn PrecedenceBuilder<A>.build() -> Parser<A>
fn OpLevel<A>.prefix(operator: Parser<A -> A>) -> OpLevel<A>
fn OpLevel<A>.postfix(operator: Parser<A -> A>) -> OpLevel<A>
fn OpLevel<A>.infixl(operator: Parser<(A, A) -> A>) -> OpLevel<A>
fn OpLevel<A>.infixr(operator: Parser<(A, A) -> A>) -> OpLevel<A>
fn OpLevel<A>.infixn(operator: Parser<(A, A) -> A>) -> OpLevel<A>
fn OpLevel<A>.ternary(operator: {
  head: Parser<()>,
  mid: Parser<()>,
  build: (A, A, A) -> A,
}) -> OpLevel<A>

// 旧 token-table DSL の互換 builder。
fn op_builder.new() -> OpBuilder
fn OpBuilder.level(priority: int, fixity: Fixity, tokens: List<string>) -> OpBuilder
fn OpBuilder.build<A>(atom: Parser<A>) -> Parser<A>
```

**正準builderの値とsnapshot。**

- `PrecedenceBuilder` は演算子パーサーが返す関数を評価値へ適用する。前置と後置の関数は引数を1個、中置の関数は引数を2個受け取る。`infixn` は同じ段の演算子の連鎖を拒否する。
- `level` は優先順位の高い段から登録する。後置 `!` を前置 `-` より高い段に置くと、`-a!` は `-(a!)` と解釈する。同じ段では前置をオペランドに近い順、続いて後置をオペランドに近い順に適用する。
- `recursive` のコールバック内で優先順位ビルダーを組み立て、原子のパーサーから括弧などの開始記号を消費した後で再帰先を呼べる。公開 MIR と LLVM AOT の文字列一括解析で、括弧と複数の演算子を組み合わせた式を解析できる。 [電卓の実行例](../../../docs/examples/parsing/calculator/main.reml)
- 左結合と右結合の演算子は、同じ段に登録して個別に使える。同じ式で連鎖すると、後続の演算子の位置に `parse.operator.associativity_conflict` を報告する。連鎖に非結合の演算子が含まれる場合は、後続の演算子の位置に `parse.operator.non_associative_chain` を報告する。どちらの診断にも括弧でグループ化する案内を付ける。
- 三項演算子は、開始記号 `head` を読んで対応する中間区切り `mid` を選ぶ。3項を読み取ると、左から順に `build` に渡す。`a?b:c?d:e` は `a?b:(c?d:e)` と解釈する。中間区切りが欠けたときは、期待した区切りと元の入力上の位置を診断に保持する。
- `PrecedenceBuilder<A>`はfield非公開のimmutable persistent builderである。`level`はreceiverをcall中だけ借用して新しいsnapshotを返し、`build`もreceiverを消費せず独立した`Parser<A>`を返す。同じbuilderから複数のlevel分岐と複数のparser構築ができる。
- builderは共有所有され、copyはretain、最後のownerのscope退出でreleaseされる。各snapshotはoperand parserと登録済みoperator parserを共有所有する。`configure` callbackは`level`呼出し中だけ借用し、builder内へcallback自体を保存しない。生成済みparserはbuilderを解放した後も有効である。

**非公開表現・設定・失敗。**

- field、内部Arc/native handle layout、cacheは非公開であり、明示`close`は不要である。型不一致はfrontendで拒否する。native carrierはlive handle registryで検証し、foreign/stale pointerをArc復元前に拒否する。config shape、level上限、値レベルのchecked failureは`P50-parse-portable-std-test-only-013`で確定する。

**互換builderの入力と移行。**

- `OpBuilder` の fixity は `prefix`, `postfix`, `infix_left`, `infix_right`, `infix_nonassoc`, `ternary` である。
- `OpBuilder`はopaque immutable persistent snapshotである。`level`は入力builderをborrowして独立snapshotを返し、検証失敗時も元snapshotを変更しない。mutable builderはprovider内部実装に限定する。
- `RunConfig.extensions["parse"].operator_table` は互換入力として保持するが、builder の正準意味論を置換しない。
- 互換builderのconstructor呼出しは`op_builder.new`を正準名とし、`OpBuilder.new`はM0互換aliasとしてM4 major reviewまで同じschemeへforwardする。型名`OpBuilder`自体はこの名称移行の対象ではない。

configのschemaとsnapshot・live handleに関する既決条件は[P50-013の判断](decisions/p50-parse-portable-std-test-only-013-architecture-decision.md)を読み合わせる。公開型・メソッドの解決、config/level上限/checked failureの適用、callbackと生成値の所有、互換名と各engineの対応は実行台帳F341で照合する。

### 16.4 設計補足

旧token-table builderを互換経路として残し、消費・commit、診断、CST、回復解析との接続をそれぞれの正本へ対応付ける。

- 旧 parser 章の token-table builder は `OpBuilder` 互換経路として `std.parse.op` に保持する。
- committed / cut / expected set の説明は `std.errors.diagnostic` と整合させる。
- CST や recovery との接点は `std.parse.cst` と `std.parse.recovery` を参照する。

builderの条件は[§16.3](#163-初期-api-範囲)、消費とcommitの一般規則は[§8.2](#82-消費コミットの意味論)、回復と構造化診断は[§15.4](#154-構造化診断契約)を参照する。CSTとの接点は、続く[§17](#17-stdparsecst)で扱う。

## 17. `std.parse.cst`

CSTは、tokenやtriviaを含む具体構文の情報を扱う。ASTとの対応を付け、入力を失わずに扱うための契約を本節にまとめる。

| 調べたいこと | 参照先 | 扱う内容 |
| --- | --- | --- |
| 型と解析入口 | [§17.3](#173-初期-api-範囲) | node・trivia・ASTとの組、CSTを得るrunner |
| 保持内容・表現・提供範囲 | [§17.4](#174-設計補足) | lossless sourceと所有、内部incremental設計と公開面の境界 |
| 埋め込みDSLとの接続 | [§14.4](#144-設計補足) | embedded側のsnapshotとCST正本の分担 |
| CSTからの整形・表示 | [std.text §12.5](../text/reference.md#125-cst-printer) | CSTを`Doc`へ変換するprinter |

### 17.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {diagnostic}`, `effect {trace}` |
| 契約参照モジュール | `std.parse`, `std.text.pretty`, `std.errors.diagnostic` |
| 相互参照 | [`std.parse`](reference.md), [`std.text`](../text/reference.md), [`std.system`](../system/reference.md) |

### 17.2 位置付け

構文情報を保持するCSTの契約と、CSTを利用して整形・表示する側の契約を分ける。埋め込みDSLもCSTの利用者として読む。

- `std.parse.cst` は CST node、trivia、lossless parse、AST linking 規約の正本である。
- 埋め込み DSL でも CST を利用できるが、CST 自体は embedded 専用機能ではないため独立責務として扱う。
- formatter、doc 抽出、incremental rebuild、syntax highlight のような利用者は本節を参照する。
- pretty printer への変換は `std.text.pretty` を参照する。

公開表現と内部実装の境界、incrementalな利用の提供範囲は[§17.4](#174-設計補足)を参照する。診断の内容・出力・監査の正本は[§15.2](#152-位置付け)から辿れる。

### 17.3 初期 API 範囲

CSTとtriviaの型、ASTとCSTを対応付ける結果、解析入口の順に示す。

**CSTとtriviaの型。**

- `CstNode`, `CstChild`
- `Trivia`, `TriviaKind`

**runnerが生成する結果。**

- `CstOutput<T> = { ast: T, cst: CstNode }`。fieldはreadonlyであり、`ast`と`cst`は通常のReml record所有権に従う。整合した組は`run_with_cst`系だけが生成し、利用者によるrecord literal構築は許可しない。

**解析入口。**

- `run_with_cst`, `run_with_cst_shared`

| 入口 | 入力 | 返値 |
| --- | --- | --- |
| `run_with_cst` | `Parser<T>`、`string`、`RunConfig` | `ParseResult<CstOutput<T>>` |
| `run_with_cst_shared` | `Parser<T>`、`string`、`RunConfig` | `ParseResult<CstOutput<T>>` |

2つは別の正準入口であり、いずれも公開入力型は`string`である。parser・入力・configは呼出し中だけborrowし、lossless sourceを含むownedな結果を返す。外側の結果を解放した後も、取り出して保持したASTや`CstNode`のownerは生存する。これらの借用・所有と入口のidentityは[P50-005の判断](decisions/p50-parse-portable-std-test-only-005-architecture-decision.md)を読み合わせる。

CSTの保持levelとopaque表現は[§17.4](#174-設計補足)、`Doc`への変換は[std.text §12.5](../text/reference.md#125-cst-printer)を参照する。公開型の登録・生成制限、runnerの結果と保持内容、pretty consumerへの接続、所有権と各engineの対応は実行台帳F342で照合する。

### 17.4 設計補足

公開CSTの保持・所有、treeの内部設計、LSPへの接続を分けて読む。ここでいうgreen treeは構文要素を保持するimmutableなtree、red facadeはgenerationと出現位置を使ってそのtreeを参照する内部の窓口である。

| 対象 | この節で確認する内容 | 公開面との関係 |
| --- | --- | --- |
| 公開CST | sourceの保持、opaqueな所有値、runnerと解放 | 公開型と生成制限は[§17.3](#173-初期-api-範囲)も参照する |
| green / redの内部設計 | kind・identity、資源上限、edit、世代を揃えたpublish | 内部のtree表現・更新手順であり、任意parser planの公開incremental APIを定めない |
| frontend LSP | 明示opt-in、range変換、cache無効化、診断の取得元 | experimentalな接続。公開availabilityとの境界は末尾で確認する |

**章の移管と責務。** CSTの構造を保持する責務と、埋め込み利用・診断表示の責務を分ける。

- 旧 parser 章の `CST と Trivia` 節を `std.parse.cst` へ移す。
- 埋め込み DSL 側が必要とする CST 境界契約は本章の `std.parse.embedded` 節から参照する形に整理する。
- diagnostics の表示や transport は `std.system.diagnostics` 側へ委譲する。

埋め込み側とのCST正本の分担は[§14.4](#144-設計補足)、診断内容と表示・transportの分担は[§15.2](#152-位置付け)を参照する。

**公開CSTの保持と所有。** 次の保持・解放の契約は公開`CstNode`とCST runnerについて定める。

- 公開`CstNode`はimmutableかつopaqueな所有値とする。現行v1はlossless source内容をroot単位で所有し、Remlの参照カウントで共有する。versioned immutable green tree、generation、red facadeはincremental CST昇格時の内部設計であり、現行の公開表現契約には含めない。token textはsource byte spanまたはowned synthetic textであり、trivia、error、missing、syntheticを独立に表現する。
- CST実行routeは保持levelを明示しなければならない。`run_with_cst`と`run_with_cst_shared`はいずれも`owned-arc-source-lossless`で、入力をbyte-for-byte再現できるsource内容をCstNode lifetimeまで保持する。`CstOutput`をdropした後も、取り出して保持した`cst`は`std.text.pretty.cst_doc`へ渡せる。
- native `CstNode` carrierはRemlのforeign-owner ARCとし、通常のretain / last-owner releaseで自動解放する。旧tooling向けの`reml_parse_green_cst_release_v1`はpayloadだけを冪等に無効化し、double releaseをfalseでfail-closedにする。整数IDとprocess-global registryは公開ABIにも実装にも用いない。

sourceからCSTを得る入口は[§17.3](#173-初期-api-範囲)、保持したCSTを`Doc`へ変換する入口は[std.text §12.5](../text/reference.md#125-cst-printer)を参照する。

**treeの構築・identity・資源上限。** 構文要素の同定、sourceの再現、構築時の停止条件をまとめる。

- stable kind IDは予約kindとnamespace/nameから決定するnamed kindに分ける。node identityはformat、kind、span、flags、子identity/tokenから決定し、pointerや構築順を含めない。
- parser/lexer event streamからtreeを構築し、semantic AST actionをgreen builderへ渡さない。formatterはsource tokenだけを順にrenderし、synthetic recovery tokenを元sourceへ混入させない。
- node数、tree depth、synthetic byte数に上限を持ち、超過時は`parse.green.*`resource診断で停止する。

**内部の差分更新と世代の公開。** edit後のtreeだけでなく、診断とconsumer cacheも同じgenerationとして扱う。

- read-only red facadeはtree generationとoccurrence path、parent / child / sibling traversal、stale generation拒否を持つ。canonical UTF-8 byte editはrange / resource validation、非変更failure、classified fallbackを持ち、full reparseをcorrectness oracleとする。
- tree、diagnostic sidecar、semantic-token / formatter cacheは同一generationへ原子的にpublishする。changed rootのdiagnosticを再生成し、prefixを保持、suffixのprimary / secondary / recovery action / fix spanを移動する。局所性やshift safetyを証明できないcacheはinvalidatedにする。

次の性能数値は、2026-08-30の`lossless-lines-v1`に対する内部gateの測定記録である。5,000行の代表sourceを用いた5 process ×500 editと、別processの1,000行・10,000 editを対象とし、任意parser planや全入力の性能保証を表す数値ではない。

- additive relative Green v2はtext length / source content identity、red prefix-sum range、挿入・削除後のsuffix Arc reuseを実装する。line-local editは5 process ×500 editでadoption 100%、p95 / p99がfull parse比0.444839 / 0.468315、別10,000 editでRSS 16,891,904 bytesの内部gateを通過した。Green v1は互換維持する。

測定条件と採用runはPH4 S4.12〜S4.13の記録を参照する。同記録に残る診断・cacheの「未接続」はS4.13時点の状態であり、後続段階の統合・LSP接続を含む判定は[PH4完了判定](decisions/PH4-incremental-cst-red-facade.md)で確認する。Green v1の互換維持と、内部基盤のpassを公開APIの昇格へ読み替えない。

**experimental LSPと公開availability。** LSPのopt-in接続と、公開`std.parse.cst`の利用可能範囲を区別する。

- LSPの `didChange` は、開いている文書の版より新しい通知を適用する。同じ版や古い版の通知を受け取った場合は、現在の文書・構文木・診断を保持する。
- frontend LSPは`initializationOptions.reml.incrementalCst: true`の明示指定時だけrelative line sessionを`didChange`へ接続する。UTF-16 rangeはvalidated byte editへ変換し、semantic token / document formatter cacheはgeneration単位で無効化する。parser diagnosticは現段階では毎回full parser oracleからpublishする。無指定時は従来経路である。
- このLSP接続はexperimentalであり、公開`std.parse.cst` incremental APIではない。general parser planの局所root認定と公開ABIが未昇格なので、現行`std.parse` availabilityは`full-reparse-only`を維持する。

公開型・生成制限・source保持・prettyと所有権の照合残件は実行台帳F342で追跡する。

## 18. `reml-official-parse` tooling package

このpackageは、文書の解析結果とCST・source map・diagnosticsをsnapshotとして扱うための公開面である。[§17のCST](#17-stdparsecst)との違いは、独立packageとしての有効化条件と、document versionに結び付いたsnapshot・更新APIを持つ点にある。

| 読む順 | 確認する内容 | 対応する節 |
| --- | --- | --- |
| 1 | packageの所有者、有効化条件、既存型の再利用 | [§18.1](#181-所有権と有効化) |
| 2 | 公開型、解析・更新・accessorの5署名、失敗の返し方 | [§18.2](#182-公開型と署名) |
| 3 | immutable snapshot、旧textに対するbyte edit、成功時のversion更新 | [§18.3](#183-snapshotとincremental-edit) |
| 4 | descriptorと返却値の所有、targetごとの証拠の範囲 | [§18.4](#184-abiとtarget境界) |

### 18.1 所有権と有効化

**packageと有効化。** 公開名前空間、配布package、coreへの非混入を確認する。

`official.parse.tooling` は独立semverを持つ `reml-official-parse@0.1.x` packageである。解決済みartifactのidentityとABIをfrontendが検証した場合に6個の操作を登録する。未解決時に公式パッケージを参照すると名前解決に失敗する。

**既存型とAPIのidentity。** packageが追加する型と、既存定義を再利用する型を区別する。

`Parser<T>`は本章の`std.parse.Parser<T>`、`Diagnostic`は`std.errors.Diagnostic`のidentityを再利用する。packageは同名型をshadowしない。`std.tools.lsp.diagnostic`はLSP用constructorであり、tooling parse結果から診断一覧を読むAPIとは別identityである。

### 18.2 公開型と署名

```reml
type SourceDocument = { source_id: string, version: int, text: string }
type ToolingParseOptions = {
  max_bytes: int,
  max_nodes: int,
  max_diagnostics: int,
  preserve_trivia: bool,
}
type TextChange = {
  expected_version: int,
  start_byte: int,
  end_byte: int,
  replacement: string,
}
opaque type ToolingParse<T>
opaque type ConcreteSyntaxTree
opaque type SourceMap
type ToolingError = InvalidDocument | InvalidChangeSet | StaleSnapshot
  | LimitExceeded | ParserFailure | DescriptorMismatch

fn tooling.parse_document<T>(
  parser: &Parser<T>,
  document: SourceDocument,
  options: ToolingParseOptions,
) -> Result<ToolingParse<T>, ToolingError>
fn tooling.update<T>(
  previous: &ToolingParse<T>,
  changes: List<TextChange>,
) -> Result<ToolingParse<T>, ToolingError>
fn tooling.concrete_tree<T>(result: &ToolingParse<T>) -> ConcreteSyntaxTree
fn tooling.source_map<T>(result: &ToolingParse<T>) -> SourceMap
fn tooling.diagnostics<T>(result: &ToolingParse<T>) -> List<Diagnostic>
fn tooling.encode_publish_diagnostics<T>(
  snapshot: &ToolingParse<T>,
  additional: List<LspDiagnostic>,
  related_documents: List<SourceDocument>,
) -> Result<string, ToolingError>
```

旧draftの`parse_document` / `update`が返していた裸の`ToolingParse<T>`は、limit、stale version、invalid rangeを表現できないため正準署名ではない。accessorはsnapshotをborrowし、独立したowned結果を返す。

操作は次の2群に分かれる。ここにある宣言はAPIの形を示す断片であり、単独で実行するプログラムではない。

| 操作 | 返すもの | 失敗・所有の読み方 |
| --- | --- | --- |
| `parse_document` / `update` | `Result<ToolingParse<T>, ToolingError>` | 失敗を`ToolingError`で表し、成功時にsnapshotを得る |
| `concrete_tree` / `source_map` / `diagnostics` | CST / source map / 診断一覧 | snapshotをborrowし、それぞれ独立したowned結果を返す |
| `encode_publish_diagnostics` | 版付きLSP診断通知のJSON | スナップショットの診断をUTF-16の位置へ変換し、同じ文書版の追加診断と合わせる |

snapshotの不変性と更新条件は[§18.3](#183-snapshotとincremental-edit)、native返却値の解放は[§18.4](#184-abiとtarget境界)を参照する。

### 18.3 Snapshotとincremental edit

**snapshotとversion。**

`ToolingParse<T>`はsource identity、document version、parser result witness、CST、source map、diagnostics、作成時limitを一体で保持するimmutable snapshotである。空でないupdateの成功時だけversionを1進め、旧snapshotは成功・失敗のどちらでも変更しない。

`parse_document` は渡されたパーサーで文書の末尾まで解析する。スナップショットはそのパーサーを共有所有し、`update` でも同じパーサーを使う。パーサー自身が指定した構文回復に成功した場合は、回復時の診断をスナップショットに保持する。文書を解析できない場合は `ParserFailure`、設定した上限を超えた場合は `LimitExceeded` を返す。

**change集合の検査とsuccessorの公開。**

全`TextChange`は旧snapshotと同じ`expected_version`を持ち、`start_byte`順、非重複、旧text範囲内、UTF-8 scalar境界でなければならない。rangeは途中の編集結果ではなくすべて旧textに対して解釈する。新textを構築した後にbyte/node/diagnostic limitとparseを再検証し、全条件を満たした場合だけsuccessorを公開する。

**診断の順序と世代の一致。**

diagnosticsはsource順、同一位置ではstable code順とし、`max_diagnostics`を超えない。CST、source map、diagnosticsは同一document versionへ束縛し、世代の異なるcacheを混在させない。

`diagnostics` が返す `Diagnostic` では、`primary` が元のUTF-8バイト範囲を示し、`extensions["parse.document"]` にスナップショットの `source_id` と `version` を保持する。LSP通知を構築する規則は[std.tools §6.1](../tools/reference.md#61-officialparsetoolingdiagnostics-への製品境界)に従う。

処理の順序は、旧snapshotに対する全changeの検査、新textの構築、limitとparseの再検証、successorの公開である。複数changeのrangeを、先に適用したchangeで変化した位置へ読み替えない。このdocument versionに束縛された公開snapshotと、[§17.4](#174-設計補足)の内部green/red・experimental LSPのgenerationを混同しない。

### 18.4 ABIとtarget境界

**descriptorと返却値の所有。**

ABI variantは `reml-official-parse-0.1-v1` である。6個の操作はいずれも論理引数の後に借用した `reml_official_parse_descriptor_bundle_v1` を受け、artifact checksum、ABI version、descriptor size、snapshot witnessを入力観測前に検証する。opaque返却値は `reml_official_parse_value_release_v1` で共有所有権を解放する。

**targetと証拠の範囲。**

Darwin arm64は独立C consumerによるstaticlib link/runを正の証拠とする。Wasm/WASIは互換package providerがない間unsupportedとしてfail-closeし、macOS証拠をLinux、Windows、JIT、interpreterへ外挿しない。in-process実装はABI conformance providerであり、compiler内部parserが配布package providerであることを意味しない。

frontendで公開名を登録する条件は[§18.1](#181-所有権と有効化)、native呼出しでdescriptorを検証する条件は本節で確認する。packageの有効化と、各呼出しの入力観測前のABI検証を別々に満たす必要がある。

package・identity・snapshotとABIの既決事項は[P50 official parseの設計判断](decisions/p50-parse-official-package-multi-layer-gap-001-architecture-decision.md)を読み合わせる。公開型の整数表記とcatalog、artifact有効化からnative descriptorまでの検査、providerの解析・診断・ownerと各targetの対応は実行台帳F343で照合する。

<a name="4-互換注記"></a>

## 互換と移行

旧`2-5-core-parser.md`のパーサー型、入力、span、実行設定、基本combinatorは、本章の`std.parse`基礎面へ引き継いでいる。旧advanced節の内容も、本章後半の`std.parse.*`各節から読む。これらは文書構成の移行履歴である。

lexer境界の`lexeme` / `symbol` / `with_space` / `space_id`は、基礎面で扱う機能として残す。各表記と公開入口・sugarの対応は§3とF309を参照する。embedded DSLの通常利用は`std.parse.embedded`、derive / test / LSPの支援は`std.tools.syntax` / `std.tools.test` / `std.tools.lsp`が担当する。

旧`Core.Parser`から`Core.Parse`へのalias案内は、旧APIの移行時点の説明として読む。5.0.0での旧API互換終了に従い、現在の公開入口は`std.parse`である。現行`std.parse`内の名前互換は§8.3.1で別に定める。
