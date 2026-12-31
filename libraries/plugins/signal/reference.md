# シグナルとハンドラーの Capability

<a name="signal-capability-プラグイン--inter-process-signals--handlers"></a>

低レベルのシグナル送受信、ハンドラー登録、スレッドのマスク操作を扱うドラフトである。公開のシグナル型と操作には `std.platform.system.signal`、ホストから明示的に権限を受ける OS シグナルの購読・取消し・マスクの復元には `profile.system` の契約を参照する。 [標準のシグナル操作](../../std/platform/reference.md#35-signal) [シグナルのランタイムプロファイル](../../../runtime/profiles/system/reference.md) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（低レベル維持） |
| プラグインID | `core.signal` |
| 効果タグ | `effect {signal}`, `effect {process}`, `effect {unsafe}`, `effect {audit}`, `effect {security}`, `effect {io.blocking}` |
| 依存モジュール | `std.platform`, `std.system`, `std.interop`, [System Capability プラグイン](../system/reference.md), [Process Capability プラグイン](../process/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [std.interop](../../std/interop/reference.md) |

「ドラフト（低レベル維持）」は文書の状態を示す。各 API や target の実装状況は別に確認する。プラグインID・効果タグ・依存モジュールの一覧と、個別 API の import、登録ID、権限・Stage の対応は、実行台帳の F697で追跡する。

<a name="05-標準ライブラリ移行の確定"></a>

## 標準ライブラリとの境界

公開 API と低レベル capability の役割を、次のように分ける。

| 対象 | 移行先・役割 |
| --- | --- |
| `std.platform.system.signal` への移行 | シグナル型・安全な送受信 API は [std.platform §3.5 `signal`](../../std/platform/reference.md#35-signal) に移行済み |
| capability | 低レベルのハンドラ登録や OS 依存機能を capability 側に留め、標準 API は安全な操作のみを公開する |

移行の決定と、各 API や target の実装状況は分けて確認する。公開型・操作と本章の低レベル型・操作の対応、所有と失敗時の扱い、OS ごとの提供経路は、実行台帳の F698で追跡する。

<a name="1-signalcapability-api"></a>

## `SignalCapability` の操作

次は、シグナルのハンドラ登録・マスク・送受信を扱う低レベル capability の関数フィールドを示す宣言断片である。

```reml
pub type SignalCapability = {
  register_handler: fn(Signal, SignalHandler) -> Result<PreviousHandler, SignalError>, // effect {signal, unsafe}
  mask: fn(Set<Signal>) -> Result<SignalMask, SignalError>,                             // effect {signal}
  unmask: fn(SignalMask) -> Result<(), SignalError>,                                   // effect {signal}
  send: fn(ProcessId, Signal) -> Result<(), SignalError>,                              // effect {signal, process}
  wait: fn(Set<Signal>, Option<Duration>) -> Result<SignalInfo, SignalError>,          // effect {signal, io.blocking}
  raise: fn(Signal) -> Result<(), SignalError>,                                        // effect {signal}
}
```

| 操作 | 利用条件・動作 |
| --- | --- |
| `register_handler` | `unsafe` である。シグナルハンドラ内で許可される操作が制限されるため、ユーザ側で安全なラッパを提供する必要がある |
| `mask` | スレッドのシグナルマスクを操作し、`SignalMask` を返す |
| `unmask` | `SignalMask` を受け取り、成功時は `Ok(())` を返す |
| `wait` | `sigwait` / `signalfd` 相当の動作であり、タイムアウトへ対応する |

両操作の署名は [std.system §25.1](../../../runtime/reference/diagnostics-audit-capabilities.md#251-システムプログラミング-capability-概要) と同じである。ハンドラ内で許可される操作、マスクの所有・復元・失敗時の扱い、OS ごとの待機条件は、実行台帳の F699で追跡する。

<a name="2-型定義低レベル"></a>

### 低レベルのシグナル型

次は、低レベルの `Signal`・`SignalInfo` と、ハンドラ `SignalHandler`・マスク `SignalMask` の型定義である。

```reml
pub type Signal
pub type SignalInfo
pub type SignalHandler = fn(Signal) -> ()

pub type SignalMask = Set<Signal>
```

公開 API で用いる型は [std.platform §3.5 `signal`](../../std/platform/reference.md#35-signal)を参照する。同節の `Signal` は `int` の別名であり、`SignalInfo` と `SignalDetail` はレコード型である。

本節の型と公開型の同一性・変換、ハンドラの効果と寿命、マスクの所有と復元、`PreviousHandler` など参照先の型は、実行台帳の F700で追跡する。

<a name="3-監査とセキュリティ"></a>

## 監査と権限

次は、シグナルのイベントと受信情報を監査へ記録する `log_signal` の宣言断片である。

```reml
fn log_signal(event: string, info: SignalInfo, audit: AuditSink) -> Result<(), Diagnostic> // effect {audit}
```

| 状態 | 条件・検討内容 |
| --- | --- |
| 監査の推奨 | シグナル送信（`send` / `raise`）・受信（`register_handler` / `wait`）の双方で監査ログを推奨する |
| 導入の検討 | `SecurityPolicy` で許可されたシグナルのみ送信可能とする `SignalPolicy` の導入を検討する。`CapabilitySecurity.effect_scope` と連携する |

共通の監査・ポリシー契約は [std.system §8](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)、監査コンテキストとキーは [同章§12](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)を参照する。

記録する情報・時点、ハンドラ内から監査する経路、記録失敗時の結果と所有、`SignalPolicy` の採用か保留は、実行台帳の F701で追跡する。

<a name="4-使用例ドラフト"></a>

## 利用例の設計案

以下では、シグナルを受けた後の処理と待機終了の報告を示す。引数の型と利用できる操作は、使用する提供元の契約を確認する。

<a name="41-グレースフルシャットダウン"></a>

### グレースフルシャットダウン

`SIGTERM` のハンドラを登録し、通常の実行文脈で `signal.shutdown` の監査を記録する。ハンドラでは非同期安全性を確認した操作だけを実行する。割り当てを伴う監査データの構築や `AuditSink` の呼出しは、受信の通知を引き継いだ後に行う。監査には `signal` を記録し、送出には `emit(diag, sink)` を使う。 [公開の監査 sink 契約](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)

通知の引継ぎ方式、ハンドラが捕捉する値の寿命、`unsafe`・効果の条件は実行台帳の F702で追跡する。

<a name="42-シグナル待ち"></a>

### シグナル待ち

`SIGCHLD` を待機対象にし、タイムアウトとして5秒を指定する。成功時に返す情報は低レベル API の `SignalInfo` であり、子プロセスの終了状態を回収する処理は含まれない。

```reml
fn wait_for_child() -> Result<SignalInfo, SignalError> {
  SignalCapability.wait([SIGCHLD], Some(Duration.from_secs(5)))
}
```

指定したタイムアウトが経過した場合は、`SignalErrorKind.TimedOut` を返す。

配列記法 `[SIGCHLD]` と §1 の `Set<Signal>`、`Duration::from_secs` と時間型、成功時の `SignalInfo` と公開 API の `SignalDetail` の対応、受信 backend とタイムアウトの結果は、実行台帳の F703で追跡する。公開 API の型・待機条件は [std.platform §3.5 `signal`](../../std/platform/reference.md#35-signal)を参照する。

<a name="5-今後の拡張"></a>

## 今後の拡張案

以下は、今後の拡張として検討する対象である。

| 拡張の方向 | 検討対象 |
| --- | --- |
| イベント統合 | `signalfd` / `kqueue` / `IOCP` などのイベント統合 |
| OS 固有機能のラッパ | Windows Job Object や macOS Dispatch Sources へのラッパ |
| リアルタイムシグナル | リアルタイムシグナルの範囲（`SIGRTMIN`〜`SIGRTMAX`）とベクタ化ハンドラ |

各項目の採用か保留、型・効果・所有・失敗時の扱いと対象 OS は、実行台帳の F704で追跡する。現行の公開 API と OS ごとの契約は [std.platform](../../std/platform/reference.md)を参照する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
