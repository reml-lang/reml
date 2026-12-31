# システムコールとプラットフォームの Capability

<a name="system-capability-プラグイン--syscall-interface--platform-bindings"></a>

OS 固有のシステムコールと、型付きラッパー、監査付き呼び出しを実装するためのドラフトである。生の呼び出しは `unsafe` と `syscall` の効果を持つ。登録時は対象 OS、権限、監査設定を照合する。 [利用者向けのプラットフォーム API](../../std/platform/reference.md) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（再検討中） |
| プラグインID | `core.system` |
| 効果タグ | `effect {syscall}`, `effect {unsafe}`, `effect {audit}`, `effect {security}`, `effect {memory}` |
| 依存モジュール | `std.system`, `std.io`, `std.path`, [Memory Capability プラグイン](../memory/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [std.io](../../std/io/reference.md), [std.path](../../std/path/reference.md), [Signal Capability プラグイン](../signal/reference.md) |

「ドラフト（再検討中）」は文書の成熟度を表す。本章の規則、構成案、個々のAPIやtargetの実装・検証状況を区別して確認する。登録対象・依存モジュールと共通契約の対応は実行台帳F666で照合する。

<a name="06-stdplatform-との境界規約"></a>

## 標準ライブラリとの境界

公開APIと低レベル実装の役割を、次のように分ける。[`std.platform`](../../std/platform/reference.md)の公開境界と、[`internal`](../../std/internal.md)の内部責務を読み合わせる。

| 対象 | 境界の規則 |
| --- | --- |
| `SyscallCapability` | `Runtime.Capability.*` 層の実装契約として扱い、エンドユーザー向けAPIとしては公開しない |
| `std.platform.*` と `std.platform.system.*` | `std.platform.*` は本章の低レベル契約の薄いラッパを提供する。`std.platform.system.*` は `std.platform.*` を経由して機能を利用する |
| 直接再エクスポート | `std.platform.system.*` から `SyscallCapability` 型や `raw_syscall` 相当APIを直接再エクスポートすることは禁止する |
| 依存方向 | `std.platform.system.* -> std.platform.* -> capability implementation` を基本とし、capability実装から公開 `std.*` APIへ逆参照しない |

`Runtime.Capability.*` という層名と現在の内部系列との対応、公開APIと内部実装の接続は実行台帳F667で照合する。

<a name="1-syscallcapability-api"></a>

## `SyscallCapability` の操作

raw syscall、型安全なラッパ、監査付き呼び出し、有効性の照会という4要素を次に示す。

```reml
pub type SyscallId = string
pub type SyscallError
pub type SyscallDescriptor
pub type PlatformSyscalls

pub type i64
pub type SyscallNumber = i64
pub type SyscallRet = i64
pub type SyscallArgs = [i64; 6]
pub type SyscallThunk = fn() -> Result<SyscallRet, SyscallError>

pub type SyscallCapability = {
  raw_syscall: fn(SyscallNumber, SyscallArgs) -> Result<SyscallRet, SyscallError>,          // effect {syscall, unsafe}
  platform_syscalls: PlatformSyscalls,                                                     // effect {syscall}
  audited_syscall: fn(SyscallDescriptor, SyscallThunk) -> Result<SyscallRet, SyscallError>, // effect {syscall, audit}
  supports: fn(SyscallId) -> bool,
}
```

| 要素 | 役割と条件 |
| --- | --- |
| `raw_syscall` | OS固有の番号と最大6引数を用いる最下層API。呼び出しは `unsafe` かつ `effect {syscall}` を伴う |
| `platform_syscalls` | 型安全なラッパ群を提供し、プラットフォームごとの命名・引数の取り扱いを抽象化する |
| `audited_syscall` | [std.system](../../std/system/reference.md)の `AuditContext` と統合し、必ず監査ログを発行する |
| `supports` | 特定システムコールの有効性を判定し、`@cfg` 条件分岐の静的検査支援に利用する |

低レベル宣言の `SyscallArgs` は6要素固定の `[i64; 6]` である。論理的な引数数と、使わないスロットの扱いは OS ごとの提供元で確認する。公開される不透明な `SyscallCapability` の同一性と構築制限は [std.system](../../../runtime/reference/diagnostics-audit-capabilities.md#211-capabilityhandle)で確認する。低レベルの配列、公開型、効果・所有権、`supports` の照会条件の対応は実行台帳F668に残す。

<a name="2-プラットフォーム別ラッパ構造"></a>

## OS ごとのラッパー

OSごとのラッパを `PlatformSyscalls` にまとめる構造を次に示す。

```reml
use std.interop.c.types.size_t

pub type Ptr<T>
pub type MutPtr<T>
pub type SyscallError
pub type i32
pub type u8
pub type Option<T>
pub type WindowsSyscalls
pub type MacOSSyscalls
pub type WasiSyscalls

pub type alias LinuxSyscalls = {
  sys_read: fn(fd: i32, buf: MutPtr<u8>, len: size_t) -> Result<size_t, SyscallError>,
  sys_write: fn(fd: i32, buf: Ptr<u8>, len: size_t) -> Result<size_t, SyscallError>,
  sys_openat: fn(dirfd: i32, path: Ptr<u8>, flags: i32, mode: i32) -> Result<i32, SyscallError>,
  sys_close: fn(fd: i32) -> Result<(), SyscallError>,
  // 追加候補: epoll, mmap, clone 等
}

pub type PlatformSyscalls = {
  linux: Option<LinuxSyscalls>,
  windows: Option<WindowsSyscalls>,
  macos: Option<MacOSSyscalls>,
  wasi: Option<WasiSyscalls>,
}
```

| 対象 | 提供・利用の条件 |
| --- | --- |
| OS別の提供 | `PlatformSyscalls` はOSごとに `Option` で提供し、Capability登録時に該当プラットフォームのみ有効化する |
| ポインタの表現 | ラッパ関数は `Ptr<T>`、`MutPtr<T>` を用い、[`std.interop`](../../std/interop/reference.md)の低レベルポインタ表現と整合する |
| 将来の再利用 | 将来的に `LinuxSyscalls::sys_mmap` は[Memory Capability プラグイン](../memory/reference.md)から再利用される |

OSごとの有効化、ポインタと長さ・所有権、公開型と実装の対応は実行台帳F669で確認する。

<a name="5-セキュリティポリシーとの統合"></a>

## 呼び出しを許可する条件

次はシステムコールのポリシーと検証入口の宣言である。許可・拒否の集合、任意のスロットリング、監査要求を表す。

```reml
pub type SyscallId = string
pub type SyscallRateLimit
pub type SecurityError
pub type SyscallDescriptor
pub type Set<T> = List<T>

pub type SyscallPolicy = {
  allowed: Set<SyscallId>,
  denied: Set<SyscallId>,
  rate_limit: Option<SyscallRateLimit>,
  require_audit: bool,
}

fn enforce_syscall_policy(desc: SyscallDescriptor, policy: SyscallPolicy) -> Result<(), SecurityError> // `effect {security}`
```

| 対象 | 条件 |
| --- | --- |
| `SyscallPolicy` | `SecurityCapability.enforce_security_policy` から提供され、`audited_syscall` 呼び出し前に検証される |
| `rate_limit` | 高頻度のシステムコールに対するスロットリングを表現する |

`allowed` と `denied` が重なる場合や、どちらにも含まれない場合の扱い、スロットリングの単位・超過時の結果、`require_audit` と共通の監査要求との対応は実行台帳F673で照合する。

<a name="3-syscalldescriptor-と監査連携"></a>

## システムコールの記述と監査

システムコールの名前・番号、効果集合、監査用メタデータを `SyscallDescriptor` にまとめる。

```reml
pub type EffectTag = string
pub type Json
pub type Set<T> = List<T>
pub type Map<K, V> = List<(K, V)>
pub type i64
pub type SyscallNumber = i64

pub type SyscallDescriptor = {
  name: string,
  number: SyscallNumber,
  effect_set: Set<EffectTag>,   // 例: {syscall, memory}
  audit_metadata: Map<string, Json>,
}
```

| 情報 | 利用する条件 |
| --- | --- |
| `effect_set` | `CapabilitySecurity.effect_scope` との整合性を検証する |
| `audit_metadata` | `fd`、`path`、`policy_digest` などを埋め込み、`AuditContext::log` の既定値として利用する |

[監査付き呼び出しの構成](#監査付き呼び出しの構成)でも、この4フィールドを持つ `SyscallDescriptor` を使う。集合や Map の表現、効果スコープの検証とメタデータの適用は実行台帳F670で照合する。

<a name="31-audited_syscall-の実装指針"></a>

### 監査付き呼び出しの構成

次は、Capability の登録時に構成した `AuditSink` を受け取る補助関数の例である。`SyscallDescriptor` はこの節の冒頭で示した宣言を使う。 [標準の監査先](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)

```reml
fn run_audited_syscall(
  desc: SyscallDescriptor,
  thunk: SyscallThunk,
  sink: AuditSink,
) -> Result<SyscallRet, SyscallError> = todo
```

この指針が定める監査の発行条件と、sinkの選択は次のとおりである。

| 対象 | 条件 |
| --- | --- |
| 監査ログ | 成功・失敗を問わず出力し、`SyscallError` 発生時もエラー情報を記録する |
| `sink` | Capability登録時に構成された `AuditSink` を利用する |

`SyscallCapability.audited_syscall` の呼び出し側は `desc` と `thunk` を渡す。実装が登録済みの `sink` を補助関数へ渡す。コンテキストには `new_context(domain, subject, sink)` を使う。コンテキストの生成と `log` の失敗は `AuditError` であり、補助関数の `SyscallError` への変換は別途定める。 [公開の監査コンテキスト](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)

中央 registry で `Mandatory` と分類された監査イベントは、レベルやフィルタで抑止できない。検証・呼出し・送出の処理順序、送出も失敗した場合の結果とエラー情報の保持は実行台帳F671で確認する。 [共通の監査ポリシー](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)

<a name="4-システムエラーと変換"></a>

## エラーと診断

次はシステムコールの失敗を表す型の宣言である。エラーの種類、説明、システムコール番号、OS固有の補助情報を保持する。

```reml
pub type i64
pub type i32
pub type SyscallNumber = i64

pub type SyscallError = {
  kind: SyscallErrorKind,
  message: string,
  number: SyscallNumber,
  errno: Option<i32>,
}

pub enum SyscallErrorKind = AccessDenied | InvalidArgument | Interrupted | WouldBlock | NotSupported | Fault | Unknown
```

| 対象 | 条件 |
| --- | --- |
| OS固有の補助情報 | `errno` は POSIX 系 OS での `errno` 値を格納し、Windows では `GetLastError()` の結果を `message` に含める |
| 診断への変換 | `SyscallError` は `IntoDiagnostic` を実装し、`effect {audit}` を伴う API でのエラー報告に利用する |

変換先の公開診断と情報保存の契約は[std.errors §3.1 `IntoDiagnostic`](../../std/errors/reference.md#31-intodiagnostic-trait)と読み合わせる。OSの失敗を `SyscallErrorKind` へ分類する対応、`errno` の有無、診断と監査へ保持する情報は実行台帳F672で照合する。

<a name="6-公式プラグインとしての運用指針"></a>

## 登録と検証

登録前の確認、未対応OSでの提供方法、監査テストの要件を次のように分ける。

| 場面 | 指針 |
| --- | --- |
| 登録前審査 | `CapabilityRegistry::register("system", CapabilityHandle::System(...))` を実行する前に、ターゲットOS・権限要件・監査設定を `SecurityCapability` と突き合わせる |
| フォールバック | 型付きラッパーを用意していない OS では、該当する `PlatformSyscalls` を `None` とする。生の呼び出しは、その OS 用の提供元が対応する操作に限る。利用できない操作は `supports` に反映する |
| テスト戦略 | 擬似システムコールレイヤ (`MockSyscalls`) を提供し、`effect {audit}` を含むユニットテストで監査ログを検証する |

共通の導入判定・監査は[拡張プラグインの共通ランタイム契約](../extension-plugin-runtime.md)で確認する。登録前の検証と OS ごとの提供条件、模擬提供元のテストと各実行環境での実証の対応は実行台帳F674で照合する。

<a name="05-改訂案標準ライブラリとの境界整理"></a>

## 標準ライブラリとの接続案

次の項目は、公開 API から低レベル呼び出しへ接続する構成案である。公開する型と依存方向は[標準ライブラリとの境界](#06-stdplatform-との境界規約)に従う。 標準ライブラリ拡張の調査 改善実装計画

| 対象 | 改訂案の内容 |
| --- | --- |
| 低レベルsyscallの維持 | `raw_syscall` はCapability側に残し、標準ライブラリは安全なラッパAPIのみを公開する |
| `std.platform.system.*` への橋渡し | [std.platform](../../std/platform/reference.md)の `std.platform.system.process` / `std.platform.system.env` / `std.platform.system.signal` から、本capabilityを間接利用する構成を想定する |
| 公開APIの制限 | 標準ライブラリから直接 `SyscallCapability` を露出しない方針を明文化する |

想定する構成と、公開契約・実装との対応は実行台帳F667に残す。

<a name="7-今後の拡張"></a>

## 今後の拡張案

以下は低レベルcapabilityの拡張案である。追加する操作、生成方法、構成方法を分けて整理する。

| 拡張する対象 | 案 |
| --- | --- |
| 操作 | `SyscallCapability` に `subscribe_signals` や `register_eventfd` 等を追加し、[Signal Capability プラグイン](../signal/reference.md) との連携を整理する |
| 生成方法 | `PlatformSyscalls` をテンプレート生成（`@cfg`）によりカスタマイズ可能にする |
| 構成方法 | `SyscallPolicy` を `SecurityPolicy` の一部としてシリアライズし、CLI から構成可能にする |

`subscribe_signals`・`register_eventfd` の型とSignal側との責務、`@cfg` を使う生成方法、ポリシーのシリアライズ形式とCLIの接続は実行台帳F675で照合する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
