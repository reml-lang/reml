# V09: 共有MIRを安全に実行する——interpreter、resource、debug stateの完全解説

> **2026-09-21 current差分:** 公開実行は `Machine::execute_execution_graph` が検証済み `ExecutionGraph` を受け取る。旧専用executor/CLIは廃止対象であり、成功・failure・cancel・cleanupのoracleは通常 `plan.run` 経路を使う。

## 1. transportの終点から実行の始点へ

V08の終点には`frontend-mir/0.2`のJSON artifactがありました。schema、producer、target contractを持ち、各functionは式ID graphを所有します。しかし、正しいheaderを持つJSONを読めたことと、安全に評価できることは同じではありません。IDが重複する、子参照が存在しない、graphが循環する、raw pointerやLLVM IRがdead branchに隠れる、standard operation IDが偽造される、といった入力はserdeだけでは排除できません。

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

本巻でいう**interpreter**は、MIR命令を読みながら値を直接計算する実行機械です。LLVM machine codeを作らず、frontend parser/typecheckerも再実装しません。crate先頭のcommentが述べる通り、共有wire contractだけに依存します。この独立性により、frontendとbackendの間にある意味を検査し、deterministic test engineとして使えます。

ただし「直接実行」は無制限な信頼を意味しません。loaderは対応外variantをfail-closedに拒否し、Machineはstep、call depth、allocation estimate、wall time、cancellationを検査します。host accessはNormal、Deterministic、Denyに分けます。debuggerはlocalを表示しますが、条件式でprogram stateを変更しません。安全性は一つのif文ではなく、load、preflight、safe point、host gate、cleanup laneの組合せから生まれます。

## 2. crateの公開面とsupport inventory

interpreter crateはlocal dependencyとして`reml_contracts`だけを持ち、serde/serde_jsonでwireを読みます。production featureやtarget cfgはありません。公開面の中心は`ExecutableMirProgram::{load_json, run, entry_arity, debug_info, run_config}`、`InterpreterOptions`、`ResourceBudget`、`MirValue`、debug controller、ID helperです。execution crateのengine adapterはV10の責務なので、本巻ではこのcrate APIの内側に留まります。

<a id="mir-interpreter-machine"></a>

`MIR_VARIANT_INVENTORY`はwire expression variantへPractical、ExperimentalUnsupported、NativeUnsupportedを付けます。これはsupport状況をmachine-readableにする試みです。scalar、block、closure、match、call等はPractical、async/effect群はExperimentalUnsupported、unsafe/inline asm/LLVM IRはNativeUnsupportedと記録されます。

ここには重要なcurrent-source上の差があります。preflightはAsync/Await、Unsafe、InlineAsm/LlvmIr、Unknownを拒否しますが、PerformCall、Handle、Resume、EffectBlockは拒否しません。evaluatorにはこれらeffect branchの実装があります。したがってinventoryのeffect四項を「loaderが必ず拒否する」と説明してはいけません。ラベルは公開inventoryの宣言であり、実際のreachable behaviorはpreflightとevaluatorを照合して決めます。この差はcharacterization testと設計判断が必要な不整合です。

```mermaid
flowchart TB
  I["MIR_VARIANT_INVENTORY"] --> S["declared support label"]
  W["wire expression"] --> F["preflight_variants"]
  F --> E["eval_expr_kind"]
  S -. "not always identical" .-> E
```

<!-- walkthrough -->
### Walkthrough 1: supportを三箇所で確認する

あるvariantが使えるか調べるとき、inventory entry、`preflight_variants`、`eval_expr_kind`の三箇所を読みます。Asyncはinventoryでexperimental、preflightで拒否、evaluatorでもerrorとなり一致します。PerformCallはinventoryでexperimental unsupportedですが、preflightを通り、evaluatorがhandler探索を行います。InlineAsmはnative unsupportedであり、load時に拒否されます。一つの表だけを正本にしません。

## 3. wire envelopeを内部programへ変える

loader専用の`MirProgramWire`はflattenした`MirEnvelopeHeader`、run config、debug、plugin bootstrap、functions、active patterns、module bindings、externsをdeserializeします。defaultを持つvectorやOptionはJSONでの欠落を構造上受け入れられます。しかし、load後の意味検査が欠落や空集合を拒否する場合があります。V08で見た「deserializeとacceptanceの分離」がconsumer側で具体化します。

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

未来schemaは`execution.mir.schema_unsupported`になります。schemaがcurrentでも、producer fieldの欠落またはnameが`reml-frontend`以外ならcontrol invalid、targetの欠落または`reml-backend-mir/0.2`以外もcontrol invalidです。schemaとtarget contractはversion軸が別であり、片方だけcurrentでも足りません。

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

`expr_references`は全wire variantからchild IDを列挙します。blockではstatement、tail、defers、defer_lifo、handlerではtargetと全entry body、nativeではoperand IDsまで含みます。実行非対応variantもgraph検査対象になります。これにより、unsupported diagnosticを出す前にdangling graphを受理してしまうのを防ぎます。

cycle detectionは`visiting`と`done`の二集合を使うdepth-first searchです。現在の再帰closureはexpression graphのback edgeでなくslot self-referenceとして実現されるため、wire graph cycleはinvalidです。意味上の再帰と構造上のcycleを区別します。

<!-- walkthrough -->
### Walkthrough 5: duplicate ID

expr vectorにID 3が二つあれば、mapへの二度目のinsertが既存値を返し、`execution.mir.control_invalid`になります。後勝ちで一方を隠しません。bodyが3でもどちらを指すか曖昧になるため、実行前の拒否が必要です。

<!-- walkthrough -->
### Walkthrough 6: dangling rootとchild

body IDがmapにない場合は`execution.mir.expr_unresolved`でfunction名とIDを示します。binaryのleft/right、callのcallee/arg等がない場合は、該当owner expressionへfunction、expr ID、spanを付けて同codeを返します。root欠落とchild欠落ではmessageが異なります。

<!-- walkthrough -->
### Walkthrough 7: cyclic graph

block ID 0のtailが自身（ID 0）を指すartifactでは、DFS中の`visiting.insert(0)`が二度目にfalseとなりcontrol invalidになります。全exprを起点にvisitするため、dead expressionのcycleも拒否します。rootから到達する部分だけを検査するvalidatorではありません。

### 4.1 active patternをfunctionへprelinkする

active pattern envelopeのexecutable bodyは、通常function vector末尾へ`__active_pattern__{name}`というprivate functionとして追加されます。return typeは`active_pattern_result`、async/unsafeはfalseとして包み、同じprelinkを通します。同時にnameから元envelope、そしてfunction index/kind/return carrierへの二つのmapを作ります。

これはV08のproducer synthesisとは別のconsumer-side adaptationです。active pattern callを通常call stackで評価しながら、partial/totalとreturn carrierをpattern matcherが参照できます。通常function name tableへ合成active nameを入れるのではなく、専用index mapを使います。

<!-- walkthrough -->
### Walkthrough 8: partial active pattern

pattern matcherがActiveを見つけると、専用mapからfunction index、Partial/Total kind、carrierを得ます。valueを単一のargumentとして渡してcallし、結果をcarrier規則でpayloadまたはmissへ変換します。未解決nameは`execution.mir.function_unresolved`になります。通常の静的pattern matcherはActiveをunsupportedとし、runtime専用branchだけがcallします。

## 5. whole-program preflightはdead codeも見る

programを構成した後、`preflight_variants`は全functionの全exprを走査します。pointer型、runtime call ID、standard API IDのnameとIDの整合性、およびasync/native/unsafe/unknown variantを検査します。entrypointやcontrol-flow reachabilityは考慮しません。dead branchにLLVM IRが一つあってもloadを拒否します。

この保守的な方針は、「実行しないから安全」という推測を排除します。将来optimizerやinputによってbranchが変わるかもしれず、unsupported valueがdebug/closure経路から参照される可能性もあります。そのため、practical subset artifact全体が対応範囲内であることをload時に保証します。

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

runtime call IDは、shared manifestに存在してもExperimental async subsetとしてvariant unsupportedになり、存在しなければoperation unresolvedになります。standard API IDはIdentifier自身またはCallのcallee identifierからnameを得て、canonical hashと登録operation名の双方を確認します。既知のnameに偽のIDを付けても拒否します。

<!-- walkthrough -->
### Walkthrough 9: forged StdApiId

callee nameを`std.time.now`、IDを1に偽造します。nameがregistered一覧にあっても`StdApiId::from_canonical_path`と一致しないため`execution.mir.operation_unresolved`になります。文字列だけを信用してhost timeへdispatchしません。

<!-- walkthrough -->
### Walkthrough 10: dead native branch

conditionがfalseのthen branchへLLVM IRを置き、elseに0 literalを置きます。通常評価ならnative branchへ入りませんが、preflightは全exprを走査し、`execution.mir.native_unsupported`でloadを止めます。unsupported fixtureとunit testがこのfail-closed性を固定します。

### 現行補足――RIECH現行版追補

MIR engineはdynamic/native FFIを実行せず、未到達分岐を含めてprelinkで`execution.mir.ffi_unsupported`へfail-closeします。AOT subprocessのcrash、timeout、非0終了、bounded outputは別のtermination/capture fieldへ正規化し、MIRへ暗黙にfallbackしません。

## 6. 値、slot、closureのmemory model

`MirValue`はUnit、Bool、signed/unsigned integer、Float、Char、String、Tuple、Record、Array、Constructor、Parser、ParserMethod、Closureを持ちます。pointer/native objectはありません。これはpreflightのraw pointer拒否と整合します。integerはi128/u128で保持し、wire type labelに応じた幅検査は演算/cast helperが行います。

`display()`はoutcome、diagnostic、debug localを人間可読な形式にします。FloatのNaNは明示的に`NaN`、recordはBTreeMap順、closureはfunction/generationを表示します。`estimated_bytes()`はallocation budget用の概算であり、実際のRust heap size、共有slot、Rc overhead、解放を正確に測るものではありません。

```mermaid
flowchart LR
  V["MirValue"] --> S["Slot = Rc<RefCell<Value>>"]
  S --> L["frame locals"]
  S --> G["globals"]
  S --> C["mutable closure captures"]
```

`Slot`は`Rc<RefCell<MirValue>>`です。Rcは同じcellを複数ownerで共有できるようにし、RefCellはruntime borrow check付きの内部可変性を与えます。mutable captureは元のlocal slotをcloneしてidentityを共有します。immutable captureは値をcloneして新しいslotに置きます。この違いが、closureからのassignmentを外側変数へ反映するかどうかを決めます。

`ClosureValue`はfunction index、body ID、parameter名、capture slot map、generationを持ちます。PartialEqはcapture内容を比較せずfunction/body/params/generationを見ます。同じlambdaを二回評価すればgenerationが違い、別closureとして区別されます。

<!-- walkthrough -->
### Walkthrough 11: immutable capture

outer `x=1`をimmutable captureするlambdaを作ります。capture時にslotの値をcloneして新cellへ入れるため、後でouter xが変わってもclosure側はsnapshotを読みます。型だけでなくcapture.mutable booleanがmemory behaviorを決めます。

<!-- walkthrough -->
### Walkthrough 12: mutable capture

mutableなxをcaptureする`inc` closureを二回呼びます。environmentにはouterと同じRc slotが入り、assignmentによって値が1→2→3と更新され、最後にouterのxを読むと3になります。unit testはこのslot identityを具体的なMIRで保証します。

### 6.1 recursive parser value

`ParserValue::Recursive`も`Rc<RefCell<Option<Box<ParserValue>>>>`で自己参照可能なhandleを作ります。Located、Value、primitive parser、Or/Then/Map/AndThen、token/keyword/comment等を値として合成します。これはfrontend parser crateそのものではなく、MIR standard library operationを評価する小さなparser runtimeです。

## 7. Machineが所有する実行state

`Machine`はimmutableなprogram参照、owned options、frame stack、global slots、resource usage、開始時刻、trace、breakpoint snapshots、stdout/stderr、closure generation、cleanup flag、active effect handler stack、次のhandler IDを持ちます。一回の`run`ごとに新しいMachineを作るため、globals、usage、deterministic random stateの変更はrun間で共有されません。一方、programのprelink結果は再利用できます。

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

`Frame`はfunction index、local slot map、current expr IDを持ちます。call時にpushし、return/error後にpopします。diagnostic stackは残っているframeから作るため、どの地点でattachするかが重要です。`run`の最上位では、errorへstackをattachしてoutcomeへ入れます。

`Flow`はContinue、Return、Propagate、EffectAbort、Resume、Panicを表す内部control algebraです。通常のRust errorである`MirDiagnostic`にもprivate `control` fieldがあり、closure/function boundaryを越える際の特殊なtransferを運ぶことがあります。公開serializationではcontrolをskipするため、内部制御tokenを利用者diagnosticへ漏らしません。

<!-- walkthrough -->
### Walkthrough 13: runのoutcome

module bindingの初期化後にentryをlookupしてcallします。成功値がInt/UIntでi32の範囲に収まればその値がexit statusになり、Unitなら0、その他も0になります。失敗時はvalue/exitなし、diagnosticありとなります。stdout/stderr、usage、trace、breakpointsは成功/失敗のどちらでも返るため、途中の観測を失いません。

### 現行補足――RACPEH現行版追補: 非同期値・生存期間・観測event

<!-- book-anchor:racpeh-v09-async-state-lifecycle -->

MIR interpreterはFutureを未実行計算、Taskをtask tableのhandle、TaskScopeをchild registryとして保持します。`Future.map`はdrive時一回、`join_task`はhandle一回、二重joinはInvalidTaskStateです。scope operationはscope ID、task ID、phase、reason、pending countをeventへ付け、cancel/join後のpending zeroを公開test reportから確認できます。

streamはsource、bounded buffer、demand、drop数、high-water、completion、closed stateを持ちます。`request`はitems/dropped/pending/completed/max_bufferedを返します。channelはcapacity、FIFO、open-empty、closed-emptyを区別します。actorはinit/handlerを保持し、tell/ask/ask_withごとにhandler Futureを一度だけdriveします。これらは値0や黙示成功へ潰しません。

## 8. module bindingをentryより先に評価する

`initialize_module_bindings`はartifactのbinding vector順に合成functionを名前でlookupし、引数なしでcallして戻り値をglobal slotへ入れます。V08でproducerが作った`__reml_module_binding__*`をconsumerが実際に評価する地点です。producerの`__reml_module_init` functionを直接entryとして呼ぶのではなく、binding metadataをloopする経路です。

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

binding functionが未解決ならentryを実行せずfunction unresolvedを返します。途中のbindingが失敗したとき、先行するglobalはMachine内に残りますが、runは失敗outcomeへ進みMachineは破棄されます。transactional rollback APIはありませんが、run単位のstate isolationにより次のrunへ部分初期化が漏れません。

<!-- walkthrough -->
### Walkthrough 14: binding二件

binding `a` functionが1、`b` functionがa+1を返すなら、aをglobalへ入れた後にbをcallする必要があります。lookupはcurrent frame localを先に見るかglobalsを後に見る規則を確認します。vector順がdependencyを支えます。binding metadata順をsortすると意味が変わり得ます。

## 9. call frameとarity

`call_function`はまず現在のframe数がmax call depth以上かを検査し、次にparameter数とargument数がexactに一致することを要求します。varargs fieldがwireにあっても、この関数はparams lengthだけを比較します。したがって、varargsの実行supportはcurrent codeでは保証できません。一方、dictionary hidden argumentはV08のloweringでcallee parameterとcaller argumentの双方へ同じ順序で具体化され、E010〜E012の第一級境界を含む回帰でarity一致を固定します。

parameterとargumentをzipして新しいslotへ入れ、frameをpushし、peak depthを更新してCall traceをemitします。body評価後にReturn traceをemitし、frameをpopします。Flow Continue/Return/Propagateは値へ収束しますが、EffectAbort/Resumeはprivate controlを持つdiagnosticへ包み、上位handler境界へ運びます。Panicはそのままerrorになります。

<!-- walkthrough -->
### Walkthrough 15: arity mismatch

1つのparameterを持つfunctionへ引数なし、または2件の引数でcallすると`execution.mir.control_invalid`になり、messageへexpected/gotを出します。typecheck済みartifactでもhidden parameterや手編集で不整合があり得るため、consumerが再検査します。余分なargumentを捨てません。

<!-- walkthrough -->
### Walkthrough 16: call depth 0

entry call前でframes lengthが0、limitが0のため`>=`が成立し、bodyの式を一つも評価せずbudget exhausted `call_depth`になります。max_stepsとは別のdimensionですが、stable codeは同じで、messageによって区別されます。

### 現行補足――Cycle 3追補: wireに存在する機能とengineが実行できる機能を分ける

`MirFunctionEnvelope`には`varargs`があります。しかし`Machine::call_function`のframeは固定長`params`と引数を一対一で束縛し、余剰引数の型、配置、参照方法を持ちません。旧loaderはこのflagを無視してloadを成功させていたため、wire上の機能がengine到達性を偽っていたことになります。

現行の`ExecutableMirProgram::load_json`はprelink前に`varargs=true`を検出し、`execution.mir.variadic_unsupported`を返します。これはvariadicを実装したという意味ではなく、未実装の検出を通常のarity mismatchへ遅延させないための修正です。fixed arityの17件のunit testとunsupported fixtureを同時に通すことで、拒否範囲を必要以上に広げていないことを確認します。

## 10. eval_exprは各nodeの安全な外枠である

`eval_expr`はsafe point、ID lookup、current frame更新、breakpoint判定、Enter trace、kind評価、private control unpack、Leave traceを順に行います。各variant branchでbudget/debug処理を個別に実装し忘れないようにするための共通wrapperです。childを評価する際も再びこのwrapperへ入り、stepを数えます。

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

`value()`は`eval_expr`を呼び、Continue/Return/Propagate等から値を取り出すときにcontrol semanticsを保ちます。expression vectorを先頭からすべて評価するのではありません。rootから必要なchild IDを再帰評価するため、V08のpostorderはlookup効率やvalidationには役立ちますが、実行順そのものではありません。

<!-- walkthrough -->
### Walkthrough 17: `20 + 22`

body block→tail binary→left literal→right literalの順にrecursive evalされます。vectorがliteral, literal, binary, blockのpostorderでも、Machineはbody ID 3から辿ります。各nodeでstepが増え、literalや結果のallocation estimateが加算され、最終value表示は42、exit statusは42になります。

## 11. scalar、control、accessを評価する

literalはJSON valueを`MirValue`へparseし、`allocate`を通します。identifierはlocal/global slot、function/std operation callable、constructorの順に解決します。callable functionは`@callable:name`というString sentinelで表される経路があり、call branchがこれを再解決します。未知のidentifierはfunction unresolvedになります。

binaryは`&&`のfalseと`||`のtrueをshort circuitし、rightを評価しません。他のoperatorは両方の値を得てtype label付き`binary` helperへ渡します。integer演算はcheckedで、overflowをprogram panicにします。if/while conditionはBoolを要求し、それ以外であればtype contract missingになります。

castはtarget幅とsignednessを検査し、0-bit integerを拒否し、128-bit境界を安全に扱います。formatはtemplateとargsを評価し、許可spec、placeholder数、型を検査します。field/tuple/indexは欠落・範囲外をprogram panic、target型の不一致をtype contract missingに分けます。String indexはbyteではなく`.chars().nth(index)`を使うため、Unicode scalar単位です。

<!-- walkthrough -->
### Walkthrough 18: short circuitとbudget

`false && expensive()`ではleft literalとbinary wrapperは評価されますが、right callへは入りません。step usage、host operation、traceにもrightは現れません。preflightはright subtreeをload時に検査するため、rightにunsupported nativeがあればshort circuitでもloadを拒否します。validation reachabilityとruntime evaluationを分けて扱います。

<!-- walkthrough -->
### Walkthrough 19: array/string index failure

indexをInt/UIntからusizeへ変換し、Arrayはelement、StringはUnicode charを返します。negative、巨大値、非integerはtype contract missingまたはconversion失敗となり、範囲外はprogram panicになります。同じ「index error」でも、artifact type contract違反とprogram data failureを分けます。

## 12. block、binding、assignment、defer

blockはstatementをsource順に評価します。Letはinitializer valueを得てpattern matchし、bindingsをcurrent frameへ入れます。typed Let/Varの違いはwire statementのmutable fieldにあるが、slot自体はどちらもRefCellです。assignmentの許可はtarget lookup/validationで決まり、immutable binding enforcementがどこまであるかをsourceで確認する必要があります。

Defer statementはIDをruntime `deferred` vectorへ登録します。block wireには`defers`と`defer_lifo`もあります。cleanup orderは、defer_lifoが非空ならそれを、次にdefersが非空ならそのreverseを、どちらもなければruntime登録列のreverseを使います。producer-provided orderを優先する三段fallbackです。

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

cleanupはnormal tail、Return/Propagate/EffectAbort/Resume/Panic、Rust errorのいずれの場合でも試みます。cleanup中にPanic flowが出ればerrorとして返します。cleanup_mode flagはsafe pointの通常budget/cancel checkを抑制し、すでに登録されたcleanupを完遂できるようにします。無制限のcleanupを許すtrade-offもあるため、cleanup body自体が無限loopになる場合は別問題です。

<!-- walkthrough -->
### Walkthrough 20: cancel後cleanup

mutable xを作り、deferでxを増やし、低いmax_stepsでtail前にbudget超過させます。block error pathはrun_cleanupへ入り、Cleanup traceをemitします。cleanup_mode中はsafe pointがbudgetを再度拒否しないため、defer bodyを評価できます。outcome自体はbudget errorのままですが、cleanup実行の証拠がtraceに残ります。

## 13. return、panic、propagate

Returnは任意のvalueまたはUnitを`Flow::Return`にします。Panicはargument displayまたは`panic`をmessageにし、function/expr/span付きの`execution.program.panic`を作ってPanic traceをemitします。Rust panicを使わず、language-level flowとしてoutcomeへ収束させます。

PropagateはoperandがOk/Someなら第一payloadまたはUnitをContinueし、Err/Noneならconstructor全体をFlow::Propagateにします。名前の末尾で判定するためqualified constructorにも対応しますが、同じ末尾を持つuser constructorをどう扱うかは高リスク境界です。Result/Optionの型IDを構造的に検証するわけではありません。

<!-- walkthrough -->
### Walkthrough 21: nested letのErr

let initializerに`propagate Err(7)`を置きます。value helperはPropagate flowを通常値にせずblockを短絡し、function boundaryでPropagate valueを成功戻り値として収束させます。後続のliteral 42は評価されず、outcome valueは`Err(7)`になります。languageの`?`相当をRust errorと混同しません。

## 14. closureとrecursion

Lambdaはcapture一覧をlookupし、mutableなら同じslot、immutableならclone slotをenvironmentへ入れます。generationを増やし、現在のfunction indexとbody IDを持つClosureをallocateします。call時はparameter countを検査し、capture mapへargument slotを追加した新しいframeでbodyを評価します。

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

matchはtargetを一度評価し、armをsource順に試します。pattern成功時、現在のlocalsをclone保存し、bindingsとaliasを入れてguardを評価します。guardがtrueならbodyへ進みます。falseならlocalsを保存状態へ戻し、次のarmへ進みます。全armが不一致の場合はlanguage panic `non-exhaustive match`になります。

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

tagged patternはwildcard、var、literal、tuple、record、constructor、binding、or、slice、range、regexを評価します。record fieldは存在するものだけを照合し、rest metadataを直接使いません。constructor nameはqualified末尾同士を比較します。sliceはhead/tailと中央のrest bindingを作ります。range比較はInt/Char、regexはregex engineではなくStringの`contains(pattern)`です。

<!-- walkthrough -->
### Walkthrough 23: guard rollback

第一armのpatternがxをbindするもののguardがfalseとなり、第二armが別のpatternを使うcaseを考えます。guardがfalseになった後にframe locals全体をsaved cloneへ戻すため、第一armのxは第二armへ漏れません。guard評価自身がmutable outer slotを変更した場合、locals mapの復元だけでslot内容までrollbackするかは別であり、side effect semanticsを確認します。

<!-- walkthrough -->
### Walkthrough 24: slice rest

Array `[1,2,3,4]`に対してhead `[a]`、tail `[d]`、rest `middle`をmatchすると、a=1、d=4、middle=`[2,3]`をbindします。長さがhead+tail未満ならfailure、等しければ空のmiddleになります。pattern vectorとvalue vectorのlengthはsequence helperがexactに検査します。

### 現行補足――RPB4I追補: trait dictionaryの実行oracle {#rpb4i-v09-trait-dictionary-oracle}

MIR interpreterのtrait回帰は「programが終了した」だけを見ません。V04-E005はqualified methodへ到達したときだけ42を返し、generic multi-impl fixtureは異なるtarget用dictionaryを同じcalleeへ渡した結果として42を返します。辞書tag、match arm、callee parameterのどこかがずれればoracleが変わる構造にします。

missing、ambiguous、unknown tagは任意の実装へ進めません。通常のsourceはfrontendの`typeclass.*`診断で止まり、破損したMIRや旧MIRの未知tagはvalidation failureへ落とします。interpreterが最後のarmを便利なdefaultとして実行すると、型検査の不確実性がruntimeの正常値へ化けます。positive oracleと「どのimplも呼ばれない」negative oracleを対にします。

## 16. effect handlerは動的stackを使う

PerformCallはargumentを評価し、effect qualified nameを`::`または`.`でeffect名とoperation名へ分けます。続いてactive handler stackを内側から逆向きに探し、effect名の末尾とoperation entry名が一致する最初のhandlerを選びます。一致するものがなければ`execution.mir.effect_unhandled`になります。

Handleはunique handler IDを発行してstackへpushし、targetを評価した後にpopします。targetが同じhandler IDのEffectAbortなら、そのvalueをhandleの結果にします。通常のvalueでreturn entryがあれば、専用frameで処理します。operation bodyの最後のparameter名が`resume`ならcontinuation markerを渡し、Resume flowならperform siteのContinue valueへ戻します。operation bodyが通常returnすれば、EffectAbortでhandler target全体を抜けます。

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

inventoryはeffect群をExperimentalUnsupportedと記す一方、この実装経路は存在しpreflightを通ります。専用のunit testが現在の16件に見当たらないなら、実装が存在することをもってproduction guaranteeと過大評価しません。characterization testでresume/abort/nested handler/unhandledを固定すべきです。

<!-- walkthrough -->
### Walkthrough 25: resumeとabort

operation bodyが`resume 42`ならFlow::Resumeがperform側でContinue(42)に変わり、targetの残りを続けます。operation bodyが7を通常returnするならEffectAbort(handler_id,7)となり、対応するHandleがtarget全体を7で終えます。handler IDが異なるabortは外側へ伝播します。

### 現行補足――RFESH追補: early returnとhandler oracleを状態遷移で読む {#rfesh-v09-handler}

MIRのpropagateはsuccess payloadを次のexpressionへ渡し、None/Errなら現在のframeのreturn pathへ短絡します。invalid flavorは実行時にResult扱いへ落としません。handlerではperformが最内のmatching handlerを選び、single-shot `resume(v)`がperform siteへ値を返します。resumeしないoperation clauseはhandler側の結果を作り、元のcontinuationを再開しません。

`handler_resume_nested.reml`のMIR oracleは49 step、peak depth 4、exit 0です。State側は42をresumeし、Except側は`Err("boom")`でabortします。program exitだけでなく両branchの比較もmainが行うため、意味に依存するoracleになります。索引はMIR validation、propagate execution branch、handler stack、continuation consumed flag、unhandled/invalid-resume outcomeです。

## 17. standard operationはIDとnameを二重検査する

callのcalleeにstd/runtime IDがあれば`call_operation`へ進みます。std APIではcallee identifier nameとIDからcanonical nameを得ます。`println`だけは`std.io.println`aliasへ正規化します。runtime call IDはpreflightで拒否済みです。operation nameがregistered一覧にあってもIDが一致しなければ実行しません。

registered operationはformat/parser/math/collections/time/io/environment/random/test tooling等を含みます。これを「標準ライブラリ全体」と呼んではいけません。interpreterがpractical subsetとして手書きでdispatchする一覧です。新しいsurface APIがfrontendで解決されても、このregistryとbranchがなければoperation unresolvedになります。

<!-- walkthrough -->
### Walkthrough 26: `std.math.round_to`

identifierとcallの双方にcanonical StdApiIdを付け、Float 12.345とprecision 2を渡します。preflightがname/IDを検証し、call branchがnumeric helperへdispatchします。argumentの型やarityの不一致はtype contract missingへ、数値処理のfailureはprogram panicへ分けます。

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

選定した`std.path`、flags、config、`std.io.with_reader`、`with_writer`、`copy`も公開MIR dispatchへ加わっています。reader/writerは世代付きscoped handleであり、callback終了時に成功・失敗を問わず失効します。失効後の利用は型契約エラーであり、filesystem capability不足とは別の失敗です。Normal hostの環境値はCLIで明示したmapを優先し、ambient process環境へ暗黙にfallbackしません。

<!-- racpeh-current-edition-20260825 -->

### 現行補足――RDEPETH追補: Plugin invokeとConductorを公開MIRで実行する {#rdepeth-v09-extension-interpreter}

interpreterは検証済みWASM pluginのload、entrypoint allowlist、payload、fuel/memory、trap、unloadを公開`Plugin.invoke`から実行します。Conductorは型付きbounded one-value channelと既存`Machine` budget/cancel stateを使い、決定的DAG順でnodeを進めます。cycle、型、capacity、入力、取消し、資源失敗でも開始済みresourceを逆順にcleanupし、そのtraceをoracleにします。

## 18. host modeは再現性とauthorityを分ける

HostModeはNormal、Deterministic、Denyです。Deterministicは固定unix/monotonic time、xorshift風random state、virtual file map、environment mapをowned stateとして持ちます。Normalは実system time/file/environment/random相当へ接続し得ますが、Const profileではtimeを拒否します。Denyはhost accessを拒否します。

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

traceにはHostOperation kindとoperation detailを出しますが、environment value等のsecret payloadを入れません。deterministic testは2回のrunのvalue/trace一致と、serialized traceにsecret valueがないことをassertします。再現可能性とredactionを同時に保証します。

<!-- walkthrough -->
### Walkthrough 27: deterministic environment

capability `environment`とvirtual map `SECRET_TOKEN -> redacted-value`を与え、`std.system.environment.get`を2回別々にrunします。両方のvalueは`Some(redacted-value)`で、traceも等しいです。しかしtrace JSONはvalue文字列を含みません。host stateはoptions cloneごとに初期化されます。

<!-- walkthrough -->
### Walkthrough 28: Deny mode

Default optionsはHostMode::Denyかつcapabilityが空です。時刻、environment、file、random operationは成功しません。純粋なscalar programは動きます。安全なdefaultとは、host accessを暗黙に許可せず、callerがprofile/capability/modeを明示することです。

### 現行補足――RNDPECH追補: portable valueとhost resourceを分ける

MIR interpreterはURLをrecord、JSONをtagged value、SchemaとMigrationPlanを構造値として扱います。URLはscheme/ASCII hostの正準化とpercent tripletを検証し、JSONは有限number、escape、決定的object key順を守ります。Schema callbackはUnit返却を要求し、schema名不一致を`migration.schema.name_mismatch`にします。

host socket handleはこのsliceへ導入しません。HTTP/TCP/UDP operationはcanonical IDを保持したunsupportedでfail-closeし、native runtimeのresource stateをMIRの架空handleで代用しません。

## 19. resource budgetは四次元とcancelを持つ

`ResourceBudget`の既定値はsteps 1,000,000、call depth 256、allocation estimate 256MiB、wall time 30秒です。`ResourceUsage`はsteps、peak call depth、cumulative allocation bytesを返します。wall elapsedはoutcome fieldにはありません。cancelは共有`Arc<AtomicBool>`で外部から設定できます。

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

safe pointはcleanup modeでなければstepを増やし、max steps、cancel、wall timeを検査します。allocationはvalueのestimated bytesを累積して上限と比較します。値がscopeを抜けても減らないため、これはlifetime peak heapではなくrun中の割当量に近いです。usage field名の`allocation_bytes`をlive memoryと誤解しません。

全budget超過とcancelはcode `execution.mir.budget_exhausted`へ収束します。messageは`resource budget exhausted: steps/call_depth/allocation/wall_time`または`execution cancelled`で区別します。automationはcodeだけでなくstructured dimension fieldがない点を考慮します。

<!-- walkthrough -->
### Walkthrough 29: max_steps=0

entry call frameをpushした後、最初のbody `eval_expr`のsafe pointでstepが1になってlimit 0を超え、budget errorになります。breakpointやliteral評価へは進みません。call depth 0はさらに前のcall_functionで止まるため、同じprogramでも最初の観測点が異なります。

<!-- walkthrough -->
### Walkthrough 30: allocation 0

literalをparseしてallocateしようとすると、estimated bytesが加算され、上限0を超えてerrorになります。Unitのestimateは0なので、Unitだけなら境界動作が異なる可能性があります。budget testはInt literalなど、正のestimateを持つ値を使います。

### 現行補足――Cycle 4追補: 小さなVMにも停止予算を持たせる {#cycle4-v09-vm-budget}

runtime DSLの`VmCore`は本巻の主interpreterより小さいものの、bytecode、frame、instruction pointer、callbackを持つ以上、同じ停止性の問いがあります。旧`run`は`state.finished`になるまでloopし、exec callbackがinstruction pointerを戻し続ければ終了条件を持ちませんでした。

現行`VmRunOptions`は既定1,000,000 stepと共有cancel flagを持ちます。loop先頭でcancelを確認し、実行済みstepが上限へ達したら`ResourceExhausted`を返します。cancelは`Cancelled`であり、通常のruntime failureやcallback panicと区別されます。上限値はwall clockではないためmachine速度に依存せず、同じbytecodeとcallbackなら同じ地点で停止します。

trace callbackもraw trait-object pointerから安全な`&mut dyn FnMut`の再借用へ変わりました。run loopは各stepでtraceを一時的に借り、step終了時に返します。panic isolation、`vm.trace` identity、`abort-operation` policyは維持されます。安全な借用にしたことと、panicを握り潰さないことは両立します。

resource testはcallbackがframeのinstruction pointerを0へ戻すfixtureを使い、3 stepで有限に失敗します。cancel済みflagが立っている場合は最初の命令の前に停止します。debuggerやtraceを有効にしたときだけbudget消費が変わる設計にはしていないので、観測機能を足してもprogram stepの主oracleを維持できます。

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

conditional breakpointはcurrent frame localの`display()`がequals文字列と一致するかを見るread-only条件です。一般的なReml式を評価しないので副作用やresource消費を追加しません。local snapshotはtuple/array/record/constructorを再帰的にchildrenへ展開しますが、closure/parserはdisplayだけです。

<!-- walkthrough -->
### Walkthrough 31: controller stop/resume

worker threadでprogramをrunし、ID 0 breakpointとcontrollerを渡します。Machineはevent channelへsnapshotを送り、Condvarでresume actionを待ちます。20ms以内にcompletionが来ないことをtestします。Continue後にはvalue 7が返ります。channel/lock poisonやreceiver dropはTerminateへfail-closedします。

<!-- walkthrough -->
### Walkthrough 32: source breakpoint

debug source tableでfile ID 1を`src/main.reml`、expr 0をline 2 column 1へ対応させます。path/line breakpointが一致するとsnapshot.sourceへ同座標が入ります。wire spanだけでlineを再計算せず、V08のdebug payloadをconsumerが索引します。

## 21. diagnosticとstackをoutcomeへ畳む

`MirDiagnostic`はcode、message、optional function/expr/span、stackを持ちます。`at_expr`はcurrent functionとwire exprから位置を付けます。Machine最上位のrunがfailure時に`attach_stack`を呼び出し、各frameのfunction/current expr/spanを`MirStackFrame`へ変換します。control transfer private fieldはserde skipです。

診断codeは大きくcontrol/schema/function/expr/type/operation/variant/native/pointer/ffi/capability/budget/program panicなどに分かれます。messageだけをtest contractにすると文言改善が破壊的変更になりますが、budget dimensionは現在messageにしかありません。将来的にstructured dimensionを追加する変更案があります。

<!-- walkthrough -->
### Walkthrough 33: nested panic stack

main→f→gのcallでgがpanicすると、gのexprにfunction/ID/spanが付き、runのtop-levelで残存frameからstackを添えます。call_functionについては、frameをpopするタイミングがerror propagationより前か後かを精査し、実際にどのframeが残るかtestで固定する必要があります。本文はsource inspection以上のframe完全性を過大保証しません。

## 22. unsupported fixtureは実file境界を固定する

<a id="interpreter-unsupported-fixtures"></a>

integration testはrepositoryの4つのJSON fixtureを`include_bytes!`し、dead native→native unsupported、extern→ffi unsupported、pointer→pointer unsupported、async→variant unsupportedをassertします。手作りのRust値ではなく実際のartifact fileをloaderへ渡すため、serde tagとgateを同時に確認します。

<!-- walkthrough -->
### Walkthrough 34: four fixtures

各fixtureは成功を期待しません。error codeが期待通りで、process panicやunsupported式の実行へ進まないことが成功です。dead native fixtureはreachability非依存、externはmodule-level gate、pointerはtype label preflight、asyncはkind preflightという異なる拒否laneを代表します。

## 23. mutation fuzzはpanic-free境界を測る

<a id="interpreter-loader-fuzz"></a>

`reml_mir_fuzz`はcurrent headerと空のfunctionsを持つseed bytesを用意し、xorshift stateから各iterationで1〜8 byteを反転します。loader call全体を`catch_unwind`で包み、Rust panicならassertでiterationを報告します。通常の`Err(MirDiagnostic)`は成功扱いです。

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

argument 100で100入力を作り、すべてpanicなしなら`reml.execution.mir-fuzz/1`、iterations 100、panics 0をstdoutへ出力します。この証拠はmutation範囲のpanic-freeを保証しますが、全JSON、長時間fuzz、sanitizer、resource exhaustionを保証しません。

### 現行補足――Cycle 5追補: malformed MIR harnessを結果分類器として読む {#cycle5-v09-mir-fuzz-oracle}

loaderのfuzz testで`catch_unwind`が`Ok`だったという事実だけを数えると、すべての入力を即座に同じerrorへ落とす退行も成功します。反対に、正しい基準入力までrejectされていてもpanic 0にはなります。fuzz oracleには少なくとも「受理されるべき構造が残る」「壊れた構造は通常のerrorになる」「panicは一件もない」の三分類が必要です。

現行`reml_mir_fuzz`は有効なliteral main programを基準corpusにし、反復番号で8種類を決定的に巡回します。unchangedはacceptance control、unsupported schemaとinvalid functions shapeはsemantic/shape rejection controlです。truncate、replace、delete、insert、XOR burstはJSON token、UTF-8、field名、値の境界を崩します。mutation内の位置選択には明示seedを使います。

```text
reml_mir_fuzz 64 0x2a
=> accepted=10 rejected=54 panics=0
```

出力schema `reml.execution.mir-fuzz/2`はiterations、16進seed、mutation種数、三分類件数を持ちます。件数の和がiterationsと一致することも検査します。panic時はiteration、seed、mutation名をstderrへ残すため、同じCLIで再現できます。このharnessはcoverage-guided fuzzerの代替ではありませんが、通常CIで常設できるdeterministic regression oracleとして、外部fuzzerが見つけたseedの保存先にもなります。

## 24. benchmarkは性能目標でなく基準観測である

<a id="interpreter-benchmark-harness"></a>

benchmark binaryはscalar chain、recursive call、closure capture、pattern heavy、string/array allocation、std operation dispatch、deterministic I/O、trace off/onの9 scenarioを作ります。各scenarioを30回runし、nanosecondsをsortしてp50/p95、最後のusage steps/allocation、trace flagをJSONへ出力します。

```mermaid
flowchart TB
  S["9 fixed MIR scenarios"] --> L["load once per scenario"]
  L --> R["run 30 samples"]
  R --> P["p50 / p95"]
  R --> U["steps / allocation"]
  P --> J["benchmark JSON/1"]
  U --> J
```

wall clock nsはmachine負荷で変わります。codeにpass/fail閾値はなく、CI performance guaranteeではありません。steps/allocationは同じartifact/optionsであれば、よりdeterministicな回帰signalになります。trace on/offを同規模のscalar programで比較し、debug overheadを観測できます。

<!-- walkthrough -->
### Walkthrough 36: 9 scenario output

各resultはscenario、samples 30、p50_ns、p95_ns、steps、allocation_bytes、traceを持ち、envelope schemaは`reml.execution.mir-benchmark/1`です。数字の大小だけでpassとせず、scenario集合とoutput schemaが再現されることをまず確認します。

### 現行補足――RPDEH現行版追補

`reml measure`は`OutcomeV2`を有界に反復し、warm-upを集計から除外してmin/median/p95/p99を作ります。`aggregate_measurement`はsource、request、profile、engine、host、input identityの混在とcorrectness oracle不一致をfailにします。MIR resource usageはsampleの観測材料ですが、このrunnerは汎用負荷試験や一般性能保証ではありません。

## 25. testを保証範囲で読む

library unit 16件はscalar、dangling/native、budget/breakpoint、debug controller、conditional/source breakpoint、cast、format、checked integer、deterministic host/redaction、forged ID、pointer、mutable/recursive closure、propagate、cycle/dead native、cancel cleanupを扱います。unsupported integration 1件を合わせて17件です。

effect handler、active pattern、module binding、parser runtime、全standard operation、trace上限、step over/out、pause/terminate、duplicate function/ID等を各専用testが網羅するとは限りません。source branchの存在をtest済み保証へ上乗せしません。特にinventory/effect差は追加test候補です。

<!-- walkthrough -->
### Walkthrough 37: budget複合test

一つのtestがsteps、breakpoint、debug baseline equivalence、call depth、allocation、wall time、cancelを順にassertします。pass数1を七機能の独立したtest数とは数えません。一方、各assertionは具体的なmessage/codeを固定します。Evidence reviewではtest case数とassertion coverageを分けます。

## 26. V10へ渡すもの

V09の終点には、load済み`ExecutableMirProgram`へentry/args/optionsを渡し、finite resourceとdebug policyのもとで`InterpreterOutcome`を得るAPIがあります。しかし誰がengineとしてMIR interpreterを選ぶか、run configをentry/optionsへどう投影するか、cacheやartifactをどう管理するか、失敗時に別engineへfallbackするかはV10のexecution orchestrationです。

本巻はfallbackを推測しません。interpreterがnative/async/externを拒否した事実を、execution crateがLLVMへ自動routeする保証へ変えません。V10にはstable diagnostic code、entry arity、run config accessor、profile、usage、trace/outcomeというconsumer-facingな材料を渡します。

# 詳説編——実行stateをbranch単位で読む

## A. loaderをuntrusted-input boundaryとして読む

loaderはfrontendが生成したartifactだけを読むように見えますが、JSON fileはcache、tool、editor、network、手編集を経由できます。したがってconsumerはproducerを信頼せず、Rust panic、無限再帰、out-of-range index、host escapeへ進む前に検証します。本節では`load_json`の各gateを、攻撃入力と正当な互換性の両面から読みます。

### A.1 decode errorの情報量

serde errorをmessageへ埋めるとline/columnやexpected typeを利用者へ示せます。一方で、入力そのものは大量にechoしないため、secret leakageやlog amplificationを抑えられます。error codeはcontrol invalidで、schema unsupportedとは分けます。loader callerはcodeから「同じcompilerで再生成すべきversion mismatch」か「file破損」かを判断します。

JSON nesting depth、巨大string/vector、duplicate keyはserde decode時のresource problemになり得ます。current mutation harnessはseedと同じlengthのbyte反転なので巨大payloadを探索しません。production loaderへsize/depth上限を追加する場合、decode前のbyte length、serde recursion limit、prelink node countを別のdimensionで設けます。ResourceBudgetはrun後のMachine用であり、load memoryを制限しません。

### A.2 header compatibilityの順番

wire structへ全bodyをdeserializeした後にheader compatibilityを呼ぶため、未来schemaの未知shapeはserde段階で先に失敗し得ます。shared enumが`serde(other)`やunknown field toleranceを持つ範囲ではclassifierへ到達します。巨大future artifactをbody decode前に拒否するtwo-stage header parserはcurrent codeには見えません。

この順番を変えるなら、headerだけを安全に抽出する小型struct、duplicate schema key、streaming parserを検討します。header parse成功後にfull decodeし、二回のheader値が同一であることを保証します。単純にJSON objectを二度parseしてfirst/last key規則が違うとbypassになります。

### A.3 producer検査

producer versionが存在してもnameだけをexact検査し、version rangeはここでは判定しません。schemaが意味互換性の主軸です。偽造producer nameを防ぐcryptographic signatureではありません。`reml-frontend`と書けば誰でも通せるため、provenance/署名が必要なら別のartifact security layerが必要です。

producer field欠落とforeign nameはどちらもcontrol invalidですが、messageが違います。telemetryで分類したいならstructured reasonを追加します。name caseやwhitespaceをnormalizeせずexactに比べるmachine contractが望ましいです。

### A.4 target contract

target name/versionは`reml-backend-mir/0.2`とのexact一致です。MIR interpreterというconsumerもbackend contractを共有します。CPU target triple、endianness、pointer widthはここに含まれず、raw pointerを全面拒否することでtarget memory modelの不足を補います。

将来`reml-interpreter-mir`という別のtarget dialectを作る場合、frontend producerとcontracts定数、execution routingを更新します。target mismatchを「似ているから」と受理してvariant単位でfallbackすると、silent semantic differenceになります。

### A.5 extern/plugin gate

externとplugin bootstrapはmodule-level vectorが非空なら即拒否します。function bodyが参照しないitemも同じです。extern JSONをtyped structへdecodeせず`JsonValue`で受けているため、内容検査よりpresence gateが先です。unsupported機能の複雑なshapeにconsumerを依存させない利点があります。

plugin bootstrapを無視してpure entryだけ実行するoptionはcurrent codeにはありません。実装するならplugin call referenceの静的探索、side effectful module init、capability、version/signatureを検査する必要があります。deadness証明なしのskipはしません。

### A.6 function uniqueness

function nameをHashMapへ入れ、duplicateなら二つ目を拒否します。HashMap iteration順は使わず、functions vectorはwire順を保ちます。call lookupはname→index、debug/trace表示はwire nameです。empty nameを明示拒否するbranchがなければ、shared schemaやproducer invariantへ依存します。untrusted artifact validatorとしては空/予約prefixも検討します。

functionsが空の場合はfunction unresolvedになります。active pattern executableが後からfunctions vectorへ追加されても、empty checkが通常functions loopの直後にあるかactive追加後にあるか、source順を確認します。current sourceでは通常functionsが空ならactive patternだけのartifactも拒否します。entry callableが必要というpolicyです。

### A.7 active pattern name collision

active pattern mapsへのinsertがduplicateを明示検査するかを見ます。単純insertなら後勝ちになり、先に追加したexecutable functionはvectorへ残りますが、index mapは後者を指す可能性があります。通常function nameとの衝突は合成prefixで避けますが、userがreserved nameを定義できるなら別問題です。

duplicate active pattern、active return carrier mismatch、parameter arityはcharacterization test候補です。shared producerが正しい前提でもfile boundaryではdefensive validationが望ましいです。

### A.8 preflightの順番とdiagnostic priority

一つのexprにpointer typeとLLVM IR kindが同時にあると、pointer gateが先に返ります。runtime call IDとnative kindならruntime operation gateが先です。standard ID mismatchとunsupported kindもID検査が先になります。利用者が一つを直すと次のerrorが現れます。

全error収集ではなくfirst-error方式にすることで、resourceを抑え、実行を確実に止めます。editor向けに複数diagnosticが必要なら上限付きcollectorを別APIにし、programを返しません。error orderをfunction/expr vector順でdeterministicに保ちます。

## B. graph validationをvariant別に読む

`expr_references`はprelink validatorの正しさを支えます。新wire variantを追加してevaluatorだけ更新し、この関数でchildを返し忘れるとdangling referenceがloadを通り実行時に初めて失敗します。逆に値ではないinteger fieldをIDとして列挙すると正当artifactを拒否します。variant definitionと一対一でreviewします。

### B.1 leafとunary

Identifier、Literal、Unknownはchildなしです。AsCast、Propagate、Resume、Await、FieldAccess、TupleAccessはchildを一つ持ちます。EffectBlock/Async/Unsafeはbodyを参照します。PanicとReturnはoptional IDなのでNoneなら空vector、Someなら一件です。

Unknownをleafとして扱ってもpreflightがvariant unsupportedで拒否します。child情報を持たないunknown tagを安全に探索できないため、exact schema gateと拒否が必要です。

### B.2 block

blockはstatement内のLet value、Expr/Defer expr、Assign target/valueを列挙し、さらにtail、defers、defer_lifoを追加します。同じdefer IDがstatement、defers、defer_lifoに重複しても、DFSのdone setが再訪を抑えます。duplicate reference自体はinvalidとしません。

cleanup順に同じIDが二回あれば、実行も二回になる可能性があります。producerがdefersとdefer_lifoを同時に持つ場合、runtimeはlifoだけを使うため、validatorは両vectorの集合一致を確認しません。semantic consistency testが別途必要です。

### B.3 callとcontrol

Callはcalleeを先頭に、argsをsource順に追加します。Binaryはleft/right、IfElseはcondition/then/else、Whileはcondition/bodyです。prelinkは順序を使わず存在/cycleだけを検査しますが、同じhelperをgraph visualizerに使うと表示順に影響します。

IfElseのelseはwire上で必須IDであるため、producerはelseなしのsourceをUnit expressionへloweringしている前提です。validatorはtype/resultの整合を見ません。while bodyがconditionを参照してgraph cycleになるshapeは、runtime loopとは別の構造cycleとして拒否されます。loopはMachineがconditionを繰り返しevalすることで表します。

### B.4 lambdaとrec

Lambdaはbodyをchildにするため、closure生成時にbody自体を評価しなくても、prelinkは存在/cycleを確認します。Recはtarget lambdaへの1つのedgeだけを持ち、self referenceはruntime slotへ移します。この分離がwire graphをDAGに保ちます。

capture名はexpression IDではないため、validatorは解決しません。unresolved captureはlambda評価時にcurrent local/global lookupでerrorになります。dead lambdaのunresolved captureは実行されなければpreflightを通ります。native variantと違い、name resolutionはreachability-dependentです。

### B.5 match/handler

Matchはtarget、各guard、各bodyを列挙します。pattern内にexpression IDはありません。active patternのname resolutionもprelink graphではなくruntime matchで行います。dead armのbody referenceは検査し、dead arm内のunsupported variantもpreflightで拒否します。

Handleはtargetとoperation/return entry bodiesを列挙します。handler parameterやeffect IDは参照ではありません。PerformCallはargument一件を列挙します。nested handler bodyが元のHandleへback referenceすると、cycleとして拒否されます。continuationはwire edgeではなくFlow/markerで表します。

### B.6 native

InlineAsmはoutput targetとinput expr、LLVM IRはinputsを列挙します。loadは結局native unsupportedですが、malformed referenceを先にprelinkで拒否し得ます。failure priorityとしては、danglingがnative unsupportedより先になります。unsupported featureでもstructural validationを省かない設計です。

### B.7 DFS complexity

各nodeをdone集合へ入れて全edgeを一度辿る場合、時間はO(V+E)、集合/mapのmemoryはO(V)です。再帰的なRust callを使うため、非常に深いacyclic chainではnative stack overflowの可能性があります。mutation fuzzはseedが短いため、深さを探索しません。untrustedな巨大artifactには、iterative DFSまたはdepth limitが望ましいです。

cycle diagnosticはfunction名と検出IDを示しますが、cycle path全体は示しません。debugging改善としてparent mapからpathを再構築できます。error output sizeに上限を置きます。

## C. MirValueを意味とresourceの二面から読む

value enumは実行意味の中心です。同時にdisplay、equality、allocation estimate、pattern、format、host serializationがこの型に依存します。variant追加はeval branch一つで終わりません。

### C.1 scalar equality

Bool/Int/UInt/Float/Char/StringはderiveされたPartialEqに従います。FloatのNaNは自身と等しくありません。binary equalityがMirValueのPartialEqを使うなら、NaN semanticsもそれに従います。displayだけNaNをcanonical stringにしても、equalityは変わりません。

IntとUIntの数値が同じでも、variantが違えば等しくありません。cast、literal parser、operator helperがtype labelに応じてどちらを作るかが重要です。pattern scalar literalのIntはi128へ変換され、UInt literal対応がshared scalar enumにあるかを確認します。

### C.2 composite ordering

RecordにBTreeMapを使うため、field表示、snapshot children、estimated bytesのiterationはkey順でdeterministicです。source insertion orderは保持しません。record equalityはkey/value集合の比較です。Array/Tupleは順序を保持します。

Constructorはnameとargsを持ちます。displayはzero argsならnameだけ、payloadありならcall-likeに表示します。pattern matchingではqualified末尾比較の経路があるのに対し、value equalityはfull name比較です。同じ二値関係ではないため、patternの成功と`==`の結果が異なる可能性を調査します。

### C.3 parser value equality

ParserValueはrecursiveなRc/closureを含んでおり、PartialEqのderiveまたは手動実装の挙動を確認します。recursive cycleに対してdeep equalityを行うとstack overflowし得るため、test/parser matcherがどこで比較するかに注意します。displayはDebug全体を出し得るため、巨大なparser graphをlocal snapshotへ出すcostもあります。

ParserMethodはparserをmoveしてmethod名と組にします。field accessした時点でmethod valueになり、callでcombinatorを合成します。一般record fieldと同じsyntaxを特別扱いするdomain-specific branchです。

### C.4 closure equality

ClosureのPartialEqはcapture valuesを比較せず、generationを比較に含みます。generationはMachineごとに0から始まり、lambda評価ごとに増えます。同一runで同じlambda nodeをloop内で二度評価すると異なります。別runでは同じ生成順なら同じgenerationになり、program pointerは比較に含まれないため、同じfunction/body/paramsであれば等しいと扱われ得ます。

closure equalityをlanguage featureとして公開するなら、この実装上のidentityでよいか設計が必要です。現在はtest/internal comparison用と読むのが安全です。

### C.5 estimated bytes

Unitは0、Bool/Charは1、Int/UInt/Floatは16、Stringはlength、Tuple/Arrayは16+children、Recordは24+key/value、Constructorはname+args、Parserは16、Closureは32+capture count*16です。Rustの実sizeとは一致しません。String capacity、BTreeMap node、Rc/RefCell、shared subgraph、parserのnested sizeを無視します。

allocation budgetはvalueを生成するたびにこのestimateを累積します。cloneでallocateを呼ばない経路があれば、memory増加がcountされません。逆に一時valueが解放されても累積は減りません。security hard limitとしては粗いものの、deterministic workload budgetとして有用です。本文ではpeak heapと呼びません。

### C.6 displayとsecret

outcome value、panic argument、conditional breakpoint、local snapshotはdisplayを使います。environmentから取得したvalueはoutcomeに表示され得るため、trace redactionだけでsecret全体を保護するわけではありません。callerがoutcomeをlogするpolicyはV10以降で扱います。

closure/parserのDebugが内部構造を出す場合、secret capture valueの出力を避けるため、ClosureのDebugはcapture namesだけを表示します。この工夫はredaction境界として重要です。Record/Stringは値を表示するため、debug local自体は機密情報になり得ます。

### 現行補足――2026-08-23追補――Map・Set・IterのMIR値モデル

`MirValue`は順序付きentry列のMap、重複を除いた昇順要素列のSet、sourceとadapter列を持つIterを表します。adapterはmap/filter/takeを蓄積し、fold/collectorが需要駆動で評価します。`take`上限へ達した後のsource要素とclosureは評価しません。これは公開MIR sliceの意味論実装であり、runtime永続木の構造共有や計算量を表すものではありません。各named operationは`operation_count`へ加算されます。

## D. scopeとslot identityを読む

Machineの名前解決はcurrent frame localsとglobalsを使います。nested blockごとのlexical scope stackを別に持たず、block内のletが同じframe mapへinsertされるなら、block終了時にbindingをrollbackするかを`eval_block`で確認します。match guardがfalseの場合はframe locals mapを保存/復元しますが、block全体には同様の保存が見えません。typed unique name化やscope規則に依存している可能性があります。

### D.1 bind shadowing

`bind`はcurrent frame localsへname→new Slotをinsertします。既存のnameがあれば置換します。shadowed slotをclosureがcapture済みなら、Rcを保持し続けます。frame mapから消えてもclosure内のslotは生存します。RustのRcがlexical lifetimeをdynamicに延長します。

globalsとlocalsが同名なら、lookup orderによってlocalがshadowします。module binding functionが先行globalを読むとき、frame localに同名のparameterがなければglobalへ進みます。assignmentはtargetのIdentifier nameからlookupし、slot.borrow_mutを書き換えます。

### D.2 immutability

Slot型には、bindがLet statementのmutable booleanを保存するための別metadataがありません。assignment helperがwire declaration tableを参照しない場合、immutable letへのassignmentをruntimeが拒否しない可能性があります。ここはfrontendのtyped invariantを信頼する部分です。untrusted artifactを完全に防御するなら、Slotにmutable flagを持たせます。

mutable captureはcapture metadataのbooleanを使うため、declarationのmutableとcaptureのmutableの整合の検証にもvalidatorが必要です。偽造artifactがimmutable localをmutable captureと記せば、同一slotの共有になる可能性があります。source inspectionで実挙動をcharacterizeします。

### D.3 RefCell borrow failure

RefCellは同時mutable/immutable borrowの違反でRust panicします。evaluatorは通常、短いborrowをclone後に解放しますが、expression内でborrow guardを保持したままrecursive callしないかをreviewします。mutation fuzzは意味的にvalidなJSONを深く探索しないため、RefCellのpanic-freeの検証には専用testが必要です。

thread間共有については、Rcを使用しているためSend/Syncではありません。programはworker threadへmoveできても、Machine/valueを複数threadで共有する並列interpreterではありません。debug controllerだけがArc/Mutexでcross-thread通信します。

### D.4 recursive closure cycle

self slotはClosureを所有し、そのClosureのcapturesが同一slotのRcを所有するため、reference cycleになる可能性があります。Machine run終了時にもRc cycleは自動解放されません。短命process/testでは目立ちませんが、同一processで多数runしたときにleakし得るかを調査します。Weak referenceまたはcycle breakが改善案です。

estimated allocationもこのcycleのlive memoryを追いません。recursive closure benchmarkの30runで、program/Machineのdrop後にmemoryを保持するかどうかをinstrumentationで測る価値があります。

## E. expression evaluatorをfailure taxonomyで読む

各branchのerror codeは、artifact契約違反、program-level failure、unsupported feature、authority denialを分けます。正しくtriageするには、「どんな値が来ればこのbranchへ入るか」だけでなく「誰が防ぐべきだったか」も見ます。

### E.1 `execution.mir.control_invalid`

identifier JSONのname欠落、capture unresolved、let pattern mismatch、assignment target不正、arity mismatch等で使われます。手編集artifactやproducer bugを示す場合が多いです。language programの通常例外としてcatchすべきではありません。

ただし、let pattern mismatchは、refutable patternをletに許す言語ならprogram failureかもしれません。frontendがirrefutableを保証する前提でcontrol invalidになっています。仕様との同期を確認します。

### E.2 `execution.mir.type_contract_missing`

if/while conditionの非Bool、access targetの型不一致、format spec/arity、parser method arg、standard operation argの不一致、propagate operandの不正等で使います。wire expressionにおける`ty`文字列の存在をprelinkで確認しても、runtime valueとの整合は保証されないため、dynamic checkが残ります。

名前はmissingですが、「型metadataが空」だけでなくvalue shape mismatch全般を含みます。toolingが細かく分類するならreason enumが必要です。untrusted artifact、frontend bug、host return corruptionを切り分けます。

### E.3 `execution.program.panic`

explicit Panic、integer overflow/zero division等のbinary error、cast failure、missing field/out-of-range index、non-exhaustive match、math operation failureはprogram panicになります。正しいartifactでもinput dataで起き得ます。function/expr/span/stackを利用者へ示します。

file read failureはprogram panicに、capability denialはcapability codeになるなど、host branchでも区別します。存在しないvirtual fileとpermission denialの意味をmessageで確認します。

### E.4 unresolved

function/expr/operation unresolvedはそれぞれstable codeが異なります。identifier nameが見つからない、active pattern nameがない、callable sentinelのnameがない、StdApiId mismatch、registered branchなしといったケースを区別します。operation nameがknown registryにあるにもかかわらずbranch implementationがないdriftも、operation unresolvedとして現れます。

### E.5 unsupported

variant/native/pointer/ffi/unsafeはload preflightで止めることが多く、eval branchにも同じ拒否が防御的に残ります。preflightを迂回するinternal testや将来のprogram mutationでも安全にerrorとする二重防御です。code/messageがpreflight/evalで一致するかをtestします。

## F. control flowを二層で運ぶ理由

通常の式内では`Flow` enumを返します。function/closure call helperは最終的に`Result<MirValue, MirDiagnostic>`を返す公開しやすい形のため、Return/Propagate以外のEffectAbort/Resumeをprivate `control`付きdiagnosticへ包みます。次の`eval_expr`境界でcontrolを取り出し、Flowへ戻します。

### F.1 Return

Returnはblock/loop/matchから上位function bodyへ伝播し、`call_function`が値へ収束させます。cleanupは、FlowがContinue以外ならfinish_blockを通って先に実行されます。Return traceはfunction call helperがbodyのresult後にemitします。explicit Return expressionのtraceはEnter/Leaveも残ります。

### F.2 Propagate

Propagateはfailure constructorをfunction boundaryまで短絡し、call_functionが通常valueとして返します。caller側にさらにPropagate expressionがあれば再び判定します。Rustの`Err(MirDiagnostic)`ではないため、debug stack/error outcomeにはなりません。Result/Option値としてprogramの成功outcomeになり得ます。

### F.3 Panic

PanicはFlow variantにdiagnosticを持ち、block cleanup後にcall boundaryでErrになります。`eval_expr_kind`が直接Errを返すfailureとの違いとして、cleanup経路でどう扱われるかを確認します。eval_blockはRustのErrでもcleanupするため、両方ともcleanup対象です。

### F.4 EffectAbort

handler operation bodyがResumeせず値を返すと、performのcontinuationを捨てHandle target全体から抜けます。unique handler IDがどのHandleで捕捉すべきかを識別します。nested same-name handlerでも内側IDが選ばれます。外側handler用abortは内側Handleが誤ってconsumeしません。

### F.5 Resume

Resume marker parameterはString `@effect-resume`で表されますが、call branchが特別に認識する経路とResume expression branchの関係を読みます。operation body内のResumeはFlow::Resumeになり、performへ値を戻します。handler外のResumeはfunction/closure boundaryでcontrol diagnosticとなり、最終的に意味のあるerrorへ変換されるかをtestします。

### F.6 cleanup precedence

cleanup自身がpanic/errorになった場合、元のReturn/Propagate/Panic/budget errorを上書きする可能性があります。`run_cleanup`は最初のcleanup PanicをErrで返し、元flowを保持しません。多くの言語でdestructor panicが二次failureになる難所です。diagnostic chainingが必要ならprimary/cleanup errorを両方持つ設計にします。

## G. blockとcleanupを終了経路ごとに読む

deferの正しさは正常終了だけを見ても証明できません。statement error、tail error、Return、Propagate、Panic、EffectAbort、Resume、budget、cancelという各exitでcleanupへ到達するかを表にします。`eval_block`はstatement評価をclosureで包み、Rust Errならcleanup後にErrを返し、FlowがContinue以外ならfinish_blockを実行し、全statementの評価後にtailを評価してfinishします。

### G.1 registrationとwire metadata

Defer statementを評価するとexpressionをその場で実行せずruntime vectorへIDをpushします。producerが同じIDをblock `defers`/`defer_lifo`へも置きます。cleanupは三つのsourceのうち一つだけを選ぶため、runtime registration vectorが無視されるcaseがあります。

例えばconditional controlでDefer statementに到達しなかったのにstatic `defer_lifo`にIDが入っていれば、cleanupが未登録のdeferを実行する可能性があります。V08 producerがblock defersをどの意味で生成するかと、consumerの優先規則とを照合する必要があります。static listがlexicalな全deferを表すのか、実行済み登録だけを表すのかは、実行意味を左右します。

### G.2 LIFOの三経路

defer_lifoが明示されていればその順をそのまま使い、reverseしません。defersだけの場合やruntime deferredだけの場合はreverseします。producerがdefer_lifoを既にreverseしているため、二重にはreverseしません。空vectorは「明示的にcleanupなし」と「metadataなし」を区別せず、fallbackのtriggerになります。

同じIDが二回ある場合は二回実行します。cleanup expressionはidempotentとは限りません。validatorでduplicateを拒否するか、sourceで同じdeferを二回登録可能なら正当とするかを決めます。同じIDでも二回の実行イベントを表し得るため、単純なdedupは意味を変えます。

### G.3 cleanup modeのsafe point

safe pointがcleanup mode中にstep incrementとcancel/wall checkを完全にskipするなら、cleanupの実行はusage.stepsへ数えられません。そのため、benchmarkやresource auditでcleanup costが見えにくくなります。別の`cleanup_steps` budgetを設ける改善案もありますが、現在は「budget超過後にもcleanupを試す」ことを優先します。

call_function内のcall depth checkやallocate内のallocation checkもcleanup_modeを参照するか確認します。safe pointだけをskipしても、cleanupが新たなfunction callや大きなallocationを行えば別のbudgetで失敗し得ます。unit testはsimple assignmentのcleanupなので、全dimensionでの完遂を保証しません。

### G.4 error preservation

statement evaluationがbudget errorになり、cleanupもerrorになった場合にcleanup errorが返るsource pathを確認します。元のdiagnosticを失うと原因調査が難しくなります。`MirDiagnostic`へsuppressed/caused_by vectorを加えれば両方を保持できますが、その場合はserialization、stack、redaction、size上限を設計します。

cleanup traceはdetailがexpr IDだけで、function/spanがNoneの場合があります。後続の`eval_expr` Enterには位置が付くためcorrelateできます。debuggerがcleanup modeを表示したいなら、TraceEventのdetailをstructured fieldにします。

### G.5 nested block

内側blockのcleanup後に、外側blockのcleanupへ進みます。内側でbudget/cancelが発生してcleanup modeをfalseへ戻した後も、外側のcleanupが再びtrueにします。early returnであっても、各stack frameのblock wrapperを通る限りLIFO nestingが保たれます。

closure/function boundaryを越えるcontrol diagnosticへ包む前に、そのfunction内のblock cleanupが完了している必要があります。testではnested defer orderとtrace sequenceを固定するとよいです。

## H. closure、function、callable sentinelを比較する

interpreterには三種類のcallable representationがあります。named functionはidentifier評価でString `@callable:name`、lambdaはClosureValue、parser field accessはParserMethodになります。`eval_call`はcallee expression metadataとvalue shapeから順にdispatchします。

### H.1 eager argument evaluation

callはargsをvector順にすべて`value()`で評価してからcalleeを調べます。callee exprそのものの値評価よりargumentが先になるsource code上の順序に注意します。多くの言語ではcalleeを先に評価するため、callee expressionやargsがeffectfulなら差が観測されます。ただし、callee IDがIdentifierなら副作用はないことが多いです。

standard operationの判定はcallee expr metadataを直接見るため、callee valueを評価せずにoperationへ進みます。その時点でargumentはすでに評価済みであるため、arity mismatchでもargumentsの副作用が起きる可能性があります。frontend/typecheckがarityを保証する前提でも、untrusted artifactではこの挙動が観測されます。

### H.2 named function

callee exprがIdentifierでありfunction_indicesにあれば直接callします。これが最短経路で、`@callable` Stringを経由しません。constructor nameならConstructorをallocateします。それ以外ではcallee valueを評価し、Closure/String/ParserMethodをmatchします。

functionとconstructorが同名ならfunction lookupが先です。constructor判定は大文字などのheuristicである`is_constructor`に依存します。name resolutionをwireのstable IDではなくspellingから行う境界です。

### H.3 callable String

identifierを一度letへ保存して後でcallするhigher-order named functionでは、valueが`@callable:name` Stringになります。通常のString valueが同じprefixを持つと、callableとして扱われる可能性があります。sentinelをuser dataと同じvariantに埋め込むdesignにはcollision riskがあるため、専用の`MirValue::FunctionRef` variantを設けることが改善案です。

parserの`MapFunction`/`AndThenFunction`もString prefixを保存しており、rename、qualification、duplicate function validationと関わります。function indexを保存する場合はprogram lifetimeやserializationを考える必要がありますが、runtime valueであればindexの方がcollisionを避けられます。

### H.4 closure frame

closure callはcaptures mapをcloneします。Rc slotのcloneであるためmutable identityを保ち、immutableも既に独立slotを共有します。parameter nameがcapture nameと同じなら、localsへのinsert時にparameter slotで上書きしてshadowします。exactなarity、call depth、peak depthの扱いはnamed functionと同様です。

body function indexはlambdaが作られたowner functionを指します。closureを別のfunctionへ渡しても、expr IDのlookupはdefinition functionのvectorを使います。これによりlexical closure semanticsを実現します。

### H.5 varargsとdictionary

wire functionにvarargs booleanがあっても、call_functionがparams lengthをexactに検査するなら追加のargsは拒否されます。varargs supportを追加するには、fixed paramsをbindして残りをArray/Tupleへ入れるconvention、type、standard operation、backend parityを決めます。

dictionary hidden argsも同じarity boundaryを通ります。現行contractではcallee paramsとcaller argsへ同じhidden entryを追加し、interpreterは通常parameterと同じexact arity検査を行います。direct、higher-order、return、closure capture、recursive forwardingを別々のend-to-end oracleで維持します。

## I. pattern matcherをvariantごとに監査する

pattern matchingはlanguage semanticsへ直結します。static helper`match_pattern`はActiveを拒否し、Machine methodだけがactive callableを処理します。tagged patternはbinding mapを返し、failureならNone、artifact/unsupportedならdiagnosticです。この三値をBooleanへ潰しません。

### I.1 wildcardとvariable

Wildcardはbindingなしでtrueとし、Varはname→value cloneを一件入れます。nested pattern内にduplicate variable nameがあれば、後のbindings.extendが上書きします。typecheckerが同一pattern内のduplicateを拒否する前提かどうかを確認します。untrusted artifactのvalidatorではduplicate bindingを検出できます。

value cloneはcomposite全体をcloneし、Rc Closure/Parser内部はそのclone semanticsに従います。pattern binding時のallocationをResourceUsageへ加算しないため、large arrayを複数のnameへbindする場合にmemory estimateが不足し得ます。

### I.2 literal

shared scalar literalを`scalar_pattern_value`へ変換します。Intのwire valueがi64ならi128へ変換し、Float rawは`parse_float_literal_raw`で桁区切りのunderscoreを除いてparseします。Charはちょうど1つのUnicode scalarとして扱い、String/Bool/Unitにも対応します。通常のJSON literal loadでも同じhelperを使うため、expressionとpatternで受理範囲がずれません。parse失敗はpattern側ではNoneとなって単なるpattern mismatchになり、malformed artifact errorにはならない可能性があります。

type contractとしてinvalid literalをload時に拒否するvalidatorがありません。malformedなcharやfloatがnonmatchになるとdiagnosticが隠れてしまいます。prelinkのliteral validationを追加する価値があります。

### I.3 tuple/record

tupleはpatternとvalueのlengthがexactで、各子のbindingsをmergeします。recordはpatternのfieldsだけを要求し、valueに余分なfieldがあってもmatchします。wireの`rest` flagをruntime branchが読まないなら、restがfalseでも余分なfieldを許す可能性があります。current semanticsをtestで確認すべきgapです。

field patternがNoneならfieldの存在だけを検査してbindingしません。duplicate field keysは順に処理され、同じvalueへ二つのpatternを当てます。この点はproducerのvalidationへ依存します。

### I.4 constructor

actualとpatternのnameを`.`区切りの最後のsegmentで比較します。そのため、`A.Option.Some`と`B.Result.Some`が同じ`Some`としてmatchし得ます。typecheckerがtarget型で区別済みであっても、wire matcherはtype metadataを使いません。untrustedまたはmixed-moduleのartifactではcollision riskになります。

argsはlengthをexactに検査してrecursive matchします。zero-arg constructorはnameだけでmatchします。Propagateもname suffixを使うため、constructor qualificationの扱いを一貫して見直す必要があります。

### I.5 bindingとOR

Bindingはinnerで成功したbindingsを受け取り、nameへvalue全体を追加します。childが同名をbindしていた場合は、outer bindingが上書きします。ORはvariant順に最初の成功を返し、失敗したvariantのbindingsはlocal variableに残さずchild mapを置換します。

ORの各variantにおけるbinding集合の一致はtypecheckerの責務であり、runtimeは検査しません。guardがfalseだった後のlocals restoreと組み合わせ、first-match orderを保ちます。

### I.6 slice

value lengthがhead+tail以上なら両端をexact matchします。ここで、rest descriptorがなくても長い中央部分を許すかを確認します。current conditionは最小長だけなので、Restなしでも余分な中央部分を許す可能性があります。V08 producerがRestなしのsliceをhead全要素・tail空として作るなら、exact length checkが必要です。

rest bindingは中央のArray cloneを作りますが、allocateを通しません。これはresource estimate gapです。head/tailのoverlapはlength条件で防ぎます。tail lengthが0のslice expression `values[len..]`は安全です。

### I.7 range

start/endはliteral patternだけをboundに変換し、変換不能ならboundなしとして扱う`is_none_or`経路があります。そのため、malformedやnonliteralのboundがopen rangeへ緩む可能性があります。compare_orderの対象はIntとCharだけで、FloatやStringのrangeはfalseになります。

inclusive flagはendだけに適用され、startは常に>=です。startとendが逆転している場合は、すべての値で不一致になります。NaNやUIntのsupportはありません。typecheckerとruntimeのsupported setを同期します。

### I.8 regex

Regexというvariant名にもかかわらず、実装は`value.contains(pattern)`です。`.`、`*`、anchor等をregex syntaxとして解釈しません。これはliteral substring patternであり、source languageがregexを約束するならsemantic gapです。名前をSubstringへ変えるか、regex engineを導入してresource budgetを設けます。

regex engineを導入する場合は、compile error、catastrophic backtracking、Unicode mode、capture bindings、cacheを考慮します。untrusted patternは事前にload/precompileする方が、実行中のfailureを減らします。

### I.9 active pattern

active executableを1つのargumentでnamed function callし、kindとcarrierで結果を解釈します。partialはOption/constructor等のcarrierからmiss/payloadを求め、totalは常にpayloadと見なす可能性があります。sourceを読み、carrier casesを表にします。

active callはresource budget、trace、call depthを通常のfunctionと同様に消費します。pattern armを試すたびにeffectful active functionが実行され得ます。guardがfalseになった後に再試行しても結果のcacheはありません。first-match orderがobservableです。

## J. effect evaluatorの実装とsupport表示の差を読む

effect branchは「コードがある」と「stable support」の間にあります。inventoryがExperimentalUnsupportedと記しているなら、API利用者は将来の変更を覚悟すべきです。しかしpreflightを通過して実際に動くため、security boundaryとしてunsupportedを期待するcallerには意外な挙動です。どちらを正すか設計判断が必要です。

### J.1 name matching

performのqualified nameは最後の`::`、それがなければ最後の`.`で分けます。handler nameは`rsplit("::").next()`でeffect名の末尾と比較します。dot-qualified handlerとの一貫性を確認します。moduleが異なっても末尾のeffect名が同じならcollisionし得ます。

operation entryはexact nameで比較します。IDやtagではなくstringを使います。V08のEffectOpIdがwire handler dispatchで活用されるかを確認します。stable manifest keyをconsumerが無視すると、rename/aliasの整合が再びspellingへ依存することになります。

### J.2 dynamic handler stack

handler stackをreverse searchするため、lexically/dynamically内側がshadowします。ActiveEffectHandlerはID、definition function index、handler decl cloneを持ちます。Handle targetの評価がRust Errになってもpopを実行するsource順になっており、handler leakを防ぎます。

panic/unwindが本当のRust panicならpopされませんが、loader/evaluatorはResult/Flowで扱います。RefCell panic等が起きればMachineごとunwindします。catch_unwindはfuzz loaderだけで使われており、runは包みません。

### J.3 operation arguments

handler paramsの末尾名がliteral `resume`ならcontinuation parameterとみなします。それ以外はvalue paramsです。value paramsが0個ならperform argumentを捨て、1個なら単一の値として扱い、複数ならargumentがexact lengthのTupleであることを要求します。parameterの型はruntimeでは検査しません。

resume markerはString sentinel `@effect-resume`です。user string collisionと、callable sentinelと同様のriskがあります。専用のContinuation valueにすれば、handler外での使用、one-shot policy、generation/handler IDを検査できます。

### J.4 resume semantics

operation bodyのFlow::Resumeだけをperform siteのContinueへ変換します。この実装はcontinuationをfirst-class closureとして保存せず、現在のcall stackにおける同期的なreturnとして扱います。multi-shot、deferred resume、別threadでのresumeは表現しません。resume markerを値として渡した場合に、一般のcallでどう使うかを確認します。

Resumeなしのoperation returnはEffectAbortとなり、targetの残りをskipします。handler operationからPropagate/Returnが出た場合もEffectAbortへ畳むbranchがあります。各Flowの期待挙動をtestします。

### J.5 return clause

targetが通常のContinueになった後だけreturn entryを探し、value_identへbindしてbodyを評価します。operation abortを同じhandlerがconsumeしたcaseでは早期にContinueでreturnし、return clauseを通らないsource branchに見えます。algebraic effect semanticsとして意図通りかをtestします。通常のhandlerでは、operation resultにもreturn clauseを適用する設計もあります。

### J.6 handler body frame

handler bodyは新しいFrameをpushしますが、localsは渡されたparamsだけです。ここで、handler定義scopeのouter localsをcaptureするかを確認します。function indexはHandleのownerなのでexpr lookupはできますが、frame localsは置換され、outer frameはstackの下に残ります。`lookup_slot`がtop frameだけを見るか全framesをreverseで探すかによって、lexical accessが変わります。

call depth budgetとpeak depthを消費します。operation 1回ごとにframeを作ります。traceのCall/Returnをemitしない専用helperなら、debug call stackの表示とtraceに差が生じます。

### J.7 support policyを正す二案

案一はinventoryに合わせ、preflightでPerform/Handle/Resume/EffectBlockもvariant unsupportedにします。practical engineのcontractは明瞭になりますが、既存のexperimental behaviorを使うtest/toolを壊します。案二は実装をcharacterizeし、supportをExperimentalSupported等へ細分化します。nested handler、resume、abort、return、unhandled、budget/debugをtestし、documentationへunstable保証を書きます。

どちらの案でも、inventory/preflight/evaluatorの三点一致をCIで自動検査します。enum variant名のcompile-time exhaustivenessからinventory entryとsupport policyを生成する設計もあります。

## K. standard operation dispatchをregistryとして読む

`is_registered_std_operation`の長いmatchと`call_named_operation`の長いmatchは2つのregistryです。前者にあり後者にbranchがなければpreflight通過後にruntime unresolvedとなり、後者にあり前者にないならpreflight拒否になります。二重のsource of truthを同期するtestが必要です。

### K.1 canonical ID

StdApiIdはcanonical pathから生成されます。`println` aliasだけcanonical nameを変えます。calleeのIdentifierとCallの双方にIDが付き得ますが、preflightは各exprを検査します。Call側のIDを見る際はcallee exprへ戻ってnameを得ます。callee IDがdanglingならprelinkが先に拒否します。

IDの衝突耐性やalgorithm/versionはcontractsの責務です。interpreterは再計算による一致を確認するだけで、registryからID→operationを直接引きません。string matchが最終dispatchです。

### K.2 pure operations

math、collections、format、test value constructor等はhost accessなしでMirValueを変換します。結果のcompositeについては、allocateを通すbranchと通さないbranchを監査します。list filterは各要素に対してpredicate closureをcallし、resource stepとcall depthを消費します。predicateの結果がBoolでない場合はtype contract missingになります。

list operationsはArrayで表現されており、persistent listのstructural sharingを行わないため、push/front/filterはclone allocationになります。estimated bytesと実costをbenchmarkで観測します。

### K.3 I/O operations

println等は、stdout StringへappendしHostOperation traceを出すかを確認します。std.io.read_textはcapability、HostMode、pathを使ってStringをallocateします。Normal modeは`std::fs`へアクセスするため、path sandbox、working directory、symlink policyが重要です。interpreter optionsにroot pathがなければunrestricted host pathになり得ますが、capabilityがgateします。

Deterministic files mapはpath exact keyで参照し、path normalizationやdirectory traversalを行いません。そのためtest reproducibilityに向いています。Denyでは拒否します。file content sizeについては、allocation budgetだけでなくread前のlimitも必要です。

### K.4 time/random/environment

time deterministicは固定値を返します。monotonic valueを自動incrementするか固定かはsourceを確認します。固定であれば二回呼んでも同じ値となり、elapsed simulationではありません。Normal monotonicはMachine started.elapsed、wall timeはSystemTimeです。

random deterministicはowned u64 stateを更新して再現列を作ります。optionsのcloneが同じseedであれば、同じrun結果になります。Normal randomのentropy sourceを確認します。environment deterministicはmap lookup、Normalはprocess environmentを参照し、Denyは拒否します。traceはkey/value payloadを出さない方針を保ちます。

### K.5 capability ordering

operation branchでhost helperの前にcapabilityの存在を検査するか、helper内でmodeだけを見るかを調査します。capability不足とHostMode Denyのどちらのmessageを出すかは、このorderで決まります。time/file/environment/randomごとに一貫させます。

profile ConstはNormal host timeを拒否する一方で、Deterministicを許す可能性があります。const evaluationで固定host valueを許してよいかは、execution policyと同期します。profile fieldはoutcomeへ返るためauditできます。

### K.6 test event side channel

`mir_record_test_event`は、環境変数`REML_TEST_EVENTS_PATH`が設定されていれば、append fileへJSON lineを書き込みます。これはHostMode/capabilityを通る一般的なstandard operationではなく、test tooling branchのside effectです。pathがuntrustedであればfilesystem escapeにつながる可能性があるため、test process環境だけで使う前提を明記します。

open failureやwrite failureを無視するbest-effort設計です。program resultとtest event durabilityは同義にしません。eventにはengine envやactual/expectedが含まれるため、機密情報を持ち得ます。

## L. parser runtimeを小さなinterpreterとして読む

ParserValueと`run_parser`/`parse_parser`は、MIR interpreter内にもう一つのrecursive evaluatorを形成します。標準parse combinatorをMirValueとして組み立て、source Stringとoffsetから`Option<(MirValue, usize)>`等を返します。frontend parser crateのChumsky grammarとは別です。

### L.1 primitive parser

Eof、Identifier、Int10、StringLit、Whitespace、line/block commentがsource prefixを読みます。identifierは先頭をalphabeticまたはunderscore、後続をalphanumericまたはunderscoreとして、Unicode-aware char predicateで扱います。Int10はASCII digitのみを対象とします。String literalはquote、escape、newline拒否、unicode brace escapeを独自にdecodeします。

frontend language literalと完全一致するかをV04と比較します。escape集合、Unicode、raw string、error recoveryがdriftし得ます。standard parser APIとしてのprimitiveでありReml source parserそのものではない可能性もあります。

### L.2 combinator

Orはleft successならrightを試しません。Thenは二つのparserを連続して適用し、Tuple等へまとめます。SkipL/SkipRは片側のvalueを捨てます。Many/SkipManyは繰り返しを扱い、zero-length success parserによる無限loopを防ぐprogress checkが必要です。Keyword/Symbol/Tokenはtrailing parserを組み合わせます。

Map/AndThenはClosureまたはnamed functionを呼び、Machine call depth/stepsを消費します。parser recursionとfunction recursionの二重depth limitがあるか、同じcall budgetだけかを見ます。ParserValue::Recursiveの未初期化handleを使った場合のdiagnosticを確認します。

### L.3 run result

`std.parse.run`はParser、source、RunConfig constructorを受け取りますが、RunConfig内のlimits/recoveryをどこまで実際に適用しているかを読みます。branchがconstructor nameだけを確認してfieldsを無視するなら、typed profileはtransport/displayだけであり、実行policyになっていません。parse resource limitをMachine budgetで代用している可能性があります。

diagnostics_first_messageはRecordのdiagnostics arrayの先頭要素をdisplayし、要素がなければ`parse failed`とします。parse_i64はRustのparse errorをErr constructorのStringへ変換します。これはlanguage-level Resultであり、MirDiagnosticではありません。

### L.4 test_parser matcher

standard test toolingはAst、AstRest、AstSpan、Recovered、Metrics等のexpectationをMirValue constructorで受け取ります。current implementationでは、Recoveredが`!recovered`固定、Metricsのmin recoveries <=0など、簡略modelが用いられています。frontend production parserのrecovery metricsと同等とは主張しません。

matcher Any/Exact/Pattern/List/Recordをrecursiveに評価します。Patternは`...` wildcard付きのstring projectionで、regexではありません。Golden/error expectation等のregistered nameとbranch coverageを照合します。

### L.5 resourceとstack safety

ParserValueがdeep nested combinatorなら、recursiveな`parse_parser`でnative stackを使います。Machine safe pointを各parser nodeで呼ぶかを確認します。呼ばなければ、一つのexpression内で行われる大量のparse作業をstep budgetが十分にcountしません。input length/backtracking/memo limit fieldsが実装されているかを監査します。

benchmarkにparser scenarioがないため、性能/resource baselineも不足しています。長いinput、many zero progress、recursive parser、comment nestingをfuzz/property testへ入れます。

### 現行補足――RPPETH追補: parser Replyと公開統合を通常MIRへ載せる {#rppeth-v09-parser-interpreter}

interpreterのparser valueはcontrol 5種、Recovery 5 action、所有CST、`sep_by`を表します。Replyはvalue、offset、`consumed`、`committed`、expected集合を保持し、Recovery結果はaction、sync、insert/context、FixItを失いません。CSTの通常MIR保持levelは`source-slice-lossless`です。

`fuzz_bytes`はnested callbackをcanonical operationへ解決し、seed、case/byte budget、元入力、縮小入力、試行数、再現commandをtest reportへ保存します。V12-E004はnested tuple accessをinline評価してnamed recordを作ります。これらは通常MIRの成功であり、native/Wasm AOTやORCへは外挿しません。

## M. host boundaryをoperation別に監査する

HostModeとcapabilitiesは実世界への出口です。interpreterがdeterministicだから安全、DenyがdefaultだからNormalも安全、と短絡しません。operationごとに必要capability、profile制約、mode、入力validation、出力allocation、trace redactionを表にします。

### M.1 time

`host_time(monotonic)`はDeterministicならstored unix/monotonic nsを返します。NormalかつprofileがConstでなければ、monotonicはMachine開始からのelapsed、wallはSystemTime nowをUNIX epochからのnsへ変換します。DenyまたはConst+Normalはdeniedです。

capability checkがcall_named_operation外側にあるかを確認します。time operationの結果はTimestamp constructorへ変換されます。i128 nsがwire/high-level rangeへ収まるか、negative deterministic timeを許すかをtestします。SystemTimeがepoch前ならerrorになります。

Deterministic monotonicが呼び出しごとに増えなければ、timeout logic testには手動のstate update APIが必要です。Machineのprivate stateなので、同run内のoperation branchがincrementするかどうかをsourceで確認します。固定値は再現性が高い一方で、時系列simulationは表しません。

### M.2 random

deterministic randomはu64 stateへxorshift等を施し、u128/UIntとして返します。seed 0で固定0になるalgorithmかをtestします。Normal randomをtime/address等から作る場合、cryptographic qualityを保証しません。API名がnext_u64であっても、MirValue UIntはu128 containerなので上位bitは0になります。

random state mutationはoptions.host内にあり、InterpreterOptions cloneの時点でcopyされます。同じprogram instanceを同じoptions builderで二回runすれば同じ列になりますが、同じoptions valueをmoveして一回runしただけでは比較できません。benchmarkはseed固定です。

### M.3 environment

environment keyはString一件を要求します。Deterministic mapではSome/None constructorになり、Normalではprocess envのUnicode変換failureをどう扱うかを確認します。`std::env::var`はnon-Unicodeをerrorにします。Deny/capability不足はcapability diagnosticになります。

trace detailへoperation nameだけを出してkeyを出さないなら、secret key名も守ります。outcome valueとlocal snapshotにはvalueが現れます。debuggerをtrusted userに限定し、telemetryへsnapshotを自動送信しません。

### M.4 files

read_textはpath Stringを要求し、Deterministic mapからbytesをUTF-8 decodeするかStringとして保持するかsourceを読みます。Normalはfilesystemを読みます。capability名、path root、symlink、file size、encoding errorがfailure code/messageにどう出るかを固定します。

read前にallocation budgetでfile sizeを検査できなければ、大きなfileをOS memoryへ読み込んだ後にallocation budgetで拒否することになります。security limitとしては遅いです。metadata lengthまたはstreaming readで先に制限する改善があります。

### M.5 output

println/printがMachine stdout Stringへappendするならhost OS stdoutへ直接書かずoutcomeで回収できます。deterministic testに向きます。String growthがallocation budgetへcountされるかを見ます。stderr operationがあるか、panic diagnosticだけがstderr空のままかを確認します。

outcomeのstdout/stderrをexecution crateが実processのstreamへいつ書くかはV10で扱います。interpreter run自体の副作用とpresentationを分けます。

### M.6 HostOperation trace

emit detailはoperation名のみとし、payloadを含めないことを原則にします。path/key/printed text/random value/timeを含めると、traceにsecretやlarge dataが含まれることになります。debuggingにargumentが必要なら、redacted hash、length、classificationを構造化して持ちます。

max_trace_eventsへ達した後も、host operation自体は実行します。traceのdropが実行の意味を変えないことをtestします。dropped count fieldがないと利用者はtraceの完全性を判断できないため、truncated flagやcountを追加する価値があります。

## N. budget accountingを数式として読む

ResourceUsageの各値がいつ増えるかを式で表します。stepsはcleanup外の`eval_expr`の入口回数、peak depthはframe push後のframes lengthの最大値、allocation bytesは`allocate(value)`を通ったestimateの累積です。wall timeは`started.elapsed()`がlimitを超えたsafe pointで検出します。

### N.1 step

一つのMIR nodeを同じloopで100回評価すれば100 step、vectorにdead nodeが1000件あっても実行されなければ0 stepです。preflight costはusageに入りません。standard operationの内部loop、parser recursion、formatの文字走査は、個別にeval_exprを呼ばなければ追加stepになりません。

したがってmax_stepsはMIR-node dispatch budgetであり、CPU instructionやtimeの代理指標です。list filterはpredicate closureを呼ぶため要素ごとにstepsが増えますが、large string formattingは1 nodeで大きなcostになり得ます。wall timeが第二の防御になります。

比較条件はincrement後に`>`か`>=`かを確認します。max_steps=0で最初にerrorになるというtestから、少なくとも0件許可を意味することが分かります。max_steps=NがN nodeを許すかN-1 nodeまでかをboundary tableで固定します。

### N.2 call depth

call_function/call_closure/handler bodyは、push前に`frames.len() >= max`を検査します。entryも1 frameとして数えます。module binding functionもentry前にdepthを使いますが、call終了で0へ戻ります。peak depthはbindingとentryの最大値です。

active pattern、standard callback、parser Map closureもframeを使います。effect handler bodyもframeを使います。native Rust recursionを用いるpattern/graph/parser helperはFrame depthに表れないため、call depthがすべてのstack overflowを防ぐわけではありません。

### N.3 allocation

allocateはvalue estimateをusageへ加え、limit超過ならbudget diagnosticを返します。加算がcheckedかwrapping/saturatingかを確認します。u64のoverflowで小さい値に戻るとlimit bypassになるため、checkedまたはsaturatingが必要です。

値生成branchのすべてがallocateを通るわけではありません。Identifier clone、binary scalar result、field access clone、pattern bindings、frame slots、stdout growth、trace/snapshot allocationがcountされるかを棚卸しします。current metricは「interpreter managed value allocation estimate」と狭く定義します。

### N.4 wall time

wall timeはsafe pointでしか検出しません。一つのhost readやformat/parser operationが長時間blockすれば、処理が戻るまで超過を検出しません。OS I/O timeoutやparser inner safe pointsが別途必要です。Duration::ZEROのtestは最初のsafe pointでerrorになります。

Instantはmonotonicなので、system clockの変更に影響されません。deterministic profileでもresource wall timeは実hostのInstantを使うため、outcomeのsuccess/failureがmachine loadで変わり得ます。完全な再現性が必要なら、wall budgetを無効化するかdeterministic virtual step timeへ切り替えます。

### N.5 cancellation

Arc<AtomicBool>はcallerが別threadからstoreできます。Ordering::Relaxedはboolean signalだけで他data synchronizationをしないため十分です。safe point pollingなのでlong host/parser operation中は即応しません。cancel flagはrun開始前trueでも最初safe pointまたはcall前ではなくbodyで検出します。

diagnostic codeをbudget exhaustedと共有するため、UIが「resource limit」とだけ表示するとuser cancellationを誤って伝えてしまいます。message parseではなくreason enumを追加する設計がよいです。cleanup中はcancelを無視し、cleanup後に元のcancel errorを返します。

### N.6 cleanup budget

cleanupを無制限にすると悪意あるdeferが終了を妨げます。一方で、通常のbudgetをそのまま適用するとresource exhaustion時にcleanupできません。折衷案としてmax_cleanup_steps、cleanup wall grace、host access deny、nested defer limitを設けます。outcomeのusageにはcleanup stepsを別途計上します。

cancel時のcleanupが外部I/Oを行う場合、userは即時の停止を期待する一方で、resource releaseも必要です。capability/policy別にbest-effort cleanupを設計します。current codeの単一flagはシンプルですが、保証範囲を狭く説明します。

## O. debug state machineを停止理由ごとに読む

debuggerはtrace collectionとinteractive stopの二つの機能を同じoptionsに持ちます。trace=trueだけなら停止しません。breakpointがありcontrollerがない場合は、snapshotをrecordして評価を続けます。controllerがある場合は、eventを送ってresume actionまでblockします。この違いをAPI利用者が理解する必要があります。

### O.1 expression breakpoint

`break_expr_ids: BTreeSet<usize>`はIDだけでfunction qualifierがありません。current `maybe_breakpoint`がfunctionを併用せずset membershipだけで判定するなら、すべてのfunctionの同じIDで停止します。V08で説明したとおりIDはfunction-localであるため、debug APIのscope gapになっています。`FunctionExprBreakpoint { function,id }`へ変える改善があります。

global IDとして使いたいならproducerがmodule-globalなstable IDを作る必要がありますが、current wireではそうなっていません。source breakpointの方が、debug locationからfunction scopeを絞れる可能性があります。

### O.2 conditional breakpoint

conditional entryもexpr ID、local name、equals stringだけでfunctionを持ちません。local lookupはcurrent frame topから値を取り、displayで等価比較します。missing localがcondition falseになるかerrorになるかを確認します。一般的なexpression evaluatorを呼ばないためread-onlyですが、display自体がlarge recursive valueに対してcostを使います。

Float、String escaping、record field order、closure generationがそのままcondition syntaxになります。typed comparisonではありません。Stringの`"42"`とIntの42のdisplayが同じ`42`であれば区別できない可能性があります。conditionにMirValue scalar literalを持つ方が安全です。

### O.3 source breakpoint

source breakpointはpath、line、optional ReadOnlyConditionを持ちます。debug info locationからfunction/expr ID→source file/rangeを探し、workspaceRelativePathを優先するかabsolute pathもmatchするかを見ます。path separator/case/symlink normalizationをconsumerで再び行うかを確認します。

同じlineに複数のexpressionがあれば、すべてで停止し得ます。column指定はAPIにありません。generated expressionが同じspanを共有すればstepが増えます。breakpoint snapshotのsourceにはcolumnが入るため表示できますが、設定粒度はline単位です。

### O.4 step mode

Intoは次のexpression、Overはreference depth以下または同じcall depth、Outはより浅いdepthへ戻るまで、といった判定を`step_reference_depth`とframes lengthで行います。modeがstop後のresume actionからどう更新されるかを見ます。Continueはbreakpointのみで停止することや、Entry stopがいつ起きるかを確認します。

call/handler/active pattern専用frameがtrace Callを出さなくてもdepthは増えるため、step over behaviorに影響します。module bindingの初期化中にもentry前のbreakpointやstepが起きるかどうかをAPI仕様として定めます。

### O.5 pause request

controller.request_pauseはmutexのstate flagをtrueにし、Machineのsafe point/`maybe_breakpoint`がそれをtakeします。Condvarへnotifyしないのは、Machineがまだrunningでありwaitしていないためです。long operationでは次のexprまでpauseしません。

複数のpause requestはbooleanでcoalesceします。停止中にpauseを送ってもresume actionにはなりません。controllerのmisuseをtestします。lock poison時にはtakeがfalseを返し、stop_and_waitはTerminateへfail-closedします。

### O.6 stop snapshot

snapshotはfunction、expr ID、span、source、stack、localsを持ちます。localsはcurrent frameのBTreeMap順でrecursive childrenを作ります。globalsを含むかを確認します。closure capturesはcurrent locals mapにあるため表示されますが、outer frames/globalはstack nameだけかもしれません。

large/cyclic value snapshotはresource riskです。LocalSnapshotはclosure/parserを展開しないためRc cycleを避けます。Array/Record/Constructorは全要素を展開し、max children/depthがありません。debug optionにsnapshot limitを追加する価値があります。

### O.7 stop_and_wait

event sendが失敗すればTerminateとなり、mutex/condvar poisonでもTerminateになります。receiverがeventを受けた後にresumeを送らなければ、workerは無期限にblockします。callerはtimeout/cancelでcontroller.resume(Terminate)を保証する必要があります。Machineのwall time budgetはwait中にsafe pointを回らないため解除しません。

debug session orchestrationはV10/toolingの責務ですが、V09 APIのblocking contractとして明記します。Drop時のauto-continue/terminateがないならRAII guardを検討します。

### O.8 trace sequence

sequenceはtrace vectorのlength等から単調増加します。maxに達した後にeventを捨てるとsequenceも増えないのか、あるいは内部counterは増えるのかを見ます。Breakpoint eventをtraceへ追加する条件と、snapshot vectorとの1対1の対応を確認します。

Enter/Leaveは、error時にもLeaveをemitする`eval_expr` wrapperのsource順です。ただしsafe point/breakpointでerrorになればEnter前のためpairがありません。Call/Returnもbodyのerror時にReturnをemitした後に`flow?`するため、pairが残ります。cleanup/Panic/HostOperationがnestedするsequenceをcase studyで追います。

## P. debug source mapとstackの接続

`source_location`はdebug infoのsources/locationsからfunction名とMIR IDに合うentryを探します。source IDからpathを得てstart line/columnを返します。V08 producerがfunctionごとに同じIDを使うため、function scope条件が不可欠です。

### P.1 path choice

sourceにworkspaceRelativePathがあればそれを返し、なければpathを使うsource branchを確認します。breakpoint inputがabsoluteでartifactがrelative、または逆の場合にmatchしない可能性があります。execution callerがpath remapを行うAPIは見えません。

reproducible artifactのrelative pathとlocal debuggerのabsolute fileを結ぶworkspace root optionが必要です。string suffix matchは異なるsame-suffix fileを誤認するため慎重にします。

### P.2 line/column trust

consumerはdebug payloadのstartLine/startColumnを信頼し、lineStarts/source contentから再検算しません。untrusted current-schema artifactが不正なlineを入れてもexecution semanticsには影響しませんが、UI misdirectionが起きます。source spanとdebug rangeの整合validatorを追加できます。

source breakpointはlineだけでmatchし、span byteを使いません。debug payloadがないprogramではsource breakpointは作動せず、expr ID breakpointは使えます。run_config accessorと同様、debug infoの存在をcallerが先に確認できます。

### P.3 stack timing

`attach_stack`は最上位のrun error後に呼ばれますが、call_functionがbody resultを得たあとでframeをpopし、その後`flow?`でerrorを伝播するsource順であれば、errorが上がるたびにframeがpopされ、最上位ではstackが空になる可能性があります。一方、`eval_expr`内のat_exprのfunction位置は残ります。unit testにnested stack assertionがないため、full call stackの保持は未保証として扱います。

改善するなら、call_functionがerrorへstack frameをprependしてからpopするか、diagnostic生成時にMachineのframes snapshotを付けます。二重attachを避けます。debugger stackとdiagnostic stackを同じhelperで固定します。

### P.4 current_expr

frame.current_exprはeval_exprのlookup後に更新されてchild評価中はchild IDになり、戻っても親へ復元しないsource上の可能性があります。error後のstackのcurrent exprが最深childを示すのは有用ですが、Leave時に親へ戻すdebug steppingには影響します。stack frameのcurrent expression semanticsを「現在/最後に評価した」のどちらなのか明記します。

recursive eval前にparent IDを保存/restoreする設計ならtraceとstackが一致します。current sourceをtestでcharacterizeします。

## Q. fuzz harnessをcoverageの観点で読む

mutation harnessは外部fuzzerなしで常設でき、build artifact一つでpanic-free smokeを行えます。seed、PRNG、mutation数が固定なので再現性があります。失敗iterationが分かれば同algorithmで再生成できます。ただしcrashing input bytesを保存しないため、state/iteration再生toolが必要です。

### Q.1 seedの性質

seedはcurrent schema/producer/targetを持ち、functionsが空です。未変異ならloaderは`function_unresolved`を返します。成功programをseedにしないため、mutationの多くはJSON/schemaの入口で止まり、deep evaluator/prelink branchへ届きにくいです。

複数のseed corpusとしてvalid scalar、deep graph、all practical variants、active pattern、debug、module binding、standard operationを持つとcoverageが広がります。mutation後にrunまで行うharnessも別に作りますが、host Deny、strict budget、catch_unwind、timeoutを設定します。

### Q.2 mutation operator

1〜8 byte XORはlengthを変えません。truncation、insertion、duplicate key、huge number/string/vector、UTF-8 boundary、deep nestingを生成しにくいです。structured JSON mutationとraw byte mutationを併用します。ID/referenceだけを変えるsemantic mutatorはprelink/evaluatorへ到達しやすいです。

PRNG stateはiterationを加えてrotateします。platformのusizeの差により、index結果が32/64bitで異なる可能性を確認します。cross-platform corpus reproducibilityが必要ならu64 modulo lengthを明示します。

### Q.3 catch_unwindの範囲

catchは`load_json`だけを包みます。allocation abort、stack overflow、process abortは必ずcatchできるとは限りません。panic hookがstderrへ出力する可能性もあります。Rustのpanic=unwind buildが前提です。sanitizer/Miri/AFL/libFuzzerを補完します。

assertがresult.is_okだけなので、loaderが全入力を誤ってOkにしてもfuzzはpassします。panic-free contractだけを測ります。valid/invalid classification、error code stability、no excessive time/memoryには別のoracleが必要です。

### Q.4 iteration count

defaultでは10,000、traceでは100を使います。100 passはquick smokeであり、coverage completenessを示しません。CI tierごとに100、10k、long-running corpusを分けます。benchmarkと同様、出力schemaへseed/version/corpus hash/elapsedを足すと比較しやすいです。

## R. benchmark harnessを測定学として読む

micro benchmarkはperformance regressionの入口ですが、測定setupを理解せずp50/p95だけ比べると誤ります。programはscenarioごとに一度loadし、runを30回測ります。load/prelink costはelapsedに入りません。options/Machineは各runで新規です。

### R.1 scalar chain

100回のliteral/add chainでexpression dispatch、checked integer、allocationを測ります。postorder vectorをbodyからrecursiveに辿ります。deep linear recursionがnative call stackへ与える影響も含みます。結果stepsはalgorithm regression signalになります。

### R.2 recursive call

depth20のnamed function recursionはframe push/pop、name lookup、condition/binaryを測ります。max depth256内です。tail call optimizationはありません。depthを上げた別のscenarioでbudget境界を測れますが、benchmarkは成功pathだけです。

### R.3 closure capture

base30をimmutable captureして12を加えるclosureは、capture slot clone、closure allocate、indirect callを測ります。mutable/recursive closureは別のunit testにありますが、benchmarkしません。generationとRc overheadを含みます。

### R.4 pattern heavy

64個のarmの最後にmatchするため、linear worst-like scanを測ります。pattern literal/bindingsは小さいです。decision tree optimizationが入れば、steps/timeが変わります。guard、record/slice/active patternは含みません。

### R.5 allocation

512要素のinteger array literalで、nested JSON literal parsing、MirValue vector、estimateを測ります。実allocatorのbyte数とusage estimateは一致しません。scenario名がstring_array_allocationであっても、実sourceを見てString要素があるか確認し、名前を盲信しません。

### R.6 operation dispatch

round_toはStdApiId preflightをload時に済ませ、runではcall operation、string match、numeric helperを測ります。registryが巨大化したときのmatch codegen性能のbaselineになります。host accessはありません。

### R.7 deterministic I/O

environment mapから1件を読み込みます。capability/HostMode branch、BTreeMap lookup、Option constructor allocationを測ります。real OS I/Oではないため、filesystem/network latency benchmarkではありません。

### R.8 trace comparison

trace off/onはscalar size50を使います。同じartifactですが別のmeasure callでloadしており、machine noiseがあります。debug traceがResourceUsageを変えないことはunit assertionで確認し、wall overheadはp50/p95で観測します。trace vector allocationはusage allocation_bytesにcountされないため、memory overhead metricには現れません。

### R.9 percentile

valuesをunstable sortし、indexとして`((len-1)*p).div_ceil(100)`を取ります。30 samplesのp50/p95 indexを手計算し、一般的なnearest-rank定義と比較します。warmupを捨てず、最初のrunも含みます。JITはありませんが、OS cache/allocator warmupが影響します。

### R.10 JSON output

schema、scenario、samples、p50/p95、steps、allocation、traceを持ちます。machine/OS/Rust version、commit、interpreter versionがないため、異なるmachine間の比較には情報不足です。benchmark runnerが外側で環境metadataを付けるかを確認します。数値閾値がないため、command successとschema/scenario集合をV09 evidenceに使い、性能改善のpass/failには使いません。

## S. test suiteをassertion単位で読む

16件のunit testと1件のintegration testは広範囲にわたりますが、5,735行すべてを均等に通すわけではありません。test名、fixture、assertion、通過しないbranchを対応付けます。test countではなく契約coverageを読みます。

### S.1 scalar block

`scalar_blockを実行する`はcurrent envelopeをloadし、20と22のliteral、binary addition、block tailを実行してvalue/exit 42をassertします。schema→prelink→Machine→scalar evaluator→outcomeの最小vertical sliceです。trace、usage exact、overflowは別のtestです。

### S.2 dangling/native

`danglingとnativeをpreflight拒否する`という名前であっても、表示されたfixtureがdangling binaryのassertionだけかどうか、source全体を確認します。test名に複数機能が含まれていてもassertionが一方だけであれば、証拠を過大評価しません。dead nativeは後の専用testとintegration fixtureが補います。

### S.3 budget/breakpoint

1つのtest内で、max steps 0、expr breakpoint、debug trace/stepとbaselineのvalue/usage等価性、call depth 0、allocation 0、wall zero、pre-cancelをassertします。breakpoint snapshot内容の全field、trace上限、cleanupは別のtestです。

debugged usageがbaselineと同じであるというassertionは、trace/breakpoint bookkeepingをResourceUsageへ加算しないcontractを固定します。実memory/time overheadがないという意味ではありません。

### S.4 controller

worker thread、event receiver、completion channelで停止を検証します。stop reason/expr ID、resume前の未完了状態、Continue後のvalueをassertします。StepOver/Out、Terminate、receiver drop、lock poison、pause requestは未保証です。1秒のtimeoutにはflaky riskがありますが、deadlock検出に必要です。

### S.5 conditional/source breakpoint

conditionalでは、parameter input 42、equals 42の条件で1つのsnapshot、value不変、locals表示をassertします。false condition、missing local、String/Int display collisionは未検証です。source breakpointではdebug schema fixtureを直接作り、relative path/line→source snapshotをassertします。複数functionでの同IDやpath mismatchは未検証です。

### S.6 cast/format/binary

castはsigned/unsignedの0bit errorと128bit successを確認します。負数からunsignedへの変換、overflow、float/pointer castは網羅しません。formatはpadding、hex uppercase、float precision、escaped braceのsuccessと、arg不足、String hexのerrorを確認します。checked additionはi64の代表5値の直積25caseをRustのchecked_addと比較しており、他のoperator/widthは未保証です。

### S.7 deterministic host

environment operationのcanonical ID、capability、Deterministic map、traceを使い、2回のrunでvalue/traceが一致することと、secret valueが含まれないことをassertします。time/random/file/Normal/Denyやsecret key非包含の検証は別途必要です。options closureが毎回同じhost stateを作るため、再現性を保証します。

### S.8 forged ID/pointer

forged StdApiIdはknown nameであってもoperation unresolved、raw pointer typeはpointer unsupportedになることをassertします。ID collisionやalias println、nested pointer label、return/paramだけpointerのケースなどはすべては試しません。preflightはexpr.tyを見るため、function return typeだけがPtrでexprがUnitの場合に拒否するかを確認します。

### S.9 mutable/recursive closure

1つのtestに、mutable captureの2回callでouter x=3となるfixtureと、recursive closureのdepth 5で5となるfixtureの2つがあります。immutable capture snapshot、Rc cycle leak、call depth failureは未検証です。具体ID graphが大きく、source change時のsnapshot保守costはありますが、end-to-end valueを固定します。

### S.10 propagate

nested let initializerのErr(7)がfunction境界まで短絡し、tailの42を無視することをassertします。Ok/Some/None、qualified user constructor collision、defer併用は未検証です。FlowをRust errorと分ける主要証拠です。

### S.11 cycle/dead native

self-tail cycleをcontrol invalid、false branchのLLVM IRをnative unsupportedとします。cycleはroot/selfの1種のみで、mutual/dead cycle/deep chainは未検証です。dead nativeはwhole-program preflightのreachability-independent性を保証します。

### S.12 cancel cleanup

低いmax steps、mutable x、defer assignを持つblockをrunし、budget codeとCleanup traceの存在をassertします。xの最終値はoutcomeに含まれないため、cleanupのassignment完了までは直接assertしません。cleanup中のallocation/call/wall、nested order、cleanup errorは未保証です。

### S.13 unsupported fixtures

4つの実fileのexact codeをassertします。fixture内容のschema current、path、deadnessをreviewします。testはerror message、function/span、no side effectをassertしません。loader fail-closedのartifact-level regressionとして価値があります。

### S.14 coverage gap

専用testが不足している主要領域は、effect handler、active pattern、module binding、parser runtime、standard operation registry全対応、function duplicate/empty、active duplicate、trace truncation、step modes/pause/terminate、diagnostic nested stack、varargs、immutable assignment、record rest、slice exact、regex semanticsです。本書ではbranchを説明する際、これらをunit passに算入しません。

## T. 変更ガイド——MIR variantを追加する

新しいvariantの追加は、contractsとfrontendだけでなくinterpreterの六箇所以上に波及します。support inventory、`expr_references`、preflight policy、`eval_expr_kind`、value/allocation/display、tests/unsupported fixture/benchmarkを更新します。debug traceとresource safe pointは共通wrapperを通る限り自動ですが、variant内部のloop/callには追加のaccountingが必要です。

### T.1 support levelを先に決める

Practical、Experimental、NativeUnsupportedのどれにするかを決め、inventory labelとpreflightを一致させます。ExperimentalSupportedを表すenumがない場合は追加するか、unsupportedの場合はevaluator branchをreachableにしません。source commentにfeature gate/authorityを書きます。

### T.2 child references

variantが持つすべてのMirExprIdを`expr_references`で返します。optional、statement/pattern内部、handler entryなどを忘れないようにします。duplicate childを許すか、およびcycle検査が意味上のloopを誤って拒否しない表現になっているかを確認します。graph property testにvariantを追加します。

### T.3 evaluator

childの評価順、short circuit、Flow伝播、allocation、type mismatch code、program panic、unsupported codeを決めます。Rustのpanic/unwrapを避けます。large inner workにはsafe pointを追加します。host accessを伴う場合は、capability/HostMode/trace redactionを設計します。

### T.4 consumer parity

LLVM backendやほかのengineが同じvariantをどう扱うか、V11以降を検索します。MIR interpreterだけのdesugaringによって意味が変わらないかを、case fixtureで比較します。execution orchestrationがsupport inventoryをroutingに使う場合は、versionとfallback policyを更新します。

### T.5 schema rollout

新しいwire variantは、old consumerがcurrent schemaのままUnknownに畳み込む可能性があります。実行意味に必須であれば、schema versionを上げます。producer/consumer rollout、cache invalidation、future rejection traceを更新します。optional variantであっても、dead code preflightがwhole artifactを拒否するpolicyを考慮します。

## U. 変更ガイド——standard operationを追加する

canonical pathとStdApiIdをcontracts/manifestで定義し、frontendがcallee/callにIDを付け、interpreterのregistered listとdispatch branchを同時に更新します。name aliasが必要な場合は、canonical helperに明示します。string nameだけではacceptしません。

### U.1 argument contract

arity、MirValue shapes、error code、result typeをbranchで検査します。typecheckerが保証していても、untrusted artifactを扱います。composite resultはallocateを通します。callback closureを扱う場合は、call depth/Flow/error semanticsを決めます。

### U.2 purityとhost

pure operationかhost operationかを分類します。host operationの場合は、capability ID、Normal/Deterministic/Denyの各behavior、Const profile、trace redactionを実装します。Deterministicに合理的なmodelがないoperationは、Denyとするかvirtual resourceをoptionsに追加します。

### U.3 registry drift test

registered名の集合をiterateし、各canonical ID/nameについてpreflightを通る最小のcall fixtureを生成します。dispatch branchの存在をcompile-timeに列挙できない場合は、代表args factoryを持ちます。逆に、dispatch branchのnameがregistered集合に含まれることもassertします。

### U.4 docs/benchmark

operation categoryごとに1つのvertical testを置き、high-cost/new host operationにはbenchmark scenarioを追加します。benchmarkのschema/scenario変更はhandoffに記録します。operationの機能一覧で本文量を埋めるのではなく、代表的なcontractと共通patternを説明します。

## V. 変更ガイド——value、budget、debugを拡張する

### V.1 MirValue variant

新しいvalueを追加する際は、display、estimated bytes、PartialEq、snapshot children、pattern、format、binary/cast、host serializationを更新します。reference/cycleを持つ場合は、Debug/equality/snapshotが無限再帰しないようにします。Rc/Weakのownershipとdrop testを用意します。

Pointerを追加する場合は、target-aware memory model、allocation/provenance/alignment/lifetime、unsafe policyを先に設計したうえで、preflightのpointer rejectionを解除します。単なるu64 address variantでは済ませません。

### V.2 ResourceBudget dimension

parser nodes、output bytes、trace bytes、cleanup stepsなどを追加する場合は、budgetとusageの両struct、safe points、diagnostic reason、benchmark JSON、execution options mappingを更新します。既定値、0境界、saturation、cleanup behaviorをtestします。

既存のdiagnostic codeを維持しつつstructured dimension fieldを追加すれば、tool互換性を保てます。message parsingへの依存を減らします。wall timeはDurationをserializeしないoptions internalなので、CLI config mappingはV10にあります。

### V.3 Debug breakpoint key

expr IDのみからfunction+IDへ変更する場合は、API type、CLI/protocol、snapshot、testを更新します。source breakpointのcolumn/module/path remapも設計します。old caller向けのdeprecated constructorは用意できますが、ambiguous global ID semanticsは続けません。

### V.4 snapshot limits

max depth、max children、max string bytesをDebugOptionsに追加し、truncated markerをLocalSnapshotに持ちます。budget usageとdebug overheadを分けます。secret redactionのcallback/field policyを導入する場合は、condition equalityをredacted値で行わず、originalのread-only valueをtyped比較します。

### V.5 controller lifecycle

session guardのDropでTerminateを送る仕組みや、stop timeout、async channel、multiple observersを検討します。MachineがCondvar wait中にcancellation/wall timeをpollできるtimed waitも必要です。debug wait時間をexecution wall budgetに含めるか除外するかを明示します。

## W. failure triageを症状から逆引きする

### W.1 `schema_unsupported`

artifact header versionを確認し、producer binary/versionとcache生成時刻を記録します。consumerのupgradeかrecompileを選びます。body fieldを手で削ってcurrent versionに書き換えません。target contract mismatchはcontrol invalidなので別laneです。

### W.2 `control_invalid`

messageから、malformed JSON、producer/target、duplicate function/ID、cycle、arity、capture/assignmentなどを分類します。load時ならartifact graph、run時ならdynamic value/slotを見ます。このcodeは対象範囲が広いため、function/expr/spanの有無が手掛かりになります。

### W.3 `expr_unresolved`

function body、child reference、runtime eval lookupのどこで起きたかをmessageから切り分けます。wire expr vectorとID→index mapをdumpし、producerのpostorderやID relocationを確認します。別function IDを参照していないかも見ます。

### W.4 `operation_unresolved`

callee name、std_api_id、runtime_call_id、registered list、canonical alias、dispatch branchを比較します。既知のnameに対して誤ったIDが指定されていればforgeryまたはdrift、正しいIDがunregisteredであればfrontendとinterpreterのversion mismatch、registeredであるのにdispatch branchがなければ2つのregistry間のdriftです。

### W.5 `variant/native/pointer/ffi/unsafe unsupported`

support inventoryとpreflightを照合し、dead codeであっても拒否するpolicyであることを利用者へ説明します。execution engineを変更する判断はV10で行い、interpreter内でskipやfallbackは行いません。あわせて、artifactを別targetで再生成できるかも確認します。

### W.6 `type_contract_missing`

expr.tyが空欄であればload時、runtime valueのshapeやarityの不整合であればeval時の失敗です。frontendのtyped dump、MIR expression、実際のMirValueを比較します。手動で編集したartifactだけでなく、standard operation registryが期待するshapeのdriftも疑います。

### W.7 `program.panic`

function、expr、span、stack、traceのPanic/Enter/Leave、stdout/stderr、cleanup eventsを保存します。language-level panic、overflow/index、match nonexhaustive、host file failureのいずれかをmessageで分類し、Rust process panicではないことを確認します。

### W.8 `budget_exhausted`

messageのdimension/cancel、usage values、budget options、traceの最後のexpr、cleanup eventsを記録します。stepsはnode dispatch基準、allocationはestimateの累積値であるため、実CPUや実heapと直接比較しません。debug waitやhost blockによってwallを超過した場合は、safe pointの検出遅延を考慮します。

### W.9 breakpointが止まらない

debug infoの有無、path/line、workspace-relativeの扱い、function/expr location、conditionのlocal/display、controller channelを確認します。expr IDがfunction-localであるため、同じIDを持つ別のfunctionで停止してしまう逆の問題も確認します。trace=trueにしただけではinteractive stopしません。

### W.10 runが戻らない

debug controller wait、長時間のhost I/O、parser recursion、cleanupのinfinite loop、whileのsafe point/cancelのいずれかを切り分けます。thread stackと最後のtraceを確認します。cancellationは、debugのCondvar waitや1つのnode内のoperationを即座には中断しません。

## X. ケーススタディ

### X.1 support inventoryをroutingに使う

execution orchestratorがartifactをscanし、inventory上でPracticalのみであればMIR engineを選ぶとします。PerformCallはinventory上unsupportedであるためLLVMへrouteされる一方、`load_json`を直接呼ぶ場合は実行できます。この不一致を許すと、engine選択によって挙動が変わってしまいます。

この問題を解決するには、inventoryを実際のpreflight policyから生成するか、`ExecutableMirProgram::supports(bytes)`がloadと同じvalidatorを使うようにします。experimental opt-in optionを追加する場合は、load APIへpolicyを渡し、デフォルトをfail-closedにしてtestで固定します。V10では表を独自に複製しません。

### X.2 resource-safe parser service

untrusted sourceを`std.parse.run`で処理するserviceを考えます。Machineのsteps、wall、allocationだけでは、parser内部のbacktrackingやinput sizeを十分にcountできない可能性があります。RunConfigのParseLimits fieldsが実際に適用されるかを確認し、未適用であればparser evaluatorへinput/depth/backtrack/node countersを実装します。

HostModeをDeny、capabilitiesを空にし、max output/trace/snapshot、cancel token、load sizeの上限を設定します。fuzz corpusにはdeep combinator、zero progress、Unicode escapeを加えます。MIR schema validationだけをもってuntrusted sourceに対する安全性を主張しません。

### X.3 deterministic test runner

time、random、environment、filesを固定し、profileをDeterministic、capabilitiesを最小集合にします。program、optionsのseed/maps、interpreter version、MIR hashをtest artifactへ記録します。そのうえで、2回のrunのvalue、stdout、stderr、trace、usageを比較します。

wall timeだけは実hostに依存するため、閾値を十分大きくするか、deterministic modeで無効化します。debug traceにはsecret payloadを入れず、outcome valueとtest event logのredaction policyを分けます。benchmarkのp50は再現性のassertには使いません。

### X.4 cancellationとdefer cleanup

長いloopにfile handleを解放するdeferがあるとします。別threadからcancel flagをsetすると、次のsafe pointでbudget codeとcancelのmessageにより中断され、blockがcleanup laneへ入ります。cleanup中はsafe pointをskipしますが、host/file close operationにおけるcapabilityとbudgetの挙動を確認します。

cleanupが失敗した場合にprimary cancelを保持するためのdiagnostic chainingが必要です。interactive debuggerが停止中であれば、cancelだけではCondvarを起こさないため、controllerのTerminateも送ります。V10のrunnerがこの2つのsignalを統括します。

### X.5 source breakpoint across workspace

artifactは`src/main.reml`のようなrelative pathを持ち、debuggerは`/work/project/src/main.reml`のようなabsolute pathを持ちます。現在のexact matchで止まらない場合は、execution optionsへworkspace rootやremapを渡します。artifact自体は書き換えず、consumer側のmapping layerで解決します。

同名のrelative pathを持つdependency moduleを区別するため、module/source IDもkeyへ含めます。line指定だけでは複数のexprで止まるため、UI側で最初だけ止めるか全てで止めるかのpolicyを決めます。expr ID breakpointをfallbackにする場合は、functionも併せて含めます。

### X.6 nested stack diagnostic

main→parse→callback→panicのcaseで、期待するstackを設計します。現在のframe pop順でstackが失われるなら、error生成時にsnapshotを取る方式、または各call boundaryでprependする方式へ修正します。各frameには、function/expr/spanとdebug source locationを付けます。

testでは、exact order、panic location、重複がないこと（no duplicate）、cleanup frame、active/effect handler frameをassertします。また、traceのCall/Returnとstackを照合します。stack表示を直す変更はprogram semanticsを変えませんが、debug schemaやoutcome contractへ影響します。

### X.7 regex pattern correctness

sourceが`/^ab+$/`を期待しているのにruntimeがcontainsで判定していると、文字列`xx^ab+$yy`がmatchし得ます。仕様がregexであれば実engineを導入し、pattern compileをload/prelinkで行ってExecutableProgramへcompiled formを置きます。compile errorはcontrol/type contract、inputのno-matchはNoneとして区別します。

regex complexityをresource budgetへ統合し、Unicode/capture/flagsをshared contractで表します。Practical supportとする前に、fuzz/timeout testを置きます。単にcrateを追加してcontainsを置換するだけの対応は行いません。

### X.8 recursive closure leak

benchmark binaryを大量にloopさせてprocess RSSが増える場合は、self Rc cycleを疑います。Closureがcaptureするself slotをWeakにする案、Machineのdrop時にknown recursive slotsをUnitへclearする案、arena/GCを導入する案を比較します。

Weakを使う場合は、call時のupgrade failureをdiagnosticにします。closureがMachine外のoutcomeへ出るかも確認します。allocation usageをliveとcumulativeに分け、leak regression testをprocessまたはinstrumented allocatorで行います。

### X.9 module binding failure isolation

binding aがhost environment、bがpanic、entryがpureであるとします。Machineはaをglobalへ入れたあとbで失敗し、entryへは進みません。outcome valueはありませんが、host operation、trace、usageは残ります。次のrunは新しいMachineで行うため、aを再評価します。

module initをprocess-wideにexactly onceでcacheするように変更すると、host side effect、failure retry、capability/optionsの差による挙動が変わります。ExecutableProgramへglobalsを移さず、execution orchestratorのcache policyとしてversion/options keyを設計します。

### X.10 operation registry generation

contracts manifestから、canonical path、ID、arity/value schema、purity/capability、deterministic adapterをcode generateします。interpreterはgenerated registryのpreflight/dispatch skeletonを使い、handwrittenのsemantics functionを登録します。これにより、missing functionをcompile errorにできます。

ただし、標準operationの複雑なoverload、parser、test toolingを1つのgeneric schemaへ押し込むことはしません。generated metadataとhandwritten matcherの境界を明確にし、artifactのschema/versionを管理します。

## Y. 読者実習

第一に、scalar programのbodyからrecursive evaluationの順序を紙に書き、stepsとallocation estimateを予測します。実際のoutcomeと比較し、どのvalue branchがallocateを通らないかを特定します。traceのon/offでusageが同じになる理由を説明します。

第二に、duplicate ID、dangling child、self cycle、dead LLVM IRを一つずつartifactへ入れ、どのgate/codeが最初に返るかを記録します。二つの不正を同時に入れてdiagnostic priorityも確認します。loaderがprocess panicしないことをassertします。

第三に、mutable/immutable captureを同じprogramで比較し、outer localの最終値を観測します。recursive closureのslot graphをRcの矢印で描きます。Weak/cycle cleanup案を提案します。

第四に、全pattern variantのvalue/match/bindingsをtable testにします。record余分field、slice Restなし余分中央、qualified constructor衝突、nonliteral range、regex metacharacterを重点にcurrent behaviorをcharacterizeします。

第五に、Perform/Handle/Resumeの最小artifactを作り、inventory、preflight、evaluatorの結果を比較します。resume、abort、return entry、unhandled、nested same-name handlerをtestします。support policyは変更せず、事実を記録します。

第六に、Deterministic hostでtimeを二回、randomを三回、environment/fileを実行し、二回のrunの一致、traceへのpayload非包含、capability不足、Denyを比較します。Normal modeはsandboxのtemp resourceだけで試し、cleanupします。

第七に、steps/call/allocation/wall/cancelの各境界をlimit-1/limit/limit+1でtable化します。nested deferを加え、cleanup trace/order、usage counting、secondary failureを観測します。

第八に、二つのfunctionがともにexpr ID 0を持つartifactでexpression breakpointを設定し、停止scopeを確認します。source breakpoint、conditional、StepOver/Out、Pause/Terminate、receiver dropも試します。debug threadは必ずresume/terminateします。

第九に、fuzz harnessのseedをvalid scalarへ変えた別実験を作り、structured ID mutationを追加します。100/10kでerror code分布とpanicを記録します。production fileは変更せず調査packetへ結果を残します。

第十に、benchmark JSONを二回取得してsteps/allocation/scenario/schemaを比較し、p50/p95は環境揺らぎとして記録します。interpreter version/commit/environmentのmetadata追加案を作ります。

## Z. 用語と最終不変条件

**prelink**はwire name/ID参照を実行用indexへ解決し、graph validityを検査する段階です。machine code linkではありません。**preflight**はprogram全体がinterpreterのsupport/policy範囲内かを実行前に検査します。dead codeも対象です。

**slot identity**は複数のname/closureが同じmutable cellを共有する同一性です。値のcloneとは異なります。**frame**は一つのcall/handler bodyのlocal slotsとcurrent exprを持ちます。**global**はmodule binding値のslotであり、run-localです。

**Flow**はContinue/Return/Propagate/EffectAbort/Resume/Panicというlanguage control、**MirDiagnostic**は外部へ報告するfailureです。private control付きdiagnosticは二つのAPI shapeを橋渡しし、serializationされません。

**resource budget**はstep dispatch、frame depth、value allocation estimate、wall timeの上限です。実CPU命令、native stack、live heapの完全測定ではありません。**safe point**はbudget/cancel/debugをpollできるexpression境界です。

**deterministic host**は時刻、乱数、file、environmentをvirtual stateから返すことで再現可能にします。authorityはcapabilitiesとmode/profileの組合せであり、frontend metadataではありません。**redaction**はtraceへsecret payloadを入れないことを指し、outcome/debug全体がsecret-freeであるという意味ではありません。

**trace**は上限付きevent列、**breakpoint snapshot**は停止地点のstack/locals/source、**controller**は別threadからpause/resumeする同期handleです。controller待機はbudget safe pointを回さないblocking stateです。

本巻で確定した不変条件は、current schema/producer/target、非空unique function、ID/reference/cycle validity、whole-program unsupported preflight、exact call arity、frame/slot評価、four-dimensional budget、module binding before entry、debug/outcome収束です。

非保証も明確です。全MIR variantがPracticalではありません。effect inventoryとreachable evaluatorは一致しません。varargs arity、runtime immutability、record/slice/regexの完全仕様、active/effect/parser全branch、native stack/load resource limit、full diagnostic stack、function-scoped expr breakpoint、cleanup resource bound、Rc cycle解放はcurrent evidenceからは完全に保証できません。trait dictionary arityはE005/E006/E008/E010〜E012の範囲で保証し、未試験のcarrier形へは一般化しません。

## AA. 結語

MIR interpreterの価値は、JSONをswitch文で評価できることだけではありません。transport artifactを実行可能programへ変える前に構造とsupportを検査し、実行中は値とcontrolを型のあるstateとして持ち、host authorityとresource/debug policyを外から注入し、成功も失敗も観測可能なoutcomeへ戻すことにあります。

その設計を正しく読むには、loader passを安全性証明へ広げすぎず、budgetの数値を実memory保証と誤認せず、inventory labelをevaluator behaviorと照合し、test一件を全branchの保証と見なさない姿勢が必要です。本巻では正常scalarだけでなく、dead native、forged ID、cycle、cancel cleanup、secret redaction、debug blocking、experimental effect gapを同じsource-levelの精度で扱いました。

次巻では、このengine APIを外側から選び、run config、cache、target、artifact、AOT/ORC/Wasm/WASI、fallback policyを統括するexecution layerを読みます。V09が渡すのは、成功値だけではありません。拒否理由、usage、trace、breakpoint、profile、versionを含む、engineとしての完全な観測結果です。

### 現行補足――AG. 追補結論

MIR interpreterはcompilerの「簡易実行器」ではありません。frontend/backendの共有契約を実際の値へ移すreference consumerであり、unsupported/native/host/resource/debugの境界を最も明示的に観測できる場所です。ここで意味が曖昧ならLLVM backendとの差を比較する基準も失います。

一方、reference consumerという言葉も全仕様実装を意味しません。support inventory、preflight、evaluator、testsの差を見れば、Practical subset、experimental code、明示拒否、未検証branchが混在しています。完全解説はその混在を平らな「対応済み」へ塗り替えず、どの層が何を保証するかを記録します。

その記録があれば、新variantやoperationを追加するとき、loaderだけ通して安心せず、graph、state、budget、debug、host、consumer parityへ手を伸ばせます。障害時にもprocess panic、artifact invalid、program panic、capability denial、budget cancel、debug waitを別原因として切り分けられます。これが本巻の到達点です。

## AB. source fileを責務の帯に分ける

`lib.rs`は5,700行を超えるため、先頭から末尾まで一度読むだけではstandard operationの長いmatchに中心設計が埋もれてしまいます。実務では責務の帯へ分け、変更目的に合う帯から隣接するcontractへ広げます。

### AB.1 interface帯

先頭約750行にはwire loader用struct、support inventory、value/parser/closure、diagnostic、resource、trace/debug、host/options/outcome、executable programが並びます。ここはpublic APIと長寿命data modelの帯です。field追加はserde/API/testへ広く影響します。

まずderiveとvisibilityを見ます。MirValueはSerializeではなく、MirDiagnostic/Outcome/Trace/SnapshotはSerializeであり、optionsはruntime inputのためSerializeを必須にしないなど、boundaryが異なります。Debug/PartialEqの手動実装はsecret/cycle/identity policyを表します。doc commentが少ないfieldは本文のowner/default/authority ledgerで補います。

### AB.2 load/prelink帯

約750〜1180行は`load_json`、accessor、preflight、target validation、function prelink、reference enumeration、cycle detection、diagnostic position helperです。artifactが実行stateを持つ前のpure/mostly-pure validation帯で、fuzzの主対象です。

この帯を変更するときはerror orderとfail-closed性を守ります。`load_json`の途中でHostModeやfilesystemへ触れません。prelink resultはimmutable programに格納し、runごとに再validationしない前提となるため、wire dataを後からmutateできないownershipが重要です。

### AB.3 Machine core帯

約1180〜2400行はMachine state、run/call/module init、eval wrapper、expr match、literal/inline/block/call/closure/effect/matchです。language semanticsとresource/debug hookが交差する最重要帯です。

`eval_expr_kind`へbranchを足すとき、子を`value`か`eval_expr`のどちらで呼ぶかがFlow伝播を左右します。`value`がReturn/Propagateをどう包むかを確認します。結果をallocateするか、Flow::Continueへ直接置くかがusageを変えます。at_exprを使えば位置が付きますが、MirDiagnostic::newだけではfunction/ID/spanが欠けます。

### AB.4 standard operation帯

約2400〜3580行は、named standard operationsの大きなdispatchです。domainごとにhelperへ分割されず1つのmatchに集中しているため、registry drift、review conflict、fileの可読性が課題になります。特にparse/test toolingのbranchが大きいです。

分割するなら、`call_parse_operation`などが`Option<Result<...>>`またはregistry dispatchを返し、unknownとargument errorを区別します。また、Machineのmutable borrow、function/expr context、allocate/host helperを渡すAPIを設計します。単に別fileへ移すだけでも、source map/target inventoryを更新します。

### AB.5 host/resource/debug帯

約3580〜3960行は、host_time/read/env/random、value/expr/slot/bind/assign、allocate/safe_point/budget/emit/breakpoint/source/stackです。policyと観測の帯であり、language variantの追加処理からも呼ばれます。

budget check順、cleanup mode、trace limit、breakpoint condition、controller waitを変更すると、すべての式へ影響します。focused testsだけでなく、scalar baseline equivalence、cancel cleanup、deterministic host、debug concurrencyも再実行します。host helperは、payloadをdiagnostic/traceへ含める前にredaction reviewを行います。

### AB.6 parser/value helper帯

約3960〜5260行はparser evaluator、literal/binary/cast/format、registered operation list、test event、small parsers、test matcher、pattern matcher、ID helperです。shared contractとstandard library semanticsを手作業で再現する帯で、drift riskが高いです。

helperがOptionを返すと、malformedとno-matchが同じ扱いになる場合があります。untrusted artifactに対してResultを返すようにすべき箇所を分類します。numeric width、format spec、Unicode、pattern qualified nameはspecと照合します。

### AB.7 tests帯

末尾の約500行は、JSON fixtureを直接作るunit testsです。helper `program`がschema/producer/targetを毎回正しく付け、loadを必ず通します。fixtureが大きいtestはbranch coverageが高い一方、field rename時の差分が読みにくいです。小さなhelperでliteral/identifier/callを組み立てても、production serializerと同じbugを共有しないようgolden fileも併用します。

## AC. 不変条件をassertionへ変換する

本文の説明をreview checklistで終わらせず、実装可能なassertionへ落とします。ここでは優先度順にtest designを示します。

### AC.1 loader property

任意のaccepted programについて、全function nameがunique、functionsが非empty、全expr typeがnonempty、IDがunique、body/childがresolved、graphがacyclic、preflightがsupported、std ID/nameがcanonicalです。`validate()` helperをpublic/privateに抽出し、load resultに対してdebug_assertできます。

任意のbytesについてloadはpanicせず、成功した場合はpropertyを満たします。fuzzerは成功したresultにvalidatorを再適用します。size/depth上限を導入したら、bounded time/memoryもpropertyにします。

### AC.2 evaluation determinism

HostMode::Deterministicで同じprogram/options/argsであれば、value、exit、stdout/stderr、diagnostic code/message/location、usage、trace、breakpointsが同じになります。ただし、wall time budgetで片方だけfailureにならない条件を設定します。interpreter versionも同じです。

Debug controllerのinteractive timingがtrace順へ影響しないかを比較します。pause request時点はnondeterministicなので除外/recordします。BTreeMap orderとfunction vector orderを固定します。

### AC.3 debug non-interference

controllerなしでtrace/breakpoint/stepを有効にしても、program value、stdout/stderr、diagnostic、semantic usageはbaselineと同じです。既存testはscalar 1件でvalue/usageを確認していますが、closure/host/effect/cleanupでもproperty化します。

interactive Terminateは意図的に意味を変えます。Breakpoint snapshot生成によるallocation budget非計上はcontractとして明記します。condition readはslotをmutateしません。

### AC.4 cleanup exactly once

登録済みdeferは各block exitで逆順に一回ずつ実行します。normal、return、propagate、panic、type error、budget、cancel、effect abort/resumeをparameterized testにします。static defers/defer_lifo/runtime registrationの組合せも含みます。

cleanup secondary failure時のexpected diagnosticを決めます。nested blockではinner reverseの後にouter reverseの順になります。unregistered conditional deferを実行しないことを検証します。現在のstatic list policyが違えば、仕様gapを先に解決します。

### AC.5 scope identity

immutable captureはsnapshot、mutable captureはshared slot、parameter shadowはnew slotになることに加え、global/local shadow、match guard false bindings rollback、block scope exitをtestします。assignment immutable偽造artifactをどう扱うかについても、期待動作を決めます。

Rc recursive closureは値を返し、program drop後にcycleが残らないか、あるいは許容するかのpolicyをmemory testで測ります。Closure equalityをlanguageから使わないなら、public exposureを狭めます。

### AC.6 pattern algebra

各patternについてsuccess bindings、failure None、malformed Errを分けます。OR first success、Binding merge、record rest/exact、slice rest/exact、range bound invalid、regex semantics、qualified constructor、active partial/totalをtable/property testにします。

guardがfalseになった後、locals mapだけでなくmutable slot side effectsをどう扱うかも仕様化します。通常、guard effectはrollbackしないため、testで観測結果を固定します。

### AC.7 effect algebra

unhandled→error、resume→perform continuation、normal operation return→handler abort、return clause、nested shadow、outer abort pass-through、argument tuple arity、handler body error/cleanupをtestします。inventory/preflight policyも同じfixtureでassertします。

supportをexperimentalのままにするならtest名/feature optionでunstableを明示します。production execution routingが使用しないことをV10で確認します。

### AC.8 registry completeness

canonical operation metadataからregistered/dispatch/capability/deterministic supportを検査します。unknown ID、known name wrong ID、alias、runtime ID known/unknownをnegative testにします。operation resultがdeclared return shapeと一致するpropertyを可能な範囲で持ちます。

## AD. patch reviewの模擬演習

### AD.1 `max_output_bytes`追加patch

ResourceBudget/Usageへのfield追加、Machineのstdout/stderr append helper、host/println/test eventとの境界、budget diagnostic reasonを確認します。String value allocationとoutput bufferを二重countするかを決めます。既定値、zero、UTF-8 byte vs char、cleanup中のoutputをtestします。

InterpreterOutcome schemaでは、Rust APIのserialize shapeが変わります。execution wrapper/CLI/benchmarkへfieldを出すかを確認します。debug trace detailはoutputではありません。Deny hostでもpure printlnがMachine bufferへ書くなら、capability policyを定めます。

### AD.2 `Sleep` operation追加patch

Normal modeでthread sleepを許すと、cancel/wall safe pointを長時間pollできません。Deterministic modeではvirtual monotonic timeを進めて即時returnし、Denyでは拒否します。capability time、Const profile、duration validation/overflow、trace payload redactionを実装します。

wall budgetをsleep前にremainingと比較し、cancel-aware condvar/parkを使います。benchmarkに実sleepを入れずvirtual scenarioを置きます。operation ID/name registryを同期します。

### AD.3 source breakpoint column追加patch

SourceBreakpointへoptional columnを追加し、line-onlyの旧behaviorをdefaultにします。source_locationのstart/end rangeのどのcolumnでmatchするか（expression spanを含むcolumn全体か、startだけか）を決めます。UTF-8/LSP unitsも明記します。

debug schemaは1-based columnを使います。CLI/editor adapterは0-based UTF-16から変換します。testは同line二expr、日本語前置、column omitted/currentを含みます。path/function scope gapも同時に悪化させません。

### AD.4 regex engine追加patch

new dependencyのsecurity/update、compile cache、flags/Unicode、resource limitをreviewします。pattern compileをload時に行うならExecutableProgramへcompiled objectを持たせ、Debug/Send/Clone要件を確認します。wire patternはshared typeから変更しない可能性があります。

invalid regexをpattern nonmatchへ落とさず、control/type diagnosticにします。現在のcontains behaviorとのcompatibility breakをschema/language versionで扱います。benchmark/fuzzを追加します。

### AD.5 iterative graph DFS patch

深いgraphでnative stack overflowを避けるため、explicit stackにします。white/gray/black stateとiterator positionを保持し、cycle ID/path、O(V+E)の計算量、deterministic orderを維持します。全exprを起点としてdead cycleも検出します。

recursive版とiterative版のproperty equivalenceをrandomなsmall graphで比較し、10万chainをbounded stackでtestします。load memory budgetも設けます。HashMapのindex operatorによるpanicを避けます。

### AD.6 diagnostic stack patch

call_function/closure/handler/active pattern/parser callbackの各boundaryでframeをerrorへ追加する共通guardを作ります。frame pop前にcaptureし、同一frameの重複を避けます。at_exprのprimary locationとstack topの関係を定義します。

control transfer用のprivate diagnosticにはstackを付けず、real errorになったときだけ付けます。cleanupのsecondary errorではcleanup stackとprimary stackの両方を保存します。serialization sizeの上限を置きます。

## AE. 運用上の観測と限界

interpreter versionは`reml-mir-interpreter/0.1`としてoutcomeへ出ます。crate package version 0.1.0、MIR schema 0.2、producer version、target 0.2、benchmark/fuzz output schema 1という複数のversionを区別します。bug reportにはすべて記録します。

### AE.1 logging

crate内で直接loggerへ出力するよりoutcome/traceへ値を返す設計は、埋め込みに向きます。callerがstdout/stderr/diagnostic/traceをどこへ出力するか制御できます。debug controllerだけはchannelで途中eventを送ります。long-runningなprogress eventはありません。

diagnostic messageにfile path/operation name/valueが含まれ得ます。trace redactionだけでlog policyは完了しません。structured fieldごとのclassificationが必要です。

### AE.2 concurrency

ExecutableMirProgramはDebugだが内部HashMap/wireでimmutableなので複数thread参照可能かSend/Sync deriveを確認します。MirWireExpr/JsonValueは通常Send/Syncだがprogram APIが&selfを取ります。MachineはRc/RefCellでthread-local、各runが独立ならparallel run可能です。

DebugControllerはArc/MutexによりSendであり、workerへoptionsをmoveします。HostMode::Normalでprocess environment/filesystemを伴うparallel runを行うと、外部stateが共有されてdeterministicになりません。test event appendも競合します。

### AE.3 caching

load/prelink済みprogramを再利用するとJSON validation costを省けます。programはrun_config/debug/module bindingsを保持しますが、mutable globals/hostは持たないためrun isolationがあります。active pattern maps/functionsもimmutableです。

cache keyにはartifact bytes/hash、interpreter version、MIR schema/targetを含めます。support/preflightのbug fixで同一artifactの受理結果が変わるため、interpreter versionが重要です。V10でcache lifecycleを扱います。

### AE.4 outcome exit status

Int/UInt valueがi32へ収まればその値となり、overflow時にNoneと0のどちらになるかはsourceで確認します。示されたcodeではi32::try_from(...).okなので、overflowするvalueで成功した場合でもexit_statusはNoneになり得ます。その他のvalueは0、Unitも0です。valueとprocess exitを混同しません。

programのpanic/errorではexit_statusがNoneになり、execution wrapperがprocessのnonzeroへ変換する責務があります。entryがBool/Stringを返す場合でも0になります。言語仕様のmain return contractと同期します。

### AE.5 stdout/stderrとdiagnostic

panic messageをstderr Stringへ自動appendせずdiagnosticに置くなら、callerがrenderします。programがpanic前にstdoutを書けばoutcomeに残ります。cleanupもoutputし得ます。error時にbufferをdiscardしません。

deterministic rerunの比較では、diagnostic stack/pathやtraceも含めるかを選びます。absolute debug pathがmachine差を生みます。V08のworkspace-relative normalizationがここへ効きます。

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

最後に、実際のbug reportへ添付できる調査票を示します。artifactについてはMIR schema、producer、target、hash、function/expr数、entry、run config/debug/plugin/externの有無を記録します。load failureなら最初のdiagnostic code/message/function/expr/spanと、JSON decode、compatibility、prelink、preflightのどこで止まったかを書きます。artifact全体を公開できない場合も、headerと問題のあるfunctionからsecretを除去して保存します。

runについてはinterpreter version、profile、HostMode、capability名集合、budget四値、cancel初期値、entry/argumentの型と表示を記録します。Normal hostを使った場合はOS、working directory、environment/fileのうち何を参照したかを書きますが、secret値は記録しません。Deterministicならseed、virtual time、mapのkey集合とcontent hashを残します。

outcomeについてはvalue、exit、diagnostic、usage、stdout/stderr長、trace件数/末尾event、breakpoint件数を記録します。traceがmaxへ達したかを現fieldだけで判定できなければ、その限界も書きます。debug controllerを使った場合はstop reason、resume action、workerが待機した時間、receiver/controller lifecycleを記録します。

resource障害では、stepsがどのexpr入口でlimitを越えたか、call depthがentry/module binding/closure/active/effectのどこか、allocationがどのMirValueか、wall timeが長い1つのnode operationによるものかを切り分けます。cancelではflagをsetした時刻と次のsafe point、cleanup eventを照合します。allocation_bytesをRSSとして報告しません。

意味障害では、actual MirValue variant、expr.ty、operation name/ID、pattern variant/bindings、Flow、frame/local/global slotを記録します。mutable captureならRc identityをdebug instrumentationで比較し、名前/表示値だけで判断しません。constructorはfull qualified nameと末尾名を両方記録します。

再現手順はloaderだけ、run without debug、run with trace、run with breakpointの順に最小化します。debugを外しても再現するならsemantic/resource、debug時だけならsnapshot/controller/stepを疑います。HostModeをDeterministic/Denyへ変え、host依存を切り離します。budgetを十分大きくしても再現するかを確認しますが、unsupported/authorityを緩めて通すことはしません。

修正後は元の最小fixtureをunit testまたはintegration testにし、同categoryの隣接boundaryも追加します。loader panicならfuzz corpus、operation driftならregistry completeness、debug deadlockならcontroller lifecycle、resourceならlimit-1/limit/limit+1、patternならsuccess/failure/malformedの三値を置きます。benchmarkの数値が変わる修正では、意味のcorrectness testを先に通し、その後にsteps/allocation/p50/p95の差を解釈します。

この調査票はsourceを読まずに埋めるchecklistではありません。各欄が`ExecutableMirProgram`、`Machine`、`InterpreterOptions`、`InterpreterOutcome`のどのfield/symbolに対応するかを確認するための索引です。空欄があれば観測API不足として改善候補になります。

### Static Traits v1追補: logical witness実行

MIR interpreterはdictionary tagをsource名やcandidate順から推測せず、frontendが確定したdictionary referenceとimplementation slotを実行します。outcomeの`reml.execution-trait-witness-audit/1` eventは、spanを除き、logical slot、impl identity、requirements、型、nested witnessをhash化します。AOTと同じeventを比較することで、別implを使いながらexit値が偶然一致する回帰を検出します。
