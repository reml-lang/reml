# P50 parse test-only 028 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

8 APIは既存custom LLVM routeを維持し、完全署名とaggregate ownershipをauthoring contractへ昇格する。`parse_u64`は先行`parse_i64`と同様に明示radixを必須とし、backendの暗黙10進fallbackを除去する。`peek` / `position`の非消費、`preceded`の左値破棄、回復4面のaction差とprogress境界を正準意味論とする。

## 所有権と失敗境界

- 生成`Parser<T>`はcaller-ownedであり、入力parser、fallback値、context文字列は構築call中borrowされる。生成parserが実行に必要な値を独立snapshotとして保持する。
- `peek`は次のUnicode scalarを`Some(Char)`として返し、EOFは`None` sentinelへ分離する。`position`は現在位置のzero-width `Span`を返し、いずれも入力位置を進めない。
- `preceded`はprefix成功後に右parserを実行し、右値だけを返す。prefix失敗時は右を実行せず、元のconsumed / committed状態を保持する。
- `recover`と`recover_until`はSkip、`recover_with_default`はDefault、`recover_with_context`はContext actionをdiagnostic metadataへ保持する。回復成功はCollect modeだけに限定し、FailFastでは元の失敗を返す。
- 同期parserの空成功、同期点未到達、EOF、resync byte上限、diagnostic上限は無限反復やsilent successへ縮退せず、開始位置を復元してfail-closeする。
- `parse_u64`はradix 2〜36、全入力消費、負号拒否、Reml `Int`範囲を要求し、失敗をowned `StringError` result graphへ閉じる。

## C2出口

success/failure/action/context/progress/lifecycle、contract/frontend/backend/runtime全回帰、8 API同一fixtureのfresh Darwin arm64 LLVM AOT、Wasm fail-close、151 projection一致を実行証拠へ固定する。
