# Reml コンパイラ・ソースコード完全解説　第7巻

> **2026-09-21 current差分:** graph callableの潜在効果と `CapabilityRequirementSet` が現行ownerである。旧宣言body専用walkerと `ConductorCapabilityContract` は廃止対象であり、通常function/closure/module境界のeffect carrierへ統合する。

# Trait、Effect、Capability、Stage――型が正しいプログラムを「実行してよい」形へ変える

実装基準コミット: `5f53bde5d9cb774ca762f833b98cdfb6430807cf`

## 1. 型が決まっても、呼び先と実行権限はまだ決まらない

前巻では、構文木に含まれる未確定の型が、型変数、制約、単一化、汎化、具体化を経て typed tree に固定されるところまでを追いました。しかし、型が一致したという事実だけではコンパイラの仕事は終わりません。`x.show()` の `show` はどの実装を呼ぶのでしょうか。型変数 `T` に対する `Show::show(x)` は、`T` が呼び出し時まで分からないとき、何を引数として運べばよいのでしょうか。`perform io::read(path)` は型として整合していても、利用可能な capability とstageを満たしているのでしょうか。`handle` はeffectが宣言したすべてのoperationを実装しているのでしょうか。これらは「式の型」とは別の証拠とpolicyを必要とします。

本巻でいう**証拠**とは、抽象的な要求を具体的な実装へ結び付ける情報です。traitについてはimpl IDや辞書parameterが証拠になります。effectについてはhandlerのoperation集合、functionのeffect annotation、runtime capability IDが、それぞれ異なる層の証拠になります。ここで「辞書」は文字列キーのmapを意味しません。型クラスやtraitの要求を実行可能な実装選択へ変換するため、コンパイラが関数へ追加する隠れたparameterと、その選択tagを指します。

**policy**は、その証拠を受理してよい条件です。Reml frontendではcapabilityごとにstable、beta、experimentalという段階が割り当てられ、実行文脈が要求stageを満たすかを判定します。さらに、要求されたcapability IDが実行時の提供集合にあるかを調べます。stageは「新しいほど優れている」という製品評価ではありません。危険性や成熟度に応じて利用を明示させるための順序付きラベルです。

最後に**carrier**があります。carrierは、すでに行われた判断を次段へ運ぶデータ構造です。`TypedExpr`、`DictRef`、`TypedEffectMeta`は候補探索をしません。driverが決めたimpl、辞書参照、effect、stage要求を保存し、後続のMIR loweringや出力へ渡します。この「判断するコード」と「判断を運ぶコード」の分離を崩すと、typed nodeのenum一覧は読めても、なぜその値になったかを説明できなくなります。

本巻は二つの入力を最後まで追います。第一は、where boundを持つ抽象関数のtrait method callです。receiver型が具体的なら直接implへ落ち、未確定で複数implがあり得るなら辞書dispatchへ変わります。第二は、effect operationの`perform`です。型推論はfreshな結果型とcapability制約を作り、handler検証はoperation集合を照合し、capability検査はeffect名を正準IDとstageへ変換し、診断層は差分を機械可読metadataへ写します。

この二つは別機能に見えるが、共通する設計問題を持ちます。どちらも「名前だけでは足りない」ということです。traitには宣言identity、全trait引数、target型、where requirementが要ります。effect名にはtaxonomy、capability ID、stage、提供集合が要ります。frontendは診断回復用のtyped treeを可能な範囲で作る一方、trait候補がmissing・ambiguous・自由型変数・cycleなら任意候補を実行意味へ昇格させずfail-closeにします。stage mismatchでcapability不足検査を短絡する経路とは、回復可否を分けて読む必要があります。

```mermaid
flowchart LR
  A["AST と型"] --> B["trait/effect の証拠探索"]
  B --> C["policy 判定"]
  C --> D["typed carrier"]
  C --> E["diagnostic / audit metadata"]
  D --> F["次巻: MIR lowering"]
```

## 2. 七つのファイルを三層に分ける

対象は七ファイルだが、ファイル順に読んではいけません。中心にある`typeck/driver.rs`は二万行を超え、型推論、trait、effect、stdlib surface、native gateなどが同居しています。先頭から通読すると、本巻の状態遷移が周辺機能に埋もれます。そこで、証拠生成、policy、carrier/projectionの三層に置き直します。

証拠生成の中心は`driver.rs`です。宣言を走査してimpl索引を作り、callのreceiver型を使って候補を選び、必要なら辞書parameterを作ります。同じdriverがeffect名とoperationを収集し、handlerを検証し、`perform`、`resume`、`handle`を推論します。巨大ファイルであっても、入口、索引構築、式branch、post-pass rewriteという四地点を結べば、本巻の経路は追えます。

policyの核は`typeck/capability.rs`と`typeck/env.rs`です。前者はeffect名をcapability descriptorへ正規化し、後者はstageの値と要求、CLI・registry・環境から得る実行文脈を定義します。`driver.rs`の`detect_capability_violations`はこの二つを呼び、使用箇所ごとにstageと提供集合を照合します。

carrierは`semantics/typed.rs`にあります。`DictParam`、`DictRef`、`TypedEffectCall`、`TypedHandlerDecl`、`TypedEffectMeta`を先に眺めると結果のshapeは分かるが、生成規則は分かりません。本巻ではdriverの決定後に戻って読みます。診断projectionは`effects/diagnostics.rs`と`diagnostic/effects.rs`です。前者は一件のstage mismatchをnested/flat JSONへ写す小さなbridge、後者はstage context、runtime capability、provider、manifest、bridge signalをまとめる大きな監査bridgeです。`effects/mod.rs`は公開境界だけを持ちます。

```mermaid
flowchart TB
  subgraph Evidence["証拠生成"]
    D["typeck/driver.rs"]
  end
  subgraph Policy["policy"]
    C["typeck/capability.rs"]
    S["typeck/env.rs の stage"]
  end
  subgraph Carrier["carrier / projection"]
    T["semantics/typed.rs"]
    ED["effects/diagnostics.rs"]
    DA["diagnostic/effects.rs"]
    M["effects/mod.rs"]
  end
  D --> C
  D --> S
  D --> T
  C --> ED
  S --> ED
  S --> DA
  ED --> M
```

ソースを読むときは、構造体のfield名だけで契約を推測しません。たとえば`StageContext.runtime`も`capability`も`StageRequirement`だが、前者は実際のruntime側stage、後者はcapability利用へ課す要求として使われます。名前だけなら両方「要求」に見えます。実際の意味は、`detect_capability_violations`が`runtime_stage.satisfies(&required_stage)`と呼ぶargument位置によって確定します。

同様に`dict_ref_ids`というfieldは、式が隠し引数としてすぐ辞書objectを受け取ることを意味しません。現実装の辞書は整数tagと生成された分岐で表されます。`DictRef`は解決済みimplを参照するevidence record、`DictParam`は抽象関数が受け取る選択parameter、各typed nodeの`dict_ref_ids`はそのnodeが参照するrecord番号です。三者を「辞書」と一括りにすると、rewrite前後を説明できません。

## 3. Trait はmethod表ではなく、要求と実装の対応関係である

traitは、あるtarget型が提供すべきmethodの契約を名前付きで表します。implは、その契約を特定targetへ与える宣言です。この一般的な説明だけではcompiler sourceを読めません。driverが必要とするのは、少なくとも二種類の検索です。一つは「trait `Show`がtarget `i64`へ実装されているか」ということです。もう一つは「trait `Show`のmethod `show`をtarget `i64`で呼ぶ関数は何か」ということです。前者はwhere requirementの充足判定に使い、後者はcall desugaringに使います。

`collect_trait_impl_index`が作る`TraitImplIndex`は、現行実装では文字列tupleではなく構造化keyを使います。概念的には次のmapです。

```text
TraitObligationKey {
  trait_identity: (declaration module, declaration id, schema version),
  trait_arguments: [Type, ...],
  target: Type
} -> [ImplIdentity, ...]
```

値が配列なのは、重複や曖昧性を索引構築時に勝手に上書きしないためです。後段は候補数を観察できます。一方、`collect_trait_method_impls`が作る`TraitMethodImplIndex`は二段のmapになります。

```text
(TraitObligationKey, method declaration id)
  -> [TraitMethodImpl { impl_identity, function_name, requirements }, ...]
```

method呼び出しを実関数へ変えるには`function_name`が要ります。また、impl自身にwhere clauseがあれば、targetだけが一致しても呼べないことがあるため`requirements`を保持します。この二つのindexは似ているが代替関係ではありません。存在確認のindexと、実行先選択のindexです。

```mermaid
flowchart LR
  I["impl Show for Int"] --> A["TraitImplIndex\n(obligation key)->impl identity"]
  I --> B["TraitMethodImplIndex\n(obligation key, method id)->function"]
  A --> W["where requirement 判定"]
  B --> C["call desugar"]
```

<!-- walkthrough -->
### Walkthrough 1: 一つのimplが二つの検索路へ入る

仮に`impl Show for Int`が`show`を実装するとします。宣言収集はtraitの宣言module・宣言ID・schema version、全trait引数、正規化済みtarget型からobligation keyを作ります。impl側もmodule・宣言ID・schema versionを含む`ImplIdentity`を持ち、method実装にはlowering前から呼べる生成関数名が与えられます。存在indexとmethod indexは同じobligation keyを共有するため、同名trait、異なるtrait引数、異なるtargetが相互に上書きされません。

重要なのは、indexが宣言の正しさをすべて保証するわけではないことです。duplicate impl検査は別passにあります。indexは重複を配列に残し、call resolutionは候補が複数ならambiguous violationを作ります。宣言検証と利用時解決が二重に防御するため、一方の診断があるから他方が不要とは限りません。

## 4. target identity は表示文字列ではなく、構造化型の正規形である

trait indexのkeyには正規化済みの`Type`を置きます。表示labelはdiagnosticとartifact表示のprojectionであり、選択のauthorityではありません。builtin aliasは正規化して同一identityへ寄せる一方、newtypeはnominal identityを保ちます。したがって表示が似ているだけではimplが一致せず、同じ短名を持つ別moduleのtraitも宣言identityで区別されます。

この区別は改修時に重要です。新しいbuiltin aliasを加えたとき、parserが型名を受理し、`Type`へ変換できても、trait target normalizerを更新しなければimplが見つからないことがあります。逆にnormalizerだけを広げると、trait選択では同じに見えるが、単一化や表示では異なるという不整合を作り得ます。

具体targetが確定していればsolverは構造化obligation keyで直接候補を求めます。未解決の型変数を含むなら任意の候補へ落とさず、calleeの`Scheme`が持つobligationをcallerへinstantiateし、同じsubstitutionを型とobligationへ適用します。抽象関数のbodyではその要求を辞書parameterとして運び、具体callerでmissing・ambiguous・cycleをfail-closeに判定します。

<!-- walkthrough -->
### Walkthrough 2: `Int`はなぜ`i64`のimplへ届くのか

callの第一引数が推論され、solverのsubstitutionを適用した結果がbuiltin `Int`だとします。`impl_target_label_from_type`はlabelを得てnormalizerへ渡します。結果`i64`がmethod indexのtarget keyになります。impl宣言側も同じnormalizerを通っていれば一致します。このとき成功を生むのは文字列`Int`の直接比較ではなく、両側が同じ正規化境界を通るという不変条件です。

<!-- walkthrough -->
### Walkthrough 3: 型変数は「missing impl」ではない

同じcallのreceiverが`'t7`のままなら、関数のstructured obligationと結び付けて辞書dispatchを立てます。候補implが一件しかなくても隠し辞書parameterを省略しません。これにより、関数値化、alias、return、closure capture、再帰・相互再帰の経路が「たまたま一件の実装」への暗黙specializationへ変わらず、caller側の契約検査を必ず通ります。

## 5. where requirement は真・偽・未確定の三値で読む

implに別traitの要求が付くことがあります。たとえば「`Eq T`が実装されているときだけ`SetLike T`を提供する」という形です。driverはwhere predicateを`TraitRequirement { trait_name, target_ty }`へ変えます。候補filterの`requirement_satisfied`は`bool`ではなく`Option<bool>`を返します。

- `Some(true)`: target型が具体的で、対応するimpl keyがindexにある。
- `Some(false)`: target型が具体的だが、対応implがない。
- `None`: target型にfree type variableが残り、現時点では判定できない。

この`None`はerrorではありません。抽象関数の型変数に対するwhere requirementは、呼び出し側で具体化されるまで未確定であり得ます。`resolve_trait_method_impl`は候補ごとにrequirementsを調べ、`Some(false)`が一つでもあればrejectします。`None`の場合でも候補を残します。コードには`unknown` flagがありますが、unknownでも最終的に`satisfied.push(candidate)`へ進みます。つまり、現在の選別は「証明できた候補だけ」ではなく「反証された候補を除いた残り」です。

```mermaid
flowchart TD
  R["requirement"] --> F{"free type variable?"}
  F -- yes --> U["None: 候補を保持"]
  F -- no --> K{"impl indexにkeyあり?"}
  K -- yes --> T["Some(true): 保持"]
  K -- no --> N["Some(false): reject"]
```

この設計は回復性を高める一方、保証の読み方を変えます。候補が返ったというだけで、そのwhere requirementがすべて具体的に証明済みとは限りません。後続の型具体化や辞書evidenceが必要です。新しい検証を追加するとき、`None`をfalseへ潰すとgeneric codeを誤って拒否します。trueへ潰すと未検証を証明済みと誤認します。三値を維持したまま、どのphaseで確定させるかを設計しなければなりません。

<!-- walkthrough -->
### Walkthrough 4: 反証された候補だけを落とす

候補Aが`Eq Int`を要求し、indexにそのimplがあります。候補Bが`Hash Bool`を要求し、indexにありません。候補Cが`Eq T`を要求し、`T`がfree variableだとします。Aはtrue、Bはfalse、Cはunknownになります。resolverはAとCを返し、Bのrequirement labelをblocked一覧へ入れます。利用側はAとCの二候補を曖昧と判断し得ます。unknownを隠さず候補数へ反映するためです。

## 6. orphan と duplicate は、候補解決より前に宣言の所有権を守る

trait implementationにはcoherence、すなわち同じ要求に対する実装選択が一貫するための規則が要ります。Reml frontendの`detect_orphan_impls`は、traitがローカルであるかtarget型がローカルであれば許可し、どちらも外部ならviolationにします。これがorphan ruleです。目的は、第三者が外部traitと外部型の組合せへ勝手にimplを加え、別moduleの選択を不安定にすることを防ぐ点にあります。

`detect_duplicate_impls`はtrait referenceのrender結果とtargetのrender結果をkeyにし、同じ組合せが再登場したら以前のspanとともにviolationを作ります。ここではcall時の正規化labelとは異なり、宣言表現を基に重複を捉えることに注意したいです。宣言検査、index key、call target labelで文字列化地点が複数あるため、alias追加時には三者を確認する必要があります。

<!-- walkthrough -->
### Walkthrough 5: local traitは外部targetへ実装できる

現在のmoduleで`trait Render`を宣言し、外部libraryの型`ForeignDoc`へimplするならtrait側がlocalなので通ります。外部trait`ForeignRender`をlocal型`Doc`へ実装する場合はtarget側がlocalなので通ります。両方が外部ならorphan violationです。これは「外部型へimplしてはいけない」という単純な規則ではありません。組合せの少なくとも一辺を現在のmoduleが所有するかを見ます。

<!-- walkthrough -->
### Walkthrough 6: duplicateを消さずに残す理由

同じtrait/targetのimplが二つあったとき、mapへの後勝ちinsertだけなら一方が消え、call結果が宣言順に依存します。現実装はduplicate violationを作り、method indexでは候補配列を保持します。利用時にもambiguousを観測できます。エラーのあるprogramに完全な意味を与えるわけではありませんが、どの宣言が衝突したかと、どのcallが影響を受けたかを一度のcompileで示しやすくなります。

## 7. method call と qualified trait call は入口が違う

call推論branchは、calleeの構文からmethod call、receiver method、qualified callなどを識別します。trait methodの主要経路は二つあります。method名だけから探す経路と、owner traitが明示されたqualified経路です。

method名だけの経路では、第一引数を推論しsubstitutionを適用してtarget labelを作ります。`resolve_trait_method_by_name`はmethod indexの全keyを走査し、method名が一致するtraitそれぞれについてtarget候補を解決します。そのため異なるtraitが同じmethod名を持てば、targetが同じでも複数候補になり得ます。候補がゼロならmissing violation、複数ならtrait名一覧付きambiguous violationを記録します。それでも候補があれば先頭を選び、calleeをimplの生成関数名へ置き換え、`QualifiedCall`にtrait名、method名、impl IDを保存します。

qualified経路ではownerをtrait declaration identityへ解決し、全trait引数・target・method declarationを含むkeyで検索します。候補ゼロならimpl missing、複数なら全`ImplIdentity`付きambiguousを記録します。どちらも先頭候補へdesugarせず、公開可能MIRの生成をfail-closeに止めます。診断収集用の部分treeが残っても、実行選択が確定したことにはなりません。

```mermaid
flowchart TD
  C["call"] --> Q{"trait owner明示?"}
  Q -- no --> N["method名で全traitを探索"]
  Q -- yes --> E["指定trait/methodだけ探索"]
  N --> K{"候補数"}
  E --> K
  K -- 0 --> M["missing violation"]
  K -- 1 --> D["impl functionへdesugar"]
  K -- 2以上 --> A["ambiguous violation + 先頭で回復"]
```

<!-- walkthrough -->
### Walkthrough 7: 同名methodの曖昧性

`Show::render(Int)`と`Debug::render(Int)`があり、call構文がownerを示さず`render(x)`として解釈されるとします。`x`が`Int`へ確定するとby-name resolverは両traitを集約します。driverは`trait_method_ambiguous`を記録し、候補配列の先頭をdesugared calleeにします。typed callには選ばれたownerとimpl IDが入るが、violationもreportに残ります。typed treeだけを見て「Showが正しく選ばれた」と結論してはいけません。

<!-- walkthrough -->
### Walkthrough 8: qualified callは探索空間を狭める

同じ宣言集合でも`Show::render(x)`なら`Debug`は探索対象外になります。`Show`内に`Int`候補が一つならdirect dispatchできます。qualified syntaxは単なる表示上の修飾ではなく、resolverへ与えるowner constraintです。

## 8. unresolved receiver が dictionary dispatch へ切り替わる条件

qualified trait callの第一引数が型変数のままでも、常に辞書へ進むわけではありません。driverは現在の関数のwhere clauseからtrait名集合を作って`FunctionContext`へ渡します。owner traitがその集合に含まれる場合だけ、抽象的な要求として扱います。

次に`resolve_single_trait_method_impl`が、そのtrait/methodについて全targetを横断し、実装がちょうど一つかを調べます。一件だけならreceiver型が未確定でも、その実装以外に選択肢がないとして直接化します。二件以上またはゼロなら`dict_dispatch_call`をtrueにします。戻り型がまだ得られなければ、method実装の型を環境から引いて最初に見つかったArrowのresultを使います。この「最初の戻り型」は全implのsignature一致をここで証明する処理ではありません。

辞書dispatch時には通常のcallee signature unifyをskipする経路があります。具体calleeへdesugarできていないためです。代わりに`dict_dispatch_return`があればcall結果型へ使います。したがって、辞書化はcall推論の後付けannotationではなく、callee推論とsignature unifyの制御flowを変えます。

<!-- walkthrough -->
### Walkthrough 9: `where T: Show`と二つのimpl

関数`describe(x: T) where T: Show`の中で`Show::show(x)`を呼ぶとします。moduleには`Show for Int`と`Show for Str`があります。`x`の型は関数内では`T`なのでtarget labelを作れません。where trait集合には`Show`があります。single resolverは二実装を見て一件に絞れず、driverは辞書dispatchを選びます。call結果はShow methodのreturn型から推定され、typed qualified callのimpl IDは空のまま残ります。この空値が後のrewriteの目印になります。

## 9. `DictParam`は抽象関数の選択入力である

辞書dispatchを選んだcallがあるだけでは、関数signatureに何を加えるか決まりません。`collect_dict_params`は関数のwhere requirementsとtrait impl indexを使い、必要な辞書parameterを組み立てます。

処理には三つの絞り込みがあります。第一に、同じtrait名は`seen`集合で一度だけ扱います。target型が異なってもtrait名単位でdedupされます。第二に、trait impl indexからそのtraitに属する全impl IDを集め、sortとdedupを行います。第三に、impl IDが複数ある場合だけ`DictParam`を作ります。一件なら選択tagを渡す必要がないという設計です。

生成される名前は`__dict__{Trait}`です。`target_ty`にはsubstitution適用後の要求target型のlabel文字列、`impl_ids`には候補一覧、`param_index`には元の関数parameterのどれがtarget型と一致するかが入ります。parameter探索はbindingの型とrequirement target型の等値で行われます。対応parameterが見つからないrequirementは、その場で`continue`され、`DictParam`自体が作られません。

```rust
pub struct DictParam {
    pub name: String,
    pub trait_name: String,
    pub target_ty: String,
    pub impl_ids: Vec<String>,
    pub param_index: usize,
}
```

この構造はvtableそのものではありません。実装関数pointerをfieldとして持たず、候補impl IDと整数parameterの対応を保持します。後段のrewriteが整数tagをmatchし、対応する生成関数を呼びます。

<!-- walkthrough -->
### Walkthrough 10: `__dict__Show`が作られる

前節の`T: Show`にInt/Str二候補があれば、`collect_dict_params`は`Show`のimpl ID二件をsortし、`__dict__Show`を作ります。requirement target `T`が関数parameter `x`の型と一致すれば`param_index`は`x`の位置になります。calleeを呼ぶ側ではそのargument型からどのimpl tagを渡すか計算できます。

<!-- walkthrough -->
### Walkthrough 11: implが一件なら辞書parameterは作られない

moduleに`Show for Int`しかないならimpl ID配列長は一です。`collect_dict_params`はparameterを作りません。unresolved receiverのcall branchもsingle resolverで直接implへ落とせます。索引構築とparameter生成が同じ「一候補なら静的に決める」という方針を共有しています。

## 10. `DictRef`はcall-siteの解決証拠である

`DictParam`と別に、typed moduleは`dict_refs: Vec<DictRef>`を持ちます。call推論で具体implが解決されたとき、`register_dict_ref`は現在の配列長をIDにし、impl ID、span、requirements、receiver型をdraftへ保存します。typed expressionはそのIDを`dict_ref_ids`へ入れます。

```rust
pub struct DictRef {
    pub id: DictRefId,
    pub impl_id: String,
    pub span: Span,
    pub requirements: Vec<String>,
    pub ty: Type,
}
```

これにより、同じtyped callに実行先calleeと解決evidenceの両方が残ります。後続処理や観測系は、式treeを再探索してtrait resolverを再実行せず、IDからmodule-level recordへ到達できます。`DictRefId`は現在`usize`であり、module内vectorの位置として生成されます。永続的なglobal IDではありません。

effectの`perform`も`register_dict_ref`を呼びますが、そこでは`impl_id`fieldへeffect名を入れ、requirementsは空、型はargument型です。名称上はDictRefでも、trait implだけに限定されたrecordではないことが分かります。この多用途性は便利ですが、consumerが`impl_id`を常に`Trait::Target`形式と仮定すると壊れます。

<!-- walkthrough -->
### Walkthrough 12: concrete trait callのrecord

`Show::show(1)`が`Show::i64`へ解決されると、spanはcall位置、impl IDは解決候補、tyはresolved receiver型、requirementsは候補implのwhere requirement labelになります。typed callの`dict_ref_ids=[n]`からmoduleの`dict_refs[n]`へ辿れば、なぜそのcallがそのimplを使うかを調べられます。

## 11. 辞書dispatch rewriteはcallを整数matchへ変える

型推論とtyped finalizationが終わった後、`apply_dict_passing`がtyped moduleへpost-passを適用します。第一段の`rewrite_expr_for_dict_dispatch`は、辞書parameterを持つ関数のbodyを再帰的に巡回します。目印は`QualifiedCallKind::TraitMethod`で、`impl_id`が`None`であるcallです。ownerからtrait名を取り、その関数の`DictParam`を探します。

対応parameterがあれば、`impl_ids`を列挙します。各impl IDからtarget segmentを取り出し、照合用labelを作り、生成関数名`impl__{target}__{method}`を組み立てます。元callのargumentをcloneし、第一引数のtyped typeをtarget型へ調整したcallを候補ごとに作ります。最後の候補をfallbackとし、残りを整数patternのmatch armにします。match targetは`__dict__Trait`というInt型identifierです。

```mermaid
flowchart LR
  B["Show::show(x)\nimpl_id=None"] --> M{"match __dict__Show"}
  M -->|0| I["impl__i64__show(x)"]
  M -->|1 / fallback| S["impl__Str__show(x)"]
```

この変換はtraditionalな「method pointerの集合を持つ辞書」とは違います。整数tagをswitchし、compilerが知る全候補関数へのcallを静的に生成します。候補追加はmatch arm追加につながります。候補順序がtag ABIの意味を持つため、`collect_dict_params`でsortしていることが再現性に重要です。

fallbackは有効implを呼ぶdefaultではありません。現行branchは元の未解決qualified callをreject表現として残し、後段validationを失敗させます。したがって範囲外tagが最後の実装へ落ちることはありません。compiler自身が作るtagと候補identity tableの整合だけでなく、不正tagを実行意味へ昇格させないこともnegative oracleで固定します。

<!-- walkthrough -->
### Walkthrough 13: 二候補のrewrite

候補配列が`[Show::Str, Show::i64]`にsortされたとします。列挙順にtag 0と1が付きます。rewriteは一方を明示arm、最後をfallbackにします。call siteでStr argumentに対して`dict_param_tag`が同じ配列のtarget labelを比較し0を返せばStr関数へ行きます。i64なら1でfallbackへ行きます。正しさはproducerとconsumerが同一のsort済み配列を共有することに依存します。

### 現行補足――Cycle 4追補: tag fallbackをsemantic contractから除く {#cycle4-v07-dictionary-fail-close}

本巻が非保証として挙げたtag fallbackは、Cycle 4で一段狭くなりました。dictionary parameterの候補はtraitごとにsort/dedupされ、そのindexがvalid tagになります。この表で0は第一候補であり、「解決不能」を兼ねられません。argument欠落や型不一致をtag 0へ落とす経路は削除され、valid tagを生成できないcallは後段でfail-closeします。

生成matchのwildcardも変更されました。旧形は候補listの最後のimpl bodyをwildcardへ置き、未知tagでもそのimplを実行していました。現行wildcardは元の未解決qualified callを保持します。後段validatorは未解決callを正常な実行対象として受理しないため、候補外tagが任意implへ到達しません。

この設計は「ambiguous traitを完全に診断できるようになった」という主張ではありません。candidate 0件・複数件の診断語彙やsource spanをさらに豊かにする余地はあります。確定した保証は、型情報の欠落を既存implの成功へ変換しないこと、namespaceを含むtrait identityを完全prefixで照合すること、valid programのtag順序を維持することの三点です。

## 12. 第二段rewriteは辞書argumentをcall graphへ伝播する

body内部の抽象trait callをmatchへ変えても、`__dict__Show`parameterへ値を渡さなければなりません。`apply_dict_passing`はまず、辞書parameterを持つ全関数を`dict_function_map`へ登録します。次にすべてのtyped functionを巡回し、第一段rewriteの後、`rewrite_expr_add_dict_args`を適用します。

第二段はcallのcallee名を見て、calleeが辞書parameterを持つ関数なら隠しargumentを追加します。各`DictParam`の`param_index`から元argumentを選び、その型と`impl_ids`を`dict_param_tag`へ渡します。target labelが候補impl IDと一致すればその配列indexをInt literalにします。call側のargumentが不足するか、型labelが候補に一致しない場合は0へfallbackします。parameter indexは辞書収集時に対応bindingが見つかった場合だけ保存される`usize`です。

このrewriteは通常functionだけでなくactive pattern、actor spec、module bindingのbody/valueにも適用されます。一方、`dict_function_map`を作るのはtyped moduleのfunctionsです。どのdecl種がcall graph propagationの対象かを変更するときは、生成元mapと巡回先の両方を監査する必要があります。

```mermaid
sequenceDiagram
  participant P as apply_dict_passing
  participant F as dictionary function
  participant B as body call
  participant C as caller
  P->>F: dict_paramsをmapへ登録
  P->>B: unresolved trait callをmatch化
  P->>C: callee名を検出
  C->>F: 元args + 整数tag
```

<!-- walkthrough -->
### Walkthrough 14: callerにtagが足される

`describe(42)`のcallee `describe`が`__dict__Show`を持ち、その`param_index`が0だとします。第二段rewriteはargument 0のtyped type `Int`を正規化し、候補impl target `i64`と一致するindexを探します。見つかったindexをInt literalとして末尾へ追加し、概念上`describe(42, 1)`へ変えます。function body側はこの1をmatchして`impl__i64__show`を呼びます。

<!-- walkthrough -->
### Walkthrough 15: 情報不足時のtag 0

call argument数が`param_index`に届かない場合、または型labelが候補に一致しない場合、helperは0を返します。この回復はcompileを継続させるが、正しいimpl選択を保証しません。debug時に「なぜ常に最初のimplへ行くのか」を調べるなら、match rewriteだけでなく`DictParam.param_index`、call argumentのfinal type、impl ID target segmentを順に確認します。requirementとsource parameterが一致しなければ、より前の`collect_dict_params`で辞書自体が作られません。

## 13. 辞書渡しについて保証されること、されないこと

ここまでのsourceから、現在のdictionary passingを過大評価せず記述できます。

保証されるのは、module内で収集された複数impl候補がsort/dedupされ、抽象関数へ整数parameterとして追加され、その同じ候補集合に基づくmatchへtrait callが変換されることです。concrete receiverでは可能な限りdirect impl functionへdesugarされ、`DictRef`が解決evidenceを保存します。typed treeの多くの再帰variantをrewriteが辿るため、blockやmatch、lambda、effect nodeの内部にあるcallも変換対象になります。

保証範囲も限定します。辞書はmethod pointerを持つfirst-class objectではなく、構造化identity tableに対応する整数carrierと生成matchです。範囲外tagは有効implへfallbackせず拒否します。同じtraitでもtrait引数またはtargetが異なれば別`TraitObligationKey`・別dictionary parameterとして保持します。impl targetをID文字列から逆算せず、`ImplIdentity`のfieldを使います。impl conformanceはmethod parameter/result、effect、varargs、async/unsafe、method generic、method whereを宣言時に検査します。associated typeは専用unsupported診断で一度だけ拒否し、対応済みと誤認させません。

これらを「バグ一覧」として読むのも適切ではありません。frontendがerror recoveryをしながら一つのtyped reportに複数問題を集めるための選択と、将来強化すべき安全境界が混在するからです。変更するなら、まず期待する意味を決めます。たとえば範囲外tagをdiagnosticにしたいなら、どのphaseでtagが値として現れ、MIR/runtimeにどの表現を渡すかまで設計する必要があります。単にfallback armを消すだけでは、match exhaustivenessやtyped node shapeへ影響します。

### 読解チェック

ここまで読んだ時点で、次をsourceへ戻って答えられるはずです。

1. impl存在indexとmethod実装indexはなぜ別か。
2. free type variableを持つwhere requirementはなぜfalseではないか。
3. ambiguous violationの後にもtyped calleeが存在し得るのはなぜか。
4. `DictParam`、`DictRef`、`dict_ref_ids`の所有者と寿命はどう違うか。
5. tag 0が正しい選択と回復fallbackの両方になり得るのはなぜか。

次は、同じdriverがeffect宣言、`perform`、`resume`、`handle`をどのように型付きcarrierへ変え、その使用をcapability/stage policyへ渡すかを読みます。

### 現行補足――RPB4I追補: ユーザー定義traitの現行制約 {#rpb4i-v07-user-trait-constraints}

ユーザー定義traitはqualified call `Label::label(value)`とreceiver callを型検査できます。generic consumerの`where T: Label`は、callee内で自由にimpl探索し直す許可ではなく、callerが一意に選んだdictionaryを受け取る制約です。候補なしと複数候補はそれぞれ`typeclass.impl.missing`、`typeclass.impl.ambiguous`で停止し、duplicate identityも受理しません。このfail-closed性がtrait制約の意味を支えます。

coherence identityはtrait argumentとtarget型を正規化して比較します。aliasはrepresentation-transparentなので元型と重複し、newtypeはnominalなので別implを持てます。ただし現在のduplicate検査はmodule内を中心とし、package横断のowner、orphan rule、metadata mergeは設計済みdeferredです。またrecord literalだけからのtarget identityには注釈が必要な経路が残ります。traitを「完全対応」または「未対応」の二値にせず、解決単位と境界を明記します。

## 14. Effect は「副作用がある」という印ではなく、operationの名前付き契約である

effectを単なる`impure` flagとして捉えると、RemlのASTとtypecheckerの構造を説明できません。effect宣言は名前とoperation集合を持ちます。`perform`はそのoperationを要求し、handlerはoperationごとの本体とreturn clauseを提供し、`resume`は中断された計算へ値を返します。functionのeffect annotationは、そのfunction bodyがどのeffect categoryを使用するかを静的に表明します。runtime capabilityは、実際の実行文脈がそのcategoryを許可するかを表します。似た名前が現れても契約は別です。

driverはmodule直下だけでなくnested module declarationも走査し、effect名とoperation名を収集します。`collect_effect_names`はeffect名の集合、`collect_effect_operation_names`はeffect名からoperation名集合へのmapを作ります。handler検証は後者を使います。ここでも二つの索引がある理由はtraitと似ています。`@handles`属性の参照先確認にはeffect名だけで十分ですが、handler completenessにはoperation集合が必要です。

effect syntaxそのものには早期feature gateがあります。typecheck configurationの`experimental_effects`が無効なとき、effect declaration、`perform`、`resume`、`handle`の使用を検出して違反にします。一方、functionのeffect annotationは同じsyntax gateの扱いではありません。したがって「effectをannotationしたからexperimental featureが必要」「experimentalを有効にしたからruntime capabilityも提供された」という推論はどちらも成り立ちません。

```mermaid
flowchart LR
  E["effect宣言"] --> O["operation集合"]
  P["perform"] --> T["型制約 / typed call"]
  H["handler"] --> V["operation completeness"]
  A["function effect annotation"] --> S["unsafe/audit/io 静的検査"]
  R["runtime capabilities"] --> C["stage / 提供集合検査"]
```

<!-- walkthrough -->
### Walkthrough 16: 一つのeffect名が三つの場所で別の意味を持つ

`Console` effectに`write` operationがあるとします。handler検証では`Console`はoperation集合を引くkeyです。`perform Console::write(x)`の型推論ではeffect identifierが`Constraint::HasCapability`の名前と`TypedEffectCall.effect`へ入ります。capability検査では収集されたeffect名を`CapabilityDescriptor::resolve`へ渡し、標準taxonomyに一致すればruntime capability IDへ変換します。どの段でも同じ文字列が現れ得ますが、照合対象は宣言、型制約、実行policyと異なります。

## 15. Handler completeness はoperation集合の差分として検証される

`validate_handler_implementations`は宣言として置かれたhandlerと、式内の`handle ... with handler`の双方を訪問します。各`HandlerDecl`について、まずhandler名に対応するeffect operation集合を引きます。見つからなければ`handler_unknown_effect`を記録してreturnします。未知effectでは「どのoperationが不足か」を計算する基準自体がないためです。

effectが見つかればentriesを走査します。`HandlerEntry::Operation`だけがimplemented集合へ入ります。operation名が宣言集合にあれば追加し、なければ`handler_operation_unknown`を作ります。走査後、宣言集合からimplemented集合を引いた差分が空でなければ`handler_operation_missing`を作ります。return entryはeffect operationではないのでcompletenessの充足には数えません。

この順序により、一つのhandlerが未知operationを一つ持ち、別の必須operationを欠く場合、二種類のviolationが同時に出ます。最初の誤りで検証全体を止めません。missing一覧は`HashSet`由来のため、表示順の安定性が必要なら診断constructorまたはrenderer側のsortも確認すべきです。

```mermaid
flowchart TD
  H["HandlerDecl"] --> E{"effect名あり?"}
  E -- no --> U["unknown effect / return"]
  E -- yes --> W["Operation entriesを走査"]
  W --> X["未知operationを診断"]
  W --> I["implemented集合"]
  I --> D["declared - implemented"]
  D -->|非空| M["missing operation診断"]
```

<!-- walkthrough -->
### Walkthrough 17: unknownとmissingを同時に得る

effect `State`が`get`と`put`を宣言し、handlerが`get`と`delete`だけを実装するとします。`get`はimplementedへ入ります。`delete`はunknown operation violationになります。差分計算では`put`が残り、missing violationになります。`delete`を見た時点でhandler全体を無効化しないため、利用者は一度のcompileで両方を直せます。

`@handles`属性の検証は別経路です。function、active pattern、impl function、nested moduleを巡回し、属性が参照するeffect名が集合にあるかを確認します。属性が正しくてもhandler entriesが完全とは限らず、handlerが完全でも属性参照が正しいとは限りません。この二つを一つのpassへ無理に統合しないことが、診断の責務を明確にします。

## 16. `perform` はfresh結果型、capability制約、参照recordを同時に作る

`infer_expr_with_state`の`ExprKind::PerformCall` branchは、まずargumentを通常の共有stateで推論します。次にoperationの戻り型としてfresh type variableを一つ作ります。現段階ではeffect宣言のoperation signatureから戻り型を直接引くのではなく、fresh typeが使われます。続いて`Constraint::has_capability(result_ty, effect_name)`をconstraints配列へ追加します。

ここで前巻の注意が再び重要になります。`HasCapability`をconstraintsへ記録したことは、それだけでruntime capabilityを解決したことを意味しません。core `ConstraintSolver`が主に解くのはunificationであり、capability提供集合は後の`detect_capability_violations`が別に調べます。constraints配列はreportやtelemetryにも使われるevidenceです。

branchはさらに`register_dict_ref`を呼びます。effect名を`impl_id`位置に、argument型を`ty`に、そして空のrequirementsを保存します。pure function contextであればpurity violationも追加します。最後に`TypedEffectCallDraft`を作り、fresh結果型とdict ref IDをtyped draftへ付けます。

```rust
constraints.push(Constraint::has_capability(
    result_ty.clone(),
    call.effect.name.clone(),
));
```

この短い一行の前後に、型、evidence、purity、carrierの四つの責務があります。`HasCapability`だけを検索してeffect推論全体を理解したつもりにならないことが大切です。

<!-- walkthrough -->
### Walkthrough 18: `perform Read::read(path)`

`path`が`Str`へ推論されたとします。driverはoperation結果用に`'t12`を作り、`HasCapability('t12, "Read")`を記録します。dict ref draftにはeffect名`Read`、call span、argument型`Str`が入ります。式のtyped typeは`'t12`であり、周囲のannotationやcallによって後から単一化されます。pure contextなら同じ式からpurity violationも生じます。runtime capability不足はこのbranchではまだ判定しません。

## 17. `resume` はhandlerの継続へ値を戻す

algebraic effect handlerでは、operationを処理した後に中断された計算を再開できます。`resume value`の`value`は、任意のreturn値ではありません。現在のoperationが期待するresume argument型と整合しなければなりません。また、return clauseはeffect operationの継続を扱う場所ではないため、その内部で`resume`すると専用violationになります。

driverはvalueを推論した後、`context.in_return_handler`を確認します。trueなら`handler_resume_in_return`を追加します。次に`handler_resume_arg_ty`があれば、value型とのEqual constraintを記録し、solverでunifyします。Mismatchなら期待型と実型へsubstitutionを適用し、`handler_resume_type_mismatch`を作ります。それ以外のsolver errorは一般type mismatchへ変換します。

`resume`式自体の結果型は`handler_return_ty`があればそれを使い、なければfresh typeを作ります。valueが持つdict ref IDsはresume typed nodeへ伝播します。つまりresumeのargument型とresume式全体の型は別です。前者はcontinuationへ渡す値、後者はhandler全体が返す結果へ揃います。

```mermaid
flowchart LR
  V["resume value の型"] --> U["operationの resume_arg_ty とunify"]
  R["resume式の型"] --> H["handler_return_ty"]
  C["return clause内?"] --> D["専用violation"]
```

<!-- walkthrough -->
### Walkthrough 19: resume型不一致

operation continuationが`Int`を受け取る文脈で`resume "ok"`を書くと、value推論は`Str`になります。driverは`Equal(Str, Int)`を記録し、unifyがMismatchを返します。substitution適用後のexpected `Int`、actual `Str`を専用診断へ入れます。resume式全体の型はhandler return型であり、このMismatchがあってもtyped draft生成を継続できます。

<!-- walkthrough -->
### Walkthrough 20: return entry内のresume

return entryはhandled computationが通常終了した値を処理します。ここには再開すべきoperation continuationがありません。entry contextは`in_return_handler=true`に設定され、`resume` branchが専用violationを作ります。単に`handler_resume_arg_ty=None`として型checkを省略するだけでなく、構文の意味違反を明示します。

## 18. `handle` はentryごとにscopeとcontextを作り直す

`ExprKind::Handle` branchは、最初にtarget expressionを推論し、その型とdict refsを保存します。handler全体のreturn型としてfresh typeを作ります。次にhandler entriesを順にtyped化しますが、operation entryとreturn entryではenvironmentとcontextが異なります。

operation entryでは`env.enter_scope()`でlocal scopeを作り、parameterごとにannotation型またはfresh型を割り当て、patternをscopeへbindします。resume argument型もfreshに作ります。contextには共通handler return型、operation固有resume argument型、`in_return_handler=false`を入れます。bodyを推論し、body型をhandler return型へ揃えます。entryを跨いでlocal bindingが漏れないことがscope invariantです。

return entryも独立scopeを作り、通常終了値のidentifierをtarget型のschemeでbindします。contextは共通handler return型を持ちますが、`in_return_handler=true`です。body型は同じhandler return型へ揃えます。したがってoperation entryとreturn entryは別の入力を処理しながら、最終的には一つのhandler result型へ収束します。

handler metadataにはeffect tag、stage requirement、capability IDを持てる`TypedEffectMeta`があります。これらはoptionであり、常に全fieldが埋まるわけではありません。typed handlerはentriesとspanを保持し、後続loweringへ渡します。V08ではこのcarrierからMIRへどう落とすかを扱います。本巻では、値が確定するdriver境界までで止めます。

```mermaid
flowchart TD
  H["handle target"] --> T["target_ty"]
  H --> R["fresh handler_return_ty"]
  R --> O1["operation entry scope\nresume_arg_tyあり"]
  R --> O2["operation entry scope\nresume_arg_tyあり"]
  R --> RET["return entry scope\ntarget_tyをvalueへbind"]
  O1 --> U["bodyをhandler_return_tyへunify"]
  O2 --> U
  RET --> U
```

<!-- walkthrough -->
### Walkthrough 21: State handlerの型状態

targetが通常`Int`を返し、handler resultを`Str`に変換するとします。handle branchはtarget型`Int`とfresh result `'t20`を持ちます。`get` entry内ではresume argument用`'t21`を作り、operation bodyの結果を`'t20`へ揃えます。return entryではvalue identifierを`Int`としてscopeへbindし、たとえばformatした`Str` bodyを`'t20`へunifyします。これにより`'t20=Str`となり、operation entriesも最終的に`Str`を返す必要があります。

## 19. typed semantics は判断の結果を再計算せず運ぶ

<!-- SCC2-ANCHOR: typed-effect-dictionary-carriers -->
<a id="typed-effect-dictionary-carriers"></a>

`semantics/typed.rs`へ移ります。`TypedModule`はfunctions、active patterns、conductors、module bindings、actor specs、externsに加え、module-levelの`dict_refs`と`schemes`を持ちます。`TypedFunction`は通常のparameterとbodyのほか、`dict_ref_ids`、`scheme_id`、`dict_params`を持ちます。これらは型推論と辞書post-passの結果です。

`TypedExpr`にも`dict_ref_ids`があり、kindには`PerformCall`、`Resume`、`Handle`、`EffectBlock`などがあります。`TypedEffectCall`はeffect identifierとtyped argumentを持ちます。`TypedHandlerDecl`はname、entries、span、optionalな`TypedEffectMeta`を持ちます。operation entryはname、params、body、spanで表され、return entryはvalue identifier、body、spanで表されます。

carrierを読む際は、fieldが存在することと、意味が検証済みであることを区別します。`TypedEffectMeta.stage`が`Some`ならstage requirementを運べますが、typed struct自身がruntime stageを比較するわけではありません。`QualifiedCall.impl_id=None`は必ずしもerrorという意味ではなく、dictionary dispatch rewrite前の抽象callを表し得ます。`dict_refs`にrecordがあるからといって、runtime capabilityが提供済みとは限りません。結果構造は、reportのviolationsと合わせて読む必要があります。

### 三種類の参照を表に戻す

| 構造 | 所有場所 | 何を表すか | 何をしないか |
| --- | --- | --- | --- |
| `DictParam` | `TypedFunction` | 抽象関数が受けるimpl選択tagと候補集合 | implの正当性を再検証しない |
| `DictRef` | `TypedModule.dict_refs` | call/effect箇所の解決evidence record | globalで安定したIDを提供しない |
| `dict_ref_ids` | function/expression | nodeからrecordへの参照 | 辞書値そのものを格納しない |

<!-- walkthrough -->
### Walkthrough 22: typed treeとviolationを一緒に読む

ambiguous trait callではdriverが先頭implへdesugarし、`DictRef`も登録し得ます。同時にambiguous violationがreportへ入ります。consumerがtyped moduleだけを受け取りviolationを無視すれば、回復用選択を正当な一意解決と誤認します。これが、frontendの公開境界で「violationsが非空ならartifactを公開しない」というgateが必要になる理由です。

### 現行補足――RPB3I追補: tuple patternのshapeと要素型を静的に閉じる {#rpb3i-v07-tuple-pattern-static-check}

`validate_pattern_against_type`は対象が確定した`Type::App("Tuple", arguments)`なら、pattern要素数をarguments数と比較します。不一致の場合はpattern全体のspanへ`pattern.tuple.arity_mismatch`を出し、対象値とpatternの件数をnoteへ残します。`Type::Var`やUnknownに対しては同じ拒否を先回りさせず、solverが未確定な形を誤って固定しないようにします。

shapeが一致する場合、validatorは対応するelement typeで子patternを再帰検査します。さらに`bind_pattern_to_env`も、従来のように全要素をfresh typeとするのではなく、tuple schemeの位置対応型を各bindingへ渡します。これにより`((Int, Str), Int)`を`((width, height), scale)`へ分解した後の`height`はStrとして環境へ入り、数値加算へ流せばcheck時の`type.mismatch`になります。

この変更はruntime matcherのlength exact比較を削除しません。frontendは通常のsourceを早期拒否し、interpreterはuntrustedまたは旧artifactに対するdefense-in-depthを保ちます。また、record、slice、constructor、unknown pattern constraint全体の再設計まで完了したという主張でもありません。

## 20. CapabilityDescriptor はeffect名を実行policyの語彙へ変える

<!-- SCC2-ANCHOR: capability-taxonomy-resolution -->
<a id="capability-taxonomy-resolution"></a>

`typeck/capability.rs`の中心は`CapabilityDescriptor::resolve(effect_name)`です。descriptorはcapability ID、既定stage、主要/補助effect scope、user-defined flagを持ちます。effect名を受け取ると、前後の空白と先頭のcolonを正規化し、lowercase化したうえで`::`表記を扱います。まずspecial capabilityのexact matchを試し、その後prefix patternを試します。どれにも当たらなければ先頭segmentを基にuser-defined descriptorへfallbackします。

prefix patternは語彙の集約規則です。`io`、`file`、`fs`系は`io`へ、`async`は`runtime.async`へ、`process`や`thread`は対応IDへ寄せます。special listには`panic`、`unsafe`、`ffi`、raw network/filesystem、syscall、thread local、Unicode、actor、metrics、audit、time、security、native embed、inline assembly、LLVM IR、platform callなど、prefixだけでは意味を保てないIDが並びます。

exact matchをprefixより先に行う順序が重要です。たとえば`io.blocking`を単純に`io`prefixへ畳むと、より限定的なcapabilityとstage/effect scopeを失う可能性があります。正規化関数を追加するときは、長いspecial IDが短いprefixに吸収されないかをtestします。

```mermaid
flowchart TD
  N["effect name"] --> Z["trim / lowercase / ::→."]
  Z --> S{"special exact match?"}
  S -- yes --> D["specific descriptor"]
  S -- no --> P{"prefix pattern?"}
  P -- yes --> G["group capability descriptor"]
  P -- no --> U["user-defined stable descriptor"]
```

<!-- walkthrough -->
### Walkthrough 23: `async`から`runtime.async`へ

`canonical_effect_taxonomy`は`async`や`io.async`を`runtime.async`へ寄せるaliasを持ちます。descriptor解決でもasync prefixはruntime.async IDに到達します。そのdescriptorのstageはstableで、主要scopeは`runtime.async`、補助scopeは`runtime`です。表記の正規化は、元のeffect名をtyped callから消す処理とは別です。taxonomyはpolicy照合用の正準語彙です。

<!-- walkthrough -->
### Walkthrough 24: `native.inline_asm`は単なるunsafeではない

native inline assemblyはspecial IDとして解決され、experimental stageを持ちます。effect scopeもnative contract定数に基づく複数の要求へつながります。functionが`unsafe` annotationを持つだけでは、experimental stageとruntime capability提供が自動的に満たされるわけではありません。静的なunsafe annotation、syntax/target gate、capability/stageを別々に通す必要があります。

### 現行補足――RFESH追補: effect declaration identityとauthorityを分ける {#rfesh-v07-effect-authority}

`normalize_effect_declaration`はAST属性をstage、realm、tag、provenance、capability IDへ正規化します。明示的な`local`はsource handler内に閉じる計算effectで、ambient capabilityを要求しません。非local realmはregistryでcanonical capabilityへ解決し、required stage、provided IDs、scopeを検査します。user-definedという理由で検査をskipしません。

```text
EffectDecl attrs
  -> normalized declaration identity
     -> local -----------------> handler completeness / residual check
     -> nonlocal -> registry ID -> stage -> grant -> perform
     -> legacy-unresolved ------X runtime authority
```

属性なし宣言はexperimental互換laneだけで扱います。既知tagは`legacy-inferred`、未知tagは`legacy-unresolved`であり、後者をruntime authorityへ推測変換しません。walkthroughは`effect_local_metadata.reml`のlocal成功、`effect_runtime_capability_missing.reml`のgrant不足、`effect_metadata_invalid.reml`のmetadata拒否を並べます。索引は`normalize_effect_declaration`、declaration index、perform/handle resolution、capability mismatch diagnosticです。

## 21. canonical taxonomy はaliasを揃え、集合APIはsort/dedupする

`canonical_effect_taxonomy`はeffect label一件をtrim、lowercase化、leading colon除去、`::`から`.`への変換に通し、既知aliasを正準taxonomyへ変えます。`memory`は`mem`へ、async系は`runtime.async`へ寄ります。platform ABIの細分類など、区別を残す語彙もあります。

複数labelを扱う`canonical_effect_taxonomies`は`BTreeSet`を使います。したがって重複を除き、辞書順で安定したvectorを返します。これは診断やmetadata snapshotの再現性に効きます。入力順を意味論として保存するAPIではありません。consumerがsource記述順を期待してはなりません。

taxonomyとcapability IDは多くの場合一致しますが、常に同じ概念ではありません。descriptorはIDのほかにeffect scopeを持ち、一つのcapabilityが主要/補助scopeを複数要求し得ます。`audit` capabilityの補助にdiagnosticが入る、`ffi`にunsafe/security/auditが関わる、といった関係は単純な一対一名寄せを超えます。

<!-- walkthrough -->
### Walkthrough 25: 四つの表記を一つの比較集合へ

入力が`[":ASYNC", "io::async", "runtime.async", "async"]`なら、個別正規化後はいずれもruntime.asyncへ寄り、集合APIは一件だけ返します。この安定化により、同じ要求を四重に診断したり、snapshotがsource順で揺れたりするのを防げます。一方、元表記を利用者へ示したいdiagnosticは別にsource span/identifierを保持すべきです。

## 22. descriptorのstageとeffect scopeを分ける

`CapabilityDescriptor::with_id`はIDごとにstageを割り当てます。runtime.asyncはstableに、runtime.actorとnative embed/inline asm/LLVM IR、さらにpanic、unsafe、ffi、platform call、syscallなどはexperimentalに分類され、その他の多くはbetaになります。これは全IDをstableへfallbackする単純な表ではありません。

さらにdescriptorは`contract_primary_effect_scope`と`contract_auxiliary_effect_scope`を返します。runtime.asyncなら主要runtime.async・補助runtime、auditなら主要audit・補助diagnostic、metricsなら主要metrics・補助audit、timeなら主要time・補助runtime、ioなら主要io・補助runtime/io.blocking/io.timerなどです。scopeは「capabilityを持つか」の一bitだけでは表せない関連effect契約を示します。

user-defined fallbackは既知policyと異なる扱いを受けます。空でない未知名はstableのuser-defined descriptorになり、`detect_capability_violations`では`is_user_defined()`ならcontinueします。つまりfrontendの標準capability提供集合検査を素通りします。これは「未知effectが常に安全である」と証明するものではありません。ユーザー定義effectのauthorityを標準runtime capability taxonomyで判定しない境界です。

<!-- walkthrough -->
### Walkthrough 26: typoとuser-defined effectの曖昧な境界

`runtime.asnyc`のようなtypoがspecial/prefixに一致せずuser-defined扱いになるなら、標準のruntime.async capability検査を回避し得ます。effect宣言照合や別の診断がtypoを捉える場合はありますが、descriptor単体は意図を判別できません。既知namespaceで未知segmentを拒否するpolicyを追加したいなら、自由なuser-defined effect名との互換性を設計する必要があります。

## 23. RuntimeCapability の文字列表現はstage省略を意味へ変える

`RuntimeCapability`はIDと`StageId`を持ちます。parseは`id@stage`または`id:stage`を受け付け、separatorがなければstableを使います。IDはtrim/lowercaseされます。stage parseが失敗したときもstableへfallbackする経路があります。`StageId::from_str`自体は空文字列だけをerrorにし、未知の非空名はcustom stageとして受理するため、「不正」の範囲を正確に読む必要があります。

Displayはstableならstage suffixを省略し、stable以外なら`id@stage`を出力します。このround-trip規約により、`io`は`io@stable`と同じ内部値を表します。しかし、descriptorが要求する既定stageと、runtime capability instanceに記されたstageは別です。ID `io`をsuffixなしで提供したからといって、beta以上のruntime contextが自動設定されるわけではありません。

<!-- walkthrough -->
### Walkthrough 27: `io@beta`と`io`の差

前者はcapability entryのstageがbeta、後者はstableになります。`StageContext::resolve`はruntime capability entriesとregistryからcapability stage mapとtraceを作ります。しかし、`detect_capability_violations`が提供集合を作る際はID集合を取り出します。runtime全体のstage比較と、個々のcapability metadataの記録を混同しないことが必要です。

## 24. StageIdのrankはstable 0、beta 1、experimental 2、未知 3

<!-- SCC2-ANCHOR: stage-policy-context -->
<a id="stage-policy-context"></a>

`StageId`は`SmolStr`のnewtypeで、stable、beta、experimentalのconstructorを持ちます。`FromStr`はcaseを落とし、`experimental`のほか`exper`と`exp`を同じ値にします。未知の非空文字列もそのまま受理します。

比較にはprivateな`rank_value`を使います。stable=0、beta=1、experimental=2、それ以外=3です。未知stageは「分からないので最低」ではなく、既知三段階より高いrankになります。`StageId::max`もこのrankを使います。custom stageを導入するとき、すべてが同じrank 3であるため名前間の順序は表現できません。

このrank方向は、runtime stageが高いほどより実験的なcapabilityを許容するというmodelです。stable runtimeはstable要求だけを満たし、experimental runtimeはstable/beta/experimentalのAtLeast要求を満たします。成熟度の「高低」と数値の「高低」を自然言語で逆転させないよう、本書では「許容rank」と呼びます。

<!-- walkthrough -->
### Walkthrough 28: 未知stage `nightly`

`nightly`はparseに成功し、rank 3になります。AtLeast experimental要求に対しては、nightlyのactualは3>=2なので満たします。Exact experimental要求に対しては、rankが等しくないため失敗します。別の未知名`future`もrank 3なので、Exact nightly要求にfutureのactualを比較してもrankだけなら一致します。`satisfies`はstage文字列の同一性ではなくrank equalityを見るためです。custom stage名の厳密な同一性を期待してはいけません。

## 25. Exact/AtLeastのtruth tableはrequired側の形で決まる

`StageRequirement`は`Exact(StageId)`と`AtLeast(StageId)`を持ちます。`label`はExactならstage名、AtLeastなら`at_least:{stage}`を返します。`satisfies`はactual requirementをself、必要条件をargumentに取ります。

判定は、まずactual rankがrequired rank未満ならfalseとなります。次に、requiredがExactならrank equality、AtLeastならtrueです。actual側がExactかAtLeastかは、rank以外には使われません。たとえば`AtLeast(experimental)`というactualも`Exact(experimental)`要求を満たします。型名から直感して「AtLeastはexactnessが弱いからExactを満たせない」と考えるとsourceと食い違います。

| actual | required | 結果 | 理由 |
| --- | --- | --- | --- |
| stable | AtLeast stable | true | 0 >= 0 |
| beta | AtLeast stable | true | 1 >= 0 |
| stable | AtLeast beta | false | 0 < 1 |
| experimental | Exact beta | false | rank不一致 |
| AtLeast beta | Exact beta | true | actual variantは見ずrank一致 |
| Exact experimental | AtLeast beta | true | 2 >= 1 |

`merged_with(lhs, rhs)`はbase stageのmaxを取り、常に`AtLeast(max)`を返します。入力の一方がExactでもExact性を保存しません。descriptor stageとconfiguration requirementを合成する用途では「より高いrankを最低条件にする」操作であり、論理的な制約積の一般実装ではありません。

```mermaid
flowchart LR
  D["descriptor: AtLeast beta"] --> M["merged_with"]
  C["config: Exact experimental"] --> M
  M --> R["AtLeast experimental"]
```

<!-- walkthrough -->
### Walkthrough 29: Exactがmergeで失われる

configurationがExact beta、descriptorがAtLeast stableだとします。一般的な論理なら結果はExact betaと考えたくなります。しかし、実装はmax stageであるbetaを取り、AtLeast betaを返します。その結果、experimental runtimeはこの要求を満たします。Exact betaの「experimentalを拒否する」意図は保持されません。policy改修時にもっとも見落としやすい境界の一つです。

## 26. StageContextはCLI、registry、環境からruntime文脈を構成する

`StageContext`は`runtime`、`capability`、`stage_trace`を持ちます。defaultはruntimeがAtLeast stable、capabilityがAtLeast beta、traceが空です。`resolve`はCLI stage override、runtime/capability requirement override、runtime capabilities、target tripleを受け取ります。

default stageの優先順位はCLI、registry root stage、`REMLC_EFFECT_STAGE`、legacy `REML_RUNTIME_STAGE`、最後にstableです。registryは環境変数`REML_RUNTIME_CAPABILITIES`が指すJSON fileから読み込み、global capability entriesとtarget-specific overridesを持てます。fileが読めない場合やJSONでない場合は、stderrへ通知し空のregistryへ回復します。

runtime requirement overrideがあればそれを使い、なければ解決したdefault stageのAtLeastを使います。capability requirement overrideがあればそれを使い、なければAtLeast betaです。capability entriesのstage mapとrequired ID一覧はstage traceの構築にも使われます。traceは判定そのものではなく、どのsourceからstage/capabilityが来たかを監査可能にするprojectionです。

```mermaid
flowchart TD
  CLI["CLI stage"] --> P{"first available"}
  REG["registry stage"] --> P
  ENV["REMLC_EFFECT_STAGE"] --> P
  LEG["legacy env"] --> P
  DEF["stable"] --> P
  P --> R["runtime AtLeast(default)"]
  O["runtime override"] --> R2["overrideなら優先"]
  R --> R2
  CAP["capability override or beta"] --> C["StageContext.capability"]
```

<!-- walkthrough -->
### Walkthrough 30: registryとCLIが競合する

registry rootがbeta、環境がexperimental、CLIがstableならdefaultはstableです。priorityは「より高いrankを採る」maxではなくsource precedenceです。runtime overrideが別にExact experimentalとして渡されれば、defaultのstableではなくoverrideがruntime fieldを決めます。stage traceにはCLI、registry file、capability entryなどの由来が残り得ます。最終値だけでなくtraceを見なければ、なぜstableになったかを説明できません。

## 27. capability violation検査はstageを先に、提供集合を後に見る

<!-- SCC2-ANCHOR: trait-effect-driver -->
<a id="trait-effect-driver"></a>

`detect_capability_violations`はmodule内の`perform`使用を集めます。top-level functionsとexpressionsだけでなく、conductor declarationのpipeline、tail arguments、execution body、monitoring bodyも対象です。use siteごとに`EffectUsage { effect_name, span }`を保存します。使用が一件もなければ空vectorを即座に返します。

configurationのruntime capabilitiesからIDだけを`HashSet`へ集めます。runtime stageは`effect_context.runtime`、追加のcapability requirementは`effect_context.capability`から得ます。各usageについてdescriptorを解決し、user-definedならskipします。標準descriptorなら、descriptor自身のstageを`AtLeast`にし、configuration requirementと`merged_with`します。

次にruntime stageの`satisfies`を呼びます。満たさなければ`stage_mismatch` violationを作り、そのusageの処理を`continue`します。満たした場合だけprovided ID集合を調べ、IDがなければ`residual_leak`を作ります。したがって、stage不足とcapability ID不足が同時にあるusageでは、stage mismatchだけがこのpassから出ます。順序は偶然ではなく明示的な短絡です。

```mermaid
flowchart TD
  U["perform usage"] --> D["CapabilityDescriptor::resolve"]
  D --> X{"user-defined?"}
  X -- yes --> SKIP["標準policyをskip"]
  X -- no --> M["descriptor stageとconfig requirementをmerge"]
  M --> S{"runtime satisfies?"}
  S -- no --> SM["stage_mismatch / continue"]
  S -- yes --> P{"capability ID provided?"}
  P -- no --> RL["residual_leak"]
  P -- yes --> OK["pass"]
```

<!-- walkthrough -->
### Walkthrough 31: stable runtimeでbeta effectをperformする

descriptor stageがbeta、configuration capability requirementもbeta、runtimeがstableだとします。merge結果はAtLeast betaで、stable rank 0はbeta rank 1を満たしません。violationにはusage span、descriptor ID、required、actualが入ります。provided ID集合に同じcapabilityがなくても、その検査へは進みません。

<!-- walkthrough -->
### Walkthrough 32: stageは満たすがIDがない

runtimeがexperimentalならAtLeast betaを満たします。しかしprovided setが空ならresidual leakになります。この順序は「experimental modeを有効にすれば全capabilityを暗黙に与える」設計ではないことを示します。stageは許容される成熟度、ID集合は具体的な権限提供です。

<!-- walkthrough -->
### Walkthrough 33: user-defined effectは標準検査を通らない

effect名`my.project.Cache`が既知special/prefixに当たらずuser-defined descriptorになれば、loopはcontinueします。runtime stageとprovided setのどちらも調べません。handler completenessやpurity、effect syntax gateが別に働く可能性はありますが、このpassは標準authorityを要求しません。

### 27.1 使用収集の範囲もpolicyの一部である

capability resolverが正しくても、`collect_perform_effects`が新しいAST containerを辿らなければusageは見えません。新しいdeclaration bodyやDSL containerへexpressionを追加するときは、型推論branchだけでなくcapability usage walkerを更新します。逆に、typed treeだけを走査する設計へ変えるなら、early exitやrecovery nodeがusageを失わないかを確認します。

conductorのpipeline、tail、execution、monitoringを明示的に辿るコードは、「すべてのexpressionがmodule.exprsへflattenされる」わけではないことを示します。walkerのmatch網羅性はsecurity boundaryになり得ます。testは通常のfunction bodyだけでなく、各containerに同じperformを置いて診断が出るかを確認する価値があります。

### 現行補足――RNDPECH追補: pure計算とhost authorityの境界

URL parse/build/to_text、JSON構築/stringify、schema/migration plannerの選定sliceはnetwork capabilityなしでMIR実行します。HTTP request、TCP connect/read/write/shutdown、UDP bind/send/receiveはhost authorityを要し、native runtimeでは`net.http.client`、`net.tcp.connect`、`net.tcp.listen`、`net.udp.*`を操作別にguardします。URLをparseできたことから接続権限を推測しません。

## 28. unsafe、audit、ioの静的annotation検査は別laneである

`detect_unsafe_audit_effect_violations`はruntime capability setを見ません。function bodyを静的に走査し、unsafe blockやraw C interop call、audit perform/call、既知のstd.io API callを分類します。最初の該当spanだけを`UnsafeAuditUsage`へ保存し、function declarationのeffect annotationと照合します。

unsafe blockやraw callには`unsafe` effect、audit使用には`audit` effect、io APIには`io`または`io.blocking`、blocking APIには明示的な`io.blocking`が要ります。functionの`is_unsafe` flagもunsafe effectを満たすものとして扱います。この検査は「関数signatureが副作用を正直に表すか」を見ます。runtimeに権限があるかを見るcapability passとは直交します。

たとえばfunctionが`effect {io}`を正しく宣言しても、runtime capability `io`が提供されなければcapability不足になり得ます。逆にruntimeに`io`があっても、function annotationがなければ静的missing effectになります。両方を一つのbooleanへ縮約すると、library APIのeffect contractとdeployment authorityのどちらを直すべきか分からなくなります。

```mermaid
flowchart LR
  BODY["function body"] --> STATIC["unsafe/audit/io usage scan"]
  ANN["effect annotation"] --> STATIC
  STATIC --> SD["missing effect diagnostic"]
  PERF["perform usage"] --> RUNTIME["descriptor + stage + provided IDs"]
  CFG["TypecheckConfig"] --> RUNTIME
  RUNTIME --> RD["stage / residual diagnostic"]
```

<!-- walkthrough -->
### Walkthrough 34: `std.io` callを正しく許可するための二証拠

function内でblocking file readを使うなら、静的laneでは`io.blocking` annotationが必要になります。capability laneまたはsurface contractではruntime側の`io`系capabilityと十分なstageも必要になります。annotationを追加する変更はsource API contractの変更、runtime capabilityを追加する変更は実行configurationの変更であり、review ownerも異なり得ます。

### 28.1 `perform audit`と既知API callの両方を拾う

usage scannerはeffect syntaxだけに依存しません。標準API名からunsafe/audit/ioを認識するbranchがあります。これは低水準operationが通常のcallとしてsurfaceへ露出していてもeffect contractを課すためです。しかし文字列またはknown API tableへ依存する検出は、renameやaliasへの追従が必要になります。stdlib surfaceを追加する巻では、effect annotation testを同時に更新します。

## 29. 小さなdiagnostic bridgeがnested JSONと互換keyを同時に書く

<!-- SCC2-ANCHOR: effect-stage-diagnostic -->
<a id="effect-stage-diagnostic"></a>

`effects/diagnostics.rs`は`CapabilityMismatch`とmarker type `EffectDiagnostic`を定義します。mismatchはcapability ID、required requirement、actual requirementをprivate fieldに持ち、getterとlabel変換を提供します。`apply_stage_violation`が、既存の`extensions`と`audit_metadata`という二つのJSON mapへ差分を書き込みます。

extensions側では`effects` objectを確保し、その下に`capability`と`stage` objectを置きます。stageにはrequired、actual、capability、mismatch objectが入ります。同時にflatな`effect.capability`、`effect.stage.required`、`effect.stage.actual`も書きます。audit metadata側にはeffect.*だけでなく`capability.id`、`capability.expected_stage`、`capability.actual_stage`、`capability.mismatch`を置きます。

nested representationは構造化consumerが扱いやすいです。flat keysは既存consumerや検索・集計基盤との互換に使いやすいです。dual writeは同じ事実を二度判定しているのではありません。一つの`CapabilityMismatch`から複数schema surfaceへ投影しています。変更時は片方だけ更新して値が食い違わないよう、constructorで作ったlabelをlocal variableへ固定しています。

```mermaid
flowchart LR
  M["CapabilityMismatch"] --> N["extensions.effects.stage.*"]
  M --> F["extensions effect.stage.*"]
  M --> A["audit_metadata capability.*"]
```

<!-- walkthrough -->
### Walkthrough 35: beta要求とstable actualのpayload

capability `iterator.collect`、required Exact beta、actual Exact stableなら、labelは`beta`と`stable`です。nested stage mismatchは`{expected:"beta", actual:"stable"}`となり、flat extensionとaudit metadataにも同じ文字列が入ります。requiredがAtLeast betaならlabelは`at_least:beta`になります。consumerがprefixを無視して単なるstage名とみなすとExact/AtLeastの区別を失います。

### 29.1 `ensure_object`は既存値をobjectへ正規化する

projectionは`effects` keyがすでに存在するとき、その値をobjectとして使えるよう`ensure_object`を通します。同じdiagnosticへ別のextensionが先に書かれていても、stage情報を追加できます。ただし既存値が非objectだった場合にどう置換されるかはhelperの契約に従います。diagnostic extensionのkey ownershipを決めずに複数のwriterが異なる型を書けば、最後のprojectionによって情報が失われます。

## 30. EffectAuditContextはpolicyの由来を監査可能なpayloadへする

<!-- SCC2-ANCHOR: effect-audit-projection -->
<a id="effect-audit-projection"></a>

`diagnostic/effects.rs`はcompact bridgeより広い文脈を扱います。`EffectAuditContext::from_stage_context`は`StageContext`、runtime capabilities、optionalなruntime bridge signalから、required stage label、actual stage label、capability metadata配列、stage traceを作ります。ここでrequiredにはcontext.capability、actualにはcontext.runtimeのlabelが使われます。

capability metadata entryはIDとstageだけでなくproviderやmanifest pathに関する値を持ち得ます。contextはprimary capabilityを配列先頭として返すhelper、全IDのJSON array、detail objects、provider values、manifest path valueを提供します。primaryは意味論上の最大権限ではなく、収集配列の先頭です。順序生成規則を確認せず「最重要」と解釈しません。

`stage_trace()`は元の`StageContext.stage_trace`をJSONへ変換した後、required stageを`cli_option` source、actualを`runtime` sourceとして追加し、各runtime capabilityを`runtime_capability` sourceとして追加します。元のtraceにCLI stepがすでにあれば似た情報が複数現れ得ます。traceは正規化済みの一意なevent logではなく、由来を豊かにするprojectionです。

`StageAuditPayload`もstage/capability metadata、trace、bridge signalをまとめる共通containerです。diagnostic builderやaudit channelはこのpayloadからextensions、audit metadataへ値を写します。runtime bridge signalはcompile-time policyそのものではなく、別境界から届いた通知を同じ監査contextへ関連付けます。

```mermaid
flowchart TD
  SC["StageContext"] --> EC["EffectAuditContext"]
  RC["RuntimeCapability[]"] --> EC
  BS["RuntimeBridgeSignal?"] --> EC
  EC --> IDS["capability IDs/details"]
  EC --> TR["stage trace"]
  EC --> PV["provider/manifest"]
  EC --> EX["diagnostic extensions"]
  EC --> AU["audit metadata"]
```

<!-- walkthrough -->
### Walkthrough 36: 最終stageだけでは原因を説明できない

actual runtimeがstableだったとしても、原因はCLI override、registry default、環境変数、fallbackのいずれかです。StageContextの値だけならstableという結果しか分かりません。traceにはsource、stage、capability、note、file、targetをoptional fieldとして残せます。registry pathとtarget overrideが記録されれば、別machineでstageが違う理由をdiagnosticから追えます。

### 30.1 metadataをauthorityそのものにしない

audit payloadにcapability IDがあることは、そのcapabilityが正しく検証され許可されたことの暗号学的証明ではありません。これはfrontend configurationとbridge情報のprojectionです。runtimeで実際にresource accessを許可するauthority check、manifest署名、provider trustは後続runtime/plugin層の責務になり得ます。観測値を権限tokenとして再利用しません。

## 31. effects module facadeは小さいからこそ公開責務が明瞭である

<!-- SCC2-ANCHOR: effect-module-facade -->
<a id="effect-module-facade"></a>

`effects/mod.rs`は現在`pub mod diagnostics;`だけを持ちます。七行のfacadeを一節にする理由は、行数を稼ぐためではありません。public path `reml_frontend::effects::diagnostics`がconsumer contractになるからです。実装を`typeck`内部へ移しても、facadeを保てばimport pathを維持できます。逆に短いからといって削除すれば、doc tests、external consumer、re-export一覧に対する破壊的変更になります。

module facadeは解決をしません。taxonomyは`typeck::capability`、stage型は`typeck` re-export、JSON helperは`diagnostic::effects`から使います。薄いfacadeは責務の欠落ではなく、effect diagnosticの公開namespaceを型推論内部から分離する依存境界です。

## 32. 終端間成功case――抽象trait callとhandled effectを一つの関数で追う

ここまでを一つの概念例へ束ねます。次の擬似Remlを考えます。実際の最新構文はparser仕様とtest fixtureを正本とし、ここではdata flowを見せるため簡略化します。

```text
fn describe<T>(x: T) -> Str effect {console}
where T: Show =
  handle perform console::write(Show::show(x)) with Console {
    write(message) => resume ()
    return value => "done"
  }
```

moduleにはShow for IntとShow for Strがあるとします。function registration時にtrait impl/method indexesができ、where requirementから`DictParam __dict__Show`が作られます。bodyのqualified callではreceiver Tが未確定で、where trait集合にShowがあり、候補が複数なのでdictionary dispatch markerが残ります。

`perform` argumentの`Show::show(x)`はtyped draftになり、perform結果にはfresh型、HasCapability constraint、effect名を含むDictRefが付きます。handler validationは、Console effectにwriteがあることと、entriesが必要なoperationを満たすことを確認します。operation entryにはfresh resume arg型が入り、`resume ()`とunifyされます。return entryのbodyはhandler return型へ揃います。

finalization後、first rewriteがShow callを`__dict__Show`の整数matchへ変えます。second rewriteはdescribeのcall siteにxの具体型から求めたtagを追加します。capability passはconsole effect descriptorを解決します。ここで注意すべき実装上のspecial caseとして、`::`表記にconsole segmentを含む名前はnormalized stringをIDとして返し、scopeが空になる経路があります。実際にどのeffect spellingをfixtureが使うかでdescriptor結果を確認します。

runtime stageが要求を満たし、同じcapability IDがprovided setにあればcapability violationはありません。typed moduleにはfunction dict params、rewritten body、effect call/handler carrier、dict refsが残ります。diagnostic reportが空であることをartifact公開gateで確認して、初めて後続MIRへ渡せます。

```mermaid
sequenceDiagram
  participant A as AST
  participant I as trait indexes
  participant T as type inference
  participant H as handler validator
  participant D as dict rewrite
  participant C as capability policy
  participant O as typed/report
  A->>I: trait/impl/where declarations
  I->>T: candidates
  T->>H: typed perform/handle draft
  H->>T: violations or complete
  T->>D: finalized typed module
  D->>C: perform usage + config
  C->>O: stage/capability result
  D->>O: rewritten body + evidence
```

<!-- walkthrough -->
### Walkthrough 37: 成功を確認する台帳

成功caseでも「compileがexit 0だった」だけで済ませません。索引key、候補数、DictParam候補順、call-site tag、rewrite後callee名、perform constraint、handler implemented/missing集合、descriptor ID、merged required stage、actual runtime stage、provided set membership、typed dict refを一行ずつ記録します。どこか一つが期待と違えば、後段の成功は偶然のfallbackかもしれません。

## 33. 終端間失敗case――ambiguous implとstage mismatchは独立して残る

method名だけのcall`render(x)`が二つのtraitの候補に一致し、同じfunction内でbeta capabilityをstable runtimeからperformしたとします。call resolverはambiguous violationを作りますが、先頭implへdesugarして型推論を継続します。perform branchはfresh型とHasCapability、DictRefを作ります。capability passは、merged required betaをstable actualが満たさないためstage mismatchを作ります。

結果reportにはtrait ambiguityとstage mismatchの二件が残り得ます。前者の回復選択でtyped bodyを作れたからといって、後者のusage walkerが失われないことが重要です。逆にstage mismatchがあるからtrait resolverを早期停止すると、利用者は一回目にstage、二回目にambiguityを直すことになります。

stage mismatchのJSON projectionにはnested/flat extensionとaudit metadataが入ります。trait ambiguityは別のdiagnostic builderを通ります。rendererは共通でも、metadata contractはdiagnostic kindごとに異なります。V05で学んだように、human messageだけでなくcode、span、extensionsを比較します。

<!-- walkthrough -->
### Walkthrough 38: 修正順序で結果が変わらないことを確かめる

まずruntimeをbetaへ上げるとstage mismatchは消えますが、capability IDが未提供なら次にresidual leakが現れます。これは短絡順序による期待された診断の変化です。次にIDを提供すればcapability laneは通ります。trait ownerを明示すればambiguityが消えます。これら三つの修正は異なる契約を直しており、一つの設定で全てを黙らせるべきではありません。

## 34. testを「件数」ではなく意味の境界として読む

capability module unit testsは、prefix/special解決、taxonomy alias、stage分類、effect scope、runtime capability parse/displayを直接検証できます。stage context testsは環境変数やregistryを扱うため、process-global stateとtemporary fileの隔離に注意します。並列testが同じ環境変数を変更するならserial化またはguardが必要です。

`effects::diagnostics` unit testは一件のmismatchをapplyし、extensionsとmetadata keyを確認します。ここではrenderer全体ではなくprojection helperの契約を検証します。`diagnostic::effects` testsはより広いpayloadとbridge signalを確認します。integrationの`typeck_error`、effect analysis、handler PoCはASTからviolationまでを縦断します。

trait/dictionaryのtestを探すとき、filenameにdictionaryという語がないcaseもあります。Hindley–Milner test内のwhere bound、typeck error内のambiguous/missing impl、MIR test内の生成関数名をsymbol検索します。動的検証は次の問いへ対応させます。

1. index構築: duplicate/orphan/target normalizationを直接刺激するか。
2. resolution: by-name、qualified、unknown requirement、ambiguousを分けるか。
3. rewrite: typed outputまたはMIR前構造でtag/match/hidden argを確認するか。
4. effect: unknown/missing operation、resume context、purityを分けるか。
5. capability: stage mismatchとprovided ID不足を順に確認するか。
6. projection: nested key、flat key、audit keyが同じ値か。

### 34.1 snapshotだけでは候補順序の理由を証明できない

snapshotに`impl__i64__show`が出ても、なぜそのtagになったかは見えません。候補配列をsortするunit、argument type normalization、rewrite outputを組み合わせます。逆にunit testだけではpublic CLI diagnosticのcode/span/extensionsが正しいか分かりません。証拠をlayerごとに持ちます。

## 35. 変更recipe――新しいcapability、trait表現、effect nodeを安全に追加する

### 35.1 新しい標準capabilityを加える

まずcanonical IDとaliasを決めます。special exact matchかprefix groupかを選び、長いIDが短いprefixへ吸収されない順序を確認します。descriptor stage、primary/auxiliary effect scope、user-defined flagを設定します。RuntimeCapability parse/displayとStageContext traceへの現れ方を確認します。usage walkerがそのeffect spellingを収集できることと、stage不足、ID不足、成功の三caseをtestします。最後にcompact diagnosticとaudit payloadのID/stageを確認します。

### 35.2 custom stageを増やす

`StageId::from_str`が名前を受理するだけでは順序は増えません。未知名はすべてrank 3です。新しい既知stageを入れるならrank table、constructor、parse alias、Display/label、max、satisfies truth table、merge、CLI/registry schema、diagnostic snapshotを更新します。Exact custom名の同一性を要求するならrank equalityだけの実装を改める必要があります。

### 35.3 trait target表現を増やす

parser annotationから`Type`への変換、`Type::label`、impl target normalization、impl ID生成/parse、`dict_param_tag`のtarget抽出、generated function name、diagnostic renderを一続きで監査します。`split("::").nth(1)`を前提にできない名前を許すならstructured impl IDへの移行を検討します。duplicate keyとcall lookupが同じalias規則を使うかtestします。

### 35.4 typed expression variantを増やす

辞書rewriteはtyped expression treeを手書きで再帰します。新variantが子expressionを持つなら`rewrite_expr_for_dict_dispatch`と`rewrite_expr_add_dict_args`の双方へbranchを加えます。usage walker、dict ref finalization、effect scanner、typed serialization、MIR loweringも候補です。compilerのmatchがexhaustiveでも、子をcloneして再帰しないbranchならnested callを取りこぼします。

### 35.5 handler entryを増やす

AST/parser、effect operation completeness、scope binding、handler context、resume rule、typed carrier、rewrite recursion、MIR loweringを更新します。return以外の特殊entryをoperation implemented集合へ数えるかを明示します。entry bodyがhandler return型へ収束する不変条件をtestします。

## 36. debug手帳――症状から最初に見るsymbolへ

| 症状 | 最初に見る場所 | 次に確認する値 |
| --- | --- | --- |
| implがあるのにmissing | target normalizer | receiver substitution後label、index key |
| unrelated traitがambiguous | by-name resolver | method index key、owner syntax |
| generic callがmissing | where trait names | free type variable、single resolver結果 |
| 常に同じimplへ行く | `dict_param_tag` | param_index、argument type、impl_ids順 |
| nested callだけ未rewrite | rewrite match branch | 新typed variantの子再帰 |
| handlerが完全なのにmissing | operation collection | nested module、name spelling、implemented集合 |
| resume mismatchが奇妙 | handler context | resume_arg_ty、return_ty、substitution |
| capabilityが検査されない | descriptor user_defined | canonical spelling、usage walker範囲 |
| IDを与えたのにstage error | merged requirement | descriptor stage、context capability、runtime |
| stageを上げたら別error | short-circuit順序 | provided ID set membership |
| JSON consumerだけ壊れる | projection helper | nested/flat/audit三surface |
| machineごとにstageが違う | stage trace | CLI、registry path、env、target override |

debugでは最終diagnostic文字列から逆に推測しすぎません。trait ambiguityなら候補配列、stage mismatchならrequired/actualの構造値、dictionaryならrewrite前のtyped qualified callを観察します。trace logを追加する場合も、solver state、index key、candidate reason、policy sourceを分けて出します。秘密情報やmanifestの内容を無制限にdiagnosticへ含めません。

## 37. 本巻の不変条件

第一は**index symmetry**です。impl宣言側とcall receiver側が同じtarget normalizationを通ります。第二は**three-valued requirement**です。未確定をfalseへ潰しません。第三は**recovery visibility**です。ambiguous時の先頭選択はviolationと共存します。第四は**dictionary order agreement**です。tag producerとmatch consumerが同じsort済みimpl配列を使います。

第五は**handler scope isolation**です。entry parameterとreturn value bindingはentry外へ漏れません。第六は**handler result convergence**です。全entry bodyとresume式全体が共通return型へ揃います。第七は**policy separation**です。syntax feature、static annotation、stage、provided capabilityを別々に判定します。第八は**projection consistency**です。nested extension、flat compatibility key、audit metadataが同じmismatchから作られます。

第九は**carrier non-authority**です。typed metadataやaudit payloadの存在を権限証明にしません。第十は**next-phase boundary**です。typed effect/dictionary carrierを説明しても、MIR lowering済みと主張しません。これらの不変条件は、test名より長く生きるreview checklistになります。

## 38. 用語を本文へ戻す小辞典

**trait**: 型が満たすべきmethod契約の名前付き集合です。本実装ではimpl存在索引とmethod実装索引へ展開されます。

**impl**: trait契約をtarget型へ与える宣言です。impl ID、生成関数名、where requirementsとしてresolverへ入ります。

**coherence**: 同じtrait/target要求の実装選択が一貫する性質です。orphanとduplicate検査がその一部を守ります。

**dictionary passing**: 抽象的trait要求の実装選択情報を隠しparameterとして関数へ渡す変換です。現実装は整数tagとmatchを使います。

**effect**: 実行中に要求できるoperationの名前付き契約です。単なるimpure flagではありません。

**handler**: effect operationと通常returnを処理し、handled computationの結果へまとめる構造です。

**continuation**: operationがperformされた地点から先の残りの計算です。`resume`はhandlerからこの計算へ値を返します。

**capability**: 特定categoryの操作を実行文脈が提供することを示すpolicy上のIDです。本巻ではfrontend configurationとの照合を扱います。

**taxonomy**: 表記揺れやaliasを正準effect categoryへ整理する語彙体系です。

**stage**: capability利用を許容する段階を表す順序付きlabelです。stable、beta、experimentalとcustom名があります。

**carrier**: すでに行われた解決結果を後段へ運ぶ構造です。自ら候補探索やauthority判定をしません。

**projection**: 一つのsemanticな事実をdiagnostic extensions、audit metadataなど別schemaへ写す処理です。

## 39. 保証と非保証を一枚にまとめる

本巻のsourceは、trait/impl宣言を索引化し、具体receiverを直接実装へ、抽象where-bound receiverを辞書dispatchへ変換します。effect/handlerを検証・推論し、標準effect名をcapability descriptorへ変え、stageとprovided IDを順に確認します。結果はtyped semanticsとdiagnostic/audit metadataへ保存されます。

一方、全where requirementの証明済み選択、first-class vtable、範囲外辞書tag拒否、custom stage名の厳密順序、user-defined effectのruntime authority、audit metadataの信頼性、全typed nodeのMIR意味論までは保証しません。error recoveryで生成されたtyped treeはviolationsと切り離して正当化できません。

この境界を守れば、読者は「effect機能がある」と要約するだけでなく、一件のcallまたはperformをsource symbol、state、evidence、policy、carrierへ分解できます。完全解説とは全行の言い換えではありません。変更した一行が、どの索引、候補、隠し引数、stage truth table、JSON consumerへ波及するかを読者自身が追える状態を作ることです。

## 40. 結び――型の後ろにある二つの問い

型checkerが問うのは「この式は何型か」だけではありません。trait callには「この抽象要求をどの実装が証明するか」、effect useには「この操作を現在の文脈で実行してよいか」という問いが続きます。Reml frontendは前者を索引、候補、DictParam/DictRef、typed rewriteで扱い、後者をdescriptor、StageContext、annotation、provided capability、diagnostic projectionで扱います。

両者は失敗しても情報を捨てず、violationを蓄積しながらtyped carrierを作ります。これは強力な回復設計ですが、consumerへ責任を渡します。artifact公開gateはviolationsを尊重しなければなりません。監査consumerはmetadataをauthority tokenと誤認してはなりません。MIR lowererはdictionary/effect carrierのoptional fieldを意味なく埋めてはなりません。

次巻では、ここで確定したtyped module全体を読み、expression・declaration・dictionary・effectがMIRへどの順序でloweringされ、共有wire contractとしてbackendへ渡るかを追います。本巻の終点は、その変換へ十分な型付き証拠が揃った地点です。

# 付録A　七つの対象ファイルを実際に読む

## A.1 `typeck/capability.rs`――名前の変換を一段ずつ止める

このファイルは一見すると巨大なmatch表です。しかし読み方は、入力正規化、分類、descriptor構築、集合化、runtime表現の五段に分けられます。最初に`CapabilityPattern`とspecial ID一覧を見ます。patternはprefixと最終IDの対応、specialは完全一致が必要な語彙です。次に`CapabilityDescriptor::resolve`の判定順を紙へ書きます。空、colon除去、lowercase、console segmentのspecial branch、`::`から`.`、special exact、prefix、user-defined fallbackという順序が、表の内容以上に意味を持ちます。

次に`with_id`へ進み、stage assignmentとeffect scope assignmentを別々に記録します。同じmatch式または近接するhelperにあっても、stageは許容rank、scopeは関連契約です。IDを一つ選び、`resolve`から`with_id`へ入り、primary/auxiliary scopeまで実値を追います。`io`、`runtime.async`、`ffi`、`audit`、`native.inline_asm`の五件を比較すると、group ID、stable ID、experimental ID、補助scopeの違いが見えます。

`canonical_effect_taxonomy`はdescriptor resolverと似ているため、同じ関数だと思い込みやすいです。二つの入力集合を作り、両APIの結果を比較します。alias正規化結果とcapability descriptor IDが一致するcase、一致の前にspecial handlingが入るcase、user-definedへ落ちるcaseを分けます。重複配列は`canonical_effect_taxonomies`へ渡し、BTreeSetによるsort/dedupを確認します。

最後に`RuntimeCapability`を読みます。parse separatorの優先、ID lowercase、stage default、Display省略規則を小さなtableにします。この構造をdescriptorと同じものとして扱いません。descriptorはeffect categoryから要求を導く静的policy、RuntimeCapabilityはconfigurationからの提供項目を表す値です。

<!-- walkthrough -->
### Walkthrough 39: 一つのeffect名を五つの中間値へする

入力` :IO::FILE `を選びます。raw、trimmed、leading colon除去後、separator正規化後、canonical taxonomy、descriptor IDという列を作ります。途中の文字列を推測せず、各helperの直前直後で確認します。最終IDだけをassertするtestより、どの段で表記差を吸収するかが明確になります。alias追加で失敗したときも、正規化か分類かを切り分けられます。

## A.2 `typeck/env.rs`――巨大な環境実装からstage区間を切り出す

前巻では`TypecheckConfig`と`TypeEnv`のlexical bindingを読みました。本巻では同じtargetに別のanchorを割り当て、`StageTraceStep`、`StageContext`、`StageId`、`StageRequirement`、registry parser、trace builderの区間だけを深掘りします。同じファイルを別巻で扱うことは重複ではありません。前巻は型推論環境、本巻は実行policyの構成という別のobligationです。

読み始めはdefault値です。`TypecheckConfig::default`が`StageContext::default`を使い、experimental effectsはfalse、runtime capabilitiesは空であることを確認します。次にbuilderがoptionをそのまま確定する地点を見ます。global `OnceCell`は一度だけconfigurationをinstallするため、testでprocess内の設定を差し替える方法に制約があります。

stage型はrank tableから読みます。未知の名前のrank 3に赤で印を付けます。`satisfies`はmethod receiverとargumentの向きを実際のcall siteで照合します。API名だけではselfがactualかrequiredか曖昧だからです。`merged_with`はExact情報を落とすため、入力と出力のvariantを全組合せで表にします。

registry parserはfile IO失敗をResultでcallerへ返さず、stderrへ通知して空registryへ回復します。JSON root、capabilitiesのstring/array/object表現、target overrides、entry stage inheritanceを追います。柔軟な入力schemaは便利ですが、invalid fieldをsilentに無視するcaseも生みます。監査traceにfile pathが残るか、parse failure自体がstructured diagnosticへ入るかを区別します。

<!-- walkthrough -->
### Walkthrough 40: stage source precedenceを一つずつ消す

CLI、registry、new env、legacy envをすべて異なるstageに設定し、resolve結果を記録します。次にCLIを外し、registryを外し、new envを外します。最終的にstable fallbackへ到達します。各stepで`stage_trace`も比較し、値のprecedenceとtrace entryの順序が同じ概念ではないことを確認します。

## A.3 `typeck/driver.rs`――二万行を六つの島として読む

本巻ではdriverを全文通読しません。第一の島はmodule inference入口で、trait/effect name/indexをどの順で作り、どのvalidationを走らせ、capability violationsとunsafe/audit violationsをreportへ足し、最後に`apply_dict_passing`を呼ぶかを見ます。入口のcall順はphase boundaryです。辞書rewriteがfinal substitution前か後か、capability walkerがASTとtyped treeのどちらを見るかを固定します。

第二の島はimpl収集です。`collect_impl_specs`、`collect_trait_impl_index`、`collect_trait_method_impls`、where requirement helpersをまとめて読みます。AST declarationから生成される三種類のrecordを表にします。MIR impl specを同時に作るfieldが見えても、lowering詳細は次巻へ送ります。

第三の島はdictionary parameterとresolverです。`collect_dict_params`からtarget normalizer、`dict_param_tag`、requirement三値判定、by-name/qualified/single resolverを読みます。関数の並び順はcall flowと一致しないため、callee searchで往復します。候補配列のownershipがborrowかcloneかも観察します。そうすることで、ambiguous判定後にどのcloneがtyped stateへ残るかを理解できます。

第四の島はdictionary rewriteです。巨大なtyped expression recursive matchのうちCall branchを中心に読み、他のvariantは子へ再帰しているかだけを監査します。第一段と第二段の形がほぼ平行なので、diffとして比較します。前者はunresolved trait callをmatchへ書き換え、後者はknown dictionary function callへargumentを足します。似た再帰コードを一方だけ更新する危険があります。

第五の島はeffect validation/inferenceです。name/operation collection、`@handles`、handler completenessを先に読み、call inferenceの`PerformCall`、`Resume`、`Handle` branchへ進みます。validationはAST collection、inferenceはscoped TypeEnvとshared solverを使います。二つのpassを混ぜません。

第六の島はcapability/static effect violationです。usage collector、descriptor resolution、stage short circuit、provided set、unsafe/audit/io scannerを読みます。どのcontainerをwalkerが辿るか、最初のspanだけを保存するusage state、function annotationの判定を確認します。

<!-- walkthrough -->
### Walkthrough 41: driverのphase orderを一枚にする

`infer_module`でtrait indexes生成、declaration validation、function inference、typed finalization、capability violation collection、dictionary passingが現れる行を拾い、sequence番号を付けます。helper定義位置ではなくcall位置を基準にします。この図があれば、「辞書rewrite後のtreeをcapability walkerが見る」といった誤読を防げます。

## A.4 `semantics/typed.rs`――enum一覧ではなくproducerからfieldへ入る

typed semanticsは907行ほどあり、多数のvariantを持ちます。本巻で全variantを説明するとV08と重複し、中心となる問いを見失います。まずdriverで`DictParam`を構築するliteral、`register_dict_ref`、`finalize_typed_expr`のeffect branchesを見つけ、そこからtyped field定義へ逆向きに辿ります。

`TypedModule.dict_refs`、`TypedFunction.dict_params`、`TypedExpr.dict_ref_ids`の三階層を紙へ描きます。IDがvector indexとしていつ付くか、finalizationでdraft型へsubstitutionがどう適用されるかを確認します。`SchemeInfo`は量化子とconstraintを文字列として持ちますが、本巻ではtrait dictionaryとscheme constraintが同一表現でないことだけを押さえます。

effect variantでは`PerformCall`のargument、`Resume`のvalue、`Handle`のtarget/handler、`EffectBlock`のbodyを確認します。二つのdictionary rewriteがこれらの子へ再帰するかをdriverへ戻って照合します。carrier定義だけ読んでもnested callがpost-pass対象か分かりません。

<!-- walkthrough -->
### Walkthrough 42: 一件のtyped callからmodule rootへ戻る

typed expressionの`dict_ref_ids=[3]`を見つけたら、moduleの`dict_refs[3]`へ行き、impl ID、span、type、requirementsを読みます。次にfunctionの`dict_params`を見て、このrecordが具体解決evidenceなのか、抽象parameterと関係するものなのかを切り分けます。最後にreport violationsを確認します。carrierだけをisolated JSONとして読まない訓練になります。

## A.5 `effects/diagnostics.rs`――小さな純粋projectionを完全に読む

このファイルは短く、全体を通読できます。`CapabilityMismatch`のprivate field、getter、label、apply method、unit testの順に読みます。required/actualを`StageRequirement`のまま保持し、JSONへ出す直前にlabelへ変換する点が重要です。早い段階でStringへ変換するとtruth tableを再利用できず、label parseへ逆戻りします。

`apply_stage_violation`では書き込みkeyを一覧化します。nested extensions、flat extensions、audit metadataの三groupです。すべてにcapability、required、actualがあるか、mismatch objectのfield名がexpected/actualかrequired/actualかを正確に記録します。consumer schemaで混同しやすい箇所です。

unit testはkeyの存在だけでなく値の一致まで確認しているかを見ます。存在の確認だけでは、required/actualの入れ替えを検出できません。追加testではExactとAtLeastを一件ずつ使い、label prefixも固定します。

## A.6 `diagnostic/effects.rs`――metadataの生成元を失わない

このファイルではJSON keyが多いため、最初から全helperを追うと迷います。公開constructor `from_stage_context`を入口にし、fieldへ入る値を確定します。そこから`collect_capability_metadata`、primary helper、detail/IDs/provider/manifest、stage trace、projection methodへ広げます。

`StageTraceStep::to_value`はsourceを必須、stage、capability、note、file、targetをoptionalにします。trace consumerは一様なshapeを期待せず、sourceごとにfieldの有無を扱う必要があります。file pathやprovider情報は診断を豊かにする一方、環境情報の露出にもなります。human output、JSON output、audit sinkで開示levelを分ける設計余地があります。

runtime bridge signalがSomeのcaseとNoneのcaseを分けます。signalはstage判定結果を上書きするものか、metadataだけへ加わるものかをmethod call siteで確認します。名前が`bridge`でもauthority delegationを意味するとは限りません。

<!-- walkthrough -->
### Walkthrough 43: primary capabilityを疑う

runtime capabilitiesを二件、順序を入れ替えてcontextを作り、`primary_capability()`を比較します。先頭が変わればprimaryも変わります。ID集合としては同じでもprimary fieldは異なるため、consumerが順序をsemantic priorityとして使うなら、producer側で明示的なsort/priorityが必要です。

## A.7 `effects/mod.rs`――consumer searchで読む

facadeは定義行よりconsumerが重要です。`rg 'effects::diagnostics'`でinternal/external importを探し、public pathを使うdoc test、builder、integration testを記録します。moduleをrenameするときはRust compile errorで見つかるconsumerだけでなく、Markdown code exampleやgenerated docs linkも対象にします。

短いfacadeにbusiness logicを移す必要はありません。公開するtypeをrootからre-exportするか、submodule pathを正本にするかをAPI方針として決めます。現在のsourceが`pub mod diagnostics`だけなら、type-level re-exportがあると主張しません。

# 付録B　辞書解決をさらに深く読む十二の境界case

## B.1 impl IDに`::`が増える

現在のhelperにはimpl IDを`split("::").nth(1)`でtargetへ分ける箇所があります。trait名やtarget label自体にnamespace separatorが入ると、二番目のsegmentが期待するtarget全体とは限りません。生成側とparse側が暗黙の文字列protocolを共有しています。

改修案はstructured `ImplId { trait_name, target }`を内部で持ち、serialization境界だけでencodeすることです。しかし既存MIR/wire ID、snapshot、generated function nameとの互換性の問題があります。局所的に`split_once`へ変えるだけでも、どちら側から分けるかを仕様化しなければなりません。

<!-- walkthrough -->
### Walkthrough 44: namespaced traitのtagを手計算する

impl IDが`pkg::Show::i64`になったと仮定し、現helperのnth(1)が`Show`をtargetとして読むことを確認します。normalizerはShowをi64にはしないため、argument型と一致せずtag 0へfallbackします。その結果、「namespaced traitで常に最初のimplが選ばれる」という症状になり得ます。

## B.2 同じtraitに二つのtarget requirementがある

`collect_dict_params`の重複判定はtrait短名ではなくstructured obligation keyを使います。`T: Convert`と`U: Convert`が同一関数にあり、T/Uが異なるparameterなら別のdictionary parameterになります。parameter名が表示上似ていても、schema version、trait identity、全trait arguments、target、parameter indexの組でABI identityを区別します。

複数targetを支えるなら、dedup keyをtrait+normalized target identityにし、parameter名にもstable discriminatorを入れる必要があります。targetがfree type variableなら、表示IDの安定性、alpha renaming、function signature serializationまで考えます。

## B.3 requirementのunknownが複数候補を残す

unknownを保持するのはgeneric codeに必要ですが、候補数が増えてambiguityを生みます。どのphaseでfree variablesが具体化されるかを追い、call site dictionary tagが最終的なrequirementも検証するかを見ます。現在のtag selectionがtargetだけを比較するなら、impl自身のwhere requirementsをruntime tagへ反映していない可能性があります。

「unknown候補を保持する」と「unknownを解決済みと表示する」は別です。telemetryやdiagnosticにcandidate statusを載せる改善なら、true/false/unknownをrecordへ保存し、blocked reasonとpending reasonを分けます。

## B.4 method return型がimpl間で異なる

trait contractがmethod signatureを固定するなら、本来impl間のreturn型は整合すべきです。しかし辞書dispatchのreturn lookupはenvironmentから最初のArrow resultを返す経路であり、そこで全候補をunifyするわけではありません。宣言validationが別にsignature conformityを保証するかを検索する必要があります。

もし保証passがなければ、候補順で抽象callの推論型が変わります。testでは二つのimplのreturn型を意図的に変え、宣言時に拒否されるか、call時に何が起こるかを確認します。解説では未確認の事項を「trait仕様が当然守る」と補完しません。

## B.5 ambiguous回復の先頭は安定しているか

候補containerがHashMap iteration由来なら先頭がprocess間で揺れる可能性があります。impl IDsをsortする辞書parameterと、by-name resolverがindex keysを走査する順序は別です。ambiguous programの意味は保証しないとしても、diagnostic snapshotや後続cascadeの再現性には影響します。

改善するなら候補選択前にstable keyでsortし、diagnostic listsも同順にします。ただし「先頭回復」をpublic semanticsにしてはいけません。目的はerror outputの決定性です。

## B.6 dictionary fallback armへ範囲外tagが来る

matchのvalid armは候補identity tableのmemberだけを呼びます。wildcardは未解決callを残してvalidationを失敗させるreject armであり、invalid tagを正常実装へ変換しません。FFI、serialized typed tree、手書きMIRなど外部入力がtagへ影響する場合も、decoderの整数受理とsemantic membership検査を分けます。

invalid armを追加する場合、typed expressionにpanic/error constructorを作れるか、diagnosticをcompile時に出せるか、runtime trapにするかを選びます。単なるwildcard removalではnon-exhaustive typed matchになります。

## B.7 cloneされたargumentの第一型だけを書き換える

dictionary matchの各impl callを作るとき、元のargsをcloneし、first argのtyped typeをimpl targetへ調整します。この書き換えはexpression内容をcastするものではありません。type annotation上のcarrierをcandidate signatureへ合わせます。実valueがそのtargetであることはtag producerとの整合に依存します。

複数receiverやassociated typeを持つmethodへ拡張すると、第一argumentだけという仮定が破れます。trait method calling conventionを明文化し、receiver positionをmetadata化する必要があります。

## B.8 rewrite対象containerの非対称

`apply_dict_passing`はfunctionsのdict mapを作り、functions、active patterns、actors、module bindingsへhidden argsを伝播します。conductorsやexternsが同じtyped callを内包するか、別のlowering経路かを確認します。新container追加時は、両rewriteが同じroot集合へ適用されるとは限りません。

AST capability walkerがconductorを特別扱いする事実も合わせると、「全式rootの共通visitor」がまだ一つではないことが見えます。root inventoryをtest fixtureにし、各post-pass/walkerがどれを覆うかをmatrix化すると変更漏れを減らせます。

## B.9 DictRef IDの安定性

IDはvector lengthから付くため、推論走査順や新しいregister siteの追加で後続IDがずれます。snapshotやexternal cacheで永続identityに使ってはなりません。module内参照整合だけを保証するlocal indexです。

安定IDが必要ならspan、effect/impl identity、owner functionなどからkeyを設計します。ただし同一spanにsynthetic nodeが複数あるcase、macro expansion、recovery ASTを扱う必要があります。

## B.10 requirementsは文字列化される

`DictRef.requirements`は`Vec<String>`です。structured trait requirementではありません。表示・telemetryには便利ですが、後段でsemantic再判定するには情報が足りない可能性があります。consumerは文字列をparseしてsolverへ戻すべきではありません。

MIRでstructured requirementが必要ならtyped carrierへ型付き構造を追加し、serialization schemaをversion化します。文字列fieldはhuman/debug representationとして維持できます。

## B.11 direct dispatchと辞書dispatchの観測差

concrete callはgenerated calleeとimpl ID付きQualifiedCall、DictRefを持ちます。dictionary callはrewrite前にはimpl IDなしのQualifiedCall、rewrite後にはmatchと複数のgenerated callになります。最終typed treeだけを見ると、元が一つのtrait callだったことが薄れます。

source-level debuggerやIDEがabstract callを表示したいなら、rewrite provenanceをmetadataとして残す必要があります。次巻のMIR debug metadataとの接続点になります。

## B.12 value restrictionと辞書parameter

前巻の汎化/value restrictionは型schemeを決めます。本巻のdict paramsはwhere requirementsとimpl候補から関数へ追加されます。polymorphic bindingがどの時点でfunctionとしてtyped moduleへ入り、dict rewrite対象になるかを確認します。局所lambdaがdictionary function mapへ登録されないなら、top-level functionと同じ変換を受けない可能性があります。

型多相性があるから自動的にtrait dictionaryも伝播する、と一般化しません。二つの変換のrootとphaseをsourceで照合します。

# 付録C　Effect、Capability、Stageの境界case

## C.1 空のeffect名

descriptor resolverはtrim後が空ならuser-defined扱いのdescriptorを返します。空IDをそのまま標準provided setと照合する経路ではありません。空名がparser/AST validationで到達不能なら、このbranchはdefensive fallbackです。public APIを直接呼ぶunit testでは到達できるため、結果を固定しておきます。

空をstable user-definedとして扱うことは、空名を有効なeffect宣言として承認することではありません。lexer/parserのidentifier規則、handler unknown effect、descriptor policyは別層です。

## C.2 leading colonとseparatorの違い

effect annotationやAST identifierが`:io`、`io::file`、`io.file`をどう保持するかで、normalizerの入力が変わります。leading colon除去は一回か連続か、`::`の全出現を`.`へ変えるかを実装で確認します。namespaced user effectのsegmentを標準prefixと誤認しないかもtestします。

<!-- walkthrough -->
### Walkthrough 45: `vendor::io::custom`を解決する

先頭segmentがvendorなら標準io prefixには通常入らずuser-defined fallbackになるはずですが、prefix searchがcontainsかstarts-withかで結果が変わります。pattern matchingの実codeを読み、期待結果をunit testへ固定します。名前空間内に標準語彙が現れるだけで権限分類を変えるべきかはpolicy判断です。

## C.3 console segmentのspecial branch

resolverには`::` segmentが`console`である場合、normalized string自体をIDとし、betaと空scopeを返す特別経路があります。一般的な`::`から`.`への変換より前に動くなら、`Console::write`のようなoperation-qualified名が個別のcapability IDになる可能性があります。

標準console capabilityを一つのIDへ集約したい設計と、operation単位のIDを保存したい設計は異なります。fixtureの実際のeffect_nameがeffect tagだけなのか、operation-qualified nameなのかを確認して解説します。空scopeは「effectがない」という意味ではなく、contract scope mappingを付けていないdescriptorを示します。

## C.4 special exactとprefixの衝突

`io.blocking`がspecial、`io`がprefixならexact firstが必要です。新しい`io.blocking.file`を追加したとき、exact listになければio groupへ落ちます。階層語彙を増やすたびに、親へ畳むか子IDを保つかを決めます。

property testなら、special ID全件についてresolve(id).id()==idまたは明示的なaliasになることを確認できます。prefixの追加によって既存のspecialが奪われないための回帰防止になります。

## C.5 user-defined fallbackの先頭segment

fallbackがdotted nameの先頭segmentをIDにするなら、`acme.cache.read`と`acme.mail.send`が同じacme capabilityに集約され得ます。あるいはnormalized全体を保つbranchもあり得ます。実値を確認し、user-defined runtime policyを将来加える際の粒度を決めます。

現在passがuser-definedをskipするなら、ID粒度は主に診断/metadataで観測されます。それでも将来の互換性のため、何を保存するかは重要です。

## C.6 RuntimeCapability separatorの曖昧性

parseが`@`と`:`を許すと、namespaced IDにcolonを使いたい場合と衝突します。`std:io:beta`をどこで分けるか、first splitかlast splitかを確認します。canonical IDがdotを使う方針ならcolonはstage separatorとして予約できます。

Displayはnon-stableを`@`で出すため、parseがcolonを受けてもround-trip後はcanonicalな`@`表記になります。入力表記を保存するAPIではありません。

## C.7 未知stage名同士のExact

前述の通り未知名はrank 3です。requiredが`Exact(nightly)`、actualが`Exact(future)`の場合、rankだけなら条件を満たします。名前の同一性が必要なconsumerは`base_stage().as_str()`も比較しなければなりませんが、core policyと異なる判定を勝手に足すと結果が分裂します。

改善時は既知rank enumとcustom stage identityを分ける案があります。たとえばKnownStageとExtensionStageに分け、extension間の順序をregistryで与えます。しかしwire representationとCLI compatibilityが変わります。

<!-- walkthrough -->
### Walkthrough 46: custom Exactの反例test

actualにAtLeast nightly、requiredにExact futureを作り、現行の`satisfies`の結果をassertします。直感と異なる結果ならtest名にcurrent behaviorを明記します。仕様変更を行うまでは、解説では名前一致を保証しないと書きます。

## C.8 AtLeastのactual variant

actual側もStageRequirementであるため、AtLeast betaという値は「実際が少なくともbetaだが正確には不明」と読めます。しかし`satisfies`はこれをbase rank betaとして扱うため、required Exact betaを満たします。情報論的には不明な範囲とexactnessが混ざりますが、実装ではactual requirementを一つのcapability levelとして利用します。

API renameまたはActualStage型の分離を検討できます。現行のsourceを解説するときは、型名の論理的な解釈よりcall semanticsを優先します。

## C.9 mergeの結合性とExact消失

`merged_with`はmax rankとAtLeast constructorだけを使うため、rank上は可換・結合的です。一回mergeした時点でExact情報は消えます。三つの要求をどの順にmergeしてもbase rankは同じですが、元のどれがExactだったかは復元できません。

診断で「descriptorがbeta、CLIがExact beta」と由来別に示したいなら、merged requirementだけでなくcomponentsを保持します。StageContext traceはsource由来を補えるが、merge operandすべてをstructuredに保存するとは限りません。

## C.10 registry file failureの扱い

file不存在、permissionエラー、invalid JSONはいずれもempty registryへ回復し、他のsourceまたはstable fallbackでcompileを続けます。security-sensitive deploymentでsilent fallbackが望ましくないならstrict modeが必要になります。stderr messageはstructured diagnostic streamを汚す可能性もあります。

CLI JSON outputをconsumerが一行JSONとして期待する場合、stderrが分離されていればprotocolは保てますが、captured combined logでは混ざります。V05のoutput contractと合わせて検証します。

## C.11 target overrideの一致

registry overridesはtarget keyをtrim/lowercaseして、resolveに渡されたtarget tripleと完全一致させます。alias triple、vendor省略、architecture family wildcardを扱うかはcode次第です。部分一致を期待してはいけません。

override entryのstageがcapability個別stageへ継承される処理もあります。global entryとtarget overrideに同じIDがある場合、後勝ち、先勝ち、重複保持のどれかを`build_capability_stage_map`で確認します。provided ID set側は重複をHashSetで消すため、metadata stageとmembershipの粒度が違います。

## C.12 descriptor stageとRuntimeCapability stage

同じIDに対して、descriptor既定のbetaとprovided instanceのstableが付く場合があります。capability violation passはdescriptor+context requirementとruntime全体のstageを比較しており、provided instanceの個別stageを直接比較していないように見えます。個別stageはStageContext resolve/traceや別のprojectionで使われます。

「capabilityを`io@beta`で渡したからruntime stageもbetaになる」とは限りません。resolveがcapability stage mapからruntime defaultを上げるかを正確に追います。本書で判断の中心とするのは、実際のcall siteにおける`runtime_stage`です。

<!-- walkthrough -->
### Walkthrough 47: 三つのstageを並べる

一件のusageについて、descriptor.stage、context.capability、context.runtime、RuntimeCapability.stageの四列を出します。merged requiredを五列目にします。stage mismatchのactual/requiredがどの列から来るか矢印で結びます。名前が同じstageでもroleが違うことが分かります。

## C.13 stage mismatch後のresidual leak非表示

短絡により、初回compileではstageだけが出て、stageを直すとcapability不足が出ます。progressive diagnosticは理解しやすい面と、修正round tripを増やす面があります。両方を同時に出したいからといって、単にcontinueを外せばよいわけではありません。stage不足の文脈でcapability membershipを報告することが利用者にとって有益か、重複したnoiseになるかをUX testします。

監査metadataには一件のprimary errorだけでなく、潜在的な不足をwarningとして載せる案もあります。ただし、現在の保証としては書きません。

## C.14 effect annotationのalias

`effect_has_tag`がannotation labelをどこまでcanonicalizeするかを確認します。`io::blocking`と`io.blocking`、case、leading colonの扱いがcapability taxonomyと同じ規則に従わない場合、runtime policyは通るのにstatic annotationが不足と判定され得ます。

共通canonicalizerへ統合する案は、annotation languageの意味を変える可能性があります。静的contractではより厳密なspellingを要求し、runtime taxonomyではaliasを許す設計もあり得ます。

## C.15 function `is_unsafe`とunsafe effect

unsafe function flagはunsafe effect annotationと同等にusageを満たします。これは二つのsource syntaxが同じstatic contractへ寄る例です。しかしcapability descriptorのunsafe experimental requirementまでは自動で満たしません。compile-time declarationとruntime authorityを分けます。

unsafe blockを追加した改修testでは、safe function without effect、effect-annotated function、unsafe function、runtime capability不足の四caseを分けます。

## C.16 ioとio.blockingの包含

has_io_effectはioまたはio.blockingを受理し、has_io_blocking_effectはio.blockingだけを受理します。blocking annotationはgeneral io要求も満たしますが、ioだけではblocking要求を満たしません。これはstage rankとは別のeffect tagの包含関係です。

taxonomyのhierarchyを文字列prefixだけで判定すると、`io.timer`のような意図しない包含が起こり得ます。static helperのexplicit rulesを正本にします。

## C.17 usage stateが最初のspanだけを持つ

`UnsafeAuditUsage`はcategoryごとにOption<Span>を一つ持ち、mark methodは未設定のときだけ保存します。一つのfunction内で十件不足しても、categoryごとに最初の一件を診断します。これはnoiseを抑制するためです。

「全箇所を報告する」と解説してはいけません。一方、capability usage vectorはperformごとにentryを持つため、同じ不足が複数出る可能性があります。二つのlaneでdedup policyが異なります。

## C.18 handler名がeffect名を兼ねる

validatorは`effect_operations.get(handler.name.name)`を使います。handlerが独立した名前とhandled effect referenceを別々のfieldとして持つ設計ではない可能性があります。`handler Console`という宣言名が、そのままeffect selectionにもなります。

同じeffectに対して複数のhandler implementationを持ちたいとき、名前衝突をどう解決するかが課題になります。ASTにalias/reference fieldを追加するなら、parser、validator、typed metadata、loweringを更新します。

## C.19 unknown effect時にmissingを出さない

effect mapにhandler名がなければunknown effectを出してreturnします。全operationをmissingとして追加しません。基準集合がないからです。この短絡はcapability passのstage short circuitと似ていますが、理由が異なります。

diagnostic count testはunknown effect一件を期待し、架空のmissing一覧が出ないことを固定します。

## C.20 duplicate handler operation

implementedはHashSetなので、同じknown operationを二度書いてもcompleteness上は一件として数えます。duplicate entryを別passが拒否するかを検索します。もしなければ、二つのbodyのどちらがloweringされるかが問題になります。

completeness passが重複を検出しないことを「重複が許可される」と拡大解釈しません。parser、declaration validation、lowererのいずれかに規則があり得ます。

## C.21 return entryがないhandler

completenessはoperation集合だけを見るため、return entryの不在をここではmissingにしません。return clauseがoptionalかrequiredかはAST/parser/semantic inferenceの別規則で決まります。`handle` branchは、return entryがなくてもoperation bodiesからfresh handler return型を決められる可能性があります。

language spec上でrequiredなら専用validationが必要です。operation completenessへreturnという架空operationを混ぜません。

## C.22 operation parameter annotationがない

handler operation parameterはannotationがあればtypeに、なければfresh typeになります。effect declarationのoperation signatureとparameterを直接照合する経路がどこにあるかを確認します。freshのままbodyでの使用から推論されるだけなら、declared signature conformityにgapがあり得ます。

変更前にtestでdeclared Int parameterをhandlerがStrとして使うcaseを試し、どのdiagnosticが出るか記録します。

## C.23 resume contextがない場所

handler外で`resume` syntaxがfeature gateを通った場合、`handler_resume_arg_ty`とreturn型はNoneです。branchはargumentを推論し、fresh result型を作る可能性があります。別validationが「handler外resume」を拒否するかを検索します。

専用診断がなければtyped recovery nodeができることと、意味的に有効であることを分けます。

## C.24 perform結果型とoperation signature

perform branchはfresh resultを作ります。effect operation declarationのreturn annotationがどこで結び付くかをdriver全体で検索します。もし直接のunifyがなければ、surrounding contextだけで型が決まり、宣言signatureとの整合は未実装か別phaseです。

この種のgapは「algebraic effectsをサポートする」というfeature labelからは推測できません。これがsource walkthroughが必要な理由です。

## C.25 pure context violationとcapability violation

pure function内のperformは推論branchでpurity violationを作り、後のcapability passでもstage/ID violationを作り得ます。この二件は原因の階層が異なります。pure contractを直してもruntime authorityは別に必要です。

diagnostic UXではprimary/secondary関係を付ける余地がありますが、現在は独立したviolationとしてreportへ入る可能性を記します。

# 付録D　手元で行う再現実験

## D.1 source固定から始める

実験前に`git rev-parse HEAD`と対象fileのhashを記録します。本巻の基準commitとworktreeが異なるなら、結果を本文の保証へ混ぜません。dirty worktreeでは変更fileを保存し、test failureの原因が既存変更か実験入力かを切り分けます。環境変数を使うstage testは実行前後の値を記録し、終了時に復元します。

## D.2 capability resolverをtable testにする

入力、expected canonical taxonomy、descriptor ID、stage、user-defined、primary scopes、auxiliary scopesの列を持つtableを作ります。少なくともempty、async alias、io/file prefix、special io.blocking、audit、ffi、native inline asm、console-qualified、user-definedを入れます。

failureが出ても、expectedを即座には更新しません。resolveのどのbranchに入ったかを確認し、仕様とsourceのどちらを正すべきか判断します。

## D.3 StageRequirement全組合せを生成する

stable/beta/experimentalの各stageをExact/AtLeastで包み、actual×requiredの36組を計算します。期待値はrank algorithmから別実装で作るのではなく、手書きtruth tableの代表境界をassertします。同じalgorithmをtestに複製すると、同じ誤りを再現するだけになります。

custom nightly/futureも追加し、rank 3 equalityのcurrent behaviorを記録します。mergeは全variantの組合せで出力がAtLeastであることを確認します。

<!-- walkthrough -->
### Walkthrough 48: `satisfies`のreceiver向きをtest名へ入れる

`actual_beta_satisfies_required_stable`のように、actual/requiredを名前へ書きます。`stable.satisfies(beta)`という短いassertは、reviewerがselfのroleを逆に読み違えやすいです。production call `runtime_stage.satisfies(&required_stage)`もtest commentへ引用します。

## D.4 registry precedenceをtemporary fileで再現する

temporary JSONにroot stage、capabilities、target overrideを置きます。環境変数でpathを指し、CLI overrideの有無やtarget tripleの一致/不一致を切り替えます。結果のruntime/capabilityだけでなく、trace stepのsource/file/targetもassertします。

invalid JSONとmissing fileも別testにし、empty fallbackを確認します。stderrをcaptureできるならmessageも観測しますが、localeやabsolute temp pathへ過度に依存しません。

## D.5 trait indexを最小moduleから観察する

trait一件、impl一件、method一件のASTをparser経由で作ります。public reportにindexが直接出なければ、unit testをdriver module内に置くか、telemetry recordを使います。target aliasのIntとi64を2つのcaseとして用意し、同じlookup keyへ到達するかを見ます。

duplicate implを追加し、declaration violationとcall ambiguityを分けてassertします。orphanについては、local trait/foreign target、foreign trait/local target、両方foreignの3つのcaseを作ります。

## D.6 dictionary rewrite前後をsnapshotする

公開APIがpost-pass後のtyped moduleしか返さないなら、driver内部のunitでrewrite helperへ手作りのtyped expressionを渡します。`QualifiedCallKind::TraitMethod`（owner/nameあり、impl_idはNone）と、2つのimplを持つDictParamを用意します。outputがInt targetのmatchと2つのgenerated callになることを構造としてassertします。

文字列snapshotだけでなく、match target identifier、arm pattern tag、fallback kind、callee names、first argument typeを個別にassertします。候補順を逆にした入力では、output順が入力依存か、upstream sortが前提かを確認します。

## D.7 hidden argument propagationをcall chainで試す

dictionary functionの`describe`を直接呼ぶ`main`と、さらにmainを呼ぶwrapperを作ります。hidden argが必要なのはdescribe callだけか、wrapper signatureにも伝播するかを観察します。現在のrewriteはcallee mapにdict paramsがあるfunctionへargumentを追加するため、caller自身がgenericでないcaseとgenericなcaseを分けます。

argument不足とunknown typeの2つのfailure inputでは、有効なtagへfallbackせず拒否されることを固定します。requirement targetとparameter bindingを対応付けられないcaseでも、辞書parameterを黙って省略せず、未解決obligationとしてcompile errorにします。再帰callでは、callerが受け取った辞書をそのままforwardすることも構造としてassertします。

## D.8 handler completeness matrix

effect operations `{get, put}`に対し、完全、get欠落、unknown delete追加、unknown+missing、effect名未知、duplicate get、returnのみ、空entriesの各caseを作ります。violation kindと件数を表にまとめます。HashSetに由来するmissingの順序に依存せず、集合として比較します。

parser syntax gateの無効・有効で分けます。gateが無効なcaseでは、handlerのsemantic diagnosticsまで到達するか、early rejectionになるかを記録します。

## D.9 resume scopeと型

operation entry内のcorrect typeとwrong type、return entry内、handler外の各caseを用意します。wrong typeでは、専用のresume mismatchか一般のmismatchか、またexpected/actualがsubstitution後かを確認します。return entry内では、型が合っていてもcontext violationが出ることをassertします。

## D.10 capability short circuit

1つのstandard performについて、(runtime不足, IDなし)、(runtime十分, IDなし)、(runtime十分, IDあり)の3つのconfigurationを順に実行します。1件目はstage mismatch、2件目はresidual leak、3件目はpassを期待します。user-defined effectでは、3つの設定すべてでこのpass由来のviolationが出ないことを確認します。

<!-- walkthrough -->
### Walkthrough 49: 二段階修正をtest transcriptに残す

最初のfailure output、stageだけ直した二回目、IDも足した三回目を保存します。これはdiagnostic短絡を読者が体験できる最小traceです。単一のfinal successだけでは、二つのgateがあることを証明できません。

## D.11 projectionのround-tripではなく同値性をtestする

JSON projectionは元の`StageRequirement`へdeserializeして戻すAPIではありません。testすべきはnested/flat/auditの値の同値性です。capability ID、required label、actual label、mismatchのexpected/actualを各surfaceから取り出して比較します。

既存のextensionsに別のkeyがある状態でapplyし、それらが失われないことも確認します。`effects`が非objectである異常入力は、helper contractに応じて明示的にtestします。

## D.12 audit traceの情報開示を確認する

registry file path、provider、manifest path、target tripleがJSON/human/LSPのどこへ出るかを実出力で見ます。機密pathをredactする要件があるなら、projection helperではなくrenderer/sinkごとにpolicyを置くか検討します。

test fixtureには実際のuser home pathを含めず、placeholderまたはtemporary pathを使います。これにより、snapshotのportable性も保ちます。

# 付録E　一件のtrait callを変数単位で追跡する

> 現行契約注記（RTCH）: この付録の旧版はtrait短名とtarget labelを中心に説明していました。以下では読み順を残しつつ、identityを`TraitIdentity` / `TraitObligationKey` / `ImplIdentity`へ、where要求を`Scheme`のstructured obligationへ読み替えます。候補一件時の直接化、unknownの先頭候補化、trait名単位の辞書共有は現行契約では行いません。

## E.1 入力を固定する

抽象関数`render_twice<T>(x: T) where T: Render`が、bodyでqualified call `Render::render(x)`を二回使うとします。moduleには`Render for Int`と`Render for Str`があり、両methodはStrを返します。caller AはInt、caller BはStrを渡します。この例は、同じfunction bodyが一度だけtyped化され、call siteごとに異なるtagを受け取る必要があることを示します。

最初に宣言から得る値を固定します。trait nameはRender、method nameはrenderです。target normalizer後のkeyはi64とStrです。impl IDsはsort後の順序を実測します。ここでは説明のため`[Render::Str, Render::i64]`と仮定しますが、実testでは文字列sort結果を正本にします。generated function namesも実helperのformatを使います。

## E.2 index buildの台帳

存在indexには`(Render, Str)`と`(Render, i64)`が入り、それぞれimpl ID vectorを持ちます。method indexのouter keyは`(Render, render)`、inner keyはStr/i64、値は`TraitMethodImpl` vectorです。各recordにはfunction nameとwhere requirementsがあります。requirementsが空でも空vectorとして存在します。

この段階では、2つのcall siteの情報はありません。indexはmodule declaration集合の事実です。caller順やfunction bodyの出現順で候補を削りません。

## E.3 function where context

function inference前にwhere predicatesからtrait name集合を作ります。集合にはRenderが入ります。requirementのtarget型Tはfresh variableまたはannotationから作られたType::Varです。`collect_dict_params`はRenderを初見として処理し、existence indexからRenderに属する全impl IDsを集めます。

候補が二件なのでDictParamを作ります。target typeへ現在のsubstitutionを適用してもTは未確定で、そのlabel文字列が`target_ty`へ入ります。function parameter binding `x`の型とrequirement target型が一致すればparam_index=0になります。nameは`__dict__Render`です。

<!-- walkthrough -->
### Walkthrough 50: parameter matchingが失敗する変種

where predicateが`List<T>: Render`で、function parameter型が`T`しかないならexact type equalityでparameter位置を見つけられません。このrequirementは`continue`され、辞書parameterは作られません。compound targetからどのargumentを使うかを推論する機能は別設計が要ります。

## E.4 第一のbody call

call branchはargumentsを推論し、xをenvironmentからTとして得ます。solver substitution後もType::Varなのでtarget labelはNoneです。qualified callのownerの最後のsegmentはRenderです。where trait namesにRenderがあるため、abstract resolutionへ進みます。

single resolverはmethod indexの全target vectorを数え、一件目をtemporary candidateへ置いた後、二件目を見てNoneを返します。driverは`dict_dispatch_call=true`にします。`dict_dispatch_return`が空ならenvironmentからimplementation function signatureを調べ、最初のArrow result Strを得ます。

具体的なcalleeへdesugarしないため、resolved_implはNone、qualified callのimpl_idもNoneのままです。通常のsignature unifyをskipするflagと辞書return型により、typed call resultはStrになります。ここで「impl未解決」と「call結果型未解決」は別です。

## E.5 第二のbody call

同じbody内の二回目も同じ処理を通ります。DictParamはfunction単位で一件ですが、typed call nodeは二件あります。rewriteは各nodeを独立にmatchへ変えます。runtime tag parameterは同じidentifierを読むため、一つのcaller tagで2つのcallが同じimplを選びます。

もし2つのcallが異なるtarget requirementを持つなら、trait名単位の1つの辞書では足りません。本例は同じxをreceiverにするため、現設計と整合します。

## E.6 typed finalization

型推論draftに残るTやreturn型にfinal substitutionを適用します。generic functionのquantified Tは、具体的なIntやStrには固定しません。DictParam.target_tyにも適切なsubstitutionが適用される生成地点を確認します。typed functionは通常のparamsと隠しdict paramsを別々のfieldで持ちます。source parameter list自体にInt parameterを直接挿入するわけではありません。

reportのscheme/constraintsには、T:Renderに対応する情報が文字列またはconstraint recordとして残り得ます。DictParamは実行時の選択、scheme constraintは型契約であり、同じ要求に対する異なるprojectionです。

## E.7 first rewrite

`apply_dict_passing`はtyped functionsからdict function mapを作ります。render_twiceがmapに入ります。function自身にdict paramsがあるので、そのbodyを`rewrite_expr_for_dict_dispatch`へ渡します。recursive visitorはblockやcall引数を辿り、二つのqualified callへ到達します。

各callでstructured Render obligationからdict paramを得ます。carrier identifierを作り、完全なimpl identitiesを列挙してtag literal patternとgenerated calleeを対応付けます。全candidateをvalid armに置き、wildcardは有効なcalleeを持たないreject armにします。元のcallのspanとresult type Strは、生成されたmatchへ引き継がれます。

rewrite後、QualifiedCall impl_id Noneというmarkerはその位置から消え、通常のgenerated function callsを含むmatchになります。provenanceが必要ならrewrite前のsnapshotを保存します。

## E.8 second rewrite inside function

続いて同じbodyへ`rewrite_expr_add_dict_args`を適用します。生成されたimpl functionがdict function mapに含まれなければ、追加のargumentはありません。body内に別のgeneric dictionary function callがあれば、そのcallee名を認識してhidden tagを足します。

二段を逆順にすると、元abstract trait callのcalleeは通常function mapにないためhidden arg追加とmatch化の関係が変わり得ます。call順はsemantic phaseです。

## E.9 caller Aのrewrite

caller Aのbodyもsecond rewriteで巡回されます。callee identifierはrender_twiceであり、mapに存在します。DictParamのparam_index 0からsource argumentを取り、そのtyped typeであるIntをnormalizerへ通してi64にします。impl IDのtarget segmentを同じnormalizerへ通し、一致したindexをtagにします。

元のargs `[42]`へtag literalを追加します。通常のparameterとdict parameterが別々のfieldであっても、call expressionのargsは実行時のcalling conventionに合わせて拡張されます。lowererはfunction signatureとcall argsで同じ順序を使う必要があります。

## E.10 caller Bのrewrite

Str argumentも同様に別のindexを得ます。両callerは同じrender_twice bodyを共有しますが、hidden valueが異なります。これがmonomorphizationせずに複数implを選ぶ現在のmechanismです。generated matchには両候補のcallが含まれ、runtime分岐で一方を選びます。

<!-- walkthrough -->
### Walkthrough 51: callerごとの最終形を比較する

caller A/Bのtyped callを並べ、callee、visible arg、hidden tagだけを比較します。generic callee名は同じですが、visible value/typeは異なり、tagも異なります。function bodyのmatch structureは一つです。direct dispatchならcallerまたはinlined bodyが個別のimpl calleeを持つため、形が異なります。

## E.11 error variant: duplicate Int impl

Int implを二件にするとdeclaration duplicate violationが出ます。existence/method indexには候補が残ります。concreteな`Render::render(42)`ではtarget i64のcandidatesが複数になり、ambiguous violationを作ってdesugarとMIR公開を停止します。診断には衝突した完全なimpl identitiesを残し、dedupで曖昧性を消しません。

宣言が二つでも生成されるIDが同じなら辞書候補数には反映されず、duplicate diagnosticだけが衝突を示します。index vector、dedup後のvector、diagnosticの三値を区別します。

## E.12 error variant: impl method requirement false

Int candidateが`Hash Int`を要求し、そのimplがないならrequirement_satisfiedはfalseとなり、候補から除かれます。blocked listへrequirement labelが入ります。候補がゼロならmissing diagnosticにblocked reasonを添えられます。Str candidateには影響しません。

generic T requirementは`Scheme`のobligationとしてcallerへ運び、Intへ具体化した同じsubstitutionで再帰的に解きます。missing、ambiguous、自由型変数、requirement cycleのいずれも候補を仮採用せずfail-closeにします。

## E.13 performanceを読む

by-name resolverはmethod index keys全体を走査し、method名の一致を探します。qualified resolverはouter keyで直接getできます。大規模moduleで同名methodが増えると、by-name costとcandidate diagnosticsが増えます。dictionary rewriteはimpl候補ごとにcall subtreeのargsをcloneし、function body内の各abstract callをmatchへ膨らませます。

候補数N、abstract call数Mなら、生成されるcall数は概ねN×Mになります。typed expressionが大きなargument subtreeを持つ場合、clone costもあります。optimizationを論じるなら、まず実moduleのN/M分布、typed node count、lowering後のdead code eliminationを計測します。一般論だけでvtableへ置換しません。

## E.14 associated typeとの境界

`collect_impl_specs`はassociated typesも集めますが、本巻のdictionary tagは主にtargetとmethodを扱います。associated type projectionがreturn lookupやwhere requirementsへどう反映されるかは別のsource branchを要します。本文で「traitの全機能が辞書化される」とは主張しません。

V08のtyped/MIR carrierにassociated type metadataがあるか、backendで具体化済みtypeだけを見るかを次巻で追います。

## E.15 method syntaxの境界

driverにはmethod call、receiver method、prelude receiver method、qualified trait callが同じcall branchに同居します。`x.render()`が必ずtrait resolverへ行くとは限らず、prelude mappingやfield/module path interpretationが先に働くcaseがあります。callee syntactic classifierを確認します。

testは`render(x)`、`x.render()`、`Render::render(x)`を同じ宣言集合で比較し、どのQualifiedCallKindとcallee nameになるかを観察します。

# 付録F　一件のeffect使用を変数単位で追跡する

## F.1 入力とconfiguration

標準effect `io`に属するoperationをperformするfunctionを考えます。functionには`effect {io}` annotationがあり、experimental effects syntax gateは有効です。runtime contextはAtLeast beta、capability requirementはAtLeast beta、provided runtime capabilitiesには`io@beta`があります。このcaseを成功のbaselineにし、一項目ずつ外します。

effect宣言とoperation signatureがmoduleにあること、handlerが必要なら全operationを持つことも前提にします。静的annotation、syntax feature、handler semantics、runtime policyをすべて明示します。

## F.2 early syntax gate

module inferenceの入口はeffect syntaxをscanし、experimental_effectsがfalseなら早期violationを作ります。どこまで後続推論を続けるかをreportで確認します。baselineではtrueなのでperform branchへ到達します。

このgateの名称がexperimentalでも、capability descriptorのstage experimentalとは別です。io descriptorがbetaでも、algebraic effect syntax自体がfeature flagを要する可能性があります。

## F.3 static declaration collection

effect名とoperation集合は、nested declarationsを含めて収集されます。handlerまたは`@handles`があればこのmapと照合します。perform operation自体が宣言済みかをどのpassが検証するかを検索し、handler validationと混同しません。

## F.4 expression inference

argumentを推論し、freshなresult型Rを作ります。constraintsへHasCapability(R, effect_name)を追加します。DictRef draft ID dを登録し、typed perform nodeに[d]を付けます。pure contextでなければpurity violationはありません。周囲がresultをIntとして使えば、RとIntがunifyされます。

ここでruntime configurationはまだ読まれません。同じtyped inference resultを、異なるdeployment configurationで後のpolicyが受理/拒否できる構造です。

## F.5 handler inference

handle targetがperform式を含むなら、target typed resultとdict IDsを引き継ぎます。freshなhandler return型Hを作ります。operation entry parameter scope、resume arg Q、return entry value bindingを作り、各bodyをHへunifyします。typed handler metadataがstage/capabilityを持つ場合、その生成sourceを確認します。

## F.6 AST usage collection

capability passはtyped DictRefではなくASTからperform effect usageを集めます。spanとeffect_nameがvectorへ入ります。typed inferenceがrecoveryしたかどうかにかかわらずAST nodeがあればusageを拾い得ます。一方、macro/generated typed performがASTにないなら拾わない可能性があります。

## F.7 descriptor resolution

effect_nameをnormalizeしてdescriptor ID ioを得るとともに、descriptor stage betaとprimary/auxiliary scopesも得ます。user_defined=falseなのでpolicy loopを継続します。scopeをこのspecific violation functionで直接全て照合するのか、metadata/別contractで使うのかを切り分けます。

## F.8 required stage merge

descriptor requirement AtLeast betaとcontext capability AtLeast betaをmergeすると、AtLeast betaになります。runtime context AtLeast betaのrankは1でrequired rank 1以上であり、requiredはAtLeastなのでsatisfiesはtrueです。

provided setはruntime capabilitiesからIDをcloneしてHashSetにしたもので、ioが含まれます。したがってresidual leakもありません。

<!-- walkthrough -->
### Walkthrough 52: baseline successの中間値

R、DictRef ID、descriptor ID、descriptor stage、config requirement、merged requirement、runtime actual、provided membershipを一行のledgerにします。successにはdiagnosticがないため、内部値をtestまたはtraceで観察しなければ、どのgateを通ったか分かりません。

## F.9 failure 1: annotationを外す

static usage scannerがio spanを記録し、function effectにio/io.blockingがないため`io_missing_effect`を作ります。runtime stageとprovided IDが正しくてもこのviolationは残ります。修正箇所はfunction signatureです。

## F.10 failure 2: feature flagを外す

effect syntax gate violationになります。annotationやruntime capabilityはsyntax featureを有効化しません。configuration builderの`experimental_effects(true)`が必要なtest laneと、CLI optionからbuilderへ渡るpublic laneを分けます。

## F.11 failure 3: runtime stageをstableにする

merged required betaに対しactualがstableであるため、stage mismatchになります。provided setにioがあってもmembership検査へ進みません。diagnostic mismatchのrequired labelは`at_least:beta`、actual labelはcontext.runtimeのvariantに応じて`at_least:stable`になり得ます。human messageで単にbeta/stableへ整形されるかはbuilder/rendererを確認します。

## F.12 failure 4: provided IDを外す

runtime betaはstageを満たしますが、provided set membershipがfalseのためresidual leakになります。stage mismatch metadata bridgeではなくresidual leak固有のdiagnostic pathを通るため、extensions shapeが同じとは限りません。

## F.13 failure 5: spellingを未知aliasにする

typoがuser-defined fallbackになれば、standard passをskipする可能性があります。effect declarationがないなら、handler/@handles/operation validationが別に捕捉するかを確認します。security lintとしてruntime policyだけに頼りません。

## F.14 failure 6: handler operationを欠く

capability policyが成功してもhandler missing operation violationが残ります。runtimeはoperationのsemantic completenessを補えません。missing listを直して初めてhandled effectが全operationに応答できます。

## F.15 failure 7: wrong resume type

handler validationのoperation名集合は完全でも、body inferenceでresume type mismatchになります。構造的completenessと型的correctnessは別passです。どのentry spanがdiagnosticへ入るか確認します。

## F.16 output projection

stage mismatch caseを`CapabilityMismatch`へ変換し、compact helperでextensions/audit metadataへ写します。broader `EffectAuditContext`はruntime capabilitiesとstage traceを加えます。FrontendDiagnostic builderが両payloadをどの順でapplyするか、同じkeyを上書きしないかを見ます。

V05のJSON/LSP projectionへ渡ると、spanはbyteからrangeへ変わりますが、effect metadata自体はextensionsとして維持されるべきです。human rendererが全metadataを表示しなくてもJSON contractは存在します。

<!-- walkthrough -->
### Walkthrough 53: failure matrixを原因ownerへ割り当てる

annotation不足はsource author、feature flag/stage/provided IDはbuild/deployment configuration、handler missing/resume typeはhandler implementation、taxonomy typoはnaming/API ownerが直します。同じ「effect error」でもownerが違うため、diagnostic codeとmetadataが区別を保つ価値があります。

# 付録G　設計を変更するときのarchitecture review

## G.1 辞書をfirst-class objectへ変えるなら

現実装の整数tag+matchは、候補がcompile時に列挙でき、method集合が小さいとき理解しやすいです。first-class dictionaryへ変える案では、method function pointer、associated values、supertrait dictionaryをrecordにし、generic functionへそのrecordを渡します。call bodyはmatchではなくfield callになります。

変更範囲はrewrite helperだけではありません。typed semanticsにdictionary type/value表現、function signatureにhidden parameter type、MIRにrecord construction/field call、backendにindirect call、interpreterにcallable value、wire schema version、debug metadataが要ります。trait methodのcalling conventionとlifetime/ownershipも決めます。整数tag方式のsnapshotとの互換性を維持する期間があれば、dual loweringが必要になります。

benefitは候補Nに対するcode size膨張を抑え、open-worldな実装追加へ近づけることです。costはindirect call、object layout、ABI、associated type evidenceの複雑化です。現sourceの制約を見つけたからといって即置換するのではなく、実測の候補数とruntime requirementから判断します。

## G.2 monomorphizationへ変えるなら

call siteの具体型ごとにgeneric functionを複製すれば、dictionary tagを渡さずdirect impl callにできます。しかし、recursive generic、code size、incremental cache key、cross-module instantiation、separate compilationが課題になります。型変数がruntimeまで残るRemlのcurrent MIR contractと整合するかも確認します。

dictionaryとmonomorphizationは排他的とは限りません。concrete callはmonomorphize/direct、dynamic/open boundaryはdictionaryというhybridもあります。resolverが具体targetを得たとき既にdirect desugarする設計は、その入口になり得ます。

## G.3 impl coherenceをmodule境界へ広げる

orphan/duplicate検査が一module ASTだけを見るなら、別compiled package間の重複を検出するにはmetadata indexが必要です。trait owner package、target owner package、impl identityをartifactへ公開し、link/registry phaseでcoherenceを確認します。

文字列render keyではpackage version、alias、re-exportを安定して識別しにくいです。canonical symbol IDとtype identityをcontracts crateへ置く案があります。wire compatibilityとdiagnostic source spanを両立するため、semantic IDとdisplay pathを別fieldにします。

## G.4 negative implやspecializationを加える

negative implは「このtraitをこのtargetへ実装しない」という反証を明示します。現在のrequirement三値にnegative evidenceを加えるなら、existence indexのboolだけでは足りません。positive/negative/conflict/unknownの状態を持ち、candidate blocked reasonへ反映します。

specializationは複数候補を単なるambiguityとするのではなく、よりspecificなものへ順位付けします。target patternの包含、where requirementの強さ、tie規則が必要です。現在の先頭回復をspecialization semanticsと取り違えません。

## G.5 effect rowとnamed capabilityの接続

前巻のconstraintにはHasCapabilityがあり、function annotationにはeffect tagsがあります。将来effect rowを型として厳密に扱うなら、operation useからrow constraintを生成し、handlerがhandled effectをrowから除去し、function callでrowを合成する必要があります。

runtime capability taxonomyはそのrowをdeployment authorityへ写すbridgeになります。型rowのlabelとcapability IDを一対一に固定すると、user-defined effect、handlerで完全に消えるeffect、複数scopeを持つffi/ioを表しにくくなります。明示的なmapping layerを保ちます。

## G.6 handler semanticsをmulti-shotへする

`resume`がcontinuationを一度だけ使えるone-shotか、複数回使えるmulti-shotかは、型branchだけでは決まりません。runtime representation、captured environment ownership、resource cleanup、defer、mutable stateが関わります。typed carrierにusage multiplicityがないなら、後段はdefault semanticsを持ちます。

multi-shotを許すと、linear resourceやunique capabilityを複製できないようにするeffect/capability type systemが必要になる可能性があります。本巻のfresh resume argumentとreturn型のunifyは、そのすべてを保証しません。

## G.7 capabilityを階層集合へする

現在descriptorはprimary/auxiliary scopeを持っていますが、provided set membershipはID exactです。`io`が`io.file.read`を包含する、または細粒度IDだけを許すhierarchyを導入するなら、membershipをclosure計算へ変えます。deny rule、least privilege、wildcard、versioningを設計します。

prefix matchingをそのままauthority包含へ使うのは危険です。文字列`ioevil`まで含めないためのsegment境界、explicit parent graph、cycle検出が必要になります。taxonomy aliasとauthority hierarchyは別tableにします。

## G.8 stageをsemver風channelへする

stable/beta/experimentalは全順序ですが、featureごとに独立した成熟度を持つ場合、runtime全体のstage一つでは粗くなります。capability IDごとのstage mapを実判定へ使い、runtime globalはdefaultにする案があります。registryは既にentry stageを持っているため、素材はあります。

判定を変えるなら、diagnosticのrequired/actualがglobalかentry-specificかを明示し、traceに選択したentryを残します。`StageContext.runtime`の一値だけを扱うconsumerとのcompatibilityも考えます。

## G.9 strict configuration mode

registry file failure、unknown stage、unknown standard namespace、invalid capability syntaxをwarning/fallbackで続ける現設計に対し、CIやproduction向けのstrict modeを加えられます。strictness自体をTypecheckConfigへ入れ、structured violationにします。

ただし、developerのlocal defaultまでstrictにすると導入摩擦が増えます。mode別test、diagnostic severity、exit code、JSON schemaをV05の契約と合わせます。fallback値を使ったことはstage traceへ残し、成功時でも監査可能にします。

## G.10 diagnostic dedupと因果関係

pure violation、missing annotation、stage mismatch、residual leak、handler mismatchが同じperformから派生し得ます。すべて平坦に出すとnoiseになりますが、一つへ潰すと修正ownerを失います。primary diagnosticとrelated causesをgraphとして表す案があります。

各violationへusage identity、effect canonical ID、phaseを付け、rendererでgroup化します。typed recoveryのcascadeはroot causeと区別します。dedup keyをmessage文字列にせずstructured code+span+semantic IDにします。

## G.11 source span provenance

trait candidate diagnosticはmethod span、callee span、impl declaration span、previous duplicate spanを使い分けます。effect diagnosticはperform usage span、handler entry span、function signature spanが候補になります。primary spanは利用者が直接直す箇所、related spanは宣言根拠にします。

rewrite後のgenerated match/callは元のcall spanをcloneします。複数のgenerated nodeが同じspanを持つため、backend errorをsourceへ戻すと候補すべてが同じ位置になります。generated provenanceにimpl IDを追加するとdebugしやすくなります。

## G.12 deterministic build

HashMap/HashSetのiterationは、candidate list、missing operation list、stage metadataの順に影響し得ます。semantic successに順序が不要でも、diagnostic、snapshot、dictionary tagには決定性が必要です。tag候補はsort/dedupしていますが、すべてのlistがそうとは限りません。

determinism auditでは、同じfixtureをprocessを変えて複数回compileし、typed JSON、diagnostic JSON、MIRをbyte比較します。違いがtimestamp/path由来かsemantic order由来かを分類します。順序をfixするときはpublic output compatibilityを記録します。

## G.13 concurrency

TypecheckDriverはshared mutableなsolver、metrics、violations、dict_refsを`InferState`で渡します。trait indexはread-only参照として共有できますが、candidate resolution順とID registration順を保つ必要があります。functionを並列化するとDictRef IDとdiagnostic順が変わります。

parallel化するなら、function-local draftsとviolationsを作り、stable source orderでmergeします。globalなTypecheckConfigのOnceCellとenvironment-variable registry testについても、thread safetyを考えます。performance向上の前にdeterministic merge contractを定めます。

## G.14 incremental compilation

trait implの追加は、そのtrait/methodを使うgeneric functionのdictionary candidate集合とtag順を変えます。直接依存するcallだけでなく、hidden argument producerすべてをinvalidateする必要があります。cache keyにtrait impl index fingerprintを含めます。

capability taxonomyやstage policyの変更は、source ASTが同じでもdiagnostic結果を変えます。TypecheckConfig、registry content hash、target triple、policy table versionをcache keyへ含めます。file pathだけではcontent changeを検出できません。

## G.15 plugin/extensibility boundary

pluginがtrait implやcapability descriptorを追加できるなら、登録時期がindex buildより前でなければなりません。動的plugin load後に候補集合が変わるとdictionary tag ABIが不安定になります。plugin identityとversionをimpl IDへ含めるか検討します。

capability provider metadataは監査projectionに現れますが、providerを信頼する仕組みとは別です。plugin manifest validation、signature、sandbox authorityはruntime/plugin巻で扱います。

## G.16 public API compatibility

`StageRequirement`や`RuntimeCapability`はtypeck moduleからre-exportされ、doc examplesで使われます。variant追加はexhaustive match consumerを壊します。serde representation変更はJSON consumerを壊します。constructor/helperを先に追加し、non_exhaustiveやversion fieldを検討します。

`effects::diagnostics` path、flat extension keys、audit metadata keysもpublic contractです。nested schemaへ移行してもdeprecation期間はdual writeを保ち、consumer telemetryで移行を確認します。

## G.17 threat model review

frontend policyは悪意あるruntimeを防ぐsecurity boundaryとは限りません。compile configurationを攻撃者が変更できれば、provided setやstageを偽装できます。runtimeはresource access時に独立したauthority checkを行うべきです。frontend diagnosticは早いfeedbackとartifact metadataを提供します。

一方、後段runtimeがfrontend metadataだけを信頼する構成では、usage walkerの漏れやuser-defined fallbackがsecurity問題になります。system全体のtrust chainを描き、各gateがenforcementかadvisoryかを明示します。

## G.18 migration planを書く

semantic変更は、現行のbehavior fixture、desired behavior、compatibility impact、schema version、feature flag、deprecation、rollbackを一枚にまとめます。たとえばExact merge修正は、以前experimental runtimeで通ったExact beta要求を拒否し得ます。単なるbug fixでもbuild breakになります。

本書のboundary casesをmigration testへ転用します。文章で非保証とした箇所を黙って保証へ変えず、judgmentとrelease notesを残します。

# 付録H　レビューの四つの視点

## H.1 Evidence review

Evidence reviewerは各主張をsource symbolとtestへさかのぼって照合します。target七件のanchorが一意か、引用が基準commitと一致するか、巨大driverの対象rangeを取り違えていないかを確認します。特に次の点を重点的に見ます。

1. candidate missing・ambiguous・自由型変数・cycleがfail-closeになるという主張。
2. ambiguousになった後に先頭候補へdesugarしないという主張。
3. DictParamが候補一件でも作られ、第一級境界を越えるという主張。
4. 不正tagが有効implへfallbackしないという主張。
5. user-defined descriptorがcapability passでskipされるという主張。
6. unknown stageのrankが3であり、mergeがAtLeast化するという主張。
7. stage mismatchでmembershipより先にcontinueするという主張。

主張がsourceから直接言えず推論を含む場合、「可能性」「要確認」とlabelします。general compiler theoryで隙間を埋めません。

## H.2 Reader review

Reader reviewerは、source未読の実装者が一件のcall/performを追えるかを見ます。章を読み終えてもtrait/effectの用語一覧しか残らないなら失敗です。中間値、分岐条件、失敗時の継続、変更起点が具体的かを確認します。

前巻を参照しなくても、本巻固有の辞書、handler continuation、capability、stage、carrierを本文初出で説明できているかを見ます。一方、Type/Constraintの一般説明を繰り返して本巻を水増ししていないかも見ます。

## H.3 Technical edit

technical editorは同じ語のroleを統一します。actual/requiredの向き、stageの「高い」、effect名/taxonomy/capability ID、impl candidate/dictionary evidenceを混ぜません。Rust field名はsource spellingを使い、概念語には日本語説明を併記します。

コード引用は40行以下にし、引用後に必ず入力、state変化、output、failure boundaryを説明します。図と本文で矢印の向きが逆になっていないかを確認します。

## H.4 Copy edit

copy editorは長い一文を分けますが、条件を削りません。「必ず」「すべて」「安全」の過剰表現を探し、保証範囲へ狭めます。英語symbolと日本語助詞の間隔、backtick、見出し階層、anchor uniqueness、リンクを確認します。

同じ注意を本文、付録、結論で無意味に反復していないかを見ます。反復が必要な場合は、本文は概念、付録はsource file、reviewはcheck項目という役割差を保ちます。

# 付録I　コードreviewの実践課題

## I.1 target normalizerへ型aliasを追加するpatch

review対象が`Decimal128`と`Decimal`を同じtrait targetとして扱うpatchだとします。normalizerのmatch arm追加だけを見て承認しません。impl declaration annotationがどのlabelを生成するか、receiver `Type::App`またはBuiltinがどのlabelを返すか、duplicate keyがalias間を衝突として検出するか、generated function nameがどちらを使うかを見ます。

testには、`impl Trait for Decimal`を`Decimal128` receiverから呼べる成功ケース、両aliasへimplを書いたduplicateケース、dictionary tagの一致を含めます。diagnostic displayでは、source spellingを保つかcanonical labelを出すかを決めます。

## I.2 candidate sortを変更するpatch

ambiguous diagnosticの決定性を上げるsortは実行候補の選択ではなく、候補一覧とidentity tableの安定化に使います。現行resolverはambiguousを先頭候補へdesugarしません。sort keyはtrait declaration identity、全trait arguments、target、impl identityの順を明示し、diagnosticとdictionary tableで同じ完全identityを使います。

変更前後を複数processで比較し、valid programのtag/table対応が安定すること、ambiguous programがどの順序でもMIRを公開しないことを別々にtestします。

## I.3 free-variable requirementを扱うpatch

free variableを任意candidateへ結び付けるpatchは承認しません。正常なgeneric where-bound callでは、そのrequirementを`Scheme`のstructured obligationとして保持し、callerで同じinstantiation substitutionを適用して証明します。callerでも自由変数が残る場合、またはmissing、ambiguous、cycleのいずれかに当たる場合はfail-closeにします。

reviewerは「calleeでは抽象、callerでは具体化して成功」と「callerでも未確定で拒否」を対にします。diagnostic causeでは、`free_type_variables`をmissingと区別します。

## I.4 DictParam identityを変更するpatch

現行dedup keyはtrait短名ではなく、trait declaration identity、全trait arguments、targetからなるstructured obligationです。変更時はparameter数とhidden argument順、caller rewrite、MIR function signature、backend ABI、snapshotを同時に見ます。targetがType::VarならScheme binderとの対応を保ち、alpha-renamingで別のsemantic requirementへ化けないことを確認します。

source-visible function arityは変わらなくてもcompiled calling conventionは変わります。`DictParam.schema_version`とcompiler revisionでcross-crate artifact/cache compatibilityを管理します。

## I.5 invalid dictionary tagのreject表現を変更するpatch

現行wildcardは有効impl callではなく未解決qualified callを残し、MIR validationを失敗させます。これを専用error expression、panic call、MIR trapへ置換するなら、effect/capability、diagnostic span、consumer support、wire versionを一組で確認します。

tag producerの範囲assertとexternal inputのmembership validationも別に必要です。どのtrust boundaryを守るpatchかを明確にし、未知tagでいずれのimplも呼ばれないnegative oracleを維持します。

## I.6 operation signature照合を追加するpatch

handler parameter/resume型をeffect declaration signatureへ結ぶなら、operation名からsignatureを引くindexが必要になります。現在のoperation name setをsignature mapへ拡張し、generic operation type parametersをinstantiateします。handler entry scopeへparameter型をbindし、resume argument型をoperation resultまたはcontinuation contractへ結びます。

unknown/missing operation validationとtype mismatchを別diagnosticに保ちます。recoveryではunknown operationにもfresh型を与え、body内の追加diagnosticを収集できます。

## I.7 perform resultを宣言型へ結ぶpatch

fresh result型にとどめず、operation signature return型とunifyします。effect/operation resolutionが成功した場合だけconstraintを追加し、unknown effect/operationではfresh recoveryを維持します。generic signatureはcallごとにfresh instantiateします。

`Constraint::HasCapability`の第一type fieldが現在result型である意味も再確認します。return型unifyを追加してもruntime capability解決に変えてはいけません。

## I.8 capability prefixを追加するpatch

`database.* -> data`のようなprefixを追加すると、既存user-defined effectsが突然standard policy対象になります。これは後方互換上のbreaking changeになり得ます。namespace予約を仕様化し、release noteとmigrationを用意します。

exact specialとの衝突、case/separator alias、stage default、scope、provided ID naming、diagnostic codeを一組でreviewします。prefix文字列の照合がsegment boundaryを確認する実装になっているかtestします。

## I.9 user-definedにもruntime IDを要求するpatch

skipを外すだけではdescriptor IDの粒度、stage default、registry namingが未定です。source declarationからcapability requirementを明示できるsyntax、default deny/allow、handlerでeffectが消えたときのauthority、library distributionを設計します。

既存user-defined effect programは全てconfiguration追加を要する可能性があります。feature flagで段階導入し、warningからerrorへ移行する案があります。

## I.10 Exact mergeを保存するpatch

merge resultをExactにする条件を定義します。たとえば、Exact betaとAtLeast stableはExact betaでよいのか、Exact betaとAtLeast experimentalは充足不能とするのかExact experimentalとするのか、二つのExactが異なればempty constraintを表すvariantが必要なのかを明確にします。単なるmaxでは論理積を表せません。

`StageRequirement`へ`Impossible`やrangeを追加するとpublic enum/serde consumerが変わります。まずtruth tableを仕様文書として承認し、それから実装します。

## I.11 registry parse errorをstructured diagnosticにするpatch

`load_runtime_registry`がResultを返すようにすると、StageContext::resolve、CLI config builder、typecheck entryへerror propagationが波及します。strict modeではfatal、default modeではwarning+fallbackというpolicyを上位で決めます。library consumerがstderrへの副作用なしにerrorを受け取れる利点があります。

diagnostic spanがないconfiguration errorにはfile path、JSON location、source kindをextensionへ入れます。V05のsource-less diagnostic range contractを確認します。

## I.12 audit metadata keyをrenameするpatch

`capability.expected_stage`を`capability.required_stage`へ変える場合、nested mismatchはexpected、compact getterはrequiredという既存の語彙差を整理します。いきなり削除せず両方のkeyを書き、schema versionまたはdeprecation noteを付けます。

consumer searchはrepository内のRustだけでなく、scripts、reports parser、dashboard、docs schemaも含みます。snapshotの更新だけでは互換性の証明になりません。

## I.13 effect walkerを共通visitorへするpatch

ASTの全expression rootを列挙する共通visitorを作れば、capability usage、unsafe/audit scan、handler discoveryの漏れを減らせます。しかし各analysisは、handler boundaryで内側を数えるか、nested functionを別ownerにするかなど、traversal policyが異なります。

visitorはenter/exit eventとscope ownerを提供し、analysis側がskip/descendを選べる設計がよいです。単一の無条件walkへ統合するとsemantic boundaryが失われます。

## I.14 typed rewriteをvisitor/foldへするpatch

二つのdictionary rewriteに重複したrecursive matchがあります。共通foldで子への再帰を一箇所にまとめれば、新variantの漏れを減らせます。transform順序がpre-orderかpost-orderか、nodeを複数nodeへ展開できるか、span/type/dict refsのdefault copyをどうするかを設計します。

first rewriteがcallをmatchへ展開した後、second rewriteが生成されたcallの内部を辿る必要があります。二つのtransformを一つのpassへ融合した場合に、順序依存を保てるかtestします。

# 付録J　読者が自力で解く演習

## J.1 索引を手で構築する

三つのtrait、四つのimpl、同名のmethod二つ、where requirement二つを持つ小さなmoduleを作ります。TraitImplIndexとTraitMethodImplIndexを完全に書き出し、各candidateのrequirementsをtrue/false/unknownに分類します。次にcall syntaxをqualifiedとunqualifiedに切り替え、candidate数を予測します。

答え合わせでは最終calleeだけでなくblocked reason、trait names、impl IDsの順序を見ます。

## J.2 dictionary treeを描く

三つのimpl候補を持つDictParamから生成されるmatchを描きます。どの二件が明示armで、どれがfallbackかをsource algorithmに従って決めます。call argumentが各target、unknown、missingの場合のtagを求めます。

次に候補順を変更し、producerとconsumerの片方だけが変わった場合の誤dispatchを説明します。

## J.3 handlerの型方程式を作る

target型A、handler return型H、operationごとのresume arg Q1/Q2、return value Aを置きます。各entry bodyの型B1/B2/BRとのEqual constraintsを書き、wrong resume value型がどのconstraintで失敗するかを示します。

return entry内のresumeが、型方程式だけではなくcontext flagで拒否される理由を説明します。

## J.4 stage truth tableを拡張する

custom nightlyをrank 3としてactual/required表に追加します。Exact nightlyとExact futureの結果を計算し、名前同一性を導入するならalgorithmをどう変えるか提案します。mergeによるExactの消失も例示します。

## J.5 diagnostic JSONを設計する

一件のstage mismatchからnested extensions、flat compatibility keys、audit metadataを手で作ります。ExactとAtLeastのlabelを変えます。consumerがどのfieldをcanonicalとすべきか、schema versionをどこへ置くかを論じます。

## J.6 二重gateをdebugする

「io capabilityを渡したのにcompileが失敗する」というbug reportに対し、syntax feature、annotation、descriptor spelling、merged stage、provided ID、handler completenessを確認するcommand/trace順を作ります。各stepのexpected observationを書きます。

## J.7 security boundaryを描く

source author、frontend configuration、registry file、compiled artifact、runtime provider、OS resourceをnodeにし、どこにadvisory、どこにenforcementが必要かを示します。audit metadataがtokenではない理由を説明します。

## J.8 次巻への問い

typed dictionary match、TypedEffectCall、TypedHandlerDecl、DictRefがMIRのどのnodeになるべきか仮説を立てます。wire schemaに保存すべきfieldとfrontend-only fieldを分けます。次巻では仮説を実sourceで検証します。

# 付録K　最終確認用の質問集

## K.1 traitとdictionary

- impl indexに配列が必要なのはなぜか。
- target型がType::Varのときmissingへ直行しない条件は何か。
- requirement `None`は何を意味し、candidateにどう影響するか。
- ambiguous violationとdesugared calleeはなぜ共存するか。
- DictParamが作られない一候補caseはどこでdirect化されるか。
- hidden tagのproducerとmatch consumerは何を共有するか。
- tag 0にはどの二つの意味が混在し得るか。
- DictRef IDを永続cache keyにしてはいけない理由は何か。

## K.2 effectとhandler

- effect名集合とoperation mapはどのconsumerが使うか。
- handlerのunknown effect時にmissing一覧を出さない理由は何か。
- return entryがimplemented operationに数えられない理由は何か。
- performが作るfresh型、constraint、DictRef、purity violationは何か。
- resume argument型とresume式の結果型はどう違うか。
- operation entryとreturn entryのcontext flagはどう違うか。
- typed handler metadataがauthority判定をしない理由は何か。

## K.3 capabilityとstage

- special exactをprefixより先に見る理由は何か。
- canonical taxonomyとdescriptor IDを同一視できないcaseは何か。
- user-defined fallbackは標準policyでどう扱われるか。
- unknown stageのrankはいくつで、Exact比較へどんな影響があるか。
- `satisfies`で意味を持つのはactual/requiredどちらのvariantか。
- mergeがExactを失うと何が許可され得るか。
- CLI/registry/env precedenceはrank maxとどう違うか。
- stage mismatchとprovided ID不足のどちらが先に診断されるか。

## K.4 projectionと運用

- nested、flat、audit metadataは何から生成されるか。
- primary capabilityはどの意味でprimaryか。
- stage traceは最終判定値と何が違うか。
- registry parse failureはどう回復するか。
- static annotationとruntime authorityを一つへ畳めない理由は何か。
- typed recovery outputをartifactとして公開すると何が危険か。

これらにsource symbol、入力例、中間値、非保証を含めて答えられれば、本巻の目的は達成されています。答えが機能名の列挙に戻るなら、該当walkthroughをもう一度、call siteから逆向きに読みます。

# 付録L　source coverageを自分で監査する

## L.1 capability targetの完了条件

`typeck/capability.rs`を読んだ証拠は、ID一覧を転記したことではありません。空入力、表記正規化、console special、exact、prefix、user-definedというresolve順を説明し、canonical taxonomyとの差を示し、少なくとも五つのdescriptorのstageとscopeを比較できることが条件です。RuntimeCapabilityについてはparse separator、stable default、lowercase、Display省略を含めます。

本巻ではこれを20〜23節、A.1、C.1〜C.6、D.2、F.7、I.8〜I.9へ分散させています。分散は重複ではなく、本文の概念、file tour、境界case、実験、変更reviewという用途の違いによるものです。

## L.2 stage targetの完了条件

`typeck/env.rs`のstage obligationは、default値だけでは完了しません。未知stage rank、actual/requiredのreceiver向き、Exact/AtLeast truth table、mergeのExact消失、CLI/registry/new env/legacy envのprecedence、target override、traceを説明します。registry failure recoveryも含めます。

TypeEnvのbindingやScheme環境はV06のanchorへ残し、本巻の文字数へ再計上しません。同じtarget fileの別責務をanchorで分けることがcoverage台帳の役割です。

## L.3 driver targetの完了条件

driverは行数が多いため、symbol列挙だけではL4扱いにしません。impl index buildからconcrete/abstract call resolution、DictParam/DictRef、二段rewriteまでの一つの縦断と、effect collectionからhandler inference、capability/static annotation diagnosticsまでの別の縦断が必要です。正常、missing、ambiguous、unknown requirement、stage mismatch、residual leakを含めます。

特にtrait solverのfail-close、structured identity、候補一件でも保持するdictionary ABI、recursive forwarding、stage short circuitを隠す説明は不合格です。理想化したtrait/effect systemではなくcurrent sourceを読むためです。

## L.4 typed targetの完了条件

`semantics/typed.rs`については全enum variant一覧を要求しません。本巻のobligationはDictParam、DictRef、module/function/expressionのref IDs、TypedEffectCall、TypedHandlerDecl/Entry/Metaです。それぞれのproducerをdriverで示し、carrierがresolver/authorityではないことを説明します。

全typed declaration、pattern、MIR loweringはV08へ残します。巻境界を守ることもcoverage品質です。

## L.5 diagnostic二targetの完了条件

compact targetはCapabilityMismatchからnested/flat/auditの三つのsurfaceへ同値を投影することを示します。broader audit targetはStageContextとRuntimeCapabilityからmetadata、primary、provider/manifest、stage trace、bridge signalへ広げます。この二つを「effect diagnostic」という一語で統合しません。

consumerがhuman/JSON/LSPのどこで使うかはV05の出力知識へ接続しますが、rendererの説明は本巻で繰り返しません。projectionされるsemantic fieldに集中します。

## L.6 facade targetの完了条件

`effects/mod.rs`は行数が少ないためL2でよいです。public submodule pathとconsumer contractを確認し、business logicがあると誇張しません。短いfileを省略せず、深度を正直に下げるのが完全解説のcoverageです。

## L.7 動的証拠の限界

focused testが成功しても、七つのtargetの全branchを実行したとは限りません。test名、件数、filter、実行commit、環境を記録し、何を保証しないかを書きます。環境変数/registry testはprocess-global interference、HashMap順序、platform targetを考慮します。

full frontend suiteの既存成功traceはbaselineとして有用ですが、V07原稿の個別主張を自動承認しません。focused semantic caseとsource inspectionを組み合わせます。

## L.8 読者品質の限界

90,000字を超えても、同じ結論を言い換えただけなら不合格です。本巻の追加量は、file別読順、22以上の境界case、再現実験、変数単位の二終端間trace、architecture review、patch review課題へ割り当てています。各節がsource変更またはdebugの異なる問いに答えるかをReader reviewで確認します。

逆に、簡潔にできるfacadeやgetterを長文化しません。情報密度は全節一様でなく、branchとstateが多いdriver/capability/stageへ厚く配分します。

## L.9 最後の監査手順

完成稿から七つのanchorを検索し、それぞれ一件であることを確認します。anchor周辺だけでなく、source mapのsymbolが本文または付録でproducer、state、consumerへ結ばれているかを見ます。コードfenceが閉じていること、各抜粋が40行以下であること、Mermaidがrender可能であること、walkthrough markerが具体入力を持つことを、機械と目視で確認します。

次にfocused testsを実行し、結果をEvidence reviewへ記録します。Reader reviewは別担当視点で、抽象callとperformの二つを原稿だけから再説明します。両reviewがapprovedになって初めてdraftをmanuscriptへ昇格し、coverage statusをapprovedにします。

## L.10 本巻から持ち出す最小のmental model

trait側では、宣言を二つの索引にし、具体型ならimpl、未確定where-boundなら辞書parameter、call siteではtag、bodyではmatchにします。effect側では、operation useを型制約とhandler contextにし、標準taxonomyならdescriptor stageとconfigurationをmergeし、runtime stage、provided IDの順に調べます。両方の結果はtyped carrierとdiagnostic projectionへ残ります。

このmental modelは短いですが、背後の非保証を忘れません。candidate unknown、ambiguous recovery、tag fallback、user-defined skip、unknown stage rank、Exact merge loss、stage short circuit、metadata non-authorityです。これらを含めて初めて、現行Reml frontendをsource levelで理解したと言えます。

### Static Traits v1追補: tag fallbackを除いた単一proof経路

current trait経路はcandidate ordinalやinteger tagからimplを再選択しません。canonical solverが作るproof identityとobligation slotの対応をTypedへ保存し、MIR dictionary argument、qualified call、logical witness auditへ一方向に渡します。同一traitを異なる二つのtargetへ要求するcallも二つのslotを維持します。generic/conditional impl、default method、supertrait、関連const、非GAT関連型はこの経路に統合済みで、trait object/dynamic dispatchは別ABI gateです。
