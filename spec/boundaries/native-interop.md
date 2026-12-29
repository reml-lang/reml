# ネイティブ連携

外部関数、C 互換構造体、`unsafe` とネイティブ効果、借用・移譲のソース条件を定めます。実行時 ABI は[FFI の参照資料](../../libraries/std/interop/reference.md)を参照してください。

<a name="d-特殊な境界ffiunsafenative-の管理"></a>
<a name="特殊な境界ffiunsafenative-の管理"></a>

## 外部関数の宣言と呼び出し

まず共通の責務と節ごとの対象を確認し、個別の操作・検証条件へ進みます。

この節は、言語外の処理や低レベル操作へ進むときの安全制約と監査要件を定めます。

ソース内の危険な範囲を `unsafe` で示し、操作に必要な効果・Capability を満たします。外部呼び出しで渡す値には、対象 ABI と所有権の契約を適用します。

[FFI と unsafe ブロック](#d1-ffi-と-unsafe-ブロック)はFFIとunsafeの共通境界、[`effect {native}` の意味と境界](#d2-effect-native-の意味と境界)はnative操作、[リソース安全（`defer`）](../control/failure-and-cleanup.md#d3-リソース安全defer)は `defer`、[`unsafe` ポインタ仕様（`std.interop.c.raw.ptr`）](#d4-unsafe-ポインタ仕様stdinteropcrawptr)はraw pointerの個別契約を扱います。

外部関数の属性・backendで選べるABI・所有権の正本は [FFI](#45-ffi)、raw APIの提供契約は [std.interop](../../libraries/std/interop/reference.md)を参照してください。

<a name="外部関数の宣言extern"></a>

### `extern` の構文と署名

呼出しを囲む特権ブロックの意味は[特権ブロック](#c7-特権ブロック-unsafe)も参照してください。

`extern` は、他の言語で実装された関数とのFFI（Foreign Function Interface）境界を宣言します。ABI文字列 `"C"` は呼出規約の契約を表します。

単一関数の宣言と、同じABIを使う宣言群をまとめるblock形式があります。

```reml
extern "C" fn puts(ptr: Ptr<u8>) -> i32;
extern "C" {
  fn printf(fmt: Ptr<u8>, ...) -> i32;
}
```

これは宣言の構文を示す断片です。実際に結合・実行するには、外部symbolを指定する `@link_name`、pointerの所有権契約、targetとABIの対応なども必要です。

`CPtr<T>` と `CMutPtr<T>` を引数や戻り値に指定した場合は、非 null の C アドレスを直接受け渡します。null を受け渡す場合は `Option<CPtr<T>>` または `Option<CMutPtr<T>>` を使います。参照先の有効性は呼び出し元と C 側で保証します。 [C オブジェクトポインタ](../../libraries/std/interop/reference.md#75-stdinteropcpointer)

`...` は可変長引数の表記ですが、構文として記述できることとbackendで実行対象に選べることは別です。

[FFI](#45-ffi)の現行backend契約ではvariadicを拒否し、未指定のpointer所有権なども `backend.mir.extern.*` で失敗させます。

呼び出しは `ffi` 効果を持ち、`unsafe expr` または `unsafe { ... }` に含めます。呼び出し側が外部実装の安全性の前提を保証し、`ffi` などの効果も外側へ伝わります。

外部呼び出しの安全条件と所有権の規則は[FFI と unsafe ブロック](#d1-ffi-と-unsafe-ブロック)と[std.interop](../../libraries/std/interop/reference.md)を参照してください。

実装との照合で残った呼出しのunsafe検査とsymbol契約はF30、raw pointer APIとの説明差はF13で追跡します。 実行台帳のF30・F13

<a name="d1-ffi-と-unsafe-ブロック"></a>
<a name="ffi-と-unsafe-ブロック"></a>

### FFI の呼び出し条件

外部関数を宣言するときの条件と、C側へ値を渡すときの検査を定めます。

FFI（Foreign Function Interface）は、他の言語で実装された関数を呼び出す境界です。次は宣言の構文を示す断片であり、結合・実行できる完全なプログラムではありません。

```reml
extern "C" fn puts(ptr: Ptr<u8>) -> i32;
```

実際の利用には、外部symbolを指定する `@link_name`、pointerの所有権契約、targetとABIの対応なども必要です。[外部関数の宣言（`extern`）](#外部関数の宣言extern)を参照してください。

この断片だけを現行frontendへ渡すと `ffi.contract.symbol_missing` となり、MIRは発行されません。

**呼び出しと効果。** FFI 呼び出しは `ffi` 効果を持ち、`unsafe expr` または `unsafe { ... }` 内で許可します。`unsafe` 効果と、範囲内で発生した `ffi` / `syscall` などの効果は外側に伝搬します。

`unsafe fn` と `unsafe fn(T) -> U` の呼び出しには、呼び出し側の `unsafe` の範囲が必要です。関数の宣言と効果注釈にかかわらず、範囲外の操作にはその位置でエラーを出します。本体に該当する操作がない場合は、呼び出し条件だけを保持します。通常の関数の本体に `unsafe` を書いた場合は、`unsafe` 効果を推論します。`!{unsafe}` は効果注釈であり、関数値の呼び出し条件は関数型が保持します。

FFI先でシステムコールを包むAPIは、`syscall` / `memory` などの効果を公開契約へ明示し、Capability契約と同期させます。

原則は、unsafeを小さな範囲に閉じ込め、`pub` APIをSafeに保つことです。

外部関数を直接呼び出すと、`ffi` が呼び出し元の効果に含まれます。現行フロントエンドは extern 宣言を直接関数値に変換する入力を拒否します。 [FFI の提供範囲](#45-ffi)

**FFIの呼出し境界。** 呼出しには、外部シンボル、呼出し規約、対象ターゲット、引数と戻り値の型が必要です。ポインターの引数・戻り値には所有権と寿命を指定します。フロントエンドが宣言を受理しても、選んだバックエンドがそのABIで呼び出せるかは、対象ターゲットと型の組合せで決まります。 [外部宣言と提供範囲](#45-ffi)

Cに呼出し中の読み取り専用借用を渡す場合は、実行時の `ffi` の `Stable` grant と借用条件を照合してから呼び出します。生ポインターでは、登録が現在のスレッドで有効か、初期化済みの値を読み取れるか、幅とアラインメントが型に合うかを検査します。C側には、呼出し中の読み取りに限ってポインターを使い、呼出し後まで保持しない責任があります。 [C借用の検査と対象ターゲット](#45-ffi)

外部の実装および扱える入力については、バインディングに前提条件を記録します。型検査・ABIの照合・実行時検査のそれぞれが、宣言・対象の配置・渡す値を確認します。

<a name="c7-特権ブロック-unsafe"></a>
<a name="特権ブロック-unsafe"></a>

### `unsafe` の範囲と効果

外部関数を宣言する形は[外部関数の宣言（`extern`）](#外部関数の宣言extern)、呼出しの条件と借用時の検査は[FFI と unsafe ブロック](#d1-ffi-と-unsafe-ブロック)で確認してください。

FFI や C ポインタの参照は、`unsafe expr` または `unsafe { ... }` に含めます。どちらも本体と同じ型の値を返します。

```reml
struct Node { value: i32, next: Option<CMutPtr<Node>> }

unsafe fn read_value(node: CPtr<Node>) -> i32 = unsafe node.value

unsafe fn invoke(read: unsafe fn(CPtr<Node>) -> i32, node: CPtr<Node>) -> i32 =
  unsafe read(node)
```

`unsafe fn` は呼び出し側に安全性の前提を保証させる契約です。呼び出しには明示した `unsafe` の範囲が必要です。この契約は別名を通した関数値にも残ります。関数型に注釈を書く場合は `unsafe fn(T) -> U` を使います。同じ入出力を持つ通常の `fn(T) -> U` とは異なる型です。

`unsafe fn` の本体も通常の関数と同じ規則で検査します。明示的な境界を要する操作が `unsafe` の範囲外にあれば、その操作の位置にエラーを出します。該当する操作がない本体は `unsafe` を書かずに受理され、呼び出し側の契約は保たれます。

通常の `fn` の本体に `unsafe` を書いた場合は `unsafe` 効果を推論し、関数の呼び出し契約は通常のままです。`!{unsafe}` は効果の明示です。内部の `ffi` などの効果と Capability の条件も適用します。 [登録済みポインタの操作ごとの契約](../../libraries/std/interop/reference.md#931-p31-raw-guard境界)

前置形は `try` と同じ単項の優先順位です。`unsafe node.value + 1` は `(unsafe node.value) + 1` と読みます。逆向きパイプの呼び出しを囲む場合は `unsafe (read_value() <| node)` と書きます。代入や複数の文は `unsafe { ... }` に置きます。ラムダ本体の操作は、ラムダ本体の `unsafe` で囲みます。 [呼び出しと効果の検査](#d1-ffi-と-unsafe-ブロック) · [C ポインタの操作](../../libraries/std/interop/reference.md#75-stdinteropcpointer)

<a name="f43-unsafe-と-ffi"></a>
<a name="unsafe-と-ffi"></a>

### FFI を包む関数の例

次の外部関数は、呼出し中に限り、`data` が示す `len` バイトを読み取ります。

```reml
extern "C" {
  @link_name("rem_fixture_sequence_sum")
  @ownership(parameter: "data", mode: "borrowed", lifetime: "call", mutability: "const", nullable: false)
  fn sum(data: std.interop.c.memory.ForeignPtr<u8>, len: u64) -> i32;
}

fn sum_bytes(data: std.interop.c.memory.ForeignPtr<u8>, len: u64) -> i32 !{ffi, unsafe} = unsafe {
  sum(data, len)
}
```

`unsafe` ブロックは外部呼出しを行う範囲を示します。`sum_bytes` の利用側には `ffi` と `unsafe` の効果が伝わります。利用側は、呼出し終了まで `len` バイトを読み取れるメモリを保持します。リンク先のシンボルと C の型を宣言に合わせます。 [C 相互運用](../../libraries/std/interop/reference.md)

<a name="c-互換構造体の宣言struct"></a>
<a name="互換構造体の宣言struct"></a>

## C 互換構造体と ABI のレイアウト

```reml
pub struct Reading {
  kind: u8,
  value: u32,
}

fn corrected_value() -> u32 {
  let original = Reading { value: 40, kind: 1 }
  let corrected = original.{ value: 42 }
  match corrected with | { value, .. } -> value
}
```

`struct` の型は宣言ごとに区別し、宣言順で対象 C ABI の配置を定めます。項目が一つ以上必要です。型引数、フィールドの既定式、重複名を診断します。`pub` と固有 `impl` には通常の可視性と所有規則を適用します。

[配置の適合例](cases/layout/layout_api.reml)では、宣言から求めたレイアウトと、サイズだけを変えたレイアウトを照合します。

`CPtr<T>`、`CMutPtr<T>` と、それらを一度 `Option` で包んだ型のフィールドは C ポインタを一つ格納します。`struct Node { value: i32, next: Option<CMutPtr<Node>> }` のように、ポインタを介して宣言中の型を参照できます。関数ポインタの `FnPtr<Args, Ret>` と `Option<FnPtr<Args, Ret>>` もフィールドにできます。`None` は C の null を表します。

C ポインタどうしと `FnPtr` どうしの `==` と `!=` は、番地が同じかを比べます。`None` は `None` とだけ等しくなります。`Option`、`List`、タプル、レコード、`struct`、直和型の中のポインタも、同じ規則で比べます。参照先の内容は読まないので、`unsafe` は要りません。 [適合例](cases/ffi/pointer-equality.reml)。操作の一覧は次を参照してください。 [C ポインタの操作](../../libraries/std/interop/reference.md#75-stdinteropcpointer)

<a name="c-ポインタの先の値cvalue"></a>

### C ポインタの先の値（`CValue`）

C ポインタの先を値として読み書きできる型は、組み込み制約 `CValue` を満たします。総称関数で読み書きするときは、型引数にこの制約を付けます。

```reml
use std.interop.c.pointer as C

unsafe fn swap<T: CValue>(address: CMutPtr<T>, value: T) -> T = unsafe {
  let before = C.load_unchecked(address)
  C.store_unchecked(address, value)
  before
}
```

数値、`bool`、C 互換構造体、`CPtr<T>`、`CMutPtr<T>`、`FnPtr<Args, Ret>`、それらを一度 `Option` で包んだ型が満たします。`char` と、`string` や `List<int>` のように Reml が中身を管理する型は満たしません。制約のない型引数や満たさない型の読み書きは `type.c_pointer.pointee_unsupported` で拒否します。

`offset` と `offset_mut` は、C ポインタを要素の数だけ進めます。1個分の幅は `type(MemoryLayout<T>).stride` で、`T` には `CValue` が必要です。結果は、元の領域の中かその末尾の直後でなければならないため、`unsafe` の範囲で呼び出します。`cast` と `cast_mut` は、アドレスを変えずに参照先の型だけを変えます。変換先は受け取る側の型から決まり、決まらない場合は `type.c_pointer.cast_target_unresolved` で拒否します。読み取り用のポインタに書き込み権限を加えることはできません。 [適合例](cases/ffi/pointer-offset-cast.reml) · [操作の一覧](../../libraries/std/interop/reference.md)

AOT は、この読み書きや移動を含む総称関数を、呼び出しで決まった型ごとに生成します。生成できない `async fn` などの呼び出しは `backend.c_pointer.generic_access_unsupported` で拒否します。読み書きや移動を通常の関数に分けて呼び出してください。 [適合例](cases/ffi/generic-pointer-access.reml)

<a name="c-の領域のアトミック操作"></a>

### C の領域のアトミック操作

複数のスレッドが同じ領域を同時に読み書きするときは、`std.interop.c.pointer` の `atomic_` で始まる操作を使います。どれも `unsafe` の範囲で直接呼び出します。

```reml
use std.concurrency.atomic.MemoryOrder
use std.interop.c.pointer as C

fn count<T: AtomicInteger>(total: CMutPtr<T>, amount: T) -> T = unsafe {
  C.atomic_fetch_add(total, amount, MemoryOrder.Relaxed)
}
```

- 読み取り、書き込み、交換、比較交換の型は、組み込み制約 `AtomicValue` を満たします。整数、`bool`、`CPtr<T>`、`CMutPtr<T>`、`FnPtr<Args, Ret>` と、それらのポインタを一度 `Option` で包んだ型です。
- 加算、減算、ビット演算の型は、組み込み制約 `AtomicInteger` を満たします。整数だけです。桁あふれは折り返します。
- 構造体、浮動小数点数、制約のない型引数は `type.atomic.value_unsupported` で拒否します。

メモリ順序は `MemoryOrder.Acquire` のように名前で書きます。変数や式で渡すと `type.atomic.memory_order_literal_required` で拒否します。次の表にない順序は `type.atomic.memory_order_invalid` で拒否します。

| 操作 | 使える順序 |
| --- | --- |
| `atomic_load`、`atomic_compare_exchange` の失敗時 | `Relaxed`、`Acquire`、`SeqCst` |
| `atomic_store` | `Relaxed`、`Release`、`SeqCst` |
| `atomic_exchange`、`atomic_fetch_*`、`atomic_compare_exchange` の成功時 | すべて |

書き換える操作は、どれも書き換える前の値を返します。`atomic_compare_exchange` は、返した値が `current` と等しければ書き換えに成功しています。見かけ上の失敗はありません。ポインタは番地で比べます。

領域は、値の大きさの倍数の番地に置きます。別のスレッドが、同じ領域をアトミックでない操作で同時に書き換えてはいけません。どちらかに反した場合の動作は未定義です。C の側と領域を共有するときは、C の側でも `_Atomic` の操作を使います。

使える経路は、ネイティブの LLVM AOT です。 [適合例](cases/ffi/pointer-atomics.reml) · [操作の一覧](../../libraries/std/interop/reference.md)

C と領域を共有しない値には、`std.concurrency.atomic` の `Atomic<T>` を使います。使える型、メモリ順序、戻り値はこの節と同じで、`unsafe` は要りません。 [`Atomic<T>` の適合例](cases/ffi/shared-atomic.reml) · [`Atomic<T>` の操作](../../libraries/std/concurrency/reference.md#41-stdconcurrencyatomic--stdconcurrencychannel-の最小実行面)

<a name="値を-c-に預ける操作"></a>

### 値を C に預ける操作

C の関数には、コールバックと一緒に `void *` を1つ受け取り、後でコールバックへ渡し返すものがあります。`std.interop.c.pointer` の `hold` は、Reml の値をこの番地に変えます。

```reml
use std.interop.c.pointer as C

type Work = fn() -> ()
type State = CMutPtr<C.Held<Work>>

extern "C" {
  fn pthread_create(thread: CMutPtr<u64>, attributes: Option<CPtr<u8>>, entry: FnPtr<(State,), Option<CMutPtr<u8>>>, state: State) -> i32;
}

fn enter(state: State) -> Option<CMutPtr<u8>> = {
  let work = unsafe C.take_held(state)
  work()
  None
}

fn start(thread: CMutPtr<u64>, work: Work) -> i32 = unsafe {
  pthread_create(thread, None, enter, C.hold(work))
}
```

| 操作 | 値の所有 | 番地 |
| --- | --- | --- |
| `hold(value)` | 番地へ移る | 新しい番地。null にはならない |
| `read_held(address)` | 番地に残り、共有する値を返す | 引き続き使える |
| `take_held(address)` | 呼び出し側へ戻る | 使えなくなる |

- 預けられる値は、所有する値です。クロージャ、`Buffer`、`Option`、`()` も預けられます。借用と、借用を捕捉したクロージャは `ownership.storage.borrow_escape` で拒否します。
- 一意に所有する値は、`hold` に渡した時点で移ります。元の変数を使うと `ownership.unique.use_after_move` で拒否します。
- `read_held` の型は、組み込み制約 `HeldValue` を満たします。`Shareable` を満たす値、関数、C ポインタ、`FnPtr` です。`Buffer` などの一意に所有する値は `type.c_pointer.held_not_shareable` で拒否します。
- `Held<T>` は中を見せない型です。`load_unchecked` や `offset` は使えません。

`hold` は `unsafe` を必要とせず、効果は `mem` です。`read_held` と `take_held` は `unsafe` の範囲で呼び出します。3つとも、関数値にはせず直接呼び出します。

預けた関数は C から呼ばれます。関数の効果は、`hold` を呼んだ関数の効果に数えます。利用者が定義した効果を起こす関数は、受け取るハンドラがないため `ffi.contract.held_function_effect` で拒否します。引数で受け取った関数や、レコードなどに入れた関数の効果は、この検査では分かりません。処理されない効果が起きるとパニックになります。

取り戻さなかった値は解放されません。`take_held` は、1つの番地につき1回だけ呼び出します。取り戻した番地や、`hold` が返していない番地を `read_held` や `take_held` に渡した場合の動作は未定義です。実装は、分かる範囲でパニックにします。複数のスレッドから同時に `read_held` を呼べますが、`take_held` は、ほかのスレッドが使い終えてから呼び出します。

使える経路は、ネイティブの LLVM AOT です。 [適合例](cases/ffi/pointer-held.reml) · [操作の一覧](../../libraries/std/interop/reference.md)

構築式は型名に続けて全フィールドを一度ずつ指定し、初期化式を記述順に評価します。フィールドを `value.field` で参照し、レコードパターンで分解できます。`with` は元の式と各更新式を一度ずつ評価し、同じ構造体型の新しい値を作ります。フィールドは不変で、`var` の束縛では値全体を再代入できます。

通常の型の組み合わせには構造レコードかその型エイリアスを使えます。独立した型や固有 `impl` を設ける場合は `type Name = new { ... }` を使えます。 [合成型](../values/values-and-types.md#a2-合成型データ構造の表現) · [フィールド型と C ABI の配置](../../libraries/std/interop/reference.md#73-レイアウト契約)

<a name="d45-所有権とリソース管理"></a>
<a name="ownership_and_resource_management"></a>
<a name="所有権とリソース管理"></a>

## 借用・所有権の移譲・資源の寿命

pointer tokenのcopy/dropと参照先の保持・解放を分けて読みます。続いて、解放に関する推奨と、スレッド間で共有するための条件を確認してください。

raw pointer tokenと、参照先のRC管理値の保持責任を分けて扱います。[原始ポインタ型の分類](../../libraries/std/language-api-context.md#d41-原始ポインタ型の分類)の非所有tokenをcopy/dropするだけでは、参照先の参照カウントは増減しません。

一方、RC管理値を境界の外へ保持・移譲する場合は、参照先の保持規約に従って `inc_ref` / `dec_ref` を `unsafe` 内で対にします。

境界での保持とrelease handlerの責任は [std.interop §4.4](../../libraries/std/interop/reference.md#44-安全性要件)を参照してください。

解放は `defer` で保護することを推奨します。これは推奨であり、tokenのdropを参照先の解放へ変更する規則ではありません。

`inc_ref` / `dec_ref` の規約は RC 管理値を対象とします。任意の `Ptr<T>` を受け取る公開関数の契約や、opaque handle のビット列を RC オブジェクトのヘッダとして扱う契約は、この規約の範囲外です。

現在のネイティブ RC は、raw handle の登録情報から参照先を自動的に識別する処理を備えていません。どの実体を保持するかは提供元の契約で確認してください。

`Send` / `Sync` 相当マーカーなしでのスレッド境界共有は禁止します。共有が必要な場合は、明示effect row、`unsafe`、具体的な `@requires_capability(id: "memory.shared", stage: "stable")` を併記します。

自由形式のrequires属性はcompiler-owned属性ではありません。属性のID/stage/grantは [属性契約](../compile-time/attributes.md)の契約に従います。

型の共有条件、効果、Capabilityの要求はそれぞれ確認し、属性だけで安全な共有が証明されたとはしないでください。

> **実装の確認範囲。** 選定した `inc_ref` / `dec_ref` のソース呼出しは未解決です。`memory.shared` 属性はgrantなし・異なるIDで拒否され、対応IDの明示grantを使う対照と分けています。
>
> これをruntime Registryの全対応や、スレッド間のalias・RC・共有安全性の証拠にはしません。
>
> [1.2のメモリ保証](../README.ja.md#値式型)も、初期subsetからcross-threadのSend/Syncとraw pointerを除いています。提供経路・権限・語彙の追補はF13/F34/F87/F93へ残します。 実行台帳のF13・F34・F87・F93

<a name="45-ffi"></a>
<a name="ffi"></a>

### FFI 署名・属性・対象ターゲット

extern契約の選定条件、ownershipの3つのshape、保持するwireと実装上の残件を順に確認する。

FFI（Foreign Function Interface）は、他の言語で実装された関数との呼出し境界である。

externの署名、外部symbol、ABI、target、呼出規約、所有権を一つの契約として照合する。

`extern "C" fn` と `extern "C" { ... }` の各外部関数で、宣言の識別子が C の単純な識別子（先頭が ASCII 英字または `_`、以降が ASCII 英数字または `_`）なら、`@link_name` を省略できる。省略時は宣言の識別子をリンク名に使い、モジュール修飾やインポートの別名はリンク名に含めない。異なるリンク名を使うときは `@link_name("...")` を指定する。明示属性が不正な場合や、属性を省略できない宣言にリンク名がない場合は診断する。

1つの C 関数を、`@link_name` で同じリンク名を指定し、違う型で何度でも宣言できる。呼び出しは、それぞれの宣言の型の呼出規約に従う。引数の数、引数と戻り値の型、固定長と可変長、値で渡す `struct` が違ってもよい。別々のモジュールに置いた宣言も同じ扱いになる。型の食い違いは警告しない。それぞれの型が C 関数の受け付ける形であることは、`unsafe` で呼ぶ側が保証する。LLVM AOT で使え、QBE、Cranelift、MLIR 経路は型の違う宣言を拒否する。 [複数の型の適合例](cases/ffi/extern-signatures.reml)

呼び出す C 関数のリンク名が、同じ実行ファイルの Reml 関数の名前と重なるか、処理系が内部で使う関数の名前と重なって型が合わない場合は、`backend.mir.extern.symbol_conflict` で拒否する。

外部関数を提供する OS のライブラリは、`extern` 宣言の前に `@link` で指定する。指定は宣言と一緒に伝わるため、別のモジュールやパッケージから使う側は何も書かなくてよい。

```reml
@link(framework: "Foundation")
@link(library: "objc")
extern "C" {
  fn objc_getClass(name: std.interop.c.string.CStrView) -> Option<CPtr<u8>>;
}
```

| 指定 | macOS | Linux | Windows |
| --- | --- | --- | --- |
| `framework: "名前"` | `-framework 名前` | 拒否 | 拒否 |
| `library: "名前"` | `-l名前` | `-l名前` | `名前.lib` |

- 1つの `@link` に、`framework` と `library` のどちらか1つを書く。複数を指定するときは `@link` を繰り返す。
- `extern` 宣言の全体に付ける。`{ ... }` の中の関数ごとには付けられない。
- 名前に使えるのは英数字と `_`、`+`、`.`、`-` で、`-` では始められない。違反は `language.attribute.invalid_arguments` で拒否する。
- プログラムが宣言内の関数を1つでも使えば、その宣言の指定をすべてリンクする。どの関数も使わない宣言の指定は無視する。使うかどうかは、取り込んだモジュールの関数も含めて判定し、`main` から呼ばれるかは問わない。
- 使う宣言に `framework` があり、対象が macOS でなければ `ffi.link.framework_unsupported` で拒否する。OS ごとの指定は `@cfg(target_os: "macos")` などで選ぶ。
- AOT で使える。JIT と Wasm は、指定のある関数を使う入力を `execution.engine.unsupported` で拒否する。
- 指定したライブラリがあるかは、リンク時に初めて分かる。

[OS ごとに指定する適合例](cases/ffi/extern-link.reml) ・ [不正な名前の例](cases/ffi/extern-link-invalid-name.reml)

宣言の構文は[宣言の種類](../source/modules.md#b4-宣言の種類)、呼出しに必要な `unsafe` と効果の規則は[FFI と unsafe ブロック](#d1-ffi-と-unsafe-ブロック)を参照する。

属性の検査に通ったことは、外部symbolの結合や呼出しの安全性を確認したことではない。

固定引数の ABI `C` で、呼出規約（callconv）の省略または `"c"` を使うスカラーの直接呼出しを選定する。引数と戻り値に `i8`～`i64`、`u8`～`u64`、`bool`、`f32`、`f64` を使える。戻り値の型が `Unit` の宣言と戻り値の型注釈を省略した宣言は、C の `void` 戻り値を表す。C の `_Bool` は Reml の `bool` に対応する。

frontend は透過的なスカラーの型エイリアスを解決して外部署名を出力する。宣言と呼出しの照合は整数の符号と幅、浮動小数点の幅、ポインタの種類と参照先を区別する。狭幅整数の引数と戻り値は対象の C ABI に従って拡張する。

macOS arm64、Linux x86-64、Windows x64（MSVC ABI）の LLVM AOT では、固定引数の C 宣言のスカラー引数と戻り値に `std.interop.c.types` の `size_t` と `ptrdiff_t` を使える。MIR の呼び出しはそれぞれの型の同一性を照合する。LLVM の物理署名では `size_t` を対象の符号なし整数へ、`ptrdiff_t` を符号付き整数へ対応させる。

macOS arm64 の LLVM、QBE、Cranelift の AOT でこのスカラー境界を選べる。LLVM AOT の選定済み pointer shape には、全 pointer subject を覆う構造化 ownership 契約が必要である。

frontend は `unsafe { ... }` の外にある C ABI の呼出しを `ffi.contract.unsafe_required` で診断する。受理した直接・間接呼出しから `ffi` 効果を収集する。

macOS arm64 の静的 LLVM AOT では、`extern "C" fn check(kind: i32, ...) -> i32;` を直接呼び出せる。固定引数は宣言どおりに渡し、末尾の追加引数はゼロ個以上とする。追加引数の `bool`、8・16ビットの符号付き・符号なし整数は C の `int` に、`f32` は `double` に昇格する。固定幅の32・64ビット整数と `f64` は幅を維持する。C の基本整数型には対象での幅と符号を適用する。追加引数の `CStrView` は、実行時に有効なビューから呼び出し中だけ `const char *` を借りる。固定引数として対応する型は C スカラーと借用する `CStrView` である。C 側の `va_arg` や書式文字列で期待する型は、呼び出し側が照合する。集約値、`va_list`、動的に組み立てる署名は対象外とする。 [C と Reml の対照](cases/ffi/c-varargs.reml)

固定引数のスカラー C 署名を持つ extern 宣言は、値として参照すると `FnPtr<Args, Ret>` になる。正準名は `std.interop.c.function.FnPtr` である。通常の変数、関数引数、戻り値として受け渡せる。引数のタプルと戻り値には、同じ固定幅スカラーと、`CPtr<T>`、`CMutPtr<T>`、それらを一度 `Option` で包んだ型を選べる。値としての extern 宣言の参照はスカラーの署名に限る。引数がない場合は `()`、戻り値がない場合は `Unit` を使う。ABI は `C`、呼出規約は省略または `"c"` とする。可変長引数、所有権契約、選定外の型を含む extern 宣言のアドレス取得は `ffi.contract.function_value_unsupported` となる。

`FnPtr<Args, Ret>` を求める位置にトップレベルの Reml の関数の名前を書くと、その関数を C から呼べる `FnPtr` になる。型を書いた `let`、引数、戻り値、フィールド、リストやタプルの要素と、その位置に置いたブロック、`if`、`match` の結果で変換する。`Option<FnPtr<Args, Ret>>` を求める位置の `Some(関数名)` も変換する。`モジュール名.関数名` も書ける。型を書かない `let f = 関数名` は Reml の関数のままである。変換には `unsafe` は要らず、`FnPtr` を呼び出すときに要る。

- 関数の引数と戻り値は、`FnPtr` の署名と一致しなければならない。
- 1つの関数の番地は、プログラムのどこで変換しても等しい。
- C は、どのスレッドからでも、いつでも呼び出せる。別のスレッドから読み書きする状態の保護は、プログラムの責任である。
- C の呼び出しで `CPtr<T>` か `CMutPtr<T>` の引数に NULL が渡ると、関数に入る前に panic する。NULL を受け取る引数は `Option` で包む。
- 関数が panic すると、C へは戻らず、理由を表示してプロセスを終了値1で終える。
- 関数の効果は、変換した側の関数の効果に数える。`bind_fn_ptr` に渡した関数の効果も同じである。

クロージャは `ffi.contract.function_pointer_closure`、総称関数は `ffi.contract.function_pointer_generic`、非同期の関数は `ffi.contract.function_pointer_async`、利用者が宣言した効果が残る関数は `ffi.contract.function_pointer_effect` で拒否する。

LLVM AOT で使える。QBE、Cranelift、MLIR、MIR 実行、Wasm では、ポインタを含む `FnPtr` と Reml の関数の変換を拒否する。 [`qsort` に渡す例](cases/ffi/function-address.reml) ・ [クロージャを渡す例](cases/ffi/function-address-closure.reml)

macOS arm64 の LLVM、QBE、Cranelift AOT では、C との引数・戻り値にスカラーの `FnPtr` を渡せる。関数ポインタはコードアドレスを保持する非所有値である。コードアドレスの有効期間と C 側の実際の署名は呼出し側の契約に含まれる。C が `FnPtr` の戻り値として NULL を返した場合は、その受け取りで panic する。関数ポインタの受け渡しと呼出しの効果は [原始ポインタ型の分類](../../libraries/std/language-api-context.md#d41-原始ポインタ型の分類) を参照する。

`FnPtr` と、それを一度 `Option` で包んだ型は、C ポインタと同じように1つのアドレスで表す。LLVM AOT では、次の場所に置ける。 [構造体の欄に置く例](cases/ffi/function-pointer-storage.reml)

- C との引数と戻り値。`Option` の `None` は NULL として渡り、C が返した NULL は `None` になる。NULL を返すことがある関数の戻り値は `Option` で包む。
- `struct` のフィールドと配列の要素。大きさと配置は C の関数ポインタと同じである。
- C のメモリ。`CMutPtr<FnPtr<Args, Ret>>` などの先を読み書きできる。
- レコード、タプル、`List`、直和型などの値と、クロージャの捕捉。

`Option` に入れた関数ポインタは、`match` などで取り出してから呼び出す。C のメモリや C が返した `struct` から `FnPtr` を読むときは、NULL かどうかを検査しない。NULL がありうる場所は `Option` で包んだ型にする。QBE と Cranelift では、`Option` で包むことと、ほかの値やクロージャに入れることを拒否する。

C の呼び出しの間だけ関数やクロージャを貸す場合は、extern 引数に `CallbackHandle<Args, Ret>` を宣言できる。既定の同期呼び出しでは、署名付きのコードアドレスを C に貸す。`CallbackHandle<(), ()>` に `lifetime: "registration"` を指定する形は、同じスレッドで動く C アダプターに保持用のトークンを渡す。 [同期と保持の契約](../../libraries/std/interop/reference.md#64-callback-と-trampoline)

呼出規約ごとの条件は次のとおりである。

| callconv | 選定条件 |
| --- | --- |
| 省略 / `"c"` | 共通のC ABI呼出しとして扱う |
| `"system"` | native C ABIへ委譲する |
| `"aapcs64"` | targetが `aarch64-apple-darwin` の場合だけ選定する |
| `"win64"` | targetが `x86_64-pc-windows-msvc` の場合だけ選定する |

この表の `"system"` は `@callconv` の値であり、externのABI文字列とは区別する。

sourceでABI文字列や呼出規約を記述できることだけを、backendで選定済みである根拠にしない。

`@target` を指定する場合は、コンパイル要求の正準target tripleと完全一致しなければならない。

hostの名前や、別表記のtripleとの見かけ上の類似で代用しない。

`@cfg` はsourceの採否を決めて除去し、`@target` は採用されたextern契約をbackendで照合する。

`@target` の不一致を、宣言を黙って除去する条件に読み替えない。

未知target、targetと不整合なcallconv、所有権を指定していないpointer、variadic、未選定ABIは `backend.mir.extern.*` で拒否する。

構文・Typed/MIRへの保持・backendの選定・runtimeの所有権管理は、それぞれ確認する段階が異なる。

ownership v1は、extern関数に繰り返し付ける属性である。

各属性は、parameter名または `result = true` の**ちょうど一方**で対象（subject）を指定する。

対象はポインタ、参照、およびスコープ付きのバッファ・文字列ビュー・コールバックである。未知の引数、対象の重複、スカラー型への指定を拒否する。

Typed以降はparameter名をindexへ解決し、両方を照合用に保持する（[RDAA-D003](../compile-time/decisions/RDAA-D003-ownership-source-shape.md)）。

選定する形は次のとおり。

| subject / mode | 条件と所有権の移動 |
| --- | --- |
| parameter / `borrowed` | lifetimeは呼出し中の `call`。ownerは移らず、その呼出しの間だけ借用する |
| parameter / `borrowed`, `lifetime: "registration"` | 固定署名の `CallbackHandle<(), ()>` を同じスレッドの C アダプターへ渡す。アダプターが登録を受理してから終了を確認するまでクロージャを保持する |
| parameter / `transferred` | 非空のallocator domainとdestructor symbolが必要。呼出し開始時にcalleeへownerが移る |
| result / `owned` | 非空のallocator domainとdestructor symbolが必要。返されたpointerをcaller側のownerが管理する |

macOS arm64 のネイティブ AOT では、固定幅整数、浮動小数点、`bool` を指す非 NULL の読み取り専用引数を `borrowed` で渡せる。生ポインタでは、同じスレッドで有効な登録か、指す値が読み取り可能で初期化済みか、型の幅とアラインメントを満たすかを確認する。生ポインタの検証に失敗すると、C 関数へ入る前に `E7201` で panic する。`ForeignPtr<T>` では、登録したレイアウトと借用側の型を照合し、所有参照と借用を呼び出し中に保持する。C 側は `call` の間だけ実アドレスを読み取りに使う。

macOS arm64 の LLVM AOT では、C 互換構造体 `S` への `Ptr<S>` を、`mode: "borrowed"`、`lifetime: "call"`、`mutability: "const"` の非 NULL 引数として渡せる。C 側は対応する `const struct S *` を取る。登録した構造体の型、初期化済み領域、サイズ、アラインメント、スコープの生存期間を C に入る前に照合する。 [配置と借用例](../../libraries/std/interop/reference.md#73-レイアウト契約)

同じ対象の `extern "C"` の引数に `&S` と書くと、非 NULL の読み取り専用・呼び出し中の借用を導く。呼び出し側は `S` 型の値を渡す。処理系は引数式を一度評価し、所有者を保持して同じ型・領域の検査を通し、呼び出しの終了時に一時借用を解除する。明示した `@ownership` は借用型から導く契約と整合させる。C 側の型は `const struct S *` で、C 側の読み取り専用と復帰後の非保持をライブラリ契約で確認する。 `&S` の呼び出しにも実行時の `ffi` 権限を適用する。 [Reml と C の対照](cases/ffi/reading-borrow.reml)

macOS arm64 の LLVM AOT では、固定幅スカラーのポインタまたはスライスを、その長さを表す `size_t` 引数と組み合わせられる。`@ownership` の `length` は長さ引数の宣言名を指す。`unit` の既定は `"elements"` で、`"bytes"` も指定できる。`empty: "null"` は長さゼロで NULL を渡し、`"non_null"` は有効で整列した非 NULL アドレスを使う。既定の `"reject"` はゼロ長を拒否する。正の長さでは非 NULL、整列、同一の生存領域内の範囲、読み取り可能な初期化済み区間を検査する。幅の換算や範囲の検査に失敗すると、C を呼ぶ前に `E7201` で panic する。 [Reml と C の領域対照](cases/ffi/bounded-borrow.reml)

`[T; N]` は `&[T]` 引数に渡せる。借用側は `.len` で要素数を得て、添字でスライスの範囲内を読める。C に渡すときは、`length` が示す要求範囲を初期化済みの C 配置に展開する。`extern "C"` の `&write [T]` は `var` で宣言した固定長配列を排他的に貸し出す。同じ変数を同じ呼び出しで重複して貸すことはできない。正常復帰時に、各配列の要求範囲へ C の変更を書き戻す。C への一時領域の貸し出しは呼び出しの終了まで続く。 [共有スライスの対照](cases/ffi/shared-array-view.reml) · [可変配列の対照](cases/ffi/mutable-array-borrow.reml)

正の固定長 `N` と固定幅 C スカラー `T` を用いる `&[T[N]]`（`&[[T; N]]`）と `Ptr<T[N]>`（`Ptr<[T; N]>`）は、読み取り専用の C の配列へのポインタ `const T (*)[N]` に対応する。`unit: "elements"` で指定する長さは行数であり、行間隔は `N × sizeof(T)` である。`addr_of` に 1 行の `T[N]` を渡すと、その 1 行を指すポインタを得る。`T **` はポインタの配列として別の署名を持つ。 [多次元配列の対照](cases/ffi/c-row-borrow.reml)

macOS arm64、Linux x86-64、Windows x64 の LLVM AOT では、固定引数の ABI `C` の署名に C 互換構造体を値引数・値戻り値として指定できる。この署名の他の引数は固定幅スカラーとし、所有権契約を組み合わせる形は診断する。コンパイラは対象 C コンパイラで呼出規約を適用し、サイズ、アラインメント、フィールド位置を照合してからリンクする。 値渡し・値返しの照合

C に生ポインタ・`ForeignPtr<T>`・`CallbackHandle<Args, Ret>` を借用として渡す呼び出しには、実行時に `ffi` の `Stable` grant が必要である。`reml run --engine aot --capability ffi` はこの grant を起動先へ渡す。`reml build` で作った実行ファイルを直接動かすときは、起動元が `REML_C_BORROW_GRANT=ffi@stable` を設定する。ランタイムはモジュール初期化より前に付与を取り込み、各借用境界で照合する。権限が欠ける場合は `execution.capability.denied` に `required_capability` と `required_stage` を記録し、Stage 不足の場合は `actual_stage` も記録したうえで、C に入る前に後始末を行う。`reml run` が渡す grant は実行要求の `--capability` から決まり、`--env` と環境の継承は他の設定に適用する。 [効果・権限と呼出し境界](#d1-ffi-と-unsafe-ブロック)

`std.interop.c.raw.addr_of` で生成した借用は、登録したブロックの `defer` 実行後に失効する。条件付きの式は、実際に評価された借用だけを登録する。ループがブロックに入り直すたびに、そのブロックで新たに登録した借用を同じ規則で扱う。

同じネイティブ AOT では、`@ownership(result: true, mode: "owned", allocator: "…", destructor: "…", nullable: false)` を付けた `std.interop.c.memory.ForeignPtr<T>` を、所有戻り値として扱う。固定幅整数、浮動小数点、`bool` を `T` に指定できる。所有契約の destructor は C ABI の `void (void *)` で、外部シンボルとしてリンク時に解決する。C 側は、正しく整列し初期化された値への所有アドレスを返す。非 NULL またはアラインメントの条件に反したときは `E7202` で panic する。生きているコピーは一つの所有状態を共有し、最後の所有参照が解放されると destructor が一度だけ実行される。

次は属性の宣言断片である。

`buffer` / `state` を持つextern署名、外部symbol、allocator/destructorの提供を省略しており、この3行だけで結合・実行できる例ではない。

```reml
@ownership(parameter: "buffer", mode: "borrowed", lifetime: "call", mutability: "const")
@ownership(parameter: "state", mode: "transferred", allocator: "lib", destructor: "lib_free", mutability: "mut")
@ownership(result: true, mode: "owned", allocator: "lib", destructor: "lib_free", mutability: "mut", nullable: false)
```

macOS arm64 の LLVM・QBE・Cranelift は、固定幅スカラーを指す非 NULL の `ForeignPtr<T>` を `transferred` 引数として扱う。引数式を評価してから、生ポインタの借用とすべての `ForeignPtr<T>` のレイアウトを検証する。移譲する値は allocator domain、destructor、可変性も照合し、全件が通った時点で移譲を一括で確定する。可変引数への移譲は、所有戻り値の契約に `mutability = "mut"` が必要である。同じ所有値を一回の呼び出しで複数回移譲したり、借用と同時に移譲したりすると拒否する。照合で失敗すると、C の呼び出し前に一時引数を解放し、元の所有状態を保ったまま Reml の `defer` を実行する。

呼び出しを開始した時点で C 側が解放責任を引き受ける。Reml のコピーは移譲済み状態を共有し、最後のコピーを破棄すると管理情報を解放する。移譲後の直接の再利用を backend 側で、残る別名からの借用や再移譲をランタイムで診断する。すでに借用中の値の移譲と所有契約の不一致も、`ffi.wrap.ownership_violation` で診断する。

owned returnでは、allocator domainとdestructor handlerを呼出し前に解決する。

返された値を管理するRAII handleは、clone間で解放状態を共有し、正常終了・error・unwindを含むowner側の全出口で一度だけ解放する。

cloneごとに同じpointerを解放してはならない。

誤ったdestructor、domain不一致、二重解放、移譲後の使用は `ffi.wrap.ownership_violation` で拒否する。

保持するwireは `reml.ffi-ownership/1` であり、extern identity、subject、mode、lifetime、allocator/destructor等を対応付ける。

writerはv1だけを出力する。

旧関数単位文字列 `@ownership("...")` は対象を推測せず、`language.attribute.ownership.legacy_shape` を伴う移行エラーとする。

artifactの旧文字列は `backend.mir.extern.ownership.legacy`、未知versionは `backend.mir.extern.ownership.schema_unsupported` で拒否し、曖昧なdual-writeを行わない（[RDAA-D004](../compile-time/decisions/RDAA-D004-ownership-wire.md)）。

> **FFI の提供範囲。** 構造化した所有権属性では `result: true` を使います。旧 `return` 名の受理を前提にするコードは F128 の対象です。ターゲット別の呼出し規約は、フロントエンドの署名検査に続いて選択したバックエンドで確認します。共通検査と対象別規則の接続は F134 の記録にあります。 実行台帳

<a name="d4-unsafe-ポインタ仕様stdinteropcrawptr"></a>
<a name="unsafe_ptr_spec"></a>
<a name="unsafe-ポインタ仕様stdinteropcrawptr"></a>

## ポインタの操作と境界条件

ここでは、言語上の安全条件を扱う範囲と、公開APIを定める参照先を確認します。分類と操作ごとの詳細は、[原始ポインタ型の分類](../../libraries/std/language-api-context.md#d41-原始ポインタ型の分類)以降で説明します。

この節は、原始ポインタの分類と操作ごとの安全条件を扱います。公開raw APIの提供契約は [std.interop §9](../../libraries/std/interop/reference.md#9-stdinteropcraw)の `std.interop.c.raw` が定めます。

操作ごとの公開名は `std.interop.c.raw` の提供契約で確認してください。

FFI全体の境界・所有権・効果は[FFI と unsafe ブロック](#d1-ffi-と-unsafe-ブロック)、native命令の埋込みは[`effect {native}` の意味と境界](#d2-effect-native-の意味と境界)を参照してください。

<a name="c71-ネイティブエスケープハッチinline-asm--llvm-ir"></a>
<a name="ネイティブエスケープハッチinline-asm--llvm-ir"></a>

## インラインアセンブリと LLVM IR

`asm`と`llvm_ir!`は、`unsafe`境界の内側で使用するnative構文です。macOS arm64のLLVM AOTではどちらも正式対応です。macOS 15.8.3・LLVM 19.1.7で、各例を最適化0・2でビルドして終了値42を確認しました。

| 対象 | 正式対応 | Capability |
| --- | --- | --- |
| macOS arm64・LLVM AOT | `asm`、`llvm_ir!` | それぞれ `native.asm`、`native.llvm_ir`。Stable Stage |

| 条件 | 役割 |
| --- | --- |
| `unsafe`境界 | 危険な操作の範囲を明示する |
| 包含関数の `!{native, unsafe}` | ABI・メモリ境界を跨ぐ処理と `unsafe` 操作の効果を宣言する |
| targetを限定する `@cfg` | 適用するCPU、OSまたはfamilyを限定する |
| Capability許可 | 実際の構文に対応するIDを公開CLIの `--capability` などで明示する |
| 一致する `@unstable` | 実験的な対象で `"asm"` または `"llvm_ir"` を指定する。正式対応の対象では省略できる |

条件の検査順と属性の引数は[属性（Attributes）](../compile-time/attributes.md#b6-属性attributes)、型・命令・レジスタの制約と診断は[`effect {native}` の意味と境界](#d2-effect-native-の意味と境界)に従います。 [条件付きコンパイル](../compile-time/attributes.md#条件付きコンパイル属性-cfg) [不安定機能属性](../compile-time/attributes.md#不安定機能属性-unstable) [nativeの検査](#effect_native_semantics_boundary)

**インラインアセンブリ (`asm`)**

```reml
@cfg(target_os: "macos")
@cfg(target_arch: "aarch64")
fn add_native(a: i64, b: i64) -> i64 !{native, unsafe} =
  unsafe asm(a, b) -> (sum: i64) options(pure) { "add $sum, $a, $b" }
```

`a` と `b` を入力として渡し、`sum` に書いた値が式の値になります。レジスタは処理系が選び、命令文では名前で参照します。書き方と条件は[`asm` 式の契約](#asm-式の契約)にあります。 [macOSで実行できる例](../../tests/conformance/documents/spec/1-1-syntax/native_asm_macos.reml) [実験的なx86-64の宣言例](../../tests/compatibility/documents/1-1-syntax/native_asm.reml)

**LLVM中間表現の直接埋め込み (`llvm_ir!`)**

```reml
@cfg(target_os: "macos")
@cfg(target_arch: "aarch64")
unsafe fn add_native(a: i32, b: i32) -> i32 !{native, unsafe} {
  unsafe {
    llvm_ir!(i32) { "%0 = add nsw i32 $0, $1", inputs(a, b) }
  }
}
```

Remlの`i32`にLLVMの`i32`が対応します。`nsw`付きの加算では、呼び出し側が結果の符号付きオーバーフローを防ぐ必要があります。 [macOSで実行できる例](../../tests/conformance/documents/spec/1-1-syntax/native_llvm_ir_macos.reml) [実験的な宣言例](../../tests/compatibility/documents/1-1-syntax/native_llvm_ir.reml)

```sh
reml build --engine aot --backend llvm --optimization 2 --capability native.asm \
  --keep-artifacts ./asm-build tests/conformance/documents/spec/1-1-syntax/native_asm_macos.reml
./asm-build/program
```

### `asm` 式の契約

構文は[形式文法](../grammar/grammar.md)、利用条件は[対応表](#c71-ネイティブエスケープハッチinline-asm--llvm-ir)を参照してください。

```reml
// システムコール。結果と fd は同じ x0 を使い、x1 は壊れる
let (value, failed) = unsafe asm(fd in x0, bytes in x1, length in x2, 4 in x16)
  -> (value: i64 in x0, failed: u64) clobbers(x1) { "svc #0x80\ncset $failed, cs" }

// 配列の要素から16バイトを読む。v は作業用のレジスタ
let sum = unsafe asm(block: mem xs[i]) -> (sum: i64) scratch(v: simd) {
  """
  ld1 {$v.16b}, $block
  addv ${v:b}, $v.16b
  fmov ${sum:w}, ${v:s}
  """
}
```

**命令文からの参照。** `$名前` は、オペランド、結果、作業用のレジスタのうち、その名前のレジスタ、格納場所、定数を表します。どれでもない名前は、`asm` 式から見えるローカル変数か仮引数を指し、その値を入力として渡します。`${名前:修飾}` はレジスタの表記を選びます。`$$` は `$` 1文字です。`$0` のような番号は使えません。

結果と作業用のレジスタには、`asm` 式から見えるローカル変数や仮引数と同じ名前を付けられません。オペランド、結果、作業用の名前は重複できません。固定レジスタを除き、命令文で使わない名前もエラーです。

**オペランド。**

| 書き方 | 意味 |
| --- | --- |
| `name: 式` | 値を渡す。命令文で書き換えてはならない。固定レジスタの入力を壊す場合は、同じレジスタを `clobbers` に書く |
| `name: var 場所` | 現在の値を渡し、終わったら書き戻す。`var` の変数か、代入できる固定長配列・整数 slice の要素 |
| `name: mem 場所` | 読むための格納場所を渡す。命令文では `[x8]` のような番地の指定になる。変数か、固定長配列・整数 slice の要素。命令文で書き込んではならない |
| `name: var mem 場所` | 読み書きする格納場所を渡す。場所の条件は `var` と同じ |
| `name: const 式` | コンパイル時に決まる整数。10進数で命令文に埋め込む。`#` は付かない |

オペランドの式は左から順に一度ずつ評価し、その後に、命令文に現れた変数を出てくる順に読みます。要素の添字も一度だけ評価し、範囲を検査します。範囲外なら、命令を実行せずに `panic` します。`mem` の範囲検査は、指定した1要素だけを調べます。命令がその先も読み書きするときは、範囲に収まることを作者が確かめます。

タプル要素、レコードのフィールド、二次元配列の要素には書き込めません。書き込めない変数を指定すると `language.binding.immutable_assignment`、レコードのフィールドでは `language.record.immutable_assignment` になります。

**型とレジスタ（AArch64）。**

| 型 | レジスタ | `$name` の展開 | 指定できる修飾 |
| --- | --- | --- | --- |
| `i64`、`u64`、ポインタ | 汎用 | `x0` | `w`、`x` |
| `i32`、`u32` | 汎用 | `w0` | `w`、`x` |
| `i8`、`u8`、`i16`、`u16` | 汎用 | `w0`。入力は型の符号に従って32ビットに広げる | `w`、`x` |
| `f64` | SIMD | `d0` | `b`、`h`、`s`、`d`、`q`、`v` |
| `f32` | SIMD | `s0` | 同上 |
| `simd`（作業用だけ） | SIMD | `v0` | 同上 |

32ビット以下の整数を `x` で参照したとき、上位32ビットの値は決まっていません。狭い整数の結果は、下位の型幅のビットを読みます。タプル、配列、文字列、`bool`、`char` など、表にない型は渡せません。

ポインタは結果と作業用には使えません。入力では参照先の番地になり、`addr_of` で得たポインタも同じです。失効した登録を指すポインタなら、命令の前に `panic` します。参照先の範囲、整列、書込みの可否は呼び出し側で保証します。

**AArch64 以外の対象。** 命令文から `$名前` を参照できません。`in` で固定レジスタを指定し、命令文にはレジスタ名をそのまま書きます。 [x86-64の例](../../tests/compatibility/documents/1-1-syntax/native_asm.reml)

**結果。** 結果が1つなら、式の値はその値です。2つ以上なら、書いた順のタプルです。`->` を省くと `()` です。命令文は、すべての結果に値を書き込まなければなりません。

**レジスタの割り当て。** 結果、`var`、作業用のレジスタは、互いに、またほかのオペランドとも別のレジスタになります。入力どうしは、値が同じなら同じレジスタになることがあります。

`in x0` は固定レジスタを指定します。入力と結果で同じレジスタを指定すると、入力の値が入った状態で始まり、終わったときの値が結果になります。`clobbers` に入力と同じレジスタを指定すると、命令の後でその値は残っていないものとして扱います。それ以外の重複と、`sp` などの予約レジスタは拒否します。

**副作用。** 何も指定しない `asm` は、メモリを読み書きし、条件フラグを変え、外から見える動作をするものとして扱います。使わない結果があっても削除しません。`options` で、作者が次のことを保証します。

| `options` | 作者が保証すること | 効果 |
| --- | --- | --- |
| `pure` | 結果はオペランドだけで決まり、`mem` のほかはメモリに触れず、ほかの動作もしない | 結果を使わなければ削除できる。`nomem` を含む。結果か `var` が必要で、`var mem` とは併用できない |
| `nomem` | `mem` と `var mem` で渡した要素のほかは、メモリを読み書きしない | 前後のメモリの値を使い続けられる |
| `preserves_flags` | 条件フラグを変えない | フラグを壊さないとみなす |
| `alignstack` | — | 命令の前でスタックを対象の境界に揃える |

`clobbers` には、結果にも `var` にも作業用にも書いていないのに壊すレジスタを書きます。命令文は `sp` を変えたり、スタックに積んだりしてはなりません。CPU拡張を要する命令は、対応するCPUとツールチェーンの上で使います。実行時のCPU機能は呼び出し側で保証します。LLVMへ渡した制約、clobber、指定は監査に記録します。

**診断。**

| 入力 | コード |
| --- | --- |
| 見つからない名前 | `native.asm.unknown_name` |
| `$0`、`$` の後ろが名前でない | `native.asm.reference` |
| 命令文で使っていないオペランドや結果 | `native.asm.unused_operand` |
| 名前の重複 | `native.asm.duplicate_name` |
| 結果や作業用の名前が、見えている変数と同じ | `native.asm.result_shadows` |
| 表にない型 | `native.asm.operand_type` |
| `mem` や `var` に渡せない場所 | `native.asm.place` |
| `const` がコンパイル時に決まらない | `native.asm.const_operand` |
| レジスタの種類に合わない修飾 | `native.asm.modifier` |
| 名前付きのラベル（`loop:`）。`1:` と `1b`、`1f` を使う | `native.asm.named_label` |
| 固定レジスタの重複、予約レジスタ | `native.asm.register_conflict`、`native.asm.reserved_register` |
| 知らない `options` | `native.asm.option` |
| 結果も `var` もない `pure`、`var mem` のある `pure` | `native.asm.pure_without_result`、`native.asm.pure_memory_write` |
| AArch64 以外で `$名前` を使う | `native.asm.target_unsupported` |
| 組み立てられない命令。元の行と展開後の命令を示す | `native.asm.instruction` |
| 廃止した `inline_asm(...)` | `native.asm.retired_syntax` |

<a name="d2-effect-native-の意味と境界"></a>
<a name="effect_native_semantics_boundary"></a>
<a name="effect-native-の意味と境界"></a>

### ネイティブ効果と成果物の検証

nativeに関する条件は、ソースの利用、型付きABI契約、LLVMでの検証、成果物の公開の順に確認します。各段階の条件と、その段階で得た証拠の範囲を分けて読みます。

`native` は、ABI/メモリ境界を跨ぐネイティブ操作を監査対象として記録する効果です。`unsafe` を置き換えません。

`@intrinsic` や `std.interop` / `internal` 側の埋め込みAPIを使う関数/モジュールは、`native` 効果注釈を必須とします。`asm` / `llvm_ir!` には、nativeとunsafeの両方の条件を適用します。

ソースの構文例は [ネイティブエスケープハッチ（Inline ASM / LLVM IR）](#c71-ネイティブエスケープハッチinline-asm--llvm-ir)、属性の引数・対象は [属性契約](../compile-time/attributes.md)を参照してください。

属性・効果の検査、型付きMIRの生成、LLVMでの検証、機械語の実行は別の段階です。

**ソースの利用条件。** 各行が対象とする構文に、次の条件を適用します。

`@cfg` で除去した枝の検査範囲は[条件付きコンパイル (`@cfg`) の効果境界と整合性](../compile-time/attributes.md#c1-条件付きコンパイル-cfg-の効果境界と整合性)に従います。

| 条件 | 違反時の診断・扱い |
| --- | --- |
| `!{native}` を宣言する | `native.asm.missing_effect` / `native.llvm_ir.missing_effect` / `native.intrinsic.missing_effect` |
| `asm` / `llvm_ir!` を `@cfg` のtarget条件で限定する。キーは `target_arch` / `target_os` / `target_family` | inline asm / LLVM IRの属性欠落は `native.asm.missing_cfg` / `native.llvm_ir.missing_cfg`。target条件でない場合は `native.target_cfg.invalid`、compile targetとの不一致は `native.target_cfg.unsupported` |
| 実験的な対象では対応する `@unstable("asm")` / `@unstable("llvm_ir")` を指定する | 欠落は `native.asm.unstable_annotation_missing` / `native.llvm_ir.unstable_annotation_missing`。正式対応の対象では省略できる |
| unstableのkindを文字列かつ既知名とし、同kindを重複させない | native側では `native.unstable.annotation_invalid`。source属性の構造診断は1.9にも従う |
| `unsafe`の境界と効果を示す | ブロックの欠落は `native.unsafe_required`、効果の欠落は `effects.contract.mismatch` |
| 実際に使う構文のCapability許可を持つ | `native.asm` / `native.llvm_ir` を実使用から要求する。許可の欠落は `native.capability.denied`、許可のStage不足は `effects.contract.stage_mismatch` |
| 構文を実行できるtargetとバックエンドを選ぶ | Wasmは `target.wasm.asm_unsupported` / `target.wasm.llvm_ir_unsupported`。QBE・Craneliftでは `execution.aot.backend_unsupported`、MIR実行では `execution.mir.native_unsupported` |

> **現行frontendの診断（2026-10-30）。** 選定したnative違反では、warningでもMIRを発行せず非ゼロ終了となりました。未知の kind や文字列以外の引数を使った検証入力には `language.attribute.invalid_arguments` とnative側の診断が併存します。
>
> warningだから実行可能、または一つのcodeが出れば他の条件を省略できるとはしません。
>
> unsafe表記の差はF27/F30、要求targetと検出hostの混在はF36、nativeの各経路はF37で追跡します。 実行台帳のF27・F30・F36・F37

**型付きMIRと出力先。** frontendは、各native operandと結果へ型付きABI契約を付けます。

整数のbit幅・符号、浮動小数点のbit幅、pointer address space、aggregate layoutを、backendがソースの型名から推測せずに使える形で保持します。

| 対象 | 必須条件・失敗時の扱い |
| --- | --- |
| operand / 結果のABI契約 | 欠落は `native.asm.typed_contract_missing` / `native.llvm_ir.typed_contract_missing` として成果物生成前に拒否する |
| `asm` の結果と `var` のwriteback | scalar / pointer / reference / indirect aggregateの方式を保持する。欠落は `native.asm.typed_contract_missing`、ABI型との矛盾は `native.asm.writeback_mismatch`。複数ある場合は、宣言順にLLVM struct要素へ一対一に対応させる |
| 書き戻すときのalignment | compile targetのLLVM data layoutとABI契約から解決し、`store ... align N` へ明示する。解決不能な型/address spaceは `native.asm.alignment_unresolved`。hostの既定値へfallbackしない |

`llvm_ir!` のplaceholder型・結果型はABI契約と一致させます。不一致は `native.llvm_ir.operand_type_mismatch` / `native.llvm_ir.result_type_mismatch` で拒否し、暗黙のwidening・narrowing・bitcastは行いません。

pointerはaddress spaceまで一致させます。

aggregateは `indirect` とされたものだけをopaque pointerとして渡し、target data layoutが未確定のdirect aggregateを推測しません。

`asm` の固定レジスタはtargetごとに別名を正規化します。重複は `native.asm.register_conflict`、stack pointerやplatform予約registerの使用は `native.asm.reserved_register` として成果物生成前に拒否します。

**LLVM IRの範囲とlowering。** `llvm_ir!` は、分岐やループを含まないstraight-lineの算術・bit演算・比較・変換からなる、定義済みsubsetに限ります。

利用できる操作は次のとおりです。演算子ごとのフラグと型の組み合わせはLLVM 19の検証規則に従います。

| 操作 | 命令 |
| --- | --- |
| 整数算術 | `add`、`sub`、`mul`、`udiv`、`sdiv`、`urem`、`srem` |
| ビット演算 | `and`、`or`、`xor`、`shl`、`lshr`、`ashr` |
| 浮動小数点算術 | `fadd`、`fsub`、`fmul`、`fdiv`、`frem` |
| 比較と選択 | `icmp`、`fcmp`、`select` |
| 型変換 | `trunc`、`zext`、`sext`、`fptrunc`、`fpext`、`fptoui`、`fptosi`、`uitofp`、`sitofp`、`ptrtoint`、`inttoptr`、`bitcast`、`addrspacecast` |

整数演算の `nsw` / `nuw`、除算・右シフトの `exact`、`or` の `disjoint` や浮動小数点の `fast` などにはLLVMの意味が適用されます。フラグが要求する値の条件は呼び出し側で保証します。

| 対象外または不正な内容 | 診断 |
| --- | --- |
| module directive | `native.llvm_ir.module_directive_forbidden` |
| global symbol参照 | `native.llvm_ir.symbol_escape_forbidden` |
| control flow | `native.llvm_ir.control_flow_forbidden` |
| 未定義 / 重複SSA | `native.llvm_ir.ssa_undefined` / `native.llvm_ir.ssa_definition_duplicate` |
| 未対応opcode | `native.llvm_ir.opcode_unsupported` |

placeholder置換とSSA renameは、comment / string literalを変更してはなりません。

native expressionは、ソースの1式につき一度だけloweringします。block tail、branch、複数output、optimization levelの違いで複製・欠落させない規則です。

**LLVM検証と成果物の公開。** native embeddingを含む完成moduleは、LLVM 19のparser/verifierをpre-optとpost-optで通し、target objectを生成できた場合だけ成功成果物を公開します。tool不在は `native.llvm.toolchain.missing`、major不一致は `native.llvm.toolchain.version_unsupported`、検証失敗は `native.llvm.verification_failed` で非ゼロ終了します。LLVM の検証に失敗した場合、IR の診断位置から元の native 式を特定できれば、そのソース範囲を診断に付けます。

[実行モード](../../compiler/execution/reference/execution-modes.md)のAOTは、backendの後にobject生成・link・executeを持ちます。

> **IR 出力。** `--emit-llvm` は pre/post の検証後に IR を出力します。object の生成は別の段階です。`--emit-on-error` は調査用の出力を行います。IR 単体の公開条件と AOT の成功条件の適用範囲は F90 に記録しています。 実行台帳

**Capabilityと監査。** descriptorはfrontend/runtimeが共有する契約を参照します。StageはmacOS arm64で `Stable`、その他の対象で `Experimental` とします。効果scopeは `unsafe, security, audit` を含みます。言語row、Capabilityのprimary/auxiliary/runtime scopeの読み分けは[標準ライブラリによる補助タグ](../control/effects.md#b3-標準ライブラリによる補助タグ)とF87に従います。 実行台帳のF87

監査にはconstruct kind、expr ID / source span、target、template hash、constraint / option、compiler version、LLVM required major、optimization levelを記録します。

raw templateやruntime値は、既定では記録しません。

複数targetに対応する場合は、`@cfg` 付き実装とポリフィルを併記し、効果集合の差分で契約を壊さないようにします。次はその配置を示す宣言例です。

`x` はintrinsic用の仮本体であり、popcountの算法をReml本体で実装した例ではありません。fallbackの参照名も、対応targetの定義・選定条件を要します。

```reml
@cfg(target_arch: "aarch64")
@intrinsic("llvm.ctpop.i64")
fn popcount(x: i64) -> i64 !{native} = x

@cfg(not(target_arch: "aarch64"))
fn popcount(x: i64) -> i64 = std.interop.c.raw.ctpop_fallback(x)
```

> **今回の確認範囲。** 元の宣言例、選定inline asm/LLVM IRと条件欠落、型付きoperand/output、branch内の式のMIR個数をfrontendで対照しました。
>
> MIR保存や `@cfg` での除去を、backendの制約検査・機械語・intrinsic算法の確認とはしません。
>
> 型が合わないtemplateやcontrol flowを含む対照もfrontendでは保存されるため、backendでの拒否を別途確認する必要があります。
>
> LLVM toolchain/parser/verifier、object生成、実行、全target・全optimization levelは今回実行していません。

CapabilityのID、Stage、監査要件は[ランタイムの公開契約](../../libraries/std/system/reference.md#30-stdsystemruntime-runtime-bridge)を参照してください。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
