# P50 interop-platform portable-std multi-layer-gap 002 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

日付: 2026-09-12

## 決定

`std.interop.resource.close`、`is_closed`、`limit`、`owned`、`transfer`の5 APIを、直前sliceで採用した`OwnedHandle<T>` generation registry上の正準高水準resource facadeとして実装する。別owner表現、raw pointerの無登録返却、成功stubは作らない。

全公開名と型は全targetで解決する。C2の成功provider昇格はDarwin arm64 nativeに限定し、Linux / Windows / JITは証拠ができるまでnot-audited、Wasm / WASIはstable unsupportedとする。

## 型閉包

4つの署名参照型を次のidentityとshapeへ固定する。

- `std.interop.c.memory.ForeignPtr<T>`: 既存仕様4.3のopaque foreign pointer descriptorを正準ownerとする。raw address、layout、release trampolineはruntime ownerが一体で保持し、未宣言`Layout` / `FnPtr`を公開fieldにしない。`std.interop.resource`へ同名型を複製せず、`owned`へ渡すdescriptorは未移譲状態でなければならない。
- `std.interop.resource.ResourceLimit`: 利用者構築可能なreadonly record `{ max_active_borrows: USize, allow_transfer: Bool }`。0は新規borrowを禁止する有効値であり、既に開始済みのborrowを遡及失効させない。
- `std.interop.resource.OwnershipTarget`: 初期版は`NativeHost`だけを持つclosed sum。別process、socket、Wasm componentなどのtargetを文字列でfabricateしてはならない。
- `std.interop.resource.TransferredHandle<T>`: transfer成功後にnative host registryが所有するpayloadとrelease callbackの責任を表すopaque unique token。元の`OwnedHandle<T>`へ戻す暗黙変換は持たない。
- `std.interop.resource.OwnershipTarget::NativeHost`: explicit tag 0の唯一の初期constructor。

後三型とconstructorはpost-freeze correctionとして追加する。`ForeignPtr<T>`は既存の仕様型を物理manifestへ昇格するcorrectionとし、合計4型＋1 constructorを追補する。

## 署名と所有権の正規化

候補署名の`owned`と`transfer`は、失敗時に唯一のownerを失うためそのまま採用しない。失敗payloadへ入力ownerを戻す。

```reml
fn close<T>(handle: OwnedHandle<T>) -> Result<(), FfiError> !{ffi}
fn is_closed<T>(handle: OwnedHandle<T>) -> Bool
fn limit<T>(handle: OwnedHandle<T>, policy: ResourceLimit) -> OwnedHandle<T>
fn owned<T>(raw: ForeignPtr<T>, release: &unsafe (ForeignPtr<T>) -> ())
  -> Result<OwnedHandle<T>, (ForeignPtr<T>, FfiError)> !{unsafe}
fn transfer<T>(handle: OwnedHandle<T>, target: OwnershipTarget)
  -> Result<TransferredHandle<T>, (OwnedHandle<T>, FfiError)> !{ffi}
```

v3 ownership contractでは、`close`のhandleはOwnedで成功・失敗の両方で消費する。`close`失敗後もruntimeがcleanup責任を保持し、active borrowが残る場合は最後のborrow終了後にrelease callbackを一度だけ実行する。`is_closed`はBorrowed、`limit`はhandleをOwnedで受け同じ唯一ownerを返し、policyはBorrowedとする。

`owned`のrawは成功時だけ消費し、release callbackはBorrowedとしてowner registryへretain可能な形で登録する。検証またはowner allocationに失敗した場合は`Err((raw, error))`でraw責任をcallerへ戻し、callbackを実行しない。成功後はcallerがrawを再利用してはならない。

`transfer`のhandleは条件付きconsumeである。成功時は元handleをclosedへ遷移させて`TransferredHandle<T>`へ唯一責任を移し、失敗時は状態を変更せず`Err((handle, error))`で同じownerを返す。targetはBorrowedである。

## 状態機械とlimit

resource ownerは`open`、`transferred`、`closing`、`closed`を区別し、`active_borrows`、`next_generation`、`ResourceLimit`、release callbackのexactly-once flagを保持する。

- `borrow`はopenかつ`active_borrows < max_active_borrows`の場合だけ世代tokenを発行する。0は常にlimit errorとなる。
- `limit`はopen ownerのpolicyをatomicに置換して同じownerを返す。現在値より小さいlimitへ変更しても既存borrowは有効で、新規borrowだけを拒否する。
- `close`はopenからclosing/closedへの一方向遷移である。active borrow中はclosingとなり、最後のborrow終了でcallbackを実行する。
- `transfer`はopen、active borrow 0、`allow_transfer = true`、監査済みtarget providerの全条件を満たす場合だけcommitする。検証とtarget受理を先に行い、commit失敗時は元ownerを返す。
- double close、closed/transferred handleの再利用、stale borrow、limit超過、target unavailableは安定した`FfiError`へfail-closeし、release callbackを重複実行しない。

## release callback ABI

release callbackは`ForeignPtr<T>`一個を受け戻り値なしのunsafe callableである。owner registryはraw descriptorとcallbackを同じowner graphに保持する。正常close、TransferredHandleのlast-drop、scope drop、close中の最後のborrow終了のいずれでも、単一のatomic exactly-once gateを通して一度だけ呼ぶ。callback panicは境界外へunwindさせずstable `FfiError`／監査eventへ変換し、二度目のcallbackを試みない。

## C2必須証拠

- contract/frontend: 4型＋1 constructor、5 valueの完全署名、effect、ownership、qualified identity。
- runtime/backend: 共有registry上のopen/transferred/closing/closed、limit、conditional consume、callback trampoline、全5 generated direct route。
- negative lifecycle: double close、borrow limit 0/1、active borrow中transfer、transfer target拒否後のhandle再利用、owned構築失敗時raw回収、callback exactly-once。
- execution: native C/Rust、Darwin arm64 Reml AOT、Wasm/WASI stable fail-close。Linux / Windows / JITは証拠なしに昇格しない。
