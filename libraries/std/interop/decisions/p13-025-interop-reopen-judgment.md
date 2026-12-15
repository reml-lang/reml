# P13-025 Interop 8型 separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判断

- safe facadeの`FfiValue`は仕様どおり`Span<U8>`の意味aliasとし、現行contractの`Bytes` aliasをE1で修正する。Rust DSLの17-variant `FfiValue`はtyped call carrierであり、公開safe-facade blobとは別境界として扱う。typed carrierをsafe facadeのalias実装と主張せず、公開名の分離が必要ならP50の関数整合で判断する。
- `FfiWrapSpec`は`name: Str`、`null_check: Bool`、`ownership_mode: Option<Ownership>`、`error_map: Option<Str>`の利用者構築可能readonly recordとする。`ownership`はReml予約語なので公開fieldには用いない。Rustの`FfiOwnershipContract`はallocator/destructor、nullability、failure、callbackを含む内部強化契約であり、public recordから既定値を伴って内部`ownership` fieldへ射影する。MIR由来の完全契約は公開fieldへ逆流させない。
- `FfiWrappedFn`は`FfiRawFn`、正規化済みwrap spec、MIR ownership contract graphを保持するoperation-generated opaque shared callable handleとする。cloneはnested ownerをretainし、last dropで一度だけreleaseする。検証失敗・raw call失敗・結果検証失敗の各経路で一時ownerを残さない。
- `LibraryHandle`はsafe facadeにおける`FfiLibrary`のnominal opaque alias、`ForeignFunction`は`FfiRawFn`のnominal opaque aliasとする。同じnative carrierとlifecycle ABIを共有するが、利用者によるraw構築やfield projectionは許可しない。function handleはlibrary ownerを保持し、handle生存中のpremature `dlclose`を禁止する。
- `MutPtr<T>`は非所有・可変raw pointer token、`NonNullPtr<T>`は非所有・null非許容raw pointer tokenとする。いずれもbitwise copyでownerを増減せず、構築、cast、offset、read/write、null昇格は`unsafe` operation ownerだけに許可する。`require_non_null`成功時だけ`Ptr<T>`から`NonNullPtr<T>`を生成し、失敗時は`UnsafeError`としてfail-closedにする。
- 公開`Ownership`は仕様とRust DSLに揃え、`Borrowed`、`Owned`、`Transferred`の3 constructorを持つclosed sumとする。別runtime support crateの`Pinned`を含むenumはbridge監査用の内部型であり、公開`std.interop.c.Ownership`へ混入させない。3 constructorはpost-freeze type correctionとしてE1で追加する。
- `FfiValue`のserialized blobはnested `Span<U8>` owner規約、`FfiWrapSpec`はnested `Str`/`Option` owner規約、shared handle 3型は`inc_ref` / `dec_ref`、raw pointer 2型と`Ownership`はnon-owning scalarとして分類する。
- native dynamic FFIを使う経路はfeature有効なmacOS aarch64 AOTで同一snapshotを実証する。Wasmはnative FFI unsupported、JIT/Linux/Windowsは未監査のまま非昇格とする。未接続raw pointer operationも実証なしにsupportedへ昇格しない。

## findingの解決先

| finding | 解決checkpoint |
|---|---|
| IS01〜IS03・IS07 | E1 仕様・型意味論 |
| IS05〜IS06 | E2 frontend / E3 provider-owner |
| IS04 | E3 provider・owner graph |
| IS08 | E2 frontend / E4 AOT・target |

この判断は8型の公開名、shape、構築権限、alias、owner graph、安全境界を同期する限定reopenである。内部typed carrierやbridge監査型を同名の公開型へ暗黙統合すること、raw pointer operationをunsafe検証なしに昇格すること、未監査targetをsupported化することは許可しない。
