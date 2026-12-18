# V08: 型付き意味表現から共有MIRへ——所有木、lowering、wire contractを完全に読む

> **2026-09-21 current差分:** 後続の `TypedConductor` / `MirConductor*` / `reml.conductor-plan/1` の記述は廃止前baselineのloss-ledgerである。現行正本は `ExecutionGraphType` のinput/output・latent effect・Capability stage・capture、`MirModule.execution_graphs`、`reml.execution-graph/1`、`reml.execution-graph-abi/1` である。writer/readerはexact versionを要求し、旧planを現行graphへ推測変換しない。

## 1. 型検査の終点はtransport設計の始点である

Remlの型検査が成功したとき、compilerは「式の型が分かった」という一文だけを後段へ渡すのではありません。識別子、call、pattern、effect operation、handler、辞書参照、標準API ID、runtime call ID、source spanを所有する`TypedModule`を作ります。これはparser ASTに注釈を書き足した一時物ではなく、frontendのsolverやparser bufferから独立した所有木です。MIR生成器はこの木を借用して読み、別の所有物として`MirModule`を返します。

本巻の中心は、この変換を「だいたい同じ構造のコピー」と見なさないことにあります。実際には五種類の操作が混在します。第一は保持で、literalの値、式の型、span、解決済みIDなどを運びます。第二は正規化で、`Int`を`i64`へ、`Unit`を`()`へ変えます。第三は合成で、module bindingから隠しfunctionとmodule initを作ります。第四は縮約で、awaitをasync effectのperformへ、interpolated stringをtemplate付きformat callへ変えます。第五は非搬送で、typed moduleにあるactor specやschemeが現在のMIR constructorから落ちます。完全解説とは、成功経路だけでなくこの五分類をfield単位で言える状態を指します。

```mermaid
flowchart LR
  A["parser AST"] --> B["typecheck / resolution"]
  B --> C["TypedModule owned tree"]
  C --> D["MirModule::from_typed_module"]
  D --> E["driver post-processing"]
  E --> F["versioned MIR artifact"]
  F --> G["consumer compatibility check"]
```

MIRは中間表現、すなわちsource languageと実行器の間に置くデータモデルです。ただし「中間」という語は曖昧です。本実装ではfrontend内部の豊かな`MirExpr`、共有crateの完全wire型、意図的に小さいpilot projectionが共存します。三者を一つの型と誤解すると、pilot外のvariantが存在しない、あるいはfrontend内部fieldがconsumerにも必ず見える、といった誤った結論になります。本巻では層を分けて読みます。

読了後には、新しいtyped expression variantを追加するとき、`typed.rs`だけを修正して終えられない理由が分かります。再帰lowering、ID採番、serialization shape、共有contract、consumer、debug metadata、match walker、test fixtureまで波及を列挙できます。また、既存artifactを調べるとき、fieldの欠落がserde defaultなのか、constructorで運ばれなかったのか、pilot projectionが拒否したのか、schema classifierがartifact全体を拒否したのかを切り分けられます。

## 2. 読む順序と責務境界

対象は四つのsource targetです。`semantics/typed.rs`は入力となる型付き所有木を、`semantics/mir.rs`はfrontend内部MIR・lowering・debug writer・pilot projectionを、`mir/src/lib.rs`はcrateを越える共有語彙とversion規則を持ちます。`semantics/mod.rs`は二つのmoduleを公開する薄いfacadeです。行数が少ないfacadeも、public pathを固定する契約として無視できません。

<a id="semantics-module-facade"></a>

`semantics/mod.rs`の実装は次の二行に近いです。

```rust
pub mod mir;
pub mod typed;
```

この薄さは責務がないことを意味しません。consumerは`crate::semantics::typed::TypedExpr`や`crate::semantics::mir::MirModule`という安定した経路を使います。fileを分割したり名前を変えたりするとき、module宣言と全importが影響を受けます。一方、このfacadeはtypedとMIRの変換順、schema、互換性を決めません。そこまでを二行へ帰属させるのも誤りです。

```mermaid
flowchart TB
  F["semantics facade"] --> T["typed: typecheck output"]
  F --> M["mir: internal IR + lowering"]
  M --> C["contracts::mir: shared vocabulary"]
  C --> I["interpreter / backend consumers"]
```

V06とV07では、型変数がどう解かれ、trait/effect/capabilityがどう選ばれるかを扱いました。本巻はその結果を受け取ります。`DictRef`を見ても候補探索を再説明せず、どのIDがどこまで運ばれるかを問います。反対側では、interpreterが`MirExprKind::Call`をどう評価するかをまだ扱いません。ここでいう正常系は、正しいMIR artifactを作って共有schemaで受理できることまでであり、programの実行結果までではありません。

<!-- walkthrough -->
### Walkthrough 1: 最初のsource-reading

まず`TypedModule`のfieldを列挙し、次に`MirModule::from_typed_module`で同名fieldを探します。同名がなければ、隠しfunctionへの変換、driver後補完、完全な非搬送のいずれかを調べます。その後に`MirExprBuilder::lower_expr`を読み、最後にcontractsのwire型とschema classifierを見ます。この順なら、共有型のvariant一覧からfrontendの実際の生成能力を逆算して混同することがありません。

## 3. Typed semanticsは独立した所有木である

<a id="typed-semantics-owned-tree"></a>

`TypedModule`は、関数だけを持つ容器ではありません。関数、active pattern、conductor、module binding、actor specification、extern宣言、辞書参照、型schemeを所有します。ここで所有するとは、Rustのborrowがsource bufferやsolverへ残らず、各`String`、`Vec`、子nodeが構造の一部として生存することをいいます。spanはsource内容そのものではなくbyte rangeを値として保持します。

```rust
pub struct TypedModule {
    pub functions: Vec<TypedFunction>,
    pub active_patterns: Vec<TypedActivePattern>,
    pub conductors: Vec<TypedConductor>,
    pub module_bindings: Vec<TypedModuleBinding>,
    pub actor_specs: Vec<TypedActorSpec>,
    pub externs: Vec<TypedExtern>,
    pub dict_refs: Vec<DictRef>,
    pub schemes: Vec<TypedScheme>,
}
```

この並びは単なるinventoryではありません。loweringで結果が四群に分かれます。functions、active patterns、conductors、externs、dict refsはMIR側の対応fieldへ投影されます。module bindingsはmetadataに加え合成functionへ変わります。impl registryやqualified call candidateはtyped moduleのfieldを単純copyするのでなく、constructor後にdriverが埋めます。actor specsとschemesは現在の`from_typed_module`ではMIRへ運ばれません。よって「型検査が持つ全情報をMIRが持つ」という説明は成り立ちません。

| typed field | MIRでの扱い | 読み方 |
| --- | --- | --- |
| functions | lowering | bodyをID graphへ変換 |
| active_patterns | lowering | body、patterns、kindを投影 |
| conductors | 部分投影 | 後半metadataは非搬送 |
| module_bindings | metadata + function合成 | initも追加 |
| actor_specs | 非搬送 | constructorに経路なし |
| externs | ABI正規化して投影 | cはC、それ以外system |
| dict_refs | clone | module-level registry |
| schemes | 非搬送 | MIR fieldなし |

<!-- walkthrough -->
### Walkthrough 2: `TypedModule::default()`から空MIRへ

空のtyped moduleを`from_typed_module`へ渡すと、式builderは起動せず、function、active pattern、binding、extern、dict registryは空になります。schema version、producer、target contract、plugin bootstrapなどMIR固有のheaderは既定値として付きます。module name、run config、debug infoはこのconstructorだけでは決まりません。空入力でもtransport envelopeが生まれる点と、execution metadataまで自動で完成しない点を区別します。

### 3.1 関数は署名とbodyだけではない

`TypedFunction`は公開性、span、attribute、parameter、varargs、return type、明示annotation、async/unsafe flag、body、辞書参照ID、scheme ID、dictionary parameterを持ちます。ここで`dict_ref_ids`は関数が参照する解決項目の索引であり、`dict_params`は隠しparameterの構造化ABI記述です。各`DictParam`はschema version、trait module/name、全trait arguments、target、候補impl identities、parameter indexを持ちます。`scheme_id`は型scheme registryへの参照です。似た名前でも役割は異なります。

現行loweringはvisible parameterとdictionary hidden parameterを同じcall frame規約へ投影し、callerが追加したtag argumentとcallee signatureのarityを一致させます。候補が一件でもparameterを省略しないため、関数値・alias・return・closure capture・再帰でも同じABIが保たれます。scheme registryをMIRへ丸ごと運ぶのではなく、実行に必要なidentity tableとparameter順をlowering結果へ具体化します。

<!-- walkthrough -->
### Walkthrough 3: visible parameterとdictionary parameter

`show<T>(x: T)`がvisible parameter `x`と`DictParam { parameter_index: 0, ... }`を持つとします。loweringは`x`に続いてdictionary carrierを`MirParam`へ投影し、call側も同じ順でhidden tag argumentを追加します。調査ではcalleeとcallerを同時にartifactへ出し、parameter数、argument数、trait identity、全trait arguments、target、impl identity tableを構造assertします。単に整数tagだけを比較すると、別identity tableとの取り違えを見逃します。

### 3.2 `TypedExpr`の共通metadata

すべての型付き式は`span`、`kind`、文字列型label `ty`、任意の`StdApiId`、任意の`RuntimeCallId`、複数の`dict_ref_ids`を持ちます。kindごとに型fieldを重複させず、共通wrapperに置くため、loweringの`push_expr`はvariantを受け取った後で一様にmetadataを付けられます。

```rust
pub struct TypedExpr {
    pub span: Span,
    pub kind: TypedExprKind,
    pub ty: String,
    pub std_api_id: Option<StdApiId>,
    pub runtime_call_id: Option<RuntimeCallId>,
    pub dict_ref_ids: Vec<u32>,
}
```

型が`String`である点は重要です。solver内部の構造化`Type` treeをそのまま持つ層ではありません。loweringはtoken境界を見ながら`Int`や`Unit`を正準labelへ変えますが、すべてのfieldで同じhelperを呼ぶわけではありません。この非対称性は後で検討します。

```mermaid
flowchart LR
  K["TypedExprKind"] --> W["TypedExpr wrapper"]
  S["Span"] --> W
  T["type label"] --> W
  A["std/runtime IDs"] --> W
  D["dict ref IDs"] --> W
  W --> L["lower_expr"]
```

### 3.3 式familyを意味で分ける

`TypedExprKind`にはliteral、identifier、callのような葉・基本演算だけでなく、lambda/rec、block、return/propagate、binary/access/index、match/if/while、perform/resume/handle/effect block、async/await/yield/spawn/join、unsafe、inline asm、LLVM IR、unknownがあります。実装を読むときは宣言順よりlowering時の子関係で分ける方が有用です。

葉は子IDを必要としません。単項的なwrapperは一つの子を先にloweringします。callやbinaryは複数の子をsource順に処理します。blockはstatement、tail、deferという異なるownership laneを持ちます。matchとhandlerはpatternやdecl metadataも投影します。async familyとnative familyはsource kindをそのまま運ばず、別の意味表現へ縮約またはABI化します。この分類で`lower_expr`の長いmatchを読めば、追加variantで更新すべき再帰点が見えます。

### 3.4 statementとpatternは式とは別の木

statementは`Let`、`Var`、`Expr`、`Assign`、`Defer`を持ちます。MIRでは`Let`と`Var`を同じ`MirStmtKind::Let`へ畳み、`mutable` booleanで区別します。patternはwildcard、variable、literal、tuple、record、constructor、binding、or、slice、range、regex、active patternまでを所有します。pattern自身もspanを持ちますが、MIR patternの`ty`はcurrent loweringでは常に`None`です。式の`ty`が豊かでもpattern typeが自動的に入るわけではありません。

<!-- walkthrough -->
### Walkthrough 4: mutable変数の縮約

typed `Var { name, value }`を読むとbuilderはvalue式を先にloweringし、そのIDを得ます。次にMIR statementは`Let { name, value, mutable: true }`になります。typed `Let`なら同じshapeで`mutable: false`です。consumerはvariant名でなくflagを見る必要があります。新しいassignment ruleを追加するときはstatement kindだけでなく、このflagによる宣言区別を壊さないtestが要ります。

## 4. MIR moduleは一回のconstructorだけで完成しない

<a id="frontend-mir-lowering"></a>

frontendの`MirModule`はschema version、producer、target contract、module metadata、diagnostic metadata、run config、debug、plugin bootstrap、functions、active patterns、conductors、module bindings、externs、dict refs、impls、qualified calls、duplicate/unresolved registryを持ちます。この広さから、`from_typed_module`がすべてを決めると思いがちです。しかし、完成の責務は三段階に分かれます。

第一段階は`from_typed_module`で、typed treeをloweringし、MIR固有の既定headerを置きます。第二段階はtypecheck driverのpost-processingで、newtype mapを適用し、impl registry、重複・未解決項目、qualified call candidateを補います。第三段階はCLI/artifact writer側で、module名、run config、debug info、plugin bootstrap等の実行・出力文脈を設定し得ます。あるfieldが空だからといってlowering漏れとは限らず、ownership stageを確認する必要があります。

```mermaid
flowchart TB
  A["from_typed_module"] --> B["structural MIR"]
  B --> C["typecheck driver post-process"]
  C --> D["resolved MIR"]
  D --> E["artifact/output enrichment"]
  E --> F["serialized module"]
```

`envelope_header()`はmodule全体を共有型へ変換する関数ではありません。schema、producer、target、module、diagnostics metadataだけをheaderへ投影します。run config、debug、plugin bootstrapは別payloadであり、header取得だけでartifactの全contractを検査したことにはなりません。

<!-- walkthrough -->
### Walkthrough 5: constructor直後とdriver後

typed moduleにimpl情報がtypecheck側registryとして存在しても、`from_typed_module`直後の`mir.impls`は空から始まります。driverはconstructorの戻り値をmutableに受け、newtype labelを直し、impl specsとduplicate/unresolved listsを入れ、qualified call candidatesを構成します。unit testでconstructorだけを呼ぶfixtureと、CLIの最終artifactを比べたとき差が出るのはこのためです。testがどの段階を対象にするかを名前とsetupに書きます。

### 4.1 module bindingを関数へ変える

module直下のbindingは、単なるglobal value slotとしてMIRへ写されるわけではありません。各bindingに`__reml_module_binding__{name}`という合成functionを作り、value式をbodyにします。同時に`MirModuleBinding`へsource name、span、型、合成function名を記録します。全bindingをsource vector順に呼ぶ`__reml_module_init`も追加します。これによりconsumerはmodule初期化を通常のfunction call graphとして扱えます。

```mermaid
flowchart LR
  B1["let a = exprA"] --> F1["__reml_module_binding__a"]
  B2["let b = exprB"] --> F2["__reml_module_binding__b"]
  F1 --> I["__reml_module_init"]
  F2 --> I
```

順序は意味を持ちます。init builderはbinding functionsを順番にcallする式を作り、最後にUnitのblockをbodyとします。module bindingに副作用が許されるか、その実行権限を誰が検査するかは後段の話ですが、少なくともMIR上の順序はvector順で固定されます。名前prefixは内部ABIであり、変更時にはuser functionとの衝突、symbol sanitation、debug表示を検討します。

<!-- walkthrough -->
### Walkthrough 6: 二つのmodule binding

`let config = load()`と`let port = 8080`がこの順であるとします。loweringはまず二つの合成functionを作ります。`config` bodyでは`load` callの子calleeとargumentをloweringし、`port` bodyではliteralを作ります。init functionにはconfig function call、port function call、Unit blockが並びます。binding metadataからvalueを直接得るのではなく、consumerは合成functionを実行する設計です。

### 4.2 extern ABIの粗い正規化

typed externのABI文字列は、case-insensitiveに`c`なら`"C"`、それ以外は`"system"`へ投影されます。未知の文字列をそのままwireへ出すのではありません。さらに共有contractへ`TryFrom`するときは、frontend内部のABIがexactに`C`または`system`でなければ`UnsupportedVariant`になります。入力正規化と投影時fail-closedが二段あります。

<!-- walkthrough -->
### Walkthrough 7: extern ABIの境界

typed ABIが`C`、`c`、`Rust`の場合を考えます。最初の二つは内部MIRで`C`、`Rust`は`system`になります。したがってtyped spelling `Rust`がwireに保存されるわけではありません。逆に手作りfixtureで内部MIR ABIを`wasm`にすると、共有投影では拒否されます。実際のfrontend生成経路と不正fixture経路を分けてtestします。

### 4.3 active patternとconductor

active patternはkind、parameter、return型、body、spanなどをloweringし、共有contractにも対応variantがあります。conductorはstage、引数型、span等を投影しますが、typed carrierの`capability_ids`、`effective_stage`、`stage_inferred`はcurrent `lower_conductor`では運ばれません。stage annotationと解決後metadataを一つとみなしてはいけません。

<!-- walkthrough -->
### Walkthrough 8: conductorのloss ledger

typed conductorを左、MIR conductorを右に書き、fieldごとに矢印を引きます。name、stage、params、return type、spanは対応します。capability ID集合、有効stage、推論由来flagには矢印がありません。この差が意図した境界なら設計文書とtestで固定し、consumerに必要ならwire schemaとproducer/consumerを同時改訂します。単にserde default fieldを追加してもconstructorが値を入れなければ意味は届きません。

## 5. 子先行loweringと式IDの不変条件

`MirExprBuilder`はowner名、`Vec<MirExpr>`、qualified call tableを持ちます。`lower_expr`はtyped expressionを再帰的にたどり、子を先に`push_expr`し、最後に親をpushします。戻り値`MirExprId`はvector indexです。これはpostorder、すなわち子の処理後に親を記録する順序です。

```mermaid
flowchart TD
  C["call f(a, b)"] --> F["identifier f / id 0"]
  C --> A["identifier a / id 1"]
  C --> B["identifier b / id 2"]
  F --> P["call / id 3"]
  A --> P
  B --> P
```

この例でsourceのrootは最初に見えますが、MIR IDは最後になります。consumerはIDがsource preorderだと仮定してはいけません。子IDが親IDより小さい性質は現在のbuilderから得られますが、wire schema自体が一般のtopological orderを明文化しているとは限りません。producer invariantとしてtestを置くのが安全です。

`push_expr`は現在のvector lengthをIDにし、型labelを正規化し、span、std API ID、runtime call ID、dict ref IDsを共通metadataとして付けます。kindを組み立てるbranchがmetadata copyを個別に書かないので、variant追加時の取りこぼしを減らします。一方、kind内部に独自の型labelを持つfieldはbranch側で正規化する必要があり、そこに非対称が生じます。

<!-- walkthrough -->
### Walkthrough 9: `add(1, 2)`のID ledger

calleeがidentifierなら最初にID 0、第一literalがID 1、第二literalがID 2、callがID 3になります。call kindはcallee IDとargument ID列を持ち、wrapperのtypeは最終戻り型になります。spanは各typed nodeから個別にコピーされます。式を挿入するoptimizationをbuilder途中に追加すると後続IDがすべてずれるため、qualified call keyとdebug locationも一緒に更新されます。

### 5.1 qualified call keyはownerとIDの合成である

qualified callにはmodule function、type method、trait method等のkindがあります。builderはcall親をpushしてIDを得た後、`{owner}#{id}`というkeyでledgerへ登録します。type/trait methodでは第一argumentの型をreceiver typeとして正規化して記録します。free/function callではreceiverはありません。

```mermaid
flowchart LR
  O["owner = render"] --> K["render#17"]
  I["call expr id = 17"] --> K
  K --> Q["qualified call metadata"]
  Q --> R["candidate population"]
```

このkeyはsource spanだけから作られるわけではありません。owner名の変更、合成function命名、ID採番変更がkeyの安定性へ影響します。debuggerやsnapshotがkeyを外部永続IDとして扱うなら注意が必要です。current sourceではartifact内の解決ledgerとして読むのが妥当です。

<!-- walkthrough -->
### Walkthrough 10: trait method receiver

`Show::show(x)`がqualified trait methodとして残る場合、callee/argumentを先にloweringし、call IDをpushします。第一argument `x`の`ty`を`normalize_mir_type_label`へ通し、receiver typeをledgerへ置きます。argumentが空ならreceiverは得られません。candidate populationはconstructor後のdriver段階なので、builder終了直後のentryにcandidateが揃っていると仮定しません。

## 6. 基本式をloweringする

literalとidentifierは最も単純です。literalは値をMIR literalへ写し、identifierは名前を持ちます。field access、tuple access、indexはtargetを先にloweringし、field名、tuple index、index式IDを親kindへ置きます。binaryはleft、rightを順にloweringしてoperatorを保存します。if/elseとwhileもconditionとbodyを子IDにします。

ここで「構造を保存する」という表現にも注意が要ります。typed treeはBoxで子を所有しますが、MIR kindは子を直接所有せずIDで参照します。所有関係が木から関数local vectorへ移ります。IDがdanglingしない条件は、builderが同じvectorへすべての子をpushし、finish後にvectorを並べ替えないことで保たれます。

<!-- walkthrough -->
### Walkthrough 11: fieldとindexの連鎖

`users[i].name`では、identifier `users`、identifier `i`、index親、field access親の順にIDが生まれます。最外のfieldがinner expressionをBox所有するtyped shapeから、`FieldAccess { target: index_id, field: "name" }`へ変わります。sourceを逆向きに読んでIDを推測せず、builderの再帰順を追います。

### 6.1 lambdaとcapture

lambdaはparameterの名前と型、return annotation、capture、bodyを持ちます。bodyをloweringし、parameter型は正規化します。現行実装ではcaptureの`ty`をcloneする経路があり、同じnormalizerを明示的に通しません。このため、`Int`表記がparameterでは`i64`、capture metadataでは`Int`として残る可能性があります。これを必ずしも不具合と決めつけず、consumerがcapture typeをどう使うかと共有contractの期待を調べます。ただし、一貫性が保証されない点としては明記します。

<!-- walkthrough -->
### Walkthrough 12: capture型の非対称

lambda parameterとcaptureがともにtyped label `Int`を持つfixtureを作ります。lowered parameterは`i64`を期待できます。一方captureはsourceのclone経路を照合し、`Int`が残る可能性をassertします。修正するならsnapshot更新だけでなく、interpreter/backendが旧labelを受理していたか、schema versionを変えるほどの意味差かを評価します。

### 6.2 `rec`と未知式

再帰式`Rec`はbinding群とbodyをgraph化します。各binding valueをloweringしてIDを持ち、bodyを最後に置きます。`Unknown`はpanicして消すのではなく、MIRのUnknownへ残します。recovery由来のunknownが成功artifactへ到達してよい条件は別のvalidationが所有しますが、lowerer自体はvariantを持つことで全入力に対する構造変換を継続できます。

### 現行補足――RPPETH追補: std alias callをcanonical identityへ閉じる {#rppeth-v08-stdlib-resolution}

typecheckerはimport済み`std.*` namespace aliasをrootに持つ純粋な修飾callをcanonical pathへ展開します。登録valueがなければ、型注釈がconstructorらしい名前を与えていても未解決として拒否します。Streamingの`Feeder`と`StreamingConfig`がnegative regressionを固定します。

単純record lambdaとnamed function callbackはMIR化できます。返却型がmethod chainから後で判明する複雑な無注釈lambda bodyは`unknown`が残り得るため、V12-E004はnamed `make_service`を正準形にします。expected-signature再推論なしに任意lambda対応へ一般化しません。

## 7. interpolation、block、制御移送

interpolated stringはsource segment列をそのまま運びません。literal segment中の`{`を`{{`、`}`を`}}`へescapeし、expression segmentごとに`{}`をtemplateへ追加します。expressionはargumentとしてloweringします。結果は`FormatCall { template, placeholders, args }`になります。template languageのbraceとReml source literalのbraceを区別するための変換です。

```mermaid
flowchart LR
  S["text + expr segments"] --> E["escape literal braces"]
  E --> T["template with {} slots"]
  S --> A["lower expression segments"]
  T --> F["FormatCall"]
  A --> F
```

<!-- walkthrough -->
### Walkthrough 13: braceを含むinterpolation

literal `set {`、expression `x`、literal `}`の三segmentを考えます。template側はliteral braceを二重化し、expression位置にplaceholderを置きます。argument vectorには`x`のMIR IDが一つ入ります。単純な文字列連結へ落とすのではないため、consumerのformat runtimeはtemplateとargsの個数関係を検査できます。placeholder metadataが別fieldにある場合、その値がtemplate中のslotと一致することを確認するtestも必要です。

### 7.1 blockの三つのlane

typed blockは通常statement列、任意tail式、defer式列を持ちます。loweringはそれぞれをID化し、MIR blockへ`statements`、`tail`、`defers`を置きます。さらに`defer_lifo`にはdefersを逆順にしたID列を持たせます。LIFOはlast in, first out、すなわち後から登録したcleanupを先に行う規則です。

```mermaid
flowchart TB
  B["Typed Block"] --> S["statements in source order"]
  B --> T["optional tail"]
  B --> D["defers in registration order"]
  D --> L["defer_lifo = reverse(defers)"]
```

二つの列を持つ理由は、source/debug表示と実行順を同時に表すためと読めます。consumerが`defers`だけを逆走するのか、`defer_lifo`を正本にするのかはconsumer実装を確認すべきで、本巻ではproducerが両方を生成することまでを保証します。

<!-- walkthrough -->
### Walkthrough 14: defer二件

`defer close(a)`、`defer unlock(b)`の順で登録されたblockでは、各callの子をloweringした後、`defers=[close_id, unlock_id]`、`defer_lifo=[unlock_id, close_id]`になります。statement中の`Defer` variantとblock専用defers collectionの二重表現があるfixtureなら、どのparser/typecheck経路がどちらへ入れるかも追います。順序testは値だけでなくIDが有効であることを確認します。

### 7.2 return、propagate、panic

returnは任意valueを子IDにし、propagateは対象式を持ちます。callのcalleeがidentifier `panic`である場合、一般callではなくMIR Panicへ特別化され、最初のargumentだけをmessage/valueとして使います。追加argumentはPanic表現へ運ばれません。この挙動はbuiltin arity validationが前段で保証する前提かもしれませんが、lowerer単体の挙動としては「最初だけ」です。

<!-- walkthrough -->
### Walkthrough 15: `panic(a, b)`をlowerer単体へ渡す

callee、`a`、`b`は一般call branchと同様にloweringされ得ますが、親kindはPanicになり、参照するのは第一argumentです。第二argumentの式nodeがvectorに残ってもrootから参照されない可能性があります。正常なfrontendがこの入力を拒否するかはtypecheck testで別途確認します。lowererのunit testだけから「余分なargumentは診断される」と主張してはいけません。

## 8. matchはpatternと実行計画の二面を持つ

match expressionはtarget ID、armごとのpattern、guard ID、body IDを持つだけでなく、`build_match_lowering`が作る要約計画を添えます。計画にはowner、target type、arm count、pattern lowering summaryがあります。内部lowering中のownerは`<inline match>`です。別のpublic walker `build_match_lowerings`はtyped moduleを巡回し、functionなら`fn name`、active patternなら`active name`というownerへ置き換えたplanを返します。

```mermaid
flowchart LR
  M["Typed Match"] --> G["MirExprKind::Match"]
  M --> P["inline MatchLoweringPlan"]
  TM["TypedModule walker"] --> Q["named plans for reports"]
```

同じmatchに二種類のplan ownerがあり得ます。これは値が矛盾するというより、式内部payloadとmodule-level reportの文脈が異なるためです。ただしwalkerはfunctionsとactive patternsを対象にし、module bindings、actor specs、conductorsのbodyを同じように巡回しません。reportがmodule内全matchを網羅すると主張してはいけません。

<!-- walkthrough -->
### Walkthrough 16: function内matchの二つのowner

function `classify`のbodyに一つmatchを置きます。通常loweringで式kindへ入るplan ownerは`<inline match>`になります。`build_match_lowerings`を同じtyped moduleへ適用した一覧では`fn classify`になります。arm countとpattern summaryは対応しますが、target typeのnormalizationやownerの目的を照合します。report consumerはIDとの結び付けが必要ならowner文字列だけに頼りません。

### 8.1 patternの構造変換

wildcard、variable、literalは直接対応します。tuple/record/constructor/orは子patternを再帰投影します。bindingは名前とinner patternを持ちます。slice patternは要素列にRestが現れる位置を境にheadとtailへ分けます。range、regex、active patternも専用metadataを持ちます。partial active patternには失敗時`NextArm`、total active patternにはmiss targetなしを設定します。

<!-- walkthrough -->
### Walkthrough 17: slice rest

pattern `[head, ..middle, last]`を考えます。lowererはRest以前をhead vector、以後をtail vectorへ入れ、rest binding名を保存します。Rest node自体を通常要素として残しません。Restが複数ある不正patternを前段がどう拒否するかと、lowerer単体が最初と最後のどちらを採用するかは別に調べます。正常文法の不変条件をlowererへ暗黙に持ち込むならtest名に前提を書きます。

### 8.2 always-matchの要約は完全な論理判定ではない

pattern summaryはwildcardとvariableをalways-matchesとし、total active patternも常時成功として扱います。partial active patternは`miss_on_none`を持ちます。ところがOR patternは子にwildcardが含まれてもsummary上`always_matches=false`となります。これはexhaustiveness solverの完全な論理簡約ではなく、lowering/report用の保守的要約として読むべきです。

<!-- walkthrough -->
### Walkthrough 18: wildcardを含むOR

`_ | Some(x)`をsummaryへ通します。子summaryの一つはalwaysですが、OR wrapperのcurrent branchはalwaysを伝播しません。この値だけを使ってunreachable armを断定すると誤ります。変更するならparser/typecheckerのexhaustiveness責務、MIR consumerのbranch生成、report表示を分け、summaryの意味を型名やdoc commentで狭くします。

### 8.3 pattern typeの空欄

`lower_pattern`が作る`MirPattern.ty`は常に`None`です。一方、match planの`target_type`はtyped targetの文字列をcloneします。さらにこの経路では、target typeが式wrapperの型正規化helperを通りません。pattern typeを後から埋める設計へ変えるなら、どのnodeにscrutinee型、binding型、constructor payload型を置くかを決め、wire schemaとconsumerを同時に更新する必要があります。

### 現行補足――Cycle 4追補: dictionary matchのreject armを読む {#cycle4-v08-dictionary-lowering}

typed dictionary parameterはMIR loweringで整数tagとmatchへ具体化されます。ここでwire上の整数だけを見ると、0、1、2が単なる列挙に見えます。しかし各tagはsort済みimpl identity表のindexであり、その表とmatch armが同じownerから生成されることが契約です。

Cycle 4以前のwildcardは最後のimpl bodyを再利用したため、wire破損や生成bugで未知tagが来ても有効な関数callとして進んでいました。現行のwildcardは未解決qualified callを置きます。これはruntime defaultではなく、MIR validationを必ず失敗させるためのreject表現です。

したがって、dictionary loweringをreviewするときは、valid armの結果比較だけでは足りません。候補外tag、argument欠落、型不一致で、どのimplも呼ばれないことをnegative oracleにします。wire decoderが整数を受け取れることと、その整数がsemantic tableのmemberであることは別です。unknown値をdefault armで処理する設計を採るなら、そのdefaultは明示的なdomain semanticsでなければならず、実装都合の最後の候補であってはなりません。

### 現行補足――RPB4I追補: dictionary ABIはtarget identityを失わない {#rpb4i-v08-dictionary-abi}

V04改善後のTyped ASTは、qualified callとgeneric `where` callの双方で、trait名だけでなくtrait argument、target型、選択したimplを保持します。同じtraitを異なる二つの型に要求するgeneric functionでは、dictionary parameterを二つに分けます。trait名だけをkeyにすると、後から追加したtargetが先の選択を上書きするため、semantic identityからABI parameterまで同じ区別を保持する必要があります。

MIR loweringはcallerで選んだtagをcallee parameterへ渡し、calleeのmatchが対応するimpl bodyだけを呼びます。unknown tagのwildcardは有効なimplへfallbackしません。alias正規化後の同一identityとnewtypeのnominal identityも、Typed ASTとMIR tableの間でずらしません。wire値だけをsnapshotするのではなく、identity table、argument順、negative defaultを一組のcontractとしてreviewします。

## 9. effectとhandlerをloweringする

performは解決済みのeffect callを`MirEffectCall`へ変換します。operationのmanifest keyから`EffectOpId`を作り、argumentをID化し、必要なmetadataを運びます。ここでmanifest keyは、source spellingより安定した識別を目的としています。handlerはeffect tag、stage requirement label、capability、parameter、return clause、operation clause、bodyを投影します。

```mermaid
flowchart LR
  P["Typed PerformCall"] --> ID["EffectOpId from manifest key"]
  P --> A["argument IDs"]
  ID --> M["MIR Perform"]
  A --> M
  H["Typed HandlerDecl"] --> HM["MIR handler metadata"]
```

capabilityが満たされるか、handlerがoperationを実装しているかの判断は、V07で済ませています。本巻のlowererはその判断を再実行せず、carrierを後段向けのshapeへ変換します。ここでvalidationを期待していると、手作りのtyped fixtureが不正でもMIRを生成することに驚きます。層の責務を分けます。

<!-- walkthrough -->
### Walkthrough 19: performのstable ID

typed callはeffect nameとoperation manifest keyを持ちます。argumentをsource順にloweringし、`EffectOpId::from_manifest_key`でIDを作ります。同じ表示名でもmanifest keyが違えば別のoperationであり得ます。反対に、source aliasが違ってもcanonical keyが同じなら、後段は同一のoperationとして扱えます。ID生成規則を変えるなら、runtime registryとartifact compatibilityを調べます。

### 9.1 handler body末尾の重複resume

handler bodyがblockであり、最後のstatementがexpression `resume x`で、tailも同じresumeを指している場合、lowererはstatement側をpopして重複を避けます。同一IDの場合に加え、別IDでも両方がResumeでspanが同じならduplicateとみなします。これは、parser/typecheckのblock表現が同じsource expressionをstatementとtailの双方へ残すcaseを吸収するための局所的なnormalizationです。

```mermaid
flowchart TB
  B["handler block"] --> S["last statement expr"]
  B --> T["tail expr"]
  S --> D{"same ID or same-span Resume?"}
  T --> D
  D -->|yes| P["pop statement"]
  D -->|no| K["keep both"]
```

<!-- walkthrough -->
### Walkthrough 20: 同一spanの二resume

fixtureで二つのResume nodeを別々にpushし、同じspanを与えます。末尾statementとtailがそれぞれを参照するとdedupeされます。spanが異なれば残ります。したがって、spanの品質が意味のnormalizationへ影響します。V03で見たbyte span不変条件がここにつながります。generated nodeへ同じzero spanを乱用すると、本来は別のresumeを重複と誤認する危険があります。

### 9.2 effect blockとstage label

effect blockはbodyとeffect metadataを持ち、handler stage requirementは構造化policyそのものではなくlabel文字列へ投影されます。consumerが順位比較を再実行するなら共有stage contractが必要であり、単なる表示labelだけで権限判断をしてはなりません。本巻のMIR metadataはauthority tokenではありません。runtimeのcapability enforcementは後続巻の責務です。

### 現行補足――RFESH追補: effect metadataとpropagate flavorのwire契約 {#rfesh-v08-wire}

`TypedEffectDeclaration`とMIR側declarationはname/spanに加え、stage、realm、tag、provenance、capability IDを保持します。loweringで文字列prefixからrealmを再推測したり、consumerが欠落metadataへauthorityを補ったりしません。legacy artifactを読む場合もprovenanceを残し、cache keyへschema versionとmetadataを含めます。

propagate nodeのflavorはOptionまたはResultだけです。frontend errorがあるmoduleはMIRを公開しませんが、backend単独のconsumerもdefense in depthとしてunknown flavorを拒否します。walkthroughでは、explicit local declarationがTyped/MIRで同じmetadataを持つことと、破損したflavorが`backend.propagate.flavor_invalid`になることを比較します。索引はTyped/MIR effect declaration、propagate variant、shared contract projection、schema compatibility readerです。

## 10. async familyはeffectへ縮約される

typed `Async`はMIRのzero-argument Lambdaへ変換されます。bodyとcaptureは持ちますが、typed側の`is_move` flagはcurrent loweringで運ばれません。typed `Await`、`Yield`、`Spawn`、`Join`は専用のfrontend MIR variantではなく、stable manifest keyを持つPerformCallへ変わります。

| typed kind | lowering後 | manifest key |
| --- | --- | --- |
| Async | Lambda | なし |
| Await | Perform | `effect.async.await.v1` |
| Yield | Perform | `effect.generator.yield.v1` |
| Spawn | Perform | `effect.async.spawn.v1` |
| Join | Perform | `effect.async.join.v1` |

```mermaid
flowchart LR
  A["async body"] --> L["zero-arg Lambda"]
  W["await x"] --> P1["Perform async.await.v1"]
  S["spawn f"] --> P2["Perform async.spawn.v1"]
  J["join h"] --> P3["Perform async.join.v1"]
  Y["yield v"] --> P4["Perform generator.yield.v1"]
```

共有`MirWireExprKind`にはAsyncとAwaitのvariantも存在しますが、current frontend internal loweringがそれを生成するとは限りません。共有contractは複数のproducerや将来/別経路の表現能力を持ち得ます。wire enumの存在とproducerのreachable setを区別する好例です。また、Yield/Spawn/Join専用のwire variantはなく、effect化がより明確です。

<!-- walkthrough -->
### Walkthrough 21: awaitの変換

`await task`ではtaskを先にloweringし、そのIDをargumentにしたeffect callを作ります。operation IDは表示spelling `effect.async.await`とversioned manifest key `effect.async.await.v1`から構成されます。式wrapperの戻り型はawait結果型を保ちます。consumerは、sourceにawait keywordがあったかどうかではなく、effect operationとして評価する経路を持ち得ます。

<!-- walkthrough -->
### Walkthrough 22: async moveの非搬送

同じbody/captureで`async`と`async move`のtyped fixtureを作ります。current lowering結果のlambda shapeを比較し、`is_move`に対応するfieldがないことを確認します。capture ownership semanticsを後段で区別する必要があるなら、これは単なるdebug metadata追加ではなく意味契約の変更です。typed validationだけで差を消してよいか、interpreter/backend双方を監査します。

### 現行補足――RACPEH現行版追補: std.concurrency surfaceとMIR identity

<!-- book-anchor:racpeh-v08-concurrency-surface-lowering -->

frontendはFuture/task、TaskScope、stream batch accessor、channel、actorの選定されたoperationをcanonical pathのままMIRへloweringします。stream inputは対象operationへ直接到達できる有限sliceとし、未実装の`List.range`で先に停止するfixtureを意味論の証拠に使いません。AsyncErrorKindのqualified constructorは`::`形と`.`形をmanifestへ投影します。

lowering passはoperation identityを保持するだけで、engine実装を作りません。RACPEHのdrift gateはmanifest value集合とinterpreter dispatchの文字列集合を照合し、selected MIR routeが一つでも未接続なら失敗します。native/AOT/JIT/Wasmは別行のavailabilityで管理します。

## 11. native escape hatchをABIデータへ変える

unsafe blockはbodyを包む構造として残ります。inline assemblyとLLVM IRは、文字列templateだけでなくoperandの型、方向、writeback、result ABIをMIRへ投影します。lowererはtyped type labelを`NativeOperandType`へ分類します。Unit、integer、float、pointer、aggregateがtagged contractになります。

```mermaid
flowchart TB
  T["typed type label"] --> N{"native_operand_type"}
  N --> U["Unit"]
  N --> I["Integer bits/signed"]
  N --> F["Float bits"]
  N --> P["Pointer mutability/address space"]
  N --> A["Aggregate layout/pass mode"]
```

`Bool`は1-bit unsigned integer、`Char`は32-bit unsigned integerとして扱い、`iN/uN/fN`は幅をparseします。`Ptr<...>`はmutable pointer、`Ref<...>`はconst pointerとなり、address spaceは0になります。それ以外は正規化labelをlayout IDにしたindirect aggregateへfallbackします。未知の型を勝手なintegerにするのではなく、aggregateとして明示する点を読みます。

<!-- walkthrough -->
### Walkthrough 23: native operand table

`Unit`、`Bool`、`Char`、`i32`、`u64`、`f32`、`Ptr<Int>`、`Ref<Int>`、`Pair<Int,Int>`を順にhelperへ通します。期待するtag、bit幅、signed、mutability、pass modeを表にします。型aliasやnewtype mapがhelperより前に適用されるかも確認します。文字列prefixによる判定なので、空白やqualified nameの正規化が分類へ影響し得ます。

### 11.1 output writeback

native outputのwriteback modeはoperand typeから決まります。integer/floatはScalar、mutable pointerはPointer、const pointerはReference、indirect aggregateはAggregateIndirect、direct aggregateやUnitはScalarへ分類されます。このmodeは「Rustの所有権が安全」と証明するものではなく、native call後に値をどのshapeで戻すかというABI metadataです。

<!-- walkthrough -->
### Walkthrough 24: pointer mutabilityとwriteback

同じpointee型を持つ`Ptr<T>`と`Ref<T>`をそれぞれ出力operandにします。前者はmutable pointerとPointer writeback、後者はconst pointerとReference writebackになります。共有contract roundtripでtagとfieldが失われないことを確認します。実際のaliasing、lifetime、memory safetyはbackend/runtimeの実装を別に監査します。

### 11.2 LLVM IR result ABI

inline LLVM IRはexpressionの戻り型からresult ABIを、input typed labelsからoperand ABIを作ります。frontendはLLVM instructionの妥当性やtarget featureをここで証明しません。文字列IRをデータとしてtransportし、後段のLLVM integrationがparse/verifyします。MIR生成の成功を、native codeの安全性やlinkの成功と同義にはしません。

### 現行補足――RIECH現行版追補

FFI alias値とreceiver methodは正準API IDをMIRに保持し、選定した`F64 -> Result<F64,FfiError>`へ型付けします。一方、現行の`MirExternBinding`は引数・戻り値・calling conventionを運ばないため、backendは推測でloweringせず、安定診断で停止します。

## 12. type label normalizationの範囲

`normalize_mir_type_label`は英数字とunderscoreからなるtokenを走査し、token単位で正準名へ変換します。`Int`は`i64`、`Unit`は`()`になります。punctuationやgeneric delimiterは保持されるため、例えばcontainer内の`Int`もtokenとして置換できます。単純な文字列の全体一致よりも適用範囲が広いです。

```mermaid
flowchart LR
  S["source type label"] --> X["tokenize alnum/_"]
  X --> M["Int→i64, Unit→()"]
  M --> R["reassemble punctuation"]
```

しかし、このhelperは自動的に全fieldへ適用されるわけではありません。式wrapperの`ty`、parameter型、qualified receiver、native aggregate layoutなどは通る一方、lambda capture typeやmatch plan target typeにはclone経路があります。正規化をcontract invariantにしたい場合は、constructorの全field matrixを作り、shared typeのdeserialize後にも検証する必要があります。

<!-- walkthrough -->
### Walkthrough 25: nested type label

`Result<Int, Unit>`をnormalizerへ渡し、`Result<i64, ()>`になることをtoken境界で追います。`Print`内部のsubstringである`Int`はtoken全体ではないため置換されません。型名にUnicodeを許す場合は、英数字判定の実装がRustのASCII methodかUnicode methodかも確認し、言語仕様との同期を取ります。

## 13. debug writerはsource byteをMIR IDへ結ぶ

`debug_info_from_module_source`はsource path、source text、MIR moduleからdebug payloadを作ります。pathはcanonicalizeできれば正規化し、current working directory配下ならworkspace相対にします。改行後のbyte offsetを`line_starts`に記録し、spanのstart/endを1-based line/columnへ変換します。

```mermaid
flowchart LR
  P["source path"] --> C["canonical/workspace-relative path"]
  S["source bytes"] --> L["line start offsets"]
  SP["byte Span"] --> R["line/column range"]
  M["function + expr IDs"] --> D["debug locations"]
  C --> D
  L --> R
  R --> D
```

source IDは1から始まり、functionと各expressionにlocationを作ります。expression locationにはMIR IDが結び付きます。V03で説明したとおり、spanがbyte offsetであることがここで必要になります。UTF-8文字の途中をspanが指すとcolumnの意味が崩れるため、lexer/parserの境界不変条件がdebug品質へ連鎖します。

現行のwriterが主にfunctionsを走査することにも注意します。module bindingは合成functionとしてfunctionsに入れば追えますが、active patternや別のtop-level carrierを独立したdebug ownerとしてどこまで出力するかはsourceを確認します。debug schemaが存在することと、全nodeにlocationがあることは同じではありません。

<!-- walkthrough -->
### Walkthrough 26: 二行sourceのrange

`let x = 1\nlet y = x`をUTF-8 byte列として考えると、line startは0と改行直後になります。第二行の`x`のspanをrangeへ変換し、line/columnが1-basedになることを確認します。pathがworkspace外にある場合、canonicalizeに失敗する場合、symlink経由の場合もfixture化します。snapshotにabsolute user pathを残さない方針と、実際のdebug source解決可能性を両立させます。

## 14. frontend内部MIR、pilot、full wireを分ける

共有contractを理解する最大の難所は、変換経路が一つではないことです。frontend内部の`MirExpr`は豊かなenumとmetadataを持ち、module全体をserdeでartifact化できます。一方、`TryFrom<&MirExpr> for MirPilotExpr`は意図的に狭いsubsetだけを共有pilot型へ投影します。さらにcontractsの`MirWireExpr`はfull wireのvariant集合を定義します。

```mermaid
flowchart TB
  I["frontend internal MirExpr"] -->|"TryFrom, fail-closed"| P["MirPilotExpr subset"]
  I -->|"module serde shape"| J["JSON artifact"]
  J -->|"deserialize"| W["shared MirWireExpr consumer"]
  P --> T["pilot tests/envelopes"]
```

pilotはscalar literal、基本call、match、perform、handle、resume、effect block、unsafe、inline asm、LLVM IRなどを扱いますが、composite literalや非primitive type、未対応variantは`OutsidePilot`または`NonPrimitiveType`として拒否します。この拒否はfull MIRを生成できないことを意味しません。pilot用function envelopeへの投影が失敗しただけです。

<!-- walkthrough -->
### Walkthrough 27: scalar literalはpilotへ入る

内部MIRに`i64` literalを一つ持つfunctionを作ります。式の`TryFrom`はprimitive tokenを解析し、scalar literalへ投影できます。function envelopeはparameter、return type、exprs、rootなどを共有subsetへ写します。schema headerのcurrent判定とは別に、各式がsubset内である必要があります。

<!-- walkthrough -->
### Walkthrough 28: composite literalはpilot外

tupleやrecord相当のcomposite literalを同じ経路へ渡すとprojection errorになります。原稿やtestは「MIRがtupleを表せない」と書かず、「pilot scalar projectionがcomposite literalを受けない」と書きます。full internal serdeとconsumer側のfull enumを調べ、実際にそのshapeがtransportされるかは別のassertionにします。

### 14.1 per-expression dictionary IDのcontract差

frontend内部の`MirExpr`は`dict_ref_ids`を持ちます。しかし、共有`MirWireExpr`には同名のfieldがありません。共有function envelopeにはfunction-levelの`dict_ref_ids`があります。内部moduleを直接serializeすればexpression fieldがJSONに現れ得ますが、共有consumerがunknown fieldをdenyしなければ、そのまま読み飛ばす可能性があります。これは「JSONに存在する」ことと「共有typed contractで利用できる」ことの差です。

この差を解消する選択肢は三つあります。expression-level情報が不要ならproducer側から削り、function-levelへ集約します。必要ならshared wireへfieldを追加しconsumerを更新します。実験metadataならextension envelopeへ隔離します。どれを選ぶにせよ、schema versionと旧consumerの挙動を検討します。

### 14.2 tolerant fieldとfail-closed envelope

shared `MirDictRef`や`MirImplSpec`にはoptional/default fieldがあり、古いproducerや部分fixtureをある程度読めます。qualified call kindにはUnknown/defaultや`serde(other)`のforward toleranceがあります。一方、artifact全体のschema versionはexact matchを要求します。field単位の寛容さとenvelope単位の互換性は矛盾しません。既知schema内の追加・欠落fieldを吸収しても、意味が変わる未知schemaを黙って受け入れない設計です。

## 15. 共有wire contractとschema version

<a id="shared-mir-wire-contract"></a>

contracts crateはfamily `frontend-mir`、version `frontend-mir/0.2`、producer `reml-frontend`、target `reml-backend-mir` version `0.2`を正準定数として持ちます。plugin bootstrapは`reml.plugin.install-cache/1`、debugは`frontend-mir-debug/0.1`という別schemaを持ちます。一つのartifact内でもpayloadごとにversion軸があります。

```rust
pub const MIR_SCHEMA_FAMILY: &str = "frontend-mir";
pub const MIR_SCHEMA_VERSION: &str = "frontend-mir/0.2";
pub const MIR_PRODUCER_NAME: &str = "reml-frontend";
pub const MIR_TARGET_CONTRACT_NAME: &str = "reml-backend-mir";
pub const MIR_TARGET_CONTRACT_VERSION: &str = "0.2";
```

`parse_mir_schema_version`はfamilyと`major.minor`を分離します。familyの違い、slashの欠落、余分なdot、空の数字、不正な整数などを区別してerrorにします。`classify_mir_schema_version`はschema field欠落をinvalid、foreign familyやold/futureをunsupportedとして返し、current 0.2だけをcompatibleとします。minorが大きいからといって後方互換と仮定するsemver rangeではありません。

```mermaid
flowchart TB
  V["schema_version"] --> M{"missing/malformed?"}
  M -->|yes| I["invalid"]
  M -->|no| F{"family = frontend-mir?"}
  F -->|no| U["unsupported"]
  F -->|yes| E{"exactly 0.2?"}
  E -->|yes| C["compatible"]
  E -->|no| U
```

<!-- walkthrough -->
### Walkthrough 29: current schema

`frontend-mir/0.2`をparseするとfamily、major 0、minor 2になります。classifierはcurrentを返します。producer versionやtarget contractがheaderにあっても、この関数の中心判定はschema versionです。consumerがtarget contractも検証するなら別のassertionを探します。

<!-- walkthrough -->
### Walkthrough 30: missing schema

`MirEnvelopeHeader`のfieldはserde上optional/defaultでも、`compatibility()`へ進むと`None`は拒否され、codeは`mir.schema_version.invalid`になります。deserialization成功をcompatibility成功と取り違えません。loaderはparse後に必ずclassifierを呼ぶ必要があります。

<!-- walkthrough -->
### Walkthrough 31: old、future、foreign、malformed

`frontend-mir/0.1`と`frontend-mir/0.3`はunsupported、`backend-mir/0.2`もforeign familyとしてunsupported、`frontend-mir/0.2.1`はformat不正としてinvalidになります。旧版を自動upgradeするcode pathがなければ、利用者へ再compileを促します。未来版をbest effortで読むfallbackは意味のsilent corruptionを招きます。

### 15.1 full wire expression enum

共有`MirWireExprKind`はcast、format、block、return、propagate、panic、lambda、rec、match、call、binary、condition、loop、effect群、async/await、unsafe、native、access、identifier、literal、unknownを持ちます。tagged enumのfield名とvariant名はJSON contractです。Rust内部のrenameだけのつもりでも、serde renameが変わればwire破壊になります。

`MirWireExpr`はID、span、kind、type、standard/runtime IDsなどを持ちますが、frontend内部のfieldと完全に同型とは限りません。共有型を正本にするなら、producerが直接共有型を組み立てる設計もあり得ます。現行コードは内部型とserde shapeの整合と、pilotの明示projectionを併用しているため、roundtrip testが特に重要です。

### 現行補足――2026-08-24 RTDTIH実装同期

test/LSP/diagnostic builderの型付き呼出しは、operation identityと引数構造を保ったまま共有MIR wireへ投影されます。snapshotはID・actual・mode、tableはrow列とcallback、fuzzはseed・case budget・byte budget・callbackを失いません。schema/table snapshotとnegative lowering fixtureが、field欠落・型違い・未知operationが成功経路へ混入しないよう守ります。

実装基準コミット: `5f53bde5d9cb774ca762f833b98cdfb6430807cf`

### 現行補足――2026-08-23追補――StdApiId正本とlowering境界

標準操作のidentity正本は`compiler/contracts/data/stdlib_api_manifest.json`です。frontendは正準pathから`StdApiId`を作り、MIR wireへ両方を保存します。consumerはhashだけで操作を推測せず、manifestのpath/ID対を検証します。engineごとの実装availabilityはidentityとは別列であり、未実装をidentity不整合として偽装しません。

### 現行補足――2026-08-24 RTUCEH追補――Resultと文字列派生値をMIR境界で失わない {#rtuceh-v08-text-wire}

テキスト操作のloweringでは、`Result<Str, UnicodeError>`を成功時の文字列へ潰さず、Ok/Err tagとpayloadをMIRへ保存します。`replace`、`normalize`、`to_casefold`のsource-level `match`は、同じfailure carrierをinterpreterまで運びます。`graphemes`は`GraphemeSeq`、regex compileはhandleのように、単なる`List<Str>`やpattern文字列へ戻せない派生値も区別します。

typed contract projectionはcanonical path、type fingerprint、failure envelope、status、MIR availabilityをcanonical manifestから導出します。これは第二の手編集manifestではありません。producerとconsumerが同じprojectionを読み、型が一致してもengine未実装ならavailability差として報告します。

<!-- rfcpeh-current-edition-20260824 -->

### 現行補足――RNDPECH追補: network/data operation identity

frontend value registryはTCP data-plane三操作を正準pathで型付けし、`read`は`(TcpStream, Int) -> Result<Bytes, NetError>`、`write`は`(TcpStream, Bytes) -> Result<Int, NetError>`、`shutdown`は`(TcpStream, ShutdownMode) -> Result<Unit, NetError>`とします。MIR wireへ運ぶoperation IDはcanonical manifestから導出し、alias綴りをengine固有名として固定しません。

URL/JSON/Schema/Migrationは同じIDでinterpreter dispatchへ接続しています。HTTP/socketはIDを認識したうえでunsupportedとなるため、lowering成功と意味実装成功をavailability projectionで分けます。

### 現行補足――RDEPETH追補: DSL export・plugin・Conductorのwire contract {#rdepeth-v08-extension-mir}

typed semanticsはDSL export descriptorを`reml.dsl-export/1`へ、Conductorを`reml.conductor-plan/1`へlowerします。planはnode式、引数値、port型、edge、channel capacity、resource、cleanupを保持します。Plugin invokeもcanonical operation identityと実行引数を共有MIRへ残します。consumerが未対応のrouteは互換scoreや仮値を生成せず、versioned preflightでfail-closeします。

## 16. 一本の正常経路を端から端まで追う

ここまでの局所規則を、module binding、qualified call、match、async effectを含む一つのtyped moduleへ適用します。source spellingを厳密な現行Reml構文として提示するより、typed carrierの値をfixtureとして固定する方がlowering規則を分離して検証できます。

```mermaid
sequenceDiagram
  participant T as TypedModule
  participant M as from_typed_module
  participant B as MirExprBuilder
  participant D as Driver
  participant S as Serializer
  participant C as Consumer
  T->>M: owned treeをborrow
  M->>B: function/binding body
  B-->>M: expr vector + ledgers
  M-->>D: structural MirModule
  D->>D: impl/candidates/newtype補完
  D->>S: current header付きmodule
  S->>C: JSON artifact
  C->>C: exact schema compatibility
```

<!-- walkthrough -->
### Walkthrough 32: `compute` function

functionはparameter `x: Int`を持ち、bodyはqualified callの結果をpartial active patternでmatchして一方のarmでawaitするものとします。parameter型は`i64`へ正規化されます。callのcalleeとargumentが先にID化され、call親のIDから`compute#N` ledger keyが作られます。match targetはcall ID、patternsとarm bodyは別IDになります。awaitはperformへ変わり、match親が最後にpushされます。

driverはqualified entryへcandidateを補います。debug writerはfunction spanと各expression IDをsource rangeへ結びます。serializerはschema `frontend-mir/0.2`を出します。consumerはheaderをdeserializeできるだけでなくcompatibilityを実行し、currentであることを確認します。この時点でprogramを評価したとはまだ言いません。

<!-- walkthrough -->
### Walkthrough 33: module bindingとinitを同じartifactで見る

同じmoduleに`let default = 42`を置きます。typed bindingは合成functionとなり、そのliteralは別builder owner内でID 0になり得ます。IDはmodule globalでなくfunction localなので、`compute`のID 0と衝突してもownerが違います。init functionがbinding functionをcallします。qualified keyにownerを含める設計がここでも効きます。

## 17. 失敗経路と公開抑止を読む

MIR loweringの多くは`Result`を返さず、typed invariantを前提に構造を作ります。失敗は主に前段typecheck、共有subset projection、schema compatibility、後段consumerで現れます。どの層が拒否したかを記録しないと、「MIR生成に失敗した」という粗い診断になります。

### 17.1 typecheck失敗では成功artifactを出さない

既存traceの型不一致例ではparserはASTを作れるが、typecheckがdiagnosticを返し、CLIはMIR artifactを公開しません。これはlowererがinvalid typed treeを修復する設計でないことを示します。partial typed treeをdebug目的で出す機能を追加するなら、成功artifactと別schema/filenameにしてconsumerが誤って実行しないようにします。

### 17.2 pilot projection failure

composite literal、非primitive type、未対応inline asm option等はpilot projectionで拒否されます。errorにはvariant labelやtype tokenが含まれ、どのsubset境界かを特定できるべきです。callerがerrorを握りつぶしてempty functionにするのは意味を変えます。full wire経路へ切り替えるなら明示的に選びます。

### 17.3 schema failure

未来schemaを受け取ったbackend/interpreterは、JSON objectとして読めるfieldが多くても拒否します。新variantをUnknownへ落とせるfield toleranceがあっても、schema全体の意味変更を無視しません。error codeを安定させることでCLI、LSP、toolingが原因を分類できます。

<!-- walkthrough -->
### Walkthrough 34: future schema artifact

current artifactの`schema_version`だけを`frontend-mir/0.3`へ変えます。JSON parse自体は通り得るがcompatibilityはunsupportedを返します。consumerが評価やcodegenへ進まないこと、出力artifactを上書きしないこと、利用者へfound/expectedを示すことをtraceで確認します。これはsyntax errorでなくcontract version errorです。

### 17.4 非搬送は明示的なfailure ledgerにする

actor specs、schemes、conductor metadata、async move、pattern types、dictionary paramsは、必ずしもconstructorがerrorを返すわけではありません。静かに結果に現れないため、version failureより見つけにくいです。source mapと本文ではこれをloss ledgerとして明示しています。機能追加reviewでは「値がない」だけでなく「producerが値を落とす」経路を検索します。

### 現行補足――現行版追補: MIR payloadとMIR公開権限を分ける {#cycle2-v08-mir-publishability}

回復した`TypedModule`や`MirModule`がreport内に残ることは、debugや複数診断の収集に役立ちます。しかしCycle 2以降、consumerはpayloadの非emptyだけを公開根拠にできません。`TypecheckStatus::Partial`は「後段が観察できる中間成果物」と「実行・cache・artifactへ渡せる成果物」を明示的に分けます。

この区別はlowererの責務も鮮明にします。lowererは`Unknown`を構造として運び得るが、その事実から公開可否を決めません。driverがstatusとviolationを確定し、CLI publish gateが未filter errorと組み合わせます。producerが構造を保存する責務、semantic completionを判定する責務、filesystemへ公開する責務は三つの異なるownerにあります。

wire consumerを追加する場合、schema versionとID rangeだけでなくreport validityを受け取れる経路を設計する必要があります。MIR JSONだけを切り離して渡すなら、生成元がpublish gateを通ったartifactであることをmanifestやtransaction metadataで証明します。便利だからといって部分MIRを実行するfallbackは、diagnostic recoveryをprogram semanticsへ昇格させるため禁止されます。

### 現行補足――RFCPEH現行版追補: 公開操作projectionと実行可用性

<!-- book-anchor:rfcpeh-v08-public-operation-projection -->

型検査済みの呼び出しが、そのまま全実行engineで利用可能になるわけではありません。RFCPEHでは選定した13操作を`compiler/driver/routes/data/public_execution_routes.json`へ固定し、canonical operation、必要capability、fixture、runtime owner、MIR可用性を一行で照合できるようにしています。frontendの型契約、共有MIRのoperation identity、consumerのdispatch集合を別々に保ち、テストで一致を検査します。

このprojectionは全標準APIの対応表ではありません。未選定操作とLLVM経路は未監査のまま明示します。新しいoperationを公開するときは、型登録だけで完了せず、正負fixture、能力、consumer実装、報告分類を同じ変更で更新します。

<!-- racpeh-current-edition-20260825 -->

## 18. testをassertion単位で読む

contractsの`mir::tests`はcurrent/missing schema、full wire roundtrip、old/future、malformed/foreign、header/pilot、primitive fail-closed、function parameter、effect handler、extern/native、native operand、conductor/plugin/debug、active patternとpattern variantを検証します。roundtrip testはserdeのtag/fieldが戻ることを保証するが、frontendがそのvariantを実際に生成することまでは保証しません。

frontendの`semantics::mir::shared_contract_tests`はheader projection、scalar/call pilot、effect/handler、extern/native、conductor/debug shape、composite pilot rejection、eligible function envelope、active pattern/call/match、native output writebackを検証します。これは内部型と共有型の橋を直接見ます。一方`from_typed_module`の全variant、loss ledger、ID postorderをすべて網羅するとは限りません。

`native_embedding_mir` integration testはinline asm/LLVM IRの実際のfrontend経路を補います。unit fixtureが手で作ったinternal MIRだけなら、parser/typecheckからnative metadataが到達する保証は弱いです。integration testと役割を分けます。

<!-- walkthrough -->
### Walkthrough 35: schema testの保証範囲

`old_and_future_versions_are_rejected`のsetup、input文字列、期待enum/errorを読みます。assertionはclassifierのexact version policyを保証します。実file loaderが必ずclassifierを呼ぶか、CLI messageが安定か、artifact cleanupするかはこのunit testだけでは分かりません。対応traceまたはconsumer testを追加します。

<!-- walkthrough -->
### Walkthrough 36: roundtrip testの読み方

effect handler fixtureをserializeしてdeserializeし、等値比較します。これはstage/capability/operation metadataがserdeで保持されることを保証します。しかしhandler completenessやresume typeはV07のtypecheckの責務であり、roundtripは意味的なvalidityを検証しません。test名の「without losing metadata」をvalidation successと読み替えません。

### 18.1 欠けているtestを設計する

本巻で優先度が高い追加testは、全top-level fieldのloss matrix、dictionary caller/callee arity、conductor解決metadata、async move差、capture/match type normalization、module init順序、or-pattern summary、public match walkerの探索範囲、expression-level dict IDsのshared consumer挙動です。現状を不具合と断定せず、期待contractを設計者が決めるためのcharacterization testから始めます。

## 19. 変更ガイド: typed variantを追加する

新しい式`Select`を追加する例で考えます。第一に`TypedExprKind`へfieldとownershipを定義し、typecheck finalizerがすべての子をtyped化します。第二にwalker群を検索し、free variable、capture、effect scan、dictionary rewrite等がnested childを見落とさないようにします。第三に`MirExprKind`と`lower_expr`へ子先行のbranchを追加し、共通の`push_expr`を通します。

第四にwireで独立したvariantにするか、既存のcall/effectへ縮約するかを決めます。独立variantならcontracts、serde tag、interpreter、LLVM backend、debug printer、fixturesを更新し、schema version policyを判断します。縮約するならsource固有metadataが不要である根拠と、debug表示をどう保つかを書きます。第五にpilot subsetへ入れるか、明示的にOutsidePilotにするかを決めます。compileが通ることは、再帰walkerが正しいことの証明ではありません。

```mermaid
flowchart TB
  T["typed variant"] --> W["all typed walkers"]
  T --> L["MIR lowering"]
  L --> I["internal MIR kind"]
  I --> C["shared contract or explicit desugaring"]
  C --> P["pilot policy"]
  C --> X["interpreter/backend"]
  I --> D["debug/tests"]
```

<!-- walkthrough -->
### Walkthrough 37: variant追加review

`rg "TypedExprKind::" compiler/frontend/src`で全matchを列挙します。wildcard armがあるwalkerはcompile時に漏れを知らせないため、子への意味的な再帰を目視で確認します。`MirExprKind`、`MirWireExprKind`、kind label helper、pilot projection、collector、consumer matchも同様に検索します。最後にnested fixtureを作り、top-levelだけでなくlambda/block/handler内に新variantを置きます。

## 20. 変更ガイド: fieldとschemaを変更する

既存variantへfieldを足す場合、serde defaultを付ければ旧artifactを読める可能性は上がります。しかし新producerが旧consumerへ送ったときunknown fieldが無視されるだけで意味が欠落するなら、互換とは言えません。optional metadataなのか、実行意味に必要なのかを先に分類します。

schema versionを上げる場合、family、current定数、target contract version、classifier tests、全producer header、全consumer expected、trace fixture、documentationを更新します。old/new両対応migrationを実装しないならexact policyを保ち、明示的にrecompileを要求します。version文字列だけ変えてshared enumを同期しない状態を避けます。

<!-- walkthrough -->
### Walkthrough 38: `is_move`をwireへ追加する場合

typed Asyncからlambdaへ縮約する設計を維持するなら、lambda capture policyへfieldを置くか、Async wire variantを実際に生成するかを決めます。frontend内部、contracts、interpreter closure capture、LLVM closure environment、debug printerを更新します。旧artifactではdefault falseと解釈して安全か、move semanticsがmemory correctnessに関わるならversion bumpが必要かを判断します。

### 20.1 module field追加の三段階

module-level fieldは`from_typed_module`、driver post-process、artifact enrichmentのどこがownerかを決めます。constructor defaultだけを追加すると常に空のfieldになります。shared headerに入れるのかpayloadに入れるのかも区別します。plugin bootstrap/debugのように独自schemaを持つなら、そのversionとmain MIR versionの組合せtestを用意します。

## 21. 実装者のdebug手帳

MIRの障害では、まずartifactの生成段階を特定します。typed dumpがあるなら対象nodeのtype、span、IDs、dict refsを確認します。次にfunctionごとのexpr vectorをID順に表示し、rootから参照可能なgraphを辿ります。dangling ID、unreachable node、親より大きい子ID、owner/key不一致を調べます。module fieldはconstructor直後とdriver後の二点で比較します。

serialization障害では、内部Rust値、JSON、shared deserialize値の三点を保存します。fieldが内部値にないならlowering/owner問題、JSONにないならserde問題、shared値だけにないならcontract差またはdefault/unknown field問題です。schema拒否の場合は、この調査より先にcompatibility errorを分類します。

native障害ではtyped label、normalized label、operand tag、writeback、backend ABIの順に追います。effect/async障害ではtyped kind、manifest key、EffectOpId、handler metadata、runtime registryの順に進みます。V08の調査にconsumer評価を混ぜず、境界ごとのartifactを固定することが再現性を高めます。

<!-- walkthrough -->
### Walkthrough 39: unreachable MIR node

panic特別化の余分なargumentのように、builderが子をpushした後で親が一部だけ参照するとunreachable nodeが残り得ます。rootからDFSしてvisited setを作り、vector全IDとの差を取ります。unreachableが許容されるdebug residueか、consumerが全vectorを順次評価してしまう危険があるかをV09で確認します。optimizerで消すならdebug ID安定性とのtrade-offを書きます。

<!-- walkthrough -->
### Walkthrough 40: schemaは正しいが意味fieldがない

current schemaでdeserializeも成功するが、conductor capability IDsが見えないcaseを考えます。version classifierは正しく動いているため、原因はschema failureではありません。typed値、lower_conductor、JSON、shared structを順に比較し、producer lossかcontract absenceかを特定します。「current schemaだから完全」という推論を捨てます。

## 22. sourceを変更する際のreview checklist

typed側では、field ownership、default、span、type label、解決ID、全recursive walkerを確認します。MIR側では、子先行順、root、ID範囲、owner、qualified key、共通metadata、type normalization、合成function名、top-level completion stageを確認します。contract側では、serde tag/default、unknown tolerance、version、producer/target、pilot policyを確認します。

consumer側ではinterpreterとbackendの双方を検索します。片方がvariantをUnknownへ落とし、他方がpanicすることがあり得ます。debug writer、artifact printer、LSP/diagnostic extension、snapshot、fixture generatorも忘れません。testはunit roundtrip、frontend integration、consumer rejection、端から端traceの四層に分けます。

## 23. 章末の理解確認

次の問いにsourceを開かずに答えられるなら、本巻の中心経路を掴んでいます。

1. なぜtyped treeのrootがMIR expr ID 0とは限らないのか。
2. module bindingが二種類のMIR itemを生むのはなぜか。
3. `dict_ref_ids`と`dict_params`とshared function fieldはどう違うか。
4. awaitが共有Await variantでなくPerformになるcurrent経路を説明できるか。
5. `MirEnvelopeHeader`をdeserializeできてもartifactを受理してはいけないcaseは何か。
6. pilot rejectionがfull MIR rejectionでないのはなぜか。
7. type label normalizationが全fieldで同じでない例を二つ挙げられるか。
8. conductor、actor、scheme、async moveの非搬送をどこで確認するか。
9. debug rangeがUTF-8 sourceのbyte spanに依存する理由は何か。
10. schema fieldのdefault toleranceとexact version policyが両立する理由は何か。

## 24. source-reading exercise

第一の演習では、最小のtyped functionを手で作り、expr vectorを紙に書きます。nested binary、call、ifを入れ、各親より子IDが小さいこと、rootが最後であることを確かめます。次にqualified callへ変え、owner keyを予測します。

第二の演習では、module bindingを三つ作り、合成function名とinit call順を追います。bindingの一つをinterpolated string、もう一つをasync/awaitにし、縮約後のkindを図示します。第三では、partial active patternを含むmatchを作り、inline planとmodule walker planを比較します。

第四では、current artifactをJSONへ出し、schemaをmissing、old、future、foreign、malformedへ一つずつ変えます。JSON parse、shared deserialize、compatibilityのどこで失敗するかを記録します。第五では、composite literalをpilot projectionへ渡し、full module serdeとの結果差を説明します。

## 25. 本巻で確定した不変条件と非保証

確定したproducer不変条件は、式が子先行でfunction-local vectorへ入ること、IDがpush時indexであること、qualified keyがownerとIDから作られること、module bindingから合成functionとinitが作られること、blockがdefer登録順とLIFO順を持つこと、async familyの多くがeffect performへ変わること、native typed labelがtagged ABIへ分類されること、current schemaがexact 0.2であることです。

非保証は同じくらい重要です。typed module全fieldがMIRへ届くとは限りません。dictionary hidden parameterのcallee/caller arityはE010〜E012まで閉じましたが、actor specs、schemes、conductor解決metadata、async move、pattern type、capture/match type labelの一様正規化、expression-level dictionary IDのshared利用、module全match reportの網羅性は、current sourceから完全保証を主張できません。確認済みtrait carrierをfull wire能力へ一般化しません。roundtrip testは意味的なvalidationを代表しません。

## 26. V09への接続

本巻の終点には、schema互換性を検査できるMIR artifactがあります。次巻ではconsumer側へ視点を移し、interpreter loaderがheaderとpayloadをどう受け、function-local expr vectorから値を評価し、scope、call stack、resource、effect handler、debug stateをどう更新するかを追います。

ここで残した問いもV09の入口になります。unreachable expression nodeをconsumerは評価するか。module initを誰がいつ呼ぶか。performへ縮約されたawaitをregistryがどうdispatchするか。function-levelとexpression-levelのdictionary metadataをloaderがどう扱うか。debug source IDとMIR IDから停止位置をどう作るか。V08はこれらを推測で埋めず、transport境界の事実として手渡します。

一冊の結論は単純です。MIR loweringは型付き木をコピーする処理ではありません。所有構造を木からID graphへ変え、後段の実行モデルへ合わせて式を縮約し、module lifecycleを合成し、ABIとdebug情報を付け、versioned envelopeへ載せるcompiler phaseです。その価値を理解するには、運ばれた情報だけでなく、正規化された情報、後で補われる情報、そして現在は運ばれない情報を同じ精度で読む必要があります。

# 詳説編——fieldとbranchを一つずつ検証する

## A. TypedModuleを宣言種別ごとに読む

概要だけで`TypedModule`を理解したつもりになると、関数body以外の入口を見落とします。ここではtop-level carrierを、生成者、所有値、lowering先、consumerに必要な意味という四観点で読み直します。目的は構造体のfield一覧を暗記することではなく、新しい宣言を追加したとき「どの段階で消えたか」を特定できる調査手順を身につけることです。

### A.1 functionsの順序と独立builder

functionsはtyped module内でvector順に所有されます。`from_typed_module`は各関数に対して`lower_function`を呼びます。`lower_function`は新しい`MirExprBuilder`を作るため、式IDはmodule全体で単調増加しません。関数AのID 0と関数BのID 0はどちらも正しいです。参照のscopeは各`MirFunction.exprs`であり、IDだけをglobal keyとして使うtoolでは衝突が起きます。qualified ledgerがownerを含み、debug locationがfunction文脈を持つのは、このlocalityと整合します。

順序を変更するoptimizationを入れると、function vector順、module initとは無関係な通常functionのsymbol order、artifact snapshot、debug indexが変わり得ます。言語の意味上はfunction宣言順が重要でなくても、deterministic buildやreproducible artifactでは順序が観測可能です。並列loweringを導入するなら、結果を元のindexへ戻すか、明示したstable sort keyで再構成します。HashMapのiterationに任せると、同じsourceから異なるJSONが生まれ得ます。

`lower_function`はbody builderだけではありません。公開性、span、attribute、parameter、varargs、return type、annotation、async/unsafe、dictionary ref registryとの接続も投影します。field追加時には「body branchを更新したから十分」と考えず、signature projectionを独立にreviewします。特に、function annotationとeffective effect metadata、そしてsource-declared async flagとbodyのasync loweringはそれぞれ別fieldです。後段がsymbol ABIを決めるためのfieldと、diagnostic表示だけのfieldを分類します。

### A.2 active patternはfunctionに似ているが同一ではない

active patternもbodyを持ち、独立builderでexpr vectorを作ります。しかしpartial/totalというkind、入力parameter、返すpattern shape、match失敗の意味が通常functionと異なります。通常function helperを無理に再利用してkindを失うのではなく、`lower_active_pattern`が専用projectionを持つことには理由があります。

partial active patternは「値を返さないことがある」だけではありません。pattern loweringでmiss target `NextArm`へ接続されます。totalならmatch成功を前提にでき、miss targetを持ちません。この差はpattern summaryにも現れます。active pattern本体のreturn型と、patternとしてbindingされるpayload型を同じfieldだと見なさず、typed宣言とpattern use siteの双方を読みます。

module-level match collectorがactive pattern bodyを巡る一方、すべてのtop-level bodyを巡るわけではない事実も重要です。active patternが専用listに含まれるのは、report ownerを`active name`として説明するためです。将来actor handlerやconductor bodyにmatchを許し、同じreportへ含めたいならcollectorのentrypointを増やします。

### A.3 conductorsの二つのstage

conductorにはsourceに書かれたstageと、capability解決後のeffective stageが共存し得ます。`stage_inferred`は後者が明示annotationか推論結果かを区別します。loweringがstageだけを運ぶとき、consumerが見ているのはどちらかをsource定義で照合しなければなりません。名前が単に`stage`だからといって「有効stage」と決めつけません。

capability IDsはV07でtaxonomyとprovided setの照合に使われた解決結果です。MIR conductorへ運ばれなければ、consumerは同じ判断を再現できません。これが意図的にruntime外へ出さないcompile-time metadataなら問題ないです。一方runtime enforcementに必要なら、別のmodule-level registry、function effect metadata、run configなどから供給されるかを探します。単一fieldの不在を機能全体の不在へ短絡せず、代替経路を列挙します。

### A.4 module bindingのnameはsymbolではない

bindingのsource nameと合成function名は別fieldです。source nameには言語のidentifier規則、合成名にはbackend symbolやinternal namespaceの規則が作用します。`__reml_module_binding__` prefixを連結するだけなら、同じnameが異なるmoduleにある場合の衝突はmodule qualificationやartifact scopeが解決する必要があります。

binding valueの型はmetadataに残るが、実値は合成function bodyを評価して得ます。つまり`MirModuleBinding`はconstant poolではなく初期化recipeへの索引です。literal bindingでもcompile-time constant foldingされるとは限りません。native backendがglobal initializerへ変換するか、interpreterがinit functionを呼ぶかはconsumerの責務です。

module initは全binding call後にUnitを返すblockを作ります。各call resultをどう捨てるか、binding storageへ誰が書くかを理解するにはV09/V11が必要です。producer側で確定するのはcall順とfunction namingです。binding間依存、循環、failure時の途中状態を本巻だけで推測しません。

### A.5 actor_specsがないことをどう記録するか

actor specificationはtyped moduleが所有するが、current MIR moduleには対応fieldがなく、constructorにもそれを読むloopがありません。これをdocumentation上で「未実装」と呼ぶには、別routeやfeature gateも検索すべきです。少なくともこの経路に関しては非搬送です。

actor semanticsがcompile-time validationだけで完結し、lowered function群へ既にdesugarされるならspec field自体は不要かもしれません。反対にmailbox型、message handler、supervision metadataをruntimeが必要とするなら、情報欠落になります。期待設計を決める前に、typed actor specがどこで作られ、関数へ何を合成するか、interpreter/contractsにactor語彙があるかを検索します。完全解説は空白を見つけるが、設計意図をsource以上に発明しません。

### A.6 externはspellingを失いABI classを得る

externのABI正規化は入力文字列を二分類します。これによりconsumerは任意のABI spellingを処理しなくてよいが、source authorが書いた値をartifactから復元できません。diagnosticやsource mapはspanを用いて元sourceへ戻る必要があります。`Rust`、`stdcall`、未知値がすべてsystemへ畳まれるなら、前段validationが許容集合を制限しているかを確認します。

extern parameter/result型もnative operand ABIと同じとは限りません。高水準type label、calling convention enum、symbol name、link metadataの責務を分けます。C ABIというlabelだけではlayout compatibleであることを保証しません。aggregate pass mode、pointer mutability、ownership、unwind policyは後続層の契約です。

### A.7 dict_refs registryと参照整合性

module-level dict refsはtyped registryからcloneされます。式・function側のIDはこのregistryを参照します。参照IDがvector indexなのか明示IDなのか、欠番が許されるかを定義から読みます。cloneによってregistry orderが保たれるなら、V07のcandidate sort/tag規則とつながります。

整合性testでは、全function/exprのID集合がregistry内に存在すること、同じIDが同じtrait/target/implを指すこと、serialization roundtrip後も一致することを確認します。shared expressionにはID fieldがないという差があるため、internal validationとshared consumer validationを別にします。function-level IDだけで必要な情報を再構成できるなら、その集約規則をtestで固定します。

### A.8 schemesがlowering境界で終わる意味

schemeは量化型変数やconstraintを含む型検査の一般化結果です。MIRがmonomorphicまたは文字列型labelを中心に動くなら、solver-level schemeを運ばない設計は自然です。ただしgeneric codegen、reflection、debug type表示に必要なら別表現へloweringする必要があります。

scheme IDが`TypedFunction`に残っていてregistryがMIRにないなら、そのIDをMIRが運ぶか、lowering時に捨てるかをfield定義で確認します。dangling scheme IDをtransportするより、不要なら明示的に消す方が契約は明瞭です。必要ならshared `MirTypeScheme`を設計し、構造化type token、constraint、versionを定めます。文字列を一つ足すだけでは型変数binding scopeを表しきれません。

## B. TypedExprKindからMIRへの全family読解

ここでは長いmatchを、構文の類似ではなく情報変換の種類で分けます。branchごとに「子を何順でloweringするか」「kindを保持するか」「metadataを合成するか」「入力fieldを落とすか」の四問を当てます。この読み方は新variant reviewにもそのまま使えます。

### B.1 LiteralとIdentifier

literalは最も葉に近いものの、scalarとcompositeの区別がpilot境界へ波及します。内部MIRがliteral enumを保持しても、pilotはprimitive type tokenとscalar valueの整合を要求します。例えば、typeが`i64`であるにもかかわらず文字列literalを入れた手作りfixtureをどう扱うかを確認します。typecheck済み入力なら整合するという前提と、projection helperのdefensive checkは別です。

identifierは名前を保存しますが、binding解決IDを専用fieldに持たないshapeなら、scope解決はnameとfunction contextへ依存します。std API IDやruntime call IDがwrapperにあれば、source nameだけの場合より安定します。rename refactoringがidentifier spelling、qualified ledger、debug sourceへどう反映されるかを見ます。

### B.2 AsCast

castはoperandを先にID化し、target type labelを持ちます。wrapper `ty`はcast結果型でもあり、kind内のtarget labelと重複し得ます。両者が正規化されるか、一致するかをtestします。native cast、numeric cast、unsafe pointer castが同じvariantなら、意味validationは前段またはconsumerにあります。MIR shapeの存在はすべてのcastを許可する証拠ではありません。

cast chainではinnerから順にIDが付きます。optimizationが連続castを畳むと、span、debug location、overflow/trap semanticsが変わり得ます。lowering phaseが構造変換だけを担うなら、勝手なfoldを入れない理由があります。

### B.3 CallとFormatCall

一般callはcalleeとargumentsをIDで持ちます。qualified metadataはkind本体とは別ledgerにあるため、call nodeだけを切り出したconsumerは候補情報を失います。function envelopeとmodule ledgerをセットで読みます。callが`panic`へ特別化される判定はidentifier nameに基づいており、qualified `foo.panic`やshadowingされた`panic`をどう扱うかを前段解決情報と照合します。名前だけのspecial caseはbinding shadowingと衝突し得ます。

FormatCallはinterpolationだけでなく明示format syntaxから来る可能性があります。template、placeholder、argsの三つの表現が一致する不変条件を定めます。literal brace escapingはruntime format parserにsource literalを誤認させないためのcontractです。Unicode graphemeではなくRust stringのchar/byte処理のどちらでescapeしても、braceがASCII一byteなので結果は安定しますが、spanとtemplate offsetは同一ではなくなります。

### B.4 Lambda

lambdaのbodyは同じfunction-local expr vector内に置かれ、Lambda kindがbody IDを参照します。別のnested function itemへliftするのではありません。captureは名前、型、mode等のmetadataを持ちます。closure conversion、environment layout、lifetimeは後段が行います。

asyncがzero-arg lambdaに縮約されるため、source lambdaとasync lambdaを区別するmarkerが残るかを確認します。async flagがkindまたはwrapperにないなら、body内のperformやcapture metadataをもとに後段が扱う設計かもしれません。debuggerがsource async表示を必要とするならspanとsource mapへ戻ります。

return annotationはparameter/return type normalizationと一貫させます。annotationが任意で、inferred wrapper typeが必須なら、annotationの有無を後段の意味には使いません。source author intentをdiagnostic/debugで表示するmetadataとして扱う可能性があります。

### B.5 Rec

`Rec`は相互再帰bindingを一つのscopeとして表します。binding valueを順にloweringしても、実行時に順次初期化する意味とは限りません。MIR kindがbinding名とvalue ID集合をまとめることで、consumerはrecursive environmentを先に確保できます。

bindingのsource順、name重複validation、body rootを確認します。子IDが先に存在しても、そのvalueをlowering時に評価したわけではありません。graph構築順とruntime評価順を混同しないことが、MIRを読む基本です。

### B.6 Blockとstatement

block loweringではstatement kindごとの子の順序を読みます。Let/Varはinitializer、Assignはtarget/value、Exprは式、Deferはcleanupをloweringします。assignment targetがidentifier以外を許すなら、field/index targetの評価回数と順序が後段の意味に関わります。

tailはblockの値を決めます。tailがなければwrapper type Unitと整合するはずですが、lowererがvalidationするかは別です。defersがblock exitの複数経路、すなわちnormal tail、return、propagate、panic、effect resume/unwindでどう実行されるかを、consumerが所有します。producerのLIFO ledgerだけからすべてのcleanup保証を主張しません。

### B.7 Return、Propagate、Panic

Returnはlexical blockを抜けるものではなく、function control transferです。nested lambda内のreturnのownerはどこかをtyped scopeが決めます。MIRがfunction-local vectorでありlambda bodyも同じvectorにある場合、consumerはlambda boundaryを認識してreturn targetを分ける必要があります。

PropagateはResult/Option/effect等のどのprotocolかをtype/runtime IDで識別する必要があります。source `?`に相当する構文を単なるreturnへ縮約せず専用variantにするなら、consumerがfailure branchとconversionを実装します。wrapper `std_api_id`やdictionary refsが補助する可能性を調べます。

Panic special caseは一般call metadataを失います。panicがeffect/capabilityとして扱われるなら、runtime call IDがwrapperに残るかを見ます。第一argumentがない場合にNoneを許すshapeなのか、前段のarity invariantなのかをtestします。

### B.8 Binaryとaccess群

binary operatorを文字列/enumとして保つ場合、overload resolution結果がqualified ledgerやruntime IDに残るかを読みます。`+`がinteger addition、text concatenation、trait methodのどれかをconsumerが再推測してはなりません。V07のdictionary rewrite後のshapeがcallへ変わるのか、binaryのままIDを持つのかを具体artifactで固定します。

field accessにおけるrecord field、module item、method receiverの曖昧さは、typecheckが解きます。MIR kindがfield名しか持たないなら、layout offsetはbackendが型labelとdefinition registryから決めます。tuple accessはnumeric index、Indexはindex expressionを持ちます。bounds check policy、negative index、custom Index traitは後段またはdesugaringの責務です。

### B.9 Match、IfElse、While

IfElseはcondition、then、optional elseをID参照します。branch result型の一致はtyped invariantで、lowererは再単一化しません。elseがない場合はUnit型になるはずです。whileもcondition/bodyを持ち、break/continue variantがないなら別desugaringか未対応かをsource全体で検索します。

Matchはguardの評価順、arm順、partial active missを保存します。pattern summaryはcodegen decision treeそのものではありません。consumerがarm vectorをsource順に試すか、planで最適化するかを後続巻で確認します。最適化してもguard副作用とfirst-match semanticsを守ります。

### B.10 Perform、Resume、Handle、EffectBlock

perform argumentsは通常call同様source順にID化されます。effect IDがmanifest keyから安定化されても、operation signature、stage、capabilityは別metadataです。handleはbodyとhandler declarationsの関係を持ち、resumeはcontinuationへ値を返します。handler body dedupeはgraphの重複だけを直し、continuationのone-shot/multi-shot semanticsを決めません。

EffectBlockは静的annotation scopeとruntime handler scopeを同一視しません。typecheckでeffect rowを制約するblock、runtimeでoperationを捕捉するhandle、capabilityを要求するperformは別構造です。MIR variantが近接していてもauthority boundaryを保ちます。

### B.11 Async、Await、Yield、Spawn、Join

async familyをeffectへ縮約すると、scheduler固有のprimitiveをMIR coreへ増やさずに済みます。operation IDのversion suffixはruntime protocolの進化点になります。awaitのargument/result、spawnのtask/capture、joinのhandle、yieldのvalueが同じPerform shapeへ入るため、operation signature registryが型・arityを区別します。

dedicated shared Async/Await variantが残っている理由はcurrent sourceだけから断定しません。migration途中、別producer、互換fixture、将来設計かもしれません。dead variantを削除する前にrepository全体のserde fixturesとconsumer matchを検索します。

### B.12 Unsafe、InlineAsm、LlvmIr、Unknown

Unsafe wrapperは「内部の全操作が安全になった」というmarkerではありません。むしろsource authorがescape hatch scopeを明示したことを保持します。backendがunsafeの存在だけでvalidationを省略するなら危険であり、native operandとtarget featureを別に検査します。

InlineAsm optionsは共有enumへのprojectionで未対応variantを拒否し得ます。template、operand constraints、clobber、options、dialect、volatileなどのfieldごとにbackendの対応を確認します。LLVM IRも文字列を信頼して直接emitせず、parse/verifyを行う必要があります。

Unknownにはrecoveryとforward compatibilityの二つの文脈があります。typed Unknownが成功artifactへ入るならconsumerのUnknown policyが必要です。共有enumの`serde(other)` Unknownは未知tagを吸収しますが、schema exact checkを先に通すため未来schema全体を黙認する用途ではありません。

## C. ID graphを壊さないための形式的な読み方

MIR expression vectorは、各nodeが0以上length未満のIDを参照する有限有向graphです。current builderの再帰がcycleを作らず子を先にpushするなら、通常の式edgeは親から小さいIDへ向かいます。ただしRecが意味上再帰bindingを表しても、expression ID edgeそのものにback edgeを作る必要はありません。再帰はname/environmentで表現されます。

### C.1 三つの検査

第一はrange検査で、全child IDがvector範囲内かを見ます。第二はreachability検査で、rootからkindごとのchild accessorを辿り、意図しない孤立nodeを見つけます。第三はorder検査で、builder invariantを要求するfieldについてchild ID < parent IDを確認します。これら三つは観点が異なります。IDが範囲内であっても別branchのnodeを誤参照し得ますし、到達可能であっても親が先行する順序ではone-pass consumerが困ります。

kindごとのchild accessorをtest helperとして一箇所に作ると、新variant追加時にcompile exhaustivenessが働きます。しかし、production consumerが複数の独自matchを持つなら、helperだけを更新して安心しません。interpreter、debug writer、optimizer、serializer、graph visualizerを検索します。

### C.2 spanとIDは同一性が違う

同じsource spanから複数のMIR nodeが生成されることがあります。interpolationのFormatCallとargument、async keywordからのlambda、awaitからのperform、module bindingからのcall/initなどです。逆に、一つのMIR nodeが合成zero spanを持つこともあります。spanをnodeのunique keyに使ってはいけません。

handler dedupeがsame-span Resumeを特別に見るのは局所的なheuristicであり、MIR全体でspanが同一ならnodeも同一という一般則ではありません。debug UIで同じlocationに複数のIDがあれば、phase/kind/ownerを併記します。breakpointはsource locationから複数のMIR siteへ展開される可能性があります。

### C.3 ownerの設計

ownerはfunction名、active pattern名、合成binding function名などでbuilderごとに決まります。名前文字列だけではoverload、nested declaration、module qualificationで衝突し得ます。current artifactのscope内で一意かをtestします。将来stable symbol IDを導入する場合も、human-readable ownerをdebug用に残す価値があります。

ownerを変更するとqualified call keysが変わります。candidate tableが同一artifact内で同時に生成されるなら機能は保てますが、incremental cache keyやexternal reportが古いkeyを保持していればmissになります。cache schemaは別versionとして管理します。

### C.4 postorderの利点と制約

postorderならconsumerはvectorを先頭から走査し、子の解析結果をtableへ入れてから親を処理できます。型再計算、constant folding、stack-depth計算に便利です。rootは通常末尾になるため、function bodyのentryを明示的なroot fieldで持つことが重要になります。vectorの末尾が常にrootとは限らず、unreachable/generator nodeや複数のbodyを持つitemでは明示的な参照を使います。

並列loweringやhash-consingを導入するとpostorderが崩れ得ます。同一の子nodeを共有すればtreeからDAGになるため、spanやeffect評価回数の意味に注意します。純粋literalの共有とeffectful callの共有を同じ扱いにしません。ID安定性を外部contractにするか、artifact内だけのopaque indexにするかを明文化します。

### C.5 graph validatorを置く場所

frontend constructor末尾にdebug assertionを置けばproducer bugを早期発見できます。shared contracts crateにvalidatorを置けば全consumerがuntrusted artifactを検査できます。interpreter loaderに置けばresource limitやcycle検査を実行文脈と結び付けられます。三者の責務は重複してもよいですが、error codeとcostが異なります。

untrusted JSONを読むconsumerは、IDでそのままindex参照してpanicしてはいけません。schemaがcurrentであってもpayloadがmalformedな可能性はあります。range、root、type token、native operand、qualified keyをvalidationし、diagnosticを返します。exact schema compatibilityは構造validityの代わりにはなりません。

## D. module synthesisをcompiler phaseとして読む

module bindingからfunctionを作る処理は、high-level declarationをlower-level execution primitiveへ変換する典型的なdesugaringです。desugaringとは、sourceに直接は現れない構造へ意味を保ったまま変換することをいいます。単なるsyntax sugarの展開だけでなく、module lifecycleの明示化も含みます。

### D.1 naming invariant

合成名はreserved prefixを使います。lexer/parserがuser identifierとして同じprefixを許すなら、collision checkが必要です。module nameをmangleする段階、backend symbol sanitation、platform object formatのlength/character制限は後続巻で追います。MIR内のfunction nameが一意でなければ、call targetの解決が曖昧になります。

binding nameにqualified separatorやunicodeが含まれる場合、単純に連結した名前はJSONとしては保持できても、native symbolにはそのまま使えません。MIR nameをsemantic IDとして保ちbackendでmangleするか、MIR段階でcanonical symbolを別fieldにします。debug表示用のsource nameとlink symbolを分ける設計が堅実です。

### D.2 order invariant

binding vector順をsource orderとみなすには、parser/typecheckが順序を保つことを確認します。途中でBTreeMapへ入れてname順になるならinit順が変わります。副作用のないbindingだけなら観測されにくいですが、load/config/register等があれば意味の差になります。source order保持のtestはparserからMIRまでのintegrationで行います。

依存関係でtopological sortする設計へ変える場合、循環diagnostic、同順位のstable order、effectful initializer、lazy initializationを決めます。黙ってsortするのではなく言語仕様と同期します。current vector順は単純で追跡可能なbaselineです。

### D.3 init failure

第二bindingがpanicしたとき、第一bindingが初期化済みのまま残るかrollbackするかは、MIR synthesisだけでは表現されません。deferやtransaction metadataをinit bodyに合成していなければ、consumer/runtime policyに依存します。library loading時にinitが複数回呼ばれるか、idempotence guardがあるかも後段を見ます。

plugin bootstrapとmodule initを混同しません。前者はinstall cache等の別schemaを持つmetadata、後者はReml binding valueを作る合成functionです。実行順序が関連するならorchestratorが決めます。

### D.4 debug情報

合成functionのspanをbinding spanから作れば、debuggerはinitializer sourceへ戻れます。init function全体はsourceに直接対応しないためzero/synthetic spanか、module spanを使う可能性があります。同じbinding bodyの式locationが合成function ownerに属することを確認します。

coverage toolが合成init callをsource lineとして数えると、利用者に見えないbranchがcoverage不足になります。debug schemaへgenerated markerを追加する選択肢があります。追加時はoptional metadataか実行意味かを分類し、schema互換性を判断します。

### D.5 module fieldのcompletion ledger

調査用に各fieldへ`constructor`、`driver`、`output`のowner labelを付けます。functions/bindingsはconstructor、impl/candidatesはdriver、debug/run configはoutputという具合です。複数の段階が同じfieldをmutateするなら、前後のsnapshotと不変条件を残します。後段が前段の値を上書きする場合は、優先順位を明文化します。

新しいfieldを追加するpull requestではowner labelを必須にすると、defaultだけ入って永遠に空になる問題を減らせます。field commentにはproducer、consumer、default meaning、schema versionを記します。値が空集合であることと未計算であることを区別する必要があれば、Optionを使います。

## E. match loweringを意思決定表として読む

pattern matchでは、pattern dataのtransportと実行戦略のhint/planが隣接します。両者を分けると、最適化を変えてもsource semanticsを保つ境界が見えます。pattern enumは意味入力、lowering summaryは特定phaseの派生値です。

### E.1 arm order

arm vectorはsource orderを保ちます。wildcardが前にあれば後続armは到達不能になり得ますが、lowererが削除するとは限りません。typecheckがdiagnosticを出しても、recoveryのため残す可能性があります。consumerがplanを最適化するときは、first-match semanticsとguardの副作用を保ちます。

guardはpattern binding後に評価され、falseなら次のarmへ進むのが一般的ですが、current consumerで確認します。MIR armにguard IDがあるだけでは、binding scopeやcleanupは保証されません。guard式がeffectをperformする場合、再評価回数が観測されます。

### E.2 recordとconstructor

record patternはfield名、child pattern、rest許可を持ちます。field順がsource orderかcanonical orderかを確認します。layout codegenはname/definitionからoffsetを決めるため、JSONのfield vector順をlayout順とは見なしません。duplicate fieldは前段validationの責務です。

constructor patternはqualified nameとpayload patternsを持ちます。tag値をMIR段階で固定するか、consumerがtype definition registryから決めるかを見ます。string nameだけならrenameとmodule qualificationがcontractに影響します。active patternとdata constructorを同じ「constructor」と呼ばず、失敗protocolが違うことを説明します。

### E.3 bindingとOR

binding patternはinner match成功時に値をnameへbindします。ORの左右でbinding集合と型が一致するかはtypecheckerが検証します。MIR summaryがalways-matchを伝播しなくても、binding semanticsを失ってよいわけではありません。consumerは各branchのbinding slotsをmergeします。

OR childにwildcardがあるcaseはsummaryの保守性を示します。summaryをexhaustiveness判定へ流用するならlogicを強化し、property testでpattern algebraを検査します。reportだけならfalse negativeを許容するかdocumentします。

### E.4 slice rest

slice patternはhead、optional rest binding、tailへ正規化されます。このshapeならconsumerはlength >= head+tailを先に検査し、headを前から、tailを後ろからmatchできます。rest bindingには中央のsliceを渡します。Restなしの場合はexact lengthになります。

empty head/tail、restだけ、末尾rest、先頭restをtable testの対象にします。parserが複数Restを拒否しても、shared artifactはuntrustedなので、consumer validatorでもmalformed shapeを考慮します。wire shape自体が複数restを表せないなら構造的に安全です。

### E.5 rangeとregex

range patternはinclusive/exclusive、lower/upper bound、型を持ち得ます。literal比較、NaN、char、overflowをconsumerが扱います。regex patternがcompiled automatonではなくpattern文字列やflagsを運ぶなら、compile failureとresource limitをruntimeで処理します。MIR artifact受理時にprecompileする設計もあります。

regex captureをbindingへどう渡すか、またactive patternと同様のpartial successかをfieldから読み取ります。native regex engine versionがartifact reproducibilityへ影響するなら、contractにengine/versionが必要かもしれません。

### E.6 active pattern miss

partial active patternはoperation結果がNone相当ならNextArmへ進みます。totalはmissしない前提ですが、consumerがNoneを受け取った場合のbehaviorを決めます。panic、invalid artifact、unreachableのどれかを明示します。source-level total宣言が嘘でないことはtypecheckerやimplementation checkerが保証します。

active pattern call自体がeffectfulなら、arm再試行で何回実行されるかが重要です。decision tree最適化で順序を変えません。plan summaryにpurity metadataがないなら保守的にsource orderを守ります。

### E.7 public collectorのcoverage

`build_match_lowerings`がfunctionsとactive patternsだけを歩くなら、report名は`all module matches`のような広い名前にしません。module bindingのinitializerにもmatchがあり得ます。合成function後のMIRを歩けば拾えますが、current helperはtyped moduleを歩きます。どちらを正本にするかでownerとIDが変わります。

coverage testでは各top-level carrierにmatchを一つ置き、collector結果を比較します。現在拾わないcaseはexpected omissionとして固定し、拡張時に期待値を更新します。暗黙の漏れを「matchが存在しない」と解釈しません。

## F. effect/async loweringをprotocol変換として読む

effect loweringの核心はkeywordを別enumへ写すことではなく、source-level control operationを安定ID付きprotocol messageへ変えることにあります。performはoperation request、handlerはrequestを受けるscope、resumeはcontinuation replyです。async familyはこのprotocolの特定operationとして統一されます。

### F.1 manifest keyのversion

`effect.async.await.v1`のsuffixはoperation protocolのversionを識別します。MIR schema 0.2とは別軸です。MIR schemaを変えずにoperation signature v2を追加する場合、runtime registryが両方を扱うか、frontend feature gateが選ぶかを決めます。manifest keyを表示名から自動生成してversionを失いません。

`EffectOpId::from_manifest_key`がhash、intern、string wrapperのどれかを定義で確認します。衝突可能性、serialization representation、process/buildを跨いだ安定性をtestします。ID値だけをsnapshotして生成algorithm変更を困難にするか、manifest keyも併記してmigration可能にするかを設計します。

### F.2 handler parameterとstage

handler operation parameter型は正規化されます。return clauseとoperation clauseのbodyは同じbuilder vector内に入り得るため、各root IDを明示します。handler body dedupeは末尾resumeだけに限定され、一般のcommon subexpression eliminationではありません。

stage requirement labelを文字列にする場合、spelling normalization、未知値、caseを定めます。runtime authority判定をlabel文字列の辞書順で行いません。共有contractsにstage enumが別にあるなら、そちらへ変換する設計を検討します。

### F.3 resume dedupeの境界値

same IDは明確な重複参照です。same-spanかつ両方Resumeの条件は、parser representation由来の重複を吸収します。しかしmacro expansionやgenerated codeが同じspanを共有するとfalse positiveになり得ます。dedupe条件へsynthetic origin/node identityを加える選択肢があります。

statementの最後がResumeでもtailが別kindなら残します。両方Resumeでもspanが違えば残します。このbranch tableをunit testにします。pop後のblock type、tail、defer orderが変わらないこともassertします。

### F.4 async lambdaのcapture

asyncをzero-arg lambdaにすることで、task開始時にargumentを受けずcapture environmentから値を得ます。spawnがこのlambdaを受けるなら、closure conversionがtask stateを作ります。`is_move`が失われるcaseでは、capture mode fieldに同等情報が既に入るかを確認します。もし各captureがby-value/by-refを持つなら、top-level flagを搬送しなくても意味が保存される可能性があります。

awaitはtask handleをargumentにしたperformで、result typeはwrapperに残ります。joinとの違いがoperation keyだけなら、runtime registry signatureが重要です。yieldはgenerator continuation、spawnはscheduler登録を表します。capability/stage requirementがoperation registryまたはtyped metadataからどこへ運ばれるかを追います。

### F.5 effect metadataは権限ではない

artifact内にcapability IDやstage labelがあっても、署名済み権限tokenではありません。untrusted userがJSONを編集できるなら、runtimeはexecution configとpolicyから再検査します。frontend typecheckはdeveloper feedbackとstatic safetyを提供し、runtime enforcementは実際のresource accessを守ります。両者を二重化しても役割が異なります。

逆に、runtimeがすべて検査するからといってfrontend metadataが不要とは限りません。最適化、diagnostic、audit plan、effect handler dispatchに使います。metadataのauthority levelをfield commentとconsumer APIで表します。

## G. native ABI projectionを型分類器として読む

native embeddingのloweringは、Remlの高水準型をtarget machineの完全なlayoutへ直接変換する処理ではありません。まず共有contractが扱えるoperand categoryへ分類し、backendが後で具体layoutとregister/stack配置を決めます。その中間性を理解すると、`NativeOperandType`のfieldが何を保証し、何をまだ保証しないかが見えます。

### G.1 Unit、Bool、Char

Unitは値を持たない結果、あるいは引数なしを表します。native ABIでvoidと同じか、zero-sized valueとしてslotを持つかはcall positionで異なり得ます。operand enumがUnit tagを持つことで、integer zeroと区別します。writebackがScalarへ分類されても、実registerから値を読むという意味ではない可能性があります。backendのUnit branchを確認します。

`Unit`と`()`の二つのspellingはnormalizerで正準化されます。native helperがnormalization前後どちらを受けるかによりmatch条件が変わります。table testには両spellingを入れます。nested `Result<Unit,E>`はaggregateであり、Unit tagではありません。

Boolを1-bit unsigned integerとして記述することと、C ABIで1-bit registerを直接渡すことは同じではありません。LLVM `i1`、memory上のbyte、C `_Bool`等のextension ruleをbackendが決めます。contractのbits fieldはlogical widthを示す可能性があります。sign/zero extension testはLLVM巻で行います。

CharはUnicode scalar valueを32-bit unsignedとして運びます。任意のu32と異なりsurrogate range等を許さないという言語不変条件はfrontend/typecheck/runtime constructorが保証します。native codeから戻る値は再validationが必要かもしれません。tagが同じintegerでも、高水準なtypeの意味がwrapper type labelに残るかを確認します。

### G.2 sized integerとfloat

`iN`、`uN`、`fN`のsuffixをparseする分類器は、許容幅集合まで検証するのか、任意の数字を受けるのかを読み取ります。`i7`がInteger bits 7になるとしても、backend targetが対応するとは限りません。frontend schema-validとtarget-supportedは別判定です。

suffix parse失敗、overflow、空suffixのfallbackをtestします。未知labelがaggregateへ落ちるなら、typoの`i6x`が明確なunsupported integer errorではなくaggregateとして進む可能性があります。前段のtype validationで防ぐ前提をdocumentします。floatのNaN payload、rounding、vector型はこの単純categoryでは表せません。

### G.3 pointerとreference

`Ptr<...>`をmutable、`Ref<...>`をconstと分類する規則は文字列prefixに依存します。pointee構造をcontractへ保持するか、opaque pointerとしてaddress spaceだけを持つかを確認します。address space 0固定はCPU host向けの既定であり、GPU/wasm/reference typesへ拡張するとfieldの意味が増えます。

const pointerは「memoryが絶対不変」というより、そのoperand経由でwriteしない契約を表すことが多いです。aliasing、lifetime、nullability、alignment、provenanceは別fieldがなければ保証されません。Reml `Ref<T>`の言語仕様とnative ABIのconstを同一視せず、bridgeのlossを明記します。

### G.4 aggregate fallback

既知primitive/pointer以外はAggregateになり、layout IDにnormalized type label、pass modeにIndirectを置きます。これは未知型を拒否せず、backend layout registryへ判断を委ねるfallbackです。layout IDが文字列なら、type alias/newtype normalization、module qualification、generic argument順がstable keyへ影響します。

Indirect passは一時storageへのpointerを渡す規約を示し得ますが、allocation owner、alignment、destructor、copy/moveは含まれません。aggregate resultのsret conventionもtarget ABIで異なります。shared contractのpass modeがDirectを持っていても、current helperが常にIndirectを生成するなら、reachable setを区別します。

### G.5 writeback matrix

writebackはoutput operandからReml valueへ戻す経路のhintです。Integer/FloatはScalar、mutable PointerはPointer、const PointerはReference、Indirect AggregateはAggregateIndirectとなります。Direct AggregateやUnitをScalarへ畳むbranchは、default catch-allとして読むのか、設計上の意味があるのかを確認します。

inout operandでは入力ABIと出力writebackの双方が必要です。register constraint、early-clobber、lateout等のassembly semanticsも組み合わさります。writeback tagだけでoperand evaluation orderやaliasを決めません。共有roundtrip testはtag保持を保証し、実assembly executionの正しさは保証しません。

### G.6 inline asm options

inline asm optionはtarget architectureごとに意味が異なります。frontend内部enumからshared enumへの`TryFrom`が未対応variantを拒否するなら、silent dropを防ぎます。新optionを追加するときはparser、typed carrier、MIR internal、shared contract、backend emitter、target gate、capability/stage validation、testを更新します。

optionをunknown stringとして通す設計はforward compatibilityを上げますが、backendが無視すると安全性やregister preservationが壊れます。native escape hatchではfail-closedが望ましいです。schema exact policyとvariant-level UnsupportedVariantを二重に使います。

### G.7 LLVM IR input/result

inline LLVM IRのinput operandは名前、式ID、ABI type等を持ちます。result ABIはwrapper typeから計算します。IR文字列内のdeclared typeとmetadataが一致するかはLLVM parser/verifierまたはbridge validatorが検査する必要があります。不一致をbitcastで黙って合わせません。

source spanはIR block全体を指すのか、operandごとを指すのかを確認します。backend diagnosticを元のIR line/columnへ戻すには、string内offsetの追加mapが必要になります。MIR debug rangeだけではembedded language内の位置を表せません。将来の改善点として独立したsource IDを与える設計もあります。

### G.8 targetとの境界

frontendはhost上で動いてもtarget向けMIRを作ります。pointer width、endianness、ABI calling conventionをhostから推測してはいけません。`MirTargetContract`やtypecheck configがtarget情報を持つなら、native classifierへどこまで入るかを見ます。current helperがaddress space 0や論理bit幅だけを扱うなら、target-specific layoutは後段の責務です。

cross compile testでは同じMIR artifactを異なるbackend targetへ渡せるか、target contract mismatchで拒否するかを確認します。artifact headerのtarget name/versionはCPU tripleとは別概念です。二つを混同するとschema compatibilityは通りますが、machine ABIが不一致になります。

## H. debug情報を再現可能な座標系として読む

debug payloadは便利な付録ではなく、source座標とMIR graphを結ぶ別contractです。compilerの診断、debugger、profiler、coverage、audit reportが同じ座標を使うため、path normalization、byte-to-line変換、generated nodeの扱いを丁寧に読みます。

### H.1 path canonicalization

canonicalizeは`.`、`..`、symlink等を解決し得ますが、fileが存在しない、権限がない、virtual sourceである場合は失敗します。helperがfallback pathをどう扱うかを確認します。canonical absolute pathをそのままartifactへ入れるとdeveloper名やworkspace locationが漏れ、reproducible buildも壊れます。workspace配下をrelativeにするのはその緩和です。

relative pathの基準がprocess current working directoryなら、同じcompilerを別のcwdから起動するとartifactが変わります。明示的なworkspace rootをconfigで渡す方がstableです。current behaviorをtestする際はtemp pathを固定せず、suffix/relative relationをassertします。

### H.2 line startsと座標

line start vectorは0を最初に持ち、各newline直後のbyte offsetを追加します。CRLFを一つの改行として扱うか、newlineだけを探しcarriage returnをcolumnに含めるかを確認します。lexer spanと同じsource bytesを使う限りrangeは一貫しますが、editorのUTF-16 positionとの間では変換が必要です。

空source、末尾newline、連続newline、非常に長いlineをtable testにします。offsetがu32なら4GiB以上のsourceに対するoverflow policyを決めます。通常のcompiler limitで先に拒否するなら、そのdiagnosticを明示します。

offset以下で最大のline startを探し、その差をcolumnにする実装なら、columnはbyte countである可能性があります。日本語文字の後ではuser-visible scalar/grapheme columnとずれます。debug schemaがbyte columnを規定するか、Unicode scalarへ数え直すかをV03/V05の座標契約と照合します。

LSPはUTF-16 code unitを要求することが多いです。MIR debug rangeをLSPへ直接流さずconverterを通します。1-based debug line/columnと0-based editor positionも区別します。off-by-one testにはASCIIだけでなくmulti-byte文字とemojiを入れます。

### H.3 end offset

span endがexclusiveならrange end columnもexclusiveであるべきです。zero-length span、EOF span、newlineをまたぐspanを確認します。end offsetがsource lengthを超えるmalformed typed nodeに対してhelperがclampするかpanicするかを読みます。untrusted artifactのdebug payloadはconsumer側でもrange validateします。

### H.4 source IDと複数source

単一source helperがID 1を割り当てても、multi-module artifactでは複数sourceをどうmergeするかが問題になります。ID 0をNone/syntheticに予約する設計かもしれません。source tableとlocation tableのreferential integrityを検査します。

include/macro/generated codeが導入されると、一つのMIR expressionが複数originを持ち得ます。現在のsingle rangeをprimary originとし、expansion traceをextensionで持つ設計が考えられます。schema versionとpayload sizeを管理します。

### H.5 functionとexpression locations

function locationはdeclaration span、expression locationは各node spanとMIR IDを持ちます。parameter、pattern、statement、handler clauseに独立locationがあるかを確認します。ない場合、debuggerは最寄りexpressionへ寄せます。pattern guardやbindingで停止したいならlocation kindを拡張します。

全expr vectorを走るwriterはunreachable nodeにもlocationを作ります。root reachabilityだけを出すwriterはoptimization後graphに合います。どちらを採るかでdebug snapshotが変わります。generated nodeへsource spanを複製する場合、同位置のstepが増えるためhidden/generated markerが有用です。

### H.6 debug schema version

debug payloadは`frontend-mir-debug/0.1`を持ちます。main MIR 0.2と独立して進化できます。consumerはmain schemaがcompatibleでもdebug schemaがunsupportedなら、実行自体を拒否するかdebugだけ無効化するかのpolicyを決めます。debugが安全性監査に必須ならfail-openにしません。

optional debug payloadがNoneであることと、presentだがinvalidであることを区別します。前者はrelease build等で正常、後者はartifact corruptionであり得ます。testはこの二つを別assertionにします。

### H.7 reproducibility

同じsource、commit、configから同じdebug JSONを作るにはabsolute path、mtime、random source ID、HashMap orderを排除します。current writerがBTreeMapやvector順を使うかを見ます。canonical pathがsymlink解決でmachine差を生むcaseもあります。

reproducibility testは二つのtemp rootへ同一workspace相対layoutを作り、生成payloadを比較します。もしsource content hashを持つならpathと組み合わせて同一性を強められます。hash algorithm/versionもcontractになります。

## I. shared contractを「Rust型」より広く読む

共有contractはstruct/enum定義だけでなく、serde representation、default、version classifier、error code、consumer call order、fixturesを含みます。Rust compilerが型checkしても、別crateが異なるversionのJSONを読む問題は残ります。ここではcompatibilityを四層へ分解します。

### I.1 syntax compatibility

JSONとしてparseできることが第一層です。truncated file、重複key、数値範囲、invalid UTF-8、巨大payloadへのlimitをloaderが扱います。serde_jsonのdefault behaviorだけでsecurity policyを決めません。深い再帰patternや巨大expr vectorはresource exhaustionを招きます。

duplicate keyをlast-winsで受けるとschema versionやtargetを上書きできます。strict parserまたはpre-scanを検討します。errorにはpath/offsetを含めつつ、untrusted contentを無制限にechoしません。

### I.2 structural compatibility

shared Rust型へdeserializeできることが第二層です。optional/default field、unknown field、`serde(other)`が影響します。ここで成功してもID参照、root、arity、type token、manifest keyがsemanticに整合するとは限りません。

unknown enum variantをUnknownとして受けるfieldはforward toleranceを提供しますが、元のtag/fieldsを失います。roundtripするとUnknownとして書き戻され、情報が破壊される可能性があります。proxy toolが未知metadataを保持する必要があるならraw extension mapが要ります。

### I.3 version compatibility

classifierがexact currentを要求するのが第三層です。構造deserializeより前にheaderだけを読むtwo-phase loaderであれば、未知schemaの巨大なbodyを完全にdecodeせずに拒否できます。header fieldがobject末尾にある場合は、streaming parse設計も検討します。current codeのcall orderはconsumerで確認します。

invalidとunsupportedのerror code分離は利用者のactionを変えます。invalidならfile corruptionやproducer bug、unsupportedならcompiler/consumer version mismatchとして再compile/upgradeを案内します。foreign familyは、誤ったtoolへfileを渡した可能性を示します。

### I.4 semantic compatibility

schemaがcurrentでも、producerとconsumerでfieldの意味の理解が食い違えば第四層で壊れます。例えば、defer_lifoをsource orderと誤解したり、pointer constをownership保証と誤解したり、match plan summaryをexhaustiveness証明と誤解したりするcaseです。doc comment、integration test、traceが意味を固定します。

producer name/versionやtarget contract name/versionもsemantic compatibilityのsignalです。classifierがschemaだけを見るなら、loaderの別のvalidationを探します。target contractが期待と異なるartifactを受理するfallbackには、同じschema familyであってもconsumer dialectが異なる危険があります。

### I.5 schema family parse

version文字列`family/major.minor`では、slashとdotの個数が重要です。leading/trailing whitespaceをtrimするか、exactに拒否するかをtestします。`00.02`を数値として0.2と受け入れるか、canonical spellingを要求するかも、artifact reproducibilityに関わります。

u16 parseなら65536はinvalidになります。negative、plus sign、non-ASCII digitをどう扱うかをtable testにします。familyのcase sensitivityを維持します。人間入力ではなくmachine contractなので、寛容な正規化が必ずしも利点ではありません。

### I.6 old/future policy

old minorを拒否するexact policyは、consumer内にmigration codeを持たないことを明確にします。互換だと思われるfield追加であっても0.3を拒否するため、rolloutではproducerとconsumerを同時更新するか、dual readerを先に配ります。artifact cacheはcompiler upgrade後にinvalidate/rebuildします。

future major/minorを同じunsupportedとして扱うなら、messageでfound versionを示します。downgradeを自動で試みません。旧schema writerを残す場合は、意味を本当に表現できるときだけ明示的なoptionにします。新variantをUnknownへ落として旧版として出力するのはsilent lossになります。

### I.7 producerとtarget

producer name `reml-frontend`は誰がartifactを書いたかを、target contract `reml-backend-mir/0.2`は誰に向けたshapeかを示します。interpreterも同じtarget contractを読むなら、名称がbackend一般を指すのかLLVM backendだけを指すのかをdocumentします。名前の曖昧さをloaderの推測で補いません。

producer versionはbinary/package versionで、schema versionとは別です。同schemaでもbug fixによりartifactが変わります。reproducibility/auditではproducer versionとbaseline commitを記録します。compatibility判定をproducer patch versionへ過剰に結び付けません。

### I.8 plugin bootstrap payload

plugin bootstrapがinstall cache schemaを持つことは、main MIRから独立したlifecycleを表します。plugin ID、version、artifact path、capability等が含まれるなら、untrusted path traversalやcache poisoningへの対策、signature検証はconsumer responsibilityです。schema compatibleであることだけでpluginをloadしません。

main moduleがpluginを参照するIDとbootstrap entryの整合を検査します。entry不足、重複、version mismatchを診断します。optional payloadがないとき、plugin callが存在すればinvalid artifactにするかruntime resolutionへ委ねるかを決めます。

### I.9 diagnostic metadataとrun config

MIR envelopeのdiagnostics metadataは、compile時のwarning/errorの概要、extension、recovery情報等を運び得ます。成功artifactにerror severityが残る場合、consumerが実行を拒否すべきかをpolicy化します。typecheckに失敗したartifactを通常schemaで出さない原則と整合させます。

run configはentrypoint、arguments、environment、capability、resource limit等を持ち得ます。`from_typed_module`がNoneで始めるのはtype semanticsから実行文脈を分離するためです。CLIが後で付ける値をsource annotationが上書きできるか、優先順位を確認します。

run configは、artifactを同じprogramの別実行へ再利用するときに変わる可能性があります。cache keyへ含めるfieldと含めないfieldを分類します。secret/environment valueをartifactへ平文保存しません。MIR schemaの互換性とexecution policyの互換性を分けます。

### I.10 internal serdeとshared typeのdrift

frontend内部structとshared structを別々に定義すると、field追加時に片方だけ変わるdriftが起きます。別crateの型を直接使わなければcompileは通ります。roundtrip fixtureとJSON schema snapshotで検出します。共通macro/code generationで同期する選択肢もありますが、internal-only metadataを持てる柔軟性とのtrade-offがあります。

per-expression dict IDsの差が意図的なsupersetなのかdriftなのかを決める必要があります。意図的ならunknown field toleranceとlossをdocumentします。driftならshared fieldの追加またはproducer側での削除を行います。どちらでもcharacterization testを先に置きます。

### I.11 pilot subsetの設計価値

pilotはfull contract導入時の小さな安全境界、test fixture、限定consumer用であり得ます。primitive type tokenをfail-closedにし、対応variantだけを明示的にprojectすることで、未知の複雑な意味を誤って実行しません。subsetは欠陥ではなく、意図したrisk controlになり得ます。

しかしpilotという名前が一時的なら、いつfullへ移行するか、consumerがpilotだけを受け入れることをheaderで識別できるかを決めます。full moduleをpilot consumerへ送って途中で式単位のfailureを起こすより、capability negotiationを先に行う設計もあります。

## J. test suiteを契約の層へ対応付ける

test数を数えるだけでは説明になりません。各testがどの入力を作り、どの層のassertionを行い、どの層を通らないかを整理します。V08ではdefinition test、projection test、integration test、execution traceの四層を使います。

### J.1 contracts unit tests

`current_is_classified_and_missing_is_rejected`はversion classifierの二端を固定します。missing fieldがserdeでdefaultになってもcompatibilityで拒否するという重要な二段性を保証します。JSON file loaderやCLI messageは通りません。

`full_wire_function_and_resolution_contracts_round_trip`はfunction、resolution metadata、full expression shape等のserde symmetryを固定します。fixtureがfrontend internalから生成されたのか、shared型で直接作られたのかを見ます。後者ならproducer driftは検出しません。

`old_and_future_versions_are_rejected`はexact policyを固定します。major/minorのどの組合せを入れるかを確認し、0.0、1.0、0.3を補います。error codeだけでなくfound versionが保持されるかを見ます。

`malformed_and_foreign_family_are_distinct`はinvalidとunsupportedを分けます。malformed sampleが余分なdot、foreignがbackend familyであるなら、slashなし、空minor、overflow等はproperty/table testで補えます。

`envelope_header_and_pilot_expr_roundtrip`はheader fieldとpilot scalar shapeを一緒に見ますが、header compatible判定とpilot subset admissibilityは独立したassertionとして読みます。片方の成功が他方を保証しません。

`primitive_type_tokens_are_fail_closed`は未知type tokenをprimitiveへ推測しません。known aliases/normalizationがどこまで入るかを確認します。frontend normalizer後のtoken集合とcontracts parserの受理集合が一致するtestが有用です。

`function_parameter_envelope_roundtrip`はparameter名、type、mutability等を保持します。hidden dictionary parameterは専用fixtureでvisible parameterとの順序、caller argumentとのarity、structured identity tableを確認します。通常parameterだけのroundtripをdictionary ABIの証拠へ流用しません。

`effect_handler_variants_roundtrip_without_losing_metadata`はeffect tag、handler operation、stage/capability、resume等のserde保持を固定します。operation completeness、stage authorityは検証しません。

`extern_and_native_variants_roundtrip`と`native_operand_types_roundtrip_as_tagged_contracts`はABI enum tag/fieldを固定します。実target codegen、unsupported option、pointer safetyは範囲外です。

`conductor_plugin_and_debug_envelopes_roundtrip`はshared型へ値を入れれば保持できることを示します。frontendのlower_conductorがtyped metadataをすべて入れるかについては、別のtestが必要です。この違いは本巻で最も重要なtest reading例です。

`active_envelope_and_all_pattern_variants_roundtrip`はshared pattern enumのserialization coverageを広く持ちます。frontend pattern lowererが全variantを正しいmiss/summaryへ変えることまでは保証しません。

### J.2 frontend shared contract tests

`module_projects_current_shared_envelope_header`はinternal moduleのheader fieldがshared headerへ移ることを保証します。run config/debug/pluginがheader外であることもsetupから読み取ります。module全体のroundtripではありません。

`scalar_literal_and_basic_call_project_to_shared_subset`はpilot reachable setの基本を確認します。call callee/args ID、primitive type、rootをassertするならID graph bridgeの証拠になります。qualified candidateやdict metadataは含まれない可能性があります。

`effect_handler_variants_project_to_shared_contract`はinternal effect kindからshared pilotへの変換を確認します。typed performからinternal effectを作るlower_exprまで通るのか、手作りのinternal fixtureを使うのかを区別します。後者ならmanifest key生成には別の証拠が必要です。

`extern_and_native_variants_project_to_shared_contract`では、frontend-specific ABI string/enumからshared tagged typeへの変換失敗を確認できます。unsupported ABI/optionのnegative caseを追加する価値があります。

`conductor_and_debug_writer_use_shared_contract_shape`はproducer helperがshared shapeと整合することを確認します。typed conductorのloss fieldをfixtureへ入れ、期待を明示するcharacterization testが不足し得ます。

`composite_literal_remains_outside_pilot`は拒否を仕様として固定します。full wire pathが成功するassertionを対に置くと、読者が機能不在と誤解しません。

`eligible_function_projects_to_shared_envelope`は全exprがpilot内に収まるfunctionだけが成功することを示します。一つでも外にあればfunction全体のprojectionがfailするatomicityを確認します。部分exprをdropして成功しないことが重要です。

`active_pattern_call_and_match_project_to_shared_variant`はactive/match bridgeを確認します。partial miss target、pattern type None、plan ownerまでassertするかを読み、不足を追加します。

`native_output_writeback_follows_typed_abi_ownership`はpointer mutabilityとwriteback mappingを直接固定します。「ownership」というtest名をRust memory safety保証へ拡大解釈しません。

### J.3 integrationとtrace

`native_embedding_mir`はsource/parser/typecheckからinline asm/LLVM IRへ到達します。feature/target gate、unsafe requirement、operand type、MIR kindをassertします。testがhost architecture条件でskipされるか、fixtureがparseだけかを確認します。実assemblyを実行しないならcodegen correctnessは保証しません。

X0001は最小sourceからのfrontend MIR artifact成功、X0002はbackendまでの共有経路成功、X0003は未来schema拒否を記録します。traceはcommand、commit、environment、exit、stdout/stderr、artifact hashを持つため、unit testより運用境界を説明できます。ただし古いtraceをcurrent codeの保証へ自動昇格させず、baselineと照合します。

### J.4 property、snapshot、negative test

ID graphにはrandom typed treeからrange/postorder/reachabilityを検査するproperty testが有効です。pattern summaryに対しては、random patternでpanicしないこと、partial/total activeのmiss規則、slice normalizationを検査します。schema parserには任意文字列でpanicせず、canonical currentだけがcompatibleになる性質を置きます。

JSON snapshotはfield rename、tag、orderを見つけやすいですが、意図的変更時に一括acceptして意味差を見落としやすいです。重要fieldは構造assertionも併用します。BTreeMap順などdeterministic outputを固定する一方、絶対pathやproducer patch versionのようなvolatile fieldはnormalizationします。

negative testは期待errorだけでなく、何が起きないかをassertします。future schemaでconsumer evaluationへ進まない、pilot failureで部分function envelopeを返さない、typecheck failureでMIR fileを作らない、unsupported native optionをdropしない、invalid IDでpanicしない、という公開抑止を固定します。

## K. 代表的な改修を端から端まで設計する

完全解説の実用価値は、sourceを読むだけでなく安全に変えられることにあります。ここでは七つの改修を、目的、変更点、version判断、test、rollbackの順に設計します。どの例でもproducerだけを直して終えず、共有contractとconsumerの双方を同じ変更集合へ入れます。

### K.1 pattern typeをMIRへ入れる

最初に目的を決めます。debug表示、exhaustiveness report、backend layoutのどれに必要かで粒度が違います。scrutinee型を全patternへ複製するだけか、bindingごとのnarrowed型を持つかを選びます。typed patternが既にtype fieldを持つか、typecheck environmentから再取得するかを調べます。solverをlowering後に再起動する設計は避け、typed carrierを自己完結させます。

`lower_pattern`の`ty: None`を値へ変え、recursive childにも正しいtypeを渡します。shared pattern fieldが既にoptionalならschema内のcompatibleなmetadata追加として扱える可能性がありますが、旧consumerが無視しても実行意味が変わらないかを見ます。backendが新fieldを必須利用するならversionを上げ、旧artifactを明示的に拒否します。

testはliteral、constructor payload、OR binding、slice rest、active patternでtypeをassertします。type alias/newtype normalizationも含めます。OR両側のbinding型不一致は前段diagnosticで止まり、成功artifactを作らないことを確認します。rollback時にoptional Noneへ戻せるよう、consumerは移行期間中にdefinition registryから推定するfallbackを持つか、最初からexact new schemaだけを受けます。

type情報がdebug専用ならmain MIRでなくdebug schemaへ置く案もあります。ただしpattern typeをcodegenが使うならdebug payload省略時に動かないため不適切です。payload ownershipを用途から決めます。

### K.2 dictionary parameter contractを閉じる

V07の`DictParam`とcall rewrite、V08の`MirFunction.params`を一本のfixtureで結びます。抽象where-bound functionを作り、typed functionのvisible/dict params、typed call arguments、MIR function params、MIR call args、module dict refsを記録します。期待するcalling conventionを先に文書化し、現在の値を単に正解扱いしません。

hidden parameterを`MirParam`へ追加するなら、名前collision、type label、position、debug、interpreter frame、LLVM function signature、extern/export ABIを更新します。visible parameter countを利用するtoolにはhidden flagが必要です。source diagnosticでargument不足を数えるときhidden分を利用者へ見せません。

別fieldでdictionary paramsを持つならconsumerがcall frameへ結合する規則を実装します。tagがintegerならwidth、candidate ordering、default、invalid tagを定めます。V07で候補順からtagを作るため、impl registryのserialization orderがcalling conventionになります。sort/dedupの変更はartifactの意味を変えます。

これは実行意味に関わるため、旧artifactと新consumerの組合せを慎重に扱います。schema version、reader capability、artifact cache invalidationを確認します。直接dispatch、候補一件でも辞書parameterを作るcase、対応visible parameterを解決できずfail-closeにするcaseをregressionにします。

### K.3 conductor metadataを運ぶ

capability IDs、effective stage、stage inferredを共有contractへ追加する前に、runtime consumerが必要とするのか、auditだけなのかを決めます。authorityでないmetadataならuntrusted値として扱い、runtime configと照合します。ID型（string/u32）、registry scope、unknown ID policyを定めます。

typedからinternalへのprojection、internal serde、shared struct、roundtrip、interpreter/runtime auditを更新します。source annotation stageとeffective stageを別field名にします。default None/emptyが「未計算」か「要求なし」かを区別します。推論flagがfalseであるのに明示stageが空という矛盾をvalidatorが拒否します。

既存artifactを読むconsumerは、metadataなしで安全に再計算するか、機能を無効にするか、旧schemaを拒否します。capabilityを許可側へfallbackしてはいけません。audit表示だけならunknownとして明示します。

### K.4 actor specsとschemesを扱う

actor specsをMIRへ運ぶ前に、typed actor declarationがlowered functionをすでに合成しているか調査します。mailbox/message/handler metadataだけが不足するなら専用`MirActorSpec`を設計します。actor ID、message type、handler symbol、supervision、capability、spanを構造化し、name文字列だけでcross-module参照しません。

schemeはsolverの構造をそのままwireへ出すのでなく、後段用途を絞ります。generic specializationなら量化変数、constraint、body typeが必要です。debug表示だけならcanonical renderingとsource annotationで足りるかもしれません。scheme IDを運ぶならregistryも同じartifactへ入れ、danglingをvalidatorで拒否します。

actorとschemeは互いに独立のschema changeとして扱います。大きな「metadata追加」commitへ混ぜるとconsumerの必要versionを判断しにくいです。各fieldにproducer/consumer/authority/defaultを記します。

### K.5 async moveを保存する

個別のcapture modeで意味がすでに保存されているかを先に検証します。保存されていれば、top-levelの`is_move`はsource/debug intentとしてoptional fieldにできます。保存されていなければclosure ownershipの意味の修正になり、すべてのconsumerを変更することになります。

AsyncをLambdaへdesugarし続ける場合は、MirLambdaにorigin/capture policyを足します。専用のAsync variantを生成する場合は、effect desugaringの時点を後ろへ動かすことになり、interpreter/backendのbranchが増えます。await Performとの整合、debug stepping、serialization、pilot policyを決めます。

testには、move/non-moveでcaptureされるmutable local、copy value、borrowed referenceを含めます。単にJSONのbooleanを見るだけでなく、consumerのclosure environmentにおけるownershipの差を検証します。native backendでは、lifetimeがcompile-timeだけのものか、runtime layoutへ影響するかを確認します。

### K.6 type normalizationを一様にする

全type-bearing fieldのinventoryを作ります。expression wrapper、param、return、annotation、capture、match target、pattern、native layout、extern、conductor、actor、dict targetを列挙し、normalizerの適用有無を記録します。一律適用が正しいfieldと、source spellingを残すfieldを分けます。

source spellingが必要なら`display_type`と`canonical_type`を別fieldにします。既存の単一fieldの値を変更すると、snapshot、qualified candidate、layout ID、cache keyが変わります。canonical typeをsemantic keyに、displayをdebugに限定します。normalization idempotence test、token boundary test、alias/newtype testを置きます。

`Int`から`i64`への変換がtarget-independent aliasなのか、language default integer policyなのかを仕様と照合します。将来targetごとにdefault widthが異なるなら、固定i64の位置を変える必要があります。punctuation保持だけでは構造化typeの同値を完全に判定できないため、semantic keyを文字列からtype IDへ変える長期案もあります。

### K.7 full shared projectionを明示する

内部serde shapeの暗黙の整合に代えて、`TryFrom<&InternalMirModule> for SharedMirModule`を実装すると、fieldの差とUnsupportedVariantがcompile-visibleになります。変換codeは長くなりますが、contract driftを発見しやすいです。internal-only metadataをextensionsへ置く方針も明確になります。

一度に全variantを移行せず、module header、function、expression familyごとに導入できます。pilot projectionとの重複helperを整理します。full projectionが失敗するcaseではartifact公開を止め、error pathをdiagnosticへ接続します。direct serdeとのgolden artifactの差を比較して互換性を確認します。

shared型をfrontendが直接使う別案はdriftを減らしますが、lowering途中のinternal field、optimized representation、frontend-only diagnostic metadataを持ちにくいです。internalとwireを分けること自体は健全であり、明示的なprojectionとtestで境界を管理します。

## L. failure triageを症状から逆引きする

実装者はsourceの順序でなく症状から調査を始めることが多いです。ここでは代表的な症状ごとに、最短の観測点と誤った近道を示します。

### L.1 backendがunknown expressionを報告する

最初にartifactのschemaとexpression tagを確認します。schemaがfutureなら、unknown fallbackを調べる前にversion mismatchです。schemaがcurrentでtagがUnknownなら、frontendのtyped Unknown由来か、sharedの`serde(other)`が未知tagを畳んだものかを、JSON原文とinternal dumpで切り分けます。

producerのinternal kindが既知なのに、sharedのdeserialize後にUnknownになるならserde tag driftです。pilot経路を通している場合は、OutsidePilot errorをUnknownへ変換していないかを見ます。consumerのmatchへbranchを足すだけでは、producer/contract driftを隠してしまいます。

### L.2 call argument数とparameter数が合わない

visible parameter、varargs、dictionary hidden args、module binding synthetic callを分類します。typed dumpでcall args、calleeの`dict_params`、rewrite後のargsを記録し、MIRでfunction paramsとcall argsを比較します。qualified candidate resolutionが別のcalleeを選んでいないかも見ます。

consumerで余分なargumentを捨てるfallbackは避けます。panic loweringの第一argumentの特別化は専用kindであり、一般のcall arity policyへ広げません。contract gapならproducerを直し、schema/testを更新します。

### L.3 match report件数がsourceより少ない

public collectorの探索rootを確認します。functions/active patterns外のmodule binding、actor、conductorにmatchがないかを探します。parser recoveryでUnknownになったmatchや、desugaring後に別kindへ変わったcaseも切り分けます。reportのowner文字列filterで落としていないかを見ます。

MIRのexpr vectorを直接走査する別toolなら、合成functionを含めて件数が増える可能性があります。typed reportとMIR reportの定義を同じにしません。件数比較にはsource spanとownerを併記します。

### L.4 debug位置が一文字ずれる

span byte offset、line start、1-based変換、UTF-16変換の四点を記録します。CRLF、日本語、emoji、exclusive endを含む最小のsourceへ縮小します。editorの表示columnとdebug schemaのcolumnの単位を確認します。pathの違いは位置の違いとは別問題です。

同じspanに複数のMIR IDがあるcaseでは、step順がずれたように見えることもあります。ID採番の変更と座標変換を切り分けます。snapshot更新だけで済ませず、期待する単位をassertします。

### L.5 async処理が通常lambdaに見える

これはcurrent loweringの意図した縮約であり得ます。typed dumpでAsync、MIRでzero-arg Lambda、body内/周辺のPerform operation keyを追います。shared Async variantの存在だけでproducer bugと断定しません。`is_move`の差が必要な症状なら、capture metadataを比較します。

runtimeがawait専用variantだけを実装していてPerform keyを知らないなら、producer/consumerのprotocol不一致です。schemaがcurrentでもsemantic compatibility bugになります。integration testでoperation registryまでつなぎます。

### L.6 capability情報がartifactにない

typed carrierに値があるか、lower_conductor等のprojectionが読むか、internal moduleにfieldがあるか、JSONにあるか、shared typeが持つかを順に見ます。V07のstatic violationで既に拒否され、成功artifactがないcaseもあります。run configや別のregistryに同等の情報があるかを検索します。

metadataがないとき、runtimeをallowへfallbackさせません。deny、unknown、再計算のどれがpolicyかをconsumerで確認します。audit表示では「情報なし」と「要求なし」を区別します。

### L.7 current schemaなのにdeserializeできない

schema stringがcurrentでも、bodyがmalformedである場合や、producer/shared間のserde shape drift、required fieldの欠落、enum tagの不一致、数値の範囲外があり得ます。error pathを見てfieldを特定し、producer versionとbaseline commitを記録します。

classifier testを疑う前に、structural layerを切り分けます。逆にbodyのdeserializeを先に行い、future schemaの未知fieldで失敗すると、利用者へversion mismatchではなくsyntax errorを出してしまいます。two-phase loaderの設計を確認します。

### L.8 artifactは読めるが結果が再現しない

function/map order、absolute path、producer version、run config、plugin cache、qualified candidate ordering、dictionary tag、source orderを比較します。JSONをsemantic sortして差を消す前に、orderが実行上の意味を持つfieldを分類します。module initとdictionary candidateには特に注意します。

同じMIRでconsumer targetが違う可能性もあります。target contract name/versionだけでなくCPU triple、feature、runtime registry versionを記録します。V08 artifact再現性とV10/V11 codegen再現性を分けます。

## M. 読者が自分でsourceを検証するための実習

この詳説編の最後に、実repositoryで行える調査を難易度順に置きます。答えを本文から写すのでなく、symbol、fixture、assertion、限界を自分で記録します。

### M.1 field ledger

`TypedModule`と`MirModule`のfieldを二列に書き、constructor内の各代入へline anchorを付けます。copy、transform、synthesize、post-process、dropの五つのlabelを付けます。driverで後補完されるfieldは別の色にします。結果をsource-mapの高リスク境界と比較し、actor/scheme/conductor/dictionaryの記述が過不足ないか確認します。

次に一つのfield、例えばextern ABIを選び、typed definition、lowering、internal definition、shared projection、roundtrip test、consumer matchを一本の矢印で結びます。どこかにwildcard/defaultがあれば、その意味を注記します。

### M.2 IDを手計算する

literal、binary、call、ifを入れ子にしたtyped fixtureを紙上でpostorder traversalします。builder sourceの各branchを一つずつ読み、実際のIDを予測します。unit testでexpr vectorのkind列とchild IDをassertします。root以外からDFSした場合のreachable setも計算します。

2つのargumentを持つpanicやhandlerでの重複resumeのようなunreachable/dedupeのedge caseを追加し、「全nodeはrootから到達できる」という単純な仮説がcurrent sourceで成立するかを検証します。成立しなければ、その例外をtest名に書きます。

### M.3 normalization matrix

すべてのtype labelを`Int`または`Result<Int,Unit>`に揃えたfixtureを作ります。parameter、return、lambda capture、match target、native aggregate、qualified receiverのlowered値を比較します。現行の非対称性はcharacterization testとして残します。修正案の適用は別commitで行い、artifact差分を測ります。

### M.4 module init trace

3つのbindingのinitializerへ識別可能なruntime call IDを付け、MIR artifactを出します。合成function名、body root、init call順、Unit tailを確認します。source orderがparser/typecheckを越えて保たれることをintegration testでassertします。実行順については、V09でinterpreter traceを追加します。

### M.5 pattern catalog

全typed pattern variantを小さなmatch armに置き、lower_patternの結果とsummaryを表にします。partial/total active、slice rest位置、OR wildcard、record restを重点的に見ます。shared roundtrip後もfieldが残ることを確認します。pattern `ty`がNoneであることを明示し、期待値の変更を勝手に入れません。

### M.6 effect protocol

await/yield/spawn/joinをそれぞれtyped fixtureにし、operation manifest key、spelling、argument IDs、wrapper typeを比較します。通常のperformと同じshapeになることを示します。async moveとnon-moveのlowered結果の差も比較し、capture metadataを含めて本当に同値か判断します。

### M.7 pilotとfullの差

内部MIR variantを一つずつ作り、pilot projectionのsuccess/errorを分類します。同じ内部moduleをJSONへserializeし、shared full型へdeserializeするfixtureを作ります。pilot外だがfullで読めるvariant、internal-only fieldがsharedで落ちるcase、どちらも拒否すべきcaseを分けます。

結果を「対応/未対応」の二値ではなく、internal generation、direct serde、shared deserialize、pilot projection、consumer executionの五列にします。この表がcontract改修のbaselineになります。

### M.8 schema mutation

current artifactを生成し、schema stringをmissing、empty、slashなし、dotなし、extra dot、old、future、foreign、overflowへ変異させます。header deserialize、parse、classify、consumer loaderの結果とerror codeを記録します。本文の分類と違えばsourceを正本として本文を直します。

bodyへunknown field、unknown qualified kind、unknown expression tagも入れます。exact schema currentのまま未知tagを入れたとき、`serde(other)`でUnknownになるfieldとerrorになるfieldを区別します。forward toleranceの範囲を実証します。

### M.9 malformed graph

JSONのchild IDを範囲外、self、future ID、別functionのID相当の値に変えます。shared deserializeが通るか、loader validationがどこで拒否するか、panicしないかを確認します。resource limitとして巨大ID、巨大vector、深いpatternも試します。security testなので、実行時間とmemoryの上限を設けます。

### M.10 debug座標

ASCII、日本語、emoji、CRLF、末尾newlineを含むsourceを用意します。spanからdebug range、さらにLSP positionへ変換し、byte、Unicode scalar、UTF-16の違いを表にします。workspace内外、symlink、存在しないvirtual pathも比較します。artifactにabsolute private pathが残るcaseを報告します。

### M.11 dictionary arity

V07のwhere-bound generic callを実sourceまたはtyped fixtureで作り、typecheck後とMIR生成後をdumpします。caller argumentsとcallee params、function/expr dict refs、module registryを対応付けます。testが現在失敗するなら契約gapとしてissue化し、修正を本巻の説明と分離します。

### M.12 consumer handoff

X0002の経路を再現し、frontend artifact hash、backend loader compatibility、最初に読まれるfunction/rootを記録します。schemaをfutureへ変えたX0003ではcodegen artifactが作られないことを確認します。V09/V11の読者へ、producerで確定した不変条件と未検証のconsumer仮説をhandoffします。

## N. 用語を本文の文脈で再確認する

最後に用語を索引としてではなく、誤用しやすい対比で再確認します。**owned tree**は子をRust値として所有する再帰構造、**ID graph**は子をvector indexで参照する構造です。木からgraphへの変換はmemory layoutだけでなく、consumerの走査法とdebug identityも変えます。

**lowering**は意味を保ったまま高水準表現を後段向けの低水準表現へ変換すること、**desugaring**はsource/typedにある構造をより基本的な構造へ展開することです。module bindingのfunction化、awaitのperform化、interpolationのformat化はこの例です。loweringは必ずしもmachine code生成ではありません。

**carrier**は前段で決まった意味情報を値として持ち運ぶ構造で、候補探索のauthorityではありません。typed `DictRef`やhandler metadataが該当します。**registry**はIDをdefinitionや解決項目へ対応付ける集合で、参照側IDとの整合が必要です。

**wire contract**はprocess/crate/versionを越えてデータを交換する約束で、Rust structだけでなくserialization tag、default、version、error、意味も含みます。**envelope**はpayloadの外側にschema、producer、target等を付けた容器です。envelope deserializeとcompatibility acceptanceは別段階です。

**pilot subset**は完全契約のうち意図的に狭く投影できる部分です。subset外であっても、機能が存在しないわけではありません。**fail-closed**は未知・不正な意味を推測して続行せず、拒否する方針です。primitive type token、unsupported native option、未来schemaが例になります。

**normalization**は同じ意味を持つ複数のspellingを正準表現へ揃えること、**synthesis**は入力に直接ないnode/itemを作ること、**projection**は情報集合から契約に必要なfieldを写すこと、**loss ledger**は写されない情報を明記した記録です。これらを単なるcopyとは呼びません。

**postorder**は子を処理した後に親を記録する走査順、**root**はfunction/itemの意味上の入口expression ID、**reachability**はrootからchild edgeを辿って到達できる性質です。vector内にあるだけでは実行されるとは限りません。

**ABI**はbinary levelの呼出・値配置の約束で、型安全性やmemory safetyそのものではありません。**operand type**はnative input/outputのcategory、**writeback**はnative出力を高水準valueへ戻すmode、**pass mode**はaggregate等を直接/間接に渡す規則です。

**debug range**はsource座標、**span**はfrontend内部のbyte範囲、**MIR ID**はfunction-local graph nodeの識別子です。同じspanに複数IDがあり得るため同一視しません。path canonicalizationはsource解決を助けますが、privacy/reproducibilityとのtrade-offを持ちます。

**schema compatibility**はversion規則を満たすこと、**structural validity**はfield/ID shapeが正しいこと、**semantic validity**はfieldの意味的不変条件を満たすこと、**execution authority**は実際にresource/effectを許可することです。前の段階が後ろの段階を自動的に保証するわけではありません。この四層を分けることが、RemlのMIR境界を安全に読む最も重要な習慣です。

## O. 最終監査表

本巻を閉じる前に、読者とreviewerは次の点を監査します。typed moduleの全fieldにowner/loss labelがあるか、すべての主要expression familyにlowering規則と子順があるか、statement/patternを式の付録にしていないか、module synthesisの名前と順序を説明したか、effect/async/nativeを単なるvariant一覧にしていないかを確認します。さらに、pilot/full wireを分けたか、schema error分類を具体入力で追ったか、testの非保証を書いたか、変更recipeがproducerだけで終わっていないかも点検します。

さらに、sourceにない意図を断定していないかを確認します。actor specsが運ばれない理由、shared Async variantが残る理由、capture型の非正規化が意図かbugかについては、current sourceだけで最終的な設計意図を断定できません。dictionary arityは現行実装とE010〜E012で閉じた事実として扱い、未試験のcarrier形だけを非保証へ残します。本巻は観測事実、合理的推論、未検証仮説を言い分けます。

最後に証拠の時間軸を見ます。本文はbaseline commitを固定しています。将来sourceが変わればanchor、field matrix、metricsを見直し、focused testsを再実行します。技術書の完成稿は永遠に不変な神託ではなく、どのcommitの何をどこまで確認したかが追跡できる再現可能な解説です。

## P. ケーススタディ——一つの変更を複数境界から読む

最後のケーススタディでは、これまでの局所知識を実務上の判断へ束ねます。各ケースは「変更を実装する」のではなく、current sourceから何を確認し、どの契約を選ばなければならないかを示します。観測事実と設計提案を混ぜません。

### P.1 interpolationへ名前付きplaceholderを追加する

要件は`"{name}"`のような名前付きplaceholderをruntime formatへ渡すことだとします。最初にparser ASTとtyped interpolation segmentが名前を保持できるかを見ます。current lowererはexpression segmentを順に`{}`へ変え、argument vectorへ置くため、名前は生成しません。typed carrierへnameを足すか、expressionがidentifierならspellingから推測するかを選びます。後者は任意式、shadowing、renameで不安定なので、構文が名前を意味するなら明示carrierが安全です。

MIR FormatCallのtemplate、placeholders、argsの対応を設計します。名前付きと位置付きの混在、同名重複、literal brace escaping、argument評価順を決めます。名前をmapにするとiteration orderを失うため、placeholder出現順のvectorを保ちます。runtime formatterが名前で引く場合も、式はsource順に一度だけ評価します。

shared wire fieldの追加がoptionalな表示metadataだけか、runtime dispatchに必須かを判断します。旧consumerが名前を無視して位置順で正しくformatできるなら互換の余地があります。名前でしか意味を表せないならschemaを上げます。testはliteral brace、同名二回、副作用argument、未知name、pilot/full projectionを含みます。

### P.2 module bindingをlazyにする

lazy bindingはinit時に全valueを評価せず、最初の参照で評価します。current synthesisはbindingごとのfunctionと、それらをすべてcallするinitを作るため、init callの生成を変える必要があります。しかしcallを単に削除すると、storage、once guard、循環、failure retryの意味が欠けます。

MIR binding metadataへinitialization modeを加え、consumerがthunk/once cellを作る設計が考えられます。合成functionはvalue recipeとして再利用できます。module initはstorage登録だけを行うか空になります。source binding間の循環はlazy cycle errorとしてruntimeで検出するか、static dependency analysisで拒否します。

schema変更は実行意味に必須です。旧consumerがmodeを無視してeager評価すると観測可能な副作用が変わるため、defaultだけで互換にしません。V09 interpreter、V11 backend、debug stepping、module load failure、thread-safe onceを一緒に変更します。eager既定の旧artifactとlazy新artifactをcross-version matrixで検査します。

### P.3 stable expression IDを求めるtoolを追加する

現在のIDはvector push indexであり、前にnodeが一つ増えると後続がずれます。IDEやincremental cacheがeditを越えるstable IDを必要とするなら、current IDをその用途へ流用しません。source span、syntax node identity、owner、kind、content hash等から別のstable keyを設計します。

spanだけでは同一spanの複数lowered nodeとtext insertionに弱いです。content hashだけでは同形nodeが衝突します。syntax treeのgreen node IDやpathを使う案があります。MIR local IDはdense indexとして残し、debug/qualified metadataへstable keyを追加する方がconsumer性能を保てます。

artifactを跨ぐkeyならhash algorithm、salt、module identity、schema versionを固定します。privacy上、source内容hashの露出も検討します。testでは、前方への無関係な宣言の追加、同形の式二つ、rename、format-only edit、desugaring変更について、stableとinvalidatedのどちらを期待するかを分類します。

### P.4 match planをoptimizerの正本にする

current planはpattern summaryであり、OR wildcardをalwaysとしないなど完全なdecision treeではありません。optimizerが正本としてbranch削除に使うなら、summary semanticsを強化するか、別のverified decision tree型を作ります。report用hintとcodegen authorityを同じstructにしません。

decision treeはarm/guard source order、binding scope、partial active effect、regex failure、defer/handler boundaryを保存する必要があります。typecheckerのexhaustiveness証明と連携し、unreachable削除は証明付きで行います。未知patternは保守的なfallbackにします。

shared wireへoptimized planを出すか、consumerが再構築するかを決めます。producer planをauthorityにするとschemaがoptimizer algorithmへ結び付きます。consumer再構築ならartifactはsemantic patternだけを正本にできます。performanceとcontract安定性のtrade-offです。

### P.5 schema 0.3へ移行する

0.3でexpression-level dict refsとconductor metadataを共有型へ加えると仮定します。まず0.2 readerへ0.3 writerの出力を送らないrelease順を決めます。consumerへ0.2/0.3 dual readerを先に配り、producerを後で切り替えるか、monorepo同時releaseとartifact cache invalidateを行います。

classifierを単にcurrent 0.3へ変えると0.2を拒否します。dual readerならparse resultにversionを持たせ、0.2 payloadを明示的にmigrationして0.3 internal型へ変換します。欠落したdict refsをfunction-levelから再構成できるか、conductor metadataをunknownにするかを定めます。再構成不能なら0.2の該当機能を拒否します。

writerは一時期0.2出力optionを持てますが、新しい意味をlossなく表せる場合だけ許します。downgradeでdict refsを捨てるのは危険です。X0003のfuture rejection trace、old rejection tests、producer/target定数、docs、cache keyを更新します。0.2、0.3、0.4、foreign、malformedのmatrixを作ります。

### P.6 debug pathからworkspace情報を完全に除く

privacy要件としてrelative pathも出したくないなら、source tableにlogical module pathとcontent hashだけを持つ案があります。debuggerがsourceを探すには別のlocal remapping tableが必要になります。artifact portabilityは上がりますが、source discoveryが難しくなります。

compiler invocation時にpath remap ruleを受け取り、artifactへremapped virtual pathを入れる一般的な方法もあります。rule自体にprivate prefixを残しません。二つのmachineで同じlogical workspaceから同じpayloadが生成されることを確かめるtestを置きます。symlink/canonicalizationの順序を決め、remap後にcanonical absoluteへ戻しません。

debug schema 0.1のpath fieldの意味が変わるならversionを上げます。main MIR schemaはdebug payloadをopaque optionalとして扱えるかもしれませんが、consumer negotiationを確認します。source unavailable時のdiagnosticはMIR ID/function名をfallback表示します。

### P.7 full wire validatorを導入する

untrusted artifactを安全に読むため、schema compatibility確認後にstructural validatorを置きます。module/function name重複、expr IDとvector位置、root range、child range、qualified key owner/ID、dict registry参照、pattern shape、native bits/address space、debug source refs、plugin refsを検査します。

validatorは全errorを集めるか最初で止めるかをresource limitを踏まえて決めます。巨大malformed graphでerrorを無制限に生成しません。path付きdiagnostic、stable error code、found/expectedを返します。panic、index operator、unchecked recursionを避けます。

frontend自身が生成したartifactにもdebug/test buildでvalidatorを通し、producer bugを早期検出します。consumerはtrusted flagで省略せず、file境界では常に検査します。fuzz testでpanic-freeとtime/memory limitを確認します。schema currentはvalidator免除の印ではありません。

### P.8 direct serdeを廃止する

internal moduleからJSONへ直接serdeする経路を明示的なshared projectionへ置き換えます。最初にgolden artifactを保存し、field-by-fieldの差を分類します。internal-only dict refs、optional defaults、enum rename、map orderが候補です。意図しない差を直し、意図した差にはschema/version判断を付けます。

projection errorはCLI diagnosticへ変換し、temporary outputを公開しません。どのfunction/expr ID/variantで失敗したかを含めます。pilot helperとfull helperでnative/pattern/effect変換を共有し、二つの意味実装がdriftしないようにします。

移行後もshared deserialize roundtripを行うself-check optionを持てます。serialize後の再読込はcostを避けるためrelease通常経路では省略しても、CIで実施します。contracts crateがfrontendへ依存しない方向を保ち、dependency cycleを作りません。

### P.9 parallel loweringを導入する

functionごとのbuilderは独立しているため並列化候補になります。しかし結果merge時のfunction順、qualified call BTreeMap、diagnostic order、module binding init順をstableにします。各input indexと結果をpairにして元の順へ並べます。共有mutable registryへworkerが直接書き込みません。

一関数内のexpression loweringを並列化するのはID postorderを壊しやすいです。子subtreeごとにlocal vectorを作ってoffset relocationする方法はありますが、qualified key、debug ID、dedupe同一IDを調整する必要があります。まずfunction-levelに限定する方が境界が明瞭です。

determinism testはthread count 1/2/多でJSON byteの一致を比較します。performance testは小関数多数と巨大一関数を分けます。parallel overhead、memory peak、panic cancellation、partial result cleanupも測ります。速度向上のためschemaやIDの意味を暗黙に変えません。

### P.10 Unknownを成功artifactから排除する

typed/MIR Unknownはrecoveryに有用ですが、実行artifactへ残すとconsumer policyが難しくなります。typecheck reportでは保持し、artifact publish前のvalidatorでrootからreachableなUnknownを拒否する二段設計が考えられます。unreachable Unknownを許すかも決めます。

diagnosticは元span、owner、kind pathを示し、parser/typecheckで既に出たprimary errorと重複しません。IDEのpartial MIRは別artifact kind/schemaにし、通常backend targetへ渡しません。shared `serde(other)` Unknownは未知wire tagの受皿なので、typed recovery Unknownとerror codeを分けます。

testはUnknownなしの正常系、reachable typed Unknown、unreachable residue、unknown shared tag、future schemaを分けます。すべてを同じ「unknown MIR」errorにすると、対処が違う原因を隠します。

## Q. 本文から導ける設計原則

第一の原則は、**変換境界にはloss budgetがある**ということです。すべての情報を無条件に運ぶ必要はありませんが、何を落とし、なぜconsumerに不要なのかを説明できなければなりません。actor specsやschemesは非搬送、async moveやconductor metadataは部分lossの候補です。無言のlossをdefault値で隠しません。

第二の原則は、**IDのscopeを型またはownerで表す**ことです。function-local indexをmodule-global IDとして扱いません。qualified key、debug location、error pathはownerと組み合わせます。将来stable IDが必要ならdense execution IDと分離します。

第三は、**syntax、structure、version、semantics、authorityを段階検査する**ことです。JSON parse、serde、schema classifier、graph validator、runtime policyは別関数・別errorでよいです。一つの`load()`へまとめても内部段階と公開抑止をtestします。

第四は、**producer reachable setとcontract expressivenessを区別する**ことです。shared Async/Awaitが存在してもcurrent producerはLambda/Performを作ります。pilotがcompositeを拒否してもfull contractはより広いです。enum一覧から実際のartifactを推測せず、constructorとintegration fixtureを読みます。

第五は、**derived planをsemantic source of truthへ昇格させない**ことです。match summary、debug metadata、qualified candidates、native writebackはいずれも元のtyped/MIR意味から派生します。最適化やconsumerがauthorityとして使うなら、不変条件とvalidatorを強化します。

第六は、**defaultの意味を一つにする**ことです。空集合が「要求なし」「未計算」「情報loss」の三つを兼ねると、consumerが安全に判断できません。Option、status enum、schema versionを使い分けます。conductor capabilityやdebug payloadが典型です。

第七は、**testのsetupが通らない層を明記する**ことです。shared型を直接roundtripしたtestはfrontend lowererを保証しません。internal fixtureからpilotへ投影したtestはtyped finalizerを保証しません。traceは広いですが、branch detailを保証しません。証拠を合成しても、それぞれの限界は消えません。

第八は、**fail-closedをsilent lossより優先する**ことです。未来schema、unsupported native option、非primitive pilot type、malformed graphを推測で続行しません。ただしdebug optional payloadのように安全に機能を縮退できる場合は、そのpolicyを明示します。

第九は、**determinismを言語意味と別に検査する**ことです。function/map orderが実行意味を変えなくてもartifact hash、cache、debug IDを変えます。module initやdictionary tagのように順序が意味を持つfieldもあります。stable collectionとmerge orderを選びます。

第十は、**薄いfacadeも契約、巨大matchも複数責務**と認識することです。二行の`semantics/mod.rs`はpublic pathを固定し、三千行規模の`mir.rs`はmodule construction、debug、projection、lowering、reportを持ちます。file単位で一つの説明深度を割り当てずsymbol responsibilityで読みます。

## R. 改訂時の差分読解手順

baseline commitから新commitへ本巻を改訂するとき、最初に対象四fileのdiffstatだけでなくpublic typeとmatch armのdiffを抽出します。field追加、variant追加、helper rename、serde attribute、constant version、test名を分類します。format-onlyの差分を除いても、順序変更がartifactへ影響する可能性は残ります。

次にfield ledgerを再生成します。`TypedModule`と`MirModule`の両定義、`from_typed_module`、driver post-processing、artifact writerを照合します。新fieldがdefaultだけで空になっていないか、削除fieldをconsumerがまだ読んでいないかを確認します。loss ledgerの各項目が解消、維持、悪化のどれに該当するかを記録します。

式variant diffでは、typed enum、lower_expr、kind label、collector、pilot、shared enum、consumer matchesを検索します。wildcardがある箇所を優先します。子再帰、ID順、common metadata、type normalization、debug locationを確認します。新desugaringなら元source metadataのlossを評価します。

schema constantが変わったらold/current/future tests、producer/target、cache fixture、traceを更新します。constantが変わっていなくてもserde shapeの意味変更があればversion判断をやり直します。version据え置きを「fieldがoptionalだから」だけで正当化しません。

focused testsを実行し、失敗時に本文へ合わせてtestを更新するのではなく、source意図とcompatibilityから期待値を判断します。metrics scriptは最後に実行しますが、文字数を満たすために同じ説明を反復しません。新source branch、failure、consumer影響、test assertionの説明に文章を使います。

Evidence reviewはpath/symbol/field型/branch条件/test resultを照合し、Reader reviewは中心質問へ到達できるか、用語が初出で説明されるか、一覧でなく状態変化を追えるかを見ます。二つを一枚にまとめません。技術的に正しくても読めない原稿、読みやすくてもsourceと違う原稿を別々に検出するためです。

## S. 結語——transportはcompiler意味論の一部である

型検査済みの意味が正しくても、transportでfieldを落とし、IDを誤り、schemaを曖昧にすれば後段のprogramは別物になります。したがってMIR wireは入出力の雑務ではなくcompiler意味論の一部です。module init順、defer LIFO、effect operation key、native operand tagは、実行が観測する意味を運びます。

同時にtransportはすべてのauthorityを持ちません。capability metadataは実行許可そのものではなく、match summaryは完全な証明ではなく、debug rangeはsource identityそのものではなく、ABI typeはmemory safety証明ではありません。それぞれが後段の検査・実装と組み合わさって初めて機能します。

Remlのsource codeを完全に理解するという目標は、全行を同じ長さで言い換えることではありません。`TypedModule`から`MirModule`へ至るbranchを読み、情報の生涯を追い、current sourceが保証することと保証しないことを区別し、変更時に破壊されるconsumerとtestを予測できることです。本巻はその意味で、frontendの終点とcompiler全体の中継点を一冊として解説したものです。

### 最後の実務メモ

実際の障害対応では、最初から三千行のlowererを通読し直す必要はありません。入力typed node、owner、期待root、artifact schemaという四点を固定し、該当branchから共通`push_expr`、module constructor、shared contract、consumerへ外向きに辿ります。値が消えたならfield ledger、順序が変ならID ledger、受理されないならcompatibility layer、実行だけ違うならconsumer semanticsへ切り分けます。この順序が、巨大なcompiler repositoryで推測を増やさず調査を収束させます。

変更を提出するときは、正常例のJSONだけでなく失敗例と非保証を説明します。新fieldがない旧artifact、新fieldを無視する旧consumer、不正ID、未知variant、未来schemaを想像し、どこで止めるかを書きます。source comment、contract doc、test名、技術書本文が同じ境界を指していれば、次の実装者はコードの挙動をreverse engineeringし直さずに済みます。

そして、空のfieldやUnknownを見つけたとき、ただちに埋めるのでも削除するのでもなく、その値のownerとauthorityを問います。compile-timeだけの証拠か、runtimeに必須の意味か、debug表示か、移行用の互換余地かによって正しい処置は変わります。MIR設計の品質はfield数ではなく、各fieldの生成者、意味、利用者、default、version、検証法が説明できるかで測られます。

この確認をpull requestのたびに繰り返せば、typed表現、内部MIR、共有wire、consumerの四者は偶然ではなく検証可能な契約として同期し続けます。

### Static Traits v1追補: witnessと依存code wire

Typed/MIR witnessはschema、proof identity、impl identity、substitution、nested witness、method/const/type slotを保持します。call全体へproof集合を置くだけでなくobligation slotとsource argumentの対応を保存します。package境界では`reml.trait-environment/3`が意味契約、`reml.trait-code/1`が実行MIRを担い、code artifactのenvironment hash、MIR schema、code hashを検証します。dependency functionはpackage namespaceへ変換し、root `main`をartifactからexportしません。
