# 非同期処理とジェネレータ

並行に進むタスクと、ジェネレータの中断・再開を定めます。実行環境での提供条件は[実行環境の参照資料](../../docs/reference/README.ja.md#実行環境)にあります。

<a name="c61-非同期処理とタスク-async--await--spawn--join"></a>
<a name="非同期処理とタスク-async--await--spawn--join"></a>

## 並行処理：`scope`・`spawn`・`join`・`race`

Reml には、待つ関数を区別する構文がありません。時間待ちや通信を行う関数も、普通の関数として呼び、結果を直接受け取ります。同時に進めたい計算は `spawn` でタスクにします。タスクは必ずどれかの `scope` に属し、その `scope` より長く生きません。

構文の生成規則は[式](../grammar/grammar.md#4-式)、別のモデルである`Thread`効果との区別は[`Thread` 効果（軽量スレッド / fibers）](#thread_effect_fibers)を参照してください。

| 構文 | 型 | 役割 |
| --- | --- | --- |
| `scope { … }` | ブロックの値の型 | 中で起動したタスクがすべて終わるまで完了しない |
| `scope 名前 { … }` | 同上 | 本体の中で、名前を `TaskScope` として使える |
| `scope do 式`、`scope 名前 do 式` | 式の型 | 本体が1つの式のときの書き方。`scope { 式 }` と同じ |
| `spawn 式` | `Task<T>` | 式全体を新しいタスクで評価する。`T` は式の型 |
| `try spawn 式` | `Task<T>` | 式の型は `Result<T, E>`。`Err` になったら、関数の失敗としてすぐに返す |
| `join タスク` | `T` | タスクの完了を待ち、値を一度だけ取り出す |
| `race { \| 式 -> 式 … }`、`race with \| 式 -> 式 …` | 枝の結果の型 | 枝を同時に始め、最初に終わったものを選ぶ |

`scope` と `race` は文脈によるキーワードです。表の形で書いたとき以外は、普通の名前として使えます。[キーワードになる位置](../source/source-text.md#a3-識別子とキーワード)

次の例は、2つの計算を同時に進め、値の和 42 を返します。

```reml
fn task_sum() -> int {
  scope {
    let a = spawn 40
    let b = spawn { 1 + 1 }
    (join a) + (join b)
  }
}

fn main() -> int = task_sum()
```

[async_syntax.reml](../../tests/conformance/documents/spec/1-1-syntax/async_syntax.reml)はこの例に対応します。

特定のスレッド数や公平性、実際に同時に進むことまで、この記法だけで保証するわけではありません。ネイティブ LLVM AOT の実行方法は[標準ライブラリの説明](../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)にあります。

> **実行経路。** 公開 MIR と LLVM AOT で実行できます。QBE、Cranelift、MLIR 経路では拒否します。

### 波括弧を使わない書き方

`scope` の本体が1つの式なら `scope do 式` と書けます。`race` は、`match … with` と同じように `with` の後に枝を並べられます。どちらも波括弧の形と意味は同じです。

```reml
fn double(n: int) -> int = n * 2

fn both() -> int =
  scope do match (spawn double(10), spawn double(11)) with
  | (a, b) -> (join a) + (join b)

fn first() -> int = race with | double(21) | double(21)

fn main() -> int = if both() == first() then 42 else 0
```

[braceless-ok.reml](cases/core/async/braceless-ok.reml)はこの例に対応し、42を返します。

`scope` で複数の計算を起動するときは、波括弧の中で `let` を並べるのが基本です。`scope do (join (spawn f())) + (join (spawn g()))` は、`f` の完了を待ってから `g` を起動するので、同時には進みません。

`race with` の枝がどこで終わるか、`match` や別の `race` の枝の中にどう書くかは、[式の文法](../grammar/grammar.md#4-式)に従います。

### `scope` の終わり方

`scope` の値はブロックの末尾の値で、`Result` には包みません。どの終わり方でも、残っているタスクの後始末を待ってから先へ進みます。

| 本体の終わり方 | 残っているタスク |
| --- | --- |
| 末尾まで評価した | 完了を待つ |
| `return`、`break`、`continue`、`try` で外へ出た | 取り消して、後始末の完了を待つ |
| `panic` した、外側から取り消された、効果のハンドラが再開せずに終えた | 同上 |
| 子が `panic` した、または `try spawn` の子が `Err` で終わった | 残りを取り消し、後始末を待ってから、同じ失敗を `scope` の外へ伝える |

本体の `defer` は、タスクの後始末が終わった後に実行します。タスクが使っている資源を、先に閉じることはありません。

子の失敗が伝わると、親は次に待つ場所（`join`、時間待ち、入出力、`scope` の末尾）で本体を打ち切ります。計算の途中では抜けません。複数のタスクが失敗したときは、最初に観測した失敗を伝えます。本体自身の `panic` と、`scope` を実行しているタスクへの取消しは、子の失敗より優先します。

後始末の処理は、外側の失敗や取消しで打ち切りません。後始末の中で始めた `scope` は、その中の子の失敗だけで打ち切ります。

### `spawn` と `join`

`spawn f(g())` では `g()` もタスクの中で評価します。先に評価するときは、`let` で値を束縛してから渡します。`spawn` と `join` の結び付きは他の単項演算子と同じで、`spawn f() + 1` は `(spawn f()) + 1` です。計算全体を起動するときは `spawn (f() + 1)` か `spawn { … }` と書きます。

外側の変数は、起動した時点の値を捕捉します。`var` を捕捉した後の代入は、タスクから見えません。タスクの中から外側の `var` へは代入できません。借用は捕捉できません（`ownership.storage.borrow_escape`）。

式の中の `return` と `try` は、外側の関数ではなくタスクの値になります。`spawn { let x = try f(); Ok(x) }` の型は `Task<Result<T, E>>` です。外側の [`try` ブロック](failure-and-cleanup.md#try-block)の自動伝播も持ち込みません。

`spawn` は、同じ関数またはラムダにある `scope` か `race` の中に書きます。ほかの場所では `language.spawn.outside_scope` です。次の場所は、外側に `scope` があっても中とは数えません。

- ラムダの本体と、ハンドラの操作の本体。別の関数だからです。
- `defer`。タスクの終わりを待った後に動くので、起動したタスクを待つ人がいません。
- `race` の枝の `->` の右側。その `race` が終わった後に動くからです。ただし、さらに外側に `scope` があれば、その中と数えます。

`join t` は、タスクの完了を待って値を取り出します。`Task<T>` は一度だけ `join` できます。値が `Result` なら、`Err` も普通の値として受け取ります。タスクを個別に取り消したときの結果は、標準ライブラリの `Task.result(t)` で `Result<T, AsyncError>` として受けます。取り消したタスクを `join` すると `panic` します。

### `Task` を持ち出せない範囲

`Task<T>` と `TaskScope` は、起動した `scope` の外へ出せません。次の場合は `language.task.escapes_scope` です。レコードや直和型の中に入っていても同じです。

- `scope` の値、外側の変数への代入、`return`、外側のループへの `break`、`try` が返す `Err` の型に含まれる。
- ラムダが捕捉する。捕捉したことは関数の型に現れないからです。タスクの中へ渡すときは `spawn` の式で使います。
- 外側で作った `Buffer` や関数など、後から `Task` を受け取れる値を、`scope` の中で使う。
- 効果の操作へ渡す値、`yield` する値、モジュールの変数の型に含まれる。

関数と、`Iter` のような遅延する値も、`scope` の外へ出せません。`Task` を隠して持てるからです。この場合は `language.task.may_escape_scope` です。関数は `scope` の外で作り、遅延する列は中で `List` などに集めます。

### `try spawn`

`try spawn 式` は、式の型が `Result<T, E>` のとき `Task<T>` を返します。タスクが `Err(e)` で終わると、`scope` は残りのタスクを取り消し、後始末の完了を待ってから、`e` を今の関数の `Err` として返します。`E` の変換は、ほかの `try` と同じ規則に従います。式の型が `Option` など `Result` 以外のときは `language.spawn.try_requires_result` です。

失敗を受け取る `scope` は、同じ関数、ラムダ、またはタスクの中に要ります。`spawn` の式の中で `try spawn` を使うときは、その中に `scope` を書きます。ないときは `language.spawn.try_outside_scope` です。

`try { … }` の自動伝播は `spawn` に加えません。早い失敗にするときは `try spawn` と明記します。

### `race`

```reml
fn first(values: List<int>) -> int {
  race {
    | let n = slow_sum(values) -> n
    | quick_sum(values)
  }
}
```

`race` は、すべての枝の式を同時に始め、最初に終わった枝を選びます。残りの枝を取り消し、後始末の完了を待ってから、選んだ枝の `->` の右側を評価します。同時に終わったときは、先に書いた枝を選びます。`-> 式` を省いた枝の値は、起動した式の値です。

すべての枝の結果は同じ型でなければなりません。枝の値が `Err` でも、最初に終わればその枝を選びます。選んだ値は、残りの後始末に時間がかかっても失われません。どれかの枝が `panic` すると、残りを取り消して同じ `panic` を伝えます。

枝の式は、それぞれが1つの `scope` の中にあるものとして扱います。枝の式の中の `return`、`break`、`try` は、外側の関数へは抜けません。`->` の右側では、普通の式と同じように使えます。`Task` を枝の値にはできません。

枝の数が実行時に決まる場合や、最初の成功を待つ場合は、標準ライブラリの `Task.race` と `Task.first_ok` を使います。

枝の中で括弧の外にある `|` は、いつも次の枝の始まりです。枝の式に `|` 演算子を使うときは、括弧で囲みます。`match` は `match 値 { | … }` のように書くか、全体を丸括弧で囲みます。

### ハンドラとの関係

`spawn` と `race` の中の計算は、外側の利用者定義のハンドラを引き継ぎません。別のタスクから、起動した側の計算は再開できないからです。処理されない操作が残る場合は `language.task.unhandled_effect` で拒否します。操作を使う計算は、タスクの中を `handle` で囲みます。

この検査は、同じモジュールの関数の呼び出しをたどります。取り込んだ関数や、関数の値が操作を行う場合は検査できず、実行時に `effects.handler.invalid_resume` などで失敗します。

### 添字で独立した計算を実行する

[標準ライブラリの並列処理](../../libraries/std/concurrency/reference.md#18-添字と区間を使った並列処理)では、各添字の値や区間ごとの集計をコールバックで指定できます。ネイティブ LLVM AOT はコールバックをワーカーで実行し、MIR は逐次に実行します。どちらも、結果の順序と呼び出しから戻るときの後始末について同じ契約に従います。独立した計算を開始する操作は `scheduler` の効果を持ちます。

`Par.reduce_range` は整数範囲を分割して、各区間の始端と排他的な終端をコールバックに渡します。コールバックは、不変の束縛にある `List<int>` を捕捉できます。並列呼び出しが完了するまで、そのリストを読み取り専用で共有します。 [区間篩の実行例](../../docs/examples/parallel/segmented_sieve/main.reml)

### 効果

`scope`、`spawn`、`join`、`race` は `scheduler` の効果を持ちます。起動した計算の効果は、起動した側の関数の効果に加えます。待つ関数は `io.async` や `io.timer` を持つので、待つかどうかは型と診断で分かります。

`@no_alloc` では、処理系がタスクの状態を保持するために行う確保を検査します。

<a name="e1-逐次実行ベースと-io-サブ効果"></a>
<a name="逐次実行ベースと-io-サブ効果"></a>

### スケジューラ・I/O サブ効果・属性

MVPは逐次実行を前提とします。並行実行への拡張に備え、`Send` / `Sync` 相当のマーカートレイトを予約します。

非同期I/Oのタグは `io.async` です。タスクを起動したり、その完了を待ったりする言語構文には `scheduler` を使います。

予約したマーカーがあることは、具体的な型を安全にthread間共有できる証明ではありません。

現在の構文やチャネル等の標準APIについても、個別の提供契約と実行条件を確認する必要があります。

`io` のサブ効果は次の5つです。

タグは操作の種類を表し、作業を登録すること、完了を待つこと、実行権限を得ることを同一の操作にはしません。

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

**属性契約。** 次の属性は、サブ効果を禁止します。対象の効果を除去したり、実行を別方式へ変換したりする指示ではありません。

適用対象と検査段階は[属性契約](../compile-time/attributes.md)、呼び出し先を含む禁止効果の検査は[属性が要求する効果契約](effects.md#c-属性アトリビュートによる効果契約宣言)を参照してください。

| 属性 | 効果 |
| --- | --- |
| `@async_free` | `io.async` と `scheduler` を禁止 |
| `@no_blocking` | `io.blocking` を禁止 |
| `@no_timer` | `io.timer` を禁止 |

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

関数を呼んでジェネレータを作り、反復から要求されるたびに再開します。`numbers` を再開すると最初に40、次に2を送出し、関数本体が完了すると反復は終了します。最後の式の値は送出せず、捨てます。

```reml
fn numbers() -> Generator<int> {
  yield 40
  yield 2
}
```

[generator_values.reml](../../tests/conformance/documents/spec/1-1-syntax/generator_values.reml)はこの宣言に対応します。

`yield`は送出を行う関数の文脈で使い、`spawn` と `race` の枝の中や、効果ハンドラ内などの不正な位置では`effects.handler.invalid_yield_context`となります。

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

`spawn` と `race` の枝の中や、効果ハンドラ内などの不正な送出文脈は `effects.handler.invalid_yield_context` となる。

**実装注記（2026-12-02）**。型検査では、送出要素型から `Generator<T>` を求めて戻り値注釈と照合する。内側のラムダの送出はそのラムダの型で検査し、`spawn` の中での送出は拒否する。

公開MIRとDarwin arm64のLLVM AOTでは、注釈付きの生成器と戻り値注釈を省略したラムダを、`std.collections.iter.from_generator` を経由して再開できる。MIRでは再開時にローカル束縛と残りの計算を復元する。 型と実行の検証記録

[既存の検証入力](../../tests/conformance/documents/spec/1-1-syntax/generator_values.reml)も、宣言例と拒否の記録として保持する。

<a name="e-並行処理非同期化への拡張基盤将来実験機能"></a>
<a name="並行処理非同期化への拡張基盤将来実験機能"></a>

## 並行処理への拡張と提供範囲

現在の構文・標準API・実行方式の参照先を確認してから、[逐次実行ベースと `io` サブ効果](#e1-逐次実行ベースと-io-サブ効果)の効果分類と属性、[実験構文の有効化条件](effects.md#e2-効果宣言とハンドラ-zalgebraic-effects)の実験仕様へ進みます。

[逐次実行ベースと `io` サブ効果](#e1-逐次実行ベースと-io-サブ効果)は `io` のサブ効果と属性、[実験構文の有効化条件](effects.md#e2-効果宣言とハンドラ-zalgebraic-effects)は実験的な効果宣言・ハンドラの契約を説明します。

将来案、既に定義された言語構文、標準API、選択したengineでの実行可能性を区別して読んでください。

`scope` / `spawn` / `join` / `race` の構文と `Task<T>` の規則は [並行処理](#c61-非同期処理とタスク-async--await--spawn--join)、taskの所有・取消し・scope・Stageは [std.concurrency §9](../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)が定めます。

`mir` engineでの実行範囲は [型付き MIR インタープリタ](../../compiler/execution/reference/execution-modes.md#9-typed-mir-interpreter契約)を参照してください。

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
