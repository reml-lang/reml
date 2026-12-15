# `official.locale` のロケール処理

<a name="official-locale-package-specification"></a>

ロケール識別子、文字列の照合、複数形の判定、メッセージの整形を扱う。同じ条件で結果を再現するときは、[パッケージの有効化](#1-適用範囲)と[ロケールデータと決定性](#4-locale-dataと決定性)を参照する。

<a name="1-適用範囲"></a>

## パッケージの有効化

`reml-official-locale` は、版を持つ公式 package（versioned official package）であり、次の機能を提供する。

- BCP-47 locale の扱い。
- Unicode collation（照合）。
- plural rule（複数形の規則）。
- locale-aware message formatting（ロケールに応じたメッセージ整形）。

core `std.*` には含まれない。解決・検証済み package artifact があるときだけ、`official.locale` namespace を公開する。

プロジェクトでは `reml.lock` が固定した package 版と artifact の SHA-256 を使う。`reml run` と `reml build` にプロジェクトのディレクトリを渡すと、検証した依存を `package(OfficialLocale).official.locale` で参照できる。明示的な `--trait-lock` が同じパッケージの別名を定義している場合は、その別名を使う。明示的なロックや artifact もプロジェクトが固定した package identity と内容に一致する必要がある。現行のネイティブAOT provider に対応する package 版は `0.1.0` である。

```reml
use package(OfficialLocale).official.locale as Locale
```

| 項目 | 値 |
| --- | --- |
| package | `reml-official-locale@0.1.x` |
| namespace | `official.locale` |
| ABI | `reml-official-locale-0.1-v1` |
| data provider | ICU4X 2.1 `compiled_data` |

次への暗黙 fallback を禁止する。

- host ICU。
- 英語専用 table。
- process locale。

package が不在の場合は、import/package 解決時に拒否する。未定義 symbol への遅延失敗としてはならない。

locale data と決定性は[ロケールデータと決定性](#ロケールデータと決定性)、system locale と対応環境は[システムロケールの取得](#システムロケールの取得)を参照する。package の登録条件と provider・版の対応は、実行台帳F791で照合する。

<a name="2-公開型"></a>

## 公開型

`LocaleId`は`std.text`の正準型を再利用する。`official.locale`は同義の`Locale`型を定義しない。

```reml
pub readonly record LocaleError {
  kind: LocaleErrorKind,
  code: string,
  message: string,
  context: Map<string, string>,
}

pub enum LocaleErrorKind =
  InvalidLocale | UnsupportedLocale | InvalidOptions | MissingMessage
  | MissingArgument | InvalidPattern | InvalidDecimal | LimitExceeded
  | ProviderUnavailable | CapabilityDenied | SystemLocaleUnavailable

pub readonly record CollationOptions {
  sensitivity: string,
  numeric: bool,
  case_level: bool,
  alternate_shifted: bool,
  backward_second_level: bool,
}

pub type Collator

pub readonly record MessageCatalog {
  default_locale: LocaleId,
  messages: Map<string, Map<string, string>>,
}

pub readonly record FormattedMessage {
  requested_locale: string,
  resolved_locale: string,
  text: string,
}

pub enum MessageValue = Text(string) | Integer(int) | Decimal(Decimal) | Boolean(bool)

pub readonly record Decimal {
  coefficient: int,
  scale: int,
}

pub enum PluralKind = Cardinal | Ordinal
pub enum PluralCategory = Zero | One | Two | Few | Many | Other
```

| 型 | 構築方法と制約 |
| --- | --- |
| `LocaleError` | 操作が生成する（operation-generated）。raw record literal から構築できない。 |
| `CollationOptions`、`MessageCatalog`、`Decimal` | 利用者が record literal で構築できる。各操作が意味制約を検証する。 |
| `FormattedMessage` | メッセージの整形結果と、要求・採用ロケールの正準タグを保持する。 |
| `Collator` | provider だけが生成する、不変の typed-ARC owner。 |

closed sum の tag は、宣言順に0から固定する。

| 項目 | 値の制約 |
| --- | --- |
| `CollationOptions.sensitivity` | `primary`、`secondary`、`tertiary`、`quaternary`、`identical`だけを受理する。 |
| `Decimal.scale` | `0..18`。末尾ゼロを含む表示上の小数桁数（visible fraction digits）を保持する。 |

`LocaleId` の正準定義は[std.text §4](../../std/text/reference.md#4-unicode-型と基本契約)、構築と型 identity は実行台帳F792、値の制約は実行台帳F793で照合する。返却値の寿命と解放は[所有権と ABI](#所有権と-abi)を参照する。

<a name="3-api"></a>

## 公開 API

```reml
pub fn official.locale.collator(locale: LocaleId, options: CollationOptions)
  -> Result<Collator, LocaleError>

pub fn official.locale.compare(collator: Collator, left: string, right: string)
  -> Ordering

pub fn official.locale.data_version() -> string

pub fn official.locale.format_message(
  catalog: MessageCatalog,
  locale: LocaleId,
  key: string,
  arguments: Map<string, MessageValue>,
) -> Result<string, LocaleError>

pub fn official.locale.format_message_with_resolution(
  catalog: MessageCatalog,
  locale: LocaleId,
  key: string,
  arguments: Map<string, MessageValue>,
) -> Result<FormattedMessage, LocaleError>

pub fn official.locale.parse(tag: string) -> Result<LocaleId, LocaleError>

pub fn official.locale.plural_category(
  locale: LocaleId,
  value: Decimal,
  kind: PluralKind,
) -> Result<PluralCategory, LocaleError>

pub fn official.locale.system() -> Result<LocaleId, LocaleError> !{runtime}
```

| 対象 | 所有権 |
| --- | --- |
| 入力 locale、options、collator、catalog、key、arguments、decimal | borrowed 入力。 |
| 返却する `LocaleId`、`Collator`、`string`、`LocaleError` を含む `Result` | owned。 |
| `Ordering`、`PluralKind`、`PluralCategory` | Copy。 |

型の構築と制約は[公開型](#公開型)、`system` の effect と対応環境は[システムロケールの取得](#システムロケールの取得)を参照する。公開署名・所有権と各 consumer の対応は、実行台帳F794で照合する。

<a name="4-locale-dataと決定性"></a>

## ロケールデータと決定性

| 対象 | データと決定性の条件 |
| --- | --- |
| `parse` | 空白を除去せず、well-formed BCP-47 tag を canonical spelling の `LocaleId` へ変換する。 |
| `collator` と `compare` | `collator` は構築時の locale、options、compiled data identity を保持する。`compare` 時に ambient 状態を再読しない。 |
| `plural_category` | cardinal/ordinal を区別し、`Decimal` の visible scale を失わない。 |
| `data_version` | package/data build の不透明な fingerprint。取得不能な CLDR version を表す値として扱ってはならない。 |
| unsupported locale/data | `UnsupportedLocale` または `ProviderUnavailable` で fail-close する。`und` や英語へ置換しない。 |

照合、複数形判定、数値整形は、同梱データで扱える言語を確認してから実行する。同梱の言語データにない `qaa` などは `UnsupportedLocale` となる。入力が明示的に `und` の場合は、ルートロケールとして扱う。

`reml version --unicode --engine aot` をプロジェクト内で実行するか、`--project PATH` でプロジェクトを指定すると、`official_locale` に `reml.lock` で固定した package 名・版と、ネイティブAOTの実行時 provider が返す `data_version()` の値を表示する。JSONでは `package.name`、`package.version`、`data_version` から取得できる。対象がこの provider に未対応なら `availability` は `unsupported` となる。ネイティブAOTの provider を照会できない場合は `unavailable` とし、`inspection_error` に原因を表示する。どちらの場合も `data_version` は `null` となる。 [処理別のデータ版の表示](../../std/text/reference.md#52-component別unicode-data)

provider と禁止 fallback は[パッケージの有効化](#パッケージの有効化)、options と `Decimal` の制約は[公開型](#公開型)を参照する。正規化・compiled data identity・fingerprint と検証範囲は、実行台帳F795で照合する。

<a name="5-message-pattern"></a>

### メッセージの検索と整形

`format_message` と `format_message_with_resolution` は共通のgrammar `reml-message-pattern/1` を使う。

| 記法・条件 | 扱い |
| --- | --- |
| `{name}` | 同名 argument を置換する。 |
| `{{` と `}}` | literal brace を表す。 |
| 未閉鎖 brace、不正 name、存在しない argument | typed error にする。 |
| ICU MessageFormat との関係 | 互換性は保証しない。plural 分岐は `plural_category` を明示的に使う。 |

`MessageCatalog.messages` は、canonical locale tag から message map への map である。次の順に探索する。

| 順序 | 候補 |
| --- | --- |
| 1 | 完全一致。 |
| 2 | 言語 subtag。 |
| 3 | `default_locale`。 |

同じ候補を二度探索しない。いずれにも見つからなければ `MissingMessage` を返す。

`format_message_with_resolution` は整形した `text` とともに、要求した `requested_locale` と、キーが見つかった `resolved_locale` を返す。たとえば `fr-CA` を要求して `fr` にキーが見つかると、`requested_locale` は `"fr-CA"`、`resolved_locale` は `"fr"` になる。数値と `Decimal` の引数は、両方のAPIで要求したロケールの規則に従って整形する。

| 対象 | 上限 |
| --- | --- |
| pattern | 64 KiB |
| argument | 1,024件 |
| 結果 | 1 MiB |

| 値の型 | 表示方法 |
| --- | --- |
| 整数と `Decimal` | 同じ ICU4X decimal provider で locale-aware 表示する。 |
| `Text` | そのまま表示する。 |
| `bool` | 安定した ASCII `true` / `false` へ射影する。 |

失敗時に部分結果を返さない。

grammar・検索・上限・失敗時の対応は実行台帳F796、`Decimal` の意味制約は実行台帳F793で照合する。公開型は[公開型](#公開型)、nested owner の解放は[所有権と ABI](#所有権と-abi)を参照する。

<a name="6-system-localeとavailability"></a>

### システムロケールの取得

`system` だけが `runtime` effect を持つ。許可された localization provider から値を取得する。

ネイティブの提供元が環境変数を参照する場合は、次の優先順位でロケールを選ぶ。

1. `LC_ALL`
2. `LC_MESSAGES`
3. `LANG`

POSIX encoding/modifier を分離して厳密 parse する。値なしを `und` へ落とさない。

| 条件 | エラー |
| --- | --- |
| authority がない | `CapabilityDenied` |
| 値がない | `SystemLocaleUnavailable` |

**実装・検証状況:** 初回実装の実証 target は macOS arm64 native である。次の環境は、個別 fixture が追加されるまで未監査（`not-audited`）とする。

- JIT。
- interpreter。
- Linux。
- Windows。
- WASI。

macOS の実測を他の環境へ外挿しない。

公開署名と effect は[公開 API](#公開-api)、system の authority・取得経路・対応環境と検証範囲は実行台帳F797で照合する。

<a name="7-abiとlifecycle"></a>

## 所有権と ABI

8つの公開値は `reml_official_locale_<operation>_v1` へ接続する。

package value は、kind、generation、provider identity を持つ versioned carrier とする。引数と結果には正準 Reml の `string` / record / sum / `Result` carrier を使う。

解放方法は次のように区別する。`Collator` だけを Reml foreign-owner で保持する。

| 経路 | 解放の扱い |
| --- | --- |
| 通常の所有権管理 | 正準 `inc_ref` / `dec_ref` に統一する。 |
| 明示的な互換 release hook | `reml_official_locale_value_release_v1` は `Collator` owner だけを受理する。unknown owner と double release は fail-close する。 |

foreign/stale handle、double release、use-after-release は fail-close する。

`Collator` の copy は retain する。最後の drop だけが、locale、options、provider state を解放する。

message/error/result graph の nested owner は、success/error の双方で一度だけ解放する。

Rust の enum/struct layout は公開 ABI ではない。

公開型は[公開型](#公開型)、API の所有権は[公開 API](#公開-api)を参照する。carrier の検証と全経路の解放は実行台帳F798、不正入力と署名の対応は実行台帳F794で照合する。
