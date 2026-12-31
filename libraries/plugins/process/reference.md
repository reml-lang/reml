# プロセスとスレッドの Capability

<a name="process-capability-プラグイン--native-process--thread-control"></a>

低レベルのプロセス生成、終了待ち、出力回収、スレッド制御を扱うドラフトである。利用者向けの操作と権限は `std.platform.system.process`、署名済み提供元が担う出力回収は[ネイティブ提供元](#31-署名済みネイティブ提供元)を参照する。 [公開のプロセス操作](../../std/platform/reference.md#34-process) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（低レベル維持） |
| プラグインID | `core.process` |
| 効果タグ | `effect {process}`, `effect {thread}`, `effect {io.blocking}`, `effect {signal}`, `effect {hardware}`, `effect {security}` |
| 依存モジュール | `std.platform`, `std.system`, `std.encode`, [System Capability プラグイン](../system/reference.md), [Memory Capability プラグイン](../memory/reference.md), [Signal Capability プラグイン](../signal/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [Signal Capability プラグイン](../signal/reference.md) |

「ドラフト（低レベル維持）」は文書の状態を示す。各 API や target の実装状況は別に確認する。プラグインID・効果タグ・依存モジュールの一覧と、個別 API の import、登録ID、権限・Stage の対応は、実行台帳の F676で追跡する。

<a name="05-標準ライブラリ移行の確定"></a>

## 標準ライブラリとの境界

移行後の公開 API の配置と、低レベル capability に残す責務を分けて示す。

| 対象 | 移行後の配置・責務 |
| --- | --- |
| プロセス・環境 API | 公開のプロセス操作は [`std.platform.system.process`](../../std/platform/reference.md#34-process)、環境変数の操作は [`std.platform.system.env`](../../std/platform/reference.md#36-env) にある |
| Signal 連携 | `Signal` 型は [`std.platform.system.signal`](../../std/platform/reference.md#35-signal) 側に移行し、capability は低レベル操作のバックエンドとして扱う |
| 権限と監査 | 標準ライブラリ側は安全なデフォルトを提供する。Capability では `effect_scope` と `SecurityCapability` の審査範囲を明示する |

この表は公開 API の配置と責務を整理したものである。メタデータ欄のプラグインID `core.process` と公開 namespace の対応、具体的な provider・adapter、「安全なデフォルト」の適用範囲は、実行台帳の F677で追跡する。

<a name="1-processcapability-api"></a>

## `ProcessCapability` の操作

次は、プロセスとスレッドを操作する低レベル capability の関数 field を示す宣言断片である。

```reml
pub type ProcessCapability = {
  spawn_process: fn(Command, Environment) -> Result<ProcessHandle, ProcessError>,      // effect {process}
  kill_process: fn(ProcessHandle, Signal) -> Result<(), ProcessError>,                 // effect {process, signal}
  wait_process: fn(ProcessHandle, Option<Duration>) -> Result<ExitStatus, ProcessError>, // effect {process, io.blocking}
  create_thread: fn(ThreadStart, ThreadOptions) -> Result<ThreadHandle, ThreadError>,  // effect {thread}
  join_thread: fn(ThreadHandle, Option<Duration>) -> Result<ThreadResult, ThreadError>,// effect {thread, io.blocking}
  set_thread_affinity: fn(ThreadHandle, Set<CpuId>) -> Result<(), ThreadError>,        // effect {thread, hardware}
}
```

| 型 | 本章での役割・扱い |
| --- | --- |
| `Command` / `Environment` | プロセス生成時のコマンドラインと環境変数を表す構造体 |
| `ProcessHandle` / `ThreadHandle` | OS 依存ハンドルをラップする。`Drop` 時の自動解放は行わず、明示的解放を推奨する |
| `Signal` | [std.platform](../../std/platform/reference.md#35-signal) の `std.platform.system.signal` を正準とする |

ここで示す関数 field と、[std.system §21.1](../../../runtime/reference/diagnostics-audit-capabilities.md#211-capabilityhandle) の公開 opaque `ProcessCapability` の対応は、実行台帳の F678で追跡する。同課題では、上表の低レベルハンドルと、[std.platform §3.4](../../std/platform/reference.md#34-process)の公開 `ProcessHandle` の所有・drop・操作ごとの借用や消費も照合する。

<a name="2-プロセス生成と監査"></a>

## プロセスの生成と監査

次は、本章が扱う低レベルの `Command` と `StdioSpec` の型定義である。`Command` は起動先、引数、作業ディレクトリ、環境、標準入出力をまとめる。

```reml
pub type Command = {
  program: Path,
  args: List<string>,
  cwd: Option<Path>,
  env: Environment,
  stdin: StdioSpec,
  stdout: StdioSpec,
  stderr: StdioSpec,
}

pub enum StdioSpec = Inherit | Null | Pipe | File(Path)
```

| 対象 | 効果・監査の条件 |
| --- | --- |
| `spawn_process` | `effect {process}` を持つ。必要に応じて `effect {io.blocking}` を追加で表明する |
| 監査ログ | `AuditContext` を利用し、プロセス ID・コマンドライン・終了コードを記録する |
| `CapabilitySecurity.effect_scope` | `audit` を含めることを推奨する |

`Command.env` と `spawn_process` の第2引数 `Environment` の関係、[`std.platform`](../../std/platform/reference.md)の公開 `Command` / `SpawnOptions` との変換、追加のblocking効果を要する条件は、実行台帳の F679で追跡する。監査contextとキーの正本は [std.system §12](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)を参照し、イベント・記録時点・失敗時の情報は F680 で照合する。

<a name="21-spawn_process-の動作例"></a>

### 生成と監査の構成例

次は、contextの生成、プロセス生成、監査への記録、ハンドル返却のつながりを示す構成例である。以下は低レベルの構成例である。実行用の型と署名は公開のプロセス API を参照する。

```reml
fn spawn_pipeline(cmd: Command, audit: AuditSink) -> Result<ProcessHandle, ProcessError> {
  let ctx = try AuditContext.new("process", cmd.program.to_string())
  let proc_handle = try ProcessCapability.spawn_process(cmd.clone(), Environment.default())
  try ctx.log(
    "process.spawned",
    Map.empty()
      .insert("pid", proc_handle.pid)
      .insert("args", cmd.args),
  )
  Ok(proc_handle)
}
```

公開の `new_context(domain, subject, sink)` では引数 `audit` を sink として渡す。`new_context` と `log` は `AuditError` を返す。例の順番では、`log` が失敗した時点でプロセスは生成済みであり、`try` で早期離脱すると呼出し側へ `proc_handle` が渡らない。監査失敗時のエラー変換と起動済みハンドルの扱いは未確定である。`ProcessCapability::spawn_process` の呼出し方、`cmd.clone()` / `proc_handle.pid` の利用条件、`process.spawned` / `pid` / `args` と [`std.platform`](../../std/platform/reference.md) の監査イベント・必須 metadata の対応は、実行台帳の F680で追跡する。

<a name="3-プロセス終了待ちと時間制限"></a>

## 終了待ちと出力の回収

次は、終了待ちの設定と、その設定を受け取る操作の宣言断片である。`WaitOptions` は待機時間、確認間隔、出力を回収するかどうかをまとめる。

```reml
pub type WaitOptions = {
  check_interval: Duration,
  collect_output: bool,
  timeout: Option<Duration>,
}

fn wait_with_options(proc_handle: &write ProcessHandle, options: WaitOptions) -> Result<ExitStatus, ProcessError> !{process, io.blocking, memory}
```

| 条件 | 結果・追加で必要な効果 |
| --- | --- |
| タイムアウトが発生した場合 | `ProcessErrorKind.TimedOut` を返し、同じハンドルを再待機できる状態で借用を終える |
| `collect_output = true` の場合 | `Pipe` を指定した標準出力・標準エラーをバッファする。追加で `effect {memory}` を要求する。[Memory Capability](../memory/reference.md)を参照する |

`collect_output` が有効なら、ランタイムは読み取り済みの標準出力と標準エラーを、それぞれ上限のある独立したバッファに保持する。期限切れ後の再待機は同じバッファとパイプの読み取り位置を使う。回収を完了したとき、両ストリームの内容をそれぞれ欠落や重複なく取得できる。提供元には公開 `std.platform.system.process.spawn_piped`、`wait_with_options`、`collected_output` を通じて接続する。待機間隔、バッファ上限、権限と失敗の扱いは公開契約に定める。 [公開契約](../../std/platform/reference.md#34-process) [N181の採用仕様](../memory/decisions/rationale.md#n181-公式資源操作の失敗時の所有権と再試行)

`timeout` / `check_interval` の値域・既定値と待機の終了条件、回収した出力の取得方法、タイムアウト以外の失敗時のハンドル・バッファの扱いは、実行台帳の F681で追跡する。[std.platform §3.4](../../std/platform/reference.md#34-process) の公開 `Process.wait` との対応や、各targetの実装状況も同課題で照合する。

<a name="4-スレッド-api"></a>

## スレッドの操作

次は、開始関数 `ThreadStart`、生成時の設定 `ThreadOptions`、優先度 `ThreadPriority` の宣言断片である。

```reml
pub type ThreadStart = fn(ThreadHandle) -> Result<(), ThreadError>

pub type ThreadOptions = {
  name: Option<string>,
  stack_size: Option<MemorySize>,
  detached: bool,
  priority: Option<ThreadPriority>,
}

pub enum ThreadPriority = Low | Normal | High | Realtime
```

| 操作・設定 | 条件・内部の呼出し先 |
| --- | --- |
| `create_thread` の `detached = true` | `join_thread` を呼び出せない旨を明示する |
| `set_thread_affinity` | [System Capability プラグイン](../system/reference.md)の `SyscallCapability` を使い、内部で `sched_setaffinity` や `SetThreadAffinityMask` を呼び出す |

本節のOSスレッドと、[std.concurrency §13](../../std/concurrency/reference.md#13-stdconcurrencytask-fiber--thread-効果) の軽量fiberを表す `Thread` 効果は区別する。開始関数へのハンドルの渡し方、detached・join・解放の関係、join不可を明示する主体・時点・方法、優先度とCPU affinityの利用条件・OS差は、実行台帳の F682で追跡する。

<a name="31-署名済みネイティブ提供元"></a>

## 署名済みネイティブ提供元

macOS arm64、GNU系Linuxの対応対象、Windows MSVC x64で、LLVM AOTに署名済み `core.process` を導入すると、出力パイプの非ブロッキング設定と読み取りを版付き `reml_process_pipe_api_v1` が実行する。POSIXのファイル記述子またはWin32の `HANDLE` と読み取り先は、呼び出し中だけ提供元に貸し出す。Windowsでは、二本の同期パイプの書き込み端を子に渡し、読み取り端を `PIPE_NOWAIT` に設定する。空のパイプと書き込み端の閉鎖を区別し、子の終了と両パイプのEOFを確認する。ランタイムは、子の終了状態、パイプと読み取り済みバイト、期限を保持する。ハンドルが解放された場合はランタイムが残りの出力を破棄しながら子を回収するため、提供元の終了後にも回収できる。 [署名と起動](../extension-plugin-runtime.md#233-ネイティブの公開バイトabi) [共有ABI](../../../compiler/contracts/src/resource_plugin.rs) [Win32のパイプモード](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-type-read-and-wait-modes)

公開操作は `std.platform.system.process` から呼び出す。`wait_with_options` で出力を回収するには、提供元の起動に必要な `process` に加え `memory` の許可を要する。提供元を導入していない起動では、ランタイム内で対象OSのパイプを使う。 [公開契約](../../std/platform/reference.md#34-process)

<a name="5-エラー構造"></a>

## エラーと診断

次は、プロセス操作とスレッド操作のエラー、およびそれぞれの分類を示す宣言断片である。

```reml
pub type ProcessError = {
  kind: ProcessErrorKind,
  message: string,
  code: Option<i32>,
}

pub enum ProcessErrorKind = SpawnFailed | TimedOut | TerminatedBySignal | InvalidCommand | PermissionDenied | Unsupported

pub type ThreadError = {
  kind: ThreadErrorKind,
  message: string,
}

pub enum ThreadErrorKind = CreationFailed | JoinFailed | InvalidAffinity | Unsupported
```

`ProcessError` / `ThreadError` は `IntoDiagnostic` を実装する。これにより、監査ログとの統合を容易にする。

変換traitの公開契約は [std.errors §3.1 `IntoDiagnostic`](../../std/errors/reference.md#31-intodiagnostic-trait)を参照する。診断値への変換と、監査ログへの記録・送出は別に確認する。本節の `ProcessError.code` / `InvalidCommand` と、[std.platform §3.4](../../std/platform/reference.md#34-process) の公開 `ProcessError.context` / 5分類との対応、OSの失敗情報や `ThreadError` の情報を診断・監査へ保存する方法は、実行台帳の F683で追跡する。

<a name="6-capability-registry-連携と審査"></a>

## 登録と事前審査

実装の登録、依存するcapability、効果scope、導入時の検証を分けて示す。

| 対象 | 登録・審査の条件 |
| --- | --- |
| 実装の登録 | `CapabilityRegistry::register("process", CapabilityHandle::Process(...))` により実装を差し込む |
| 依存するcapability | `system` はシステムコール、`memory` は共有メモリ、`signal` はプロセスシグナルを担う |
| `effect_scope` | `{process, thread, signal, hardware, audit}` を含めることを推奨する |
| 導入時の検証 | `SecurityCapability.verify_capability_security` で外部コマンド許可リストやリソース上限を検証する |

登録記法と公開registry操作の対応、依存・効果scopeの検証、外部コマンド許可リストと上限の適用主体・失敗時の扱いは、実行台帳の F684で追跡する。公開の登録・Security契約は [std.system](../../std/system/reference.md)、共通の導入判定・Capability/Sandbox・監査は [Extension Plugin Runtime](../extension-plugin-runtime.md)を参照する。

<a name="7-今後の拡張項目"></a>

## 今後の拡張案

以下は、今後検討する4つの拡張案である。

| 拡張案 | 内容・連携先 |
| --- | --- |
| プロセスグループ・ジョブ制御 | `setpgid`、`tcsetpgrp` に対応する API を追加する |
| スレッドcapabilityの分離 | `ThreadCapability` を独立させ、[std.concurrency](../../std/concurrency/reference.md)との統合ポイントを整理する |
| プロセス監査のテンプレート | `audited_process` を追加し、`security_audit` との連携を図る |
| 共有メモリとの統合ガイド | [Memory Capability プラグイン](../memory/reference.md)で提供する共有メモリ API との統合ガイドを作成する |

各案の採用か保留、対象・版・担当する実装範囲と再訪条件は、実行台帳の F685で追跡する。採用した案に応じて公開契約・実装・検証を追補する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
