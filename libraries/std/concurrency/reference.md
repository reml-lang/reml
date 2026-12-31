# `std.concurrency`

> 正準名: `std.concurrency`, `std.concurrency.task`, `std.concurrency.stream`, `std.concurrency.actor`, `std.concurrency.sync`, `std.concurrency.atomic`, `std.concurrency.channel`, `std.concurrency.plan`, `std.concurrency.resource`
>
> 目的: `std.concurrency` として、task / stream / actor / sync の通常利用面を整理し、runtime・diagnostics・audit・parse との境界を定義する。

本章は、非同期タスク（task）の実行、ストリーム（stream）への要素供給、アクター（actor）の通信、同期操作（sync）の契約をまとめる。まず[§1の責務分担](#1-位置付け)で関連する正本を確認し、[§2](#2-本章の読み方)から必要な領域へ進む。実行基盤の実体と、利用者が扱う型・操作の契約は分けて読む。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.concurrency`, `std.concurrency.task`, `std.concurrency.stream`, `std.concurrency.actor`, `std.concurrency.sync`, `std.concurrency.atomic`, `std.concurrency.channel`, `std.concurrency.plan`, `std.concurrency.resource` |
| 効果タグ | `effect {io.async}`, `effect {runtime}`, `effect {audit}` |
| 契約参照モジュール | `std.errors.result`, `std.errors.diagnostic`, `std.system.runtime`, `std.system.diagnostics`, `std.system.audit`, `std.time` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.system`](../system/reference.md), [`std.parse`](../parse/reference.md), [`std.collections`](../collections/reference.md) |

「正式仕様」は文書の成熟度を示す。個別APIの公開条件や実装状況、engine / targetごとの提供・検証範囲は、各節と対応記録で確認する。

正準名の一覧は、扱う系列の見取り図である。個々の型・操作の完全な名前、公開条件、互換表記は各節で確認する。

上の3効果タグは、本章で扱う操作の分類である。個別APIが必要とする効果は、その署名と利用条件で確認する。3タグをすべての呼出しへ一律に要求するものではない。効果、要求するcapabilityと付与された権限（grant）、Stage、実行環境での提供状況は、それぞれの条件を確認する（[効果と安全性](../../../spec/control/effects.md)）。

契約参照モジュールは、型・失敗・診断・実行条件の定義を読み合わせる先である。利用者がimportする名前や、実装のlink依存を列挙したものではない（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章は `std.concurrency` の正本章である。`std.concurrency` は、タスクとそのscope、取消し（cancellation）、タイムアウト（timeout）、再試行（retry）、アクターとメールボックス、非同期ストリームを扱う利用者向け系列である。

本章の操作を支える制度や、他の正本が定める意味は、次のように読み分ける。

| 確認すること | 本章との分担 | 定義・参照先 |
| --- | --- | --- |
| capability registry、Stage検証、セキュリティ検査（security gate）、bridgeの注入 | 実行条件と実行環境への接続は `std.system.runtime` を参照する | [std.system](../system/reference.md) |
| 診断値の意味（diagnosticsの意味論） | 診断値の意味は `std.errors.diagnostic` を参照する | [std.errors](../errors/reference.md) |
| 診断の提示・送出（report / sink / transport） | 提示・送出の契約は `std.system.diagnostics` を参照する | [std.system](../system/reference.md) |
| audit eventとmetadataの命名規則 | `std.system.audit` を参照する | [std.system](../system/reference.md) |
| executor / scheduler / fiberの実装実体 | 公開利用面に置かず、internal 系列へ委ねる | [internal](../internal.md#7-internalasync) |

最後の行は、実行基盤の実装実体を指す。利用者が扱う `Task`、`Fiber`などのハンドルや効果の契約は、本章の[§9](#9-stdconcurrencytask-task--taskscope-契約)・[§13](#13-stdconcurrencytask-fiber--thread-効果)などで確認する。実装をinternalへ委ねても、利用者が観測する公開型・操作の意味は本章で確認する。

上の責務分担や系列名だけから、同名の全項目の公開・提供状況は判断しない。正準名・互換表記、公開/内部境界、効果・権限、型・失敗とengine / targetの対応は実行台帳F403・F418で照合する。

## 2. 本章の読み方

共通の実行条件と必要な型を確認してから、関心のある操作へ進む。現在の節構成は次のとおりである。

| 確認したいこと | 読む場所 |
| --- | --- |
| atomic、bounded channel、streamへの接続、同期操作 | [§4.1](#41-stdconcurrencyatomic--stdconcurrencychannel-の最小実行面)・[§4.2](#42-非blocking-channelとchannel-backed-stream)・[§4.3](#43-stream-pullpipeと同期owner) |
| 有限範囲の進行性の検証とruntime観測 | [検証profile](#検証profile) |
| 旧系列からの移行と他章への委譲 | [§5](#5-互換注記) |
| `AsyncStream`の位置付けと`std.collections.iter`との接続 | [§6](#6-stdconcurrencystream-asyncstream-の位置付け)・[§7](#7-stdconcurrencystream-stdcollectionsiter-との接続) |
| Stage / Capability、タスクのscope、高度な非同期パターン | [§8](#8-stdconcurrency-stage--capability-契約)・[§9](#9-stdconcurrencytask-task--taskscope-契約)・[§10](#10-stdconcurrencytask-高度な非同期パターン) |
| 実行計画（execution plan）、資源制限（resource limit）、DSL orchestration | [§11](#11-stdconcurrencytask-executionplan--dsl-orchestration) |
| `AsyncError`とFiber / Thread効果 | [§12](#12-stdconcurrencytask-asyncerror-契約)・[§13](#13-stdconcurrencytask-fiber--thread-効果) |
| actor / mailbox / supervisor / transport | [§14](#std-concurrency-actor) |
| timeoutと診断への統合 | [§15](#15-stdconcurrencytask-runconfigextensionstime-と-timeout-統合)・[§16](#16-stdconcurrencytask-asyncerror-の診断統合) |
| 深い名前空間から明示的にimportする高度なtask API | [§17](#17-p30-advanced-public-task-境界) |

`sync`の現行署名と所有権は§4.3で定める。同期操作を利用するときは、初期の候補案内から§4.3の契約へ進む。各節では、現行の最小実行面、将来の変換案、検証profileの保証範囲を区別する。読順の案内自体は、APIやtargetの提供範囲を拡張しない。

## 3. 初期 API 範囲

次の表は、初期範囲として挙げた型・操作・概念を残した一覧である。現在の正準名、完全署名、所有権、失敗、効果と利用条件は、参照先の契約で確認する。

| 初期一覧のまとまり | 初期一覧の名前・概念 | 契約を確認する場所 |
| --- | --- | --- |
| task scope | `TaskScope` | [§9](#9-stdconcurrencytask-task--taskscope-契約) |
| taskの生成・取消し・待合せ | 構文の `scope`、`spawn`、`join`、標準関数の `cancel`、`result` | [§9](#9-stdconcurrencytask-task--taskscope-契約)、取消しは[§4.3](#43-stream-pullpipeと同期owner)も参照 |
| 非同期stream | `AsyncStream` | [§6](#6-stdconcurrencystream-asyncstream-の位置付け) |
| 実行計画と資源上限 | `with_execution_plan`, `with_resource_limits` | [§11](#11-stdconcurrencytask-executionplan--dsl-orchestration)、streamへの適用は[§7](#7-stdconcurrencystream-stdcollectionsiter-との接続) |
| 非同期の失敗 | `AsyncError` | [§12](#12-stdconcurrencytask-asyncerror-契約) |
| actorの通信 | Actor / Mailbox / Transport | [§14](#std-concurrency-actor) |
| 協調実行の効果 | Fiber / Thread 効果 | [§13](#13-stdconcurrencytask-fiber--thread-効果) |

`scope`、`spawn`、`join`、`race` は[言語の構文](../../../spec/control/suspended-computation.md#c61-非同期処理とタスク-async--await--spawn--join)である。標準ライブラリは、取消しを値として受け取る `result`、時間待ち、枝の数が実行時に決まる競争などを関数で提供する（§9）。

この初期一覧は、現在呼び出せる名前や実装済みAPIの一覧ではない。`with_execution_plan`と現行公開入口の対応など、短い名前から正準pathを確定できない箇所は実行台帳F404・F419で照合する。暗黙のaliasや再公開を補わず、各節の名前・型と提供条件に従う。

## 4. 下位章の見取り図

各系列が扱う領域と、本章内の契約を対応付ける。ここで挙げる関心の名前と、個々の関数の正準呼出しpathは分けて確認する。

| 領域 | 扱う型・操作・関心 | 本章内の入口 |
| --- | --- | --- |
| `std.concurrency.atomic` | `Atomic<T>`、`MemoryOrder`、値の生成・読み書き・交換・比較交換・加減算 | [§4.1](#41-stdconcurrencyatomic--stdconcurrencychannel-の最小実行面) |
| `std.concurrency.channel` | bounded channelの生成・送受信・close、非blocking操作 | [§4.1](#41-stdconcurrencyatomic--stdconcurrencychannel-の最小実行面)・[§4.2](#42-非blocking-channelとchannel-backed-stream) |
| `std.concurrency.task` | `Task`, `TaskScope`, `sleep`, `result`, `cancel`, `timeout`, `race`, `first_ok`, `retry` | [§9〜§10](#9-stdconcurrencytask-task--taskscope-契約)。構文の `join` と標準関数の `result` の区別は§9に従う |
| `std.concurrency.stream` | `AsyncStream<T>`、backpressure、`Iter<T>`との接続面 | [§6〜§7](#6-stdconcurrencystream-asyncstream-の位置付け)。現行の有限sourceと将来の変換案を読み分ける |
| `std.concurrency.actor` | actor / mailbox / supervisor / transport | [§14](#std-concurrency-actor) |
| `std.concurrency.sync` | semaphore / mutexなどの同期操作とowner | [§4.3](#43-stream-pullpipeと同期owner) |
| `std.concurrency.plan` | execution graph / DSL orchestrationの実行計画 | [§11](#11-stdconcurrencytask-executionplan--dsl-orchestration) |
| `std.concurrency.parallel` | `generate`、`reduce_chunks`、`reduce_range` | [§18](#18-添字と区間を使った並列処理) |
| `std.concurrency.resource` | `CpuQuota`、`MemoryLimit`、`ResourceLimitSet`と資源制限の正規化 | [§11](#11-stdconcurrencytask-executionplan--dsl-orchestration) |

初期案内の「channel / semaphore / mutex / atomic facade の入口候補」は、現行の名前空間・署名をまだ反映していない。atomicとchannelの正準面は`std.concurrency.atomic` / `std.concurrency.channel`として[§4.1](#41-stdconcurrencyatomic--stdconcurrencychannel-の最小実行面)、非blocking操作とstream接続は§4.2、`std.concurrency.sync`の同期操作は§4.3を参照する。

この見取り図で候補と現行契約を読み分けることと、各APIの実装・engine / target対応を検証することは別である。正準型・呼出し名、公開/内部境界と実行証拠の対応はF403/F404/F418/F419で追跡する。

### 4.1 `std.concurrency.atomic` / `std.concurrency.channel` の最小実行面

P50で再開したatomicとbounded channelの正準型・関数は次とする。以下は型と13関数の宣言断片であり、単独で実行する例ではない。

```reml
pub type Atomic<T>
pub enum MemoryOrder = Relaxed | Acquire | Release | AcqRel | SeqCst
pub type Sender<T> = DslSender<T>
pub type Receiver<T> = DslReceiver<T>
pub type Cancellation
pub type ReceiveError = AsyncError
pub type SendError<T> = { error: AsyncError, value: T }

fn atomic.new<T: AtomicValue>(value: T) -> Atomic<T>
fn atomic.load<T: AtomicValue>(value: Atomic<T>, order: MemoryOrder) -> T
fn atomic.store<T: AtomicValue>(value: Atomic<T>, new: T, order: MemoryOrder) -> ()
fn atomic.exchange<T: AtomicValue>(value: Atomic<T>, new: T, order: MemoryOrder) -> T
fn atomic.compare_exchange<T: AtomicValue>(value: Atomic<T>, current: T, new: T, success: MemoryOrder, failure: MemoryOrder) -> T
fn atomic.fetch_add<T: AtomicInteger>(value: Atomic<T>, amount: T, order: MemoryOrder) -> T
fn atomic.fetch_sub<T: AtomicInteger>(value: Atomic<T>, amount: T, order: MemoryOrder) -> T
fn channel.bounded<T>(capacity: int) -> (Sender<T>, Receiver<T>)
fn channel.capacity<T>(sender: Sender<T>) -> int
fn channel.close<T>(sender: Sender<T>) -> ()
fn channel.is_closed<T>(receiver: Receiver<T>) -> bool
fn channel.receive<T>(receiver: Receiver<T>, cancellation: Cancellation) -> Result<Option<T>, ReceiveError>
fn channel.send<T>(sender: Sender<T>, value: T, cancellation: Cancellation) -> Result<(), SendError<T>>
```

**共有値。** `Atomic<T>`は、複数のタスクが同時に読み書きできる1つの値である。変数、レコード、`List`、クロージャに写しても、同じ値を指す。操作に`unsafe`は要らない。

```reml
use std.concurrency.atomic as Atomic
use std.concurrency.atomic.MemoryOrder

fn work(count: Atomic<int>) -> int = {
  for i in 0..1000 { let _ = Atomic.fetch_add(count, 1, MemoryOrder.Relaxed) }
  0
}

fn main() -> int = {
  let count = Atomic.new(0)
  scope {
    let task = spawn work(count)
    let _ = work(count)
    let _ = join task
  }
  println("{Atomic.load(count, MemoryOrder.SeqCst)}")
  0
}
```

`T`に使えるのは、整数、`bool`、Cポインタ、`FnPtr`と、それらのポインタの`Option`である。`fetch_add`と`fetch_sub`は整数だけを受け付け、桁あふれは折り返す。ほかの型は`type.atomic.value_unsupported`で拒否する。文字列やレコードを共有するときは[`Mutex<T>`](#43-stream-pullpipeと同期owner)を使う。

**メモリ順序。** 順序は`MemoryOrder.Acquire`のように名前で書く。変数や式で渡すと`type.atomic.memory_order_literal_required`で、表にない順序は`type.atomic.memory_order_invalid`で拒否する。

| 操作 | 使える順序 |
| --- | --- |
| `load`、`compare_exchange`の`failure` | `Relaxed`、`Acquire`、`SeqCst` |
| `store` | `Relaxed`、`Release`、`SeqCst` |
| `exchange`、`fetch_add`、`fetch_sub`、`compare_exchange`の`success` | すべて |

**戻り値。** `exchange`、`compare_exchange`、`fetch_add`、`fetch_sub`は、書き換える前の値を返す。`compare_exchange`は、値が`current`と等しいときだけ`new`に書き換える。返った値が`current`と等しければ成功している。見かけ上の失敗はない。

操作は直接呼び出す。関数値が必要なときは`value => Atomic.new(value)`のように書く。使える経路は、ネイティブのLLVM AOTと`reml run --engine mir`である。MIRはタスクを一つずつ進めるので、どの順序を指定しても結果は同じになる。Cと共有する領域には、[Cポインタのアトミック操作](../../../spec/boundaries/native-interop.md#c-の領域のアトミック操作)を使う。

**channelの生成。** `bounded`の`capacity`は正の`int`でなければならない。返されるsenderとreceiverは、同じFIFO state（先入れ先出しの状態）を共有する。送信側と受信側のendpoint種別を交換して使用できない。

**送信と失敗値。** `send`の失敗は次のように区別する。失敗時の`SendError.value`は、未送信値の所有を保持する。

| 状態・条件 | 失敗の分類 |
| --- | --- |
| 満杯 | `Backpressure` |
| 明示的な取消し | `Cancelled` |
| close後 | `ChannelClosed` |

**受信と正常終端。** `receive` はFIFO順で値を受け取る。チャネルを閉じた後も残りの値を読み切り、空になった時点で正常終了する。

| 状態・条件 | 結果 |
| --- | --- |
| キューに値がある | `Ok(Some(value))` |
| 開いていて空 | 値が届くか、閉鎖または取消しまで待つ |
| 閉じていて空 | `Ok(None)` |
| 取り出し前に取消しを確認した | `Err(Cancelled)`。未受信の値はキューに残る |
| 資源制限により受信待ちを開始できない | `Err(ResourceLimitExceeded)` |

**closeと保持。** `close`はすべてのendpointへ即時に反映される。最後のsenderまたはreceiverの破棄もchannelをcloseする。キュー内の値は、receiveまたは最終stateの破棄まで所有される。

**取消token。** `Cancellation`はruntime tokenの不透明型である。現行frontendは既定引数を表現しないため、`send` / `receive`では明示的に渡す。token生成の正準公開面は[§4.3の`task.cancellation`](#43-stream-pullpipeと同期owner)を参照する。

endpointと失敗値の所有、公開型とnative ABIの対応は実行台帳F405・F420で照合する。ABIの表現や保存済みfixtureの結果と、型・操作の公開契約を分けて確認する。

### 4.2 非blocking channelとchannel-backed stream

P50第2 sliceでは、前節と同じchannelの状態をpollする非blocking操作と、receiverを供給元（source）にするstream変換を次へ固定する。以下は型と8関数の宣言断片である。

```reml
pub type TryReceiveError = ReceiveError
pub enum TryReceiveState<T> = Item(T) | Pending | Closed
pub type TrySendError<T> = SendError<T>
pub type StreamError = AsyncError
pub enum StreamOrdering = Preserve | Unordered
pub type CancelReason = Option<string>

fn channel.try_receive<T>(receiver: Receiver<T>) -> Result<TryReceiveState<T>, TryReceiveError>
fn channel.try_send<T>(sender: Sender<T>, value: T) -> Result<(), TrySendError<T>>
fn stream.from_receiver<T>(receiver: Receiver<T>) -> AsyncStream<T>
fn stream.buffer<T>(stream: AsyncStream<T>, capacity: int, ordering: StreamOrdering) -> AsyncStream<T>
fn stream.filter<T>(stream: AsyncStream<T>, predicate: fn(T) -> bool) -> AsyncStream<T>
fn stream.map<T, U>(stream: AsyncStream<T>, transform: fn(T) -> U) -> AsyncStream<U>
fn stream.collect<T>(stream: AsyncStream<T>, limit: int, cancellation: Cancellation) -> Result<List<T>, StreamError> // effect {io.async}
fn stream.cancel<T>(stream: AsyncStream<T>, reason: CancelReason) -> () // effect {io.async}
```

**受信結果。** `try_receive`の結果は、channelの状態によって次のように分かれる。

| channelの状態 | 結果 | 値・終端の扱い |
| --- | --- | --- |
| キュー内に値がある | `Ok(Item(value))` | 閉鎖後もFIFO順で値を移送する |
| 開いていて空 | `Ok(Pending)` | その時点で取得できる値がなく、後から受信できる |
| 閉じていて空 | `Ok(Closed)` | 残りの値を読み切った正常な終端を示す |

`try_receive` は状態をその場で一度だけ確認する。無効な受信端などの実行上の失敗は `Err` で返す。

**送信失敗の保持。** `try_send`は満杯、closed、不正endpointと未送信値の所有を、`send`と同じ`TrySendError<T>`へ保つ。待機や暗黙retryは行わない。

**ネイティブ実行の照合（2026-12-01）。** LLVM AOT は `send` と `try_send` の値を、ボックス化済みの Reml 値としてランタイムへ渡す。`int`・`bool`・`string` で正常送信、満杯の `Backpressure`、閉鎖後の `ChannelClosed` と未送信値を確認した。 C79 の公開実行結果

**streamが保持するもの。** streamを構築・派生させるときは、次の値を保持する。最終ownerの破棄（drop）までsourceを生存させる。

| stream | 生存させるために保持するもの |
| --- | --- |
| `from_receiver`が生成するstream | receiver owner |
| 派生stream | 上流streamとcallback |

**bufferと順序。** `buffer`の`capacity`は正の`int`でなければならない。順序は次のように扱う。値を複製せず、その所有を移す。

| `ordering` | 順序の扱い |
| --- | --- |
| `Preserve` | FIFO順を維持する |
| `Unordered` | 各取得済みbatch内のready順を許す |

**callbackの種類。** `filter`と`map`のcallbackは、現行frontendが表現できる同期`fn`である。callbackの中で待つこともでき、その間は次の要素へ進まない。

**有限収集。** `collect`は、未公開の`FromIter<T>`辞書を公開署名へ漏らさず、有限で明示上限を持つ`List<T>`収集へ固定する。

| 条件 | 定める結果 |
| --- | --- |
| `limit < 0`、不正stream、cancel、open sourceのpending | `StreamError`としてfail closedにする |
| `limit == 0` | 空listの成功である |

**明示引数と取消理由。** frontendに既定引数がないため、`ordering`、`reason`、`cancellation`はすべて明示引数とする。`CancelReason`は次のように読み分け、機微情報を含めない。

| `CancelReason`の値 | 意味 |
| --- | --- |
| `None` | 利用者要求 |
| `Some(text)` | 監査用理由 |

終端と失敗、stream/callbackの保持・値の移送、ready batchの範囲、上限と失敗条件の組合せ、理由情報の対応は実行台帳F406・F420で照合する。型・署名の登録と、実行時の情報保持・所有・engine / targetごとの検証範囲を分けて確認する。

### 4.3 stream pull/pipeと同期owner

ストリームの一要素取得・有界チャネル転送と、同期資源の取得・解放を扱う。

```reml
pub type Semaphore
pub type Deadline
pub type Permit
pub type LockError = AsyncError
pub type Barrier
pub type Mutex<T>
pub type MutexGuard<T>
pub type Once<T>
pub type RwLock<T>
pub type ReadGuard<T>
pub type WriteGuard<T>

fn stream.next<T>(stream: AsyncStream<T>, cancellation: Cancellation) -> Result<Option<T>, StreamError> // effect {io.async}
fn stream.pipe<T>(stream: AsyncStream<T>, sender: Sender<T>, cancellation: Cancellation) -> Result<(), StreamError> // effect {io.async}
fn sync.acquire(semaphore: Semaphore, permits: int, deadline: Option<Deadline>) -> Result<Permit, LockError> !{scheduler}
fn sync.barrier(parties: int) -> Barrier
fn sync.lock<T>(mutex: Mutex<T>, deadline: Option<Deadline>) -> Result<MutexGuard<T>, LockError> !{scheduler}
fn sync.mutex<T>(value: T) -> Mutex<T>
fn sync.once<T>(init: fn() -> T) -> Once<T>
fn sync.read<T>(lock: RwLock<T>, deadline: Option<Deadline>) -> Result<ReadGuard<T>, LockError> !{scheduler}
fn sync.rw_lock<T>(value: T) -> RwLock<T>
fn sync.semaphore(permits: int) -> Result<Semaphore, LockError>
fn sync.wait(barrier: Barrier, deadline: Option<Deadline>) -> Result<int, LockError> // effect {io.async}
fn sync.write<T>(lock: RwLock<T>, deadline: Option<Deadline>) -> Result<WriteGuard<T>, LockError> !{scheduler}
fn sync.try_lock<T>(mutex: Mutex<T>) -> Result<Option<MutexGuard<T>>, LockError> !{scheduler}
fn sync.try_read<T>(lock: RwLock<T>) -> Result<Option<ReadGuard<T>>, LockError> !{scheduler}
fn sync.try_write<T>(lock: RwLock<T>) -> Result<Option<WriteGuard<T>>, LockError> !{scheduler}
fn sync.try_acquire(semaphore: Semaphore, permits: int) -> Result<Option<Permit>, LockError> !{scheduler}
fn sync.with_lock<T, U>(mutex: Mutex<T>, deadline: Option<Deadline>, body: fn(MutexGuard<T>) -> Result<U, LockError>) -> Result<U, LockError> !{scheduler}
fn sync.with_permit<T>(semaphore: Semaphore, permits: int, deadline: Option<Deadline>, body: fn(Permit) -> Result<T, LockError>) -> Result<T, LockError> !{scheduler}

fn task.cancel<T>(task: Task<T>, reason: CancelReason) -> ()
fn task.cancellation(scope: TaskScope) -> Cancellation
fn task.race<T>(tasks: List<Task<T>>, cancellation: Cancellation) -> Result<T, AsyncError> where T: Immutable, T: Shareable // effect {io.async}
fn task.race_index<T>(tasks: List<Task<T>>, cancellation: Cancellation) -> Result<int, AsyncError> // effect {io.async}
fn task.race_cancel_remaining<T>(tasks: List<Task<T>>, cancellation: Cancellation, cleanup_timeout: Duration) -> Result<T, AsyncError> where T: Immutable, T: Shareable // effect {io.async}
fn task.try_race<T>(tasks: List<Task<T>>) -> Result<Option<T>, AsyncError> where T: Immutable, T: Shareable !{scheduler}
fn task.first_success<T>(tasks: List<Task<T>>, cancellation: Cancellation) -> Result<T, AsyncError> where T: Immutable, T: Shareable // effect {io.async}
fn task.with_deadline<T>(deadline: Deadline, body: fn(Cancellation) -> Result<T, AsyncError>) -> Result<T, AsyncError> // effect {io.async}
fn task.yield_now() -> () // effect {io.async}
```

**一要素の取得。** `next`はstream ownerを共有したまま、内部cursor（読取り位置）だけを進めるため、公開署名へ`&write`を露出しない。結果と失敗は次のように分かれる。

| 状態・条件 | 結果・分類 |
| --- | --- |
| 要素がある | `Ok(Some(value))` |
| 正常終端 | `Ok(None)` |
| open sourceの一回poll | `ChannelEmpty` |
| 取消 | `Cancelled` |
| 不正state | `InvalidStreamState` |

**channelへの転送。** `pipe`は、値を複製せず、供給元（source）から転送先（destination）のqueueへ値の所有を移す。次の条件を成功へ潰さず、対応する失敗へ分類する。

| 状態・条件 | 失敗の分類 |
| --- | --- |
| destinationの満杯 | `Backpressure` |
| destinationのclose | `ChannelClosed` |
| source pending | `ChannelEmpty` |
| 取消 | `Cancelled` |

**共有値と型の同一性。** `Semaphore`、`Barrier`、`Mutex<T>`、`Once<T>`、`RwLock<T>`、`Deadline`はruntime所有の不透明共有値である。consumer ABIは同じnominal ownerとmagic discriminatorを要求し、別種ownerを受理しない。

**取得結果の所有と解放。** `Permit`、`MutexGuard<T>`、`ReadGuard<T>`、`WriteGuard<T>` は一意に所有し、コピーできない。所有権を移した場合は移動先が解放を担う。所有者を破棄すると、次の処理を一度だけ行う。

| 取得結果 | 保持するもの | 破棄時の処理 |
| --- | --- | --- |
| `Permit` | 取得permit数と`Semaphore` owner | 全permitを一度だけ返す |
| `MutexGuard<T>` | 元lock owner | 排他lockを解放する |
| `ReadGuard<T>` | 元lock owner | reader countを解放する |
| `WriteGuard<T>` | 元lock owner | writer flagを解放する |

GuardやPermitを格納したレコード、タプル、列挙型なども一意に所有する。集約を値渡しすると、その中の所有権も渡す。多相関数でも具体化した型にこの規則が適用されるため、引数を二度消費する関数にはGuardやPermitを渡せない。

同期資源を所有する集約からフィールドや要素を値として取り出すと、その集約を消費する。選んだ値は式の結果となり、残りの要素の所有はその場で解放する。配列の添字が範囲外の場合はパニックとし、元の所有は退出時の後始末で解放する。

パターンガードが成立するまで、パターン内の同期資源を借用する。アームの本体に入ると、取り出した同期資源はその束縛へ移る。同じ同期資源を含む集約全体と、その内側の所有値を同時には束縛できない。多相関数を配布する場合は、複製が必要な型引数を記録し、検査した実行コードと対応付ける。

`with_lock` と `with_permit` のコールバックは、取得した値をその範囲で借用する。戻り値、クロージャ、他の格納先へ借用を持ち出すことはできない。正常終了、`Err`、`panic`、協調的な取消しのいずれでも、コールバックの退出時に解放する。

**生成と状態更新。** 同期操作の生成・状態更新は、次のように定める。

| 操作 | 振る舞い |
| --- | --- |
| `sync.rw_lock` | 初期値を所有するreader/writer lockを生成する |
| `sync.semaphore` | 非負の初期permit数を受理する。負値は`InvalidConfiguration`とする |
| `sync.wait` | 到着世代を返す。必要参加数へ達した呼出しが次世代へ進める |

**一度だけの初期化。** `sync.once`は、生成時にinitializerをちょうど一度評価し、成功値を`Once<T>` ownerの寿命まで保持する。null callbackまたはnull結果はfail closedとし、空ownerを構築しない。

**数値条件と失敗。** `sync.acquire`の取得数`permits <= 0`と、`sync.barrier`の参加数`parties <= 0`は不正構成である。`sync.semaphore`の初期permit数の条件とは読み分ける。取得や待合せの失敗は次のように分類する。

| 状態・条件 | 失敗の分類 |
| --- | --- |
| `lock`、`read`、`write`、`acquire` で `None` を指定 | 取得できるまで非同期に待つ |
| 同じ操作で `Some(deadline)` を指定 | 指定した期限まで非同期に待つ |
| `try_lock`、`try_read`、`try_write`、`try_acquire` | 一度だけ取得を試み、成功は `Ok(Some(owner))`、競合は `Ok(None)` |
| 期限切れ | `Timeout` |
| 待機中の取消し | `Cancelled` |
| 別種または不正deadline owner | `InvalidConfiguration`または`InvalidChannelState` |

待機列は登録順に処理する。即時取得は待機中の要求を追い越さない。書き手が待っている読み書きロックでは、後から来た読み手は書き手の後ろに並ぶ。セマフォでは、列の先頭の要求に必要なpermit数が揃うまで、後続の要求は待つ。

**期限の領域。** `Deadline`はmonotonic domain（単調時計の領域）の不透明値であり、wall-clock値へ暗黙変換しない。生成とclock注入は、[std.timeのdeadline契約](../time/reference.md#512-arithmetic-と-deadline)と読み合わせる。

**引数。** `cancellation`、`permits`、`deadline` は呼び出しで指定する。`Option<Deadline>` の `None` は期限なしを表す。

**taskの取消し。** taskの取消要求とscopeの取消flagは、次のように扱う。

| 操作 | 保持する契約 |
| --- | --- |
| `task.cancel` | taskへ取消要求を冪等に記録する。`reason`を成功値や例外へ暗黙変換しない |
| `task.cancellation` | 返すtokenはscopeの取消flagを共有する。scopeと独立したsnapshotにはしない |

**枝の数が実行時に決まる競争。** 枝の数がソースで決まるときは構文の `race { … }` か `race with | …` を使う。リストで渡すときは次の関数を使う。どちらも引数のない関数を同時に始め、残りの取消しと後始末を待ってから戻る。枝の `panic` は、残りを取り消してから呼び出し側へ伝わる。

| 操作 | 結果 |
| --- | --- |
| `task.race(works)` | 最初に終わった関数の値を `Some` で返す。同時なら入力順の先頭を選ぶ。空のリストでは `None` を返す |
| `task.first_ok(works)` | 最初の `Ok` を返す。すべてが `Err` なら、入力順のリストを `Err` で返す。空のリストでは `Err([])` を返す |

**起動済みタスクの選択。** `task.race_index`、`task.try_race`、`task.race_cancel_remaining`、`task.first_success` は、起動済みの `Task` のリストを受け取る。同じ確認で複数の完了を観測した場合は、入力順の先頭を選ぶ。タスクが `Err` を値として返した場合は `Ok(Err(...))` になり、実行そのものの失敗や取消しは外側の `Err(AsyncError)` になる。

`task.try_race` は候補を一度だけ確認する。全候補が未完了ならすぐに `Ok(None)` を返し、成功したタスクを回収した場合は `Ok(Some(value))` を返す。

`task.first_success` は成功したタスクが観測されるまで待つ。同じ確認で複数の成功を観測した場合は入力順の先頭を回収する。先に観測したタスク実行の失敗は回収しておき、他の候補を引き続き待つ。全候補が失敗した場合は `TaskFailure` を返し、`cause` に入力順で各タスクの失敗とその後始末の失敗を保持する。同じタスクを候補に複数回入れた場合は最初の位置を使う。タスクが `Err` を値として返した場合は `Ok(Err(...))` となる。

`task.race_cancel_remaining` は最初に観測した完了を選び、残りの未完了タスクへ取消しを要求し、候補の後始末を待って回収する。選択前に待機が取り消された場合は、有効な候補すべてを後始末の対象とする。`cleanup_timeout` は取消しの要求から回収までの上限で、0の場合も取消しを要求し、そこで回収できる候補を回収する。期限までに回収できない候補が残れば `CleanupIncomplete` を返す。選んだタスクの失敗または待機の取消しがある場合は、元のエラーを主として保持し、`cause` に `CleanupIncomplete` を追加する。実行計画とスケジューラ設定から取消しの有無を変更することはできない。

| 状態・条件 | 失敗の分類 |
| --- | --- |
| 空の候補、回収済みまたは無効な候補 | `InvalidTaskState` |
| 完了を待つ操作の明示的な取消し | `Cancelled` |

型とownerの同一性、permit数の条件、Deadlineの接続、状態遷移と失敗情報の対応は実行台帳F407・F420で照合する。宣言・既存fixtureと、実lookup、callback/guardの所有、engine / targetごとの実行証拠を分けて確認する。

**task操作の補足契約。**

- `task.with_deadline`はdeadlineを検証してから、その呼出し専用の`Cancellation`をcallbackへ渡す。callbackの`Result`は成功・失敗を変形せず伝播し、null callback結果は`InvalidTaskState`としてfail closedにする。
- 値が変わるのを待つループでは、`while !Atomic.load(ready, MemoryOrder.Acquire) { Task.yield_now() }`のように`task.yield_now`を呼ぶ。MIRでは、待機しないループの間にほかのタスクは進まない。
- `task.yield_now`は現在のexecutor threadへ一度だけ実行権移譲を要求するbest-effort hintである。公平性、別taskの即時実行、deadline進行は保証せず、確保を伴わない`Unit`を返す。
- `Task<T>`と`TaskScope`を作る正準の入口は、構文の`scope`と`spawn`、および`task.with_task_scope_options`と`task.task_scope.spawn`である。このsliceのruntime ownerは、そのproducer実装が共有すべきABI discriminatorを先行固定するものであり、利用者向けの別producerを追加しない。

## 6. `std.concurrency.stream`: `AsyncStream` の位置付け

`AsyncStream<T>`は、scheduler / task scope / cancellationと結びついた高度公開面として本章で扱う。[std.collections.iter](../collections/reference.md)を単に非同期化した型としては扱わない。

| 型 | 中心となる処理 | 仕様上の配置 |
| --- | --- | --- |
| `Iter<T>` | `@pure`な遅延列を中心に据える | `std.collections.iter` |
| `AsyncStream<T>` | `effect {io.async}`を伴う要素供給とbackpressureを扱う | `std.concurrency.stream` |

`std.collections.iter`から`AsyncStream`を直接公開しない。両者の間で必要になる変換点は、本章で定義する。有限sourceの現行契約と、将来の相互変換案は[§7](#7-stdconcurrencystream-stdcollectionsiter-との接続)で読み分ける。

上の表は、中心となる処理と仕様上の配置を対比したものである。個々の操作に必要な効果や利用条件は、それぞれの契約で確認する。

## 7. `std.concurrency.stream`: `std.collections.iter` との接続

**有限sourceの最小実行面。** G4で選定した有限の供給元（source）の正準宣言を次に示す。

```reml
pub type StreamBatch<T>

fn from_iter<T>(values: List<T>) -> AsyncStream<T> where T: Shareable
fn with_plan<T>(stream: AsyncStream<T>, plan: ExecutionPlan) -> AsyncStream<T>
fn with_resource_limits<T>(stream: AsyncStream<T>, limits: ResourceLimitSet) -> AsyncStream<T>
fn request<T>(stream: AsyncStream<T>, demand: int, capacity: int) -> Result<StreamBatch<T>, AsyncError>
fn prefetch<T>(stream: AsyncStream<T>, capacity: int) -> Result<StreamBatch<T>, AsyncError>
fn close<T>(stream: AsyncStream<T>) -> Result<(), AsyncError>
fn stream_batch.items<T>(batch: StreamBatch<T>) -> List<T>
fn stream_batch.dropped<T>(batch: StreamBatch<T>) -> int
fn stream_batch.pending<T>(batch: StreamBatch<T>) -> int
fn stream_batch.completed<T>(batch: StreamBatch<T>) -> bool
fn stream_batch.max_buffered<T>(batch: StreamBatch<T>) -> int
```

`from_iter` は各要素を保持して、入力リストから独立して読み進めるストリームを作ります。空リストからは、供給する要素のないストリームを作ります。

**要求とbackpressure。** `request`の`capacity`と`demand`には、次の条件がある。

| 条件 | 結果・扱い |
| --- | --- |
| `capacity <= 0` | `Backpressure` error。暗黙に1へ補正しない |
| `demand < 0` | `Backpressure` error |
| `demand == 0` | 有限ストリームの状態を照会する有効な要求 |

**需要0と先読み。** `request(stream, 0, capacity)` は供給元とバッファをそのまま保ち、`items` が空の `StreamBatch` を返す。`pending`、`dropped`、`completed`、`max_buffered` は照会時の値になる。たとえば `[1, 2, 3, 4, 5]` から作った直後に `DropOldest` で需要0を指定すると、残件は5件、廃棄は0件、完了は偽となる。

`prefetch(stream, capacity)` は有限の供給元からバッファへ明示的に先読みし、`items` が空の `StreamBatch` を返す。`Block` は空きがある間にバッファを満たし、残る値は供給元に残す。`DropOldest` は先頭にたまった値を、`Drop` は新たに読み取った値を廃棄し、実際に廃棄した件数を `dropped` に加算する。前の例で容量2の先読みをすると、`DropOldest` では `4` と `5` が残り、廃棄は3件になる。先読みと正の需要による取得には保持量の制限を適用する。

G4の有限source入口は配列literalを直接受ける。旧`List<T>`表現（carrier）は実行前の別operation依存を生むため、互換bridgeを追加するまで現行署名へ含めない。

**batchの内容。** `request`は、次の情報を`StreamBatch`へ固定する。

| 内容 | 参照する操作 |
| --- | --- |
| 入力順の要素 | `stream_batch.items` |
| 累積drop数 | `stream_batch.dropped` |
| 供給元とバッファに残る未引き渡し件数 | `stream_batch.pending` |
| 供給元とバッファの両方を読み切ったか | `stream_batch.completed` |
| これまでの最大バッファ件数 | `stream_batch.max_buffered` |

**正準名と互換名。** `stream_batch.*`を正準呼出しパスとする。`StreamBatch.*`はM0移行互換aliasとして、M4 major reviewまで同じschemeへforwardする。削除は別判断とする。

**終了と保持量の上限。** `close`はsourceとbufferを解放する。次の操作は`InvalidStreamState`とし、空listを成功として返さない。

- close後の`request`と`prefetch`。
- 二重`close`。

**保持量の制限。** `with_resource_limits`は、実行ownerが保持量を制限するための上限である。constructor handleだけを返して適用済みとはみなさない。

**将来の相互変換案。** 将来的な統合点として、次の変換APIを想定する。

```reml
fn from_async_stream<T>(stream: AsyncStream<T>) -> Iter<T>   // `effect {io.async}`
fn to_async_stream<T>(iter: Iter<T>) -> AsyncStream<T>               // `effect {io.async}`
```

| API | 想定する接続 |
| --- | --- |
| `from_async_stream` | 要素を取り出すたびに到着を待つ`Iter`として露出し、既存の`std.collections.iter`パイプラインへ接続する |
| `to_async_stream` | `Iter`の供給を非同期実行基盤へ接続し、schedulerとbackpressure制御の対象へ載せる |

この2つの変換APIは、`std.collections.iter`本体ではなく、`std.concurrency.stream`側でStageとcapabilityを伴う高度APIとして定義する。

有限sourceの要求条件、batchとdecoratorの所有、互換名の接続と効果、将来bridgeとの境界は実行台帳F409・F422で照合する。宣言、保存fixtureの結果、engine / targetごとの実行証拠を分けて確認する。

## 8. `std.concurrency`: Stage / Capability 契約

本章の高度な並行処理機能は、次の条件と責務に従う。

| 対象 | 条件・責務 |
| --- | --- |
| `AsyncStream`と`Iter`の相互変換 | [std.system](../system/reference.md)のcapability registryとStage検証を経由する |
| 実験的なscheduler戦略やstream bridge | `@requires_capability(id: "runtime.scheduler.experimental", stage: "experimental")`によるIDを明示したopt-inを前提とする |
| `TaskScope`、scheduler、stream bridgeの診断キー | [std.system](../system/reference.md)と同期させる |

属性が要求するIDとstageの照合は、[1.9 §4.2 capability identity](../../../spec/control/effects.md#42-capability-identity)も参照する。

`@requires_capability`は、呼出し側が満たすべき要求を宣言する。権限（grant）の付与とは別であり、同じStageの別IDのgrantでは代用できない。照合では、要求と同じIDのgrantが、そのStageを満たすか確認する。

## 9. `std.concurrency.task`: Task / TaskScope 契約

タスクの起動と待合せには、まず[`scope`・`spawn`・`join`・`race`](../../../spec/control/suspended-computation.md#c61-非同期処理とタスク-async--await--spawn--join)を使う。次の宣言断片は、構文で表せない操作のための型と11関数を示す。起動、結果の回収、scopeの設定と離脱時の責務は後続の説明に従う。

```reml
pub type Task<T>
pub type TaskScope
pub type SchedulerHandle
pub type RestartStrategy
pub type TaskScopeOptions = {
  join_timeout: Option<Duration>,
  cancel_on_timeout: bool,
  origin: Option<string>,
}

fn sleep(duration: Duration) -> () !{scheduler, io.timer}
fn result<T>(task: Task<T>) -> Result<T, AsyncError> !{scheduler}
fn timeout<T>(duration: Duration, work: () -> T) -> Result<T, AsyncError>           // scheduler、io.timer と work の効果
fn race<T>(works: List<() -> T>) -> Option<T>                                      // scheduler と works の効果
fn first_ok<T, E>(works: List<() -> Result<T, E>>) -> Result<T, List<E>>            // scheduler と works の効果
fn spawn_supervised<T>(work: () -> T, strategy: &RestartStrategy, scheduler: &SchedulerHandle) -> Result<Task<T>, AsyncError> // scheduler、io.timer、audit と work の効果
fn restart_strategy.permanent(max_restarts: int, within: Duration) -> Result<RestartStrategy, AsyncError>
fn with_task_scope_options<T>(options: TaskScopeOptions, body: fn(&TaskScope) -> Result<T, AsyncError>) -> Result<T, AsyncError> // `effect {io.async, io.timer, audit}`
fn task_scope.spawn<T>(scope: &TaskScope, work: () -> T) -> Task<T>                 // scheduler と work の効果
fn task_scope.join_all(scope: &TaskScope) -> Result<(), AsyncError>                 // `effect {io.async, io.timer}`
fn task_scope.cancel(scope: &TaskScope) -> ()                                       // `effect {io.async, audit}`
```

`TaskScope` の値には `jobs.spawn(work)`、`jobs.join_all()`、`jobs.cancel()` のようにメソッドの形で書ける。

**起動の入口。** 用途に応じて次の入口を使い分ける。

| 入口 | 使う場面 |
| --- | --- |
| `spawn 式` | 囲む `scope` か `race` に子を登録する。標準の書き方である。ループで起動して全部を待つだけなら、`scope do for x in xs do spawn f(x)` と1つの式で書ける |
| `jobs.spawn(work)` | `TaskScope` を渡された関数の中で、子を登録する。引数のない関数を受け取る |
| `spawn_supervised` | 再起動の方針とschedulerを指定する |

どの入口でも、`scheduler` と、起動する計算の潜在効果を起動側で検査する。待つ関数の戻り値は `T` そのもので、包む型はない。

**ネイティブ実行のワーカー。** LLVM AOT では、`spawn`、`race`、`task_scope.spawn` で起動した計算をワーカースレッドで実行し、起動した側は完了を待たずに先へ進む。`scope` は子がすべて終わるまで戻らない。`spawn_supervised` で起動して回収していないタスクがある状態で `main` が値を返す場合は、`Err` のときも含め、その完了を待ってから終了する。`main` がパニックした場合は待たない。環境変数 `REML_ASYNC_SCHEDULER` を `0` にすると、起動した時点でその場で完了まで実行する。このとき終わらない計算は起動から戻らず、取り消せない。決定的な実行プロファイル (`--profile deterministic`) はこの設定を使う。ワーカー数は `REML_ASYNC_WORKERS` で指定できる。これは同時に計算を進める数で、待っているタスクは数えない。時間待ち、通信、チャネル、同期資源で待つ間は、代わりのワーカーがほかのタスクを進める。

**MIR での未回収タスク。** MIR の実行器は、`main` が値を返した後、回収していないタスクを完了まで進めてから終了する。`main` がパニックした場合は進めない。待機を解除できるタスクも期限もなくなれば、残りを未完了として終わる。未回収のタスクがあれば、総数と完了・未完了の件数を持つ `effects.async.task_unjoined` を実行記録に残す。LLVM AOT は同じ診断を標準エラーに出す。`reml test --engine mir` は未回収のタスクを進めず、`test.execution.resource_leak` で失敗にする。

ワーカー上の計算は、そのタスクが設置したハンドラへ `perform` できる。言語の `spawn` と `race` は、呼び出し側のハンドラを引き継がず、処理されない操作が残る起動を検査で拒否する。 [ハンドラとの関係](../../../spec/control/suspended-computation.md#ハンドラとの関係)

`task_scope.spawn` では、呼び出し側のハンドラは別のスレッドから使えないため、利用者定義のハンドラがある状態 (`handle` の中、またはそこから呼ばれた関数の中) で起動した計算は、ワーカーへ渡さずその場で完了まで実行する。このとき終わらない計算は起動から戻らず、取り消せない。ハンドラのないワーカー上で利用者定義の効果を `perform` すると、`effects.handler.invalid_resume` で失敗する。`spawn_supervised` は起動した時点でその場で実行する。

**待機の取消し。** 待っているタスクを取り消すと、残りの時間や相手の応答を待たずに待機が終わる。`Cancellation` を引数で渡す必要はない。終わり方は操作によって異なる。

| 待機 | 取り消されたとき |
| --- | --- |
| `sleep`、`timeout`、`race`、`first_ok`、`retry` の間の待機 | 後続の処理へ進まず、`defer` を実行してタスクを終える |
| `join`、`result`、`task_scope.join_all` | 待っていた子へも取消しを要求し、子の後始末を待ってから、後続の処理へ進まずにタスクを終える |
| `scope` と `with_task_scope_options` の終わりの待機 | 残りの子へ取消しを要求して回収し、後続の処理へ進まずにタスクを終える |
| チャネルの受信、同期資源の取得、`std.net` の通信、`time.sleep` と `time.sleep_until` | `Err` を返す。続けるかどうかは呼び出し側が決める |

`defer` の中の待機は取り消さず、最後まで行う。取消しの要求は、応答のない待機でも数ミリ秒ごとに確認する。OS の接続と名前解決は途中で止められないため、呼び出し元だけが先に戻り、OS の処理はその後に終わる。 [待機を取り消す例](../../../tools/reml/tests/fixtures/task_spawn/cancel_waits.reml)

**ループでのキャンセル確認。** LLVM AOT は、実行中のタスクへのキャンセル要求をループの条件を評価する前に確認する。条件と本体が整数・`float`・`Bool`・`Char` の演算と固定長配列・slice の要素の読み書きだけで、呼び出し・確保・内側のループを含まない `while` と `loop` は、最大 1024 回の反復ごとに確認する。それ以外のループは反復ごとに確認する。

**supervisor付き起動。** `spawn_supervised`は、起動する引数のない関数、検証済み`RestartStrategy`、登録済み`SchedulerHandle`を受け取る。strategyとschedulerは借用する。unknown / stale handle、または受入れ失敗（admission failure）は`AsyncError`で返す。restart policyはtaskのsupervisor metadataとして保持し、scheduler-level failureに適用する。

**schedulerと再起動方針。** 不透明値の生成・利用条件は次のとおりである。

| 型 | 生成・利用条件 |
| --- | --- |
| `SchedulerHandle` | runtime登録制の不透明共有handle。整数identityを公開しない。unknown / stale handleは黙示default schedulerへfallbackせず失敗させる |
| `RestartStrategy` | `restart_strategy.permanent`だけが生成する不透明値。`max_restarts >= 0`かつ`within > 0`を要求し、違反時は`AsyncErrorKind.InvalidConfiguration`相当へ写像する |

**結果の回収。** 子の値は `join task` で受け取る。`join` は `T` をそのまま返し、子の `panic` は呼び出し側へ伝わる。取り消したタスクを `join` すると `panic` する。

取消しを値として受け取るときは `result(task)` を使う。正常完了は `Ok(value)`、取消しは `Err` の `Cancelled` になる。子の戻り値が `Result` の場合は、外側の `Result` が回収の結果を表し、内側に子の戻り値が入る。

子の `panic` の扱いは、起動した場所で異なる。

| 起動した場所 | `result(task)` で受けたとき |
| --- | --- |
| 構文の `scope` | `panic` は残りの子を取り消し、`scope` の外へ伝わる。`Err` としては受け取れない |
| `timeout`、`race`、`first_ok`、`retry` に渡した関数 | `panic` は呼び出し側へ伝わる |
| `with_task_scope_options` の中の `jobs.spawn` | `Err` の `TaskFailure` になる |

失敗しても続けたい処理は、子が `Result` を返すように書く。`panic` を値として記録する必要がある場合だけ `with_task_scope_options` を使う。

**ハンドルの消費。** `Task<T>` は回収権を持つ不透明な一意所有値である。別の束縛への移動、格納、`join`、`result` は同じ回収権を移す。処理系は移動後の元の束縛の利用を型検査で拒否する。実行中に回収済みのハンドルを検出した場合は `AsyncErrorKind.InvalidTaskState` を返す。取消しの要求 `cancel` では回収権を保持する。

**完了位置の観測。** `race_index` は有効な候補の最初に観測した完了のゼロ始まりの位置を返す。同時に完了を観測した候補では入力順を使い、失敗したタスクの完了も観測する。候補の結果を取得せず、回収権を移さず、残りのタスクも取り消さない。待機の取消しと空の候補はエラーになる。候補から所有値を取り出した後、そのタスクを `join` できる。 `T: Immutable` と `T: Shareable` を要求する結果付きの入口は従来の完了順・失敗・残候補の契約に従う。 [完了位置と所有値の回収例](../../../tests/examples/runtime_smoke/std-concurrency-task-race-index-smoke.reml)

**スコープの設定。** 期限や計測名を付けるときは、構文の `scope` の代わりに `with_task_scope_options` を使う。スコープ内で個別に回収された子は、退出時の回収から除く。

`with_task_scope_options`は、`TaskScopeOptions`を呼出し中だけ借用する。レコードの正準物理順は、`layoutIndex`順の`join_timeout`、`cancel_on_timeout`、`origin`である。

| field | 値の条件 |
| --- | --- |
| `join_timeout` | `None` は期限なし。`Some` は非負かつ正規化済みの `Duration` |
| `cancel_on_timeout` | `bool` |
| `origin` | `None`、または`string` |

不正な実行時の値（live value）は、bodyを実行せず`AsyncErrorKind.InvalidConfiguration`相当を返す。

**callbackの結果とcleanup。** callbackは`Result<T, AsyncError>`を返さなければならない。結果に応じて、次の処理を行ってから外側の`Result`を返す。

| callbackの結果 | childに対する処理 |
| --- | --- |
| 通常の `Ok` | 未回収の子が完了するまで待ち、結果を回収する |
| 親の `Err`、`panic`、取消し | 未完了の子に取消しを要求し、後始末の完了を待つ |
| 退出時に見つかった子の失敗 | 残る未完了の子に取消しを要求し、後始末の完了を待つ |
| 不正なコールバックの結果 | 未完了の子に取消しを要求し、後始末の完了を待つ |

**子の回収の照合（2026-12-01）。** MIR と LLVM AOT で、当時の公開APIを使用し、暗黙の回収・明示の `join_all`・個別の回収で子の処理が完了してから成功を返すことを確認した。正の期限を持つ `TaskScopeOptions` でも、子の処理と親の成功を観測した。 C80 の公開対照

MIR の実行器は、同期資源・タイマー・タスクの完了を待つ処理を中断し、実行可能なタスクを進める。決定的実行では、待機を続けるために必要な仮想時刻まで単調時計を進める。`join_timeout` 内に完了した子を回収し、期限を過ぎた子は `cancel_on_timeout` が真なら取り消す。取り消さず未回収の子が残れば `CleanupIncomplete` を返し、未回収件数を outcome に記録する。 N105 の対照

子のタスク状態が無効で回収できない場合は `AsyncErrorKind.InvalidTaskState` を返す。期限内に回収できず、取消し後も未完了の子が残る場合や、期限時の取消しが無効で未完了の子が残る場合は `AsyncErrorKind.CleanupIncomplete` を報告する。親の `Err` と回収未完了が重なった場合は、親の `AsyncError` の分類とメッセージを保持し、`cause` に `CleanupIncomplete` を追加する。 [エラーの分類と原因](#12-stdconcurrencytask-asyncerror-契約)

**入れ子・終了・診断。** task scopeは入れ子にできる。内側scopeの離脱・終了後には、直前の親scopeをcurrent scopeとして復元する。`end`は冪等であり、native task registryとruntime child registryは同じscope identityを一度だけ回収する。

scope終了時点で未`join` taskが残る場合、`effects.async.task_unjoined`または`effects.async.task_scope_leaked`をdiagnostics / auditに残す。

`TaskScope`は`Experimental`を既定Stageとし、正式有効化は[std.system](../system/reference.md)のcapability registryによる。

**呼出しパスと互換名。** 次を正準呼出しパスとする。対応する互換名は、M0互換aliasとしてM4 major reviewまで同じschemeへforwardする。

| 正準呼出しパス | 対応する互換名 |
| --- | --- |
| `restart_strategy.*` | `RestartStrategy.*` |
| `task_scope.*` | `TaskScope.*` |

**すべての離脱経路に共通する責務。** 通常のreturn（normal return）、bodyのエラー（body error）、panic、join timeout、cancelのいずれでも、scopeが所有するchildをterminal stateへ進める。待ち手だけが戻りchild workが継続する状態を、structured concurrencyの成功とはしない。

`join`と`result`の失敗分類、cleanup failureの公開名、scopeの生成・所有と全離脱経路、Stage / capabilityや互換名との接続は実行台帳F410・F422で照合する。公開契約の宣言、保存fixtureの結果、engine / targetごとの実行証拠を分けて確認する。

## 10. `std.concurrency.task`: 高度な非同期パターン

次の宣言断片は、非同期パターンと、`retry` の設定に用いる型の公開契約を示す。

```reml
fn retry<T>(work: () -> Result<T, AsyncError>, policy: RetryPolicy) -> Result<T, AsyncError>   // scheduler、io.timer と work の効果

type RetryPolicy = {
  max_attempts: u32,
  backoff: BackoffStrategy,
  should_retry: fn(AsyncError) -> bool,
}

enum BackoffStrategy = Linear(Duration) | Exponential { base: Duration, max: Duration } | Custom(fn(u32) -> Duration)
```

各パターンの結果・失敗・取消条件は、次の契約に従う。

| 操作 | 契約 |
| --- | --- |
| `timeout`（§9） | 期限までに終われば値を `Ok` で返す。過ぎれば処理を取り消し、後始末を待ってから `Err` を返す。[§12のAsyncError契約](#12-stdconcurrencytask-asyncerror-契約)の`AsyncErrorKind.Timeout`と統合し、diagnosticsでは`async.timeout`を正準コードとする |
| `retry` | `work` を呼び、`Ok` ならその値を返す。`Err` なら `should_retry` にエラーを渡し、`true` のときだけ、待ってからもう一度呼ぶ。`false` のとき、または `max_attempts` 回呼んだときは、最後の `Err` を返す。`max_attempts` は最初の1回を含む。0なら `work` を呼ばず、`InvalidConfiguration` の `Err` を返す |

`retry` が次に `work` を呼ぶまで待つ時間は、`backoff` で決める。`n` は、それまでに失敗した回数で、1から始まる。

| `backoff` | 待つ時間 |
| --- | --- |
| `Linear(step)` | `step` の `n` 倍 |
| `Exponential { base, max }` | `base` から始めて失敗のたびに2倍にする。`max` を超えない |
| `Custom(f)` | `f(n)` の結果 |

負の時間は0として扱う。最後の失敗の後は、`should_retry` と `Custom` の関数を呼ばず、待たない。

```reml
use std.concurrency.task as Task
use std.time.duration as Duration

fn fetch() -> Result<string, AsyncError> = Task.timeout(Duration.seconds(2), () => "本文")

fn main() -> int {
  let policy: RetryPolicy = {
    max_attempts: 3,
    backoff: BackoffStrategy.Exponential { base: Duration.from_millis(100), max: Duration.seconds(1) },
    should_retry: error => match error.kind with | AsyncErrorKind.Timeout -> true | _ -> false,
  }
  match Task.retry(fetch, policy) with
  | Ok(text) -> println(text)
  | Err(error) -> println(error.message)
  0
}
```

二つの結果を合わせる処理は `scope` と `join` で、最初の完了を選ぶ処理は `race` で書く。専用の関数は設けない。

## 11. `std.concurrency.task`: ExecutionPlan / DSL orchestration

次の宣言断片は、実行設定と資源制限に関する9型・9関数を示す。設定値、正規化結果、公開失敗の契約は後続の説明に従う。

```reml
type ExecutionPlan = {
  strategy: ExecutionStrategy,
  error: ErrorPropagationPolicy,
  scheduling: SchedulingPolicy,
  backpressure: BackpressurePolicy,
}

enum ExecutionStrategy = Serial | Parallel { max_concurrency: Option<int> } | Streaming
enum ErrorPropagationPolicy = FailFast | Isolate { circuit_breaker: Option<Duration> } | Retry { policy: RetryPolicy }
enum SchedulingPolicy = Auto | Explicit(SchedulerHandle)

type ExecutionPlanDigest = ExecutionPlan

type ResourceLimitSet = {
  memory: Option<MemoryLimit>,
  cpu: Option<CpuQuota>,
  annotations: Map<string, Json>,
}

opaque type MemoryLimit

type MemoryLimitResolved = {
  declaration: MemoryLimit,
  hard_bytes: int,
  soft_bytes: Option<int>,
}

enum ResourceLimitError =
  ZeroOrNegative
  | PercentageOutOfRange { min: float, max: float }
  | MissingBaseline
  | ExceedsPhysicalMemory { requested: u64, available: u64 }
  | SchedulingOverflow { requested: u16, available: u16 }

fn cpu_quota.cores(cores: int) -> Result<CpuQuota, ResourceLimitError>
fn cpu_quota.fraction(share: float) -> Result<CpuQuota, ResourceLimitError>
fn cpu_quota.milli_cores(milli_cores: int) -> Result<CpuQuota, ResourceLimitError>
fn cpu_quota.normalize(quota: CpuQuota, logical_cores: int, scheduler_parallelism: int) -> Result<CpuQuotaNormalized, ResourceLimitError>
fn memory_limit.hard(bytes: int) -> Result<MemoryLimit, ResourceLimitError>
fn memory_limit.mebibytes(mebibytes: int) -> Result<MemoryLimit, ResourceLimitError>
fn memory_limit.relative(percent_of_physical: float) -> Result<MemoryLimit, ResourceLimitError>
fn memory_limit.relative_effective(percent_of_effective: float) -> Result<MemoryLimit, ResourceLimitError>
fn memory_limit.resolve(limit: MemoryLimit, total_physical: Option<int>) -> Result<MemoryLimitResolved, ResourceLimitError>
fn memory_limit.resolve_with_environment(limit: MemoryLimit, total_physical: Option<int>, environment_limit: Option<int>) -> Result<MemoryLimitResolved, ResourceLimitError>
fn resource_limit_set.new(memory: Option<MemoryLimit>, cpu: Option<CpuQuota>) -> ResourceLimitSet
```

**schedulerの選択。** `SchedulingPolicy`のtagとpayloadは次のとおりである。

| constructor | tag | payload |
| --- | --- | --- |
| `Auto` | `0` | なし |
| `Explicit` | `1` | 登録済みの`SchedulerHandle`を、値を所有するpayloadとして保持する |

`Explicit`のpayloadを、未宣言の`SchedulerConfig`で置き換えない。

**周辺の入力値とsnapshot。** streamとscopeに関する公開値の生成・所有条件は次のとおりである。

| 型 | 生成・所有条件 |
| --- | --- |
| `StreamBatch<T>` | `request`だけが生成するimmutable opaque snapshot。5 getterで観測し、raw record literalでは構築できない。itemsを所有し、元streamの破棄後もsnapshot値を保持する |
| `TaskScopeOptions` | 利用者構築可能なnominal readonly input record |
| `TaskScope` | 構文の`scope 名前`と`with_task_scope_options`だけが生成する。callbackと`task_scope.*`はscopeをborrow-useする |

**実行設定と監査snapshot。** `ExecutionPlan`は、DSL / execution graph実行におけるasync側の正準設定面である。`PlanRunOptions`からこの構造を参照する。

`ExecutionPlanDigest`は、現行v1では`ExecutionPlan`と同じ4 fieldを値として保存する監査snapshot aliasである。runtime内部のscheduler handleやmutable identityは含めない。同じ4 fieldを保存するaliasと、handleを含めないsnapshotをどう対応させるかは未確定である。実行台帳F411・F423で継続照合する。

**資源宣言と正規化結果。** `MemoryLimit`は、内部表現を公開せず、値を所有する公開型（opaque owned value）である。[internal.resource](../internal.md)の4 variantの意味論をprovider内部に保持する。`MemoryLimitResolved`の整数fieldは正値を要求し、正規化operationだけが生成する。

資源APIの入力条件は次のとおりである。

| 操作 | 入力条件 |
| --- | --- |
| `hard`、`mebibytes`、`cores`、`milli_cores` | 公開`int`の0・負値・表現範囲外を`ResourceLimitError`へ返す |
| `memory_limit.relative` | 物理メモリ基準。有限な0.01以上1.0以下を受理する |
| `memory_limit.relative_effective` | 実行環境基準。有限な0.01以上1.0以下を受理する |
| `cpu_quota.fraction` | 有限な0.05以上1.0以下だけを受理する |
| `resolve` | 物理メモリのバイト数を受け取る。割合の計算に必要な基準値が欠けていれば `MissingBaseline` を返す |
| `resolve_with_environment` | 物理メモリのバイト数と環境上限を受け取り、小さい方を実行環境基準にする。`environment_limit = None` は環境からの上限がないことを指定する。`Some` はいずれも正値を要求する |
| `normalize` | 論理コア数とスケジューラの並列幅を正値として検証する。割合指定は並列幅を分母とし、積の端数を切り上げて枠数にする |

物理メモリが16 GiBで環境上限が4 GiBの場合、25%は物理メモリ基準で4 GiB、実行環境基準で1 GiBになる。絶対値を指定する場合は、たとえば `memory_limit.mebibytes(512)` を使う。スケジューラの並列幅が6の場合、CPUの25%は2枠になる。

`ResourceLimitSet`は、利用者構築可能なreadonly inputである。`resource_limit_set.new`で省略された`annotations`は空Mapになる。`ResourceLimitError`のvariantとpayloadは、`internal.resource`と一致させる。

**設定の失敗と共有境界。** 次の不正な設定は、`AsyncErrorKind.InvalidConfiguration`とする。

- `ExecutionStrategy.Parallel({ max_concurrency: Some(0) })`。
- `RetryPolicy.max_attempts = 0`（`retry` を呼んだとき）。
- 不正なwatermark設定。

CLI、型付き実行計画、Wasmtimeの実行ホストは同じ正規化規則を使う。MIRの型付き実行計画は、正規化したメモリ上限を計画内で計上する割り当ての予算に適用する。外側の予算も適用される。現在のMIRの計画ランナーは直列でノードを実行するため、CPUの上限を解決した上で実行枠を1とする。監査には宣言、分母とその出所、換算後の値、外側の予算を適用した値を記録する。

MIRはグラフ本体とノード関数が要求するCapabilityのIDとStageを、最初のノードを開始する前に検査する。付与がないときは `execution.capability.denied`、付与されたStageが低いときは `execution.capability.stage_insufficient` を使う。未対応の実行設定は `execution.graph.setting_unsupported` を返し、診断に設定項目・要求値・指定値を保持する。

グラフの失敗は `execution.graph.diagnostic` の監査イベントに診断コード・グラフID・段階を記録する。実行前の段階は `preflight`、ノード実行中は `execute` とする。実行中の資源上限違反では、停止したノード、資源、実効上限と観測値を記録する。グラフのメモリ上限は、グラフ内で計上済みの割り当て量と、拒否した割り当てを含めた観測値をバイト単位で記録する。`plan.run` の呼び出し元が `BudgetExceeded` を処理した場合も監査から参照できる。

高度APIの結果・取消、planのfieldとsnapshot、数値境界・失敗payload、正規化とconsumerへの接続はF411・F423で照合する。公開契約の宣言、保存fixtureの結果、engine / targetごとの実行証拠を分けて確認する。

## 12. `std.concurrency.task`: `AsyncError` 契約

`AsyncError`は本章の公開エラー面であり、runtime / actor / channel / timerの失敗を同じ語彙へ正規化する。次の宣言片は、エラー本体、原因リンク、発生源、分類を示す。

```reml
type AsyncError = {
  kind: AsyncErrorKind,
  message: string,
  span: Option<Span>,
  cause: List<AsyncErrorLink>,
  metadata: Map<string, Json>,
}

type AsyncErrorLink = {
  kind: AsyncErrorKind,
  message: string,
  origin: AsyncErrorOrigin,
  span: Option<Span>,
  metadata: Map<string, Json>,
}

enum AsyncErrorOrigin = Task | Channel | Actor | Scheduler | Timer | Capability(string) | Ffi | Config | External(string)
enum AsyncErrorKind =
  TaskFailure
  | Cancelled
  | Timeout
  | RuntimeUnavailable
  | InvalidConfiguration
  | CodecFailure
  | Backpressure
  | ChannelEmpty
  | ChannelClosed
  | InvalidChannelState
  | ActorStopped
  | InvalidTaskState
  | InvalidStreamState
  | ResourceLimitExceeded
  | CleanupIncomplete
```

**エラーの分類。** frontend、canonical manifest、MIR engine、runtimeは、宣言に挙げた15分類を同じ正準集合として扱う。本文で区別する条件は次のとおりである。

| 分類 | 表す条件 |
| --- | --- |
| `Backpressure` | 容量超過 |
| `ChannelEmpty` | Actor互換受信やチャネルを供給元とするストリームで、一度の確認では値を取得できない |
| `ChannelClosed` | channelのclose後 |
| `Invalid*State` | handleまたはstate遷移の違反 |
| `ResourceLimitExceeded` | 上限違反 |
| `CleanupIncomplete` | scope終了処理の未完了 |

`ResourceLimitExceeded`と`CleanupIncomplete`は、上限違反とscope終了処理の未完了という分類を、文字列だけに縮約せずに伝える。

**原因列と発生源。** `cause`は、原因となったエラーを逆時系列の因果列として保持する。各要素の`AsyncErrorLink.origin`により、scheduler / actor / capability起点を識別できるようにする。`origin`は原因リンクのfieldであり、エラー本体とは分けて読む。

**診断への連携。** `AsyncError`は[`std.system`](../system/reference.md)への射影を前提とする。`metadata["diagnostic_id"]`を持つ場合は、診断の重複を避ける。公開診断型と変換の共通契約は[`std.errors`](../errors/reference.md)、本章のdiagnosticsへの統合は[§16](#16-stdconcurrencytask-asyncerror-の診断統合)を参照する。

原因を合成する際の順序、`origin` / `span` / `metadata`の情報保存、診断への変換と`diagnostic_id`による重複回避の詳細は、実行台帳F412・F423で継続照合する。宣言のfieldが揃うことと、各生成経路で情報が保存されることを分けて確認する。

## 13. `std.concurrency.task`: Fiber / Thread 効果

`Thread`効果は、協調スケジューラ上の軽量fiberを表す。OSスレッドとは区別する。この効果のtagは`fiber`、StageはExperimental、realmは`runtime.fiber`である。次の設計上の署名表は、不透明なハンドル`Fiber<T>`と、正準operation名`spawn` / `yield` / `join`の集合を示す。そのまま入力するRemlプログラムではない。

```reml
type Fiber<T>

effect Thread : fiber stage Experimental {
  spawn: fn(thunk: fn() -> T) -> Fiber<T>
  yield: fn() -> ()
  join: fn(fiber: Fiber<T>) -> T
}
```

**操作の表記と実行前提。** 個別の操作は、[E.2.7の表記](../../../spec/control/suspended-computation.md#thread_effect_fibers)に従い、`perform Thread::spawn(...)`、`perform Thread::yield(())`、`perform Thread::join(...)`と表す。これらは次の実行基盤を前提とする。

- fiberごとに保持するEffectStack（fiber-local EffectStack）。
- 実行可能なfiberの待ち行列（runnable queue）。

未登録の環境では、`runtime.fiber` capabilityの不足として拒否する。`runtime.fiber`が利用できない場合は`effects.contract.stage_mismatch`を報告し、Thread operationは実行時失敗として停止する。

**ハンドルと回収。** `Fiber<T>`は内部表現を公開しない不透明ハンドルであり、結果スロットを保持する。joinされないまま残ったfiberの回収方針とdrop契約は、runtime実装と整合させる。

**実装との照合。** 原因列と診断への射影・重複回避は[§12](#12-stdconcurrencytask-asyncerror-契約)と[§16](#16-stdconcurrencytask-asyncerror-の診断統合)を参照する。本節の宣言片の構文と`T`の束縛、`Fiber<T>`の提供境界・回収契約は、実行台帳F412・F424でF99・F34等と照合を継続する。

## 14. `std.concurrency.actor`: Actor / Mailbox / Transport {#std-concurrency-actor}

次の宣言片は、actorの参照・実行基盤・callback contextの型と、生成、送信、要求/応答（request/reply）、監視、transport登録の公開契約を示す。

```reml
type ActorId = Uuid
type ActorRef<Message>
type ActorSystem
type ActorContext
type ReplyTo<Reply>
type TransportHandle

fn spawn_actor<Message, State>(system: ActorSystem, init: fn() -> State, on_message: fn(Message, State, ActorContext) -> ()) -> Result<ActorRef<Message>, AsyncError> // `effect {io.async}`
fn tell<Message>(target: ActorRef<Message>, message: Message) -> Result<(), AsyncError>            // `effect {io.async}`
fn ask<Message, Reply>(target: ActorRef<Message>, make_message: fn(ReplyTo<Reply>) -> Message, timeout: Duration) -> Result<Reply, AsyncError> // `effect {io.async, io.timer}`
fn ask_with<Message, Reply, Output>(target: ActorRef<Message>, make_message: fn(ReplyTo<Reply>) -> Message, decode_reply: fn(Reply) -> Result<Output, AsyncError>, timeout: Duration) -> Result<Output, AsyncError> // `effect {io.async, io.timer}`
fn reply<Reply>(target: ReplyTo<Reply>, value: Reply) -> bool // `effect {io.async}`
fn stop(context: ActorContext) -> Result<(), AsyncError> // `effect {io.async}`
fn link(l: ActorRef<Any>, r: ActorRef<Any>) -> Result<(), AsyncError>                              // `effect {io.async}`
fn monitor(actor: ActorRef<Any>) -> ExitStatus                                                     // `effect {io.async}`
fn register_transport(system: &ActorSystem, transport: TransportHandle) -> Result<(), AsyncError>  // `effect {io.async, audit}`
```

**送信と要求/応答。** actor参照を使う入口は次のように区別する。

| 入口 | 役割と型の境界 |
| --- | --- |
| `tell` | `ActorRef`向け送信の正準名。現行registryの`std.concurrency.actor.send`は`DslSender<T>` channel向けであり、同名で型だけを差し替えない |
| `ask` | 実行時に要求専用の `ReplyTo<Reply>` を作って `make_message` に渡し、actorが返した `Reply` を届ける |
| `ask_with` | 受理した返信に変換関数を1回適用し、その結果を届ける |
| `reply` | 返信を受理したら `true`。一度返信した、期限が過ぎた、またはactorが停止した場合は `false` |
| `stop` | ハンドラ内で自分のactorを停止し、未確定の要求を終了させる |

`ask` と `ask_with` は、呼び出した時点で期限を計り始め、返信まで待つ。返信順が要求順と異なる場合も、それぞれの値は元の要求を待つ呼び出しに届く。返信を受理する前に期限が過ぎると `Timeout`、actorが停止すると `ActorStopped` を [§12の `AsyncError`](#12-stdconcurrencytask-asyncerror-契約) で返す。返信を受理した後の重複返信や、期限切れ・停止後の遅延返信は、確定した結果を変えない。期限切れ後もハンドラは処理を続けられる。処理の完了だけを待つ場合は `Unit` の返信を使う。

**公開値の所有と寿命。**

| 公開値 | 所有・利用・終了の契約 |
| --- | --- |
| `ActorSystem` | runtime factoryだけが生成する、内部表現を公開しない一意な所有者（opaque unique owner）。暗黙copy/cloneを禁止し、scope離脱時はversioned dropでregistryから除去する。null、異種token、二重解放、解放後利用はfail closedにする |
| `ActorRef<Message>` | actor本体を所有しない、clone可能なmailbox参照。参照dropだけでactorを停止しない。`Message`型が異なる参照間の暗黙変換を禁止し、actor停止後の送信とrequestは`AsyncError`にする |
| `ActorContext` | メッセージ処理関数（handler callback）の呼出し中だけ有効な、借用するcapability（borrowed capability）。literal構築、clone、callback外への保存、別taskへの持出しを許さない |
| `ReplyTo<Reply>` | 要求ごとにランタイムが作る内部表現非公開の返信先。複数箇所から参照しても、同じ返信先が受理する値は最初の1件 |

`ActorSystem`は、[`std.system`](../system/reference.md)で扱うruntime capability tokenのうち、`"runtime.async"`と`"runtime.actor.mailbox"`を必須とする。未登録なら`AsyncErrorKind.RuntimeUnavailable`を返す。

**mailbox設定とtransport。** mailboxの高水位・低水位、`ask_timeout`、overflow policyは、actor system configの正準設定とする。これらのmailbox設定の変更は監査対象である。

分散transportは`DistributedActor`と`SecurityCapability::Network`を要求する。暗号化されていないtransportは、少なくともwarningを出す。

### 14.1 representative note

**実装時点の記録。** 次の表は、frontend、MIR、nativeへの接続を記録した各時点の履歴である。

| 時点・段階 | 対象 | 記録された範囲 |
| --- | --- | --- |
| 2026-03-27・frontend binding | `std.concurrency.actor.create_channel`、`send`、`receive`、`channel_metrics`、`snapshot_channel_metrics` | 安定公開面として受理する |
| 2026-08-24・G5 | `ActorRef` / `ActorSystem`、`spawn_actor` / `tell` / `ask` / `ask_with`のMIR representative | handlerをmessageごとに一度だけ呼び、`ask_with` decoderも一度だけ評価する |
| 2026-09-10・P50 | `in_memory_system`、`ask`、`ask_with`のcanonical native ABI | messageをReml ownerのretain/releaseを保つgeneric carrierで運び、`ask_with`は`ask`の成功payloadにdecoderを一度だけ適用する |
| 2026-09-10・P50後続slice | `spawn_actor` / `tell`のcanonical native ABI | initializerをspawn時に一度だけ、handlerをmessageごとに一度だけ呼ぶ。callback、state、messageのReml ownerをactor mailboxの寿命と同期する |

**ローカルの要求と応答。** actorが受理した各メッセージについて、ハンドラを1回呼び出す。ハンドラは処理を終えてから `()` を返す。待っている間も、別のactorの処理は進む。各要求の結果は、ハンドラが返信先に渡した値で確定する。分散通信での再送や重複実行はtransportの契約で定める。 [型付き返信先を使う書籍例](../../../docs/books/programming/examples/V10/runnable/actor_callbacks_ask.reml)

**公開条件と監査。** native C FFIのcallback bridgeはG6/G7で別途監査する。MIR対応をnative対応とみなさない。次段のAPIがruntime内部に先行して存在しても、監視関係や終了通知に接続する前に、成功を返してはならない。`link` / `monitor`は、公開条件が揃うまでfail closedとする。

**実装との照合。** 上の履歴と現在の経路について、handlerの完了、request/replyのcorrelation、公開値の寿命・失敗分類・capabilityの対応を実行台帳F413・F424で照合する。

### 14.2 channel representative contract

次の宣言片は、codecと送受信の端点（endpoint）の型、およびchannelの生成・送受信・終了の契約を示す。

```reml
type Codec<S, R>
type DslSender<T>
type DslReceiver<T>

fn create_channel<S, R>(capacity: int, codec: Codec<S, R>) -> Result<(DslSender<S>, DslReceiver<R>), AsyncError>
fn send<T>(sender: DslSender<T>, message: T) -> Result<(), AsyncError>
fn receive<T>(receiver: DslReceiver<T>) -> Result<T, AsyncError>
fn close_channel<T>(sender: DslSender<T>) -> Result<(), AsyncError>
```

**endpointとcodec。** `DslSender<T>`と`DslReceiver<T>`は、runtimeだけが生成する、内部表現を公開しない固有の型を持つendpoint（opaque nominal endpoint）である。公開`id` fieldやrecord literalからの偽造を禁止する。

| endpoint | 複製と利用の契約 |
| --- | --- |
| `DslSender<T>` | clone可能なsender |
| `DslReceiver<T>` | 複製できないreceiver（move-only）。単一consumerとする |

`Codec<S,R>`の最終形は、符号化と復号（encode/decode）の型を保持し、内部表現を公開しないcodecである。typed factoryが未公開の現段階では、`"identity"`文字列入力をM4までの互換面として維持する。factoryとcarrierが接続される前に、aliasだけを削除しない。

**capacityとpollの結果。** capacityは、正の有限値として実効化する。満杯・空・close後の結果は、次のように区別する。エラー分類は[§12の`AsyncError`](#12-stdconcurrencytask-asyncerror-契約)に従う。

| 条件 | 公開の `send` / `receive` | 決定的な一回poll経路 |
| --- | --- | --- |
| 満杯のsend | 空くまで待つ | `Backpressure` |
| 空でopenなreceive | 届くまで待つ | `ChannelEmpty` |
| closedで空のreceive | `ChannelClosed` | `ChannelClosed` |

満杯・空・close後の結果を、黙示的なdrop、成功、値`0`へ置き換えてはならない。codecを実装しないengineは、identity codecへ黙って切り替えず（silent fallbackせず）、`CodecFailure`またはoperation unsupportedを返す。

**実装laneと互換面。**

| lane・時点 | carrierと接続範囲 | codecの範囲 |
| --- | --- | --- |
| historical MIR/native互換lane | 単一channel handle。このhandleを正準`(DslSender<S>, DslReceiver<R>)` tupleの実装証拠として扱わない | 文字列`"identity"`で構成する。それ以外は`CodecFailure`で拒否する（fail closed） |
| 2026-09-10・P50 | 正準`create_channel`、`send`、`receive`、`close_channel`を、既存のtyped sender/receiver endpointとtuple producerへ接続した | 現段階では互換`"identity"`だけを受理し、それ以外は`AsyncError`へfail closedにする |

historical channel handleは、専用domainの登録制tokenである。versioned release/dropでchannel stateを破棄し、null、異種token、二重解放、解放後のsend/receive/close、channel解放後のmetrics snapshotはfail closedにする。

決定的MIR engineは、一回pollしても解消しないfull/empty-open pendingを、それぞれ`Backpressure` / `ChannelEmpty`の構造化errorへ射影する。値`0`や空成功にはしない。再pollのためにschedulerが待機中の処理を起こす仕組み（wake）は、G6の担当範囲で扱う。

**namespaceの移行。** `std.concurrency.actor.create_channel/send/receive`は、2026-08-24時点の互換公開面である。`send`の引数は`ActorRef`ではなく`DslSender<T>`である。channel専用namespaceへ移行する場合は、互換alias、edition note、正負fixtureを同時に用意してから行う。

### 14.3 channel metrics型契約

次の宣言片は、観測用のlabel、収集設定、購読用handle、snapshotと、それらを扱う2つのAPIを示す。

```reml
type ChannelId = string

type ChannelMetricOptions = {
  collect_dropped_messages: bool,
  collect_producer_latency: bool,
  collect_consumer_latency: bool,
  collect_throughput: bool,
}

type Measurement<T> = Measured(T) | Disabled | NoSamples

type ChannelMetricsHandle

type ChannelMetricsSample = {
  queue_depth: int,
  dropped_messages: Measurement<int>,
  producer_latency_p95: Measurement<Duration>,
  consumer_latency_p95: Measurement<Duration>,
  throughput_per_sec: Measurement<float>,
  observed_at: Timestamp,
}

fn channel_metrics<T>(receiver: DslReceiver<T>, channel_id: ChannelId, options: ChannelMetricOptions) -> Result<ChannelMetricsHandle, AsyncError> // `effect {io.async, metrics}`
fn snapshot_channel_metrics(metrics: ChannelMetricsHandle) -> Result<ChannelMetricsSample, AsyncError> // `effect {io.async, metrics}`
```

**公開値の役割と寿命。**

| 公開値 | 契約 |
| --- | --- |
| `ChannelId` | runtime resource identityではなく、利用者が指定する非空の観測label。現行`string` aliasを維持し、空文字、埋込みNUL、実装上限を超えるlabelは`channel_metrics`で拒否する |
| `ChannelMetricOptions` | 4項目が必須の不変レコード。項目ごとに独立して収集を切り替える。未対応の実行系は有効な計測を要求された場合にエラーを返す |
| `ChannelMetricsHandle` | metricの購読を所有し、内部表現を公開しない一意なhandle（opaque unique handle）。暗黙copy/cloneは禁止し、drop時に購読を解除する。channel自体は所有しない |
| `ChannelMetricsSample` | 独立して値を所有する、変更不能なsnapshot（owned immutable snapshot）。handle解放後も有効。record literalも許可するが、観測由来であることはruntime生成値だけが保証する |

**生成時の引数。** `channel_metrics`の公開署名は、receiver、label、optionsの3引数である。公開生成手段のない内部`ExecutionMetricsScope`を要求しない。観測scopeとの関連付けは、runtime内部で行う。

**値と時計。** `queue_depth` は照会時にキューに残る件数を返す。レイテンシとスループットは単調時計を使い、`observed_at` はスナップショットを作った時点の実時間を返す。 [時計の共通契約](../time/reference.md)

| 収集対象 | 実測値 | 標本不足になる条件 |
| --- | --- | --- |
| 送信・受信のp95 | 成功した送信・受信ごとに、操作開始からキューの更新までの時間を記録する。各購読について直近256件までを小さい順に並べ、95パーセンタイルの順位を切り上げて選ぶ | 対象の操作が成功した標本がまだない |
| スループット | 購読開始から取り出した件数を経過秒数で割る。観測時間があり、取り出しが0件なら `Measured(0.0)` | 単調時計の経過時間がまだない |
| 廃棄数 | 購読開始からチャネルが処分したメッセージを数える。廃棄0件は `Measured(0)`。呼び出し側へ値を返した送信失敗は廃棄数に含めない | 該当なし |

無効にした項目は `Disabled`、標本不足は `NoSamples` を返す。数値の集計には `Measured(value)` の値を使い、保存と表示ではそれぞれのケースを保つ。

**実装時点の記録。** 2026-09-10 P50で、`channel_metrics`はtyped receiverを弱参照するRC管理済みunique handleへ接続した。`snapshot_channel_metrics`はそのhandleをborrow-useし、6 fieldを正準順で持ち、独立して値を所有するsampleを返す。zero `Duration`を`{seconds, nanos}`、wall-clock `Timestamp`をtime runtimeと同じinternal carrierで表す。stale・異種・解放済みhandleは`AsyncError`へfail closedにする。historical runtimeの4 field placeholderを、正準6 field snapshotとして扱わない。

**実装との照合。** endpointの所有とpoll/codec、metric設定の実効化、snapshotの寿命と時刻carrierについて、実行台帳F414・F425で照合を継続する。

## 15. `std.concurrency.task`: `RunConfig.extensions["time"]` と timeout 統合

**時計の提供元。** `std.concurrency.task`は、timeout / sleep / scheduler deadlineの判定に、[`std.time`](../time/reference.md)の`ClockProvider`を利用する。このproviderの実行環境への導入とgate判定は、[std.system §28 `std.system.runtime`](../system/reference.md#28-stdsystemruntime-time-provider-注入)と読み合わせる。

**設定の優先順位。** `RunConfig.extensions["time"]`が指定されている場合、async実行基盤は、指定されたtime設定を最優先で解釈する。環境変数ベースの時計初期化より先に適用する。

**期限への正規化。** `sleep`と`timeout`は、次の順に期限を計算し、共通のdeadline経路へ揃える。

1. `instant_now() + duration`を計算する。
2. `sleep_until(deadline)`と同じdeadline経路へ正規化する。

time設定の適用と、`sleep` / `timeout`から共通のprovider・deadlineへ到達する経路の対応は、実行台帳F415・F425で継続照合する。時計コンテキストの共有とtimeoutの記録は、続く[§15.1](#151-asynctimecontext)と読み合わせる。

### 15.1 `AsyncTimeContext`

`AsyncTimeContext`は、task scope / scheduler / timeoutが共有する時計コンテキストである。次の宣言片は、時計の提供元、動作mode、profileを保持する構造を示す。

```reml
type AsyncTimeContext = {
  clock_provider: ClockProvider,
  mode: ClockMode,
  profile: Option<string>,
}
```

**modeの利用場面。**

| `ClockMode` | 利用場面 |
| --- | --- |
| `System` | 通常実行 |
| `Virtual` | CI / E2E / 決定的なtest（deterministic test）向けの高度経路 |
| `Manual` | CI / E2E / 決定的なtest（deterministic test）向けの高度経路 |

**timeoutの記録。** timeout失敗は、[§12の`AsyncErrorKind.Timeout`](#12-stdconcurrencytask-asyncerror-契約)へ正規化する。診断（diagnostics）と監査（audit）の双方に、`limit`、`waited`、`origin`を残す。

**実装との照合。** time設定の適用、共通deadlineへの接続、時計コンテキストの共有と失敗時の記録は、実行台帳F415・F426で照合を継続する。

## 16. `std.concurrency.task`: `AsyncError` の診断統合

`AsyncError`の生成・保持と、公開診断への変換（射影）・表示は、次のように役割を分ける。公開診断型と`IntoDiagnostic`の共通契約は、[`std.errors`](../errors/reference.md)を参照する。

| 対象 | 担当・責務 |
| --- | --- |
| `AsyncError`の生成・伝播 | 本章で扱う |
| 診断公開面への射影 | [`std.system`](../system/reference.md)が担当する |
| supervisor / scheduler / execution plan由来の詳細metadata | 本章で保持し、CLI/LSP側の表示形式はdiagnostics / tooling guideに委ねる |

次の宣言片は、公開診断に格納する非同期処理用の拡張（async拡張）を示す。

```reml
type AsyncDiagnosticExtension = {
  kind: AsyncErrorKind,
  origin: AsyncErrorOrigin,
  metadata: Map<string, Json>,
  cause_chain: List<AsyncErrorLink>,
}
```

**変換時の処理。** `IntoDiagnostic`実装は、`Diagnostic.extensions["async"]`に`AsyncDiagnosticExtension`を格納する。公開`Diagnostic`の`primary`は必須の`Span`である。変換時に`primary`へ設定する位置が得られない場合は、合成Span規約に従って補う。

**診断コード。** 既定値、timeoutの正準コード、旧コードの扱いは次のとおりである。

| 対象 | `code`の契約 |
| --- | --- |
| 既定値 | `async.error.<kind>` |
| timeout | `async.timeout`を正準とする |
| 旧`async.error.timeout` | 互換エイリアスとして扱う |

`Diagnostic.extensions["async"].cause_chain`と同じ原因列を、`AuditEnvelope.metadata["async.cause_chain"]`へJSON化して保持する。診断と監査の対応は、[std.errors §8.19](../errors/reference.md#819-asyncdiagnosticextension)に従う。

### 16.1 timeout metadata

**必須情報と共有キー。** timeout診断は、`waited`、`limit`、`origin`を必須情報とする。次の5キーを、診断（diagnostics）と監査（audit）の双方に残す。

| metadata key | 保持する情報 |
| --- | --- |
| `async.timeout.waited`、`async.timeout.limit` | 待機に要した時間とtimeoutの時間上限 |
| `time.clock.mode`、`time.clock.profile` | 使用する時計のmodeとprofile |
| `task.scope_id` | 関連するtask scopeの識別子 |

**時計設定の正本。** `RunConfig.extensions["time"]`が指定されている場合、その`profile`と`ClockMode`をtimeout metadataの正本とする。時計設定と共有contextは、[§15〜15.1](#15-stdconcurrencytask-runconfigextensionstime-と-timeout-統合)を参照する。

**原因列の保持と省略。** `cause_chain`が存在する場合、先頭要素は、出力を簡略にする低verbose設定でも保持する。2番目以降の要素は、監査ポリシーに従って省略してよい。

**実装との照合。** async拡張・合成Span・コード/旧alias、必須metadataの両consumerへの転写、原因列の省略範囲は、実行台帳F416・F426で照合を継続する。

### 16.2 supervisor 診断拡張

**正準コード。** supervisor系失敗には、次の3コードを使う。

- `async.supervisor.capability_missing`
- `async.supervisor.restart`
- `async.supervisor.escalation`

**共有metadata。** 次の5つのmetadataキーを共有する。各キーと情報の対応は、[std.errors §8.20](../errors/reference.md#820-timeout--supervisor-の正準キー)と読み合わせる。

| metadata key | 保持する情報 |
| --- | --- |
| `async.supervisor.id`、`async.supervisor.name` | supervisorの識別子と名前 |
| `async.supervisor.actor` | 関連するactor |
| `async.supervisor.restart_count`、`async.supervisor.strategy` | 再起動回数と再起動方針 |

**Stage差分。** Stage差分を伴う場合は、`stage_required`（要求されたStage）と`stage_actual`（実際のStage）を併記する。runtime / diagnostics側では、この情報を`effect.stage.*`語彙へも射影できるようにする。

診断の供給元、共有キーの型と未設定値、Stage語彙への対応は、実行台帳F235・F417・F427で照合する。コードとキーの宣言、診断・監査への情報保存、CLI/LSPでの表示を分けて確認する。

## 17. P30 advanced public task 境界

**公開経路。** `std.concurrency.task.spawn_supervised`と`std.concurrency.task.task_scope.spawn`は、用途を明示する深い名前空間を指定して、明示的にimport（explicit import）するdirect-public APIである。どちらもpreludeや浅い`std.concurrency`直下へ再exportしない。

**正準署名と所有。** [§9のTask / TaskScope契約](#9-stdconcurrencytask-task--taskscope-契約)に従い、署名・効果・所有を次のように定める。

| API | 正準契約 |
| --- | --- |
| `spawn_supervised` | `fn<T>(() -> T, &RestartStrategy, &SchedulerHandle) -> Result<Task<T>, AsyncError>`。`scheduler`、`io.timer`、`audit` と渡した関数の効果を検査する。strategy / schedulerは借用し、関数は所有権移動とする |
| `task_scope.spawn` | `fn<T>(&TaskScope, () -> T) -> Task<T>`。`scheduler` と渡した関数の効果を検査する。scopeは借用し、生成したtaskの所有権はscopeへ登録する |

**scopeの終了とprovider接続。** scope離脱時に、scopeが所有するchildを終了状態（terminal state）へ進める保証を回避してはならない。LLVM AOTとdirect runtimeは、両APIをcanonical direct providerへ接続する。`task_scope.spawn`はchildをscope所有リストへ登録し、scope離脱時のjoin / cancel保証と同じ状態を共有する。

`TaskScope` を受け取る起動の正準名は `std.concurrency.task.task_scope.spawn` とする。

**移行元の署名（履歴）。** frontendの旧`fn<T>(T, RestartStrategy, SchedulerHandle) -> Result<Task<T>, string>`は、上の正準形への移行元を記録したものである。正準形はP50で決定しており、現在の利用時には§9と上表の署名を参照する。

**実装との照合。** supervisor診断の供給元・Stage語彙と公開APIのimport/alias、所有・全離脱のchild回収、providerと実行範囲は、実行台帳F417・F427で照合を継続する。

<a name="検証profile"></a>

## 18. 添字と区間を使った並列処理

`use std.concurrency.parallel as Par` で次の関数を利用できます。`<|` で初期化関数を渡せます。

```reml
enum ParallelError = InvalidSize | OutOfMemory | RuntimeUnavailable

fn generate<T>(count: int, init: fn(int) -> T !{read, mem, panic})
  -> Result<T[*], ParallelError> where T: Immutable, T: Shareable !{read, mem, panic, scheduler}

fn reduce_chunks<T>(
  pixels: &int[],
  chunk_size: int,
  identity: T,
  map: fn(&int[]) -> T !{read, mem, panic},
  merge: fn(T, T) -> T !{read, mem, panic},
) -> Result<T, ParallelError> where T: Immutable, T: Shareable !{read, mem, panic, scheduler}

fn reduce_range<T>(
  range: Range<int>,
  chunk_size: int,
  identity: T,
  map: fn(int, int) -> T !{read, mem, panic},
  merge: fn(T, T) -> T !{read, mem, panic},
) -> Result<T, ParallelError> where T: Immutable, T: Shareable !{read, mem, panic, scheduler}
```

`generate` は添字 `0..count` ごとに初期化関数を一度呼び、添字順に `Buffer` へ格納します。`count = 0` は空の `Buffer` を返します。`reduce_chunks` は読み取り整数スライスを先頭から `chunk_size` 要素ずつに分け、各区間を `map` へ渡します。最後の区間は短くなることがあります。全区間の結果がそろったら、入力順に `identity` から `merge` で畳み込みます。空の入力では、コールバックを呼ばずに `identity` を返します。結合順はワーカー数で変わりません。結合全体を逐次に評価しても、浮動小数点演算の丸めは区間内の計算方法に依存します。

`reduce_range` は半開区間 `start..end` を先頭から `chunk_size` 件ずつ分け、各区間の半開境界 `lo` と `hi` を `map` に渡します。`2..9` をサイズ3で分けると、境界は `(2, 5)`、`(5, 8)`、`(8, 9)` です。始端が終端以上なら空の区間として扱います。元の区間の整数列を確保せず、部分結果は `reduce_chunks` と同じ順序と失敗規則で結合します。

コールバックの効果は `read`、`mem`、`panic` の範囲とします。局所変数や局所配列を更新できます。捕捉できるのは不変な固定幅整数・float・真偽値・文字と、不変の束縛に入った `List<int>` です。ワーカーはリストを読み取り専用で共有し、呼び出しが完了するまで値を保持します。可変のモジュール束縛への参照は、間接呼び出しを含めて拒否します。スライスはコールバックの仮引数で受け取り、呼び出し中だけ読み取れます。直接呼び出しでコールバックの効果と捕捉を検査します。外部の状態更新、I/O、同期操作、効果が確定できない呼び出しは型検査で拒否します。

負の件数、正でない区間サイズ、格納できる範囲を超える件数は `ParallelError.InvalidSize`、結果領域の確保失敗は `ParallelError.OutOfMemory`、ネイティブワーカーの起動失敗は `ParallelError.RuntimeUnavailable` です。コールバックのパニックは通常のパニックとして親へ伝えます。ネイティブ実行では失敗を観測した時点で、その添字または区間以後の新規の計算を止め、実行中のワーカーを回収します。複数の計算がパニックした場合は入力順で最初のものを伝えます。生成途中の値と未使用の部分結果を親が再開する前に解放します。`map` がパニックした呼び出しの結合段階は開始しません。

MIR は添字順または区間順に逐次評価します。ネイティブ LLVM AOT は独立した添字または区間をワーカーで評価します。ネイティブ側の上限は、利用可能なホスト並列数、`REML_PARALLEL_WORKERS` で指定した正の整数、`reml run --cpu-quota` が解決した枠数のうち最小の値です。複数の呼び出しにまたがってコールバックの実行枠を共有します。不正な `REML_PARALLEL_WORKERS` の値は一枠として扱います。

[素数カウント](../../../docs/examples/parallel/prime_count/main.reml)・[マンデルブロ描画](../../../docs/examples/parallel/mandelbrot/main.reml)・[ヒストグラム](../../../docs/examples/parallel/histogram/main.reml)・[区間エラトステネスの篩](../../../docs/examples/parallel/segmented_sieve/main.reml)

## 検証プロファイルと提供範囲

この検証profileでは、有限範囲での進行性（bounded progress）と実行時の観測を扱う。

**検証対象と記録。** 初期の検証対象は、有限個のtaskとevent、容量に上限のあるFIFO channel、plain shared location、再入不可のlock（non-reentrant lock）、lexical spawn / joinに限定する。`reml.concurrency-authority/1`は、検証対象を特定する次の情報を封印（seal）する。

| 情報の種類 | sealする内容 |
| --- | --- |
| 検証対象の同一性 | source、Typed、MIR、dependency、target identity |
| taskとevent | task tree、event ordinal、source event ID |
| 共有状態と同期 | location、channel capacity、lock protection |
| 探索の範囲 | schedule bound |

**有限範囲での進行性。** `reml schedule check MODEL.json` は、宣言されたイベントモデルを検査し、`reml.schedule-check-report/1` を出力する。入力の `schema` は `reml.schedule-check-input/1` とする。`authority` に上記のモデルを、`source` に入力ファイルからのソースパスを、`source_events` にソースイベントIDから `{start_byte, end_byte}` への対応を指定する。範囲はUTF-8のバイトオフセットで、終端を含まない。ソースのSHA-256と範囲を照合する。`requests` を指定すると、各 `id` について `request_event_id` の後に `terminal_event_ids` のいずれかに到達するかを判定する。探索の入力は宣言されたモデルである。ソースのハッシュ照合は、モデルがコンパイラのTypedやMIRから得られたことを検証するものではない。

進行性の結果 `reml.bounded-progress/2` は、実行したイベントの件数を深さとして、モデルの `schedule_bound` まで到達可能な有限スケジュールを調べる。モデルに含まれるイベントの総数は上限を超えてよい。上限ちょうどの状態でも、全タスクの終了とデッドロックを先に判定する。

| 検証結果に保持する情報 | 初期profileでの値・条件 |
| --- | --- |
| assurance | `bounded_model_checked` |
| scheduler | `reml-bounded-explorer`、version `2` |
| fairness kind | `none` |
| fairness scope | `finite_all_schedules` |

安全性の判定は `safety` に、デッドロックの不在と上限内の応答は `finite_progress` の性質別の結果に記録する。

| 状況 | 判定 |
| --- | --- |
| 探索が完了し該当する反例がなかった | `no_counterexample_within_bound`。結論は記録した上限内に限る。 |
| 未終了のタスクがあり、有効な次のイベントがない | `deadlock`。応答待ちがあれば、その性質にも反例を記録する。 |
| 全タスクが終了し、発行された要求に対応する終了イベントが起きなかった | `terminal_event_missing`。要求より前の終了イベントは応答に数えない。 |
| 有効な次のイベントがある状態で上限に達し、要求が応答待ちだった | `unfinished_at_bound`。上限内の応答に対する反例になる。 |
| 時間またはメモリの上限で探索が止まった | `stopped_by` に理由を記録する。適用対象の性質は、反例がすでに得られた場合は保持し、判定が残る場合は `exploration_incomplete` とする。 |
| 応答を確認する要求が宣言されていない | 応答の性質は `not_applicable` とする。 |

`--time-limit-ms` または `--memory-limit-bytes` で探索を制限できる。メモリ上限は探索が保持する状態や経路の計上量に適用する。JSONは標準出力へ書き、`--report PATH` を指定した場合はそのファイルへ書く。有効な入力に対する終了コードは、探索完了かつ反例なしが `0`、探索完了かつ反例ありまたは安全性違反が `1`、資源による探索打ち切りが `2` となる。

**反例と実行時の補助証拠。** 公開結果の `counterexamples` は実際にたどったイベントを順に示し、タスクID、イベントID、行・列を記録する。待機中のタスクの次のイベントや、要求と対応する終了イベントの位置も参照できる。単独で封印するソース対応は `reml.concurrency-counterexample-source-map/2` を使う。

実行時の記録（runtime trace）は `reml.concurrency-runtime-trace/1`、stress runは `reml.concurrency-stress-evidence/1` で記録する。入力の `runtime_trace` と `stress_evidence` で渡した記録は照合後に `runtime_observed` に表示する。有限探索の判定は宣言されたモデルと上限から求める。

authorityと実source/Typed/MIRの対応、request後の順序、観測結果の受け渡しは、実行台帳F408・F421で照合する。

<a name="5-互換注記"></a>

## 互換と移行

次の表は、旧章・旧async系列の内容を、現在どの章で扱うかを示す。

| 整理する内容 | 統合先・参照先 |
| --- | --- |
| 旧`2-10-core-async-ffi-unsafe.md`のAsync節 | 本章で扱う |
| 旧async系列 | 公開契約の参照先を、本章の`std.concurrency`とする |
| runtime registry / Stage / securityの説明 | [std.system.runtime](../system/reference.md)参照へ整理する |
| `AsyncError`のdiagnostics射影と、report / auditの運用規約 | 射影は[std.errors.diagnostic](../errors/reference.md)へ、運用規約は[std.system.diagnostics / std.system.audit](../system/reference.md)へ委譲する |
| FFI / raw境界 | [std.interop.*](../interop/reference.md)へ分離する |
