# `std.os`

> 正準名: `std.os.env`, `std.os.terminal`, `std.os.process`, `std.os.signal`, `std.os.daemon`, `std.os.memory`
>
> 目的: 環境変数、端末、子プロセス、シグナル、メモリの割り当てを、OS に頼んで扱う。

| モジュール | 扱うもの |
| --- | --- |
| [`std.os.env`](#1-stdosenv) | 環境変数と、作業用などの場所 |
| [`std.os.terminal`](#2-stdosterminal) | 端末かどうか、大きさ、秘密の入力 |
| [`std.os.process`](#3-stdosprocess) | 子プロセスの起動、待機、停止、出力の回収 |
| [`std.os.signal`](#4-stdossignal) | シグナルの送信と受信 |
| [`std.os.daemon`](#5-stdosdaemon) | PID ファイルの書き込み |
| [`std.os.memory`](#6-stdosmemory) | メモリの割り当て、ファイルの割り当て、共有メモリ |

標準入出力は [`std.io`](../io/reference.md) を使う。OS のライブラリの関数を直接呼ぶときは [`std.sys`](../sys/reference.md) の宣言を使う。

プログラムに渡された引数は `argv()` で取得して [`std.cli`](../cli/reference.md) で解析する。`argv()` は、プログラムの名前を除いた引数を呼ぶたびに新しい列で返す。UTF-8 にできない部分は置換文字になる。`use` は要らない。

```reml
fn argv() -> List<string> !{process}
```

```reml
use std.os.env as Env

fn main() -> int !{runtime} = match Env.get("HOME") with
  | Ok(Some(home)) -> { println(home); 0 }
  | Ok(.None) -> 1
  | Err(error) -> { println(error.message); 2 }
```

<a name="1-stdosenv"></a>

## 1. `std.os.env`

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

fn std.os.env.get(name: string) -> Result<Option<string>, EnvError> !{runtime}
fn std.os.env.set(name: string, value: string) -> Result<(), EnvError> !{io, security}
fn std.os.env.remove(name: string) -> Result<(), EnvError> !{io, security}
fn std.os.env.cache_dir(app: string) -> Result<Path, EnvError> !{runtime}
fn std.os.env.config_dir(app: string) -> Result<Path, EnvError> !{runtime}
fn std.os.env.current_dir() -> Result<Path, EnvError> !{runtime}
fn std.os.env.current_exe() -> Result<Path, EnvError> !{runtime}
fn std.os.env.home_dir() -> Result<Option<Path>, EnvError> !{runtime}
fn std.os.env.temp_dir() -> Result<Path, EnvError> !{runtime}
```

渡した文字列は呼び出しの間だけ借りる。返した文字列とパスは、環境が後で変わっても変わらない独立した値になる。

| 操作 | 契約 |
| --- | --- |
| `get` | 変数の値を返す。設定されていなければ `Ok(None)`、UTF-8 で読めない値や権限の不足は `Err` になる |
| `set` | 今のプロセスの変数を設定する。空の名前、`=` か NUL を含む名前、NUL を含む値は、変更する前に拒否する |
| `remove` | 今のプロセスの変数を消す。設定されていない変数を消しても `Ok` になる。拒否する名前は `set` と同じ |
| `cache_dir`、`config_dir` | `app` 専用のディレクトリのパスを返す。`app` が空のとき、または NUL かパスの区切りを含むときは `Err` になる。ディレクトリは作らない |
| `home_dir` | ホームディレクトリを特定できなければ `Ok(None)` を返す |
| `current_dir`、`current_exe`、`temp_dir` | 取得できなければ `Err` を返す。代わりの場所は返さない |

`EnvError` はこのモジュールの操作だけが作る。利用者は `kind`、`message`、`key` を読めるが、同じ形のレコードから組み立てられない。`key` には、原因になった変数や `app` の名前が入る。

### 1.1 変更の監査

`set` と `remove` は、変更に成功した後に監査の記録を1件残す。失敗した変更は記録しない。

| 記録する名前 | 値 |
| --- | --- |
| `event.kind` | `env_mutation` |
| `env.operation` | `set` または `remove` |
| `env.key` | 対象の変数名。値は記録しない |
| `env.scope` | `process` |
| `platform.api`、`requested_by` | `std.os.env.set` または `std.os.env.remove` |
| `platform.callsite` | 呼び出したファイル、1から数えた行と列。関数値を通した呼び出しでも、呼び出した位置になる |

ほかの共通の項目は[監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)に従う。

### 1.2 公開 MIR で動かすとき

公開 MIR で使えるのは `get` だけである。

| 対象 | 条件 |
| --- | --- |
| `get` | `environment` の権限が要る。権限がなければ、環境を読まずに `PermissionDenied` を返す |
| 通常のプロファイル | `--env KEY=VALUE` で渡した値を、実際の環境より優先する |
| 決定的なプロファイル | `--env` で渡した値だけを読む |

<a name="2-stdosterminal"></a>

## 2. `std.os.terminal`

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

fn std.os.terminal.is_terminal(stream: StandardStream) -> bool !{runtime}
fn std.os.terminal.size(stream: StandardStream) -> Result<TerminalSize, TerminalError> !{runtime}
fn std.os.terminal.read_secret(prompt: string) -> Result<SecretText, TerminalError> !{io, security}
```

| 操作 | 契約 |
| --- | --- |
| `is_terminal` | 指定した流れが対話端末につながっているときだけ `true` を返す。ファイルやパイプなら `false` になる |
| `size` | 端末の行数と列数を返す。端末でないときや取得できないときは `Err` になり、推測した大きさは返さない |
| `read_secret` | `prompt` を表示し、入力を画面に出さずに1行読む。端末でなければ `Err` になる。成功、失敗、`panic` のどれでも、終わるときに画面の表示を元に戻す。結果の `SecretText` は [`std.crypto`](../crypto-identity/reference.md) の型で、表示しても中身は出ない |

`TerminalError` の `operation` は失敗した操作の名前、`os_code` は OS が返した番号で、番号がなければ `None` になる。

<a name="3-stdosprocess"></a>

## 3. `std.os.process`

```reml
use std.os.process as Process

fn status() -> Result<Option<uint>, ProcessError> !{process, io.blocking} = {
  let command = Process.arg(Process.command(std.path.from_string("/bin/ls")), "-l")
  let child = try Process.spawn(command)
  let status = try Process.wait(child, None)
  Ok(Process.exit_code(status))
}
```

子プロセスの型は `Child` だけである。起動の方法にかかわらず、同じ操作で待ち、止める。

### 3.1 起動するコマンド

```reml
type Command = {
  program: Path,
  args: List<string>,
  cwd: Option<Path>,
  env: Option<Map<string, string>>,
  stdio: Option<StdioOptions>,
  detach: bool,
}

type StdioOptions = {
  stdin: Option<Path>,
  stdout: Option<Path>,
  stderr: Option<Path>,
}

fn std.os.process.command(program: Path) -> Command
fn std.os.process.arg(command: Command, value: string) -> Command
fn std.os.process.args(command: Command, values: Iter<string>) -> Command
fn std.os.process.cwd(command: Command, path: Path) -> Command
fn std.os.process.env(command: Command, key: string, value: string) -> Command
fn std.os.process.stdio(command: Command, options: StdioOptions) -> Command
fn std.os.process.detach(command: Command) -> Command
```

どの操作も渡した `Command` を変えず、指定した項目だけを置き換えた新しい `Command` を返す。

| 操作 | 契約 |
| --- | --- |
| `arg`、`args` | 引数を順に末尾へ足す |
| `env` | 親から受け継ぐ環境に変数を足す。同じ名前は後の指定を使う。名前が空か `=` を含むときは、起動したときに `SpawnFailed` になる |
| `stdio` | 指定した流れをファイルにつなぐ。`None` の流れは親と同じものを使う |
| `detach` | 子を親の端末から切り離す。Unix では新しいセッションで、Windows では親のコンソールを使わない新しいプロセスグループで起動する |

`detach` は標準入出力を変えない。親の端末への出力も止めるときは、`stdio` で3つの流れをファイルにつなぐ。切り離した子も `Child` で待ち、止められる。

空の `program`、NUL を含む文字列、空の環境変数名、OS の形式でないパスは、子を起動する前に `SpawnFailed` で拒否する。

### 3.2 起動と待機

```reml
opaque type Child
opaque type ExitStatus
opaque type ProcessId

enum ProcessErrorKind =
  | SpawnFailed
  | PermissionDenied
  | TimedOut
  | TerminatedBySignal
  | Unsupported

type ProcessError = {
  kind: ProcessErrorKind,
  message: string,
  context: Option<string>,
}

fn std.os.process.spawn(command: Command) -> Result<Child, ProcessError> !{process}
fn std.os.process.try_wait(child: &write Child) -> Result<Option<ExitStatus>, ProcessError> !{process}
fn std.os.process.wait(child: &write Child, deadline: Option<Deadline>) -> Result<ExitStatus, ProcessError> !{process, io.blocking}
fn std.os.process.kill(child: &write Child, signal: Signal) -> Result<(), ProcessError> !{process, signal}
fn std.os.process.terminate(child: &write Child, grace: Duration) -> Result<ExitStatus, ProcessError> !{process}
fn std.os.process.exit_code(status: ExitStatus) -> Option<uint>
fn std.os.process.exit_signal(status: ExitStatus) -> Option<Signal>
```

`Child` は複製できない。変数へ代入したり、関数やブロックの結果として返したりすると、所有権が移る。

| 操作 | 契約 |
| --- | --- |
| `try_wait` | 待たずに確かめる。実行中なら `Ok(None)`、終わっていれば `Ok(Some(status))` を返す |
| `wait` | 終わるまで待つ。`deadline` を過ぎたら `TimedOut` を返す。子は止まらず、同じ `Child` でもう一度待てる |
| `kill` | シグナルを送る。成功は OS が要求を受け取ったことだけを示すので、終了は `wait` で確かめる |
| `terminate` | `grace` の間だけ自然な終了を待ち、過ぎたら強制終了して回収する。`grace` に負の期間は渡せない |

終了状態は、初めて終了を確かめたときに `Child` に保存する。その後の `wait` と `try_wait` は同じ状態を返し、`kill` と `terminate` は `ProcessError` を返す。プロセス番号は回収の後で別のプロセスに使われることがあるため、終わった子へシグナルは送らない。

`kill` に渡せるシグナルは OS で異なる。Windows では `9` が強制終了、`0` が子の生存の確認で、ほかは `Unsupported` になる。

`exit_code` は終了コードで終わったとき、`exit_signal` は Unix でシグナルにより終わったときに値を返す。両方が値を返すことはない。

`Child` を手放しても子は動き続ける。終わった子の回収は、POSIX ではランタイムが引き継ぐ。

`ProcessError` はこのモジュールの操作だけが作る。利用者は各項目を読めるが、同じ形のレコードから組み立てられない。

### 3.3 出力の回収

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

fn std.os.process.output(command: Command, options: OutputOptions) -> Result<ProcessOutput, ProcessError> !{process, io.blocking}
fn std.os.process.spawn_piped(command: Command) -> Result<Child, ProcessError> !{process, memory}
fn std.os.process.wait_output(child: &write Child, deadline: Option<Deadline>) -> Result<ProcessOutput, ProcessError> !{process, io.blocking, memory}
```

| したいこと | 使う操作 |
| --- | --- |
| 起動から出力の回収までを1回で済ませる | `output` |
| 時間切れの後も続きを待つ、途中で止める | `spawn_piped` と `wait_output` |

`output` は、上限を超えたとき、時間切れのとき、子を起動できないときに `ProcessError` を返す。途中までの出力を成功として返さない。

`spawn_piped` は、標準出力と標準エラーをパイプにつないだ子を起動する。標準入力は空になる。`stdio` の指定がある `Command` は、起動する前に失敗する。

`wait_output` は、子が終わり、両方のパイプが閉じるまで待つ。

| 条件 | 結果 |
| --- | --- |
| `deadline` を過ぎた | `TimedOut`。読み取った分は残り、同じ `Child` で続けられる |
| 片方の流れが 1,048,576 バイトを超えた | `SpawnFailed`。子は動き続け、終了状態は `wait` で取得できる |
| `spawn_piped` で起動していない | `Unsupported` |
| 起動時の `process` か `memory` の許可がない | `PermissionDenied`。`spawn_piped` は子を起動しない |

`memory` の許可は、プログラムを起動するときに `--capability memory` で渡す。パイプの処理を署名済みの提供元に任せる方法は [Process の提供元](../../plugins/process/reference.md#31-署名済みネイティブ提供元)に書く。

<a name="34-管理スコープ"></a>

### 3.4 子を手放さないスコープ

```reml
enum ChildScopeError<E> =
  | Start(ProcessError)
  | Body(E, Option<ProcessError>)
  | Wait(ProcessError, Option<ProcessError>)

fn std.os.process.with_child<T, E>(
  command: Command,
  wait_timeout: Duration,
  cleanup_timeout: Duration,
  body: fn(Child) -> Result<T, E>,
) -> Result<T, ChildScopeError<E>> !{process, io.blocking}
```

`with_child` は子を起動し、`body` の間だけ `Child` を貸す。`Child` を `body` の外へ持ち出すコードは、型検査で拒否する。呼び出しの効果には `body` の効果も加わる。

| 結果 | 条件 |
| --- | --- |
| `Ok` | `body` が成功し、`wait_timeout` の間に子の終了を確かめた |
| `Start` | 子を起動できなかった。`body` は呼ばない |
| `Body` | `body` が失敗した。1番目の値は `body` が返した失敗である |
| `Wait` | `body` は成功したが、子の終了を待てなかった。時間切れなら1番目の値が `TimedOut` になる |

`Body` と `Wait` のとき、または `body` の途中で `panic` や取消しが起きたときは、子を止めて `cleanup_timeout` の間に回収する。2番目の値は、回収できれば `None`、できなければその原因になる。期間がゼロでも、終了の確認と停止の要求は行う。回収できなかった子は、POSIX ではランタイムが引き継ぐ。

`panic` や取消しのときは、回収できなかったことを同じ診断に加える。複数の失敗の扱いは[退出の規則](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)に従う。

### 3.5 監査

子を扱う操作は、権限の検査を通った後に監査の記録を残す。

| `event.kind` | 記録する操作 |
| --- | --- |
| `process.spawn` | `spawn`、`spawn_piped` |
| `process.wait` | `wait`、`wait_output`、`terminate` など、終了か待機の失敗を確かめた操作 |
| `process.kill` | `kill` など、停止を要求した操作 |

記録には `process.pid`、`process.command`、`process.exit_status` が入る。シグナルで終わった子の `process.exit_status` は、シグナルの番号に負の符号を付けた値になる。失敗した操作には `process.error_kind` が加わる。

<a name="4-stdossignal"></a>

## 4. `std.os.signal`

```reml
type Signal = int
type SignalSubscription

enum SignalErrorKind = Unsupported | PermissionDenied | TimedOut | InvalidSignal | RuntimeFailure

type SignalError = {
  kind: SignalErrorKind,
  message: string,
}

fn std.os.signal.raise(signal: Signal) -> Result<(), SignalError> !{signal}
fn std.os.signal.send(pid: ProcessId, signal: Signal) -> Result<(), SignalError> !{signal, process}
fn std.os.signal.subscribe(signals: Set<Signal>) -> Result<SignalSubscription, SignalError> !{signal}
fn std.os.signal.termination() -> Result<SignalSubscription, SignalError> !{signal}
fn std.os.signal.receive(subscription: SignalSubscription, cancellation: Cancellation) -> Result<Signal, SignalError> !{signal, io.async}
fn std.os.signal.cancellation(subscription: SignalSubscription) -> Cancellation
fn std.os.signal.restore(subscription: SignalSubscription, signal: Signal) -> Result<(), SignalError> !{signal}
fn std.os.signal.close(subscription: SignalSubscription) -> Result<(), SignalError> !{signal}
```

`Signal` は `int` の別名である。使えない番号は、操作が `InvalidSignal` で拒否する。

| 操作 | 契約 |
| --- | --- |
| `raise` | 今のプロセスへシグナルを送る |
| `send` | 指定したプロセスへシグナルを送る |
| `subscribe` | 指定したシグナルの受け取りを始める。集合が空のときと、受け取れない番号があるときは `InvalidSignal` になる |
| `termination` | 終了を求めるシグナル（`SIGINT` と `SIGTERM`）の受け取りを始める |
| `receive` | 次のシグナルが届くまで待ち、その番号を返す |
| `cancellation` | 購読を閉じると取り消される `Cancellation` を返す |
| `restore` | 指定したシグナルの受け取りをやめる。ほかのシグナルの購読は続く |
| `close` | 購読を終える |

`ProcessId` は数値から作れず、番号を返す公開の操作もまだない。子を止めるときは [`Process.kill`](#3-stdosprocess) を使う。

### シグナルの受信

次の例は、`Ctrl-C` か `SIGTERM` が届くまで待つ。

```reml
use std.os.signal as Signals

fn wait_for_shutdown(live: Cancellation) -> Result<Signal, SignalError> !{signal, io.async} {
  let subscription = try Signals.termination()
  let signal = try Signals.receive(subscription, live)
  let _ = try Signals.close(subscription)
  Ok(signal)
}
```

- 購読している間、そのシグナルの既定の動作（プロセスの終了など）は起きない。
- 購読はプロセス全体に効く。どのスレッドにシグナルが届いても受け取れ、`receive` は別のタスクから呼んでもよい。
- 購読を始めた後に届いたシグナルは、`receive` を呼ぶ前のものも受け取れる。
- `receive` までに同じ番号のシグナルが何度届いても、返すのは1回である。異なる番号は1つずつ、番号の小さい順に返す。
- 同じシグナルを複数の購読で受け取れる。どの購読にも届く。
- 最後の購読がシグナルを手放すと、購読する前の動作に戻る。`close` しなくても、最後の値がなくなると手放す。
- `receive` は、渡した `Cancellation` か、実行中のタスクが取り消されると `TimedOut` で戻る。
- 閉じた後の操作と2回目の `close` は `RuntimeFailure` になる。

`SIGKILL` と `SIGSTOP`、`SIGSEGV` や `SIGABRT` のような異常を表すシグナルは受け取れない。

`SignalError` はこのモジュールの操作だけが作る。

<a name="5-stdosdaemon"></a>

## 5. `std.os.daemon`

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

fn std.os.daemon.daemonize(options: DaemonOptions) -> Result<(), DaemonError> !{process, io, security}
fn std.os.daemon.write_pid_file(path: Path, pid: ProcessId) -> Result<(), DaemonError> !{io, security}
```

| 操作 | 契約 |
| --- | --- |
| `daemonize` | 今のプロセスをデーモンにする処理はまだなく、いつも失敗する。設定が正しければ `Unsupported`、`name` が空白だけなら `InvalidConfig` になる |
| `write_pid_file` | 親のディレクトリを作り、正のプロセス番号を改行付きで書く。Windows では `Unsupported` になる |

端末から切り離した別のプロセスを起動するときは、[`Process.detach`](#31-起動するコマンド) を使う。

`DaemonError` はこのモジュールの操作だけが作る。権限の不足は `PermissionDenied`、ほかの書き込みの失敗は `IoFailure` になる。

<a name="6-stdosmemory"></a>

## 6. `std.os.memory`

`MappedMemory` は割り当てた領域、`SharedMemory` は名前の付いた共有メモリを所有する。どちらも複製できない。

| 操作 | 所有と結果 |
| --- | --- |
| `mmap`、`map_file`、`shared_open`、`map_shared_buffer` | 成功すると新しい所有値を返す |
| `len`、`read`、`shared_read` | 所有値を借りて、長さか内容のコピーを返す |
| `write`、`shared_write`、`remap` | 所有値を書き換えのために借りる。`remap` が失敗しても元の領域を使える |
| `into_mapped`、`into_shared` | 成功すると所有権が移る。失敗すると `Err((owner, error))` で元の所有値を返す |
| `munmap`、`unmap`、`shared_close` | 成功でも失敗でも所有値を消費する。途中で失敗した段階は `MemoryError.stage` に入る |
| `shared_unlink` | 共有メモリの名前を消す |

起動時の `memory` の許可が要る。ファイルを開く操作には `filesystem`、共有メモリを開く操作と名前を消す操作には `process` の許可も要る。保護の種類、再割り当て、失敗の詳しい条件は [Memory の契約](../../plugins/memory/reference.md#6-高レベルユーティリティ)に従う。

再割り当て、所有権の移動、解放は、`memory.remap`、`memory.transfer`、`memory.release` として監査に残る。後始末の失敗は `memory.cleanup` になる。

## 7. 実行できる環境

ネイティブの AOT で使える。MIR で使えるのは [`std.os.env.get`](#12-公開-mir-で動かすとき) だけである。WebAssembly では使えない。

## 8. 以前の名前からの移行

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `std.system.env.*` | `std.os.env.*` |
| `std.platform.system.env.get_env` | `std.os.env.get` |
| `std.platform.system.env.set_env` | `std.os.env.set` |
| `std.platform.system.env.remove_env` | `std.os.env.remove` |
| `std.platform.system.env.get_temp_dir` | `std.os.env.temp_dir` |
| `std.platform.system.env.cache_dir`、`config_dir` | `std.os.env.cache_dir`、`config_dir` |
| `std.system.terminal.*` | `std.os.terminal.*` |
| `std.system.process.*` | `std.os.process.*` |
| `std.platform.system.signal.*`、`daemon.*`、`memory.*` | `std.os.signal.*`、`std.os.daemon.*`、`std.os.memory.*` |

実行プロファイル `profile.system` の操作は `std.os.signal` に移した。パッケージ `reml-profile-system` の依存は要らない。

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `profile.system.signal.subscribe(signals, options)` | `Signal.subscribe(signals)`。`SignalOptions` はなくした |
| `profile.system.signal.receive` が返す `SignalEvent` | シグナルの番号をそのまま返す |
| `std.os.signal.wait(signals, timeout)` | `Signal.subscribe` の後に `Signal.receive` |
| `std.os.signal.from_runtime_info`、`SignalInfo`、`SignalDetail` | なくした |

`std.platform.system.process` と `std.platform.posix.process` は `std.os.process` にまとめた。`ProcessHandle` はなくなり、`Child` を使う。

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `spawn(command, options)` | `spawn(command)`。`SpawnOptions` の代わりに `stdio` と `detach` を使う |
| `spawn_handle(program, args)` | `spawn(args(command(path), List.iter(args)))` |
| `std.platform.posix.process.spawn(program)` | `spawn(command(path))` の後に `wait` |
| `wait(handle, timeout)` | `wait(child, deadline)`。期間から期限を作るときは `std.time.deadline.after` を使う |
| 終了コードを `int` で返す `wait(handle)` | `exit_code(status)` |
| `kill(handle)` | `kill(child, signal)` |
| `wait_with_options(handle, options)`、`collected_output(handle)` | 出力を回収するときは `wait_output(child, deadline)`、終了だけを待つときは `wait` |
| `into_child(handle)`、`from_child(child)` | 不要になった |
| 5項目の `Command` のレコード | `detach` の項目を足す |

以前の名前を書くと、診断が今の名前を示す。
