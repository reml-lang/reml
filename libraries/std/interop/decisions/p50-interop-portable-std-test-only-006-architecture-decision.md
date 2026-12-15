# P50 interop portable-std test-only 006 architecture判断

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-11  
状態: C2実装・focused verification完了

## 結論

対象6 APIを一括昇格しない。`require_non_null`、`read_unaligned`、`write`、`write_unaligned`の4 APIは前sliceのopaque handle / generation registry / v2 generic layout carrierを再利用して`custom_llvm`へ昇格する。`span_from_raw_parts`と`span_split_at`の2 APIはstable unsupportedを維持する。

## 採用した境界

- `require_non_null`はhandle identityを変えず、null、未知handle、stale generation、allocation rangeをruntimeで検証してから`Result::Ok<NonNullPtr<T>>`へ包む。結果はnon-owning / Copyであり、scope ownerを増やさない。
- `read_unaligned<T: Copy>`は自然alignment検査だけを省略する。layout schema、Copy witness、range、read permission、initialized prefix、live generation、carrier kindはaligned `read`と同じく事前検証する。
- write 2種は公開契約を`T: Copy`、pointer/valueともCopyへ補正する。これにより検証失敗時にも呼出側の値を失わず、runtimeは全検証成功後だけdestinationへbyte commitしinitialized prefixを更新する。
- aligned `write`は自然alignmentを要求し、`write_unaligned`はalignmentだけを省略する。両方ともrange、write permission、generation、Copy witnessを省略しない。
- scalar carrierとraw handle carrierはv2 layout descriptorのcarrier discriminatorで区別し、型名やLLVM pointer形状から推測しない。
- native registry providerがないWasmは成果物生成前に`target.wasm.native_ffi_unsupported`でfail-closeする。

## Span 2 APIをdeferする理由

仕様上の`Span<T>`はnon-owningであり、Ptrの借用元lifetimeを延長しないため、新しいhidden ownerを付ける判断は採用しない。一方、現行interop declaration catalogにはgeneric `Span<T>`宣言がなく、`FfiArgs` / `FfiValue`が参照する`Span`はparse familyの非generic source span identityと衝突している。この状態でruntime record layoutやsplit loweringを推測すると、公開型identityとfield layoutを誤って固定する。

したがって次の別sliceで、namespace付きinterop span identity、`{ ptr, len }`の正準field layout、non-owning Copy lifecycle、split後も同一generation handleを共有する規則を仕様・declaration・frontend・backendで同時に閉じるまで、2 routeはunsupportedのままにする。これは実装不能ではなく、型identity closureを先行させる明示deferである。

## 実装・検証

- contract: write署名欠落、write unsafe effect、write 2種のCopy制約/ownershipを補正し、4 routeを個別v2 hookへ昇格
- frontend: write 2種のunsafe境界と構造的/where-bound Copy検査を正負例で確認
- backend: 4 builtin kind、generated route解決、generic layout、value spill、aligned flagを確認
- runtime: requireのstale generation、unaligned read、aligned/unaligned write、commit後の値をunit testで確認
- AOT: Reml fixtureがDarwin hostでexit 0、Wasmで成果物公開前fail-close

Span 2 APIはdeferred blockerをexecution evidenceへ残し、`complete`へ数えない。
