# `official.time` の暦上の日時と時刻変換

<a name="officialtime-package-specification"></a>

暦上の日時を構築し、タイムゾーンの規則に従って時点に変換する。RFC 3339 の読み書きやロケールに応じた表示も扱う。経過時間と単調時計は `std.time` を参照する。 [時刻と期間の標準型](../../std/time/reference.md#5-時刻期間型)

所有権・効果と対応環境は[所有権・効果・対応環境](#所有権効果対応環境)、互換契約と database 更新は[互換性](#互換性)を参照する。章全体の未解決課題と引継ぎは実行台帳で管理する。

<a name="1-scope"></a>

## パッケージの有効化

`reml-official-time` は、独立した SemVer package である。`official.time.civil` 名前空間で、RFC 3339 と IANA timezone database に基づく civil time 変換を提供する。

core の `std.time` には登録しない。解決済み package artifact が import snapshot に存在するときだけ、frontend と backend の surface を有効化する。

package identity は、次のとおり固定する。

| 項目 | 値 |
| --- | --- |
| package id | `reml-official-time` |
| namespace | `official.time` |
| versioning owner | `PKG-OFFICIAL-TIME` |
| ABI variant | `reml-official-time-0.1-v1` |
| initial provider target | `macos-arm64` |

core の時間契約は[`std.time`](../../std/time/reference.md)、database の identity と lookup は[データベースの識別とタイムゾーンの検索](#データベースの識別とタイムゾーンの検索)、所有権・効果と対応環境は[所有権・効果・対応環境](#所有権効果対応環境)を参照する。package の登録・版と対応環境の照合は実行台帳F841、core / civil provider の境界はF842へ引き継ぐ。

<a name="2-public-types"></a>

## 公開型

公開型の定義は、次の2節に分ける。

| 定義の種類 | 参照先 |
| --- | --- |
| database・precision・local time policy の sum | [タイムゾーンデータベースと変換方針](#タイムゾーンデータベースと変換方針) |
| record と opaque value | [日時のレコードと不透明型](#日時のレコードと不透明型) |

<a name="21-database-and-policy-sums"></a>

### タイムゾーンデータベースと変換方針

```reml
type TimeZoneDatabase =
  | Embedded
  | System

type TimePrecision =
  | Auto
  | Seconds
  | Milliseconds
  | Microseconds
  | Nanoseconds

type LocalTimePolicy =
  | Reject
  | Earlier
  | Later
```

database の指定は、次の意味を持つ。

| 指定 | database |
| --- | --- |
| `Embedded` | package artifact に同梱した、版を持つ database。 |
| `System` | 実行 target の zoneinfo database。 |

precision による fractional part の出力は、次のとおりである。

| precision | 出力 |
| --- | --- |
| `Auto` | 末尾の不要な fractional zero を除く。 |
| `Seconds` | 厳密に0桁。 |
| `Milliseconds` | 厳密に3桁。 |
| `Microseconds` | 厳密に6桁。 |
| `Nanoseconds` | 厳密に9桁。 |

local time の曖昧さ・不存在と policy の関係は、次のとおりである。

| local time の状態 | policy | 扱い |
| --- | --- | --- |
| 曖昧な時刻（ambiguous local time） | `Earlier`、`Later` | 対応する instant を選ぶ。 |
| 曖昧な時刻 | `Reject` | error にする。 |
| 存在しない時刻 | すべての policy | error にする。 |

database の identity と lookup は[データベースの識別とタイムゾーンの検索](#データベースの識別とタイムゾーンの検索)、precision の parse / format 契約は[RFC 3339 の読み取りと書式化](#rfc-3339-の読み取りと書式化)、zone 変換と DST は[ローカル時刻への変換と夏時間](#ローカル時刻への変換と夏時間)を参照する。3つの sum と policy・不正 tag の照合事項は実行台帳F843へ引き継ぐ。

<a name="22-records-and-opaque-values"></a>

### 日時のレコードと不透明型

```reml
type OffsetDateTime = { timestamp: Timestamp, offset_seconds: int }
type LocalDateTime = {
  year: int, month: int, day: int,
  hour: int, minute: int, second: int, nanosecond: int
}
type TimeZoneError = { code: string, message: string, zone: string }
type DateTimeParseError = { code: string, message: string, byte_offset: int }
type LocalTimeError = { code: string, message: string, candidate_count: int }
type LocalizedDateTimeError = { code: string, message: string, locale: string }

opaque type TimeZone
opaque type ZonedDateTime
```

record と opaque value の構築・所有条件は、次のとおりである。

| 対象 | 条件 |
| --- | --- |
| record | 操作によって生成する readonly value（operation-generated readonly value）。未検証の record literal からは構築できない。 |
| `TimeZone` | canonical IANA name、database identity、transition table を所有する不変の値（immutable value）。 |
| `ZonedDateTime` | instant、zone owner、選択済み offset、local projection を所有する。zone より長く安全に生存できる。 |

`local_datetime` は日付と時刻の各成分を検証して `LocalDateTime` を生成する。`resolve_local` にその値を渡すと、指定した地域での時点を求められる。 N167の境界確認

数値と暦の条件は、次のとおりである。

| 対象 | 意味・範囲 |
| --- | --- |
| `offset_seconds` | UTC からの差。`-64800..=64800` に制限する。 |
| `LocalDateTime` の暦 | Gregorian calendar。 |
| year | `0000..=9999` |
| second | `0..=59` |
| nanosecond | `0..=999999999` |

leap second の `60` は受理しない。

これらの型を使う操作は[公開 API](#公開-api)、nested owner の保持・解放と対応環境は[所有権・効果・対応環境](#所有権効果対応環境)を参照する。構築・readonly と寿命の照合は実行台帳F844、数値・暦の境界と失敗の照合はF845へ引き継ぐ。

<a name="3-values"></a>

## 公開 API

default argument（既定引数）は ABI に含めない。次の宣言の引数は、すべて明示する。

```reml
fn official.time.civil.database_version(database: TimeZoneDatabase) -> string
fn official.time.civil.format_iso8601(value: OffsetDateTime, precision: TimePrecision) -> string
fn official.time.civil.format_localized(value: ZonedDateTime, locale: LocaleId) -> Result<string, LocalizedDateTimeError>
fn official.time.civil.in_zone(timestamp: Timestamp, zone: TimeZone) -> ZonedDateTime
fn official.time.civil.load_zone(name: string, database: TimeZoneDatabase) -> Result<TimeZone, TimeZoneError>
fn official.time.civil.local_datetime(year: int, month: int, day: int, hour: int, minute: int, second: int, nanosecond: int) -> Result<LocalDateTime, LocalTimeError>
fn official.time.civil.locale_data_version() -> string
fn official.time.civil.parse_rfc3339(text: string) -> Result<OffsetDateTime, DateTimeParseError>
fn official.time.civil.resolve_local(value: LocalDateTime, zone: TimeZone, policy: LocalTimePolicy) -> Result<ZonedDateTime, LocalTimeError>
fn official.time.civil.to_timestamp(value: ZonedDateTime) -> Timestamp
```

公開型は[公開型](#公開型)、各操作の条件は[時刻変換の規則](#時刻変換の規則)、入力・返却値の所有権と効果は[所有権・効果・対応環境](#所有権効果対応環境)を参照する。

<a name="4-semantic-requirements"></a>

## 時刻変換の規則

操作の条件は、次の順に確認する。

| 確認する内容 | 参照先 |
| --- | --- |
| database の識別情報と zone の検索 | [データベースの識別とタイムゾーンの検索](#データベースの識別とタイムゾーンの検索) |
| RFC 3339 の parse / format | [RFC 3339 の読み取りと書式化](#rfc-3339-の読み取りと書式化) |
| ローカル時刻への変換と夏時間 | [ローカル時刻への変換と夏時間](#43-zone-conversion-and-dst) |
| ロケールに応じた表示 | [ロケールを指定した日時表示](#44-ロケールを指定した日時表示) |

<a name="41-database-identity-and-lookup"></a>

### データベースの識別とタイムゾーンの検索

`database_version` は、同じ artifact / database snapshot に対して、安定した空でない識別情報（identity）を返す。identity を固定する対象は、次のとおりである。

| database | identity を固定する対象 |
| --- | --- |
| embedded | package build。 |
| system | provider が読んだ zoneinfo の root / version。 |

database identity、zone name、timestamp または local value、policy の組が同じなら、結果は再現可能でなければならない。

`load_zone` は、IANA の正準名（canonical name）と `UTC` を受理する。

現行 v0.1 artifact の `Embedded` の識別子は `reml-official-time/0.1;embedded-tzdb/minimal-fixed-zone-v1`。収録ゾーンは固定オフセットの `UTC` と `Asia/Tokyo` で、`Etc/UTC`・`Etc/GMT`・`GMT`・`Z` は `UTC` として解決する。ほかのゾーンの検索には、該当するTZifを備える `System` providerを使う。 N168の対象確認

次の入力は、検索（lookup）前に拒否する。

- path traversal。
- NUL。
- 絶対パス（absolute path）。
- バックスラッシュ（backslash）。
- 空のパス要素（segment）。
- `..` のパス要素。

alias を受理する場合も、返却する owner は解決済みの正準名と database identity を保持する。

次の失敗は `TimeZoneError` とする。

- database 不在。
- zone 不在。
- 破損した TZif。
- version mismatch。

database の指定は[タイムゾーンデータベースと変換方針](#タイムゾーンデータベースと変換方針)、`TimeZone` と error の型は[日時のレコードと不透明型](#日時のレコードと不透明型)を参照する。snapshot と再現性の照合事項は実行台帳F847、検索前の拒否・alias・失敗の照合事項はF848へ引き継ぐ。

<a name="42-rfc-3339"></a>

### RFC 3339 の読み取りと書式化

`parse_rfc3339` の入力条件は、次のとおりである。

| 対象 | 条件 |
| --- | --- |
| offset | 明示した offset または `Z` を必須とする。 |
| 入力全体 | calendar / offset / fraction / UTF-8 を厳密に検証する。 |
| 秒未満の端数（fractional second） | 最大9桁まで受理する。 |

次の入力は error にする。

- 9桁を超える精度。
- 末尾に余分な入力があるもの（trailing input）。
- 閏秒（leap second）。
- 表現範囲外の instant。

失敗時に、epoch zero や飽和値へ黙示変換しない。

macOS arm64のLLVM AOTで、60秒を含むUTC・offset付き入力が `DateTimeParseError` を返し、`code`・`message`・`byte_offset` を読み取れることを確認した。59秒と9桁の端数を含む正常値は往復できた。 C100・C101の公開実測

`format_iso8601` は、offset を保持し、同じ instant を表す正準 RFC 3339 text を返す。

format した結果を `parse_rfc3339(format_iso8601(value, precision))` で読み直した場合、`precision` で捨てた秒未満の端数（fractional part）を除き、instant と offset を保存する。

record と error の型・数値範囲は[日時のレコードと不透明型](#日時のレコードと不透明型)、precision ごとの出力桁数は[タイムゾーンデータベースと変換方針](#タイムゾーンデータベースと変換方針)を参照する。厳密な parse の照合事項は実行台帳F849、正準 format と往復条件の照合事項はF850へ引き継ぐ。

<a name="43-zone-conversion-and-dst"></a>

### ローカル時刻への変換と夏時間

`in_zone` の入力・変換・保持する値は、次のとおりである。

| 項目 | 内容 |
| --- | --- |
| 入力 | wall-clock domain の `Timestamp`。 |
| 変換 | zone の transition table を使い、現地時刻の成分へ変換する（local projection）。 |
| 保持する値 | 選択した offset を `ZonedDateTime` に保持する。 |

macOS arm64のLLVM AOTでは、coreで生成したwall-clock値を `in_zone` に渡せる。`parse_rfc3339` の `timestamp` fieldと `to_timestamp` の返却値も、coreの `Timestamp` として利用できる。現在の公開型では、単調時計の `Instant` を `in_zone` に渡す呼び出しは型検査で拒否される。 C102の実行確認

`local_datetime` はグレゴリオ暦の日付と時刻の範囲を検証する。範囲外の成分や存在しない日付は `official.time.invalid_local` を返す。この場合の `candidate_count` は0である。地域と夏時間の規則は `resolve_local` に渡すときに適用される。`resolve_local` は、候補となる instant の件数に応じて処理する。

| 候補数 | 状態 | 結果 |
| --- | --- | --- |
| 1件 | 一意に定まる時刻 | その候補に対応する結果を返す。 |
| 2件 | fold | policy に従う。 |
| 0件 | gap | error にする。 |

transition の境界を比較する単位は nanosecond とする。overflow は error envelope へ変換する。

policy の選択は[タイムゾーンデータベースと変換方針](#タイムゾーンデータベースと変換方針)、database の識別情報と再現条件は[データベースの識別とタイムゾーンの検索](#データベースの識別とタイムゾーンの検索)、clock domain の基本契約は[`std.time` §5.1](../../std/time/reference.md#51-所有権とclock-domain)を参照する。zone 変換・DST と境界値の照合事項は実行台帳F851へ引き継ぐ。

<a name="44-ロケールを指定した日時表示"></a>

### ロケールを指定した日時表示

`format_localized` は `ZonedDateTime` の現地の年月日、曜日、時分秒を、指定した `LocaleId` に応じた名前と順番で表示する。暦はグレゴリオ暦とし、秒未満やゾーン名は表示に含めない。ロケールに対応するデータを利用できない場合は `official.time.locale_unavailable` を返す。`LocalizedDateTimeError.locale` は指定されたロケールの正規形を保持する。

書式の選択にはパッケージに組み込んだICU4X 2.1.1のデータを使う。`locale_data_version()` はそのデータと書式の識別子を返す。再現が必要な場合は `reml.lock` のパッケージdigestと、指定したロケール、データの識別子を記録する。同じ現地日時・ロケール・データ版に対する表示はホストのロケール設定に依存しない。地域から現地日時を計算する際に `System` を使う場合は、そのタイムゾーンデータベースの版も記録する。 [N188の採用仕様](decisions/rationale.md#n188-ロケールデータの固定と翻訳選択の再現性) [ICU4X 2.1.1の日時書式](https://docs.rs/icu_datetime/2.1.1/icu_datetime/)

<a name="5-ownership-effects-and-availability"></a>

## 所有権・効果・対応環境

入力と返却値の所有権は、次のとおりである。

| 対象 | 所有権 |
| --- | --- |
| 入力の record / sum / string | borrowed または copy。 |
| 返却する text / result / opaque value | owned。 |

`TimeZone` と `ZonedDateTime` の nested owner は、provider の retain / release graph に従う。次の状態を許さない。

- 二重解放。
- 借用後解放。
- process global leak。

database ごとの操作の条件は、次のとおりである。

| database と操作 | 条件 |
| --- | --- |
| embedded の lookup / parse / format / convert | 決定的な package operation とする。 |
| system の version / lookup | 実行時のファイルシステムの利用可能性（runtime filesystem availability）に依存する。capability を迂回しない。 |

初期の検証証拠と、未監査の区分を次のように定める。

| 対象 | 扱い |
| --- | --- |
| `macos-arm64` の native runtime と LLVM AOT | initial evidence はこの範囲に限定する。 |
| Wasm CoreとWASI（`wasm32-*`） | `Unsupported`。解決済みartifactからの呼び出しはbackend段階で `official.time.unsupported_target` になる。 |
| JIT、interpreter、その他の未監査target | `NotAudited`。現行MIR実行はprelinkで未対応を報告する。 |

provider が存在しない場合は、fail-close する。 [現行パッケージmanifest](reml-official-time.json) C103の公開実測

record と opaque value の構築・所有は[日時のレコードと不透明型](#日時のレコードと不透明型)を参照する。borrow / copy / owned と nested owner・「借用後解放」の禁止範囲の照合は実行台帳F852、効果・capability と対応区分の照合はF853へ引き継ぐ。

<a name="6-compatibility"></a>

## 互換性

互換契約に含めるものと、含めないものを分ける。

| 区分 | 対象 |
| --- | --- |
| 互換契約 | public type name、constructor tag、record field の意味、value signature、ABI variant major。 |
| 非契約 | record field の Rust / C memory layout、TZif の内部表現。 |

timezone database を更新する場合は、`database_version` を変更する。同一の version identity を保ったまま、transition の結果を変更してはならない。

database の識別情報と再現条件は[データベースの識別とタイムゾーンの検索](#データベースの識別とタイムゾーンの検索)を参照する。互換契約・内部表現と database 更新の照合事項は実行台帳F854へ引き継ぐ。
