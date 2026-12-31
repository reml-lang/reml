# `std.observability` 仕様

この章では、構造化ログの値を作り、情報を付加し、送出するための `std.observability.log` を扱う。値の構築、待ち行列（queue）への追加、配送完了までの処理を分けて読む。

| 読む目的 | 参照先 |
| --- | --- |
| 値の種類と呼び出し口を確認する | [§2 公開型](#2-公開型)、[§3 公開関数](#3-公開関数) |
| 入力を変えずにログ情報を組み立てる | [§4 persistent builder](#4-persistent-builder)、[§5 redaction](#5-redaction) |
| 数量上限と送出・配送の条件を確認する | [§6 有限上限](#6-有限上限)、[§7 emit・queue・flush](#7-emitqueueflush) |
| 失敗の区別と値の寿命を確認する | [§8 エラー分類](#8-エラー分類)、[§9 所有権とABI](#9-所有権とabi) |
| 利用する実行環境で送出できるか確認する | [対象環境ごとの提供範囲](#10-target境界) |

## 1. 適用範囲

本章は、portable standard library の構造化 logging 面 `std.observability.log` を定義する。次の対象は、この公開面に含めない。

| 対象 | 読み分ける境界 |
| --- | --- |
| OS 固有 logger、外部 collector / exporter | 本章の portable logging と、外部の収集・配送基盤を区別する |
| `official.observe` package artifact | [Official Observe](../../plugins/observe/reference.md)の、解決・検証済み artifact を必要とする package 面として読む |
| compiler 内部の I/O 監査 event | 内部監査の記録と、利用者向け `std.observability.log` を区別する |

診断の提示・転送や、監査イベントのメタデータと方針は [std.system](../../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査)を参照する。診断・ログ・監査の転送やメトリクス、トレースには独立した [`official.observe`](../../plugins/observe/reference.md) の契約がある。伏せ字の条件は、使用するログ API や転送ブリッジの契約で確認する。

## 2. 公開型

次は、公開する型と変換 trait の宣言をまとめた断片である。値の種類、field、変換の入出力を確認する。

```reml
type LogLevel = Debug | Info | Warn | Error

type LogEvent = {
  level: LogLevel,
  message: string,
  fields: Map<string, Json>,
  diagnostic: Option<Diagnostic>,
}

type LogError =
  | InvalidEvent(string)
  | InvalidField(string)
  | LimitExceeded(string)
  | SerializationFailed(string)
  | Backpressure(LogBackpressure)
  | SinkFailed(string)
  | DeadlineExpired(uint)
  | Internal(string)

trait LogValue<T> {
  fn to_log_value(self: T) -> Result<Json, LogError>
}

type LogBackpressureReason = QueueCount | QueueBytes | Producers
type LogBackpressure = { reason: LogBackpressureReason, used: uint, limit: uint }
```

型の役割は、次のように読み分ける。`LogLevel` の選択肢と、失敗を表す `LogError` の分類を混同しない。

| 型 | 役割・読む箇所 |
| --- | --- |
| `LogLevel` | `Debug`・`Info`・`Warn`・`Error` のログ level を表す |
| `LogEvent` | level、message、field map、任意の diagnostic をまとめる |
| `LogError` | 宣言した8分類とそれぞれの payload で失敗を表す。適用条件は[§8](#8-エラー分類)を参照する |
| `LogValue<T>` | `T` を `Json` へ変換し、成功または `LogError` を返す変換 trait を表す |

`LogLevel` は `use std.observability.log.{LogLevel as Level}` で明示導入できる。この場合は値の構築とパターンの照合のどちらでも `Level.Info` と書く。

`LogEvent` は、読み取り専用で、更新前の値を保持できる集約値（readonly persistent aggregate）である。message、field map、JSON 値、sanitization 済み diagnostic を再帰的に所有する。入力 event を変えずに新しい event を返す操作は[§4](#4-persistent-builder)、機密値の置換は[§5](#5-redaction)、呼び出し境界での所有権は[§9](#9-所有権とabi)を読み合わせる。

`LogValue<T>` の正準 witness は `string`、`int`、`uint`、`float`、`bool`、`Json` である。宣言の `Result<Json, LogError>` は、変換の成功と失敗を受け取るための型である。型検査で変換を解決することと、実行時にその結果を保持することは分けて確認する。

| 再利用する型・trait | 正本 |
| --- | --- |
| `IntoDiagnostic<T>`・`Diagnostic` | [std.errors](../errors/reference.md)。変換は[同章§3.1](../errors/reference.md#31-intodiagnostic-trait)、公開 field は[§8.1](../errors/reference.md#81-diagnostic-完全構造)を参照する |
| `Deadline` | [std.time](../time/reference.md)。deadline 操作と既存の型 identity を読み合わせる |

これらには既存の identity を使う。公開する4 field と runtime 内部の保持・参照、正準 witness と実際の受理範囲、sanitization 後の診断情報の保存は実行台帳F399で照合する。宣言や内部 helper の存在だけで、各型の構築・読み取り・変換・所有が全経路で接続されたとは扱わない。

## 3. 公開関数

ログ値を構築・加工する操作と、送出・配送を行う操作を分けて読む。次は、公開関数の宣言断片である。

```reml
fn debug(message: string) -> Result<(), LogError> !{observe}
fn emit(event: LogEvent) -> Result<(), LogError> !{observe}
fn error<E: IntoDiagnostic>(event: LogEvent, error: E) -> Result<LogEvent, LogError>
fn event(level: LogLevel, message: string) -> Result<LogEvent, LogError>
fn field<T: LogValue>(event: LogEvent, key: string, value: T) -> Result<LogEvent, LogError>
fn flush(deadline: Deadline) -> Result<(), LogError> !{observe, io.async}
fn info(message: string) -> Result<(), LogError> !{observe}
fn warn(message: string) -> Result<(), LogError> !{observe}
```

| 操作 | 役割 | 結果・効果 |
| --- | --- | --- |
| `event`・`field`・`error` | ログ値の構築・情報の付加 | `Result<LogEvent, LogError>`。更新の条件は[§4](#4-persistent-builder)を参照する |
| `emit`・`debug`・`info`・`warn` | ログの送出 | `Result<(), LogError>`、`!{observe}` |
| `flush` | 配送待ちの entry の処理 | `Result<(), LogError>`、`!{observe, io.async}` |

`debug`・`info`・`warn` は、それぞれ対応する `LogLevel` で `event` を構築して `emit` する場合と、観測上等価でなければならない。

既定 deadline は ABI に存在しない。`flush` には有限の deadline を明示する必要がある。待ち行列と配送の条件は[§7](#7-emitqueueflush)、呼び出し境界の所有権と変換は[§9](#9-所有権とabi)を読み合わせる。

## 4. persistent builder

builder は、入力を変更せず、新しい event を返す。各操作の返却までの条件と、既存情報を置換する範囲は次のとおりである。

| 操作 | 返却までの条件 | 返す値と入力の扱い |
| --- | --- | --- |
| `event` | message を検証する | 空の fields と diagnostic なしの event を返す |
| `field` | `LogValue` 変換、key / value / depth / 総 byte 上限の検査、redaction を完了する | 新しい event を返す。同じ正規化 key があれば返却 event だけで置換し、入力 event は変更しない |
| `error` | 既存 `IntoDiagnostic` で変換し、diagnostic の `extensions` と `audit_metadata` を sanitization する | 返却 event へ diagnostic を付加する。既存 diagnostic がある場合も、入力を変えず、返却 event だけを置換する |

builder はいずれも原子的である。失敗時には、部分的な field、diagnostic、queue entry を公開してはならない。redaction の完了時点は[§5](#5-redaction)、数量上限は[§6](#6-有限上限)を読み合わせる。

公開する型と所有権、ABI 前の変換、正規化 key の保持と一致、診断情報の保存は実行台帳F399・F400で照合する。入力の再利用が型検査できること、内部値を clone すること、全失敗経路で原子的に更新することは、それぞれ確認する。

## 5. redaction

redaction は、機密 key に対応する値を置換する処理である。対象の判定と置換は、次の規則に従う。

- イベント直下のフィールド名は、ASCII小文字へ正規化して保持する。同じ正規化名のフィールドは後の値で置き換える。
- 機密名はASCIIの大小を区別せず、キー全体または `.`・`_`・`-` の区切り位置で照合する。対象は `token`・`password`・`secret`・`authorization` と、内部に区切りを含む `api_key`・`api-key`。たとえば `request.api_key` の値は `"[redacted]"` になり、`api_keyring` の値は保持される。
- 入れ子のオブジェクトや配列、診断の `extensions` と `audit_metadata` にも再帰的に適用する。入れ子のキーは、`Authorization` のような元の表記を保持する。

redaction は、次のすべての処理より前に完了しなければならない。

| 処理 | 完了時点の条件 |
| --- | --- |
| `LogEvent` への保持 | 元値を保持する前に完了する |
| byte accounting | byte 数を計算する前に完了する |
| enqueue | 待ち行列へ追加する前に完了する |

free-form message 本文は、推測で書き換えない。

境界と入れ子の検証条件は[採用仕様N140](decisions/rationale.md#n140-構造化ログのキー正規化と伏せ字)を参照する。

## 6. 有限上限

値の大きさ、待ち行列、同時処理数には、次の上限を設ける。

| 対象 | 上限 | 単位・条件 |
| --- | --- | --- |
| message | 4,096 | UTF-8 byte |
| field key | 128 | UTF-8 byte。空 key は認めない |
| field value | 4,096 | JSON の引用符とエスケープを含む符号化後の UTF-8 バイト数 |
| fields | 32 | 件 |
| JSON nesting | 8 | 段 |
| encoded event | 65,536 | byte |
| pending queue | 1,024 event、encoded payload 合計1,048,576 byte | 両方の上限を満たす |
| 同時 producer operation | 64 | 同時処理数 |

各上限は、上限値を受理し、上限+1を分類済み `LogError` で拒否する。byte 数は、redaction 後の canonical serialization に対して決定的に計算する。redaction の完了時点は[§5](#5-redaction)、数量上限と圧力のエラー分類は[§8](#8-エラー分類)を読み合わせる。公開の上限変更 API は定義しない。

UTF-8 byte と serialization の計数範囲、JSON nesting の数え方、各入口での検査と producer / queue 圧力時の件数は実行台帳F401で照合する。これらの数え方を、内部 helper の表現だけから補わない。

## 7. emit、queue、flush

`emit` は、待ち行列へ追加する前の検証と、追加できない場合の拒否を次のように扱う。

| 段階・条件 | 契約 |
| --- | --- |
| 追加前 | event 全体を検証し、canonical JSON へ serialization する |
| 追加 | 検証と serialization の後、process-local FIFO へ一度だけ enqueue する |
| 同時 producer または queue 上限の超過 | 新規イベントを `Backpressure(LogBackpressure)` で拒否する。`reason` は件数、符号化後の合計バイト数、同時処理数のいずれかを表し、`used`・`limit` は対応する単位を使う |

silent drop、部分 enqueue、無期限 block を禁止する。

受付済みイベントはプロセスが所有し、各ワーカーの通常終了後も配送対象に残る。アプリケーションの管理側は全ワーカーの終了後、最後の期限付き `flush` の結果を受け取る。標準のメモリ出力先では、そこにイベントを引き渡した時点で配送成功とする。

`flush` は開始時点までに受け付けたイベントを対象とし、期限を各配送の前に検査して受付順で処理する。開始後に受け付けたイベントは次回の対象にできる。

| 結果・条件 | queue の扱い・返却値 | 再試行 |
| --- | --- | --- |
| entry の配送成功 | 成功した entry だけを queue から除去する | 後続の処理を FIFO 順で進める |
| sink 失敗 | 失敗 entry と後続 entry を保持する | retry 可能である |
| 期限切れ | 今回の対象のうち配送未確認の件数を `DeadlineExpired(n)` で返す | 未確認の先頭から再試行する |

関数返却後に、task、thread、callback その他の background work を残してはならない。

全検証の経路、`pending_count` が表す件数、deadline の検証・失敗分類、配送の成功と owner の解放、同期処理と返却後の後始末は実行台帳F399・F400・F401で接続する。登録済みの型や内部 queue の存在だけで、これらの条件が全経路で満たされたとは扱わない。

## 8. エラー分類

失敗は、次の分類で区別する。型の宣言と payload は[§2](#2-公開型)を参照する。

| 失敗の条件 | `LogError` の分類 |
| --- | --- |
| malformed event | `InvalidEvent` |
| 不正 key | `InvalidField` |
| 数量上限 | `LimitExceeded` |
| `LogValue` または canonical encoding の失敗 | `SerializationFailed` |
| producer / queue 圧力 | `Backpressure` |
| sink failure | `SinkFailed` |
| 期限切れ | `DeadlineExpired` |
| 分類不能な内部不変条件違反 | この場合だけ `Internal` とする |

文字 payload を持つエラーは、安定した相関 code を含み、null や sentinel へ縮退しない。

各入口の検査とこの分類の対応、失敗情報と件数 payload の保存、相関 code の受け渡しは実行台帳F401で照合する。表の並び順から、複数の失敗条件が重なる場合の優先順位を追加しない。

## 9. 所有権とABI

呼び出し中の入力、返却値、待ち行列が保持する値を分けて読む。

| 対象 | 所有権 |
| --- | --- |
| managed 入力 | call 中だけ borrow する |
| builder 結果と `Result` | owned で返す |
| queue が保持する値 | enqueue 成功後にのみ、immutable event または encoded payload の独立 owner を保持する |

managed lifecycle は、共通の `inc_ref` / `dec_ref` 契約に従う。

`LogValue` と `IntoDiagnostic` の dispatch は、ABI 境界前に解決する。その結果を受ける runtime route の入力は、次のとおりである。

| ABI 前に解決する変換 | runtime route | runtime が受け取る型 |
| --- | --- | --- |
| `LogValue` | `field` | `Json` |
| `IntoDiagnostic` | `error` | `Diagnostic` |

標準の公開操作は次のABIシンボルを使う。旧v1の受付シンボルは、従来の数値ペイロードを扱う既存の成果物向けに保持する。

| 操作 | symbol |
| --- | --- |
| `debug` | `reml_std_observability_log_debug_v2` |
| `emit` | `reml_std_observability_log_emit_v2` |
| `error` | `reml_std_observability_log_error_v1` |
| `event` | `reml_std_observability_log_event_v1` |
| `field` | `reml_std_observability_log_field_v1` |
| `flush` | `reml_std_observability_log_flush_v1` |
| `info` | `reml_std_observability_log_info_v2` |
| `warn` | `reml_std_observability_log_warn_v2` |

公開型と内部 carrier、生成された lifecycle 情報と copy / temporary / drop の経路、generic 変換と失敗情報の保存は実行台帳F399・F400・F402で照合する。symbol の登録・型の解決・owner の保持と解放を、それぞれ確認する。

## 10. target境界

本 slice の実装・実証と保証の範囲は、次のとおりである。

| 対象 | 範囲 | 条件・扱い |
| --- | --- | --- |
| direct runtime | in-memory conformance provider | この provider を実装する |
| Darwin arm64 LLVM AOT | 8 route | 固定 pipeline で実証する |
| Wasm / WASI | pure builder の codegen | codegen を保証する。observe host capability がない `emit` と `flush` は、typed error で fail close する |
| JIT・interpreter | 本 slice の監査範囲 | not-audited |
| Linux・Windows | 本 slice の監査範囲 | not-audited |
| OS logger・external exporter | 本 slice の監査範囲 | not-audited |

codegen の保証と、runtime の呼び出し可能性を分けて読む。保存された固定 pipeline の証拠、現行 catalog の availability、runtime symbol と host capability の対応は実行台帳F402で照合する。未監査の対象や外部 provider の対応範囲を、本 slice の名称や他 target の実証から広げない。

Core Wasm と WASI Preview 2 では、`event`・`field`・`error` がゲスト内で `LogEvent` を構築・更新する。`field` と `error` はABI前に `Json` または `Diagnostic` へ変換し、元のイベントを保持したまま更新結果を返す。観測ホストが使えない場合は、両対象で `emit` が `Err(LogError.SinkFailed("observe.host.unavailable"))` となる。Core Wasmでは関数値を経由した `emit` と `flush` でも同じ失敗を確認した。`debug`・`info`・`warn` は message の検証後に送出条件を適用する。 公開実行とABIの確認

ログ構築のゲスト側providerは、`wasm32-unknown-unknown` を出力できる Rust コンパイラで生成する。使用する `rustc` は `REML_WASM_RUSTC` で指定できる。`field` または `error` が必要な場合、ビルド環境には Cargo とゲストproviderの `Cargo.lock` に記録した依存ソースが必要である。生成後はWasm成果物を実行する。
