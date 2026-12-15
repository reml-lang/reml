# Reml コンパイラ・ソースコード完全解説 V13

## Collectionを「容器」ではなく値の時間軸として読む

collectionの解説は、`List`、`Map`、`Vec`のAPIを並べるだけでは完成しません。同じ要素列でも、旧版を残す永続値、内部を更新する可変値、一件ずつ遅延生成するiterator、最後に具体containerへ確定するcollectorでは、時間と所有権の意味が違います。さらにReml runtimeは、更新や収集で生じた`mem`、`mut`、`rc`、`io`、`audit` effectとStage/capabilityを記録し、schemaやdata qualityへ接続します。

本巻では43個のTier A targetを、値の生成、保持、共有、変異、遅延、確定、差分、検証という順に読みます。入口は`runtime/src/collections`のdata structure、中央は`prelude/iter`と`prelude/collectors`の消費protocol、出口は`data`のschema/change/qualityです。Rust runtimeと同名native C実装はconsumerが違うため、同一の内部表現だとは仮定しません。

```mermaid
flowchart LR
  V["value / sample"] --> P["persistent value"]
  V --> M["mutable owner"]
  V --> I["lazy Iter"]
  I --> A["adapter"]
  A --> C["Collector"]
  C --> P
  C --> M
  P --> D["diff / ChangeSet"]
  V --> S["Schema / quality"]
  S --> D
```

## 1　四つの時間モデルを区別する

### 1.1 persistent updateは旧版を保存する

永続データ構造（persistent data structure）は、`insert`や`push`の後も以前の値を読み続けられる構造です。「diskへ永続化する」という意味ではありません。更新された経路だけ新しいnodeを作り、変わらない部分を共有するstructural sharingによって、全体をdeep copyするより安価にsnapshotを作ります。

```rust
let old = List::from_vec(vec![1, 2]);
let new = old.push_back(3);
// old == [1, 2], new == [1, 2, 3]
```

### 1.2 mutable updateは同一identityの状態を変える

`Cell`、`Ref`、`Table`、`RuntimeVec`は、同じownerまたはhandleから観測される状態を更新します。必要なのは、誰が排他的に変えられるか、参照中の更新をどう防ぐか、順序やcapacityをどう保つかです。永続値の`insert(&self) -> Self`と、可変値の`insert(&mut self) -> Option<V>`は似た名前でも時間モデルが異なります。

### 1.3 iteratorは未来の値を保持する

`Iter<T>`は要素をすべて持ったcontainerではありません。`IterState`とdriverを持ち、`next_step`が呼ばれるたびに次の値、待機、終了、失敗のいずれかへ進みます。`map`や`filter`は即座に全要素を変換せず、新しいdriverへclosureを組み込みます。terminal operationまたはcollectorが初めてpipelineを最後まで駆動します。

### 1.4 collectorは遅延列を具体値へcommitする

collectorは`new`、`push`、`finish`を持つprotocolです。要素ごとの検査・重複・capacity/effectを扱い、終了時に`CollectOutcome<C>`を返します。collection constructorと異なり、iterator errorとcollector error、Stage/capability、audit trailを一つの消費経路で扱います。

### 1.5 walkthrough 1: signatureから時間モデルを判定する

<!-- walkthrough -->
更新APIを見つけたらreceiverとreturnを読みます。`&self -> Self`なら旧値を残すpersistent update、`&mut self -> Option<V>`なら同一ownerのmutation、`self -> Iter<U>`なら遅延pipelineのownership移動、`self -> Result<CollectOutcome<C>, E>`なら消費と確定です。名前だけで`map`や`collect`の eager/lazy を決めません。

### 1.6 値、観測、権限を混ぜない

`List<T>`や`Table<K,V>`はdata value、`EffectSet`や`CollectorAuditTrail`は操作の観測、capability handleは操作を実行するauthorityです。これらを一型へ詰めるとcollection比較が監査時刻に依存し、値のserializationが権限を漏らします。Effectful wrapperや`CollectOutcome`は組にして運ぶが、core valueとの境界を保ちます。

<a id="collections-persistent-arena-list"></a>

## 2　PersistentArenaはnode寿命を束ねる

### 2.1 arenaの二重所有

`PersistentArena<T>`は`Arc<ArenaStorage<T>>`を持ち、storageは`Mutex<Vec<Arc<T>>>`に全nodeを登録します。`alloc`は新しい`Arc<T>`を作り、一つをstorageへ、もう一つを`ArenaPtr<T>`へ渡します。この二重所有により、個別pointerが一時的にdropされてもarenaが生きている間nodeを保持できます。

```mermaid
flowchart TD
  A["PersistentArena"] --> S["Arc<ArenaStorage>"]
  S --> V["Mutex<Vec<Arc<Node>>>"]
  V --> N1["Node 1"]
  V --> N2["Node 2"]
  P1["ArenaPtr"] --> N1
  P2["ArenaPtr clone"] --> N1
```

### 2.2 walkthrough 2: `alloc`の所有権を数える

<!-- walkthrough -->
`alloc(10)`直後、nodeのstrong countには少なくともstorageと返却pointerの二つがあります。pointerをcloneすれば一つ増え、cloneをdropすれば減ります。元pointerをdropしてもstorage参照が残ります。`strong_count`を正確なbusiness metricとして使うのではなく、sharing testの局所証拠として扱います。

### 2.3 arena cloneはnode cloneではない

`PersistentArena::clone`はstorageの`Arc`をcloneするだけで、node vectorやnode payloadを複製しません。複数のList snapshotが同じarenaを持てるのはこのためです。これがstructural sharingの土台になります。一方、arenaへ追加されたnodeは個別snapshotから到達不能になってもstorageが生きる間解放されません。

### 2.4 walkthrough 3: arenaの保持コストを読む

<!-- walkthrough -->
persistent updateを大量に行い古いrootを捨てても、同じarenaが存続する限り過去の経路nodeはstorageに残ります。これは簡易arenaの明示的trade-offです。共有率だけ見てmemory効率を断定せず、allocated node総数とreachable node数、arena lifetimeを分けて測ります。

### 2.5 `ArenaPtr`は生pointerではない

`ArenaPtr<T>`は`Arc<T>`のnewtypeで、`Deref`と`AsRef`により`&T`を提供します。`ptr_id`は`Arc::as_ptr`を`usize`へ変換した観測用identityであり、serialization可能な安定IDでも、解放後に再利用されないgeneration付きhandleでもないです。addressを外部contractへ使いません。

### 2.6 walkthrough 4: `ptr_id`の有効範囲

<!-- walkthrough -->
同時に生きる二つの`ArenaPtr` cloneが同じnodeを指すことの確認には使えます。processを跨ぐ比較、drop後の再利用、異なるallocator/buildの比較には使えません。sharing statsは一回のsnapshot traversal内でID集合を作る用途に限定します。

### 2.7 Mutex poisonの境界

`alloc`はstorage lockに`expect("arena poisoned")`を使います。node payloadをvectorへpushする短いcritical sectionでpanicが起きる可能性は小さいが、poison時はrecoverable errorではなくpanicになります。V12のABI panic sanitizer内から呼ばれる場合と、pure Rust APIから呼ばれる場合で外部挙動が異なります。

### 2.8 walkthrough 5: poison policyを過大評価しない

<!-- walkthrough -->
`Mutex`を使っているからarenaが全failureを安全に返すとは言えません。lock acquisitionの`expect`を探し、panicがどのboundaryで捕捉されるかを確認します。productionでpoison recoveryが必要なら、node vectorのinvariantを再検証してからinnerを使う設計が要ります。

## 3　Listをfinger-tree風の共有nodeとして読む

### 3.1 Listの三field

`List<T>`はarena、optional root、cached lengthを持ちます。空Listはroot `None`、length zeroです。non-emptyならrootがleafまたはbranchを指し、leafが要素を所有します。cached lengthは`len()`をO(1)にするが、rootの実要素数と常に一致する必要があります。

### 3.2 balanced build

`from_vec`は新arenaを作り、`build_balanced`で入力をnode木へ変えます。名前に「finger tree風」とあるが、古典的なdigit/middleを持つ完全なfinger treeだと推測せず、実際の`FingerTreeNode::{Leaf,Branch}`と構築規則を読みます。初期構築はbalanced tree、後続pushはrootにbranchを足す単純経路です。

```mermaid
flowchart TD
  R["Branch len=4"] --> L["Branch len=2"]
  R --> Q["Branch len=2"]
  L --> A["Leaf 1"]
  L --> B["Leaf 2"]
  Q --> C["Leaf 3"]
  Q --> D["Leaf 4"]
```

### 3.3 walkthrough 6: `from_vec`の順序を確認する

<!-- walkthrough -->
入力`[1,2,3,4,5]`を左右へ分割する位置、branch traversalが左→右であること、`to_vec`が元順を復元することを追います。balanced buildのshapeが変わっても順序contractは変えません。emptyとsingletonも別に試します。

### 3.4 push_frontは既存rootを右に共有する

non-empty Listへ`push_front(value)`すると新leafを作り、新branchのleftにleaf、rightに既存root cloneを置きます。既存nodeは一つも書き換えません。新Listのarena/root/lenだけが新しく、旧Listは同じrootを保持します。

### 3.5 push_backは既存rootを左に共有する

`push_back`は新branchのleftに既存root、rightに新leafを置きます。繰り返し末尾追加するとrootが片側へ深くなりうるため、初期balanced buildと同じ平衡性が常に維持されるとは限りません。API名からamortized finger-tree性能を自動的に主張しません。

### 3.6 walkthrough 7: snapshot sharingをpointerで示す

<!-- walkthrough -->
old rootの`ptr_id`を記録し、push後のnew root childがそれと一致することをinternal testまたはsharing statsで確認します。old `to_vec`が変わらずnewだけ要素を持つことも同時にassertします。値の等価性とnode再利用の双方が必要です。

### 3.7 concatとarena境界

二つのListは異なるarenaを持つ可能性があります。concatが両rootを単純に同じarenaのbranchへ置けるのは、`ArenaPtr`自身がnodeの`Arc`を保持するからです。ただし新Listのarena storageが相手arenaの全nodeを登録するわけではありません。rootからのArc chainが相手node寿命を維持します。

### 3.8 walkthrough 8: concat後に入力Listをdropする

<!-- walkthrough -->
異なるarenaから作ったleft/rightをconcatし、両入力をdropしてもmerged traversalが成功することを確認します。merged rootからchild `ArenaPtr`がnodeを所有するためです。storageだけに寿命を依存しているという説明ではこの事実を説明できません。

### 3.9 iteratorはstackでin-order traversalする

`ListIter<T>`はrootからbranchを展開するためのstackを持ち、leafで`T: Clone`を返します。List自体をcloneしてもnodeは共有されるが、iteratorがyieldする要素はcloneされます。つまりnode sharingとelement extraction costは別です。

### 3.10 walkthrough 9: `T: Clone`が現れる場所

<!-- walkthrough -->
`len`やroot cloneには`T: Clone`が不要だが、`to_vec`、`map`、`fold`、`ListIter::next`には必要になります。API全体へ不要なClone boundを広げず、値を外へ複製するoperationだけに置かれているか確認します。

### 3.11 cached length invariant

branch nodeも部分長を持ち、List rootとは別に構造情報を保持します。`push`やconcatで`self.len + other.len`がoverflowしうるか、branch constructorのlengthと一致するかを見ます。通常sizeで問題なくても、unchecked additionは理論上の境界です。

### 3.12 walkthrough 10: lengthとtraversal countを照合する

<!-- walkthrough -->
empty、balanced、push front/backの連鎖、concatを作り、`len()`と`iter().count()`を比較します。構造共有後も旧/new双方で行います。node metadata bugは値順が正しくてもlenだけ壊すため、別assertionが要ります。

### 3.13 mapは新arena・新payloadを作る

`List::map`は各要素へclosureを適用し、新しい`List<U>`を構築します。型が変わりうるため既存leafを共有できません。`fold`はiterator順にaccumulatorを更新します。persistentであることは全operationがnode共有することではなく、旧値を壊さないことを意味します。

### 3.14 sharing statsの読み方

`ListSharingStats`はnode ID、payload size等からshared/uniqueと推定率を計算します。reuse ratioが高くてもarenaに到達不能nodeが残る可能性、element payload clone cost、tree depthは別です。metricを一つの性能結論へ縮約しません。

### 3.15 walkthrough 11: pushとmapのsharingを比較する

<!-- walkthrough -->
同じListにpushしたsnapshotとidentity mapしたListを比較します。pushは旧root subtreeを共有できるが、mapは値が同じでも新nodeになる可能性が高いです。value equalityとpointer sharingを区別する教材になります。

<a id="collections-persistent-map-set-audit"></a>

## 4　PersistentMapとSetをLLRBとして読む

### 4.1 LLRBとは何か

left-leaning red-black tree（LLRB）は2-3 treeを二分木で表すbalanced search treeです。赤linkを左へ傾け、連続する左赤や両子赤を回転・色反転で正規化します。search orderは`K: Ord`、balanceは色と部分tree sizeで保ちます。

### 4.2 Mapのrootとarena

`PersistentMap<K,V>`はListと同様にarenaとrootを持ちます。nodeのentryは`Arc<Entry<K,V>>`で、左右childは`ArenaPtr<Node<K,V>>`、colorとsizeを持ちます。更新経路のnodeを再構築し、触らないchild/entryをcloneして共有します。

```mermaid
flowchart TD
  B["Black 20"] --> R["Red 10"]
  B --> C["Black 30"]
  R --> A["Black 5"]
  R --> D["Black 15"]
```

### 4.3 walkthrough 12: searchは更新しない

<!-- walkthrough -->
`get`はkey比較でleft/rightへ降り、`&V`を返します。nodeやeffectを変更しません。`contains_key`が`get`を再利用するか、別walkを持つかを確認します。lookupにClone boundがないこともpersistent data structureの読み取り効率を示します。

### 4.4 insert_nodeは経路copyを行う

keyがLessならleft subtreeへ再帰し、戻り値の新leftと旧right/entry/colorで新nodeを作ります。Greaterなら対称です。Equalなら新entryを作り、左右child/colorを共有してsizeを維持します。最後に`fix_up`が局所balanceを回復します。

### 4.5 walkthrough 13: key置換とlenを分ける

<!-- walkthrough -->
既存keyへ新valueをinsertすると`inserted=false`でMap lenは増えません。root/path/entryは新しくなりうるが、他subtreeは共有されます。`FromIterator`でduplicate keyを渡したときlast-write-winsになるのはこのbranchの結果です。

### 4.6 fix_upの三規則

右が赤で左が赤でなければleft rotation、左と左左が赤ならright rotation、左右が赤ならcolor flipを行います。順序が重要です。各helperは既存nodeを書き換えず、arenaへ新nodeをallocします。

```mermaid
flowchart LR
  A["right red"] --> L["rotate_left"]
  L --> B["left-left red?"]
  B -->|yes| R["rotate_right"]
  B -->|no| C["both children red?"]
  R --> C
  C -->|yes| F["flip_colors"]
  C -->|no| Z["fixed node"]
  F --> Z
```

### 4.7 walkthrough 14: ascending insertで高さを観測する

<!-- walkthrough -->
1から連続keyをinsertし、in-order keysがsorted、lenが正しく、rootがblack、red-right/連続redがないことをinternal invariant testで確認します。単に`get`が成功するだけではbalance bugを検出できません。heightも対数範囲の補助証拠になります。

### 4.8 size metadata

node sizeは`1 + left.size + right.size`で計算されます。rotationやcolor flipでentry/childを組み替えた後も再計算しなければなりません。Mapの`len`はroot sizeから得られるため、metadata誤りはAPIへ直接現れます。

### 4.9 walkthrough 15: rotation後のsize

<!-- walkthrough -->
三nodeでrotationが必ず起きるinsert順を作り、root/child sizeとkeys countを比較します。色だけ直ってもsizeが旧値なら`len`が壊れます。old snapshotのsizeも変わらないことを見ます。

### 4.10 keysとiteration order

BSTのin-order traversalによりkeysは`Ord`順になります。Mapはinsertion orderを保持しません。後述のTableは挿入順を別queueで保持するため、両者を変換すると順序の意味が変わります。`BTreeMap`への変換もsorted semanticsです。

### 4.11 merge_withのconflict resolver

`merge_with`はbaseとdeltaを結合し、同じkeyではresolverが旧値と新値から結果を決めます。resolver call順とclone cost、返した値のownershipを見ます。`merge_with_change_set`は値結果だけでなく差分の監査情報も返します。

### 4.12 walkthrough 16: resolverの引数順

<!-- walkthrough -->
base `k=old`、delta `k=new`に非対称resolverを渡し、どちらが第一引数かを固定します。commutative加算だけのtestでは逆転を検出できません。change setのprevious/currentも同じ方向に揃えます。

### 4.13 Map diffの三分類

`map_diff_to_changes`はold/new key集合を比較し、added、removed、updatedを`ChangeItem`へ変換します。値比較には`PartialEq`、JSON化等には必要なboundが加わります。sorted key traversalなら監査出力順も決定的になります。

### 4.14 walkthrough 17: unchangedを数えない

<!-- walkthrough -->
old `{a:1,b:2}`、new `{b:2,c:3}`ではremoved a、added cだけでtotal 2になります。同値bをupdatedへ入れません。valueだけ変えたfixtureではupdated一件とprevious/currentを確認します。

### 4.15 ChangeSetのdomain差

collections audit bridgeにも`ChangeSet`があり、data layerにも`data::change_set::ChangeSet`があります。同名でもitem表現、kind、summary、serializationが異なります。V12 config bridgeが変換する理由はこのdomain差にあります。import aliasや完全修飾名で混同を避けます。

### 4.16 walkthrough 18: JSON round-trip

<!-- walkthrough -->
collections `ChangeSet::to_value`→`from_value`を往復し、kind、items、summaryが保存されるかを見ます。未知kind、欠落field、不正itemは`AuditBridgeError`にします。JSON parse成功とdomain validation成功を分けます。

### 4.17 PersistentSetはMapの影ではない

SetもLLRB nodeを持つがvalueではなく要素をkeyとして管理します。`insert`は新Setを返し、`diff`はselfにありotherにない要素、`partition`はpredicateで二Setへ分けます。Mapのkey viewだけで実装されていると仮定せず、固有APIとsharingを読みます。

### 4.18 walkthrough 19: set diffの方向

<!-- walkthrough -->
`left.diff(right)`がleft-onlyかright-onlyかを具体集合で固定します。名前だけでは方向が曖昧です。audit change setではold→newのadded/removed方向と対応させます。

### 4.19 partitionは二つの新rootを作る

predicateを各要素へ適用してtrue/false側へinsertします。元Setは変わらないが、実装によっては元nodeを直接共有せず再構築します。persistentという語を「常に最大共有」と同一視しません。

### 4.20 walkthrough 20: predicate call count

<!-- walkthrough -->
N要素Setのpartitionでpredicateが各要素ちょうど一回呼ばれることをcounterで確認します。出力のunionが元集合、intersectionが空であることも見ます。effectful predicateを許すAPIなら呼出し順もcontract候補になります。

<a id="collections-mutable-cell-ref"></a>

## 5　CellとRefは異なるmutation契約を持つ

### 5.1 CellはCopy値のinterior mutation

`Cell<T: Copy>`は`UnsafeCell<T>`を包み、shared reference `&self`から`get`/`set`/`replace`を行います。`T: Copy`により`get`はborrowを外へ出さず値を複製できます。長寿命の`&T`を返さないことがalias safetyの要点です。

```rust
pub fn get(&self) -> T { unsafe { *self.value.get() } }
pub fn set(&self, value: T) { unsafe { *self.value.get() = value } }
```

### 5.2 walkthrough 21: `get`がreferenceを返さない理由

<!-- walkthrough -->
もし`&T`を返した後に同じ`&Cell<T>`から`set`できれば、immutable referenceが生きたまま値を書き換えるalias violationになります。Copy valueを返すことで参照寿命を切ります。非Copy objectには`Ref`等のguardが必要です。

### 5.3 `Send`を維持し`Sync`を外す条件

初版baselineの`Cell`は`T: Copy + Send + Sync`のときunsafeに`Sync`を実装していたということです。しかし`UnsafeCell`を複数threadから同期なしに書き換えるdata raceは、内側の`T: Sync`だけでは防げないです。SCC2-ED2ではこのimplを削除し、所有権ごとのthread移送を表す`Send`だけを維持したということです。現行の型契約は`Cell<u64>: Send + !Sync`です。

### 5.4 walkthrough 22: unsafe implを局所契約として監査する

<!-- walkthrough -->
`set`がlock/atomicを使わないことから、共有参照によるthread間accessを許可できないと導きます。修正前の`Sync`反例と修正後の`assert_not_impl_any!(Cell<u64>: Sync)`を並べると、unsafe implの削除がcompile-time contract変更だと分かります。単一threadの`get/set/replace`はpositive regressionで別に確認します。

### 5.5 EffectfulCell

wrapperはcore Cellと`EffectSet`を持ち、new/get/set/replaceで`mut`や`cell` markerを記録します。effectは値の中身ではなく操作履歴です。`into_parts`はcoreとeffectを分離して後段へ渡します。

### 5.6 walkthrough 23: readとwriteのeffect差

<!-- walkthrough -->
new→get→set→replaceの各後でlabelsを採取します。getがmutation markerを増やさず、set/replaceが増やすかを見ます。constructorがallocation/cell effectを記録するかはsourceを確認し、期待を名前だけから作りません。

### 5.7 RefはArc<RwLock<T>>

`Ref<T>`は`Arc<RefInner<T>>`をcloneし、innerは`RwLock<T>`を持ちます。`borrow`はread guard、`borrow_mut`はwrite guardをnewtypeへ包み、guard lifetime中にlockを保持します。値をcloneせず参照を返せる代わりに、競合とpoisonをtyped errorにします。

```mermaid
stateDiagram-v2
  [*] --> Unlocked
  Unlocked --> Readers: borrow
  Readers --> Readers: borrow
  Readers --> Unlocked: guards drop
  Unlocked --> Writer: borrow_mut
  Writer --> Unlocked: guard drop
  Readers --> Conflict: try_borrow_mut
  Writer --> Conflict: borrow/borrow_mut
```

### 5.8 walkthrough 24: guardがlockを所有する

<!-- walkthrough -->
`RefGuard<'a,T>`のfieldが`RwLockReadGuard<'a,T>`、`RefMutGuard`がwrite guardを保持し、`Deref/DerefMut`だけを公開することを確認します。borrow function終了時ではなくguard drop時にunlockされます。guardを返すAPIのlifetimeがこれをcompile時に表します。

### 5.9 PoisonedとBorrowConflict

panic中にwrite lockが保持されていた場合、後のlock acquisitionはpoison errorになります。`borrow`/`borrow_mut`はこれを`BorrowError::Poisoned`へ変換します。`try_borrow_mut`で既存reader/writerがいる通常競合は`Ok(None)`、single-owner回収失敗は`BorrowConflict`等、復旧意味を分けます。

### 5.10 walkthrough 25: 競合をfailureとabsenceへ分ける

<!-- walkthrough -->
read guardを保持した状態で`try_borrow_mut`を呼び`Ok(None)`、blocking/regular write borrowの契約ではerrorまたは待機のどちらかを確認します。poison fixtureは別threadでwrite guard中panicを起こします。通常競合と破損疑いを同じmessageへ潰しません。

### 5.11 strong_countとinto_inner

`strong_count`は共有owner数を観測します。`into_inner`でTを取り出すにはArcのsingle ownerであることとlock stateが条件になります。cloneが残る場合、値をmove outできません。これはreference countとborrow stateの二軸です。

### 5.12 walkthrough 26: clone drop後の回収

<!-- walkthrough -->
Refをcloneし、元から`into_inner`を試してconflictを確認します。cloneをdropして再構成したownerから回収できるかを見ます。guardが残る場合も別に試します。strong countだけでactive borrowを説明しません。

### 5.13 EffectfulRefとcapability cache

`EffectfulRef::try_new`はcollections.ref capability/Stage/effectを検証し、必要な状態をwrapperへ持ちます。調査packetではOnceCell cacheが言及されます。cacheは毎操作のregistry costを減らすが、policy reload/revocation semanticsとの関係を考える必要があります。

### 5.14 walkthrough 27: capability deniedをborrow errorと区別する

<!-- walkthrough -->
construction時のcapability拒否、operation時のpoison、runtime borrow conflictを別variant/diagnostic codeで確認します。利用者の修正はpolicy、panic原因、borrow lifetimeで異なります。effect labelsも拒否前に成功操作として記録しません。

### 5.15 Dropでrc effectを閉じる

EffectfulRefはclone時にreference count operationを記録し、Dropでreleaseを反映しうります。drop時に外部sinkへ失敗可能操作を行う設計は危険なので、局所effect stateの更新とproduction observationを区別します。cloneしたwrapper間でeffect setを共有するかsnapshotするかも読みます。

### 5.16 walkthrough 28: cloneのeffect visibility

<!-- walkthrough -->
元wrapperをcloneし、それぞれのlabelsとstrong_countを比較します。rc_opsがどちらへ記録されるか、drop後に外から観測可能かを確認します。値ownershipとeffect ownershipが同じ共有単位とは限りません。

<a id="collections-mutable-table-vec"></a>

## 6　Tableはstorageと順序を二重管理する

### 6.1 Tableの目的

Tableはkey lookupと挿入順iterationを両立するmutable collectionです。storage mapだけではhash iteration順がcontractにならず、order queueだけではlookupが線形になります。`TableInner`は固定seedのmapと`VecDeque<(EntryId,K)>`を組み合わせます。

### 6.2 EntryIdが更新と再挿入を区別する

keyだけをorder queueへ置くとremove後に同じkeyを再insertした際、古いqueue entryと新しいstorageを混同します。EntryIdを組にし、iteratorがstorage側のcurrent IDと一致するentryだけをyieldすることでstale order recordを飛ばせます。

```mermaid
flowchart LR
  O["order queue"] --> E1["(id1, a)"]
  O --> E2["(id2, b)"]
  O --> E3["(id3, a) stale"]
  S["storage"] --> A["a -> id4/value"]
  S --> B["b -> id2/value"]
  E2 --> B
  E1 -. id mismatch .-> A
  E3 -. id mismatch .-> A
```

### 6.3 walkthrough 29: updateは順序を維持する

<!-- walkthrough -->
a,bをinsertし、aのvalueだけ更新します。iterationはa,bのまま、insert戻り値は旧aであることを見ます。更新で新order entryを足す実装ならduplicate yieldしない仕組みを確認します。

### 6.4 walkthrough 30: remove/reinsertは末尾へ移る

<!-- walkthrough -->
a,bをinsert、aをremove、aを再insertします。期待順がb,aならEntryId/queue設計と整合します。古いa recordがiteratorでskipされることを確認します。仕様が別ならsourceとtestを正本にします。

### 6.5 iteratorは二索引の整合を検査する

`TableIter`はqueueを進め、各(id,key)についてstorageを引き、ID一致時だけ`(&K,&V)`を返します。stale recordは内部cleanupなしにskipできるが、remove/reinsertを繰り返すとqueueにstaleが蓄積しうります。`clear`やcompactionの扱いを見ます。

### 6.6 walkthrough 31: lenとqueue長を混同しない

<!-- walkthrough -->
public `len()`はlive storage entry数であり、order queueの物理長ではありません。remove/reinsert後にqueueが長くてもlenとiteration countはlive件数に一致する必要があります。memory profilingでは両方を測ります。

### 6.7 to_mapは順序contractを変える

`to_map`は`BTreeMap<K,V>`へcloneしてkey順にします。Tableの挿入順は失われます。API名が「同じ内容」を意味してもiteration orderは変わります。collector first-gateの`table_to_map`もこの意味境界を持ちます。

### 6.8 walkthrough 32: order-changing conversion

<!-- walkthrough -->
key 3,1,2の順にTableへinsertし、Table iteration `[3,1,2]`とBTreeMap keys `[1,2,3]`を比較します。値集合の等価性と順序の非等価性を別assertionにします。

### 6.9 EffectfulTable

wrapperはmutationで`mut`、`to_map`のclone/配置で概算`mem`、CSV loadで`io`/blockingとcapabilityを記録します。core Tableのordering semanticsと観測を分離し、effectがcontainer equalityに混ざりません。

### 6.10 CSV loadの実装範囲

`load_csv`は空行を無視し、各行を最初のcommaで分割してString key/value Tableを作ります。RFC 4180のquote/escape/multiline parserを保証するとは限りません。I/O errorとrow format error、duplicate key policyをsourceから確認します。

### 6.11 walkthrough 33: 最初のcommaだけで分割する

<!-- walkthrough -->
`a,b,c`がkey `a`、value `b,c`になるか、過剰column errorになるかを実装で固定します。blank line、commaなし、duplicate keyも別fixtureにします。「CSV」と呼ばれることからquoted field対応を推測しません。

### 6.12 RuntimeVecはRust Vecのruntime facade

`RuntimeVec<T>`は内部`Vec<T>`を持ち、new/with_capacity/try_reserve/push/pop/reserve/shrink/slice/iter/List変換を提供します。persistent Listと違い、pushは同一bufferを可能な限り再利用し、capacity不足時に再allocationします。

```mermaid
stateDiagram-v2
  [*] --> Empty
  Empty --> Reserved: with_capacity/reserve
  Empty --> Used: push
  Reserved --> Used: push
  Used --> Used: push within capacity
  Used --> Grown: push/reserve realloc
  Grown --> Shrunk: shrink_to_fit
  Used --> Empty: pop/clear相当
```

### 6.13 walkthrough 34: lenとcapacity

<!-- walkthrough -->
with_capacity(8)直後はlen 0、capacityは少なくとも8です。3件push後もcapacityが変わらないこと、reserveはadditional semanticsであること、shrink後capacity>=lenを確認します。allocatorがexact capacityを保証するとは限りません。

### 6.14 try_reserveとreserve

`try_reserve`はallocation failure/capacity overflowを`TryReserveError`へ返せます。`reserve`は標準Vecと同様にpanic/abortの可能性を持つ便利APIです。外部入力由来の巨大capacityではfallible APIを選びます。

### 6.15 walkthrough 35: capacity overflowを実allocationせず試す

<!-- walkthrough -->
`usize::MAX`付近のadditionalを使い、overflowを`TryReserveError`へ変換します。実際に巨大memoryを確保しようとしません。error kindとrequested amountがdiagnosticへ残るかを見ます。

### 6.16 collect_from

iteratorからRuntimeVecを作るとき、size hintからcapacityを予約し、各itemをpushし、collector errorを返す経路があります。標準`FromIterator`がinfallible facadeを提供しても、Reml collectorはallocation/iterator/Stage/audit failureをtypedに扱います。

### 6.17 walkthrough 36: misleading size_hint

<!-- walkthrough -->
下限0・上限巨大、または下限が実件数より小さいcustom iteratorを渡します。correctnessはhintに依存せず、予約量だけが変わるべきです。巨大上限を無条件予約しない防護を確認します。

### 6.18 VecからListへの時間モデル変換

`to_list`はmutable contiguous bufferからpersistent treeへ値を移すまたはcloneします。`RuntimeVec::to_list(self)`はownerを消費できる一方、`EffectfulVec::to_list(&mut self)`には型bound/観測上の理由があります。signatureを実sourceで区別します。

### 6.19 walkthrough 37: transfer effect

<!-- walkthrough -->
EffectfulVecをListへ変換した後、transfer/mem effectがどう記録され、元Vecが空になるか、値がcloneされるかを確認します。API名からzero-copyを推測しません。List node allocationは少なくとも別representationを必要とします。

### 6.20 EffectfulVecのmemory accounting

with_capacity/reserve/shrinkではreservation/bytes、push/popではmutation、into/transferではtransferを記録します。capacityと`size_of::<T>()`の積はoverflow/saturating policyを確認します。zero-sized typeではlogical件数とallocated bytesが異なります。

### 6.21 walkthrough 38: zero-sized type

<!-- walkthrough -->
`RuntimeVec<()>`へ多数pushし、lenは増えるがmemory bytesを件数そのものとして数えないことを確認します。capacity表現は標準VecのZST特例を持ちます。effect metricは論理操作回数とallocation量を分けます。

<a id="prelude-iterator-state-generator-adapter"></a>

## 7　Iterを共有state machineとして読む

### 7.1 `Iter<T>`は`Arc<IterCore<T>>`

`Iter`をcloneすると、要素列を最初から再生する新iteratorは作られません。同じ`Arc<IterCore<T>>`を共有します。coreの`Mutex<IterState<T>>`に進行位置があるため、一方のcloneが`next`すれば他方から見える位置も進みます。cloneはcursor cloneではなくconsumer handle cloneです。

```mermaid
flowchart TD
  I1["Iter clone A"] --> C["Arc<IterCore>"]
  I2["Iter clone B"] --> C
  C --> M["Mutex<IterState>"]
  M --> S["source + stage + effects + driver"]
```

### 7.2 walkthrough 39: cloneが同じcursorを消費する

<!-- walkthrough -->
`Iter::from_list([1,2,3])`をcloneし、Aからnext、Bからnext、Aからnextを呼びます。結果が1,2,3なら共有cursorです。両方が1から始まると期待してはいけません。この性質は並行consumer、retry、collector再利用へ影響します。

### 7.3 Mutexが守るもの

lockはdriver、effect set、source/profile snapshotの整合を守ります。一回の`next_step`中は別consumerが同じdriverを進めません。driver closureが長時間blockすると、snapshot/effect_labelsもlock待ちになります。thread-safe handleであることとnon-blockingであることは別です。

### 7.4 walkthrough 40: driver closureから同じIterを再入しない

<!-- walkthrough -->
driverが自身と同じcoreの`effect_labels`や`next_step`を呼ぶ経路があればnon-reentrant Mutexでdeadlockします。adapterは上流Iterと下流Iterが別coreなので、下流lock中に上流lockを取る構造になります。pipeline間のlock順がcycleを作らないか読みます。

### 7.5 IterStateの四field

`source`は由来と表示label、`stage_profile`は要求/実Stageとcapability、`effects`は現在までの観測、`driver`は次stepのmechanismです。sourceはdriverそのものではありません。adapter sourceはlabel/stage/markerを持ち、実上流はdriver closureが所有します。

### 7.6 walkthrough 41: source labelと実data owner

<!-- walkthrough -->
map(filter(from_list))の各`stage_snapshot` source labelを確認します。表示用labelは診断に有用だが、全pipeline provenanceを自動保持するとは限りません。上流chainが必要ならmetadataに明示的なplan/parentを持つ設計が要ります。

### 7.7 IterSourceとIterDriver

`IterSource::{Seed,Adapter,Empty}`は分類、`IterDriver`はvector/stepper/empty等の実駆動を担います。Seedはdriverを一度`take_driver`し、空driverへ置換してIterStateへ移します。これにより同じseedからdriverを二重消費しません。

### 7.8 walkthrough 42: seedのmoveを追う

<!-- walkthrough -->
`build_iter`→`IterSeed::new`→`Iter::from_seed`→`take_driver`→`IterState::with_driver`を追います。label/stage/effectsはsnapshotまたはclone、driver closureはmoveで一箇所へ移ります。所有権の移動を理解すれば、生成closureがどこまで生きるか説明できます。

### 7.9 IterStepの四状態

`Ready(T)`は値、`Pending`は再試行、`Finished`は正常終端、`Error(IterError)`はiterator mechanism失敗です。`Option<T>`だけではPending/Finished、Finished/Errorを区別できないため、coreは四値を持ちます。しかし便利な`next() -> Option<T>`はReady以外をすべてNoneへ潰します。

```mermaid
stateDiagram-v2
  [*] --> Active
  Active --> Active: Ready(value)
  Active --> Pending: Pending
  Pending --> Active: retry Ready
  Pending --> Pending: Pending
  Active --> Finished: Finished
  Pending --> Finished: Finished
  Active --> Failed: Error
  Finished --> Finished
```

### 7.10 walkthrough 43: `next`の情報損失

<!-- walkthrough -->
Pendingを一回返して次にReadyを返すcustom driverを考えます。`next_step` callerは再試行できるが、`next()`とRust `Iterator` adapterは最初のPendingをNone、つまり終端のように見せます。async/pending sourceを`IntoIterator`で消費してよいか、API contractとtestを確認します。

### 7.11 drain_into_collectorのPending policy

collector bridgeはPendingで`continue`し、すぐに再pollします。外部wakeやsleepを待たないdriverが連続Pendingを返せばbusy loopになります。`async_pending` effectを記録してもscheduler integrationにはなりません。Pending producerの契約を限定するか、waker/backoffを導入する必要があります。

### 7.12 walkthrough 44: 永続Pendingを安全に試す

<!-- walkthrough -->
無限Pendingを直接collectしてtest runnerをhangさせず、N回Pending後Ready/Finishedを返すdriverでpoll countを測ります。N回即時pollされる現挙動を記録します。将来async化するならwaker/timeout/cancelを受入条件へ加えます。

### 7.13 poison policy

state lockも`expect`でpoisonをpanicにします。iterator closureがlock保持中にpanicすれば後続consumerはpoison panicとなります。外向きABIではsanitizerが捕捉しても、Iter value自体の再利用はできない可能性が高いです。panic recoveryを「error step」と同一視しません。

### 7.14 walkthrough 45: transform panic後の状態

<!-- walkthrough -->
map closureを二件目でpanicさせ、catch boundaryの外でIterを再利用できるか調べます。下流core lockがpoisonされるか、上流はどこまで進んだか、値が重複/欠落するかを観測します。panic-safe transactionを保証していないなら明示します。

### 現行補足――Cycle 3追補: `Pending`は無期限に回してよい値ではない

同期terminal laneの`fold`、`collect`、`all`などは`IterStep::Pending => continue`でした。wakerもcancel tokenもないため、常にPendingを返すstepperはCPUを消費し続けます。現行`IterState`は`consecutive_pending_polls`と`pending_poll_budget`を持ち、既定1024回、設定値は最低1回に正規化します。

budgetへ達すると`IterError::PendingBudgetExceeded { polls }`へ遷移し、各Pendingではlockを解放して`yield_now`します。Ready、Finished、Errorが現れれば連続counterは0へ戻ります。3回budgetのfixtureはpoll countが正確に3で止まることを検証するため、単なるtimeout testよりbusy loopの原因へ近いoracleになっています。

### 7.15 stage snapshot

`IteratorStageProfile`はIteratorKindからdefault requirement/actual/capabilityを作り、snapshotへsource labelを加えます。V12 root Stage型とは別の文字列ベース`StageRequirement`がprelude内にもあるため、rank/parse規則が完全共有されるとは仮定しません。

### 7.16 walkthrough 46: 二つのStage型を区別する

<!-- walkthrough -->
`crate::StageRequirement`と`prelude::iter::StageRequirement`のimport、variant payload、comparison/descriptorを比較します。後者は`&'static str`を持ち、collector diagnostic metadataに使います。将来統合する場合はserializationとpublic APIを移行する必要があります。

### 7.17 EffectSetはbool以上の情報を持つ

mem/mut/debug/pending/audit/cell/rc/unicode/io/security/transfer/time/fs_sync等のflagに加え、bytes、predicate calls、rc ops、I/O calls等のcounterを持ちます。mergeではflagをOR、counterをsaturating addします。counter overflowでwrapして小さく見せないためです。

### 7.18 walkthrough 47: effect mergeの代数

<!-- walkthrough -->
PUREとmut、mem bytes 10と20、predicate calls最大付近をmergeします。flagのidentity、counterの加算、saturationを確認します。merge順で結果が変わらない項目と、source/Stageのように別途扱うmetadataを区別します。

## 8　Generatorとsource constructor

### 8.1 Generatorはcoroutineの最小模型

`Generator<T>`は`Box<dyn FnMut() -> Option<T> + Send + 'static>`、done flag、last_value slotを持ちます。本物のstackful coroutineやyield suspension frameではなく、呼出しごとにclosureが次値を返すstepperです。closure captured stateが継続状態になります。

### 8.2 resumeのstate transition

doneなら即Noneということです。slotがなければdoneへします。stepperがSomeを返すと一度last_valueへ置き直してtakeし、Noneならdoneをtrueにします。完了を観測するには一度Noneを返すresumeが必要で、生成直後の`is_done`はfalseです。

```mermaid
stateDiagram-v2
  [*] --> ReadyToResume
  ReadyToResume --> ReadyToResume: stepper Some(value)
  ReadyToResume --> Done: stepper None
  Done --> Done: resume -> None
```

### 8.3 walkthrough 48: is_doneの時点

<!-- walkthrough -->
最初からNoneを返すgeneratorを作ります。construction直後`is_done=false`、最初のresume後true、以後stepperが再呼出しされないことをcounterで確認します。potentially emptyとconfirmed finishedを区別する設計です。

### 8.4 last_value slotの意味

Some valueをslotへ入れてすぐtakeするため、通常resume終了時には空です。Debugの`has_last_value`は一時状態を外から観測しにくいです。将来borrowed yieldを実装するための形か、単なるmove補助かは現sourceだけから過大推測しません。

### 8.5 walkthrough 49: GeneratorのSend境界

<!-- walkthrough -->
closureにはSend+'staticが必要だが、Generator自体を複数threadから同時resumeできるわけではありません。`&mut self`が排他ownerを要求します。SendとSync、sequential ownershipとparallel executionを区別します。

### 8.6 from_listは値を所有する

入力を`Vec<T>`へmoveし、static driverにします。borrowed sliceを保持しないためIterは入力scopeから独立します。Persistent Listから呼ぶ場合、List iteratorでTをcloneしてVecへする経路ならnode sharingはIterへ直接持ち越されません。

### 8.7 walkthrough 50: persistentからlazyへのcopy境界

<!-- walkthrough -->
`List::iter/to_iter`がどの`Iter` constructorを使い、element clone/Vec materializationが起きるか追います。「iteratorだからzero-copy」と仮定しません。source containerのownershipを持つiteratorとsnapshot vectorを持つiteratorではmemory profileが違います。

### 8.8 from_resultはErrを捨てる

`Ok`はonce、`Err`はemptyへ変換し、error値を保持しません。これは「0または1要素」constructorであり、error propagation sourceではありません。失敗を後段へ運びたい場合は`Iter<Result<T,E>>`を作り`try_collect`します。

### 8.9 walkthrough 51: error-preserving constructorを選ぶ

<!-- walkthrough -->
同じ`Err("bad")`を`from_result`へ渡すとcollectは空成功になります。一方`from_list(vec![Err("bad")])`をtry_collectするとItem errorになります。API選択がfailure semanticsを変えるため、名前と型を本文/例で明示します。

### 8.10 from_fnとfrom_generator

どちらもclosure/generatorをdriver closureへmoveし、Some→Ready、None→Finishedへ写します。Generatorはdone stateとIterator実装を別に持ち、直接利用できます。from_fnは一層薄いです。Stage/effectはどちらもBuiltinIter/PUREから始まります。

### 8.11 onceとrepeat

onceは一要素Vec driver、repeatはvalueを毎step cloneして永遠にReadyを返します。repeatにterminal collectを無制限で適用すれば終了しません。take/limit adapterが対象範囲に存在するか確認し、なければ利用者がshort-circuit terminalを使います。

### 8.12 walkthrough 52: infinite sourceの安全なterminal

<!-- walkthrough -->
repeat(7)へfind(|x|x==7)またはanyを適用すれば一件で終わります。collect_vecやall(always true)は終わりません。testは別thread timeoutで無限処理を作らず、predicate call countでshort circuitを確認します。

### 8.13 unfoldはstateをOption slotで所有する

各stepでslot.takeし、closureがSome(value,next_state)なら次stateを戻します。Noneならslotは空のままFinishedになります。closure panic時はstateがslotから取り出された後なので、catchして再開しても元stateは失われます。transactional generatorではありません。

### 8.14 walkthrough 53: unfoldの状態順

<!-- walkthrough -->
state 0からvalue=state、next=state+1を3まで生成し、0,1,2の順とclosure call count 4（終端判定を含む）を確認します。state/valueのtuple順を逆にしません。

### 8.15 try_unfoldは現在errorを保持しない

closureがErrを返すと`IterStep::Finished`へし、初期effectにdebugを付けます。`IterStep::Error`や元Eを返しません。したがって名前の`try`からerror propagationを期待すると誤ります。現実装は「errorで静かに終了しdebug effectを残す」範囲です。

### 8.16 walkthrough 54: try_unfoldの情報損失を固定する

<!-- walkthrough -->
二件生成後Errを返しcollectします。結果が二件の正常終了として返るか、effect_labelsにdebugがあるかを確認します。将来TryCollectErrorへ変えるならpublic behavior changeであり、既存利用者のpartial-result契約を移行する必要があります。

### 現行補足――Cycle 5追補: 整数rangeの「進む」をerrorを含めて定義する {#cycle5-v13-range-fail-close}

`Iter::range(start, end, step)`はinclusive endを持つstepperです。旧実装はstep 0を1へ置き換え、`checked_add`がoverflowすると`unwrap_or(current)`で同じ値を次位置にしたということです。前者はcallerの契約違反を別のsequenceへ偽装し、後者は終端条件を越えられない同値yieldを作ります。

現行`IterError`には`InvalidRangeStep { step }`と`RangeOverflow { current, step }`があります。step 0は最初の`next_step`でerrorになり、次は`Finished`です。overflowでは現在値を一度返した後、次のpollで位置計算失敗をerrorとして返し、その後終了します。errorを毎回再生成しないため、terminal stateも更新します。

ただし`current == end`なら次位置を計算せず、値を返して正常終了します。`i64::MAX..=i64::MAX`をstep 1で読むだけならoverflowではありません。一方、`i64::MAX - 1`からend `i64::MAX`へstep 2で進もうとすれば、次の数学的値を`i64`へ表せないためtyped overflowになります。この二fixtureを分けることで、「内部でchecked_addが失敗したか」ではなく、公開sequenceを完結できるかをoracleにします。

range consumerは`Ready`だけを集めてerrorを無視してはなりません。terminal laneは`IterStep::Error`を収集失敗へ伝播します。これはPending budgetと同じく、停止性を確保しながら入力誤りを成功sequenceへ変えない設計です。

### 8.17 rangeのinclusive end

正stepではcurrent>end、負stepではcurrent<endで終了するためendを含みます。step zeroはerrorでなく1へ正規化します。start>endで正stepなら空、start<endで負stepも空です。

### 8.18 walkthrough 55: range truth table

<!-- walkthrough -->
(1,3,1)→1,2,3、(3,1,-1)→3,2,1、(1,3,0)→1,2,3、(3,1,1)→空、(1,3,-1)→空を試します。zero stepをinvalidと説明しません。

### 8.19 range overflowの現行境界

nextは`checked_add(step).unwrap_or(current)`で、overflow時currentを変えません。end条件がまだfalseなら同じ最大/最小値を永遠にReadyとして返す可能性があります。overflowでFinished/Errorへする実装ではありません。この境界を完全対応と過大主張しません。

### 8.20 walkthrough 56: overflowをhangなしで示す

<!-- walkthrough -->
`range(i64::MAX-1, i64::MAX, 2)`から最初の二〜三stepだけ`next_step`し、同じ値が反復するか観測します。collectしません。改善案はchecked_add失敗時に今回valueを返した後次回Finishedへするstate、またはIterErrorへすることです。

## 9　map/filter adapterは上流を遅延所有する

### 9.1 AdapterPlan

adapterは上流Iter、closure、Stage profile、EffectSetを新driverへ閉じ込めます。新Iterは`IterSource::Adapter`となり、実data ownerはdriver closure内の上流です。pipelineを作った時点では上流要素を消費しません。

```mermaid
flowchart LR
  U["upstream Iter"] --> D1["filter driver + predicate"]
  D1 --> D2["map driver + transform"]
  D2 --> T["terminal / collector"]
  T -. next_step .-> D2
  D2 -. next_step .-> D1
  D1 -. next_step .-> U
```

### 9.2 walkthrough 57: construction時にclosureを呼ばない

<!-- walkthrough -->
predicate/transform counterを用意し、pipeline構築直後は0、最初のterminal poll後に増えることを確認します。eager実装へ変わればside effect timingと無限source対応が変わります。

### 9.3 mapはReadyだけを変換する

Ready(T)をtransformしてReady(U)にし、Pending/Finished/Errorは同種で伝播します。transformはTをmoveで受けるため、上流valueを後段へ残しません。Pending時にはeffectへpendingを記録します。

### 9.4 walkthrough 58: mapのfailure transparency

<!-- walkthrough -->
Ready 1、Pending、Errorを返すdriverへmapを付け、transform callがReady一回だけであることを確認します。Error payloadが同じkind/capacity/strategyで伝わることを見ます。closure panicはIterErrorではなくpanicである点も分けます。

### 9.5 filterは一回の下流stepで複数上流値を消費する

predicate falseなら内部loopを続け、true、Pending、Finished、Errorが出るまで上流を進めます。したがって下流の一回`next_step`がpredicateを何度も呼ぶことがあります。入力順は保たれ、false要素は戻りません。

### 9.6 walkthrough 59: filterのpredicate count

<!-- walkthrough -->
[1,3,4,6]にeven predicateを適用し、最初のnext_stepでpredicateが3回呼ばれて4を返し、次は1回で6を返すことを確認します。effectのpredicate_callsが計4になるかも見ます。

### 9.7 filterがmut effectをmarkする理由

predicate closureはFnMutで内部stateを変えうるため、adapter構築時と実呼出し時にmut/predicate markerを記録します。純粋predicateでも型だけから純粋性を証明できません。ただしReml effect semanticsとの対応が厳密か、runtime conservative accountingかを区別します。

### 9.8 walkthrough 60: filtered-out値もeffectに数える

<!-- walkthrough -->
出力件数ではなくpredicateを評価した入力件数がpredicate_callsになります。監査/性能分析ではこの差が重要です。short circuit terminalと組み合わせたとき、評価されなかった後続値を数えません。

### 9.9 StageをExact stableへ上書きする

map/filterは上流profileを取り、requirement/actualをstableへ設定します。上流が別Stageだった場合のprovenanceがどう残るか、単純上書きで失われるかを読みます。adapter自体の契約と上流source契約は本来二段です。

### 9.10 walkthrough 61: adapter chainのStage snapshot

<!-- walkthrough -->
custom profileのIterへmap/filterをつなぎ、各段のsnapshotを採取します。最終snapshotだけで上流requirementを説明できない場合、audit chainの限界として記します。Stableと書かれているから全上流がStableと結論しません。

### 9.11 backpressureの不在

pull型なので下流がnextを呼ばなければ上流は進まない点では自然なbackpressureがあります。しかしPending busy loop、buffer strategy、async wakeは別問題です。map/filterだけではqueue capacityやproducer speedを制御しません。

### 9.12 walkthrough 62: early drop

<!-- walkthrough -->
pipelineから一件だけnextしてIterをdropします。上流closure captured resourceがdropされ、残り要素は評価されないことをdrop counterで確認します。terminal short circuitも同様に未消費部分を残してpipelineをdropします。

## 10　terminal operationは終了と失敗の意味を決める

### 10.1 collect_list/vecはCollectorへ委譲する

`collect_into_collector`はReadyをpush、Pendingを再試行、Finishedでfinish、Errorで`collector.iter_error`を返します。具体collectionの作り方とiterator protocolを分けます。collector側はIterErrorを自分のError型へ写す責務を持ちます。

### 10.2 foldは現在IterErrorでpartial accumulatorを返す

`fold`はFinishedでaccumulatorを返すだけでなく、`IterStep::Error`でも同じaccumulatorを返します。errorを呼出し側へ伝えません。これは標準Iterator風のinfallible facadeだが、partial resultと完全resultを区別できません。

### 10.3 walkthrough 63: partial fold

<!-- walkthrough -->
1,2の後にIterErrorを返すdriverをfoldすると3が返ることを確認します。これを「成功して全件foldした」と説明してはいけません。error-aware callerはcollectorまたは別APIを使います。改善するならreturn型の破壊変更を伴います。

### 10.4 reduceもpartial Optionを返す

empty/終端前errorはNoneまたは途中accumulatorを返します。zero件とerror前zero件、正常partial不可という区別が失われます。API docはこのbehaviorを明示する必要があります。

### 10.5 all/any/findのshort circuit

`all`は最初のfalseでfalse、正常emptyでtrueということです。`any`は最初のtrueでtrue、emptyでfalseということです。`find`は最初のmatchを返します。未消費後続は評価されません。IterErrorではall/anyはfalse、findはNoneへ正規化されるため、通常のpredicate結果とfailureが重なります。

```mermaid
flowchart TD
  N["next_step"] --> R{state}
  R -->|Ready| P["predicate"]
  P -->|short-circuit condition| X["return"]
  P -->|continue| N
  R -->|Pending| N
  R -->|Finished| F["identity result"]
  R -->|Error| E["fallback result"]
```

### 10.6 walkthrough 64: allのvacuous truthとerror

<!-- walkthrough -->
empty all=true、最初false=false、全true=true、最初からIterError=falseを並べます。数学的な空集合のvacuous truthとfailure fallbackを同じ理由で説明しません。diagnosticが必要なら別surfaceを設計します。

### 10.7 try_foldはclosure errorだけを返す

closureがErrなら`?`で伝播するが、IterErrorは`Ok(acc)`へします。型名から両方のfailureを伝えると思いません。`TryCollectError`のようにItem/Collector/Iterを分ける設計と非対称です。

### 10.8 walkthrough 65: 二種類のerrorを注入する

<!-- walkthrough -->
closure errorとIterErrorを別fixtureで発生させます。前者はErr、後者はOk(partial)になる現契約を固定します。変更提案ではどの利用者がpartial successに依存するかを調査します。

### 10.9 try_collectは三つのfailure originを保持する

`Iter<Result<T,E>>`を対象に、要素Errは`TryCollectError::Item`、collector push失敗は`Collector`、IterStep Errorは`Iter`へします。Finished時だけfinalizeしてauditを元Iterへmergeします。三分類は復旧担当を明確にします。

### 10.10 walkthrough 66: item errorでcollectorをfinishしない

<!-- walkthrough -->
Ok 1、Err bad、Ok 2を流し、pushは1回、finishは0回、後続2は未消費であることをmock collectorで確認します。partial collectorのdrop cleanupが必要です。auditへerrorをrecordする経路がItem errorでもあるかを確認します。

### 10.11 CollectorBridgeの役割

bridgeは`&Iter`、collectorを持ち、push errorを共通CollectError auditへ記録し、finalizeでvalue/auditを返します。終端laneがconcrete collector内部fieldを知らず、監査mergeだけを共通化します。

### 10.12 walkthrough 67: finalize後のeffect merge

<!-- walkthrough -->
successful try_collect後、返却valueだけでなく元Iterのeffect_labelsへcollector auditが反映されることを見ます。error終了ではmergeされる項目とされない項目を確認します。観測が成功pathだけに偏らないかreviewします。

<a id="prelude-collector-protocol-audit"></a>

### 現行補足――RFESH追補: Option/Resultのmust-useとexpect所有権 {#rfesh-v13-errors}

preludeの`Option`と`Result`はcanonical must-use型です。frontendは型metadataと利用者定義type/functionの`@must_use`を同じsemantic pathへ載せ、非tail式文での暗黙破棄を`effects.contract.must_use` warningにします。意図的破棄は`let _ = expr`であり、`@must_await`と重なる場合はmust-awaitをprimaryにして重複表示しません。

`Option.expect`と`Result.expect`のSchemeはpureではなく`panic` effectを持ちます。release/production profileでは`effects.lint.expect_in_release` warning、`@no_panic`内ではprofileに関係なくerrorになります。runtime実装がpanicするのにfrontend surfaceだけpureという分裂を作りません。walkthrough索引はprelude type metadata、expect Scheme registration、discarded-expression scan、panic runtime owner、release lint profile判定です。

## 11　Collector traitを収集transactionとして読む

### 11.1 五つのoperation

`Collector<T,C>`は`new`、`with_capacity`、`push`、`reserve`、`finish`に加え、`iter_error`を持ちます。default `with_capacity`/`reserve`は容量を無視して成功できるため、traitを実装しただけでcapacity予約が保証されるわけではありません。具体collectorのoverrideを読みます。

```mermaid
stateDiagram-v2
  [*] --> Building: new / with_capacity
  Building --> Building: push
  Building --> Building: reserve
  Building --> Finished: finish
  Building --> Failed: push/reserve error
  Building --> Failed: iter_error
  Finished --> [*]
  Failed --> [*]
```

### 11.2 walkthrough 68: default methodを保証と誤読しない

<!-- walkthrough -->
List/Map/Setの`with_capacity`が単に`new`を返すか、Vec/String/Numericが実予約するか比較します。callerはcapacity hintをoptimizationとして扱い、correctnessを依存させません。reserve defaultがno-opでも後続pushが成功すれば正しいです。

### 11.3 Collectorはselfをfinishで消費する

`finish(self) -> C`はbuilding collectorを再利用できなくし、buffer/value/auditを結果へ移します。`into_inner` defaultもfinishを呼ぶため「監査なしの生値取得」ではありません。具体実装のfinish markerが記録されます。

### 11.4 walkthrough 69: finishの一回性

<!-- walkthrough -->
Rust ownershipにより同じcollectorへ二回finishはcompileできません。FFI/erased handle経由ではgeneration/consumed stateが必要になります。finish後にpushするAPIを別handleが可能にしていないか境界を確認します。

### 11.5 ErrorはIntoDiagnosticを要求する

collector固有errorは`IntoDiagnostic`へ変換できなければなりません。これによりiterator bridgeは具体error fieldを知らず、CLI/embedding等でGuardDiagnosticへ投影できます。単なる`Display`よりStage/effect/audit metadataを保持できます。

### 11.6 CollectOutcomeはvalueと証拠を束ねる

`CollectOutcome<C>`はvalueと`CollectorAuditTrail`を持ちます。`map`はvalue型だけ変換しauditを維持します。`into_parts`で明示的に分けられます。valueだけ欲しいhelperがauditを捨てる場合、それは権限判断を迂回するのではなく観測をconsumerが不要と判断する境界です。

### 11.7 walkthrough 70: outcome mapでauditを保存する

<!-- walkthrough -->
List outcomeをlengthへmapし、kind、Stage、markers、effectsが変わらないことを確認します。value transform closureがpanicした場合のaudit回収不能も別に考えます。

### 11.8 Stage profileはCollectorKindから作る

List/Vec/Map/Set/String/Table/Histogram/Numeric/Customはdefault requirement、actual、capability IDを持ちます。collector constructorはkindに対応するprofileを選びます。copy-pasteでkindを間違えるとvalueは正しくてもdiagnostic/auditが別collectorとして記録されます。

### 11.9 walkthrough 71: concrete kindの整合

<!-- walkthrough -->
各collectorの`new`、`audit_trail`、finish source labelを表にし、ListがList、TableがTableを使うことを確認します。error pathも同じkindを使います。Custom labelのlifetimeとcardinalityを監査します。

### 11.10 audit trailの四field

kind、stage snapshot、effect labels、effect markersを持ちます。labelsはmem/mut等の集約状態、markersはreservation/finish/cell mutation/I/O操作回数等のより具体的なevent counterです。同じ情報の重複に見えても、flagと操作量という役割が違います。

### 11.11 walkthrough 72: mem flag、bytes、markerを分ける

<!-- walkthrough -->
with_capacity(10)、push 3、finishしたVecCollectorでmem=true、mem_bytes、mem_reservation=10、finish=1を確認します。bytesが実allocator capacityと完全一致する保証ではなく、runtime accounting値であることも記します。

### 11.12 saturating counter

markerとeffect counterは`usize::saturating_add`等でoverflowを最大値へ固定します。観測値のwraparoundを防ぐ一方、最大値到達後は真の件数を失います。`saturated` flagがないなら最大値をexact countと解釈しません。

### 11.13 walkthrough 73: saturationをdiagnosticにするか

<!-- walkthrough -->
test helperでcounterを最大付近にして加算し、wrapしないことを確認します。運用上saturationを検出したいなら別boolean/metricが必要です。通常collection件数では到達困難でも、外部値から加算するpathを調べます。

### 11.14 record_change_set

change set totalが正ならaudit effectをtrueにし、mem_bytesへtotalを加えます。ここでmem_bytesはliteral allocated bytesではなくchange item countを加えているため、単位が混ざって見えます。名前/contractを慎重に読みます。

### 11.15 walkthrough 74: metric unitの混在を見つける

<!-- walkthrough -->
MapCollector finish前後のmem_bytesを比較し、entry size推定にchange countが加わる現挙動を確認します。単位をbytesとして外部表示するなら改善候補であり、change_items別counterへ分ける案を出します。本文は現値を正確なallocation byteと呼びません。

### 11.16 capability audit gate

`CollectOutcome::ensure_audit_capability`はcollections audit capabilityとrequired effectsをregistryで検証します。value構築の成功とaudit権限の成功は別段階です。拒否時はvalueを返さずCollectErrorになるため、callerがすでにside effectをcommitしたかを考えます。

### 現行補足――RFCPEH現行版追補: Prelude公開面のconsumer責任

<!-- book-anchor:rfcpeh-v13-prelude-consumer-contract -->

Preludeの`Option`/`Result` APIはsource-level signatureだけでは完結しません。MIR consumerは`Some`/`None`、`Ok`/`Err`のarityを保ち、`map`、`and_then`、`match`等でcallbackを同じframe契約から呼び出します。RFCPEHではこの最小集合をinterpreter intrinsicとして固定したということです。

runtime facadeに同名関数があることは公開MIR可用性の証拠ではありません。追加時は型surface、consumer value model、正負テスト、操作projectionを別々に監査します。

### 11.17 walkthrough 75: capability denial後のvalue ownership

<!-- walkthrough -->
outcomeをconsumeしてgateを呼ぶ場合、Err内にvalueが残らないならcallerは構築済みcollectionを回収できません。これはfail-closedの一形態だがallocationは既に起きています。drop cleanupと監査拒否eventを確認します。

### 11.18 extension payloadとaudit metadata

同じtrailからdiagnostic extension用のnested JSONとaudit sink用のprefixed flat keysを作ります。fieldの綴り、null capability、Stage mismatch、counter widthを揃える必要があります。二つのserializerが手書きであるためdrift riskがあります。

### 11.19 walkthrough 76: 二形式の同値性

<!-- walkthrough -->
一つのtrailをCollectErrorへし、diagnostic extensionsとaudit_metadataを比較します。kind、required/mode/actual/source、capability、effect値が一致するか見ます。片方だけに新fieldを追加したtestを検出できるschema/goldenを設けます。

### 11.20 text metadataの吸収

`append_text_metadata`はtext subsystemのcollector/Unicode観測をaudit metadataへ追加します。global/take型collectorなら、StringCollector以外のdiagnosticが偶然以前のtext metadataをdrainする危険を考えます。session ownershipとcall timingを確認します。

### 11.21 walkthrough 77: stale text auditを隔離する

<!-- walkthrough -->
text operation後、Map collector errorを生成し、text metadataが混入するか試します。仕様上関連する場合はcorrelationを持たせ、関連しないならcollector kind/sessionで隔離します。global drainは並列test lockが必要です。

### 11.22 CollectError taxonomy

MemoryError、CapacityOverflow、DuplicateKey、InvalidEncoding、IteratorFailure、UnstableOrder、CapabilityDenied、Customを持ちます。message/detail/error_key/capability/auditを加え、`IntoDiagnostic`でstable collector codeとkind metadataへします。kindが復旧方法を示します。

### 11.23 walkthrough 78: kindから修正先を決める

<!-- walkthrough -->
DuplicateKeyは入力/collector policy、InvalidEncodingはbyte source、IteratorFailureはproducer、CapabilityDeniedはregistry/policy、CapacityOverflowはsize/capacityの修正です。同じ「collect failed」だけで終わりません。diagnostic codeが共通でもerror_kindをmachine-readableに保ちます。

### 11.24 error_keyの情報漏えい

Map duplicateではDebug表現をmessage/error_keyに入れます。keyがsecretや巨大dataならdiagnostic/auditへ漏れる可能性があります。利用者に必要な識別性と情報最小化を考え、hash/redaction/size limitを検討します。

### 11.25 walkthrough 79: secret-like key

<!-- walkthrough -->
長いtoken風keyをduplicateにし、diagnostic JSONへ全文が入るか確認します。現行事実を記録し、production sinkのaccess/retentionとredaction policyを評価します。metric labelには絶対に入れません。

### 11.26 I/O errorの別diagnostic

Table CSV loaderは`table_load_csv_io_to_diagnostic`で専用code/domain、source、io_error_kind/message、Table Stage metadataを作ります。一般CollectErrorではありません。低位I/O kindを保持する一方、pathや内容をどこまで出すか見ます。

### 11.27 walkthrough 80: not foundとpermission denied

<!-- walkthrough -->
存在しないpathと読取不能pathを分け、同じtop messageでも`io_error_kind`/noteが異なることを確認します。current platformでpermission fixtureが信頼できない場合は明示します。pathの秘密性も確認します。

## 12　具体collectorの重複・順序・memory policy

### 12.1 ListCollectorはpush_backを繰り返す

内部Listへ各valueを`push_back`し、finishでlength×`size_of<T>`をmemory bytesへ加えます。with_capacityは無視します。pushごとにtree rootを新しくするため、collector専用Vec bufferからbalanced Listへ一括変換する設計とは性能が違います。

### 12.2 walkthrough 81: ListCollectorのtree depth

<!-- walkthrough -->
多数要素をpush_backしたListCollector結果と`List::from_vec`結果を比較します。値は同じでもnode shape/depth/sharing statsが異なりうります。計測なしに同じcomplexityを主張しません。

### 12.3 finish時のmemory accounting

push時ではなくfinishでlogical payload bytesをまとめて記録します。途中errorのtrailにはそれが入らない可能性があります。実node overhead、Arc、arena vector capacityは含まれません。名前がmem_bytesでもpayload estimateです。

### 12.4 walkthrough 82: iter error前のList audit

<!-- walkthrough -->
数件push後IterErrorを起こし、error auditのmem flag/bytes/finish markerを成功時と比較します。partial allocationは存在してもfinish計算がありません。観測 gapとして説明します。

### 12.5 MapCollectorはduplicateを拒否する

PersistentMap単体のFromIteratorはlast-write-winsだが、MapCollectorは`contains_key`でduplicateを検出し`DuplicateKey`を返します。同じ最終型でもconstructor pathによりpolicyが違います。collectorはdata lossを避けるstrict入口です。

```mermaid
flowchart TD
  P["push (k,v)"] --> H{contains key?}
  H -->|no| I["persistent insert"]
  H -->|yes| E["DuplicateKey + audit"]
  I --> N["next push"]
  N --> F["finish + diff"]
```

### 12.6 walkthrough 83: Map constructor policy比較

<!-- walkthrough -->
同じduplicate pairsを`PersistentMap::from_iter`と`MapCollector`へ渡します。前者はlast value、後者はerrorになる現契約を示します。API docsとcallerがどちらを選ぶべきか説明します。

### 12.7 MapCollectorのtrait bound

KはOrd/Clone/Debug/Serialize、VはClone/Serializeを要求します。Ordはtree、Cloneはpersistent insert/diff、Debugはduplicate key、Serializeはchange set/auditに必要です。値を集めるだけに見えて観測がboundを増やしています。

### 12.8 walkthrough 84: observability tax

<!-- walkthrough -->
SerializeできないK/VをMapへ直接insertできてもMapCollectorではcompileしない可能性を示します。監査をoptional/lazyにすればboundを緩められるtrade-offがあります。public type surfaceへの影響を評価します。

### 12.9 finishでemptyとの差分を作る

完成Mapと空Mapをdiffして、全entryをadded changeとしてauditへ記録します。件数が大きい場合、change set構築/serializationの追加コストがあります。value完成と監査生成が同じfinishに結びついています。

### 12.10 walkthrough 85: large map finish cost

<!-- walkthrough -->
push時間とfinish時間、change set item数を別に測ります。collectorがN件を二度tree walkするか確認します。監査詳細をsample/summaryへ縮める必要性は運用要件で決めます。

### 12.11 SetCollectorのduplicate policy

Setの数学的意味ではduplicate入力を無視しても同じ集合になるが、collectorは重複をerrorにするか、現在実装を確認します。Mapと同じstrictnessを持つなら入力品質の検査です。PersistentSet::insert単体は既存値を保持した新Setを返せます。

### 12.12 walkthrough 86: Set duplicate

<!-- walkthrough -->
[a,b,a]をSetCollectorへpushし、DuplicateKey相当か正常dedupかをtestで固定します。errorならoffending valueのDebug/serializationと情報漏えいを確認します。dedupならeffect/memoryを二重計上しないか見ます。

### 12.13 TableCollectorの順序と重複

Tableへpushするcollectorはinsertion orderを保持します。duplicate keyで既存valueを更新するか拒否するか、Mapとの違いをsourceで読みます。KのEq+Hash+Clone+Debugはstorage/diagnosticに由来します。finish時にTableの順序を保ちます。

### 12.14 walkthrough 87: MapとTableの同じpairs

<!-- walkthrough -->
(3,a),(1,b),(2,c)を両collectorへ渡し、Map keys sorted、Table iteration insertion orderを比較します。value集合が同じでも表示/CSV/export順が異なります。

### 12.15 VecCollectorはfallible reserveを使う

with_capacityはRuntimeVecを予約しmem reservationを記録、pushでbuffer/mut/mem bytes、reserveは`try_reserve`を使いerrorをCollectErrorへ写します。NumericCollectorのreserveがinfallible `reserve`を使う点と異なります。

### 12.16 walkthrough 88: VecとNumeric reserve差

<!-- walkthrough -->
overflowing additionalでVecCollectorはtyped Memory/Capacity errorを返せる一方、NumericCollectorはpanicの可能性があります。どちらも同じCollector traitでもoverride品質が違います。feature numeric境界も記録します。

### 12.17 memory bytesの二重計上可能性

with_capacityでcapacity分、pushごとに一要素分を加え、finishは最低requiredへ補正します。予約capacityとlogical payloadを同じcounterへ加えると実使用を上回る可能性があります。これはaccounting conventionでありallocator実測ではありません。

### 12.18 walkthrough 89: capacityとpushのaccounting

<!-- walkthrough -->
capacity10で3要素をpushしmem_bytesが10要素分か13要素分かsource/testで確認します。counterの意味を「予約・追加を累積した操作量」と書き、live bytesと呼びません。必要ならreserved/live/cumulativeを分離する改善案にします。

<a id="prelude-collector-concrete-terminal-ffi"></a>

## 13　String/Numeric collectorと外縁

### 13.1 StringCollectorはbyteごとにUTF-8を検査する

bufferへpushする前に`Utf8Validator`がlead/continuationを状態機械で検査します。ASCII、2/3/4 byte lead、surrogate回避、U+10FFFF上限のため、最初のcontinuation範囲をleadに応じて狭めます。検査成功後だけbufferを更新します。

```mermaid
stateDiagram-v2
  [*] --> Lead
  Lead --> Lead: ASCII
  Lead --> Need1: C2..DF
  Lead --> Need2: E0..EF
  Lead --> Need3: F0..F4
  Need1 --> Lead: valid continuation
  Need2 --> Need1: valid continuation
  Need3 --> Need2: valid continuation
  Lead --> Error: invalid lead
  Need1 --> Error: invalid continuation
  Need2 --> Error: invalid continuation
  Need3 --> Error: invalid continuation
```

### 13.2 walkthrough 90: overlong encodingを拒否する

<!-- walkthrough -->
ASCII NULを`C0 80`で表すoverlong sequenceはC0 leadが許容範囲外なので拒否します。E0後の最初のcontinuationをA0以上、F0後を90以上にする規則もfixtureで確認します。

### 13.3 surrogateと上限

EDの次を9F以下にすることでUTF-16 surrogate領域D800〜DFFFを拒否し、F4の次を8F以下にしてU+10FFFF超過を拒否します。その後のcontinuationは通常80〜BFへ戻します。

### 13.4 walkthrough 91: boundary code point

<!-- walkthrough -->
U+D7FF、U+E000、U+10FFFFを受け入れ、U+D800相当、U+110000相当を拒否するbyte fixtureを使います。Rustの`str::from_utf8`と結果を比較するが、production validatorと同じ実装をexpected計算に使いません。

### 13.5 invalid byteはbufferへ入れない

validator error後`buffer.push`へ進みません。offsetは現在buffer length、byteとexpected rangeをdetailへ入れます。validatorはinvalid continuation時pendingをzeroへ戻すため、errorを無視してcollector再利用する場合のstateを考えます。ただしpushがErrを返したcollectorを続行可能と仕様化しているか確認します。

### 13.6 walkthrough 92: error後の再利用

<!-- walkthrough -->
multi-byte途中にinvalid byteを入れErr後、ASCIIをpushしてfinishできるか試します。partial lead bytesはbufferに既に入っているため、String::from_utf8が失敗/panicする可能性があります。一般にはcollector error後をaborted stateとし再利用しない方が安全です。

### 13.7 truncated sequenceのfinish

finishは`debug_assert!(pending==0)`の後`String::from_utf8(...).expect`します。release buildではdebug assertionがなくてもexpectはpanicします。truncated UTF-8をtyped CollectErrorで返すsignatureではありません。最後のpushが全lead/continuationを検査しても、終端時の不完全部分をfallibleに扱う余地があります。

### 13.8 walkthrough 93: truncated finishを境界化する

<!-- walkthrough -->
E2だけpushするとpush自体はOkでpending=2、finishでdebug assertionまたはexpect panicになります。testをcatch_unwindで隔離し、typed errorではない現挙動を記録します。改善案は`finish -> Result<Outcome,Error>`だがtrait全体変更になります。

### 13.9 String reserveもinfallible

Vecの`reserve`を使い、allocation failureをCollectErrorへ変換しません。with_capacityも同様です。Collector traitのResultだけでは具体実装がpanic-freeとは限りません。

### 13.10 NumericCollector

`f64`だけをRuntimeVecへ集め、memory/effect/Stageを記録します。NaN、infinity、-0を拒否しません。数値validation/statisticsではなくcontainer builderです。numeric feature有効時はIter側でmetrics Stage/capability guardが加わります。

### 13.11 walkthrough 94: float bit patternを保存する

<!-- walkthrough -->
NaN、+∞、-0をpushし、lengthと`to_bits`が保持されることを確認します。集合/Map keyのtotal order問題とは別です。quality ruleが有限値を要求するならdata layerで検証します。

### 13.12 metrics capabilityとの接続

`Iter<f64>::collect_numeric`は`MetricsStageGuard::verify`を先に行い、拒否をNumeric kindのaudit付きCapabilityDeniedへ変換します。collector自体を直接newして使うpathはこのgateを通るかを区別します。facade経路にauthorityがあります。

### 13.13 walkthrough 95: direct collectorとIter facade

<!-- walkthrough -->
同じvaluesをNumericCollector直接と`Iter::collect_numeric`で収集し、feature/capability条件とaudit差を比較します。public APIがdirect constructorをexportするならgate bypassが意図的なlow-level surfaceかを文書化します。

### 13.14 first-gate helper

`map_from_iter`はMapCollectorを使いduplicateを拒否、`map_from_pairs`はpersistent ListをIntoIteratorへ渡します。`vec_to_list`はRuntimeVecを消費し、`map_keys`はsorted Map keysをSetへinsertします。これらはcanonical std.collectionsの最小縦断を作ります。

### 13.15 walkthrough 96: map_from_pairsの順序

<!-- walkthrough -->
Listのpair順にcollector pushされるが、最終PersistentMap iterationはkey順です。duplicateが途中にあれば後続pairは消費されません。元Listはfunctionへmoveされるためerror時に返りません。

### 13.16 extension helper

`table_to_map`はTable→BTreeMap→PersistentMapへ変換し、挿入順からkey順へ変えます。`table_load_csv`はio::ErrorをBox<GuardDiagnostic>へします。Boxは大きなdiagnosticをResult sizeから分離するが、ABI handleとは別です。

### 13.17 walkthrough 97: CSV error conversion chain

<!-- walkthrough -->
Table::load_csvのio::Resultからextension helper、GuardDiagnostic、CLI/embedding表示まで追います。low-level error kind、collector kind、Stage sourceがどこで追加されるかを記します。

### 13.18 `ensure`は遅延error constructorを持つ

`ensure(condition, || error)`はfalse時だけclosureを評価します。`ensure_not_null`はRemlOptionをvalueまたはerrorへします。`EnsureErrorBuilder`はguard kind、trigger、module path、pointer class、Stageからdiagnosticを作ります。

### 13.19 walkthrough 98: success時にerrorを作らない

<!-- walkthrough -->
error closureにcounter/高価なformatを入れ、condition trueでは呼ばれずfalseで一回だけ呼ばれることを確認します。guard metadataにsecret pointer値を入れずclassを使います。

### 13.20 prelude asyncは型surface

`Future<T>`、`AsyncStream<T>`、`Task<T>`、`TaskScope`はprelude側の型/witnessであり、scheduler mechanismはV12 runtime executionにあります。本巻ではIter PendingとAsyncStreamの接点、値のownershipだけ扱います。型があることを完全async実装と呼びません。

### 13.21 iterator FFI境界

`prelude/iter/ffi.rs`はiteratorを外部/runtime ABIから扱うwitness/exportを持ちます。checked handle generationやnative symbol routeは後続巻の責務です。Rust `Iter` unit test成功とcompiled `iter.collect_list` route成功を分けます。

### 13.22 walkthrough 99: compiled first-gateの既知境界

<!-- walkthrough -->
調査traceではfrontend MIR生成は成功したがbackendは`reml_closure__std_u002Ecollections_u002Eiter_u002Ecollect_list`未定義でpublish停止したということです。これはRust ListCollectorのfailureではありません。canonical API→backend route→native exportの接続欠落であり、V13 test成功をcompiled E2Eへ拡大しません。

<a id="data-schema-quality-change"></a>

## 14　Schemaをdataの形に関する値として読む

### 14.1 schemaはRust型そのものではない

`Schema`はname、description、optional version、field map、free-form metadataを持つserialization可能な値です。Rust compile-time型ではなく、runtime dataの期待形を記述します。したがってbuilderで作れても、実dataが従うことはvalidationを通すまで保証されません。

```mermaid
flowchart TD
  B["SchemaBuilder"] --> S["Schema"]
  F["FieldBuilder"] --> B
  R["ValidationRuleBuilder"] --> F
  S --> V["validator / consumer"]
  O["observed samples"] --> I["infer_schema"]
  I --> S2["inferred Schema"]
  S --> D["SchemaDiff"]
  S2 --> D
```

### 14.2 BTreeMapがfield順を決める

fieldsは`BTreeMap<String,Field>`なので、serialization/iterationはfield名順になります。builderへ追加した順は保持しません。duplicate field nameを追加すると後のFieldが前を上書きします。MapCollectorのduplicate拒否とは異なるpolicyです。

### 14.3 walkthrough 100: duplicate field builder

<!-- walkthrough -->
同名fieldを異なるtype/descriptionで二回追加し、lenが1、後値が残ることを確認します。schema authoringでduplicateをerrorにしたいならbuilderをfallibleにするかvalidatorを追加する必要があります。

### 14.4 SchemaVersionは三つの整数

major/minor/patchと`as_string`を持つが、orderingやsemver pre-release/build metadataはないです。単なるversion valueであり、compatibility policyはV12 migration/manifest等の上位が決めます。deriveされたPartialEqだけからsemver互換を主張しません。

### 14.5 walkthrough 101: version表示とpolicyを分ける

<!-- walkthrough -->
1.2.3のformat round-tripを確認し、1.10と1.2の大小判定APIが存在するかを見ます。なければstring lexicographic比較をcallerがしないようにします。

### 14.6 Fieldのdefault required

Fieldはname、SchemaDataType、required、description、default、examples、rules、metadataを持ちます。serde defaultもbuilder defaultもrequired=trueです。fieldがsampleに時々欠ける場合、inferenceがrequired=falseへするかを別途確認します。

### 14.7 walkthrough 102: default valueとrequiredの矛盾

<!-- walkthrough -->
required=false/defaultあり、required=true/defaultあり等をbuilderで作れます。builderはsemantic矛盾を拒否しません。consumerがdefaultを欠落補完に使うか、validation ruleが決めます。

### 14.8 SchemaDataTypeの再帰

Boolean/Integer/Number/String/Bytes/Timestamp/Dateに加え、List、Map、Enum、Object、Reference、Anyを持ちます。Boxで再帰sizeを有限にし、ObjectはField mapを内包します。Reference解決registryやcycle検査はこの型定義だけにはないです。

### 14.9 walkthrough 103: recursive reference

<!-- walkthrough -->
Node schemaのnextをReference("Node")にしてbuilderは成功します。実validation/serializationがcycleをどう扱うかは別ownerを探します。Reference constructorの存在をresolver完成と呼びません。

### 14.10 Enum valueの等価性

Enumは`Vec<Value>`を持ち、duplicate/heterogeneous valueを型上許せます。builder-level validationがなければ、consumerが集合化/順序保持を決めます。JSON numberの表現差も考えます。

### 14.11 walkthrough 104: Enum duplicate

<!-- walkthrough -->
["a","a",1]をEnumへ入れserializationできることと、validation semanticsが明示されているかを確認します。schema valueが作れることとwell-formedであることを分けます。

### 14.12 ValidationRule

ruleはid、kind、severity、message、paramsを持ちます。kindはrange、length、pattern等の構造化条件を表し、paramsは拡張用自由形式です。builderは入力を蓄積するが、同じid重複やkind/params整合を必ずしも検査しません。

### 14.13 walkthrough 105: severity default

<!-- walkthrough -->
severity未指定ruleのdefault variantを確認し、serde missing fieldとも一致するかを見ます。severityはreporting priorityであり、validation predicate自体のtrue/falseを変えるかはconsumer contractです。

### 現行補足――RNDPECH追補: JSONとSchema/Migrationの二つのowner

`runtime::data::json`はserde_json valueを包み、null/string/bool/有限number/array/objectとdeterministic stringifyを提供します。`BTreeMap`でkey順を固定し、`None`はJSON null、非有限floatはerrorとします。これはnative owner testのnarrow証拠であり、MIR側は同じoracleを独立したtagged value modelで実装します。

Schema/MigrationのMIR最小sliceは空field builderと同名schema planです。既存runtimeのdiff/patch/plan、feature付きverify/backup/rollbackを置換せず、具体型とfeature境界をavailabilityに残します。

## 15　SchemaDiffとChangeSetは「何が変わったか」を型にする

### 15.1 diffの三集合

`SchemaDiff::between`はold/new field名を比較し、added、removed、changedを作ります。changedはField全体を一件にするだけでなく、`FieldAttribute`としてtype、required、description、default、rules等の差を分類します。schema name/version/metadata差を対象に含むかsourceを読みます。

### 15.2 walkthrough 106: field内複数attribute変更

<!-- walkthrough -->
同じfieldのtypeとrequiredとdescriptionを同時変更し、FieldChangeが一件でattributes三件か、changed三件かを確認します。migration planが必要とする粒度と一致するかを見ます。

### 15.3 added/removedの方向

oldにだけあるfieldはremoved、newにだけあるfieldはaddedということです。同名ならField equality/attribute比較へ進みます。BTreeSet/BTreeMapにより結果順はname順になり、auditやtestが決定的になります。

### 15.4 walkthrough 107: renameはremove+add

<!-- walkthrough -->
`name`を`full_name`へ変えると、mapping情報がなければremoved name + added full_nameになります。自動rename推論をしません。migration側で明示mappingを持つ必要があります。

### 15.5 data ChangeSet

`data::change_set::ChangeEntry`はpath、operation、previous/current、severity、messageを持ちます。operationはAdded/Removed/Updated等で、summaryは件数を集計します。collections audit ChangeSetと名前が同じでもfield modelが違います。

### 15.6 walkthrough 108: pathは構造を保つ

<!-- walkthrough -->
`["user","address","zip"]`のようなsegment列を一つのdot文字列へ早く潰しません。key自体にdotがある場合の曖昧性を避けます。diagnostic表示時だけescape付きでjoinします。

### 15.7 severity/messageはoptional

機械的差分はoperation/valuesだけで成立し、human reviewやmigration policyがseverity/messageを後付けできます。未指定をInfoと自動解釈するかNoneとして保持するかをsummary consumerで確認します。

### 15.8 walkthrough 109: change summary

<!-- walkthrough -->
added、removed、updatedを一件ずつpushし、totalと各countを確認します。severity/messageの有無が件数を変えないことを見ます。empty ChangeSetはzero summaryです。

### 15.9 schema diffからmigrationへ

V12 config migrationはfield追加/削除/型変更をplan stepとbreaking riskへ変えます。本巻のSchemaDiffはproducerです。FieldAttributeを落とすbridgeがあれば、required変更等のriskが失われます。型変換境界をtestします。

### 15.10 walkthrough 110: required変更の伝播

<!-- walkthrough -->
optional→requiredをSchemaDiffで検出し、change set、migration plan、summaryまで追います。追加defaultがあればriskを下げる可能性は上位policyで判断します。diff自体は事実を保存します。

## 16　sampleからschemaを推定する

### 16.1 infer_data_type

JSON null→Any、bool→Boolean、integer JSON number→Integer、それ以外number→Number、string→String、array→List、object→Objectへします。Bytes/Timestamp/Date/Enum/ReferenceはJSON valueだけから自動判定しません。意味的文字列をStringとして扱う保守的推定です。

### 16.2 walkthrough 111: number分類

<!-- walkthrough -->
1、1.5、u64範囲のJSON numberを与え、Integer/Number分類を確認します。serde_jsonが表現できる範囲と`is_i64/is_u64`規則を読みます。文字列"1"はStringです。

### 16.3 arrayの型merge

各要素型をreduceし、空arrayはAnyということです。Integer+NumberはNumber、同型は維持、List同士はitemを再帰merge、Object同士はfield merge、それ以外のconflictはAnyへします。union typeではなく情報を広げます。

```mermaid
flowchart TD
  A["observed type A"] --> M{merge}
  B["observed type B"] --> M
  M -->|same| S["same type"]
  M -->|Integer + Number| N["Number"]
  M -->|List + List| L["merge item"]
  M -->|Object + Object| O["merge fields"]
  M -->|incompatible| X["Any"]
```

### 16.4 walkthrough 112: heterogeneous array

<!-- walkthrough -->
[1,2.5]はList<Number>、[1,"x"]はList<Any>、[]はList<Any>になるか確認します。Anyはunknown/anyの両意味を担うため、later sampleとのmerge規則が情報を狭める場合を読みます。

### 16.5 Any mergeの非対称な情報回復

`(Any,other)|(other,Any)=>other`なのでnullとIntegerを観測するとIntegerへなります。Anyをtop typeと考えるならmerge結果はAnyになるはずだが、ここでは「未観測/unknown」に近いidentityとして扱います。SchemaDataType::Anyの意味がcontext依存します。

### 16.6 walkthrough 113: null-onlyとnull+value

<!-- walkthrough -->
fieldがnullだけならAny、nullと1ならIntegerになります。一方required/nullable flagは別に記録されない可能性があります。型推定がnullability情報を失うことを明示します。

### 16.7 object merge

同名fieldはdata typeをmergeし、片側だけのfieldはそのまま残します。sampleでfield欠落があってもField required defaultはtrueのままになりうります。観測頻度やoptional推定をしていない点は重要な限界です。

### 16.8 walkthrough 114: missing fieldとrequired

<!-- walkthrough -->
sample1にa,b、sample2にaだけを渡し、bがschemaに残りrequired=trueかを見ます。推定schemaをvalidationへ即使うとsample2自身を拒否しうります。required推定にはpresence countが必要です。

### 16.9 top-level non-object

infer_schemaはsample countを増やすが、objectでないsampleはroot fieldへ寄与しません。空sample列だけはdiagnostic error、non-objectだけの非空列はempty schema成功になりうります。API名からtop-level scalar schemaを推定すると期待しません。

### 16.10 walkthrough 115: emptyとnon-object-only

<!-- walkthrough -->
[]は`data.infer.empty_samples` error、[1,2]は名前だけのempty Schemaになるか確認します。後者をerrorにするかはcontract変更です。observed countとobject countを分ける改善案があります。

### 16.11 field orderの決定性

rootはBTreeMapなのでsample input順にかかわらずfield名順でbuilderへ入ります。Object nested fieldsも同様です。schema JSON snapshotが安定します。

### 16.12 walkthrough 116: sample順入替

<!-- walkthrough -->
同じsample集合を逆順にし、型mergeがcommutativeな範囲でschema equalityを確認します。metadata/examplesがない現推定では順序非依存が期待されます。conflict mergeがAny/otherで順序依存しないか真理値表にします。

## 17　data quality ruleとauto-fix

### 17.1 DataQualityRuleはclosureを持つ

name、description、severityと`Fn(&T)->Result<(),QualityViolation>` validator、optional `Fn(T)->Result<T,QualityError>` fixerをBoxで所有します。ruleはSerializeできる宣言値ではなく実行objectです。thread間共有のためclosureはSend+Sync+'staticを要求します。

### 17.2 validateの二重loop

各data itemに全ruleを適用し、checkedはitem×rule、violationsはErr件数、severity_maxは違反ruleの最大値、findingsに詳細を追加します。rule errorでshort circuitせず全件収集します。

### 17.3 walkthrough 117: checkedとviolations

<!-- walkthrough -->
3 items×2 rulesでchecked=6ということです。二ruleが同じitemを拒否すればviolations=2で、違反item数1とは違います。severity_maxが最大rule severityになることを見ます。

### 17.4 QualityViolationとrule metadata

validatorはcode/messageを返し、reportはrule name/severityを組み合わせます。validator自身がseverityを決めないため、同じpredicateを異なるpolicy severityで再利用できます。code naming collisionを避ける必要があります。

### 17.5 auto_fixはrule順に値を変える

各ruleを現在dataへvalidateし、成功ならskip、失敗かつfixerありならdataを置換して次ruleへ進みます。fixerなしなら即errorということです。fix後に同じruleを再validateしないため、fixerが本当に違反を直した保証はないです。

```mermaid
flowchart TD
  D["current data"] --> V["rule validate"]
  V -->|ok| N["next rule"]
  V -->|violation + fixer| F["apply fix"]
  F --> N
  V -->|violation no fixer| E["QualityError"]
  N --> V
```

### 17.6 walkthrough 118: fixer再検証の不在

<!-- walkthrough -->
違反値を別の違反値へ変えるfixerを作り、auto_fixがOkを返すか確認します。現行が再検証しないなら、callerが最後にvalidate_data_qualityを再実行すべきです。改善案は各fix直後または全fix後のverificationです。

### 17.7 rule order dependence

先のfixが後のruleを満たしたり壊したりするため、rule順で結果が変わります。rules slice順がcontractです。fixを繰り返してfixed pointへする実装ではありません。

### 17.8 walkthrough 119: 非可換fixer

<!-- walkthrough -->
trimとminimum-length padding等、順で結果が変わる二fixerを使います。順序をreverseして結果/エラーを比較します。rule dependencyを明示しない自動並べ替えをしません。

### 17.9 fixer error code補完

fixerが空codeのQualityErrorを返すとdefault `data.quality.autofix_failed`を設定します。既存codeは保持します。rule nameとmessageも失いません。

### 17.10 walkthrough 120: empty code only補完

<!-- walkthrough -->
emptyとcustom codeのfixer errorを試し、前者だけ補完されることを見ます。空白だけのcodeをemptyと扱うかはsourceの`is_empty`規則に従います。

## 18　ColumnStatsを近似値として読む

### 18.1 statsのfield

count、optional distinct/min/max/mean/stddev、percentiles、histogram、last_updatedを持ちます。これらが同じsample universeから計算された保証は型だけにはないです。partial statsのmergeを許すためOptionが多いです。

### 18.2 update_statsのcount

入力Valueすべてでcountを増やし、`value.to_string()`をdistinct集合へ入れます。数値だけobserved_numbersへ入れてmin/max/mean/stddev/histogramを計算します。つまりcountは全値、数値統計のdenominatorは数値値だけです。

### 18.3 walkthrough 121: mixed values

<!-- walkthrough -->
[1,"x",2,null]を入れ、count=4、distinct増分4、mean=1.5になることを確認します。meanの分母がcount 4でないです。外部表示にnumeric_countがない点を限界として書きます。

### 18.4 distinctはupdate batchごとの和

既存distinctに今回batch内distinct数をsaturating addします。過去batchと今回batchの重複は検出できないためglobal exact distinctではありません。merge_statsも左右distinctを足します。近似/上限的counterです。

### 18.5 walkthrough 122: batch間duplicate

<!-- walkthrough -->
zeroへ[1,2]をupdate、結果へ[2,3]をupdateするとdistinctが4になりうるが真のdistinctは3です。APIをexact distinctと説明しません。HyperLogLog等のmergeable sketchまたはset stateが必要になります。

### 18.6 mean/stddev updateは既存値を重み付けしない

update時、今回batchのmean/stddevを計算してcolumnへ上書きします。既存count/meanとのオンライン結合ではありません。min/maxは既存と結合します。fieldごとに累積性が違います。

### 18.7 walkthrough 123: incremental mean

<!-- walkthrough -->
batch [0,0]後に[10]をupdateすると真の全体meanは3.33だが、現meanは10になりうります。merge_statsも左右meanを単純平均しcountで重み付けしません。現行値を全期間統計と呼びません。

### 18.8 histogram構築

今回数値batchのmin/maxを4 bucketへ等幅分割し、max値を最後bucketへclampします。全値同一ならwidthをepsilonにします。既存histogramは今回生成で置換されます。percentileはupdateで計算しません。

### 18.9 walkthrough 124: constant values

<!-- walkthrough -->
[5,5,5]で4 bucketを作り、どのbucketへ3件入るか、各min/max labelを確認します。浮動小数epsilonにより表示上ほぼ同一境界ができます。duplicate bucket detectorはlabelとbit patternの組で判定します。

### 18.10 duplicate bucket validation

更新前に既存histogramの同一(label,min bits,max bits)重複を拒否し、生成後にも検査します。NaN payloadや+0/-0は`to_bits`で区別されます。論理的に範囲が重なる別labelは重複と判定しません。

### 18.11 walkthrough 125: duplicateの定義

<!-- walkthrough -->
同label/同境界、別label/同境界、同label/重なるが異なる境界を作り、どれがerrorか確認します。overlap validationとは別機能です。

### 18.12 merge_statsの意味

count/distinctはsaturating add、min/maxはmin/max、mean/stddevは両方あれば単純平均、percentileはright overwrite、histogramは連結、last_updatedはright優先です。統計学的に厳密なdistribution mergeではなくfield-wise combineです。

### 18.13 walkthrough 126: non-associative merge

<!-- walkthrough -->
countの違う三statsを異なる括り順でmergeし、meanが変わりうることを示します。distributed aggregationで任意reduce順を使いません。weighted momentsを保持する改善が必要です。

### 18.14 featureでmetric型/出力が変わる

metrics有効時はdiagnostics `MetricPoint`を使いcount/distinct/min/max/mean/stddevを出します。無効時の軽量型ではcount/distinct/meanだけを出します。feature切替で出力点集合も異なります。compile facadeだけの差ではありません。

### 18.15 walkthrough 127: feature parity

<!-- walkthrough -->
同じColumnStatsをdefaultと`--features metrics`でas_metricし、name/tag/value集合を比較します。min/max/stddev欠落が意図かdriftかを判定します。consumerはfeature-independent schemaを期待してよいか確認します。

### 18.16 data facade lanes

`base_lane`はinference/quality/stats/metric、`advanced_schema_lane`はschema builder/diff/validation型を再exportします。`data/mod.rs`はpublic facadeです。facadeに独自behaviorがない場合も、feature/public ownershipとドキュメント索引としてtargetに含まれます。

## 19　横断ケーススタディ

### 19.1 ケースA: event streamを検査してMapへ集める

sourceは`Iter<Result<(String,Event),ParseError>>`です。filterが不要eventを落とし、mapがkey/valueを整え、`try_collect(MapCollector)`が具体Mapへします。この短い経路に、shared cursor、lazy closure、predicate effect、item error、duplicate key、iterator error、collector auditが現れます。

```mermaid
sequenceDiagram
  participant S as Iter Source
  participant F as Filter
  participant M as Map adapter
  participant B as CollectorBridge
  participant C as MapCollector
  S->>F: Ready(Result item)
  F->>M: accepted item
  M->>B: Result<(K,V)>
  B->>C: push(K,V)
  C-->>B: ok / DuplicateKey
  S-->>B: Finished / Error
  B->>C: finish only on Finished
```

### 19.2 walkthrough 128: ケースAのfailure matrix

<!-- walkthrough -->
parse Err、duplicate key、IterErrorを一つずつ別入力で発生させます。`TryCollectError::Item/Collector/Iter`が対応し、後続sourceが消費されず、finish markerが成功時だけあることを確認します。三failureを一fixtureに混ぜないです。

### 19.3 ケースAのownership

source valueはadapter closureへmoveされ、filterは`&T`でpredicateを呼んだ後accepted valueをそのままmove、mapが新valueへ変換し、collectorがkey/valueをpersistent nodeへmoveします。結果Mapはsource/adapterを保持しません。error時のpartial collectorはdropされます。

### 19.4 walkthrough 129: drop trace

<!-- walkthrough -->
Drop counter付きEventを使い、filtered-out、collected、error後未消費の各itemがいつdropされるか記録します。shared Iter cloneが残れば未消費sourceも残る可能性があります。memory leakと意図的ownership保持を区別します。

### 19.5 ケースB: mutable Tableをsnapshot Mapへ変える

Tableへrecordsを挿入し、update/remove/reinsertを行い、挿入順viewを表示します。その後`table_to_map`でsorted persistent Mapへ変換し、old snapshotとのdiffをaudit change setにします。mutation identity、order、persistent snapshot、diffの四時間モデルを横断します。

### 19.6 walkthrough 130: ケースBの順序表

<!-- walkthrough -->
各operation後にlive storage、physical order queue、public iteration、converted Map keysを表にします。stale EntryIdがpublic viewへ漏れず、Map変換でsortedになることを示します。value updateはupdated、remove/reinsertはold→new diffでvalue同値なら変更なしになりうる点も分けます。

### 19.7 ケースC: persistent snapshotsを比較する

base Mapへ一連のinsertを行い各versionを保存します。branch A/Bへ異なるdeltaを適用し、sharing statsとdiffを取ります。merge_with resolverで競合を解決し、change setをcollector auditへ付けます。version controlに似るが、commit IDやdisk persistenceはないです。

### 19.8 walkthrough 131: ケースCの共有と独立

<!-- walkthrough -->
base key集合の一部node IDがA/Bで共有され、更新path nodeは異なることを確認します。Aを変更してもB/base valueが変わりません。resolverの引数順とmerge結果、added/updated/removed方向を固定します。

### 19.9 ケースD: byte streamをStringへする

byte sourceをStringCollectorへ流します。各pushでUTF-8 stateが進み、invalid lead/continuationならtyped error、正常FinishedならStringとauditを返します。PendingやIterErrorはcollector bridgeで処理されます。一方truncated multi-byte sequenceはfinish panic境界が残ります。

### 19.10 walkthrough 132: ケースDの四終端

<!-- walkthrough -->
正常ASCII、正常4-byte code point、invalid continuation、truncated lead、IterErrorを別fixtureにします。typed InvalidEncoding、panic、IteratorFailureを区別します。offsetとbuffer mutationの順も確認します。

### 19.11 ケースE: sampleからschemaを作り品質修正する

JSON object samplesからschemaを推定し、期待schemaとdiffします。data recordsへquality rulesを適用し、findingsを得ます。auto-fix後に再validationし、ColumnStatsを更新、metric pointsへ変換します。inference、declaration、validation、repair、observationは別段階です。

```mermaid
flowchart LR
  J["JSON samples"] --> I["infer_schema"]
  I --> S["inferred Schema"]
  E["expected Schema"] --> D["SchemaDiff"]
  S --> D
  J --> V["validate quality"]
  V --> F["auto_fix"]
  F --> V2["re-validate"]
  V2 --> C["ColumnStats"]
  C --> M["MetricPoint"]
```

### 19.12 walkthrough 133: ケースEで推定を真実と呼ばない

<!-- walkthrough -->
一部sampleに欠けるfield、null、integer/number混在を入れます。推定required/nullabilityの限界をexpected schema diffで可視化します。auto-fix後に必ず再validateし、statsのincremental mean/distinctがexactでないことを注記します。

### 19.13 ケースF: infinite sourceをshort-circuitする

`Iter::repeat`またはunfold無限列にfilter/map/any/findを適用します。下流条件が満たされた時点でreturnし、pipelineをdropします。collect/fold/all(always true)との終了性が違います。lazinessは無限dataを扱える可能性を与えるが、terminal選択が停止性を決めます。

### 19.14 walkthrough 134: ケースFの消費件数

<!-- walkthrough -->
1から増えるunfoldにmap×2、filter divisible by 7、find >50をつなぎ、source/transform/predicate call countを測ります。期待値と未消費後続を示します。cloneした共有Iterが残る場合、find後のcursorから続行できるかも見ます。

### 19.15 共通pipeline

六ケースは、ownerを持つsource→step transition→adapter/gate→concrete builder→value+observation→snapshot/diff/cleanupという同じ形を持ちます。collectionごとのAPIを暗記するより、各段階のtypeとfailureを探す方が新機能を読めます。

### 19.16 walkthrough 135: 新collectorをpipelineへ置く

<!-- walkthrough -->
QueueCollectorを追加すると仮定し、source item、ordering、capacity、duplicate、push failure、finish value、Stage/effect/audit、IterError conversion、FFI/export、testを表にします。structとpushだけ作って完了にしません。

## 20　43 targetのソースアトラス

このアトラスはファイル一覧ではなく、症状や変更から最初のownerを選ぶ索引です。各項目で責務、重要な不変条件、次に読む隣接先を示します。

### 20.1 collections facadeとpersistent owner

- `collections/mod.rs`はpersistent/mutable/audit bridgeを公開するfacadeである。独自algorithmを探すより、re-exportされた型のownerへ降りる。feature/cfgによるsurface差を確認する。

- `collections/persistent/mod.rs`はarena、list、btreeのmodule graphと公開境界を持つ。List/Map/Setのconsumerがprivate node型へ依存しないようにする。

- `collections/persistent/arena.rs`はnodeを`Arc`で所有しstorageへ登録する。node allocation、arena clone、pointer identity、poison、到達不能node保持を読む入口である。

- `collections/persistent/list.rs`はarena/root/len、FingerTreeNode、balanced build、push/concat、iterator、sharing statsを所有する。値順、旧snapshot、tree depth、Clone境界が焦点になる。

- `collections/persistent/btree.rs`はPersistentMap/Set、LLRB node/rotation/color/size、diff/merge、sharing statsを持つ。key orderとinsertion orderを区別し、audit bridgeへ接続する。

### 20.2 collections auditとmutable owner

- `collections/audit_bridge.rs`はMap/Setのold/newをadded/removed/updated ChangeSetへする。JSON round-trip、kind、summary、deterministic orderを読み、data ChangeSetと混同しない。

- `collections/mutable/mod.rs`はCell/Ref/Table/VecとEffectful wrapperを再exportする。public型名と実file ownerの索引である。

- `collections/mutable/cell.rs`は`UnsafeCell<T:Copy>`とEffectfulCellを持つ。referenceを外へ出さないこと、unsafe `Send`と明示的な`!Sync`契約、mutation/cell markerが高リスク点である。

- `collections/mutable/ref.rs`は`Arc<RwLock<T>>`、read/write guard、BorrowError、capability/effect/rc wrapperを持つ。conflict、poison、single-owner回収、Dropを追う。

- `collections/mutable/table.rs`はfixed-seed storage、EntryId order queue、TableIter、EffectfulTable、CSV loadを所有する。update/remove/reinsert、stale queue、insertion order、Map変換が焦点である。

- `collections/mutable/vec.rs`はRuntimeVec/EffectfulVec、capacity/reserve、slice/iter、List変換、collector接続を持つ。allocation failureとmemory accountingを読む。

- `collections/mutable/vec/error.rs`はreserve/capacity failureの分類とdiagnostic変換を担う。標準`TryReserveError`の情報をどこまで保持するか確認する。

### 20.3 iterator facade、source、adapter

- `prelude/mod.rs`はensure/generator/iter/collectors/asyncを公開するprelude facadeである。高位APIのownerを探す入口として使う。

- `prelude/generator.rs`はFnMut stepper、done、last value、resume/Iteratorを持つ。stackful coroutineではない最小generatorである。

- `prelude/ensure.rs`はguard metadata、diagnostic、EnsureError builder、lazy ensure helpersを持つ。collection pointer/Stage guardを共通診断へする。

- `prelude/async.rs`はFuture/AsyncStream/Task/TaskScopeのprelude型surfaceである。scheduler mechanismはruntime execution ownerへ委ねる。

- `prelude/iter/mod.rs`はiter submoduleのfacadeで、base/generator/adapter/terminal/try/ffiを束ねる。独自stateを持たないか確認しownerへ進む。

- `prelude/iter/base_lane.rs`はIter/IterCore/IterState/IterSource/IterSeed/IterStep、Stage/effects、driver、buffer/errorを所有する。共有cursor、Mutex、Pending、error normalizationが中核である。

- `prelude/iter/generators.rs`はfrom_list/persistent/result/fn/generator、once/repeat/unfold/try_unfold/rangeを実装する。termination、error loss、overflow、ownershipを読む。

- `prelude/iter/adapter_lane.rs`はadapter共通plan/buildを持つ。上流metadataとdriverを新Iterへ移し、source label/Stage/effectを設定する。

- `prelude/iter/adapters/mod.rs`は個別adapterを公開し、`adapters/map.rs`はReady値の遅延変換、`adapters/filter.rs`はpredicate loop、順序、effect counterを担う。

### 20.4 terminalとcollector protocol

- `prelude/iter/terminal_lane.rs`はcollect/fold/reduce/all/any/find/try_fold/try_collectを所有する。short circuitとIterError時のpartial/fallback resultを読む。

- `prelude/iter/try_collect.rs`はCollectorBridgeでpush/finalize/error auditを繋ぐ。Item/Collector/Iter errorの境界とfinish一回性が焦点である。

- `prelude/iter/ffi.rs`はiteratorのABI/export witnessである。Rust semanticsとcompiled/native symbol routeを分け、後続巻へ接続する。

- `prelude/collectors/mod.rs`はcollector facade、`shared_audit_lane.rs`はCollectOutcome、Stage/effect/marker/audit、Collector trait、CollectError、I/O diagnosticを所有する。全具体collectorのcontract ownerである。

- `prelude/collectors/first_gate_lane.rs`はMap/List/Setとmap_from_iter/pairs、vec_to_list、map_keysをまとめる。canonical std.collectionsのRust first-gateであり、compiled route成功とは別である。

- `prelude/collectors/extension_lane.rs`はTable collector、table_to_map、table_load_csv diagnostic bridgeを公開する。order-changing conversionとI/O failureを読む。

### 20.5 concrete collector

- `prelude/collectors/list.rs`はListCollectorのpush_back/finish/memory auditを持つ。capacity no-opとskewed tree可能性を確認する。

- `prelude/collectors/map.rs`はPersistentMap collector、duplicate rejection、entry memory、empty diff auditを持つ。FromIteratorのlast-write-winsと区別する。

- `prelude/collectors/set.rs`はPersistentSet collector、duplicate policy、change auditを持つ。集合のdedup semanticsと入力品質policyを読む。

- `prelude/collectors/table.rs`はinsertion-order Table collectorとduplicate/update policyを担う。Map collectorと同じpairsで比較する。

- `prelude/collectors/vec.rs`はfallible reserveを持つRuntimeVec collectorである。reservation/push/finishのmemory markerを追う。

- `prelude/collectors/string.rs`はbyte bufferとincremental UTF-8 validatorを所有する。invalid byte、truncated finish、reserve panic、Unicode boundaryが焦点である。

- `prelude/collectors/numeric.rs`はf64 RuntimeVec collectorとnumeric/metrics接続を持つ。NaN等をvalidationしないcontainer builderである。

### 20.6 data owner

- `data/mod.rs`はschema/change/qualityのpublic facade、`base_lane.rs`はinference/quality/stats/metric再export、`advanced_schema_lane.rs`はschema builder/diff型の再exportである。facadeとalgorithm ownerを区別する。

- `data/schema.rs`はSchema/Field/ValidationRule builders、recursive SchemaDataType、SchemaDiff/FieldChangeを所有する。builderがsemantic validationを自動実行しない点を読む。

- `data/change_set.rs`はpath付きChangeEntry、operation/severity/message、summaryを持つ。collections audit ChangeSetとは別domainである。

- `data/quality_stats.rs`はsample inference、quality validate/fix、ColumnStats update/merge、histogram、feature別metricを持つ。approximate/non-associativeな統計境界を明記する。

### 20.7 walkthrough 136: アトラスから逆引きする

<!-- walkthrough -->
「collect_mapで同じkeyが突然error」という症状ならMap treeでなくMapCollector duplicate policyから入り、first-gate/terminal/sourceへ遡ります。「Map::from_iterは成功」と両立します。ownerを誤ると正しい別constructorを変更してしまいます。

## 21　試験コードを不変条件の実証として読む

### 21.1 collection testの三層

第一層は値の等価性、第二層は構造/所有不変条件、第三層は観測と失敗です。`to_vec()==expected`だけでは旧snapshot、node sharing、balance、guard lifetime、effect/auditを証明しません。各data structureに必要な層を選びます。

### 21.2 arena lifetime test

arenaからpointerを作り、arena clone、pointer clone、元owner dropを組み合わせます。payload Drop counterで最終所有者まで解放されないことを確認します。strong_count exact値は一時cloneに左右されるので、必要な下限と最終dropを主にします。

### 21.3 walkthrough 137: arena leakと設計保持を分ける

<!-- walkthrough -->
同じarenaへ100 nodeをallocしrootから到達しないpointerをdropしてもpayloadがarena存続中dropされない現契約を確認します。arena drop後に全件dropされます。これをleak test failureではなくarena lifetime policyとして記録し、長寿命arenaのmemory riskを別に測ります。

### 21.4 List property

任意vectorからListを作り、to_vec round-trip、len、push front/back、concat、map/foldを標準Vec modelと比較します。snapshot old valueも毎操作後に確認します。sequence generatorはempty、singleton、偏ったpush、concat treeを含めます。

### 21.5 walkthrough 138: model-based List test

<!-- walkthrough -->
操作列をVecとListの双方へ適用し、各stepでsequence/lenを比較します。Listだけのsharing statsは追加assertionにします。property testが失敗した操作列を縮小できればtree bugを再現しやすいです。

### 21.6 tree depthとstack safety

push_backを繰り返したListが片側へ深くなるなら、iteratorがrecursiveかexplicit stackかを確認します。dropもArc treeの再帰dropでstackを使う可能性があります。極端Nのstress testはmemory/time上限を設けます。

### 21.7 walkthrough 139: skewed List

<!-- walkthrough -->
数万件をpush_backし、iterationがstack overflowせず順序を保つか、depth/時間を測ります。通常unitには小Nを置き、大N benchmark/stressを別にします。結果をbalanced tree保証へ一般化しません。

### 21.8 LLRB invariant checker

private test helperでBST order、root black、right-redなし、red nodeのred childなし、全root-leaf black height一致、stored size一致を再帰検査します。public get/keys testだけより強いです。

### 21.9 walkthrough 140: permutation insert

<!-- walkthrough -->
ascending、descending、zigzag、random seed固定のkey列をinsertし、各stepでinvariant checkerを通します。最後だけでは途中snapshotの破損を見逃します。旧rootもcheckerへ通します。

### 21.10 Map modelとduplicate policy

PersistentMapはBTreeMap modelとlast-write-winsで比較します。MapCollectorはduplicate時errorになる別modelを使います。同じtest helperで期待を共有しません。merge resolverは非対称関数で引数順を試します。

### 21.11 walkthrough 141: diffのoracle

<!-- walkthrough -->
old/new BTreeMapから独立にadded/removed/updated集合を作り、collections ChangeSetと比較します。production diff関数をexpected生成に再利用しません。item順はsorted contractならsequenceとして比較します。

### 21.12 Cell safety testの限界

single-thread get/set testは値behaviorを示すがthread共有の可否を証明しません。現行版はnegative compile modelを`assert_not_impl_any!(Cell<u64>: Sync)`で固定し、`Send`と値behaviorを別assertionで守ります。data raceを通常testで起こして成功/失敗を期待してはいけません。

### 21.13 walkthrough 142: unsafe impl evidence ledger

<!-- walkthrough -->
unsafe `Send`の安全性前提、所有権移送後に古いownerを使えないこと、同時set/getを型が禁止すること、内部同期がないことを文書化します。`!Sync` assertionと全access methodの監査を組にし、将来`Sync`を再導入するdiffを高リスクreviewへ上げます。

### 21.14 Ref conflict/poison test

read guard中try write、write guard中read、clone owner、panic中write、into_innerを分けます。blocking borrowを同threadでdeadlockさせず、try APIまたは別thread/barrierを使います。diagnostic code/metadataもassertします。

### 21.15 walkthrough 143: poison fixture cleanup

<!-- walkthrough -->
専用threadでwrite guard取得後panicしjoin errorを期待、そのRefへborrowしてPoisonedを確認します。test runner全体のpanicではありません。poisoned valueを次testへ共有しません。

### 21.16 Table state-machine test

modelはlive `IndexMap`相当の挿入順で、insert update、remove、reinsert、clearをrandom操作します。public len/get/iteration/into_entries/to_mapを比較します。内部queue長はprivate helperでstale蓄積を測ります。

### 21.17 walkthrough 144: EntryId wraparound

<!-- walkthrough -->
EntryId counter型とincrement policyを確認します。実際に最大回操作せず、test-only初期値を最大付近にできるならwrap/reuseを試します。generation再利用でstale queueがliveと誤一致しないかを見ます。

### 21.18 RuntimeVec allocation failure

push正常値だけでなくtry_reserve capacity overflow、zero additional、ZST、shrink、List変換を試します。実OOMを起こさずoverflow branchを使います。effect accountingはlogical operationとcapacityを別expectedにします。

### 現行補足――2026-08-23追補――公開意味論と性能証拠

公開MIRではMapのキー昇順・同一キー更新、Setの重複排除・昇順、有限List起点Iterのmap/filter/take/fold、List/Map/Set collectorを選定範囲として実行します。runtime FFIの永続構造測定は別に、List 100,000件でpeak/input 1.7158、Map 50,000件で1.3903、両scenarioの平均再利用率1.0000を記録したということです。これは測定scenarioの証拠であり、公開MIRのvector表現や任意入力の計算量保証ではありません。Vec/Table/Cell/Refの公開MIRはdeferredです。

<!-- rfcpeh-current-edition-20260824 -->

### 21.19 walkthrough 145: reserve failureの非変更性

<!-- walkthrough -->
既存[1,2]のVecへ失敗するtry_reserveを行い、len/contentが変わらないことを確認します。effectful wrapperがfailureを成功reservationとして記録しないかも見ます。

### 21.20 iterator model test

Ready/Pending/Finished/Errorのscripted driverを作り、next_step、next、drain、terminalごとの応答をtableで固定します。Pending永続はbounded stepsで調べ、hangさせません。shared clone interleaveも含めます。

### 21.21 walkthrough 146: terminal behavior matrix

<!-- walkthrough -->
各terminalにReady列の途中Errorを入れ、fold/reduce/all/any/find/try_fold/collect/try_collectのreturnを記録します。現行のpartial/fallbackとtyped errorを区別します。このmatrixは将来error semanticsを統一する際の互換性資料になります。

### 21.22 lazy adapter test

closure call counterとDrop counterでconstruction時zero、pull時必要分、short circuit後未評価を確認します。filterは一stepで複数predicateを呼びます。Pending/Errorでclosureを呼びません。

### 21.23 walkthrough 147: adapter chain order

<!-- walkthrough -->
map(f)→filter(p)とfilter(p)→map(f)でcall count/side effect順が違うことをevent vectorへ記録します。optimizerが勝手に順序を交換できません。pureと証明された場合だけfusion/reorderを検討します。

### 21.24 range boundary

正負/zero step、inclusive end、start/end逆転、i64境界を少数stepで試します。overflow fixtureをcollectしません。known repeating behaviorをignoredにせず、bounded observationとしてtest可能です。

### 21.25 walkthrough 148: timeoutではなくstep bound

<!-- walkthrough -->
overflow rangeから3回next_stepし同値反復をassertするnegative/known behavior testを作ります。timeoutで「終わらない」を測るより決定的で速いです。修正時は期待をFinished/Errorへ更新します。

### 21.26 collector protocol mock

new/push/reserve/finish/iter_errorのcall countと受取値を記録するmock collectorを用意します。Finishedだけfinish、push errorで停止、IterErrorでiter_error、Pendingで再pollを確認します。finishがself consumeなのでstateをArc logへ外出しします。

### 21.27 walkthrough 149: failure後の後続消費

<!-- walkthrough -->
三件sourceで二件目pushを失敗させ、三件目driver callがないことを確認します。partial collector Dropが一回、finish zero、error audit一件であるべきかをcontractにします。

### 21.28 concrete collector cross-test

同じsequenceをList/Vec、pairsをMap/Table、valuesをSetへ流し、順序/duplicate/memory markerの違いを比較します。共通traitだから同一semanticsと仮定せず、差を意図的にtest名へ出します。

### 21.29 walkthrough 150: audit kind copy-paste検出

<!-- walkthrough -->
各finish/errorのaudit.kind/display/sourceをparameterized testで照合します。value assertionだけではSetCollectorがMap kindを記録するcopy-paste bugを見逃します。

### 21.30 UTF-8 differential test

短いbyte列を生成し、push+finishの受理結果を`std::str::from_utf8`と比較します。ただしtruncated sequenceでfinish panicする現行APIをcatchし、typed rejection/panicを別分類にします。全Unicode scalar boundaryの固定fixtureも持ちます。

### 21.31 walkthrough 151: invalid prefix後のbuffer

<!-- walkthrough -->
valid prefix+invalid byteでerror offset、bufferにinvalid byteがないことを確認します。validator stateとbuffer prefixが再利用可能かは別assertionにし、error後aborted contractならfinishしません。

### 21.32 schema builder/diff test

builder defaults、duplicate overwrite、recursive types、serde round-trip、added/removed/changed attributeを試します。field順はBTreeMapでcanonicalになります。well-formed validationがない項目は「作成可能」を「有効」と呼びません。

### 21.33 walkthrough 152: serde missing default

<!-- walkthrough -->
required/rules/metadata等を省いた古いJSONをdeserializeしbuilder defaultと比較します。serialization後にdefault fieldが明示されるかも見ます。schema evolutionに影響します。

### 21.34 inference property

sample順を変えてschemaが等しいこと、同型mergeのidentity、Integer/Number widening、conflict→Any、null+typeの回復をtruth tableで試します。missing field required問題はexpected limitationとしてfixture化します。

### 21.35 walkthrough 153: inference自己検証

<!-- walkthrough -->
推定schemaで元sample全件をvalidateできるかというpropertyを考えます。required/nullabilityのため失敗するなら、推定器の目標を「最小field/type概観」に限定するかalgorithmを改善します。目的をtestで明示します。

### 21.36 quality rule test

checked/violations/severity_max/findings、fixerなし、fixer failure code補完、rule order、fix後再validationを分けます。closure side effectを使いcall countを固定します。parallel実行は現実装にないです。

### 21.37 walkthrough 154: auto-fix原子性

<!-- walkthrough -->
最初のfix成功、二番目failureの場合、functionはErrだけを返し途中dataを返しません。内部dataはdropされます。rollback/partial resultが必要ならreturn型変更が要ります。transactionalと呼びません。

### 21.38 stats oracle

single batchでは独立計算でcount/min/max/mean/population stddev/histogramを比較できます。複数update/mergeでは現行approximationを明示的expectedにし、真の統計との差も別test/reportにします。

### 21.39 walkthrough 155: weighted mean regression

<!-- walkthrough -->
count1/mean10とcount9/mean0をmergeし、現行5と真の1を比較します。改善時にweighted formulaへ変わるbehavior changeを可視化します。既存consumerがapproximationに依存する可能性も調べます。

### 21.40 feature matrix

default、metrics、numeric（metricsを含む）でcompile/testし、as_metric outputとcollect_numeric gateを確認します。featureによりtest件数/公開型が変わるため、結果を単純加算しません。

### 21.41 walkthrough 156: feature-off compile surface

<!-- walkthrough -->
metrics無効時のlightweight ColumnMetricPoint fieldsと有効時diagnostics MetricPoint APIをconsumer fixtureでcompileします。共通で使える最小surfaceを特定します。numeric無効時に`collect_numeric`が存在しないことも明示します。

### 21.42 compiled/native evidenceの分離

runtime lib unit、frontend typecheck、backend IR publish、native link/runは別の証拠です。`iter.collect_list`既知route欠落によりcompiled first-gateが止まっても、Rust collector testは独立に成功しうります。逆も同じです。

### 21.43 walkthrough 157: evidence ledger

<!-- walkthrough -->
行にRust unit、frontend MIR、backend publish、native symbol/link、artifact runを置き、pass/fail/unverifiedとcommit/logを記します。一行の「collections tests pass」で五層を埋めません。

## 22　障害を値・state・観測の層へ切り分ける

### 22.1 「古いListまで変わったように見える」

まずT自身がinterior mutableか、List nodeが変わったかを分けます。persistent collectionはnode/rootを不変にしても、要素が`Arc<Mutex<_>>`等なら共有payload内部は変わりうります。`to_vec`がTをcloneしてもdeep immutableになるとは限りません。

### 22.2 walkthrough 158: payload aliasを調べる

<!-- walkthrough -->
要素をplain integerとshared Refに分けます。List push後に新List側のRef内容を変え、旧Listからも見えるならpayload sharingでありtree mutationではありません。node ptr_id、payload identity、値を三つに分けて記録します。

### 22.3 「List操作が急に遅い」

construction pathを確認します。`from_vec`はbalanced build、ListCollectorはpush_back連鎖、mapは全node再構築、to_vecは全要素cloneです。N、tree depth、T clone cost、arena保持node数、audit計算を測ります。persistentという語だけでO(1)を期待しません。

### 22.4 walkthrough 159: profileをoperationへ分解する

<!-- walkthrough -->
source generation、collector push、finish、to_vec、dropを別timerにします。finish時のchange set/auditが支配していればtree algorithmを直しません。node countとpayload bytesを別metricにします。

### 22.5 「Map lenだけ壊れる」

keys/getが正しいのにlenが違う場合、LLRB node size metadata、rotation/build_nodeを優先します。inserted booleanとroot blackeningも確認します。value replacementでlenが増えるならEqual branchのflagです。

### 22.6 walkthrough 160: 最小rotation sequence

<!-- walkthrough -->
3,2,1または1,2,3の短いinsertでrotationを発生させ、各node sizeを出します。大きなrandom treeから始めず、最初にmetadataがずれるstepを特定します。

### 22.7 「Mapがduplicateを上書きした／拒否した」

どのconstructorを使ったかを見ます。PersistentMap::insert/FromIteratorはreplacement、MapCollector/map_from_iter/collect_mapはstrict duplicate errorです。同じ型の異なるingestion policyであり、片方をbugと決めません。

### 22.8 walkthrough 161: call-site contract

<!-- walkthrough -->
callerがconfiguration等でduplicateを拒否すべきか、eventのlatest-winsかを決め、適切なconstructorを選びます。API renameやpolicy enumで明確化する案もあります。既存behaviorを一律統一する前に利用者を調査します。

### 22.9 「Refが時々Poisonedになる」

Poisonedは現在borrow競合ではなく、過去にwrite guard中panicした証拠です。panic site、thread join、guard lifetimeを探します。poisonをunwrapして値を使う前にinvariantが破損していないか判断します。

### 22.10 walkthrough 162: source chainを残す

<!-- walkthrough -->
BorrowError→GuardDiagnostic変換でPoisoned/Conflict/CapabilityDenied分類、operation、Ref identity相当を保存します。panic payloadの秘密はsanitizeします。単に「borrow failed」にしません。

### 22.11 「Tableの順序に古いkeyが出る」

TableIterのEntryId一致、remove/update/reinsert時のID発行、queue stale skipを確認します。storage valueは正しいがiterationだけ壊れるなら二索引不整合です。to_map sorted outputでは再現しない可能性があります。

### 22.12 walkthrough 163: operation logを縮小する

<!-- walkthrough -->
insert/update/remove/reinsertのrandom failure sequenceをdelta debuggingし、最小操作列へします。各stepでstorage ID、queue record、public outputを出します。hash seedではなくfixed seedを維持します。

### 22.13 「Vec reserve後にmemory metricが大きすぎる」

mem_bytesがlive allocationかcumulative requested bytesかを確認します。with_capacityとpush/reserveが同じcounterへ足されます。`size_of<T>`、ZST、allocator over-allocationもあります。capacity APIのcorrectnessとmetric semanticsを分けます。

### 22.14 walkthrough 164: three memory quantities

<!-- walkthrough -->
logical payload=len×size、reserved lower-bound=capacity×size、accounted cumulative=effect mem_bytesを並べます。どれをdashboardが使っているか確認し、label/unitを改善します。

### 22.15 「iteratorが途中で終わる」

consumerが`next()`/IntoIteratorか`next_step`/collectorかを見ます。Pending/ErrorはOption Noneへ潰れます。from_resultはErrをemptyへし、try_unfoldもErrをFinishedへします。filterが全件落とした正常終了も候補です。

### 22.16 walkthrough 165: last observed step

<!-- walkthrough -->
debug driverでReady/Pending/Finished/Errorを記録し、どのadapter/terminalで変換されたか追います。Option surfaceだけのログでは原因が分かりません。Stage/effect snapshotのsource labelも併記します。

### 22.17 「collectがCPUを使い続ける」

無限source、range overflow、永続Pending busy loop、filterが永久にtrue要素を見つけない、terminalがshort-circuitしない、の候補があります。thread stackとdriver state/poll countを採ります。collector内部のpushが進んでいるかを見ます。

### 22.18 walkthrough 166: progress vector

<!-- walkthrough -->
source polls、Ready count、Pending count、predicate calls、collector pushes、finish countを一定intervalで採ります。Pendingだけ増えるならwake問題、Ready/pushが増えるなら無限source、predicateだけ増えpush zeroならfilter条件です。

### 22.19 「fold結果は出るがデータが足りない」

IterError時partial accumulatorを返す現契約を疑います。fold/try_fold/reduce/all/any/findはerror-aware collectと異なります。upstream driver error auditが残るか確認します。完全性が必要な処理でinfallible terminalを選びません。

### 22.20 walkthrough 167: complete flagの設計案

<!-- walkthrough -->
`TerminalOutcome<T>{value,complete,error,audit}`またはfallible variantを提案し、既存simple APIをcompat wrapperにします。errorをfalse/Noneへ潰す既存利用者への影響を列挙します。

### 22.21 「StringCollectorがfinishでpanicする」

最後のbyteがmulti-byte sequence途中ではないかを見ます。push時にleadは有効なのでOkだがpendingが残ります。error後collectorを再利用してbuffer/validatorがずれた場合も候補です。panic sanitizerの有無でsurfaceが変わります。

### 22.22 walkthrough 168: byte offsetを採る

<!-- walkthrough -->
入力全体を文字列へlossy変換せずhexとoffset、validator pending/rangeを採ります。秘密dataならprefix/hashにします。typed InvalidEncodingとfinish panicを分類します。

### 22.23 「schema推定が厳しすぎる」

missing fieldでもrequired=true、null+typeでnullabilityを失う、top-level scalarを無視する点を確認します。推定schemaの目的がoverviewかvalidation-readyかを決めます。sample数/presence countを持たない現型ではoptional推定できません。

### 22.24 walkthrough 169: presence profile

<!-- walkthrough -->
fieldごとにobserved object countとpresence countを別途計測し、presence<objectsならrequired=falseとする案を試します。nullabilityはnull countを持ちます。既存SchemaDataTypeにNullableがないため表現変更も必要です。

### 22.25 「統計をmergeしたらmeanが変」

merge_statsはcount-weightedでなく二meanの単純平均、updateは既存meanへ今回batchを結合せず上書きします。distributed exact mergeを期待しません。count/sum/M2等のsufficient statisticsが必要です。

### 22.26 walkthrough 170: provenance付きstats

<!-- walkthrough -->
各statsにsample count/window/sourceを関連付け、merge方法を選びます。現ColumnStatsだけではmeanがどのwindowのものか分かりません。last_updatedだけでdataset identityを代替しません。

### 22.27 「metrics featureでpointが消える／増える」

cfg別as_metric実装を比較します。default lightweightはcount/distinct/mean、metrics版はmin/max/stddevも出します。consumerのfeature構成、binaryにlinkされたruntimeを確認します。data欠落とは限りません。

### 22.28 walkthrough 171: schema contract test

<!-- walkthrough -->
metric namesをfeatureごとにsnapshotし、共通必須集合とoptional集合を定義します。dashboardはoptional point不在をzeroと解釈しません。feature metadataをexportする案もあります。

### 22.29 「Rust testは通るがcompiled sampleがlinkしない」

canonical ID、backend direct route、sanitized fallback symbol、native export名を比較します。`iter.collect_list`の既知traceと同様、Rust functionの存在はsymbol table接続を保証しません。frontend/MIR、backend publish、linkのどこで止まるかを見ます。

### 22.30 walkthrough 172: symbol四点照合

<!-- walkthrough -->
source canonical spelling、MIR StdApiId/identifier、LLVM callee、archive exported symbolを並べます。最初の不一致を修正対象にします。Rust collector codeを無関係に変更しません。

## 23　変更を一つのvertical sliceとして進める

### 23.1 persistent collection operation追加

public method、node algorithm、metadata/invariant、iterator/order、sharing stats、facade、collector/first-gate、audit diff、tests、frontend/native境界を確認します。旧snapshot不変性を最初の受入条件にします。

### 23.2 walkthrough 173: Map remove追加の設計

<!-- walkthrough -->
LLRB deletionはinsertより複雑で、move-red-left/right、root color、size、path copyが必要になります。単にBTreeMapへ変換して戻す実装はcorrectでもsharing/performanceが変わります。仕様と段階的実装を決めます。

### 23.3 mutable collection追加

identity、borrow/thread model、mutation API、error、effect、conversion、Drop、FFI representationを先に定めます。UnsafeCellを使う場合はsafe API不変条件とSend/Sync証明を別記録にします。

### 23.4 walkthrough 174: Queue追加

<!-- walkthrough -->
VecDeque owner、push/pop/front、iteration order、capacity、empty error、EffectfulQueue、QueueCollector、List/Vec変換を一式にします。native queueがなければRust-only availabilityを明示します。

### 23.5 iterator source追加

IterDriverがReady/Pending/Finished/Errorをどう返すか、ownership、Send+'static、Stage/capability、effect、termination、cancel/dropを定めます。Option constructorでerrorを失わないようsource型を選びます。

### 23.6 walkthrough 175: file-line source

<!-- walkthrough -->
blocking I/Oならio/io_blocking capability/effect、read errorをIterError拡張、file handle Drop、line UTF-8、Pending不使用を設計します。text/IO巻のownerへ委譲し、iterator coreへparserを埋めません。

### 23.7 adapter追加

上流をmove、metadata snapshot、Stage/effect更新、Ready/Pending/Finished/Errorの全arm、closure call timing、short circuit、Dropを実装します。map/filterのcopy-pasteでkind/source labelを間違えません。

### 23.8 walkthrough 176: take adapter

<!-- walkthrough -->
remaining countをclosure stateに持ち、zeroなら上流をpollせずFinished、N件後Finishedとします。infinite sourceを安全にcollectできます。N overflowはなく、effect/Stage、shared clone semanticsをtestします。

### 23.9 terminal追加

IterErrorを返すかfallbackにするかを明示し、Pending policy、short circuit、partial result、audit mergeを決めます。既存infallible terminalとの一貫性だけでerrorを捨てません。

### 23.10 walkthrough 177: fallible find

<!-- walkthrough -->
`try_find -> Result<Option<T>,IterError>`を追加するならpredicate自体のerrorも必要か検討します。`TryFindError<Predicate,Iter>`でoriginを分けます。既存findはcompat wrapperにできるがsilent fallbackをdocumentします。

### 23.11 collector追加

kind/profile、new/capacity/push/reserve/finish/iter_error、duplicate/order/encoding、memory marker、CollectOutcome/diagnostic、first/extension facade、terminal helper、feature/FFIを更新します。finish時だけ計算する観測がerror pathで欠けることも考えます。

### 23.12 walkthrough 178: HistogramCollector

<!-- walkthrough -->
bucket定義、boundary inclusion、NaN、duplicate label、overflow、finish normalization、stats integrationを決めます。CollectorKind::Histogramが既にあることを実装完成とみなさず、concrete targetとtestを確認します。

### 23.13 SchemaDataType追加

enum variant、serde tag、builder、equality/merge inference、diff、validation、migration、display/docs、old reader compatibilityを更新します。DateTime等をStringから推定するなら誤判定policyが加わります。

### 23.14 walkthrough 179: Nullable追加

<!-- walkthrough -->
`Nullable{inner}`またはField flagの選択、null-only/merge、requiredとの直交、serde schema、existing Any semantics、migration riskを整理します。inference sampleを再検証します。

### 23.15 quality rule追加

declarative ValidationRuleKindとclosure DataQualityRuleのどちらへ置くかを決めます。前者はserialize可能、後者はruntime executableです。code/severity/message、auto-fix idempotence/orderを設計します。

### 23.16 walkthrough 180: uniqueness rule

<!-- walkthrough -->
一item validatorだけではdataset全体uniqueを判定できません。stateful closure、pre-pass、collectorのduplicate policyのどこがownerか決めます。parallel/shared stateとmemoryを考慮します。

### 23.17 stats merge改善

count、numeric_count、sum、M2、distinct sketch、mergeable histogram等のsufficient stateを追加し、旧serialized ColumnStatsとのcompatibilityを保ちます。表示field mean/stddevだけから正確mergeは復元できません。

### 23.18 walkthrough 181: Welford merge

<!-- walkthrough -->
左右count/mean/M2からcombined mean/varianceを計算し、single-pass oracleと比較します。empty/one item、巨大値、NaN policyを決めます。旧statsはM2不在なのでapproximate/unknownとして扱います。

### 23.19 native/compiled route追加

Rust public facadeとは別にcanonical API manifest、backend route、wrapper signature、native export、allocator/handle ownership、link/run smokeを更新します。RustとC container representationを一致させる必要はないがobservable semanticsを定めます。

### 23.20 walkthrough 182: collect_list route修正の受入

<!-- walkthrough -->
frontend type/MIR、backend callee publish、archive symbol、runtime list values、order、error/effect/auditのどこまで修正scopeに含むか明示します。symbolが解決しただけでcollector semantics完了としません。

### 23.21 change checklist

owner/時間モデル、旧値、identity、order、error origin、Stage/capability/effect、audit/metric、memory、feature/target、ABI、test/evidence、docsを確認します。該当しない項目は理由を書きます。

### 23.22 walkthrough 183: 小変更でchecklistを使う

<!-- walkthrough -->
CollectError kind一つ追加でもIntoDiagnostic、audit metadata、terminal conversion、golden、consumer match、FFI discriminant相当を確認します。diff行数よりcontract影響で範囲を決めます。

## 24. 設計を別の形にすると何が変わるか

ソースコードを深く理解するには、現に書かれている実装を読むだけでなく、「別の実装でも同じ契約を満たせるか」を考えるのが有効です。代替案との比較は現実のコードが偶然そうなっている部分と、利用者に観測される契約とを分離します。ここでは改修を提案すること自体を目的としません。現在の選択が守っている性質、引き受けている制約、変更時に壊れ得る境界を明らかにします。

### 24.1 iterator cursorを共有しない設計

現在の`Iter<T>`は`Arc<Mutex<IterState<T>>>`をcloneします。clone後の二つのhandleは同じcursorを進めます。この選択なら、複数のconsumerへ同じstreamを安全に「分配」できるように見えるが、各consumerがどのitemを得るかは呼び出し順に依存します。`Clone`という一般的な名前から独立cursorを想像した読者には意外な契約です。

代替案Aは、clone時にstateをdeep cloneして独立cursorを作る方法です。しかしclosure、外部resource、channel receiver、generator frameは一般にはcloneできません。`T: Clone`だけではsource stateを複製できません。代替案Bは`Iter`をclone不可にする方法です。所有権は明快になるが、既存のadapterやAPIがhandle cloneを必要としていれば破壊的変更になります。代替案Cは共有cursorを`SharedIter`と明示し、再実行可能な`Iterable`/factoryを別型にする方法です。型の数は増えるが、時間モデルがAPIに現れます。

#### 24.1.1 walkthrough 184: 二つのconsumerを机上実行する

<!-- walkthrough -->
元iteratorを`a`、cloneを`b`とし、sourceを`[10, 20, 30]`とします。`a.next()`、`b.next()`、`a.next()`の順なら結果は10、20、30です。独立cursorなら10、10、20になります。この差をunit testの期待値へ落とせば、内部の`Arc`を見ずとも契約を固定できます。

#### 24.1.2 walkthrough 185: adapter cloneの波及

<!-- walkthrough -->
`map`が上流iteratorをclosureへcaptureしている場合、map iteratorのcloneも同じ上流を共有します。outer handleだけを見て独立性を判断できません。filter、take、buffer付きadapterを一段ずつ追い、どのArcが同一かを図に書きます。

```mermaid
flowchart LR
  A["mapped handle A"] --> M["map state"]
  B["mapped handle B"] --> M
  M --> U["shared upstream state"]
  U --> S["source cursor"]
```

### 24.2 Pendingを三値のまま保つ設計

`IterStep`は`Yield`、`Pending`、`Finished`、`Error`を区別します。一方、便宜的な`next()`が`Option<T>`へ変換すると、値がない三つの理由が`None`へ畳み込まれます。この単純化は同期的な有限iteratorには使いやすいが、非同期sourceや診断可能なstreamには情報損失となります。

代替案は`next_step()`を主APIとし、`next()`を同期source専用に限定することです。あるいは`Poll<Option<Result<T,E>>>`型へ寄せることもできます。ただしRust標準の`Poll`へ寄せるならwake-up契約とpinningの意味を実装しなければならず、名前だけ借りるのは危険です。現在のcollector loopが`Pending`で即時再試行するなら、待機の手掛かりがないためCPUを消費し続ける可能性があります。「まだない」と「もうない」は型だけでなくschedulerとの接続まで含めて設計されるべきです。

#### 24.2.1 walkthrough 186: Pendingを一回返すsource

<!-- walkthrough -->
一回目にPending、二回目にYield(1)、三回目にFinishedを返すtest sourceを作ります。`next_step`、`next`、`collect_vec`で観測結果と呼び出し回数を比較します。collectorが二回目へ即座に進むなら同期retryであり、wake待ちではないことが判明します。

#### 24.2.2 walkthrough 187: error消失点を特定する

<!-- walkthrough -->
sourceが一個yieldした後にErrorを返します。`try_collect`はoriginを残すか、`collect`は部分値を返すか、`next`はNoneになるかを記録します。同じsourceでも入口APIにより意味が変わるため、障害報告には使ったterminal名が必要です。

### 24.3 PersistentArenaに回収を加える設計

arenaはnode allocationと共有を単純化する一方、arenaが生きている間は到達不能になったnodeも保持します。persistent valueの旧versionを捨ててもstorage vectorからArcが参照されるため、個々のroot寿命だけでは回収されません。これはmemory leakと即断すべきではありません。arena単位で解放する意図的なregion allocationであり、問題になるかはarena寿命と更新量の比で決まります。

代替案Aはarenaを使わず、node間のArcだけで到達性に従って回収する方法です。実装は局所的になるがallocation回数とmetadataが増えます。代替案Bは世代arenaを導入し、checkpoint以降のrootを新世代へ置く方法です。代替案Cはmark-and-sweepを行う方法だが、root registry、停止点、並行性、weak referenceを新たに設計する必要があります。persistent構造の利点を残したいなら、まず最大arena寿命、live node比、更新patternをmetricで測るべきです。

#### 24.3.1 walkthrough 188: retained nodeを数える

<!-- walkthrough -->
同じarena上でlistへ一万回pushし、最後のrootだけ保持します。arena slot数、最後のrootから到達可能なnode数、drop後の解放を測ります。数値は性能結果であり、意味論の正しさとは別の判定軸として記録します。

#### 24.3.2 walkthrough 189: 旧root保持との比較

<!-- walkthrough -->
全versionを保持するcaseと最後だけ保持するcaseを比較します。arena方式ではslot数が同程度でも、Arc-only方式ではlive root数による差が大きいはずです。workloadにおけるversion保存率が設計評価に必要だと分かります。

### 24.4 persistent listのbalanceを保証する設計

初期構築が均衡木でも、更新操作が同じ側へbranchを足すだけなら深さは偏り得ます。公開契約が順序と永続性だけなら正しいが、計算量を暗黙に期待すると長い更新列で性能が変わります。型名やcommentにfinger treeという語があっても、digit、measure、rebalancingの完全な実装がなければ教科書的finger treeと同一視してはなりません。

代替案にはRRB tree、persistent vector、完全なfinger tree、chunked ropeがあります。random access、両端操作、concat、iteration、memory localityのどれを優先するかで選択は変わります。現実のコードを評価するときは、名称よりもnode variant、更新関数、depth invariant、benchmarkを読みます。

#### 24.4.1 walkthrough 190: depth growthを検査する

<!-- walkthrough -->
空listからpush_backを反復し、可能ならtest-only helperでroot depthを測ります。nに比例するならworst-case traversalは線形depthを持ちます。log nを仕様として主張するにはrebalanceまたは別構築法が必要です。

### 24.5 Mapのduplicate policyを型にする設計

同じkeyが二度来たとき、`FromIterator`は後勝ち、`MapCollector`はduplicate errorという異なるpolicyを持ちます。この違いは誤りではありません。前者はRust collectionとして便利で、後者はdata lossを検知するingestion境界として有用です。しかし呼び出し側がconstructorを置き換えるだけで意味が変わります。

代替案は`DuplicatePolicy::{KeepFirst,KeepLast,Reject,Merge}`を明示的に渡すこと、または`StrictMapCollector`のように型名へ出すことです。Mergeにはfallible closureとaudit記録が必要になります。どの案でもkeyの等価性と順序比較が整合すること、duplicate errorに最初と二番目の位置を含めるかを決めます。

#### 24.5.1 walkthrough 191: 四policyのoracle

<!-- walkthrough -->
入力`[(a,1),(b,2),(a,3)]`へ各policyを適用し、value、error、audit eventを表にします。結果値だけでなく、拒否時に途中構築したmapが外へ漏れるか、collectorを再利用できるかも確認します。

### 24.6 Cellの境界を狭くする設計

`UnsafeCell<T>`は共有参照から内部を変更するためのprimitiveであり、thread safetyを自動では与えません。`T: Copy`はmove/dropの複雑さを減らすが、data raceを防ぐ条件ではありません。unsafeな`Send`/`Sync`実装があるなら、同期方式または単一thread保証というsafety invariantが必要です。コメントだけで保証は成立せず、全constructorと全access pathが条件を守らなければなりません。

採用された案Aは`Cell`を`!Sync`にします。atomic対応値が必要なら別container、共有任意値が必要ならlockを使う`Ref`という案は、現行Cellへ暗黙に混ぜず別APIとして残ります。完全解説の立場ではunsafe blockだけでなく、存在する`Send`と存在しない`Sync`の双方がcompilerへ何を約束するかを読みます。

#### 24.6.1 walkthrough 192: safety caseを書く

<!-- walkthrough -->
「誰が同時accessを防ぐか」「alias中のwrite/readは起きないか」「Tのbit patternは常にvalidか」「panic/drop時はどうなるか」を箇条書きにします。一項でもコードから証明できなければ、安全だと断定せず未検証riskとして残します。

### 24.7 Refのpoison policyを選ぶ

`RwLock`はpanic中にwrite guardがdropされるとpoison状態を残し得ます。poisonをdomain errorへ変換すれば、利用者は破損可能性を認識できます。一方、内部値が実際には一貫しているcaseでも操作不能になります。`into_inner`で回復する設計、明示的repair callback、常にfail closedという選択があります。

BorrowConflictとPoisonedは原因が異なります。前者は現在の競合で再試行可能かもしれず、後者は過去のpanicを示します。capability拒否、effect不足、lock競合まで一つのerror variantへまとめると運用診断が難しくなります。

#### 24.7.1 walkthrough 193: panic後のread

<!-- walkthrough -->
write guard保持中に意図的にpanicし、catch_unwind後のread/writeを確認します。error variant、元panic情報、audit event、repair API有無を記録します。testはprocessを落とさずpoison contractを示します。

### 24.8 Tableの順序を別indexで持つ理由

hash lookupと挿入順iterationは異なる要件です。storage mapとは別にEntryId列を持つと、lookupの期待計算量とstable orderを両立できます。しかしremove/reinsert、更新、compactionで二つの表現を同期させる必要があります。stale EntryIdをskipする設計なら、論理結果は正しくてもorder queueが肥大化する可能性があります。

代替案はindex map型、linked hash map、dense slot + generation、定期compactionです。EntryId再利用にはABA問題があるためgenerationを含める案が有効です。公開iteratorがmutation中に何を観測するかも決めなければなりません。

#### 24.8.1 walkthrough 194: remove/reinsert storm

<!-- walkthrough -->
同じkeyを一万回insert/removeし、論理len、storage len、order record数、iteration結果を測ります。memory overheadが増えるならcompaction thresholdの根拠になります。順序が最後の再insert位置になるかも固定します。

### 24.9 Collector Stageを型状態にする設計

collectorは受け入れ中、完了済み、失敗済みというstageを持ち得ます。runtime enumで管理すると一つの型で扱いやすいが、finish後のpushを実行時errorにする必要があります。型状態`Collector<Open>`から`Collector<Finished>`へconsumeする設計なら不正順序の一部をcompile時に防げます。

ただしtrait object、FFI、動的pipelineではstageを型parameterへ持ち回りにくいです。error後に部分状態を監査する要件もあります。現在のStageがprotocol契約なら、各concrete collectorが同じ遷移表に従うことをtestで保証する方が現実的かもしれません。

```mermaid
stateDiagram-v2
  [*] --> Open
  Open --> Open: push accepted
  Open --> Failed: push error
  Open --> Finished: finish
  Failed --> Failed: reject / inspect
  Finished --> Finished: inspect
  Failed --> Open: reset if supported
```

#### 24.9.1 walkthrough 195: 遷移表test

<!-- walkthrough -->
各collectorへopen-push-finish-push、open-error-finish、double-finishを適用します。共通trait test suiteを作れば、Listだけ許容しStringだけpanicするようなずれを検知できます。

### 24.10 errorを捨てないterminal設計

`fold`や`all`がIterErrorを既定値へ畳むと、単純な利用は楽になるが、部分結果と正常結果を区別できません。代替案は全terminalを`Result`にすること、非fallible sourceを型で区別すること、`fold`と`try_fold`の責務を厳密に分けることです。Rust標準Iteratorでもclosure側のfallibilityは別APIで扱うが、source自体がerrorを返すReml runtimeでは二つのerror originが存在します。

`try_collect`がItem、Collector、Iterを区別する設計は診断に有利です。このoriginを`IntoDiagnostic`、audit、FFIまで保つことが重要です。表示文字列へ早期変換するとprogrammatic handlingが失われます。

#### 24.10.1 walkthrough 196: partial foldの曖昧さ

<!-- walkthrough -->
入力1,2の後にsource errorを起こし、加算foldの結果3と正常入力[1,2]の結果3を比較します。同じvalueなら呼び出し側は失敗を判定できません。`Result<(acc,count),error>`等の代替表現を検討します。

### 24.11 Schema inferenceを二段階にする設計

sampleから直接確定Schemaを返すと、観測していない値を許すか否かが曖昧になります。代替案はまずEvidenceまたはObservedTypeを作り、policyを適用してSchemaへ確定する二段階方式です。Evidenceには観測count、null count、型候補、範囲、例外sampleを残せます。policyはstrict、permissive、nullable threshold等を選べます。

この分離により`Any`が「任意型」なのか「情報不足」なのかを区別できます。二つはsubtyping上の挙動が似ても、diagnosticと将来のsample追加時の意味が違います。source codeではenum variant名だけでなくmerge関数がどちらとして扱うかを読みます。

#### 24.11.1 walkthrough 197: null-only column

<!-- walkthrough -->
全sampleがnullの列について、Any nullable、Null専用型、Unknown evidenceの三案を比較します。後からintegerが来た際のschema diff、migration要否、validation結果を追います。

### 24.12 quality fixerをtransactionにする設計

現在のようにruleごとに値を直すと、rule順序により最終結果が変わり、fixerが別ruleを破る可能性があります。代替案Aは全proposalを集めてconflict解決後に一括適用します。代替案Bは各fix後に全ruleを再検証します。代替案Cはfixをsuggestionだけにし、利用者が承認します。

transaction方式では元値、proposal、採用理由、却下理由をauditへ残せるが、複数fieldを跨ぐconstraintや高価なvalidationに注意します。idempotence、termination、最大iteration数も契約になります。

#### 24.12.1 walkthrough 198: 競合fixer

<!-- walkthrough -->
一方が負数を0へ、他方が0をmissingへ直すruleを用意します。順序を逆にして結果を比較し、transaction proposalならconflictをどう表すか決めます。最終値だけでなく修正履歴をassertします。

### 24.13 merge可能な統計量を持つ設計

平均だけを保存しても、件数の異なる二groupの正確な平均は単純平均できません。分散もmean/stddevだけでは数値安定性を保ったmergeが難しいです。`count`、`sum`または`mean`、`M2`を持つWelford/Chan系の状態なら、partition結果を結合できます。distinct countは集合そのものまたはHyperLogLog等のsketch、quantileはt-digest等、histogramは共通bucket境界が必要になります。

ここで「正確」と「決定的」も分けます。floating point reductionはpartition順序で丸め差が出ります。分散処理でbit-for-bit一致を求めるなら順序固定や高精度accumulatorが必要で、性能とのtrade-offになります。

#### 24.13.1 walkthrough 199: 不均衡partition

<!-- walkthrough -->
左partitionに1件、右に99件を入れ、各meanの単純平均とcount加重mergeを比較します。single-pass oracleを用意し、variance、min/max、missing、distinctも同じ表で検証します。

#### 24.13.2 walkthrough 200: histogram境界の不一致

<!-- walkthrough -->
左右partitionが別bucket境界を選んだ場合、count列の連結は一つのhistogramを意味しません。共通境界への再bucket、raw sample保持、merge不可errorの三案を比較します。

## 25. 不変条件からソースを読む

不変条件は関数ごとの説明を一本の体系にします。個々のbranchが何をしているか分かっても、操作後に必ず成立すべき性質が不明なら修正の安全性を判断できません。本章群で重要な不変条件を、表現、時間、障害、観測の四層に整理します。

### 25.1 表現不変条件

PersistentArenaでは、返されたhandleが指すslotはarena寿命中に無効化されず、保存された`Arc<T>`の値は置換されないことが基本です。Listでは論理順序がnode traversal順と一致し、size metadataがsubtree要素数と一致します。LLRB Mapではrootがblack、red nodeの子がblack、全root-to-leaf pathのblack heightが等しく、key順序とsizeが一致します。

Tableではactive EntryIdとstorage entryが対応し、iterationが論理挿入順を重複なく返します。RuntimeVecでは`len <= capacity`、初期化済み領域だけをdropし、ZSTでもpointer arithmeticが未定義動作を起こしません。Schemaではfield nameの一意性と、required/nullable/typeの組合せがvalidatorとbuilderで同じ意味を持つ必要があります。

#### 25.1.1 walkthrough 201: metadata破損をproperty testで探す

<!-- walkthrough -->
insert/removeの任意列を生成し、毎操作後にin-order key、len、rank相当を標準BTreeMap oracleと比較します。内部検査helperがあればred-red edgeとblack heightもassertします。失敗時は操作列をshrinkします。

### 25.2 時間不変条件

persistent valueでは更新後も旧rootから見える値が変わりません。mutable valueでは同じidentityを通した後続readが更新を観測します。iteratorでは一つのcursorが同じitemを意図せず二度yieldせず、Finished後に新しいitemを返さないことが通常の期待です。ただし`range` overflowのようにstate更新が止まるbranchがあれば、この期待が破れる可能性を検査します。

collectorではpush順がorder-sensitive collectionへ保存され、finish後のstageが逆戻りしません。quality fixでは一回のpipeline中のrule順序が定義され、統計mergeではpartition groupingに対するassociativityの程度が文書化されます。

#### 25.2.1 walkthrough 202: 旧root不変性

<!-- walkthrough -->
`m0`へinsertして`m1`、さらにremoveして`m2`を得ます。三rootを同時保持し、各lookupとiterationを検査します。pointer共有を追加で測ってもよいが、公開契約は値の独立した時間snapshotです。

### 25.3 障害不変条件

失敗は値を壊さず、originを必要な境界まで保つべきです。MapCollectorがduplicateで失敗した際、既存entryが勝手に置換されないことということです。StringCollectorが不完全UTF-8で失敗した際、未検証byte列を`String`として構築しないことということです。Refのpoisonとborrow conflictを混同しないことということです。Schema validationがpanicではなく構造化errorを返すことが代表例です。

ただし「失敗後も再利用可能」は自動の要件ではありません。Failed stageのcollectorを永久に閉じる設計も有効です。重要なのは各実装で一貫し、呼び出し側が判定できることです。

#### 25.3.1 walkthrough 203: failure atomicity

<!-- walkthrough -->
失敗直前と直後の論理value、len、audit列を比較します。操作全体がatomicなのか、部分進行を許すのかを分類します。panicをcatchするtestではunsafe invariantが壊れていないかも確認します。

### 25.4 観測不変条件

effect marker、audit event、metric、diagnosticは主値とは別の観測面です。同じ成功値を返しても、必要なcapabilityを迂回したり、監査記録が欠けたりすればシステム全体では同値でないです。逆にdebug metricの増減をsemantic failureと扱うべきでない場合もあります。各観測がnormativeかoperationalかを区別します。

collectorのStage、duplicate audit、data quality violation count、runtime metric、FFI status codeは異なるconsumerを持ちます。一つの文字列logだけに集約すると、testと機械処理が不安定になります。

#### 25.4.1 walkthrough 204: 値が同じ二経路

<!-- walkthrough -->
`FromIterator`とMapCollectorでduplicateのない同じ入力を処理し、map値に加えてaudit、effect、capacity、error typeを比較します。成功値が同じでもcontract面が違うことを表にします。

### 25.5 不変条件の優先順位

すべての性質を同じ強さで保証できるとは限りません。memory上限、順序決定性、lock fairness、floating point再現性は環境や実装戦略に依存します。文書では次のように強度を分けるとよいです。

1. safety invariant: 破ると未定義動作、memory corruption、data raceになり得る。
2. semantic invariant: 公開結果やerror契約を壊す。
3. operational invariant: 性能、監査、metric、resource上限を壊す。
4. implementation heuristic: 現在そう動くが互換性を約束しない。

#### 25.5.1 walkthrough 205: commentを分類する

<!-- walkthrough -->
対象fileの「must」「should」「typically」「optimized」等のcommentを拾い、四分類へ置きます。test、type、unsafe safety comment、仕様のどれが裏付けるかを紐付けます。裏付けのない強い表現は調査課題になります。

## 26. 障害から逆向きに読む

正常経路は多くのbranchを通りません。完全解説を目指すなら、障害の入口から戻ってstate transitionと所有権を追う読み方が必要です。ここでは症状ごとの探索順を示します。

### 26.1 collectが終了しない

最初にsourceがFinishedへ到達する条件を調べます。`range`ならstep、inclusive end、overflow、方向を確認します。generatorならclosureがFinishedを返すstateを確認します。次にadapterがPendingをloop内で再試行していないか、filter predicateが全itemを捨て続けても上流終端へ進むかを見ます。最後にcollector loopのPending処理とcancel/limitの有無を調べます。

#### 26.1.1 walkthrough 206: zero-step range

<!-- walkthrough -->
呼び出し引数0が内部で1へ正規化される箇所を特定します。利用者の期待がerrorか空列かなら、この正規化は驚きになります。正方向/逆方向、start=end、最大整数付近をtest matrixにします。

#### 26.1.2 walkthrough 207: overflow loop

<!-- walkthrough -->
最大値付近からinclusive rangeを進め、checked_add失敗時にcurrentが更新されるかを見ます。同じ値が再yieldされるならlimit付きconsumerで再現し、無制限collectは避けます。

### 26.2 collect結果が短い

`next()`がNoneを返したからといってFinishedとは限りません。PendingまたはErrorが畳み込まれている可能性があります。terminalがshort-circuitする`take`、`find`、`all`、`any`と、source failureを既定値へ変換する経路を区別します。filter predicateの条件、ensure/guard、capability拒否も候補になります。

#### 26.2.1 walkthrough 208: source call counter

<!-- walkthrough -->
各stepでcounterを増やすsourceを使い、入力件数、predicate呼び出し数、yield数、terminalが消費した件数を記録します。filter後のtake(3)は上流を3件だけ読むとは限りません。

### 26.3 duplicate errorが環境で変わる

constructorが`collect::<PersistentMap>`か`MapCollector`かを確認します。feature flag、facade re-export、extension methodが別経路を選んでいないかを見ます。keyのEq/Ord実装や正規化が変わると、見た目が異なるkeyもduplicateになり得ます。audit bridgeがerrorを変換する際に元keyや位置を落としていないかも確認します。

#### 26.3.1 walkthrough 209: 経路識別tag

<!-- walkthrough -->
test限定のaudit markerまたは型名出力を入れ、どのcollector実装へ到達したかを確認します。値だけを比較すると後勝ち経路を厳格経路と誤認することがあります。

### 26.4 String collectorが特定入力でpanicする

byte chunk境界とUTF-8 code point境界が一致するとは限りません。push時に不完全suffixをbufferし、次chunkと結合する設計でも、finish時にsuffixが残ればerrorにすべきです。unchecked conversion、`expect`、`unwrap`、index slicingを検索し、invalid sequenceとtruncated sequenceを分けます。

#### 26.4.1 walkthrough 210: 三byte文字の全分割

<!-- walkthrough -->
三byte UTF-8文字を0/3、1/2、2/1、3/0のchunkに分け、前後へASCIIを加えます。正常完了、途中finish、invalid continuation、error後再利用をtestします。

### 26.5 schema inferenceが過度にAnyになる

sample数、missing field、null、異種型のmerge順を確認します。Anyがtop typeとして一度出ると、その後の具体型を吸収する実装なら、最初の異常sampleが全体を曖昧にします。object fieldの再帰merge、array element、numeric widening、空配列も調べます。

#### 26.5.1 walkthrough 211: sample順序の置換

<!-- walkthrough -->
同じmultisetのsampleを全順序または代表的順序へ並べ替え、推論Schemaを比較します。結果が違えばmergeが非可換です。意図的priorityかbugかを仕様と照合します。

### 26.6 quality scoreが改善したのに値が悪化する

score計算の分母、severity weight、fix前後の再検証、rule順序を確認します。violation数が減っても重要ruleが破られた可能性があります。fixerが値を型変換した場合、後続ruleが別branchを通ることもあります。metricだけでなく最終valueと全violationを保存します。

#### 26.6.1 walkthrough 212: scoreと制約を分ける

<!-- walkthrough -->
critical ruleを一つ、warningを複数用意します。warningだけ直してscoreが上がってもcriticalが残るcaseを作ります。合否gateと連続scoreを別fieldとして評価します。

### 26.7 統計mergeがsingle-passと合わない

最初にcountとmissingの定義、NaN/Infinity policyを合わせます。次にmeanが加重されているか、variance stateが十分か、distinctが単純加算されていないか、histogram boundaryが同じかを見ます。partition overlapがあるなら正しいmergeでもsingle-passと一致しません。

#### 26.7.1 walkthrough 213: merge law suite

<!-- walkthrough -->
empty identity、左右交換、三分割の結合順、single-pass oracleをtestします。浮動小数は許容誤差を定義し、distinctやcountはexact equalityを要求します。approximate metricには誤差boundまたは性質testを用います。

### 26.8 Rust testは通るがReml programが動かない

Rust moduleのunit testはcollection/iteratorの内部意味論を検証するが、frontendからnative symbolへ到達する経路を保証しません。canonical API、型検査、MIR lowering、backend callee publish、archive export、link、runtime ABI、value representationを順に確認します。既知の`iter.collect_list`未定義routeは、この層の違いを示します。

```mermaid
flowchart LR
  R["Reml source"] --> F["frontend typing"]
  F --> M["MIR / lowering"]
  M --> B["backend callee"]
  B --> L["link symbol"]
  L --> A["ABI wrapper"]
  A --> S["Rust semantics"]
```

#### 26.8.1 walkthrough 214: 最小route probe

<!-- walkthrough -->
一要素をlistへcollectする最小Reml programを作り、各層のartifactを保存します。undefined symbolならRust collectorの内部へ入る前の失敗です。Rust unit test成功をcompiled E2E成功として報告しません。

## 27. 読者のための実践演習

演習は答えを暗記するためでなく、未知のruntime moduleへ同じ読解法を移すためにあります。各演習では、予想、証拠、実行結果、残る不確実性を分けて記録します。コードを変更する演習でも、先に現行contractをtestで固定します。

### 27.1 演習A: Listの共有率を可視化する

同じarena上で元list、push_front後、push_back後、concat後を作り、node identityをtest-onlyに観測します。共有node数と新規node数を数え、論理値の比較とは別表にします。balance深さも測ります。期待結果は特定の数字ではなく、更新が全deep copyではないことと、共有がどのpathに限定されるかを説明できることです。

#### 27.1.1 walkthrough 215: 報告形式

<!-- walkthrough -->
操作、旧len、新len、共有node、新規node、depth、arena slotsを一行にします。debug pointer値自体をgoldenにせず、同一性relationだけをassertします。

### 27.2 演習B: LLRB invariant checkerを書く

test module内からnodeへaccessできる範囲で、BST order、red-red禁止、black height、size metadataを再帰検査します。公開APIだけのoracle testも併設し、内部表現変更で全testが無意味に壊れないようにします。

#### 27.2.1 walkthrough 216: removeを重点化する

<!-- walkthrough -->
insertは通ってもdelete fix-upでinvariantが崩れる実装があります。leaf、片子、root、存在しないkey、連続remove、全削除を生成し、最小失敗列を保存します。

### 27.3 演習C: Cellの安全性監査

unsafe implとunsafe blockを列挙し、それぞれのsafety obligationを記します。constructorが公開される範囲、threadへmoveできるがshareできない型境界、get/setの非同期性、Tのboundを追います。negative trait assertionが将来も`!Sync`を保つか確認します。

#### 27.3.1 walkthrough 217: 結論の書き方

<!-- walkthrough -->
「安全」「危険」の二択ではなく、`Send`で証明する所有権移送、`!Sync`で禁止する共有、未確認path、将来の再導入条件を分けます。unsafe implは完全解説で最優先の読解点です。

### 27.4 演習D: iterator法則test

有限sourceについて、map identity、map composition、filter true/false、take/dropの長さ、Finished idempotenceを検証します。ただしside effect付きclosureでは数学的法則がそのまま成立しません。呼び出し回数と順序を含むoperational contractも測ります。

#### 27.4.1 walkthrough 218: map compositionの注意

<!-- walkthrough -->
`map(f).map(g)`と`map(x => g(f(x)))`の値は同じでも、Stage/effect/audit、panic境界、closure identityが違う可能性があります。何を等価と定義したtestかを書きます。

### 27.5 演習E: fallible source matrix

開始前error、一件後error、Pending後error、Finished後errorを返すsourceを作り、next、fold、reduce、all、any、find、collect、try_collectの結果を表にします。これにより各terminalがerrorを保持・変換・破棄する地点を一望できます。

#### 27.5.1 walkthrough 219: matrixからAPIを評価する

<!-- walkthrough -->
値だけでなくsource call数、partial accumulator、CollectError origin、audit eventを書きます。無言のfallbackがあるAPIには、利用者向け注意とfallible代替を示します。

### 27.6 演習F: collector共通適合test

capacity hint 0/小/過大、空入力、通常入力、push失敗、finish二回、finish後push、reset可否を全collectorへ適用します。型ごとの差はpolicy tableへ明示し、意図しない差だけをfailureにします。

#### 27.6.1 walkthrough 220: capacityは意味論ではない

<!-- walkthrough -->
capacity hintを無視しても結果値が正しければsemantic testは通ります。allocation countやreserve errorはoperational testへ分け、環境依存の閾値を固定し過ぎません。

### 27.7 演習G: UTF-8 chunk property test

有効なUnicode文字列をbyte境界の任意列へ分割し、collector結果が元文字列と一致することを検証します。invalid byte列では必ず構造化errorとなりpanicしないこと、truncated suffixをfinishが検出することを検証します。

#### 27.7.1 walkthrough 221: shrinkしやすいgenerator

<!-- walkthrough -->
文字列とcut位置列を別々に生成し、失敗時に短い文字列と少ないchunkへ縮めます。絵文字、結合文字、ASCIIを含めるが、正規化同値とbyte同値を混同しません。

### 27.8 演習H: schema inferenceのmetamorphic test

sample順序入替、sample複製、subset/superset、field順序変更に対し、推論結果がどう変わるべきかを定義します。順序非依存を要求するならcommutativity、同じsample複製で変わらないならidempotenceを検査します。

#### 27.8.1 walkthrough 222: 期待を先に書く

<!-- walkthrough -->
現行結果をそのまま正解にせず、仕様上必要なlawと現行挙動を別欄にします。差が見つかればbug、仕様不足、意図的heuristicのいずれかを判定します。

### 27.9 演習I: quality fixの収束性

fix pipelineを繰り返し適用し、一回で固定点に達するか、有限回で収束するか、cycleになるかを見ます。値hashとviolation setを記録し、cycle検出と最大iterationを試します。

#### 27.9.1 walkthrough 223: 二周期を作る

<!-- walkthrough -->
rule Aがxを0へ、rule Bが0を1へ、別条件で1を0へするような最小例を作ります。自動修正を一回だけ行う設計でも、再実行時の非冪等性として報告します。

### 27.10 演習J: parallel stats oracle

同じdatasetを1、2、3、任意partitionへ分け、update後にmergeします。single-pass結果との誤差をmetricごとに定義します。empty partition、極端に不均衡、重複値、missing、NaNを含めます。

#### 27.10.1 walkthrough 224: 失敗を分類する

<!-- walkthrough -->
count不一致は実装error、meanの微小差は丸め、distinct単純加算はalgorithm limitation、histogram境界差は表現不足というように分類します。全部を同じepsilon assertionで隠しません。

### 27.11 演習K: facadeからownerを探す

`collections/mod.rs`、`prelude/mod.rs`、`data/mod.rs`のre-exportを起点に、公開名がどのfileの実装へ結び付くかを一覧化します。同名のRust module、Reml canonical API、native symbolがあれば別列にします。

#### 27.11.1 walkthrough 225: grep結果を契約にしない

<!-- walkthrough -->
文字列一致は候補発見であり、cfg、pub use、type alias、macro展開、featureで実際のownerが変わります。compilerが解決したpathまたはtest importで確認します。

### 27.12 演習L: compiled first gateを分解する

最小Reml sourceからcompile/link/runまでを一工程ずつ実行し、失敗した最初の層を保存します。内部Rust unit testと同じ入力意味論を用意し、routeが開通した後にorder、duplicate、error、effectまで比較します。

#### 27.12.1 walkthrough 226: pass条件

<!-- walkthrough -->
symbol解決だけでなく、program exit、標準出力または値、診断、監査、期待順序を確認します。未実装層があれば「Rust semantics pass / compiled route fail」の二軸で報告します。

## 28. 本文で使った専門概念をコードへ結び直す

この節は単語の短い辞書ではありません。似た概念を対比し、それが本巻のどのコード判断に現れるかを説明します。専門語は名前を覚えるだけでは役に立たず、型、状態遷移、失敗、testへ結び付いて初めて読解の道具になります。

### 28.1 identityとvalue equality

value equalityは二つの値の内容が等しいこと、identityは同じ実体を指すことです。persistent collectionの旧rootと新rootは内容が一部同じでも異なるversion identityを持ち、内部nodeは共有され得ます。Refのcloneは同じlock付き実体を共有し、同じ値を別Refへ入れた場合とは異なります。TableのEntryIdはkey/value equalityとは別のentry identityを表します。

この区別が重要なのは、更新の観測が変わるからです。value比較だけのtestではstructural sharingを確認できず、pointer比較だけのtestでは公開意味論を保証できません。まずvalue contractをassertし、必要な場合だけidentity relationを追加検査します。

#### 28.1.1 walkthrough 227: 三種類の等しさ

<!-- walkthrough -->
同じ要素から別arenaで作ったlist、同じrootをcloneしたlist、元rootへpushして得たlistを並べます。value equality、root identity、共有subtreeの三列を埋めます。

### 28.2 aliasingとstructural sharing

aliasingは複数の参照が同じmemoryへ到達することを広く指します。structural sharingはimmutable/persistent構造で旧値と新値が変更されないnodeを共有する設計です。共有それ自体が安全性問題なのではありません。共有先を変更できるか、同期せず同時accessするかが問題になります。

PersistentArena内のArc node共有と、UnsafeCellを包むCellの共有は意味が大きく異なります。前者はnodeがimmutableなら旧versionを守ります。後者は内部可変性を導入するため、alias中のread/write規則を別途証明しなければなりません。

### 28.3 interior mutability

Rustでは共有参照`&T`から通常は値を変更できません。interior mutabilityは`UnsafeCell`を基礎に、共有参照の外観を保ちながら内部を変更する仕組みです。`Cell`、`RefCell`、`Mutex`、`RwLock`はそれぞれ異なる制約でこれを提供します。

本巻のCellはCopy値の軽い出し入れ、Refはlock guardを通した共有という別モデルです。名前が似ていても、borrow conflictをcompile時・runtime・lockで防ぐか、thread間共有できるか、poisonがあるかが異なります。

#### 28.3.1 walkthrough 228: container選択表

<!-- walkthrough -->
単一thread/複数thread、Copy/non-Copy、blocking可否、guard必要性、panic recoveryを軸にCellとRefを比較します。型名から用途を推測せず、trait bound、positive/negative trait assertion、unsafe implで確認します。

### 28.4 SendとSync

`Send`は値の所有権を別threadへ移せること、`Sync`は共有参照を別threadから使えることを概ね表すunsafe marker traitです。自動導出をunsafe implで上書きする場合、compilerが検査できないsafety proofを実装者が引き受けます。

`T: Copy`や`T: Send`だけではcontainer内部の非同期read/writeが安全とは限りません。現行Cellが`!Sync`なのはこのためです。完全解説ではimpl行を引用して終わらず、全access method、negative trait assertion、想定thread modelを追跡します。

### 28.5 lock guardとpoison

guardはlock取得期間をRustのlifetimeとdropへ結び付ける値です。guardがdropされるとunlockされるため、return pathとpanic pathの両方を考えます。poisonはwrite中のpanicによって内部不変条件が壊れた可能性を後続利用者へ知らせる仕組みであり、data race検出そのものではありません。

read/write guardを長く保持したままcallbackを呼ぶと、再入やlock orderによるdeadlockを招き得ます。callbackへ値cloneを渡す設計、guard内で直接処理する設計にはそれぞれ整合性とlivenessのtrade-offがあります。

### 28.6 persistent data structure

persistentとはstorageへ永続保存するという意味ではなく、更新後も旧versionを利用できるdata structureを指します。更新は新しいrootを返し、変更pathだけを新規作成して残りを共有することが多いです。完全なdeep copyより効率的だが、arena寿命やArc metadataというcostがあります。

永続性は履歴、undo、snapshot、並行readに向きます。一方、短命な一回限りの大量構築ではmutable builderの方が有利な場合があります。collectorがどちらへ集めるかは最終値だけでなく構築costを左右します。

#### 28.6.1 walkthrough 229: transient builderとの比較

<!-- walkthrough -->
一要素ずつpersistent pushする経路と、mutable bufferへ集めて最後にpersistent treeを作る経路を比較します。順序と値が同じでもallocation、depth、途中snapshot可否が異なります。

### 28.7 arena allocation

arena allocationは多数のobjectを一つの領域またはownerへまとめ、個別解放より領域単位解放を重視します。allocationが速くlifetime reasoningが単純になる一方、arena内で早く不要になったobjectを個別回収しにくいです。本実装の`Vec<Arc<T>>`保持は典型的なbump arenaと同一ではないが、arena寿命へ解放をまとめる性質を持ちます。

### 28.8 LLRB tree

Left-Leaning Red-Black treeは2-3 tree相当を二分木で表し、red linkを左へ傾ける規則でbalanceを保つ方式です。rotationとcolor flipは見た目の局所変形だが、BST order、red-red禁止、black height、size metadataを同時に守る必要があります。

削除は挿入より複雑で、下りながらred linkを移動し、戻りでbalanceを直します。関数名を知るだけでなく、各branch前後の色とblack heightを小さな木で手描きすると理解しやすいです。

#### 28.8.1 walkthrough 230: rotationの値追跡

<!-- walkthrough -->
三keyだけの木でleft rotationを行い、in-order列が不変、root/child色が規則通り、sizeが再計算されることを追います。pointer配置の変化とmap意味論の不変を分けます。

### 28.9 iterator、iterable、generator

iteratorは「次の値」を返しながら進むcursor、iterableはiteratorを新しく作れる再走査可能な対象、generatorは中断・再開可能な計算またはclosureで値を生成する仕組みです。本実装の型名がこれらの教科書的区別を完全に採用しているとは限りません。cloneがcursor共有ならiterable factoryではありません。

generator sourceのstateがclosure内にcaptureされる場合、その所有権、thread bound、panic、Pending、Finished後の呼び出しが契約になります。yieldされるTだけを見てもsourceの再実行可能性は分かりません。

### 28.10 lazinessとshort circuit

lazy adapterは作成時に全入力を処理せず、downstreamがstepを要求したとき上流を進めます。mapは通常一入力から一出力だが、filterは条件を満たすまで複数入力を消費します。terminalのfind、any、all、takeは結果が決まれば上流を途中で止めるshort circuitを行います。

lazyは必ず省memoryという意味ではありません。buffering adapter、共有cursor、closure captureがresourceを保持します。副作用の発生時刻もterminal消費時へ遅れるため、adapterを作っただけでeffectが起きると期待してはなりません。

#### 28.10.1 walkthrough 231: 副作用の時刻

<!-- walkthrough -->
counterを増やすmap closureを作り、adapter作成直後、next一回後、collect後のcounterを比較します。filterも加え、上流呼び出し数との差を見ます。

### 28.11 backpressureとPending

backpressureはconsumerの処理能力に合わせてproducerの進行を抑える仕組みです。Pendingというvariantが存在するだけではbackpressureになりません。wake-up、queue上限、再試行時刻、cancel伝播が必要です。即時loopでPendingを再試行するとbusy waitになり得ます。

同期iteratorならPendingを禁止して単純化する案もあります。非同期sourceを扱うならschedulerと接続した別traitへ分ける案もあります。現在のコードがどちらを目指しているかは、variant定義だけでなくconsumer loopを読みます。

### 28.12 collectorとfold

foldはaccumulatorとitemから次のaccumulatorを作る一般的な畳み込みです。collectorはcollection構築に必要なstate、capacity、push error、finish、audit/effectをprotocol化します。多くのcollectorはfoldとして表現できるが、fallible reserve、UTF-8 suffix、duplicate policy、stageを明示するため専用traitに価値があります。

collectorのfinishは単なるidentityとは限りません。buffer検証、tree構築、metric確定、resource releaseが起き得ます。pushが全て成功してもfinishが失敗する型を想定してterminalを設計する必要があります。

### 28.13 capacityとlength

lengthは初期化済み要素数、capacityは再allocationせず保持できる領域の目安です。capacity hintは性能上の助言で、結果の論理長を意味しません。過大hintを盲信するとmemory pressure、過小でもreserveを繰り返すcostが生じります。

ZSTでは要素がbyteを占めなくても論理lengthは増えます。raw allocation、pointer arithmetic、drop countの実装は通常型と別branchを持ち得ます。RuntimeVecの完全解説ではlen/capacityだけでなく初期化範囲を追います。

### 28.14 UTF-8のvalid prefix

UTF-8は一文字が1〜4 byteで、chunk境界が文字境界に一致しません。collectorは入力byte列の最大valid prefixと不完全suffixを分け、suffixを次chunkへ持ち越せます。invalid continuationと「続きがまだ来ていない」は別状態です。finish時には後者もtruncated errorになります。

Unicode scalar value、grapheme cluster、表示幅はさらに別概念です。本巻のStringCollectorが保証するのはbyte列からvalid UTF-8 Stringへの構築であり、人間に見える一文字単位の分割や正規化まで自動では保証しません。

#### 28.14.1 walkthrough 232: byte indexと文字index

<!-- walkthrough -->
ASCII、三byte文字、結合文字を含む文字列でbyte長、scalar count、grapheme相当数を比較します。collector testがどの単位をassertしているか明記します。

### 28.15 schema、validation、inference

schemaはデータの形と制約を記述します。validationは具体値がschema/規則へ適合するか判定します。inferenceはsampleからschema候補を推定します。推定が成功したからといって将来データの適合を証明したことにはならず、validationを置き換えません。

builderのduplicate field上書き、requiredとnullable、Any/Unknown、numeric wideningはschema意味論へ直接影響します。serializationされたschemaとの互換性もruntime内部だけでは完結しません。

### 28.16 null、missing、optional

nullはfieldが存在して値がnullである状態、missingはfield自体がない状態、optionalはmissingを許すschema上の性質として区別できます。実装が同じOptionで表現すると情報が畳み込まれる可能性があります。nullableとrequiredは直交し、required nullableならfieldは必要だがnullを許します。

#### 28.16.1 walkthrough 233: 四象限

<!-- walkthrough -->
required/optionalとnullable/non-nullableの四組へ、missing、null、integerを入力して期待結果を表にします。builder、validator、inferenceで同じ表になるか確認します。

### 28.17 data quality ruleとschema constraint

schema constraintは型や構造の基礎条件、quality ruleはdomain固有の品質要求を表すことが多いです。境界は固定ではないが、serialization可能性、実行closure、severity、auto-fix、dataset全体stateの有無が違います。uniquenessやcross-field relationは一item validatorだけで判定できません。

ruleのmessageだけでなく安定したcodeを持てば、表示文言変更とmachine handlingを分離できます。severityはscore weightだけでなくgate policyにも使われるため、意味を一貫させます。

### 28.18 idempotenceとconvergence

idempotenceは操作を一回適用した結果へ再度適用しても変わらない性質です。quality fixer、normalizer、schema mergeで有用です。convergenceは反復が有限回または極限で安定状態へ近づく性質で、idempotenceより弱い場合があります。二つのfixerを個別には冪等にしても組合せがcycleを作ることがあります。

### 28.19 histogram、distinct、variance

histogramは値域をbucketへ分けた頻度表で、境界が統計値の意味の一部です。distinct countは重複を除いた種類数で、partitionごとの数を加えるだけでは同じ値の跨り重複を除けません。varianceは平均との差の二乗平均に関係し、mergeには件数と十分な中間状態が必要です。

表示用ColumnStatsが持つfieldと、正確なstreaming/parallel集約に必要な内部stateは同じとは限りません。公開serialization互換を保ちながら内部accumulatorを別型にする設計も考えられます。

### 28.20 audit、effect、metric、diagnostic

auditは誰が何をしたかという追跡可能な記録、effectは操作が必要とする/発生させる外部作用の分類、metricは運用状態を数量化する観測、diagnosticは利用者へ問題を伝える構造化情報です。四者は重なり得るがconsumerと保持期間が異なります。

duplicate key一件を例にすると、collector errorが主制御、diagnosticが位置と説明、auditが拒否操作、metricが件数、effect/capabilityが許可境界を担います。全部をerror文字列へ埋め込むと再利用しにくいです。

#### 28.20.1 walkthrough 234: 一障害四面

<!-- walkthrough -->
MapCollector duplicateを起こし、error enum、diagnostic field、audit event、metric incrementを別々に追います。実装されていない面は空想で補わず、未接続として記します。

### 28.21 ABIとFFI

ABIは関数呼び出し規約、symbol名、値表現、alignment、ownership等のbinary契約です。FFIは異なる言語/実行系間で関数を呼ぶ境界を指します。Rust public APIが正しくてもC ABI wrapperがexportされなければReml compiled programから使えません。

VecやStringをそのままexternへ渡すのはlayout安定性とallocator ownershipの問題を持ちます。handle、pointer+length、status code、drop関数等を明示し、どちらがallocate/freeするか決める必要があります。本巻は意味論側を扱い、native wrapperの完全監査は後続巻へ送ります。

### 28.22 facadeとre-export

facadeは利用者に安定した入口を提供し、内部module配置を隠します。Rustの`pub use`は実装を複製せず名前を再公開します。source file件数を数えるとき、facadeとowner実装を二重計上しない一方、公開到達性の責務としてfacade自体もcoverage対象になります。

cfg/featureでre-exportが変わるなら、docs上のAPIと実際のbuildが一致するか確認します。IDEの定義ジャンプだけでなくCargo featureとcompile testが必要です。

## 29. モジュール横断の読解チェックリスト

以下は新しい関数を読むときの順序です。すべてを機械的に埋めるのではなく、該当する問いにソース位置とtest証拠を添えます。

### 29.1 型と所有権

- 値を所有するのはroot、arena、Arc、guard、collectorのどれか。
- Cloneはdeep copy、root copy、shared cursor、shared lockのどれか。
- Drop時に解放される範囲と、arena/queueへ残る範囲はどこか。
- unsafe implがあれば、compilerの代わりに何を証明しているか。
- FFIを跨ぐ場合、allocatorとhandle寿命を誰が管理するか。

### 29.2 状態と時間

- 初期、進行中、Pending、Finished、Failedのstateは何か。
- 旧versionは更新後も読めるか。同じidentityへmutationするか。
- cloneした二handleの進行は独立か共有か。
- finish/error後の再呼び出しは安定して同じ結果か。
- callbackの副作用はadapter作成時か消費時か。

### 29.3 値と順序

- iteration順は挿入順、key順、tree traversal、未規定のどれか。
- duplicateは先勝ち、後勝ち、拒否、mergeのどれか。
- remove/reinsertで位置とidentityはどうなるか。
- map/filter/terminalが上流を何件消費するか。
- null、missing、空、ZST、NaN等の特殊値はどう扱うか。

### 29.4 障害

- error originはsource、item変換、collector、capacity、lock、capabilityのどれか。
- 部分状態は返るか、内部に残るか、破棄されるか。
- panic/unwrap/expectへ到達できる公開入力があるか。
- errorがOption、bool、既定値へ畳み込まれる場所はどこか。
- retry、reset、repair、cancelは可能か。

### 29.5 観測と統合

- effect/capability checkはどの入口で行うか。
- audit、metric、diagnosticは成功/失敗のどちらで生成されるか。
- facade、canonical API、backend、native symbolへ到達するか。
- feature/targetで別実装になるか。
- unit、property、compiled smokeのどの証拠が存在するか。

#### 29.5.1 walkthrough 235: 未知のcollectorへ適用する

<!-- walkthrough -->
新しいcollector fileを一つ選び、29.1〜29.5の各群から最低一問に答えます。答えられない問いは「非該当」ではなく、コードに契約がない可能性として調査します。

## 30. この分冊から次の分冊へ

本巻はruntime標準ライブラリのうち、collection、iteration/collection protocol、data schema/qualityを一つの流れとして読んです。入力がstepとして現れ、adapterで変換され、collectorで値になり、その値がschemaや品質規則で評価されます。各moduleは別々でも、所有権、順序、失敗、観測という共通軸で接続されます。

読者が持ち帰るべきなのはAPI名の一覧ではありません。PersistentArenaの寿命を見れば保持量を疑い、UnsafeCellを見ればsafety obligationを探し、Arc cloneを見ればidentity共有を確かめ、Option変換を見れば失われたerror stateを探します。Collectorのfinishを見れば残bufferとstageを、Schema inferenceを見ればsample外の不確実性を、統計mergeを見れば十分統計量を問います。この問い方がソースコードレベルの理解です。

### 30.1 到達した理解

collectionについては、persistentとmutableを「変更できる/できない」という表面だけでなく、version identity、structural sharing、arena lifetime、lock/UnsafeCell、insertion order metadataまで追ったということです。iteratorについては、source、state、adapter、terminal、collectorの駆動関係を追い、PendingとErrorが簡便APIで消える境界、shared cursor、short circuitを確認しました。dataについては、builder、schema diff、inference、quality fixer、stats mergeを一つのdata lifecycleとして読んです。

### 30.2 残る境界

Rust runtime unit testsが示す意味論と、Reml sourceからcompile/link/runする経路は同じ証拠ではありません。既知のcompiled first-gate未定義routeが残る限り、本巻はnative E2E完了を主張しません。Cellについてはunsafe `Sync`を削除し、`Send + !Sync`をcompile-time regressionで固定した事実までを主張します。統計mergeやStringCollector finishのedge caseも、コードから読める懸念と実測test結果を区別します。

### 30.3 次巻への接続

次のstdlib群を読む際も、facadeからowner fileへ降り、値のrepresentation、state transition、error、effect/audit、compiled routeを同じ順序で追います。text/Unicode/format/regexを扱うなら、本巻のUTF-8 chunk境界が基礎になります。IO/path/timeを扱うなら、Pending、capability、resource lifetimeがさらに強く現れます。native FFIを扱うなら、本巻で分離したRust semanticsとABI ownershipを再接続します。

#### 30.3.1 walkthrough 236: 読了後の自己確認

<!-- walkthrough -->
コードを見ずに次の問いへ答え、答えの根拠行を後から探します。Iter cloneは独立かということです。Map duplicate policyは入口でどう違うかということです。CellとRefの同期モデルは何かということです。StringCollector finishの責務は何かということです。inferenceとvalidationは何が違うかということです。stats mergeに何が不足し得るかということです。答えと証拠が一致すれば、本巻の読解軸を次へ移せます。

本巻の目的は、runtimeを単なる便利関数集として眺める段階から、表現と契約をコードで検証できる段階へ読者を移すことでした。43のTier A対象は独立した43項目ではなく、値が生まれ、共有され、進み、集約され、検査される一本の実行モデルを構成します。そのモデルを保ったまま個々の関数へ戻れることが、「ソースコード完全解説」という題名に対する本巻の答えです。

### 30.4 目的別の再読経路

初めて実装へ変更を加える読者は、まず第1節の時間モデル、第19節の横断case、第23節の変更workflow、第25節の不変条件を読み、それから担当fileの節へ戻るとよいです。性能を調べる読者はarena保持、list depth、Tableのstale order record、RuntimeVec capacity、iteratorのPending loop、統計mergeを一本につなぎます。安全性を監査する読者はCellのunsafe `Send`と`!Sync` assertion、Refのguard/poison、raw capacity処理、UTF-8 finish、FFI境界を優先します。API設計を評価する読者はduplicate policy、error消失、Collector Stage、Schema inferenceの二段階化を比較すると、現行contractと代替案の差をつかみやすいです。

どの経路でも、解説文だけで判断を閉じないことが大切です。本文で示したsource ownerを開き、型定義からconstructor、正常branch、failure branch、testの順にたどります。commentと実装が違えば実行可能なtestを証拠とし、それでも公開仕様を決められなければ不確実性を残します。完全解説とは、すべてを確実だと言い切る文章ではありません。確定した契約、現在の実装詳細、合理的な推論、未検証のriskを読者が区別できる文章です。

#### 30.4.1 walkthrough 237: 一時間の再読

<!-- walkthrough -->
変更対象一fileについて、owner、保持するstate、正常遷移、失敗遷移、観測面、既存test、compiled routeを一枚にまとめます。その一枚から説明できないbranchだけを本文とsourceへ戻って調べます。全巻を最初から読み直さずとも、共通軸を使って必要な深さへ到達できます。
