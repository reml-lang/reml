# P50 collections multi-layer-gap 002 first judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判断: **separate reopen approved**。対象8 APIの正準logical IDは維持し、候補manifestのRust寄りsignatureを正式仕様へ正規化してから物理化する。

## 公開signature

- `list.len<T>(items: List<T>) -> Int`
- `list.remove<T>(items: List<T>, index: Int) -> Result<(T, List<T>), BoundsError>`
- `list.slice<T>(items: List<T>, range: Range<Int>) -> Result<List<T>, BoundsError>`
- `list.to_iter<T>(items: List<T>) -> Iter<T>`
- `map.keys<K: Ord, V>(map: Map<K, V>) -> Iter<K>`
- `map.merge<K: Ord, V>(base: Map<K, V>, delta: Map<K, V>, resolve: (V, V) -> V) -> Map<K, V>`
- `map.remove<K: Ord, V>(map: Map<K, V>, key: K) -> (Option<V>, Map<K, V>)`
- `map.values<K: Ord, V>(map: Map<K, V>) -> Iter<V>`

`usize`は公開せず`Int`へ正規化する。負indexと不正rangeは前スライスで確定したoperation-generated `BoundsError`へ統一する。Mapの比較制約は正式仕様の安定したキー昇順を満たす`Ord`を正本とし、候補の`Hash + Eq`へ分岐しない。merge resolverはキーを追加引数にせず、既存値とdelta値の2引数とする。

## ownerと互換境界

- List操作は既存persistent List ARC nodeを再利用し、`remove`と`slice`は入力を変更しない。結果payloadは入力を先にdropしても独立して有効でなければならない。
- `to_iter`が返すIterはList rootをretainする既存carrierを使う。`list.iter`は削除せず同一経路の互換forwarderとする。
- `list.length`は`list.len`の互換forwarderとして維持し、両者の結果を`Int`で一致させる。
- Map操作は既存`REML_TAG_MAP` persistent carrierへ接続する。`keys`と`values`は同じキー昇順entry traversalを共有し、返却Iterが入力Mapから独立したownerを保持する。
- `merge`はbase/deltaを変更せず、衝突時だけresolverを1回呼ぶ。`remove`は値の有無と独立した新Mapを返す。

## availabilityとexit条件

portable-stdを維持する。v3 contract、frontend、native route、正常・境界失敗・resolver回数・安定順序・persistent ownership、互換forwarder、G0〜G11が揃うまで8 APIは`multi-layer-gap`のままとする。未実測targetは`not-audited`を維持する。
