# V09: 共有MIRを安全に実行する——interpreter、resource、debug stateの完全解説

> **2026-09-21 current差分:** 公開実行は `Machine::execute_execution_graph` が検証済み `ExecutionGraph` を受け取る。旧専用executor/CLIは廃止対象であり、成功・failure・cancel・cleanupのoracleは通常 `plan.run` 経路を使う。

## 1. transportの終点から実行の始点へ

V08の終点には`frontend-mir/0.2`のJSON artifactがあったということです。schema、producer、target contractを持ち、各functionは式ID graphを所有します。しかし、正しいheaderを持つJSONを読めたことと、安全に評価できることは同じではありません。IDが重複する、子参照が存在しない、graphが循環する、raw pointerやLLVM IRがdead branchに隠れる、standard operation IDが偽造される、といった入力はserdeだけでは排除できません。

MIR interpreterは、この空白を埋めるconsumerです。`ExecutableMirProgram::load_json`がtransportを実行可能programへprelinkし、`Machine`がmodule binding、call frame、local/global slot、effect handler、host state、resource usage、debug stateを所有して評価します。最終結果は単なる値ではなく、exit status、stdout/stderr、diagnostic、resource usage、trace、breakpoint snapshot、profile、interpreter versionを持つ`InterpreterOutcome`になります。

```mermaid
flowchart LR
  J["MIR JSON"] --> L["load / validate"]
  L --> P["ExecutableMirProgram"]
  P --> M["Machine"]
  M --> V["value / control"]
  M --> R["resource usage"]
  M --> D["debug / trace"]
  V --> O["InterpreterOutcome"]
  R --> O
  D --> O
```

本巻でいう**interpreter**は、MIR命令を読みながら値を直接計算する実行機械です。LLVM machine codeを作らず、frontend parser/typecheckerも再実装しません。crate先頭commentが述べる通り、共有wire contractだけへ依存します。この独立性により、frontendとbackendの間にある意味を検査し、deterministic test engineとして使えます。

ただし「直接実行」は無制限な信頼を意味しません。loaderは対応外variantをfail-closedに拒否し、Machineはstep、call depth、allocation estimate、wall time、cancellationを検査します。host accessはNormal、Deterministic、Denyに分けます。debuggerはlocalを表示するが条件式でprogram stateを変更しません。安全性は一つのif文でなく、load、preflight、safe point、host gate、cleanup laneの組合せから生まれます。

## 2. crateの公開面とsupport inventory

interpreter crateはlocal dependencyとして`reml_contracts`だけを持ち、serde/serde_jsonでwireを読みます。production featureやtarget cfgはないです。公開面の中心は`ExecutableMirProgram::{load_json, run, entry_arity, debug_info, run_config}`、`InterpreterOptions`、`ResourceBudget`、`MirValue`、debug controller、ID helperです。execution crateのengine adapterはV10の責務なので、本巻ではこのcrate APIの内側に留まります。

<a id="mir-interpreter-machine"></a>

`MIR_VARIANT_INVENTORY`はwire expression variantへPractical、ExperimentalUnsupported、NativeUnsupportedを付けます。これはsupport状況をmachine-readableにする試みです。scalar、block、closure、match、call等はPractical、async/effect群はExperimentalUnsupported、unsafe/inline asm/LLVM IRはNativeUnsupportedと記録されます。

ここには重要なcurrent-source上の差があります。preflightはAsync/Await、Unsafe、InlineAsm/LlvmIr、Unknownを拒否するが、PerformCall、Handle、Resume、EffectBlockを拒否しません。evaluatorにはこれらeffect branchの実装があります。したがってinventoryのeffect四項を「loaderが必ず拒否する」と説明してはいけません。ラベルは公開inventoryの宣言であり、実reachable behaviorはpreflightとevaluatorを照合して決めます。この差はcharacterization testと設計判断が必要な非同期です。

```mermaid
flowchart TB
  I["MIR_VARIANT_INVENTORY"] --> S["declared support label"]
  W["wire expression"] --> F["preflight_variants"]
  F --> E["eval_expr_kind"]
  S -. "not always identical" .-> E
```

<!-- walkthrough -->
### Walkthrough 1: supportを三箇所で確認する

あるvariantが使えるか調べるとき、inventory entry、`preflight_variants`、`eval_expr_kind`の三箇所を読みます。Asyncはinventory experimental、preflight拒否、evaluatorもerrorで一致します。PerformCallはinventory experimental unsupportedだがpreflightを通りevaluatorがhandler探索を行います。InlineAsmはnative unsupportedでload時拒否します。一つの表だけを正本にしません。

## 3. wire envelopeを内部programへ変える

loader専用`MirProgramWire`はflattenした`MirEnvelopeHeader`、run config、debug、plugin bootstrap、functions、active patterns、module bindings、externsをdeserializeします。defaultを持つvectorやOptionはJSON欠落を構造上受けられます。しかしload後の意味検査が欠落や空集合を拒否する場合があります。V08で見た「deserializeとacceptanceの分離」がconsumer側に具体化します。

```rust
struct MirProgramWire {
    header: MirEnvelopeHeader,
    run_config: Option<JsonValue>,
    debug: Option<MirDebugInfo>,
    plugin_bootstrap: Vec<MirPluginBootstrap>,
    functions: Vec<MirFunctionEnvelope<MirWireExpr>>,
    active_patterns: Vec<MirActivePatternEnvelope<MirWireExpr>>,
    module_bindings: Vec<MirModuleBinding>,
    externs: Vec<JsonValue>,
}
```

`load_json`の拒否順は診断を理解するうえで重要です。まずserde JSON decode、次にheader compatibility、producer存在/name、target存在/name/version、extern、plugin bootstrap、function重複/empty/prelink、active pattern prelink、whole-program preflightです。前の検査で止まれば後ろの不正は報告されません。入力一つにつきprimary failureを安定させる順序です。

```mermaid
flowchart TB
  A["bytes"] --> B{"JSON decode"}
  B --> C{"schema compatible"}
  C --> D{"producer / target"}
  D --> E{"extern / plugin empty"}
  E --> F{"functions nonempty/unique/prelinked"}
  F --> G{"active patterns prelinked"}
  G --> H{"variant/operation preflight"}
  H --> I["ExecutableMirProgram"]
```

<!-- walkthrough -->
### Walkthrough 2: malformed JSON

閉じbraceのないbytesを渡すとserde errorを`execution.mir.control_invalid`へ包み、messageに`malformed MIR JSON`を付けます。schema classifierへは進みません。mutation fuzzの多くはこの入口で通常の`Err`になります。成功条件はartifact受理ではなくprocessがpanicしないことです。

<!-- walkthrough -->
### Walkthrough 3: schema、producer、target

未来schemaは`execution.mir.schema_unsupported`になります。schemaがcurrentでもproducer field欠落またはnameが`reml-frontend`以外ならcontrol invalid、target欠落または`reml-backend-mir/0.2`以外もcontrol invalidです。schemaとtarget contractはversion軸が別であり、片方だけcurrentでも足りないです。

<!-- walkthrough -->
### Walkthrough 4: externとplugin bootstrap

extern vectorが一件でもあれば`execution.mir.ffi_unsupported`、plugin bootstrapが一件でもあれば`execution.mir.variant_unsupported`でloadを止めます。entryから到達するかは問いません。MIR engineにはtarget-aware FFI/plugin lifecycleがないため、dead itemとして無視せずwhole artifactを拒否します。

## 4. function prelinkはgraph validatorである

各functionはwire envelopeと`expr_indices: HashMap<usize, usize>`を持つ`ExecutableFunction`になります。wire IDはvector indexと同じとは限らないため、mapを作ってO(1) lookupします。prelinkはtype label空欄、duplicate expression ID、unresolved body、全child reference、cycleを検査します。

```mermaid
flowchart LR
  W["wire expr vector"] --> X["id -> vector index"]
  X --> R["root/body exists"]
  X --> C["all references exist"]
  C --> Y["DFS cycle detection"]
  Y --> E["ExecutableFunction"]
```

`expr_references`は全wire variantからchild IDを列挙します。blockではstatement、tail、defers、defer_lifo、handlerではtargetと全entry body、nativeではoperand IDsまで含みます。実行非対応variantもgraph検査対象になります。これによりunsupported diagnosticを出す前にdangling graphを受理しません。

cycle detectionは`visiting`と`done`の二集合を使うdepth-first searchです。現在の再帰closureはexpression graphのback edgeでなくslot self-referenceとして実現されるため、wire graph cycleはinvalidです。意味上の再帰と構造上のcycleを区別します。

<!-- walkthrough -->
### Walkthrough 5: duplicate ID

expr vectorにID 3が二つあれば、mapへの二度目insertが既存値を返し`execution.mir.control_invalid`になります。後勝ちで一方を隠しません。bodyが3でもどちらを指すか曖昧になるため、実行前拒否が必要です。

<!-- walkthrough -->
### Walkthrough 6: dangling rootとchild

body IDがmapにない場合は`execution.mir.expr_unresolved`でfunction名とIDを示します。binaryのleft/right、callのcallee/arg等がない場合は該当owner expressionへfunction、expr ID、spanを付けて同codeを返します。root欠落とchild欠落はmessageが違います。

<!-- walkthrough -->
### Walkthrough 7: cyclic graph

block ID 0のtailが自分0を指すartifactではDFS中の`visiting.insert(0)`が二度目にfalseとなりcontrol invalidになります。dead expressionのcycleも全exprを起点にvisitするため拒否します。rootから到達する部分だけを検査するvalidatorではありません。

### 4.1 active patternをfunctionへprelinkする

active pattern envelopeのexecutable bodyは、通常function vector末尾へ`__active_pattern__{name}`というprivate functionとして追加されます。return typeは`active_pattern_result`、async/unsafe falseとして包み、同じprelinkを通します。同時にnameから元envelope、そしてfunction index/kind/return carrierへの二mapを作ります。

これはV08のproducer synthesisとは別のconsumer-side adaptationです。active pattern callを通常call stackで評価しながら、partial/totalとreturn carrierをpattern matcherが参照できます。通常function name tableへ合成active nameを入れるのではなく、専用index mapを使います。

<!-- walkthrough -->
### Walkthrough 8: partial active pattern

pattern matcherがActiveを見つけると専用mapからfunction index、Partial/Total kind、carrierを得ます。valueを一argumentでcallし、結果をcarrier規則でpayloadまたはmissへ変えます。未解決nameは`execution.mir.function_unresolved`になります。通常の静的pattern matcherはActiveをunsupportedとし、runtime専用branchだけがcallします。

## 5. whole-program preflightはdead codeも見る

programを構成した後、`preflight_variants`は全functionの全exprを走ります。pointer型、runtime call ID、standard API IDのname/ID整合、async/native/unsafe/unknown variantを検査します。entrypointやcontrol-flow reachabilityは考慮しません。dead branchにLLVM IRが一つあってもloadを拒否します。

この保守性は「実行しないから安全」という推測を排除します。将来optimizerやinputでbranchが変わるかもしれず、unsupported valueがdebug/closure経路から参照される可能性もあります。practical subset artifact全体が対応範囲内であることをload時に保証します。

```mermaid
flowchart TB
  P["all functions / all exprs"] --> T{"pointer type?"}
  T --> R{"runtime_call_id?"}
  R --> S{"std_api_id canonical?"}
  S --> U{"unsupported kind?"}
  U -->|no| OK["preflight pass"]
  T -->|yes| X["reject"]
  R -->|yes| X
  S -->|no| X
  U -->|yes| X
```

runtime call IDはshared manifestに存在してもExperimental async subsetとしてvariant unsupported、存在しなければoperation unresolvedになります。standard API IDはIdentifier自身またはCallのcallee identifierからnameを得て、canonical hashと登録operation名の双方を確認します。既知nameに偽IDを付けても拒否します。

<!-- walkthrough -->
### Walkthrough 9: forged StdApiId

callee nameを`std.time.now`、IDを1に偽造します。nameがregistered一覧にあっても`StdApiId::from_canonical_path`と一致しないため`execution.mir.operation_unresolved`になります。文字列だけを信用してhost timeへdispatchしません。

<!-- walkthrough -->
### Walkthrough 10: dead native branch

condition falseのthen branchへLLVM IRを置き、elseに0 literalを置きます。通常評価ならnative branchへ入らないが、preflightは全exprを走り`execution.mir.native_unsupported`でloadを止めます。unsupported fixtureとunit testがこのfail-closed性を固定します。

### 現行補足――RIECH現行版追補

MIR engineはdynamic/native FFIを実行せず、未到達分岐を含むprelinkで`execution.mir.ffi_unsupported`へfail-closeします。AOT subprocessのcrash、timeout、非0終了、bounded outputは別termination/capture fieldへ正規化し、MIRへ暗黙fallbackしません。

## 6. 値、slot、closureのmemory model

`MirValue`はUnit、Bool、signed/unsigned integer、Float、Char、String、Tuple、Record、Array、Constructor、Parser、ParserMethod、Closureを持ちます。pointer/native objectはないです。これはpreflightのraw pointer拒否と整合します。integerはi128/u128で保持し、wire type labelに応じた幅検査は演算/cast helperが行います。

`display()`はoutcome、diagnostic、debug localを人間可読にします。Float NaNは明示`NaN`、recordはBTreeMap順、closureはfunction/generationを表示します。`estimated_bytes()`はallocation budget用の概算で、実Rust heap size、共有slot、Rc overhead、解放を正確に測るものではありません。

```mermaid
flowchart LR
  V["MirValue"] --> S["Slot = Rc<RefCell<Value>>"]
  S --> L["frame locals"]
  S --> G["globals"]
  S --> C["mutable closure captures"]
```

`Slot`は`Rc<RefCell<MirValue>>`です。Rcは同じcellを複数ownerが共有し、RefCellはruntime borrow check付き内部可変性を与えます。mutable captureは元local slotをcloneしidentityを共有します。immutable captureは値をcloneして新しいslotに置きます。この差がclosureから外側変数へassignmentを反映するかを決めます。

`ClosureValue`はfunction index、body ID、parameter名、capture slot map、generationを持ちます。PartialEqはcapture内容を比較せずfunction/body/params/generationを見ます。同じlambdaを二回評価すればgenerationが違い、別closureとして区別されます。

<!-- walkthrough -->
### Walkthrough 11: immutable capture

outer `x=1`をimmutable captureするlambdaを作ります。capture時にslotの値をcloneして新cellへ入れるため、後でouter xが変わってもclosure側はsnapshotを読みます。型だけでなくcapture.mutable booleanがmemory behaviorを決めます。

<!-- walkthrough -->
### Walkthrough 12: mutable capture

mutable xをcaptureする`inc` closureを二回呼びます。environmentにはouterと同じRc slotが入り、assignmentが1→2→3と更新され、最後にouter xを読むと3になります。unit testはこのslot identityを具体MIRで保証します。

### 6.1 recursive parser value

`ParserValue::Recursive`も`Rc<RefCell<Option<Box<ParserValue>>>>`で自己参照可能なhandleを作ります。Located、Value、primitive parser、Or/Then/Map/AndThen、token/keyword/comment等を値として合成します。これはfrontend parser crateそのものではなく、MIR standard library operationを評価する小さなparser runtimeです。

## 7. Machineが所有する実行state

`Machine`はimmutableなprogram参照とowned options、frame stack、global slots、resource usage、開始時刻、trace、breakpoint snapshots、stdout/stderr、closure generation、cleanup flag、active effect handler stack、次handler IDを持ちます。一回の`run`ごとに新しいMachineを作るため、globals、usage、deterministic random stateの変更はrun間で共有されません。program prelink結果は再利用できます。

```mermaid
flowchart TB
  M["Machine"] --> F["frames"]
  M --> G["globals"]
  M --> U["usage / started"]
  M --> H["host options"]
  M --> D["trace / breakpoints / controller"]
  M --> E["effect handler stack"]
  M --> O["stdout / stderr"]
```

`Frame`はfunction index、local slot map、current expr IDを持ちます。call時にpush、return/error後にpopします。diagnostic stackは残っているframeから作るため、どの地点でattachするかが重要です。`run`最上位はerrorへstackをattachしてoutcomeへ入れます。

`Flow`はContinue、Return、Propagate、EffectAbort、Resume、Panicを表す内部control algebraです。通常Rust error `MirDiagnostic`にもprivate `control` fieldがあり、closure/function boundaryを越える際の特殊transferを運ぶことがあります。公開serializationではcontrolをskipするため、内部制御tokenを利用者diagnosticへ漏らしません。

<!-- walkthrough -->
### Walkthrough 13: runのoutcome

module binding初期化後にentryをlookupしcallします。成功値がInt/UIntでi32に入ればその値がexit status、Unitなら0、その他も0になります。失敗時はvalue/exitなし、diagnosticありとなります。stdout/stderr、usage、trace、breakpointsは成功/失敗どちらでも返るため、途中の観測を失いません。

### 現行補足――RACPEH現行版追補: 非同期値・生存期間・観測event

<!-- book-anchor:racpeh-v09-async-state-lifecycle -->

MIR interpreterはFutureを未実行計算、Taskをtask tableのhandle、TaskScopeをchild registryとして保持します。`Future.map`はdrive時一回、`join_task`はhandle一回、二重joinはInvalidTaskStateです。scope operationはscope ID、task ID、phase、reason、pending countをeventへ付け、cancel/join後のpending zeroを公開test reportから確認できます。

streamはsource、bounded buffer、demand、drop数、high-water、completion、closed stateを持ちます。`request`はitems/dropped/pending/completed/max_bufferedを返します。channelはcapacity、FIFO、open-empty、closed-emptyを区別します。actorはinit/handlerを保持し、tell/ask/ask_withごとにhandler Futureを一度だけdriveします。これらは値0や黙示成功へ潰しません。

## 8. module bindingをentryより先に評価する

`initialize_module_bindings`はartifactのbinding vector順に合成functionを名前lookupし、引数なしでcallし、戻り値をglobal slotへ入れます。V08でproducerが作った`__reml_module_binding__*`をconsumerが実際に評価する地点です。producerの`__reml_module_init` functionを直接entryとして呼ぶのではなく、binding metadataをloopする経路です。

```mermaid
sequenceDiagram
  participant M as Machine
  participant B as binding function
  participant G as globals
  participant E as entry
  M->>B: call with []
  B-->>M: value
  M->>G: name -> Slot(value)
  M->>E: call args
```

binding functionが未解決ならentryを実行せずfunction unresolvedを返します。途中bindingが失敗したとき、先行globalはMachine内に残るがrunは失敗outcomeへ進みMachineは破棄されます。transactional rollback APIはないが、run単位のstate isolationにより次runへ部分初期化が漏れません。

<!-- walkthrough -->
### Walkthrough 14: binding二件

binding `a` functionが1、`b` functionがa+1を返すなら、aをglobalへ入れた後にbをcallする必要があります。lookupはcurrent frame localを先に見るかglobalsを後に見る規則を確認します。vector順がdependencyを支えます。binding metadata順をsortすると意味が変わり得ます。

## 9. call frameとarity

`call_function`はまず現在frame数がmax call depth以上かを検査し、次にparameter数とargument数のexact一致を要求します。varargs fieldがwireにあっても、この関数はparams lengthだけを比較します。したがってvarargs実行supportはcurrent codeから保証できません。一方、dictionary hidden argumentはV08のloweringでcallee parameterとcaller argumentの双方へ同じ順序で具体化され、E010〜E012の第一級境界を含む回帰でarity一致を固定します。

parameterとargumentをzipして新slotへ入れ、frameをpushし、peak depthを更新し、Call traceをemitします。body評価後Return traceをemitしframeをpopします。Flow Continue/Return/Propagateは値へ収束するが、EffectAbort/Resumeはprivate controlを持つdiagnosticへ包み、上位handler境界へ運びます。Panicはそのままerrorになります。

<!-- walkthrough -->
### Walkthrough 15: arity mismatch

一parameter functionへ引数なしまたは二件でcallすると`execution.mir.control_invalid`になり、messageへexpected/gotを出します。typecheck済みartifactでもhidden parameterや手編集で不整合があり得るため、consumerが再検査します。余分argumentを捨てません。

<!-- walkthrough -->
### Walkthrough 16: call depth 0

entry call前にframes length 0、limit 0なので`>=`が成立し、bodyを一式も評価せずbudget exhausted `call_depth`になります。max_stepsとは別dimensionだがstable codeは同じでmessageが区別します。

### 現行補足――Cycle 3追補: wireに存在する機能とengineが実行できる機能を分ける

`MirFunctionEnvelope`には`varargs`があります。しかし`Machine::call_function`のframeは固定長`params`と引数を一対一で束縛し、余剰引数の型、配置、参照方法を持ちません。旧loaderはこのflagを無視してloadを成功させたため、wire上の機能がengine到達性を偽っていたということです。

現行`ExecutableMirProgram::load_json`はprelink前に`varargs=true`を検出し、`execution.mir.variadic_unsupported`を返します。これはvariadicを実装したという意味ではなく、未実装を通常のarity mismatchへ遅延させない修正です。fixed arityの17 unit testとunsupported fixtureを同時に通すことで、拒否範囲を必要以上に広げていないことを確認します。

## 10. eval_exprは各nodeの安全な外枠である

`eval_expr`はsafe point、ID lookup、current frame更新、breakpoint判定、Enter trace、kind評価、private control unpack、Leave traceを順に行います。各variant branchがbudget/debug処理を個別に忘れないための共通wrapperです。childを評価すると再びwrapperへ入りstepを数えます。

```mermaid
flowchart TB
  E["eval_expr(id)"] --> S["safe_point"]
  S --> L["lookup + current_expr"]
  L --> B["maybe_breakpoint"]
  B --> N["emit Enter"]
  N --> K["eval_expr_kind"]
  K --> C["unpack private control"]
  C --> X["emit Leave"]
```

`value()`は`eval_expr`を呼び、Continue/Return/Propagate等から値を取り出すときcontrol semanticsを保ちます。expression vectorを先頭から全部評価するのではありません。rootから必要なchild IDを再帰評価するため、V08のpostorderはlookup効率/validationに役立つが実行順そのものではありません。

<!-- walkthrough -->
### Walkthrough 17: `20 + 22`

body block→tail binary→left literal→right literalの順にrecursive evalされます。vectorがliteral, literal, binary, blockのpostorderでも、Machineはbody ID 3から辿ります。各nodeでstepが増え、literal/結果のallocation estimateが加算され、最終value表示42、exit status 42になります。

## 11. scalar、control、accessを評価する

literalはJSON valueを`MirValue`へparseし、`allocate`を通します。identifierはlocal/global slot、function/std operation callable、constructorの順に解決します。callable functionは`@callable:name`というString sentinelで表される経路があり、call branchがこれを再解決します。未知identifierはfunction unresolvedです。

binaryは`&&` falseと`||` trueをshort circuitし、rightを評価しません。他のoperatorは両値を得てtype label付き`binary` helperへ渡します。integer演算はcheckedでoverflowをprogram panicへします。if/while conditionはBoolを要求し、違えばtype contract missingです。

castはtarget幅とsignednessを検査し、0-bit integerを拒否し128-bit境界を安全に扱います。formatはtemplateとargsを評価し、許可spec、placeholder数、型を検査します。field/tuple/indexは欠落・範囲外をprogram panic、target型不一致をtype contract missingへ分けます。String indexはbyteでなく`.chars().nth(index)`なのでUnicode scalar単位です。

<!-- walkthrough -->
### Walkthrough 18: short circuitとbudget

`false && expensive()`ではleft literalとbinary wrapperは評価されるがright callへ入りません。step usage、host operation、traceにもrightは現れません。preflightはright subtreeをload時に検査するため、rightにunsupported nativeがあればshort circuitでもloadを拒否します。validation reachabilityとruntime evaluationを分けます。

<!-- walkthrough -->
### Walkthrough 19: array/string index failure

indexをInt/UIntからusizeへ変換し、Arrayはelement、StringはUnicode charを返します。negative、巨大値、非integerはtype contract missingまたはconversion失敗、範囲外はprogram panicになります。同じ「index error」でもartifact type contract違反とprogram data failureを分けます。

## 12. block、binding、assignment、defer

blockはstatementをsource順に評価します。Letはinitializer valueを得てpattern matchし、bindingsをcurrent frameへ入れます。typed Let/Varの違いはwire statementのmutable fieldにあるが、slot自体はどちらもRefCellです。assignmentの許可はtarget lookup/validationで決まり、immutable binding enforcementがどこまであるかをsourceで確認する必要があります。

Defer statementはIDをruntime `deferred` vectorへ登録します。block wireには`defers`と`defer_lifo`もあります。cleanup orderは、defer_lifoが非空ならそれ、次にdefersのreverse、どちらもなければruntime登録列のreverseを使います。producer-provided orderを優先する三段fallbackです。

```mermaid
flowchart TB
  B["block"] --> ST["evaluate statements"]
  ST --> T["tail or Unit"]
  ST -->|"error/control"| C["cleanup"]
  T --> C
  C --> O{"defer_lifo present?"}
  O -->|yes| L["use it"]
  O -->|no| D{"defers present?"}
  D -->|yes| R["reverse defers"]
  D -->|no| RR["reverse runtime registrations"]
```

cleanupはnormal tail、Return/Propagate/EffectAbort/Resume/Panic、Rust errorのどれでも試みます。cleanup中にPanic flowが出ればerrorとして返します。cleanup_mode flagはsafe pointの通常budget/cancel checkを抑制し、すでに登録されたcleanupを完遂できるようにします。無制限cleanupを許すtrade-offもあるため、cleanup body自体が無限loopなら別問題です。

<!-- walkthrough -->
### Walkthrough 20: cancel後cleanup

mutable xを作り、deferでxを増やし、低いmax_stepsでtail前にbudget超過させます。block error pathはrun_cleanupへ入りCleanup traceをemitします。cleanup_mode中はsafe pointがbudgetを再度拒否せずdefer bodyを評価できます。outcome自体はbudget errorのままだがcleanup実行の証拠がtraceに残ります。

## 13. return、panic、propagate

Returnは任意valueまたはUnitを`Flow::Return`へします。Panicはargument displayまたは`panic`をmessageにし、function/expr/span付き`execution.program.panic`を作り、Panic traceをemitします。Rust panicを使わずlanguage-level flowとしてoutcomeへ収束させます。

PropagateはoperandがOk/Someなら第一payloadまたはUnitをContinueし、Err/Noneならconstructor全体をFlow::Propagateにします。名前末尾で判定するためqualified constructorにも対応するが、同じ末尾のuser constructorをどう扱うかは高リスク境界です。Result/Optionの型IDを構造的に検証するわけではありません。

<!-- walkthrough -->
### Walkthrough 21: nested letのErr

let initializerに`propagate Err(7)`を置きます。value helperはPropagate flowを通常値にせずblockを短絡し、function boundaryでPropagate valueを成功戻り値として収束します。後続literal 42は評価されずoutcome valueは`Err(7)`になります。languageの`?`相当をRust errorと混同しません。

## 14. closureとrecursion

Lambdaはcapture一覧をlookupし、mutableなら同slot、immutableならclone slotをenvironmentへ入れます。generationを増やし、現在function indexとbody IDを持つClosureをallocateします。call時はparameter countを検査し、capture mapへargument slotを追加した新frameでbodyを評価します。

Recはtargetを評価し、Closureならident名のplaceholder slotをcaptureへ入れ、そのslotを完成closure自身で置き換えます。expression graphにcycleを作らず、runtime value graphだけをself-referenceにします。prelink cycle detectorと両立する設計です。

```mermaid
flowchart LR
  L["lambda closure"] --> P["placeholder Slot(Unit)"]
  P --> C["capture self name -> Slot"]
  C --> W["write closure into same Slot"]
  W --> R["recursive call lookup"]
```

<!-- walkthrough -->
### Walkthrough 22: recursive count

lambda parameter n、n==0なら0、else self(n-1)+1をbodyにします。Recがself_fn slotを注入し、local countへbindします。call depthはentry、closure recursionごとに増え、depth 5なら5を返します。wire expression IDsはacyclicのままです。

## 15. matchとpattern state

matchはtargetを一度評価し、armをsource順に試します。pattern成功時、現在localsをclone保存し、bindingsとaliasを入れ、guardを評価します。guardがtrueならbodyへ進みます。falseならlocalsを保存状態へ戻し次armへ進みます。全arm不一致はlanguage panic `non-exhaustive match`になります。

```mermaid
flowchart TB
  T["target value"] --> A["next arm"]
  A --> P{"pattern matches?"}
  P -->|no| A
  P -->|yes| B["bind names + alias"]
  B --> G{"guard true?"}
  G -->|no| R["restore locals"]
  R --> A
  G -->|yes| E["evaluate body"]
```

tagged patternはwildcard、var、literal、tuple、record、constructor、binding、or、slice、range、regexを評価します。record fieldは存在するものだけを照合しrest metadataを直接使いません。constructor nameはqualified末尾同士を比較します。sliceはhead/tail、中央rest bindingを作ります。range比較はInt/Char、regexはregex engineでなくString `contains(pattern)`です。

<!-- walkthrough -->
### Walkthrough 23: guard rollback

第一armのpatternがxをbindするがguard false、第二armが別patternを使うcaseを考えます。guard false後にframe locals全体をsaved cloneへ戻すため、第一armのxは第二armへ漏れません。guard評価自身がmutable outer slotを変更した場合、locals map復元だけでslot内容までrollbackするかは別であり、side effect semanticsを確認します。

<!-- walkthrough -->
### Walkthrough 24: slice rest

Array `[1,2,3,4]`へhead `[a]`、tail `[d]`、rest `middle`をmatchするとa=1、d=4、middle=`[2,3]`をbindします。長さがhead+tail未満ならfailure、等しければ空middleになります。pattern vectorとvalue vectorのlengthはsequence helperがexactに検査します。

### 現行補足――RPB4I追補: trait dictionaryの実行oracle {#rpb4i-v09-trait-dictionary-oracle}

MIR interpreterのtrait回帰は「programが終了した」だけを見ないです。V04-E005はqualified methodへ到達したときだけ42を返し、generic multi-impl fixtureは異なるtarget用dictionaryを同じcalleeへ渡した結果として42を返します。辞書tag、match arm、callee parameterのどこかがずれればoracleが変わる構造にします。

missing、ambiguous、unknown tagは任意の実装へ進めません。通常sourceはfrontendの`typeclass.*`診断で止まり、破損または旧MIRの未知tagはvalidation failureへ落とします。interpreterが最後のarmを便利なdefaultとして実行すると、型検査の不確実性がruntimeの正常値へ化けます。positive oracleと「どのimplも呼ばれない」negative oracleを対にします。

## 16. effect handlerは動的stackを使う

PerformCallはargumentを評価し、effect qualified nameを`::`または`.`でeffect名とoperation名へ分けます。active handler stackを内側から逆向きに探し、effect名末尾とoperation entry名が一致する最初を選びます。なければ`execution.mir.effect_unhandled`です。

Handleはunique handler IDを発行してstackへpushしtargetを評価後popします。targetが同handler IDのEffectAbortならvalueをhandle結果にします。通常valueならreturn entryがあれば専用frameで処理します。operation bodyの最後parameter名が`resume`ならcontinuation markerを渡し、Resume flowならperform siteのContinue valueへ戻します。operation bodyが通常returnすればEffectAbortでhandler target全体を抜けます。

```mermaid
sequenceDiagram
  participant H as Handle
  participant T as Target
  participant P as Perform
  participant O as Operation body
  H->>H: push handler id
  H->>T: eval
  T->>P: perform argument
  P->>O: bind params/resume
  O-->>P: Resume(value) or return(value)
  P-->>T: Continue or EffectAbort
  T-->>H: flow
  H->>H: pop / optional return entry
```

inventoryはeffect群をExperimentalUnsupportedと記す一方、この実装経路は存在しpreflightを通ります。専用unit testが現在の16件に見当たらないなら、実装存在をproduction guaranteeへ過大評価しません。characterization testでresume/abort/nested handler/unhandledを固定すべきです。

<!-- walkthrough -->
### Walkthrough 25: resumeとabort

operation bodyが`resume 42`ならFlow::Resumeがperform側でContinue(42)に変わり、targetの残りを続けます。operation bodyが7を通常returnするならEffectAbort(handler_id,7)となり、対応Handleがtarget全体を7で終えます。handler IDが違うabortは外側へ伝播します。

### 現行補足――RFESH追補: early returnとhandler oracleを状態遷移で読む {#rfesh-v09-handler}

MIRのpropagateはsuccess payloadを次expressionへ渡し、None/Errなら現在frameのreturn pathへ短絡します。invalid flavorは実行時にResult扱いへ落としません。handlerではperformが最内matching handlerを選び、single-shot `resume(v)`がperform siteへ値を返します。resumeしないoperation clauseはhandler側の結果を作り、元のcontinuationを再開しません。

`handler_resume_nested.reml`のMIR oracleは49 step、peak depth 4、exit 0です。State側は42をresumeし、Except側は`Err("boom")`でabortします。単にprogram exitだけでなく両branchの比較をmainが行うため、意味に依存するoracleになります。索引はMIR validation、propagate execution branch、handler stack、continuation consumed flag、unhandled/invalid-resume outcomeです。

## 17. standard operationはIDとnameを二重検査する

callのcalleeにstd/runtime IDがあれば`call_operation`へ進みます。std APIではcallee identifier nameとIDからcanonical nameを得ます。`println`だけは`std.io.println`aliasへ正規化します。runtime call IDはpreflightで拒否済みです。operation nameがregistered一覧にあってもIDが一致しなければ実行しません。

registered operationはformat/parser/math/collections/time/io/environment/random/test tooling等を含みます。これを「標準ライブラリ全体」と呼んではいけません。interpreterがpractical subsetとして手書きdispatchする一覧です。新しいsurface APIがfrontendで解決しても、このregistryとbranchがなければoperation unresolvedになります。

<!-- walkthrough -->
### Walkthrough 26: `std.math.round_to`

identifierとcall双方にcanonical StdApiIdを付け、Float 12.345とprecision 2を渡します。preflightがname/IDを検証し、call branchがnumeric helperへdispatchします。argument型/arity不一致はtype contract missing、数値処理failureはprogram panicへ分けます。

### 現行補足――2026-08-24 RTDTIH実装同期

interpreter dispatchはV08-B001 `assert_snapshot`、V08-B002 `table_test`、V08-B003 `fuzz_bytes`、LSP value helper、DiagnosticBuilderを正準operation名で解決します。table callbackはrow identityとexpected/actualを、fuzz callbackはseed・budget・case identity・failure inputを保持します。snapshot missing/mismatch、table mismatch、fuzz property failure、builder二重finish、未知operationはstableな失敗としてreportへ返し、main未到達と実行後失敗を分離します。

実装基準コミット: `5f53bde5d9cb774ca762f833b98cdfb6430807cf`

### 現行補足――2026-08-24 RTUCEH追補――テキスト値・regex handle・境界失敗のdispatch {#rtuceh-v09-text-dispatch}

MIR interpreterはV07-B001〜B012が使うbyte長、scalar長、ASCII分類、Bytes構築／復号、正規化、casefold、書記素、表示幅、置換、regex options／compile／is_matchをnamed operationとしてdispatchします。各操作は`operation_count`へ加算され、fixtureは`main_executed=true`と値oracleを同時に検査します。

失敗を便宜的な空文字列やfalseへ変えません。invalid UTF-8、byte範囲、空pattern、regex syntax errorはMIRのResult値へ入り、sourceのmatch分岐が観測します。regex handleはcompile済み状態を表すため、pattern文字列へ戻して別の規則で再compileしません。MIR成功はruntime ABIやAOT／JIT／Wasmの同一実装を意味しません。

<!-- rfcpeh-current-edition-20260824 -->

### 現行補足――RFCPEH現行版追補: ADT操作とscoped I/O resource

<!-- book-anchor:rfcpeh-v09-adt-scoped-io -->

interpreterは`Option.*`と`Result.*`を大文字名の一般constructorとして扱わず、ADTのvariantとpayload数を検査して意味実行します。`Result.is_ok`は必ずBoolを返し、payload欠落や別の値種は`execution.mir.type_contract_missing`になります。これにより型検査成功と値モデル実装の分断を回帰テストで検出できます。

選定した`std.path`、flags、config、`std.io.with_reader`、`with_writer`、`copy`も公開MIR dispatchへ加わったということです。reader/writerは世代付きscoped handleであり、callback終了時に成功・失敗を問わず失効します。失効後の利用は型契約エラーであり、filesystem capability不足とは別の失敗です。Normal hostの環境値はCLIで明示したmapを優先し、ambient process環境へ暗黙fallbackしません。

<!-- racpeh-current-edition-20260825 -->

### 現行補足――RDEPETH追補: Plugin invokeとConductorを公開MIRで実行する {#rdepeth-v09-extension-interpreter}

interpreterは検証済みWASM pluginのload、entrypoint allowlist、payload、fuel/memory、trap、unloadを公開`Plugin.invoke`から実行します。Conductorは型付きbounded one-value channelと既存`Machine` budget/cancel stateを使い、決定的DAG順でnodeを進めます。cycle、型、capacity、入力、取消し、資源失敗でも開始済みresourceを逆順cleanupし、そのtraceをoracleにします。

## 18. host modeは再現性とauthorityを分ける

HostModeはNormal、Deterministic、Denyです。Deterministicは固定unix/monotonic time、xorshift風random state、virtual file map、environment mapをowned stateとして持ちます。Normalは実system time/file/environment/random相当へ接続し得るが、Const profileではtimeを拒否します。Denyはhost accessを拒否します。

`InterpreterOptions.capabilities`はtime、filesystem、environment、random等のoperation gateに使われます。HostModeが値を提供できてもcapabilityがなければ許可しない経路を確認します。frontend metadataではなくrun optionsがruntime authorityです。

```mermaid
flowchart TB
  O["std host operation"] --> C{"capability present?"}
  C -->|no| D["execution.capability.denied"]
  C -->|yes| H{"HostMode"}
  H -->|Deny| D
  H -->|Deterministic| V["virtual state"]
  H -->|Normal| OS["host OS"]
```

traceにはHostOperation kindとoperation detailを出すが、environment value等のsecret payloadを入れません。deterministic testは二runのvalue/trace一致と、serialized traceにsecret valueがないことをassertします。再現可能性とredactionを同時に保証します。

<!-- walkthrough -->
### Walkthrough 27: deterministic environment

capability `environment`、virtual map `SECRET_TOKEN -> redacted-value`を与え`std.system.environment.get`を二回別runします。両valueは`Some(redacted-value)`、traceは等しいです。しかしtrace JSONはvalue文字列を含みません。host stateはoptions cloneごとに初期化されます。

<!-- walkthrough -->
### Walkthrough 28: Deny mode

Default optionsはHostMode::Denyかつcapability空です。時刻、environment、file、random operationは成功しません。純粋scalar programは動きます。安全なdefaultとは、host accessを暗黙許可せずcallerがprofile/capability/modeを明示することです。

### 現行補足――RNDPECH追補: portable valueとhost resourceを分ける

MIR interpreterはURLをrecord、JSONをtagged value、SchemaとMigrationPlanを構造値として扱います。URLはscheme/ASCII hostの正準化とpercent tripletを検証し、JSONは有限number、escape、決定的object key順を守ります。Schema callbackはUnit返却を要求し、schema名不一致を`migration.schema.name_mismatch`へします。

host socket handleはこのsliceへ導入しません。HTTP/TCP/UDP operationはcanonical IDを保持したunsupportedでfail-closeし、native runtimeのresource stateをMIRの架空handleで代用しません。

## 19. resource budgetは四次元とcancelを持つ

`ResourceBudget`既定値はsteps 1,000,000、call depth 256、allocation estimate 256MiB、wall time 30秒です。`ResourceUsage`はsteps、peak call depth、cumulative allocation bytesを返します。wall elapsedはoutcome fieldにないです。cancelは共有`Arc<AtomicBool>`で外部から設定できます。

```mermaid
flowchart LR
  S["safe_point"] --> ST["steps"]
  S --> W["wall time"]
  S --> C["cancellation"]
  F["call_function"] --> D["call depth"]
  A["allocate"] --> B["allocation bytes"]
  ST --> E["budget diagnostic"]
  W --> E
  C --> E
  D --> E
  B --> E
```

safe pointはcleanup modeでなければstepを増し、max steps、cancel、wall timeを検査します。allocationはvalueのestimated bytesを累積し上限と比較します。値がscopeを抜けても減らないため、これはlifetime peak heapでなくrun中の割当量に近いです。usage field名`allocation_bytes`をlive memoryと誤解しません。

全budget超過とcancelはcode `execution.mir.budget_exhausted`へ収束します。messageは`resource budget exhausted: steps/call_depth/allocation/wall_time`または`execution cancelled`で区別します。automationはcodeだけでなくstructured dimension fieldがない点を考慮します。

<!-- walkthrough -->
### Walkthrough 29: max_steps=0

entry call frameをpushした後、最初のbody `eval_expr`のsafe pointでstepが1になりlimit 0を超えてbudget errorになります。breakpointやliteral評価へ進みません。call depth 0はさらに前のcall_functionで止まるため、同じprogramでも最初の観測点が違います。

<!-- walkthrough -->
### Walkthrough 30: allocation 0

literalをparseしてallocateしようとするとestimated bytesを加算し、0上限を超えてerrorになります。Unitのestimateは0なのでUnitだけなら境界動作が異なる可能性があります。budget testはInt literal等、正のestimateを持つ値を使います。

### 現行補足――Cycle 4追補: 小さなVMにも停止予算を持たせる {#cycle4-v09-vm-budget}

runtime DSLの`VmCore`は本巻の主interpreterより小さいが、bytecode、frame、instruction pointer、callbackを持つ以上、同じ停止性の問いがあります。旧`run`は`state.finished`になるまでloopし、exec callbackがinstruction pointerを戻し続ければ終了条件を持たなかったということです。

現行`VmRunOptions`は既定1,000,000 stepと共有cancel flagを持ちます。loop先頭でcancelを確認し、実行済みstepが上限へ達したら`ResourceExhausted`を返します。cancelは`Cancelled`であり、通常のruntime failureやcallback panicと区別されます。上限値はwall clockではないためmachine速度に依存せず、同じbytecodeとcallbackなら同じ地点で停止します。

trace callbackもraw trait-object pointerから安全な`&mut dyn FnMut`の再借用へ変わったということです。run loopは各stepでtraceを一時的に借り、step終了時に返します。panic isolation、`vm.trace` identity、`abort-operation` policyは維持されます。安全な借用へしたこととpanicを握り潰さないことは両立します。

resource testはcallbackがframeのinstruction pointerを0へ戻すfixtureを使い、3 stepで有限に失敗します。cancel済みflagは最初の命令前に停止します。debuggerやtraceを有効にした時だけbudget消費が変わる設計にはしていないので、観測機能を足してもprogram stepの主oracleを維持できます。

## 20. traceとbreakpointは評価意味を変えない

TraceEventはsequence、kind、function、expr ID、span、detailを持ちます。kindはEnter/Leave/Call/Return/Breakpoint/HostOperation/Cleanup/Panicです。traceはdebug.traceがtrueの場合に収集し、max_trace_eventsで上限を設けます。breakpoint snapshotはtraceとは別vectorにも保存されます。

DebugOptionsはexpression ID集合、source breakpoints、read-only conditional breakpoints、step mode、reference depth、controllerを持ちます。expression IDはfunction-localなのにbreak setがIDだけであるため、同じIDを持つ複数functionで停止し得るかを実装から確認する必要があります。source breakpointはdebug locationのfunction scope/path/lineで絞ります。

```mermaid
flowchart TB
  E["expression entry"] --> P{"pause / expr / source / condition / step?"}
  P -->|no| R["evaluate"]
  P -->|yes| S["snapshot stack + locals + source"]
  S --> C{"controller present?"}
  C -->|no| R
  C -->|yes| W["send event and wait"]
  W --> A["continue/into/over/out/terminate"]
```

conditional breakpointはcurrent frame localの`display()`がequals文字列と一致するかを見るread-only条件です。一般Reml式を評価しないので副作用やresource消費を追加しません。local snapshotはtuple/array/record/constructorを再帰childrenへ展開するがclosure/parserはdisplayだけです。

<!-- walkthrough -->
### Walkthrough 31: controller stop/resume

worker threadでprogramをrunし、ID 0 breakpointとcontrollerを渡します。Machineはevent channelへsnapshotを送りCondvarでresume actionまで待ちます。20ms以内にcompletionが来ないことをtestし、Continue後にvalue 7が返ります。channel/lock poisonやreceiver dropはTerminateへfail-closedします。

<!-- walkthrough -->
### Walkthrough 32: source breakpoint

debug source tableでfile ID 1を`src/main.reml`、expr 0をline 2 column 1へ対応させます。path/line breakpointが一致するとsnapshot.sourceへ同座標が入ります。wire spanだけでlineを再計算せず、V08のdebug payloadをconsumerが索引します。

## 21. diagnosticとstackをoutcomeへ畳む

`MirDiagnostic`はcode、message、optional function/expr/span、stackを持ちます。`at_expr`はcurrent functionとwire exprから位置を付けます。Machine最上位runがfailure時に`attach_stack`し、各frameのfunction/current expr/spanを`MirStackFrame`へします。control transfer private fieldはserde skipです。

診断codeは大きくcontrol/schema/function/expr/type/operation/variant/native/pointer/ffi/capability/budget/program panic等へ分かれます。messageだけをtest contractにすると文言改善が破壊になるが、budget dimensionは現在messageにしかありません。将来structured dimensionを追加する変更案があります。

<!-- walkthrough -->
### Walkthrough 33: nested panic stack

main→f→gのcallでgがpanicすると、g exprにfunction/ID/spanが付き、run top-levelで残存frameからstackを添えます。call_functionはframeをpopするタイミングがerror propagationより前か後かを精査し、実際にどのframeが残るかtestで固定する必要があります。本文はsource inspection以上のframe完全性を過大保証しません。

## 22. unsupported fixtureは実file境界を固定する

<a id="interpreter-unsupported-fixtures"></a>

integration testはrepositoryの四JSON fixtureを`include_bytes!`し、dead native→native unsupported、extern→ffi unsupported、pointer→pointer unsupported、async→variant unsupportedをassertします。手作りRust値でなく実artifact fileをloaderへ渡すため、serde tagとgateを同時に確認します。

<!-- walkthrough -->
### Walkthrough 34: four fixtures

各fixtureは成功を期待しません。error codeが期待通りで、process panicやunsupported式の実行へ進まないことが成功です。dead native fixtureはreachability非依存、externはmodule-level gate、pointerはtype label preflight、asyncはkind preflightという異なる拒否laneを代表します。

## 23. mutation fuzzはpanic-free境界を測る

<a id="interpreter-loader-fuzz"></a>

`reml_mir_fuzz`はcurrent headerとfunctions空のseed bytesを用意し、xorshift stateから各iteration 1〜8 byteを反転します。loader call全体を`catch_unwind`で包み、Rust panicならassertでiterationを報告します。通常の`Err(MirDiagnostic)`は成功扱いです。

```mermaid
flowchart LR
  S["seed JSON"] --> M["1..8 byte mutations"]
  M --> C["catch_unwind(load_json)"]
  C -->|"Ok(Result)"| N["next iteration"]
  C -->|"panic"| F["fail with iteration"]
  N --> J["fuzz JSON summary"]
```

<!-- walkthrough -->
### Walkthrough 35: fuzz 100

argument100で100入力を作り、すべてpanicなしなら`reml.execution.mir-fuzz/1`、iterations 100、panics 0をstdoutへ出します。この証拠はmutation範囲のpanic-freeを保証するが、全JSON、長時間fuzz、sanitizer、resource exhaustionを保証しません。

### 現行補足――Cycle 5追補: malformed MIR harnessを結果分類器として読む {#cycle5-v09-mir-fuzz-oracle}

loaderのfuzz testで`catch_unwind`が`Ok`だったという事実だけを数えると、すべての入力を即座に同じerrorへ落とす退行も成功します。反対に、正しい基準入力までrejectされていてもpanic 0にはなります。fuzz oracleには少なくとも「受理されるべき構造が残る」「壊れた構造は通常のerrorになる」「panicは一件もない」の三分類が必要です。

現行`reml_mir_fuzz`は有効なliteral main programを基準corpusにし、反復番号で8種類を決定的に巡回します。unchangedはacceptance control、unsupported schemaとinvalid functions shapeはsemantic/shape rejection controlです。truncate、replace、delete、insert、XOR burstはJSON token、UTF-8、field名、値の境界を崩します。mutation内の位置選択には明示seedを使います。

```text
reml_mir_fuzz 64 0x2a
=> accepted=10 rejected=54 panics=0
```

出力schema `reml.execution.mir-fuzz/2`はiterations、16進seed、mutation種数、三分類件数を持ちます。件数の和がiterationsであることも検査します。panic時はiteration、seed、mutation名をstderrへ残すため、同じCLIで再現できます。このharnessはcoverage-guided fuzzerの代替ではないが、通常CIで常設できるdeterministic regression oracleとして、外部fuzzerが見つけたseedの保存先にもなります。

## 24. benchmarkは性能目標でなく基準観測である

<a id="interpreter-benchmark-harness"></a>

benchmark binaryはscalar chain、recursive call、closure capture、pattern heavy、string/array allocation、std operation dispatch、deterministic I/O、trace off/onの9 scenarioを作ります。各30回runし、nanosecondsをsortしてp50/p95、最後のusage steps/allocation、trace flagをJSONへ出します。

```mermaid
flowchart TB
  S["9 fixed MIR scenarios"] --> L["load once per scenario"]
  L --> R["run 30 samples"]
  R --> P["p50 / p95"]
  R --> U["steps / allocation"]
  P --> J["benchmark JSON/1"]
  U --> J
```

wall clock nsはmachine負荷で変わります。codeにpass/fail閾値はなく、CI performance guaranteeではありません。steps/allocationは同artifact/optionsならよりdeterministicな回帰signalです。trace on/offを同規模scalar programで比較し、debug overheadを観測できます。

<!-- walkthrough -->
### Walkthrough 36: 9 scenario output

各resultはscenario、samples 30、p50_ns、p95_ns、steps、allocation_bytes、traceを持ち、envelope schemaは`reml.execution.mir-benchmark/1`です。数字の大小だけでpassとせず、scenario集合とoutput schemaが再現されることをまず確認します。

### 現行補足――RPDEH現行版追補

`reml measure`は`OutcomeV2`を有界に反復し、warm-upを集計から除外してmin/median/p95/p99を作ります。`aggregate_measurement`はsource、request、profile、engine、host、input identityの混在とcorrectness oracle不一致をfailにします。MIR resource usageはsampleの観測材料ですが、このrunnerは汎用負荷試験や一般性能保証ではありません。

## 25. testを保証範囲で読む

library unit 16件はscalar、dangling/native、budget/breakpoint、debug controller、conditional/source breakpoint、cast、format、checked integer、deterministic host/redaction、forged ID、pointer、mutable/recursive closure、propagate、cycle/dead native、cancel cleanupを扱います。unsupported integration 1件を合わせ17件です。

effect handler、active pattern、module binding、parser runtime、全standard operation、trace上限、step over/out、pause/terminate、duplicate function/ID等を各専用testが網羅するとは限りません。source branchの存在をtest済み保証へ上乗せしません。特にinventory/effect差は追加test候補です。

<!-- walkthrough -->
### Walkthrough 37: budget複合test

一つのtestがsteps、breakpoint、debug baseline equivalence、call depth、allocation、wall time、cancelを順にassertします。pass数1を七機能の独立test数と数えません。一方各assertionは具体message/codeを固定します。Evidence reviewではtest case数とassertion coverageを分けます。

## 26. V10へ渡すもの

V09の終点には、load済み`ExecutableMirProgram`へentry/args/optionsを渡し、finite resourceとdebug policyのもとで`InterpreterOutcome`を得るAPIがあります。しかし誰がengineとしてMIR interpreterを選ぶか、run configをentry/optionsへどう投影するか、cacheやartifactをどう管理するか、失敗時に別engineへfallbackするかはV10のexecution orchestrationです。

本巻はfallbackを推測しません。interpreterがnative/async/externを拒否した事実を、execution crateがLLVMへ自動routeする保証へ変えません。V10にはstable diagnostic code、entry arity、run config accessor、profile、usage、trace/outcomeというconsumer-facing材料を渡します。

# 詳説編——実行stateをbranch単位で読む

## A. loaderをuntrusted-input boundaryとして読む

loaderはfrontendが生成したartifactだけを読むように見えるが、JSON fileはcache、tool、editor、network、手編集を経由できます。したがってconsumerはproducerを信頼せず、Rust panic、無限再帰、out-of-range index、host escapeへ進む前に検証します。本節では`load_json`の各gateを、攻撃入力と正当な互換性の両面から読みます。

### A.1 decode errorの情報量

serde errorをmessageへ埋めるとline/columnやexpected typeを利用者へ示せます。しかし入力そのものを大量にechoしないため、secret leakageやlog amplificationを抑えられます。error codeはcontrol invalidで、schema unsupportedとは分けます。loader callerはcodeから「同じcompilerで再生成すべきversion mismatch」か「file破損」を判断します。

JSON nesting depth、巨大string/vector、duplicate keyはserde decode時のresource problemになり得ます。current mutation harnessはseedと同じlengthのbyte反転なので巨大payloadを探索しません。production loaderへsize/depth上限を追加する場合、decode前byte length、serde recursion limit、prelink node countを別dimensionで設けます。ResourceBudgetはrun後のMachine用でありload memoryを制限しません。

### A.2 header compatibilityの順番

wire structへ全bodyをdeserializeした後にheader compatibilityを呼ぶため、未来schemaの未知shapeはserde段階で先に失敗し得ます。shared enumが`serde(other)`やunknown field toleranceを持つ範囲ではclassifierへ到達します。巨大future artifactをbody decode前に拒否するtwo-stage header parserはcurrent codeには見えません。

この順番を変えるなら、headerだけを安全に抽出する小型struct、duplicate schema key、streaming parserを検討します。header parse成功後にfull decodeし、二回のheader値が同一であることを保証します。単純にJSON objectを二度parseしてfirst/last key規則が違うとbypassになります。

### A.3 producer検査

producer versionは存在してもnameだけをexact検査し、version rangeはここでは判定しません。schemaが意味互換性の主軸です。偽造producer nameを防ぐcryptographic signatureではありません。`reml-frontend`と書けば誰でも通せるため、provenance/署名が必要なら別artifact security layerが要ります。

producer field欠落とforeign nameはどちらもcontrol invalidだがmessageが違います。telemetryで分類したいならstructured reasonを追加します。name caseやwhitespaceをnormalizeせずexactに比べるmachine contractが望ましいです。

### A.4 target contract

target name/versionは`reml-backend-mir/0.2` exactです。MIR interpreterというconsumerもbackend contractを共有します。CPU target triple、endianness、pointer widthはここに含まれず、raw pointerを全面拒否することでtarget memory model不足を補います。

将来`reml-interpreter-mir`という別target dialectを作る場合、frontend producerとcontracts定数、execution routingを更新します。target mismatchを「似ているから」受理しvariant単位fallbackするとsilent semantic differenceになります。

### A.5 extern/plugin gate

externとplugin bootstrapはmodule-level vectorが非空なら即拒否します。function bodyが参照しないitemも同じです。extern JSONをtyped structへdecodeせず`JsonValue`で受けているため、内容検査よりpresence gateが先です。unsupported機能の複雑shapeをconsumerへ依存させない利点があります。

plugin bootstrapを無視してpure entryだけ実行するoptionはcurrent codeにないです。実装するならplugin call referenceの静的探索、side effectful module init、capability、version/signatureを検査する必要があります。deadness証明なしのskipはしません。

### A.6 function uniqueness

function nameをHashMapへ入れ、duplicateなら二つ目を拒否します。HashMap iteration順は使わず、functions vectorはwire順を保ちます。call lookupはname→index、debug/trace表示はwire nameです。empty nameを明示拒否するbranchがなければ、shared schemaやproducer invariantへ依存します。untrusted artifact validatorとしては空/予約prefixも検討します。

functions emptyはfunction unresolvedになります。active pattern executableが後からfunctions vectorへ追加されても、empty checkは通常functions loopの直後かactive追加後かsource順を確認します。current sourceでは通常functionsが空ならactive patternだけのartifactも拒否します。entry callableが必要というpolicyです。

### A.7 active pattern name collision

active pattern mapsへのinsertがduplicateを明示検査するかを見ます。単純insertなら後勝ちになり、先に追加したexecutable functionはvectorへ残るがindex mapは後者を指す可能性があります。通常function nameとの衝突は合成prefixで避けるが、userがreserved nameを定義できるなら別問題です。

duplicate active pattern、active return carrier mismatch、parameter arityはcharacterization test候補です。shared producerが正しい前提でもfile boundaryではdefensive validationが望ましいです。

### A.8 preflightの順番とdiagnostic priority

一exprにpointer typeとLLVM IR kindが同時にあるとpointer gateが先に返ります。runtime call IDとnative kindならruntime operation gateが先です。standard ID mismatchとunsupported kindもID検査が先になります。利用者が一つを直すと次errorが現れます。

全error収集ではなくfirst-error方式はresourceを抑え、実行を確実に止めます。editor向けに複数diagnosticが必要なら上限付きcollectorを別APIにし、programを返しません。error orderをfunction/expr vector順でdeterministicに保ちます。

## B. graph validationをvariant別に読む

`expr_references`はprelink validatorの正しさを支えます。新wire variantを追加してevaluatorだけ更新し、この関数でchildを返し忘れるとdangling referenceがloadを通り実行時に初めて失敗します。逆に値ではないinteger fieldをIDとして列挙すると正当artifactを拒否します。variant definitionと一対一でreviewします。

### B.1 leafとunary

Identifier、Literal、Unknownはchildなしということです。AsCast、Propagate、Resume、Await、FieldAccess、TupleAccessは一childです。EffectBlock/Async/Unsafeはbodyを参照します。PanicとReturnはoptional IDなのでNoneなら空vector、Someなら一件です。

Unknownをleafとして扱ってもpreflightがvariant unsupportedで拒否します。child情報を持たないunknown tagを安全に探索できないため、exact schema gateと拒否が必要です。

### B.2 block

blockはstatement内のLet value、Expr/Defer expr、Assign target/valueを列挙し、tail、defers、defer_lifoを追加します。同じdefer IDがstatement、defers、defer_lifoに重複してもDFS done setが再訪を抑えます。duplicate reference自体はinvalidとしません。

cleanup順に同じIDが二回あれば実行も二回になる可能性があります。producerがdefersとdefer_lifoを同時に持つとruntimeはlifoだけを使うため、両vectorの集合一致をvalidatorは確認しません。semantic consistency testが別途必要です。

### B.3 callとcontrol

Callはcalleeを先頭、argsをsource順に追加します。Binaryはleft/right、IfElseはcondition/then/else、Whileはcondition/bodyです。prelinkは順序を使わず存在/cycleだけを検査するが、同じhelperをgraph visualizerへ使えば表示順に影響します。

IfElseのelseがwire上必須IDであるため、producerはelseなしsourceをUnit expressionへloweringしている前提です。validatorはtype/result整合を見ないです。while bodyがconditionを参照してgraph cycleになるshapeは、runtime loopとは別の構造cycleとして拒否されます。loopはMachineがconditionを繰り返しevalすることで表します。

### B.4 lambdaとrec

Lambdaはbodyをchildにするため、closure生成時にbody自体を評価しなくてもprelinkは存在/cycleを確認します。Recはtarget lambdaへの一edgeだけで、self referenceはruntime slotへ移します。この分離がwire graphをDAGに保ちます。

capture名はexpression IDでないためvalidatorは解決しません。capture unresolvedはlambda評価時にcurrent local/global lookupでerrorになります。dead lambdaのunresolved captureは実行されなければpreflightを通ります。native variantと違い、name resolutionはreachability-dependentです。

### B.5 match/handler

Matchはtarget、各guard、各bodyを列挙します。pattern内にexpression IDはないです。active pattern name resolutionもprelink graphではなくruntime matchで行います。dead armのbody referenceは検査し、dead arm内unsupported variantもpreflightで拒否します。

Handleはtargetとoperation/return entry bodiesを列挙します。handler parameterやeffect IDは参照でないです。PerformCallはargument一件です。nested handler bodyが元Handleへback referenceすればcycle拒否になります。continuationはwire edgeでなくFlow/markerで表します。

### B.6 native

InlineAsmはoutput targetとinput expr、LLVM IRはinputsを列挙します。loadは結局native unsupportedだが、malformed referenceを先にprelinkで拒否し得ます。failure priorityとしてdanglingがnative unsupportedより先になります。unsupported featureでもstructural validationを省かない設計です。

### B.7 DFS complexity

各nodeをdone集合へ入れ全edgeを一度辿るなら時間はO(V+E)、集合/map memoryはO(V)です。再帰Rust callを使うため非常に深いacyclic chainでnative stack overflowの可能性があります。mutation fuzzはseedが短く深さを探索しません。untrusted巨大artifactにはiterative DFSまたはdepth limitが望ましいです。

cycle diagnosticはfunction名と検出IDを示すが、cycle path全体を示しません。debugging改善としてparent mapからpathを再構築できます。error output sizeに上限を置きます。

## C. MirValueを意味とresourceの二面から読む

value enumは実行意味の中心です。同時にdisplay、equality、allocation estimate、pattern、format、host serializationがこの型に依存します。variant追加はeval branch一つで終わりません。

### C.1 scalar equality

Bool/Int/UInt/Float/Char/Stringはderive PartialEqに従います。Float NaNは自身と等しくないです。binary equalityがMirValue PartialEqを使うならNaN semanticsもそれに従います。displayだけNaNをcanonical stringにしてもequalityは変わりません。

IntとUIntの数値が同じでもvariantが違えば等しくないです。cast、literal parser、operator helperがtype labelに応じてどちらを作るかが重要です。pattern scalar literalのIntはi128へ変換され、UInt literal対応がshared scalar enumにあるかを確認します。

### C.2 composite ordering

RecordにBTreeMapを使うためfield表示、snapshot children、estimated bytes iterationがkey順でdeterministicです。source insertion orderは保持しません。record equalityはkey/value集合です。Array/Tupleは順序を保持します。

Constructorはnameとargsを持ちます。displayはzero argsならnameだけ、payloadありならcall-likeにします。pattern matchingではqualified末尾比較の経路があり、value equalityはfull name比較です。同じ二値関係でないため、pattern成功と`==`結果が異なる可能性を調査します。

### C.3 parser value equality

ParserValueはrecursive Rc/closureを含みながらPartialEq deriveまたは手動実装の挙動を確認します。recursive cycleをdeep equalityするとstack overflowし得るため、test/parser matcherがどこで比較するか注意します。displayはDebug全体を出し得るため巨大parser graphをlocal snapshotへ出すcostもあります。

ParserMethodはparserをmoveしてmethod名と組にします。field accessした時点でmethod valueになり、callでcombinatorを合成します。一般record fieldと同じsyntaxを特別扱いするdomain-specific branchです。

### C.4 closure equality

Closure PartialEqはcapture valuesを比較せずgenerationを含みます。generationはMachineごと0から始まりlambda評価ごとに増えます。同一runで同じlambda nodeをloop内で二度評価すれば異なります。別runでは同じ生成順なら同generationになり、program pointerは比較に含まれないため同じfunction/body/paramsなら等しいと扱われ得ます。

closure equalityをlanguage featureとして公開するなら、この実装上identityでよいか設計が必要です。現在はtest/internal comparison用と読むのが安全です。

### C.5 estimated bytes

Unit 0、Bool/Char 1、Int/UInt/Float 16、String length、Tuple/Array 16+children、Record 24+key/value、Constructor name+args、Parser 16、Closure 32+capture count*16です。Rustの実sizeと一致しません。String capacity、BTreeMap node、Rc/RefCell、shared subgraph、parser nested sizeを無視します。

allocation budgetはvalueを生成するたびこのestimateを累積します。cloneでallocateを呼ばない経路があればmemory増加がcountされません。逆に一時valueが解放されても累積は減りません。security hard limitとしては粗く、deterministic workload budgetとして有用です。本文ではpeak heapと呼びません。

### C.6 displayとsecret

outcome value、panic argument、conditional breakpoint、local snapshotはdisplayを使います。environment取得valueはoutcomeに表示され得るので、trace redactionだけでsecret全体を保護するわけではありません。callerがoutcomeをlogするpolicyはV10以降で扱います。

closure/parser Debugが内部構造を出す場合、secret capture valueを避けるためClosure Debugはcapture namesだけを表示します。この工夫はredaction境界として重要です。Record/Stringは値を表示するためdebug local自体は機密情報になり得ます。

### 現行補足――2026-08-23追補――Map・Set・IterのMIR値モデル

`MirValue`は順序付きentry列のMap、重複を除いた昇順要素列のSet、sourceとadapter列を持つIterを表します。adapterはmap/filter/takeを蓄積し、fold/collectorが需要駆動で評価します。`take`上限へ達した後のsource要素とclosureは評価しません。これは公開MIR sliceの意味論実装であり、runtime永続木の構造共有や計算量を表すものではありません。各named operationは`operation_count`へ加算されます。

## D. scopeとslot identityを読む

Machineの名前解決はcurrent frame localsとglobalsを使います。nested blockごとのlexical scope stackを別に持たず、block letが同frame mapへinsertされるなら、block終了時にbindingをrollbackするかを`eval_block`で確認します。match guard falseはframe locals mapを保存/復元するが、block全体には同様の保存が見えません。typed unique name化やscope規則へ依存する可能性があります。

### D.1 bind shadowing

`bind`はcurrent frame localsへname→new Slotをinsertします。既存nameがあれば置換します。shadowed slotをclosureがcapture済みならRcを保持し続けます。frame mapから消えてもclosure内slotは生存します。Rust Rcがlexical lifetimeをdynamicに延長します。

globalsとlocalsが同名ならlookup orderでlocalがshadowします。module binding functionが先行globalを読むときframe localに同名parameterがなければglobalへ進みます。assignmentはtarget Identifier nameからlookupしslot.borrow_mutを書き換えます。

### D.2 immutability

Let statementのmutable booleanをbindが保存する別metadataはSlot型にないです。assignment helperがwire declaration tableを参照しないなら、immutable letへのassignmentをruntimeが拒否しない可能性があります。frontend typed invariantを信頼する部分です。untrusted artifactを完全防御するならSlotへmutable flagを持たせます。

mutable captureはcapture metadataのbooleanを使うため、declaration mutableとcapture mutableの整合もvalidatorが必要です。偽造artifactがimmutable localをmutable captureと記せば同slot共有になる可能性があります。source inspectionで実挙動をcharacterizeします。

### D.3 RefCell borrow failure

RefCellは同時mutable/immutable borrow違反でRust panicします。evaluatorは通常短いborrowをclone後に解放するが、expression内でborrow guardを保持したままrecursive callしないかreviewします。mutation fuzzが意味的valid JSONを深く探索しないため、RefCell panic-freeは専用testが必要です。

thread間共有はRcなのでSend/Syncでないです。programはworker threadへmoveできてもMachine/valueを複数threadで共有する並列interpreterではありません。debug controllerだけがArc/Mutexでcross-thread通信します。

### D.4 recursive closure cycle

self slotはClosureを所有し、そのClosure capturesが同slot Rcを所有するためreference cycleになる可能性があります。Machine run終了時にもRc cycleは自動解放されません。短命process/testでは目立たないが、同processで多数runするとleakし得るかを調査します。Weak referenceまたはcycle breakが改善案です。

estimated allocationもこのcycleのlive memoryを追いません。recursive closure benchmarkが30runでprogram/Machine drop後にmemoryを保持するか、instrumentationで測る価値があります。

## E. expression evaluatorをfailure taxonomyで読む

各branchのerror codeは、artifact契約違反、program-level failure、unsupported feature、authority denialを分けます。正しいtriageには「どんな値が来ればこのbranchへ入るか」だけでなく「誰が防ぐべきだったか」を見ます。

### E.1 `execution.mir.control_invalid`

identifier JSON name欠落、capture unresolved、let pattern mismatch、assignment target不正、arity mismatch等で使われます。手編集artifactやproducer bugを示す場合が多いです。language programの通常例外としてcatchすべきでないです。

ただし let pattern mismatchはrefutable patternをletに許す言語ならprogram failureかもしれません。frontendがirrefutableを保証する前提でcontrol invalidになっています。仕様との同期を確認します。

### E.2 `execution.mir.type_contract_missing`

if/while condition非Bool、access target型不一致、format spec/arity、parser method arg、standard operation arg不一致、propagate operand不正等で使います。wire expressionの`ty`文字列存在をprelinkで確認してもruntime valueとの整合は保証されないため、dynamic checkが残ります。

名前はmissingだが「型metadataが空」だけでなくvalue shape mismatch全般を含みます。toolingが細かく分類するならreason enumが必要です。untrusted artifact、frontend bug、host return corruptionを切り分けます。

### E.3 `execution.program.panic`

explicit Panic、integer overflow/zero division等のbinary error、cast failure、missing field/out-of-range index、non-exhaustive match、math operation failureはprogram panicになります。正しいartifactでもinput dataで起き得ます。function/expr/span/stackを利用者へ示します。

file read failureがprogram panic、capability denialはcapability codeになるなどhost branchでも区別します。存在しないvirtual fileとpermission denialの意味をmessageで確認します。

### E.4 unresolved

function/expr/operation unresolvedはそれぞれstable codeが異なります。identifier nameが見つからない、active pattern nameがない、callable sentinelのnameがない、StdApiId mismatch、registered branchなしを区別します。operation nameがknown registryにあるがbranch implementationがないdriftもoperation unresolvedとして現れます。

### E.5 unsupported

variant/native/pointer/ffi/unsafeはload preflightで止めることが多く、eval branchにも同じ拒否が防御的に残ります。preflightを迂回するinternal testや将来program mutationでも安全にerrorへする二重防御です。code/messageがpreflight/evalで一致するかをtestします。

## F. control flowを二層で運ぶ理由

通常の式内では`Flow` enumを返します。function/closure call helperは最終的に`Result<MirValue, MirDiagnostic>`を返す公開しやすい形なので、Return/Propagate以外のEffectAbort/Resumeをprivate `control`付きdiagnosticへ包みます。次の`eval_expr`境界がcontrolを取り出しFlowへ戻します。

### F.1 Return

Returnはblock/loop/matchから上位function bodyへ伝播し、`call_function`が値へ収束します。cleanupはFlowがContinue以外ならfinish_blockを通り先に実行されます。Return traceはfunction call helperがbody result後にemitします。explicit Return expressionのtraceはEnter/Leaveも残ります。

### F.2 Propagate

Propagateはfailure constructorをfunction boundaryまで短絡し、call_functionが通常valueとして返します。caller側にさらにPropagate expressionがあれば再び判定します。Rust `Err(MirDiagnostic)`ではないのでdebug stack/error outcomeになりません。Result/Option値としてprogram成功outcomeになり得ます。

### F.3 Panic

PanicはFlow variantにdiagnosticを持ち、block cleanup後にcall boundaryでErrへなります。`eval_expr_kind`が直接Errを返すfailureとの違いはcleanup経路でどう扱われるかを確認します。eval_blockはRust Errでもcleanupするため両方cleanup対象です。

### F.4 EffectAbort

handler operation bodyがResumeせず値を返すと、performのcontinuationを捨てHandle target全体から抜けます。unique handler IDがどのHandleで捕捉すべきかを識別します。nested same-name handlerでも内側IDが選ばれます。外側handler用abortは内側Handleが誤ってconsumeしません。

### F.5 Resume

Resume marker parameterはString `@effect-resume`で表されるが、call branchが特別認識する経路とResume expression branchの関係を読みます。operation body内ResumeはFlow::Resumeになりperformへ値を戻します。handler外Resumeはfunction/closure boundaryでcontrol diagnosticとなり、最終的に意味あるerrorへ変換されるかをtestします。

### F.6 cleanup precedence

cleanup自身がpanic/errorになった場合、元のReturn/Propagate/Panic/budget errorを上書きする可能性があります。`run_cleanup`は最初のcleanup PanicをErrで返し、元flowを保持しません。多くの言語でdestructor panicが二次failureになる難所です。diagnostic chainingが必要ならprimary/cleanup errorを両方持つ設計にします。

## G. blockとcleanupを終了経路ごとに読む

deferの正しさは正常終了だけ見ても証明できません。statement error、tail error、Return、Propagate、Panic、EffectAbort、Resume、budget、cancelという各exitでcleanupへ到達するかを表にします。`eval_block`はstatement評価をclosureで包み、Rust Errならcleanup後Err、FlowがContinue以外ならfinish_block、全statement後tailを評価してfinishします。

### G.1 registrationとwire metadata

Defer statementを評価するとexpressionをその場で実行せずruntime vectorへIDをpushします。producerが同じIDをblock `defers`/`defer_lifo`へも置きます。cleanupは三つのsourceのうち一つだけを選ぶため、runtime registration vectorが無視されるcaseがあります。

例えばconditional controlでDefer statementに到達しなかったのにstatic `defer_lifo`にIDが入っていれば、cleanupが未登録deferを実行する可能性があります。V08 producerがblock defersをどの意味で生成するかとconsumerの優先規則を照合する必要があります。static listがlexical全deferか、実行済み登録だけかは実行意味を左右します。

### G.2 LIFOの三経路

defer_lifoが明示されればその順をそのまま使い、reverseしません。defersだけならreverse、runtime deferredだけならreverseします。producerがdefer_lifoを既にreverseしているため二重reverseしません。空vectorは「明示的にcleanupなし」か「metadataなし」かを区別せずfallback triggerになります。

同じIDが二回ある場合、二回実行します。cleanup expressionがidempotentとは限りません。validatorでduplicateを拒否するか、sourceで同じdeferを二回登録可能なら正当とするか決めます。ID同一でも実行イベント二回を表し得るため単純dedupは意味を変えます。

### G.3 cleanup modeのsafe point

safe pointがcleanup mode中にstep incrementとcancel/wall checkを完全skipするなら、cleanup実行はusage.stepsへ数えられません。benchmark/resource auditでcleanup costが見えにくいです。別`cleanup_steps` budgetを設ける改善案があります。現在は「budget超過後にもcleanupを試す」ことを優先します。

call_function内のcall depth checkやallocate内allocation checkもcleanup_modeを参照するか確認します。safe pointだけskipしてもcleanupが新function call/大allocationをすれば別budgetで失敗し得ます。unit testはsimple assignment cleanupなので全dimension完遂を保証しません。

### G.4 error preservation

statement evaluationがbudget errorになり、cleanupもerrorならcleanup errorが返るsource pathを確認します。元diagnosticを失うと原因調査が難しいです。`MirDiagnostic`へsuppressed/caused_by vectorを加えれば両方保持できるが、serialization、stack、redaction、size上限を設計します。

cleanup traceはexpr ID detailだけでfunction/spanがNoneの場合があります。後続`eval_expr` Enterには位置が付くためcorrelateできます。debuggerがcleanup modeを表示したいならTraceEvent detailをstructured fieldにします。

### G.5 nested block

内側block cleanup後に外側block cleanupへ進みます。budget/cancelが内側で発生してcleanup mode falseへ戻した後、外側cleanupが再びtrueにします。early returnでも各stack frameのblock wrapperを通る限りLIFO nestingが保たれます。

closure/function boundaryを越えるcontrol diagnosticへ包む前に、そのfunction内block cleanupが済む必要があります。testはnested defer orderとtrace sequenceを固定するとよいです。

## H. closure、function、callable sentinelを比較する

interpreterには三種類のcallable representationがあります。named functionはidentifier評価でString `@callable:name`、lambdaはClosureValue、parser field accessはParserMethodになります。`eval_call`はcallee expression metadataとvalue shapeから順にdispatchします。

### H.1 eager argument evaluation

callはargsをvector順にすべて`value()`で評価してからcalleeを調べます。callee exprそのものの値評価よりargumentが先であるsource code順に注意します。多くの言語ではcalleeを先に評価するため、callee expressionやargsがeffectfulなら差が観測されます。ただしcallee IDがIdentifierなら副作用はないことが多いです。

standard operation判定はcallee expr metadataを直接見るため、callee valueを評価せずoperationへ進みます。argumentはすでに評価済みです。arity mismatchでもargumentsの副作用が起きる可能性があります。frontend/typecheckがarityを保証する前提でもuntrusted artifactでは観測されます。

### H.2 named function

callee exprがIdentifierでfunction_indicesにあれば直接callします。これが最短路で、`@callable` Stringを経由しません。constructor nameならallocate Constructorへします。その他ではcallee valueを評価しClosure/String/ParserMethodをmatchします。

functionとconstructorが同名ならfunction lookupが先です。constructor判定は大文字等のheuristic`is_constructor`に依存します。name resolutionをwire stable IDでなくspellingから行う境界です。

### H.3 callable String

identifierを一度letへ保存し後でcallするhigher-order named functionでは、valueが`@callable:name` Stringになります。通常String valueが同prefixを持てばcallableとして扱われる可能性があります。sentinelをuser dataと同じvariantに埋め込むdesignはcollision riskがあります。`MirValue::FunctionRef`専用variantが改善案です。

parser `MapFunction`/`AndThenFunction`もString prefixを保存します。rename、qualification、duplicate function validationとつながります。function indexを保存するとprogram lifetime/serializationを考える必要があるが、runtime valueならindexの方がcollisionを避けます。

### H.4 closure frame

closure callはcaptures mapをcloneします。Rc slot cloneなのでmutable identityを保ち、immutableも既に独立slotを共有します。parameter nameがcapture nameと同じならlocals insertでparameter slotが上書きしshadowします。arity exact、call depth、peak depthはnamed functionと同様です。

body function indexはlambdaが作られたowner functionです。closureを別functionへ渡してもexpr ID lookupはdefinition functionのvectorを使います。lexical closure semanticsを実現します。

### H.5 varargsとdictionary

wire functionにvarargs booleanがあってもcall_functionがparams length exactなら、追加argsは拒否します。varargs supportを追加するにはfixed paramsをbindし残りをArray/Tupleへ入れるconvention、type、standard operation、backend parityを決めます。

dictionary hidden argsも同じarity boundaryを通ります。現行contractではcallee paramsとcaller argsへ同じhidden entryを追加し、interpreterは通常parameterと同じexact arity検査を行います。direct、higher-order、return、closure capture、recursive forwardingを別々のend-to-end oracleで維持します。

## I. pattern matcherをvariantごとに監査する

pattern matchingはlanguage semanticsへ直結します。static helper`match_pattern`はActiveを拒否し、Machine methodだけがactive callableを処理します。tagged patternはbinding mapを返し、failureならNone、artifact/unsupportedならdiagnosticです。この三値をBooleanへ潰しません。

### I.1 wildcardとvariable

Wildcardはbindingなしでtrue、Varはname→value cloneを一件入れます。duplicate variable nameがnested patternにあれば後のbindings.extendが上書きします。typecheckerが同一pattern内duplicateを拒否する前提か確認します。untrusted artifact validatorではduplicate bindingを検出できます。

value cloneはcomposite全体をcloneし、Rc Closure/Parser内部はclone semanticsに従います。pattern binding allocationをResourceUsageへ加算しないため、large arrayを複数nameへbindするmemory estimateが不足し得ます。

### I.2 literal

shared scalar literalを`scalar_pattern_value`へ変換します。Intのwire valueがi64ならi128へ、Float rawは`parse_float_literal_raw`で桁区切りのunderscoreを除いてparseし、Charはちょうど一Unicode scalar、String/Bool/Unitを対応します。同じhelperを通常のJSON literal loadも使うため、expressionとpatternで受理範囲がずれません。parse失敗はpattern側ではNoneとなり単なるpattern mismatchになり、malformed artifact errorにはならない可能性があります。

typecontractとしてinvalid literalをload時に拒否するvalidatorがありません。malformed charやfloatがnonmatchになるとdiagnosticが隠れます。prelink literal validationを追加する価値があります。

### I.3 tuple/record

tupleはpattern/value length exactで、各子のbindingsをmergeします。recordはpattern fieldsだけを要求し、valueに余分fieldがあってもmatchします。wire `rest` flagをruntime branchが読まないなら、rest falseでも余分fieldを許す可能性があります。current semanticsをtestで確認すべきgapです。

field patternがNoneならfield存在だけを検査しbindingしません。duplicate field keysは順に処理され同じvalueへ二patternを当てます。producer validationへ依存します。

### I.4 constructor

actualとpattern nameを`.`最後segmentで比較します。`A.Option.Some`と`B.Result.Some`が同じ`Some`としてmatchし得ます。typecheckerがtarget型で区別済みでもwire matcherはtype metadataを使いません。untrusted or mixed-module artifactではcollision riskです。

argsはlength exactでrecursive matchします。zero-arg constructorはnameだけです。Propagateもname suffixを使うため、constructor qualificationの扱いを一貫して見直す必要があります。

### I.5 bindingとOR

Bindingはinner成功bindingsを受け、nameへvalue全体を追加します。childが同名をbindしていた場合outer bindingが上書きします。ORはvariant順に最初の成功を返し、失敗variantのbindingsはlocal variableに残さずchild mapを置換します。

OR各variantのbinding集合一致はtypechecker責務で、runtimeは検査しません。guard false後のlocals restoreと組み合わせ、first-match orderを保ちます。

### I.6 slice

value lengthがhead+tail以上なら両端をexact matchします。rest descriptorがなくても長い中央を許すかを見ます。current conditionは最小長だけなのでRestなしでも余分中央を許す可能性があります。V08 producerがRestなしsliceをhead全要素/tail空として作るなら、exact length checkが必要です。

rest bindingは中央Array cloneを作るがallocateを通しません。resource estimate gapです。head/tail overlapはlength条件で防ぎます。tail length 0のslice expression `values[len..]`は安全です。

### I.7 range

start/endはliteral patternだけをboundに変え、変換不能ならboundなしとして扱う`is_none_or`経路があります。malformed/nonliteral boundがopen rangeへ緩む可能性があります。compare_orderはInt/Charだけで、Float/String rangeはfalseになります。

inclusive flagはendだけへ適用し、startは常に>=です。start/end逆転は全値不一致になります。NaNやUInt supportはないです。typecheckerとruntime supported setを同期します。

### I.8 regex

Regex variant名にもかかわらず実装は`value.contains(pattern)`です。`.`、`*`、anchor等をregex syntaxとして解釈しません。これはliteral substring patternであり、source languageがregexを約束するならsemantic gapです。名前をSubstringへ変えるかregex engineを導入しresource budgetを設けます。

regex engineを導入する場合、compile error、catastrophic backtracking、Unicode mode、capture bindings、cacheを考えます。untrusted patternをload/precompileする方が実行中failureを減らします。

### I.9 active pattern

active executableを一argumentでnamed function callし、kindとcarrierで結果を解釈します。partialはOption/constructor等のcarrierからmiss/payloadを求め、totalは常にpayloadと見なす可能性があります。sourceを読みcarrier casesを表にします。

active callはresource budget、trace、call depthを通常functionと同じく消費します。pattern armを試すたびeffectful active functionが実行され得ます。guard false後に再試行しても結果cacheはないです。first-match orderがobservableです。

## J. effect evaluatorの実装とsupport表示の差を読む

effect branchは「コードがある」と「stable support」の間にあります。inventoryがExperimentalUnsupportedと記すなら、API利用者は将来変更を覚悟すべきです。しかしpreflightが通し実際に動くため、security boundaryとしてunsupportedを期待するcallerには意外です。どちらを正すか設計判断が必要です。

### J.1 name matching

perform qualified nameを最後の`::`、なければ最後の`.`で分けます。handler nameは`rsplit("::").next()`でeffect名末尾と比較します。dot-qualified handlerとの一貫性を確認します。moduleが違って末尾effect名同じならcollisionし得ます。

operation entryはexact nameで比較します。ID/tagよりstringを使います。V08のEffectOpIdがwire handler dispatchで活用されるかを確認します。stable manifest keyをconsumerが無視するとrename/alias整合を再びspellingへ依存させます。

### J.2 dynamic handler stack

handler stackをreverse searchするためlexically/dynamically内側がshadowします。ActiveEffectHandlerはID、definition function index、handler decl cloneを持ちます。Handle target評価がRust Errでもpopを実行するsource順になっており、handler leakを防ぎます。

panic/unwindが本当のRust panicならpopされないがloader/evaluatorはResult/Flowで扱います。RefCell panic等が起きればMachineごとunwindします。catch_unwindはfuzz loaderだけでrunを包みません。

### J.3 operation arguments

handler params末尾名がliteral `resume`ならcontinuation parameterとみなします。それ以外はvalue paramsです。value params 0ならperform argumentを捨て、1なら一値、複数ならargumentがTupleでexact lengthを要求します。parameter型はruntime検査しません。

resume markerはString sentinel `@effect-resume`です。user string collisionとcallable sentinel同様のriskがあります。専用Continuation valueにすればhandler外使用、one-shot policy、generation/handler IDを検査できます。

### J.4 resume semantics

operation bodyのFlow::Resumeだけをperform site Continueへ変えます。この実装はcontinuationをfirst-class closureとして保存せず、現在call stackの同期的returnとして扱います。multi-shot、deferred resume、別thread resumeは表現しません。resume markerを値として渡しても一般callでどう使うかを見ます。

Resumeなしのoperation returnはEffectAbortとなりtarget残りをskipします。handler operationからPropagate/Returnが出た場合もEffectAbortへ畳むbranchがあります。各Flowの期待をtestします。

### J.5 return clause

targetが通常Continueになった後だけreturn entryを探し、value_identへbindしてbodyを評価します。operation abortを同handlerがconsumeしたcaseは早期Continue returnし、return clauseを通らないsource branchに見えます。algebraic effect semanticsとして意図かをtestします。通常handlerではoperation resultにもreturn clauseを適用する設計もあります。

### J.6 handler body frame

handler bodyは新Frameをpushするがlocalsは渡されたparamsだけで、handler定義scopeのouter localsをcaptureするかを確認します。function indexはHandle ownerなのでexpr lookupはできるが、frame localsが置換されouter frameはstack下に残ります。`lookup_slot`がtop frameだけか全frames reverseかでlexical accessが変わります。

call depth budgetとpeak depthを消費します。operation一回ごとにframeを作ります。trace Call/Returnをemitしない専用helperならdebug call stack表示とtraceに差があります。

### J.7 support policyを正す二案

案一はinventoryに合わせ、preflightでPerform/Handle/Resume/EffectBlockもvariant unsupportedにします。practical engineのcontractは明瞭になるが既存experimental behaviorを使うtest/toolを壊します。案二は実装をcharacterizeし、supportをExperimentalSupported等へ細分化します。nested handler、resume、abort、return、unhandled、budget/debugをtestし、documentationへunstable保証を書きます。

どちらでもinventory/preflight/evaluatorの三点一致をCIで自動検査します。enum variant名のcompile-time exhaustivenessからinventory entryとsupport policyを生成する設計もあります。

## K. standard operation dispatchをregistryとして読む

`is_registered_std_operation`の長いmatchと`call_named_operation`の長いmatchは二つのregistryです。前者にあり後者にbranchがなければpreflight通過後runtime unresolved、後者にあり前者にないならpreflight拒否になります。二重source of truthを同期するtestが必要です。

### K.1 canonical ID

StdApiIdはcanonical pathから生成されます。`println` aliasだけcanonical nameを変えます。callee IdentifierとCall双方にIDが付き得るがpreflightは各exprを検査します。Call側IDを見るとcallee exprへ戻りnameを得ます。callee IDがdanglingならprelinkが先に拒否します。

ID衝突耐性、algorithm/versionはcontractsの責務です。interpreterは再計算一致を確認するだけで、registryからID→operationを直接引きません。string matchが最終dispatchです。

### K.2 pure operations

math、collections、format、test value constructor等はhost accessなしでMirValueを変換します。結果compositeはallocateを通すbranchと通さないbranchを監査します。list filterはpredicate closureを各要素へcallしresource step/call depthを消費します。predicate非Boolはtype contract missingになります。

list operationsがArrayで表現され、persistent listのstructural sharingをしないためpush/front/filterはclone allocationになります。estimated bytesと実costをbenchmarkで観測します。

### K.3 I/O operations

println等はstdout StringへappendしHostOperation traceを出すかを確認します。std.io.read_textはcapability、HostMode、pathを使いStringをallocateします。Normal modeは`std::fs`へ触れるためpath sandbox/working directory/symlink policyが重要です。interpreter optionsにroot pathがなければunrestricted host pathになり得るがcapabilityがgateします。

Deterministic files mapはpath exact keyで、path normalizationやdirectory traversalを行いません。test reproducibilityに向きます。Denyは拒否します。file content sizeはallocation budgetだけでなくread前limitが必要です。

### K.4 time/random/environment

time deterministicは固定値を返し、monotonic valueを自動incrementするか固定かsourceを確認します。固定なら二回呼んでも同じで、elapsed simulationではありません。Normal monotonicはMachine started.elapsed、wall timeはSystemTimeです。

random deterministicはowned u64 stateを更新し再現列を作ります。options cloneが同seedなら同run結果ということです。Normal randomのentropy sourceを確認します。environment deterministicはmap lookup、Normalはprocess environment、Deny拒否です。traceはkey/value payloadを出さない方針を保ちます。

### K.5 capability ordering

operation branchでcapability存在をhost helper前に検査するか、helper内でmodeだけを見るかを調査します。capability不足とHostMode Denyのどちらのmessageを出すかがorderで決まります。time/file/environment/randomごとに一貫させます。

profile ConstはNormal host timeを拒否するがDeterministicを許す可能性があります。const evaluationで固定host valueを許してよいかexecution policyと同期します。profile fieldはoutcomeへ返るためauditできます。

### K.6 test event side channel

`mir_record_test_event`は環境変数`REML_TEST_EVENTS_PATH`があればappend fileへJSON lineを書きます。これはHostMode/capabilityを通る一般standard operationでなく、test tooling branchのside effectです。pathがuntrustedならfilesystem escapeになる可能性があり、test process環境だけで使う前提を明記します。

open failureやwrite failureを無視するbest-effort設計です。program resultとtest event durabilityを同義にしません。eventにはengine env、actual/expectedが含まれ機密情報を持ち得ます。

## L. parser runtimeを小さなinterpreterとして読む

ParserValueと`run_parser`/`parse_parser`は、MIR interpreter内にもう一つのrecursive evaluatorを形成します。標準parse combinatorをMirValueとして組み立て、source Stringとoffsetから`Option<(MirValue, usize)>`等を返します。frontend parser crateのChumsky grammarとは別です。

### L.1 primitive parser

Eof、Identifier、Int10、StringLit、Whitespace、line/block commentがsource prefixを読みます。identifierはfirst alphabetic/underscore、後続alphanumeric/underscoreをUnicode-aware char predicateで扱います。Int10はASCII digitだけということです。String literalはquote、escape、newline拒否、unicode brace escapeを独自decodeします。

frontend language literalと完全一致するかをV04と比較します。escape集合、Unicode、raw string、error recoveryがdriftし得ます。standard parser APIとしてのprimitiveでありReml source parserそのものではない可能性もあります。

### L.2 combinator

Orはleft successならrightを試しません。Thenは二parserを連続しTuple等へします。SkipL/SkipRは片側valueを捨てます。Many/SkipManyは繰返し、zero-length success parserによる無限loopを防ぐprogress checkが必要です。Keyword/Symbol/Tokenはtrailing parserを組み合わせます。

Map/AndThenはClosureまたはnamed functionを呼び、Machine call depth/stepsを消費します。parser recursionとfunction recursionの二重depth limitがあるか、同じcall budgetだけかを見ます。ParserValue::Recursiveの未初期化handleを使った場合のdiagnosticを確認します。

### L.3 run result

`std.parse.run`はParser、source、RunConfig constructorを受けるが、RunConfig内limits/recoveryをどこまで実際に適用するかを読みます。branchがconstructor nameだけ確認しfieldsを無視するなら、typed profileはtransport/displayだけで実行policyになっていません。parse resource limitをMachine budgetで代用している可能性があります。

diagnostics_first_messageはRecordのdiagnostics array firstをdisplayし、なければ`parse failed`ということです。parse_i64はRust parse errorをErr constructor Stringへします。language-level ResultでありMirDiagnosticではありません。

### L.4 test_parser matcher

standard test toolingはAst、AstRest、AstSpan、Recovered、Metrics等のexpectationをMirValue constructorで受けます。current implementationではRecoveredが`!recovered`固定、Metricsのmin recoveries <=0等、簡略modelがあります。frontend production parserのrecovery metricsと同等と主張しません。

matcher Any/Exact/Pattern/List/Recordをrecursiveに評価します。Patternは`...` wildcard付きstring projectionで、regexではありません。Golden/error expectation等registered nameとbranch coverageを照合します。

### L.5 resourceとstack safety

ParserValueがdeep nested combinatorならrecursive `parse_parser`でnative stackを使います。Machine safe pointを各parser nodeで呼ぶか確認します。呼ばなければ一expression内で多量parse作業をstep budgetが十分countしません。input length/backtracking/memo limit fieldsが実装されているかを監査します。

benchmarkにparser scenarioがないため、性能/resource baselineも不足します。長input、many zero progress、recursive parser、comment nestingをfuzz/property testへ入れます。

### 現行補足――RPPETH追補: parser Replyと公開統合を通常MIRへ載せる {#rppeth-v09-parser-interpreter}

interpreterのparser valueはcontrol 5種、Recovery 5 action、所有CST、`sep_by`を表します。Replyはvalue、offset、`consumed`、`committed`、expected集合を保持し、Recovery結果はaction、sync、insert/context、FixItを失いません。CSTの通常MIR保持levelは`source-slice-lossless`です。

`fuzz_bytes`はnested callbackをcanonical operationへ解決し、seed、case/byte budget、元入力、縮小入力、試行数、再現commandをtest reportへ保存します。V12-E004はnested tuple accessをinline評価してnamed recordを作ります。これらは通常MIRの成功であり、native/Wasm AOTやORCへは外挿しません。

## M. host boundaryをoperation別に監査する

HostModeとcapabilitiesは実世界への出口です。interpreterがdeterministicだから安全、DenyがdefaultだからNormalも安全、と短絡しません。operationごとに必要capability、profile制約、mode、入力validation、出力allocation、trace redactionを表にします。

### M.1 time

`host_time(monotonic)`はDeterministicならstored unix/monotonic nsを返します。NormalかつprofileがConstでなければ、monotonicはMachine開始からのelapsed、wallはSystemTime nowをUNIX epochからnsへします。DenyまたはConst+Normalはdeniedです。

capability checkがcall_named_operation外側にあるかを確認します。time operationの結果はTimestamp constructorへ変換されます。i128 nsがwire/high-level rangeへ収まるか、negative deterministic timeを許すかをtestします。SystemTimeがepoch前ならerrorになります。

Deterministic monotonicが呼出ごとに増えなければ、timeout logic testには手動state update APIが必要です。Machine private stateなので同run内のoperation branchがincrementするかsourceを見ます。固定値は再現性が高いが時系列simulationを表しません。

### M.2 random

deterministic randomはu64 stateへxorshift等を施しu128/UIntへ返します。seed 0で固定0になるalgorithmかをtestします。Normal randomがtime/address等から作る場合cryptographic qualityを保証しません。API名next_u64でもMirValue UIntはu128 containerなので上位bitは0です。

random state mutationはoptions.host内にあり、InterpreterOptions cloneの時点でcopyされます。同じprogram instanceを同options builderで二runすれば同列、同じoptions valueをmoveして一runだけなら比較できません。benchmarkはseed固定です。

### M.3 environment

environment keyはString一件を要求します。Deterministic mapはSome/None constructor、Normalはprocess envのUnicode変換failureをどう扱うかを見ます。`std::env::var`はnon-Unicodeをerrorにします。Deny/capability不足はcapability diagnosticになります。

trace detailへoperation nameだけを出しkeyも出さないならsecret key名も守ります。outcome valueとlocal snapshotにはvalueが現れます。debuggerをtrusted userに限定し、telemetryへsnapshotを自動送信しません。

### M.4 files

read_textはpath Stringを要求し、Deterministic mapからbytesをUTF-8 decodeするかStringとして保持するかsourceを読みます。Normalはfilesystemを読みます。capability名、path root、symlink、file size、encoding errorがfailure code/messageにどう出るかを固定します。

read前にallocation budgetでfile sizeを検査できなければ、大fileをOS memoryへ読み込んだ後にallocate budgetで拒否します。security limitとしては遅いです。metadata lengthまたはstreaming readで先に制限する改善があります。

### M.5 output

println/printがMachine stdout Stringへappendするならhost OS stdoutへ直接書かずoutcomeで回収できます。deterministic testに向きます。String growthがallocation budgetへcountされるかを見ます。stderr operationがあるか、panic diagnosticだけがstderr空のままかを確認します。

outcome stdout/stderrをexecution crateが実process streamへいつ書くかはV10です。interpreter run自体の副作用とpresentationを分けます。

### M.6 HostOperation trace

emit detailはoperation名、payloadなしを原則にします。path/key/printed text/random value/timeを含めるとtraceがsecret/large dataになります。debuggingにargumentが必要ならredacted hash、length、classificationをstructuredに持ちます。

max_trace_eventsへ達した後もhost operation自体は実行します。trace dropがexecution意味を変えないことをtestします。dropped count fieldがないなら利用者はtrace完全性を判断できないため、truncated flag/countを追加する価値があります。

## N. budget accountingを数式として読む

ResourceUsageの各値がいつ増えるかを式で表します。stepsはcleanup外の`eval_expr`入口回数、peak depthはframe push後の最大frames length、allocation bytesは`allocate(value)`を通ったestimateの累積です。wall timeは`started.elapsed()`がlimitを越えたsafe pointで検出します。

### N.1 step

一つのMIR nodeを同loopで百回評価すれば百step、vectorにdead nodeが千件あっても実行されなければ0stepです。preflight costはusageに入りません。standard operation内部loop、parser recursion、format文字走査は個別eval_exprを呼ばなければ追加stepになりません。

したがってmax_stepsはMIR-node dispatch budgetで、CPU instruction/timeの代理です。list filterはpredicate closureを呼ぶので要素ごとにstepsが増えるが、large string formattingは一nodeで多costになり得ます。wall timeが第二防御になります。

比較条件はincrement後に`>`か`>=`かを確認します。max_steps=0で最初にerrorというtestから、少なくとも0件許可の意味が分かります。max_steps=NがN nodeを許すかN-1かをboundary tableで固定します。

### N.2 call depth

call_function/call_closure/handler bodyがpush前に`frames.len() >= max`を検査します。entryも一frameとして数えます。module binding functionもentry前にdepthを使うが、call終了で0へ戻ります。peak depthはbindingとentryの最大です。

active pattern/standard callback/parser Map closureもframeを使います。effect handler bodyも使います。native Rust recursionのpattern/graph/parser helperはFrame depthへ出ないため、call depthがすべてのstack overflowを防ぐわけではありません。

### N.3 allocation

allocateはvalue estimateをusageへ加え、limit超過ならbudget diagnosticを返します。加算がcheckedかwrapping/saturatingかを確認します。u64 overflowで小さく戻ればlimit bypassになるためchecked/saturatingが必要です。

値生成branchのすべてがallocateを通るわけではありません。Identifier clone、binary scalar result、field access clone、pattern bindings、frame slots、stdout growth、trace/snapshot allocationがcountされるかをinventoryします。current metricを「interpreter managed value allocation estimate」と狭く定義します。

### N.4 wall time

wall timeはsafe pointでしか検出しません。一つのhost readやformat/parser operationが長時間blockすれば戻るまで超過を検出しません。OS I/O timeout、parser inner safe pointsが別途必要です。Duration::ZERO testは最初safe pointでerrorになります。

Instantはmonotonicなのでsystem clock変更に影響されません。deterministic profileでもresource wall timeは実host Instantを使うため、outcome success/failureがmachine loadで変わり得ます。完全再現性が必要ならwall budgetを無効化するかdeterministic virtual step timeへします。

### N.5 cancellation

Arc<AtomicBool>はcallerが別threadからstoreできます。Ordering::Relaxedはboolean signalだけで他data synchronizationをしないため十分です。safe point pollingなのでlong host/parser operation中は即応しません。cancel flagはrun開始前trueでも最初safe pointまたはcall前ではなくbodyで検出します。

diagnostic codeをbudget exhaustedと共有するため、UIが「resource limit」表示だけするとuser cancellationを誤ります。message parseではなくreason enumを追加する設計がよいです。cleanup中はcancelを無視し、cleanup後に元cancel errorを返します。

### N.6 cleanup budget

cleanupを無制限にすると悪意あるdeferが終了を妨げます。通常budgetをそのまま適用するとresource exhaustion時にcleanupできません。折衷としてmax_cleanup_steps、cleanup wall grace、host access deny、nested defer limitを設けます。outcome usageへcleanup stepsを別計上します。

cancel時cleanupが外部I/Oを行う場合、userが即停止を期待する一方resource releaseが必要です。capability/policy別にbest-effort cleanupを設計します。current codeの単一flagはシンプルだが保証範囲を狭く説明します。

## O. debug state machineを停止理由ごとに読む

debuggerはtrace collectionとinteractive stopの二機能を同じoptionsへ持ちます。trace=trueだけなら停止しません。breakpointがあってcontrollerなしならsnapshotをrecordして評価を続けます。controllerありならeventを送ってresume actionまでblockします。この違いをAPI利用者が理解する必要があります。

### O.1 expression breakpoint

`break_expr_ids: BTreeSet<usize>`はIDだけでfunction qualifierがありません。current `maybe_breakpoint`がfunctionを併用せずset membershipだけなら、すべてのfunctionの同IDで停止します。V08でIDがfunction-localと説明したため、debug APIのscope gapです。`FunctionExprBreakpoint { function,id }`へ変える改善があります。

global IDとして使いたいならproducerがmodule-global stable IDを作る必要があるがcurrent wireではありません。source breakpointの方がfunction scopeをdebug locationから絞れる可能性があります。

### O.2 conditional breakpoint

conditional entryもexpr ID、local name、equals stringだけでfunctionを持ちません。local lookupがcurrent frame topから値を取りdisplay equalityします。missing localはcondition falseかerrorかを確認します。一般expression evaluatorを呼ばないためread-onlyだが、display自体がlarge recursive valueでcostを使います。

Float、String escaping、record field order、closure generationがcondition syntaxになります。typed comparisonではありません。`"42"` StringとInt 42のdisplayが同じ`42`なら区別できない可能性があります。conditionにMirValue scalar literalを持つ方が安全です。

### O.3 source breakpoint

source breakpointはpath、line、optional ReadOnlyConditionを持ちます。debug info locationからfunction/expr ID→source file/rangeを探し、workspaceRelativePathを優先するかabsolute pathもmatchするかを見ます。path separator/case/symlink normalizationをconsumerで再び行うかを確認します。

同lineに複数expressionがあればすべてで停止し得ます。column指定はAPIにないです。generated expressionが同spanを共有すればstepが増えます。breakpoint snapshot sourceにはcolumnが入るので表示できるが設定粒度はlineです。

### O.4 step mode

Intoは次expression、Overはreference depth以下/同call depth、Outは浅いdepthへ戻るまで等の判定を`step_reference_depth`とframes lengthで行います。modeがstop後resume actionからどう更新されるかを見ます。Continueはbreakpointだけ、Entry stopがいつ起きるかを確認します。

call/handler/active pattern専用frameがtrace Callを出さなくてもdepthは増えるためstep over behaviorに影響します。module binding初期化中もentry前breakpoint/stepが起きるかをAPI仕様にします。

### O.5 pause request

controller.request_pauseはmutex state flagをtrueにし、Machine safe point/`maybe_breakpoint`がtakeします。CondvarへnotifyしないのはMachineがまだrunningでwaitしていないためです。long operationでは次exprまでpauseしません。

複数pause requestはbooleanでcoalesceします。停止中にpauseを送ってもresume actionではありません。controller misuseをtestします。lock poison時take returns false、stop_and_waitはTerminateへfail-closedします。

### O.6 stop snapshot

snapshotはfunction、expr ID、span、source、stack、localsを持ちます。localsはcurrent frame BTreeMap順でrecursive childrenを作ります。globalsを含むかを確認します。closure capturesがcurrent locals mapにあるため表示されるが、outer frames/globalはstack nameだけかもしれません。

large/cyclic value snapshotはresource riskです。LocalSnapshotはclosure/parserを展開しないためRc cycleを避けます。Array/Record/Constructorは全要素を展開し、max children/depthがありません。debug optionにsnapshot limitを追加する価値があります。

### O.7 stop_and_wait

event sendが失敗すればTerminate、mutex/condvar poisonもTerminateになります。receiverがeventを受けた後resumeを送らなければworkerは無期限blockします。callerはtimeout/cancelでcontroller.resume(Terminate)を保証する必要があります。Machine wall time budgetはwait中safe pointを回らないため解除しません。

debug session orchestrationはV10/toolingの責務だが、V09 APIのblocking contractとして明記します。Drop時auto-continue/terminateがないならRAII guardを検討します。

### O.8 trace sequence

sequenceはtrace vector length等から単調増加します。maxに達した後eventを捨てるとsequenceも増えないか、内部counterは増えるかを見ます。Breakpoint eventをtraceへ追加する条件、snapshot vectorとの1対1を確認します。

Enter/Leaveはerror時もLeaveをemitする`eval_expr` wrapperのsource順です。ただしsafe point/breakpointでerrorになればEnter前なのでpairがありません。Call/Returnもbody error時Return emit後に`flow?`するためpairが残ります。cleanup/Panic/HostOperationがnestedするsequenceをcase studyで追います。

## P. debug source mapとstackの接続

`source_location`はdebug info sources/locationsからfunction名とMIR IDに合うentryを探します。source IDからpathを得てstart line/columnを返します。V08 producerがfunctionごとに同じIDを使うためfunction scope条件が不可欠です。

### P.1 path choice

sourceにworkspaceRelativePathがあればそれを返し、なければpathを使うsource branchを確認します。breakpoint inputがabsoluteでartifactがrelative、または逆の場合にmatchしない可能性があります。execution callerがpath remapを行うAPIは見えません。

reproducible artifactのrelative pathとlocal debuggerのabsolute fileを結ぶworkspace root optionが必要です。string suffix matchは異なるsame-suffix fileを誤認するため慎重にします。

### P.2 line/column trust

consumerはdebug payloadのstartLine/startColumnを信頼し、lineStarts/source contentから再検算しません。untrusted current-schema artifactが不正lineを入れてもexecution semanticsには影響しないがUI misdirectionが起きます。source spanとdebug range整合validatorを追加できます。

source breakpointはlineだけでmatchし、span byteを使いません。debug payloadがないprogramではsource breakpointは作動せず、expr ID breakpointは使えます。run_config accessorと同様、debug info存在をcallerが先に確認できます。

### P.3 stack timing

`attach_stack`が最上位run error後に呼ばれるが、call_functionはbody resultを得たあとframeをpopし、その後`flow?`でerrorを伝播するsource順なら、errorが上がるたびframeがpopされ、最上位にはstackが空になる可能性があります。一方`eval_expr`内at_expr function位置は残ります。unit testにnested stack assertionがないため、full call stack保持は未保証として扱います。

改善するならcall_functionがerrorへstack frameをprependしてからpopする、またはdiagnostic生成時にMachine frames snapshotを付けます。二重attachを避けます。debugger stackとdiagnostic stackを同じhelperで固定します。

### P.4 current_expr

frame.current_exprはeval_expr lookup後に更新され、child評価中はchild ID、戻っても親へ復元しないsource可能性があります。error後stackのcurrent exprが最深childを示すのは有用だが、Leave時親へ戻すdebug steppingには影響します。stack frame current expression semanticsを「現在/最後に評価した」のどちらか明記します。

recursive eval前にparent IDを保存/restoreする設計ならtraceとstackが一致します。current sourceをtestでcharacterizeします。

## Q. fuzz harnessをcoverageの観点で読む

mutation harnessは外部fuzzerなしで常設でき、build artifact一つでpanic-free smokeを行えます。seed、PRNG、mutation数が固定なので再現性があります。失敗iterationが分かれば同algorithmで再生成できます。ただしcrashing input bytesを保存しないため、state/iteration再生toolが必要です。

### Q.1 seedの性質

seedはcurrent schema/producer/targetとfunctions空です。未変異ならloaderは`function_unresolved`を返します。成功programをseedにしないため、mutationの多くはJSON/schema入口で止まり、deep evaluator/prelink branchへ届きにくいです。

複数seed corpusとしてvalid scalar、deep graph、all practical variants、active pattern、debug、module binding、standard operationを持つとcoverageが広がります。mutation後にrunまで行うharnessも別に作るが、host Deny、strict budget、catch_unwind、timeoutを設定します。

### Q.2 mutation operator

1〜8 byte XORはlengthを変えません。truncation、insertion、duplicate key、huge number/string/vector、UTF-8 boundary、deep nestingを生成しにくいです。structured JSON mutationとraw byte mutationを併用します。ID/referenceだけを変えるsemantic mutatorはprelink/evaluatorへ到達しやすいです。

PRNG stateはiterationを加えrotateします。platform usize差でindex結果が32/64bit異なる可能性を確認します。cross-platform corpus reproducibilityが必要ならu64 modulo lengthを明示します。

### Q.3 catch_unwindの範囲

catchは`load_json`だけを包みます。allocation abort、stack overflow、process abortは必ずcatchできるとは限りません。panic hookがstderrへ出す可能性もあります。Rust panic=unwind build前提です。sanitizer/Miri/AFL/libFuzzerを補完します。

assert result.is_okだけなのでloaderが全入力を誤ってOkにしてもfuzzはpassします。panic-free contractだけを測ります。valid/invalid classification、error code stability、no excessive time/memoryは別oracleが必要です。

### Q.4 iteration count

default10,000、traceでは100を使います。100 passはquick smokeで、coverage completenessを示しません。CI tierごとに100、10k、long-running corpusを分けます。benchmark同様出力schemaへseed/version/corpus hash/elapsedを足すと比較しやすいです。

## R. benchmark harnessを測定学として読む

micro benchmarkはperformance regressionの入口だが、測定setupを理解せずp50/p95だけ比べると誤ります。programはscenarioごとに一度loadし、runを30回測ります。load/prelink costはelapsedに入りません。options/Machineは各run新規です。

### R.1 scalar chain

100回のliteral/add chainでexpression dispatch、checked integer、allocationを測ります。postorder vectorをbodyからrecursiveに辿ります。deep linear recursionがnative call stackへ与える影響も含みます。結果stepsはalgorithm regression signalになります。

### R.2 recursive call

depth20のnamed function recursionはframe push/pop、name lookup、condition/binaryを測ります。max depth256内です。tail call optimizationはないです。depthを上げた別scenarioでbudget境界を測れるが、benchmarkは成功pathだけです。

### R.3 closure capture

base30をimmutable captureし12を加えるclosureはcapture slot clone、closure allocate、indirect callを測ります。mutable/recursive closureは別unit testにあるがbenchmarkしません。generationとRc overheadを含みます。

### R.4 pattern heavy

64armの最後にmatchするためlinear worst-like scanを測ります。pattern literal/bindingsは小さいです。decision tree optimizationが入ればsteps/timeが変わります。guard、record/slice/active patternは含みません。

### R.5 allocation

512 integer array literalでnested JSON literal parsing、MirValue vector、estimateを測ります。実allocator byteとusage estimateは一致しません。scenario名string_array_allocationでも実sourceを見てString要素があるか確認し、名前を盲信しません。

### R.6 operation dispatch

round_toはStdApiId preflightをload時に済ませ、runではcall operation、string match、numeric helperを測ります。registryが巨大化したときmatch codegen性能のbaselineになります。host accessはないです。

### R.7 deterministic I/O

environment map一件を読みます。capability/HostMode branch、BTreeMap lookup、Option constructor allocationを測ります。real OS I/Oではないためfilesystem/network latency benchmarkではありません。

### R.8 trace comparison

trace off/onはscalar size50を使います。同じartifactだが別measure callでloadし、machine noiseがあります。debug traceがResourceUsageを変えないunit assertionと、wall overheadをp50/p95で観測します。trace vector allocationはusage allocation_bytesにcountされないため、memory overhead metricには現れません。

### R.9 percentile

valuesをunstable sortし、index`((len-1)*p).div_ceil(100)`を取ります。30 samplesのp50/p95 indexを手計算し、一般的nearest-rank定義と比較します。warmupを捨てず最初runも含みます。JITはないがOS cache/allocator warmupが影響します。

### R.10 JSON output

schema、scenario、samples、p50/p95、steps、allocation、traceを持ちます。machine/OS/Rust version、commit、interpreter versionがないため異machine比較には情報不足です。benchmark runnerが外側で環境metadataを付けるかを確認します。数値閾値がないためcommand successとschema/scenario集合をV09 evidenceに使い、性能改善のpass/failには使いません。

## S. test suiteをassertion単位で読む

16 unit testと1 integration testは広いが、5,735行すべてを均等に通すわけではありません。test名、fixture、assertion、通過しないbranchを対応付けます。test countではなく契約coverageを読みます。

### S.1 scalar block

`scalar_blockを実行する`はcurrent envelopeをloadし、20/22 literal、binary addition、block tailを実行してvalue/exit42をassertします。schema→prelink→Machine→scalar evaluator→outcomeの最小vertical sliceです。trace、usage exact、overflowは別testです。

### S.2 dangling/native

`danglingとnativeをpreflight拒否する`という名前でも表示されたfixtureはdangling binary assertionだけか、source全体を確認します。test名に複数機能があってassertionが一方だけなら証拠を過大評価しません。dead nativeは後の専用testとintegration fixtureが補います。

### S.3 budget/breakpoint

一test内でmax steps0、expr breakpoint、debug trace/stepとbaseline value/usage等価、call depth0、allocation0、wall zero、pre-cancelをassertします。breakpoint snapshot内容の全field、trace上限、cleanupは別testです。

debugged usageがbaselineと同じというassertionはtrace/breakpoint bookkeepingをResourceUsageへ加算しないcontractを固定します。実memory/time overheadがない意味ではありません。

### S.4 controller

worker thread、event receiver、completion channelで停止を検証します。stop reason/expr ID、resume前未完了、Continue後valueをassertします。StepOver/Out、Terminate、receiver drop、lock poison、pause requestは未保証です。timeout一秒はflaky riskがあるがdeadlock検出に必要です。

### S.5 conditional/source breakpoint

conditionalはparameter input42、equals42で一snapshot、value不変、locals表示をassertします。false condition、missing local、String/Int display collisionは未検証ということです。source breakpointはdebug schema fixtureを直接作りrelative path/line→source snapshotをassertします。複数function同IDやpath mismatchは未検証ということです。

### S.6 cast/format/binary

castはsigned/unsigned0bit error、signed/unsigned128bit successということです。負からunsigned、overflow、float/pointer castを網羅しません。formatはpadding、hex uppercase、float precision、escaped brace success、arg不足、String hex errorを確認します。checked additionはi64代表5値直積25caseをRust checked_addと比較し、他operator/widthは未保証です。

### S.7 deterministic host

environment operationのcanonical ID、capability、Deterministic map、traceを使い二run value/trace一致、secret value非包含をassertします。time/random/file/Normal/Deny、secret key非包含は別途必要です。options closureが毎回同host stateを作るため再現性を保証します。

### S.8 forged ID/pointer

forged StdApiIdはknown nameでもoperation unresolved、raw pointer typeはpointer unsupportedをassertします。ID collisionやalias println、nested pointer label、return/paramだけpointer等を全て試しません。preflightはexpr.tyを見るためfunction return typeだけPtrでexprがUnitなら拒否するかを確認します。

### S.9 mutable/recursive closure

一testにmutable capture二callでouter x=3と、recursive closure depth5で5の二fixtureがあります。immutable capture snapshot、Rc cycle leak、call depth failureは未検証ということです。具体ID graphが大きく、source change時snapshot保守costがあるがend-to-end valueを固定します。

### S.10 propagate

nested let initializerのErr(7)がfunction境界まで短絡し、42 tailを無視することをassertします。Ok/Some/None、qualified user constructor collision、defer併用は未検証ということです。FlowをRust errorと分ける主要証拠です。

### S.11 cycle/dead native

self-tail cycleをcontrol invalid、false branchのLLVM IRをnative unsupportedにします。cycleはroot/self一種で、mutual/dead cycle/deep chainは未検証ということです。dead nativeはwhole-program preflightのreachability-independent性を保証します。

### S.12 cancel cleanup

低max steps、mutable x、defer assignを持つblockをrunしbudget codeとCleanup trace存在をassertします。x最終値はoutcomeにないためcleanupのassignment完了まで直接assertしません。cleanup中allocation/call/wall、nested order、cleanup errorは未保証です。

### S.13 unsupported fixtures

四実fileのexact codeをassertします。fixture内容のschema current、path、deadnessをreviewします。testはerror message、function/span、no side effectをassertしません。loader fail-closedのartifact-level regressionとして価値があります。

### S.14 coverage gap

専用testが不足する主要領域はeffect handler、active pattern、module binding、parser runtime、standard operation registry全対応、function duplicate/empty、active duplicate、trace truncation、step modes/pause/terminate、diagnostic nested stack、varargs、immutable assignment、record rest、slice exact、regex semanticsです。原稿はbranchを説明する際、これらをunit passへ算入しません。

## T. 変更ガイド——MIR variantを追加する

新variant追加はcontractsとfrontendだけでなくinterpreterの六箇所以上へ波及します。support inventory、`expr_references`、preflight policy、`eval_expr_kind`、value/allocation/display、tests/unsupported fixture/benchmarkを更新します。debug traceとresource safe pointは共通wrapperを通る限り自動だが、variant内部loop/callは追加accountingが必要です。

### T.1 support levelを先に決める

Practical、Experimental、NativeUnsupportedのどれかを決め、inventory labelとpreflightを一致させます。ExperimentalSupportedを表すenumがないなら追加するか、unsupportedならevaluator branchをreachableにしません。source commentへfeature gate/authorityを書きます。

### T.2 child references

variantが持つ全MirExprIdを`expr_references`へ返します。optional、statement/pattern内部、handler entry等を忘れません。duplicate childは許すか、cycle検査が意味上のloopを誤拒否しない表現かを確認します。graph property testへvariantを追加します。

### T.3 evaluator

child評価順、short circuit、Flow伝播、allocation、type mismatch code、program panic、unsupported codeを決めます。Rust panic/unwrapを避けます。large inner workにはsafe pointを追加します。host accessならcapability/HostMode/trace redactionを設計します。

### T.4 consumer parity

LLVM backendや他engineが同variantをどう扱うかV11以降を検索します。MIR interpreterだけのdesugaringで意味が違わないかをcase fixtureで比較します。execution orchestrationがsupport inventoryをroutingに使うならversionとfallback policyを更新します。

### T.5 schema rollout

new wire variantはold consumerがcurrent schemaのままUnknownへ畳む可能性があります。実行意味に必須ならschema versionを上げます。producer/consumer rollout、cache invalidation、future rejection traceを更新します。optional variantでもdead code preflightがwhole artifactを拒否するpolicyを考慮します。

## U. 変更ガイド——standard operationを追加する

canonical pathとStdApiIdをcontracts/manifestで定義し、frontendがcallee/callへIDを付け、interpreter registered listとdispatch branchを同時更新します。name aliasが必要ならcanonical helperへ明示します。string nameだけでacceptしません。

### U.1 argument contract

arity、MirValue shapes、error code、result typeをbranchで検査します。typecheckerが保証してもuntrusted artifactを扱います。composite resultはallocateを通します。callback closureならcall depth/Flow/error semanticsを決めます。

### U.2 purityとhost

pure operationかhost operationかを分類します。hostならcapability ID、Normal/Deterministic/Deny behavior、Const profile、trace redactionを実装します。Deterministicに合理的modelがないoperationはDenyするかvirtual resourceをoptionsへ追加します。

### U.3 registry drift test

registered名集合をiterateし、各canonical ID/nameがpreflightを通る最小call fixtureを生成します。dispatch branchの存在をcompile-timeに列挙できなければ代表args factoryを持ちます。逆にdispatch branchのnameがregistered集合へあることもassertします。

### U.4 docs/benchmark

operation categoryごとに一vertical testを置き、high-cost/new host operationはbenchmark scenarioを追加します。benchmark schema/scenario変更をhandoffへ記録します。operationの機能一覧で本文量を埋めず、代表的contractと共通patternを説明します。

## V. 変更ガイド——value、budget、debugを拡張する

### V.1 MirValue variant

new valueはdisplay、estimated bytes、PartialEq、snapshot children、pattern、format、binary/cast、host serializationを更新します。reference/cycleを持つならDebug/equality/snapshotが無限再帰しないようにします。Rc/Weak ownershipとdrop testを用意します。

Pointerを追加する場合はtarget-aware memory model、allocation/provenance/alignment/lifetime、unsafe policyを先に設計し、preflight pointer rejectionを解除します。単なるu64 address variantで済ませません。

### V.2 ResourceBudget dimension

parser nodes、output bytes、trace bytes、cleanup steps等を追加するならbudgetとusageの両struct、safe points、diagnostic reason、benchmark JSON、execution options mappingを更新します。既定値と0境界、saturation、cleanup behaviorをtestします。

既存diagnostic codeを維持しstructured dimension fieldを追加すればtool互換性を保てます。message parsing依存を減らします。wall timeはDurationをserializeしないoptions internalなのでCLI config mappingがV10にあります。

### V.3 Debug breakpoint key

expr IDだけからfunction+IDへ変更する場合、API type、CLI/protocol、snapshot、testを更新します。source breakpoint column/module/path remapも設計します。old caller向けdeprecated constructorを用意できるが、ambiguous global ID semanticsを続けません。

### V.4 snapshot limits

max depth、max children、max string bytesをDebugOptionsへ追加し、truncated markerをLocalSnapshotへ持ちます。budget usageとdebug overheadを分けます。secret redaction callback/field policyを導入する場合、condition equalityはredacted値で行わずoriginal read-only valueをtyped比較します。

### V.5 controller lifecycle

session guard DropでTerminateを送る、stop timeout、async channel、multiple observersを検討します。MachineがCondvar wait中にcancellation/wall timeをpollできるtimed waitも必要です。debug wait時間をexecution wall budgetへ含めるか除外するかを明示します。

## W. failure triageを症状から逆引きする

### W.1 `schema_unsupported`

artifact header versionを確認しproducer binary/version、cache生成時刻を記録します。consumer upgradeかrecompileを選びます。body fieldを手で削ってcurrent versionへ書き換えません。target contract mismatchはcontrol invalidなので別laneです。

### W.2 `control_invalid`

messageからmalformed JSON、producer/target、duplicate function/ID、cycle、arity、capture/assignment等を分類します。load時ならartifact graph、run時ならdynamic value/slotを見ます。同codeが広いためfunction/expr/spanの有無が手掛かりになります。

### W.3 `expr_unresolved`

function body、child reference、runtime eval lookupのどこかをmessageで分けます。wire expr vectorとID→index mapをdumpし、producerのpostorderやID relocationを確認します。別function IDを参照していないかを見ます。

### W.4 `operation_unresolved`

callee name、std_api_id、runtime_call_id、registered list、canonical alias、dispatch branchを比較します。known name+wrong IDならforgery/drift、correct ID+unregisteredならfrontend/interpreter version mismatch、registered+branchなしなら二registry driftです。

### W.5 `variant/native/pointer/ffi/unsafe unsupported`

support inventoryとpreflightを照合し、dead codeでも拒否するpolicyを利用者へ説明します。execution engineを変える判断はV10で行い、interpreter内でskip/fallbackしません。artifactを別targetで再生成できるか確認します。

### W.6 `type_contract_missing`

expr.ty空欄ならload時、runtime value shape/arityならeval時です。frontend typed dump、MIR expression、actual MirValueを比較します。手編集artifactだけでなくstandard operation registryの期待shape driftも疑います。

### W.7 `program.panic`

function/expr/span/stack、trace Panic/Enter/Leave、stdout/stderr、cleanup eventsを保存します。language-level panic、overflow/index、match nonexhaustive、host file failureをmessageで分類します。Rust process panicではないことを確認します。

### W.8 `budget_exhausted`

messageのdimension/cancel、usage values、budget options、trace最後のexpr、cleanup eventsを記録します。stepsはnode dispatch、allocationはestimate cumulativeであるため実CPU/heapと直接比較しません。debug wait/host blockでwall超過の場合safe point検出遅延を考えます。

### W.9 breakpointが止まらない

debug info存在、path/line、workspace-relative、function/expr location、condition local/display、controller channelを確認します。expr IDがfunction-localで同ID他functionへ止まる逆問題も見ます。trace=trueだけではinteractive stopしません。

### W.10 runが戻らない

debug controller wait、long host I/O、parser recursion、cleanup infinite loop、while safe point/cancelのどれかを切り分けます。thread stackとlast traceを読みます。cancellationはdebug Condvar waitや一node内operationを即中断しません。

## X. ケーススタディ

### X.1 support inventoryをroutingに使う

execution orchestratorがartifactをscanし、inventoryでPracticalだけならMIR engineを選ぶとします。PerformCallはinventory上unsupportedなのでLLVMへrouteする一方、direct `load_json`なら実行できます。この不一致を許すとengine選択で挙動が変わります。

解決にはinventoryを実preflight policyから生成するか、`ExecutableMirProgram::supports(bytes)`がloadと同じvalidatorを使います。experimental opt-in optionを追加する場合、load APIへpolicyを渡し、default fail-closedとtestを固定します。V10は表を独自複製しません。

### X.2 resource-safe parser service

untrusted sourceを`std.parse.run`で処理するserviceを考えます。Machine steps/wall/allocationだけではparser内部backtrackingやinput sizeを十分countしない可能性があります。RunConfig ParseLimits fieldsが実適用されるか確認し、未適用ならparser evaluatorへinput/depth/backtrack/node countersを実装します。

HostMode Deny、capabilities空、max output/trace/snapshot、cancel token、load size上限を設定します。fuzz corpusへdeep combinator/zero progress/Unicode escapeを加えます。MIR schema validationだけでuntrusted source安全性を主張しません。

### X.3 deterministic test runner

time、random、environment、filesを固定し、profile Deterministic、capabilitiesを最小集合にします。program、options seed/maps、interpreter version、MIR hashをtest artifactへ記録します。二run value/stdout/stderr/trace/usageを比較します。

wall timeだけ実host依存なので閾値を十分大きくするかdeterministic modeで無効化します。debug traceにsecret payloadを入れず、outcome value/test event logのredaction policyを別にします。benchmark p50は再現性assertへ使いません。

### X.4 cancellationとdefer cleanup

長loopにfile handle release deferがあるとします。cancel flagを別threadからsetし、次safe pointでbudget code/message cancel、blockがcleanup laneへ入ります。cleanup中safe pointはskipするがhost/file close operationのcapabilityとbudget挙動を確認します。

cleanupが失敗した場合primary cancelを保持するdiagnostic chainingが必要です。interactive debuggerが停止中ならcancelだけでCondvarを起こさないためcontroller Terminateも送ります。V10 runnerが二signalを統括します。

### X.5 source breakpoint across workspace

artifactは`src/main.reml` relative path、debuggerは`/work/project/src/main.reml` absoluteを持ちます。current exact matchで止まらないならexecution optionsへworkspace root/remapを渡します。artifact自体を書き換えずconsumer mapping layerで解決します。

同名relative pathを持つdependency moduleを区別するためmodule/source IDもkeyへ含めます。lineだけで複数exprへ止まるのでUIは最初/全てpolicyを決めます。expr ID breakpointをfallbackにする場合functionを含めます。

### X.6 nested stack diagnostic

main→parse→callback→panicのcaseで期待stackを設計します。current frame pop順でstackが失われるなら、error生成時snapshotまたは各call boundary prependへ修正します。function/expr/spanとdebug source locationを各frameへ付けます。

testはexact order、panic location、no duplicate、cleanup frame、active/effect handler frameをassertします。trace Call/Returnとstackを照合します。stack表示を直す変更はprogram semanticsを変えないがdebug schema/outcome contractへ影響します。

### X.7 regex pattern correctness

source `/^ab+$/`を期待するのにruntime containsなら文字列`xx^ab+$yy`がmatchし得ます。仕様がregexなら実engineを導入し、pattern compileをload/prelinkで行いExecutableProgramへcompiled formを置きます。compile errorはcontrol/type contract、input no-matchはNoneで分けます。

regex complexityをresource budgetへ統合し、Unicode/capture/flagsをshared contractで表します。Practical support前にfuzz/timeout testを置きます。単にcrateを追加してcontainsを置換しません。

### X.8 recursive closure leak

benchmark binaryを大量loopしprocess RSSが増える場合、self Rc cycleを疑います。Closure capture self slotをWeakにする、Machine drop時にknown recursive slotsをUnitへclearする、arena/GCを導入する案を比較します。

Weakならcall時upgrade failureをdiagnosticにします。closureがMachine外outcomeへ出るかを見ます。allocation usageへlive/cumulativeを分け、leak regression testをprocess/instrumented allocatorで行います。

### X.9 module binding failure isolation

binding aがhost environment、bがpanic、entryがpureとします。Machineはaをglobalへ入れbで失敗しentryへ進みません。outcome valueなしだがhost operation/trace/usageは残ります。次runは新Machineなのでaを再評価します。

module initをexactly once process-wideにcacheする変更はhost side effect、failure retry、capability/options差を変えます。ExecutableProgramへglobalsを移さず、execution orchestratorのcache policyとしてversion/options keyを設計します。

### X.10 operation registry generation

contracts manifestからcanonical path、ID、arity/value schema、purity/capability、deterministic adapterをcode generateします。interpreterはgenerated registryからpreflight/dispatch skeletonを使い、handwritten semantics functionを登録します。missing functionをcompile errorにできます。

ただし標準operationの複雑overload/parser/test toolingを一つのgeneric schemaへ押し込みません。generated metadataとhandwritten matcherの境界を明確にし、artifact schema/versionを管理します。

## Y. 読者実習

第一に、scalar programのbodyからrecursive evaluation順を紙に書き、stepsとallocation estimateを予測します。実outcomeと比較し、どのvalue branchがallocateを通らないか特定します。trace on/offでusageが同じ理由を説明します。

第二に、duplicate ID、dangling child、self cycle、dead LLVM IRを一つずつartifactへ入れ、どのgate/codeが最初に返るか記録します。二不正を同時に入れdiagnostic priorityも確認します。loaderがprocess panicしないことをassertします。

第三に、mutable/immutable captureを同じprogramで比較しouter localの最終値を観測します。recursive closureのslot graphをRc矢印で描きます。Weak/cycle cleanup案を提案します。

第四に、全pattern variantのvalue/match/bindingsをtable testにします。record余分field、slice Restなし余分中央、qualified constructor衝突、nonliteral range、regex metacharacterを重点にcurrent behaviorをcharacterizeします。

第五に、Perform/Handle/Resumeの最小artifactを作り、inventory、preflight、evaluator結果を比較します。resume、abort、return entry、unhandled、nested same-name handlerをtestします。support policyを変更せず事実を記録します。

第六に、Deterministic hostでtime二回、random三回、environment/fileを実行し、二run一致、trace payload非包含、capability不足、Denyを比較します。Normal modeはsandbox temp resourceだけで試しcleanupします。

第七に、steps/call/allocation/wall/cancel各境界をlimit-1/limit/limit+1でtable化します。nested deferを加えcleanup trace/order、usage counting、secondary failureを観測します。

第八に、二functionがともにexpr ID 0を持つartifactでexpression breakpointを設定し、停止scopeを確認します。source breakpoint、conditional、StepOver/Out、Pause/Terminate、receiver dropも試します。debug threadを必ずresume/terminateします。

第九に、fuzz harnessのseedをvalid scalarへ変えた別実験を作り、structured ID mutationを追加します。100/10kでerror code分布とpanicを記録します。production fileは変更せず調査packetへ結果を残します。

第十に、benchmark JSONを二回取得しsteps/allocation/scenario/schemaは比較し、p50/p95は環境揺らぎとして記録します。interpreter version/commit/environment metadata追加案を作ります。

## Z. 用語と最終不変条件

**prelink**はwire name/ID参照を実行用indexへ解決しgraph validityを検査する段階です。machine code linkではありません。**preflight**はprogram全体がinterpreter support/policy範囲内か実行前に検査します。dead codeも対象です。

**slot identity**は複数name/closureが同じmutable cellを共有する同一性です。値cloneとは違います。**frame**は一call/handler bodyのlocal slotsとcurrent exprを持ちます。**global**はmodule binding値のslotでrun-localです。

**Flow**はContinue/Return/Propagate/EffectAbort/Resume/Panicというlanguage control、**MirDiagnostic**は外部へ報告するfailureです。private control付きdiagnosticは二API shapeを橋渡ししserializationされません。

**resource budget**はstep dispatch、frame depth、value allocation estimate、wall timeの上限です。実CPU命令、native stack、live heapの完全測定ではありません。**safe point**はbudget/cancel/debugをpollできるexpression境界です。

**deterministic host**は時刻、乱数、file、environmentをvirtual stateから返し再現可能にします。authorityはcapabilitiesとmode/profileの組合せであり、frontend metadataではありません。**redaction**はtraceへsecret payloadを入れないことで、outcome/debug全体がsecret-freeという意味ではありません。

**trace**は上限付きevent列、**breakpoint snapshot**は停止地点のstack/locals/source、**controller**は別threadからpause/resumeする同期handleです。controller待機はbudget safe pointを回さないblocking stateです。

本巻で確定した不変条件は、current schema/producer/target、非空unique function、ID/reference/cycle validity、whole-program unsupported preflight、exact call arity、frame/slot評価、four-dimensional budget、module binding before entry、debug/outcome収束です。

非保証も明確です。全MIR variantがPracticalではありません。effect inventoryとreachable evaluatorは一致しません。varargs arity、runtime immutability、record/slice/regexの完全仕様、active/effect/parser全branch、native stack/load resource limit、full diagnostic stack、function-scoped expr breakpoint、cleanup resource bound、Rc cycle解放はcurrent evidenceから完全保証できません。trait dictionary arityはE005/E006/E008/E010〜E012の範囲で保証し、未試験のcarrier形へ一般化しません。

## AA. 結語

MIR interpreterの価値は、JSONをswitch文で評価できることだけではありません。transport artifactを実行可能programへ変える前に構造とsupportを検査し、実行中は値とcontrolを型のあるstateとして持ち、host authorityとresource/debug policyを外から注入し、成功も失敗も観測可能なoutcomeへ戻すことにあります。

その設計を正しく読むには、loader passを安全性証明へ広げすぎず、budget数字を実memory保証と誤認せず、inventory labelをevaluator behaviorと照合し、test一件を全branch保証へ数えない姿勢が必要です。本巻は正常scalarだけでなくdead native、forged ID、cycle、cancel cleanup、secret redaction、debug blocking、experimental effect gapを同じsource-level精度で扱ったということです。

次巻では、このengine APIを外側から選び、run config、cache、target、artifact、AOT/ORC/Wasm/WASI、fallback policyを統括するexecution layerを読みます。V09が渡すのは、成功値だけではありません。拒否理由、usage、trace、breakpoint、profile、versionを含む、engineとしての完全な観測結果です。

### 現行補足――AG. 追補結論

MIR interpreterはcompilerの「簡易実行器」ではありません。frontend/backendの共有契約を実際の値へ移すreference consumerであり、unsupported/native/host/resource/debugの境界を最も明示的に観測できる場所です。ここで意味が曖昧ならLLVM backendとの差を比較する基準も失います。

一方、reference consumerという言葉も全仕様実装を意味しません。support inventory、preflight、evaluator、testsの差を見れば、Practical subset、experimental code、明示拒否、未検証branchが混在します。完全解説はその混在を平らな「対応済み」へ塗り替えず、どの層が何を保証するかを記録します。

その記録があれば、新variantやoperationを追加するとき、loaderだけ通して安心せず、graph、state、budget、debug、host、consumer parityへ手を伸ばせます。障害時にもprocess panic、artifact invalid、program panic、capability denial、budget cancel、debug waitを別原因として切り分けられます。これが本巻の到達点です。

## AB. source fileを責務の帯に分ける

`lib.rs`は5,700行を超えるため、先頭から末尾へ一度読むだけではstandard operationの長いmatchに中心設計が埋もれます。実務では責務の帯へ分け、変更目的に合う帯から隣接contractへ広げます。

### AB.1 interface帯

先頭約750行にはwire loader用struct、support inventory、value/parser/closure、diagnostic、resource、trace/debug、host/options/outcome、executable programが並びます。ここはpublic APIと長寿命data modelの帯です。field追加はserde/API/testへ広く影響します。

まずderiveとvisibilityを見ます。MirValueはSerializeでない、MirDiagnostic/Outcome/Trace/SnapshotはSerialize、optionsはruntime inputでSerializeを必須にしない等、boundaryが異なります。Debug/PartialEqの手動実装はsecret/cycle/identity policyを表します。doc commentが少ないfieldは本文のowner/default/authority ledgerで補います。

### AB.2 load/prelink帯

約750〜1180行は`load_json`、accessor、preflight、target validation、function prelink、reference enumeration、cycle detection、diagnostic position helperです。artifactが実行stateを持つ前のpure/mostly-pure validation帯で、fuzzの主対象です。

この帯を変更するときはerror orderとfail-closed性を守ります。`load_json`途中でHostModeやfilesystemへ触れません。prelink resultはimmutable programに格納し、runごとに再validationしない前提になるため、wire dataを後からmutateできないownershipが重要です。

### AB.3 Machine core帯

約1180〜2400行はMachine state、run/call/module init、eval wrapper、expr match、literal/inline/block/call/closure/effect/matchです。language semanticsとresource/debug hookが交差する最重要帯です。

`eval_expr_kind`へbranchを足すとき、子を`value`か`eval_expr`のどちらで呼ぶかがFlow伝播を左右します。`value`がReturn/Propagateをどう包むかを確認します。結果をallocateするか、Flow::Continueへ直接置くかがusageを変えます。at_exprを使えば位置が付くがMirDiagnostic::newだけではfunction/ID/spanが欠けます。

### AB.4 standard operation帯

約2400〜3580行はnamed standard operationsの大きなdispatchです。domainごとにhelperへ分割されず一matchに集中するため、registry drift、review conflict、file可読性が課題になります。parse/test toolingのbranchが特に大きいです。

分割するなら`call_parse_operation`等が`Option<Result<...>>`またはregistry dispatchを返し、unknownとargument errorを区別します。Machine mutable borrow、function/expr context、allocate/host helperを渡すAPIを設計します。単に別fileへ移すだけでもsource map/target inventoryを更新します。

### AB.5 host/resource/debug帯

約3580〜3960行はhost_time/read/env/random、value/expr/slot/bind/assign、allocate/safe_point/budget/emit/breakpoint/source/stackです。policyと観測の帯で、language variant追加からも呼ばれます。

budget check順、cleanup mode、trace limit、breakpoint condition、controller waitを変更すると全式へ影響します。focused testsだけでなくscalar baseline equivalence、cancel cleanup、deterministic host、debug concurrencyを再実行します。host helperはpayloadをdiagnostic/traceへ含める前にredaction reviewします。

### AB.6 parser/value helper帯

約3960〜5260行はparser evaluator、literal/binary/cast/format、registered operation list、test event、small parsers、test matcher、pattern matcher、ID helperです。shared contractとstandard library semanticsを手作業で再現する帯で、drift riskが高いです。

helperがOptionを返すとmalformedとno-matchが同じになる場合があります。untrusted artifactに対してResultへすべき箇所を分類します。numeric width、format spec、Unicode、pattern qualified nameはspecと照合します。

### AB.7 tests帯

末尾約500行はJSON fixtureを直接作るunit testsです。helper `program`がschema/producer/targetを毎回正しく付け、loadを必ず通します。fixtureが大きいtestはbranch coverageが高い一方、field rename差分が読みにくいです。小helperでliteral/identifier/callを組み立てても、production serializerと同じbugを共有しないようgolden fileも併用します。

## AC. 不変条件をassertionへ変換する

本文の説明をreview checklistで終わらせず、実装可能なassertionへ落とします。ここでは優先度順にtest designを示します。

### AC.1 loader property

任意accepted programについて、全function name unique、functions非empty、全expr type nonempty、ID unique、body/child resolved、graph acyclic、preflight supported、std ID/name canonicalです。`validate()` helperをpublic/privateに抽出しload resultへdebug_assertできます。

任意bytesについてloadはpanicしない、成功ならpropertyを満たします。fuzzerは成功resultにvalidatorを再適用します。size/depth上限を導入したらbounded time/memoryもpropertyにします。

### AC.2 evaluation determinism

HostMode::Deterministic、同program/options/argsならvalue、exit、stdout/stderr、diagnostic code/message/location、usage、trace、breakpointsが同じです。ただし wall time budgetで片方だけfailureにならない条件を設定します。interpreter versionも同じです。

Debug controllerのinteractive timingはtrace順へ影響しないかを比較します。pause request時点はnondeterministicなので除外/recordします。BTreeMap orderとfunction vector orderを固定します。

### AC.3 debug non-interference

controllerなしtrace/breakpoint/stepを有効にしてもprogram value、stdout/stderr、diagnostic、semantic usageがbaselineと同じです。既存testはscalar一件でvalue/usageを確認します。closure/host/effect/cleanupでもproperty化します。

interactive Terminateは意図的に意味を変えます。Breakpoint snapshot生成によるallocation budget非計上はcontractとして明記します。condition readはslotをmutateしません。

### AC.4 cleanup exactly once

登録済みdeferは各block exitで逆順に一回ずつ実行します。normal、return、propagate、panic、type error、budget、cancel、effect abort/resumeをparameterized testにします。static defers/defer_lifo/runtime registrationの組合せも含みます。

cleanup secondary failure時のexpected diagnosticを決めます。nested blockはinner reverse後outer reverseということです。unregistered conditional deferを実行しないことを検証します。現在のstatic list policyが違えば仕様gapを先に解決します。

### AC.5 scope identity

immutable captureはsnapshot、mutable captureはshared slot、parameter shadowはnew slot、global/local shadow、match guard false bindings rollback、block scope exitをtestします。assignment immutable偽造artifactをどう扱うか期待を決めます。

Rc recursive closureは値を返し、program drop後cycleが残らない/許容するpolicyをmemory testで測ります。Closure equalityをlanguageから使わないならpublic exposureを狭めます。

### AC.6 pattern algebra

各patternについてsuccess bindings、failure None、malformed Errを分けます。OR first success、Binding merge、record rest/exact、slice rest/exact、range bound invalid、regex semantics、qualified constructor、active partial/totalをtable/property testにします。

guard false後locals mapだけでなくmutable slot side effectsをどう扱うか仕様化します。通常、guard effectはrollbackしないためtestで観測を固定します。

### AC.7 effect algebra

unhandled→error、resume→perform continuation、normal operation return→handler abort、return clause、nested shadow、outer abort pass-through、argument tuple arity、handler body error/cleanupをtestします。inventory/preflight policyも同じfixtureでassertします。

supportをexperimentalのままにするならtest名/feature optionでunstableを明示します。production execution routingが使用しないことをV10で確認します。

### AC.8 registry completeness

canonical operation metadataからregistered/dispatch/capability/deterministic supportを検査します。unknown ID、known name wrong ID、alias、runtime ID known/unknownをnegative testにします。operation resultがdeclared return shapeと一致するpropertyを可能な範囲で持ちます。

## AD. patch reviewの模擬演習

### AD.1 `max_output_bytes`追加patch

ResourceBudget/Usageへfield、Machine stdout/stderr append helper、host/println/test eventとの境界、budget diagnostic reasonを確認します。String value allocationとoutput bufferを二重countするかを決めます。既定値、zero、UTF-8 byte vs char、cleanup中outputをtestします。

InterpreterOutcome schemaはRust API serialize shapeが変わります。execution wrapper/CLI/benchmarkへfieldを出すかを確認します。debug trace detailはoutputでないです。Deny hostでもpure printlnがMachine bufferへ書くならcapability policyを定めます。

### AD.2 `Sleep` operation追加patch

Normal modeでthread sleepを許すとcancel/wall safe pointを長時間pollできません。Deterministic modeではvirtual monotonic timeを進め即時return、Deny拒否にします。capability time、Const profile、duration validation/overflow、trace payload redactionを実装します。

wall budgetをsleep前にremainingと比較し、cancel-aware condvar/parkを使います。benchmarkに実sleepを入れずvirtual scenarioを置きます。operation ID/name registryを同期します。

### AD.3 source breakpoint column追加patch

SourceBreakpointへoptional columnを足し、line-only旧behaviorをdefaultにします。source_location start/end rangeのどのcolumnでmatchするか、expression spanを含むcolumn全体かstartだけかを決めます。UTF-8/LSP unitsを明記します。

debug schemaは1-based columnを使います。CLI/editor adapterは0-based UTF-16から変換します。testは同line二expr、日本語前置、column omitted/currentを含みます。path/function scope gapも同時に悪化させません。

### AD.4 regex engine追加patch

new dependencyのsecurity/update、compile cache、flags/Unicode、resource limitをreviewします。pattern compileをload時に行うならExecutableProgramへcompiled objectを持たせ、Debug/Send/Clone要件を確認します。wire patternはshared typeから変更しない可能性があります。

invalid regexをpattern nonmatchへ落とさずcontrol/type diagnosticにします。contains current behaviorとのcompatibility breakをschema/language versionで扱います。benchmark/fuzzを追加します。

### AD.5 iterative graph DFS patch

深いgraphでnative stack overflowを避けるためexplicit stackにします。white/gray/black stateとiterator positionを保持し、cycle ID/path、O(V+E)、deterministic orderを維持します。全expr起点でdead cycleも検出します。

recursive/iterativeのproperty equivalenceをrandom small graphで比較し、10万chainをbounded stackでtestします。load memory budgetも設けます。HashMap index operator panicを避けます。

### AD.6 diagnostic stack patch

call_function/closure/handler/active pattern/parser callbackの各boundaryでframeをerrorへ追加する共通guardを作ります。frame pop前にcaptureし、同frame重複を避けます。at_expr primary locationとstack topの関係を定義します。

control transfer private diagnosticにはstackを付けず、real errorになった時だけ付けます。cleanup secondary errorはcleanup stackとprimary stackを両方保存します。serialization size上限を置きます。

## AE. 運用上の観測と限界

interpreter versionは`reml-mir-interpreter/0.1`としてoutcomeへ出ります。crate package version0.1.0、MIR schema0.2、producer version、target0.2、benchmark/fuzz output schema1という複数versionを区別します。bug reportにはすべて記録します。

### AE.1 logging

crate内で直接loggerへ出すよりoutcome/traceへ値を返す設計は埋込みに向きます。callerがstdout/stderr/diagnostic/traceをどこへ出すか制御できます。debug controllerだけはchannelで途中eventを送ります。long-running progress eventはないです。

diagnostic messageにfile path/operation name/valueが含まれ得ます。trace redactionだけでlog policyは完了しません。structured fieldごとのclassificationが必要です。

### AE.2 concurrency

ExecutableMirProgramはDebugだが内部HashMap/wireでimmutableなので複数thread参照可能かSend/Sync deriveを確認します。MirWireExpr/JsonValueは通常Send/Syncだがprogram APIが&selfを取ります。MachineはRc/RefCellでthread-local、各runが独立ならparallel run可能です。

DebugControllerはArc/MutexでSend、workerへoptionsをmoveします。HostMode::Normal process environment/filesystemをparallel runすると外部stateが共有されdeterministicでないです。test event appendも競合します。

### AE.3 caching

load/prelink済みprogramを再利用するとJSON validation costを省けます。programにはrun_config/debug/module bindingsを保持するがmutable globals/hostは持たないためrun isolationがあります。active pattern maps/functionsもimmutableです。

cache keyはartifact bytes/hash、interpreter version、MIR schema/targetを含めます。support/preflight bug fixで同artifact受理が変わるためinterpreter versionが重要です。V10でcache lifecycleを扱います。

### AE.4 outcome exit status

Int/UInt valueがi32へ入ればその値、overflowならNoneか0のどちらかsourceを確認します。示されたcodeではi32::try_from(...).okなのでoverflow value成功でもexit_status Noneになり得ます。その他valueは0、Unit0です。valueとprocess exitを混同しません。

program panic/errorはexit_status Noneで、execution wrapperがprocess nonzeroへ変換する責務があります。entry returns Bool/Stringでも0になります。言語仕様のmain return contractと同期します。

### AE.5 stdout/stderrとdiagnostic

panic messageをstderr Stringへ自動appendせずdiagnosticに置くなら、callerがrenderします。programがpanic前にstdoutを書けばoutcomeに残ります。cleanupもoutputし得ます。error時にbufferをdiscardしません。

deterministic rerun比較はdiagnostic stack/pathやtraceも含めるか選びます。absolute debug pathがmachine差を生みます。V08のworkspace-relative normalizationがここへ効きます。

## AF. 最終読解チェック

読者は次をsource symbolと状態変化で答えられるべきです。

1. なぜserde成功後にproducer/target/graph/preflightが必要か。
2. dead LLVM IRがfalse branchでも拒否されるのはどのloopか。
3. wire IDとvector indexを分けるmapは何を防ぐか。
4. expression recursionとrecursive closureのcycleはどう違うか。
5. mutable captureだけouter assignmentを共有するのはなぜか。
6. PropagateがMirDiagnosticでなくprogram valueへ戻る経路は何か。
7. cleanupは三種類のdefer orderからどう選ぶか。
8. cancel後cleanupを可能にするflagと、その限界は何か。
9. deterministic hostとcapability authorityはどう組み合わさるか。
10. allocation bytesがlive heapでない理由は何か。
11. expression breakpoint IDにfunction scopeがない問題は何か。
12. source breakpointはV08 debug payloadのどのfieldを読むか。
13. support inventoryとPerform evaluatorはなぜ一致しないと言えるか。
14. forged standard IDをnameだけで受けない検査はどこか。
15. regex patternが実際には何を行うか。
16. fuzz100が証明しないことを三つ挙げられるか。
17. benchmark p50をCI性能保証にできない理由は何か。
18. V09とV10のengine責務境界はどこか。

この問いに答える過程で、単にtype/function名を暗記するのではなく、artifact、ExecutableProgram、Machine state、Outcomeという四段階の値を描けることが重要です。

## AH. 実装者用の一ページ調査票

最後に、実際のbug reportへ添付できる調査票を示します。artifactについてはMIR schema、producer、target、hash、function/expr数、entry、run config/debug/plugin/externの有無を記録します。load failureなら最初のdiagnostic code/message/function/expr/spanと、JSON decode、compatibility、prelink、preflightのどこで止まったかを書きます。artifact全体を公開できない場合も、headerと問題functionをsecret除去して保存します。

runについてはinterpreter version、profile、HostMode、capability名集合、budget四値、cancel初期値、entry/argumentの型と表示を記録します。Normal hostを使った場合はOS、working directory、environment/fileのうち何を参照したかを書くが、secret値は記録しません。Deterministicならseed、virtual time、mapのkey集合とcontent hashを残します。

outcomeについてはvalue、exit、diagnostic、usage、stdout/stderr長、trace件数/末尾event、breakpoint件数を記録します。traceがmaxへ達したかを現fieldだけで判定できなければ、その限界も書きます。debug controllerを使った場合はstop reason、resume action、workerが待機した時間、receiver/controller lifecycleを記録します。

resource障害では、stepsがどのexpr入口でlimitを越えたか、call depthがentry/module binding/closure/active/effectのどこか、allocationがどのMirValueか、wall timeが長い一node operationかを切り分けます。cancelではflagをsetした時刻と次safe point、cleanup eventを照合します。allocation_bytesをRSSとして報告しません。

意味障害では、actual MirValue variant、expr.ty、operation name/ID、pattern variant/bindings、Flow、frame/local/global slotを記録します。mutable captureならRc identityをdebug instrumentationで比較し、名前/表示値だけで判断しません。constructorはfull qualified nameと末尾名を両方記録します。

再現手順はloaderだけ、run without debug、run with trace、run with breakpointの順に最小化します。debugを外しても再現するならsemantic/resource、debug時だけならsnapshot/controller/stepを疑います。HostModeをDeterministic/Denyへ変え、host依存を切ります。budgetを十分大きくしても再現するかを確認するが、unsupported/authorityを緩めて通すことはしません。

修正後は元の最小fixtureをunitまたはintegration testへし、同categoryの隣接boundaryも足します。loader panicならfuzz corpus、operation driftならregistry completeness、debug deadlockならcontroller lifecycle、resourceならlimit-1/limit/limit+1、patternならsuccess/failure/malformed三値を置きます。benchmark数字が変わる修正では、意味correctness testを先に通し、その後にsteps/allocation/p50/p95差を解釈します。

この調査票はsourceを読まずに埋めるchecklistではありません。各欄が`ExecutableMirProgram`、`Machine`、`InterpreterOptions`、`InterpreterOutcome`のどのfield/symbolに対応するかを確認するための索引です。空欄があれば観測API不足として改善候補になります。

### Static Traits v1追補: logical witness実行

MIR interpreterはdictionary tagをsource名やcandidate順から推測せず、frontendが確定したdictionary referenceとimplementation slotを実行します。outcomeの`reml.execution-trait-witness-audit/1` eventはspanを除くlogical slot、impl identity、requirements、型、nested witnessをhash化します。AOTと同じeventを比較することで、exit値が偶然一致して別implを使う回帰を検出します。
