# `std.cli`

> 目的: コマンドライン引数を、型の付いた値に変換する。

`std.cli` は値だけを扱い、プロセスの引数を自分では読まない。引数列は呼び出し側が渡す。プログラムに渡された引数は `argv()` で取得する。環境変数と端末の状態は [`std.os`](../os/reference.md)、子プロセスは [診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md)、端末への出力は [`std.io`](../io/reference.md) を使う。

```reml
use std.cli as Cli
use base.builtin.list as List

fn main() -> int !{process} {
  let command = Cli.command("tool", "ファイルを調べる", Cli.flag("verbose", "詳しく表示する"))
  match Cli.parse(command, argv()) with
  | Ok(verbose) -> if verbose then 1 else 0
  | Err(_) -> 2
}
```

デコーダは、引数から読み取る値の型を決める。`command` にデコーダを渡し、`parse` の `Ok` から型付きの値を取り出す。

## 1. 型

```reml
opaque type ArgDecoder<T>
opaque type CliCommand<T>
type alias ValueDecoder<T> = (string) -> Result<T, CliError>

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

| 型 | 役割と所有 |
| --- | --- |
| `ArgDecoder<T>`、`CliCommand<T>` | 変更できない共有の値。構築時に渡した文字列、クロージャ、入れ子のコマンドを保持し、最後の所有者がなくなったときに解放する |
| `ValueDecoder<T>` | 文字列1つを値に変換する関数。失敗は `Err(CliError)` で返す |
| `CliError` | 解析の失敗。`kind` で分岐し、`message` と `hint` を表示に使う。入力の引数列を破棄した後も使える |

## 2. 操作

```reml
fn std.cli.flag(name: string, help: string) -> ArgDecoder<bool>
fn std.cli.option<T>(name: string, help: string, value: ValueDecoder<T>) -> ArgDecoder<Option<T>>
fn std.cli.positional<T>(name: string, help: string, value: ValueDecoder<T>) -> ArgDecoder<T>
fn std.cli.subcommand<T>(name: string, command: CliCommand<T>) -> ArgDecoder<T>
fn std.cli.subcommands<T>(commands: List<CliCommand<T>>) -> ArgDecoder<T>
fn std.cli.zip<T, U>(left: ArgDecoder<T>, right: ArgDecoder<U>) -> ArgDecoder<(T, U)>
fn std.cli.map<T, U>(decoder: ArgDecoder<T>, transform: (T) -> U) -> ArgDecoder<U>
fn std.cli.command<T>(name: string, about: string, decoder: ArgDecoder<T>) -> CliCommand<T>
fn std.cli.parse<T>(command: CliCommand<T>, args: List<string>) -> Result<T, CliError>
fn std.cli.render_help<T>(command: CliCommand<T>, width: uint) -> string
```

どの操作も効果を持たない。

| 操作 | 契約 |
| --- | --- |
| `option` | 対応する引数がなければ `None` になる。値がある場合だけ `value` を1回呼ぶ |
| `positional` | 引数がなければ `MissingArgument` を返す。`value` が失敗した場合は、`value` が返した `CliError` をそのまま返す |
| `subcommand` | 先頭の引数を名前と照合し、残りの引数を入れ子のコマンドに渡す |
| `subcommands` | 先頭の引数に一致するコマンドを名前で選び、残りの引数を渡す。結果の型が違うコマンドは、`map` で共通の型に変換してから並べる |
| `zip` | 2つのデコーダの結果を、左、右の順の組にする。フラグとオプションは名前で、位置引数はデコーダに現れる順で割り当てる。名前付きの引数があるとき、`--` より後は位置引数になる |
| `map` | デコーダが成功した場合だけ、`transform` を1回呼ぶ。引数列の照合はデコーダを呼ぶ前に済ませ、値の変換は左から右へ行う |
| `parse` | 未知のフラグや引数の不足は、中断せずに `Err` で返す |
| `render_help` | コマンドの構成だけからヘルプを作る。同じ入力からは同じ文字列ができる。`width` が0のときは1として扱い、端末の幅は読まない |

[フラグと位置引数の例](../../../tests/examples/practical/std_system_flags/parse_flags/basic_ok.reml) · [サブコマンドの例](../../../tests/examples/practical/std_system_flags/validate/basic_ok.reml)

## 3. 実行できる環境

公開 MIR とネイティブ AOT で、すべての操作を使える。WebAssembly では使えない。

## 4. `std.system.cli` からの移行

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `use std.system.cli as Cli` | `use std.cli as Cli` |
| `Cli.parse(command)` | `Cli.parse(command, argv())` |
| `Cli.dispatch(command, run)` | `Cli.parse(command, argv())` の結果を `match` で分け、`Ok` で `run` を呼ぶ |
| 型 `ExitCode` | `int` |

`dispatch` と引数列の省略は、呼び出しの見た目からは分からない形でプロセスの引数を読んでいた。`std.cli` を値だけの層に置くために外した。
