# `std.platform`

> 正準名: `std.platform`, `std.platform.layering`, `std.platform.system`, `std.platform.windows`, `std.platform.mac`, `std.platform.posix`
>
> 目的: `std.platform` を OS 固有契約系列の正本として定義し、位置付け、layering、system facade、Windows、macOS、POSIX の公開境界を一冊へ統合する。

OS固有の契約を調べる場合は、まず[§1の責務分担](#1-stdplatform-の位置付け)を確認する。[§2](#2-stdplatformlayering)は層の境界と依存方向、[§3](#3-stdplatformsystem)はplatform契約の共通facadeを扱う。Windows・macOS・POSIXの個別の公開面は§4〜§6へ進む。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.platform`, `std.platform.layering`, `std.platform.system`, `std.platform.windows`, `std.platform.mac`, `std.platform.posix` |
| 役割 | OS 固有 API と native handle 契約を明示する境界系列 |
| 契約参照モジュール | `std.system.runtime`, `std.system.audit`, `std.system.diagnostics`, `std.errors.diagnostic`, `std.interop`, `std.io`, `std.path`, `std.time` |
| 主な相互参照 | [Standard Library Overview](../stdlib-overview.md), [`std.system`](../system/reference.md), [`std.interop`](../interop/reference.md), [Standard Library Selection & Layering](../stdlib-selection-and-layering.md) |

「正式仕様」は本章の契約の成熟度を示す。各API・engine・targetで実装・検証が済んでいることは、個別の実装・検証記録と分けて確認する。「契約参照モジュール」は、仕様を読むための参照先として扱う。

## 1. `std.platform` の位置付け

`std.platform`は、OS固有APIとnative handleの契約を明示する境界系列である。OS固有の契約を`std.io`、`std.path`、`std.time`のような移植的な基本章へ戻さず、名前空間によって移植性の境界を示す。

関連する系列とは、次のように責務を分ける。

| 系列・モジュール | 扱う契約 |
| --- | --- |
| `std.platform.*` | OS固有APIとnative handleの契約 |
| `std.io`、`std.path`、`std.time`など | 移植的な基本API |
| [`std.system.*`](../system/reference.md) | 共通制度API |
| [`std.interop.*`](../interop/reference.md) | foreign ABIの境界 |

制度APIと近接する責務を持つ場合も、[標準ライブラリの概要の層区分](../stdlib-overview.md#1-標準ライブラリの読み方)に従い、本章は境界系列の独立した章として読む。

### 1.1 下位節の見取り図

下位節の役割と参照先を次に示す。facade は、下位の契約を利用するための共通の窓口を指す。

| 名前空間 | 役割 | 参照先 |
| --- | --- | --- |
| `std.platform.layering` | `std.platform.*` の層の境界、命名規約、監査契約 | [§2](#2-stdplatformlayering) |
| `std.platform.system` | platform 契約の共通 facade | [§3](#3-stdplatformsystem) |
| `std.platform.windows` | Windows 固有公開 API の入口 | [§4](#4-stdplatformwindows) |
| `std.platform.mac` | macOS 固有公開 API の入口 | [§5](#5-stdplatformmac) |
| `std.platform.posix` | POSIX 系公開 API の入口 | [§6](#6-stdplatformposix) |

### 1.2 本章の読み方

本章の構成を理解するには、次の順に読む。

1. [§2 `std.platform.layering`](#2-stdplatformlayering)で、公開層・境界層・内部層の分け方と依存方向を確認する。
2. [§3 `std.platform.system`](#3-stdplatformsystem)で、OS 契約の共通 facade が扱う範囲を確認する。
3. 必要な OS の公開 API へ進む。Windows は[§4](#4-stdplatformwindows)、macOS は[§5](#5-stdplatformmac)、POSIX は[§6](#6-stdplatformposix)を参照する。

OS を問わず使う共通ファサード、OS を指定して使う直アクセス、独立したプロファイルを導入して使う操作は、それぞれ提供条件を確認する。独立した runtime-profile artifact が提供する `std.platform` root の操作は、[§2.8](#28-runtime-profile-root-api)を参照する。移行候補の履歴と後続 P50 の契約は、[§7の公開境界監査](#7-p30-公開境界監査)で読み分ける。

### 1.3 方針

`std.platform` が扱うのは OS 契約である。制度 API と近接する場合も、OS 固有の契約はこの独立した系列に隔離する。

`std.platform.system` は、platform 契約の共通 facade として限定的に使う。共通制度 API を扱う [`std.system`](../system/reference.md) を置き換えるものではなく、[§3](#3-stdplatformsystem)で定める OS 契約が前面に出る部分を扱う。

raw OS API や native handle のような、OS に直接結び付く契約は、§4〜§6の各 OS 節で扱う。これらを高水準 facade の責務と混ぜない。共通 facade と各 OS 節の接続は[§3.2](#32-接続境界)を参照する。

### 1.4 互換注記

本章の責務は `std.platform.*` の正準名で説明する。旧 platform 系の章名は互換注記の中でのみ扱い、責務を説明する中心には置かない。

共通契約の参照先は、次のように分かれる。

| 確認する契約 | 参照先 |
| --- | --- |
| 診断（diagnostics）の code | [`std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) |
| 監査相関 | [`std.system.audit`](../system/reference.md#6-stdsystemaudit-auditenvelope) |
| capability gate | [`std.system.runtime`](../system/reference.md#20-stdsystemruntime-位置付けと初期-api-範囲) |

## 2. `std.platform.layering`

`std.platform.*` の役割は、[Standard Library Selection & Layering](../stdlib-selection-and-layering.md)が定める標準ライブラリの原則に従って解釈する。本節は、そのうち OS 固有 API と internal 系列の境界を詳述する。

層の区分は[§2.1](#21-層構造)、依存方向と公開範囲は[§2.2](#22-依存方向と公開範囲)を参照する。

### 2.1 層構造

本節では、基本章・共通制度 API、境界系列、内部層の3区分で関係を示す。標準ライブラリ全体の系列区分は[標準ライブラリの概要 §1](../stdlib-overview.md#1-標準ライブラリの読み方)を参照する。

| 区分 | 名前空間 |
| --- | --- |
| 基本章・共通制度 API | `std.*` のうち、基本章・共通制度 API に属するもの |
| 境界系列 | `std.interop.*`、`std.platform.*` |
| 内部層 | `internal.*` |

第1行の `std.*` は、綴りが `std.` で始まるすべての名前をまとめた表記ではない。`std.platform.*` と `std.interop.*` は、表の第2行で示す境界系列に属する。

platform の公開面と内部実装は、次のように分担する。

- [`std.platform.system`](#3-stdplatformsystem)は、platform 契約の高水準 facade である。
- [`std.platform.windows`](#4-stdplatformwindows)、[`std.platform.mac`](#5-stdplatformmac)、[`std.platform.posix`](#6-stdplatformposix)は、各 OS 固有の公開 API である。
- backend adapter や runtime capability の実体は[内部層](../internal.md)に置く。これらを公開面へ再エクスポートしない。

### 2.2 依存方向と公開範囲

ここでいう `std.*` は、[§2.1](#21-層構造)の基本章・共通制度 API を指す。依存方向は、次のように扱う。

| 方向 | 規則 |
| --- | --- |
| 基本方向 | `std.* -> std.platform.* -> internal.*` を基本とする |
| 逆依存 | `std.platform.* -> std.*` は、型共有や共通 error 語彙など、最小限に抑える |

内部実装型を `std.platform.*` から公開してはならない。

仕様書どうしの相互参照と、実装の import / link 依存は区別する。公開 family 間の依存や共有型の配置は、[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)も読み合わせる。

### 2.3 命名規約

公開 API の入口、内部実装の整理先、OS 別の階層を分けて示す。

| 区分 | ルート・階層 |
| --- | --- |
| 公開 API ルート | `std.platform.system`、`std.platform.windows`、`std.platform.mac`、`std.platform.posix` |
| 内部実装ルート | `internal.*` |
| OS 階層 | `std.platform.windows`、`std.platform.mac`、`std.platform.posix` |

OS 階層の下に置くモジュールには、次のような例がある。

- `std.platform.windows.win32.kernel32`
- `std.platform.mac.cocoa.foundation`
- `std.platform.posix.libc`
- `std.platform.posix.signal`

Capability ID の形式は `platform.<os>.<domain>.<op>` とする。形式の例は `platform.win32.file.create`、`platform.posix.process.spawn` である。

公開モジュール名と Capability ID は、用途の異なる名前である。実際に登録・検証する ID は、[std.system §25の接続契約](../system/reference.md#25-stdsystemruntime-platform--interop-との接続)と個別 API の契約で確認する。

### 2.4 効果タグと監査キー

OS 直アクセスと上位 facade の監査契約を、次のように分ける。

| 対象 | 規則 |
| --- | --- |
| `std.platform.*` の OS 直アクセス API | 既定で `native`、`ffi`、`syscall`、`unsafe`、`audit` を監査出力へ反映する |
| 監査メタデータ | 少なくとも `platform.api`、`platform.code`、`platform.target`、`platform.callsite` を含める |
| 上位 facade の `std.platform.system` | 監査キーを引き継ぎつつ、利用者向け診断 code へ正規化する |

効果の意味と型注釈は[効果と安全性](../../../spec/control/effects.md)、capability の登録と Stage 検証は[std.system §22.1](../system/reference.md#221-platform-capability-仕様参照)、監査 context とキー命名は[std.system §12](../system/reference.md#12-stdsystemaudit-platform-監査コンテキスト)を読み合わせる。個別 API からの監査出力と実装・target ごとの検証状況は、それぞれの実装・検証記録で確認する。

### 2.5 初期モジュールセット

OS 別の初期モジュールを次に示す。

| OS | 初期モジュール |
| --- | --- |
| Windows | `std.platform.windows.win32.kernel32`、`std.platform.windows.win32.user32`、`std.platform.windows.win32.ws2_32` |
| macOS | `std.platform.mac.darwin`、`std.platform.mac.cocoa.foundation`、`std.platform.mac.cocoa.appkit` |
| POSIX | `std.platform.posix.libc`、`std.platform.posix.process`、`std.platform.posix.signal`、`std.platform.posix.socket`、`std.platform.posix.memory`、`std.platform.posix.pthread` |

この表が示す初期セットの配置と、各 API の現在の公開・提供状況は分けて確認する。個別の契約は Windows を[§4](#4-stdplatformwindows)、macOS を[§5](#5-stdplatformmac)、POSIX を[§6](#6-stdplatformposix)で確認し、実装と target 対応は各 API の提供・検証記録を参照する。

### 2.6 互換注記

移行元の旧名と、新規追加先の正準名を次のように扱う。

| 対象 | 方針 |
| --- | --- |
| 旧 `Core.System.*` からの移行 | `std.platform.system.*` への対応として読む |
| 互換経路の案内 | 移行候補を提示する Warning を推奨する |
| 新規仕様・新規実装 | 追加先は `std.platform.*` に固定する |

旧名の対応は移行方針を示すものであり、個々の `Core.System.*` が現在の処理系で受理されることは別途確認する。[RCLP-D010](../../../spec/decisions/language-profile.md#rclp-d010-stdlib--package-alias)に従い、旧 namespace の記載だけから互換 alias の存在を推定しない。

frontend の互換 registry が返す alias には、個別に永続互換を宣言したものを除き、[標準ライブラリの選定・階層化 §9.4の共通 lifecycle](../stdlib-selection-and-layering.md#94-互換aliasの共通lifecycle)を適用する。対象 alias は移行期間中だけ受理し、`api.deprecated_alias` の warning に正準 target を含める。登録・警告・生成・削除条件の詳細は同節を参照する。

### 2.7 非目標

`std.platform.*` では、クロス OS の高水準抽象 API をこの系列へ過度に集約しない。

また、初期フェーズでは Windows・macOS・POSIX の API parity（OS 間で API の対応範囲をそろえること）を目標にしない。

### 2.8 runtime-profile root API

**利用前提。** `std.platform` root の portable adapter 操作は、独立した runtime-profile artifact が提供する。core 標準ライブラリ面には含めない。

| 項目 | 値 |
| --- | --- |
| artifact | `reml-profile-platform` |
| namespace | `std.platform` |
| ABI variant | `reml-profile-platform-0.1-v1` |

`capability`、`capability_detail`、`require` は `reml-profile-platform-capability-status-v2` を使う。実行側から起動時の付与を参照するIDを受け取る。

artifact が解決されていない import は、`profile.artifact.required` で拒否する（fail-close）。`profile.host` や ambient OS provider を暗黙に読み込んではならない。

**公開型と操作。** 次は型と7操作の宣言・署名断片である。

```reml
trait PlatformHandle
trait PortableAdapter<T>

type PlatformError = { code: string, message: string } // operation-generated readonly record
opaque type PlatformOperation<U>
opaque type PlatformRequest<T>

fn adapter<T: PlatformHandle, U: PortableAdapter<T>>(handle: T)
  -> Result<U, (T, PlatformError)> !{platform}
fn capability(id: CapabilityId) -> CapabilityStatus !{runtime}
fn capability_detail(id: CapabilityId) -> CapabilityStatusDetail !{runtime}
fn close<T: PlatformHandle>(handle: T) -> Result<(), PlatformError> !{platform}
fn invoke<T: PlatformHandle, U>(handle: &write T, operation: PlatformOperation<U>)
  -> Result<U, PlatformError> !{platform}
fn open<T: PlatformHandle>(request: PlatformRequest<T>)
  -> Result<T, PlatformError> !{platform}
fn require(id: CapabilityId)
  -> Result<CapabilityInfo, AvailabilityError> !{runtime}
```

**型の identity。** `CapabilityId`、`CapabilityStatus`、`CapabilityStatusDetail` は [`std.system.runtime`](../system/reference.md)で定める。`profile.host` も同じ型を使う。`CapabilityInfo` と `AvailabilityError` は [`std.errors`のavailability契約](../errors/reference.md#33-availability-error)の型を使う。

**操作ごとの契約。** owner は値の所有権、borrow は呼出中の借用を指す。

| 操作 | 所有権・状態・検証の契約 |
| --- | --- |
| `adapter` | 成功時だけ source owner を adapter owner へ移す。失敗時は `Err((handle, error))` で同じ owner を回収可能にする |
| `close` | 成功・失敗の両結果で handle を消費する。active invoke があれば closing 状態へ進み、最後の mutable borrow が終わった時点で release をちょうど一度行う |
| `invoke` | handle を呼出中だけ mutable borrow する。成功・error・panic の全出口で borrow generation を無効化する。operation descriptor 自体は borrowed で再利用できる |
| `open` | request の provider ID、handle type fingerprint、有限 resource limit、必要 capability を commit 前に検証し、成功時だけ generation 付きの unique handle を発行する |
| `capability` / `capability_detail` / `require` | 現在の実行対象、起動時のgrant、登録Stage、提供元を照会する。3操作は同じ条件で判定し、grantを生成しない |

`std.platform.require` は利用可能なら `Ok(CapabilityInfo)`、権限・Stageの不足、対象未対応、提供元の欠落、判定不能の場合は理由を保持した `Err(AvailabilityError)` を返す。 `std.platform.capability_detail` は同じ理由、Capability ID、現在の実行対象を返す。マニフェストに要求と上限を追加する入口は [`profile.host.capability.require`](../../../runtime/profiles/host/reference.md#マニフェストと権限の付与)。

`open` の request は、既存の[profile決定](decisions/p50-interop-platform-runtime-profile-multi-layer-gap-002-architecture-decision.md)に従い、変更せずに借用する。呼出後も再利用できる。

**versioned C ABI。** generic な `adapter`・`close`・`invoke`・`open` は、通常引数とは別に固定 descriptor bundle を受け取る。bundleには type layout、trait witness、artifact package/version/checksum、operation/request fingerprint を含めることを必須とする。

descriptor の欠落・重複・別 artifact の witness・layout 不一致は、call 前に `profile.artifact.abi_mismatch` で拒否する。

**providerとtargetの境界。** 初期の提供・検証範囲は次のとおりである。

| 対象 | 状態・条件 |
| --- | --- |
| 初期 supported provider | Darwin arm64 native AOT に限定する |
| Wasm / WASI | `profile.platform.unsupported_target` で拒否する |
| Linux / Windows / JIT / interpreter | 実行証拠が追加されるまで not-audited とする |

**実装照合。** [runtime-profile manifest](../../../runtime/profiles/platform/reml-profile-platform.json)では、初期providerを `darwin-arm64-in-process-fixture` として定義する。公開契約のgeneric型・共有型identity・所有権と、選定providerの実装・過去の検証範囲は分けて照合し、残る追補を実行台帳のF501・F502で追跡する。

## 3. `std.platform.system`

`std.platform.system` は、OS 連携 API の高水準 facade である。本節では、OS 契約が前面に出る部分だけを扱う。共通制度 API としての `process` / `env` 管理全体は、[`std.system`](../system/reference.md)の責務と分けて読む。

低レベルの OS object や raw handle は、[Windowsの§4](#4-stdplatformwindows)、[macOSの§5](#5-stdplatformmac)、[POSIXの§6](#6-stdplatformposix)へ委譲する。

### 3.1 モジュール構成

下位モジュールと、個別契約を読む節を次に示す。

| モジュール | 主な関心 | 個別契約 |
| --- | --- | --- |
| `std.platform.system.process` | プロセスの操作 | [§3.4](#34-process) |
| `std.platform.system.signal` | シグナルの操作 | [§3.5](#35-signal) |
| `std.platform.system.env` | 環境変数・platform情報 | [§3.6](#36-env) |
| `std.platform.system.daemon` | デーモン化・PIDファイル管理 | [§3.7](#37-daemon) |

### 3.2 接続境界

高水準の入口、OS 別の公開 API、内部実装を次のように分ける。

| 対象 | 接続・公開の規則 |
| --- | --- |
| `std.platform.system` | `std.platform.*` の高水準入口として各 OS 節を利用する |
| 各 OS 節 | [internal系列](../internal.md)や runtime capability の実体を、内部実装として利用しうる |
| internal 実装型 | `std.platform.system` から直接公開・再エクスポートしてはならない |

共通制度 API として十分な契約は [`std.system.*`](../system/reference.md)で扱う。本節には、OS 契約が前面に出る facade だけを保持する。

### 3.3 初期 API 範囲

導入時に扱う API を次に示す。個別節には、この一覧に加えて補助 API の宣言と契約も記載する。

| モジュール | 初期 API | 個別の契約 |
| --- | --- | --- |
| `process` | `Process.spawn`、`Process.wait`、`Process.kill` | [§3.4](#34-process) |
| `signal` | `Signal.send`、`Signal.wait`、`Signal.raise` | [§3.5](#35-signal) |
| `env` | `Env.get_env`、`Env.set_env`、`Env.remove_env`、`Env.platform_info` | [§3.6](#36-env) |
| `daemon` | `Daemon.daemonize`、`Daemon.write_pid_file` | [§3.7](#37-daemon) |

### 3.4 `process`

以下は `std.platform.system.process` の API 契約を示す宣言断片である。2引数の `Process.spawn` は、成功時に `ProcessHandle` を返す。[共通制度 API の `std.system.process`](../system/reference.md#3321-stdsystemprocess-builder--execution-公開面)が定める、1引数の `spawn` と `Child` の契約とは区別する。

```reml
opaque type ProcessId
opaque type ExitStatus

type Command = {
  program: Path,
  args: List<string>,
  cwd: Option<Path>,
  env: Option<Map<string, string>>,
  stdio: Option<std.system.process.StdioOptions>,
}

type SpawnOptions = {
  stdin: Option<Path>,
  stdout: Option<Path>,
  stderr: Option<Path>,
  detach: bool,
}

type WaitOptions = {
  check_interval: Duration,
  collect_output: bool,
  timeout: Option<Duration>,
}

opaque type ProcessHandle

enum ProcessErrorKind = SpawnFailed | PermissionDenied | TimedOut | TerminatedBySignal | Unsupported

type ProcessError = {
  kind: ProcessErrorKind,
  message: string,
  context: Option<string>,
}

fn Process.spawn(command: Command, options: SpawnOptions) -> Result<ProcessHandle, ProcessError> // `effect {process}`
fn Process.wait(handle: ProcessHandle, timeout: Option<Duration>) -> Result<ExitStatus, ProcessError> // `effect {process, io.blocking}`
fn Process.kill(handle: ProcessHandle, signal: Signal) -> Result<(), ProcessError> // `effect {process, signal}`
fn Process.into_child(handle: ProcessHandle) -> Result<Child, (ProcessHandle, ProcessError)> !{process}
fn Process.from_child(child: Child) -> Result<ProcessHandle, (Child, ProcessError)> !{process}
fn Process.spawn_piped(command: Command) -> Result<ProcessHandle, ProcessError> !{process, memory}
fn Process.wait_with_options(handle: &write ProcessHandle, options: WaitOptions) -> Result<ExitStatus, ProcessError> !{process, io.blocking, memory}
fn Process.collected_output(handle: &ProcessHandle) -> Result<ProcessOutput, ProcessError> !{process, memory}
```

**識別子・終了状態・ハンドル。** 3つの型を次のように区別する。

| 型 | 意味と制約 |
| --- | --- |
| `ProcessId` | プロセスの同一性を表す、型の名前で区別される値（nominal value）。複製はできるが、任意の `int` との暗黙変換と算術演算を許さない。native PID の数値表現と相互変換する低水準操作は、platform/capability 境界で別途定義する |
| `ExitStatus` | 正常終了、終了コードによる終了、signal による終了、target 固有の unknown 状態を正規化した不変の観測値。OS の raw status や Rust のメモリ表現は公開契約に含めない |
| `ProcessHandle` | `Process.spawn` 系の provider や `Process.from_child` が生成する、移動のみを許す opaque resource handle。record literal、raw pointer、PID から構築できない |

`Process.wait` と `Process.kill` はハンドルを呼出し中だけ借用する。`wait(h, None)` は終了まで待ち、`wait(h, Some(duration))` は単調時計で期限を判定する。期間がゼロの呼出しでは、終了していれば終了状態を返し、動作中なら `ProcessErrorKind.TimedOut` を返す。期限切れ後も子は動作を続け、同じハンドルで再待機や停止要求ができる。終了を観測した後の待機では保存済みの終了状態を返す。

`kill` の成功はOSが停止要求を受理したことを示す。終了状態は同じハンドルを `wait` して確認する。解放済みのハンドルや終了済みの子への `kill` は `ProcessError` を返す。Unixでは利用できるsignalをOSへ渡す。Windowsではsignal `9` が強制停止、`0` が子の生存確認であり、それ以外は `Unsupported` を返す。

`ProcessHandle` のdropは呼び出し側の所有権を解放し、子の終了を待たずに戻る。子はそのまま動作を継続する。POSIXではランタイムが回収の責任を引き継ぎ、自然終了した子を一度だけ回収する。Windowsでは子を所有していたOSハンドルを閉じる。子の停止と回収をまとめて管理する場合は、明示的な管理スコープの契約を適用する。 [採用仕様](decisions/rationale.md#n132-プロセスハンドルの待機停止回収)

`into_child` と `from_child` は同じ子の所有権を移し、観測済みの `ExitStatus` と旧POSIX待機の実行済み状態を保持する。成功時は移転先が停止と回収の責任を引き継ぐ。失敗時は `Err((handle, error))` で元の所有値を返す。起動時に `process` capability の許可を得ていない場合は `PermissionDenied`、移転を提供できない環境では `Unsupported` を返す。管理スコープから借りた `Child` は移転できない。`process.transfer` の監査に移転方向、子の識別情報、保存済みの終了状態、失敗時の種別を記録する。 [採用仕様](decisions/rationale.md#n130-プロセスapiの共通入口と互換アダプター)

`spawn_piped` は、標準入力からはEOFを読み、標準出力・標準エラーに別々のパイプを持つ子を起動する。`Command.stdio` によるファイルへのリダイレクトを同時に指定した場合は、起動前に失敗する。パイプを提供しないnativeターゲットでは、子を起動する前に `Unsupported` を返す。 [Process提供元の契約](../../plugins/process/reference.md#3-プロセス終了待ちと時間制限)

`wait_with_options` は同じ所有ハンドルを借りて待機する。`check_interval` には正の期間を指定し、`timeout` は各呼出しの開始から単調時計で測る。`collect_output = true` では子の終了と両パイプのEOFを待ち、`TimedOut` 後の再試行に読み取り済みのバイトと読み取り位置を引き継ぐ。出力を取らず子の終了だけを待つ場合は `collect_output = false` を指定する。

`collected_output` は、回収済みの終了状態と両パイプのEOFを確認してから独立した `ProcessOutput` を返す。完了前は `TimedOut`、出力用パイプがない場合は `Unsupported` を返す。各ストリームの保持上限は1,048,576バイトとする。超過したストリームを示す `SpawnFailed` を返し、パイプの読み取りは継続する。ハンドルを解放した場合は、ランタイムが出力を破棄しながら子の終了を回収する。`spawn_piped`、出力付きの待機、`collected_output` には起動時の `process` と `memory` の許可が必要で、出力を回収しない待機には `process` の許可が必要である。

**設定値とエラー。** `Command` と `SpawnOptions` は、全 field を明示して構築できる immutable record である。`Command.stdio` は、portable process builder と共有する任意のリダイレクト設定を表す。runtime は旧4-field形式を互換入力として受理するが、正準値は5-field形式で生成する。

record 内の `Path`、`List`、`Map`、`string` は、その record が所有する入れ子の値であり、通常の retain/release に従う。Rust/C の record layout は ABI として公開しない。

`ProcessError` は、process 操作だけが生成できる nominal readonly error record である。利用者は `kind`、`message`、`context` を読み取れるが、同形の record literal から構築できない。`ProcessErrorKind` は宣言に示す5 constructor からなる閉じた和型である。構築式とパターンでは `ProcessErrorKind.Unsupported` のように書く。constructor 名と意味は公開契約に含めるが、tag 番号と Rust enum layout は含めない。

**起動時の失敗。** `Process.spawn` は次の条件を黙って無視してはならない。

| 条件 | 失敗時の契約 |
| --- | --- |
| `program` が空、または `program` / `argv` に native process 文字列として表現不能な NUL を含む | OS 呼出し前に `SpawnFailed` を返す |
| `cwd`、`env`、stdio redirect、`detach` の指定が provider に未接続 | `Unsupported` を返す |
| `core.process` capability が存在しない | `Unsupported` を返す |

capability gate と stage の検証は [`std.system.runtime`](../system/reference.md)を参照する。監査の event kind は `process.spawn`、`process.wait`、`process.kill`、`process.transfer` とし、`process.pid`、`process.command`、`process.exit_status` を必須 metadata とする。移転では `process.operation` に呼び出した入口を記録する。

### 3.5 `signal`

以下は `std.platform.system.signal` の API 契約を示す宣言断片である。送信・待機・自プロセスへの送信に加え、`SignalInfo` を詳細情報へ変換する `from_runtime_info` を定める。

```reml
type Signal = int

type SignalInfo = {
  signal: Signal,
  sender: Option<ProcessId>,
}

type SignalDetail = {
  info: SignalInfo,
  timestamp: Option<Timestamp>,
  payload: Option<Json>,
  source_pid: Option<ProcessId>,
  raw_code: Option<int>,
}

enum SignalErrorKind = Unsupported | PermissionDenied | TimedOut | InvalidSignal | RuntimeFailure

type SignalError = {
  kind: SignalErrorKind,
  message: string,
}

fn Signal.from_runtime_info(info: SignalInfo) -> SignalDetail
fn Signal.send(pid: ProcessId, signal: Signal) -> Result<(), SignalError> // `effect {signal, process}`
fn Signal.wait(signals: Set<Signal>, timeout: Option<Duration>) -> Result<SignalDetail, SignalError> // `effect {signal, io.blocking}`
fn Signal.raise(signal: Signal) -> Result<(), SignalError> // `effect {signal}`
```

**signal 値と受信情報。** `Signal` は `int` の transparent alias であり、opaque resource handle ではない。型 alias であっても、任意の整数が各 target で有効になるわけではない。signal 操作は無効値を `InvalidSignal` として拒否する。

| 型 | 内容と不在値の表現 |
| --- | --- |
| `SignalInfo` | 宣言に示す2-field の immutable record。`sender` の不在は `None` で表し、`0` や負数の sentinel で代用しない |
| `SignalDetail` | 宣言に示す5-field の immutable record。`source_pid` の不在も `None` で表し、`0` や負数の sentinel で代用しない。`payload` の公開型は `Option<Json>` であり、runtime 内部の OS payload 分類を公開しない |

`SignalDetail` が保持する `Timestamp` と `Json` は、その値が所有する入れ子の値として通常の retain/release に従う。`Signal`、`SignalInfo`、`SignalErrorKind` は値を運ぶ型であり、独自の lifecycle ABI を持たない。変換・待機の入出力は、次の所有権に従う。

| 操作 | 入力 | 返却値 |
| --- | --- | --- |
| `Signal.from_runtime_info` | `SignalInfo` を呼出し中だけ借用する | 新しい `SignalDetail` の所有権を返す |
| `Signal.wait` | `Set<Signal>` と `Option<Duration>` を呼出し中だけ借用する | `Result<SignalDetail, SignalError>` の所有権を返す |

**失敗と待機。** `SignalErrorKind` は宣言に示す5 constructor からなる閉じた和型である。構築式とパターンでは `SignalErrorKind.TimedOut` のように書く。`SignalError` は、signal 操作だけが生成する nominal readonly error record とする。公開 field は `kind` と `message` に限定し、runtime の capability context は private な診断 metadata として扱う。

`Signal.wait` が成功してよいのは、OS 側の signal mask / wait backend が接続されている場合だけである。backend がない runtime は `Unsupported` を返し、signal `0` などの sentinel を受信成功として合成してはならない。

**OS 依存情報の扱い。** raw signal code と signal 定数は、各 OS 節へ委譲する。`raw_code` は OS 依存の生値であり、監査ポリシーが許可しない限り `masked` 扱いとする。表示・transport は [`std.system.diagnostics`](../system/reference.md)を参照する。

### 3.6 `env`

この節は、環境変数の取得・変更と、directory・runtime 情報の取得を扱う。以下は公開型と関数の契約を示す宣言断片である。高水準の設定方針は [`std.system.config`](../system/reference.md)に委ねる。

```reml
enum EnvErrorKind =
  | NotFound
  | PermissionDenied
  | InvalidEncoding
  | UnsupportedPlatform
  | IoFailure

type EnvError = {
  kind: EnvErrorKind,
  message: string,
  key: Option<string>,
}

fn Env.get_env(key: string) -> Result<Option<string>, EnvError>      // `effect {io}`
fn Env.set_env(key: string, value: string) -> Result<(), EnvError>   // `effect {io, security, audit}`
fn Env.remove_env(key: string) -> Result<(), EnvError>            // `effect {io, security, audit}`
fn Env.get_temp_dir() -> Result<Path, EnvError>                // `effect {io}`
fn Env.cache_dir(app: string) -> Result<Path, EnvError>           // `effect {io}`
fn Env.config_dir(app: string) -> Result<Path, EnvError>          // `effect {io}`
fn Env.platform_info() -> PlatformInfo                         // `effect {runtime}`
fn Env.has_capability(cap: CapabilityId) -> bool               // `effect {runtime}`
```

**エラーの公開範囲。** `EnvErrorKind` は宣言に示す5 constructor からなる閉じた和型である。構築式とパターンでは `EnvErrorKind.InvalidEncoding` のように書く。`EnvError` は、environment 操作だけが生成できる nominal readonly record とする。利用者は `kind`、`message`、`key` を読み取れるが、同形の record literal から構築してはならない。runtime 内部の platform context は公開 field に含めない。

**環境変更と監査。** `set_env` と `remove_env` は、入力文字列を呼出し中だけ借用し、`Result<(), EnvError>` の所有権を返す。次の入力を OS 呼出し前に拒否する。

| 操作 | 拒否する入力 | 変更成功後の監査 metadata |
| --- | --- | --- |
| `set_env` | 空の key、`=` または NUL を含む key、NUL を含む value | `env.operation=set`、`requested_by=std.platform.system.env.set_env` |
| `remove_env` | 空の key、`=` または NUL を含む key | `env.operation=remove`、`requested_by=std.platform.system.env.remove_env` |

環境変更系 API は `AuditEvent::EnvMutation` を記録し、`env.operation`、`env.key`、`env.scope` を必須 metadata とする。上表の2操作では `env.key` に対象の key、`env.scope` に `process` を記録する。監査は変更成功後にだけ記録する。

**runtime 情報の共有。** `has_capability()` と `platform_info()` は、[`std.system.runtime`](../system/reference.md)と Capability Registry / PlatformInfo の意味上の実装を共有する。それぞれの正準公開 API を保ち、source alias へ置き換えない。`std.platform` 側の各正準 ABI symbol から共有 owner へ forward し、独立した registry や別系統の carrier を作らない。

`platform_info()` の返却値には、次の条件を適用する。

| 対象 | 契約 |
| --- | --- |
| `PlatformInfo` | field 非公開の immutable snapshot とする |
| native carrier の所有権 | 共有所有とする。束縛の copy は retain、lexical scope からの退出は release とし、明示的な close は公開しない |
| target との整合 | `RunConfig.extensions["target"]` と整合させ、差異は target 診断へ正規化する |

### 3.7 `daemon`

この節は、デーモン化と、それとは独立した PID file の書き込みを扱う。以下は設定・エラー型と関数の契約を示す宣言断片である。

```reml
type DaemonOptions = {
  name: string,
  pid_file: Option<Path>,
  working_dir: Option<Path>,
}

enum DaemonErrorKind = Unsupported | PermissionDenied | InvalidConfig | IoFailure

type DaemonError = {
  kind: DaemonErrorKind,
  message: string,
}

fn Daemon.daemonize(options: DaemonOptions) -> Result<(), DaemonError> // `effect {process, io, security}`
fn Daemon.write_pid_file(path: Path, pid: ProcessId) -> Result<(), DaemonError> // `effect {io, security}`
```

**設定値と所有権。** `DaemonOptions` は、利用者が全 field を指定して構築できる readonly record である。`name` は空白だけであってはならない。`pid_file` と `working_dir` の `Path` 所有権は、通常の immutable aggregate 規則に従う。Rust facade の設定名も `DaemonOptions` とする。

| 操作 | 入力の所有権 | 返却値 |
| --- | --- | --- |
| `daemonize` | `DaemonOptions` を呼出し中だけ借用する | `Result<(), DaemonError>` の所有権を返す |
| `write_pid_file` | `Path` を呼出し中だけ借用し、`ProcessId` は値として複製する | `Result<(), DaemonError>` の所有権を返す |

`write_pid_file` は正の `ProcessId` を改行付きで書き込む。`daemonize` とは独立して利用できる。

**target と未対応時の挙動。** Unix では最小の daemonize と PID 書き込みを扱い、Windows は初期フェーズで `Unsupported` を返す。Unix runtime でも、process detach、session 分離、working directory など、`DaemonOptions` が要求する契約を満たせない場合は `Unsupported` を返す。PID 書き込みだけを行ってデーモン化の成功としてはならない。

**エラーの分類。** `DaemonErrorKind` は宣言に示す4 constructor からなる閉じた和型である。構築式とパターンでは `DaemonErrorKind.Unsupported` のように書く。`DaemonError` は、daemon 操作だけが生成できる nominal readonly record とする。利用者は field を観測できるが、同形の record literal から構築してはならない。daemon の失敗を `ProcessError` へ統合せず、次のように正規化する。

| 失敗の条件 | `DaemonErrorKind` |
| --- | --- |
| 無効な設定 | `InvalidConfig` |
| 権限拒否 | `PermissionDenied` |
| その他の filesystem 失敗 | `IoFailure` |
| provider 未接続、または target 未対応 | `Unsupported` |

### 3.8 互換注記

旧 namespace からの移行先を次に示す。個々の旧名が現在の処理系で受理されるかは、[§2.6の互換注記](#26-互換注記)に従って別途確認する。この対応表だけから互換 alias の存在を推定しない。

| 旧名の表記 | 移行先の正準 namespace |
| --- | --- |
| `Core.System.Process` | `std.platform.system.process` |
| `Core.System.Signal` | `std.platform.system.signal` |
| `Core.System.Env` | `std.platform.system.env` |
| `Core.System.Daemon` | `std.platform.system.daemon` |

移行が綴りだけで意味を保つか、API・package・profile・ABI の境界を変えるかは、[RCLP-D010](../../../spec/decisions/language-profile.md#rclp-d010-stdlib--package-alias)と個別 API の契約で確認する。現在受理される alias の非推奨化・警告・削除条件には、個別に宣言された永続互換の例外を除き、[標準ライブラリの選定・階層化 §9.4の共通 lifecycle](../stdlib-selection-and-layering.md#94-互換aliasの共通lifecycle)を適用する。

### 3.9 監査メタデータ境界

`std.platform.system` は、[std.system §12の Platform 監査契約](../system/reference.md#12-stdsystemaudit-platform-監査コンテキスト)を正本とし、同じキーを利用する。記録条件を次のように区別する。

| 記録条件 | 必須の監査キー |
| --- | --- |
| `std.platform.system` の監査出力 | `platform.api`、`platform.code`、`platform.target`、`platform.callsite` |
| capability 検証を伴う場合 | 上の4キーに加えて、`platform.capability`、`platform.stage.required`、`platform.stage.actual` |

必須キー欠落時の正準診断コードは `platform.audit.missing_key` とする。欠落時の扱いは、正本が定める「warning 以上で扱ってよい」という条件に従う。

Darwin LLVM AOT の `env.set_env` と `env.remove_env` の成功イベントでは、操作固有のキーと同じ envelope に `platform.api`、`platform.code`、`platform.target` が入る。成功時の `platform.code` は null である。直接呼出しと Reml の関数値経由の呼出しでは、`platform.callsite` が実際に操作を呼び出したソースのファイル・1起点の行・列を保持する。ソース位置が渡されない ABI からの呼出しは必須キー欠落時の扱いに従う。

### 3.10 境界

`std.platform.system` と関連する契約は、次のように分担する。各面の規則は、参照先で確認する。

| 扱う内容 | 担当する面 | 参照先 |
| --- | --- | --- |
| 共通制度 API | `std.system.*` | [std.system](../system/reference.md) |
| 診断コード | `std.errors.diagnostic` | [std.errors §8](../errors/reference.md#8-stderrorsdiagnostic) |
| 診断の表示・transport | `std.system.diagnostics` | [std.system](../system/reference.md) |
| OS 固有の handle・constant・raw code | 各 OS 節 | [Windows §4](#4-stdplatformwindows)・[macOS §5](#5-stdplatformmac)・[POSIX §6](#6-stdplatformposix) |
| foreign ABI | `std.interop.*` | [std.interop](../interop/reference.md) |
| 高水準の config policy | `std.system.config` | [std.system §16](../system/reference.md#16-stdsystemconfig-基本責務) |

### 3.11 `memory`

`std.platform.system.memory` は、[Memory Capabilityの契約](../../plugins/memory/reference.md#6-高レベルユーティリティ)をPOSIXとWindowsの提供元に接続する。`MappedMemory` と `SharedMemory` は一意所有のopaque値とし、同じ資源に対する解放責任を所有スロットで管理する。

| 操作 | 所有と結果 |
| --- | --- |
| `mmap`、`map_file`、`shared_open`、`map_shared_buffer` | 成功時に対象の所有値を生成する |
| `len`、`read`、`shared_read` | 生きた所有値を借りて長さか内容を取得する |
| `write`、`shared_write`、`remap` | 所有値を可変借用する。失敗した再マッピングの後も元の領域を利用できる |
| `into_mapped`、`into_shared` | 成功時に所有権を移し、失敗時は `Err((owner, error))` で元の所有値を返す |
| `munmap`、`unmap`、`shared_close` | 成否にかかわらず所有値を消費する。途中失敗は `MemoryError.stage` に記録する |
| `shared_unlink` | 共有オブジェクトの名前を名前空間から取り除く |

再マッピング、所有権移転、解放を監査に記録する。イベントはそれぞれ `memory.remap`、`memory.transfer`、`memory.release` とし、後始末の失敗には `memory.cleanup` を用いる。メタデータは操作、失敗種別、解放段階、取得できたOSコードを持つ。

## 4. `std.platform.windows`

`std.platform.windows` は、Windows という OS 名を外せない契約を扱う。Windows handle、Win32 error code、Win32 subsystem などが対象である。

移植的な file / path / process 抽象は、本節には置かない。基本契約と共通 facade への導線は、[§4.3の境界](#43-境界)を参照する。

### 4.1 初期対象

初期に扱う対象を、次の3つに分ける。

- Win32 の file / process / socket。
- Windows handle と error code を扱う facade。
- Windows 固有 subsystem の契約へ進むための導線。

### 4.2 初期モジュール案

公開名前空間の初期案を、Win32 の各領域と handle / error code の facade に分けて示す。

| 整理する領域 | 初期モジュール案 |
| --- | --- |
| Win32 の各領域 | `std.platform.windows.win32.kernel32`、`std.platform.windows.win32.user32`、`std.platform.windows.win32.ws2_32` |
| handle の facade | `std.platform.windows.handle` |
| error code の facade | `std.platform.windows.error` |

各モジュールの公開名、型・署名、target 対応は、個別の契約と実装・検証記録で確認する。仕様の成熟度と実装状況は[§0](#0-仕様メタデータ)、初期フェーズの OS 間の対応範囲は[§2.7](#27-非目標)に従って読み分ける。

### 4.3 境界

Windows 固有の契約と、共通 facade・foreign ABI・基本抽象の契約を次のように分担する。

| 扱う内容 | 委譲先 | 参照先 |
| --- | --- | --- |
| 共通の process / signal / env facade | `std.platform.system` | [§3](#3-stdplatformsystem) |
| ABI / DLL symbol 解決 | `std.interop.c.dylib` | [std.interop §8](../interop/reference.md#8-stdinteropcdylib) |
| 一般的な IO / path 抽象 | 基本章 | [std.io](../io/reference.md)・[std.path](../path/reference.md) |

## 5. `std.platform.mac`

`std.platform.mac` は macOS / Darwin 固有の契約を扱う。Foundation / AppKit など、macOS 名を外せない API だけを収容する。

共通 facade や他系列との分担は[§5.3の境界](#53-境界)、Foundation 文字列の具体的な契約は[§5.4](#54-foundation文字列境界)を参照する。

### 5.1 初期対象

初期対象は、次の3つである。

- Darwin / Foundation / AppKit の facade。
- signal / process / filesystem の macOS 固有の差分。
- OS 名を外せない公開契約。

### 5.2 初期モジュール案

公開名前空間の初期案を、Darwin / Cocoa の領域と handle / error code の facade に分けて示す。

| 整理する領域 | 初期モジュール案 |
| --- | --- |
| Darwin | `std.platform.mac.darwin` |
| Cocoa | `std.platform.mac.cocoa.foundation`、`std.platform.mac.cocoa.appkit` |
| handle の facade | `std.platform.mac.handle` |
| error code の facade | `std.platform.mac.error` |

各モジュールの公開型・署名と target 対応は、個別の契約と実装・検証記録で確認する。仕様の成熟度と実装状況は[§0](#0-仕様メタデータ)、初期フェーズの OS 間の対応範囲は[§2.7](#27-非目標)に従って読み分ける。

### 5.3 境界

macOS 固有契約と、共通 facade・ABI・高水準抽象の契約を次のように分担する。

| 扱う内容 | 委譲先 | 参照先 |
| --- | --- | --- |
| 共通の daemon / env / process facade | `std.platform.system` | [§3](#3-stdplatformsystem) |
| Objective-C / C ABI の橋渡し | `std.interop.*` | [std.interop](../interop/reference.md) |
| UI / media の高水準抽象 | annex 章 | 本章では個別の annex 章を指定していない。具体的な参照先は実行台帳F508で追補する |

### 5.4 Foundation文字列境界

次は `std.platform.mac.cocoa.foundation.nsstring_utf16_len` の契約を示す宣言断片である。

```reml
fn nsstring_utf16_len(value: string) -> int !{ffi}
```

返却値の単位は、Foundation の `NSString.length` と同じ UTF-16 code unit 数である。Unicode scalar 数や UTF-8 byte 数として数えてはならない。入力の `string` は、呼出し中だけ借用する。

例えば、次の入力に対する期待値は `3` である。

| 入力例 | UTF-16 code unit 数 | 内訳 |
| --- | ---: | --- |
| `"A🙂"` | `3` | `A` が1 unit、`🙂` が2 unit |

正準 provider は Apple Darwin に限定する。非対応 target では値を合成せず、artifact 解決時に拒否する（fail-close）。

## 6. `std.platform.posix`

`std.platform.posix` は POSIX 系 OS に固有の契約を扱う。file descriptor（ファイル記述子）、signal、socket、memory、pthread など、POSIX を明示して意味を定める API を収容する。

共通 facade、移植的なネットワーク抽象、FFI との分担は、[§6.3の境界](#63-境界)を参照する。

### 6.1 初期対象

初期対象は、libc / process / signal / socket / memory / pthread の6領域である。POSIX 固有 subsystem の契約へ進むための導線も、本節で扱う。

### 6.2 初期モジュール案

初期対象の6領域に対応する公開名前空間の案を示す。

| 領域 | 初期モジュール案 |
| --- | --- |
| libc | `std.platform.posix.libc` |
| process | `std.platform.posix.process` |
| signal | `std.platform.posix.signal` |
| socket | `std.platform.posix.socket` |
| memory | `std.platform.posix.memory` |
| pthread | `std.platform.posix.pthread` |

各モジュールの公開型・署名と target 対応は、個別の契約と実装・検証記録で確認する。仕様の成熟度と実装状況は[§0](#0-仕様メタデータ)、初期フェーズの OS 間の対応範囲は[§2.7](#27-非目標)に従って読み分ける。

### 6.3 境界

POSIX 固有の契約と、共通の抽象や低水準の境界を、次のように分担する。

| 扱う内容 | 委譲先 |
| --- | --- |
| 共通の process / signal facade | [`std.platform.system`](#3-stdplatformsystem) |
| OS 間で共通に使う socket / net の抽象 | [`std.net`](../net/reference.md#1-位置付け) |
| FFI / raw pointer | [`std.interop.*`](../interop/reference.md) |

### 6.4 POSIX process handle境界

以下は、`std.platform.posix.process.spawn_handle` と `std.platform.posix.process.kill` の契約を示す宣言断片である。`ProcessHandle` と `ProcessError` の型の制約は、[§3.4](#34-process)を参照する。

```reml
fn spawn_handle(program: string, args: List<string>)
  -> Result<ProcessHandle, ProcessError> !{process}
fn kill(handle: ProcessHandle)
  -> Result<(), ProcessError> !{process, signal}
```

入力の借用と、成功時のハンドルの扱いを分けて読む。

| 操作 | 入力 | 成功時のハンドル |
| --- | --- | --- |
| `spawn_handle` | `program` と `args`（argv）を借用する | 成功時だけ、移動のみを許す `ProcessHandle` を生成する |
| `kill` | `handle` を呼出し中だけ借用する | ハンドルの同一性を保ち、引き続き wait / drop に使える |

`spawn_handle` は、空の `program`、NUL、spawn 失敗、provider 未接続を `ProcessError` へ正規化する。これらの失敗を null pointer や整数の sentinel で代用してはならない。`kill` は、null、異種、解放済みの token を、OS 呼出し前に `ProcessError` として拒否する。

両操作の正準 v2 ABI は `Result` を返す。履歴上の null / `-1` sentinel ABI は互換 symbol として残すが、新規 source の lowering からは利用しない。

旧 `std.platform.posix.process.wait` の整数の契約はUnixでのみ提供する。最初の待機で終了コードを得たときはその値を返し、シグナルで終了したときは従来の `0` を返す。同じ子への二度目の旧待機、解放済みハンドル、待機失敗は `-1` を返す。シグナル番号が必要な場合は、終了状態を返す待機と `std.system.process.exit_signal` を使う。

provider は Unix に限定する。Wasm/WASI および非 Unix target では、artifact 解決時に拒否する（fail-close）。

## 7. P30 公開境界監査

本節は、P30 で記録した移行候補と保留条件を、後続の P50 で定めた契約と区別して読むための監査注記である。候補の対応表、現在の契約、移行の完了は、それぞれ別に確認する。

### 7.1 `std.system` 候補への互換forwarder

**P30 時点の記録。** [P30-010 の再開判断](decisions/p30-010-platform-profile-platform-reopen-judgment.md)では、次の8 source（移行元）を6つの `std.system` target（移行先候補）へ移す対応を記録した。表の execution は、この判断時点の source の状態を示す。

| source | target | P30 時点の source execution |
| --- | --- | --- |
| `std.platform.posix.process.spawn` | `std.system.process.spawn` | Unix custom LLVM / platform-specific provider |
| `std.platform.system.process.spawn` | `std.system.process.spawn` | unsupported |
| `std.platform.posix.process.wait` | `std.system.process.wait` | Unix custom LLVM / platform-specific provider |
| `std.platform.system.process.wait` | `std.system.process.wait` | unsupported |
| `std.platform.system.env.cache_dir` | `std.system.env.cache_dir` | unsupported |
| `std.platform.system.env.config_dir` | `std.system.env.config_dir` | unsupported |
| `std.platform.system.env.get_env` | `std.system.env.get` | unsupported |
| `std.platform.system.env.get_temp_dir` | `std.system.env.temp_dir` | unsupported |

**保留した境界。** この表は、移行完了の宣言ではない。P30 時点の target 6面は論理候補だけであり、物理 contract、frontend binding、execution route を持たなかった。本章の `std.platform.system` 正準 facade と、論理カタログが移行先とした `std.system` との階層差も、候補名の対応だけでは解消しない。

P30 の `removalAuthorized=false` を維持し、source を削除・deprecated 化しない。未確定の候補だけを根拠に、target を core compiler builtin として先行登録してはならない。後続の追加は、個別に決定した契約に従って確認する。

**後続 P50 の契約。** 現行の正準論理索引と論理・物理対応表では、target 6面に正準の物理契約がある。frontend binding と direct-native execution route も登録されており、P30 時点の「論理候補だけ」という状態と区別する。公開署名と利用条件は、次の正本を参照する。

| target | 現在の契約 |
| --- | --- |
| `std.system.env.cache_dir`、`config_dir`、`get`、`temp_dir` | [std.system §33.2 の環境照会](../system/reference.md#332-stdsystemcli--stdsystemenv-正準公開面) |
| `std.system.process.spawn` | [std.system §33.2.1 の builder / execution](../system/reference.md#3321-stdsystemprocess-builder--execution-公開面) |
| `std.system.process.wait` | [std.system §33.2.2 の待機契約](../system/reference.md#3322-process-wait--terminal-公開面) |

これらの契約の追加は、8 source から6 target への移行完了や、全 engine / target での実行成功を意味しない。階層・公開 ID・互換 adapter の残件は、実行台帳F512で追跡する。

**単純転送を禁止する理由。** POSIX process source の `string -> int` / `ProcessHandle -> int` と、型付きの system process facade が使う `Command` / `SpawnOptions` / `ProcessHandle` / `ExitStatus` / timeout の契約は同義ではない。後続 P50 の target 側の契約だけから、source との署名・効果・capability・error・所有権の同値性は導けない。適用する個別の境界判断が確定するまで、単純な forwarding として実装してはならない。
