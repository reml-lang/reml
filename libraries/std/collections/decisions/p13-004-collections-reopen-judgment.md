# P13-004 collections型 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

作成日: 2026-09-05  
対象slice: `P13-004-collections`  
状態: 変更前判断承認済み

## 結論

`Set<T>`と`Table<K,V>`の公開抽象型・arity・主要所有権は既存P05証拠を維持する。ただし`Box<T>`は、仕様・frontendがplain `Box`を正準としているのに判断台帳だけが`std.collections.ref.Box`へ配置し、存在しないRust pathをlayout ownerとしている。実native carrierもtype tag、payload owner、last-dropを持たない。この状態を既存closeとして扱わず、BF01〜BF03を型契約とruntime lifecycleのreopen対象にする。

`Set`の`PersistentSet`表記と、`Table`のRust/native二表現は別公開型を増やさず、SF01/TF01の境界判断で閉じる。`Table.insert`のmutated aliasから`Unit`への変更は既存判断どおりP50の関数sliceに残し、P13-004で先回りしない。

## 変更前監査

| 型 | 仕様・frontend | contract / provider | 判断 |
| --- | --- | --- | --- |
| `Box<T>` | unqualified `Box<T>`、`Box.of`、`Box.unbox`、単項`*`で到達可能 | manifestは`std.collections.ref.Box`、layout ownerは不存在。nativeはtag 0の`uintptr_t`箱でpayloadをretainしない | reopen |
| `Set<T>` | 順序安定な永続集合 | Reml向けstrong/native providerは`REML_TAG_SET` ARC。Rust library内部は`PersistentSet<T>` | 公開identity維持、別表現境界を明記 |
| `Table<K,V>` | 可変・挿入順保持のopaque型 | Reml ABIは`REML_TAG_TABLE` ARC、Rust library内部は`Table<K,V>` | 公開identity維持、provider境界を明記 |

## findingと承認済み判断

### BF01: `Box`の正準配置

仕様、frontend binding、利用例はすべてplain `Box<T>`を使用し、`std.collections.ref.Box`というsource pathは公開されていない。`Box<T>`はrecursive ADTと単項dereferenceで使うprelude-visible owned indirectionとして、正準表示名をunqualified `Box`へ直す。family上の実装ownerはcollectionsに残してよいが、`Ref`の下位型としては表示しない。到達不能だった`std.collections.ref.Box`を互換aliasとして新設しない。

### BF02: Box layout ownerとcarrier

`runtime/src/boxing`は存在せず、実装は`runtime/native/src/std_collections_exports.c`にある。`Box<T>`を`REML_TAG_BOX`付きReml ARC objectへ変更し、erased payload ownerをちょうど一つ保持させる。型tag、payload、last-drop、null/type mismatchのfail-closed検査を公開型のlifecycle証拠へ含める。

### BF03: `Box.of` / `Box.unbox`の所有権

`Box.of`は入力ownerをBoxへ移送し、`Box.unbox`はBoxを消費してpayload ownerを呼出側へ移送する正準契約とする。scalarはbackendがReml valueへbox化してからerased ABIへ渡し、unbox後に期待型へ戻す。managed valueを`uintptr_t`として保存するだけの現行ABIと、Boxを解放してもpayload ownershipを確定できない挙動を完成扱いしない。単項`*`も同じ消費規則へ揃え、消費後再利用を拒否する。

### SF01: `Set`と`PersistentSet`

公開identityは`Set<T>`一つに固定する。仕様中の`PersistentSet<T>`はRust implementation typeまたは説明名であり、独立公開surfaceやalias constructorを追加しない。Reml providerの物理carrierはP05-E01cで閉じた`REML_TAG_SET` ARC、Rust library内のtree representationは公開layoutではない。両者の値同値・順序・永続更新を意味同値性として試験し、layout同一性を主張しない。

### TF01: `Table`のprovider境界

公開identityはopaque `Table<K,V>`一つに固定する。Reml AOT/native境界の`REML_TAG_TABLE` carrierとRust library内部の`collections::mutable::Table`は同じメモリlayoutとはみなさず、挿入順、置換、独立Map変換、last-dropを各providerで確認する。provider間で値を直接castしない。`insert`戻り値の正準`Unit`化はP50へ明示移送したままとする。

## 実装順

1. BF01〜BF03、SF01、TF01をqueueと検証器へ固定する。
2. Boxのauthoring type contract、正準manifest、layout owner、所有権契約を生成元から更新する。
3. `REML_TAG_BOX` carrier、payload移送、destructor、type mismatch拒否をnative runtimeへ実装する。
4. frontend/backendで`Box.of`、`Box.unbox`、単項`*`の消費規則とscalar/managed payload loweringを接続する。
5. `Set`/`Table`はP05証拠を再利用しつつ、Rust内部表現とReml ABIの境界を型証拠へ明記する。
6. frontend正負試験、native unit、Reml AOT、provider×target matrix、live owner 0を記録する。
7. failure/lifecycle assertion付きG0〜G11 closureをPASSさせ、3型を`complete / input-ready`へ同期する。

## 停止条件

- 存在しない`runtime/src/boxing`をownerとして残さない。
- type tag 0のBox、payload非保持、destructorなしをopaqueだから安全とはみなさない。
- `std.collections.ref.Box`を実在する公開source pathのように最終referenceへ表示しない。
- `PersistentSet`を`Set`と別の公開型として二重計上しない。
- Rustの`PersistentSet` / `Table`とReml ABI carrierのlayout同一性を主張しない。
- `Table.insert`の関数署名移行をP13-004へ混入させない。
- macOS/nativeの実測を未実測targetへ外挿しない。

HTMLはCodexアプリ内ブラウザで開いていない。
