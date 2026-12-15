# P30-011 `std.collections.iter.try_collect` reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判定

`std.collections.iter.try_collect` は深い正準名を維持する direct-public APIであり、source/targetは同じ `IAPI-735633729E34` である。名称移行、互換forwarder、prelude再exportは追加しない。

ただし実装availabilityとgeneric signatureに差があるため separate reopen とする。v3 contractと公開境界台帳は独立した `CollectorError` 型引数を公開するが、現行Rust host implementationは `C: Collector<..., Error = CollectError>` に制限している。またfrontend bindingとRust unit/snapshot testは存在する一方、LLVM routeは `unsupported` であり、RemlからRust implementationへ到達するprovider/loweringはない。

## P30で固定する境界

- physical canonical edge、同一API ID、深い名前空間、`preludeReexport=false`を維持する。
- frontendで4型引数、owned `Iter`、owned `Collector`、owned `Result`、pure effectの契約を保持する。
- Rust host implementationのsuccess、item error、collector error、iterator error短絡意味論を証拠化する。
- host-level Rust試験をLLVM AOTまたはdirect runtimeの実行証拠へ昇格しない。LLVMはunsupported、その他engine/targetはnot-auditedを維持する。
- generic `CollectorError` と固定 `CollectError` の差、およびgeneric provider/lowering追加はP50へ送る。

## reopen条件

- LLVM/MIR/interpreter/Wasm providerを追加する。
- `CollectorError` を一般化するか、公開signatureを `CollectError` に狭める。
- 浅いaliasまたはprelude再exportを追加する。
- owned inputの消費、短絡時drop、collector audit伝播を変更する。
