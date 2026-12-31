# `base.intrinsics`

処理系が直接コードを生成する操作を置く。今あるのは、C のオブジェクトポインタの読み書き、移動、アトミック操作と、Reml の値を C に預ける操作。

```reml
use base.intrinsics as C
```

`std` を書くための層だが、利用者のプログラムからも使える。領域の有効性を処理系が確かめられない操作には `unsafe` が要る。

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
use std.concurrency.atomic.MemoryOrder
use base.intrinsics as C

fn lock(state: CMutPtr<i32>) -> () = unsafe {
  while C.atomic_compare_exchange(state, 0, 1, MemoryOrder.Acquire, MemoryOrder.Relaxed) != 0 {}
}

fn unlock(state: CMutPtr<i32>) -> () = unsafe C.atomic_store(state, 0, MemoryOrder.Release)
```

比較交換は、返った値が `current` と等しければ成功している。加算と減算の桁あふれは折り返す。領域は、値の大きさの倍数の番地に置く。同じ領域をアトミックでない操作と同時に読み書きした場合の動作は未定義となる。[使える型とメモリ順序](../../../spec/boundaries/native-interop.md#c-の領域のアトミック操作) · [適合例](../../../spec/boundaries/cases/ffi/pointer-atomics.reml)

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

## フィールドと実行経路

フィールドの操作は対象 ABI 上の位置を使い、選択したフィールドを読み書きする。API でフィールドを指定する場合は `field` に文字列リテラルを使う。フィールド型には C 互換の基本スカラー、C オブジェクトポインタとその `Option`、C 互換構造体を使える。

実行経路はネイティブ LLVM AOT。`load_unchecked` で構造体全体を値として読んだ場合はスナップショットを作る。直接フィールド操作は、外側の構造体の複製を省いて C の領域で行う。`CPtr<T>`、`CMutPtr<T>`、`FnPtr<Args, Ret>` と、それらを一度 `Option` で包んだ型は、変数、関数の引数と戻り値、`extern "C"` の呼び出し、C の領域の読み書きではアドレスのまま扱い、メモリを確保しない。`None` は null で表す。`Some`、`None`、`match`、`if let`、`while let`、`try`、`is_null` もアドレスのまま処理する。`List`、レコード、タプル、直和型、二重の `Option` に入れるとき、クロージャや関数値で受け渡すとき、`map` などの標準の関数へ渡すときは、アドレスを箱に入れる。 [Reml の連結リスト](../../../docs/examples/interop/c_linked_list/main.reml) · [対応する C コード](../../../docs/examples/interop/c_linked_list/c_linked_list.c)
