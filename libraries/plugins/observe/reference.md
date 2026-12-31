# `official.observe` の診断・ログ・メトリクス・トレース

<a name="official-observe-package-specification"></a>

診断・ログ・監査の転送、メトリクスの記録、トレースの作成を扱う。

ログ値の構築・送出は[標準の構造化ログ](../../std/observability/reference.md)、診断と監査の共通型は[システムの診断・監査契約](../../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査)を参照する。転送時の伏せ字は[ブリッジ固有の規則](#4-循環防止とredaction)に従う。

| 作業 | 参照先 |
| --- | --- |
| 診断やログを別の出力へ転送する | [ブリッジの作成・登録・解除](#3-bridge-api)と[転送の循環防止と秘匿化](#4-循環防止とredaction) |
| 件数や分布を記録する | [カウンター](#5-metric-api)と[ヒストグラム](#8-histogram-api) |
| Span を作り、実行範囲と結び付ける | [Span の生成](#12-span生成)と[同期スコープとコンテキストの伝播](#9-trace-apiとpropagation) |
| 提供元を終了する | [提供元の終了と後始末](#10-provider-shutdown) |

<a name="1-適用範囲"></a>

## パッケージの有効化

`reml-official-observe` は、次の機能を提供する、版を持つ公式 package（versioned official package）である。

- 診断・log・trace・security audit 間の一方向 bridge。
- 上限を持つ metric registry（bounded metric registry）。
- 同期 scope の trace context と carrier propagation。

core `std.*` には含まれない。解決・検証済み package artifact がある consumer だけで、`official.observe` namespace を公開する。

| 項目 | 値 |
| --- | --- |
| package | `reml-official-observe@0.1.x` |
| namespace | `official.observe` |
| ABI | `reml-official-observe-0.1-v1` |

package が不在の場合は、import/package 解決時に拒否する。次の流用・登録は行わない。

| 対象 | 禁止する扱い |
| --- | --- |
| compiler 内部の `MetricPoint` と diagnostic audit helper | 公開 alias として流用しない。 |
| `std.system.RuntimeBridgeHandle` | 公開 alias として流用しない。 |
| core registry | 暗黙に登録しない。 |

同名の内部モデルと公開契約の区別は[std.system §3](../../../runtime/reference/diagnostics-audit-capabilities.md#3-stdsystemdiagnostics-metricpoint-と-numerictime-監査連携)、runtime bridge との境界は[std.system §30](../../../runtime/reference/diagnostics-audit-capabilities.md#30-stdsystemruntime-runtime-bridge)を参照する。循環防止と redaction は[転送の循環防止と秘匿化](#転送の循環防止と秘匿化)、初回 provider と対応環境は[所有権・ABI・対応環境](#所有権abi対応環境)と読み合わせる。package の登録条件・内部型との境界と各 consumer の対応は実行台帳F818で照合する。

<a name="2-公開型"></a>

## ブリッジとカウンターの公開型

```reml
pub opaque type Bridge
pub opaque type BridgeHandle
pub type BridgeError =
  | InvalidOptions
  | AlreadyInstalled
  | AlreadyDetached
  | DeadlineExpired
  | LimitExceeded
  | ProviderUnavailable
  | ProviderFailure

pub readonly record DiagnosticLogOptions {
  include_notes: bool,
  max_message_bytes: uint,
}

pub readonly record LogTraceOptions {
  minimum_level: uint,
  max_attributes: uint,
}

pub readonly record SecurityAuditOptions {
  redact_all_values: bool,
  max_attributes: uint,
}

pub opaque type Counter
pub type MetricValue = Int(int) | Float(float) | Text(string) | Bool(bool)

pub readonly record MetricOptions {
  description: string,
  unit: string,
  max_attributes: uint,
}
```

| 型 | 役割・構築条件 |
| --- | --- |
| `Bridge` | 未 install の設定を表す。 |
| `BridgeHandle` | install 済みの resource を表す。 |
| `Counter` | registry cell への opaque reference を表す。 |
| `DiagnosticLogOptions`、`LogTraceOptions`、`SecurityAuditOptions`、`MetricOptions` | 利用者が構築できる readonly record。 |

上の3つの opaque 型を、raw record literal や他 package の foreign owner から偽造してはならない。ABI v1 は、options の default 値を補わない。

Bridge の生成・install・detach は[ブリッジの作成・登録・解除](#ブリッジの作成登録解除)、Counter の生成と更新は[カウンター](#カウンター)、Histogram・trace の追加型は[ヒストグラムとトレースの公開型](#ヒストグラムとトレースの公開型)を参照する。本節の9型・11 constructor の identity、readonly、構築権限と所有の照合事項は実行台帳F819へ引き継ぐ。

<a name="7-histogramtrace追加型"></a>

## ヒストグラムとトレースの公開型

```reml
pub readonly record HistogramOptions {
  description: string,
  unit: string,
  bounds: List<float>,
  max_attributes: uint,
}

pub opaque type Histogram
pub type ObserveError =
  | InvalidOptions
  | LimitExceeded
  | ProviderUnavailable
  | DeadlineExpired
  | AlreadyShutdown
  | InvalidHandle
  | Internal

pub readonly record TraceContext {
  trace_id: string,
  span_id: string,
  sampled: bool,
}

pub opaque type Span
pub record HeaderMap { entries: Map<string, string> }
pub type TraceError =
  | InvalidCarrier
  | InvalidContext
  | LimitExceeded
  | ProviderShutdown
  | Internal
```

追加型の identity と構築権限は、次のように区別する。

| 型 | identity・構築の規則 |
| --- | --- |
| `official.observe.Histogram` | package-qualified nominal identity を持つ。`std.math.Histogram` とは別型である。 |
| `official.observe.Span` | package-qualified nominal identity を持つ。`std.parse.Span` とは別型である。 |
| `TraceContext` | operation だけが生成する。 |
| `HeaderMap` | 利用者が構築できる mutable nominal record。 |

`Span` はパッケージの `official.observe.trace.span` が生成する。同期スコープを切り替えるには、その値を `in_span` に渡す。

同名の core 型は[std.math §5](../../std/math/reference.md#5-統計データ品質サポート)と[std.parse §6](../../std/parse/reference.md#6-入力モデルとスパン)、Span の生成と trace 操作は[Span の生成](#span-の生成)と[同期スコープとコンテキストの伝播](#同期スコープとコンテキストの伝播)を参照する。追加7型・12 constructor の identity、構築・可変性と所有の照合事項は実行台帳F824へ引き継ぐ。

<a name="3-bridge-api"></a>

## ブリッジの作成・登録・解除

```reml
pub fn official.observe.bridge.detach(handle: BridgeHandle) -> Result<(), BridgeError> !{observe}
pub fn official.observe.bridge.diagnostic_to_log(options: DiagnosticLogOptions) -> Bridge
pub fn official.observe.bridge.flush(handle: BridgeHandle, deadline: Deadline) -> Result<(), BridgeError> !{observe, io.async}
pub fn official.observe.bridge.install(bridge: Bridge) -> Result<BridgeHandle, BridgeError> !{observe}
pub fn official.observe.bridge.log_to_trace(options: LogTraceOptions) -> Bridge
pub fn official.observe.bridge.security_to_audit(options: SecurityAuditOptions) -> Bridge
```

Bridge の生成と install は、次のように所有を扱う。

| 操作 | 入力・返却値と登録の条件 |
| --- | --- |
| builder 3関数 | options を呼出し中だけ借用（borrow）し、新しい unique `Bridge` を返す。 |
| `install` | `Bridge` を消費する。検証と登録がすべて成功した場合だけ、live な `BridgeHandle` を返す。 |

同一 Bridge identity の二重 install は `AlreadyInstalled` とし、部分登録しない。

`flush` は live な handle を借用する。期限と drain の関係は、次のとおりである。

| 期限へ到達する時点 | 結果と handle の状態 |
| --- | --- |
| 呼出し開始時点で既に期限切れ | drain 前に `DeadlineExpired` を返す。 |
| drain 中に期限へ到達 | handle を live のまま残し、retry または detach を許す。 |

`detach` は handle を消費し、上限を持つ pending queue（bounded pending queue）を drain して登録を解除する。detached / foreign carrier、二重 detach、detach 後の flush は fail-close する。最後の破棄（final drop）は、繰り返しても安全な（idempotent）best-effort detach を行う。

型と options は[ブリッジとカウンターの公開型](#ブリッジとカウンターの公開型)、転送時の制約は[転送の循環防止と秘匿化](#転送の循環防止と秘匿化)を参照する。期限の一般契約は[std.time §5.1.2](../../std/time/reference.md#512-arithmetic-と-deadline)と[std.concurrency §4.3](../../std/concurrency/reference.md#43-stream-pullpipeと同期owner)にある。Bridge の所有・期限・解除と pending queue の照合事項は実行台帳F820へ引き継ぐ。

<a name="4-循環防止とredaction"></a>

### 転送の循環防止と秘匿化

転送された event には、package-private な origin と hop を付加する。再転送には、次の制約がある。

- 各 bridge は、自身の origin を持つ event を再転送しない。
- ABI v1 では、hop が1以上の入力を再転送しない。

循環抑止は通常の成功として扱い、queue を変更しない。

security-to-audit bridge は、次の規則で値を `[redacted]` に置換する。

| 条件 | 置換する値 |
| --- | --- |
| 属性 key が、大文字小文字を区別せず `credential`、`password`、`secret`、`token` のいずれかを含む | その属性 key の値を常に置換する。 |
| `redact_all_values` が true | routing metadata 以外の全値を置換する。 |

redaction 前の値を、pending queue や error message へ複製してはならない。

Bridge の上限は、次のとおりである。

| 対象 | 上限 |
| --- | --- |
| message | 1..65536 UTF-8 bytes |
| bridge 属性 | 0..32件 |

- 上限外の options は、install 時に `InvalidOptions` とする。
- event の上限超過は `LimitExceeded` とし、queue を変更しない。

登録と解除は[ブリッジの作成・登録・解除](#ブリッジの作成登録解除)と読み合わせる。hop の境界、秘匿化する値の範囲と queue への公開条件の照合事項は実行台帳F821へ引き継ぐ。

## メトリクス

<a name="5-metric-api"></a>

### カウンター

```reml
pub fn official.observe.metric.add(
  counter: Counter,
  value: uint,
  attributes: Map<string, MetricValue>,
) -> Result<(), BridgeError> !{observe}

pub fn official.observe.metric.counter(
  name: string,
  options: MetricOptions,
) -> Result<Counter, BridgeError> !{observe}
```

`counter` は、name と正規化済み unit で registry cell を同定する。同じ identity と同じ options なら、cell を共有する。description または limit が異なる場合は `InvalidOptions` とし、mutable state を alias しない。

| 入力 | 範囲 |
| --- | --- |
| name | 1..255 bytes |
| description | 0..4096 bytes |
| unit | 0..128 bytes |
| `max_attributes` | 0..32 |

`add` は、Counter と属性 graph を借用する。属性には、次の上限を適用する。

| 対象 | 上限 |
| --- | --- |
| 属性数 | `MetricOptions.max_attributes` 以下、かつ32件以下 |
| key | 1..128 bytes |
| Text payload | 最大4096 bytes |
| key/value の概算 serialized 合計 | 最大16384 bytes |

全属性と検査付き（checked）UInt 加算を検証してから、一度だけ atomic 更新する。上限超過または overflow は `LimitExceeded` とし、counter 値を変更しない。

Counter と MetricValue は[ブリッジとカウンターの公開型](#ブリッジとカウンターの公開型)、Histogram の生成と記録は[ヒストグラム](#ヒストグラム)を参照する。registry の同一性・寿命、属性の上限と atomic 更新の照合事項は実行台帳F822へ引き継ぐ。

<a name="8-histogram-api"></a>

### ヒストグラム

```reml
pub fn official.observe.metric.histogram(
  name: string,
  options: HistogramOptions,
) -> Result<Histogram, ObserveError> !{observe}

pub fn official.observe.metric.record(
  histogram: &Histogram,
  value: float,
  attributes: &Map<string, MetricValue>,
) -> Result<(), ObserveError> !{observe}
```

Histogram の入力には、次の条件を適用する。

| 入力 | 条件 |
| --- | --- |
| name | 1..255 UTF-8 bytes |
| bounds | 有限値だけを、厳密昇順に最大128件 |
| `max_attributes` | 0..32 |

name と正規化済み unit が同じ登録は、description、bounds、limit が完全一致するときだけ cell を共有する。

`record` は、live handle、有限 value、属性 graph、上限をすべて検証してから、bucket count、total count、sum を一度だけ更新する。

失敗時は、すべての aggregate を不変に保つ。属性上限と `MetricValue` の検証は、counter と共有する。

共有する属性上限と MetricValue の定義は[カウンター](#カウンター)と読み合わせる。Histogram の共有・寿命、入力検証と集計の不変条件は実行台帳F825で照合する。

## トレース

<a name="12-span生成"></a>

### Span の生成

```reml
pub fn official.observe.trace.span(
  name: string,
  attributes: &Map<string, MetricValue>,
) -> Result<Span, TraceError> !{observe}
```

Span 生成の入力には、既存の metric 属性と同じ上限を適用する。

| 入力 | 上限・範囲 |
| --- | --- |
| name | 1..255 UTF-8 bytes |
| attributes の entry 数 | 最大32 |
| key | 128 bytes |
| text value | 4096 bytes |
| serialized 総量 | 16384 bytes |

入力 graph を完全に検証してから、Span を一度だけ公開する。失敗時は、部分的な handle や event を残さない。失敗の分類は、次のとおりである。

| 条件 | 返す失敗 |
| --- | --- |
| 不正な name、または stale な暗黙 parent | `InvalidContext` |
| 上限超過 | `LimitExceeded` |
| shutdown 後 | `ProviderShutdown` |
| provider 内部失敗 | `Internal` |

親子関係は、現在の同期 `in_span` scope によって決まる。

| scope の状態 | 生成する Span | ID と sampled |
| --- | --- | --- |
| live な Span がある | その Span を暗黙 parent とする child | parent の trace ID と sampled をそのまま継承し、新しい span ID を得る。 |
| scope がない | root | 新しい trace ID と span ID を得る。 |

ID は provider generation 内で非 zero かつ一意な小文字 hex とし、trace ID は32桁、span ID は16桁とする。決定的な conformance provider は、root を sampled とする。これは external sampler の暗黙有効化を意味しない。

Span は、既存の package-qualified shared opaque identity を再利用する。current context、所有、event の扱いは、次のように区別する。

| 対象・操作 | 規則 |
| --- | --- |
| `span` の呼出しと current 化 | 呼出し自体は current context を変更しない。current 化は `in_span` だけが行う。 |
| clone / temporary と最後の drop | clone / temporary は retain し、最後の drop は client reference を一度だけ解放する。 |
| 親との所有関係 | 親 cell を所有せず、TraceContext だけを複製するため、owner cycle を作らない。 |
| 各 Span の event FIFO | 最大1024件。満杯時は既存 event を退避せず、`LimitExceeded` で fail-close する。 |

shutdown は generation を無効化するが、既存 handle の drop は引き続き安全である。

ABI は、既存の `reml-official-observe-0.1-v1` へ `reml_official_observe_trace_span_v1` を互換追加する。name と attributes は借用（borrow）し、戻り値は owned canonical Result とする。Ok payload は、shared opaque Span owner を持つ。解放には、既存の `reml_official_observe_value_release_v1` を使う。

availability は、次の範囲に限定する。

| 対象 | 対応状況 |
| --- | --- |
| Darwin arm64 LLVM AOT | supported（この範囲のみ） |
| Wasm / WASI | unsupported |
| JIT、interpreter、Linux、Windows、external exporter、cross-task propagation | not-audited のままとする。 |

共有する属性条件は[カウンター](#カウンター)、型の区別は[ヒストグラムとトレースの公開型](#ヒストグラムとトレースの公開型)、current context は[同期スコープとコンテキストの伝播](#同期スコープとコンテキストの伝播)、終了後の扱いは[提供元の終了と後始末](#提供元の終了と後始末)、追加 ABI は[ヒストグラム・トレース・終了操作の ABI](#ヒストグラムトレース終了操作の-abi)を参照する。Span の生成・世代と所有は実行台帳F830、章内の残件と再訪条件は実行台帳「4.13 Observe の章内確認と引継ぎ」へ引き継ぐ。

<a name="9-trace-apiとpropagation"></a>

### 同期スコープとコンテキストの伝播

```reml
pub fn official.observe.trace.context() -> Result<TraceContext, TraceError> !{observe}
pub fn official.observe.trace.event(
  span: &Span,
  name: string,
  attributes: &Map<string, MetricValue>,
) -> Result<(), TraceError> !{observe}
pub fn official.observe.trace.extract(carrier: &HeaderMap) -> Result<TraceContext, TraceError>
pub fn official.observe.trace.in_span<T, E>(
  span: &Span,
  run: () -> Result<T, E>,
) -> Result<T, E> !{observe}
pub fn official.observe.trace.inject(
  context: &TraceContext,
  carrier: &write HeaderMap,
) -> Result<(), TraceError>
```

Trace の identifier と sampled は、次の表現を使う。

| 値 | 表現 |
| --- | --- |
| trace id | 非 zero の小文字 hex 32桁 |
| span id | 非 zero の小文字 hex 16桁 |
| sampled | trace-flags の下位 bit |

`context` は、現在の同期 scope を読む。scope が不在なら `InvalidContext`、shutdown 後なら `ProviderShutdown` とし、identifier を捏造しない。

`event` は、live な Span、name、属性 graph をすべて検証してから、上限を持つ event 列へ1件追加する。失敗時は変更しない。

`in_span` は、次の順序で同期 scope を扱う。

1. live な Span を push する。
2. callback をちょうど1回（exactly once）呼ぶ。
3. `Ok`、`Err`、unwind 相当の cleanup の全経路で、直前の context を復元する。

callback の `Result<T, E>` は、変形せずに返す。closure 環境と一時 context owner を二重解放しない。cross-task propagation は未監査である。

carrier v1 は、W3C `traceparent` version 00を一つだけ使用する。duplicate、unsupported version、不正 hex、zero id は `InvalidCarrier` で拒否する。

HeaderMap の上限は、次のとおりである。

| 対象 | 上限 |
| --- | --- |
| entry 数 | 最大64 |
| name | 256 bytes |
| value | 4096 bytes |
| serialized 総量 | 32768 bytes |

`inject` は、context とすべての上限を先に検証し、成功時だけ `traceparent` を transactional に置換する。失敗時は、carrier を byte-for-byte 不変に保つ。

型は[ヒストグラムとトレースの公開型](#ヒストグラムとトレースの公開型)、Span の生成は[Span の生成](#span-の生成)、共通の属性条件は[カウンター](#カウンター)を参照する。context / event は実行台帳F826、callback と全離脱はF827、carrier の受入と不変条件はF828で照合する。

<a name="10-provider-shutdown"></a>

## 提供元の終了と後始末

```reml
pub fn official.observe.shutdown(
  deadline: &Deadline,
) -> Result<(), ObserveError> !{observe, io.async}
```

Provider の状態は `Running -> Draining -> Shutdown` と遷移する。期限と成功・再呼出しの扱いは、次のとおりである。

| 条件 | 状態・結果 |
| --- | --- |
| 開始時に期限切れ | 遷移せず、`DeadlineExpired` とする。 |
| drain 中に期限切れ | `Running` に戻し、retry を許す。 |
| 成功時 | registry handle を無効化する。 |
| 再呼出し | `AlreadyShutdown` とする。 |

shutdown 後も、detach / drop は冪等な cleanup として許す。bridge flush と metric / trace mutation は fail closed する。

Bridge の解除は[ブリッジの作成・登録・解除](#ブリッジの作成登録解除)、同期 scope は[同期スコープとコンテキストの伝播](#同期スコープとコンテキストの伝播)と読み合わせる。shutdown の期限・状態遷移と cleanup の照合事項は実行台帳F829へ引き継ぐ。

<a name="6-abiownershipavailability"></a>

## 所有権・ABI・対応環境

[ブリッジの作成・登録・解除](#ブリッジの作成登録解除)と[カウンター](#カウンター)の8 value は、次の ABI symbol へ接続する。

| API の範囲 | 接続先 |
| --- | --- |
| Bridge の6 value | `reml_official_observe_bridge_<operation>_v1` |
| Metric の2 value | `reml_official_observe_metric_<operation>_v1` |

Bridge と BridgeHandle の移動、Counter / attributes の借用（borrow）、Result と sum tag は、artifact manifest の明示 ABI に従う。opaque payload の最終解放は、`reml_official_observe_value_release_v1` が所有する。

初回 provider は、外部 exporter へ接続しない決定的な in-process conformance 実装である。対応状況は、次のように区別する。

| 対象 | 対応状況 |
| --- | --- |
| 明示 package activation、direct Rust provider、Darwin arm64 LLVM AOT | supported |
| Wasm / WASI | package ABI が不在の間は unsupported |
| JIT、interpreter、Linux、Windows、OTLP / log / audit exporter 相互運用 | not-audited |

Darwin の成功を、他の環境へ外挿しない。

追加 API は[ヒストグラム](#ヒストグラム)、[同期スコープとコンテキストの伝播](#同期スコープとコンテキストの伝播)、[提供元の終了と後始末](#提供元の終了と後始末)、[ヒストグラム・トレース・終了操作の ABI](#ヒストグラムトレース終了操作の-abi)を参照する。初期8 value と後続を含む ABI・解放・target の照合事項は実行台帳F823へ引き継ぐ。

<a name="11-追加abiとtarget境界"></a>

### ヒストグラム・トレース・終了操作の ABI

以下の操作は `reml-official-observe-0.1-v1` の既存 ABI に互換追加する。各操作の接続先は次のとおりである。

| API | 接続先 symbol |
| --- | --- |
| `metric.histogram` | `reml_official_observe_metric_histogram_v1` |
| `metric.record` | `reml_official_observe_metric_record_v1` |
| `shutdown` | `reml_official_observe_shutdown_v1` |
| `trace.context` | `reml_official_observe_trace_context_v1` |
| `trace.event` | `reml_official_observe_trace_event_v1` |
| `trace.extract` | `reml_official_observe_trace_extract_v1` |
| `trace.in_span` | `reml_official_observe_trace_in_span_v1` |
| `trace.inject` | `reml_official_observe_trace_inject_v1` |
| `trace.span` | `reml_official_observe_trace_span_v1` |

これらの API は `official.observe` に属する。generic な `in_span` は、invoke / retain / release を持つ、版を持つ erased closure/result bridge を使う。未 tag の generic layout を C ABI へ露出しない。owned 結果は、既存の `reml_official_observe_value_release_v1` で解放する。

対応環境は上の表に従う。タスクをまたぐトレースの伝播も未監査である。

初期 API の ABI と provider の境界は[所有権・ABI・対応環境](#所有権abi対応環境)を参照する。全 symbol / owner / target の照合は実行台帳F823、erased callback の受入と所有はF827へ引き継ぐ。
