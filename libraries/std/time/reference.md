# `std.time`

`std.time`は、時刻・期間・タイムゾーンと、待機やタイマーを実行系へ接続するための標準面である。本章は、時間型の意味と基本操作を定め、時計の差し替え・非同期実行・診断をそれぞれの正本へ接続する。

時刻・期間の型は[§5](#5-時刻期間型)、フォーマットとタイムゾーンは[§6](#6-フォーマットとタイムゾーン)、時計の提供元と補助APIは[§7](#7-clockprovider-と補助-api)を参照する。関心別の読み順は[§2](#2-本章の読み方)で案内する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {time}`, `effect {unicode}`, `effect {audit}` |
| 正準名 | `std.time` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.concurrency`, `std.math` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.math`](../math/reference.md), [`std.os`](../os/reference.md), [`std.concurrency`](../concurrency/reference.md) |

効果タグは、本章で扱う操作の分類を示す。個々のAPIやeffect operationの効果・利用条件は、それぞれの宣言と説明で確認する。正式仕様という文書の位置付けと、target・engineごとの実装・検証状況は分けて読む。

## 1. 位置付け

本章は`std.time`の正本章であり、instant、duration、deadline、format、zoneを扱う入口である。時間型そのものの意味と計算規約は本章を含むtime系列に残し、時計の導入や実行制御と区別する。

| 確認する契約 | 正本・参照先 |
| --- | --- |
| 時間型、時刻・期間の計算、format / zone | 本章。型と操作は§5、フォーマットとタイムゾーンは§6で定める |
| 診断の基本モデル | [`std.errors`](../errors/reference.md)の`std.errors.diagnostic` |
| 診断のreport / transport | [診断の出力](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| `ClockProvider`の実行環境への導入、capability gate、仮想時間の注入 | 能力の検査。[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md) §28のTime provider注入と、本章§7を読み合わせる |
| profile、時計のmetricsなどの観測 | 計測の読み取り。[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md) §29と本章§7.1を参照する |
| timeout、sleep、task scope、schedulerとの統合 | [`std.concurrency`](../concurrency/reference.md)の`std.concurrency.*`。時間型の意味を前提に、実行制御を接続する |

**official packageとの境界:** RFC 3339やtimezone databaseを使う`official.time.civil`の契約は、[Official Time Package](../../plugins/time/reference.md)で定める。`reml-official-time`は独立したSemVer packageであり、解決済みpackage artifactを必要とする。coreの`std.time`へ登録するAPI群ではない。`std.time`の基本契約を読むことと、official packageの型・API・利用条件を確認することを分ける。

## 2. 本章の読み方

初めて読む場合は、`Timestamp`・`Duration`などの型とclock domainを確認してから、必要な操作へ進む。規則を参照する場合は、次の表から対象の節を選べる。

| 確認したいこと | 読む場所 |
| --- | --- |
| 時刻・期間の型、所有権、clock domain | [§5](#5-時刻期間型)・[§5.1](#51-所有権とclock-domain) |
| 時間の加算・比較、duration、deadline | [§5.1.2](#512-arithmetic-と-deadline)。deadlineの実行制御は[`std.concurrency`](../concurrency/reference.md)も参照する |
| 壁時計・単調時計の取得と効果 | [時計取得の通常公開境界](#511-時計取得の通常公開境界) |
| sleep、test clock | [待機とテスト用時計](#513-clocksleep-と-test-clock) |
| source-levelの`Time` effect | [§5.2](#52-time-効果-surface) |
| 時間操作の失敗と診断への接続 | [§5.3 `TimeError`](#53-timeerror)と、§1で示した診断の正本 |
| 時刻のformat / parse、timezoneの解決・変換 | [§6](#6-フォーマットとタイムゾーン)。time系列内の読み分けは[§6.1](#61-sibling-章への読み分け) |
| 時計の差し替え、仮想時間、profile・metricsの観測 | [§7](#7-clockprovider-と補助-api)・[§7.1](#71-runtime--inspect--concurrency-の境界)と、[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md)のruntime / inspect |

`std.time.*`をmodule APIとして呼ぶ場合と、`perform Time.*`でeffect operationを呼ぶ場合は、名前解決の入口が異なる。同じ時間操作に接続していても、両者を同じ公開名やaliasとして読み替えない。effect operationとその互換表記は§5.2、module APIの正準pathは§6で確認する。

runtime注入や仮想時間は、本章の型意味論を前提として能力の検査へ接続する。非同期timeoutやschedulerとの連携は`std.concurrency.*`の正本を読み、本章では時間契約との接続を確認する。

## 3. 初期 API 範囲

初期範囲として挙げた型と操作を、次のように整理する。後続の追加を含む型・署名・利用条件は、§5以降で確認する。

| まとまり | 初期範囲の名前 |
| --- | --- |
| 時間型 | `Timestamp`, `Duration` |
| 時刻取得・期間計算・待機 | `now`, `instant_now`, `duration_between`, `add_duration`, `sleep` |
| フォーマット | `format`, `parse` |
| タイムゾーン | `local`, `timezone`, `convert_timezone` |

time系列の見取り図には、`std.time.instant` / `std.time.date` / `std.time.duration` / `std.time.deadline` / `std.time.format` / `std.time.zone`という区分がある。関連する定義への読み分けは§2と§6.1を参照する。この区分名や初期API一覧だけを、現在のimport元・呼出し名・実装済み一覧としては扱わない。公開入口との対応が未確認の名前はF249で照合する。

## 5. 時刻・期間型

時刻を表す型と、期間を表す型を区別する。以下は型とAPIの宣言断片である。`Duration`のfield宣言は、利用者がrecord literalで構築できることを意味しない。

```reml
pub opaque type Timestamp

pub opaque type Instant

pub type Duration = {
  seconds: int,
  nanos: int,
}

fn now() -> Result<Timestamp, TimeError> !{time}
fn instant_now() -> Result<Instant, TimeError> !{time}
fn duration_between(start: Timestamp, end: Timestamp) -> Result<Duration, TimeError>
fn add_duration(ts: Timestamp, delta: Duration) -> Timestamp
fn sleep(duration: Duration, cancellation: std.concurrency.Cancellation) -> Result<(), std.concurrency.AsyncError> !{time, io.async}
```

| 型 | 意味と構築の規則 |
| --- | --- |
| `Timestamp` | UNIX epochを基準とする壁時計の時刻を保持する不透明値。日時の書式化やタイムゾーン変換に使う |
| `Instant` | `std.time`が所有する、monotonicな時刻点の不透明型。wall-clockの`Timestamp`とは別の型として扱う。詳細は§5.1.2 |
| `Duration` | 生成操作だけが構築するnominal readonly record。`seconds` / `nanos`は読めるが、raw record literalによる構築とfield更新はできない |

`Duration`の生成操作は、時刻成分の正規化不変条件を保証する。`from_millis`や`duration_between`がその対象である。Rust内部の整数幅やmemory layoutは公開契約に含めない。async timeoutやtask scopeで共通の期間表現として使う場合も、期間の意味の正本は本章である。

**期間の生成と所有:**

| 正準入口 | 入力と結果 |
| --- | --- |
| `std.time.duration.from_seconds(value)` | 秒数からowned `Duration`を返す |
| `std.time.duration.from_millis(value)` | ミリ秒数からowned `Duration`を返す。負値も正規化する |
| `std.time.duration.from_micros(value)` | マイクロ秒数からowned `Duration`を返す。負値も正規化する |
| `std.time.duration.from_nanos(value)` | ナノ秒数からowned `Duration`を返す。負値も正規化する |

4つの操作は、すべてのi64入力を表現できる。失敗しないので`Result`を使わない。たとえば`from_millis(-1)`の結果は、`seconds = -1`、`nanos = 999000000`である。copyは同じownerを保持し、最後のdropで成分を解放する。

公開MIRとmacOS arm64のLLVM AOTで、負値の正規化、i64の両端と、補助関数から返した値の両fieldを確認した。MIRのタイマーは、待機に使える非負の期間をナノ秒精度で比較する。 C63の修正と境界値の実測

**公開入口の照合:** 両方の時計取得に必要な`time`効果は§5.1.1、`sleep`の署名は§5.1.3とP50の既決に対応する。`duration_between` / `add_duration`の宣言と、現在の公開Remlからの呼出しの対応はF249で追補する。Rustの同名補助関数が存在することだけでは、module APIの登録や全engineでの実行を保証しない。

### 5.1 所有権とclock domain

`now`と`instant_now`は引数を持たず、独立したowned `Result`を返す。

| 対象 | 所有・解放の規則 |
| --- | --- |
| `Ok`に入る`Timestamp`または`Instant` | 正規化済み成分を持つ不変の所有値。最後の所有参照が破棄されたときに解放する |
| copy | 同じownerをretainする。明示的なcloseはない |
| 時計取得の失敗 | owned `Err(TimeError)`を返す。epoch 0や別domainの値へ黙示fallbackしない |

**時計の基準と利用範囲:** clock domainは、時刻を解釈する基準を区別する。

| 操作・domain | 基準 |
| --- | --- |
| `now`のwall clock | UNIX epoch |
| `instant_now`のmonotonic clock | process/runtimeのprovider固有origin |
| virtual / manual provider | wallとmonotonicのoriginを独立して設定できる。片方をもう片方へ黙示変換しない |

`Timestamp`は日時の表示やタイムゾーン変換に使う。`Instant`は`elapsed`や単調時計上の比較に使う。`format`に`Instant`を渡すと型検査で拒否する。壁時計の補正は`elapsed`や単調時計に基づく期限に影響しない。

**公開情報と内部表現:** 両型の時刻成分と内部レイアウトは非公開とする。`Duration`の成分は§5の規則に従う。

native bridgeのerror payload表現も内部ABIである。公開`TimeError`は、P13の後続記録と§5.3の6 field・診断変換の契約に従って読む。旧「P13で収束する」という予定を、現在も公開契約が未確定であるという説明に用いない。

#### 5.1.1 時計取得の通常公開境界

<a id="511-monotonic_nowの通常公開境界"></a>

正準入口は`std.time.now()`と`std.time.instant_now()`とする。両方とも`!{time}`を持つ。旧`std.time.timestamp_now()`の呼び出しは`now()`へ、旧`std.time.monotonic_now()`は`instant_now()`へ移行する。旧名とPreludeの浅い名前は公開しない。

`time`を許可しない実行環境では時計へのアクセスを拒否する。時計提供元の失敗は`Err(TimeError)`で返す。単調時計は同じprovider内で非減少とする。取得した`Result`の所有規則は§5.1に従う。 [N53の設計判断](decisions/rationale.md#n53-日時と単調時計の型と取得api)

#### 5.1.2 arithmetic と deadline

`Instant`の計算と、monotonic clockを使う期限の操作を定める。次はAPI宣言断片である。

```reml
fn add(instant: Instant, duration: Duration) -> Result<Instant, TimeError>
fn add_timestamp(timestamp: Timestamp, duration: Duration) -> Result<Timestamp, TimeError>
fn compare(left: Instant, right: Instant) -> Ordering

fn elapsed(since: Instant) -> Result<Duration, TimeError> effect {time}

fn deadline.after(duration: Duration) -> Result<std.concurrency.Deadline, TimeError> effect {time}
fn deadline.has_expired(deadline: std.concurrency.Deadline) -> Result<bool, TimeError> effect {time}
fn deadline.remaining(deadline: std.concurrency.Deadline) -> Result<Duration, TimeError> effect {time}
```

`Instant`は`std.time`が所有する公開opaque型であり、現在のruntimeのmonotonic provider固有origin上の時刻点を保持する。wall-clockの`Timestamp`との暗黙変換、timezone変換、永続化形式は提供しない。

| 操作・型 | 条件と結果 |
| --- | --- |
| `add` / `add_timestamp` | 検査付き加算を行い、表現範囲外を`TimeErrorKind.TimeOverflow`の`TimeError`で返す。入力値のclock domainを保存する |
| `compare` | 同じruntime/provider lineageで生成された`Instant`を全順序比較する |

`TimeOverflow`は独立したerror型ではなく、`TimeErrorKind`のconstructorである。`compare`には、異なるprovider lineageの値を混在させない前提がある。この前提は`Instant`生成とfixture境界の不変条件であり、整数や`Timestamp`からのraw構築を許さない。providerを差し替えた前後の値の扱いはF252で照合する。

**時計の提供元:** `elapsed`とdeadlineの3 APIは、`instant_now`と同じ単調時計を使う。virtual / manual clockへの差し替えは、現在のプロセスのproviderへの注入を通す。

| deadlineの境界 | 結果 |
| --- | --- |
| 負の`Duration`で生成 | `TimeOverflow`として拒否する |
| 到達後の`remaining` | 正規化済みzeroを返す。負値を返さない |
| foreign / stale / wall-clock由来のdeadline | 型付き`TimeError`へ写像する。nullやsentinelへ縮退しない |

`std.time.deadline` の期限は生成元のmonotonic providerを識別する。別のproviderが有効な間はその期限を利用できず、生成元の同じproviderインスタンスを復元すると、その時計上で残り時間を求める。 N56の差し替えと復元の対照

**署名の履歴:** draftの`MonotonicClock = Clock.monotonic()`既定引数は、生成APIのない型を利用者へ要求しないため、[P50の決定](decisions/p50-time-portable-std-multi-layer-gap-001-architecture-decision.md)で削除した。上の宣言に、時計引数やその自動補完を追加しない。

#### 5.1.3 clock、sleep と test clock

時計取得、待機、テスト用時計の入口を分ける。次はAPI宣言断片である。

```reml
fn instant_now() -> Result<Instant, TimeError> !{time}
fn now() -> Result<Timestamp, TimeError> !{time}
fn sleep(duration: Duration, cancellation: std.concurrency.Cancellation) -> Result<(), std.concurrency.AsyncError> !{time, io.async}
fn sleep_until(deadline: std.concurrency.Deadline, cancellation: std.concurrency.Cancellation) -> Result<(), std.concurrency.AsyncError> !{time, io.async}
fn testing.fake_clock(start: Instant) -> Result<std.test.fixture.FakeClock, TimeError>
fn testing.advance(clock: std.test.fixture.FakeClock, duration: Duration) -> Result<(), TimeError> effect {write}
```

| 時計取得API | 提供元と返却型 |
| --- | --- |
| `instant_now` | 現在のproviderの単調時計を読み、`Instant`を返す |
| `now` | 現在のproviderの壁時計を読み、`Timestamp`を返す |

**待機と取消し:** `sleep`と`sleep_until`は既存の`std.concurrency.Cancellation`を明示入力にし、既定のcancellationを合成しない。

| 待機の状態 | 結果 |
| --- | --- |
| 開始時に取消し済み、または完了前に取消しを検知 | `Err(AsyncError)`。種別は `AsyncErrorKind.Cancelled` |
| 単調時計で期限に到達し、完了を確定 | `Ok(())`。完了確定後に届いた取消しでも成功を保持する |
| 時計や待機の提供元が失敗 | `Err(AsyncError)`。種別は `AsyncErrorKind.RuntimeUnavailable`。元の原因を診断に保持する |

仮想時計でも同じ規則を適用する。開始時に取り消されている場合は時計を進めない。 [N54の設計判断](decisions/rationale.md#n54-待機の取消しと失敗の共通契約)

**一定の間隔で動かす:** `deadline.after`で次の期限を作り、`sleep_until`で待つ。

**テスト用時計と注入の違い:** `testing.fake_clock` / `testing.advance`は既存の`std.test.fixture.FakeClock` identityを使うdetached fixtureである。生成しただけではprocess-wide providerを黙示変更しない。providerのinstall / restoreは、`install_clock_provider`系APIの明示scopeが担う。`advance`は負値、overflow、foreign / stale ownerを`TimeError`で拒否する。fixtureとprocess-wide provider、差し替え前後の値の対応もF252で確認する。

**署名の履歴:** draftの`MonotonicClock` / `WallClock`既定引数は公開constructorがないため削除し、未宣言の`TimerOptions`既定引数も採用していない。現在の署名は[P50の決定](decisions/p50-time-portable-std-multi-layer-gap-002-architecture-decision.md)に従う。

### 5.2 `Time` 効果 surface

時刻取得と待機には、source-levelの代数的効果としての入口も定義する。テスト用の仮想時計やruntime providerの差し替えに使う入口であり、module APIの`std.time.*`とは名前解決の面が異なる。次はeffectの宣言断片である。

```reml
effect Time : time {
  operation now : () -> Result<Timestamp, TimeError>
  operation instant_now : () -> Result<Instant, TimeError>
  operation sleep : (Duration, std.concurrency.Cancellation) -> Result<(), std.concurrency.AsyncError>
}
```

| effect operationの実行条件 | 規則 |
| --- | --- |
| 対応するhandlerがある | `perform Time.now(())`、`perform Time.instant_now(())`、`perform Time.sleep((duration, cancellation))`はhandlerを優先する。待機では渡された期間と取消しトークンをhandlerへ渡す |
| handlerがない | `Time.sleep`は`std.time.sleep`と同じ時計提供元・取消し規則を使う。時計取得は通常の時計提供元に委譲する実行系で利用できる |

`Time.sleep`の待機には`time`と`io.async`が必要となる。待機の結果は§5.1.3に従う。handler優先、実行系ごとの委譲、capability / Stageとの対応はF253で照合する。

Rustを組み込んだnative runtimeでは、既定の`Time` effectと`std.time`が同じ時計providerを参照する。仮想時計では、どちらの入口から待機しても、進んだ時刻を両方の入口から観測できる。

**互換表記の範囲:** effect operationでは、`Core::Time::*` / `Core.Time.*` / `Time::*` / `std::time::*`を同じoperation familyの互換aliasとして扱ってよい。module APIの正準`std.time.*`は、このalias群に含めない。この許可を、すべての表記が各engineで受理・実行されるという保証へ強めない。個々の表記と正準operationの対応もF253で確認する。

`ClockProvider`はprovider registry / capability統合の高位API、`perform Time.*`はsource-levelで時間操作を仮想化する入口として読み分ける。

### 5.3 `TimeError`

時間操作の失敗は、次の公開情報を持つ`TimeError`で表す。これはfieldを読み取るための型宣言であり、利用者が自由にrecord literalで構築する例ではない。

```reml
pub type TimeError = {
  kind: TimeErrorKind,
  message: string,
  timestamp: Option<Timestamp>,
  timezone: Option<string>,
  format_pattern: Option<string>,
  locale: Option<string>,
}

pub enum TimeErrorKind = SystemClockUnavailable | InvalidTimezone | TimeOverflow | InvalidFormat
```

| 情報・操作 | 公開・所有の規則 |
| --- | --- |
| 公開field | 上記の6件だけを公開する。operation生成専用のnominal readonly recordであり、raw record literalによる構築とfield更新はできない |
| platform / capability / Stage / env等 | private diagnostic metadataとして保持し、診断変換にも引き継ぐ。追加の公開fieldとして参照できない |
| copy | 公開情報と診断snapshotのownerを保持する |
| 独立して保持した`message` | 元の公開recordを破棄した後も有効 |
| 診断snapshot | `TimeError`の最後のownerとともに解放する |

`TimeErrorKind`は宣言順の4 constructorからなるclosed sumであり、内部tagは0〜3に固定する。フォーマットやパースの失敗は`InvalidFormat`として扱う。

**診断への接続:** runtime実装は`TimeError`を返してよく、公開面では`std.errors.diagnostic` / 診断の出力への変換契約を共有する。公開6 fieldとprivate metadataを保ったまま各変換経路へ渡す対応はF254で照合する。Rust補助が`GuardDiagnostic`や`ParseError`を返すことと、公開Remlの変換入口・発行・consumerが接続済みであることは分けて確認する。

## 6. フォーマットとタイムゾーン

`TimeFormat`は時刻の文字列表現を指定し、`Timezone`は名称とoffsetを持つ。次は公開型とAPIの宣言断片である。

```reml
enum TimeFormat = Rfc3339 | Unix | Custom(string)

fn format(ts: Timestamp, fmt: TimeFormat) -> Result<string, Diagnostic>
fn parse(str: string, fmt: TimeFormat) -> Result<Timestamp, Diagnostic>

pub type Timezone = {
  name: string,
  offset: Duration,
}

fn local() -> Result<Timezone, TimeError>
fn timezone(name: string) -> Result<Timezone, TimeError>
fn convert_timezone(ts: Timestamp, from: Timezone, to: Timezone) -> Result<Timestamp, TimeError>
```

**module APIの正準path:** 本節で列挙する完全修飾名は次のとおりである。

| 操作 | 正準path |
| --- | --- |
| 時計取得 | `std.time.now`, `std.time.instant_now` |
| フォーマット・パース | `std.time.format`, `std.time.parse` |
| タイムゾーンの解決・変換 | `std.time.local`, `std.time.timezone`, `std.time.convert_timezone` |

これらはmodule/importから参照する公開library APIである。`perform Time.now(())`等の`Time` effect operationとは、同じ時間操作へ接続しても名前解決の入口が異なる。裸の`Time.*`をmodule facadeの正準pathにはしない。

**互換説明の照合:** 旧版の`Time.*`と`Core.Time`の互換説明について、当時の適用先をF249で照合する。effect側の任意aliasは§5.2を参照する。moduleとeffectの互換性を一括して推測しない。

**`TimeFormat`のconstructor:**

| 正準constructor | 内部tag |
| --- | --- |
| `TimeFormat.Rfc3339` | 0 |
| `TimeFormat.Unix` | 1 |
| `TimeFormat.Custom(string)` | 2 |

式とパターンではドット表記を使う。単独名の `Rfc3339`、`Unix`、`Custom` は互換表記であり、同じ構築子に解決する。`api.deprecated_alias` の警告は対応するドット表記を示す。`::` を使った旧区切りは `language.path.legacy_selection_separator` で拒否する。`Custom` は書式文字列のownerを保持する。 [N193の名前参照](../../../spec/source/decisions/rationale.md#n193-名前参照の起点とドット表記) [P20b-025の互換条件](decisions/p20b-025-alias-equivalence.json)

`Custom` の日付はグレゴリオ暦を使い、数値はASCIIの数字で表す。同じ文字が連続する数が書式の幅となる。

| 書式 | 意味 |
| --- | --- |
| `y`、`yyyy` | 年。幅1はゼロ埋めなし、幅4は4桁にゼロ埋めする |
| `M`、`MM` | 月 |
| `d`、`dd` | 日 |
| `H`、`HH` | 時。24時間制 |
| `m`、`mm` | 分 |
| `s`、`ss` | 秒 |
| `S` から `SSSSSSSSS` | 秒未満。指定した桁数を読み書きする |
| `XXX` | UTCの `Z` または `±HH:mm`。絶対値は18時間以下 |

月・日・時・分・秒は幅1でゼロ埋めせず、幅2で2桁にゼロ埋めする。例の `yyyy-MM-dd'T'HH:mm:ss` のように、固定の英字や角括弧は単引用符で囲む。単引用符そのものは `''` と書く。ハイフン、コロン、空白などはそのまま使える。未対応の英字・幅、引用されていない角括弧、閉じていない引用符は `time.invalid_format` となり、メッセージに書式内での0始まりのUTF-8バイト位置を含める。

`format` はUTCの日時を出力する。`parse` は入力全体を照合し、年・月・日を必要とする。時刻の成分は時、分、秒、秒未満のうち末尾から省略でき、省略値は0になる。オフセットを指定しない日時はUTCとして読む。`XXX` を指定した入力では `1970-01-01T09:00:00+09:00` と `1970-01-01T00:00:00Z` が同じ `Timestamp` になる。月名や曜日名のような言語依存の表示は公式パッケージが扱う。 [N55の日時書式](decisions/rationale.md#n55-日時書式と地域時刻の公開契約) [公式の日時機能](../../plugins/time/reference.md)

**`Timezone`の生成と所有:** `Timezone`は`name: string`と`offset: Duration`を読める、operation生成専用のnominal readonly recordである。`local`、`timezone`がcanonical nameと正規化offsetを生成する。raw record literalによる構築と更新はできず、nameのownerはrecordの生存期間を通して保持する。UTCは`timezone("UTC")`で作る。

| 操作の境界 | 契約 |
| --- | --- |
| `format` / `parse` | 公開の失敗型は`Diagnostic`。runtime内部の`TimeError`と、公開の診断変換は§5.3・F254で読み分ける |
| `timezone` / `local` | capability境界を持つ。未解決時は`InvalidTimezone`を返す |
| `convert_timezone` | 丸めや桁あふれがあれば`TimeOverflow`を返す |

`timezone` は `UTC`、`GMT`、`Z`、`Etc/UTC` と、`UTC+09:00` や `-05:30` のような固定オフセットを受理する。オフセットは符号と1〜2桁の時、任意の2桁の分で指定する。時と分の間のコロンと、先頭の `UTC` または `GMT` は省略できる。分は0〜59、オフセットの絶対値は18時間以下とする。前後の空白を取り除き、英字の大小を区別せず、名前を `UTC` または `UTC±HH:mm` に正規化する。`local` は取得時点のシステムの固定オフセットを返す。`convert_timezone` は二つの固定オフセットの差を適用する。地域名からの解決と夏時間の規則は `official.time.civil` のデータベースで扱う。 [公式のタイムゾーン契約](../../plugins/time/reference.md#41-database-identity-and-lookup)

**実装状況の読み方:** Rust facadeの存在からLLVM AOTやJITの対応を推定しない。未接続routeはunsupported、実測していないOSとwasm32-wasip2はnot-auditedを維持する。P13の型sliceと、その後にformat / parse等のnative ABIを接続した[P50の記録](decisions/p50-time-portable-std-test-only-003-architecture-decision.md)も、それぞれの時点・対象engine・targetの証拠として読む。

### 6.1 sibling 章への読み分け

ここでいうsiblingは、time系列内の契約の区分を指す。現在の物理章は本章へ統合されているため、独立した仕様ファイルや、そのままimportできるmoduleがあるという案内には使わない。公開pathとの対応はF249で確認する。

| 契約の区分 | 読み分ける対象 | 本章から読む場所 |
| --- | --- | --- |
| `std.time.instant` | `Timestamp` / `now` / `instant_now`の意味論 | §5・§5.1・§5.1.1 |
| `std.time.duration` | `Duration` / `duration_between` / `add_duration`の意味論 | §5・§5.1・§5.1.2 |
| `std.time.deadline`と`std.concurrency.task` | sleep / deadline / timeoutの接続 | §5.1.2・§5.1.3と[std.concurrency](../concurrency/reference.md) |
| `std.time.format` / `std.time.zone` | format / parse、timezone解決と変換 | §6 |

### 6.2 外した名前と置き換え先

次の名前はなくなった。使うと、型検査が代わりの操作を案内する。

| 外した名前 | 代わり |
| --- | --- |
| `std.time.duration(value, TimeUnit.Seconds)` | `std.time.duration.from_seconds(value)`。ほかの単位は`from_millis`、`from_micros`、`from_nanos`。結果は`Result`ではなく`Duration` |
| `std.time.duration.seconds(value)` | `std.time.duration.from_seconds(value)` |
| `std.time.timer(interval)`と型`Timer` | `std.time.deadline.after(interval)`と`std.time.sleep_until`。`Timer`には、待つ操作がなかった |

## 7. ClockProvider と補助 API

`ClockProvider`は、timeoutやE2Eテストをdeterministicに実行するため、時計操作の提供元を差し替える抽象層である。次はproviderと設定・補助APIの宣言断片である。宣言に現れる型や関数と、公開Remlからの正準入口の対応はF256で照合する。

```reml
pub type ClockProvider = {
  now: fn() -> Result<Timestamp, TimeError>,
  instant_now: fn() -> Result<Instant, TimeError>,
  sleep_until: fn(deadline: Instant) -> Result<(), TimeError>,
}

pub enum ClockMode = System | Virtual | Manual

pub type TimeExtensionConfig = {
  mode: Option<ClockMode>,
  profile: Option<string>,
  start_timestamp: Option<Timestamp>,
  monotonic_origin: Option<Timestamp>,
  auto_advance: Option<bool>,
  tick_quantum: Option<Duration>,
}

fn clock_mode() -> Result<ClockMode, TimeError>
fn clock_profile() -> Result<Option<string>, TimeError>
fn install_clock_provider(provider: ClockProvider, mode: ClockMode) -> Result<(), TimeError>
fn install_clock_provider_with_profile(provider: ClockProvider, mode: ClockMode, profile: Option<string>) -> Result<(), TimeError>
fn apply_time_extension_from_run_config(config: RunConfig) -> Result<ClockMode, TimeError>
fn take_time_effects_snapshot() -> EffectLabels
fn take_time_syscall_metrics() -> TimeSyscallMetrics
```

`ClockMode::Virtual` / `Manual`は、testやCI向けの高度経路である。`monotonic_origin`の設定値は、単調時計の数値原点を既存の設定形式で渡す。`instant_now()`が返す実行中の時刻点は`Instant`である。`RunConfig.extensions["time"]`の解釈とprovider注入は本章の補助APIとして扱う。一方、実行環境への導入とgate判定の正本は、[能力の検査](../../../runtime/reference/diagnostics-audit-capabilities.md#28-stdsystemruntime-time-provider-注入)に置く。

metricsやprofileの読み出しは計測の読み取り、schedulerやtask timeoutとの統合は`std.concurrency.task` / `std.concurrency.stream`の正本へ接続する。補助APIの公開経路はF256、providerの差し替え前後の値やfixtureとの関係はF252と読み合わせる。

### 7.1 `runtime` / `inspect` / `concurrency` の境界

| 確認する責務 | 正本・参照先 |
| --- | --- |
| provider登録、mode切替、security gate | [能力の検査](../../../runtime/reference/diagnostics-audit-capabilities.md#28-stdsystemruntime-time-provider-注入) |
| `clock_profile`、syscall metrics、effects snapshotの読み取り | [計測の読み取り](../../../runtime/reference/diagnostics-audit-capabilities.md#29-stdsysteminspect-runtime-監視とデバッグ) |
| timeout policy、sleep queue、deadline実行、streamの時間制御 | [`std.concurrency.*`](../concurrency/reference.md) |

本章は時間型とその計算規約を定め、実行制御そのものは各正本へ委ねる。参照先の責務と、本章の宣言から実際に呼び出せる公開pathは分けて確認する。

<a name="4-互換注記"></a>

## 互換と移行

旧`2-4-core-numeric-time.md`のTime部分は本章へ移した。旧章名は移行の履歴として読む。

移行後も、時間型・期間型・timezone・formatの意味は`std.time`に残す。`ClockProvider`の導入、詳細なstage / capability制御、観測は[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md)のruntime / inspectと、sleep・timeout・task scopeの実行統合は[`std.concurrency`](../concurrency/reference.md)と読み合わせる。時間の意味を実行制御の章へ移すという分担ではない。

過去の初期APIや簡易署名と、後続の正準署名を区別する。たとえばmodule APIの`sleep`は、[P50の決定](decisions/p50-time-portable-std-multi-layer-gap-002-architecture-decision.md)でcancellationを明示する署名へ定まった。§5の宣言もこの決定へ同期し、旧版の1引数の待機はRust補助関数の説明に限る。公開のmoduleと`Time`効果では、期間と取消しトークンを渡す。
