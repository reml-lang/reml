# P50 interop-platform portable-std multi-layer-gap 003 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

日付: 2026-09-11

## 決定

`std.interop.ffi`と`std.interop.resource`は、既存の低水準`std.interop.c`とは別の正準高水準facadeとして採用する。2026-09-02 workbenchの`profile-only`注記より、2026-09-03 canonical manifestの`draft-canonical`／`interop-boundary`判断を後発正本として優先する。ここでいうportable-stdは全targetで成功するという意味ではなく、同じ公開契約を全targetで解決し、provider不在targetではstable unavailable診断へ閉じることを意味する。

Darwin/Linux/Windowsのhost providerはtargetごとに監査し、Wasm/WASIはdynamic loaderを提供せずstable unsupportedとする。JITは別証拠ができるまでnot-auditedとする。成功stub、暗黙の静的link代替、未検証symbolのfabricationは禁止する。

## 署名の正規化

草案の`F: ForeignFunction`と`F.Arguments`／`F.Return`は、現行Reml型式とv3 `TypeExpr`がassociated-type projectionを表現しないため、そのまま公開契約へ写さない。意味を失わず、次のreified generic handleへ正規化する。

```reml
type ForeignFunction<Args, Ret>
trait ForeignLayout
type ForeignArena
type ForeignValue<T>
type DynamicLibrary
type LibraryOptions

fn arena(limit: USize) -> Result<ForeignArena, FfiError> !{ffi, unsafe}
fn load(path: Path, options: LibraryOptions) -> Result<DynamicLibrary, FfiError> !{ffi, unsafe}
fn symbol<Args, Ret>(library: DynamicLibrary, name: Text) -> Result<ForeignFunction<Args, Ret>, FfiError> !{ffi, unsafe}
fn call<Args, Ret>(function: ForeignFunction<Args, Ret>, arguments: Args) -> Result<Ret, FfiError> !{ffi, unsafe}
fn marshal<T: ForeignLayout>(value: T, arena: ForeignArena) -> Result<ForeignValue<T>, FfiError> !{ffi, unsafe}
fn unmarshal<T: ForeignLayout>(value: ForeignValue<T>) -> Result<T, FfiError> !{ffi, unsafe}
fn close(library: DynamicLibrary) -> Result<(), FfiError> !{ffi, unsafe}
```

論理引数型には参照記号を埋め込まず、v3 ownershipを正本とする。`symbol`のlibrary、`call`のfunction、`marshal`のvalue、`unmarshal`のforeign valueは`Borrowed`、`marshal`のarenaは`BorrowedMut`である。`load`と`arena`の成功値、`symbol`のfunction、`marshal`のforeign value、`call`／`unmarshal`の成功payloadは`Owned`である。`close`だけがlibraryを`Owned`で消費する。

草案の`LibraryOptions.local()` defaultは、default argumentをv3 signatureが表現できないため暗黙に捨てない。本sliceでは`LibraryOptions`を必須引数として物理化し、closed sumの`LibraryOptions::Local` constructorを型閉包correctionとして追加する。`LibraryOptions.local()`はそのconstructor aliasとしてfrontend metadataに保持する。これにより1引数呼出しの糖衣はfrontend default-argument機構が正式化されるまで導入しない。

## 型閉包

本sliceの物理化には8型と1 constructor correctionを追加する。当初「既存`LibraryOptions`のshape訂正」と見積もったが、C2 manifest統合時に物理・論理候補とも型entry自体が存在しないことを確認したため、owner typeを欠くconstructorだけを作らず型として追加する。

- `std.interop.ffi.ForeignLayout`: marker trait。primitive/record layout witnessをhidden generic layout bundleへ接続する。
- `std.interop.ffi.ForeignArena`: unique mutable owner。limit、使用量、generation、closed状態を保持する。
- `std.interop.ffi.ForeignValue<T>`: typed owned projection。byte range、layout identity、arena ownerの共有leaseを保持する。
- `std.interop.ffi.DynamicLibrary`: unique public lease。loader generationとclose状態を保持する。
- `std.interop.ffi.LibraryOptions`: `Local`を初期variantとするclosed sum configuration value。
- `std.interop.resource.OwnedHandle<T>`: unique owner token。複製不可、move/closeのみ。
- `std.interop.resource.BorrowedHandle<T>`: callback scope generationへ束縛したnon-owning token。
- `std.interop.ffi.LibraryOptions::Local`: local visibility／current process search policyを明示するconstructor correction。`LibraryOptions.local`をaliasとする。

既存`std.interop.c.ForeignFunction`はnon-generic safe-facade carrierなので流用しない。新しいgeneric `ForeignFunction<Args, Ret>`はnamespace-qualified identityを持ち、内部ではlibrary owner lease、symbol、引数／戻りlayout identityを保持する。

## lifecycle

`DynamicLibrary`のpublic leaseをcloseしても、生存中の`ForeignFunction`が保持する内部loader leaseは直ちにunloadしない。ただしclose後のlibrary tokenから新規symbolは解決できない。最後のfunction lease解放後に一度だけunloadする。stale generation、double close、空symbol、signature mismatch、provider unavailableは`FfiError`へfail-closeする。

`ForeignArena`は上限を超えるallocationをcommit前に拒否する。`marshal`はlayout検証、size/alignment計算、limit予約、copyの順で処理し、失敗時に使用量とvalue ownerを増やさない。`ForeignValue<T>`がarena leaseを保持するため、arenaのsource bindingがscopeを出てもvalueは有効である。明示close後は新規marshalを拒否し、既存valueは保持済みlease上のrangeだけをreadできる。

`unmarshal`はtype/layout/generation/range/initialized状態をすべて検証してから`T`を生成する。`T`入力はborrowなので、marshal失敗時もcallerの値を消費しない。非Copy型はlayout witnessがdeep conversionを提供しない限りprovider側で拒否し、bitwise cloneへfallbackしない。

`std.interop.resource.borrow`は論理型を草案どおり維持するが、ownershipはhandle=`Borrowed`、callback=`Borrowed`、result=`Owned`とする。runtimeはcallback開始時にborrow generationを発行し、正常・Err・panicの全終端で必ず失効させる。callbackから`BorrowedHandle<T>`をUへ包んで逃がしても、その後の利用はstale generationとして拒否する。ownerはcallback中close/transfer不可で、reentrant borrowはread-only borrow countとして許可し、exclusive operationと競合させない。

## 実装境界

- contract/frontend: 7型＋constructor correction、8 value signature、ownership/effect、generated routeをauthoring sourceから生成する。
- backend: generic layout bundleをmarshal/unmarshalへ渡し、callback trampolineにはborrow generation cleanupを必ず置く。
- runtime: 既存`FfiLibrary`／`FfiRawFn`／`FfiValue`／`FfiManagedPointer`の意味実装を再利用するが、公開ABIはopaque registry handleと世代検証を介する。
- test: type closure、effect/constraint、limit rollback、close/function lease、stale/double close、borrow escape、callback Err/panic cleanup、Darwin AOT、Wasm stable fail-closeを必須とする。

## 後続sliceとの関係

`std.interop.resource.owned`／`transfer`／`limit`／`is_closed`／`close`は次のresource sliceで同じ`OwnedHandle<T>` registryを使う。本sliceの`borrow`を一時的なraw pointerや独立carrierで実装してはならない。C2は共有registryの最小ownerを先に実装し、後続5 APIが同一generation/state machineへ追加できる形で閉じる。
