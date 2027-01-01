# `std.system`

> 正準名: `std.system.env`, `std.system.process`, `std.system.terminal`
>
> 目的: 環境変数、子プロセス、端末を扱う API を定める。

権限の検査、監査の記録、ランタイムとの接続は処理系の内部にあり、プログラムからは操作の失敗として見える。その条件は[診断・監査・能力の内部契約](../../../runtime/reference/diagnostics-audit-capabilities.md)に書く。診断の値は [`std.errors`](../errors/reference.md)、構造化ログは [`std.observability`](../observability/reference.md) を使う。設定ファイルは [`std.encode`](../encode/reference.md) で自分の型に読む。

## 1. 位置付け

| モジュール | 扱うもの |
| --- | --- |
| `std.system.env` | 環境変数と、作業用などの場所 |
| `std.system.process` | 子プロセスの起動、待機、終了 |
| `std.system.terminal` | 端末かどうか、大きさ、秘密の入力 |

コマンドライン引数の解析は [`std.cli`](../cli/reference.md)、OS に固有の操作は [`std.platform`](../platform/reference.md) にある。

## 33. 環境照会とプロセス

環境変数は `std.system.env.get` で参照する。コマンドライン引数は `argv()` で取得し、[`std.cli`](../cli/reference.md) で解析する。

```reml
fn argv() -> List<string> !{process}
```

`argv()` は、プログラムの名前を除いた引数を呼ぶたびに新しい列で返す。UTF-8 にできない部分は置換文字になる。`use` は要らない。

### 33.2 `std.system.env` 正準公開面

次は、環境照会と `process.arg` の契約を示す宣言断片である。

```reml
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
| `Path`・`Command`・`EnvError` | それぞれ既存 [std.path](../path/reference.md) / [std.platform](../platform/reference.md)の正準 type identity を共有し、`std.system` 固有の同形別型を作らない。`Path` spelling は現 compiler の `Path` / `PathBuf` 正準 identity へ正規化する |

**環境照会と process builder**

| 操作 | 返却値と失敗の扱い |
| --- | --- |
| `std.system.env.get` | キーを借用し、成功時の `Some` に ambient 環境から複製した独立 owned `string` を格納する。未定義は `Ok(None)`、権限拒否・符号化失敗・platform I/O 失敗は対応する `EnvError` を持つ owned `Err` とする |
| `cache_dir`・`config_dir` | 空、NUL、target の path separator を含む `app` を OS 照会前に拒否する。成功時は app 固有 directory を表す独立 owned `Path` を返す |
| `home_dir` | 有効な home directory を特定できない場合は `Ok(None)`、値がある場合は独立 owned `Path` を返す |
| `current_dir`・`current_exe`・`temp_dir` | 取得・符号化・platform 失敗を `EnvError` へ保存し、架空の既定 path へ置換しない |

`temp_dir` の旧草案の `Path` 返却は platform 章の失敗契約と衝突するため、正準署名を `Result<Path, EnvError>` へ補正する。

`std.system.process.arg` は、入力 `Command` を呼出し中だけ借用する。既存の program、args、cwd、env を保持した新しい immutable `Command` owner を返す。入力 command は呼出し後も利用でき、返却 command の drop は入力 owner へ影響しない。

`std.system.env` はモジュールを指定して利用する。型と所有権、文字列とパスの扱いは F14・F86・F384・F396 に対応する。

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

### 33.3 `std.platform.system` との役割分担

引数は [`std.cli`](../cli/reference.md) で解析し、環境変数は `std.system.env.get` で取得する。未設定と取得の失敗は別に扱う。環境変数の変更や OS に固有の情報には [`std.platform.system`](../platform/reference.md) を使う。

<a name="35-公開mir-flagsconfigenvironment-slice"></a>

### 33.4 公開 MIR の環境照会

環境参照は、要求する capability と実行 profile ごとの読み取り元を分けて確認する。

| 対象・profile | 条件・優先順位 |
| --- | --- |
| `std.system.env.get` | `environment` capability を要求する。権限がなければ環境を参照せず `Err` の `PermissionDenied` を返す |
| normal profile | `--env KEY=VALUE` を ambient 環境より優先する |
| deterministic profile | 明示 map だけを読む |

環境参照には、呼び出し元の `runtime` 効果と実行時の `environment` 権限が必要になる。

失敗 carrier と操作 identity、profile の入力・権限検査と環境参照、診断・監査への接続は F19・F131・F286・F384・F396・F398 で照合する。ここに列挙した契約を、全 engine・全 target の実行確認へ広げない。
