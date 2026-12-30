# 非同期処理とジェネレータ

非同期値とタスク、およびジェネレータの中断・再開を定めます。実行環境での提供条件は[実行環境の参照資料](../../docs/reference/README.ja.md#実行環境)にあります。

<a name="c61-非同期処理とタスク-async--await--spawn--join"></a>
<a name="非同期処理とタスク-async--await--spawn--join"></a>

## `Future` と `Task` の操作

`spawn { … }`・`await { … }`・`join { … }`・`yield { … }` では通常のブロックを呼び出し側で評価し、最終値に一度だけ操作を行います。途中の処理も遅延させるには `spawn async { … }` と書きます。`async` 本体には外側の [`try` ブロック](failure-and-cleanup.md#try-block)の自動伝播を持ち込みません。`join` が子の結果を包んで返す場合も、一つの伝播点で開くのは一層です。

構文の生成規則は[式](../grammar/grammar.md#4-式)、別のモデルである`Thread`効果との区別は[`Thread` 効果（軽量スレッド / fibers）](#thread_effect_fibers)を参照してください。`spawn`や`join`という語が同じでも、受け渡す型や実行経路を同一視しません。

これらは非同期の計算と、その実行を管理するための言語構文です。

**計算を表す`Future<T>`と、登録された作業を表す`Task<T>`を区別します。** 値を作ること、登録すること、完了を待つことは別の操作です。

| 構文 | 入出力の関係 | 役割 |
| --- | --- | --- |
| `async { expr }` | 本体の結果が`T`なら`Future<T>` | 後で評価する計算を作る。本体を完了まで評価する操作ではない |
| `await future` | `Future<T>`から`T` | 計算の完了を待ち、結果の値を得る |
| `spawn future` | `Future<T>`から`Task<T>` | 計算をスケジューラへ登録する |
| `join task` | `Task<T>`から`Result<T, AsyncError>` | 登録した作業の完了を待ち、結果を一度だけ回収する |

`join task` と `join_task(task)` は同じ回収操作です。子が返した値は `Ok` の中に入り、取消しは `Err` で返ります。子の戻り値が `Result` の場合も、外側の `Result` がタスクの実行結果を表します。回収済みのタスクから再度回収しようとすると `InvalidTaskState` になります。 [std.concurrency.taskのAPI契約](../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)

taskを一度だけ消費する規則、取消し、scope、Stage / Capabilityも同章で確認してください。

次の例は、40と2を計算する2つのFutureを登録し、完了値の和42を返す形を示します。

特定のスレッド数や公平性、実際に同時に進むことまで、この記法だけで保証するわけではありません。ネイティブ LLVM AOT の実行方法と、ハンドラの扱いは[標準ライブラリの起動の説明](../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)にあります。

```reml
fn task_sum() -> Result<int, AsyncError> {
  let t1 = spawn async { 40 }
  let t2 = spawn async { 2 }
  let a = try (join t1)
  let b = try (join t2)
  Ok(a + b)
}

fn main() -> int {
  match task_sum() with
    | Ok(value) -> value
    | Err(_) -> 1
}
```

[async_syntax.reml](../../tests/conformance/documents/spec/1-1-syntax/async_syntax.reml)はこの例に対応します。

`main` も `async fn` で書けます。`async` の本体は `await` か `spawn` するまで動きませんが、`main` が返した `Future` は起動時に待つので、本体は最後まで動きます。得た値の扱いは[モジュールの起動の説明](../source/modules.md)に従います。

```reml
async fn later(value: int) -> int = value

async fn main() -> int {
  let value = await later(3)
  value + 4
}
```

この例は終了コード `7` で終わります。後始末と失敗を含む例は[適合例](cases/README.ja.md)にあります。

> **実行経路。** 公開 MIR と LLVM AOT で非同期構文を実行できます。QBE、Cranelift、MLIR 経路では拒否します。

### 添字で独立した計算を実行する

[標準ライブラリの並列処理](../../libraries/std/concurrency/reference.md#18-添字と区間を使った並列処理)では、各添字の値や区間ごとの集計をコールバックで指定できます。ネイティブ LLVM AOT はコールバックをワーカーで実行し、MIR は逐次に実行します。どちらも、結果の順序と呼び出しから戻るときの後始末について同じ契約に従います。独立した計算を開始する操作は `scheduler` の効果を持ちます。

`Par.reduce_range` は整数範囲を分割して、各区間の始端と排他的な終端をコールバックに渡します。コールバックは、不変の束縛にある `List<int>` を捕捉できます。並列呼び出しが完了するまで、そのリストを読み取り専用で共有します。 [区間篩の実行例](../../docs/examples/parallel/segmented_sieve/main.reml)

### 非同期の効果が生じる時点

Futureの型には、本体を実行するときに必要な効果行が付随します。ソースでは `Future<T>` と書き、型検査は値を運ぶ仮引数や戻り値にも効果行を引き継ぎます。`async fn` に書く効果注釈はFuture本体の効果上限です。呼び出し側では引数や既定式など、その時点で評価される処理の効果を検査します。Futureが外側の値を捕捉して保持するための確保は、構築側の `mem` 効果です。

`@no_alloc` では、捕捉する値がない場合も、処理系がFutureの実行状態を保持するために行う確保を検査します。

`await` と `spawn` は、Futureの潜在効果に `scheduler` を加えて検査します。`join` の待機側は `scheduler` を検査します。対象の本体の効果はタスクを起動した側で検査します。

たとえば `let outer = async { async { 42 } }` では、`await outer` は内側の `Future<int>` を値として返します。得られた Future をさらに `await` すると `42` を受け取ります。内側の効果は、得られた Future を待機または起動するときに検査します。

Futureを引数や戻り値として引き渡す関数は、その効果行をそれぞれの値に引き継ぎます。たとえばI/Oを含むFutureを受け取った関数が `await` する場合、その呼び出しに必要な効果は `io` と `scheduler` です。型検査が潜在効果行を確定できない場合は、閉じた上限を満たすことを証明できない旨を診断します。

<a name="e1-逐次実行ベースと-io-サブ効果"></a>
<a name="逐次実行ベースと-io-サブ効果"></a>

### スケジューラ・I/O サブ効果・属性

MVPは逐次実行を前提とします。並行実行への拡張に備え、`Send` / `Sync` 相当のマーカートレイトを予約します。

非同期I/Oのタグは `io.async` です。Futureの作業を登録したり、その完了を待ったりする言語構文には `scheduler` を使います。

予約したマーカーがあることは、具体的な型を安全にthread間共有できる証明ではありません。

現在の非同期構文やチャネル等の標準APIについても、個別の提供契約と実行条件を確認する必要があります。

`io` のサブ効果は次の5つです。

タグは操作の種類を表し、Futureを作ること、作業を登録すること、完了を待つこと、実行権限を得ることを同一の操作にはしません。

| サブ効果 | 意味 | 親効果 |
| --- | --- | --- |
| `io.async` | ノンブロッキング I/O / イベントループ協調 | `io` |
| `io.blocking` | 同期 I/O など待機を伴う呼び出し | `io` |
| `io.timer` | タイマー/スケジューラ登録 | `io` |
| `io.network.raw` | 特権ネットワーク操作 | `io` |
| `io.filesystem.raw` | 低レベル FS 制御 | `io` |

`io.async ⊆ io` とし、逆方向は成立しません。親の `io` が記録されていることだけから、処理方式を非同期I/Oへ限定することはできません。

言語の効果タグ、Capability ID、descriptor scopeの語彙は[標準ライブラリによる補助タグ](effects.md#b3-標準ライブラリによる補助タグ)とF87で分けて扱います。 実行台帳のF87

たとえば `runtime.async` というCapability IDがあることを理由に、この表の `io.async` を一律に書き換えないでください。

**属性契約。** 次の属性は、サブ効果の禁止と、値の未使用警告に役割を分けます。禁止属性は対象の効果を除去したり、実行を別方式へ変換したりする指示ではありません。

適用対象と検査段階は[属性契約](../compile-time/attributes.md)、呼び出し先を含む禁止効果の検査は[属性が要求する効果契約](effects.md#c-属性アトリビュートによる効果契約宣言)を参照してください。

| 属性 | 効果 |
| --- | --- |
| `@async_free` | `io.async` と `scheduler` を禁止 |
| `@no_blocking` | `io.blocking` を禁止 |
| `@no_timer` | `io.timer` を禁止 |
| `@must_await` | Future/Taskを返す対象callの未使用警告。非tailの直接call等の条件は [discard契約](../compile-time/attributes.md#46-discard契約)に従う |

`@must_await` の警告を、式の自動awaitやtaskの取消し・回収と同一視しません。

明示的な `let _ = expr` 等の意図的破棄も、1.9のdiscard契約に従います。

診断表示には `io (async, timer)` のようなサブ効果併記を許可しますが、表示を変えることと公開effect row・Capability契約を変えることは区別します。

> **実行経路。** 言語構文と標準APIの対応や、各engineの実行範囲は[型付き MIR インタープリタ](../../compiler/execution/reference/execution-modes.md#9-typed-mir-interpreter契約)と実行台帳のF51を参照してください。
>
> 静的受理を、ノンブロッキングI/O・イベントループ・scheduler・全engine/targetの実行証拠にはしません。

<a name="c62-ジェネレータと送出-yield"></a>
<a name="ジェネレータと送出-yield"></a>

## ジェネレータの生成と再開

単項式としての生成規則は[式の文法](../grammar/grammar.md#4-式)、送出できる位置と関数の型は[送出要素型と有効な文脈](#c43-yield-と-generator-型)にあります。

`yield expr`は、ジェネレータの途中から値を1つ送出し、次の再開まで処理を中断する式です。

送出する値の型が`T`であることと、`yield expr`自身の値が`()`であることを区別します。

`yield`を含む関数の戻り値は`Generator<T>`に制約し、複数の`yield`は同じ`T`に整合させます。

次は整数40と2を順に送出する関数の宣言例です。

関数を呼んでジェネレータを作り、反復から要求されるたびに再開します。`numbers` を再開すると最初に40、次に2を送出し、関数本体が完了すると反復は終了します。

```reml
fn numbers() -> Generator<int> {
  yield 40
  yield 2
}
```

[generator_values.reml](../../tests/conformance/documents/spec/1-1-syntax/generator_values.reml)はこの宣言に対応します。

`yield`は送出を行う関数の文脈で使い、非同期関数や効果ハンドラ内などの不正な位置では`effects.handler.invalid_yield_context`となります。

型と文脈の規則は[`yield` と `Generator` 型](#c43-yield-と-generator-型)を参照してください。

> **実装注記（2026-12-02）。** 型検査は、送出要素型から求めた `Generator<T>` と戻り値注釈を照合します。公開MIRとDarwin arm64のLLVM AOTで、生成器を遅延構築し、`std.collections.iter.from_generator` で値を取得できることを確認しました。複数回の送出、`Unit` の送出、入れ子、途中での打ち切りも実行しました。 型と実行の検証記録

<a name="c43-yield-と-generator-型"></a>
<a name="yield-と-generator-型"></a>

### 送出要素型と有効な文脈

送出値・式・関数の型と、送出が許される文脈を説明する。宣言例と再開時の挙動は[ジェネレータと送出](#c62-ジェネレータと送出-yield)、効果・安全性との境界は[効果と Capability](effects.md)を参照する。

`yield expr` では、**送出する値の型**、**yield式自身の型**、**生成器を返す関数の型**を区別する。

| 対象 | 型の規則 |
| --- | --- |
| 送出する `expr` | 送出要素型 `T` を持つ。同じ生成器の複数の送出値は、同じ `T` へ単一化する。 |
| `yield expr` という式 | 型は `()`。送出値そのものを、式の結果として呼出し元へ返すわけではない。 |
| 送出を行う関数 | 戻り値を `Generator<T>` へ制約する。本体の最後の式の型だけを戻り値注釈と比較して、この検査を代用してはならない。 |

先の `numbers` の例では、送出要素型は `int`、各 `yield` 式の型は `()`、関数の戻り値型は `Generator<int>` である。

`yield` は送出を行う関数の文脈で検査する。

内側の関数やラムダの送出を、外側の関数の送出要素型へ混ぜてはならない。

非同期関数や効果ハンドラ内などの不正な送出文脈は `effects.handler.invalid_yield_context` となる。

内側のasyncを含む許可境界は、1.3の効果・安全性の規則とも照合する。

**実装注記（2026-12-02）**。型検査では、送出要素型から `Generator<T>` を求めて戻り値注釈と照合する。内側のラムダの送出はそのラムダの型で検査し、内側の `async` ブロックでの送出は拒否する。

公開MIRとDarwin arm64のLLVM AOTでは、注釈付きの生成器と戻り値注釈を省略したラムダを、`std.collections.iter.from_generator` を経由して再開できる。MIRでは再開時にローカル束縛と残りの計算を復元する。 型と実行の検証記録

[既存の検証入力](../../tests/conformance/documents/spec/1-1-syntax/generator_values.reml)も、宣言例と拒否の記録として保持する。

<a name="e-並行処理非同期化への拡張基盤将来実験機能"></a>
<a name="並行処理非同期化への拡張基盤将来実験機能"></a>

## 並行処理への拡張と提供範囲

現在の構文・標準API・実行方式の参照先を確認してから、[逐次実行ベースと `io` サブ効果](#e1-逐次実行ベースと-io-サブ効果)の効果分類と属性、[実験構文の有効化条件](effects.md#e2-効果宣言とハンドラ-zalgebraic-effects)の実験仕様へ進みます。

本節は、逐次実行を基準とするMVPとの互換性を保ちながら、並行処理・非同期化を段階的に導入する方針を扱います。[逐次実行ベースと `io` サブ効果](#e1-逐次実行ベースと-io-サブ効果)は `io` のサブ効果と属性、[実験構文の有効化条件](effects.md#e2-効果宣言とハンドラ-zalgebraic-effects)は実験的な効果宣言・ハンドラの契約を説明します。

将来案、既に定義された言語構文、標準API、選択したengineでの実行可能性を区別して読んでください。

`async` / `await` / `spawn` / `join` の構文と `Future<T>` / `Task<T>` の関係は [非同期処理とタスク](#c61-非同期処理とタスク-async--await--spawn--join)、taskの所有・取消し・scope・Stageは [std.concurrency §9](../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)が定めます。

言語の `join task` と標準APIの `join_task(task)` は、共通の回収操作を使い、効果は `scheduler` です。

`mir` engineでのasync/awaitの実行範囲は [型付き MIR インタープリタ](../../compiler/execution/reference/execution-modes.md#9-typed-mir-interpreter契約)を参照してください。

<a name="e27-thread-効果軽量スレッド--fibers"></a>
<a name="thread_effect_fibers"></a>

### `Thread` 効果（軽量スレッド / fibers）

設計上の署名表から操作の意味を確認し、ハンドルの提供範囲、権限とスケジューラの条件へ進みます。

`Thread` は、協調スケジューラ上の軽量スレッド（fiber）を、ハンドラで扱うための効果です。

OSスレッドの効果タグ `thread` とは区別し、効果タグは `fiber`、StageはExperimental、realmは `runtime.fiber` とします。

次は、操作集合と入出力型を示す**設計上の署名表**です。

`spawn:` 等の表記は、[効果宣言と Capability 連携](effects.md#e21-効果宣言と-capability-連携)の `operation` 宣言を省いた疑似表記であり、このまま入力するRemlプログラムではありません。

```text
@effect_stage("experimental")
@effect_realm("runtime.fiber")
effect Thread : fiber {
  spawn: fn(thunk: fn() -> T) -> Fiber<T>
  yield: fn() -> Unit
  join: fn(fiber: Fiber<T>) -> T
}
```

| 操作 | 役割 |
| --- | --- |
| `spawn` | 計算を受け取り、その結果型に対応する `Fiber<T>` を返す |
| `yield` | 協調スケジューラへ実行権を譲る |
| `join` | fiberの完了を待ち、その結果を得る |

`Fiber<T>` は内部表現を公開しないハンドル（opaque）です。効果モデルとスケジューラの責務は [std.concurrency §13](../../libraries/std/concurrency/reference.md#13-stdconcurrencytask-fiber--thread-効果)で確認します。

同章の通常利用面である `Task<T>`、`std.concurrency.task` のAPIや、言語の `spawn` / `join` 式とは別に読み、この署名表だけから別名関係を導きません。

個別の操作は `perform Thread::spawn(...)`、`perform Thread::yield(())`、`perform Thread::join(...)` と表します。従来の `Thread.spawn/yield/join` の `/` は候補操作の列挙であり、一つの式ではありません。

具体的な署名の `T` の束縛、`Fiber<T>` の提供境界、未joinのfiberの回収・drop契約は実行台帳F99で照合を継続します。

`Fiber<T>` を利用者側で仮定義すれば、このruntime契約が満たされるという意味ではありません。

`runtime.fiber` が未登録の環境では `effects.contract.stage_mismatch` を報告します。非local効果としての要求ID・Stage・grantは[Stage と Capability の整合](effects.md#e24-stage-と-capability-の整合)に従います。

Registryの登録、明示grant、およびスケジューラがその操作を実行できることは、それぞれ確認します。

> **提供範囲。** `runtime.fiber` の登録は対象環境の TLS 対応に依存します。`Fiber<T>`、操作の実行、未回収の作業の扱いは F99 を参照してください。 実行台帳

<a name="e28-io-効果io-仮想化ドラフト"></a>

### `Io` 効果（I/O 仮想化ドラフト）

計画APIの型と操作を起点に、既存APIとの対応、実I/O前の検証、残余効果と提供範囲を確認します。

本項は、既存の `std.io` の振る舞いを保ち、I/O処理をハンドラで差し替えるためのドラフトです。BetaのStageと `runtime.io` のrealmを明示した効果 `Io` を捕捉単位とし、効果タグは `io` とします。

`Io` は[コードスタイルガイド](../../docs/reference/project/code-style-guide.md)のPascalCase略語規則に従う**効果名**です。

操作の署名と検証済みの実行範囲は [std.io §3.1](../../libraries/std/io/reference.md#31-効果ハンドラ正準-api計画-api)に記載します。`IoOpenMode`、`IoHandle`、`IoLogEvent` の定義は [同章§3.2](../../libraries/std/io/reference.md#32-基本型)に従います。

| 操作 | ドラフトでの役割 |
| --- | --- |
| `open` / `read` / `write` / `flush` / `close` | 高位APIを正規化する最小の操作集合 |
| `log` | 監査・診断統合との互換点 |

`IoHandle` はruntimeが管理するopaqueハンドルであり、OSのfdやhandleを利用者へ直接公開しません。

**既定の処理と検証。** 既定の提供元はパスと操作のCapability・Stageを検査してから実I/Oを実行します。ルートを指定する呼び出し側の字句検査と、既存APIとの対応は [std.io §3.1](../../libraries/std/io/reference.md#31-効果ハンドラ正準-api計画-api) と [§3.3](../../libraries/std/io/reference.md#33-既存-api-との対応) を参照してください。

realmの `runtime.io` と、個別操作の `io.fs.read` / `io.fs.write` / `audit.emit` 等の要求IDの関係はF34・F87で照合し、realm名を書くだけで個別権限を取得できるとはみなしません。 実行台帳のF34・F87

**残余効果と提供範囲。** 捕捉されない標準 `Io` のファイル操作には `io`、`io.blocking`、`security`、`audit` が残ります。捕捉されない `Io.log` の効果は `audit` です。全操作を定義したハンドラが対象式の `perform` を捕捉した場合、その操作の効果を除き、操作節や戻り節で行う処理の効果を残します。`@pure` はこの残余効果を基準に判定します。

標準の `perform Io.*` と既定の提供元の接続状況は、N78の実装・検証記録で追跡します。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
