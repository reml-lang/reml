# P50 collections multi-layer-gap 003 first judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判断: **separate reopen approved**。4 APIの正準logical IDは維持し、Setの比較制約とVecの容量失敗契約を現行公開型へ収束してから物理化する。

## 公開signature

- `set.intersection<T: Ord>(left: Set<T>, right: Set<T>) -> Set<T>`
- `set.union<T: Ord>(left: Set<T>, right: Set<T>) -> Set<T>`
- `vec.pop<T>(items: &mut Vec<T>) -> Option<T> effect {mut}`
- `vec.with_capacity<T>(capacity: Int) -> Result<Vec<T>, CollectError> effect {mut, mem}`

Setは安定昇順を正本とするため、候補の`Hash + Eq`ではなく既存Set契約と同じ`Ord`へ統一する。`usize`は公開せず`Int`へ正規化する。未閉鎖の`AllocationError`は推測追加せず、既に公開閉鎖済みの`CollectError`を容量確保失敗にも再利用する。負容量・表現上限は`CapacityOverflow`、実allocation失敗は`OutOfMemory`とする。

## ownerと可変境界

- `intersection`と`union`は入力Setを変更せず、比較順に正規化した独立owned Setを返す。入力ownerを先にdropしても結果は有効でなければならない。
- `pop`はVecをborrow-mutし、空なら`None`、非空なら末尾要素のownerをVec storageから戻り値へ移送する。外側Vec ownerを増減せず、残り要素とcapacityを維持する。
- `with_capacity`は成功時に空のowned VecをResultへ格納する。capacityは公開`Int`から検査後にnative sizeへ変換し、失敗時に部分初期化ownerを残さない。
- 現行`vec.push(Vec<T>, T) -> Vec<T>`互換面はこのsliceでは変更しない。正準`&mut Vec` / `Unit`収束は既存の別P50 slice責務を維持する。

## availabilityとexit条件

portable-stdを維持する。v3 contract、frontend、native route、Setの重複・順序・永続性、Vecの空/非空pop、容量正常/負値/上限/cleanup、G0〜G11が揃うまで4 APIは`multi-layer-gap`のままとする。未実測targetは`not-audited`を維持する。
