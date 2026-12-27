# `std.system`

> 正準名: `std.system`, `std.system.cli`, `std.system.diagnostics`, `std.system.audit`, `std.system.config`, `std.system.runtime`, `std.system.inspect`
>
> 目的: `std.system.*` の制度 API を収容し、ここでは特に `std.system.cli`、`std.system.diagnostics`、`std.system.audit`、`std.system.config`、`std.system.runtime`、`std.system.inspect` の表示・transport・observability・監査・設定・capability・runtime 契約を定義する。

本章は、診断の提示・収集、監査、設定、CLI引数、実行環境と状態観測の契約をまとめる。まず[§1の責務分担](#1-位置付け)と[§1.1の読順](#11-本章の読み方)から関心のある領域へ進む。`Diagnostic`そのものの意味は`std.errors.diagnostic`、標準ライブラリの構造化loggingは`std.observability.log`と読み合わせる。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `effect {diagnostic}`, `effect {audit}`, `effect {debug}`, `effect {trace}`, `effect {privacy}`, `effect {migration}` |
| 正準名 | `std.system`, `std.system.cli`, `std.system.diagnostics`, `std.system.audit`, `std.system.config`, `std.system.runtime`, `std.system.inspect` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.text`, `std.time`, `std.io`, `std.platform.*`, `std.interop.*`, `std.encode.manifest`, `std.encode.schema` |
| 相互参照 | [`std.errors`](../errors/reference.md), [`std.platform`](../platform/reference.md), [`std.io`](../io/reference.md), [`std.concurrency`](../concurrency/reference.md), [`std.encode`](../encode/reference.md), [`std.db`](../db/reference.md) |

「正式仕様」は文書の成熟度を示す。個別APIの公開条件、実装経路、engine / targetごとの検証範囲は、それぞれの本文・対応記録で確認する。章の区分だけで、全APIが同じ環境に提供されるとは判断しない。

上の6効果タグは本章で扱う操作の分類である。必要な効果は各APIの署名・条件に従って確認し、すべての呼出しへ6タグを一律に要求したとは読まない。効果、要求capabilityとgrant、Stage、providerの提供状況を分ける（[効果と安全性](../../../spec/control/effects.md)）。

契約参照モジュールは規則を読み合わせる先であり、利用者のimportや実装のlink依存の一覧とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章で定める責務と、他の正本から受け取る意味を確認する。

| 領域・関心 | 確認する責務 | 本文・正本への入口 |
| --- | --- | --- |
| `std.system.diagnostics` | 診断の提示・収集・transport・可観測性。診断値の意味は`std.errors.diagnostic`を参照する | [§2以降](#2-stdsystemdiagnostics-diagnostic-ハイライト統合)、[std.errors](../errors/reference.md) |
| `std.system.audit` | 監査イベント、metadata、`AuditEnvelope`、`AuditPolicy` | [§6以降](#6-stdsystemaudit-auditenvelope) |
| `std.system.config` | 互換プロファイル、source merge、設定の解決と適用 | [§16以降](#16-stdsystemconfig-基本責務) |
| `std.system.cli` | 型付きデコーダによる引数解析 | [§33以降](#33-型付きcliと環境照会) |
| `std.system.runtime` | Capability Registry、Stage・security / sandbox gate、bridge、time provider注入 | [§20以降](#20-stdsystemruntime-位置付けと初期-api-範囲) |
| `std.system.inspect` | runtime状態、統計・profiling・debug、可観測性の読み取り | [§29](#29-stdsysteminspect-runtime-監視とデバッグ) |
| 標準ライブラリの構造化logging | `std.observability.log`の公開契約 | [std.observability](../observability/reference.md) |

この表は責務と読順の案内である。系列名、Rust moduleやcatalogの登録だけから、同名の全項目が利用者sourceへ公開されるとは判断しない。基本面、内部操作、明示importするprofile / packageと、実行環境での提供を各契約で確認する。

正式区分と個別API、正準名・互換表記、公開/内部境界、効果・権限、診断と監査・設定/CLI・可観測性の対応は実行台帳のF371で追跡する。本文を整えた範囲と、意味・実装・consumerの残件を分けて確認する。

### 1.1 本章の読み方

機能の担当を確認したら、次の順序で契約へ進む。設定を扱う場合は、[`std.encode` の外部表現](../encode/reference.md#2-stdencodemanifest-側の基本構造)と本章の設定解決を併せて読む。

| 範囲 | 中心となる領域 | 読む内容 |
| --- | --- | --- |
| §2〜§5 | `std.system.diagnostics` | 表示・transport・observability |
| §6〜§15 | `std.system.audit` | 監査イベント・metadata・privacy・FFI監査テンプレート |
| §16〜§19 | `std.system.config` | runtimeへ流れる設定の解決と適用 |
| §20〜§32 | `std.system.runtime` / `std.system.inspect`と内部実装注記 | capability・Stage・bridge・状態観測。§32は内部実装との境界 |
| §33 | 型付きCLI・環境・プロセス | 主要契約、所有権・失敗、公開名と他系列との分担 |
| [§33.4](#334-公開-mir-のフラグ設定環境照会) | 公開 MIR の提供範囲 | CLI のフラグ、設定、環境照会の利用条件 |
| §34 | `std.system.diagnostics` | CLI診断と監査、最小envelope |

章内の位置と、APIの公開・実装・targetの状態は別に確認する。読順を整えたことだけで、互換面・内部操作・MIRの限定的な提供範囲を拡張しない。

## 2. `std.system.diagnostics`: Diagnostic ハイライト統合

診断値の意味、表示のための範囲抽出と列計算、CLI / LSPで渡す位置情報を分けて読む。

**診断モデルと提示の責務。**

- 本節以降の diagnostics 部分は、診断モデルそのものではなく、提示・transport・observability の正本として読む。
- `Diagnostic`、`Severity`、`DiagnosticDomain`、builder の意味論そのものは前半の `std.errors.diagnostic` 側を参照する。

**ハイライトの表示規則。**

- `Diagnostic.pretty` と parser / formatter / LSP のハイライト表示は、byte index ではなく grapheme 幅と整合した列計算を共有する。
- `Span` が示す範囲の抽出には [`std.text`](../text/reference.md) の `GraphemeSeq` / `display_width` 契約を利用し、独自の幅計算ロジックを複製しない。
- CLI / IDE / formatter のどの経路でも、結合文字や絵文字を含む行で同じ下線位置を得られることを優先する。

ここで表示列をbyte indexと区別することは、元のソース範囲やwire上のbyte位置を捨てる規則ではない。次の単位を確認してから、抽出・描画・transportの処理を対応付ける。

| 位置・量 | 確認する場面 | 区別すること |
| --- | --- | --- |
| UTF-8 byteの範囲 | 元ソースの範囲とwireの位置規約 | 内部`Span`とwireのrecordは同じlayoutとは限らない |
| Unicodeスカラ値・コードポイントの位置 | `Input`や索引の位置情報を読む | byte位置・書記素位置・表示幅へ数値のまま流用しない |
| 書記素クラスタの境界・個数 | `GraphemeSeq`とgrapheme範囲の抽出 | クラスタ数を表示幅そのものとみなさない |
| `display_width` | 行中の描画列と下線の位置 | 抽出した文字列の幅と、元ソースの範囲を分ける |
| UTF-16の補助情報 | LSP互換の位置変換 | 描画上の表示幅と同じ単位として扱わない |

文字の単位は[文字モデル](../../../spec/values/text-and-unicode.md)、表示幅の個別契約は[std.text](../text/reference.md)、診断のwire位置とsource identityは[std.errors](../errors/reference.md)を読み合わせる。「grapheme幅」「列」の適用先、範囲の生成元と各経路の変換は実行台帳のF372で照合する。

### 2.1 正規化方針

範囲の抽出、描画列、再利用できるcache、LSP互換情報の順で確認する。

**範囲と描画列。**

- 行ハイライトは `slice_graphemes` 相当の grapheme 範囲抽出を基準にし、列オフセットは累積 `display_width` から求める。

`slice_graphemes`「相当」は、書記素境界に沿った抽出を説明する表記である。[std.textのAPIステータス](../text/reference.md#51-api-ステータス区分)では`slice_graphemes`自体は計画APIとして扱うため、この一文を同名callableの提供済み宣言とは読まない。

**Parse由来の位置情報。**

- `Parse` 由来の `Input` が `g_index` / `cp_index` cache を保持している場合、それを再利用して再走査を避ける。

cache再利用の条件は「保持している場合」である。cacheの存在だけで、byte・スカラ値・書記素・幅の単位や、元ソースとの対応が一致したとは判断しない。

**LSP互換情報。**

- LSP 互換のため UTF-16 補助情報を保持してもよいが、描画上の正本は display width とする。

元の範囲・source identity、書記素境界と幅、wireの起点/終端、UTF-16変換をそれぞれ確認する。選定したhelperの列計数や過去の単独検査を、parser / formatter / CLI / IDEの全経路で同じ表示になる証拠へ広げない。境界条件と実装の接続はF11 / F12・F372へ引き継ぐ。

### 2.2 運用上の指針

再表示の経路でも§2・§2.1の規約を読み合わせる。幅の計算に使う情報と、その前提を追跡する情報を分けて確認する。

- formatter や CST printer が `Diagnostic` を再表示する場合も、本章のハイライト計算規約を使う。
- `Diagnostic.extensions["text.grapheme_stats"]` や関連 metadata を持つ場合、幅計算の前提として利用してよい。
- Unicode データ更新により width が変わる場合は、`unicode_version` を表示側へ伝播し、差異を監査可能にする。

| 場面 | 確認する情報・規約 | 条件と責務 |
| --- | --- | --- |
| formatter / CST printerでの再表示 | §2・§2.1の範囲抽出と列計算 | 再表示の経路にも同じ規約を適用する |
| 統計や関連metadataの利用 | `text.grapheme_stats`など、幅計算の前提となる情報 | 保持している場合に利用してよい。全診断への付与義務とは読まない |
| Unicode更新でwidthが変わる場合 | 表示側へ渡す`unicode_version` | 幅の差と計算の前提を監査から追跡できるようにする |

`GraphemeStats`の単位・版・cacheの契約は[std.text](../text/reference.md)で確認する。情報を保持したこと、表示側が受け取って計算に使ったこと、監査から差を追跡できることは、それぞれ分けて照合する。元ソースとの対応や幅の差を、metadataの存在だけで解消済みとは扱わない（実行台帳F373、F297・F372）。

## 3. `std.system.diagnostics`: `MetricPoint` と numeric/time 監査連携

測定値を監査・診断へ渡すときの共通の形と責務を定める。値を集計・換算する側と、共通の形へ写して送出する側を読み分ける。

- `MetricPoint`, `MetricValue`, `IntoMetricValue`, `metric_point`, `attach_audit`, `emit_metric` は、本章を正本とする監査・診断橋渡し API である。
- [`std.math`](../math/reference.md) と [`std.time`](../time/reference.md) は、統計値や時刻測定値を `MetricPoint` へ集約する利用側として扱う。
- numeric/time 系が `MetricPoint` を送出する場合、`metric_point.*` と `effect.*` の監査メタデータを共有語彙として残す。

| 読み合わせる領域 | この連携での責務 | 次に確認する内容 |
| --- | --- | --- |
| `std.math` / `std.time`と測定値の利用側 | 統計値や時間値を集約し、キー・単位を解決する | §3.1と各領域の正本 |
| `std.system.diagnostics` | 共通の`MetricPoint`へ正規化し、送出後の構造化を扱う | §3.1の分担、§3.2の推奨metadata |
| `std.system.audit` | 監査イベント・metadata・envelopeの契約を定める | §6以降の監査契約と監査IDの結合 |

**型と表現の読み合わせ。** [std.encode §8](../encode/reference.md)の`MetricPoint<T>`は、操作が生成するreadonly recordであり、`T`は値の静的型である。同節はruntime diagnostics側の`MetricValue`を情報保存adapterとして扱う。同名のRust内部モデルやenumを、そのままRemlの公開型・構築権限・ABIとみなさず、この区別を保って読み合わせる。

上の6名の役割を読むことと、利用できるcallableの完全署名・効果・所有権・失敗・提供範囲を確認することは分ける。公開recordと内部モデルの接続、監査キーと送出先の対応はF373で追跡する。

### 3.1 正規化方針

正規化の前に利用側で解決する内容と、本章で扱う構造化を確認する。

- `quantiles`, `mean`, `variance`, latency 集計、clock syscall metrics などの出力は、個別型のまま監査へ送るのではなく `MetricPoint` へ正規化する。
- `QuantilePoint` のキー契約や `Duration` の単位変換は、`MetricPoint.value` へ落とし込む前に利用側が解決し、本章では送出後の構造化を扱う。
- `attach_audit(Some(AuditId::current()))` のような audit 結合は、numeric / time / data quality で共通の作法とする。

| 確認する段階 | 扱う内容 | 参照・境界 |
| --- | --- | --- |
| 集約・換算 | 統計のキーや時間の単位を解決する | `std.math` / `std.time`など、利用側の契約 |
| 共通の形への正規化 | 解決した値を`MetricPoint.value`へ写す | 値・単位・型の対応を保持して読む |
| 監査との結合・構造化 | auditとの関連と共有metadataを扱う | 本節、§3.2、監査側の契約を読み合わせる |

単位ラベルを付けることと値を換算することは区別する。`QuantilePoint`の内部キーと公開結果の対応は[std.math §5](../math/reference.md)、`Duration`の単位・表現範囲は[std.time](../time/reference.md)を参照する。

`attach_audit(Some(AuditId::current()))`は、ここでは監査結合の作法を示す表記である。この式だけからcallableの完全署名や所有権、暗黙のID生成、sinkへの送出成功を補わない。値・監査ID・時刻・タグの保持と実際の送出、未登録や失敗時の扱いは、公開契約と実装の対応としてF373へ引き継ぐ。

### 3.2 推奨メタデータ

測定値の分類・名前・単位・生成元と、関連する効果を読み分ける。本節は推奨する語彙を示す。§3の送出時に共有語彙を残す規則と、各キーをいつ出力するかの条件は区別して確認する。

- `metric_point.domain`: `math.statistics`, `time.latency`, `time.clock`, `data.quality` などの分類
- `metric_point.name`: `latency.mean`, `latency.p95`, `clock.syscall.count` などの測定名
- `metric_point.unit`: `ms`, `ns`, `count`, `ratio`, `percent`
- `metric_point.source`: `quantiles`, `mean`, `clock_mode`, `time_syscall_metrics`
- `effect.audit`, `effect.time`, `effect.mem`: 関連効果の記録

| 情報 | キー | 読み方 |
| --- | --- | --- |
| 測定の分類 | `metric_point.domain` | どの領域の測定かを表す |
| 個別の測定名 | `metric_point.name` | 何を測定した値かを表す |
| 値の単位 | `metric_point.unit` | §3.1で解決した値の単位と対応付ける |
| 生成元 | `metric_point.source` | どの集計・観測から得た値かを表す |
| 関連する効果 | `effect.audit` / `effect.time` / `effect.mem` | 操作に関連する効果を記録する |

キーを記録することは、値の換算や効果の許可そのものではない。タグからの写像、同名キーの衝突、producerごとの出力条件とconsumerの読み取りは、§3.1・監査側の命名契約と実行台帳F373・F374で照合する。ここにないキーを禁止する閉じた一覧にも、本節の全キーを全診断へ一律に要求する規則にもしない。

## 4. `std.system.diagnostics`: CLI / LSP 統合の最小契約

本節は、完成済みの診断情報を出力先へ写す境界を定める。診断値の意味、出力全体の構造、出力先での位置・関連情報への写像を分けて読む。

- 診断の transport は実装ごとに異なっても、`Diagnostic` の構造化情報を欠落させてはならない。
- CLI 向けの envelope は本章後半の `std.system.cli` / `std.system.diagnostics` と [`std.io`](../io/reference.md) の `std.io.print` 節を正本とし、本章では `Diagnostic` から transport へ写す際の最小契約だけを定義する。
- LSP 向けの mapping は range / severity / code / message / related information / structured data を欠落なく保持することを正とする。

| 層・出力先 | 確認する契約 | 読み合わせる先 |
| --- | --- | --- |
| 完成済みの`Diagnostic` | 診断の共通構造・意味と、保持する値 | [std.errors §8.1](../errors/reference.md#81-diagnostic-完全構造) |
| CLI出力全体 | envelopeと、診断payloadへの写像 | §4.1、本章後半のCLI契約、`std.io.print` |
| LSPへの射影 | range・表示・関連情報・構造化dataへの対応 | §4.2と位置規約の§2・§2.1 |

表示先の形へ変換できることと、全fieldの意味を保持して各consumerへ渡せることは分けて検証する。messageだけの一致やSchemaへの適合を、情報保存・位置変換・監査相関の全体の証拠へ広げない。実装の射影と経路間の差はF224・F372・F374で追跡する。

### 4.1 CLI envelope への写像

外側のenvelope、各診断のwire payload、集計、監査版の整合を順に確認する。

- CLI envelope は `command`, `phase`, `run_id`, `diagnostics`, `summary`, `exit_code` を常に保持します。`schema_version` は各 `Diagnostic` が保持し、envelope 全体の互換版を推測するために使用します。正準 JSON Schema は [`diagnostic.schema.json`](../../../compiler/frontend/schemas/diagnostic.schema.json) です。
- `summary.stats` は transport 固有の可観測性を許容する自由領域だが、少なくとも `diagnostic_count`、必要に応じて `target_failures` や `stream_meta` を保持できなければならない。
- `Diagnostic.audit_metadata["schema.version"]` と CLI envelope の schema 宣言は一致しなければならない。
- current writerの正準版は`4.0.0`であり、source SHA/versionと位置規約を各診断に保持する。CLI emitとLSP projectionは完成済みの同じ診断値を入力とし、message文字列の再解析でfieldを復元してはならない。

| 確認する層 | 対象 | 条件・責務 |
| --- | --- | --- |
| 外側のenvelope | `command` / `phase` / `run_id` / `diagnostics` / `summary` / `exit_code` | 6項目を常に保持する。各診断の版とは層を分ける |
| 各診断のpayload | `schema_version`、source identity、位置規約 | current writerの`4.0.0`契約に従って生成する |
| 集計情報 | `summary.stats` | `diagnostic_count`を保持でき、必要な追加観測を扱えるようにする |
| 監査版との整合 | `audit_metadata["schema.version"]`とschema宣言 | 出力する版の対応を一致させる |

**wireの位置とsource identity。** [std.errors §8.1](../errors/reference.md#81-diagnostic-完全構造)とSchemaに従い、`4.0.0`では`position_encoding = "utf8-byte"`、`line_base = 1`、`column_base = 1`、`end_exclusive = true`と、`source.path` / `source.sha256` / `source.version`を生成する。`source.version`は整数またはnullであり、nullとpropertyの欠落を同一視しない。これらはwireで補う情報であり、公開`Diagnostic` recordのfieldを追加する規則ではない。表示幅やLSPのUTF-16位置とは§2・§2.1のとおり区別する。

各診断の`schema_version`と外側の6項目を読み分けても、空の診断配列や版が混在する場合の「envelope全体の互換版」の解釈は別に照合する。また、件数・filter・監査policy・終了状態の対応や、CLI / LSPが同じ完成済み診断情報を使うことは、Schemaの型検査だけでは確認できない。これらの生成・照合責務と全producer / consumerへの接続はF374へ引き継ぐ。

### 4.2 LSP への写像

ソース上の範囲をLSPの位置へ写す処理、補足情報を各機能へ渡せる構造、UI向けdataの保持を読み分ける。

- `primary` と `location` は `LspDiagnostic.range` へ射影可能でなければならない。
- `secondary`, `notes`, `structured_hints`, `fixits` は `relatedInformation`, `data`, `CodeAction` へ分配できる構造を維持する。
- `audit_id`, `change_set`, `severity_hint`, `stream_meta` など UI 連携に必要な値は、`Diagnostic.data` 相当の構造化フィールドへ保持してよい。
- display 幅の計算は [`std.text`](../text/reference.md) の規約に従い、UTF-16 補助情報は互換目的の補助表現として扱う。

| 対象 | 写像先・役割 | 確認すること |
| --- | --- | --- |
| `primary` / `location` | `LspDiagnostic.range` | 元ソースの範囲とLSP位置を対応付ける |
| `secondary` / `notes` / `structured_hints` / `fixits` | `relatedInformation` / `data` / `CodeAction` | 各機能へ分配できる構造を保つ |
| 監査ID・変更単位・severity補助・stream情報 | UI連携向けの構造化data | 必要な値を保持してよい。全値の無条件付与へ変えない |
| display width / UTF-16 | 描画列と互換の位置表現 | §2・§2.1と`std.text`の単位・規約を読み合わせる |

構造化dataに診断を格納することと、関連情報の表示や編集候補の生成が正しく働くことは、別に確認する。元ソース・版・範囲を、表示幅やUTF-16位置と数値のまま同一視しない。位置変換、補足情報の分配、FixItの検証とCodeActionへの接続は実行台帳F375でF372・F374と照合する。

## 5. `std.system.diagnostics`: 可観測性メトリクスと streaming recover の境界

本章は共有する名前と再構成できる情報を定め、集め方や運用上の閾値はガイド・toolingへ委ねる。

- 診断まわりのメトリクスは本章で名前空間と必須フィールドだけを定義し、具体的な収集手順と閾値は guides / tooling に委ねる。
- CLI / LSP / CI が共有する診断メトリクスは、少なくとも `diagnostic_count`, `by_severity`, `by_code`, `stream_meta.packrat_enabled`, `stream_meta.bridge` を再構成可能でなければならない。

| 共有する情報 | 名前 | 読み方 |
| --- | --- | --- |
| 診断件数 | `diagnostic_count` | 診断の集計対象・範囲と対応付ける |
| severity別の内訳 | `by_severity` | 件数の分類として読む |
| code別の内訳 | `by_code` | 診断コードの分類として読む |
| packratの有効状態 | `stream_meta.packrat_enabled` | 設定・実行状態と対応付ける |
| bridgeの情報 | `stream_meta.bridge` | streamingとbridgeの接続情報として読む |

再構成可能であるという要件と、個々の診断のどのfieldへ記録するかは分けて確認する。[運用ガイド](../../../docs/guides/tooling/audit-metrics.md)と読み合わせ、CLI JSON・LSP data・監査/CIのどの情報から同じ系列を得るかを対応付ける。集計の対象、filter前後、欠落とnull、bridgeやpackratの状態をどう照合するかはF374・F375で追跡し、内部値の名前だけから対応済みとは判断しない。

### 5.1 streaming recover の最小フィールド

記録してよい情報、記録間の矛盾禁止、CIで検証できる整合、運用へ委ねる部分を区別する。

- streaming recover を伴う診断では、`stream_meta.packrat_enabled`, `stream_meta.checkpoint_count`, `stream_meta.outcome`, `stream_meta.bridge` を保持してよい。
- `extensions["recover"]` と `stream_meta.*` は矛盾してはならず、recover 経路の診断件数と stream outcome の整合は CI で検証可能でなければならない。
- `parser.stream.*` 系 KPI の閾値や集計方法は [audit-metrics.md](../../../docs/guides/tooling/audit-metrics.md) へ委ねる。

| 確認対象 | 規則の強さ | 読み合わせる責務 |
| --- | --- | --- |
| 4つの`stream_meta`情報 | streaming recoverを伴う診断で保持してよい | 記録するproducerと、その値を読むconsumer |
| recover拡張・stream情報・件数/outcome | 矛盾させず、CIで整合を検証可能にする | 同じ実行・回復経路に由来する情報の対応 |
| `parser.stream.*`の閾値・集計手順 | ガイド・toolingへ委ねる | 運用側の収集・集計・判定 |

「保持してよい」を全診断への必須付与へ変えず、整合を検証可能にする要件も任意へ弱めない。内部のcheckpoint集計、期待トークンを説明するrecover拡張、回復したかを示す状態、stream outcomeを、同じ数や状態とは推測しない。各情報の生成元・集計単位・写像と、CLI / LSP / 監査・CIでの照合はF375へ引き継ぐ。検査用fixtureや単一経路のテストだけで、これらすべての整合を確認したとは扱わない。

## 6. `std.system.audit`: `AuditEnvelope`

監査情報を診断やイベントへ関連付けるため、識別子・変更単位・capability・metadataをまとめる。各値を保持する責務と、実際に送出する責務を分けて読む。

```reml
type AuditEnvelope = {
  audit_id: Option<Uuid>,
  change_set: Option<Json>,
  capability: Option<CapabilityId>,
  metadata: Map<string, Json>,
}
```

- `audit_id` は診断・監査ログ・CI 集計を横断して同一事象を追跡する主キーである。
- `change_set` は config migration、schema update、bulk rewrite などの変更単位を監査へ関連付ける。
- `capability` は runtime / platform / interop 側の利用可否・stage 検証と整合する。
- `metadata` は拡張自由領域だが、命名規約は本章を正本とする。
- `AuditEnvelope` の内容モデルは本章を正本とし、表示・収集・transport への写像は、本章の [CLI envelope への写像](#41-cli-envelope-への写像)と [LSP への写像](#42-lsp-への写像)を参照する。

| field | 内容・役割 | 読み合わせる契約 |
| --- | --- | --- |
| `audit_id` | 同一事象を横断して追跡する識別子 | `Option<Uuid>`の値と診断・監査・CIでの相関 |
| `change_set` | 監査へ結び付ける変更単位 | `Option<Json>`と変更を生成する側の契約 |
| `capability` | 利用可否・stageと整合させる情報 | `Option<CapabilityId>`、§6.1の変換とruntime側の検証 |
| `metadata` | 拡張する構造化情報 | `Map<string, Json>`、§6.2の命名と転写 |

**公開型と内部表現。** 公開`AuditEnvelope`は4fieldのreadonly recordである。`std.system.audit.AuditEnvelope { ... }` またはaudit helperから構築し、各fieldが保持する値の所有権は公開型の契約に従う。Rust内部の`String` / JSON modelやtransport recordのlayoutを、そのまま公開型・ABIのidentityとは扱わない。 [監査情報を構築して診断を送出する例](../../../tests/examples/practical/std_system_diagnostics/canonical.reml)

値を構築・保持すること、診断に結び付けること、sinkへ送出することは区別する（[std.errors](../errors/reference.md)）。公開fieldと内部carrier、Option・値検証・入れ子の所有権、両metadataへの転写とconsumerは実行台帳F376で追跡する。

### 6.1 `capability` 変換規約

公開の識別子からruntime保存値へ写す向きと、runtime文字列を受け取る向きを分けて確認する。

- `CapabilityId` は canonical 名を UTF-8 文字列へ変換して runtime 実装へ保存する。
- runtime 由来の `string` は空文字なら `None`、それ以外は `CapabilityId` 候補として検証する。
- 不正文字列や変換不能値は `AuditErrorKind.Encoding` または stage / capability mismatch 系診断で回収する。
- `metadata["effect.capability"]` を出力する場合は、`capability` と同じ正規化済み文字列を使う。

| 向き・条件 | 扱い | 照合する責務 |
| --- | --- | --- |
| `CapabilityId`からruntime保存値へ | canonical名をUTF-8文字列へ写す | 公開identityと保存する値の対応 |
| runtime文字列が空 | `None`として扱う | 空文字と候補値の分岐 |
| runtime文字列が空でない | `CapabilityId`候補として検証する | 非空であることと妥当であることを区別する |
| 不正文字列・変換不能値 | Encodingまたはstage / capability mismatch系診断で回収する | 変換・検証の失敗を公開診断へ対応付ける |
| `effect.capability`を出力する場合 | `capability`と同じ正規化済み文字列を使う | 両方の出力値を一致させる |

**識別子の構築と正規化。** 公開`CapabilityId`は`string`と同じ型identityを持ち、暗黙のtrim・大文字小文字変換・alias正規化は行わない。本節の「canonical名」「正規化済み文字列」を、任意の入力文字列を書き換えて受理する許可とは読まない。候補の値検証、登録・stage・権限の確認と、保存/転写の処理を分けて照合する。

不正入力をどの境界で検出し、どの失敗へ写すか、`None`・空文字・不正なcarrierを各経路でどう区別するかはF376で追跡する。文字列として保持できることだけを、登録済み・利用可能・grant済みの証拠にはしない。

### 6.2 監査キー命名方針

以下のキー群は `AuditEnvelope.metadata` と `Diagnostic.audit_metadata` の双方に同じ値で出力する。

- WIT 連携: `ffi.wit.package`, `ffi.wit.world`, `ffi.wit.interface`, `ffi.wit.direction`
- 埋め込み DSL: `dsl.id`, `dsl.embedding.span`, `dsl.embedding.mode`, `dsl.parent_id`
- Platform: `platform.api`, `platform.code`, `platform.target`, `platform.callsite`

これらのキーは `snake_case` と `.` 区切りを用い、監査・CLI・LSP・CI が同じ検索語彙で扱えるようにする。

| キー群 | 識別する内容 | 照合する情報 |
| --- | --- | --- |
| WIT連携 | package・world・interface・direction | どのWIT境界の操作か |
| 埋め込みDSL | DSLの識別子・埋め込み範囲/モード・親 | 親子関係と元ソース上の範囲 |
| Platform | API・code・target・callsite | 実行対象と呼出し元 |

上の同値出力の要件は、envelopeの`metadata`と診断の`audit_metadata`を対応付ける。キー名が同じであることと、値・型・元ソース・事象が一致していることは別に確認する。producerの付与対象、転写順序、同名キーの衝突、秘匿化やtransportを経た後の値をF376で照合し、二つの容器を名前だけで同一視しない。

## 7. `std.system.audit`: `AuditEvent`

どの事象を監査するかを表す種別と、その事象に関連付けるenvelope・metadataを分けて読む。

```reml
enum AuditEvent =
  | PipelineStarted
  | PipelineCompleted
  | PipelineFailed
  | CapabilityMismatch
  | AsyncSupervisorRestarted
  | AsyncSupervisorExhausted
  | ConfigCompatChanged
  | EnvMutation
  | FiberSpawned
  | FiberYielded
  | FiberParked
  | FiberWoken
  | FiberCompleted
  | FiberDropped
  | Custom(string)
```

- 既定バリアントは runtime、CLI、LSP、CI が共有する監査カテゴリである。
- 文字列表現は `snake_case` に変換して `AuditEnvelope.metadata["event.kind"]` に記録する。
- `Custom(string)` は拡張用の逃げ道だが、組織内ガイドラインでも `snake_case` を推奨する。
- 表示・通知・report の経路は diagnostics 側の transport 契約へ従うが、event 種別と metadata 要件の正本は本章に置く。

| 確認する層 | 役割 | 読み合わせる契約 |
| --- | --- | --- |
| 公開`AuditEvent` | 事象の種別を表す | 上のバリアントと`Custom(string)` |
| `event.kind` | 種別の文字列表現をmetadataに記録する | 本節の命名と§7.2の名前空間 |
| envelope・付随情報 | 同一事象の情報を関連付けて転送する | §6、§7.1、diagnosticsのtransport契約 |

**公開型と内部のイベント記録。** 公開`AuditEvent`は、14個の引数を持たないconstructorと`Custom(string)`から成る15種類のsumである。`Custom`の文字列は値の所有権に含まれる。内部のtimestamp・category・envelope・extensionsを持つtransport recordを、同名の公開sumのfieldやABIとして読み替えない。

既定バリアントの文字列表現と、`Custom`に渡す文字列の推奨規約は区別する。公開値と内部ラベル・記録の変換、`event.kind`とmetadataキーの名前、所有権とconsumerへの接続は実行台帳F377で追跡する。

### 7.1 必須メタデータ規約

イベント種別に対応するキー集合を確認する。キーの要求、欠落を検出した場合の扱い、UUIDによる相関の補助を読み分ける。

| イベント | 必須メタデータ |
| --- | --- |
| `PipelineStarted` | `pipeline.id`, `pipeline.dsl_id`, `pipeline.node`, `timestamp` |
| `PipelineCompleted` | `pipeline.id`, `pipeline.dsl_id`, `pipeline.node`, `timestamp`, `pipeline.outcome`, `pipeline.count` |
| `PipelineFailed` | `pipeline.id`, `pipeline.dsl_id`, `pipeline.node`, `timestamp`, `error.code`, `error.message`, `error.severity` |
| `CapabilityMismatch` | `capability.id`, `capability.expected_stage`, `capability.actual_stage`, `dsl.node` |
| `AsyncSupervisorRestarted` | `async.supervisor.id`, `async.supervisor.actor`, `async.supervisor.restart_count` |
| `AsyncSupervisorExhausted` | 上記 + `async.supervisor.budget`, `async.supervisor.outcome` |
| `ConfigCompatChanged` | `config.source`, `config.format`, `config.profile`, `config.compatibility` |
| `EnvMutation` | `env.operation`, `env.key`, `env.scope`, `requested_by` |
| `FiberSpawned` | `fiber.id`, `fiber.parent`, `fiber.scheduler`, `fiber.effect_stack` |
| `FiberYielded` | `fiber.id`, `fiber.scheduler`, `fiber.resume_id`, `fiber.queue_depth` |
| `FiberParked` | `fiber.id`, `fiber.join.target`, `fiber.scheduler`, `fiber.queue_depth` |
| `FiberWoken` | `fiber.id`, `fiber.join.target`, `fiber.scheduler`, `fiber.resume_id` |
| `FiberCompleted` | `fiber.id`, `fiber.status`, `fiber.result_kind`, `fiber.elapsed_ms` |
| `FiberDropped` | `fiber.id`, `fiber.scheduler`, `fiber.resume_id`, `fiber.result_kind` |

- 必須メタデータが欠落した場合、`AuditPolicy.level >= Warning` では仕様違反として扱ってよい。
- `event.id` を UUID で付与する場合、同一事象を多チャネルで相関させやすい。

現行の `PipelineFailed` の必須キーは上表の7件である。フロントエンドは付加項目として `pipeline.outcome="failure"` も出力する。失敗時の処理件数を集計する契約を追加する場合は、途中で終了した入力を数える条件を F377 で確認する。

「仕様違反として扱ってよい」は、`AuditPolicy.level >= Warning`という条件付きの許可である。全levelで必ず送出を拒否する規則には変えない。`event.id`のUUID付与も、相関のための記述であり、すべてのイベントへの必須生成や`audit_id`との同一視を追加しない。値の型・空値/null・欠落、policy適用と診断/送出の順序は、§8とF376・F377で確認する。

### 7.2 DSL / Fiber 名前空間

名前空間と相関の責務をここで確認し、具体的な収集・表示・運用の手順はガイド・toolingと読み合わせる。

- DSL 由来イベントは `dsl.*` 名前空間を用い、`dsl.id`, `dsl.node`, `dsl.embedding.*` を必須にしてよい。
- Fiber 由来イベントは `fiber.*` 名前空間を用い、scheduler・resume・join の相関を辿れるようにする。
- これらの詳細な運用例は guide / tooling 側へ送ってよいが、名前空間自体の正本は本章とする。

| 対象 | 名前空間・情報 | 責務・条件 |
| --- | --- | --- |
| DSL由来イベント | `dsl.*`、`dsl.id` / `dsl.node` / `dsl.embedding.*` | 列挙した情報を必須にしてよい |
| Fiber由来イベント | `fiber.*`とscheduler・resume・join | 関連する実行や待合せを追跡できるようにする |
| 詳細な運用例 | ガイド・toolingで扱う手順 | 名前空間の正本は本章に置く |

`event.kind`の値と、metadataキーの接頭辞は役割を分けて照合する。snake_case表記とドット区切りの名前空間、公開バリアント・内部ラベル・producerの記録を名前だけで同一化しない。DSLの必須化の許可を全イベントへの一律義務へ変えず、Fiberの相関要件も任意へ弱めない。生成元・キー/値・記録先と全consumerへの写像はF377へ引き継ぐ。

## 8. `std.system.audit`: `AuditError` と `AuditPolicy`

送出の失敗、policyの値、監査事象の分類、公開操作を順に確認する。完成済みの`Diagnostic`を送出する面と、`AuditEvent`をfilterする面を読み分ける。

```reml
type AuditError = {
  kind: AuditErrorKind,
  message: string,
}

enum AuditErrorKind = Transport | Encoding | PolicyViolation

type AuditPolicy = {
  level: AuditLevel,
  include_patterns: List<string>,
  exclude_patterns: List<string>,
  retention_days: Option<u32>,
  anonymize_pii: bool,
}

enum AuditLevel = Off | Error | Warning | Info | Debug | Trace

enum AuditEventClassification = Mandatory | Suppressible | Internal

type AuditSink = fn(Diagnostic) -> Result<(), AuditError>

fn emit(diag: Diagnostic, sink: AuditSink) -> Result<(), AuditError>
fn apply_policy(event: AuditEvent, policy: AuditPolicy) -> Option<AuditEvent> // effect {audit}
fn with_context(event: AuditEvent, context: AuditContext) -> AuditEvent
fn audit_with_policy(event: AuditEvent, sink: AuditSink, policy: AuditPolicy) -> Result<(), AuditError> !{audit}
fn write_file(event: AuditEvent, directory: string, policy: AuditPolicy) -> Result<(), AuditError> !{audit, io}
```

| 型・分類 | 内容 | 確認する責務 |
| --- | --- | --- |
| `AuditError` / `AuditErrorKind` | `kind` / `message`と3種類の失敗分類 | 失敗理由を公開結果へ保持する |
| `AuditPolicy` | level・include/exclude・保持日数・匿名化の5field | policyの値と適用先を対応付ける |
| `AuditLevel` | `Off`から`Trace`までの6名 | 監査の制御と診断のseverityを分ける |
| `AuditEventClassification` | `Mandatory` / `Suppressible` / `Internal` | 中央registryでの分類とpolicyの関係を確認する |
| `AuditSink` | `Diagnostic`から`Result<(), AuditError>`を返すcallable | 公開入力/結果とsink実装の境界を保つ |

**公開型と内部実装。** `AuditError`と`AuditPolicy`は、それぞれ2field・5fieldのreadonly recordであり、record literalから構築する。`AuditSink`は互換なcallableと同じ型として扱うfunction aliasで、closureの環境を所有する。内部Rust traitや同名のtransport型を公開型・ABIへ読み替えない。readonlyな値の構築と、policyを適用する操作・callbackを呼ぶ操作も区別する。

**policyの制御と公開操作。**

- `AuditError` は送出失敗・エンコード失敗・ポリシー違反を収容する最小エラー面である。
- `AuditPolicy` は include/exclude とレベル制御、保持日数、PII 匿名化方針の正準入口である。

**中央registryの分類と抑止の境界。**

- 中央レジストリはイベント名の完全一致で `Mandatory`、`Suppressible`、`Internal` を判定する。発行側は分類を指定できない。登録例は `plugin_policy_updated` が `Mandatory`、`plugin_cache_hit` が `Suppressible`、`internal.counter` が `Internal` である。
- 未登録イベントは `Mandatory` とする。名前、ランタイムが記録したUTC時刻、ランタイムが確認できる発生元だけを送出する。利用者が付けた文脈、任意の本文、追加メタデータは省く。
- `Mandatory` は `AuditLevel.Off`、include/excludeパターン、発行元の属性にかかわらず送出する。`Suppressible` にはレベルとパターンを適用し、`Internal` は公開の送出先へ渡さない。全面抑止の `@no_audit` は撤回済みUnsupported名であり、成功artifactを生成しない。

**送出の正準入口。**

- `emit` は audit facade の最小公開面であり、sink 実装詳細は runtime 側に隠蔽する。
- `emit` の正準入力は`Diagnostic`と`AuditSink`である。旧Gate 5の`string -> ()` text event bridgeは内部のversioned compatibility symbolへ分離し、正準`emit`の署名または実装証拠として扱わない。

**filterとpayloadの分担。**

- `apply_policy` は `AuditEvent` に分類と匿名化を適用する。`audit_with_policy` と `write_file` は、保存先が保持日数を扱えるか確認した後に、分類と匿名化を適用して送出する。抑止されたイベントについては送出せず `Ok(())` を返す。
- `apply_policy` の入力と出力はevent registryで分類可能な `AuditEvent` である。`Diagnostic` はsinkへの送出payloadであり、このfiltering関数の対象型ではない。
- `audit_with_policy` は公開コールバックが返した `AuditError` を呼び出し元へ返す。公開 `AuditSink` コールバックには保持期間を設定する契約がなく、明示された `retention_days` を受けると、呼び出し前に `PolicyViolation` を返す。
- `write_file` は既存の専用ディレクトリにイベントごとのJSONファイルを作成する。正の `retention_days` を指定したレコードには、保存時刻からの日数をUTCの有効期限として記録する。既存ファイルのうち、この形式で保存されて期限が過ぎたレコードは、保存先を開くか書き込む際に除去する。保存先を開いていない間の定期削除は運用で行う。ゼロ日は `PolicyViolation`、ファイルへのアクセスや書き込みの失敗は `Transport` を返す。

**contextの所有権と匿名化。**

- `with_context` はowned `AuditEvent`へborrowed `AuditContext`の`domain`、`subject`、`metadata` snapshotを追加してowned eventを返す。contextの`sink`は呼び出しも消費もせず、既存event fieldを欠落させない。
- context snapshotは`AuditEvent`の公開constructor tagおよび`Custom(string)` payloadとは分離したowner追従sidecarに保持してよい。pattern matchingから観測できるsum形状を変えてはならず、最後のevent owner解放時にsnapshotも破棄する。
- `apply_policy`はMandatory分類を`Off`、include/exclude、levelより優先する。PII匿名化は通過するeventのcontext snapshotに対して行い、入力contextやsink ownerを変更しない。

**他の正本との境界。**

- diagnostics の severity や report 表示は diagnostics 節を参照し、本章では監査送出・絞り込み・匿名化の facade を扱う。

Mandatoryの抑止禁止、通過する値の匿名化、sinkへの送出結果は、別々の責務として照合する。policyを保持したことやfilterを通過したことだけで、匿名化・保持期間・callbackの失敗伝播・外部配送を確認済みとは扱わない。公開操作と内部経路、値・owner・sidecarの対応は実行台帳F378でF376・F377と追跡する。

### 8.1 facade と runtime 実装の関係

公開の呼出し契約、内部のsink実装、設定として保持する情報を分けて確認する。

- runtime 実装では `MetricAuditSink`, `IoAuditSink` などの trait / 実装を用いてよい。
- 公開仕様としては `AuditSink` facade を正準面とし、CLI / LSP / remote logging / file sink はその具体例として扱う。
- `RunConfig.extensions["audit"]` を使う場合、`envelope` と `policy` の双方を格納してよい。

| 層 | 役割 | 区別すること |
| --- | --- | --- |
| 公開`AuditSink` facade | 呼出し側が依存する入力・結果の契約 | 個別sinkの内部表現や提供状況 |
| runtimeのtrait / sink実装 | 公開面を具体的な送出先へ接続する | traitの存在と公開経路・consumerの動作 |
| `RunConfig.extensions["audit"]` | 使用する場合のenvelope・policy格納 | 設定値の保持と実際のpolicy適用・発行 |

格納の許可をすべてのRunConfigへの必須付与に変えない。公開callableから内部sinkへのadapter、設定の読出し・適用順序、失敗と所有権はF378で照合する。

## 9. `std.system.audit`: diagnostics との監査ログ統合

診断の生成経路が異なっても、公開監査面へ渡すときの相関語彙とenvelopeへの正規化を確認する。

- [`std.system`](reference.md) が構築・運搬した `Diagnostic` は、本章の `AuditEnvelope` と同じ分岐条件・関連キーを共有できるように設計する。
- `std.errors.result` の `tap_err`、`std.errors.option` の `tap_some`、`Option.match` / `Result.match` を経由して生成された診断でも、公開監査面へ出す際は本章の envelope へ正規化する。
- 診断と監査を別々の語彙で組み立てるのではなく、失敗理由、発生箇所、関連 capability を共通キーで保持することを優先する。
- 診断モデル、severity、transport 写像そのものは diagnostics 節を参照し、本章は監査相関と metadata 正規化の正本として読む。

| 確認する情報 | 正本・責務 | 読み合わせる境界 |
| --- | --- | --- |
| 診断の意味・severity・出力先への写像 | diagnosticsの契約 | 診断生成と完成済みpayload |
| 監査相関とmetadata正規化 | 本章のaudit契約 | 失敗理由・箇所・capabilityを共通キーで保持する |
| callback / matchを経由した診断 | 公開監査面へ出す際のenvelope正規化 | `tap_err` / `tap_some` / `Option.match` / `Result.match`の生成経路 |

元の失敗値、生成した診断、監査envelope、送出payloadを対応付けて読む。helper名やmessageの一致だけで相関の保持を判断せず、関連キー・元ソース・capabilityと、callback/所有権・policy/transportの接続をF374・F376・F378で追跡する。各経路の正規化を、独立した語彙や暗黙の送出成功へ置き換えない。

## 10. `std.system.audit`: 将来注記と共通正規化

本節では、相関情報の役割と将来拡張の案を分けて示す。次の宣言は将来案の整理用スケッチであり、現行の公開型や、そのまま実行する例を定義するものではない。現行の`AuditEnvelope`は§6、生成経路を揃える正規化方針は§10.1を参照する。

```reml
type AuditEnvelopeExtension = {
  event: AuditEvent,
  audit_id: Option<AuditId>,
  change_set: Option<ChangeSetRef>,
  metadata: Map<string, JsonValue>,
}
```

- 上記は既存の `AuditEnvelope` 本体を置き換えるものではなく、将来拡張で追加され得る監査 envelope 情報の整理用スケッチである。
- `audit_id` は診断、監査ログ、CI 集計を横断して同一事象を追跡するための識別子である。
- `change_set` は config migration、schema update、bulk rewrite などの変更単位を監査へ関連付けるための参照として使う。
- `audit_id` と `change_set` は現時点では高度運用向けの注記であり、全 API が必須で埋めることは要求しない。
- 将来の diagnostics 側 transport 拡張でも、相関語彙の正本は本章に残す。

| 読み分ける対象 | 位置付け | 確認する内容 |
| --- | --- | --- |
| 現行の`AuditEnvelope` | §6の公開契約 | `audit_id` / `change_set` / `capability` / `metadata`の型と構築方法 |
| 上記の`AuditEnvelopeExtension` | 将来案のスケッチ | 相関情報の役割を整理する。既存envelopeを置き換えない |
| 相関語彙と正規化 | 本章の共通方針 | 診断・監査・CIや将来transportで同じ事象・変更単位を追跡する |

スケッチ中の`AuditId` / `ChangeSetRef` / `JsonValue`を、§6の`Uuid` / `Json`と対応付ける具体的な型定義や変換は、このスケッチだけでは定まらない。現行型の別名や新しいcallableとして補わず、型・相関情報の保存・consumerへの接続を実行台帳F376・F379で照合する。`audit_id`は同一事象、`change_set`は上位の変更単位という役割の違いを保つ。

### 10.1 正規化方針

本節は、同じ相関情報を複数の生成経路で揃える方針を定める。共通の付与経路を使う規則と、将来の必須化に必要な条件の定義を分けて読む。

- `change_set`、`audit_id`、追加 metadata の付与は、diagnostic builder と監査 envelope で別々に実装せず、共通ヘルパまたは共通正規化層を経由する。
- `Option.match` / `Result.match` の戻り値に `AuditEvent` を載せる場合も、この正規化方針に従う。
- 将来、config migration や pipeline 監査で `change_set` を必須化する場合は、本章を正本として昇格条件を定義する。

| 対象・条件 | 方針 | 読み合わせる先 |
| --- | --- | --- |
| diagnostic builderと監査envelopeへの相関情報の付与 | 共通ヘルパまたは共通正規化層を経由する | §9の診断・監査統合と§6のenvelope契約 |
| `Option.match` / `Result.match`が`AuditEvent`を返す場合 | 同じ正規化方針に従う | §9のcallback・match経由の情報保存 |
| 将来、上位の監査フローで`change_set`を必須化する場合 | 本章を正本として昇格条件を定義する | §10の高度運用向け注記、§11.2の変更単位 |

共通正規化を求めることと、すべてのAPIへ相関情報の必須入力を追加することは分ける。helperの存在だけで全経路の情報保存や送出成功を検証済みにせず、fieldの対応・同名metadataの扱い・所有権とconsumerへの到達をF374・F376・F378・F379で追跡する。将来の昇格条件を、この節で新たに選ばない。

## 11. `std.system.audit`: collections 監査統合

本節は、collectionsの失敗を診断・監査へ渡す際の正本と責務を整理する。収集操作そのものの失敗意味論と、その失敗を監査上どう識別・関連付けるかを読み分ける。

- `std.collections.*` の `CollectError` は、`std.system.diagnostics` の bridge API を通じて本章の `AuditEnvelope` へ正規化する。
- collections 個別章は `DuplicateKey` や順序保証を定義するが、監査イベント名、`audit_id`、`change_set`、順序メタデータの命名は本章を正本とする。
- `Collections.audit_bridge` は互換名であり、長期的には diagnostics / audit 共通ヘルパへ統合してもよい。
- collections 側の失敗意味論は collections 章と diagnostics 節を参照し、本章では監査 metadata 名を固定する。

| 確認する対象 | 正本・参照先 | 本節との境界 |
| --- | --- | --- |
| `CollectError`のkind・公開情報と収集操作の順序保証 | [std.collections §5.1ほか](../collections/reference.md#51-公開収集結果エラー型) | `DuplicateKey`などの失敗意味論を監査側で再定義しない |
| 診断への変換と共通正規化 | diagnostics節、§9・§10.1 | 失敗・診断・envelope間で情報を対応付ける |
| イベント・相関・順序metadataの命名 | 本章、具体的なキーは§11.1・§11.2 | collections個別章ごとに別の監査語彙を定めない |

[std.collectionsの監査・差分との連携](../collections/reference.md#11-監査差分との連携)と同様に、失敗や監査情報の保持、診断への変換、実際の発行を分けて確認する。内部の差分helperやenvelopeを持つだけで監査ログの発行を保証しない。`Collections.audit_bridge`の互換名と統合の許可は保持し、具体的なAPIの登録・内部trailから公開envelopeへの射影・metadataの対応はF238・F264・F267・F379で照合する。

### 11.1 監査メタデータの最低要件

collections監査で用いる情報を、collectorの識別、失敗の分類、順序、衝突箇所に分けて読む。次の一覧は監査metadata名の正本であり、収集操作や公開失敗型の定義は[std.collections](../collections/reference.md)を参照する。

- `metadata["collections.collector"]`: `MapCollector`, `SetCollector`, `TableCollector`, `VecCollector` などの collector 名
- `metadata["collections.error_kind"]`: `duplicate_key`, `out_of_memory`, `ordering_conflict` などの失敗種別
- `metadata["collections.ordering"]`: `input_order`, `sorted_key_order`, `insertion_order`
- `metadata["collections.conflict_key"]`: 重複キーや失敗要素の表示用表現

| キー | 識別する情報 | 読み合わせる内容 |
| --- | --- | --- |
| `collections.collector` | どのcollectorの情報か | 公開collector名と内部ラベルからの射影 |
| `collections.error_kind` | どの種類の失敗か | `CollectError.kind`と監査用の失敗種別の対応 |
| `collections.ordering` | 入力順・キーのソート順・挿入順 | 操作の順序保証と変換前後の順序 |
| `collections.conflict_key` | どのキー・要素で失敗したか | 元の失敗情報と表示用表現の対応 |

collector名・失敗種別の「など」は例示を表す。監査用の文字列を、公開constructorの綴りや内部`collector.*`キーとそのまま同一視しない。また、最低要件という一覧と各操作への付与条件を読み合わせ、失敗のない場合の`error_kind` / `conflict_key`、該当値がない場合の省略・null・代替値をここで新たに選ばない。これらの型・付与対象・射影は実行台帳F264・F379・F380で照合する。

`Iter.collect_map` と `Iter.collect_table` の成功時、`AuditEnvelope.metadata` は collector 名と順序を JSON の文字列値として持つ。両操作と `Map.from_pairs` の重複時は、collector 名、`duplicate_key`、および `CollectError.key` が `Some` の場合は同じ表示用表現を JSON の文字列値として持つ。重複時の順序と成功時の失敗種別・衝突キーのエントリは省略する。値は `std.collections.map.get` で `Option<Json>` として取得できる。 [Map と Table の収集結果](../collections/reference.md#514-collect_map-current-runtime-abi)

ネイティブの `Iter.try_collect` が列自体の障害を返すと、`CollectError.audit.metadata` は `collections.error_kind = "iterator_failure"` と `iterator.kind`、`iterator.stage.required`、`iterator.stage.mode`、`iterator.stage.actual`、`iterator.stage.source` を JSON の文字列値として持つ。`iterator.stage.source` はステージを観測した収集入口を表す。列が capability を持つ場合は `AuditEnvelope.capability` に保持する。元の障害の詳細は `CollectError.detail` で取得できる。 [短絡収集の失敗](../collections/reference.md#191-stdcollectionsitertry_collect)

### 11.2 `change_set` / `audit_id` の扱い

変更全体への関連付け、同一失敗の追跡、順序変化の記録は、それぞれ異なる目的を持つ。

- `change_set` は collections 変換そのものではなく、設定差分・データマイグレーション・DSL 正規化など上位の変更単位に紐づける。
- `audit_id` は `Diagnostic` と `AuditEnvelope` を横断して同一収集失敗を追跡する識別子として付与する。
- `table_to_map` など順序変化を伴う変換では、成功時でも `metadata["collections.ordering"]` を残し、失敗時だけでなく監査上の再現性確保に使う。

| 対象 | 関連付け・記録の目的 | 条件・境界 |
| --- | --- | --- |
| `change_set` | 上位の変更単位に収集処理を結び付ける | 個々のcollections変換そのものを変更単位と同一視しない |
| `audit_id` | 診断とenvelopeで同じ収集失敗を追う | 別々の記録を同一事象として対応付ける |
| `collections.ordering` | 順序が変わる変換の再現性を確保する | `table_to_map`などでは成功時にも残す |

§10の高度運用向け注記と、本節が指定する相関・成功時記録の条件を読み合わせる。上位変更単位との接続、同一失敗へのID付与・共有範囲、変換の入力側と出力側のどちらの順序を値へ写すかはF379・F380で追跡する。内部helperがキーを並べ替えることだけを、公開APIの所有権や監査metadataの保存・発行の証拠にしない。変換APIの所有権・公開面は[`std.collections`](../collections/reference.md)のF272・F274との照合を引き継ぐ。

## 12. `std.system.audit`: Platform 監査コンテキスト

長時間にわたるplatform / syscall監査では、複数イベントで共有する文脈と、イベントごとの情報を分けて扱う。次は公開型・操作の宣言断片であり、contextをrecord literalで構築する例ではない。

```reml
type AuditContext = {
  domain: string,
  subject: string,
  sink: AuditSink,
  metadata: Map<string, Json>,
}

fn new_context(domain: string, subject: string, sink: AuditSink) -> Result<AuditContext, AuditError>
fn with_metadata(ctx: AuditContext, metadata: Map<string, Json>) -> AuditContext
fn log(ctx: AuditContext, event: string, payload: Json) -> Result<(), AuditError>
```

`AuditContext`はoperation生成専用のnominal readonly recordである。`new_context`が有効なsinkを持つ値を生成し、raw record literalからは構築しない。`domain` / `subject`は空でなく、公開4fieldは読み取りに用いる。contextはimmutableなowned aggregateとしてsink・文字列・Map/Jsonの所有権を同じlifetimeで保持し、generic ARCの最終dropで入れ子のownerを一度だけ解放する。これは既存のP13-028の型契約であり、内部Rustのmetadataだけを持つcontextや、providerごとの一時的なsnapshotとは区別する。

| 操作 | 役割 | 宣言上の結果 |
| --- | --- | --- |
| `new_context` | domain・subject・sinkからcontextを作る | `Result<AuditContext, AuditError>` |
| `with_metadata` | 渡したmetadataで置き換えた新しいcontextを作る | 更新結果の`AuditContext` |
| `log`（将来候補） | contextを使ってevent・payloadを監査へ渡す | `Result<(), AuditError>` |

**Platform監査の適用条件。** 次の規則は、contextの共有、最低限のキー、capability検証時の追加情報、欠落時の診断をそれぞれ定める。

- 長時間継続する platform / syscall 監査では `AuditContext` を使い、複数イベント間で同じ subject と metadata を共有する。
- `std.platform.system.*` が出力する最低限の監査キーは `platform.api`, `platform.code`, `platform.target`, `platform.callsite` である。
- capability 検証を伴う場合は `platform.capability`, `platform.stage.required`, `platform.stage.actual` を追加する。
- 必須キーが欠落した場合は `platform.audit.missing_key` を warning 以上で扱ってよい。
- OS 固有 API の意味論や可用性は `std.platform.*` を参照し、本章では監査 context と key naming を正本とする。

| 条件・対象 | 記録・診断の規則 | 読み分ける境界 |
| --- | --- | --- |
| `std.platform.system.*`の監査出力 | `platform.api` / `platform.code` / `platform.target` / `platform.callsite`を含める | contextを持つことと、各イベントへキーを付与すること |
| capability検証を伴う場合 | `platform.capability` / `platform.stage.required` / `platform.stage.actual`を追加する | capability名、要求Stage、実際のStage |
| 必須キーが欠落した場合 | `platform.audit.missing_key`をwarning以上で扱ってよい | 診断を許可する条件と、常に警告・拒否するという保証 |

OS直アクセスと上位facadeの関係は[std.platform §2.4・§3.9](../platform/reference.md#39-監査メタデータ境界)を読み合わせる。本章が監査contextと命名の正本であることを、OS固有APIの利用可能性や全providerの送出完了へ広げない。具体的なキーの型・値、callsiteや元ソースとの対応、未取得コードの扱い、context操作からsinkまでの所有権・失敗・metadata保存をF374・F378・F380で照合し、テスト用record生成を全経路の実証としない。

## 13. `std.system.audit`: プライバシー保護とセキュリティ

本節は、診断情報のredaction（秘匿化）とセキュリティイベントの監査面を扱う。型・操作の宣言、外部送出前の適用順序、検出器や組織別ポリシーの委譲先を分けて読む。次は宣言断片であり、検出・置換・送出が完了したことを示す実行例ではない。

```reml
enum PiiType = Email | PhoneNumber | CreditCard | SocialSecurityNumber | Custom(string)

type RedactPolicy = {
  pii_types: List<PiiType>,
  replacement: string,
  preserve_structure: bool,
}

type SecurityEvent = {
  event_type: SecurityEventType,
  user_id: Option<string>,
  resource: Option<string>,
  outcome: SecurityOutcome,
  timestamp: Timestamp,
}

enum SecurityEventType = Login | Logout | DataAccess | PermissionChange | ConfigModification
enum SecurityOutcome = Success | Failure(string) | Suspicious(string)

fn detect_pii(text: string) -> List<(PiiType, Span)>
fn redact_pii(diag: Diagnostic, policy: RedactPolicy) -> Diagnostic
fn security_audit(event: SecurityEvent, sink: AuditSink) -> Result<(), AuditError>
```

| 操作 | 入力・結果 | 役割 |
| --- | --- | --- |
| `detect_pii` | textから`List<(PiiType, Span)>`を返す | 検出した種類と位置を表す |
| `redact_pii` | `Diagnostic`と`RedactPolicy`から`Diagnostic`を返す | policyに従うredactionの境界 |
| `security_audit` | `SecurityEvent`と`AuditSink`から`Result<(), AuditError>`を返す | セキュリティイベントを監査面へ渡す |

- `AuditPolicy.anonymize_pii = true` の場合、外部の保存先やコールバックへ渡す前に、登録イベントのcontextを匿名化する。subject、個人識別情報を示すキーの値、文字列中のメールアドレスや電話番号などに該当する部分を秘匿化する。未登録イベントは監査に必要な3項目に絞る。
- `detect_pii` / `redact_pii` の詳細な検出器や組織別ポリシーは guides / security 運用へ委ね、本章では型と適用順序だけを固定する。
- `security_audit` は認証・権限・設定変更などのセキュリティイベントを `AuditEnvelope` と同じ sink 面へ流す最小 helper である。
- diagnostics への表示や通知の仕方ではなく、redaction と security event の監査面だけを本章で扱う。

`anonymize_pii = true`という条件と「外部transportへ渡す前」という順序を対応付ける。検出器の詳細を運用へ委ねることと、この適用順序を任意にすることは別である。`Span`の位置規約、検出対象・置換範囲、`preserve_structure`が保つ具体的な構造、同じsinkへ渡す情報と失敗時の扱いは実行台帳F378・F381で照合する。privacyフラグの付与だけを、元の情報が秘匿化された証拠にしない。

## 14. `std.system.audit`: 差分・FFI 監査テンプレート

差分をenvelopeへ関連付ける操作と、FFI監査で残すmetadataを別々に確認する。次の3署名は公開契約の宣言断片であり、同名の内部helperの物理署名や実行結果をそのまま示すものではない。

```reml
fn from_change(change: Change) -> AuditEnvelope
fn merge_envelope(base: AuditEnvelope, extra: AuditEnvelope) -> AuditEnvelope
fn record_change_set<T>(value: T, diff: ChangeSet) -> Result<T, Diagnostic>
```

| 操作 | 宣言上の接続 | 結果 |
| --- | --- | --- |
| `from_change` | `Change`から監査envelopeを作る | `AuditEnvelope` |
| `merge_envelope` | 二つのenvelopeを統合する | `AuditEnvelope` |
| `record_change_set<T>` | 値と`ChangeSet`を受け取る | 成功時は`T`、失敗時は`Diagnostic` |

- `from_change` / `record_change_set` は Config / Data 側の差分を `AuditEnvelope.change_set` へ接続する最小 helper である。
- FFI 呼び出し監査では `metadata["ffi"]` に `event`, `library`, `symbol`, `effect_flags`, `status` を必須で残す。
- capability 検証やラッパ呼出しを伴う場合は `capability`, `capability_stage`, `wrapper` を追加する。
- build / bindgen 監査では `metadata["ffi.bindgen"]` または `metadata["ffi.build"]` に `event`, `status`, `input_hash` を必須で残し、`tool_version`, `manifest_path`, `duration_ms` などは任意でよい。
- FFI 監査の ABI 詳細やラッパ固有 metadata は [`std.interop`](../interop/reference.md) を正本とし、本章ではテンプレートと命名規則だけを固定する。

| 監査の対象・条件 | 格納先 | 必須・追加・任意の情報 |
| --- | --- | --- |
| FFI呼び出し | `metadata["ffi"]` | `event` / `library` / `symbol` / `effect_flags` / `status`は必須 |
| capability検証やラッパ呼出しを伴う場合 | FFI呼び出しのmetadata | `capability` / `capability_stage` / `wrapper`を追加する |
| build / bindgen監査 | `metadata["ffi.bindgen"]`または`metadata["ffi.build"]` | `event` / `status` / `input_hash`は必須 |
| build / bindgenの補足情報 | 同上 | `tool_version` / `manifest_path` / `duration_ms`などは任意 |

`Change` / `ChangeSet`、§6のenvelope、Config / Data側の差分モデルを対応付け、同名型やJSONの存在だけで互換とみなさない。内部helperの入力・戻り値、envelope統合の同名metadataや相関情報の優先順位、FFI各経路の条件付きキー・hash・statusの写像と送出はF379・F381で照合する。本節では新しい衝突規則・既定値やABIを選ばず、FFI固有の所有権・効果・ラッパ詳細は[`std.interop`](../interop/reference.md)へ委ねる。

## 15. `std.system.audit`: ガイドへ委ねる運用詳細

仕様で共通に固定する情報と、具体的な運用・検証手順を置く場所を読み分ける。

- DSL オーケストレーションの監視ベースライン、メトリクス閾値、CLI / LSP ダッシュボード表示は仕様本体では固定しない。
- CLI エラー報告のサンプル JSON / NDJSON、golden 更新手順、`libraries/std/diagnostics/tests/examples/` の検証フローは guides / tooling の責務とする。
- 本章に残すのは `AuditEvent`, `AuditEnvelope`, 共通 metadata 名、最小 helper までとし、大きな運用例はガイドを正本とする。

| 読む目的 | 正本・案内先 | 責務 |
| --- | --- | --- |
| 型・共通metadata・最小helperの契約を確認する | 本章の各節 | 条件・型・適用順序と命名を確認する |
| CLI報告やgolden更新の手順を確認する | [診断formatガイド](../../../docs/guides/tooling/diagnostic-format.md)、[診断サンプルのREADME](../diagnostics/tests/examples/README.md) | JSON / NDJSON、回帰確認、サンプルの実行・更新を扱う |
| 監査・メトリクスの収集運用を確認する | [監査・メトリクス運用ガイド](../../../docs/guides/tooling/audit-metrics.md) | 集計・突合・成果物管理の手順を扱う |

運用の委譲先を示すことは、本章の型・順序・必須キーを任意にすることではない。ガイドやgoldenに残る旧版・旧章名の記録は、現行writerや全経路の実証と区別する。仕様・ガイド・fixture・実際のconsumerの同期はF374・F375・F381で追跡し、大きな例や更新手順を本文の最小契約へ混在させない。

## 16. `std.system.config`: 基本責務

本節は、実行時にどの設定を有効にするかを定める。ファイルの外部表現、schemaの定義、migrationの計画とは責務を分け、互換プロファイルの選択・出所の解決・実行時への反映を順に読む。

- 実行時設定の有効値決定は、現在は `std.system.config` 名前空間で扱う。
- 本章の `std.system.config` 側責務は、互換プロファイル、source merge、実行時反映、差分適用を定義する点にある。
- `reml.toml` などの外部表現そのものは [`std.encode`](../encode/reference.md) の `std.encode.manifest.*` 側を正本とする。
- schema 本体、change set、migration plan、quality stats は本章から外し、`std.encode.schema.*` と `std.db.migration.*` へ分離する。

| 確認する対象 | 正本 | 本章との境界 |
| --- | --- | --- |
| 実行時設定の有効値・source merge・反映・差分適用 | `std.system.config` | 本節以降で選択・解決・反映の契約を読む |
| `reml.toml`などの外部表現 | [`std.encode`](../encode/reference.md)の`std.encode.manifest.*` | 外部形式の定義と、実行時の有効値決定を分ける |
| schema・差分モデル・migration・品質情報 | `std.encode.schema.*` / `std.db.migration.*` | 本章で型やモデルを再定義せず、接続先を読み合わせる |

次の宣言では、互換設定とlayer、解決への入力、解決済みの結果を読み分ける。`ConfigFormat`などのclosed sumは選択肢を表し、`ConfigSource`の宣言順から解決優先順位を推測しない。

```reml
type ConfigCompatibility = {
  trivia: ConfigTriviaProfile = ConfigTriviaProfile.strict_json,
  trailing_comma: TrailingCommaMode = TrailingCommaMode.Forbid,
  unquoted_key: KeyPolicy = KeyPolicy.Forbid,
  duplicate_key: DuplicateKeyPolicy = DuplicateKeyPolicy.Error,
  number: NumberCompatibility = NumberCompatibility.Strict,
  feature_guard: Set<string> = {},
}

type CompatibilityLayer = {
  compatibility: ConfigCompatibilityOverrides,
  profile_label: Option<string>,
}

type ConfigCompatibilityOverrides = {
  trivia: Option<ConfigTriviaProfile>,
  trailing_comma: Option<TrailingCommaMode>,
  unquoted_key: Option<KeyPolicy>,
  duplicate_key: Option<DuplicateKeyPolicy>,
  number: Option<NumberCompatibility>,
  feature_guard: Option<Set<string>>,
}

type ConfigCompatibilitySources = {
  trivia: ConfigSource,
  trailing_comma: ConfigSource,
  unquoted_key: ConfigSource,
  duplicate_key: ConfigSource,
  number: ConfigSource,
  feature_guard: ConfigSource,
  profile_label: ConfigSource,
}

enum ConfigFormat = Json | Toml
enum ConfigSource = Cli | Env | Manifest | Default
enum DuplicateKeyPolicy = Error | LastWriteWins | CollectAll
enum KeyPolicy = Forbid | AllowAlpha | AllowAlphaNumeric
enum NumberCompatibility = Strict | AllowLeadingPlus | AllowHexFloat
enum TrailingCommaMode = Forbid | Arrays | Objects | ArraysAndObjects

type ResolveCompatOptions = {
  format: ConfigFormat,
  stage: StageId,
  cli: Option<CompatibilityLayer>,
  env: Option<CompatibilityLayer>,
  manifest: Option<CompatibilityLayer>,
}

type ResolvedConfigCompatibility = {
  format: ConfigFormat,
  source: ConfigSource,
  profile_label: Option<string>,
  compatibility: ConfigCompatibility,
  sources: ConfigCompatibilitySources,
}

fn compatibility_profile_for_stage(format: ConfigFormat, stage: Stage) -> ConfigCompatibility
fn resolve_compat(options: ResolveCompatOptions) -> ResolvedConfigCompatibility
fn with_compat(cfg: RunConfig, compat: ConfigCompatibility) -> RunConfig
```

**選択・解決・反映の責務。** 宣言した操作は次の3段階を受け持つ。結果の型と、それを生成・保持する権限は下の規則を読み合わせる。

- `compatibility_profile_for_stage` は `std.system.config.compat` 側の責務である。
- `resolve_compat` は `CLI > Env > Manifest > Default` の優先順位を扱う `std.system.config.resolve` 側の責務である。
- `with_compat` は parser / CLI / LSP / runtime bridge へ設定を流す `std.system.config.apply` 側の責務である。
- 互換モードの変更は監査ログで出所を追跡できる必要があり、`std.system.audit` と連携する。
- `CompatibilityLayer` は利用者が構築できるreadonly recordである。 `ConfigCompatibilityOverrides` の各項目で `None` は未指定、`Some` は明示した値を表す。 `profile_label` はその層のラベルを保持する。
- `ConfigFormat`、`ConfigSource`、`DuplicateKeyPolicy`、`KeyPolicy`、`NumberCompatibility`、`TrailingCommaMode`は上記caseだけを持つclosed sumである。runtimeの`ConfigCompatibilitySource`は`ConfigSource`の内部provider名であり、公開型名にはしない。
- `ConfigSource`のconstructor順は解決優先順位を表すものではない。解決処理は常に`Cli > Env > Manifest > Default`を明示的に適用する。
- `ResolveCompatOptions` は利用者が構築できるreadonly recordで、3つの任意layerを保持する。 `ResolvedConfigCompatibility` は実効値を `compatibility`、項目ごとの採用元を `sources` に持つ。 `source` は設定に値を提供した最上位の出所を表す。

| 操作 | 責務 | 読み取る接続 |
| --- | --- | --- |
| `compatibility_profile_for_stage` | format・Stageに応じた互換設定の選択 | `std.system.config.compat` |
| `resolve_compat` | 出所の優先順位に従う互換設定の解決 | `std.system.config.resolve`、入力optionsと解決結果 |
| `with_compat` | parser / CLI / LSP / runtime bridgeへ設定を流す | `std.system.config.apply`と`RunConfig` |

利用者が構築するlayer・optionsと、解決操作が生成する結果を区別する。内部provider名、nested ownerの保持、設定を格納する処理と各consumerで適用する処理、監査での出所追跡は別々に照合する。これらとsource mergeの具体的な粒度は実行台帳F382へ引き継ぎ、内部recordやhelperの存在だけで公開契約の全経路を実証済みにしない。

### 16.1 命名対応と既定プロファイル

次の表は、Stageから選ぶ操作、文字列名で解決する操作、旧導線と正準署名の対応を示す。同じ`compatibility_profile`表記でも、引数の種類と操作の役割を読み分ける。

| 仕様での表記 | 実装正準 | 位置付け |
| --- | --- | --- |
| `compatibility_profile(format, stage)` | `compatibility_profile_for_stage(format, stage)` | Stage 起点の正準 API |
| `compatibility_profile(name)` | `compatibility_profile(name)` | 文字列名解決の補助 API |
| `resolve_compat(cfg, format)` | `resolve_compat(options: ResolveCompatOptions)` | 旧導線を薄い wrapper で吸収 |

- `config_compatibility.default()` は `Stage.Stable` 前提の厳格プロファイルを返す。
- `config_compatibility.stable(format)` は `compatibility_profile_for_stage(format, Stage.Stable)` と等価である。
- `Stage` は `StageId` の型別名である。`Stage.Stable` と `StageId.Stable` は同じ構築子を表し、パターンでも両方の表記を使える。
- callable pathは`config_compatibility.*`を正準名とする。`ConfigCompatibility.*`はM0互換aliasとしてM4 major reviewまで同じschemeへforwardする。型名`ConfigCompatibility`自体は変更しない。
- 互換モードを緩和した場合は `AuditEvent.ConfigCompatChanged` を記録し、`config.source`、`config.format`、`config.profile` を監査 metadata へ保存する。

引数なしの`default()`、formatを受け取る`stable(format)`、任意Stageから選ぶ操作を区別する。正準callableと互換aliasの対応は、型名そのものの変更とは別である。M4までのforward、format・Stage別のprofile、緩和の判定と監査metadataへの転写をF19・F382で照合し、内部の既定値やalias一覧だけから公開面の廃止・新しいprofile・監査発行を決めない。

### 16.2 解決順序と feature guard

`resolve_compat` は項目ごとに `CLI > Env > Manifest > Default` を適用する。上位で未指定の項目は下位から引き継ぐ。 `feature_guard` は集合全体を置き換え、空集合も明示値となる。

CLIは `--config-format` と `--config-compat` で形式とプロファイルを選ぶ。 `--config-override duplicate_key=error` のように項目を指定できる。 `--config-override feature_guard=` は空集合を表す。

環境変数は `REML_CONFIG_FORMAT`、`REML_CONFIG_COMPAT`、`REML_CONFIG_TRIVIA`、`REML_CONFIG_TRAILING_COMMA`、`REML_CONFIG_UNQUOTED_KEY`、`REML_CONFIG_DUPLICATE_KEY`、`REML_CONFIG_NUMBER`、`REML_CONFIG_FEATURE_GUARD` を受け付ける。featureはコンマで区切り、空の値は空集合を表す。 `trivia` はJSONのレコードで指定する。

プロファイルを選ぶと、その形式の項目一式が指定される。同じ出所の個別指定はプロファイルの値を上書きする。各プロファイルは対応形式に適用される。明示値が不正な場合は、その値を使う優先順位にかかわらず `config.compat.option_invalid` に指定元と項目を示す。

`feature_guard` の実効値を `RunConfig.extensions["config"].features` に保持する。ガードが明示されているときは、選択しうる肯定形の `@cfg(feature: ...)` が要求するfeatureを、ターゲットの有効集合と互換設定に照合する。`not` や `any` による任意の選択肢は必須featureに含めない。

ターゲットに不足があれば全Stageで `config.feature.mismatch` をエラーとする。互換設定だけに不足があれば `Beta` と `Stable` ではエラー、`Experimental` では警告にする。診断は両方の差集合を保持する。

例として、マニフェストの `trailing_comma = "arrays"` とCLIの `--config-override duplicate_key=error` は同時に有効になる。CLIの設定出力と監査では `compatibility_sources` が項目ごとの採用元を示す。

## 17. `std.system.config`: 実行 API

設定値の読み込み・検証、差分の取得、差分の適用を、入力・結果・所有権に分けて読む。次はgenericな公開操作の署名であり、`Schema<T>`による型付きの実行と、失敗・差分を受け取る側の契約を読み合わせる。

```reml
fn load<T>(path: Path, schema: Schema<T>) -> Result<T, Diagnostic>            // `effect {io, config}`
fn parse_yaml_stream<T, R>(reader: BufferedReader<R>, schema: Schema<T>) -> Result<T, Diagnostic> // `effect {io, io_blocking, config}`
fn validate<T>(value: T, schema: Schema<T>) -> Result<(), Diagnostic>         // `@pure`
type ConfigComparison<T> =
  | Unchanged
  | Changed(ConfigPatch<T>)

fn compare<T>(old: T, new: T, schema: Schema<T>) -> Result<ConfigComparison<T>, Diagnostic>
fn apply_diff<T>(value: T, patch: ConfigPatch<T>, schema: Schema<T>) -> Result<T, Diagnostic> !{config}
fn encode_patch<T>(patch: ConfigPatch<T>, encode: (T) -> Result<Json, Diagnostic>) -> Result<string, Diagnostic>
fn decode_patch<T>(
  text: string, schema: Schema<T>,
  decode: (Json) -> Result<T, Diagnostic>, encode: (T) -> Result<Json, Diagnostic>
) -> Result<ConfigPatch<T>, Diagnostic>
fn patch_changes<T>(patch: ConfigPatch<T>, encode: (T) -> Result<Json, Diagnostic>) -> Result<ChangeSet, Diagnostic>
```

- `compare` は同じ値なら `Ok(ConfigComparison.Unchanged)`、差分があれば `Ok(ConfigComparison.Changed(patch))` を返す。失敗は `Err(Diagnostic)` を返す。比較に渡す値は不変のスナップショットとして共有できるデータとし、変更可能な値や未対応のハンドルは診断を返す。
- `apply_diff` は現在値を消費し、パッチの型、スキーマ記述の同一性、比較時の元の値との等しさを順に照合する。型不一致は `config.patch.type_mismatch`、スキーマ不一致は `config.patch.schema_mismatch`、現在値との競合は `config.apply_diff.conflict` を返す。成功時は新しい値を返す。入力への変更は行わない。
- `ConfigPatch<T>` は不透明型であり、比較前後の不変値を保持する。 `patch_changes` はレビューや監査用の `ChangeSet` を返す。版1の差分は、設定全体を表す空のキーパスに対して比較前後のJSON値を1件の更新として記録する。
- `encode_patch` はJSON文書を返す。版1のフィールドは `format`、`type_id`、`schema_sha256`、`before`、`after` とする。 `format` は `"reml.config.patch/1"`、`type_id` は具体化済みの型識別子を16桁の小文字16進数で表した文字列、`schema_sha256` はキー順を正規化したスキーマ記述のSHA-256である。値の変換は呼び出し側が型付きの関数で指定する。
- `decode_patch` は文書の形、版、型とスキーマを照合した後、両方の値を読み戻す。再符号化で保存されたJSON値と一致することと、復元値に差分があることを確かめる。変換関数の `Err` は呼び出し元へ返す。適用の際は、読み戻し後に現在値をもう一度確認する。
- `load` は `audit_id` と `change_set` を保持した `Diagnostic` を返せる。 `parse_yaml_stream` は `BufferedReader<R>` と渡された `Schema<T>` の実行可能な変換から値を構築する。静的な型識別子と値の変換はそれぞれ独立に検証する。

### 17.1 パーサ診断と監査の接続

本節は、parse失敗の診断化、差分由来の警告、CLIでの監査policy適用を接続する。診断の生成・情報保持・policyの適用をそれぞれ確認する。

- `load` と `validate` は解析や検証の失敗を `Diagnostic` に正規化する。パッチの読込と適用の診断には失敗した項目を含める。
- `ChangeSet` 由来の警告は `Diagnostic.code = "config.diff.*"` 名前空間で管理し、`AuditEnvelope` を共有する。
- CLI は `RunConfig.extensions["audit"].policy` を参照し、本番環境で必要な監査ポリシーを自動適用する。

| 接続する処理 | 規則 | 確認する情報 |
| --- | --- | --- |
| parse失敗からの診断化 | `from_parse_error`系で`Diagnostic`へ正規化する | 元の失敗・ソース位置・構造化情報 |
| `ChangeSet`由来の警告 | `config.diff.*`のcodeで管理し、`AuditEnvelope`を共有する | 診断・差分・監査の対応 |
| CLIの監査policy適用 | audit extensionのpolicyを参照し自動適用する | 必要なpolicyの決定と、適用後の監査情報 |

同じcodeやmessageが得られることと、元の失敗・差分・監査相関が保持されることを分けて読む。共通診断のfieldは[std.errors §8.1](../errors/reference.md#81-diagnostic-完全構造)、transportと監査policyは本章§4・§8・§9を読み合わせる。生成経路ごとの`from_parse_error`接続、policyの取得・適用時点、相関キーと外部送出までの保存はF374・F376・F378・F383で追跡する。

## 18. `std.system.config`: Config 診断拡張

本節は、設定の問題を説明する情報を診断拡張へ写す際の規約を定める。出所、箇所、互換設定、feature、差分、snapshotを読み分ける。

- Config 関連 API は `Diagnostic.extensions["config"]` に `ConfigDiagnosticExtension` を格納する。
- `source` は問題のある項目の採用元を示す。不正な明示値では、その値の入力元を示す。
- `key_path`, `manifest_path`, `compatibility`, `feature_guard`, `diff`, `snapshot` を保持し、CLI / LSP / audit が同じ粒度で問題を提示できるようにする。
- `ConfigDiagnosticExtension`と`FeatureGuardDigest`の型定義は`std.errors.diagnostic` / `std.system.diagnostics`を正本とする。`ConfigSource`のclosed sum定義は16節を正本とし、本節はdiagnostic fieldへの適用規約を定める。

次のhelper記述は、contextとissueから拡張情報へ写す内容を示す。型名やfieldの対応、生成経路の接続を確認するために読み、記述だけでAPI登録・全fieldの保存・実行が検証済みとは扱わない。

| 情報のまとまり | helperで対応付けるfield | 照合する内容 |
| --- | --- | --- |
| 出所・選択profile | `source` / `profile` | contextと`resolve_compat`の出所・profile |
| 問題の箇所・入力 | `manifest_path` / `key_path` / `snapshot` | 元の入力と問題箇所の対応 |
| 互換設定 | `compatibility`内の`format` / `profile` / `stage` | 適用した互換条件のdigest |
| featureの整合 | `feature_guard` | issueが持つ要求・不一致情報 |
| schema・差分 | `schema` / `diff` | schemaの識別子と差分の要約 |

```reml
fn config_extension_from_ctx(ctx: ConfigLintContext, issue: ConfigIssue) -> ConfigDiagnosticExtension =
  ConfigDiagnosticExtension {
    source: ctx.source,
    manifest_path: ctx.manifest_path,
    key_path: issue.key_path,
    profile: ctx.profile,
    compatibility: ctx.compatibility.map(compat =>
      ConfigCompatibilityDigest {
        format: compat.format,
        profile: compat.profile,
        stage: compat.stage,
      }),
    feature_guard: issue.feature_guard,
    schema: issue.schema_id,
    diff: issue.diff_summary,
    snapshot: ctx.snapshot,
  }
```

helperの`source`を転写する処理と、元のcontextが解決結果の出所に一致することを、それぞれ確認する。型の正本への参照、digestと生の値、Optional値の欠落・null、snapshotの位置・内容、CLI / LSP / auditへの粒度の保存をF374・F375・F382・F383で照合する。内部の文字列・固定snapshot・JSON objectを、ここで新しい公開型や既定値として採用しない。

## 19. `std.system.config`: encode / schema との境界

本節は、設定の解決・反映と、その入力モデルや変更計画を扱う制度との境界をまとめる。設定値を変える処理、schemaを定義する処理、migrationを実行する処理を読み分ける。

- manifest / schema の内容モデル自体は [`std.encode`](../encode/reference.md) を正本とし、本章は runtime へ注入される config 解決・反映規約だけを扱う。
- migration plan や rollback 実行の責務は [`std.db`](../db/reference.md) を参照し、設定変更と migration 実行は別の制度 API として分離する。
- capability / Stage / provider registry と結びつく設定導線は、本章後半の `std.system.runtime` を参照する。

| 確認する対象 | 正本・参照先 | 本章との境界 |
| --- | --- | --- |
| manifest / schemaの内容モデル | [`std.encode`](../encode/reference.md) | モデルの定義と、runtimeへ渡す設定の解決・反映を分ける |
| migration plan / rollbackの実行 | [`std.db`](../db/reference.md) | 設定変更とmigration実行を別の制度APIとして扱う |
| capability / Stage / provider registryとの接続 | 本章後半の`std.system.runtime` | 設定の導線と、実行基盤側の検証・登録を読み合わせる |

参照先の章では、型・意味論に加えてpackageへの配置、互換面、featureやtargetの条件も確認する。責務の所属だけから物理providerや全targetでの利用可能性を推測しない。config・schema・migration・registryをまたぐ情報保存と実行条件は実行台帳F382・F383・F384へ引き継ぐ。

## 20. `std.system.runtime`: 位置付けと初期 API 範囲

実行基盤を構成・検証する面と、その状態を参照・観測する面を分けて読む。本章後半は、この二つの正規公開面と内部実装の境界を定める。

- `std.system.runtime` は Capability Registry、Stage 検証、security / sandbox gate、bridge facade を扱う正規公開面である。
- `std.system.inspect` は runtime 状態参照、統計、profiling、debug、observability 読み取り面を扱う正規公開面である。
- `Runtime.Capability.*` や `Backend.Runtime.*` は内部実装であり、本章から直接公開しない。

| 面 | 扱う役割 | 読み分ける境界 |
| --- | --- | --- |
| `std.system.runtime` | registry・Stage検証・security / sandbox・bridge | 実行基盤を扱う公開契約 |
| `std.system.inspect` | 状態参照・統計・profiling・debug・observability | 読み取り・観測を扱う公開契約 |
| `Runtime.Capability.*` / `Backend.Runtime.*` | 内部実装 | 内部名をそのまま公開入口にしない |

状態を取得できることと、capabilityの利用・Stage条件・security policyを満たすことは別に確認する。Rust内部のregistryやfacade、transport向けのviewを、公開型・操作のidentityと同一視しない。名前・型・所有権・診断への射影と各consumerの対応はF371・F376・F384で照合する。

### 20.1 初期 API 範囲

次の一覧は、この章で扱う初期範囲の見取り図である。型・操作名、bridgeの診断情報、観測側の名前を並べている。各名前の完全な署名、構築方法、公開path、利用条件は、後続の定義を参照する。

- `CapabilityId`
- `CapabilityRegistry`
- `CapabilityHandle`
- `CapabilityDescriptor`
- `CapabilityError`
- `StageId`, `StageRequirement`
- `verify_capability_security`
- `RuntimeBridgeDescriptor`, `BridgeDiagnosticInfo`
- `ExecutionMetricsScope`
- `RuntimeStatistics`
- `inspect_capability_state`

| 読む目的 | 一覧中の名前 | 参照先 |
| --- | --- | --- |
| capabilityの識別・登録情報・handle・失敗を確認する | `CapabilityId` / `CapabilityRegistry` / `CapabilityHandle` / `CapabilityDescriptor` / `CapabilityError` | [§21とその下位節](#21-stdsystemruntime-capabilityregistry) |
| Stage条件とcapability検証を確認する | `StageId` / `StageRequirement` | [§22](#22-stdsystemruntime-stage-と-capability-検証) |
| security / sandboxの検証を確認する | `verify_capability_security` | [§24](#24-stdsystemruntime-security--sandbox-契約) |
| bridgeの記述・診断情報を確認する | `RuntimeBridgeDescriptor` / `BridgeDiagnosticInfo` | [§30とその下位節](#30-stdsystemruntime-runtime-bridge) |
| 実行scope・統計・状態の観測を確認する | `ExecutionMetricsScope` / `RuntimeStatistics` / `inspect_capability_state` | [§29](#29-stdsysteminspect-runtime-監視とデバッグ) |

一覧に名前があること、公開契約が定義されること、providerが各targetで接続されることを分けて確認する。たとえばbridge診断のruntime側正規化データは、公開診断へ写す契約と読み合わせる。ここでは新しいimport・alias・constructor・暗黙の利用許可を追加せず、型登録・物理経路・可用性と観測情報の保持をF19・F384で追跡する。

### 20.2 互換注記

runtime系の公開責務は、主に次の二面へ分けて読む。新規仕様・新規サンプルでは、`std.system.runtime`と`std.system.inspect`を正準とする。

| 公開面 | 受け持つ責務 |
| --- | --- |
| `std.system.runtime` | capability / Stage / bridge / security gate |
| `std.system.inspect` | 状態参照・統計・profiling・debug・stream / timeの観測 |

移行期は`Core.Runtime = Core.Advanced.Runtime`の互換導線を許容する。互換導線の許容と新規記述で使う正準名を読み分け、個々のforward先・型やAPI ID・利用条件はF19・F384・F385で照合する。この節で移行期限や新しいaliasを定めない。

### 20.3 本章の読み方

章内の範囲と所属を、次の表で確認する。型・操作の完全な署名や利用条件は、移動先の定義を読み合わせる。

| 範囲 | 所属・位置付け | 読む内容 |
| --- | --- | --- |
| [§21〜§28](#21-stdsystemruntime-capabilityregistry) | 主に`std.system.runtime` | 実行基盤側の本文 |
| [§29](#29-stdsysteminspect-runtime-監視とデバッグ) | `std.system.inspect` | 状態参照・観測 |
| [§30〜§31](#30-stdsystemruntime-runtime-bridge) | 再び`std.system.runtime` | bridge / provider / streamingの契約 |
| §32 | 公開面ではなく、内部実装境界に近い注記 | Fiber scheduler / EffectStackの実装境界 |

公開面の所属と内部実装の説明を分けて読み、§32の説明を公開APIの追加や利用許可へ置き換えない。章内の型・操作・診断の接続は実行台帳F384・F385で照合する。

### 20.4 Platform / Async / diagnostics との関係

他モジュールの利用面と、実行基盤・観測・診断・監査の正本を対応付ける。

| 接続元・処理 | 接続先・正本 | 読み合わせる責務 |
| --- | --- | --- |
| `std.platform.*`のcapability | 本章で定義するregistryとStage検証 | Platform側の操作と実行基盤側の検証 |
| `std.concurrency`のscheduler / task scope | 実行基盤は`std.system.runtime`、状態参照・metrics読み取りは`std.system.inspect` | 利用者向けの並行処理と実行基盤・観測の分担 |
| diagnosticsへの射影・監査相関 | 本章前半の`std.system.diagnostics`、監査相関は`std.system.audit`を正本とする | 公開診断への写像と、監査で同じ事象を追う情報 |

接続元の契約は[std.platform](../platform/reference.md)と[std.concurrency](../concurrency/reference.md)を参照する。registryの情報保持、Stageやsecurityの検証、task scopeの実行・後始末、観測値の取得、診断・監査への転写はそれぞれ確認する。共通のruntimeやキー名を使うことだけで、全経路の情報保存や実行許可・送出完了を実証済みにせず、F374・F378・F384・F385で接続を追跡する。

## 21. `std.system.runtime`: `CapabilityRegistry`

この節では、capability の共通識別子、registry の公開値、登録・取得・記述の入口を定める。次のコードは型と操作の宣言断片である。

```reml
type CapabilityId = string

type CapabilityRegistry = {
  gc: Option<GcCapability>,
  io: IoCapability,
  async_runtime: Option<AsyncCapability>,
  fiber_runtime: Option<FiberCapability>,
  actor: Option<ActorRuntimeCapability>,
  audit: AuditCapability,
  metrics: MetricsCapability,
  plugins: PluginCapability,
  system: Option<SyscallCapability>,
  process: Option<ProcessCapability>,
  memory: Option<MemoryCapability>,
  signal: Option<SignalCapability>,
  hardware: Option<HardwareCapability>,
  realtime: Option<RealTimeCapability>,
  security: SecurityCapability,
}

fn registry() -> CapabilityRegistry
fn register(cap: CapabilityId, value: CapabilityHandle) -> Result<(), CapabilityError>
fn get(cap: CapabilityId) -> Option<CapabilityHandle>
fn describe(cap: CapabilityId) -> Option<CapabilityDescriptor> !{runtime}
```

`CapabilityId` は、効果宣言や manifest が参照する共通識別子である。操作ごとの返却型は次のように読み分ける。

| 操作 | 役割 | 返却型 |
| --- | --- | --- |
| `registry` | registry の公開値を取得する | `CapabilityRegistry` |
| `register` | ID と handle を指定して登録する | `Result<(), CapabilityError>` |
| `get` | handle を取得する | `Option<CapabilityHandle>` |
| `describe` | 公開メタデータを取得する | `Option<CapabilityDescriptor>` |

`CapabilityRegistry` は、`registry` 操作だけが生成する、型固有の同一性を持つ読み取り専用の snapshot である。利用者による raw record literal 構築と field 再代入を認めない。これは既存の [P13-028 SY02](decisions/p13-028-system-reopen-judgment.md) の構築権限を明記したものであり、内部の可変 registry service を公開する契約ではない。宣言中の必須5 field と `Option` を持つ10 field の区別を保つ。

`describe` は、Stage・効果タグ・提供者情報を公開診断や監査へ供給する。内部の登録・取得 API や snapshot adapter を公開署名と同一視せず、返却型、欠落時の扱い、所有権、情報の保存は実行台帳F386で照合する。

`std.system.runtime.describe(id)` が返す値は、登録情報を取得した時点の独立した値です。その後に登録が差し替えられても、保持中の `CapabilityDescriptor` は変化しません。該当する登録がなければ `None` を返します。内部専用のStageを持つ登録も、公開 `StageId` に変換できないため `None` を返します。

### 21.1 `CapabilityHandle`

`CapabilityHandle` は、次の15種類の typed capability を payload として包む。宣言は公開型の区別を示し、内部の関数テーブルの layout を定めるものではない。

```reml
opaque type GcCapability
opaque type IoCapability
opaque type AsyncCapability
opaque type FiberCapability
opaque type ActorRuntimeCapability
opaque type AuditCapability
opaque type MetricsCapability
opaque type PluginCapability
opaque type SyscallCapability
opaque type ProcessCapability
opaque type MemoryCapability
opaque type SignalCapability
opaque type HardwareCapability
opaque type RealTimeCapability
opaque type SecurityCapability

enum CapabilityHandle =
  | Gc(GcCapability)
  | Io(IoCapability)
  | Async(AsyncCapability)
  | Fiber(FiberCapability)
  | Actor(ActorRuntimeCapability)
  | Audit(AuditCapability)
  | Metrics(MetricsCapability)
  | Plugin(PluginCapability)
  | System(SyscallCapability)
  | Process(ProcessCapability)
  | Memory(MemoryCapability)
  | Signal(SignalCapability)
  | Hardware(HardwareCapability)
  | RealTime(RealTimeCapability)
  | Security(SecurityCapability)
```

`CapabilityHandle` は、実装依存の関数テーブルやハンドルを包む不透明な和型である。利用者は kind に基づく分岐だけを行う。payload となる15個の型は、互いに異なる固有の型同一性を持つ不透明型（nominal opaque type）であり、`int` との暗黙変換や record literal 構築を認めない。

runtime provider で綴りが異なる型は、次のように対応付ける。

| 公開型 | runtime provider 内の型名 |
| --- | --- |
| `ActorRuntimeCapability` | `ActorCapability` |
| `SyscallCapability` | `SystemCapability` |
| `RealTimeCapability` | `RealtimeCapability` |

この綴りの差によって公開型の同一性を統合しない。typed helper や descriptor の再利用はガイドで扱い、本章は公開契約だけを定義する。内部の和型・変換処理との接続は F386 で照合する。

### 21.2 `CapabilityDescriptor`

`CapabilityDescriptor` は、`describe` が返す公開メタデータである。diagnostics・audit・CLI・IDE の共通入力として、次の6 field を公開する。

```reml
type CapabilityDescriptor = {
  id: CapabilityId,
  stage: StageId,
  effect_scope: Set<EffectTag>,
  provider: CapabilityProvider,
  manifest_path: Option<Path>,
  last_verified_at: Option<Timestamp>,
}

enum CapabilityProvider = Core
  | Plugin { package: string, version: Option<string> }
  | ExternalBridge { name: string, version: Option<string> }
  | RuntimeComponent { name: string }
```

`CapabilityDescriptor` は `describe` だけが生成する読み取り専用 record である。利用者による raw record literal 構築と field 再代入を認めない。

`CapabilityProvider` の正準 tag と payload の順序は次のとおりである。payload は constructor 引数として宣言順に渡し、pattern でも同じ順に束縛する。

| case | 正準 tag | payload の順序 |
| --- | --- | --- |
| `Core` | `0` | なし |
| `Plugin` | `1` | `package`, `version` |
| `ExternalBridge` | `2` | `name`, `version` |
| `RuntimeComponent` | `3` | `name` |

`version` は、runtime metadata から情報を失わずに渡すため、検証前の `string` を保持する。semantic version として扱う consumer は明示的に parse し、不正文字列を黙示補正しない。

`verify_capability_stage` が失敗した場合でも、可能なら descriptor を `capability_metadata` として返し、失敗理由を構造化する。`effect_scope` は canonical tag の集合として公開し、validation 実装が内部で利用する taxonomy の補助表現をそのまま public API へ露出してはならない。集合の語彙と比較時の境界は[§21.2.1](#2121-effect_scope--declared_effects-の正準運用)で定める。

次の2 record は、要求する capability とその集合を表す。descriptor の生成権限とは異なり、手書きの契約（handwritten contract）の検証にも使うため、利用者による record literal 構築を許可する。両 record は不変である。

```reml
type CapabilityRequirement = {
  id: CapabilityId,
  stage: StageRequirement,
  declared_effects: Set<EffectTag>,
  source_span: SourceSpan,
}

type CapabilityRequirementSet = {
  requirements: List<CapabilityRequirement>,
  manifest_path: Option<Path>,
}
```

`declared_effects` は集合であり、内部 validator へ渡す際に重複と入力順を意味へ持ち込まない。`source_span` は公開境界では必須であり、内部の任意 span 表現へ変換しても欠落させない。

`manifest_path` は入力文字列を黙示正規化せず、`Path` の既存の security・ownership 契約を再利用する。公開 record と内部 descriptor・validator の表現を区別し、provider 情報・集合・位置・path の保存を F386 で照合する。

#### 21.2.1 `effect_scope` / `declared_effects` の正準運用

`effect_scope` と、手書きの `CapabilityRequirementSet.requirements[*].declared_effects` は、同じ canonical `EffectTag` 語彙を共有する。どちらも、capability descriptor の primary・auxiliary effect scope を過少申告してはならない。

公開 contract に記す語彙と、validator 内部の補助分類（taxonomy）は、次のように読み分ける。表中の名前は既存の例であり、語彙をこの一覧だけに閉じるものではない。

| 対象 | 公開 contract で使う表記 | 内部表現との境界 |
| --- | --- | --- |
| capability alias | 正規化した後の公開名。例: `io.async` ではなく `runtime.async`、`memory` ではなく `mem` | alias の正規化と、内部の比較規則を区別する |
| `platform.posix.libc.gnu.call` のような capability | `abi.gnu`、`abi.gnu.versioned` のような公開 tag | `abi.gnu.range.v4_plus` のような range・policy 由来の補助 taxonomy は内部に留め、公開 contract の必須表記にしない |
| `unicode.casefold.simple`・`unicode.casefold.full` のような exact capability | `unicode.casefold`、`unicode.casefold.single_scalar`、`unicode.casefold.multi_scalar` のような canonical tag 群を優先する | exact capability の識別子と、公開 tag 群を区別する |

data・order edge による依存グラフと起動順の制約は、`ExecutionGraph` と `AuditEnvelope.metadata["execution_graph"]` で表す。機械可読な形状の正本は [`execution-graph.schema.json`](../../../compiler/execution/schemas/execution-graph.schema.json) とする。`orchestration`・`dependency_graph` のような専用 `EffectTag` はまだ公開しない。

実装は、より詳細な taxonomy を使って不足宣言を検出してよい。ただし、比較規則が増えても、公開する `effect_scope`・`declared_effects` 自体は `Set<EffectTag>` のまま保つ。[効果と Capabilityの言語効果](../../../spec/control/effects.md)・Capability ID・descriptor scope の対応と、現在の内部比較経路との差は実行台帳F87・F387で照合する。

### 21.3 `CapabilityError`

capability の失敗は、次の6 field と6種類の `kind` で公開する。field の型が `Option` でも、すべての `kind` で欠落を許すわけではない。値を返す条件は宣言の後に定める。

```reml
type CapabilityError = {
  kind: CapabilityErrorKind,
  capability_id: Option<CapabilityId>,
  required_stage: Option<StageRequirement>,
  actual_stage: Option<StageId>,
  capability_metadata: Option<CapabilityDescriptor>,
  message: Option<string>,
}

enum CapabilityErrorKind =
  | NotFound
  | AlreadyRegistered
  | InvalidHandle
  | SecurityViolation
  | UnsafeViolation
  | StageViolation
```

| `kind` の条件 | 保持する情報 | 欠落の扱い |
| --- | --- | --- |
| `StageViolation` | `required_stage`・`actual_stage`・`capability_metadata` | 3 field を必須とする |
| `NotFound` | 未登録という失敗の区別 | このときだけ `actual_stage = None` を許容する |

この条件により、Stage 不一致と未登録を区別する。diagnostics 側の `stage_violation` helper は、この構造をそのまま `effects.contract.stage_mismatch` へ射影する前提で動作する。

内部 error の分類・欠落情報と公開 field の条件、診断や監査へ渡す情報の保存は F386・F387 で照合する。内部値に field がないことを理由に、上の必須条件を弱めない。

## 22. `std.system.runtime`: Stage と Capability 検証

この節では、公開 Stage とその要件、runtime・target の capability を照会する型と操作を定める。次のコードは宣言断片であり、照会が返す集合の範囲と検証条件は後続の説明に従う。

```reml
type StageId = Experimental | Beta | Stable
type StageRequirement = Exact(StageId) | AtLeast(StageId)
type RuntimeCapability = string
type TargetCapability = string

fn std.system.runtime.platform_info() -> PlatformInfo
fn std.system.runtime.platform_features() -> Set<string>
fn std.system.runtime.platform_capabilities() -> Set<RuntimeCapability>
fn std.system.runtime.runtime_capabilities() -> Set<RuntimeCapability>
fn std.system.runtime.target_capabilities() -> Set<TargetCapability>
fn std.system.runtime.platform_variant() -> Option<string>
fn std.system.runtime.has_capability(capability: RuntimeCapability) -> bool
fn std.system.runtime.has_target_capability(capability: TargetCapability) -> bool
fn std.system.runtime.capability_name(capability: TargetCapability) -> string
```

公開 Stage の位置付けは次のとおりである。Stage 不一致は `effects.contract.stage_mismatch` 系診断へ正規化する。

| Stage | 利用条件・位置付け |
| --- | --- |
| `StageId.Experimental` | 明示 opt-in を要求する |
| `StageId.Beta` | 昇格審査中 |
| `StageId.Stable` | 公開既定で利用可能 |

`StageRequirement` の構築子は次の2件である。ソースでは型名からドットで選択する。

| 正準 constructor | tag | payload |
| --- | --- | --- |
| `StageRequirement.Exact` | `0` | `StageId` |
| `StageRequirement.AtLeast` | `1` | `StageId` |

runtime 内部の `StageId::Alpha` は公開 `StageId` に含めない。runtime との変換は checked adapter を通し、Alpha や未知 tag を公開値へ推測変換しない。

`RuntimeCapability` と `TargetCapability` は、runtime・plugin・target の拡張が追加する識別子を保持できる、拡張可能な語彙（open vocabulary）の `string` alias である。暗黙の trim・case fold・別名正規化を行わない。`TargetCapability` の既知 token は次のように分けて読める。この一覧は closed constructor 集合ではない。

| 対象 | 既知 token |
| --- | --- |
| Unicode | `unicode.nfc`、`unicode.grapheme` |
| ファイルシステム | `fs.case_sensitive`、`fs.case_insensitive`、`fs.case_preserving`、`fs.path_utf8` |
| thread・process | `thread.local`、`process.job_control` |
| clock | `clock.monotonic`、`clock.highres` |
| FFI | `ffi.callconv.c`、`ffi.callconv.sysv`、`ffi.callconv.win64`、`ffi.callconv.wasm` |

集合を返す操作は、runtime の登録状態を調べるものと、compile target の保証を調べるものを区別する。

| 操作 | snapshot の範囲 | 返す集合 |
| --- | --- | --- |
| `runtime_capabilities()` | process registry に登録されたCapability ID | 取得時点の不変な `Set<RuntimeCapability>` |
| `platform_capabilities()` | そのうち現在の native target で利用可能な集合。current provider では同じ registry snapshot を共有する | `Set<RuntimeCapability>` |
| `target_capabilities()` | compile target が保証する `TargetCapability` token | token の snapshot |
| `platform_features()` | `target_capabilities()` と同じ保証を汎用 feature 照会へ射影する | `Set<string>` |

集合は重複を持たず、取得後の registry や環境の変更で変異しない。`has_capability` と `has_target_capability` は open vocabulary の入力をそのまま照合する。未知値・空文字・不正 carrier を既定 capability へ置換せず `false` にする。`capability_name` は入力 token を変更せず、所有権を持つ `string` を返す。

`std.system.runtime.check_capability(id, required_stage, target)` は、現在の実行で条件を満たせば `Ok(())` を返します。失敗は `Err(CapabilityCheckError)` となり、`id`、`kind`、`required_stage`、`actual_stage`、`target` を保持します。`required_stage` と `actual_stage` は `Option<StageId>` です。Stage不足では、提供元のStageと実行時の付与Stageのうち、低い方を `actual_stage` に記録します。

```reml
fn check_capability(id: CapabilityId, required_stage: StageId, target: string)
  -> Result<(), CapabilityCheckError> !{runtime}
```

| `CapabilityCheckErrorKind` | 意味 |
| --- | --- |
| `NotRegistered` | 同じIDの登録がない |
| `PermissionDenied` | 現在の実行に同じIDの付与がない |
| `StageInsufficient` | 要求されたStageに満たない |
| `TargetUnsupported` | この実行が指定された対象に対応していない |
| `ProviderUnavailable` | 提供元が使えないことを確認できた |
| `Indeterminate` | 判断に必要な実行や提供元の情報を取得できなかった |

ネイティブの照会では `"native"` を現在の実行対象として扱います。`"wasm32-unknown-unknown"`、`"wasm32-wasip2"`、`"wasm32-wasip3"` を指定した照会は `TargetUnsupported` になります。認識できない対象は `Indeterminate` になります。照会結果はその時点の判定であり、操作側は開始時に条件を再検査します。

`net.tcp.connect` の照会では、登録したCapabilityの効果範囲に `net` が含まれることも確認します。`profile.net.tcp.connect` の提供元が同じ条件を接続開始時に照合します。 [TCP接続と監査の契約](../net/reference.md#10-監査ログと診断キー)

ホストとプラットフォームのプロファイルは、次の二つの公開型を共有します。

```reml
pub enum CapabilityStatus = Granted | Denied | Unsupported | Unavailable

pub type CapabilityStatusDetail = {
  error: Option<AvailabilityError>,
  id: CapabilityId,
  status: CapabilityStatus,
  target: string,
}
```

`Granted` の詳細では `error` が `None` になります。その他の状態では `error` が拒否・未対応・利用不能の理由を保持します。判断材料が足りない場合は `Unavailable` と `UnavailableReason.Indeterminate` を返します。 `target` はホストの識別子または実行対象を保持します。 [共通のAvailabilityError](../errors/reference.md#33-availability-error) [ホストでの照会](../../../runtime/profiles/host/reference.md#マニフェストと権限の付与) [プラットフォームでの照会と要求](../platform/reference.md#28-runtime-profile-root-api)

`platform_variant()` は、OS 名や architecture とは別の ABI・runtime variant を正準に判定できる場合だけ `Some` を返す。current native provider は `darwin`・`msvc`・`mingw` を使用し、それ以外は `None` とする。OS・architecture・family は `platform_info()` の読み取り専用 typed snapshot を参照する。

これらの native provider は、compile target から確定できる保証だけを昇格する。filesystem の実体や host 設定で変化し得る能力を推測せず、Wasm・JIT・未監査 target は個別の availability 証拠なしに supported へ昇格しない。登録有無の照会と Stage・効果の検証、provider の条件分岐と個々の target の実証範囲は、F384〜F387で分けて確認する。

### 22.1 Platform capability 仕様参照

次の表は、Platform に関係する capability と、その用途・定義先の対応を示す。I/O・path・監視・メモリ・security の契約は参照先と読み合わせ、本章の registry・Stage 検証との接続を確認する。

| Capability | 仕様参照 | 補足 |
| --- | --- | --- |
| `io.fs.read` | [`std.io`](../io/reference.md), 本章 §26 | Reader / Writer と File API の取得権限。 |
| `io.fs.write` | [`std.io`](../io/reference.md), 本章 §26 | 書き込み系の基盤。 |
| `fs.permissions.read` | [`std.path`](../path/reference.md) §3, 本章 §24 | path 検証・権限照会。 |
| `fs.permissions.modify` | [`std.path`](../path/reference.md) §3, 本章 §24 | 権限変更や ACL 操作。 |
| `fs.symlink.query` | [`std.path`](../path/reference.md) §3, 本章 §24 | symlink 検査。 |
| `fs.symlink.modify` | [`std.path`](../path/reference.md) §3, 本章 §24 | symlink 作成 / 更新。 |
| `fs.watcher.native` | [`std.io`](../io/reference.md) §5, 本章 §26 | OS ネイティブ監視。 |
| `fs.watcher.recursive` | [`std.io`](../io/reference.md) §5, 本章 §26 | 再帰監視とバッファリング。 |
| `watcher.resource_limits` | [`internal`](../internal.md), 本章 §25 | 監視リソース制限。 |
| `memory.buffered_io` | [`std.io`](../io/reference.md) §5, 本章 §25 | buffered IO に必要なメモリ許可。 |
| `security.fs.policy` | [`std.path`](../path/reference.md) §3, 本章 §24 | path sandbox / policy。 |
| `platform.win32.kernel32.call` | [`std.platform`](../platform/reference.md) | Windows 直アクセス gate。 |
| `platform.macos.cocoa.foundation.call` | [`std.platform`](../platform/reference.md) | macOS Cocoa gate。 |
| `platform.posix.libc.call` | [`std.platform`](../platform/reference.md) | POSIX libc gate。 |
| `platform.posix.signal.call` | [`std.platform`](../platform/reference.md) | POSIX signal gate。 |

`std.platform.*` API の既定検証は、`verify_capability_stage(id, StageRequirement.AtLeast(StageId.Experimental))` とする。`std.platform.system.*` facade が利用する `core.*` capability と、`std.platform.*` の昇格判定は分離して運用する。

表の参照先、実際に照合する ID、Stage・効果・security の検証と失敗時の診断は、それぞれ読み合わせる。表に掲載されていることを全 target の利用許可・実装対応の証拠にせず、接続の残件は実行台帳F388で追跡する。

### 22.2 Native escape hatch capability

`native.embed`・`native.inline_asm`・`native.llvm_ir` について、本章が公開側で定義するのは Capability ID・Stage・security gate だけである。実行実体や backend 固有 ABI の正本は [`internal`](../internal.md) とし、責務を次のように分ける。

| Capability | 公開責務 | 実装責務 |
| --- | --- | --- |
| `native.embed` | 埋め込み実行の opt-in gate、Stage、effect_scope | 埋め込み ABI、context lifecycle、host 連携 |
| `native.inline_asm` | 危険機能の明示 opt-in、security / audit gate | 命令列の検証、target 別 lowering、backend 制約 |
| `native.llvm_ir` | LLVM IR 直接注入の opt-in gate、監査対象化 | IR verifier、target layout 整合、codegen bridge |

`native.inline_asm` と `native.llvm_ir` のStageはmacOS arm64で `Stable`、その他の対象で `Experimental` とする。`native.embed` の既定Stageは `Experimental` とする。いずれも `effect_scope` に `{unsafe, security, audit}` を含める。実行可能な構文とバックエンドは言語仕様の対応表に従う。 [native構文の対応表](../../../spec/boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)

capability registry が返す `CapabilityDescriptor` には、`provider = RuntimeComponent | ExternalBridge` を記録する。frontend・CLI・diagnostics が実体詳細に依存しないようにするためである。内部の native handle や共有 descriptor の表現と、この公開条件の対応は F388 で照合する。

## 23. `std.system.runtime`: Iterator Stage 監査と辞書メタデータ

`std.collections` と capability・Stage 検証の接点は、本章で扱う registry と診断正規化の責務に含まれる。列操作が受理されたときの Stage 前提を後段で追跡できるよう、辞書の生成時に記録する情報と、その伝播先を分けて読む。

次の宣言断片は、辞書生成時に記録する情報を示す。

```reml
type IteratorDictInfo = {
  required: StageRequirement,
  actual: StageId,
  kind: string,
  capability: CapabilityId,
  source: SourceSpan,
}
```

| 処理の段階 | 保持・記録する情報 | 役割 |
| --- | --- | --- |
| 辞書生成時 | `IteratorDictInfo` の `required`・`actual`・`kind`・`capability`・`source` | 生成時の情報を記録する |
| 型推論フェーズから Core IR まで | `StageRequirement.Exact` / `StageRequirement.AtLeast` と `CapabilityId` | iterator 系のトレイト辞書に保持し、`effect.stage.iterator.*` を伝播させる |
| 後段での追跡 | `std.collections.iter.from_generator` や capability 制約付き iterator 実装の Stage 前提 | どの前提で受理されたかを追跡できるようにする |

診断・監査への出力は[§23.1](#231-診断監査への出力)、運用上の位置付けは[§23.2](#232-運用上の位置付け)を参照する。公開宣言の `source: SourceSpan`・必須 `CapabilityId` と内部 snapshot の表現、型推論から後段への情報保存は F388 で照合する。

### 23.1 診断・監査への出力

この節は、iterator の受理前提を診断・監査へ出力する契約を定める。付与先、出力先、失敗の語彙と追跡用途を次のように対応付ける。

| 対象 | 付与・出力する情報 | 契約 |
| --- | --- | --- |
| `DictMethodCall` | ループヘッダとループボディに `EffectMarker` を付与する | `AuditEnvelope.metadata` と `Diagnostic.extensions.effects.iterator.*` に同一キーで出力する |
| Stage 不一致・capability 不足 | `effects.contract.stage_mismatch` や関連診断へ正規化する | 本章と同じ語彙で扱う |
| iterator stage 監査 | 利用者向けの失敗理由と、backend・optimizer・bridge 向けの内部メタデータ | どの前提で列操作が受理されたかを追跡する |

同一キーで出力するという契約と、現在の内部 snapshot・診断・監査の写像は区別して確認する。位置情報、要求・実 Stage、capability の保存と、成功・失敗の各経路の対応は実行台帳F388・F389で照合する。

### 23.2 運用上の位置付け

`@requires_capability(id: "runtime.iterator.experimental", stage: "experimental")` のような opt-in 制約を持つ iterator 実装は、本章の registry で同一 ID と stage を検証した場合だけ利用可能とする。属性が要求する ID・stage の照合規則は [1.9 §4.2](../../../spec/control/effects.md#42-capability-identity)も参照する。

本章が定義するのは、出力されるメタデータの契約のみである。運用と実装の責務は次のように分ける。

| 責務 | 扱う場所 |
| --- | --- |
| iterator 監査メトリクス・CI レポート生成スクリプト | guide・tooling |
| 具体的な runtime ABI・backend 実装詳細 | [`internal`](../internal.md) |

属性の受理や grant の記録を、registry の同一 ID・stage 検証や実行経路の確認と同一視せず、接続は F389 で追跡する。

## 24. `std.system.runtime`: Security / Sandbox 契約

capability の security・sandbox 情報を、次の record にまとめる。コードは型と検証入口の宣言断片であり、公開する情報とその整合条件を示す。

```reml
type CapabilitySecurity = {
  signature: Option<DigitalSignature>,
  permissions: Set<Permission>,
  isolation_level: IsolationLevel,
  audit_required: bool,
  effect_scope: Set<EffectTag>,
  policy: Option<SecurityPolicyRef>,
  sandbox: Option<SandboxProfile>,
}

fn verify_capability_security(cap_handle: CapabilityHandle, security: CapabilitySecurity) -> Result<(), SecurityError>
```

| 確認する情報 | 契約 |
| --- | --- |
| `effect_scope` | capability が実際に発火しうる効果を過少申告してはならない |
| security・sandbox 情報 | registry と audit の双方で整合している必要がある |

公開する7 field と、内部 descriptor の security metadata、FFI や plugin の policy・検証処理は分けて読み合わせる。署名・権限・隔離・監査要求・効果集合・policy・sandbox の情報をどの境界で検証し、保持・転写するかは F389 で照合する。内部の既定値や、選定した検証処理の成功だけから、新しい公開の既定値や全経路の検証完了を導かない。

## 25. `std.system.runtime`: Platform / Interop との接続

Platform・Interop と本章の接続は、次のように役割を分ける。

| 接続する面 | 役割 | 登録・検証との関係 |
| --- | --- | --- |
| `std.platform.*` capability | OS・domain・操作に対応する capability | `platform.<os>.<domain>.<op>` 形式で登録する |
| `std.interop.*` | raw・FFI 境界を提供する | 本章はその利用可否と Stage を検証する |
| `std.platform.system.*` | OS 統合を行う | registry と stage 検証を経由する |

利用者向けの境界は [std.platform](../platform/reference.md) と [std.interop](../interop/reference.md) を読み合わせる。公開名・登録 ID・検証・実際の provider の対応は F19・F390 で照合し、同じ名前や gate の存在だけから全 target の対応を推定しない。

### 25.1 システムプログラミング Capability 概要

`Σ_system` に対応する Capability は、低レベル API を runtime 経由で公開しつつ、安全性と監査を維持するための gate として機能する。

以下は、opaque capability の内部 provider の機能表（function table）を説明する擬似記法である。[§21.1の公開型](#211-capabilityhandle)を structural record として再定義するものではない。

```reml
type SyscallCapability = {
  raw_syscall: fn(SyscallNumber, List<int>) -> Result<int, SyscallError>,
  platform_syscalls: PlatformSyscalls,
  audited_syscall: fn(SyscallDescriptor, SyscallThunk) -> Result<SyscallRet, SyscallError>,
  supports: fn(SyscallId) -> bool,
}

type ProcessCapability = {
  spawn_process: fn(Command, Environment) -> Result<ProcessHandle, ProcessError>,
  kill_process: fn(ProcessHandle, Signal) -> Result<(), ProcessError>,
  wait_process: fn(ProcessHandle, Option<Duration>) -> Result<ExitStatus, ProcessError>,
  create_thread: fn(ThreadStart, ThreadOptions) -> Result<ThreadHandle, ThreadError>,
  join_thread: fn(ThreadHandle, Option<Duration>) -> Result<ThreadResult, ThreadError>,
  set_thread_affinity: fn(ThreadHandle, Set<CpuId>) -> Result<(), ThreadError>,
}

type MemoryCapability = {
  mmap: fn(MmapRequest) -> Result<MappedMemory, MemoryError>,
  munmap: fn(MappedMemory) -> Result<(), MemoryError>,
  mprotect: fn(&write MappedMemory, MemoryProtection) -> Result<(), MemoryError>,
  shared_open: fn(SharedMemoryRequest) -> Result<SharedMemory, MemoryError>,
  msync: fn(&MappedMemory, SyncFlags) -> Result<(), MemoryError>,
}

type SignalCapability = {
  register_handler: fn(Signal, SignalHandler) -> Result<PreviousHandler, SignalError>,
  mask: fn(Set<Signal>) -> Result<SignalMask, SignalError>,
  unmask: fn(SignalMask) -> Result<(), SignalError>,
  send: fn(ProcessId, Signal) -> Result<(), SignalError>,
  wait: fn(Set<Signal>, Option<Duration>) -> Result<SignalInfo, SignalError>,
  raise: fn(Signal) -> Result<(), SignalError>,
}
```

| 接続点 | 契約 |
| --- | --- |
| `audited_syscall` | 監査テンプレートと統合し、`audit` 効果を標準化する |
| `std.platform.system.signal` | runtime 側の `SignalCapability` と `SignalInfo` を橋渡しする facade として扱う |
| `HardwareCapability`・`RealTimeCapability`・`SecurityCapability` | 本章の registry と Stage 検証に従う |

機能表に示す操作、内部 handle が保持する metadata、個々の callback の接続・所有権・利用条件は分けて確認する。この擬似記法を、利用者による公開 opaque 型の構築方法や、全操作の実装完了を示す一覧として読まない。

## 26. `std.system.runtime`: GC / Metrics / Audit / IO / Plugin Capability

最初の block も、内部 provider の機能表の契約を示す。利用者が構築できる公開 record の宣言ではない。

```reml
type GcCapability = {
  configure: fn(GcConfig) -> Result<(), CapabilityError>,
  register_root: fn(RootSet) -> Result<(), CapabilityError>,
  unregister_root: fn(RootSet) -> Result<(), CapabilityError>,
  write_barrier: fn(ObjectRef, FieldRef) -> Result<(), CapabilityError>,
  metrics: fn() -> Result<GcMetrics, CapabilityError>,
  trigger: fn(GcReason) -> Result<(), CapabilityError>,
}

type MetricsCapability = {
  emit: fn(MetricPoint<float>) -> Result<(), CapabilityError>,
  list: fn() -> Result<List<MetricDescriptor>, CapabilityError>,
}

type AuditCapability = {
  emit: fn(Diagnostic) -> Result<(), CapabilityError>,
  status: fn() -> Result<AuditStatus, CapabilityError>,
}

type IoCapability = {
  open: fn(Path, FileOptions) -> Result<File, CapabilityError>,
  read: fn(File, bytes) -> Result<int, CapabilityError>,
  write: fn(File, bytes) -> Result<int, CapabilityError>,
  close: fn(File) -> Result<(), CapabilityError>,
}

type PluginCapability = {
  register_plugin: fn(ParserPlugin) -> Result<CapabilitySet, PluginError>,
  register_bundle: fn(PluginBundleManifest) -> Result<List<CapabilitySet>, PluginError>,
  revoke_plugin: fn(PluginId) -> Result<(), PluginError>,
  verify_signature: fn(PluginSignature, VerificationPolicy) -> Result<(), PluginError>,
  load: fn(Path) -> Result<PluginHandle, PluginError>,
}
```

次は、観測コンテキストとその型・操作の署名をまとめた宣言断片である。前半の内部 provider の機能表とは役割を分けて読む。

```reml
type ExecutionMetricsScope = {
  registry: MetricsRegistry,
  graph_id: string,
  pipeline_id: string,
  node_path: List<string>,
  resolved_limits: ResourceLimitDigest,
  execution_plan: Option<ExecutionPlanDigest>,
}

opaque type MetricsRegistry
type ResourceLimitDigest = ResourceLimitSet

fn Runtime.execution_scope(
  graph_id: string,
  pipeline_id: string,
  node_path: List<string>,
  plan: Option<ExecutionPlan>,
  limits: Option<ResourceLimitSet>
) -> Result<ExecutionMetricsScope, CapabilityError>

fn std.system.inspect.execution_metrics_scope.sub_scope(
  scope: ExecutionMetricsScope,
  path: List<string>
) -> ExecutionMetricsScope
fn std.system.inspect.execution_metrics_scope.registry(
  scope: ExecutionMetricsScope
) -> MetricsRegistry
fn std.system.inspect.execution_metrics_scope.resolved_limits(
  scope: ExecutionMetricsScope
) -> ResourceLimitDigest
```

`ExecutionMetricsScope` は、execution graph・DSL・runtime metrics を同じ registry へ流すための観測コンテキストである。観測面としての利用規約は [§29 std.system.inspect](#29-stdsysteminspect-runtime-監視とデバッグ)を参照し、本節は capability gate と runtime facade 側の接続点を扱う。

`MetricsRegistry` は runtime が生成する読み取り専用の共有 handle である。process-global mutable registry 自体や文字列 ID は公開しない。更新操作は `std.system.inspect` に置かない。

`ResourceLimitDigest` は、現行 v1 では解決済み `ResourceLimitSet` と同じ3 field を値として保存する、不変の監査 snapshot alias である。[std.concurrencyのResourceLimitSet](../concurrency/reference.md)と読み合わせ、runtime 内部の要約文字列や scope 統計は公開 payload へ混入させない。`resolved_limits` と `execution_plan` は、diagnostics・audit が参照する digest と同一語彙を使う。

観測用 callable path は `std.system.inspect.execution_metrics_scope.sub_scope`・`.registry`・`.resolved_limits` を正準名とする。対応する `ExecutionMetricsScope.*` は M0 互換 alias として、M4 major review まで同じ scheme と lowering へ forward する。型名 `ExecutionMetricsScope` 自体は変更しない。

| 操作 | 返す値 | 保存する情報・置き換えないもの |
| --- | --- | --- |
| `sub_scope` | `node_path` に指定された path segment を順序どおり追加した新しい値 | 入力 scope の registry、graph・pipeline identity、解決済み limit、execution plan を保存し、入力 scope は変更しない |
| `registry` | scope が保持する読み取り専用の共有 `MetricsRegistry` handle | 新しい process-global registry を作成せず、内部統計 view へ置換しない |
| `resolved_limits` | scope が保持する `ResourceLimitDigest` 値 | scope depth・capability 件数・要約文字列を代用にしない |

他の契約との接続は、次の条件に従う。

| 対象 | 正本・整合条件 |
| --- | --- |
| `GcMetrics` | math・diagnostics の metric 契約と互換でなければならない |
| `IoCapability` | `std.io` の内部 backend として使うが、利用者向け I/O API の正本は [std.io](../io/reference.md) に残す |
| FFI security チェック | `CapabilitySecurity.effect_scope ⊇ {ffi, audit, security}` を最低条件とする |
| `PluginCapability` | parser plugin・bundle・signature verification を registry metadata と同期させる |

公開 scope の identity・snapshot と内部 view、provider の callback や metadata、正準名と互換 alias の接続は実行台帳F384・F390で照合する。公開の `graph_id` と内部の `execution_id`、record と統計 view の対応を、新しい同義関係や代用を選んで解消したことにしない。

### 26.1 plugin invoke

`Runtime.plugin.invoke` は、選択された `reml.bytes.v1` のsafe Wasm、または対応するネイティブ環境の署名済み `reml.native.v1` を呼び出す。

```reml
type PluginInvokeError = {
  code: string,
  message: string,
}

fn Runtime.plugin.invoke(
  plugin_id: string,
  entrypoint: string,
  payload: bytes
) -> Result<bytes, PluginInvokeError>
```

safe Wasmの検査と終了は次のとおりである。

| 段階 | 契約 |
| --- | --- |
| runtime bootstrap | install cache から MIR へ固定された strict / integrity state、manifest identity、entrypoint allowlist、artifact digest を再検査する |
| 呼び出し後 | 成功・失敗を問わず instance を unload する |
| 失敗時 | `wasm_plugin_host` feature なし、未 load、unknown entrypoint、ABI 不一致、trap、memory / fuel 上限超過は、構造化された `Err` または bootstrap failure として fail closed にする |

ネイティブ成果物は開始前に発行元の署名と起動権限を再検査し、同じ状態を複数の呼び出しに使う。主処理の終了時に残る処理と資源を閉じる。 [ネイティブの公開バイトABI](../../plugins/extension-plugin-runtime.md#233-ネイティブの公開バイトabi)

`Runtime.Plugin.invoke` は M0 互換 alias として、M4 major review まで同じ scheme と lowering へ forward する。型名 `PluginInvokeError` は変更しない。詳細は [Extension Plugin Runtime](../../plugins/extension-plugin-runtime.md#232-公開-plugininvoke)を参照する。

`PluginInvokeError` は invoke 境界だけが生成する、読み取り専用の record である。利用者による raw record literal の構築は許可しない。`code` は `runtime.plugin.invoke.*` の stable diagnostic code を保持し、内部 Rust enum の case 集合へ制限しない。bootstrap、未 load、引数 decode、feature unavailable を含む失敗を、`code` と `message` で情報を失わず保持する。

公開名と互換 alias、失敗コードの転写、bootstrap と invoke の失敗経路・破棄の対応は実行台帳F391で照合する。内部 enum の名前や選定した経路の成功だけを、公開コードの完全な集合や全 target の対応として扱わない。

### 26.2 型付きRealTimeタイマー

macOS arm64、GNU系Linuxの対応対象、Windows MSVC x64のLLVM AOTでは、署名と起動権限を検証済みの `core.realtime` 提供元を、`std.system.runtime.realtime` の `sleep_precise`、`create_timer`、`cancel_timer`、`wait_timer`、`release_timer` から使える。各操作は `realtime` と `io.timer` の効果を持つ。`sleep_precise`、`wait_timer`、`release_timer` は呼び出し元のスレッドを待機させるため `io.blocking` を持つ。`create_timer` の呼び出し側は登録するハンドラーの効果も持つ。提供元を起動していない場合は `RealTimeErrorKind.Unsupported` を返す。共通の時計、ハンドラーの捕捉、取消しと終了待ちの契約は公式提供元の仕様に従う。 [公式RealTime仕様](../../plugins/realtime/reference.md#公式ネイティブ提供元)

`std.system.runtime.realtime.with_scheduler` は同じ提供元から呼び出し元のOSスレッドのスケジューリング方針と優先度を一時的に変更する。本体が返る際とパニック・協調取消しの伝播時に設定の復元を試みる。本体と復元の両方が失敗した場合は双方の失敗を保持する。 [型付きスケジューリング範囲](../../plugins/realtime/reference.md#型付きスケジューリング範囲)

## 27. `std.system.runtime`: DSL Capability Utility

この節は、DSL の profile を統合する情報面と、互換判定・manifest 変換の責務を定める。次は、profile・互換レポートと登録・解決・互換判定の操作をまとめた宣言断片である。

```reml
type DslCapabilityProfile = {
  category: DslCategory,
  produces: DslCategory,
  requires: List<DslCategory>,
  allows_effects: Set<EffectTag>,
  capabilities: Set<CapabilityId>,
  requires_capabilities: List<DslCapabilityRequirement>,
  stage_bounds: DslStageBounds,
  manifest: Option<DslEntry>,
  performance: Option<DslPerformanceHints>,
}

type DslCompatibilityReport = {
  compatible: bool,
  missing_capabilities: Set<CapabilityId>,
  effect_delta: Set<EffectTag>,
  category_mismatch: Option<(DslCategory, DslCategory)>,
  stage_delta: Option<(StageId, StageRequirement)>,
  notes: List<string>,
}

fn register_dsl_profile(profile: DslCapabilityProfile) -> Result<(), CapabilityError>
fn resolve_dsl_profile(name: string) -> Option<DslCapabilityProfile>
fn analyze_dsl_compatibility(lhs: DslCapabilityProfile, rhs: DslCapabilityProfile) -> DslCompatibilityReport
```

| 対象 | 契約・責務 |
| --- | --- |
| `DslCapabilityProfile` | manifest・compiler signature・runtime registry を統合するキャッシュ面とする |
| `analyze_dsl_compatibility` | `missing_capabilities`・`effect_delta`・`stage_delta` を返し、CLI・LSP・audit が同一レポートを再利用する |
| `transform_capability_manifest_to_reml` | Capability manifest 変換は本章の責務とし、Config・DSL 章から参照する |

embedded DSL 側の利用条件は [std.parse §14](../parse/reference.md#14-stdparseembedded)と読み合わせる。公開する型・操作と内部の export descriptor、profile の登録・互換判定、各 consumer への同一レポートの受け渡しは F337・F391 で照合する。source と manifest の一部の照合を、本節の全操作や実行前拒否の接続完了へ広げない。

## 28. `std.system.runtime`: Time provider 注入

時計のモードと provider の注入は、`RunConfig` の time 拡張を通じて設定する。設定面、伝達先、優先順位を次のように定める。

| 対象 | 契約 |
| --- | --- |
| 正準設定面 | runtime は `RunConfig.extensions["time"]` を、時計モードと provider 注入の正準設定面として扱う |
| 設定の適用・伝達 | `std.time.apply_time_extension_from_run_config` は本章の registry / bridge 初期化と整合し、async scheduler・timer capability・diagnostics に同じ設定を渡す |
| 設定の優先順位 | `RunConfig.extensions["time"]` が存在する場合、`REML_E2E_TIME_*` などの環境変数より優先する |

時間型・provider と補助 API の宣言は [std.time §7](../time/reference.md#7-clockprovider-と補助-api)、`RunConfig` の生成・拡張更新は [std.parse §7](../parse/reference.md#7-実行設定)を参照する。本節は注入と registry 接続の正本を担い、設定を渡す各 consumer との対応は F252・F256・F312・F391 で照合する。設定がない場合や不正な場合の扱い、provider の差し替えと既存値の関係は、この優先順位の一文だけから補わない。

### 28.1 注入と観測

時計 provider の注入、設定の観測、監査への受け渡しは、次のように役割を分ける。時間型・provider と補助 API の宣言は [std.time §7](../time/reference.md#7-clockprovider-と補助-api)と読み合わせる。

| 操作・情報 | 契約・責務 |
| --- | --- |
| `install_clock_provider*` と `clock_mode`・`clock_profile` | 注入操作は runtime registry に登録される clock capability を更新し、`clock_mode`・`clock_profile` はその観測面を提供する |
| `take_time_effects_snapshot`・`take_time_syscall_metrics` | 本章の capability / stage 監査へ流し込むための補助 API として扱う |
| timer 関連 capability | `core.time.timezone.*` とは別に、scheduler・timeout・sleep の基盤 capability として記録する |
| 正本の分担 | `clock_mode`・`clock_profile`・`take_time_effects_snapshot`・`take_time_syscall_metrics` の読み取り面は [std.system.inspect](#29-stdsysteminspect-runtime-監視とデバッグ)、provider 注入と registry 接続の正本は本節とする |

公開する補助 API、provider の状態と registry、集計の取り出し方・監査への転写の対応は F252・F256・F391・F392 で照合する。内部の集計単位や初期化処理を、公開の読み取り規約や全 consumer の対応へそのまま置き換えない。

### 28.2 Async との接続

[std.concurrency](../concurrency/reference.md)の timeout・sleep と時計設定は、次の契約で接続する。

| 対象 | 契約 |
| --- | --- |
| timeout・sleep | 本章で注入された `ClockProvider` を共有して動作する |
| `Virtual`・`Manual` clock mode | async task scope と一体で deterministic 実行を構成する。runtime 単体で完結するものとして扱わない |
| 時刻設定の不整合・provider 不足 | capability / stage 診断へ正規化し、`effects.contract.stage_mismatch` と同じ系統の監査語彙を使う |

共有する時計、task scope、診断・監査の対応は F252・F256・F391・F392 で照合する。時計モードの観測や一部の timeout 経路を、すべての task scope の決定性や、設定失敗の正規化を確認した証拠に広げない。

## 29. `std.system.inspect`: Runtime 監視とデバッグ

この節は、runtime の状態読み取りと観測を扱う。metrics 収集・統計取得、profiling、debugger 接続・capability 状態検査の入口を、次の宣言断片にまとめる。

```reml
fn start_metrics_collection(interval: Duration) -> Result<MetricsCollector, CapabilityError>
fn get_runtime_statistics() -> RuntimeStatistics
fn enable_profiling(config: ProfilingConfig) -> Result<Profiler, CapabilityError>
fn collect_profile_data(profiler: Profiler) -> ProfileData
fn attach_debugger(config: DebuggerConfig) -> Result<Debugger, CapabilityError>
fn inspect_capability_state(cap_id: CapabilityId) -> Result<CapabilityState, DebugError>
```

観測する情報と、公開時の条件は次のとおりである。

| 対象 | 契約 |
| --- | --- |
| `RuntimeStatistics` | `uptime`・`memory_usage`・`gc_statistics`・`capability_usage`・`thread_pool_status` を含む |
| profiling | allocation・io・capability call を追跡できる |
| debug API | `effect {debug}` を露出するため、公開面では capability / stage policy の管理下に置く |

更新や関連情報の正本は、次のように分ける。

| 責務・情報 | 正本・受け皿 |
| --- | --- |
| registry 更新・Stage 検証・bridge 設定変更・provider 注入 | `std.system.runtime`。時計の注入は[§28](#28-stdsystemruntime-time-provider-注入)を参照する |
| `ExecutionMetricsScope`・`RuntimeStatistics`・profiling・debugger・state inspection | 本節を `std.system.inspect` 側の受け皿とする。本節では状態読み取りと観測だけを扱う |
| transport 上の `metric_point.*`・`stream_meta.*`・`diagnostic_count` などの共有フィールド | 本章前半の [std.system.diagnostics](#3-stdsystemdiagnostics-metricpoint-と-numerictime-監査連携) |
| 監査相関・metadata naming | 本章前半の [std.system.audit](#6-stdsystemaudit-auditenvelope) |

6操作の公開名・型・効果・失敗と、collector・profiler・debugger の所有や終了、状態の観測範囲は実行台帳F384・F390・F392で照合する。scope の accessor や内部の診断観測 helper があることを、本節の全操作や全 target の接続完了として扱わない。

## 30. `std.system.runtime`: Runtime Bridge

bridge 契約は runtime と backend・plugin の接点であり、本章の公開面から参照される。本章が正本とする範囲と、内部実装へ委ねる範囲を次のように分ける。

| 対象 | 本章の扱い |
| --- | --- |
| bridge の取得・検証・metadata 供給 | 公開 facade の正本とする |
| bridge 診断・stage・監査キー | 本章前半の [std.system.diagnostics](#3-stdsystemdiagnostics-metricpoint-と-numerictime-監査連携)と同期させる |
| `Runtime.Capability.*`・`Backend.*` | 実装詳細の名前であり、本章から直接再エクスポートしない |
| bridge の実体・adapter・ABI 詳細 | [内部実装](../internal.md)または backend 文書へ委ねる |

次は、bridge の型と登録・照会・取得操作の契約を示す宣言断片である。宣言にある操作の利用者向け公開範囲は、block 後の説明に従う。

```reml
type RuntimeBridgeId = string

opaque type RuntimeBridgeReloadSpec

type RuntimeBridgeAuditSpec = {
  audit_domain: string,
  mandatory_events: Set<string>,
  requires_audit_effect: bool,
  rollout_checklist: List<string>,
}

opaque type RuntimeBridgeReloadHandle

type RuntimeBridgeDescriptor = {
  id: RuntimeBridgeId,
  stage: StageId,
  required_capabilities: Set<CapabilityId>,
  required_effects: Set<EffectTag>,
  target_profiles: Set<string>,
  reload: Option<RuntimeBridgeReloadSpec>,
  audit: RuntimeBridgeAuditSpec,
  manifest_path: Option<Path>,
}

enum RuntimeBridgeError =
  | RegistryUnavailable
  | AlreadyRegistered(RuntimeBridgeId)
  | NotFound(RuntimeBridgeId)
  | CapabilityViolation(RuntimeBridgeId, CapabilityId, StageRequirement, Option<StageId>, string, string)
  | TargetMismatch(RuntimeBridgeId, string, string)
  | StageViolation(RuntimeBridgeId, StageRequirement, StageId)
  | ReloadUnsupported(RuntimeBridgeId)
  | ReloadFailure(RuntimeBridgeId, Option<string>)

type RuntimeBridgeHandle = {
  id: RuntimeBridgeId,
  stage: StageId,
  reload: Option<RuntimeBridgeReloadHandle>,
}

fn register_bridge(descriptor: RuntimeBridgeDescriptor) -> Result<(), RuntimeBridgeError>
fn describe_bridge(id: RuntimeBridgeId) -> Option<RuntimeBridgeDescriptor>
fn acquire_bridge(id: RuntimeBridgeId) -> Result<RuntimeBridgeHandle, RuntimeBridgeError>
```

次の9操作は runtime 内部 operation である。

| 内部で扱う処理 | 操作 |
| --- | --- |
| bridge の登録・取得 | `register_bridge`・`acquire_bridge` |
| scope・family・registry・scheduler | `execution_scope`・`family_tag`・`get_capability_registry`・`get_default_scheduler` |
| capability の検証 | `verify_capability`・`verify_capability_stage`・`verify_requirement_set` |

型付き contract と native ABI は compiler / runtime 間の内部到達用に保持する。利用者 source から直接 import または call できる公開 API へは投影しない。利用者は `describe_bridge`・`runtime_capabilities`・`has_capability`・`std.system.inspect.*` などの公開 facade を使う。

型ごとの構築権限、保持する情報、current provider の制限は次のとおりである。

| 型・情報 | 契約 |
| --- | --- |
| `RuntimeBridgeDescriptor`・`RuntimeBridgeAuditSpec` | 利用者構築可能な immutable record。`required_capabilities`・`required_effects`・`target_profiles` は集合とし、重複と順序差を意味へ持ち込まない |
| `RuntimeBridgeHandle` | `acquire_bridge` だけが生成する読み取り専用の record。raw record literal から偽造できない。current provider は `reload = None` だけを返す |
| `RuntimeBridgeReloadSpec`・`RuntimeBridgeReloadHandle` | current provider 未接続の opaque 型。詳細 hot reload shape と callable を実装するまでは、descriptor / handle の `reload` に `Some` を供給する公開経路を設けない |
| `RuntimeBridgeError.CapabilityViolation` | 末尾2 payload は stable source code と detail。`actual_stage` は検出不能な失敗を `None` として保持し、情報を捨てて架空の Stage へ置換しない |
| `RuntimeBridgeId` | 所有する `string` alias。暗黙の trim・case fold・alias 正規化を行わない。空文字は register / describe / acquire の操作境界で拒否する |

公開 record と内部 descriptor・ABI、内部操作と公開 facade、失敗情報の保持は実行台帳F384・F386・F393で照合する。内部 adapter の既定値や ABI の簡略表現を、公開 record の新しい既定値・構築方法・失敗契約として採用しない。

### 30.1 bridge と target の責務境界

bridge と target の間では、検証の主体と診断への表示を次のように分ける。

| 対象 | 正本・扱い |
| --- | --- |
| bridge の取得・Stage 検証・target profile 照合・checklist 検証 | 本章を正本とする |
| portability 一般の失敗と bridge 固有の失敗 | 前者は `Target` 診断、後者だけを runtime bridge 診断として扱う |
| `RuntimeBridgeDescriptor.target_profiles` と `RunConfig.extensions["target"].profile_id` の比較 | 本章を正本とし、結果を diagnostics 側の `bridge.target.mismatch` へ射影する |
| `runtime_capabilities()` snapshot による bridge 有効 / 無効の判定 | 本章が判定し、diagnostics は結果を構造化表示するだけとする。field 非公開の `PlatformInfo` へ capability 集合を埋め込まない |

`runtime_capabilities()` は、取得時点の registry を `Set<RuntimeCapability>` へ snapshot する。`RuntimeCapability` は `string` alias なので、native では `Set<string>` の共有 carrier を用いる。copy 時に retain、scope 退出時に release し、返却集合は以後の registry 更新で変異しない。

profile 比較・checklist・有効性判定の入力と、snapshot の取得時点・所有・診断への射影は F393 で照合する。capability の Stage 記録や集合の取得だけを、target / checklist の照合や bridge 有効性判定の完了として扱わない。

### 30.2 bridge 診断へ供給する最小情報

`BridgeDiagnosticInfo` は、公開診断へ射影する前の runtime 側正規化データである。次の宣言断片に、診断へ供給する最小情報をまとめる。

```reml
type BridgeDiagnosticInfo = {
  id: RuntimeBridgeId,
  stage_required: Option<StageRequirement>,
  stage_actual: Option<StageId>,
  target_requested: Option<string>,
  target_detected: Option<string>,
  manifest_path: Option<Path>,
  checklist_missing: List<string>,
}
```

正規化から公開診断・監査への転写は、次の契約に従う。

| 段階・責務 | 契約 |
| --- | --- |
| diagnostics 側の転写 | `extensions["bridge"]` と `AuditEnvelope.metadata["bridge.*"]` へ転写する |
| 根拠データの正規化 | `bridge.contract.violation`・`bridge.target.mismatch`・`bridge.audit.missing_event`・`bridge.diff.invalid` の根拠データは、まず本構造に正規化してから送出する |
| 提示・transport | 本章前半の [std.system.diagnostics](#3-stdsystemdiagnostics-metricpoint-と-numerictime-監査連携)を参照する。本節は runtime 側の最小 metadata 契約だけを定義する |

内部 error から正規化データへの情報保存、入れ子の診断 field と監査キーへの転写、各失敗 code の送出経路は F393 で照合する。内部 map や補助的な Stage 記録があることだけで、公開診断と監査の両方に必要な情報が届くとは判断しない。

## 31. `std.system.runtime`: Parse Streaming Runtime 契約

`std.parse.stream` は continuation、flow control、feeder 統合のために runtime 側の capability と bridge を必要とする。本章ではその共有面だけを定義する。

公開 streaming API と状態・所有の規約は [std.parse.stream](../parse/reference.md#12-stdparsestream)と読み合わせる。次は、runtime と共有する capability の構成と、その照会操作の契約を示す宣言断片である。

```reml
type StreamRuntimeCapability = {
  feeder: Option<FeederCapability>,
  flow: Option<FlowCapability>,
  checkpoint_store: Option<CheckpointCapability>,
  diagnostics: AuditCapability,
  metrics: MetricsCapability,
}

fn stream_runtime() -> Option<StreamRuntimeCapability>
```

| 共有する面 | 契約・役割 |
| --- | --- |
| `feeder` | chunk 供給・await・close の契約を runtime 層で橋渡しする |
| `flow` | high / low watermark、push / pull / hybrid 切替、lag 計測を担当する |
| `checkpoint_store` | continuation の退避・再開で利用する任意 capability とする |
| `diagnostics`・`metrics` | streaming 監査イベントと CLI / IDE 観測点の出力先を共有する |
| 観測値の読み取り | `lag_nanos`・`buffer_fill_ratio`・`resume_count` などは [std.system.inspect](#29-stdsysteminspect-runtime-監視とデバッグ)を参照する |

型に示す capability と内部の metadata view、個々の操作の接続・所有・利用条件は実行台帳F328・F390・F394で照合する。ID の取得や設定値の保持を、chunk 供給・flow 制御・checkpoint 保存・イベント転送の実装完了として扱わない。

### 31.1 `RunConfig.extensions["stream"]` 共有

runtime は `RunConfig.extensions["stream"]` を parse 側と共有し、`checkpoint`・`resume_hint`・`flow`・`enabled`・`stats` を同じ意味で扱う。境界と要求量、flow の意味論は、次の条件に従う。

| 設定 | runtime 側との接続条件 |
| --- | --- |
| `checkpoint` | continuation の `last_checkpoint` と、runtime 側の checkpoint store に保存される境界が一致していなければならない |
| `resume_hint` | feeder へ伝える要求量の既定値とする。runtime 側で過剰に拡大してはならない |
| `flow` | parse 側の `FlowController` を runtime scheduler / transport 制御へ橋渡しする。意味論は parse 章側の定義を優先する |

設定の名前・値を共有することと、境界一致・要求量の制約・flow 制御の実効は分けて確認する。文字列の hint、要求バイト数、checkpoint の識別と位置、flow の設定・統計の対応は F312・F328〜F333・F394 で照合し、内部の型や既定値を新しい公開規則として補わない。

### 31.2 監査とメトリクス

runtime が転送するイベント、metrics で観測する値、監査へ付加できる情報を分けて読む。

| 対象 | 契約 |
| --- | --- |
| `parser.stream.progress`・`parser.stream.pending`・`parser.stream.error` | runtime は構造化イベントとして転送できなければならない |
| `StreamMeta.memo_bytes`・`resume_count`・`lag_nanos`・`buffer_fill_ratio` | metrics capability を通じて観測される |
| `stream.checkpoint`・`stream.pending_reason`・`stream.resume_count` | 監査 envelope に標準メタデータとして含めてよい |

表示・読み取り・相関の正本は次のように分ける。

| 責務 | 参照先 |
| --- | --- |
| transport 上の表示・収集規約 | 本章前半の [std.system.diagnostics](#5-stdsystemdiagnostics-可観測性メトリクスと-streaming-recover-の境界) |
| 観測値の読み取り | [std.system.inspect](#29-stdsysteminspect-runtime-監視とデバッグ) |
| 監査相関 | [std.system.audit](#6-stdsystemaudit-auditenvelope) |

内部の flow counter、packrat 統計、CLI JSON・監査 metadata と、上のイベント・観測値・任意 metadata の対応は F375・F394 で照合する。転送できるという必須条件、値を観測する経路、監査へ含める許可を同じ条件へまとめない。

### 31.3 Async / execution graph との接続

streaming parser と非同期実行を組み合わせる場合は、待機機構、設定の解釈、診断の対応を次のように扱う。

| 適用する場合 | 接続条件 |
| --- | --- |
| feeder が `Await` を返す | [std.concurrency](../concurrency/reference.md)の scheduler または同等の待機機構を要求する |
| `ExecutionGraph` が streaming parser を利用する | `RunConfig.extensions["async"].execution_plan` と `RunConfig.extensions["stream"].flow` を同時に解釈する |
| adaptive parallel 実行を行う | この場合でも、parse streaming の診断と `run` の診断は同値でなければならない |

設定値の保持と、待機・flow 制御・診断の接続は区別する。同時解釈の実行経路と診断の同値性を確かめる範囲は、実行台帳F328・F394・F395で照合する。

## 32. 内部実装注記: Fiber scheduler / EffectStack 実装境界

`std.concurrency` の runnable queue（実行待ちキュー）、fiber-local（fiber ごとに保持する）`EffectStack`、`ResumeFrame` の単発消費規約は、公開 API と capability / stage 検証に直接結びつく runtime 契約である。本章をその主受け先とする。

compiler 側は意味論を再定義せず、lowering と diagnostics metadata の追随だけを担当する。担当範囲は[§32.1](#321-compiler-側の責務境界)を参照する。

本節は内部実装境界を説明する注記であり、`std.system.runtime` の公開 facade を定義する節ではない。利用者向けの状態読み取りや observability API は [std.system.inspect](#29-stdsysteminspect-runtime-監視とデバッグ)を参照する。次は、内部の型と操作の契約を表す宣言断片である。

```reml
type FiberId = int
type EffectStack = int
type FiberContext = {
  id: FiberId,
  effect_stack: EffectStack,
}

type ResumeFrame

fn current_fiber() -> FiberContext                      // `effect {runtime}`
fn switch_fiber(next: FiberContext) -> FiberContext     // `effect {runtime}`
fn current_effect_stack() -> EffectStack                // `effect {runtime}`
fn enqueue(handle: SchedulerHandle, fiber: FiberContext, resume: ResumeFrame) -> () // `effect {runtime}`
fn dequeue(handle: SchedulerHandle) -> Option<(FiberContext, ResumeFrame)>           // `effect {runtime}`
fn park(handle: SchedulerHandle, fiber: FiberContext) -> ()                          // `effect {runtime}`
fn wake(handle: SchedulerHandle, fiber: FiberContext) -> ()                          // `effect {runtime}`
```

| 対象 | runtime 側の契約 |
| --- | --- |
| `Thread.spawn` | 新規 `FiberContext` と初期 `ResumeFrame` を生成し、runnable queue に `enqueue` する |
| `Thread.yield` | 現在の fiber と継続を queue へ戻し、`dequeue` で次の runnable を選ぶ |
| `Thread.join` | 対象 fiber が未完了なら `park` し、完了時に `wake` されるまで待機する |
| `EffectStack` | fiber-local とする。親の handler を継承する場合も、runtime が clone / snapshot を明示的に行う |
| `ResumeFrame` | ワンショットで消費する。再利用は `effects.handler.invalid_resume` として diagnostics / audit へ正規化する |
| target capability token `"thread.local"` が無い環境 | `runtime.fiber` を登録できない。単一 fiber 実行へのフォールバックを選んでよい |

単一 fiber へのフォールバックは選択の許可である。`Thread` operation の capability 不足時の拒否は [std.concurrency §13](../concurrency/reference.md#13-stdconcurrencytask-fiber--thread-効果)と読み合わせる。公開 `Fiber<T>` の所有・未 `join` 時の回収、内部表現と宣言断片の対応、handler 継承・継続の寿命・診断と監査への転写は F99・F390・F395 で照合する。

### 32.1 compiler 側の責務境界

内部実装の追随では、runtime が定める規約と compiler が伝播する情報を分ける。

| 対象 | 責務と管理先 |
| --- | --- |
| compiler / frontend | `perform Thread.spawn/yield/join` の lowering、`effects.handler.invalid_resume` と `effects.contract.stage_mismatch` の語彙整合、fiber 関連 metadata の伝播を担当する |
| runtime が定める実装詳細 | runnable queue の選択規則、`EffectStack` の clone / snapshot、`ResumeFrame` の実体表現は compiler の正本責務に含めない |
| 追随タスク | 実装詳細は runtime 章を主とする。compiler follow-up plan では lowering / diagnostics / IR metadata 確認だけを管理する |

`perform Thread.spawn/yield/join` は3操作をまとめた説明上の表記である。ソース構文は [Thread 効果](../../../spec/control/suspended-computation.md#thread_effect_fibers)を参照する。compiler から runtime までの操作名・metadata と診断の対応は F99・F131・F395 で照合する。

**設定・外部表現の責務**

manifest・schema のモデルと、設定の読み込み・反映を次のように分担する。

| 対象 | 責務・正本 |
| --- | --- |
| `reml.toml` 相当の manifest モデル、manifest 読込、manifest 検証、DSL metadata | [std.encode](../encode/reference.md) |
| `project.version` と `Schema.version` の整合規約 | manifest 側の形式契約と schema 側の外部表現契約を接続する規約として、`std.encode.manifest.validate` と `std.encode.schema.model` を正本とする |
| `parse_yaml_stream` のような stream-based config parsing helper | `std.system.config.*` の load/apply 面に属する |
| schema 本体、change set の正準モデル、migration plan、quality stats | `std.encode.schema.*` と `std.db.migration.*` の責務とする |

論理 API・package と物理配置の対応は [std.db](../db/reference.md)も参照する。この責務表と manifest / schema / config の実装経路との対応は F384・F395 で照合する。

## 33. 型付きCLIと環境照会

`std.system.cli` のデコーダは、引数から読み取る値の型を指定する。`command` にデコーダを渡し、`parse` の成功結果から型付きの値を取得する。環境変数は `std.system.env.get` で参照する。

### 33.1 解析エラー

```reml
type CliError = {
  kind: CliErrorKind,
  message: string,
  hint: Option<string>,
}

enum CliErrorKind =
  | MissingArgument
  | UnknownFlag
  | UnknownCommand
  | ValueParseFailed
```

`parse` の失敗は `Err(CliError)` で返る。利用側は `kind` で分岐し、`message` と任意の `hint` を表示に使える。返却値は入力のコマンドや引数列を破棄した後も使用できる。

### 33.2 `std.system.cli` / `std.system.env` 正準公開面

`std.system.cli` は、型付き decoder を合成する正準公開面である。次は、正準 CLI・環境照会と `process.arg` の契約を示す宣言断片である。

```reml
opaque type ArgDecoder<T>
opaque type CliCommand<T>

fn std.system.cli.flag(name: string, help: string) -> ArgDecoder<bool>
fn std.system.cli.command<T>(name: string, about: string, decode: ArgDecoder<T>) -> CliCommand<T>
fn std.system.cli.option<T>(name: string, help: string, value: ValueDecoder<T>) -> ArgDecoder<Option<T>>
fn std.system.cli.positional<T>(name: string, help: string, value: ValueDecoder<T>) -> ArgDecoder<T>
fn std.system.cli.subcommand<T>(name: string, command: CliCommand<T>) -> ArgDecoder<T>
fn std.system.cli.subcommands<T>(commands: List<CliCommand<T>>) -> ArgDecoder<T>
fn std.system.cli.zip<T, U>(left: ArgDecoder<T>, right: ArgDecoder<U>) -> ArgDecoder<(T, U)>
fn std.system.cli.map<T, U>(decoder: ArgDecoder<T>, transform: (T) -> U) -> ArgDecoder<U>
fn std.system.cli.parse<T>(command: CliCommand<T>, args: List<string> = argv()) -> Result<T, CliError>
fn std.system.cli.render_help<T>(command: CliCommand<T>, width: uint = 80) -> string
fn std.system.cli.dispatch<T>(command: CliCommand<T>, run: (T) -> Result<ExitCode, Diagnostic>) -> ExitCode !{process}
fn std.system.env.cache_dir(app: string) -> Result<Path, EnvError> !{runtime}
fn std.system.env.config_dir(app: string) -> Result<Path, EnvError> !{runtime}
fn std.system.env.current_dir() -> Result<Path, EnvError> !{runtime}
fn std.system.env.current_exe() -> Result<Path, EnvError> !{runtime}
fn std.system.env.get(name: string) -> Result<Option<string>, EnvError> !{runtime}
fn std.system.env.home_dir() -> Result<Option<Path>, EnvError> !{runtime}
fn std.system.env.temp_dir() -> Result<Path, EnvError> !{runtime}
fn std.system.process.arg(command: Command, value: string) -> Command
```

**型と名前の対応**

| 対象 | 正準化・型の共有 |
| --- | --- |
| `Text` | source spelling であり、この版の compiler 型契約では `string` へ正規化する |
| `ValueDecoder<T>`・`ExitCode` | `ValueDecoder<T>` は純粋な `(string) -> Result<T, CliError>`、`ExitCode` は `int` の型 alias とする。compiler 内部ではこの基底 shape へ正規化し、型検査・ABI 選択を行う。decoder closure は通常の closure retain/release に従い、decode 失敗を panic や黙示既定値へ変換しない |
| `Path`・`Command`・`EnvError` | それぞれ既存 [std.path](../path/reference.md) / [std.platform](../platform/reference.md)の正準 type identity を共有し、`std.system` 固有の同形別型を作らない。`Path` spelling は現 compiler の `Path` / `PathBuf` 正準 identity へ正規化する |

**CLI の評価・所有・失敗**

| 操作・対象 | 契約 |
| --- | --- |
| `parse` の `args` 省略 | 呼出し側で runtime 組み込み `argv()` を一度だけ評価し、明示的な第2引数へ展開する。空配列を渡したり、環境を複数回読んだりしてはならない |
| `ArgDecoder<T>`・`CliCommand<T>` | immutable shared owner とする。構築時は入力を借用し、返却値が decoder 構成、文字列、クロージャ、入れ子のコマンドを保持する。copy は retain、scope 退出は release、最後の owner で一度だけ再帰的に破棄する |
| `option` | 対応する引数がない場合は `Ok(None)` 相当を生成する。値がある場合だけ `ValueDecoder<T>` を一度呼ぶ |
| `positional` | 不足は `CliErrorKind.MissingArgument` を返す。値のデコーダが失敗した場合は、デコーダが返した `CliError` を保持する |
| `subcommand` | 先頭 token を名前と照合し、入れ子 command へ残りの token を渡す |
| `subcommands` | 先頭トークンに一致するコマンドを、構築時に付けた名前で選ぶ。選んだコマンドだけに残りの引数を渡す。異なる結果型を持つコマンドは `map` で共通の型へ変換できる |
| `zip` | 一つのコマンド内で引数を解析する二つのデコーダを組み合わせ、結果を左・右の順にタプルで返す。フラグとオプションは名前で、位置引数はデコーダに現れる順で割り当てる。名前付き引数があるときの `--` 以降は位置引数とする。サブコマンドの選択は先頭トークンで行い、選んだコマンド内で `zip` を使える |
| `map` | 入力のデコーダが成功した場合だけ変換関数を一度呼ぶ。引数列の照合は各デコーダを呼ぶ前に済ませ、値の変換は左から右へ行う |
| `render_help` | command 構成だけを読み、幅を1以上へ正規化して決定的な owned `string` を返す。ambient 端末幅を暗黙に読まない |
| `dispatch` | `argv()` を一度だけ取得して `parse` し、成功時だけ `run` を一度呼ぶ。parse 失敗または `run` の `Err(Diagnostic)` は非ゼロの `ExitCode` へ写像する。process effect を持つが、runtime 内から process を強制終了しない |

**環境照会と process builder**

| 操作 | 返却値と失敗の扱い |
| --- | --- |
| `std.system.env.get` | キーを借用し、成功時の `Some` に ambient 環境から複製した独立 owned `string` を格納する。未定義は `Ok(None)`、権限拒否・符号化失敗・platform I/O 失敗は対応する `EnvError` を持つ owned `Err` とする |
| `cache_dir`・`config_dir` | 空、NUL、target の path separator を含む `app` を OS 照会前に拒否する。成功時は app 固有 directory を表す独立 owned `Path` を返す |
| `home_dir` | 有効な home directory を特定できない場合は `Ok(None)`、値がある場合は独立 owned `Path` を返す |
| `current_dir`・`current_exe`・`temp_dir` | 取得・符号化・platform 失敗を `EnvError` へ保存し、架空の既定 path へ置換しない |

`temp_dir` の旧草案の `Path` 返却は platform 章の失敗契約と衝突するため、正準署名を `Result<Path, EnvError>` へ補正する。

`std.system.process.arg` は、入力 `Command` を呼出し中だけ借用する。既存の program、args、cwd、env を保持した新しい immutable `Command` owner を返す。入力 command は呼出し後も利用でき、返却 command の drop は入力 owner へ影響しない。

`std.system.cli` と `std.system.env` はモジュールを指定して利用する。型と所有権、引数省略の評価、文字列とパスの扱いは F14・F86・F384・F396 に対応する。

#### 33.2.1 `std.system.process` builder / execution 公開面

process の構築・出力取得と、実行中の子 process を表す `Child` の契約を示す。次は公開型と8操作の契約を表す宣言断片である。

```reml
type OutputOptions = {
  max_stdout_bytes: uint,
  max_stderr_bytes: uint,
  timeout: Option<Duration>,
}

type ProcessOutput = {
  status: ExitStatus,
  stdout: bytes,
  stderr: bytes,
}

opaque type Child

type StdioOptions = {
  stdin: Option<Path>,
  stdout: Option<Path>,
  stderr: Option<Path>,
}

fn std.system.process.args(command: Command, values: Iter<string>) -> Command
fn std.system.process.command(program: Path) -> Command
fn std.system.process.cwd(command: Command, path: Path) -> Command
fn std.system.process.env(command: Command, key: string, value: string) -> Command
fn std.system.process.output(command: Command, options: OutputOptions) -> Result<ProcessOutput, ProcessError> !{process, io.blocking}
fn std.system.process.spawn(command: Command) -> Result<Child, ProcessError> !{process}
fn std.system.process.stdio(command: Command, options: StdioOptions) -> Command
fn std.system.process.terminate(child: &write Child, grace: Duration) -> Result<ExitStatus, ProcessError> !{process}
```

**構築と返却値**

| 対象 | 契約 |
| --- | --- |
| 既存型の identity | `Command`・`ProcessError`・`ExitStatus` は [std.platform](../platform/reference.md)、`Path` は [std.path](../path/reference.md)、`Duration` は [std.time](../time/reference.md)の既存 identity を共有する。同名の portable 複製型を作らない |
| `command`・`arg`・`args`・`cwd`・`env`・`stdio` | persistent builder とする。入力 record を変更せず、変更 field だけを置き換え、未変更の nested owner を保持した新しい `Command` を返す。`args` は反復順を保存する。環境 key は後勝ちだが、空 key、NUL、target で表現不能な値は process 開始前に拒否する |
| `OutputOptions` | 各 stream の上限を独立に適用する。上限超過、timeout、spawn 失敗、権限拒否は `ProcessError` とし、切り詰めた出力を成功として返さない。暗黙 default 引数は正準 signature に含めず、呼出し側が options を明示する |
| `ProcessOutput` | `stdout` と `stderr` は子 process 終了後の独立 owned `bytes` とする。`status` は既存 `ExitStatus` identity を使う |

**`Child`・stdio・終了処理**

| 対象 | 所有・終了の条件 |
| --- | --- |
| `Child` | clone 不能な unique owner とする。`spawn` がlive handleを構築し、終了を観測した時点で一度だけ回収する。終了状態を保存した `Child` は待機操作で再照会できる。実行中の子を手放すと、子は動作を続け、POSIXではランタイムが自然終了後の回収を引き継ぐ。解放済み・異種のハンドルや終了後の停止操作には型付き `ProcessError` を返す |
| `stdio` | 3 stream を path redirect へ設定する。未指定 stream は provider 既定を明示的に選択し、provider が表現できない組合せを黙って無視しない |
| `terminate` | まず通常終了を有限の `grace` 期間だけ待ち、期限後に強制終了して回収する。負の `Duration`、無限待機、zombie 化、kill だけ実行して wait を省く成功経路は禁止する |

native provider が未接続の target では、上記8 API を `Unsupported` へ fail-close する。Wasm や未監査 target を、portable という名前だけで supported へ昇格しない。

待機操作による `Child` の状態変化は、次の§33.2.2で扱う。公開型と native carrier、上限の適用・失敗時の回収、unique owner と target ごとの実装経路は実行台帳F396・F397で照合する。

#### 33.2.2 process wait / terminal 公開面

待機中の `Child` を保持する場合と、終了状態を取得して terminal 化する場合を区別する。次は待機2操作・terminal3操作と公開型の契約を示す宣言断片である。

```reml
type StandardStream = Stdin | Stdout | Stderr

type TerminalError = {
  operation: string,
  message: string,
  os_code: Option<int>,
}

type TerminalSize = {
  rows: uint,
  columns: uint,
}

fn std.system.process.try_wait(child: &write Child) -> Result<Option<ExitStatus>, ProcessError> !{process}
fn std.system.process.wait(child: &write Child, deadline: Option<Deadline>) -> Result<ExitStatus, ProcessError> !{process, io.blocking}
fn std.system.process.exit_code(status: ExitStatus) -> Option<uint>
fn std.system.process.exit_signal(status: ExitStatus) -> Option<Signal>
fn std.system.terminal.is_terminal(stream: StandardStream) -> bool !{runtime}
fn std.system.terminal.read_secret(prompt: string) -> Result<SecretText, TerminalError> !{io, security}
fn std.system.terminal.size(stream: StandardStream) -> Result<TerminalSize, TerminalError> !{runtime}
```

**待機と `Child` の状態**

`wait` の `deadline` は、既存の `std.time.Deadline` identity を共有する。default 引数は正準署名に含めない。無期限待機を選ぶ場合は `None` を明示する。

`wait`・`try_wait`・`terminate`・`output` が返す `ExitStatus` は同じ照会規則を持つ。終了コードを返した子では `exit_code` が `Some(code)` を返す。Unixでシグナルにより終了した子では `exit_signal` が `Some(signal)` を返す。両方が `Some` になることはなく、どちらにも分類できない終了状態は両方とも `None` となる。低水準の [platform の待機](../platform/reference.md#34-process) が返した `ExitStatus` にも同じ照会を使える。

| 結果・条件 | 意味 | `Child` の扱い |
| --- | --- | --- |
| `try_wait` の `Ok(None)` | process がまだ実行中であることだけを表す | live `Child` を保持する |
| `try_wait` の `Ok(Some(status))`、または `wait` の成功 | 終了状態を取得した | 初めて終了を観測したときにOS上の回収を一度だけ行い、終了状態を保存する |
| 終了状態を保存済みの `Child` に対する待機 | `wait` は保存済みの状態を返し、`try_wait` は同じ状態を `Some` に包んで返す | 保存済みの状態を保持する。追加のOS回収は行わない |
| 終了した子に対する `terminate` | `ProcessError` を返す | すでに取得できる終了状態を保持する |
| `wait` の期限切れ | `TimedOut` の `ProcessError` を返す | 子 process を kill または consume しない |

**terminal の入力と失敗**

| 対象 | 契約 |
| --- | --- |
| `StandardStream` | 値を付加しない閉じた和型とする。内部タグは `StandardStream.Stdin` が0、`StandardStream.Stdout` が1、`StandardStream.Stderr` が2。不明 tag や異種値を標準 stream へ暗黙変換しない |
| `is_terminal` | 指定 stream が対話端末である場合だけ `true` を返す。invalid stream、redirect、pipe、利用不能 provider は `false` へ fail closed する |
| `size` | 対話端末の行数・列数を `TerminalSize` として返す。非TTY、取得不能、不正 provider 応答は `TerminalError` とし、推測値や固定値へ fallback しない |

`read_secret` は対話端末を必須とし、prompt を表示している間だけ echo を無効化する。成功、読み取り失敗、panic unwind を含む全経路で echo を復元する。返却値には既存の opaque `SecretText` identity を使う。Wasm および未接続 provider では利用可能性を主張しない。

**`TerminalError` の公開 field**

| field | 内容 |
| --- | --- |
| `operation` | 失敗した正準 path |
| `message` | 表示可能な説明 |
| `os_code` | native OS code が存在するときだけ `Some` を保持する |

内部 Rust enum や platform 固有 layout は公開しない。待機の状態・期限切れ後の保持、stream の型 identity、不正応答の拒否と echo 復元、`SecretText` の owner・表示・破棄への接続は F397 で照合する。

#### 33.2.3 子プロセスの管理スコープ

`std.system.process.with_child` は子を起動し、本体の実行中だけ `Child` を借用させる。子から取得した独立のデータは本体の結果として返せる。成功値、失敗値、クロージャを通じた `Child` の持ち出しは型検査で拒否する。

```reml
enum ChildScopeError<E> =
  Start(ProcessError)
  | Body(E, Option<ProcessError>)
  | Wait(ProcessError, Option<ProcessError>)

fn std.system.process.with_child<T, E>(
  command: Command,
  wait_timeout: Duration,
  cleanup_timeout: Duration,
  body: fn(Child) -> Result<T, E>,
) -> Result<T, ChildScopeError<E>> !{process, io.blocking}
```

呼び出しの効果には `process`、`io.blocking` と本体の効果が含まれる。

正常退出時は、回収済みなら本体の成功値を返し、実行中なら `wait_timeout` の期間だけ自然終了と回収を待つ。待機に失敗した場合は `Wait` で主原因を返す。期限切れの主原因は `TimedOut` とする。起動前の入力検査や子の起動に失敗した場合は `Start` を返し、本体は呼び出さない。

本体の失敗・中断・協調的な取消し、または待機の失敗時には、未終了の子を停止し、`cleanup_timeout` の期間内に回収を確認する。両方の期限は単調時計で判定する。ゼロの期間では待機せずに終了状態を確認する。後始末で停止要求が必要な場合は、ゼロの期間でも要求を送る。回収未完了なら、POSIXではランタイムが残る回収を引き継ぐ。

`Body` の最初の値は本体が返した `E` である。`Body` と `Wait` の二番目の値は、回収を確認できた場合は `None`、回収未完了の場合はその原因を表す `Some(ProcessError)` となる。本体の `panic` や取消しでは中断理由を主とし、回収未完了を同じ診断に追加する。複合失敗は [D19 の退出規則](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer) に従う。

### 33.3 `std.platform.system` / `std.system.config` との役割分担

argv の解析、環境・platform 情報の取得、設定の反映を次のように分担する。

| 対象・段階 | 責務と順序 |
| --- | --- |
| `std.system.cli` | 引数列を解析する。環境変数は `std.system.env.get`、実行中のプラットフォーム情報は [std.platform.system](../platform/reference.md) を参照する |
| target / compat 設定の反映 | `std.platform.system` で取得した設定を、CLI オプションの解決後に `std.system.config` 側の設定面へ反映する |
| CLI 実装で必要な環境値 | `std.system.env.get` で取得し、未設定と取得失敗を扱う |

設定の責務は[§16 std.system.config](#16-stdsystemconfig-基本責務)も参照する。環境API、プラットフォームAPI、実装内部の取得経路、target / compat の取得順と設定への反映経路は F86・F384・F396・F397 で照合する。

<a name="35-公開mir-flagsconfigenvironment-slice"></a>

### 33.4 公開 MIR のフラグ・設定・環境照会

公開MIR engine における値操作と環境参照の契約を示す。この節で扱う操作と失敗の条件は次のとおりである。

| 対象 | 公開MIR engine の契約 |
| --- | --- |
| 型付きCLIのデコーダ構築と合成、引数列を明示した `parse`、`render_help` | 純粋な値操作として実装する |
| `std.system.config.compatibility_profile` | 純粋な値操作として実装する |
| 未知 flag、位置引数不足、未知 profile | panic ではなく `Err` を返す |

環境参照は、要求する capability と実行 profile ごとの読み取り元を分けて確認する。

| 対象・profile | 条件・優先順位 |
| --- | --- |
| `std.system.env.get` | `environment` capability を要求する。権限がなければ環境を参照せず `Err` の `PermissionDenied` を返す |
| normal profile | `--env KEY=VALUE` を ambient 環境より優先する |
| deterministic profile | 明示 map だけを読む |

環境参照には、呼び出し元の `runtime` 効果と実行時の `environment` 権限が必要になる。

値の公開型・失敗 carrier と操作 identity、profile の入力・権限検査と環境参照、診断・監査への接続は F19・F131・F286・F384・F396・F398 で照合する。ここに列挙した値操作の契約を、CLI 全操作・全 engine・全 target の実行確認へ広げない。

## 34. `std.system.diagnostics`: CLI 診断と監査

CLI の解析失敗と監査では、診断コード、記録する情報、正本の分担を次のように扱う。

| 対象 | 契約 |
| --- | --- |
| 解析失敗の診断 | `Diagnostic.code = "cli.parse.failed"` を既定とする |
| 解析の監査 | runtime の CLI helper は成功時に `event.kind="cli.parse"` と `cli.command` / `cli.flags` / `cli.args` を内部の監査レコードへ記録する。 |
| 正本の分担 | `cli.parse.failed` と CLI diagnostics transport は [std.system.diagnostics](#5-stdsystemdiagnostics-可観測性メトリクスと-streaming-recover-の境界)に従う。公開 `AuditEvent` の拡張ラベルには `Custom(string)` を使う。 |

診断と監査の送出経路は実行台帳F374・F377・F398で照合する。

### 34.1 `CliDiagnosticEnvelope` の最小契約

`CliDiagnosticEnvelope` は、公式 CLI が診断 transport を共通化するための最小構造である。次は、その構造の契約を示す宣言断片である。

```reml
type CliDiagnosticEnvelope = {
  command: CliCommand,
  phase: CliPhase,
  run_id: Uuid,
  diagnostics: List<Diagnostic>,
  summary: CliSummary,
  exit_code: ExitCode,
}
```

| 対象 | 最小契約・委譲先 |
| --- | --- |
| `summary` | `inputs`・`started_at`・`finished_at`・`artifact`・`stats` を持つ集約情報とする。`stats` には最低限 `diagnostic_count` を含める |
| `run_id`・`command`・`phase` | `AuditEnvelope.metadata` と同じ値を共有し、CLI / IDE / audit log の相関を可能にする |
| 出力モードと保存の扱い | 出力モードごとの整形規約と永続ストア運用は guides 側へ委ねる |
| 整形・更新・運用の正本 | テキスト / JSON / NDJSON の整形差分とgolden更新は[CLI診断の出力と検証](../../../docs/guides/tooling/diagnostic-format.md)を参照する |

ここで使う型名と正準 CLI 型、[診断 wire schema](../../../compiler/frontend/schemas/diagnostic.schema.json)、公式 CLI の出力・監査 metadata との対応は F374・F375・F376・F396・F398 で照合する。最小構造、個々の診断の schema、出力モードごとの表示・保存の規約を分けて読む。
