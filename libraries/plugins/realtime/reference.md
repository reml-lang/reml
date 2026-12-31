# リアルタイム制御と精密タイマーの Capability

<a name="realtime-capability-プラグイン--scheduling--high-precision-timers"></a>

精密タイマーと一時的なスケジューラー設定を扱う。提供元が対応する環境と、設定を戻す条件は[タイマーとスケジューリングの公開操作](#タイマーとスケジューリングの内部の操作)を参照する。通常の待機やタイマーの公開契約は `std.time` にある。 [標準の待機とタイマー](../../std/time/reference.md#513-clocksleeptimer-と-test-clock) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（再検討中） |
| プラグインID | `core.realtime` |
| 効果タグ | `effect {realtime}`, `effect {thread}`, `effect {memory}`, `effect {io.timer}`, `effect {security}`, `effect {audit}` |
| 依存モジュール | `std.platform`, `std.system`, `std.math`, `std.time`, [System Capability プラグイン](../system/reference.md), [Memory Capability プラグイン](../memory/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [std.io](../../std/io/reference.md), [std.path](../../std/path/reference.md), [std.math](../../std/math/reference.md), [std.time](../../std/time/reference.md) |

「ドラフト（再検討中）」は文書の状態を示す。各 API がどの対象環境（target）で実装されているかは、文書の状態とは別に確認する。

`core.realtime` と登録 ID、個別操作と効果・権限・Stage、依存モジュールと import の対応は、実行台帳の F712で追跡する。

<a name="1-realtimecapability-api"></a>

## `RealTimeCapability` の操作

次の宣言は低レベル操作を示す。 [公開層との分担](../official-plugins-overview.md) [CapabilityHandle](../../../runtime/reference/diagnostics-audit-capabilities.md#211-capabilityhandle)

```reml
pub type RealTimeCapability = {
  set_scheduler: fn(SchedulingPolicy, Priority) -> Result<PreviousScheduler, RealTimeError>, // effect {realtime, thread}
  lock_memory: fn(VoidPtr, MemorySize) -> Result<(), MemoryError>,                                 // effect {realtime, memory}
  unlock_memory: fn(VoidPtr, MemorySize) -> Result<(), MemoryError>,                               // effect {realtime, memory}
  sleep_precise: fn(Duration) -> Result<Duration, RealTimeError>,                             // effect {realtime, io.timer, io.blocking}
  create_timer: fn(Duration, TimerHandler) -> Result<TimerHandle, RealTimeError>,             // effect {realtime, io.timer}
  cancel_timer: fn(TimerHandle) -> Result<(), RealTimeError>,                                 // effect {realtime, io.timer}
  wait_timer: fn(TimerHandle) -> Result<(), RealTimeError>,                                   // effect {realtime, io.timer, io.blocking}
  release_timer: fn(TimerHandle) -> Result<(), RealTimeError>,                                // effect {realtime, io.timer, io.blocking}
}
```

| 操作 | 動作の説明 |
| --- | --- |
| `lock_memory` / `unlock_memory` | `mlock` / `munlock` 相当であり、[Memory Capability プラグイン](../memory/reference.md)と連携する |
| `sleep_precise` | 単調時計で期限を判定し、同じ時計で測った実際の待機時間を `Duration` で返す |
| `create_timer` | 単調時計で期限を判定するタイマーを登録する。`TimerHandler` はバックグラウンドスレッドで実行される |
| `cancel_timer` | 成功時点で、まだ始まっていないハンドラーの実行を停止する。実行中のハンドラー自身からの要求も受け付ける |
| `wait_timer` | タイマーの終了、実行中だったハンドラーの終了、タイマーが保持していた参照の解放を待つ。実行中のハンドラーから自身の終了を待つ要求は `SelfWait` を返す |
| `release_timer` | タイマーの取消しと終了待ちを行い、登録を除く。ハンドラー自身からの解放は `SelfWait` を返す |

`Duration` のナノ秒単位の値と、使用する時計の分解能は独立している。分解能と、OSのスケジューリングなどでハンドラーの開始が遅れる条件を提供元が示す。

スケジューリング設定を一時的に変更する範囲では、変更前の状態と対象OSスレッドを保持する。正常終了・エラー・取消しのいずれでも、そのOSスレッドの設定を復元する。本体と復元がともに失敗した場合は、本体の失敗を主とし、復元の失敗も保持する。 [公開スケジューリング範囲](#型付きスケジューリング範囲) [後始末の失敗の保持](decisions/rationale.md#d19-defer-の失敗と元の失敗の保持)

スケジューラの適用対象・優先度、メモリロックの範囲と寿命、時計・精度・取消し・非対応 OS の条件は、実行台帳の F714で追跡する。

Memory 章の追加案と本章の操作、[既存の待機・タイマー API](../../std/time/reference.md#513-clocksleeptimer-と-test-clock)との対応も同じ課題で確認する。

<a name="2-型定義"></a>

### 低レベルのスケジューラーとタイマーの型

次は、スケジューリング方針と優先度、変更前の状態、タイマーとハンドラに使う6つの型の宣言断片である。

```reml
pub enum SchedulingPolicy = Normal | Fifo | RoundRobin | Deadline | Custom(string)

pub type Priority = i32

pub type PreviousScheduler = {
  policy: SchedulingPolicy,
  priority: Priority,
}

pub type TimerHandle = u64

pub type TimerHandler = fn(TimerEvent) -> ()

pub type TimerEvent = {
  timer_handle: TimerHandle,
  scheduled: Instant,
  fired_at: Instant,
}
```

| 対象 | 利用条件 |
| --- | --- |
| `Deadline` / `Custom` | `Deadline` は Linux の `SCHED_DEADLINE` を想定する。`Custom` はプラットフォーム固有である |
| `TimerHandler` | 実装はできるだけ短時間で終了させる必要がある |

`scheduled` は予定時刻、`fired_at` はハンドラーが実際に開始した時刻を表す。どちらも同じ単調時計の `Instant` とする。 [単調時計とDuration](../../std/time/reference.md#5-時刻期間型) [数値型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)

優先度の有効範囲、状態復元、タイマーの同一性・所有・解放、ハンドラの効果・捕捉・寿命と取消しとの競合は、実行台帳の F715で追跡する。

## タイマーとスケジューリングの内部の操作

Reml から呼ぶ公開 API（`std.system.runtime.realtime`）は2026年12月に外した。提供元は導入と起動ができる。本節は、処理系の内部から使う関数表の契約を示す。

### 公式ネイティブ提供元

macOS arm64、GNU系Linuxの対応対象、Windows MSVC x64向けの `core.realtime` 成果物は、`reml_runtime` の `realtime_plugin_export` 機能でビルドする。導入には `reml.native.v1` の発行元署名、ネイティブ成果物の明示承認、起動には `realtime` の `stable` 付与が必要になる。ローダーはタイマーの関数表と各関数が署名済みの同じ共有ライブラリに属することを照合する。 [提供元マニフェスト](../../../runtime/plugins/core-realtime/reml.toml) [署名済み成果物の起動](../extension-plugin-runtime.md#233-ネイティブの公開バイトabi)

タイマーの型付きABIは `sleep_precise`、`create_timer`、`cancel_timer`、`wait_timer`、`release_timer` を提供する。ホストは `std.time.instant_now()` と共通の単調時計を渡し、予定時刻・実際の開始時刻・実測期間をその時計から取得する。ハンドラーと時計の所有権は提供元へ渡り、登録失敗、取消し、実行終了のどの経路でも一度だけ解放される。`wait_timer` はスレッド終了まで待ち、`release_timer` は取消しと終了待ちを行って登録を除く。ハンドラー自身からの終了待ちと解放は `SelfWait` を返す。 [版付き関数表と型](../../../compiler/contracts/src/realtime_plugin.rs)

内部の呼び出しでは `clock_resolution` を空の入力で呼べる。Darwinでは `CLOCK_UPTIME_RAW`、GNU系Linuxでは `CLOCK_MONOTONIC` の分解能を `clock_getres` で取得する。Windowsでは `std.time` の単調時計が使う `QueryPerformanceCounter` の周波数を `QueryPerformanceFrequency` で取得する。1ティックをナノ秒に換算し、端数を切り上げる。結果はナノ秒単位で、8バイトのリトルエンディアン整数として返す。ハンドラーが実際に起動する時点には、OSの待機粒度とスレッドのスケジューリングも影響する。 [Rustの単調時計](https://doc.rust-lang.org/stable/std/time/struct.Instant.html#underlying-system-calls) [Windowsの高精度計測](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps)

上記の対象では、LLVM AOT 向けの関数表から型付きタイマー操作を呼び出す。登録時にクロージャーが保持する値のうち、ワーカースレッドに渡せることを確認した不変データを保持する。可変参照など、共有を確認できない捕捉値は `InvalidHandler` を返す。モジュール束縛の遅延初期化は起動スレッドの処理であり、ワーカーがモジュール束縛を直接参照すると `wait_timer` が `HandlerFailed` を返す。必要な値は呼び出し側で評価し、クロージャーで捕捉する。ハンドラーのパニックも `HandlerFailed` となる。 [タイマーの内部契約](../../../runtime/reference/diagnostics-audit-capabilities.md#262-型付きrealtimeタイマー)

### 型付きスケジューリング範囲

操作は `with_scheduler`。方針は `RealTimeSchedulingPolicy.Normal`、`Fifo`、`RoundRobin` で、優先度は `i32` とする。通常方針の優先度は0。特権方針の有効範囲と設定可否はOSが決める。操作は `realtime` と `thread`、および本体の効果を持つ。

Windowsでは `Normal` の優先度0を、現在のプロセス優先度クラス内の `THREAD_PRIORITY_NORMAL` に対応させる。現在のOSスレッドの相対優先度を取得し、スコープの終了時に復元する。`Normal` のその他の優先度は `Setup(InvalidPolicy)`、`Fifo` と `RoundRobin` は `Setup(Unsupported)` を返す。 [Windowsのスレッド優先度](https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities)

`with_scheduler<T, E>(policy, priority, body: fn() -> Result<T, E>) -> Result<T, RealTimeScopeError<E>>` は、設定が成功した場合に同じOSスレッドで本体を一度だけ同期実行する。範囲内でさらに設定を変える場合、内側は外側で適用した設定へ復元する。初期設定が失敗した場合は本体を実行しない。開始済みの本体が正常復帰、失敗、パニック、協調取消しで終了した場合は、呼び出し元に結果を渡す前に復元を試みる。範囲が返した関数を後で呼ぶときは、その時点のスレッド設定を使う。範囲内で生成されたOSスレッドの初期設定にはOSの継承規則が適用される。

エラーは `Setup(RealTimeError)`、`Body(E)`、`Restore(RealTimeError)`、`BodyAndRestore(E, RealTimeError)`。パニックと協調取消しは元の理由を伝播し、復元の失敗を後始末の理由として追加する。設定と復元の結果を権限監査に記録する。

提供元は `with_scheduler` と `realtime` の `stable` 要求を署名済みマニフェストに宣言する。タイマーの関数表に加え、版付き `reml_realtime_scheduler_api_v1` の表とその関数の所在を検証する。型付きスケジューリングを宣言していない既存の提供元もタイマーを提供できる。その場合、スケジューラー操作は `Setup(Unsupported)` を返す。 [スケジューラーABI](../../../compiler/contracts/src/realtime_plugin.rs)

### ランタイム内部の検証範囲

macOS arm64で、同じ単調時計での待機と予定・開始時刻の取得、開始前と実行中の取消し、自分自身の終了待ちの拒否、コールバックの参照解放を確認した。現在のOSスレッドのスケジューラー設定にはPOSIXの取得・設定APIを使う。macOS arm64では通常ポリシー、GNU Linux x86-64の仮想環境ではFIFOとラウンドロビンの内部実装で復元を確認した。 [macOSのスケジューラーAPI](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man3/pthread_getschedparam.3.html) N183の進捗

<a name="3-エラーと監査"></a>

## エラーと監査

リアルタイム操作の失敗は `RealTimeError` で表す。メモリロックの操作は `MemoryError` を返す。 [MemoryError](../memory/reference.md#4-memoryerror-と診断)

```reml
pub type RealTimeError = {
  kind: RealTimeErrorKind,
  message: string,
}

pub enum RealTimeErrorKind = Unsupported | PermissionDenied | InvalidPolicy | TimerOverflow | DeadlineMissed | SelfWait | ClockFailed | WorkerFailed | HandlerFailed | UnknownTimer | InvalidHandler | SchedulerFailed
```

| 対象 | 失敗・記録の規則 |
| --- | --- |
| `DeadlineMissed` | スケジューラが要求を満たせなかった場合に返す |
| 監査ログ | `audit.log("realtime.schedule", {...})` 等で記録し、`CapabilitySecurity` と整合させる |

監査 context と記録操作の正本は [std.system §12](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)、送出失敗と抑止の境界は [同 §8](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)を参照する。

各操作と失敗種別の対応、`DeadlineMissed` の観測条件は、実行台帳の F716で追跡する。

上の記録例と公開 `log` の引数・効果、監査失敗時の扱いと security 情報の保存も、同じ課題で追跡する。

<a name="4-使用例ドラフト"></a>

## 利用例の設計案

以下は低レベルの構成案である。公開の `with_scheduler` とタイマー操作の署名・効果は、[タイマーとスケジューリングの公開操作](#タイマーとスケジューリングの内部の操作)を参照する。

| 用途 | 利用の流れ |
| --- | --- |
| 高優先度タスク | `set_scheduler(SchedulingPolicy::Fifo, 80)` を呼び出し、完了後に `PreviousScheduler` を復元する |
| 精密タイマー | `create_timer` で周期処理を登録し、`sleep_precise` と合わせて JIT コンパイルのウォームアップに利用する |

優先度80の有効範囲、状態復元、周期処理と終了・取消し、JIT の準備に使う条件、失敗と監査の扱いは、実行台帳の F717で追跡する。

<a name="05-改訂案標準ライブラリとの境界"></a>

## 標準ライブラリへの追加案

以下は標準 API への追加を検討した時点の案である。現在、公開 API はない。 [内部の型付きタイマー](../../../runtime/reference/diagnostics-audit-capabilities.md#262-型付きrealtimeタイマー)

| 方針・案 | 対象と条件 |
| --- | --- |
| プラグイン維持 | 高権限・リアルタイム制御は Capability として運用する |
| 標準 API の検討 | 将来必要になった場合は、`std.time` の上位に安全なタイマー API を追加する |

公開層の依存方向と公開範囲は [std.platform §2.2](../../std/platform/reference.md#22-依存方向と公開範囲)を参照する。

既存の待機・タイマー API の公開契約は [std.time §5.1.3](../../std/time/reference.md#513-clocksleeptimer-と-test-clock)を参照する。本節の追加案と、既存 API の契約は区別する。

維持する操作と追加候補の範囲、既存 API との関係、公開型・効果・所有・失敗と OS ごとの提供経路、採用か保留の判断は、実行台帳の F713で追跡する。

<a name="5-今後の拡張"></a>

## 今後の拡張案

以下の3項目は将来の拡張案である。

| 拡張案 | 内容 |
| --- | --- |
| 待機とスケジューリングの拡張 | `clock_nanosleep` のラッパやタイムラインスケジューリングを追加する |
| ハードウェアタイマーとの連携 | `HPET` / `APIC` と直接連携する |
| リアルタイム統計の取得 | `missed_deadlines` / `jitter_ns` を取得する API を追加する |

各案を採用するか保留するか、既存の時計・タイマーとの関係、対象 OS・効果・権限・精度と検証範囲は、実行台帳の F718で追跡する。採用した案に応じて公開契約・実装・検証を追補する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
