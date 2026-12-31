# `base.intrinsics`

処理系が直接コードを生成する操作を置く。

```reml
use base.intrinsics as C
```

`std` を書くための層だが、利用者のプログラムからも使える。領域の有効性を処理系が確かめられない操作には `unsafe` が要る。

## モジュール

| モジュール | 内容 |
| --- | --- |
| `base.intrinsics` | [C のポインタ](#c-のポインタ型)の操作と、[値を C に預ける操作](#値を-c-に預ける操作) |
| `base.intrinsics.atomic` | [タスクで共有する値](#タスクで共有する値) |
| `base.intrinsics.checked`、`saturating`、`wrapping` | [桁あふれの扱いを選ぶ演算](#整数の演算) |
| `base.intrinsics.bits` | [ビット操作](#整数の演算) |
| `base.intrinsics.convert` | [数値型の検査付き変換](#数値型の変換) |

## C のポインタ型

`CPtr<T>` は非 null の C の `const T *`、`CMutPtr<T>` は非 null の `T *` に対応する。どちらも参照先を所有しない。null を受け渡すときは `Option<CPtr<T>>` または `Option<CMutPtr<T>>` を使う。C 互換構造体のフィールド、固定長配列の要素、固定個数の `extern "C"` の引数と戻り値では、`Some(address)` を C のアドレス、`None` を C の null としてポインタ一つ分で受け渡す。非 null 型を使う場合、Reml と C の境界で双方が非 null を保証する。

```reml
struct Node { value: i32, next: Option<CMutPtr<Node>> }

unsafe fn read_value(node: CPtr<Node>) -> i32 = unsafe node.value

unsafe fn set_next(node: CMutPtr<Node>, next: Option<CMutPtr<Node>>) -> () = unsafe {
  node.next = next
}
```

C 互換構造体へのポインタは `unsafe` の範囲で `node.value` と読める。書き込みは `CMutPtr<T>` に対して `node.value = value` と書ける。`let` と `var` はポインタ変数そのものの再代入を制御する。`let` に束縛した `CMutPtr<T>` からも、有効な参照先へ書き込める。

値として受け渡す場合は、同じ参照先の `CMutPtr<T>` から `CPtr<T>` に暗黙変換できる。`Option` で一度包んだ組にも適用する。`CMutPtr<CMutPtr<T>>` などの参照先の型はそのまま維持する。登録済み領域を使う `Ptr<T>` / `MutPtr<T>` の操作は [`std.interop.c.raw`](../../std/interop/reference.md#9-stdinteropcraw) に従う。

`==` と `!=` は、アドレスが同じかを比べる。参照先の内容は比べない。大小の比較は使えない。 [比較の適合例](../../../spec/boundaries/cases/ffi/pointer-equality.reml)

## 操作

| 操作 | 型 | 動作 |
| --- | --- | --- |
| `null()` | `() -> Option<CPtr<T>>` | `None` を返す |
| `null_mut()` | `() -> Option<CMutPtr<T>>` | `None` を返す |
| `as_const(address)` | `CMutPtr<T> -> CPtr<T>` | 同じアドレスを読み取り用として渡す |
| `cast(address)` | `CPtr<T> -> CPtr<U>` | 同じアドレスを、別の参照先の型として渡す |
| `cast_mut(address)` | `CMutPtr<T> -> CMutPtr<U>` | 同じアドレスを、書き込み権限を保ったまま別の参照先の型として渡す |
| `offset(address, count)` | `(CPtr<T>, int) -> CPtr<T>`（`T: CValue`） | `unsafe` で要素 `count` 個分だけ進める。負の値で戻る |
| `offset_mut(address, count)` | `(CMutPtr<T>, int) -> CMutPtr<T>`（`T: CValue`） | `unsafe` で要素 `count` 個分だけ、書き込み権限を保って進める |
| `is_null(address)` | `Option<CPtr<T>> -> bool` | `None` か調べる |
| `load_unchecked(address)` | `CPtr<T> -> T`（`T: CValue`） | `unsafe` で C の領域から値を読み取る |
| `store_unchecked(address, value)` | `(CMutPtr<T>, T) -> ()`（`T: CValue`） | `unsafe` で C の領域へ値を書き込む |
| `load_field_unchecked(address, field)` | `(CPtr<T>, string) -> F` | `unsafe` で C 構造体の指定フィールドを読み取る |
| `store_field_unchecked(address, field, value)` | `(CMutPtr<T>, string, F) -> ()` | `unsafe` で C 構造体の指定フィールドを書き込む |
| `atomic_load(address, order)` | `(CPtr<T>, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` でアトミックに読み取る |
| `atomic_store(address, value, order)` | `(CMutPtr<T>, T, MemoryOrder) -> ()`（`T: AtomicValue`） | `unsafe` でアトミックに書き込む |
| `atomic_exchange(address, value, order)` | `(CMutPtr<T>, T, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` で書き換え、前の値を返す |
| `atomic_compare_exchange(address, current, new, success, failure)` | `(CMutPtr<T>, T, T, MemoryOrder, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` で、値が `current` と等しいときだけ `new` に書き換える。どちらの場合も、読み取った値を返す |
| `atomic_fetch_add(address, value, order)`、`atomic_fetch_sub`、`atomic_fetch_and`、`atomic_fetch_or`、`atomic_fetch_xor` | `(CMutPtr<T>, T, MemoryOrder) -> T`（`T: AtomicInteger`） | `unsafe` で加算、減算、ビットごとの AND、OR、XOR を行い、前の値を返す |
| `hold(value)` | `T -> CMutPtr<Held<T>>` | 値の所有を移し、C に渡せる番地を返す。効果は `mem` |
| `read_held(address)` | `CPtr<Held<T>> -> T`（`T: HeldValue`） | `unsafe` で、預けたまま値を読む |
| `take_held(address)` | `CMutPtr<Held<T>> -> T` | `unsafe` で値を取り戻す。番地は使えなくなる |

## 読み書き、移動、型変換

`load_unchecked`、`store_unchecked`、`offset`、`offset_mut` は総称関数の中でも使える。型引数には `T: CValue` を付ける。[満たす型と制限](../../../spec/boundaries/native-interop.md#c-ポインタの先の値cvalue)

```reml
unsafe fn at<T: CValue>(items: CPtr<T>, index: int) -> T = unsafe {
  base.intrinsics.load_unchecked(base.intrinsics.offset(items, index))
}
```

`offset` と `offset_mut` の1個分の幅は `type(MemoryLayout<T>).stride` と一致する。移動の途中と結果は、元のアドレスと同じ確保領域の中か、その末尾の直後に収める。範囲外への移動は、読み書きしなくても未定義となる。バイト単位で進めるには、`u8` へ変換してから移動する。

`cast` と `cast_mut` の `U` は、受け取る側の型から決める。決まらない場合は `type.c_pointer.cast_target_unresolved` で拒否する。変換はアドレスを変えず、アラインメントや領域の内容も調べない。それらの条件は読み書きのときに満たす。`as_const`、`cast`、`offset` などの操作は直接呼び出す。関数値が必要な場合は `p => C.cast(p)` のように書く。 [移動と型変換の適合例](../../../spec/boundaries/cases/ffi/pointer-offset-cast.reml)

空ポインタの `T` は束縛の型注釈や引数の期待型で指定できる。読み書きは `unsafe` の範囲で行う。読み取りには、正しくアラインされ、対象型で初期化された生存中の領域が必要となる。書き込みは、生存中で正しくアラインされ、書き込み権限のある領域を初期化できる。呼び出し元は領域の有効性と、別名経由のアクセスを含む同期を保証する。無効なアドレスを参照した場合の動作は未定義となる。

## アトミック操作

アトミック操作は、複数のスレッドが同じ領域を同時に読み書きするときに使う。

```reml
use base.intrinsics.atomic.MemoryOrder
use base.intrinsics as C

fn lock(state: CMutPtr<i32>) -> () = unsafe {
  while C.atomic_compare_exchange(state, 0, 1, MemoryOrder.Acquire, MemoryOrder.Relaxed) != 0 {}
}

fn unlock(state: CMutPtr<i32>) -> () = unsafe C.atomic_store(state, 0, MemoryOrder.Release)
```

比較交換は、返った値が `current` と等しければ成功している。加算と減算の桁あふれは折り返す。領域は、値の大きさの倍数の番地に置く。同じ領域をアトミックでない操作と同時に読み書きした場合の動作は未定義となる。[使える型とメモリ順序](../../../spec/boundaries/native-interop.md#c-の領域のアトミック操作) · [適合例](../../../spec/boundaries/cases/ffi/pointer-atomics.reml)

## タスクで共有する値

`base.intrinsics.atomic` の `Atomic<T>` は、複数のタスクが同時に読み書きできる1つの値である。変数、レコード、`List`、クロージャに写しても、同じ値を指す。操作に `unsafe` は要らない。

```reml
use base.intrinsics.atomic as Atomic
use base.intrinsics.atomic.MemoryOrder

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

```reml
pub type Atomic<T>
pub enum MemoryOrder = Relaxed | Acquire | Release | AcqRel | SeqCst

fn atomic.new<T: AtomicValue>(value: T) -> Atomic<T>
fn atomic.load<T: AtomicValue>(value: Atomic<T>, order: MemoryOrder) -> T
fn atomic.store<T: AtomicValue>(value: Atomic<T>, new: T, order: MemoryOrder) -> ()
fn atomic.exchange<T: AtomicValue>(value: Atomic<T>, new: T, order: MemoryOrder) -> T
fn atomic.compare_exchange<T: AtomicValue>(value: Atomic<T>, current: T, new: T, success: MemoryOrder, failure: MemoryOrder) -> T
fn atomic.fetch_add<T: AtomicInteger>(value: Atomic<T>, amount: T, order: MemoryOrder) -> T
fn atomic.fetch_sub<T: AtomicInteger>(value: Atomic<T>, amount: T, order: MemoryOrder) -> T
```

`T`に使えるのは、整数、`bool`、Cポインタ、`FnPtr`と、それらのポインタの`Option`である。`fetch_add`と`fetch_sub`は整数だけを受け付け、桁あふれは折り返す。ほかの型は`type.atomic.value_unsupported`で拒否する。文字列やレコードを共有するときは[`Mutex<T>`](../../std/concurrency/reference.md#43-stream-pullpipeと同期owner)を使う。

**メモリ順序。** 順序は`MemoryOrder.Acquire`のように名前で書く。変数や式で渡すと`type.atomic.memory_order_literal_required`で、表にない順序は`type.atomic.memory_order_invalid`で拒否する。

| 操作 | 使える順序 |
| --- | --- |
| `load`、`compare_exchange`の`failure` | `Relaxed`、`Acquire`、`SeqCst` |
| `store` | `Relaxed`、`Release`、`SeqCst` |
| `exchange`、`fetch_add`、`fetch_sub`、`compare_exchange`の`success` | すべて |

**戻り値。** `exchange`、`compare_exchange`、`fetch_add`、`fetch_sub`は、書き換える前の値を返す。`compare_exchange`は、値が`current`と等しいときだけ`new`に書き換える。返った値が`current`と等しければ成功している。見かけ上の失敗はない。

操作は直接呼び出す。関数値が必要なときは`value => Atomic.new(value)`のように書く。使える経路は、ネイティブのLLVM AOTと`reml run --engine mir`である。MIRはタスクを一つずつ進めるので、どの順序を指定しても結果は同じになる。Cと共有する領域には、[Cポインタのアトミック操作](#アトミック操作)を使う。

## 整数の演算

通常の演算子は桁あふれで `panic` する。失敗を値で受け取る、上下限で止める、折り返す、のどれかを選ぶときに使う。演算子と `as` の規則は[数値演算とキャスト](../../../spec/values/values-and-types.md#a6-数値演算とキャスト型変換の挙動)にある。

```reml
pub enum ArithmeticError = DivisionByZero | Overflow | NegativeExponent | InvalidShiftCount

fn checked.add<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.div<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.mul<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.pow<T: Integer>(base: T, exponent: int) -> Result<T, ArithmeticError>
fn checked.shl<T: Integer>(value: T, count: int) -> Result<T, ArithmeticError>
fn checked.shr<T: Integer>(value: T, count: int) -> Result<T, ArithmeticError>
fn checked.sub<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn saturating.add<T: Integer>(left: T, right: T) -> T
fn saturating.sub<T: Integer>(left: T, right: T) -> T
fn wrapping.add<T: Integer>(left: T, right: T) -> T
fn bits.count_ones<T: Integer>(value: T) -> int
fn bits.is_set<T: Integer>(value: T, index: int) -> bool !{panic}
fn bits.logical_shift_right<T: Integer>(value: T, count: int) -> T !{panic}
fn bits.lowest_one_mask<T: Integer>(mask: T) -> T
fn bits.trailing_zeros<T: Integer>(value: T) -> int
```

| 操作 | 結果 |
| --- | --- |
| `checked.add`、`sub`、`mul` | 結果を `Ok`、範囲外を `Err(Overflow)` で返す |
| `checked.div` | 0で割ると `Err(DivisionByZero)`。符号付きの最小値を `-1` で割ると `Err(Overflow)`。商は0の方向へ丸める |
| `checked.pow` | `**` と同じべき乗。負の指数は `Err(NegativeExponent)`、範囲外は `Err(Overflow)` |
| `checked.shl`、`shr` | `<<`、`>>` と同じシフト。負か型の幅以上のシフト量は `Err(InvalidShiftCount)` |
| `saturating.add`、`sub` | 型の上限か下限で止める |
| `wrapping.add` | 2^64 を法として足す。`int` の結果は、同じビット列を2の補数として読んだ値になる |
| `bits.count_ones` | `1` のビットの個数。`i8` の `-1` は `8` |
| `bits.is_set` | 最下位を `0` として、その位置のビットが `1` か。負か型の幅以上の位置は `panic` |
| `bits.logical_shift_right` | 上位を0で埋めて右へずらす。負か型の幅以上のシフト量は `panic` |
| `bits.lowest_one_mask` | 最下位の `1` だけを残す。`0` は `0`、符号付きの最小値は元の値になる |
| `bits.trailing_zeros` | 最下位から続く `0` の個数。`0` には型の幅を返す |

`checked` と `bits` は `i8` から `i64`、`u8` から `u64` で使える。`saturating` と `wrapping` は `int` と `uint` だけで使える。`bits` は、符号付き整数を同じ幅の2の補数として扱う。検査付きの演算はどれも同じ型のエラーを返すので、続けて使うときは `try` で伝えられる。[組み合わせの実行例](../../../docs/examples/collections/combinations/main.reml)

## 数値型の変換

```reml
pub enum NumericConversionError = NonFinite | OutOfRange | Inexact
pub enum RoundingMode = NearestEven | HalfAwayFromZero | TowardZero | Floor | Ceiling

fn convert.try_into<T, U: TryFrom<T>>(value: T) -> Result<U, NumericConversionError>
fn convert.round_into<U: Integer>(value: float, mode: RoundingMode) -> Result<U, NumericConversionError>
```

`try_into` は、値が変わらないときだけ `Ok` を返す。整数型と `float` のほか、`MemorySize`、`MemoryOffset`、`MemoryAddress`、`size_t`、`ptrdiff_t` との変換に使える。型の大きさを `int` で使うときも、`try_into` で変換する。

`round_into` は、`mode` のとおりに丸めてから、整数型の範囲に収まるか調べる。`NearestEven` はちょうど中間の値を偶数へ、`HalfAwayFromZero` は0から離れる側へ丸める。

| 値 | エラー |
| --- | --- |
| NaN、正負の無限大 | `NonFinite` |
| 変換先の範囲の外 | `OutOfRange` |
| 小数部があるか、精度が落ちる（`try_into` だけ） | `Inexact` |

## 値を C に預ける操作

`hold` は、`void *` を1つ渡せる C の関数に、クロージャなどの Reml の値を渡すときに使う。C がコールバックを1回だけ呼ぶなら、コールバックの中で `take_held` を呼ぶ。何度も呼ぶなら `read_held` で読み、使い終えてから `take_held` で取り戻す。

```reml
use base.intrinsics as C

fn once(state: CMutPtr<C.Held<fn() -> ()>>) -> () = {
  let work = unsafe C.take_held(state)
  work()
}
```

取り戻さなかった値は解放されない。[所有と効果](../../../spec/boundaries/native-interop.md#値を-c-に預ける操作) · [適合例](../../../spec/boundaries/cases/ffi/pointer-held.reml)

## C のポインタのフィールドと実行経路

フィールドの操作は対象 ABI 上の位置を使い、選択したフィールドを読み書きする。API でフィールドを指定する場合は `field` に文字列リテラルを使う。フィールド型には C 互換の基本スカラー、C オブジェクトポインタとその `Option`、C 互換構造体を使える。

実行経路はネイティブ LLVM AOT。`load_unchecked` で構造体全体を値として読んだ場合はスナップショットを作る。直接フィールド操作は、外側の構造体の複製を省いて C の領域で行う。`CPtr<T>`、`CMutPtr<T>`、`FnPtr<Args, Ret>` と、それらを一度 `Option` で包んだ型は、変数、関数の引数と戻り値、`extern "C"` の呼び出し、C の領域の読み書きではアドレスのまま扱い、メモリを確保しない。`None` は null で表す。`Some`、`None`、`match`、`if let`、`while let`、`try`、`is_null` もアドレスのまま処理する。`List`、レコード、タプル、直和型、二重の `Option` に入れるとき、クロージャや関数値で受け渡すとき、`map` などの標準の関数へ渡すときは、アドレスを箱に入れる。 [Reml の連結リスト](../../../docs/examples/interop/c_linked_list/main.reml) · [対応する C コード](../../../docs/examples/interop/c_linked_list/c_linked_list.c)
