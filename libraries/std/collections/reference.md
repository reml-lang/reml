# `std.collections`

`std.collections`は、コレクションの型と操作、および遅延列`std.collections.iter`の契約をまとめた標準ライブラリである。本章を、系列全体の概要と各APIを確認するための統合正本とする。

遅延列の性質は[§2](#2-itert-の性質)、コンテナ系列の共通方針は[§11](#11-コンテナ系列-overview)を参照する。型ごとの契約を探す場合は、§1の読み順から進める。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {write}`, `effect {read}`, `effect {panic}`, `effect {mem}`, `effect {debug}`, `effect {cell}`, `effect {rc}`, `effect {io}` |
| 正準名 | `std.collections` |
| 移行元 | `Core.Iter`, `Core.Collections.*` |
| 契約参照モジュール | `std.errors`, `std.text`, `std.system.diagnostics`, `std.errors.diagnostic`, `std.system.audit`, `std.io`, `std.path` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.errors`](../errors/reference.md), [`std.text`](../text/reference.md), [`std.concurrency`](../concurrency/reference.md), [`std.system`](../system/reference.md) |

効果タグは操作の分類を示す。個々のAPIの効果と利用条件は、その宣言・契約と§8で確認する。正式仕様という文書の位置付けと、engine・targetごとの実装・実証状況は分けて読む。

## 1. 位置付け

本章は、系列全体の概要、container群、`std.collections.iter`を一つの正本として扱う。`std.collections.iter`は`|>`パイプと親和性の高い遅延列APIである。

| 読む範囲 | 確認する契約 |
| --- | --- |
| §2〜§10 | 遅延列の生成・変換・終端、短絡、効果、generatorの低レベル境界 |
| §11 | コンテナ系列全体の共通方針と相互運用 |
| §12、§14〜§16、§20 | `List` / `Map` / `Set` / `Table` / `Slot` / `Buffer` / `ReadView` の型別契約 |
| §13 | 旧 `Vec` から `Buffer` への移行 |
| §17〜§18 | 旧 `Cell` と `Ref` の移行先 |
| §19 | 高度公開境界と`try_collect`の対応 |
| [§21 `Queue`](#21-queue) | キューの操作、空のときの結果、所有権 |

`Box<T>` は prelude の一意所有型であり、`Box.of` と `Box.unbox` を使う。所有権は §12 の `Box<T>` の契約に従う。

generatorの詳細は本章の低レベル節、非同期streamとruntimeの詳細は[`std.concurrency.stream`](../concurrency/reference.md)と[`std.system.runtime`](../system/reference.md)との境界として読む。

**節番号の読み方:** §11〜§18では、各節の中で0から節番号を付け直している。「本章§5.1」は章前半の[公開収集結果・エラー型](#51-公開収集結果エラー型)、「本章§5.2」は[Collector契約](#52-collector-契約)を指す。一方、「§14内§5」はMapの署名差分、型別節の「同§4」はその系列の公開型・基本APIを指す。番号と見出し名を合わせて確認する。

**契約と注記の読み方:** まず公開型・署名から、入力条件、返値、効果、所有権、失敗を確認する。native ABIの`owned` / `borrowed`は、物理境界で値を保持・解放する責任の説明であり、source上の消費・借用構文とは分けて照合する。実装注記は、対象の処理系・時点と検証した範囲を確認して読む。

本文のF番号は、実行台帳の照合課題を指す。公開契約との実装差や意味が未決定の箇所を追うための番号であり、未決定の一案を規則として採用したことは示さない。

**旧名と互換面:** `Core.Iter` / `Core.Collections.*`を互換aliasとしていた説明は移行履歴である。旧API終了の決定で、5.0.0の旧root互換は終了した。公開契約と相互参照は`std.collections.*`を基準にする。一方、§5.0などの`ordinary-public`互換forwarderは、それぞれの移行条件を持つ公開面である。旧`Core.*`の終了と一括して削除しない。過去のaliasや分割由来の説明は、履歴・補足として読む。

## 2. `Iter<T>` の性質

`Iter<T>`は、遅延評価される単方向列である。

| 性質 | 規則・参照先 |
| --- | --- |
| 遅延評価 | 終端操作が呼ばれるまで、列の要素生成・変換を遅延する。生成・変換・終端は§3〜§5 |
| 連結の方向 | 変換操作は左から右へ連結する |
| 短絡 | `try_fold` / `try_collect`などの短絡終端に従う。残り要素の評価と失敗の区別は§6 |
| 効果の伝搬 | 供給元やクロージャが`effect`を要求すれば、API契約に従ってそのタグを伝搬する。効果許容ポリシーは§8 |

遅延の対象は列の走査であり、API呼出しに渡す引数式を評価しないという意味ではない。

`Iter`自体はイミュータブルであり、内部バッファを持つ場合は明示的APIで要求する。この性質と、§4のアダプタが`self`を消費する契約は分けて読む。copyや再走査、内部cursor共有との対応はF259で照合し、Rust内部の共有ハンドルだけから公開の再利用規則を推測しない。

`for item in source { … }` も `Iter<T>` を消費する終端操作である。各回の本体の前に一つの要素を要求し、通常終端で完了する。`Iter<Result<T, E>>` の各要素は `Result<T, E>` の型を保つ。公開 MIR とネイティブ実行でこの反復を利用できる。初期 Wasm ターゲットでは `Iter<T>` の直接走査は利用できない。 [反復構文](../../../spec/values/expressions.md#syntax-control-flow)

## 3. 生成関数

生成関数は、要素・既存の値・状態遷移から遅延列を作る。次はAPIの宣言断片である。宣言と現在の公開入口、`range`の既定引数との対応はF261で照合する。

```reml
fn empty<T>() -> Iter<T>
fn once<T>(value: T) -> Iter<T>
fn repeat<T>(value: T) -> Iter<T>
fn from_list<T>(values: List<T>) -> Iter<T>
fn from_generator<T>(generator: Generator<T>) -> Iter<T>
fn range(start: int, end: int, step: int = 1) -> Iter<int> !{mem, panic}
fn unfold<S, T>(state: S, f: (S) -> Option<(T, S)>) -> Iter<T>
fn try_unfold<S, T, E>(state: S, f: (S) -> Result<Option<(T, S)>, E>) -> Iter<Result<T, E>>
```

| 生成方法 | 条件と結果 |
| --- | --- |
| `repeat` | 無限列を作る。`take`や`find`など、取り出す範囲を制限する操作・短絡終端との併用を前提とする |
| `range` | 整数を `start` から `step` ずつ遅延生成する。終端 `end` は含まない |
| `unfold` | 要素の要求ごとに現在の状態で `f` を呼ぶ。`Some((value, next_state))` が返ると要素を一件出して次の状態に進み、`None` が返ると反復を終える |
| `try_unfold` | 要素の要求ごとに現在の状態で `f` を呼ぶ。`Ok(Some((value, next_state)))` なら `Ok(value)` を出して状態を進める。`Ok(None)` なら終了する。`Err(error)` なら元の `Err(error)` を一度だけ出して終了する |

`unfold` と `try_unfold` は最初の要素が要求されるまで `f` の呼び出しを遅らせる。終端に達した後は、要素を再度要求しても `f` を呼ばない。`try_collect` は列に含まれる `Err(error)` で収集を打ち切る。失敗結果の `error` は `TryCollectError.Item(error)` になる。

単独の `Result` を列に入れる場合は意図に応じて書く。結果を要素として保持するには `Iter.once(result)`、呼び出し元から失敗を返すには `Iter.once(try result)` を使う。意図的に失敗を省く場合は `match` で `Ok(value)` を `Iter.once(value)` に、`Err(_)` を `Iter.empty()` に分ける。

`Iter.range(3, 10, step: 2)` は `3, 5, 7, 9`、`Iter.range(7, 1, -2)` は `7, 5, 3` を返す。刻みの既定値は `1`。正の刻みで始端が終端以上の場合と、負の刻みで始端が終端以下の場合は空になる。`step = 0` は列の構築時に `panic` する。次の値を計算したときに整数型の範囲を越える場合は、そこで反復を終了する。公開 MIR とネイティブ LLVM AOT で利用できる。 [区間篩の実行例](../../../docs/examples/parallel/segmented_sieve/main.reml)

初期Wasmターゲットで `empty`、`once`、`range`、`unfold`、`try_unfold` を使うと、対象ランタイムで利用できない操作としてコンパイル時に診断する。

自作型の走査には `std.collections.iter.IntoIter` を使う。実装は関連型 `Item` と、値を消費して `Iter<Item>` を返す `into_iter(self)` を定義する。連結リストでは残りのリストを `unfold` の状態に渡すと、次の要素を要求された時点で一つずつ分解できる。 [連結リストの例](../../../docs/examples/collections/linked_list/main.reml)

`from_generator`は、本章の`std.collections.iter.generator`節へ接続する限定入口である。生成器と基本列APIの境界を担うが、iter自体の意味論の正本は本章に残す。

## 4. 変換アダプタ

変換アダプタは`self`を消費して新しい列を返す。元の列は再利用しない。列の生成・変換の遅延と、copyや内部cursorとの対応は§2・F259を読み合わせる。次の表は署名と変換の役割を示す。

| 関数 | シグネチャ | 説明 |
| --- | --- | --- |
| `Iter.map` | `fn map<T, U>(self: Iter<T>, f: (T) -> U) -> Iter<U>` | 各要素を変換。 |
| `Iter.filter` | `fn filter<T>(self: Iter<T>, pred: (T) -> bool) -> Iter<T>` | 条件を満たす要素を残す。 |
| `Iter.filter_map` | `fn filter_map<T, U>(self: Iter<T>, f: (T) -> Option<U>) -> Iter<U>` | `Option`による変換と要素の選別。 |
| `Iter.flat_map` | `fn flat_map<T, U>(self: Iter<T>, f: (T) -> Iter<U>) -> Iter<U>` | ネストを展開。 |
| `Iter.scan` | `fn scan<T, S, U>(self: Iter<T>, state: S, f: (&write S, T) -> Option<U>) -> Iter<U>` | 状態付き変換。`U`は出力要素の型。 |
| `Iter.take` | `fn take<T>(self: Iter<T>, n: int) -> Iter<T>` | 先頭 n 件。`n <= 0`は空の列を返す。 |
| `Iter.drop` | `fn drop<T>(self: Iter<T>, n: int) -> Iter<T>` | 先頭 n 件を破棄。`n <= 0`はidentity。 |
| `Iter.enumerate` | `fn enumerate<T>(self: Iter<T>) -> Iter<(int, T)>` | 0 始まりの添字と元の要素を組にする。 |
| `Iter.zip` | `fn zip<A, B>(self: Iter<A>, other: Iter<B>) -> Iter<(A, B)>` | ペア化。 |
| `Iter.buffered` | `fn buffered<T>(self: Iter<T>, capacity: int, strategy: BufferStrategy) -> Iter<T>` | 先読みバッファ。 |
| `Iter.chunks` | `fn chunks<T>(self: Iter<T>, size: int) -> Result<Iter<List<T>>, CollectError>` | 重複なしの固定長chunkへ分割。末尾の不足要素は短いListとして返す。 |
| `Iter.windows` | `fn windows<T>(self: Iter<T>, size: int) -> Result<Iter<List<T>>, CollectError>` | 1要素ずつずらした固定長windowを返す。 |

**要素の消費:** `filter` / `filter_map`は不採用要素を消費する。`flat_map`は内側列が尽きるまで、外側の次要素を要求しない。

`filter` は入力順に候補を一つずつ判定する。判定結果が `true` の場合は元の要素を後段へ渡し、`false` の場合は候補の走査に使った一時参照を次の取得前に手放す。`take` を `filter` の前に置くと取得した候補を、後に置くと採用した要素を数える。

`enumerate` は入力から要素を一つ取り出すたびに、次の添字と組にして返す。空の入力は空の列を返す。前段の `filter` で残した要素には連続した添字がつき、後段で組を選別すると元の添字が保たれる。添字が `int` の上限を越える要素の取得は `panic` になる。公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [組み合わせの実行例](../../../docs/examples/collections/combinations/main.reml)

`map` は入力された要素を一つずつ変換する。複数の `map` を連結した場合は、その要素に対する変換を連結順に実行する。`take` が件数の上限に達すると、次の要素の取得と変換を行わない。変換関数が返す `None` は、出力要素の型が `Option` の場合に有効な要素となる。コールバックの panic は実行モードごとの規則に従う。 [実行モード仕様](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)

| 件数・容量の境界 | 規則 |
| --- | --- |
| `take`の`n <= 0` | 空列を返す |
| `drop`の`n <= 0` | 入力列に対するidentityとして扱い、要素を破棄しない |
| `chunks` / `windows`の`size <= 0` | iteratorを構築せず、`CollectErrorKind.CapacityOverflow`の`Err`として拒否する |
| `buffered`の`capacity = 0` | 禁止する。その他の挙動は`BufferStrategy`で制御する |

`drop`の件数は公開`int`で受け、native sizeへの変換は実装境界内に閉じる。`buffered`は内部確保を伴うため、`effect {mem}`を明示する。境界条件と実装経路の失敗の対応はF262で照合し、実装上の拒否だけから新しい非負制約を加えない。

`scan`の署名では、入力`T`・状態`S`と区別して出力型`U`を宣言する。これらの署名が示す型と、公開入口・callbackの受け渡しの対応もF261・F259で確認する。

## 5. 終端操作

終端操作は列を走査し、集計・判定・収集の結果を返す。次はAPIの署名と戻り値である。

| 関数 | シグネチャ | 戻り値 |
| --- | --- | --- |
| `Iter.collect_list` | `fn collect_list<T>(self: Iter<T>) -> Result<CollectOutcome<List<T>>, CollectError>` | 収集結果 + 監査情報 |
| `Iter.collect_buffer` | `fn collect_buffer<T>(self: Iter<T>) -> Result<CollectOutcome<Buffer<T>>, CollectError> !{mem, panic}` | 可変バッファと監査情報 |
| `Iter.fold` | `fn fold<T, S>(self: Iter<T>, init: S, f: (S, T) -> S) -> S` | 畳み込み |
| `Iter.reduce` | `fn reduce<T>(self: Iter<T>, f: (T, T) -> T) -> Option<T>` | 空列も扱える畳み込み |
| `Iter.all` | `fn all<T>(self: Iter<T>, pred: (T) -> bool) -> bool` | 全要素判定 |
| `Iter.any` | `fn any<T>(self: Iter<T>, pred: (T) -> bool) -> bool` | 1件でも真かの判定 |
| `Iter.find` | `fn find<T>(self: Iter<T>, pred: (T) -> bool) -> Option<T>` | 要素探索 |
| `Iter.max_with_key` | `fn max_with_key<T: Shareable, K: CollectionKey>(self: Iter<T>, key: (T) -> K) -> Option<(T, K)> !{mem, panic}` | 最良の要素とそのキー |
| `Iter.collect` | `fn collect<T, Value, C>(self: Iter<T>, builder: C, limit: int) -> Result<CollectOutcome<Value>, CollectError> where C: Collector<T, CollectOutcome<Value>, Error = CollectError>` | collectorを明示した正準収集 |
| `Iter.try_fold` | `fn try_fold<T, S, E>(self: Iter<T>, init: S, f: (S, T) -> Result<S, E>) -> Result<S, E>` | 途中失敗で短絡する集計 |
| `Iter.try_collect` | `fn try_collect<T, Value, ItemError, C>(self: Iter<Result<T, ItemError>>, builder: C) -> Result<CollectOutcome<Value>, CollectFailure<TryCollectError<ItemError, via(Collector<T, CollectOutcome<Value>> for C)::Error>>> where C: Collector<T, CollectOutcome<Value>>` | `Result`を含む列の短絡収集 |

`collect_buffer` と `max_with_key` の基本効果は `!{mem, panic}`。供給元やクロージャの効果伝搬は §2・§8 に従う。表中の他の終端操作の公開効果は純粋とする。

`find` は入力順に判定関数を呼び、最初に `true` になった要素を `Some` で返す。その時点で走査を終え、後続の要素を要求しない。空の列または全件が不一致の列では `None` を返す。公開 MIR と Darwin arm64 の LLVM AOT で提供する。

`max_with_key` は入力順に走査し、要素ごとにキー関数を一度だけ呼ぶ。`CollectionKey` の順序でキーが最大の要素と、そのとき得たキーを `Some((element, key))` で返す。同順位なら先に現れた組を選び、空ならキー関数を呼ばずに `None` を返す。浮動小数点キーでは正負のゼロは同順位で、NaN は正の無限大より後に並びすべて同順位とする。走査中は最良の組を保持する。要素はキー関数への値渡しと結果の保持に使うため `Shareable` を要求する。キー関数の `panic` は走査を中止して呼び出し元へ伝える。

第2引数に直接渡すラムダは、`&Buffer<T>` および一次元の固定長整数配列・`float` 配列の読み取り借用を捕捉できる。呼び出し中にキー関数を実行し、捕捉した借用は走査後へ持ち出せない。書き込み借用の捕捉と、借用を捕捉したキー関数の `yield` は型検査で拒否する。公開 MIR と LLVM AOT で提供する。 [隠れマルコフモデルの例](../../../docs/examples/numerics/hidden_markov_model/main.reml)

`collect_list` と `collect_buffer` は、収集した値と監査情報を返す。

| 情報 | 意味 |
| --- | --- |
| `CollectOutcome.value` | 収集済みの値本体 |
| `CollectOutcome.audit` | 収集過程の監査情報 |

両操作は入力イテレータの訪問順を保持し、取り出した値の並びと診断表示順が一致することを保証する。収集結果・失敗・監査情報の実装への対応はF262で確認する。

**畳み込みと短絡:** `fold`は、要素型`T`と集計値の型`S`が異なる畳み込みを許容し、左結合で評価する。`try_fold` / `try_collect`は`Result`ベースの短絡を提供し、`?`と組み合わせて構造化エラー処理を維持する。`Collector`の契約と失敗の区別は§5.2・§6・§19で読み合わせる。

`Iter.all` は入力順に述語を適用し、最初の `false` を得た時点で走査を終える。その後の要素は取得しない。空の列では述語を呼ばずに `true` を返す。公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [ミラー・ラビン素数判定の実行例](../../../docs/examples/numerics/miller_rabin/main.reml)

`Generator.from_fn` に渡す関数は、要素を要求されるたびに `Some(value)` または終端の `None` を返す。`take(0)` は生成器を呼ばず、`take(1)` は先頭を得たところで止める。最初の `None` で終端を確定する。`from_generator` 経由で `fold` すると、現在の要素の畳み込みが成功してから次の要素を要求する。全件消費・途中終了・失敗のいずれの場合も、列の最後の所有者が手放した生成器状態は一度だけ解放され、受け渡した要素は呼び出し側で利用できる。 [実行モード仕様](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)

### 5.0 `ordinary-public` 互換forwarder境界

P30-017 で保護した公開面のうち、現在の互換 forwarder を次に示す。preludeへ浅く再exportしない。表のpathは`std.collections`からの相対名である。

| 現行互換面 | 正準target | 保持するsignature |
| --- | --- | --- |
| `iter.collect_list` | `iter.collect` | `fn<T>(Iter<T>) -> Result<CollectOutcome<List<T>>, CollectError>` |
| `iter.collect_map` | `iter.collect` | `fn<K, V>(Iter<(K, V)>) -> Result<CollectOutcome<Map<K, V>>, CollectError>` |
| `iter.collect_set` | `iter.collect` | `fn<T>(Iter<T>) -> Result<CollectOutcome<Set<T>>, CollectError>` |
| `iter.collect_table` | `iter.collect` | `fn<K, V>(Iter<(K, V)>) -> Result<CollectOutcome<Table<K, V>>, CollectError>` |
| `list.iter` | `list.to_iter` | `fn<T>(List<T>) -> Iter<T>` |
| `list.length` | `list.len` | `fn<T>(List<T>) -> int` |
| `map.contains` | `map.contains_key` | `fn<K, V>(Map<K, V>, K) -> bool` |

専用collectorの5面は、`CollectOutcome`の値と監査情報を保持する。Map/Tableの重複キーによる失敗と衝突キー、Setの重複正規化、List/Vecの訪問順、Tableの挿入順も、それぞれの契約に従って保存する。`list.length`の公開scalarは`int`であり、Rustの`usize`ではない。

**接続状況と履歴:** P30時点では`iter.collect`・`list.to_iter`・`list.len`のphysical surfaceが未接続で、`map.contains_key`だけが接続済みだった。後続のP50 collect sliceとList/Map sliceは、正準targetと互換面の接続・実証を記録している。現在のcatalogもこれらのtargetを登録する。過去の「未接続」を現在の全経路の状態として使わず、過去のnative実証も全engineの対応保証へ広げない。

専用collectorと正準callback経路の同値性、limitを省く場合のpolicy、各engineへの接続はF263で照合する。signatureが異なるため、単純な同型aliasとして扱わない。

**正準`collect`の契約:** 旧候補signature `fn<T, C: FromIter<T>>(items: Iter<T>, limit: usize) -> Result<C, CollectError>`は採用しない。公開されていない`FromIter`とRust固有`usize`を漏らし、`CollectOutcome.audit`も失うためである。正準signatureは公開`Collector`を明示し、`int`のlimitと`CollectOutcome`を保持する。

| limitの境界 | 拒否の時点 |
| --- | --- |
| `limit < 0` | 収集開始前に`Err`とする |
| 上限超過 | 次要素のownerをcollectorへ移す前に`Err`とする |

**互換面を残す条件:** 削除は未認可である。次の7条件がすべて揃うまで、現行面とsignatureを維持する。

1. 正準targetの先行公開。
2. 同値なruntime/MIR route。
3. 利用観測。
4. deprecation。
5. 正確なfix-it。
6. 移行期間。
7. 明示的removal authorization。

### 5.1 公開収集結果・エラー型

収集結果と失敗で利用者が読める情報を定める。次は公開型の宣言断片であり、record literalによる構築例ではない。

```reml
type CollectOutcome<T> = {
  value: T,
  audit: AuditEnvelope,
}

type CollectFailure<E> = {
  error: E,
  audit: AuditEnvelope,
}

type CollectError = {
  kind: CollectErrorKind,
  message: string,
  detail: Option<string>,
  audit: AuditEnvelope,
  key: Option<string>,
  capability: Option<string>,
}

enum CollectErrorKind =
  | OutOfMemory
  | CapacityOverflow
  | DuplicateKey
  | InvalidEncoding
  | IteratorFailure
  | UnstableOrder
  | CapabilityDenied
  | Custom

type TryCollectError<ItemError, CollectorError> =
  | Item(error: ItemError)
  | Collector(error: CollectorError)
  | Iter(error: CollectError)
```

`CollectOutcome`、`CollectFailure`、`CollectError` は収集操作が生成する読み取り専用レコードである。利用者のrecord literalから偽造しない。公開情報は、結果の2 fieldとエラーの6 field、宣言した8種のkind・3種の`TryCollectError`で読み分ける。

| 情報・変換 | 公開契約 |
| --- | --- |
| `CollectOutcome.audit` / `CollectFailure.audit` / `CollectError.audit` | `std.system.audit.AuditEnvelope`を用いる |
| 内部`CollectorAuditTrail` | 直接公開せず、provider境界で情報を失わないよう`AuditEnvelope`へ射影する |
| メモリ確保失敗 | 正準constructor名は`OutOfMemory`。内部`MemoryError`ラベルも同じ公開kindへ射影し、別の公開constructorにしない |
| `DuplicateKey` | 衝突キーを`CollectError.key`へ保存する |
| capability拒否 | 拒否対象を`CollectError.capability`へ保存する |
| `TryCollectError.Iter` | 内部`IterError`を直接公開せず、`IteratorFailure` kindとdetail/auditを保持する`CollectError`へ変換する |

公開recordのfieldを持つことと、内部情報を保存して射影することは、別々に確認する。監査・エラーの情報保存とconsumerへの対応はF264で照合する。

### 5.1.1 `collect_list` current runtime ABI

言語レベルの消費と、C ABIでpointerを借用することを区別する。

| 層・owner | 規則 |
| --- | --- |
| 高水準の`self: Iter<T>` | 消費値として型検査する |
| current C ABIの物理引数 | borrowed pointerとして渡す |
| 入力Iterの解放 | 呼出しscopeが担う。runtime providerは入力ownerを直接解放しない |

**成功時の所有:** 入力要素をretainする独立persistent Listを構築し、そのownerを`Result`へ移送する。source ListとIterを先にdropしても、結果Listは有効である。`Result`のlast-dropがListと格納要素を解放する。

MIR インタープリタと LLVM・QBE・Cranelift のネイティブ AOT では、列を一件ずつ走査し、訪問順で `CollectOutcome.value` を組み立てる。入力が空なら `Ok` の値は空Listになる。生成器・変換関数・選別関数の `panic` で走査を打ち切り、取得済みの要素を解放して呼び出し元の `defer` を実行する。この経路では部分的な `CollectOutcome` を公開しない。

| C ABIの入力・結果 | 契約 |
| --- | --- |
| 無効な非Iter pointer | nullではなく、安定コード`collections.iter.invalid_input`をpayloadに持つowned `Err`を返す |
| null入力 | current compatibilityとして空Iterを表し、空Listの`Ok`として扱う |
| `Ok` payload | `CollectOutcome { value, audit }`。valueに独立List owner、auditに所有された`AuditEnvelope`を格納する |

nullの扱いはC ABIの互換境界であり、高水準の`Iter<T>`入力と混同しない。recordのshapeと、監査内容の情報保存も読み分ける。

標準の `collect_list` が収集に由来する追加の監査情報を持たない場合、`audit_id`・`change_set`・`capability` は `None`、`metadata` は空Mapになる。結果の監査情報は通常のフィールドアクセスで読める。

**実証記録の時点:** P13の型閉鎖は、当時のList直接payloadと公開`CollectOutcome`の差をP50の残差としていた。後続P50 C2は、互換`collect_list`と正準callback `collect`の同値性・last-dropの実行証拠を固定した。現在のsource・公開MIRとの対応はF262・F263・F264で確認し、過去の型閉鎖やnative実証だけから全経路を対応済みにしない。

### 5.1.2 `collect_buffer` の収集結果と所有権

`Iter.collect_buffer` は `Iter<T>` を消費し、訪問順に独立した `Buffer<T>` を構築する。`Iter<Result<T, E>>` では `Err(e)` も一件の要素として受理する。要素の `Err` で短絡する場合は §5.2 の `Iter.try_collect` を使う。成功時の `CollectOutcome.audit` は入力由来の監査 ID、変更情報、能力名、メタデータを引き継ぐ。`collector.items_accepted` は今回受理した件数であり、空列では 0 になる。

容量超過と格納領域の確保失敗は `CollectError.kind` の `CapacityOverflow` と `OutOfMemory` で表す。これらの失敗の監査にも受理済み件数を記録する。上流で panic が起きると、走査を止め、収集済みの要素を解放し、呼び出し元の `defer` を経由して panic を伝える。Rust のネイティブ provider は `Iter` の参照を借用して走査する。無効な C ABI 入力は `IteratorFailure`、NULL は空入力になる。

実行経路は公開 MIR と macOS arm64 の LLVM AOT・LLVM JIT（`lli`）を確認している。QBE、Cranelift、その他の LLVM AOT ターゲットには可変格納 ABI の対応が必要になる。`Ok({ value, audit })` のパターンで格納値と監査情報を取り出せる。格納操作は §20 に従う。値本体だけが必要な場合は `Buffer.from_iter` を使う。 [収集と監査の実行例](../../../tests/examples/runtime_smoke/std-canonical-collections-collect-buffer-smoke.reml)

### 5.1.3 `collect_set` current runtime ABI

MIR インタープリタと LLVM・QBE・Cranelift のネイティブ AOT の `collect_set` は、入力を訪問順に読み、同値の要素のうち最初に受理した値を保持する。集合を列挙すると要素は昇順になる。成功時は独立した `Set` と監査情報を `CollectOutcome` に格納する。取得中に生成器・変換関数・選別関数が panic すると、残りの走査を打ち切り、途中の集合と保持した要素を解放し、呼び出し元まで `defer` を実行する。

ネイティブの provider は `Iter` を借用し、Set の各更新で旧 owner を解放する。無効な C ABI 入力は `IteratorFailure`、NULL は空入力になる。`std.collections.set.len` は正規化後の件数を返す。`contains` で値を照合でき、`to_list` は要素を昇順で保持する独立した `List` を返す。

QBE と Cranelift の収集と値による検索は、現行の型消去 ABI で値同値と順序を保てる `i8`〜`i64`、`u8`〜`u64`、`f32`、`f64`、`bool`、`char`、`string`、単位値、およびこれらを再帰的に組み合わせたタプル、レコード、`Option`、`Result`、ソースで宣言した直和型を受理する。符号なし整数は型の全範囲で数値の昇順を使う。他の要素型の収集・値検索にはオブジェクト生成前に診断を返す。収集時の同値要素の扱いは [SetCollector の共通規則](#6-setcollector-と学習モデル整合) に従う。

Setの要素とMap・Tableのキーでは、すべてのNaNを互いに同値とし、`+0.0`と`-0.0`も同値とする。他の浮動小数点値には数値の同値を使う。登録・検索・重複判定はこの規則を共有する。通常の数値比較では、NaNとの`==`は偽になり、正負のゼロは等しい。

SetとMapの列挙では数値の昇順を使い、NaNは正の無限大の後に置く。同値の値は順序上も同じ位置になる。Setに同値の要素を複数渡した場合、最初の値を保持する。`+0.0`、`-0.0`の順に収集したSetは正のゼロを一件保持し、どちらの符号でも検索できる。

タプルは先頭から要素の順序を比較し、最初に異なる要素で列挙順を決める。`(2, 0)`は`(10, 0)`より先に並ぶ。検索と重複判定では、同じ位置の全要素についてコレクションの同値規則を再帰的に適用する。

レコードはフィールド名の昇順で名前と値を比較する。同じ位置で名前が一致すれば、そのフィールドの値の順序で比較を続ける。検索と重複判定では、フィールド名の集合が一致し、対応する値がすべて同値かを再帰的に確認する。ネイティブAOTはフィールドスキーマを使い、物理スロットの配置にかかわらず名前と値を対応付ける。

同じ直和型の値はコンストラクタ名の昇順で並ぶ。同じコンストラクタでは、引数を宣言順にたどり、最初に異なる値で順序を決める。検索と重複判定では、同じ宣言の同じコンストラクタで全引数が同値かを確認する。短名と型名で修飾した名前は、同じ宣言を指せば同じコンストラクタを表す。直和型を再帰的に組み合わせた値にも同じ規則を適用する。

`Option` は `None`、`Some` の順に、`Result` は `Err`、`Ok` の順に並ぶ。同じ側の値は、ペイロードに対して値同値・順序の規則を再帰的に適用する。ネイティブのコレクションは収集時のキー型を比較に使うので、`None` と `Some(None)` も区別できる。取得したキーは元の `Option` や `Result` として分解できる。

### 5.1.4 `collect_map` current runtime ABI

MIR インタープリタと LLVM・QBE・Cranelift のネイティブ AOT では、`Iter<(K, V)>` の要素を一件ずつ訪問する。成功時は独立した `Map<K, V>` と監査情報を `CollectOutcome` に格納する。最初に同値のキーへ再び到達した時点で走査を止め、`CollectErrorKind.DuplicateKey` を返す。`CollectError.key` は衝突した `string` の内容を保持する。対応する整数・`bool`・`char`・単位値のキーは、それぞれ十進表記・`true` または `false`・1文字・`"()"` の `string` として保持する。符号なし整数は型の全範囲を十進数で表し、`u64` の最大値は `"18446744073709551615"` になる。

成功時は `CollectOutcome.audit.metadata` に collector 名 `MapCollector` と順序 `sorted_key_order` を保持する。重複時は `CollectError.audit.metadata` に collector 名 `MapCollector`、失敗種別 `duplicate_key`、および `CollectError.key` に表示用表現がある場合は同じ衝突キーを保持する。キー名と値の型は [監査メタデータの最低要件](../system/reference.md#111-監査メタデータの最低要件) に従う。

`std.errors.diagnostic.from_error` に渡すと、結果の `Diagnostic.audit.metadata` と `Diagnostic.audit_metadata` の両方から、同じ監査キーと値を取得できる。 [診断への変換](../errors/reference.md#32-from_error-と文字列互換入口)

ネイティブの収集入口は `Iter` を借用する。成功した Map はキーと値を保持する。キー衝突時は公開エラーを構築して途中の Map と候補の参照を解放する。上流の生成器・変換関数・選別関数が panic した場合は途中の Map と保持した要素を解放し、呼び出し元の `defer` へ失敗を伝える。

QBE と Cranelift は、`collect_map` と結果に対する `std.collections.map.contains_key`・`to_list` で、`collect_set` と同じキー型を受理する。`to_list` はキーの昇順で組を返す。キーの順序と同値は `collect_set` と同じ規則に従い、二つ目のNaNキーは衝突となる。浮動小数点の衝突キーには、衝突を起こした入力の表示用表現を記録する。正の 0 は `"0"`、負の 0 は `"-0"`、正の無限大は `"inf"` と表す。タプルの衝突キーは各要素の表示を順に並べ、`"(7, (鍵, 0))"` のように入れ子を保持する。レコードの衝突キーはフィールド名の昇順で名前と値を表示し、入れ子にも同じ規則を適用する。値には、バックエンドが表現できるペイロード型を使用できる。比較 ABI が同値と順序を保証できないキー型は、収集をオブジェクト生成前に診断する。他の公開収集入口でのエラー射影は F264 で照合する。

直和型の衝突キーはコンストラクタの短名と各引数を表示する。引数のない値は `Empty`、単位値を一つ取る値は `With(())`、タプルを一つ取る値は `Whole((7, 鍵))` と表す。監査メタデータには衝突キーと同じ表示を入れる。

`Option` と `Result` の衝突キーも `None`、`Some(7)`、`Some(None)`、`Ok(7)`、`Err(失敗)` のようにコンストラクタを明示する。キーがタプル、レコード、直和型の引数を含む場合は、フィールドや引数の型に沿って入れ子を表示する。

### 5.1.5 `collect_table` current runtime ABI

公開 MIR と macOS arm64 の LLVM AOT・LLVM JIT では、`collect_table` が入力の組を一件ずつ訪問し、訪問順を保つ所有値 `Table<K, V>` と監査情報を返す。最初のキー衝突で走査を止め、`CollectErrorKind.DuplicateKey` と衝突キーを格納する。成功時と重複時の監査には `TableCollector` を、成功時の順序には `insertion_order` を記録する。対応するキーの表記、重複時の監査、生成器・変換関数・選別関数の panic による途中解放は、前節の `collect_map` と同じ規則に従う。

`std.collections.table.iter` は Table を読み取り借用し、呼び出し時点の不変な組を挿入順に保持する独立した `Iter<(K, V)>` を返す。Table の更新や解放後もその組を訪問できる。`Table.freeze` の結果を列挙するとキーの昇順になる。 [Table の更新とスナップショット](#16-stdcollectionstable)

### 5.2 `Collector` 契約

`Collector<T, C>`は、利用者が実装できる公開traitである。`T`は受け取る要素、`C`は完了時に返す値、associated type `Error`は収集中の失敗型を表す。`Error`は`IntoDiagnostic`を満たす。次はtraitの宣言であり、collectorを構築する式ではない。

```reml
trait Collector<T, C> {
  type Error: IntoDiagnostic;

  fn create() -> Self
  fn with_capacity(capacity: int) -> Self
  fn push(self: &write Self, value: T) -> Result<(), Self.Error>
  fn reserve(self: &write Self, additional: int) -> Result<(), Self.Error>
  fn finish(self) -> C
  fn into_inner(self) -> C
}
```

traitのidentityと、実装する値のruntime layoutを区別する。`Collector<T, C>`自体をnominal value型として扱わない。

`create`は既定容量で空collectorを構築する。草案の`new`はReml予約語と衝突するため公開methodではなく、移行資料だけに旧綴りとして残す。

| 操作 | 役割・所有権・失敗 |
| --- | --- |
| `create` | 既定容量で空collectorを作る |
| `with_capacity` / `reserve` | メモリ確保を明示する。前者は構築、後者は既存collectorへの追加確保に用いる |
| `push` | 要素を受け取り、失敗は`TryCollectError.Collector`として伝播する |
| `finish` | collectorの所有権を消費し、型引数`C`の結果を返す |
| `into_inner` | collectorを消費して値を取り出す軽量な入口である |

公開`int`容量・methodの効果/所有権とRust内部helperの対応はF265で照合する。標準収集で`C = CollectOutcome<Value>`とする使い方は§5・§5.1・§19.1、独自実装の役割は[V06の収集と短絡終了](../../../docs/books/programming/volumes/V06-collections-iterators.md)を参照する。

**処理系回帰の範囲:** Static Traits v1の[`canonical.reml`](../../../tests/examples/practical/std_iter/traits/canonical.reml)は、fixture内で宣言したtraitを使う最小oracleである。generic/conditional `impl`、`via(Iterator<T> for T)::Item` による関連型の選択、`IntoIterator`相当のsupertrait、`Collector<Item, Output>`相当の複数trait引数をpublic MIR/AOTで検査する。標準ライブラリに必要な型構造を検査するものであり、上記の標準trait・6 method・収集API全体の実装完了を示さない。

## 6. パイプラインと短絡

`try_fold` は要素を一件取得するたびにコールバックを呼ぶ。`Ok(next)` なら次の蓄積値として使い、最初の `Err` を受け取ったら次の要素を要求せず、その `Err` を返す。入力を使い切ったら最後の蓄積値を `Ok` で返し、空列では `Ok(init)` を返す。`fold` の空列では `init` を返す。蓄積値には `Unit` と `Option.None` も使え、成功した蓄積値の所有は返り値へ移る。コールバックや上流で起きた panic は実行モードごとの規則に従う。 [実行モード仕様](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)

次の関数定義は、非負の値を合計する形を示す。診断の生成方法は`make_invalid_value`として呼出し側から渡す。

```reml
use std.collections.iter as Iter
use std.collections.list as List
use std.errors as Errors

fn sum_positive(
  xs: List<int>,
  make_invalid_value: (int) -> Diagnostic,
) -> Result<int, Diagnostic> =
  xs
    |> List.iter
    |> Iter.try_fold(0, (acc, x) => {
        try Errors.ensure(x >= 0, () => make_invalid_value(x))
        Ok(acc + x)
      })
```

| 入力・分岐 | 結果 |
| --- | --- |
| 空列 | 初期値を包んだ`Ok(0)` |
| 全要素が非負で、加算が成立する | 順に加算した結果を`Ok`で返す |
| 最初の負値 | `ensure` が診断を作り、`try` がその `Err` を返す。その要素を加算せず、後続要素を評価しない |

加算自体は`int`の算術規則に従う。`ensure`は成功時に`Unit`を返すため、要素を変換する`map`から集計値として渡さず、`try_fold`のcallback内でガードとして使う。`ensure`の失敗時だけ診断を生成する契約は[std.errors §2.2・§2.3](../errors/reference.md#22-基本操作)を参照する。

`try_collect`では、要素ごとの失敗、collectorの失敗、列本体の失敗を分ける。次の関数定義では、解析関数`parse_item`と収集先`builder`を引数として明示する。`TryCollectError`をそのまま返し、`Diagnostic`への暗黙変換を仮定しない。戻り型の`via(...)::Error`はbuilderが実装するtraitの関連失敗型を選ぶ[正準表記](../../../spec/README.ja.md#値式型)であり、`CollectError`へ固定しない。

```reml
use std.collections.iter as Iter

fn parse_all<C>(
  items: Iter<string>,
  parse_item: (string) -> Result<int, Diagnostic>,
  builder: C,
) -> Result<
  CollectOutcome<List<int>>,
  CollectFailure<TryCollectError<
    Diagnostic,
    via(Collector<int, CollectOutcome<List<int>>> for C)::Error
  >>
>
where C: Collector<int, CollectOutcome<List<int>>> {
  items
    |> Iter.map(parse_item)
    |> Iter.try_collect(builder)
}
```

| 失敗の発生元 | 返すvariant |
| --- | --- |
| 要素側の`Result.Err` | `TryCollectError.Item` |
| collectorの失敗 | `TryCollectError.Collector` |
| 列本体の失敗 | `TryCollectError.Iter` |

成功時は収集済みの `List<int>` を `outcome.value` から、監査情報を `outcome.audit` から取得できる。失敗時は `failure.error` と `failure.audit` を読む。最初の失敗で後続要素を評価しない規則と、生成済みの値・collector状態・監査の扱いは§19.1に従う。呼び出し時に選んだ impl が `Error` を決める。具体例と検証結果は [§19.1](#191-stdcollectionsitertry_collect) を参照する。監査情報の保存と追加の実装経路は F264・F265・F266 で追跡する。

**例と実証の範囲:** 上の関数は呼出し側の引数を必要とする定義断片であり、単独の実行プログラムではない。現在の公開入口/型検査/実行との対応はF266で追跡する。spec-matrixの[生成・変換・終端](../prelude/tests/matrix/S3-1-C1-E01-iter-basic.reml)と[try_fold](../prelude/tests/matrix/S3-1-C2-E01-iter-try-fold.reml)は、局所的な型・関数定義を持つ処理系fixtureである。その受理だけで公開APIの短絡意味論を検証済みにしない。

§19.1のprovider未接続注記はP30時点の残差である。後続のP50 test-only 002は、try系のgeneric providerと、短絡・ownerのnative実証を記録している。concrete collectorのstatic witnessと候補集合を持つgeneric forwardingの範囲、現在の公開MIR、全targetでの対応は分けて確認する。

## 7. Collections / Text との連携

| 連携する操作・領域 | 読み合わせる契約 |
| --- | --- |
| `Iter.collect_list` / `Iter.collect_buffer` / `Iter.try_collect` | 本章後半の各container・collector節と、結果/失敗/監査を照合する |
| ListからのIter生成と`List.fold` | 左結合の集計モデルを共有する。公開入口の互換関係は§5.0を参照する |
| `Iter.map` / `Iter.flat_map` | [`std.text`](../text/reference.md)のhelperを段階的に適用する |
| `MapCollector` | Mapのキー順序保証と重複キー失敗契約を共有し、診断や監査の順序を安定させる |
| diagnosticsへの射影 | `std.system.diagnostics`を参照する。iter自体はreport transportを持たない |

Mapのキー順と入力列の訪問順は、同じ順序とは限らない。Mapへ収集した後の順序は§14の契約に従って読む。

次の関数定義は、先読みと短絡を組み合わせる形を示す。`Record`・`Summary`・`ProcessError`は呼出し側の型であり、初期集計値・検証関数・更新関数も引数として渡す。

```reml
use std.collections.iter as Iter

fn process_large_dataset<Record, Summary, ProcessError>(
  data: Iter<Record>,
  initial: Summary,
  validate_record: (Record) -> Result<Record, ProcessError>,
  update_summary: (Summary, Record) -> Result<Summary, ProcessError>,
) -> Result<Summary, ProcessError> =
  data
    |> Iter.buffered(1000, BufferStrategy.Block)
    |> Iter.map(validate_record)
    |> Iter.try_fold(initial, (summary, record) => {
        update_summary(summary, try record)
      })
```

`buffered`の先読み数を1000と明示し、`try_fold`が結果または最初の失敗を返す。`validate_record`の`Err` は `try` で伝播し、`update_summary`の`Err`も集計を短絡する。空列では初期集計値を`Ok`で返す。先読みの効果・所有と停止時の評価境界は§4・§8とF259・F262で照合し、この形の例だけから全engineの先読み/短絡動作を実証済みにしない。

## 8. 効果許容ポリシー

API自体の効果、供給元・クロージャから伝わる効果、ハンドラで捕捉した後の残余効果を分けて確認する。

| 確認する対象 | 方針・契約 |
| --- | --- |
| API自体の既定 | `std.collections.iter`の公開APIは`@pure`を既定とする。内部で効果を必要とする操作は、その契約に効果タグを明示する |
| 確保・更新を伴う操作 | `buffered`、可変collector、外部ハンドラ連携のような操作に`effect {mem}`や`effect {write}`を明示する。個々の宣言は§4・§5・§5.2を読み合わせる |
| 供給元・クロージャの効果 | 要求される効果タグをAPI契約に従って伝搬する。APIの既定が`@pure`であることだけで、それらの効果が消えるとは扱わない |
| ハンドラを併用する設計 | クロージャが効果を発生させる場合も、残余効果を空にし、利用側の`@pure`契約を維持できる構成を優先する |

効果を捕捉することと、残余効果が空になることは別である。操作節やreturn節が追加する効果も含め、純粋性の判定は[効果と Capabilityの効果・ハンドラ規則](../../../spec/control/effects.md)と[1.9 §4.3](../../../spec/control/effects.md#43-handlerと残余効果)に従う。

宣言・callbackの効果、現在のcatalog/型検査/実行との対応はF267で照合する。実装上の空の効果集合や型の受理だけで、この方針への適合を判断しない。処理を途中で終了する構成は[Remlプログラミング V06](../../../docs/books/programming/volumes/V06-collections-iterators.md)の第8章で扱う。

## 9. 高度収集と将来拡張

専用collectorをcollections/textへ整理する方針と、既に公開している入口、今後の統合を読み分ける。

| 対象 | 正本・現在の読み方 |
| --- | --- |
| `collect_map` / `collect_set` / `collect_table` | collections側の専用収集であり、§5.0の現行互換面として保持する。各containerの結果・順序・重複/失敗契約と読み合わせる |
| `collect_string` | 文字列収集の契約は[`std.text`](../text/reference.md)へ委ねる。Iterの終端との契約共有、公開path・型・効果の対応はF268で照合する |
| `from_generator` | 本章の`std.collections.iter.generator`節と連動して詳細化する。低レベル契約は§10.1以降を参照する |
| async streamとの統合 | [`std.concurrency`](../concurrency/reference.md)の`std.concurrency.stream`の安定化に合わせて扱う。現在選定されている有限sourceの面も同章で確認し、同期Iterの契約へ非同期状態を黙示的に持ち込まない |

これらの境界・公開入口・再エクスポートの対応はF268で確認する。APIの整理方針だけから、新しい入口や浅いaliasの存在を推定しない。

最小パイプラインのspec-matrixは§6から参照できる。局所定義を持つ処理系fixtureの役割と、公開APIの実行証拠を分ける。

## 10. `iter.generator` 低レベル補足

**移行履歴:** 旧`2-1-core-prelude-iteration.md`のIter部分は本章へ移した。旧版で`Core.Iter`を`std.collections.iter`への互換aliasとしていた説明も履歴として読む。5.0.0の旧API終了に従い、現在の公開入口へ旧aliasを再導入しない。§5.0で保持するordinary-public forwarderとは、移行の対象と条件が異なる。

| 読む境界 | 担う契約 |
| --- | --- |
| `std.collections.*` / `std.text.*` | 高度な収集先・特殊collectorと、それぞれの値・失敗・監査 |
| `std.collections.iter.generator` | pull-based generatorの低レベル契約。本節に続く§10.1以降で扱う |
| `std.concurrency.*` / `std.system.runtime` | 非同期stream、schedulerやruntimeの詳細。generator側から必要な境界を参照する |

高度入口を各領域へ整理し、本章からの再エクスポートを必要最小限にする方針を保つ。具体的な公開面は各宣言と§5.0・§19を確認し、方針文を新しいexportの宣言として扱わない。残る対応はF268へ引き継ぐ。

### 10.1 `std.collections.iter.generator`

> 目的: generatorの低レベル契約を本章にまとめ、通常のIter操作、非同期stream、runtime内部実装との責務を明示する。

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（骨格） |
| 効果タグ | `@pure`, `effect {runtime}` |
| 正準名 | `std.collections.iter.generator` |
| 契約参照モジュール | `std.collections.iter`, `std.system.runtime`, `std.concurrency.stream` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.concurrency`](../concurrency/reference.md), [`std.system`](../system/reference.md) |

このステータスは本節の文書としての成熟度を示し、型の閉鎖、個々のAPIの接続、engine・targetごとの実証とは分けて読む。効果タグも、すべての操作に一律の実行条件を与えるものではない。個別の宣言と§8、runtime側のStage・Capability契約を読み合わせる。

`std.collections.iter.generator`は、呼出し側が要求したときに値を供給するpull-based generatorの低レベル契約を担う。旧`Core.Iter.from_generator`との関係は§10の移行履歴であり、現在のalias宣言として読まない。通常の列処理を行う利用者の第一導線は、本章前半の`std.collections.iter`に残す。

本節の正準名・公開操作と、現登録の型/入口・実装ownerの対応はF269で照合する。文書上の正本、Remlから参照する公開名、Rustの配置や内部method名を同一視しない。

#### 10.1.1 読み方

知りたい契約から、次のように読み分ける。

| 確認する内容 | 正本・参照先 |
| --- | --- |
| `Iter<T>`の意味論、変換アダプタ、終端操作、collector | 本章前半の`std.collections.iter` |
| `yield` / `resume` / `GeneratorState`などの低レベル語彙 | 本節の§10.1.3以降。通常のIter操作との境界は§10.1.4 |
| `pending`、backpressure、checkpoint、transport、schedulerを前提にするstream | [`std.concurrency.stream`](../concurrency/reference.md) |
| resume frame、fiber、Stage gate、security policy、runtime bridgeの実体 | [`std.system.runtime`](../system/reference.md) |

generatorの状態遷移を説明することと、schedulerや非同期transportの契約を定めることは区別する。後者の詳細を本節へ重複して定義しない。

#### 10.1.2 責務分割

ここでいうownerは、仕様の責任範囲を示す。値の所有権やsource fileの配置は、それぞれの型・実装の契約として別に確認する。

| 役割 | 担う範囲 |
| --- | --- |
| primary owner: `std.collections.iter.generator` | Iterに接続する低レベルgeneratorの公開契約 |
| secondary reference: `std.concurrency.stream` / `std.system.runtime` | streamの非同期契約と、runtimeの実行条件・内部実装を参照する先 |
| escape hatch: generator state machine、resume frame、scheduler / fiber接続 | 内部実装の詳細。公開stdlibの正本に内部設計を取り込まない |

本節はIter側の低レベルfaçadeを保ち、stream・runtimeが担う契約への境界を示す。利用者が確認すべき公開条件と、実装者が扱う内部の仕組みを分ける。公開名・Stage/効果・各実装経路の対応はF269・F267へ引き継ぐ。

#### 10.1.3 初期 API 範囲

本節は、値を順に供給する`Generator<T>`、再開の結果を表す`GeneratorState<T>`と失敗情報、Iterへの橋渡しを扱う。次は公開型の宣言断片であり、opaqueな生成器やエラーrecordを利用者が構築する例ではない。

```reml
type Generator<T>

type GeneratorState<T> =
  | Yielded(value: T)
  | Complete
  | Failed(error: GeneratorError)

type GeneratorError = {
  kind: GeneratorErrorKind,
  message: string,
}

enum GeneratorErrorKind =
  | InvalidResume
  | AlreadyCompleted
  | RuntimeViolation
  | UnsafeGeneratorState
```

`Generator<T>`は、要求に応じて値を供給する低レベルのpull-based生成器である。再開の結果は、次の3状態で読み分ける。

| 状態 | 公開する情報 |
| --- | --- |
| `Yielded(value)` | 生成した型`T`の値 |
| `Complete` | 正常に完了したこと |
| `Failed(error)` | `GeneratorError`による失敗情報 |

`GeneratorError`は、`kind`と`message`を読むためのoperation生成専用readonly recordである。失敗分類は宣言した4種を用い、record literalで偽造しない。この公開shapeは[P13の公開モデル](decisions/p13-003-collections-reopen-judgment.md)に従う。失敗の射影と各実装経路の対応はF271で照合する。

| 所有権の対象・時点 | 契約 |
| --- | --- |
| `Generator<T>` | copy/cloneできないunique mutable state owner |
| `resume` / `to_iter` | generator ownerを消費または移送する |
| 完了後 | 元のbindingを再利用できない |

次は操作の宣言断片である。公開名・構文と実装への接続はF269、反復再開時のownerの受け渡しと消費署名の整合はF270で照合する。

```reml
fn resume<T>(generator: Generator<T>) -> GeneratorState<T>
fn to_iter<T>(generator: Generator<T>) -> Iter<T>
```

| 操作 | 役割 |
| --- | --- |
| `resume` | generatorを1ステップ前進させ、状態を返す |
| `to_iter` | generatorを`std.collections.iter`側へ橋渡しする。旧`Core.Iter.from_generator`の再編後読み替え先として記す低レベル宣言であり、現在の公開面との対応はF269で確認する |

現行の公開経路は、`Generator.from_fn` で生成器を作り、`std.collections.iter.from_generator` で `Iter<T>` に移します。初期案の `resume` は `Yielded(value)` で値だけを返すため、次の再開に使う所有者を受け取る手順が署名にありません。公開経路のほうでは、`Iter<T>` を通じて生成器から要素を取得します。 所有者と公開経路の照合

`yield`はgenerator本体側の構文・実装概念として説明し、公開APIでは状態遷移の語彙として扱う。schedulerやqueueを伴う非同期状態遷移の詳細は本節へ持ち込まない。Rustの借用method、互換`Option` provider、公開3状態と失敗情報の対応はF271で追跡する。

#### 10.1.4 `std.collections.iter` との境界

通常の`Iter<T>`利用者は、本章前半の`std.collections.iter`から読む。本節は、generatorをIterへどう接続するかを定める低レベル側の境界である。

| 対象 | 正本・公開面 |
| --- | --- |
| 限定した橋渡し | `from_generator`をIter側に残す |
| 列の変換・収集 | 変換アダプタ、終端操作、collectorは`std.collections.iter` |
| 評価・診断との連携 | 短絡評価とdiagnostics連携も`std.collections.iter` |

低レベル側の宣言と、通常利用者が参照する`std.collections.iter.from_generator`の対応はF269に従って確認する。

#### 10.1.5 `std.concurrency.stream` との境界

| 対象 | 担う契約 |
| --- | --- |
| generator | pull-basedな単純供給器 |
| stream | async / pending / backpressure / flow controlを伴う供給 |
| streamの観測・制御・通信 | checkpoint、resume hint、lag、buffer_fill_ratio、transportは`std.concurrency.stream`の責務 |

generatorとstreamを同一視しない。generatorからstreamを構成するadapterが将来追加されても、そのadapterの正本は本節に置かない。[`std.concurrency.stream`](../concurrency/reference.md)の有限sourceの現選定面と、将来的な相互変換の構想を読み分ける。公開入口・変換境界の照合はF268へ引き継ぐ。

#### 10.1.6 `std.system.runtime` との境界

本節はruntimeに依存する低レベルfaçadeの境界を定める。公開契約の範囲は§10.1.3の宣言に従い、`resume`の意味論、最小の状態・失敗情報、Iterへの橋渡しを読み合わせる。

| 確認する内容 | 責務・参照先 |
| --- | --- |
| generator state machineの実体、resume frame、fiber、scheduler連携 | [`std.system.runtime`](../system/reference.md)の内部実装に関する説明 |
| runtime gateの判定、Capabilityの語彙 | `std.system.runtime`の公開実行条件 |
| `RuntimeViolation` / `UnsafeGeneratorState`の表示・transport | `std.system.diagnostics`の診断連携 |

生成器の公開状態とruntime内部の仕組みを分けて読む。エラーの生成、診断への変換、transportでの発行は別の処理として確認する。公開の失敗情報から診断へ渡す情報と、gate判定の対応はF271・F267で照合する。

#### 10.1.7 代表的な読み替え

次は、通常のIter利用者が参照する`std.collections.iter.from_generator`の署名を示す宣言断片である。

```reml
fn from_generator<T>(generator: Generator<T>) -> Iter<T>
```

`Core.Iter.from_generator`は旧名である。generatorからIterへの限定した橋渡しは、正準名`std.collections.iter.from_generator`に残す。旧名の終了は§10の移行履歴、低レベル側の`to_iter`との対応はF269を確認する。

generator本体の契約を必要とする場合に、本節の低レベル説明へ進む。通常の列処理は`Iter`を直接使えることを前提とし、generator内部の知識を利用者の必須条件にしない。

#### 10.1.8 移行方針

| 移行元・読む導線 | 現在の対応 |
| --- | --- |
| 旧`Core.Generator`構想 | 低レベルのpull generator契約を`std.collections.iter.generator`の本節へ収容する |
| 旧`Core.Iter`からの最小導線 | 移行履歴として残す。現在の利用者は`std.collections.iter`側の限定橋渡しから本節を参照する |
| `std.concurrency.stream` | 非同期streamの正本として役割を分け、本節はpull-based generatorの低レベルfaçadeに限定する |

旧Core名を現在の互換aliasや再エクスポートとして扱う説明は、5.0.0の旧API終了へ同期して履歴として読む。正準名の公開面と実装への接続、所有権と失敗情報の未決点はF269〜F271へ引き継ぐ。


## 11. コンテナ系列 overview

本節は、`std.collections.*` の各コンテナに共通する公開面、収集契約、相互運用方針をまとめる。まず系列の構成と `Iter` / `Collector` との関係を確認し、型ごとの操作・効果・失敗条件は本章の§12以降で読む。

### 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {write}`, `effect {mem}`, `effect {cell}`, `effect {rc}` |
| 正準系列 | `std.collections.*` |
| 移行元（旧名） | `Core.Collections.*` |
| 契約参照モジュール | `std.errors`, `std.collections.iter`, `std.text`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.collections`](reference.md), [`std.errors`](../errors/reference.md), [`std.system`](../system/reference.md) |

「正式仕様」は本節の文書としての位置付けを表す。効果タグは系列で使うタグの一覧であり、すべてのAPIに一括して要求するものではない。各操作の効果は個別の署名・契約で確認する。また、このステータスだけで各実行engine・targetの実装対応を示すものではない。

「契約参照モジュール」は、収集、エラー、テキスト、診断、監査の契約を読み合わせるための参照先である。実装のimport / link依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。旧名の移行については次項を参照する。

### 1. 位置付け

`std.collections.*` は、コレクションの操作を系列ごとに整理する公開名前空間である。§12、§14〜§16で `list`、`map`、`set`、`table` の個別契約を、§20で `slot`、`buffer`、`read_view` の個別契約を、§21で `queue` の契約を定める。§13、§17〜§18には旧型からの移行先を示す。

`Core.Collections.*`、`Core.List`、`Core.Vec`、`Core.Map`、`Core.Set` は移行前の名前である。5.0.0の旧API終了により互換経路は終了しているため、過去の資料を読むための履歴として扱う。現在も残る `std.collections.iter` のordinary-public互換forwarder8名は、§5.0に定める別の公開面である。

### 2. 系列別ガイド

扱う値と更新方法に応じて、次の個別契約を参照する。表の用途は読む節を選ぶための案内であり、操作ごとの効果・所有権・失敗条件は参照先で確認する。

| 公開系列 | 主な対象・用途 | 個別契約 |
| --- | --- | --- |
| `std.collections.list` | `List`：永続リスト | [§12](#12-stdcollectionslist) |
| `std.collections.map` | `Map`：永続連想配列 | [§14](#14-stdcollectionsmap) |
| `std.collections.set` | `Set`：永続集合 | [§15](#15-stdcollectionsset) |
| `std.collections.table` | `Table`：挿入順を保持する可変テーブル | [§16](#16-stdcollectionstable) |
| `std.collections.slot` | `Slot` の単一値の格納と共有 | [§20](#20-slot-と-buffer-の試験提供) |
| `std.collections.buffer` / `read_view` | 可変な列とライブビュー | [§20](#20-slot-と-buffer-の試験提供) |
| `std.collections.queue` | `Queue`：先入れ先出しの可変キュー | [§21](#21-queue) |

### 3. 初期 API 範囲

コンテナの役割を、次の3群に分けて読む。

| 役割 | 型 |
| --- | --- |
| 永続コレクション | `List`, `Map`, `Set` |
| 可変コレクション | `Buffer`、`Table`、`Queue` |
| 単一値の可変格納と読み取り専用ビュー | `Slot`、`ReadView` |

列への変換や収集を提供する型では `Iter` / `Collector` と相互運用する。列の生成・変換・収集は本章の§1〜§9、コンテナとの対応は本節の§6と型別契約を読み合わせる。

`Iter<T>`の公開契約では、走査位置を持つ値を一意に所有する（unique cursor owner）。copy / cloneはできない。列を変換するadapterと結果を取り出すterminalは `self` を消費するため、呼出し後に元のbindingを再利用できない。

Frontendは、生成元や型注釈の有無にかかわらず、消費した束縛の再使用を `ownership.unique.use_after_move` で拒否する。この検査は、importの別名で呼んだ操作やパイプを通した値にも適用する。`std.collections.iter.from_generator` は渡された `Generator<T>` の所有権を受け取る。 公開入口での検証

**実装を読む場合:** runtime内部のpipeline nodeは共有参照を使うことがあり、C ABIでは呼出し中だけ借用したポインタを引数に取る。これらの内部表現から、公開の `Iter<T>` を複製できるとは解釈しない。公開の所有権は上記の消費規則に従う。

### 4. 公開面整理

旧collections系の分割章は本章へ統合済みである。共通方針、性能特性、`Collector`契約と型別契約を、本章内で続けて参照できる構成とする。個別の名前空間を一つの浅い公開面へまとめて再エクスポートする、という意味ではない。

公開契約の名前は `std.collections.*` に統一する。旧 `Core.*` 名は、同§1に示した5.0.0の互換終了に従い、移行履歴として読む。現在の公開入口、過去の名前、仕様書をまとめた配置を区別する。

### 5. モジュール編成と import 規則

`use std.collections;` を正準導入構文とする。操作を参照する正準系列は、永続コレクションでは `std.collections.list` / `map` / `set`、可変コレクションでは `std.collections.buffer`、`table`、`vec`、`queue`、単一値の格納と共有では `std.collections.slot` を使う。型の役割と各契約への導線は同§2・§3を参照する。

列への変換を提供するコンテナは `IntoIter` を使って `std.collections.iter` と相互運用する。コンテナから列への変換と、collectorによる列からの収集は、別々の操作として確認する。`IntoIter`の公開trait定義、各型の変換時の所有権・要素型・順序、実装への接続はF272で照合する。Rustの`IntoIterator`実装や個別の変換helperだけから、全コンテナの公開契約が実装済みとは扱わない。

`Core.List`、`Core.Vec`、`Core.Map`、`Core.Set`は同§1の移行履歴として読む。5.0.0で互換経路を終了しているため、新規仕様・新規例では正準名を使う。

### 6. Iter / Collector との相互運用

次はcollectorごとの効果と失敗の規定である。失敗欄は `CollectError.kind` の値を示す。公開recordとkind・衝突キーの情報は本章§5.1、traitのmethodと関連失敗型は§5.2で確認する。

| コレクタ | 効果タグ | collector側の失敗 | 備考 |
| --- | --- | --- | --- |
| `ListCollector<T>` | `@pure` | なし | 永続リストに構造共有で格納。 |
| `VecCollector<T>` | `effect {write, mem}` | `CollectErrorKind.OutOfMemory` | 動的確保失敗を伝播。 |
| `MapCollector<K, V>` | `@pure` | `CollectErrorKind.DuplicateKey` | キー衝突時に衝突キーを返す。 |
| `SetCollector<T>` | `@pure` | なし | 同値の要素を一件にまとめ、先に受理した値を保持する。 |
| `TableCollector<K, V>` | `effect {write}` | `CollectErrorKind.DuplicateKey` | 挿入順を維持する。 |

`Collector.push`が失敗すると、`Iter.try_collect`全体を短絡させる。この失敗は`TryCollectError.Collector`として伝播し、要素の`Err`や列本体の失敗とは区別する（本章§5.2・§6）。`ListCollector`の「なし」を含め、表のcollector側の失敗と収集処理全体の成功・失敗を混同しない。

`Map.from_iter` / `Map.from_pairs` / `collect_map`は、重複キーには `kind` が `CollectErrorKind.DuplicateKey` の `CollectError` を返す。衝突キーの保存と各公開経路への射影はF264で照合する。`SetCollector` と `Iter.collect_set` は、同値の要素が後から現れても収集を続ける。同値の判定は[Setの要素同値規則](#15-stdcollectionsset)に従う。

`CollectError`から`Diagnostic`への標準変換は、`std.errors.diagnostic`と連携して定義する。変換と診断の発行は別の処理である。表の効果タグと個別の終端操作・Rust内部の監査マーカーの対応はF265・F267で確認する。

### 7. 監査・性能の共通方針

| 対象 | 共通方針 |
| --- | --- |
| 永続コレクション | 更新前の構造を破壊せず、新しいバージョンを返す |
| 可変コレクションの更新 | `Buffer` / `Table`のような可変コンテナは`effect {write}`を要求し、永続更新と区別する |
| `Table`の順序 | 挿入順を保持し、CLI出力や監査ログの再現性を重視する |

性能目標は、`List.push_front`がO(1)、`Map.insert` / `Set.insert`がO(log n)である。ここでnは更新前のコレクションの要素数を表す。計算量の目標と、上表の更新・順序の契約を分けて読む。計測済みの性能や、監査ログが自動発行されることをこの方針だけから保証しない。

### 8. 公開型と実装型の対応

公開型と Rust 実装の対応を示す。モジュールで記した型は `runtime/core/src/` にある。

| 公開名 | Rust共有実装の代表型 | 役割 |
| --- | --- | --- |
| `List<T>` | `collections::persistent::list::List<T>` | 構造共有を持つ永続リスト |
| `Map<K, V>` | `collections::persistent::btree::PersistentMap<K, V>` | 平衡木ベースの永続マップ |
| `Set<T>` | `collections::persistent::btree::PersistentSet<T>` | 永続集合 |
| `Buffer<T>` | `runtime/src/buffer_abi.rs` の可変格納領域 | 所有権と借用を管理する可変な列 |
| `Table<K, V>` | `collections::mutable::Table<K, V>` | 挿入順保持テーブル |
| `Iter<T>` | `prelude::iter::Iter<T>` | コンテナからの列化と、collectorによる収集をつなぐ |

旧表記`collections::mutable::CoreVec<T>`は、現在の共有実装では`RuntimeVec<T>`へ読み替える。旧名を公開型や互換aliasとして使う案内にはしない。

永続構造は`collections/persistent/`、可変構造は`collections/mutable/`、Iterの共有状態は`prelude/iter/base_lane.rs`を参照する。内部型の共有参照やcloneは、公開の所有権規則とは分けて読む。`IntoIter`による変換の接続はF272、低レベルABIや内部表現の差は各型別節の注記と[internal](../internal.md)で確認する。

### 9. バッチ変換ヘルパ

次の表は、列またはペア列からコンテナをまとめて作るヘルパの公開宣言を示す。戻り値を直接返すものと`Result`で返すものを区別する。`Iter`を入力に取る場合は、その所有権を消費する。

| 関数 | シグネチャ | 効果 | 説明 |
| --- | --- | --- | --- |
| `List.from_iter` | `fn from_iter<T>(iter: Iter<T>) -> Result<List<T>, CollectError>` | `@pure` | 入力順を保って永続リストを生成 |
| `Map.from_iter` | `fn from_iter<K: Ord, V>(iter: Iter<(K, V)>) -> Result<Map<K, V>, CollectError>` | `@pure` | 重複キーで `CollectErrorKind.DuplicateKey` |
| `Map.from_pairs` | `fn from_pairs<K: Ord, V>(pairs: List<(K, V)>) -> Result<Map<K, V>, CollectError>` | `@pure` | 永続ペア列からの軽量ビルダ |
| `Set.of_iter` | `fn of_iter<T: Ord>(iter: Iter<T>) -> Result<Set<T>, CollectError>` | `@pure` | 重複要素を正規化して収集 |
| `Buffer.from_iter` | `fn from_iter<T>(iter: Iter<T>) -> Result<Buffer<T>, CollectError>` | `effect {mem, panic}` | 可変な列へ順に収集 |
| `Table.collect_from` | `fn collect_from<K, V>(iter: Iter<(K, V)>) -> Result<Table<K, V>, CollectError>` | `effect {write}` | 挿入順を保って収集 |

`Map.from_iter` / `Map.from_pairs` / `collect_map`は、重複キーには `kind` が `CollectErrorKind.DuplicateKey` の `CollectError` を返す。`Map.from_pairs`は、DSLの標準環境やテーブル初期値をペアのリストで構造的に宣言するための入口である。利用者が`Map.insert`を連鎖させる必要はない。

`List.from_iter` は成功時に収集したListを返す。監査情報も必要な場合は `Iter.collect_list` を使う。列の取得中に失敗した場合、`List.from_iter` は失敗原因の `CollectError` を返す。

6宣言の正準path、戻り値と監査情報、個別効果、実装への接続はF274で照合する。Set収集の重複規則は§15の§6を参照する。

### 10. 順序保証と更新契約

| 対象・操作 | 更新・順序の契約 |
| --- | --- |
| `List` / `Map` / `Set` | 永続データ構造として、`insert` / `update` / `diff`などは既存構造を破壊せず、新しい値を返す |
| `List.fold` / `Iter.fold` | どちらも左から右へ評価し、同じ評価モデルで読める |
| `Map.keys` | キー昇順で返す |
| `Table.iter` | 挿入順で返す |
| `Table`から`Map`への変換 | `Ord`に基づいて再ソートしてよい |

この更新規則は、各型が公開する操作に適用する。同名の`insert` / `update` / `diff`をすべての型に追加する指定ではない。型ごとの引数・戻り値・失敗条件は個別契約を参照する。

`Table`の挿入順と`Map`のキー順を区別する。`Table`から`Map`への変換で順序が変わっても、元の`Table`の順序規則がキー昇順へ変わるわけではない。公開の順序・非破壊更新の契約と、内部の借用・所有権やcarrierの構成も分けて確認する。

### 11. 監査・差分との連携

`Map.merge` / `Set.diff`などは、設定差分やデータ更新を追跡する監査フローで使うことを想定する。`change_set`は上位の変更単位、`audit_id`は診断と監査で同じ事象を追う識別子として読み分ける。これらは高度運用向けの注記であり、すべてのAPIが必須で埋めるという意味ではない（[std.system §10・§11](../system/reference.md)）。

`CollectError`から`Diagnostic`への共通変換は、`std.errors.diagnostic` / `std.system.audit`と連携して定義する。失敗の生成、診断への変換、監査・診断の発行は別の処理である。操作を呼ぶだけで監査ログが自動発行されるとは扱わない。

可変コンテナの操作履歴は、`ChangeTrace`や`AuditEnvelope.metadata`と整合するキー体系で扱う。collector名、失敗種別、順序、衝突キーのメタデータ名は[`std.system`](../system/reference.md) §11を正本とする。公開失敗情報からmetadataへの射影と各consumerへの接続はF264で照合し、内部の差分helperがあることだけで情報保存を実証済みにしない。

### 12. 性能・使用例の導線

| 読む目的 | 参照先と役割 |
| --- | --- |
| 性能を同じ条件で比較する | [ベンチマーク運用ガイド](../../../docs/guides/tooling/benchmarks.md)。計測手順、成果物、Iterの終端・先読み・容量確保・短絡条件を揃えるためのメモ |
| 収集先とパイプラインを選ぶ | [Remlプログラミング V06](../../../docs/books/programming/volumes/V06-collections-iterators.md)。順序、データの形、途中終了の条件から収集先を選ぶ |

収集先の選び方と短絡終了の設計は[Remlプログラミング V06](../../../docs/books/programming/volumes/V06-collections-iterators.md)で扱う。独自実装は[Collectorの契約](#52-collector-契約)に従う。旧ガイドとfixtureの対応はF266に記録する。

spec-matrixの最小例の参照先は、次の`S3-2-*`系ケースである。

| 例 | 確認する構成 |
| --- | --- |
| [A1: 導入](tests/matrix/S3-2-A1-E01-core-use-collections.reml) | 標準の名前空間、構築、型注釈 |
| [B1: List](tests/matrix/S3-2-B1-E01-list-basic.reml) | 局所定義したList操作とfold |
| [B2: Map/Set](tests/matrix/S3-2-B2-E01-map-set-basics.reml) | 局所定義したMap/Set操作 |
| [C1: 可変コンテナ](tests/matrix/S3-2-C1-E01-mutable-collections.reml) | `Buffer` の伸長と取り出し、`Slot` の明示共有、`Table` の更新 |
| [D1: 変換](tests/matrix/S3-2-D1-E01-collector-conversions.reml) | 局所定義した型と変換helperのつなぎ方 |

これらの型alias・関数定義・stubは、標準ライブラリの実体とは区別する。例の受理や実行だけで、正準APIの登録、所有権、順序、監査、全engineの対応を証明したとはしない。規則の正本は本章の各契約である。

### 13. 設計決定事項

次の4点を、系列の役割を選ぶための既存の設計決定として読む。

| 対象 | 決定した役割・境界 |
| --- | --- |
| デフォルトの連想構造 | ハッシュベースではなく、順序安定性を優先する`Map` / `Set`を採用する |
| `Table` | 挿入順を保持する作業用コンテナとし、その順序が必要な場面で使う |
| 格納領域の効果 | `Slot` の読み取りは `read`、格納値の更新は `write`、共有ハンドルの追加は `rc` で表す |
| 明示共有 | 格納領域を共有するときは `Slot.share` を使う。生ポインタを扱う入口は `std.interop.c.raw` にある |

各操作の詳細は型別契約、raw境界は[`std.interop`](../interop/reference.md)を参照する。設計上の役割、個別APIの規則、実装や監査の対応状況を分けて確認する。

### 14. 変換 API 導線

コンテナ間の変換は、入力と出力の型、借用か消費か、公開面の状態を分けて読む。次の§14.1は既存の正式な変換導線、§14.2は公開面への昇格前の計画を示す。同じ方向のRust helperが存在しても、計画名がそのままRemlの公開APIになるとは限らない。

#### 14.1 正式 API

| 変換の案内名 | 入出力・所有権の案内 | 読み合わせる契約 |
| --- | --- | --- |
| `std.collections.buffer.freeze` | `&Buffer<T>` から独立した永続 `List<T>` を取得する。要素型は `Immutable` と `Shareable` | §20 の Buffer と §12 の List |
| `std.collections.list.to_iter` と `std.collections.buffer.from_iter` | リストから作った `Iter<T>` を消費して `Buffer<T>` へ収集する | §12 の List と §20 の Buffer |
| `std.collections.table.freeze` | `&Table<K, V>` から独立した永続 `Map<K, V>` を取得する。キー型は `CollectionKey`、値型は `Immutable` と `Shareable` | §16 の Table と §14 の Map |

#### 14.2 計画 API

次は、変換の方向性を固定するためにoverviewへ残す計画の署名である。現行公開APIの利用例としては扱わない。

- `list_to_set`: `fn list_to_set<T: Ord>(list: List<T>) -> Set<T>`
- `map_keys`: `fn map_keys<K: Ord, V>(map: Map<K, V>) -> Set<K>`
- `map_values`: `fn map_values<K, V>(map: Map<K, V>) -> List<V>`
- `map_to_table`: `fn map_to_table<K, V>(map: Map<K, V>) -> Table<K, V>`
- `collect_duplicates`: `fn collect_duplicates<T: Ord>(list: List<T>) -> Map<T, int>`
- `group_by`: `fn group_by<T, K: Ord>(list: List<T>, f: (T) -> K) -> Map<K, List<T>>`

これらの計画APIは、まだ公開面へ昇格しない。特に、計画名`map_keys`の`Set<K>`返値と、既決の正準`std.collections.map.keys`の`Iter<K>`返値は別の面として読む。Rustのキー集合helperが存在しても、公開`Map.keys`の結果型をSetへ変更する根拠にはしない。`map_values`のList返値も、正準`std.collections.map.values`のIter返値と区別する。

採用する場合は、公開名と型、効果、所有権、順序、失敗、監査、実装と例の対応を確認する。現行の公開操作を使った組合せと、新しい計画名の公開を区別し、具体的な接続はF272・F274へ引き継ぐ。


## 12. `std.collections.list`

本節は永続リスト `List<T>` の正準仕様である。元のリストを保持したまま新しいリストを作る更新と、`Iter` との相互変換・収集を扱う。操作の署名は同§4、入力条件や所有権は同§5、収集器との関係は同§6で定める。

### 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {mem}` |
| 契約参照モジュール | `std.errors`, `std.collections.iter` |
| 相互参照 | [コンテナ系列の共通方針](reference.md#11-コンテナ系列-overview), [Iterの位置付け](reference.md#1-位置付け), [Buffer の個別契約](reference.md#20-slot-と-buffer-の試験提供) |

`@pure`と`effect {mem}`は、本節で使う効果の分類である。各操作に必要な効果は個別の署名・契約で確認する。永続更新であることと、メモリ確保の内部実装や監査マーカーは区別する。正式仕様という文書の位置付けも、各実行engine・targetの対応完了を示すものではない。

契約参照モジュールは、失敗型と列処理の契約を読み合わせるための参照先である。実装のimport / link依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

### 1. 位置付け

`List`を永続コレクションの基準型とする。更新前の値を保持しながら、新しいListを使えることを前提に読む。宣言的パイプラインでは、`Iter`で列を変換・収集する処理と、Listへ戻す処理の境界を本節で確認する。変換入口の名前・結果型・実装への接続は、§11内§9・§14とF272・F274を読み合わせる。

旧来の構造説明で使う`Box<List<T>>`と、現在の不透明な公開型`List<T>`の位置付けは同§4を参照する。plain `Box<T>`の所有権・補助操作は[同§5.3](reference.md#53-boxtの所有権契約)に定める。公開型の宣言、構造を理解するための旧モデル、各engine内部のノード表現を区別する。

`Core.List` / `Core.Collections.List`は移行前の名前である。5.0.0の旧API終了に従い、本節に残る旧名の互換説明は移行履歴として読む。現在の公開契約の正本は`std.collections.list`であり、旧名を新規コードの導入先にはしない。

### 2. 初期 API 範囲

`List<T>`を使う操作は、次のまとまりで読む。表は同§4の宣言へ進むための一覧であり、各操作の入力条件・失敗・所有権は同§5で確認する。

| 目的 | 宣言する操作 |
| --- | --- |
| 構築・連結 | `empty`, `singleton`, `push_front`, `append` |
| 変換・畳み込み | `map`, `fold` |
| 列との相互変換 | `to_iter`, `of_iter`, `from_iter` |
| Vecへの変換 | `as_vec` |
| 要素数と境界を扱う操作 | `len`, `get`, `insert`, `remove`, `slice` |

`of_iter`の直接List返値と、`from_iter`の`Result`返値・監査非返却は区別する。公開宣言の表記、正準pathへの導入、各engineでの実装接続はF272・F274で追跡し、一覧だけで対応完了を示さない。

### 3. 互換運用

旧`Core.List` / `Core.Collections.List`は、5.0.0で互換経路を終了した移行元の名前である。正本の参照先と公開契約は`std.collections.list`に統一し、旧名の維持を現在の保証として読まない。

現在の`std.collections.list.iter` / `length`は、§5.0のordinary-public互換forwarderに含まれる。正準targetはそれぞれ`list.to_iter` / `list.len`であり、旧Core名の終了とは別の移行条件に従って保持する。公開名、旧名、forwarderの削除条件を区別する。

### 4. 公開型と基本 API

次は、標準ライブラリが提供する公開型と関数の宣言断片である。[P13の承認済み公開モデル](decisions/p13-003-collections-reopen-judgment.md)に従い、`List<T>`は不透明な永続型として扱う。利用者が標準Listのノードをrecord literalや公開Cons/Nil constructorから直接構築する宣言ではない。

```reml
pub type Box<T>

@must_use
pub type List<T>

fn empty<T>() -> List<T>
fn singleton<T>(value: T) -> List<T>
fn push_front<T>(list: List<T>, value: T) -> List<T>
fn append<T>(left: List<T>, right: List<T>) -> List<T> where T: Shareable
fn map<T, U>(list: List<T>, f: (T) -> U) -> List<U>
fn fold<T, S>(list: List<T>, init: S, f: (S, T) -> S) -> S
fn to_iter<T>(list: List<T>) -> Iter<T>
fn of_iter<T>(iter: Iter<T>) -> List<T>
fn from_iter<T>(items: Iter<T>) -> Result<List<T>, CollectError>
fn insert<T>(items: List<T>, index: int, value: T) -> Result<List<T>, BoundsError>
fn len<T>(items: List<T>) -> int
fn get<T>(items: List<T>, index: int) -> Option<T>
fn remove<T>(items: List<T>, index: int) -> Result<(T, List<T>), BoundsError>
fn slice<T>(items: List<T>, range: Range<int>) -> Result<List<T>, BoundsError>
```

旧版では、`Cons(head: T, tail: Box<List<T>>)`と`Nil`でListの構造を説明していた。この表記は間接化と再帰構造を理解するための旧モデルとして残す。現在の公開constructorやpattern matchの規則を追加するものではなく、runtimeの型tag付きnodeやnull表現も同§5.2の内部契約として読む。plain `Box<T>`自体の公開契約は同§5.3で確認する。

`append` は左、右の順で要素を並べたリストを返す。両方の入力は呼出し後も使えるため、要素型には `Shareable` が必要になる。一意所有の要素は、消費する `for` や分解で移動できる。 コレクションの公開契約

`xs.push_front(value)` は `std.collections.list.push_front(xs, value)` と同じ先頭追加を行う。結果は追加後の新しいリストで、`xs` の要素と順序は保たれる。`xs.get(index)` と `xs.len()` も同名の関数と同じ結果を返す。`&List<T>` から呼ぶときは、`List<T>` に `Shareable` が必要になる。

```reml
let base: List<int> = [1, 2]
let values = base.push_front(3)
for value in values {
  printf("{}\n", value)
}
```

### 5. 契約

ここでは、性能の要件、列との変換、添字・範囲の条件を分けて定める。

| 操作 | 性能・評価戦略の要件 |
| --- | --- |
| `push_front` | O(1)を維持する |
| `append` | ネイティブは左のリストの要素数に比例し、右のリストのノードを共有する。連続表現を使う実行方式では両方の要素数に比例する |
| `map` / `fold` | 大きなListでも破綻しない評価戦略を取る |

`map` と `fold` の要素数と使用メモリは、各実行方式の計測で照合する。 実行台帳 F277

`List.fold(list, init, f)` は左から順に `f(蓄積値, 要素)` を一度ずつ呼ぶ。空のリストは初期値を返す。蓄積値はリストの要素型と異なっていてもよく、整数列から二分探索木を組み立てる用途にも使える。 [二分探索木の例](../../../docs/examples/collections/binary_search_tree/main.reml)

LLVM AOT の `List.fold` は走査元を保持し、先頭から要素を一つずつ取得する。走査に必要な作業領域は入力の要素数に依存しない。`f` が `panic` を起こした時点で走査を終了し、その時点で保持している蓄積値を解放して呼び出し元へ伝える。 [勾配降下法の例](../../../docs/examples/numerics/gradient_descent_line_fit/main.reml)

`len(list)` と `list.len()` は `std.collections.list.len(list)` と同じ要素数を返す。空のリストの要素数は `0` である。

`to_iter` はリストの先頭から順に要素を返す `Iter<T>` を作る。`len(list)` と `List.to_iter(list)` は公開 MIR と LLVM AOT で使える。 [離散フーリエ変換の実行例](../../../docs/examples/numerics/discrete_fourier_transform/main.reml)

`from_iter` は `ListCollector` を再利用して入力順を保ち、成功時に `CollectOutcome.value` を取り出す。監査情報を返さない簡便APIとして、監査付きの収集結果と区別する。

次の表で、`length`は操作前のListの要素数を表す。`insert`・`remove`・`slice`は入力Listを変更しない。

| 操作 | 成功する条件と結果 | 失敗する条件と結果 |
| --- | --- | --- |
| `get` | `0 <= index < length`。`T: Shareable` を要求し、対象の要素を所有する `Some(value)` を返す | 範囲外は `Option.None` |
| `insert` | `0 <= index <= length`。新しいListを返し、`index == length`なら末尾へ追加する | 範囲外は`BoundsError` |
| `remove` | `0 <= index < length`。削除値と、独立した新しいListを返す | 範囲外は`BoundsError` |
| `slice` | 半開区間`start..end`。`0 <= start <= end <= length`の範囲を新しいListとして返す | 負境界、`start > end`、`end > length`は`BoundsErrorKind.InvalidRange` |

たとえば、空Listへの`insert`は`index == 0`を受理するが、空Listの`remove`には成功する添字がない。`slice`の有効範囲内で`start == end`なら、空のListを返す。`start < end == length`なら、末尾の要素まで取り出す。

`len`は要素数を公開型`int`で返し、互換`length`と同じ値を返す。境界失敗の公開情報と各engineでの結果・所有権の対応はF276で照合する。

公開 MIR の `get` は、入力の `List<T>` を受け取って対象の要素を結果へ移し、残った一時値を解放する。所有権を移す要素を含む入力は値渡しの移動規則に従う。`freeze` で得た不変な `List<T>` では、同じリストから複数回読み出せる。 [凍結結果の契約](#20-slot-と-buffer-の試験提供)

#### 5.1 境界診断

`insert`・`remove`・`slice`は、次の共通の失敗型を使う。コードは公開型の宣言断片である。

```reml
pub type BoundsErrorKind = NegativeIndex | IndexOutOfBounds | InvalidRange

pub type BoundsError = {
  kind: BoundsErrorKind,
  index: int,
  length: int,
  message: string,
}
```

`BoundsError`は操作が生成する読み取り専用のrecordである。利用者がrecord literalで任意に構築する型ではない。4つの公開fieldを読み取って失敗を確認する。

| field | 公開する情報 |
| --- | --- |
| `kind` | `NegativeIndex`・`IndexOutOfBounds`・`InvalidRange`からなる失敗種別 |
| `index` | 操作が報告する添字 |
| `length` | 操作が報告するListの要素数 |
| `message` | 失敗の説明 |

内部causeやpointer値は公開fieldへ含めない。操作ごとに別のerror型を追加せず、3操作でこの型を再利用する。`slice`で報告する`index`の対応やfieldの検査・実行経路はF276で照合し、内部providerの値だけで公開規則を補わない。

#### 5.2 runtime 所有権契約

利用者に対する寿命の保証と、nativeの内部表現・参照カウント操作を分けて読む。公開型は同§4の不透明な`List<T>`であり、内部nodeの形を公開constructorやpatternの規則として使わない。

| 操作・結果 | 入力と結果の所有権 |
| --- | --- |
| `empty`・`push_front`・`push_back`・`append`・`filter`・`range`・`reverse`・`zip` | 入力Listと入力要素を借用し、owned-or-nullな結果を返す。永続更新は入力を破壊しない |
| `remove`・`slice`の成功結果 | 入力を変更せず、入力Listを先にdropしても結果payloadは有効である |
| `List.iter` / `to_iter`の結果 | 走査元Listを先にdropしても、返したiteratorで走査を継続できる |
| `pop_front`の成功結果 | tupleがheadとtailを内側の所有値として保持し、入力Listを先にdropしても有効である |
| `head`の結果 | nullableな`Option<T>`のpayloadを保持したowned結果として返し、入力Listを先にdropしても有効である |

nativeの正準carrierは、空List（内部モデルの`Nil`）をnull、非空List（`Cons`）を型tag付きReml ARC nodeで表す。各nodeは格納した`head`と共有`tail`をretainし、最後のownerの`dec_ref`で両者をreleaseする。iteratorは走査元Listのroot ownerを保持し、`pop_front`のtupleと`head`の結果も必要なpayloadをretainする。

List値の新規ownerを直接束縛するときはmoveし、既存値からのcopyは`inc_ref`を行う。通常・早期returnを含むscope終了は`dec_ref`を行う。これらは同じ値を共有するownerを管理する内部処理であり、永続更新を破壊的更新に変えるものではない。

Rust providerには正準の型tag付きList nodeと移行互換のarray carrierを受理する経路がある。公開MIRの配列表現など、各engineの内部表現やowner管理をnativeのnode契約と同一視しない。構築・patternの対応はF275、境界結果と寿命の接続はF276で追跡する。

Wasm Coreのゲストランタイムでは、`empty`、`singleton`、`is_empty`、`pop_front` を提供する。`pop_front` は空の入力から `None` を返す。成功時のタプルは先頭要素と、新しい配列状の領域に保持した残りのListを所有する。入力を先に破棄しても両方を利用できる。 [Wasm Coreでの標準API可用性](../../../compiler/backend/wasm/reference.md#6-standard-api-availability)

現在のnative `append`は左辺nodeを複製し、右辺tailを共有するO(n)実装である。このnは左辺Listの要素数を表す。同§5の平均O(log n)は将来のデータ構造目標であり、現在のABIの性能保証には含めない。

#### 5.3 `Box<T>`の所有権契約

`Box<T>`は、値を間接的に保持し、その所有権を管理する不透明型である。Box自体は一意に所有し、暗黙にcopy/cloneしない。preludeからplain `Box<T>`として使い、再帰的なADTの間接化と単項`*`による取り出しに用いる。正準 helper は `Box.of` と `Box.unbox` である。 [Box の公開契約の経緯](decisions/p13-004-collections-reopen-judgment.md)

| 操作 | 所有権の移送と利用後の状態 |
| --- | --- |
| `Box.of(value)` | 引数評価で得たpayloadの所有権を、新しいBoxへ移す |
| `Box.unbox(box)` | Boxを消費し、格納したpayloadの所有権を呼出側へ移す |
| `*box` | `Box.unbox(box)`と同じ消費・移送規則でpayloadを取り出す |

消費後のBoxは再利用できない。値を取り出すことと、payloadを破棄することを区別する。payloadの引数評価でcopyを作る場合も含め、呼出側の値と移送するownerの対応は公開所有権規則に従う。

`T: Immutable` なら `Box<T>: Immutable` が成立する。すべての枝がこの条件を満たす再帰 ADT も不変と判定する。`Box<T>` の所有権は一意で、`Shareable` の制約を満たさない。 [再帰 ADT の公開例](../../../tests/examples/runtime_smoke/language-immutable-box-owner-smoke.reml)

nativeでは、`REML_TAG_BOX`を持つReml ARC objectをcarrierとする。payloadを取り出さずに最後のBox ownerをdropした場合は、そのpayloadを一度だけreleaseする。取り出して所有権を移したpayloadは、Boxのdestructorから再度releaseしない。

型ごとのpayloadは、型を消去したReml value pointerで運ぶ。scalarはbackendがbox化して渡し、取り出した結果を期待型へ戻す。providerへ渡すBoxがnull、または異なるtype tagなら、処理を続けず拒否する。これらの内部ABI検査と、言語側の消費後利用の拒否は別々に検証する。公開path・lowering・各engineへの接続はF260で追跡する。

### 6. `ListCollector` と学習モデル整合

`ListCollector`は、構造共有を前提とした永続Listの収集器である。`Iter.collect_list`の標準経路として使い、`CollectOutcome.value`の並びを入力イテレータの訪問順に一致させる。

Listを得る入口でも、入力型・失敗型・監査情報の返し方は同じとは限らない。次は既存の宣言を読み分けるための表である。表の`E`は要素に含まれる失敗型、`C`はListを収集先にするbuilderの型を表す。正準署名は本章§5・§5.2と同§4を参照する。

| 入口 | 入力と収集先 | 戻り値・監査情報の境界 |
| --- | --- | --- |
| `Iter.collect_list` | `Iter<T>`からListへ収集する | `Result<CollectOutcome<List<T>>, CollectError>`。値と監査情報を返す |
| `List.from_iter` | `Iter<T>`を`ListCollector`経路で収集する | `Result<List<T>, CollectError>`。成功時にvalueを取り出し、監査情報を返さない |
| `Iter.try_collect` | `Iter<Result<T, E>>`とbuilderを受け、Listを収集先に選ぶ | `Result<CollectOutcome<List<T>>, CollectFailure<TryCollectError<E, via(Collector<T, CollectOutcome<List<T>>> for C)::Error>>>`。どちらの結果からも監査情報を読める |

旧略記`Iter.try_collect(ListCollector)`は、収集器を使ってListへ集める役割を説明したものである。通常の列と`Result`列を同じ入力として扱ったり、上の3入口を同型のaliasとみなしたりしない。builderを明示する公開traitの契約は本章§5.2に従い、具体的なcollector型・構築式の導入はF265・F272で追跡する。

`List.fold`と`Iter.fold`は、どちらも左結合で左から右へ評価する。この共通の評価順により、ListとIterで同じ畳み込みの考え方を使える。

Listへ戻した後も`@pure`契約を維持し、collectorは追加の可変状態を利用者へ露出してはならない。内部のメモリ確保や効果マーカー・監査記録と、公開の効果契約を区別する。監査情報の射影・保存と効果の実装対応はF264・F267、宣言と各engineの接続はF261・F274で確認する。


## 13. `std.collections.vec`

旧 `Vec<T>` と `std.collections.vec` は、[§20 の `Buffer<T>`](#20-slot-と-buffer-の試験提供) に移行した。

| 旧操作・用法 | 移行先 |
| --- | --- |
| `Vec.new()` | `Buffer([])`。空のバッファには必要に応じて型注釈を付ける |
| `Vec.with_capacity(n)` | `Buffer.with_capacity(n)` で `Result<Buffer<T>, CollectError>` を処理する |
| `Vec.push(vec, value)` が返す別名を使う | `Buffer.push(buffer, value)` で書き込み借用し、以後も元の所有ハンドルを使う |
| `Vec.pop(vec)` | `Buffer.pop(buffer)` で末尾の所有値を `Option<T>` として受け取る |
| `Vec.collect_from(iter)` | `Buffer.from_iter(iter)` の結果を処理する。監査付きなら `std.collections.iter.collect_buffer` を使う |
| 同じ格納場所を複数の所有者から使う | `Buffer.share(buffer)`。読み取り専用なら `Buffer.view(buffer)` |
| 可変な列から独立した永続リストを取得する | `Buffer.freeze(buffer)`。要素型には `Immutable` と `Shareable` が必要 |

容量の再配置・縮小、添字と要素の借用、失敗時の取り扱いは §20 に従う。旧 `Vec.push` の別名と追加所有者を使うコードは、移行先で明示的に共有するか、更新後に元の所有ハンドルを再使用する。 旧 API の検証記録


## 14. `std.collections.map`


本節は、キー順が安定した永続連想配列`Map<K, V>`の正準仕様である。検索・非破壊更新・併合、キーと値の反復、列からの収集を扱う。公開型・署名は同§4、署名差分の方針は同§5、順序と所有権は同§6・§6.1、収集器は同§7を参照する。

### 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure` |
| 旧公開名（終了済み履歴） | `Core.Map`, `Core.Collections.Map` |
| 正準名 | `std.collections.map` |
| 契約参照モジュール | `std.errors`, `std.collections.iter`, `std.errors.diagnostic`, `std.encode.schema` |
| 相互参照 | [コンテナ系列の共通方針](reference.md#11-コンテナ系列-overview), [Setの個別契約](reference.md#15-stdcollectionsset), [`std.encode`](../encode/reference.md) |

`@pure`は公開の効果契約を示す。個別操作やcallbackの条件は各署名・契約で確認し、内部の確保・ARC処理・監査マーカーと区別する。正式仕様という文書の位置付けも、各実行engine・targetの対応完了を示すものではない。

契約参照モジュールは、失敗型・列処理・診断変換・schemaとの連携を読み合わせるための参照先である。実装のimport / link依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

### 1. 位置付け

`Map`は、入力を保ったまま新しい値を返す永続連想配列である。走査ではキー昇順を使い、挿入順とは区別する。挿入順を保つ処理が必要なら[Tableの個別契約](reference.md#16-stdcollectionstable)を参照する。更新・収集時の衝突や個別の引数・結果は、同§4以降で確認する。

公開APIの正本は`std.collections.map`である。共有Rust実装の`PersistentMap`と内部btree、各engineのcarrierは、Remlの公開型・source pathと読み分ける。内部型名やlayoutをそのまま新しい公開alias・ABI保証とみなさず、公開宣言と承認済みモデルの対応は同§4で照合する（F260）。

設定、監査metadata、schema diffは、Mapを共通基盤として使う場面である。用途としての連携と、各APIが返す値・診断・監査情報の契約を区別する。Mapを使うことだけで監査ログが自動発行されるという意味にはしない。

旧`Core.Map` / `Core.Collections.Map`は、5.0.0で互換経路を終了した移行元の名前である。同§3に残る互換説明も移行履歴として読み、旧名を新規コードの導入先や現在維持するaliasにはしない。

### 2. 初期 API 範囲

公開型は`Map<K, V>`である。本節の基本APIは、目的ごとに次の10関数へ分けて読む。個別の型制約と返値は同§4で確認する。

| 目的 | 関数 | 読み取る契約 |
| --- | --- | --- |
| 空のMapを作る | `empty` | キーと値の型を指定して空の値を得る |
| 検索する | `get` | キーに対応する値の有無を`Option<V>`で受け取る |
| 更新・併合する | `insert`, `update`, `merge`, `remove` | 入力を保つ更新と、衝突・削除時の返値を確認する |
| キー・値を反復する | `keys`, `values` | キー順に対応する`Iter`を得る |
| 列から収集する | `from_iter`, `from_pairs` | 入力が`Iter<(K, V)>`か`List<(K, V)>`かを区別し、`Result`で結果を受け取る |

この一覧は本節の宣言範囲を示す。実行経路ごとの対応状況は、同§4末尾の実装注記で確認する。収集の監査情報を含む結果と値本体の違いは同§7、共通の変換入口は§11内§9で扱う。

### 3. 互換運用

重複キーと順序保証の正本は本節であり、公開APIの参照先は`std.collections.map`へ統一する。

旧`Core.Map` / `Core.Collections.Map`の互換経路は5.0.0で終了している。従来の「互換aliasとして維持する」という説明は移行時の記録であり、現在の導入先にはしない。

普通の関数名`empty_map`は、`std.collections.map`内に残る互換入口である。`empty`と同一署名・同一結果を保ち、新規コードでは`empty`を使う。この関数名の互換性と、旧Core名前空間の終了は別の契約である。`empty`をPreludeへ浅く再exportする案内にはせず、利用する名前空間を明示する。

### 4. 公開型と基本 API

`Map<K, V>`は、キーの型`K`と値の型`V`を持つ不透明な永続型である。内部のノード、フィールド、コンストラクタは公開しない。利用者は公開関数を通じてMapを作り、検索・更新する。

```reml
@must_use
pub type Map<K, V>

fn empty<K, V>() -> Map<K, V>
fn get<K: CollectionKey, V>(map: Map<K, V>, key: K) -> Option<V>
fn contains_key<K: CollectionKey, V>(map: Map<K, V>, key: K) -> bool
fn len<K, V>(map: Map<K, V>) -> int
fn insert<K: CollectionKey, V>(map: Map<K, V>, key: K, value: V) -> Map<K, V>
fn update<K: CollectionKey, V>(map: Map<K, V>, key: K, f: (Option<V>) -> Option<V>) -> Map<K, V>
fn merge<K: CollectionKey, V>(base: Map<K, V>, delta: Map<K, V>, f: (V, V) -> V) -> Map<K, V>
fn keys<K, V>(map: Map<K, V>) -> Iter<K>
fn values<K, V>(map: Map<K, V>) -> Iter<V>
fn remove<K: CollectionKey, V>(map: Map<K, V>, key: K) -> (Option<V>, Map<K, V>)
fn from_iter<K: CollectionKey, V>(iter: Iter<(K, V)>) -> Result<Map<K, V>, CollectError>
fn from_pairs<K: CollectionKey, V>(pairs: List<(K, V)>) -> Result<Map<K, V>, CollectError>
```

**公開型と内部名:** この不透明型宣言は、[P13の承認済み公開モデル](decisions/p13-003-collections-reopen-judgment.md#承認済み公開モデル)と現行の型登録に合わせた説明である。旧草案の`pub type PersistentMap<K, V>` / `pub type Map<K, V> = PersistentMap<K, V>`は型別名を使った表示の履歴として残す。共有Rust実装の`PersistentMap`という名前から、別の公開物理型や現在有効なReml型別名を導かない。

`get`は公開境界で値の`Option<V>`を返し、Rust内部の`Option<&V>`とは区別する。`keys` / `values`は`Iter`、`remove`は削除値の有無と新しいMapの組を返す。引数と返値は上記の宣言で、操作別の順序・衝突・所有権は同§5以降で確認する。

`get`、`contains_key`、`len`、`insert`、`update`、`remove`、`merge` は `map.get(key)` のようにメソッドとしても呼べる。`map[key]` は値を読み、キーがなければ `panic` する。`Map` は不変なので `map[key] = value` は書けず、`map = map.insert(key, value)` で置き換える。結果を使わない更新には `effects.contract.must_use` を警告する。 [キーを指定する `[]`](../../../spec/values/values-and-types.md#キーを指定する-)

`len` は登録したキーの数を返す。要素数は `Map` が保持しているので、大きさによらず一定の時間で済む。

`update` は、キーに対応する値を `Option<V>` として `f` へ一度だけ渡し、`f` が返した `Some` の値を登録する。`None` を返すとキーを取り除く。キーがなく `f` も `None` を返したときは、同じ内容の `Map` を返す。

```reml
let counts = counts.update(word, count => Some(count.unwrap_or(0) + 1))
```

**実装との照合:** 選定frontendでは`from_iter`の公開入口が未解決であり、既存の宣言との接続はF261/F274で追跡する。また、修飾された未宣言memberの受理だけを公開constructorの存在証明にしない。不透明型・名前解決・各engineの対応はF260を含む実行台帳で区別して記録する。文書の同期を全実行経路の適合完了とはしない。

### 5. シグネチャ差分の統一方針

公開の引数・返値は同§4の署名を正本とする。Rust内部の参照や補助関数の型を、そのままRemlの公開型へ読み替えない。

| 操作 | 公開の結果と条件 | 内部実装との読み分け |
| --- | --- | --- |
| `get` | `Option<V>`を返す。言語境界では値として扱う | Rust内部の`Option<&V>`を公開式へそのまま返す契約ではない |
| `keys` / `values` | `Iter<K>` / `Iter<V>`を返す。両者は同じキー昇順に対応し、入力Mapを先にdropしても反復を継続できる | 内部の配列・Listや借用走査はIterを支える実装であり、公開の返値を置き換えない |
| `merge` | baseとdeltaを変更しない。両方にあるキーごとにだけ`f(base_value, delta_value)`を1回呼ぶ | resolverの公開引数は値2個であり、Rust補助関数のキー引数を追加しない |
| `remove` | 削除値の`Option<V>`と独立した新Mapの組を返す。キーがなければ`None`と入力と同値な別ownerのMapを返す | 値が見つからない場合も、戻り型を`Option<Map<K, V>>`へ縮めない |

この順序・resolver・独立ownerの契約は、[P50のMap公開契約](decisions/p50-collections-portable-std-multi-layer-gap-002-first-judgment.md)に対応する。公開値の独立性と、ノードをすべて複製するか共有するかという内部構造は別に扱う。

`from_iter` / `from_pairs`は、ともに重複キーを拒否する。失敗は`CollectError`レコードで返し、その`kind`は`CollectErrorKind.DuplicateKey`である。旧表記`CollectError::DuplicateKey`は、この失敗種別を示す略記として読む。公開レコードのフィールドと生成権限は、[本章§5.1「公開収集結果・エラー型」](#51-公開収集結果エラー型)で確認する。Rustの`FromIterator`や、直接Mapを返す別入口`from_list`を、同じ失敗型・重複規則の別名にはしない（F264/F274）。

### 6. 順序保証

Map の走査順はキー昇順である。`keys` と `values` もこの順序に対応する。Map、Set、Table でキーを比較する操作と標準のキー付き収集器は、組み込み制約 `CollectionKey` を要求する。空のコンテナの生成と比較を行わない走査には、追加の証明を求めない。

整数・浮動小数点・`bool`・`char`・`string`・`bytes`・単位値はこの制約を満たす。タプル・レコード・列挙型は、すべてのフィールドとペイロードに同じ規則を適用する。`Option` と `Result` は全ケースの型を検査する。`Slot`、`Buffer`、借用、ポインタはキーに使えない。不変な `List`、`Map`、`Set` も初期のキー型には含めない。

比較結果が等しいとき、登録・検索・重複検査でも同じキーとして扱う。浮動小数点ではすべての NaN を同じキーとし、符号付きゼロも同一とする。`bytes` は各バイトを符号なし整数として辞書順で比較し、同じ接頭辞では短い列を先に置く。重複診断の生バイト列は `0x` と小文字の16進表記で示す。

`string` キーには [文字列の元の列に基づく等値と順序](../../../spec/values/text-and-unicode.md#順序比較) を使う。たとえば `"é"` と `"e\u{0301}"` は別のキーとして登録できる。正準等価な表記を同じキーにしたい場合は、登録時と検索時の両方でキーをNFCに揃える。

監査ログ、CLI出力、差分比較でMapを使う場合も、この安定順序を基盤とする。Map自体の順序保証と、ログ・診断・監査を発行する処理の責務は分ける。

既定実装を平衡木ベースとする要件は維持する。ただし、順序が正しいことだけでは平衡木や計算量への適合を証明しない。現行の最小runtimeとの性能差は同§6.1で区別する。

### 6.1 runtime 所有権契約

Map本体は`REML_TAG_MAP`を持つReml ARCオブジェクトである。各entryは格納時にkey/valueのownerをretainし、そのMapのlast-dropで各保持分を一度だけreleaseする。同じ値を複数のMapが保持する場合も、保持したownerごとに対応させる。

| 境界 | 保持する契約 |
| --- | --- |
| `insert`の入力と結果 | 入力Mapを変更せず、キー昇順の独立したowned Mapを返す。同値のキーが登録済みなら、結果のMapでは格納したキーを保持し、対応する値を置き換える |
| `get`の結果 | 公開境界では入力Mapの内部参照を露出させず、値のownerを成立させる。正準native ABIは見つかった値をretainして返す |
| `keys` / `values`のIter | 返却Iterが入力Mapから独立したownerを保持する。native側でList等を経由しても、Mapのownerだけに寿命を依存させない |
| `to_list`のList | 各entryをowned tupleへ変換し、返却Listがtupleを保持する。入力Mapを先にdropしてもListは有効である |

これらの独立性は、すべての値へ新しい`Clone`制約を課すことや、全要素を深く複製することを意味しない。scalarの実体化、共有ownerのretain、内部の構造共有を、公開の引数・返値・所有権と読み分ける。

物理ABIでは、genericなkey/valueを型消去したReml value pointerとして渡す。unboxed scalarをそのまま渡す契約ではない。呼出側が生成したboxing一時値はcall後にreleaseし、Mapや結果が保持するownerと区別して収支を対応させる。

**性能上の実装差:** 現行の最小native carrierはlinked-entryであり、更新は`O(n)`である。共有Rust実装の平衡木と、このnative経路や各engineは区別する。公開仕様の平衡木・平均`O(log n)`更新への置換は性能実装ゲートの対象とし、順序・永続性・所有権の契約を保ったまま進める。現行経路へ`O(log n)`を保証したり、既存要件を`O(n)`へ緩めたりしない。適用範囲・測定条件と回帰はF279を含む実行台帳で追跡する。

**検証範囲:** Rust/nativeのsource、過去のnative実証、選定MIRの値の振る舞いは別々の証拠である。値を取得できたことやMapを更新できたことだけで、全engineのretain/release収支、失敗情報の保存、性能への適合まで確認済みとはしない（F261/F264/F272）。

### 7. `MapCollector` と収集契約

`MapCollector`は、キーを `CollectionKey` の比較規則に従って並べ、キー昇順で走査できるMapを作る収集器である。重複キーを拒否し、暗黙の上書きは行わない。次の宣言では、監査情報を含む収集結果とMap本体を返す入口を読み分ける。

```reml
type MapCollector<K, V>

fn collect_map<K: CollectionKey, V>(iter: Iter<(K, V)>) -> Result<CollectOutcome<Map<K, V>>, CollectError>
fn from_iter<K: CollectionKey, V>(iter: Iter<(K, V)>) -> Result<Map<K, V>, CollectError>
```

表の`E`は入力要素に含まれる失敗型、`C`はMapを収集先にするbuilderの型を表す。正準の終端操作と公開traitは本章§5・§5.2、Mapの基本APIは同§4を参照する。

| 入口 | 入力と収集先 | 戻り値・監査情報の境界 |
| --- | --- | --- |
| `Iter.collect_map` | `Iter<(K, V)>`からMapへ収集する | `Result<CollectOutcome<Map<K, V>>, CollectError>`。値と監査情報を返す |
| `Map.from_iter` | `Iter<(K, V)>`からMapを得る宣言 | `Result<Map<K, V>, CollectError>`。成功値はMap本体であり、監査情報を返す署名ではない |
| `Map.from_pairs` | `List<(K, V)>`からMapを得る | `Result<Map<K, V>, CollectError>`。入力の列型と重複拒否は同§4・§5に従う |
| `Iter.try_collect` | `Iter<Result<(K, V), E>>`とbuilderを受け、Mapを収集先に選ぶ | `Result<CollectOutcome<Map<K, V>>, CollectFailure<TryCollectError<E, via(Collector<(K, V), CollectOutcome<Map<K, V>>> for C)::Error>>>`。どちらの結果からも監査情報を読める |

旧略記`Iter.try_collect(MapCollector)`は、Mapを収集先に選ぶ役割を示したものである。通常のpair列と`Result`を含む列を同じ入力としたり、表の4入口を同型のaliasとみなしたりしない。builderを明示する公開traitの6 methodは本章§5.2に従う。具体的なcollector型・構築式と公開入口への接続はF265・F272・F274で追跡し、Rust側の`MapCollector::create`だけをRemlで同名の構築式が使える証拠にはしない。

重複キーの失敗は、`CollectError`レコードの`kind`が`CollectErrorKind.DuplicateKey`になることで表す。旧表記`CollectError::DuplicateKey`は失敗種別の略記であり、独立した公開コンストラクタの追加ではない。`try_collect`でcollectorが失敗した場合は`TryCollectError.Collector`として伝播し、入力要素の`Err`や列本体の失敗と区別する。衝突キー・監査情報を各結果へ保存する責務と実装上の差は、[本章§5.1「公開収集結果・エラー型」](#51-公開収集結果エラー型)・§6およびF264で確認する。

MapCollectorの公開`@pure`契約と、内部の確保・局所更新・効果マーカー・監査記録は別に扱う。Rust実装の`Clone` / `Debug` / `Serialize`制約を、上の公開署名へ黙って追加しない。公開trait・効果・各engineの接続はF265・F267、値と監査情報の射影はF264に残る。

#### 7.1 安定順序と診断整合

入力列を訪問する順序と、完成したMapを走査する順序は分けて読む。入力の評価・短絡は本章§2・§6の列契約に従い、結果のMapは入力順によらずキー昇順で走査する。旧略記`Iter.from_list |> Iter.try_collect(MapCollector)`も、入力順をMapへ保存する保証としては読まない。

CLI出力、監査ログ、差分レポートへMapの内容を渡す場合は、このキー順の安定性を使える。順序が安定することと、診断内容・相関情報・監査イベントを生成または発行することは別の責務である。収集結果の監査情報、診断への変換、実際の発行を混同しない。

挿入順を保ったまま診断やDSLのエラーメッセージを示す場合は、[Tableの個別契約](reference.md#16-stdcollectionstable)を参照する。旧草案と公開経路の対応はF266で確認できる。


## 15. `std.collections.set`


本節は、要素順が安定した永続集合`Set<T>`の正準仕様である。要素の存在判定、非破壊更新、差集合などの集合演算、条件による分割、列からの収集を扱う。公開型・署名は同§4、集合の契約と所有権は同§5・§5.1、収集器は同§6、選定MIRの公開実行範囲は同§6.1を参照する。

### 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure` |
| 旧公開名（終了済み履歴） | `Core.Set`, `Core.Collections.Set` |
| 正準名 | `std.collections.set` |
| 契約参照モジュール | `std.errors`, `std.collections.iter`, `std.collections.map` |
| 相互参照 | [コンテナ系列の共通方針](reference.md#11-コンテナ系列-overview), [Mapの個別契約](reference.md#14-stdcollectionsmap), [`std.interop`](../interop/reference.md) |

`@pure`は公開の効果契約を示す。個別操作やcallbackの条件は各署名・契約で確認し、内部の確保・ARC処理・監査マーカーと区別する。正式仕様という文書の位置付けも、各実行engine・targetの対応完了を示すものではない。

契約参照モジュールは、失敗型・列処理・Mapとの関係を読み合わせるための参照先である。実装のimport / link依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

### 1. 位置付け

Setは、要素の集合性と安定した列挙順を扱う。入力を保ったまま更新結果を返す永続集合であり、公開APIの正本は`std.collections.set`である。要素の昇順と、[Listの訪問順](reference.md#12-stdcollectionslist)・[Tableの挿入順](reference.md#16-stdcollectionstable)は別の契約として読む。個別操作の比較条件・返値・所有権は同§4以降で確認する。

Setの標準収集では同値の要素を一件にまとめ、最初に受理した値を保持する。例えば `"a"、"a"、"b"` は、`"a"、"b"` の二件になる。

共有Rust実装の`PersistentSet`は内部に`PersistentMap<T, ()>`を使うが、Remlの公開型・source pathやnative carrierとは読み分ける。同§5の`Map<T, Unit>`相当という許容も、Setを新しいMap型別名として公開する意味ではない。内部型名や配列表現から、公開alias・layout保証を追加しない。公開宣言と型登録の対応は同§4で照合する（F260）。

旧`Core.Set` / `Core.Collections.Set`は、5.0.0で互換経路を終了した移行元の名前である。同§3に残る互換説明も移行履歴として読み、旧名を新規コードの導入先や現在維持するaliasにはしない。

### 2. 初期 API 範囲

公開型は`Set<T>`である。本節の基本APIは、目的ごとに次の7関数へ分けて読む。型制約と返値は同§4、順序・永続性・所有権は同§5・§5.1で確認する。

| 目的 | 関数 | 読み取る契約 |
| --- | --- | --- |
| 空の集合を作る | `empty` | 要素型を指定して空のSetを得る |
| 存在を調べる | `contains` | 要素が含まれるかを`bool`で受け取る |
| 要素を加える | `insert` | 入力を保つ永続更新の結果を得る |
| 集合どうしを演算する | `diff`, `intersection`, `union` | 差集合・共通部分・和集合をSetとして得る |
| 条件で分割する | `partition` | predicateによる分割結果を2つのSetの組で受け取る |

この表は同§4の宣言範囲を示す。現行公開名や実行経路との対応は同§4末尾の実装注記、収集時の重複規則は同§6を参照する。

### 3. 互換運用

公開APIの正本は`std.collections.set`へ統一する。実行時表現とABIの低層説明は`std.interop.c.raw`と読み合わせるが、公開の永続集合契約をraw pointer操作へ置き換える案内にはしない。

旧`Core.Set` / `Core.Collections.Set`の互換経路は5.0.0で終了している。従来の「互換aliasとして維持する」という説明は移行時の記録であり、現在の導入先にはしない。

普通の関数名`empty_set`は、`std.collections.set`内に残る互換入口である。`empty`と同一署名・同一結果を保ち、新規コードでは`empty`を使う。この関数名の互換性と、旧Core名前空間の終了は別の契約である。`empty`をPreludeへ浅く再exportせず、利用する名前空間を明示する。

### 4. 公開型と基本 API

`Set<T>`は、要素型`T`を持つ不透明な永続型である。内部のノード、フィールド、コンストラクタは公開しない。利用者は公開関数を通じて集合を作り、検索・更新する。

```reml
pub type Set<T>

fn empty<T>() -> Set<T>
fn contains<T: CollectionKey>(set: Set<T>, value: T) -> bool
fn insert<T: CollectionKey>(set: Set<T>, value: T) -> Set<T>
fn diff<T: CollectionKey>(left: Set<T>, right: Set<T>) -> Set<T>
fn intersection<T: CollectionKey>(left: Set<T>, right: Set<T>) -> Set<T>
fn union<T: CollectionKey>(left: Set<T>, right: Set<T>) -> Set<T>
fn partition<T: CollectionKey>(set: Set<T>, pred: (T) -> bool) -> (Set<T>, Set<T>)
```

**公開型と内部名:** この不透明型宣言は、現行の型登録とSetの型・所有権を固定したP05記録に対応する。旧草案の`pub type PersistentSet<T>` / `pub type Set<T> = PersistentSet<T>`は型別名を使った表示の履歴として残す。共有Rust実装の`PersistentSet`や内部の`Map<T, Unit>`相当という説明から、別の公開物理型や現在有効なReml型別名を導かない。

`contains`は`bool`、集合演算は`Set<T>`、`partition`は2つのSetの組を返す。集合要素は [キーの安定した比較規則](#6-順序保証) に従う。

**実装との照合:** 選定frontendでは`diff` / `partition`の公開入口が未解決であり、現行カタログは差集合の入口に`difference`という名前を使う。Rustに`diff` / `partition`が存在することだけで、Reml公開pathへの接続や同義aliasを証明しない。7宣言の対応と移行はF280を含む実行台帳で追跡する。修飾された未宣言memberの受理も公開コンストラクタの存在証明にはせず、不透明型・名前解決の対応はF260に残す。これらは収集時の重複規則を扱うF273と区別する。

### 5. 契約

公開のSetは不透明な永続集合である。内部では`Map<T, Unit>`相当の薄いラッパーとして実装してよいが、Mapとの型同一性や公開aliasを定めるものではない。

| 操作 | 結果と永続性の契約 |
| --- | --- |
| `diff` / `partition` | 永続構造のまま新しい集合を返す。宣言と公開入口・callbackの対応は同§4およびF280で確認する |
| `intersection` | 両入力に存在する要素を、共通値比較による昇順の独立したowned Setとして返す。入力Setを変更しない |
| `union` | 両入力の全要素を共通値比較で重複排除し、昇順の独立したowned Setとして返す。入力Setを変更しない |

交差・和の独立ownerは、入力Setを先にdropしても結果が有効であることを含む。この契約は[P50のSet公開契約](decisions/p50-collections-portable-std-multi-layer-gap-003-first-judgment.md)に従う。公開の比較制約は同§4の `CollectionKey` に従う。内部helperが対応する型や比較方法だけを、すべての公開要素型の規則にはしない（F280）。

backend / runtime / interopの境界では、Set本体を不透明ポインタとして扱ってよい。この低層表現の許容と、Reml利用者に見せる永続集合の契約は分けて読む。結果の独立性から、すべての要素を深く複製することや新しい`Clone`制約を導かない。

### 5.1 runtime 所有権契約

Set本体は`REML_TAG_SET`を持つReml ARCオブジェクトである。格納する各要素のownerをretainし、そのSetのlast-dropで各保持分を一度だけreleaseする。同じ値を複数のSetが保持する場合も、保持したownerごとに収支を対応させる。要素配列と外側オブジェクトの解放も、このlifecycleに含める。

Rust embedded providerとnative C fallbackは、同じ`{len, capacity, items}`レイアウトを使う。これは現在のABIの共有契約であり、共有Rust実装`PersistentSet`の内部Mapや、公開Setの分解可能なフィールドを表すものではない。

| 境界 | 保持する契約 |
| --- | --- |
| `insert`の入力と結果 | 入力を変更せず、値同値で重複を除いた独立owned Setを返す。共通値比較による昇順を保つ |
| `from_list` / `difference`の構築途中 | 更新ごとの中間Set ownerを解放し、最終結果が保持する要素ownerと区別する |
| `to_list`の結果 | 要素をretainするowned Listを返す。入力Setを先にdropしてもListは有効である |

genericな要素の物理ABIは、型消去したReml value pointerである。呼出側がscalarをboxingして作る一時ownerは、borrowed callの直後にreleaseする。返却SetやListが保持するownerと、呼出し側の一時値を同じ保持分として数えない。`difference`という現行公開名と同§4の`diff`宣言の対応はF280で追跡し、所有権の説明だけから同義aliasを追加しない。

**性能上の実装差:** 現行の最小native carrierは連続配列をコピーして更新するため、更新は`O(n)`である。共有Rustの平衡木実装やMIRの値表現とは区別する。公開仕様の平衡木・平均`O(log n)`更新への置換は性能実装ゲートの対象とし、値同値・順序・永続性・所有権を保持する。現行経路の性能適合を計測なしで認めたり、要件を`O(n)`へ緩めたりしない。適用範囲・測定条件と回帰はF281を含む実行台帳で追跡する。

**検証範囲:** 過去のnative実証、現在のsource、選定MIRでの値の観測は別の証拠である。Setの更新やList変換が期待値を返したことだけで、nativeのretain/release収支、全比較型、全engine・target、性能への適合まで確認済みとはしない（F272/F280/F281）。収集時の重複規則は§6に定める。

### 6. `SetCollector` と学習モデル整合

`SetCollector`は、Setを収集先とする標準収集器である。集合性と要素の昇順を扱い、Listの訪問順保持やTableの挿入順保持とは目的が異なる。Setを得る入口でも、入力型・戻り型・監査情報の返し方は分けて読む。

表の`E`は入力要素に含まれる失敗型、`C`はSetを収集先にするbuilderの型を表す。公開traitの6 methodと終端操作は本章§5・§5.2、宣言されたバッチ変換は§11内§9を参照する。

| 入口 | 入力 | 戻り値・監査情報の境界 |
| --- | --- | --- |
| `Iter.collect_set` | `Iter<T>` | `Result<CollectOutcome<Set<T>>, CollectError>`。値と監査情報を返す |
| `Set.of_iter` | §11内§9にある`Iter<T>`からの収集宣言 | `Result<Set<T>, CollectError>`。公開path・他の入口との対応はF274で照合する |
| `Iter.try_collect` | `Iter<Result<T, E>>`とbuilder | `Result<CollectOutcome<Set<T>>, CollectFailure<TryCollectError<E, via(Collector<T, CollectOutcome<Set<T>>> for C)::Error>>>`。どちらの結果からも監査情報を読める |
| `Set.from_list` | 現行公開入口の`List<T>` | `Set<T>`。直接Setを返す入口であり、上の監査付き結果や`Result`返値と同型ではない |

共通の収集規則は、専用の `Iter.collect_set` と標準の `SetCollector.push` に適用する。同値の要素は挿入済みの代表を保持して成功し、収集は次の要素へ進む。例えば `+0.0`、`-0.0` の順では代表は `+0.0` になる。すべての `NaN` は同値とし、最初の値を保持する。要素の `Err(error)` に達した `try_collect` は `failure.error` に `TryCollectError.Item(error)` を保持する。 [N38の設計判断](decisions/rationale.md#n38-set収集の重複処理) [N44の同値規則](decisions/rationale.md#n44-浮動小数点の列挙と集合の同値)

Remlの汎用収集へ渡すbuilderは、§5.2で定める公開 `Collector` の型と実装を持つ。標準収集器の具象型と構築式の接続はF265・F272で追跡する。

設定IDのように重複をエラーにしたい場合は、`Iter.try_fold` と `Set.contains` で検査を明示する。

```reml
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.set as Set

fn unique_ids(ids: Iter<string>) -> Result<Set<string>, string> {
  let initial: Set<string> = Set.from_list(List.empty())
  Iter.try_fold(ids, initial, (seen, id) =>
    if Set.contains(seen, id) then Err(id)
    else Ok(Set.insert(seen, id))
  )
}
```

収集結果は永続構造の共有を保ち、`Iter`パイプラインへ追加の`write`効果を露出しない。この公開契約と、内部の確保・局所更新・監査マーカーは区別する。Rust内部の`Clone` / `Debug` / `Serialize`制約を公開署名へ黙って追加せず、効果・trait・ownerの実装対応はF265・F267で確認する。

要素を訪問順に残すなら[Listの契約](reference.md#12-stdcollectionslist)、キー付きデータを挿入順に残すなら[Tableの契約](reference.md#16-stdcollectionstable)、集合性と要素順を使うならSetという役割分担で読む。重複を入力エラーにする用途では、上の検査を適用する。

### 6.1 現行MIR公開実行slice

本項は、公開MIRで扱うcollectionsの実行範囲を記録する。公開型・署名が存在すること、正準名を解決できること、MIRで実行できることは別々に確認する。native/AOTや全targetの対応表としては読まない。

| 範囲 | このsliceで扱う入口 |
| --- | --- |
| 空のMap・Set | 正準`Map.empty` / `Set.empty`と互換`Map.empty_map` / `Set.empty_set` |
| Mapの基本操作 | `Map.insert/get/contains/contains_key/len/update/remove/merge/keys/values/to_list/from_list/from_pairs` |
| Setの基本操作 | `Set.insert/contains/is_empty/to_list/from_list/difference` |
| 有限List sourceの列処理 | `List.iter`からの`Iter.map/filter/take/fold/try_fold`と、`collect_list/collect_buffer/collect_set/collect_map` |
| 挿入順つきの可変表 | `Table.new_table/get/contains_key/len/insert/update/remove/iter/freeze/share` と `Iter.collect_table` |

MapとSetのMIR値表現は、キー・要素の安定順序を扱い、入力を変更せず新しい値を返す更新経路を持つ。Setの入力保持・scope後List利用などの成功例と、複数Mapを同時に使う式の期待外結果は区別して記録している。機能名の掲載だけで、すべての組み合わせ・比較型・owner収支への適合を保証しない（F261/F272/F280）。

`Map.from_pairs` の重複入力は `Err` の payload に公開 `CollectError` レコードを持つ。`kind` は `DuplicateKey` で、表示可能なキーは `key` と `audit.metadata` の両方で読める。監査の collector 名と失敗種別は [§5.1.4](#514-collect_map-current-runtime-abi) の重複時と共通である。`collect_set` は同値の要素を最初の一件にまとめる。

上表の有限List sourceでは、adapterのclosure評価を終端操作まで遅らせ、下流の`take`が満了した後のsource要素を評価しない。`Generator.from_fn` から作った列の実行範囲は [実行モード仕様](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot) に示す。外部資源sourceや`drop/flat_map/zip/try_collect`の実行可否は個別に確認する。未対応の正準操作は`execution.mir.operation_unsupported`で拒否する。Setの交差・和が型検査を通ってもMIRではprelink未対応になる例がある。

この表はMIRの全操作を網羅する一覧ではない。記載されていないAPIを一律に対応済み・未対応とは推定せず、宣言・登録・実行・失敗情報・効果・owner・targetを実行台帳の各課題と読み合わせる。


## 16. `std.collections.table`

`Table<K, V>` は挿入順を保持する可変の連想配列である。`let other = table` などで所有ハンドルを移した後は元の束縛を使えない。複数の所有者から同じテーブルを使うときは、所有ハンドルに対して `Table.share(table)` を呼ぶ。書き込みと競合する短期借用、借用結果の持ち出し、途中終了時の解放は [§20](#20-slot-と-buffer-の試験提供) の格納規則に従う。

### 4. 公開型と基本 API

以下の名前は `std.collections.table` に属する。関数の引数型に応じて読み取り借用と書き込み借用を行うので、呼び出し側は `Table.insert(table, key, value)` と書ける。`get`、`contains_key`、`len`、`insert`、`update`、`remove` は `table.insert(key, value)` のようにメソッドとしても呼べる。

| 操作と型 | 効果 |
| --- | --- |
| `new_table<K, V>() -> Table<K, V>` | `mem`, `panic` |
| `insert<K: CollectionKey, V>(&write Table<K, V>, K, V) -> ()` | `mem`, `write`, `panic` |
| `get<K: CollectionKey, V>(&Table<K, V>, K) -> Option<V>`。`V` に `Immutable` と `Shareable` を要求 | `mem`, `panic`, `read` |
| `contains_key<K: CollectionKey, V>(&Table<K, V>, K) -> bool` | `mem`, `panic`, `read` |
| `len<K, V>(&Table<K, V>) -> int` | `mem`, `panic`, `read` |
| `update<K: CollectionKey, V>(&write Table<K, V>, K, (Option<V>) -> Option<V>) -> ()` | `mem`, `write`, `panic` |
| `remove<K: CollectionKey, V>(&write Table<K, V>, K) -> Option<V>` | `mem`, `write`, `panic` |
| `iter<K, V>(&Table<K, V>) -> Iter<(K, V)>`。`K` と `V` に `Immutable` と `Shareable` を要求 | `mem`, `panic`, `read` |
| `freeze<K, V>(&Table<K, V>) -> Map<K, V>`。`K` に `CollectionKey`、`V` に `Immutable` と `Shareable` を要求 | `mem`, `panic`, `read` |
| `share<K, V>(table: &write Table<K, V>) -> Table<K, V>` | `panic`, `rc`。所有ハンドルを渡す |
| `load_csv(Path)`、`load_csv_with_header(Path)` | `io`。両方とも `Result<Table<string, string>, Diagnostic>` を返す |

`insert` は渡されたキーと値の所有権を受け取る。テーブルを更新した後は元のハンドルを使い続ける。旧 `insert` が返した別名を保持していた箇所は、必要に応じて `share` を使う。旧 `to_map` からは `freeze` へ移行する。

`get` は値を写して返すので、`Buffer` のような一意所有の値には使えない。一意所有の値は `update` で受け渡すか、`remove` で取り出す。`get` と `contains_key` の時間は要素数に比例しない。

`update` は、格納していた値を `Option<V>` として `f` へ移し、`f` が返した `Some` の値を格納する。`None` を返すとキーを取り除く。値を写さないので、一意所有の値もその場で更新できる。

- 既存のキーの値を置き換えたときは、キーの位置を保つ。新しいキーは末尾に加わる。
- `f` を呼んでいる間は書き込み借用を保つ。`f` の中から同じ格納先を使うと、借用の競合になる。
- `f` が `panic` すると、そのキーを取り除いた状態になる。値は `f` に移しているため、元には戻らない。

```reml
let groups: Table<string, Buffer<int>> = Table.new_table()
groups.update("odd", group => {
  let group = group.unwrap_or_else(() => Buffer([]))
  group.push(1)
  Some(group)
})
```

`table[key]` は値を読み、キーがなければ `panic` する。`table[key] = value` は `insert` と同じである。 [キーを指定する `[]`](../../../spec/values/values-and-types.md#キーを指定する-)

### 5. 順序とスナップショット

既存キーへの挿入は値を置き換え、そのキーの位置を保つ。削除すると残る組の相対順序を保ち、削除したキーを再挿入すると末尾に加わる。`remove` は検索に渡したキーを消費する。キーが見つかれば格納していた値の所有権を `Some` として返し、見つからなければ `None` を返す。

`iter` は呼び出し時の組を挿入順で返す。挿入順を永続リストへ保存するには `Iter.collect_list(Table.iter(table))` を使う。`freeze` は同じ時点の組から、キー順に走査する永続 `Map` を返す。どちらから得た値にも、元のテーブルを更新した結果は反映しない。

公開 MIR と macOS arm64 の LLVM AOT／JIT でこの所有権契約を提供する。現在の LLVM バックエンドでは、Table の公開操作を他のターゲットへ生成する場合に `backend.mir.collections.table_unsupported` を返す。

#### 5.1 CSV取り込み

初期Wasmターゲットでは両APIを提供しない。

両APIは [`std.encode.csv` の既定の読み取り規則](../encode/reference.md#83-portable-base64--binary--csv--hex--typed-json-codec) を使う。カンマ区切りのUTF-8を読み、引用符内のカンマ・改行・二重化した引用符を扱う。フィールドの空白はそのまま保持する。終端はLFまたはCRLFで、最後のレコードには改行がなくてもよい。

`load_csv` は先頭からデータとして読む。`load_csv_with_header` は最初のレコードをCSVとして構文解析して読み飛ばし、次のレコードからデータとして扱う。ヘッダーの列名や列数はデータの検査に使わない。データレコードがなければ空のTableを返す。

各データレコードはちょうど2列とし、先頭をキー、2列目を値とする。空の値は受理し、空のキーと同じキーの再出現は拒否する。空行は1列のレコードとして扱い、列数違いになる。成功時は入力のデータレコード順で列挙できるTableを返す。

| 失敗 | 診断コード |
| --- | --- |
| ファイルを開けない | `collections.table.load_csv_failed` |
| CSV構文・UTF-8・読み取り・上限違反 | 原因に対応する `std.encode.csv.*` |
| 2列以外のデータレコード | `collections.table.csv.column_count` |
| 空のキー | `collections.table.csv.empty_key` |
| 重複キー | `collections.table.csv.duplicate_key` |
| 読み取った組を格納する領域の確保に失敗 | `collections.table.allocation_failed` |

読み取り開始後の診断の `extensions["prelude.collector"].location` には、対象レコードの `data_record` と開始位置の `line`・`byte_offset` が入る。データレコード番号と物理行番号は1から、バイトオフセットは0から数える。ヘッダーで失敗した場合の `data_record` はJSON nullとなる。重複時の同じ拡張には `key` と `first_location` も入り、メッセージからも初出と再出現の両方を確認できる。 [N39の採用仕様](decisions/rationale.md#n39-tableへのcsv取り込み)

公開の`Diagnostic`への変換は、失敗を別の型へ包むだけでなく、伝える情報を読み合わせる必要がある。現在のI/O変換は原因をnotes・拡張・監査metadataへ組み立てる一方、native payloadへの投影では情報の対応が残る。公開型を内部`GuardDiagnostic`へ縮めず、診断への情報対応はF238、実際の発行と効果はF267、CSVの入口・正常/失敗時の所有権はF282で追跡する。診断値の生成と発行は別の処理である。

### 6. `TableCollector` と挿入順保持

`TableCollector`は、キーと値の組を訪問順に収集し、挿入順を保持するTableを作る収集器である。成功時には、`CollectOutcome.value`から取り出したTableの反復順が入力の訪問順に一致する。`MapCollector`のようなキー順ソートは行わない。

以下は収集器と入口の宣言断片である。公開traitの6 methodと終端操作は本章§5・§5.2、宣言されたバッチ変換は§11内§9を参照する。

```reml
type TableCollector<K, V>

fn collect_table<K: CollectionKey, V>(iter: Iter<(K, V)>) -> Result<CollectOutcome<Table<K, V>>, CollectError>
```

収集先がTableでも、通常の組の列と`Result`を要素とする列、監査付きの結果と値本体を分ける。表の`E`は入力要素の失敗型、`C`はTableを収集先とするbuilderの型を表す。

| 入口 | 入力 | 成功値と失敗の境界 |
| --- | --- | --- |
| `Iter.collect_table` | `Iter<(K, V)>` | `Result<CollectOutcome<Table<K, V>>, CollectError>`。Tableと監査情報を返す |
| `Iter.try_collect` | `Iter<Result<(K, V), E>>`とbuilder | `Result<CollectOutcome<Table<K, V>>, CollectFailure<TryCollectError<E, via(Collector<(K, V), CollectOutcome<Table<K, V>>> for C)::Error>>>`。どちらの結果からも監査情報を読める |

旧略記`Iter.from_list |> Iter.try_collect(TableCollector)`は、順序を保持して集約する役割の説明として残す。通常の組の列を`Result`列と同じ入力として扱ったり、具体的な収集器の型・構築式を省略した実行可能例としたりしない。選定frontendでは具体型`TableCollector`が未解決で、generic builderの誤ったOutcome返値も受理するため、公開traitとの対応はF265で追跡する。

**重複キーの区別:** 共通collector表（§11内§6）は、`TableCollector`の収集時の重複を`CollectError`の`DuplicateKey`失敗として扱う。Rustとnativeの収集経路も、既存キーを検出してからTableへ挿入する。直接の`Table.insert`が既存値を置き換える現在の実装とは別の入口である。CSV取り込みは同§5.1の診断契約に従う。

共通collector表の公開効果`write`と、内部の確保・局所更新・監査マーカーは分けて読む。内部Rustの`Eq / Hash / Clone / Debug`制約をそのまま公開署名へ追加しない。結果のTable、監査情報、失敗情報の保持とconsumerへの投影はF264、効果・handlerとの対応はF267へ接続する。

**実装範囲:** 正準の `collect_table` は MIR インタープリタと、Table の格納 ABI を提供する Darwin arm64 の LLVM ネイティブ実行で使える。挿入順の観測と重複時の短絡・途中解放は [§5.1.5](#515-collect_table-current-runtime-abi) に従う。旧構築草案との対応はF266、その他の Table 操作と対象別の実行範囲はF282で照合する。

#### 6.1 DSL / 診断での用途

DSLのエラーメッセージや監査イベントの内容を、利用者が書いた順序で示す工程ではTableを使う。入力Iterがその順序で訪問することが前提であり、収集器は入力の訪問順を保持する。前段の変換が順序を変えていれば、元のソース順を自動的に復元するわけではない。

表示順が重要な工程ではTableのまま扱う。`Table.freeze` で取得した Map の走査順はキー順である。

順序の保持と、診断への変換・監査情報の受渡し・実際の発行は別の責務である。`CollectOutcome`や`CollectError`を持つだけでDiagnosticや監査イベントが発行されるとはしない。公開診断への情報対応はF238/F264、効果と発行はF267を参照する。

旧草案で扱っていた順序と失敗を現在の公開経路に対応付けた記録はF266を参照する。

### 7. ネイティブ ABI と所有権

版付きの公開 ABI は借用権限を検査してからテーブルを変更する。新しい組を挿入するとキーと値の所有参照を格納する。既存キーを更新すると元のキーを保持し、新しいキーと置き換えた値の所有参照を解放する。競合や確保の失敗時はテーブルを変更せず、渡された所有参照を解放する。最後の所有者または借用が手放されるまで、格納位置と残る要素を保持する。

CSV 読み込みと反復からの収集は成功結果にテーブルの所有ハンドルを移す。読み込みや重複検査に失敗した場合は部分的なテーブルを解放する。以前の互換返値と挿入順の記録は D17 の実施結果 を参照する。

## 17. `std.collections.cell`

`Cell<T>` と `std.collections.cell` の公開 API は、[§20 の `Slot<T>`](#20-slot-と-buffer-の試験提供) に移行した。

| 旧操作 | 移行先 |
| --- | --- |
| `Cell.new_cell(value)` | `Slot(value)` |
| `Cell.get(cell)` | `slot.value` で `Copy` 値を読む |
| `Cell.set(cell, value)` | `slot.value = value` |
| ハンドルの暗黙共有 | `std.collections.slot.share(slot)` で共有ハンドルを増やす |

読み取りは `read`、書き込みは `write` を持つ。ハンドルを別の束縛に移すときは所有権を移す。共有したい場合は所有ハンドルから `share` を呼ぶ。

## 18. `std.collections.ref`

`Ref<T>` と `std.collections.ref` の公開 API は、[§20 の `Slot<T>`](#20-slot-と-buffer-の試験提供) の所有権・共有・借用に移行した。

| 旧操作 | 移行先 |
| --- | --- |
| `Ref.new_ref(value)` | `Slot(value)` に値の所有権を渡す |
| `Ref.clone_ref(reference)` | `std.collections.slot.share(slot)` を所有ハンドルに対して使う |
| `Ref.get(reference)` | `Copy` 値は `slot.value`、`Immutable` 値の取得は `Slot.freeze`、対応する所有値の短期借用は `Slot.borrow` |
| `Ref.set(reference, value)` | `slot.value = value` |

格納場所の更新を行う関数は `&write Slot<T>` を受け取る。格納された `Slot<U>` を外側の更新後も保持するには、格納前に内側を `share` する。旧 ABI の所有権と解放の検証は 移行前の記録 を参照する。

## 19. P30 高度公開境界

本節は、深い名前空間をそのまま公開入口とするAPIの契約と、実装経路を読むための補足である。同§19.1では`try_collect`の入力・結果・失敗と所有権を定め、P30当時の未対応記録と、後続P50の接続・検証範囲を分けて説明する。


### 19.1 `std.collections.iter.try_collect`

`std.collections.iter.try_collect`は、用途を明示する深い名前空間のdirect-public APIである。論理API IDと物理surfaceは同じAPIのidentityを保つ。互換forwarder、浅い`std.collections.try_collect` alias、Preludeへの再exportは追加しない。

公開契約は、次の入力・結果・効果を持つ。失敗型は[本章§5.1「公開収集結果・エラー型」](#51-公開収集結果エラー型)、Collectorのmethodと関連Errorは[本章§5.2「Collector契約」](#52-collector-契約)を読み合わせる。

| 公開面 | 契約 |
| --- | --- |
| `Iter` | `Iter<Result<T, ItemError>>`をowned入力として消費する。通常の`Iter<T>`をそのまま渡す操作とは分ける |
| `Collector` | `Collector<T, CollectOutcome<Value>>`をowned入力として消費する |
| `Result` | owned `Result<CollectOutcome<Value>, CollectFailure<TryCollectError<ItemError, CollectorError>>>` を返す |
| 効果 | pure operationである。内部の保持・解放や監査情報の保持を理由に、新たな公開効果を追加しない |

失敗は、要素の`Err(ItemError)`、collector由来の`CollectorError`、iterator由来の失敗を区別する。`CollectorError`は公開契約の独立した型引数であり、Rust host helperの制限だけを根拠に`CollectError`へ固定しない。iterator由来の失敗は、要素の`Result`に含まれる`ItemError`とは別に扱う。

item、collector、iteratorのいずれかが失敗した時点で収集を停止し、後続要素を評価しない。生成済みの値とcollector状態を適切に解放する。成功時は `outcome.value` と `outcome.audit`、失敗時は `failure.error` と `failure.audit` を返す。

**実装の時点と範囲:** [P30のreopen判断](decisions/p30-011-advanced-public-collections-reopen-judgment.md)は、Rust hostの`C::Error = CollectError`制限と、当時のLLVM routeが`unsupported`だったことを記録している。これらをP50へ送った経緯は履歴として残し、現在の経路は次のように読む。

| 経路・証拠 | 現在の対応と検証の限界 |
| --- | --- |
| 共有Rust host | `C: Collector<..., Error = CollectError>`という制限が残る。成功時は値と監査情報を返し、失敗時は元のエラーとその時点の監査情報を保持する。このhelperの型制限を公開契約へ一般化しない |
| MIR、LLVM、QBE、Cranelift | 具体的な Collector の `push` と `finish` が解決された呼び出しを走査する。最初の項目または Collector の失敗を公開の `Item`・`Collector` へ包み、成功時は `finish` が返す値と監査情報を保持する。macOS arm64 のネイティブ AOT で各バックエンドを LLD・mold と組み合わせて検証した。[CLI の対応範囲](../../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot) |
| 現在の型照合 | 具体的な Collector では、選択した `push` の失敗型と `finish` の結果型を呼び出し結果へ反映する。ジェネリック宣言では、対応する `where C: Collector<T, CollectOutcome<Value>>` から `via(Collector<T, CollectOutcome<Value>> for C)::Error` を参照できる。呼び出しで選んだ impl の Error が注釈と一致することを確認する。[関連型の規則](../../../spec/values/traits.md#b21-関連itemとsupertrait) |

成功時、MIR と既定機能のネイティブランタイムは、`finish` が返した `CollectOutcome.audit` を入力イテレータの内部状態に合流させる。監査 ID、変更集合、capability は既に保持する値を優先し、未設定の項目を補う。一般のメタデータは同じキーの新しい値を採用する。共有 Rust の効果に対応する `collector.effect.*` のフラグは論理和、計数値は飽和加算で合流させる。合流後の監査情報を戻り値の `audit` に格納する。`audit.metadata` の `collector.items_accepted` は、今回の呼び出しで `push` が受理した件数を表す。空の列と先頭で失敗した列では 0 になる。

同じソースプロジェクトの直接呼び出しで Collector を具体化すると、MIR・LLVM・QBE・Cranelift で収集できる。同じ制約を持つジェネリック関数を複数モジュール経由しても、最初に選んだ impl に従う。QBE と Cranelift は、転送先の `push`・`finish` と辞書の選択を照合してからコードを生成する。実機試験では、別モジュールの同名の実装と、異なる関連 Error を照合した。実機検証

既定機能のネイティブランタイムは列から一件ずつ取得し、項目の `Ok` を調べてから `push` を呼ぶ。失敗 payload の所有参照を公開結果へ保持し、途中の値と builder を解放する。型の異なる項目エラーと Collector エラーの照合には、`TryCollectError.Item` と `TryCollectError.Collector` を使える。生成器、`push`、`finish` の panic は呼び出し元の `defer` へ伝わる。

選択した Collector の関連 Error が標準の `CollectError` の場合、`push` が返した失敗の `audit` を合流し、`failure.audit` から参照できるようにする。`failure.error` の `TryCollectError.Collector` は元のエラーを保持する。ジェネリック関数を経由する場合も、実際に選んだ実装の関連 Error を使う。独自の関連 Error と入力項目の `Err` は、それぞれの型で返す。

ネイティブランタイムの Rust 由来のイテレータが内部の `IterStep::Error` を返すと、`try_collect` は取得を止めて `TryCollectError.Iter(CollectError)` を返す。`kind` は `IteratorFailure`、`detail` は元の列の障害を表す文字列で、入力を解放した後も読める。`audit` は失敗分類、イテレータの種別とステージ情報、該当する capability を保持する。待機中のステップはランタイムの poll 上限に従って再試行し、正常終端でだけ `finish` を呼ぶ。`Generator.from_fn` で正常終端を観測した共有カーソルを再度収集した場合も、空の入力として `finish` を呼ぶ。 [監査メタデータのキー](../system/reference.md#111-監査メタデータの最低要件)

この列の障害は、初回の取得と一部の取得後に失敗する Rust 由来のイテレータを callback ABI に渡す試験で照合した。公開 Reml の `Generator.from_fn` からは、要素の `Err`、生成器の panic、正常終端をそれぞれ照合している。失敗結果の外側の `audit` からも、列の障害の監査情報と受理件数を取得できる。

公開の4型引数と二つの失敗型は、P50 first judgmentの簡略な履歴記法へ狭めない。実行台帳のF264〜F267で、全trait引数・関連ErrorとValue、短絡・破棄・監査情報、公開効果/consumerの追補を継続する。Rust unit、C fixture、型検査、各engineからのReml実行は、それぞれ実施した範囲の証拠として扱う。

<a name="20-slot-と-buffer-の試験提供"></a>

## 20. `Slot` と `Buffer` の借用・更新

`Slot<T>` は `T` を一件、`Buffer<T>` は構築時に渡した順序で `T` の列を保持する。格納先を指す束縛には `let` と `var` のどちらも使える。`var` は束縛全体の置換を許可する。`slot.value = x` と `buffer[i] = x` は格納値を更新する代入文である。通常のレコードのフィールドや現在の動的配列の要素はこの規則の対象外である。

局所の格納位置を別の束縛へ渡す、所有引数へ渡す、返す、または集約値に入れる操作では、所有権を移す。移動した束縛を再使用すると `ownership.unique.use_after_move` になる。普通の読み出し・代入では格納位置を操作の間だけ借りる。関数は引数型 `&Slot<T>`・`&Buffer<T>` で読み取り、`&write Slot<T>`・`&write Buffer<T>` で読み書きを要求できる。呼び出し側では `read(slot)` や `update(slot)` のように引数を渡し、仮引数の型に従って借用する。書き込み可能な借用を読み取りの引数へ渡す場合は短時間の読み取り借用として扱う。

同じ呼び出しで一つの格納位置を書き込み用と別の引数の両方へ借りると `ownership.storage.borrow_conflict` になる。呼び出しの引数を評価する間、先に求めた借用先を移動したり、その束縛全体を再代入したりできない。借用した格納位置を値として返す、他の値に格納する、クロージャ、`spawn` の式、`race` の枝に捕捉する使い方は `ownership.storage.borrow_escape` になる。借用した引数がある処理や借用先を確保した引数評価で `yield` を使うと `ownership.storage.borrow_suspends` になる。`join` や時間待ちは、借用したまま行える。複数のタスクで1つの値を更新するときは、`Mutex<T>` かチャネルを使う。`share` した格納位置を借用している間に、別のタスクが同じ位置へ触れると、`borrow_conflict` になることがある。

`std.collections.slot.share(slot)` と `std.collections.buffer.share(buffer)` は、元の所有ハンドルを使い続けたまま、同じ格納位置を指す所有ハンドルを一つ増やす。どちらからの書き込みももう一方の読み出しに反映する。`share` には所有ハンドルを渡す。`&T` や `&write T` の短期借用から所有ハンドルを作る呼び出しは `ownership.storage.share_requires_owner` に該当する。

借用は引数をすべて評価してから取得する。静的に区別できない別名については、同じ格納位置に対する読み取り借用の重複を許し、書き込み借用を含む重複を実行時に拒否する。書き込み借用から読み取りや書き込みを再借用できる。取得に失敗した場合は呼び出しを開始せず、取得済みの借用を解放してから後始末を行う。公開 MIR と Darwin arm64 の LLVM AOT は、借用が競合すると `execution.program.panic` の詳細 `reason` に `ownership.storage.borrow_conflict` を記録する。借用の取得を伴う呼び出しは `panic` を持つ。借用状態を保持するための確保は [`@no_alloc` の判定](../../../spec/compile-time/attributes.md#44-no_alloc)に含める。

`ReadView<T>` は `Buffer<T>` の現在値を読むための所有ハンドルである。`std.collections.buffer.view(buffer)` は、元の所有ハンドルを借りてビューを作る。ビューは元の格納位置を保持する。元の束縛を別のバッファへ再代入したり、元の所有ハンドルを破棄したりしても、同じ格納位置を観測し続ける。別の所有者が書き換えた要素や変更した長さは次の読み出しに反映される。ビューから書き込み権限を取得する操作は提供しない。`ReadView<T>` の値渡しではビューの所有権を移す。

`freeze` はその呼び出しで読み取った値を保持する。`Slot<T>` の凍結は `T`、`Buffer<T>` の凍結は `List<T>` を返す。以後の格納位置への書き込みは返した値に反映しない。どちらでも元の所有ハンドルを引き続き使える。

`Immutable` は到達できる内容まで不変であることを表す。数値、真偽値、文字、`string`、`bytes` と、すべての要素やフィールドが条件を満たす配列、タプル、レコード、直和型、`List`、`Map`、`Set`、`Box` などを対象とする。`Slot`、`Buffer`、`ReadView`、借用参照は制約を満たさない。表現を検査できない不透明型は、型検査器が既知の型として保証する場合に限り認める。`Json`、`Grapheme`、`Ordering`、`std.encode.schema` の `TypeRef<T>` がこれに当たる。

`Shareable` は、元の値を保持したまま別の所有者も同じ値を保持できることを表す。`freeze` と要素を返すビュー操作は、安定した内容と両方の所有者を成立させるため `Immutable` と `Shareable` を要求する。`List.head` と `List.get` はリストを借りて `Shareable` な要素の所有値を返す。一意所有の要素を取り出す `List.pop_front` は入力リストを消費する。両制約は型検査器が証明し、手書き実装はできない。

トレイト実装の `where` 条件にある `Immutable` にもこの判定を適用する。具体型への制約は、その型の表現から判定する。型変数への制約は、その制約を宣言したスコープで利用できる。

| 操作 | 正準パス | 効果 | 条件 |
| --- | --- | --- | --- |
| `Slot(x)` | `std.collections.slot.new` | `mem` | `T` を一件受け取る |
| `slot.value` | `std.collections.slot.get` | `read`, `panic` | `T: Copy` |
| 格納値を短く借りる | `std.collections.slot.borrow` | `read`, `mem`, `panic` | `&Slot<T>` を受け、読み取り借用 `&T` を引数に渡せる |
| `slot.value = x` | `std.collections.slot.set` | `write`, `panic` | 右辺の型は `T` |
| `share(slot)` | `std.collections.slot.share` | `rc`, `panic` | 所有ハンドルを渡す |
| `Slot` の凍結 | `std.collections.slot.freeze` | `read`, `mem`, `panic` | `T: Immutable` と `T: Shareable`、戻り値は `T` |
| `Buffer([x, y])` | `std.collections.buffer.new` | `mem` | `List<T>` から可変バッファを構築する |
| 容量を指定して構築 | `std.collections.buffer.with_capacity` | `mem` | `int` で初期容量を指定し、空の `Buffer<T>` を `Result` で返す |
| 反復から構築 | `std.collections.buffer.from_iter` | `mem`, `panic` | `Iter<T>` の所有権を受け取り、`Result<Buffer<T>, CollectError>` を返す |
| 添字から構築 | `Buffer.generate(count, init)` | `mem`, `panic` と初期化関数の効果 | 確保した `count` 個のスロットを `init: (int) -> T` で埋め、`Result<Buffer<T>, CollectError>` を返す |
| `buffer[i]` | `std.collections.buffer.get` | `read`, `panic` | 整数添字、`T: Copy` |
| `buffer.read_at(i)` | `std.collections.buffer.read_at` | `read`, `mem`, `panic` | `&Buffer<T>` と整数添字を受け、`T: Immutable` と `T: Shareable` の所有値を返す |
| キーで最良の要素を選ぶ | `std.collections.buffer.max_by_key(buffer, key)` | `read`, `mem`, `panic` とキー関数の効果 | `&Buffer<T>` と `key: (T) -> K` を受ける。`T: Copy`、`K: Integer`。戻り値は `Option<T>` |
| 要素を短く借りる | `std.collections.buffer.borrow_at` | `read`, `mem`, `panic` | `&Buffer<T>` と整数添字を受け、読み取り借用 `&T` を引数に渡せる |
| `buffer[i] = x` | `std.collections.buffer.set` | `write`, `panic` | 整数添字、右辺の型は `T` |
| 2要素の交換 | `std.collections.buffer.swap` | `write`, `panic` | 一つの書き込み借用で両方の整数添字を確認してから交換する |
| 要素数 | `std.collections.buffer.len` | `read`, `panic` | 戻り値は `int` |
| 末尾に追加 | `std.collections.buffer.push` | `write`, `mem`, `panic` | `T` の所有権を受け取り、`Unit` を返す |
| 末尾から取り出す | `std.collections.buffer.pop` | `write`, `mem`, `panic` | 空なら `None`。要素があれば所有権を `Some(T)` で返す |
| 追加分の容量を予約 | `std.collections.buffer.reserve` | `write`, `mem`, `panic` | 書き込み借用と追加件数の `int` を受け取り、`Result<(), CollectError>` を返す |
| 余分な容量を減らす | `std.collections.buffer.shrink_to_fit` | `write`, `mem`, `panic` | 書き込み借用を受け取り、`Result<(), CollectError>` を返す |
| `share(buffer)` | `std.collections.buffer.share` | `rc`, `panic` | 所有ハンドルを渡す |
| `Buffer` の凍結 | `std.collections.buffer.freeze` | `read`, `mem`, `panic` | `T: Immutable` と `T: Shareable`、戻り値は `List<T>` |
| `ReadView` の生成 | `std.collections.buffer.view` | `rc`, `panic` | 所有する `Buffer<T>` を渡す |
| `view[i]` | `std.collections.read_view.get` | `read`, `mem`, `panic` | 整数添字、`T: Immutable` と `T: Shareable` |
| ビューの要素を短く借りる | `std.collections.read_view.borrow_at` | `read`, `mem`, `panic` | `&ReadView<T>` と整数添字を受け、読み取り借用 `&T` を引数に渡せる |
| `ReadView` の要素数 | `std.collections.read_view.len` | `read`, `panic` | 要素型に制約なし |

`inspect(BufferOps.borrow_at(buffer, i))` のように、借用取得の結果は読み取り借用を要求する引数へ直接渡す。格納値と要素型の所有権を保持したまま、格納元と要素を読み取り借用する。現在の対象要素型は `Slot<U>`、`Buffer<U>`、`ReadView<U>`、`Table<K, V>`。要素の型に `Copy` や `Immutable` を要求しない。取得操作は関数値として扱えない。借用結果の束縛・返却・捕捉は `ownership.storage.borrow_escape` になる。

取得操作の引数を評価してから借用を取得する。外側の呼び出しで後続の引数を評価する間も取得済みの借用を保持し、呼び出しの終了時、または呼び出しが成立しないときに解放する。後続の引数が panic した場合は、外側の `defer` より先に借用を終える。エフェクトハンドラが継続を再開する場合は借用を保持したまま評価を続け、継続を破棄する場合は借用を終える。借用の間に別名から要素を書き換えたり、格納元を変更したりすると `ownership.storage.borrow_conflict` になる。更新や再配置の前に競合を検査する。 [格納値を保持して読む回帰例](../../../tools/reml/tests/fixtures/reliability/collections/storage_element_borrow.reml) · [継続を再開・破棄する回帰例](../../../tools/reml/tests/fixtures/reliability/collections/storage_element_borrow_effect.reml)

添字は 0 から始まる。代入は受け手、添字がある場合は添字、右辺の順に評価し、それぞれ一度だけ評価する。範囲を確認してから書き込み、負の添字と要素数以上の添字は `execution.program.panic` になる。`defer` に置いた代入の評価は後始末の実行時に行う。

`push` と `pop` は同じ `Buffer` の長さを変える。`pop` は最後の要素を移すため、`Copy` や `Immutable` の制約なしに使える。借用の競合は要素の変更や再配置の前に検査する。追加に必要な領域を確保できなければ、元の要素と長さを保つ。

`buffer.len()`、`buffer.push(value)`、`buffer.pop()`、`buffer.swap(i, j)`、`buffer.read_at(i)` は、対応する `std.collections.buffer` の関数を呼ぶ表記である。引数の借用、効果、返値は同じである。`swap` は両方の添字が範囲内なら同じ位置の指定でも成功する。

`read_at` は、`Buffer` から現在の要素を `view[i]` と同じ型制約で直接読む。呼び出しの間だけ `Buffer` を読み取り借用し、格納した値の所有権を保持したまま、呼び出し元にも同じ値を所有させる。要素を後から置き換えた場合も、先に取得した値は取得時点の内容を保つ。`let previous: Option<int>[*] = [Some(3), *]` に対して `previous.read_at(0)` は `Some(3)` を返す。負の添字と要素数以上の添字は `execution.program.panic` になる。公開 MIR と Darwin arm64 の LLVM AOT で提供する。

`max_by_key` は先頭から一度だけ走査し、キー関数を要素ごとに一度呼ぶ。整数のキーが最も大きい要素を `Some` に入れて返し、同点なら先の要素を選ぶ。空なら `None` を返す。走査中は読み取り借用を保持し、キー関数の実行中は格納領域のロックを保持しない。キー関数は繰り返し呼べる必要がある。`panic` は後続の呼び出しを行わず呼び出し元へ伝える。公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [遺伝的アルゴリズムの実行例](../../../docs/examples/numerics/genetic_algorithm/main.reml)

`len(buffer)` も `std.collections.buffer.len` を呼ぶ。現在の要素数を `int` で返し、効果は `read` と `panic` である。

`Buffer.generate(count, init)` は件数を検査し、領域を確保してから、0 から `count - 1` の順に一度ずつ `init` を呼ぶ。件数が0なら空の `Buffer` を返す。負の件数や確保可能なサイズを超える件数は `CapacityOverflow`、確保できない場合は `OutOfMemory` を返す。初期化関数は繰り返し呼べる関数とする。初期化中に `panic` が起きた場合は、格納済みの値を解放して呼び出し元へ伝える。

`buffer.shuffle(rng)` は `std.random.shuffle(rng, buffer)` と同じ乱数源と並べ替えを使う。メソッド表記では受け手を先に評価する。

`for value in buffer` は `T: Copy` を要求する。`buffer` を一度評価し、走査の間は読み取り借用を保持する。各回で要素をコピーしてから本体を実行し、本体の実行中は格納領域のロックを保持しない。正常終了、`break`、`return`、`panic` では借用を解放する。`continue` では次の要素へ進む。要素を更新しながら走査する場合は、添字の範囲を走査する。 [固定長配列と Buffer のソート例](../../../docs/examples/sorting/arrays_and_buffers/main.reml)

`with_capacity` は指定した件数以上を保持できる領域を確保する。容量0は有効で、初期の長さは常に0である。負の容量や格納表現の上限を超える容量は `CapacityOverflow`、確保できない場合は `OutOfMemory` を `CollectError.kind` で返す。

`reserve(buffer, additional)` は現在の要素数に `additional` を足した件数以上の領域を確保する。追加件数0は有効であり、領域が足りていれば再確保しない。負の値や格納表現の上限を超える場合は `CapacityOverflow` を返す。`shrink_to_fit(buffer)` は現在の要素数に合わせて余分な領域を減らす。どちらも要素数、順序、各要素の所有権、元の格納位置とビューを保つ。書き込み借用を確認したあと、必要な場合に再確保する。縮小時も、要素を移し終えるまで新旧の領域を同時に保持することがある。確保できない場合は `OutOfMemory` を返して元の領域を保つ。容量変更に `Copy` や `Immutable` の制約はない。

`comptime` でも `with_capacity` でバッファを作り、`reserve` や `shrink_to_fit` で容量を調整できる。数値などの `Copy` 要素の取得には通常の型検査と同じ判定を使い、評価の外へ返すのは埋め込み可能な値に限る。

`from_iter` は受け取った反復子を順に進め、得られた値を独立した格納位置へ移す。`Copy` や `Immutable` の制約なしに使え、呼び出し後の反復子は再利用できない。反復中の `panic` は呼び出し元へ伝わり、収集中の値は解放される。確保に失敗した場合は `CollectError` を返す。

| 従来の用法 | 移行先 |
| --- | --- |
| `Vec.with_capacity` で初期容量を指定する | `std.collections.buffer.with_capacity(capacity)` |
| `Vec.reserve` や `Vec.shrink_to_fit` で容量を調整する | `std.collections.buffer.reserve(buffer, additional)` または `std.collections.buffer.shrink_to_fit(buffer)` の結果を処理する |
| `Vec.collect_from` で可変な列を構築する | `std.collections.buffer.from_iter(iter)` の `Ok(buffer)` を受け取る |
| 旧 `Iter.collect_vec` で監査付きの可変な列を構築する | `Iter.collect_buffer(iter)` の `Ok(outcome)` から `outcome.value` と `outcome.audit` を受け取る |
| `Vec.push` で更新した配列を戻り値から再束縛する | `std.collections.buffer.push(buffer, value)` の後で、同じ `buffer` を使う |
| `Vec.pop` で末尾の値を受け取る | `std.collections.buffer.pop(buffer)` で `Option<T>` を受け取る |
| `Cell.get` と `Cell.set` で `Copy` 値を更新する | `slot.value` と `slot.value = x` を使う |
| `Ref.clone_ref` で同じ格納位置を共有する | `std.collections.slot.share(slot)` で所有ハンドルを一つ増やす |
| `Ref.get` で取り出した不変値を保持する | `std.collections.slot.freeze(slot)` で独立して保持できる値を取得する |

この節の全操作を公開 MIR と、Rust ランタイムを使う Darwin arm64 の LLVM AOT で提供する。所有ハンドルとビューは強い参照で保持する。強い参照だけで循環する場合の回収、要素を借りる読み出し、所有値の取り出し、残りのネイティブ・Wasm 経路は移行計画で扱う。 作業単位と依存順

## 21. `Queue`

`Queue<T>` は、先に入れた要素から取り出す可変キューである。標準名前空間は `std.collections.queue` とする。`Queue.new()` は空のキューを作る。要素型を明示するには `let queue: Queue<int> = Queue.new()` と書く。

| 操作 | 正準パス | 返値 | 効果 |
| --- | --- | --- | --- |
| `Queue.new()` | `std.collections.queue.new` | `Queue<T>` | `mem`, `panic` |
| `queue.push_back(value)` | `std.collections.queue.push_back` | `()` | `write`, `mem`, `panic` |
| `queue.pop_front()` | `std.collections.queue.pop_front` | `Option<T>` | `write`, `mem`, `panic` |
| `queue.len()` または `len(queue)` | `std.collections.queue.len` | `int` | `read`, `panic` |

`push_back` と `pop_front` は `&write Queue<T>` を、`len` は `&Queue<T>` を短期借用する。受け手が所有ハンドルなら、引数の型に従って借用する。`let` で束縛したハンドルからもキューを更新でき、`var` は束縛全体の再代入を許可する。ハンドルを値渡しすると所有権を移す。

`push_back` は要素の所有権を受け取り、末尾に追加する。`pop_front` は先頭の所有値を `Some(value)` として返す。空のときは `None` とする。要素の型に `Copy` や `Shareable` は要求しない。取り出した要素の所有権は呼び出し元に移り、キューを破棄すると格納中の要素を解放する。

実装は伸縮可能なリングバッファを使う。取り出しと長さの取得は `O(1)`、追加は償却 `O(1)` とする。容量を拡張するときも要素の順序を保つ。借用が競合した場合は、格納順や長さを変更する前に失敗する。

```reml
use std.collections.queue as Queue

fn main() -> int {
  let queue: Queue<int> = Queue.new()
  for value in [10, 20, 30] do queue.push_back(value)
  while let Some(value) = queue.pop_front() do println("{value}")
  0
}
```

公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [途中で追加して取り出し順を確認する例](../../../docs/examples/collections/queue/main.reml) · [幅優先探索で最短経路を求める例](../../../docs/examples/collections/shortest_path/main.reml)

## 22. 固定長配列の変換

`std.collections.array.map(array, f)` は `T[N]` と変換関数 `(T) -> U` を受け取り、`U[N]` を返す。入力と出力の長さ `N` は呼び出しの型検査で決まり、要素型は変えてよい。`N` は API の型関係を説明するための記号である。API 名は直接呼び出して使い、変換関数 `f` にはラムダや既存の関数を渡せる。

入力配列は値渡しし、繰り返し呼べる変換関数を短期借用する。添字 0 から順に、要素ごとに `f` を一度呼ぶ。空配列では `f` を呼ばず、変換先の要素型を持つ空配列を返す。基本効果は `mem` と `panic` で、呼び出しは `f` の効果も持つ。`f` が `panic` を起こした時点で変換を中断し、作成済みの結果要素を解放して `panic` を伝える。

```reml
use std.collections.array as Array

fn double(n: int) -> int = n * 2

fn main() -> int {
  let values = Array.map([1, 2, 3], double)
  println("{values[2]}")
  0
}
```

公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [回帰例](../../../tools/reml/tests/fixtures/reliability/modules/fixed_array_map.reml) · [行列累乗でフィボナッチ数を求める例](../../../docs/examples/numerics/fibonacci_matrix/main.reml)

## 実装追従の履歴とソース配置

**実装追従の履歴（2026-04-03）:** 初期のfirst gateでは、次をmainlineの最小subsetとして扱った。この一覧は当時の作業範囲であり、現在の公開API全体を限定するものではない。

| 当時の対象 | 最小subsetとして扱った操作 |
| --- | --- |
| `Iter` pipeline | `from_list` / `range` / `map` / `filter` / `drop` / `take` / `zip` / `fold` / `try_fold` / `collect_list` |
| `List` | `empty` / `singleton` / `push_front` / `push_back` / `append` / `iter` / `fold` |
| `Map` | `get` / `contains` / `to_list` / `from_list` |
| `Set` | `from_list` / `to_list` / `difference` / `is_empty` |

`Table`はbridgeとして参照を残したが、first gateのprimary ownerには含めなかった。`Cell` / `Ref` / `Box`も初手の範囲を広げないため、extension laneとして分けた。当時のextension subsetは、`std.collections.table.new_table` / `insert` / `to_map`、`std.collections.cell.new_cell` / `get` / `set`、`std.collections.ref.new_ref` / `clone_ref` / `get` / `set`である。

当時の本文は、次の代表例をfixed pipelineで実証済みと記録し、extensionをmainline close後のclose候補としていた。代表例と保管ログの証拠範囲はF258で照合する。

| 当時の代表例 | 当時の出力名 |
| --- | --- |
| [first gateのcanonical.reml](../../../tests/examples/practical/std_collections/first_gate/canonical.reml) | [基本操作の記録](../decisions/smoke-history.md#stdcollections) |
| [extensionのcanonical.reml](../../../tests/examples/practical/std_collections/extension_lane/canonical.reml) | [拡張操作の記録](../decisions/smoke-history.md#stdcollections) |

`tests/examples/spec-gap-closure/core/collections/*.reml` は当時の検証入力である。標準ライブラリ統合計画の完了判定は [P80 最終 handoff](../maintenance.md) に記録されている。現在の `Slot` と `Buffer` の利用例は [コレクションの統合サンプル](tests/examples/usage.reml) と [§20](#20-slot-と-buffer-の試験提供) を参照する。

**実装を読む場合:** 旧`runtime/src/prelude/`・`libraries/std/collections/src/`配下の配置案内は、現在の共有実装では次のownerへ読み替える。

| 対象 | 現在のsource owner |
| --- | --- |
| 遅延列のfacade | `libraries/std/prelude/src/iter/mod.rs`。共有状態は`base_lane.rs`、生成・変換・終端は各laneへ分かれる |
| collector facade | `libraries/std/prelude/src/collectors/*.rs` |
| 永続構造 | `libraries/std/collections/src/persistent/*.rs` |
| 監査差分 | `libraries/std/collections/src/audit_bridge.rs` |

sourceの配置を、公開名や全engineでの実行可能性の証明には使わない。
