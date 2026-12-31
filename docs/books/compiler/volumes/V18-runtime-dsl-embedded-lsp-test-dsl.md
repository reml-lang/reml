# Remlコンパイラ・ソースコード完全解説 V18

## runtime DSL・embedded LSP・test DSL

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

> **2026年12月の変更。** アクター、組み込みの LSP、試験用 DSLは、標準ライブラリを三層に分けたときに外しました。該当する節は、当時のソースの解説として残しています。現在の公開 API は [標準ライブラリの保守](../../../../libraries/std/maintenance.md) を参照してください。

## 0. 「DSL runtime」はDSL言語処理系そのものではない

`runtime/src/dsl/`というdirectory名を見て、ここにSQLや正規表現のlexer、parser、AST、interpreterが揃っていると考えると、最初の一歩からsourceを読み違えます。本巻でいうruntime DSLは、actor、GC、object dispatch、small VMという「言語を実行するための機構」を、generated codeや埋込みDSL実装が呼べる小さなRust APIへまとめたfacadeです。個々のDSLの構文を理解するのではなく、すでに構成された値、callback、命令、method tableを実行環境へ橋渡しします。

facadeとは、複数の内部componentを一つの入口から見せる表面をいいます。便利な表面には二つの危険があります。第一に、短い型名が背後の所有権やblockingを隠します。第二に、`Gc`、`Actor`、`Vm`という大きな概念の名前が、その教科書的な完全実装まで含むように読めます。本巻では名前から意味を補わず、sourceにあるstateとbranchだけから保証を組み立てます。`Gc::alloc`という綴りがあっても、値をheapに保存しているかは別に確認します。`Actor::spawn`があっても、専用threadが生まれるとは限りません。

```mermaid
flowchart LR
    S["generated code / embedded DSL"] --> F["runtime facade"]
    F --> A["actor callbacks"]
    F --> G["GC metadata"]
    F --> O["object method table"]
    F --> V["VM operation callback"]
    F --> D["audit / diagnostic"]
```

この図の矢印はsource textからASTへのcompiler pipelineではありません。callerがすでに持っている実行材料を、runtime-owned containerやcallbackへ渡す経路です。したがって読む順序もparserとは異なります。公開関数名より先に、保存されるfield、clone時に共有される`Arc`、process-wide global、panicを捕捉する境界、捕捉しない境界を確認します。

### 0.1 walkthrough 1: object DSLを置く場所
<!-- walkthrough -->

ある埋込みDSLが`user.name`をobject methodとして評価するとします。DSLのsourceをtokenizeする責務は前巻のruntime parserにあります。`name`をどのfunction pointerへ解決するかは本巻のobject dispatchにあります。二つは組み合わせられますが、`dsl/object.rs`自身は文字列`user.name`を解析しません。入力、開始state、実行symbol、出力ownerを分離すればdirectory名に引かれません。

### 0.2 walkthrough 2: 大きな名前を小さく読む
<!-- walkthrough -->

`GcStrategy::MarkAndSweep`を選びます。開始stateは空の`GcHeap`です。sourceが分岐に使うstrategyは監査payloadの値で、mark graphを走査するbranchはありません。出力はmetadata handleであり、入力値の参照ではありません。「MarkAndSweepというvariantがある」から「mark-and-sweep collectorが実装済み」へ飛躍しないことが本巻の読法です。

### 0.3 walkthrough 3: facadeの成功を定義する
<!-- walkthrough -->

`Vm::run`が`Ok`を返したとき、保証されるのはstep loopが命令範囲外へ到達したことです。各命令が意味的に正しい、IPがruntimeによって自動増分された、budget内だった、という保証はありません。成功型だけでなく、誰が進捗を作ったかまで答えて初めてsource-level理解になります。

## 1. 十target・九anchor・三つのconsumer層

本巻の直接対象は十file、合計5,132行です。`dsl/mod.rs`、actor、GC、object、VMが実行facadeを構成し、`lsp/mod.rs`、derive、embeddedが解析結果のtooling projectionを構成し、`test/mod.rs`と`test/dsl/mod.rs`が確認用facadeを構成します。三群は独立した便利APIの寄せ集めではありません。parserが集めたmetadataをLSPへ投影し、そのparserをtest DSLで検証し、実行結果をaudit eventやdiagnosticとして観測するというconsumer chainを作ります。

```mermaid
flowchart TB
    P["runtime parser / V17"] --> L["derive + embedded LSP"]
    P --> T["parser test DSL"]
    X["DSL generated values"] --> R["actor / GC / object / VM"]
    R --> A["audit payload"]
    T --> E["test event + diagnostic"]
    L --> C["editor consumer"]
```

九つのanchorは章題ではなく、障害からsourceへ戻るための座標です。facade/audit/diagnostic、actor mailbox/supervision、GC handle/root/collection、object dispatch/cache、VM step/trace/progress、LSP diagnostic/JSON-RPC、derive/embedded route、snapshot/fuzz/event、parser expectation/goldenを置きます。たとえば「editorのseverityがおかしい」という症状はLSP anchorへ、「同じshapeの別objectが誤methodを呼ぶ」はobject cache anchorへ戻します。

三つのconsumer層も区別します。Rust callerはgeneric型、`Arc`、trait objectを直接扱います。Reml標準library facadeはgenerated codeからexport symbolを通じて値を変換します。editorやtest runnerはJSON、global buffer、fixture fileという外部表現を扱います。同名の機能でもlaneが異なれば型安全性、lifetime、errorの欠落点が異なります。

### 1.1 walkthrough 4: `test_parser`のconsumer
<!-- walkthrough -->

Rust integration testが`test_parser(parser, cases)`を呼びます。入力parserは前巻の`Parser<T>`、開始stateは各caseのsourceから作るdefault run、出力ownerは`TestResult`とprocess-wide event bufferです。compiler frontendのtest harnessではなく、LSP requestを送るtestでもありません。

### 1.2 walkthrough 5: embedded LSPのconsumer
<!-- walkthrough -->

parser combinatorがSQL spanをmetadataへ登録し、`EmbeddedLspRegistry`へrouteを追加します。editorのcursor位置がrouteを解決しますが、registry自身はJSON-RPC transportを持ちません。出力はborrowed `&EmbeddedLspRoute`であり、そのroute内の`LspServer`もcapability recordにすぎません。

### 1.3 walkthrough 6: anchorを横断する
<!-- walkthrough -->

object DSLのparser testが失敗したとします。構文期待値が違うならparser-expectation anchor、method実行でpanicしたならobject-dispatch anchor、失敗eventが見えないならsnapshot/fuzz/events anchorです。一つの「DSL test失敗」をcomponent境界で分解します。

### 現行補足――2026-08-24 RTDTIH実装同期

embedded test DSLはsnapshot/table/fuzzをpublic MIR operationとして実行し、operation identity、row/case count、seed・budget・failure artifactをreportへ返します。embedded LSP値はUTF-16 range、document version、related informationを保持し、public serverは`reml lsp --stdio`で最小lifecycleを完遂します。formatter `reml.formatter/1`はCLI/LSPで共有され、stale sourceへのcode actionまたはRewritePlan適用を拒否します。

## 2. 値、handle、metadata、projectionを区別する

本巻のsourceを貫く最も重要な問いは「その型が何を表すか」です。`GcRef<T>`は`T`を読む参照ではなく、heap IDと整数handleを持つmetadata tokenです。`ObjectHandle<Payload>`はpayloadを実際に所有します。`DeriveModel`はparserを実行する機械ではなく、実行で蓄積したmetadataのprojectionです。`LspServer`はsocket serverではなくcapability値です。同じhandleやserverという語でも実体は違います。

値は業務的内容そのもの、handleは別ownerの対象を識別する小さな値、metadataは実行を説明する付随情報、projectionは一つの内部表現をconsumer向けに選択・変換したもの、と定義します。この四分類を使うと、APIの不足を正確に言えます。`GcRef<T>`に`Deref`がないのは値への参照でないからです。LSP diagnosticにnotesが出ないのはGuardDiagnosticからのprojectionで落としているからです。

```mermaid
flowchart LR
    VAL["value: payload / source"] --> OWN["owner"]
    H["handle: heap_id + id"] --> OWN
    META["metadata: rules / spans / audit"] --> PROJ["projection"]
    PROJ --> JSON["LSP JSON / test event"]
    OWN -.not implied.-> H
```

この区別はperformanceにも関係します。値をcloneするのか、Arcをcloneするのか、整数handleだけをcopyするのかでcostが違います。さらに安全性にも関係します。handleが残っていてもowner側entryがcollect済みならstaleです。projectionが成功しても元のdiagnostic情報を完全保存しているとは限りません。

### 2.1 walkthrough 7: `GcRef<String>`
<!-- walkthrough -->

`Gc::alloc(scope, String::from("abc"))`へ入ります。`size_of_val`でsizeを測りmetadata entryを挿入しますが、String値をentryへ移しません。関数終了時に入力Stringはdropされます。返る`GcRef<String>`はtype markerを持つものの、`"abc"`を取り出せません。型引数をstorageの証拠にしません。

### 2.2 walkthrough 8: `LspServer::new`
<!-- walkthrough -->

開始値はdefault capabilityで、constructorはそれを包みます。port、stream、request queue、threadは作られません。`server.capabilities()`を読むことはできますが、`listen()`はありません。名前を「LSP向け設定値」と読み替えるとsource surfaceと一致します。

### 2.3 walkthrough 9: diagnostic projection
<!-- walkthrough -->

内部GuardDiagnosticがcode、message、severity、notes、extensionsを持ちます。`to_lsp`はcode、message、severity、指定rangeを新しい値へ写します。notesとextensionsは出力にありません。変換成功は情報保存の同義語ではありません。

## 3. 共通`DslError`と個別domain error

`dsl/mod.rs`は`DslErrorKind`として`NotImplemented`、`InvalidArgument`、`RuntimeFailure`を持ち、安定したdiagnostic codeへ対応づけます。しかしactorは`ActorError`、GCは`GcError`、objectは`DispatchError`、VMは`VmError`という個別errorを持ちます。共通型が再exportされているからといって、全操作が`DslError`へ正規化されるわけではありません。facadeのerror taxonomyは二層です。

domain errorはcomponent固有の失敗語彙を保てます。actorならmailbox closedやhandler failure、objectならmethod not found、VMならinvalid instructionやhaltを表せます。一方、consumerが全componentを一つのdiagnostic pipelineへ流すなら共通分類が欲しいです。現sourceは共通`DslError`を提供しつつ、自動変換や単一return typeを強制しません。callerがどちらを採用するかを決めます。

```mermaid
flowchart TB
    CALL["facade caller"] --> DE["DslError"]
    CALL --> AE["ActorError"]
    CALL --> GE["GcError"]
    CALL --> OE["DispatchError"]
    CALL --> VE["VmError"]
    DE --> DG["GuardDiagnostic"]
    AE --> DA["component diagnostic"]
    GE --> DA
    OE --> DA
    VE --> DA
```

diagnostic codeは人間向けmessageとは別の機械契約です。同じmessage文面が改善されてもcodeが安定すればtestやeditorは分類を続けられます。ただしobjectの`MethodNotFound`と`ArityMismatch`が同じdispatch failed codeへ畳まれるように、domain kindより粗いprojectionもあります。どの粒度が失われるかを変換関数で確認します。

### 3.1 walkthrough 10: NotImplemented
<!-- walkthrough -->

callerが未実装operationを`DslErrorKind::NotImplemented`で返します。diagnosticへ変換すると安定codeを持ちますが、actorのsupervision未使用が自動でこのerrorになるわけではありません。未使用argumentは黙って成功する経路であり、共通kindの存在は未実装検出を保証しません。

### 3.2 walkthrough 11: method not found
<!-- walkthrough -->

`Object::call`がlocalとparentを探してもmethodが見つかりません。返り値は`DispatchError`で、`DslError`ではありません。consumerが共通errorだけをmatchしていれば取りこぼします。開始APIのsignatureからerror familyを追う必要があります。

### 3.3 walkthrough 12: arity mismatch
<!-- walkthrough -->

`ArityMismatch` variantは定義されていますが、`Object::call`はargument数をmethod signatureと比較しません。このvariantは、method functionが自ら返したときにだけ現れます。enum variantの存在とfacade側のvalidationの存在を区別します。

## 4. process-wide audit hookと観測境界

<a id="runtime-dsl-facade-audit-diagnostic"></a>

auditは操作の成否とは別に「何が起きたか」を外へ通知する観測経路です。`dsl/mod.rs`はobject dispatch、GC allocation/root/release、actor mailbox、VM executionのevent kind定数と`AuditPayload`を定義します。payload constructorは`event.kind`を必ず挿入するため、consumerはcomponentごとの追加fieldより先に共通分類を読めます。

hookはprocess-wideな`OnceCell<DslAuditHook>`に置かれます。一度設定したら二度目は失敗し、reset APIはありません。testごとにhookを交換する設計ではなく、process lifecycleで一つを所有する設計です。parallel test、library embedding、plugin reloadではこのglobal lifetimeが重要になります。

```mermaid
sequenceDiagram
    participant C as Caller
    participant F as DSL facade
    participant H as OnceCell hook
    participant D as Domain operation
    C->>F: operation
    F->>H: emit(payload)
    F->>D: continue / invoke
    D-->>C: result
```

`emit_audit`はhook callbackを直接呼びます。`catch_unwind`で囲まないため、hookがpanicすればdomain operationまでunwindします。これは「観測は本処理に影響しない」という一般的な期待とは異なります。さらにemitの位置もcomponentごとに違います。objectはmethod解決前、VMはoperation実行前、GC pinはlock更新の成否とは独立してemitし得ます。eventを成功記録と読むのではなく、source上の発火点を読みます。

actor mailbox用の定数が存在しても、対象actor/async bridgeのsend/receive経路にemit callは見当たりません。定数は観測実装の予約であって証拠ではありません。監査coverageは「定数一覧」ではなくcall site一覧で判断します。

### 4.1 walkthrough 13: hook未設定
<!-- walkthrough -->

process開始後にhookを設定せずobject callを行います。`emit_audit`は何も呼ばず、dispatch自体は続きます。audit consumer不在をdomain errorにするfail-closed設計ではありません。

### 4.2 walkthrough 14: 二重設定
<!-- walkthrough -->

test Aがhookを設定し、test Bが別のhookを設定します。二度目のsetterは既存のglobalを上書きしません。test Bで自分のcallbackが呼ばれると仮定すると誤ります。test processを共有するなら、一つのcollectorからcaseごとに分配する必要があります。

### 4.3 walkthrough 15: hook panic
<!-- walkthrough -->

VM stepはtraceの後、operation実行前にauditをemitします。hookがpanicするとexec callbackを囲う`catch_unwind`へ到達しないため、`VmErrorKind::RuntimeFailure`には変換されません。panic containmentの境界は「step全体」ではなくexec callだけです。

### 4.4 walkthrough 16: eventは成功証明でない
<!-- walkthrough -->

object dispatch eventが記録された直後にmethod lookupが失敗します。eventは「call attempt」を示し、成功したmethod invocationを示しません。成功率を測るならreturn result側とのcorrelationが必要です。

## 5. `ActorDefinition`とpanic containment

<a id="runtime-dsl-actor-mailbox-supervision"></a>

actor modelは一般に、独立したactorがmailboxからmessageを一つずつ受け、private stateを更新する並行modelを指します。Reml runtimeの`ActorDefinition<Message>`はそのうちmessage handlerの定義部分です。fieldは`Arc<dyn Fn(Message) -> ActorResult<()> + Send + Sync>`で、cloneしたdefinitionは同じcallbackを共有します。state fieldやworker loopはこの型にはありません。

`handle`はcallbackを`catch_unwind(AssertUnwindSafe(...))`で囲みます。callbackが`Err`を返せばその`ActorError`をそのまま返し、panicすればruntime failureへ変換します。この境界によりhandlerのpanicはcaller threadを越えてunwindしません。ただし`AssertUnwindSafe`はcallback stateが本当にpanic後も安全だと証明するものではありません。compilerへ「この境界をunwind safeとして扱う」と宣言しているだけです。

```mermaid
flowchart LR
    M["Message"] --> H["ActorDefinition::handle"]
    H --> C["catch_unwind"]
    C -->|"Ok(Ok)"| S["success"]
    C -->|"Ok(Err)"| E["ActorError passthrough"]
    C -->|panic| R["RuntimeFailure"]
```

handlerは`Fn`であり、直接のmutable receiverを持ちません。状態が必要ならcallbackが`Arc<Mutex<State>>`等をcaptureします。definitionのcloneとstate sharingはcallerのcapture設計に依存します。actor facadeが自動でstate isolationを作るわけではありません。

### 5.1 walkthrough 17: 成功handler
<!-- walkthrough -->

handlerが整数をcollectorへ追加して`Ok(())`を返します。`handle(3)`はcallbackを同期実行し、追加完了後にreturnします。将来の実行のためにworkerへenqueueしただけの非同期成功ではありません。

### 5.2 walkthrough 18: domain error
<!-- walkthrough -->

handlerがmessageをvalidationし、`ActorErrorKind::HandlerFailed`を返します。catch結果は`Ok(Err(error))`で、元のerrorが保持されます。panic用のmessageへ一律に変換されません。

### 5.3 walkthrough 19: panic後のcapture
<!-- walkthrough -->

handlerがMutex内のstateを書き換える途中でpanicします。outer `handle`はActorErrorへ変換しますが、Mutexはpoisonされ得ます。次のmessageが正常に処理できることまでは保証しません。panic containmentとstate recoveryは別問題です。

### 5.4 walkthrough 20: clone
<!-- walkthrough -->

definitionを二つcloneして別のsystemへ渡します。Arc callbackは共有されるため、captureしたatomic counterも共有されます。cloneがactor instance stateのdeep copyを作ると考えてはいけません。

### 現行補足――RACPEH現行版追補: actor callback・mailbox境界

<!-- book-anchor:racpeh-v18-actor-callback-mailbox -->

公開MIR actor sliceはin-memory system、spawn_actor、tell、ask、ask_withを実行します。spawnはinitとhandlerを保存し、各messageでhandlerを一度だけ呼び出します。askは同型reply、ask_withはdecoder一回評価を保証します。mailbox/channelは正のcapacity、identity codec、FIFO、full、empty-open、closed-emptyを別状態にします。

このsliceはsupervision全体ではありません。link、monitor、distributed transport、任意reply protocolは再開条件付きdeferredです。native C callback bridgeはcallbackを破棄した成功を返さず明示Errにする一方、Rust direct actor ownerのnarrow APIとは区別します。教材はhandler出力3回とchannel lifecycleを公開reportで固定します。

## 6. `MailboxBridge`のArc callback

`MailboxBridge<Message>`はsend callbackとreceive callbackを一組にします。どちらもArc内trait objectで、cloneしたbridgeは同じendpoint implementationを共有します。bridgeはqueue storageそのものを型として固定しません。in-memory channel、network transport、test doubleを同じ表面へ接続できます。

この抽象化の代価は、callback内部のblocking、ordering、panic、delivery保証が型から見えないことです。`send`も`receive`もcallbackを直接呼び、bridge method自身はpanicをcatchしません。return typeが`ActorResult`でも「全失敗がResultになる」とは言えません。Resultとして返るのは、callbackが規約を守ってErrを返す場合だけです。

```mermaid
flowchart TB
    MB["MailboxBridge<Message>"] --> S["Arc send callback"]
    MB --> R["Arc receive callback"]
    S --> Q1["in-memory channel"]
    S --> Q2["custom transport"]
    R --> Q1
    R --> Q2
```

sendがMessageを値で受けることも重要です。callbackへ渡した後にcallerは同じ値を使えません。in-memory implementationはhandler実行とqueue格納の双方にmessageが必要なため`Message: Clone`を要求し、先にcloneを作ります。generic bridge全体にはClone制約がなく、具体systemが追加の制約を持ちます。

### 6.1 walkthrough 21: custom send error
<!-- walkthrough -->

send callbackとして、常にmailbox closed errorを返すtest doubleを用います。`bridge.send(message)`はそのErrを返します。ActorDefinition handlerは関与しません。bridgeはdelivery retryを行いません。

### 6.2 walkthrough 22: receive blocking
<!-- walkthrough -->

receive callbackがblocking channelの`recv`を呼びます。queueが空なら`bridge.receive()`を呼んだthreadが停止します。async関数でもpoll-based futureでもありません。名前だけからnon-blocking mailboxを想定しません。

### 6.3 walkthrough 23: callback panic
<!-- walkthrough -->

custom receive callbackがpanicします。`MailboxBridge::receive`にcatch境界はなく、panicはcallerへ伝播します。handler panicを捕捉する`ActorDefinition::handle`の保証をmailbox callbackへ拡張しません。

### 6.4 walkthrough 24: cloneしたreceiver
<!-- walkthrough -->

同じbridgeを二つのthreadへcloneします。具体callbackが一つの`Arc<Mutex<Receiver>>`をcaptureしていれば、両threadは同じreceiver lockを競います。cloneは独立したmailboxを作りません。

### 現行補足――Cycle 3追補: Actor DSLのbackpressureをtest可能な値にする

`ActorSystem::in_memory_with_capacity`はmailbox容量をpublic constructor argumentとして受け、0は1へ正規化します。容量1のfixtureはconsumerを止めて2件送信し、2件目がblockせず`MailboxUnavailable`になること、先に受理した1件が失われないことを確認します。

receive側は専用workerへのrequest/reply protocolになりました。DSLから見える`MailboxBridge`の`send`/`receive` signatureは変わりませんが、内部のownershipは`Arc<Mutex<Receiver>>`から「Receiverを一つのthreadだけが所有する」形へ変わります。抽象APIが同じでも、deadlockとresource上限を理解するにはclosureの背後にあるchannel topologyまで読む必要があります。

## 7. `ActorSystem::in_memory`の同期send→queue

`ActorSystem`はdefinitionと任意のsupervision bridgeを受けてmailboxを返すspawner callbackを所有します。`in_memory`は標準libraryのmulti-producer/single-consumer channelを使う具体実装です。ただし典型的なactor runtimeのようにworker threadがreceiver loopを回すわけではありません。send callbackの中でdefinition handlerを同期実行し、それが成功した後にmessage cloneをchannelへ送ります。

```mermaid
sequenceDiagram
    participant C as Caller thread
    participant S as send callback
    participant H as handler
    participant Q as mpsc queue
    C->>S: send(message)
    S->>S: clone message
    S->>H: handle(original)
    H-->>S: Ok / Err
    S->>Q: enqueue(clone) only on Ok
    Q-->>S: send result
    S-->>C: ActorResult
```

順序が意味を決めます。handlerが失敗すればqueueへcopyは入りません。handlerが外部副作用を完了した後でchannel sendがdisconnectにより失敗すれば、callerはErrを受け取りますが、副作用はすでに起きています。atomic transactionではありません。また、queueでreceiveできるmessageは「未処理message」ではなく「同期処理に成功したmessageのcopy」です。一般的なmailboxの直観とは逆です。

senderは`Arc<Mutex<Sender>>`、receiverは`Arc<Mutex<Receiver>>`に包まれます。標準のmpsc Sender自体はclone可能ですが、ここでは一つのSenderをMutexで共有するためsendがserializeされます。receiverもcloneしたbridge間で一つのlockを共有します。

### 7.1 walkthrough 25: 正常send
<!-- walkthrough -->

message `42`を送ります。まず`42`のcloneを保持し、handlerがoriginalの`42`を同期処理します。成功後にcloneがqueueへ入ります。sendがreturnした時点でhandlerのside effectは完了しており、後のreceiveは42を観測します。

### 7.2 walkthrough 26: handler error
<!-- walkthrough -->

handlerが負数を拒否します。`send(-1)`はhandler errorを返し、queue send branchへ進みません。後からreceiveしても-1は入っていません。delivery前のvalidationというより、処理済みcopyのrecord queueと読む方がsourceに近いです。

### 7.3 walkthrough 27: handler panic
<!-- walkthrough -->

handlerがpanicします。`ActorDefinition::handle`がそれをRuntimeFailureへ変換し、in-memory send callbackは早期returnします。message cloneはlocalでdropされ、queueへ入りません。

### 7.4 walkthrough 28: receiver drop後
<!-- walkthrough -->

receiver側endpointがdropされた後にsendします。handlerは先に実行され得ます。その後、channel sendがdisconnect errorとなります。返されたErrだけを見て「何も実行されなかった」とみなしてrollbackしてはいけません。

### 7.5 walkthrough 29: 並行send
<!-- walkthrough -->

2つのthreadがclone bridgeからsendします。sender Mutexの取得順にhandler実行とqueue送信が直列化されます。handler実行中もsender lockを保持するsourceなら、長いhandlerは他のsendを止めます。actorごとの専用schedulerではなく、lock orderingで順序が決まります。

## 8. blocking receive・poison・disconnect

in-memory receive callbackはreceiver Mutexをlockし、標準mpscのblocking `recv`を呼び出します。empty queueとdisconnected queueは異なります。senderが生存していてqueueがemptyなら待機し、全senderが失われればdisconnect errorを返します。timeout parameter、cancellation token、try-receive APIはこのbridge surfaceにはありません。

```mermaid
stateDiagram-v2
    [*] --> LockReceiver
    LockReceiver --> PoisonError: mutex poisoned
    LockReceiver --> Waiting: queue empty + sender alive
    LockReceiver --> Message: queued value
    Waiting --> Message: send arrives
    Waiting --> Disconnected: all senders dropped
    Message --> [*]
```

Mutex poisonは別のthreadがlock保持中にpanicした印です。sourceはlock errorをActorErrorへ変換するため、通常のcallback panicとは違い、Result laneへ入ります。ただしpoisonをrecoverして継続する設計ではありません。receive lockはblocking中ずっと保持されるので、別のcloneから2つ目のreceiveを呼ぶthreadはchannelではなくMutex取得で待ちます。

この構造はbackpressureを明示しません。channelはunbounded standard channelであり、send速度がreceiveより速くても容量errorになりません。もっとも、handlerをsend時に同期実行するため、処理cost自体がsend側の自然な抑制になります。queueには処理済みcopyが蓄積されるため、consumerが読まなければmemoryは増え得ます。

### 8.1 walkthrough 30: empty receive
<!-- walkthrough -->

sender endpointが生存し、queueが空です。receive callerはすぐには結果を得られず、blockingします。testで同一threadからreceiveしてからsendする順序にするとdeadlockするため、sendを先にするか別のthreadを使います。

### 8.2 walkthrough 31: 二receiver
<!-- walkthrough -->

receiver bridgeをcloneし、Aがempty queueで`recv`を待機します。Aはreceiver Mutexを保持するため、Bはlock取得で待ちます。messageが1件届くとAが受け取ってlockを解放し、その後Bがqueueの状態を確認します。公平性は保証されません。

### 8.3 walkthrough 32: poison
<!-- walkthrough -->

custom instrumentationがreceiver lock保持中にpanicさせたと仮定します。次回のlockはpoison errorになります。sourceは内部valueを`into_inner`で回復せず、ActorErrorを返します。global test bufferのpoison recoveryとはpolicyが違います。

### 8.4 walkthrough 33: unbounded queue
<!-- walkthrough -->

handlerが軽く、100万件sendしてreceiveしません。容量parameterがないため、sendはqueue fullを返しません。message cloneのmemoryがqueueに残ります。facadeの簡潔さとresource budgetの不在を同時に記録します。

## 9. supervision値と`std.concurrency` owner

`Actor::spawn`はdefinitionとoptionalなsupervision bridgeを`ActorSystem::spawn`へ渡します。custom spawnerならsupervisionを解釈できますが、`ActorSystem::in_memory`のclosureは受け取った値を使用しません。supervisor callbackを渡した事実だけでは監督が有効になりません。これは、引数が型には存在するものの具体implementationがsemanticを持たない代表例です。

supervisionとは、子actorの失敗を観測し、restart、stop、escalate等の方針を適用する仕組みです。本sourceのbridgeは将来の実行基盤へ渡す拡張点を提供しますが、in-memory systemはhandler errorをsend callerへ返すだけです。子のlifecycle、restart counter、mailbox replayはありません。

```mermaid
flowchart LR
    A["Actor::spawn"] --> S["ActorSystem spawner"]
    D["ActorDefinition"] --> S
    SUP["Option<SupervisionBridge>"] --> S
    S -->|custom system| USE["may apply policy"]
    S -->|in_memory| IGN["argument unused"]
```

隣接ownerの`std_concurrency_runtime`はActorを標準libraryの表面へ接続します。link/monitorのような公開operationがruntime supportを欠く場合、黙って成功せずfail closedする設計があります。この差も重要です。in-memory supervisionは黙って未使用のままになり、link/monitorはunsupportedを返します。未実装機能のpolicyはcomponent全体で一様ではありません。

### 9.1 walkthrough 34: supervisionを渡す
<!-- walkthrough -->

restart callbackを持つbridgeをin-memory spawnへ渡します。spawnは成功してmailboxを返します。後でhandlerがErrを返してもrestart callbackは呼ばれません。開始argumentが消費されたことと、方針が適用されたこととは区別します。

### 9.2 walkthrough 35: custom system
<!-- walkthrough -->

`ActorSystem::new`へcustom spawnerを渡し、optionalなsupervisionを明示的にmatchします。この場合はcaller implementationが監督を実現できます。facadeが禁止しているのではなく、default implementationが実装していないだけです。

### 9.3 walkthrough 36: linkのfail closed
<!-- walkthrough -->

標準library側から未対応のlinkを要求します。adjacent runtimeはunsupported errorを返すため、programは結び付いたふりをして続行しません。supervisionが無視される点との非対称性は、障害診断でoperationごとのsourceを読む理由になります。

### 9.4 walkthrough 37: ownerを言い分ける
<!-- walkthrough -->

handler callbackのownerはActorDefinition、spawn strategyのownerはActorSystem、標準library exportのownerは`std_concurrency_runtime`、message queue storageのownerはin-memory closureがcaptureするchannelです。「actor moduleが全部所有する」とまとめません。

## 10. `GcStrategy`と「最小GC」の意味

<a id="runtime-dsl-gc-handle-root-collection"></a>

GC（garbage collection）は、programから到達不能になった値のstorageを自動回収する仕組みです。代表的な方式にはarena一括解放、reference count、mark-and-sweepがあります。`gc.rs`はこの3つを`GcStrategy` enumとして持ちますが、実行algorithmをstrategy別に切り替えません。いずれも同じentry map、root count、collection branchを使い、strategyはheap metadataとaudit payloadへ残ります。

したがって、source commentの「最小GC」は、完全なmemory managerの小型版ではなく、allocation/root/release lifecycleをhandle metadataとして模擬するfacadeと読むべきです。このAPIはgenerated DSLがGC-like protocolを組み立てる足場や監査点にはなりますが、Rust heap上の`T`を移動、trace、dropするcollectorではありません。

```mermaid
flowchart TB
    S["GcStrategy"] --> A["Arena label"]
    S --> R["RefCount label"]
    S --> M["MarkAndSweep label"]
    A --> C["same GcState algorithm"]
    R --> C
    M --> C
    C --> AU["strategy in audit payload"]
```

名前とalgorithmを検証するには、variantをmatchして異なるdata structureやcollection procedureへ入る箇所を探します。本sourceにはそのbranchがありません。仕様やdocumentationで「選択可能」と書く場合も、現状は観測labelの選択可能性に限定して述べる必要があります。

### 10.1 walkthrough 38: Arena
<!-- walkthrough -->

Arena strategyのheapへ2つのentryをallocし、1つをrootにします。collectはroot_countが0のentryだけを消します。arena全体をscope末尾で一括解放するbranchではありません。variant名よりpredicateを読みます。

### 10.2 walkthrough 39: RefCount
<!-- walkthrough -->

RefCount strategyでも、handleのclone自体はcountを増やしません。`GcRef<T>`を十個copyしてもentryのroot_countは変わらず、`Gc::pin`だけが増やします。一般的なsmart pointerのstrong countと同一ではありません。

### 10.3 walkthrough 40: MarkAndSweep
<!-- walkthrough -->

object graph A→Bを値として渡しても、sourceはedgeを保存しません。mark phaseが参照を辿れません。root_countが0か否かだけでentryを残すか判定するため、tracing collectorである保証はありません。

## 11. `GcHeap`・`GcRef`・`GcState`の所有図

`GcHeap`はstrategy、process内で付与されるheap ID、heap内handleを発行するatomic counter、`Arc<Mutex<GcState>>`を持ちます。cloneすると同じstateと同じcountersを共有します。heap IDはprocess-wide atomicからRelaxed orderingで採番されます。ここでのRelaxedは一意なfetch-addには足りますが、他のmemoryとのsynchronizationは表しません。

`GcState`はhandleから`GcEntry`へのmapとroot handleのsetを持ちます。entryはroot countとbyte sizeだけを持ちます。`GcRef<T>`はheap ID、handle、`PhantomData<T>`で構成されます。PhantomDataは型checkerへ「このhandleはT用」と伝えますが、runtimeではTを格納しません。

```mermaid
flowchart LR
    H["GcHeap clone"] --> ST["Arc<Mutex<GcState>>"]
    H --> HID["heap_id"]
    H --> NEXT["next handle AtomicU64"]
    ST --> MAP["entries: handle -> root_count + bytes"]
    ST --> ROOTS["roots: HashSet handle"]
    REF["GcRef<T>"] --> HID
    REF --> ID["handle"]
    REF --> PH["PhantomData<T>"]
```

ownerを三段に分けます。Rust入力値の所有権はalloc callへ移り、値は直後にdropされます。metadata entryのownerはGcState mapです。handle tokenのownerはcallerで、copy/cloneできます。これらのlifetimeは連動しません。entryをcollectしても既存のhandle tokenは無効化されず、入力値はentryよりずっと前に消えています。

rootsのHashSetとroot_countは似た情報を二重に持ちます。setは少なくとも一つpinされたhandleを表せますが、duplicate pin数はcountにしかありません。sourceではcollection predicateがroot_countを参照し、scope dropもcountを減らすため、setは補助metadataとなります。二つの表現の整合性はlock内の更新に依存します。

### 11.1 walkthrough 41: heap clone
<!-- walkthrough -->

heap AをBへcloneし、Aでalloc、Bでcollectします。両者は同じArc stateを共有するため、BのcollectはAで作ったentryを対象にします。cloneを独立したgenerationとは見なしません。

### 11.2 walkthrough 42: heap ID
<!-- walkthrough -->

別々に`Gc::heap`を二回呼びます。strategyが同じでもheap IDは異なります。handle番号1が双方に存在し得るため、`GcRef`比較やpin validationにはheap IDも必要です。

### 11.3 walkthrough 43: handleの型marker
<!-- walkthrough -->

`GcRef<String>`はPhantomDataにより通常のsafe APIで`GcRef<Vec<u8>>`へ自動変換されません。しかしruntime storageがString layoutを持つわけではありません。compile-time labelとruntime storageを混同しません。

### 11.4 walkthrough 44: stale token
<!-- walkthrough -->

rootにせずcollectしたentryのGcRefをlocalに残します。collect後も整数fieldは読めます。lookup/deref APIがないためerrorにもなりません。tokenの存在はentry生存の証明ではありません。

## 12. `alloc`が値を保持しないこと

`Gc::alloc(scope, value)`の核心は、`value`を受け取り`size_of_val(&value)`を計算した後、mapへ`GcEntry { root_count, bytes }`だけを挿入する点にあります。`Box<T>`、`Arc<T>`、`Any`、raw pointerのいずれにも値を移しません。関数を抜けるとlocal valueがdropされます。これは表面的なAPI名から最も誤認しやすい事実です。

```rust
// 意味を保った概略。実値ではなくmetadataだけが残る。
let bytes = std::mem::size_of_val(&value);
state.entries.insert(handle, GcEntry { root_count: 0, bytes });
// value is dropped at function exit
```

`size_of_val`が測るのはstack representationのsizeです。Stringなら通常はpointer/length/capacity相当で、heap allocationされた文字列bytesの長さではありません。Vec、Box、trait objectでも「保有memory総量」を返すわけではありません。auditのbytesをmemory profilerの正確なallocation sizeとして扱えません。

scope引数も値保存には使われません。allocはheapをscopeから辿るなどしてhandleを発行しますが、返したhandleを自動でroot登録するわけではありません。callerがpinしなければ次のcollectでentry metadataは消えます。allocationとrootingは明示的に分かれます。

### 12.1 walkthrough 45: Drop observer
<!-- walkthrough -->

Drop実装がcounterを増やすProbeをallocへ渡します。関数return直後にcounterが増えます。collect時ではありません。これが値をheapに保存しない動的証拠になります。

### 12.2 walkthrough 46: String size
<!-- walkthrough -->

百万byteのStringをallocします。entryのbytesはString headerの`size_of_val`であり、百万にはなりません。audit payloadを容量課金に使うなら、別のdeep-size contractが必要です。

### 12.3 walkthrough 47: zero-sized value
<!-- walkthrough -->

unit `()`をallocするとbytesは0でもentryとhandleは作られます。zero byteだからallocation eventがないわけではありません。metadata件数とbytesを別metricにします。

### 12.4 walkthrough 48: alloc lock poison
<!-- walkthrough -->

state Mutexがpoisonされていればallocはdomain errorへ進み、entryを挿入できません。値は関数へmove済みなのでerror return時にdropされます。callerへ値を返すrecovery APIはありません。

## 13. `pin`・`RootScope::drop`・root count

pinは`GcRef<T>`と`RootScope`を受け、scopeを値で返すfluent APIです。heap IDが違う場合、sourceはerrorを返さず更新もしないままscopeを返します。このsilent no-opはcross-heap misuseを検出しません。type Tが合っていてもheap provenanceが違えばrootになりません。

同じheap IDならscopeのroots vectorへhandleをpushし、entryが存在すればroot_countを増やし、roots setへ挿入します。重要なedge caseとして、entryがすでにcollect済みでもvector push自体は起き、auditも発火し得ます。map entryがなければcountは変わりません。audit eventを有効rootの証拠にできません。

```mermaid
flowchart TB
    P["pin(scope, ref)"] --> EQ{"heap_id equal?"}
    EQ -->|no| NO["return scope unchanged"]
    EQ -->|yes| PUSH["push handle to scope.roots"]
    PUSH --> LOCK{"state lock ok?"}
    LOCK -->|yes + entry| INC["root_count++; roots.insert"]
    LOCK -->|yes + missing| MISS["no entry update"]
    LOCK -->|poison| SKIP["skip state update"]
    INC --> AUD["emit root audit"]
    MISS --> AUD
    SKIP --> AUD
```

同じhandleを二回pinするとvectorに二件入り、root_countも二つ増えます。HashSetは一件のままです。RootScopeのDropはvectorを順に走査してcountを一つずつ減らすので、正常系では釣り合います。duplicateを禁止するset semanticsではありません。

Drop中にMutex lockがpoisonされるとcleanupを黙ってskipします。destructorはResultを返せないためpanicせず捨てるpolicyですが、root countが残ってcollectionされないmetadata leakになります。さらにDrop auditもlock成功時の更新に依存します。通常methodとdestructorでerror policyが異なります。

### 13.1 walkthrough 49: 正常pin
<!-- walkthrough -->

新規entryを一度pinします。scopeのvectorにhandleが入り、stateのroot_countは1になり、roots setにもhandleが入ります。scope生存中のcollectはentryを残します。scope drop後にcountは0となり、次のcollectで消せます。

### 13.2 walkthrough 50: 別heap
<!-- walkthrough -->

heap Aのrefをheap Bのscopeへpinします。returnは成功型のscopeで、errorもauditもありません。Aのentryはrootにならず、Bにもentryは増えません。silent no-opを見逃すとuse-after-collect相当の論理bugを作ります。

### 13.3 walkthrough 51: duplicate pin
<!-- walkthrough -->

同じrefを同じscopeへ二回pinします。countは2、vector lengthは2、set lengthは1になります。scope dropは二回decrementして0へ戻します。set sizeからroot countを推測できません。

### 13.4 walkthrough 52: missing entry
<!-- walkthrough -->

refをcollect後にpinします。heap IDは一致するのでscope vectorへ入り、root auditが発火しますが、map entryは復活しません。root operationにresurrection semanticsはありません。

### 13.5 walkthrough 53: poison時pin
<!-- walkthrough -->

state lockがpoisonされます。`if let Ok` branchを外れてstate更新はありませんが、sourceのemitがlock block外ならeventは残ります。Result型で失敗を返さないため、callerはauditと実stateを照合できません。

## 14. `collect`・stale handle・audit

collectはstate lockを取得し、root_countが0のentryを選んでmapから除きます。対応するhandleをroots setからも削除し、release数をaudit payloadへ入れます。生きたRust値のdestructorを呼ぶのではなく、metadata rowを削除するだけです。rooted entryは残り、unrooted entryはstrategyに関係なく消えます。

```mermaid
flowchart LR
    E["entries"] --> F{"root_count == 0"}
    F -->|yes| RM["remove metadata"]
    F -->|no| KEEP["keep metadata"]
    RM --> RS["roots.remove(handle)"]
    RS --> N["released count"]
    N --> AU["release audit"]
```

`collect_if_needed`という名はthresholdやpressure判定を想像させますが、現実装は常に`collect`を呼びます。heap bytes、entry count、time、allocation intervalは計測しません。「needed」のpolicyは将来の拡張点であり、現時点のconditionは無条件です。

collect後もGcRefはcaller側に残ります。generation counterやweak upgradeはありませんが、next_idが単調増加するため、同じheapでhandle番号が再利用されることは通常ありません。しかし、存在check APIもないため、stale handleを明示的に検出できません。長期稼働するprocessでは、整数overflow時の挙動も別の境界条件になります。

### 14.1 walkthrough 54: 全release
<!-- walkthrough -->

三つのentryをallocし、pinしません。collectは三つのmetadataを除き、released=3をauditします。三つの入力値はalloc時にすでにdrop済みなので、ここで三つのdestructorが走るわけではありません。

### 14.2 walkthrough 55: 一部root
<!-- walkthrough -->

三つのentryのうち一つをpinしたscopeを保持します。collectは二つのentryを消し、一つを残します。scopeをdropした後に再collectすれば、残りも消えます。二段階のmetadata lifecycleです。

### 14.3 walkthrough 56: collect_if_needed
<!-- walkthrough -->

allocation直後でentryが一件しかなく、memory pressureがない状態でも、呼び出すとcollectが走ります。unrooted entryは消えます。名前からno-opを期待してはいけません。

### 14.4 walkthrough 57: release audit panic
<!-- walkthrough -->

state更新でentryを除いた後、audit hookがpanicします。callerはunwindを観測しますが、metadata removalはrollbackされません。audit failure前後のatomicityはありません。

### 14.5 walkthrough 58: strategy比較
<!-- walkthrough -->

同じ操作列を三つのstrategyで実行します。entryの残存結果は同じで、auditのstrategy fieldだけが異なります。動的testはalgorithm equivalenceを示し、variant独自の意味論が未実装であることを明確にします。

## 15. `DispatchTable`・`ObjectHandle`とfunction pointer

<a id="runtime-dsl-object-dispatch-cache"></a>

object dispatchはmethod名から実行するfunctionを選ぶ仕組みです。`DispatchTable<Payload>`はkind、name、optional parent、method mapを持ちます。method entryはcapturing closureではなくplain function pointerで、`ObjectHandle<Payload>`と`Vec<Payload>`を受け取ってdispatch resultを返します。この選択により、entryはcopyしやすくcacheへ保存できる反面、method固有のenvironmentをclosure captureできません。

`ObjectHandle<Payload>`はpayloadそのもの、`Arc<DispatchTable<Payload>>`、callerが指定するshape IDを所有します。GC handleと違ってpayloadを実際に保持します。method functionへhandleが値で渡るため、実装signature次第でobjectをconsumeします。`Payload: Clone`等を要求しない基礎型なので、自動的な再利用保証はありません。

```mermaid
flowchart TB
    O["ObjectHandle<Payload>"] --> P["owned payload"]
    O --> T["Arc<DispatchTable>"]
    O --> S["shape_id"]
    T --> K["DispatchKind"]
    T --> N["name"]
    T --> M["HashMap method -> fn pointer"]
    T --> PAR["optional Arc parent"]
```

shape IDはruntimeがtable identityから計算するものではありません。caller-supplied valueであり、cache correctness contractの一部になります。異なるtableへ同じshape IDを付ければ、cache collisionが起き得ます。公開constructorの簡潔さが、invariantの維持をcaller側へ押し出しています。

### 15.1 walkthrough 59: local method
<!-- walkthrough -->

tableへ`name`のfunction pointerを登録し、そのtableとpayloadからobjectを作ります。callはpointerを見つけ、object handleとargsをmoveして実行します。methodはcapture environmentではなく、object payloadからstateを得ます。

### 15.2 walkthrough 60: duplicate method
<!-- walkthrough -->

builderへ同名のmethodを二回登録します。HashMapへのinsertにより、後のpointerが前のpointerを上書きします。duplicate definition errorはありません。source順のshadowing policyをdocumentationへ明記する必要があります。

### 15.3 walkthrough 61: shape ID
<!-- walkthrough -->

同一tableから二つのobjectをshape 7で作ります。cache entryを安全に共有できるのは、table/method resolutionが同じだからです。payload内容はcache keyに不要ですが、table identityが同じであるというinvariantが必要になります。

### 15.4 walkthrough 62: payload ownership
<!-- walkthrough -->

non-Clone payloadをobjectへ入れ、method callへobjectを渡します。method signatureがhandleを値で受けるため、call後に元objectを再使用できるかは`Object::call`の受け方とmethod return設計に依存します。reference receiverのOO modelを自動で想定しません。

## 16. local→parent lookupとclass/prototype

lookupは現在のtableのmethod mapを調べ、なければparentへ再帰します。ClassBuilderのextendとPrototypeBuilderのdelegateはparent fieldを設定する語彙が違うだけで、検索algorithmはどちらもlocal first、parent nextです。`DispatchKind`によってvirtual dispatchとprototype delegationを別のalgorithmへ分けるbranchはありません。

```mermaid
flowchart LR
    C["current table"] --> L{"local method?"}
    L -->|yes| FN["function pointer"]
    L -->|no| P{"parent?"}
    P -->|yes| PL["recursive lookup"]
    P -->|no| NF["MethodNotFound"]
```

local firstなのでoverrideは自然に表せます。parent tableはArcで共有され、childのbuild後もparent value自体はimmutable tableとして扱われます。ただし、builderはparentを複数回設定でき、最後の値で上書きされます。multiple inheritanceやprototype chainの複数delegateはありません。

cycle detectionとdepth budgetがありません。通常のbuilderで自己参照Arcを作るのは簡単ではありませんが、Arc cycleを構成できる経路や将来のunsafe/indirect constructionがあれば、missing method lookupは無限再帰し、stack overflowを起こし得ます。Arc cycle自体もreference count leakになります。source-level解説では「型がArcだからcycle-safe」とは言えません。

### 16.1 walkthrough 63: parent hit
<!-- walkthrough -->

childにmethodがなく、parentにあります。lookupはchildでmissした後にparentのmapを調べ、pointerを返します。methodへ渡るObjectHandleのtableはchildのままなので、実装は呼出対象objectと定義tableを区別できない可能性があります。

### 16.2 walkthrough 64: override
<!-- walkthrough -->

childとparentの双方に同名methodがあります。local hitで再帰せずchild pointerを使います。DispatchKindがClassでもPrototypeでも同じです。

### 16.3 walkthrough 65: missing
<!-- walkthrough -->

chainの終端まで見つからず、`MethodNotFound`を返します。method mapが空でもparentが深ければ、lookup costはchain lengthに比例します。cache miss時のworst caseにdepth上限はありません。

### 16.4 walkthrough 66: cycle
<!-- walkthrough -->

AのparentがB、BのparentがAというgraphでmissing methodを探すと、A→B→Aを繰り返します。visiting setがないためgraceful errorになりません。derive outlineはcycleを切る一方、object lookupは切らないというcomponent間の違いに留意します。

## 17. `MethodCache` key・hit/miss・invalidate

MethodCacheは`(shape_id, method_name)`からfunction pointerへのmapです。table address、DispatchKind、generation、parent chain versionはkeyに入りません。correctnessは、shape IDが「同じdispatch layout」をprocess内で一意に表すという外部invariantに依存します。

```mermaid
flowchart TB
    K["key = shape_id + method"] --> C{"cache hit?"}
    C -->|yes| F["cached fn pointer"]
    C -->|no| L["table lookup"]
    L --> R["record key -> pointer"]
    R --> F
    I["invalidate(table)"] --> ALL["clear all entries"]
```

hitならparent traversalを省けます。miss後にresolved pointerをrecordします。tableがimmutableであれば同一shape内では有効ですが、callerが同じshapeを異なるtableへ再利用すると誤ったpointerを返します。cacheにはObjectHandleのpayload typeがgeneric parameterとして共有されますが、同じPayload型内のtable差は識別しません。

`invalidate`はtable argumentを受け取るものの、そのidentityに対応するentryだけを消さず、map全体をclearします。correctnessの面では安全側ですが、局所性を失います。argument名からselective invalidationを期待しません。tableごとのreverse indexがないため、全clearが単純な実装になります。

### 17.1 walkthrough 67: first miss
<!-- walkthrough -->

shape 1のobjectで`render`を初回callします。cache miss、local/parent lookup、record、invokeの順になります。二回目はtableを辿らずpointerを得ます。

### 17.2 walkthrough 68: same-shape collision
<!-- walkthrough -->

table AとBの双方にshape 9を付け、同名methodへ別々のpointerを割り当てます。Aを先にcallしてcacheすると、次にBをcallしたときにAのpointerがhitし得ます。auditにはtable Bの名前が出ても、実行されるpointerはA由来となります。これは観測と実行が食い違う具体例です。

### 17.3 walkthrough 69: different method
<!-- walkthrough -->

同じshapeでもmethod名が違えばkeyが違います。`get`のcollisionは起こりません。問題はshapeとnameの組が別dispatch chainで同じになる場合です。

### 17.4 walkthrough 70: invalidate
<!-- walkthrough -->

table Aを変更するため、invalidate(A)を呼びます。AだけでなくB、Cのentryも消えます。次のcallは全shapeでmissになります。correctnessは回復しますが、performance cliffを作り得ます。

## 18. `Object::call`のaudit→resolve→invoke

`Object::call`はまずdispatch attemptをauditし、次にcacheを調べ、missならtableをlookupしてrecordし、最後にfunction pointerを実行します。invokeだけは`catch_unwind`で囲まれており、methodのpanicをRuntimeFailureへ変換します。audit hookのpanicとlookupのrecursion overflowは、このinvoke catchの外側です。

```mermaid
sequenceDiagram
    participant C as Caller
    participant A as Audit hook
    participant M as MethodCache
    participant T as DispatchTable
    participant F as Method fn
    C->>A: dispatch attempt
    C->>M: lookup(shape, name)
    alt cache miss
        C->>T: recursive lookup
        C->>M: record pointer
    end
    C->>F: catch_unwind(invoke)
    F-->>C: Result or panic mapping
```

audit payloadにtable名やmethod名が入っていても、cache hitしたpointerのprovenanceを検証しません。same-shape collisionでは、現在のobjectのtableを記録しつつ別table由来のfunctionを呼び得ます。監査情報をsecurity boundaryとするなら、cache keyの強化が必要です。

method functionが返したDispatchErrorはそのまま通ります。panicだけがruntime failureへ変換されます。function pointerへ渡すargsはVecで、call側はarity metadataを知りません。各methodがlengthを検査し、必要ならArityMismatchを構成します。

### 18.1 walkthrough 71: cache hit成功
<!-- walkthrough -->

既にpointerがcacheされています。audit、cache hit、invokeの順に進み、table recursionはありません。auditがhit/missを区別するfieldを持たないなら、consumerだけで性能を復元できません。

### 18.2 walkthrough 72: lookup失敗
<!-- walkthrough -->

auditが発火した後、cache missを経てparentの終端に達し、MethodNotFoundになります。functionは呼ばれません。attempt eventとfailure diagnosticを対にして読みます。

### 18.3 walkthrough 73: method Err
<!-- walkthrough -->

methodがbusiness validationでArityMismatchを返します。catch結果は`Ok(Err(e))`なのでeを返します。panic文言へ変換しません。

### 18.4 walkthrough 74: method panic
<!-- walkthrough -->

method内部でpanicします。invoke catchが捕捉してRuntimeFailureを返します。ただしmethodがlockをpoisonした、副作用を半分実行した、といった状態はrollbackしません。

### 18.5 walkthrough 75: audit panic
<!-- walkthrough -->

最初のaudit hookがpanicします。cacheにもtableにも触れずcallerへunwindします。Object::callがResultを返すsignatureでも、全経路がResult化されてはいません。

## 19. panic・arity・cycle・cache collisionを一枚で読む

object subsystemの危険は独立した四項目ではなく、どの境界がどれを捕捉するかのmatrixで読みます。method panicはResult化されます。arityはcaller/method側の責任であり、自動検査されません。parent cycleはlookupの再帰を止めません。cache collisionは型安全なfunction pointerを返しても、意味的に誤った実装を選びます。

型安全性とsemantic correctnessは別です。Payload型が一致する二つのtableであれば、誤ったcache pointerを呼んでもRustのmemory safety violationにならない可能性が高いです。しかし、結果は別class/prototypeのmethodのものとなります。逆にcycleは、safeなArcだけで構成されていてもresource exhaustionを起こします。safe Rustであることはdomain invariantが守られることを意味しません。

改善案はinvariantのownerに沿って考えます。shape IDをtable builderが一意に発行する、cache keyへ`Arc::as_ptr(table)`またはstable table IDを加える、lookupへvisiting setやdepth budgetを渡す、method metadataへarityを置く、auditへcache hitとresolved table IDを入れる、といった策です。いずれも、単にerror messageを増やすより原因位置に近い対策です。

### 19.1 walkthrough 76: 四失敗の分類
<!-- walkthrough -->

panicはinvoke phase、arityはpre-invoke validationの欠落、cycleはresolve phase、collisionはcache phaseです。症状が同じdispatch failureでも、phaseを特定すれば読むべきfunctionが変わります。

### 19.2 walkthrough 77: depth budget案
<!-- walkthrough -->

lookup(table, method, remaining_depth)とし、0でCycleOrTooDeep errorを返します。完全なcycle検出ではありませんが、stack overflowをbounded errorへ変えられます。共有parent graphを許すならvisiting setと組み合わせます。

### 19.3 walkthrough 78: cache key案
<!-- walkthrough -->

keyを`(table_id, shape_id, method)`にします。同じshape IDを別tableが使っても分離されます。parentに変更の可能性があるならgenerationも必要ですが、現在のtableがimmutableならstable IDで足ります。

### 19.4 walkthrough 79: test設計
<!-- walkthrough -->

同じPayload、同じshape、異なるtable、同じmethod名、異なるreturn値という最小fixtureを作ります。Aをcallした後のBのcallがBの値を返すことをassertします。このtestは、happy path二件よりcache invariantを直接検証します。

## 20. `Bytecode`・`VmState`・`CallFrame`

<a id="runtime-dsl-vm-step-trace-progress"></a>

VM（virtual machine）は、host CPU命令を直接実行する代わりに独自の命令列とmachine stateを解釈する仕組みです。本巻のVM facadeは命令意味論を内蔵しません。generic `Op`の`Bytecode<Op>`、generic `Value`の`VmState<Value>`、そしてcallerが提供するexec callbackを接続するsmall stepping engineです。加算、分岐、call、returnといったopcodeは利用者が定義します。

`Bytecode`は`Vec<Op>`を所有します。`BytecodeBuilder`は`new`、fluentな`emit`、`build`でこのVecを組み立てます。builderはlabel resolution、constant pool、verificationをしません。命令sequenceの型は揃いますが、jump targetやstack effectが正しいかはOp/exec側の契約です。

`VmState<Value>`はvalue stackとcall frame stackを持ちます。`CallFrame`の中心fieldはinstruction pointer、IPです。IPは「次にfetchする命令のindex」と読むのが自然だが、step sourceが自動増分しないため、exec callbackとの共有contractを確認する必要があります。

```mermaid
flowchart TB
    B["BytecodeBuilder<Op>"] --> BC["Bytecode: Vec<Op>"]
    ST["VmState<Value>"] --> VS["value stack"]
    ST --> FS["frames: Vec<CallFrame>"]
    FS --> IP["last frame.ip"]
    BC --> CORE["VmCore"]
    ST --> CORE
    EX["caller exec callback"] --> CORE
```

generic設計は再利用性を高める一方、VM coreだけではstack underflowやtype mismatchを検査できません。Valueがenumならexecがmatchし、i64だけなら型levelで狭められます。source解説ではcoreの保証と具体VMの保証を別表にします。

### 20.1 walkthrough 80: empty bytecode
<!-- walkthrough -->

空Vecをbuildし、空frameのstateでstepします。IPは0として計算されますが、opの取得がNoneなので`Ok((state, false))`になります。frameを新規にpushせず、execもtraceもauditも呼びません。empty programは正常終了扱いです。

### 20.2 walkthrough 81: builder順序
<!-- walkthrough -->

`new().emit(A).emit(B).build()`はVec `[A,B]`を持ちます。optimizerやdedupはありません。source順がinstruction indexになります。

### 20.3 walkthrough 82: 初回frame
<!-- walkthrough -->

stateにframeがなくbytecode[0]が存在します。stepはop取得後にframe `{ip:0}`をpushします。execはlast frameを通じてこのframeを変更できます。最初からframeが必要というpreconditionではありません。

### 20.4 walkthrough 83: value stack
<!-- walkthrough -->

execがValueを二つpopして結果をpushします。underflow checkはVmCoreでなくexecが担います。VmErrorKindをどう選ぶかもexec側です。

## 21. `VmCore::step`のfetch・trace・audit・exec

stepの順序はIP決定、op fetch、frameを次IPへ進める準備、trace callback、audit emit、exec callbackです。この順序がfailure side effectを決めます。範囲外ならtraceもauditも実行されません。traceがpanicすればauditもexecも実行されません。auditがpanicすればexecは実行されません。execがpanicした場合だけcatchされ、VmErrorへ変換されます。

```mermaid
flowchart TB
    IP["read last frame.ip or 0"] --> FETCH{"bytecode.get(ip)"}
    FETCH -->|None| STOP["Ok(state, false)"]
    FETCH -->|Some op| FRAME["set/push frame ip = ip + 1"]
    FRAME --> TRACE["trace event callback"]
    TRACE --> AUD["emit VM audit"]
    AUD --> EXEC["catch_unwind exec(op, state)"]
    EXEC -->|Ok state| CONT["Ok(state, true)"]
    EXEC -->|Err| ERR["VmError passthrough"]
    EXEC -->|panic| PAN["RuntimeFailure"]
```

初版baselineでは既存frameへ同じIPを書き戻し、Noop callbackが永久loopしたということです。SCC2-ED2ではfetch成功後に`frame.ip = ip + 1`とし、frameがなければ次IPを持つframeをpushします。execは既に次命令を指すstateを受け取り、jump/call/return命令だけが必要なIPへ上書きします。

trace eventは少なくともIPやoperation情報をobserverへ渡します。runはoptional callbackへの参照からraw trait-object pointerを作りstepへ渡します。raw pointer化はborrow checkerのalias制約を局所的に越えるため、呼出順が逐次でcallback参照がrun中生存するという手作業のinvariantに依存します。

### 21.1 walkthrough 84: 一命令step
<!-- walkthrough -->

bytecode `[Noop]`、空stateでstepします。frame IPを1としてtrace/audit後にexecを一回呼びます。execがIPを変更せずstateを返してもstep単体は`continue=true`を返し、次のstepはfetch Noneで停止します。

### 21.2 walkthrough 85: exec error
<!-- walkthrough -->

traceとauditは成功し、execがInvalidInstructionを返します。stepはそのErrを返します。観測eventがあるため命令成功と誤認しません。

### 21.3 walkthrough 86: exec panic
<!-- walkthrough -->

execがstack accessでpanicします。catchがRuntimeFailureへ変換します。ただしstateはexecへmove済みで、Err returnにstateを添えないためcallerは途中stateを回収できません。

### 21.4 walkthrough 87: trace panic
<!-- walkthrough -->

trace callbackがpanicします。exec catchより前なのでunwindはVmErrorになりません。traceをdebug-only observerと考えるならpanic隔離を追加する余地があります。

### 21.5 walkthrough 88: end fetch
<!-- walkthrough -->

last frame IPがbytecode lengthと等しい状態です。fetch Noneで正常停止し、traceに「halt」eventは送られません。終了観測が必要ならrun callerがfalse returnを記録します。

## 22. core pre-incrementと`run`停止条件

`run`はstepが`continue=false`を返すまでloopします。現行stepはfetch成功時にIPを一つ進めるため、Noop callbackでも有限bytecodeを順に実行できます。exec callbackは通常進行のownerではなく、jump、call、returnでpre-increment済みIPを上書きするcontrol-flow ownerです。

```mermaid
sequenceDiagram
    participant R as Vm::run
    participant S as VmCore::step
    participant E as exec
    R->>S: state(ip=0)
    S->>E: op[0], state
    E-->>S: state(ip=1 unless control flow overrides)
    S-->>R: continue=true
    R->>S: returned state
    Note over R,S: next step fetches op[1] or stops
```

これは「coreが通常進行し、branch opだけがoverrideする」設計です。pre-incrementをexec後に行うとjump先までさらに増やす危険があるため、fetch直後・exec前という順序が重要になります。回帰testは三つのNoopがちょうど三回実行され、最終IPが3となることを固定します。

停止条件はfetch Noneだけです。`VmErrorKind::Halted`というvariantがあってもcoreは特別扱いしません。execがHalted Errを返せばrunはerror終了になります。通常の直進ではIPが末尾へ達し、次stepがfalseを返します。明示的なHalt opcodeを正常終了として表すなら、IPを末尾へ移すか、APIを`StepOutcome`へ拡張する必要があります。

### 22.1 walkthrough 89: Noopの有限進行
<!-- walkthrough -->

一命令Noopのexecがstateをそのまま返します。runはop[0]を一度実行し、次stepのout-of-range fetchで終了します。三命令fixtureではexec回数3、最終IP 3をassertし、通常進行をboundedに証明します。

### 22.2 walkthrough 90: 正常進行
<!-- walkthrough -->

execは通常命令ではIPを変更しません。一回目はop[0]、二回目fetchはNoneで終了します。run return stateのIPは1です。

### 22.3 walkthrough 91: 二命令
<!-- walkthrough -->

execがIPを変更しなくてもop[0]、op[1]の順に二回実行し、三回目stepでfalseになります。callbackでは受け取るframeがpre-increment済みであることをassertできます。

### 22.4 walkthrough 92: frame pop
<!-- walkthrough -->

execが最後のframeをpopします。次stepはframeなしとしてIP 0を選ぶためbytecode先頭へ戻ります。return semanticsを作るにはcallerがcaller frameを残すか、終了markerを別に持つ必要があります。

## 23. error・panic・raw trace pointer・budget

VMのrobustnessは三境界で評価します。第一はdomain errorで、execが`VmError`を返します。第二はpanicで、execのpanicだけが捕捉されます。第三はprogress/resourceで、命令budget、wall-clock deadline、cancellationがありません。型上の`Result`があっても無限loopはerrorになりません。

raw trait-object pointerは、fat pointerとしてdata addressとvtableを持ちます。optional borrowed callbackをraw pointerへ変換した後、stepはunsafeにdereferenceして呼びます。runがcallback borrowより長くpointerを保存せず、並行にalias mutable callせず、逐次step中だけ使う限り意図は理解できます。しかしfuture refactorでpointerをthreadへ送る、stateへ保存する、あるいはreentrantにrunするといった変更はinvariantを壊し得ます。unsafe blockにはこのlifetimeの理由をcomment/testで残す価値があります。

budgetを加えるならrun configへ`max_steps`を置き、各true stepでdecrementし、0でBudgetExceededを返すのが最小です。さらにtrace/audit callback時間や1回のexec内部のloopはstep budgetだけでは縛れません。cooperative cancellation tokenやdeadline checkも別層で必要になります。

### 23.1 walkthrough 93: Halted error
<!-- walkthrough -->

execが`VmErrorKind::Halted`を返します。runは成功stateでなくErrを返します。enum名をnormal control flowと解釈せずmatch branchを見ます。

### 23.2 walkthrough 94: state喪失
<!-- walkthrough -->

execがstackへ値をpushした後Errを返します。stateはcallback内へmoveされ、VmErrorだけが外へ出ます。debuggerがfailure stateを必要とするなら、errorへsnapshotを添えるdesign変更が必要です。

### 23.3 walkthrough 95: budget案
<!-- walkthrough -->

max_steps=100でIP非進行Noopを走らせます。101回目へ入る前にBudgetExceededを返せばhangをbounded failureにできます。trace event countとstep countを一致させるかも契約にします。

### 23.4 walkthrough 96: reentrant trace
<!-- walkthrough -->

trace callbackが同じcallback objectを使って別VM runを再入呼出しします。`FnMut`のmutable aliasが生じる設計ならraw pointer invariantsが危うくなります。現signatureとborrow範囲を確認し、再入を禁止・検出するguardが必要か判断します。

### 23.5 walkthrough 97: audit cost
<!-- walkthrough -->

一億stepのVMでは毎stepのprocess-wide hook costが支配的になり得ます。samplingやdisable flagがないならhook未設定がfast pathです。機能correctnessだけでなくobserver costをbenchmark対象にします。

## 24. runtime LSPとfrontend LSPの境界

LSP（Language Server Protocol）はeditorとlanguage serverがJSON-RPC messageを交換し、diagnostic、completion、hover、outline等を提供するprotocolです。Reml repositoryにはfrontend/toolingのLSP実装領域があり、本巻の`runtime/src/lsp`はそのreplacementではありません。runtime parserで作る埋込みDSLのmetadataを、editor向け構造へ投影するhelper層です。

<a id="runtime-lsp-diagnostic-jsonrpc"></a>

`LspServer`がcapability recordだけを持つことが境界を示します。process、socket、stdio framing、request ID correlation、cancellation、workspace document storeはありません。`encode_publish`と`decode_message`はJSON value/stringの小さなcodecであり、完全なJSON-RPC endpointではありません。

```mermaid
flowchart LR
    RP["runtime parser metadata"] --> RL["runtime lsp helpers"]
    RL --> CAP["capabilities / diagnostics / routes"]
    CAP --> HOST["host integration"]
    HOST --> WIRE["JSON-RPC transport"]
    FE["frontend/tooling LSP"] --> WIRE
    RL -.not replacement.-> FE
```

仕様`3-3-developer-toolchain.md`はLSP 3.17準拠という広い要求を持ちます。runtime helperのsourceだけではその適合を証明できません。severity numeric、JSON-RPC version、transport framing等をhostが補う可能性はありますが、本巻では補完を推測せず、このfileの出力を評価します。

### 24.1 walkthrough 98: server constructor
<!-- walkthrough -->

`LspServer::new()`を呼び出しても、OS process一覧やportは変わりません。得られるのはdefault capabilitiesです。hostがrouteからこの値を受け取り、実serverへ紐付ける追加層が必要になります。

### 24.2 walkthrough 99: frontend diagnostic
<!-- walkthrough -->

Reml source自体のcompiler errorをeditorへ出力する主ownerはfrontend/tooling LSPです。一方、埋め込みSQL parserのGuardDiagnosticをruntime rangeへ写すのがruntime helperです。同じLSP diagnosticでも発生源を分けます。

### 24.3 walkthrough 100: protocol準拠の範囲
<!-- walkthrough -->

runtime `encode_publish`がJSON objectを作れても、Content-Length header、request lifecycle、document URI管理は扱いません。「JSONが出た」ことを「LSP serverとして接続可能」と同一視しません。

### 現行補足――RDEPETH追補: DSL discoveryとLSP projection {#rdepeth-v18-dsl-lsp}

DSL export discoveryは`reml.dsl-export/1` descriptorをsource、manifest、CLI JSON、LSPで共有します。埋め込み領域は`reml.embedding-map/1`のgeneration、最深segment、UTF-8 byte/UTF-16位置、変換区間から診断と編集を投影します。stale、ambiguous、escape/surrogate境界、text driftは推測で補わずfail-closeし、LSP initializeはprojection providerを広告します。

### 現行補足――RPDEH現行版追補

desktop IDEの`project_index.rs`は`architecture_files: Vec<SyntaxIndexFile>`をsnapshot内部に保持し、`shared_module_dependencies`から`reml_syntax::architecture::build_project_graph`を呼びます。full buildとincremental update/removeの双方が同じgraph ownerを使うため、IDE表示と公開CLIの依存辺が別実装でずれる経路を狭めました。IDEはpolicy ownerではなく共有graphのconsumerです。

## 25. `Position`・`Range`・severity・diagnostic projection

runtime LSPのPositionはlineとcharacterを0始まりとして持ちます。helper `position(line, character)`は負数を0へclampします。Rangeはstart/end Positionの組ですが、startがend以前かどうかをvalidationしません。negative inputのgraceful normalizationとrange orderingの無検査が同居しています。

GuardDiagnosticからLSP diagnosticへのprojectionはseverity、message、code、caller-supplied rangeを写します。内部notes、extensions、audit contextは落ちます。codeがoptionalかstringか、source fieldがあるか等についても、LSP full schemaとの差を確認します。

```mermaid
flowchart LR
    G["GuardDiagnostic"] --> S["severity mapping"]
    G --> M["message"]
    G --> C["code"]
    R["caller Range"] --> L["runtime LspDiagnostic"]
    S --> L
    M --> L
    C --> L
    G -.notes/extensions dropped.-> X["not projected"]
```

仕様ではLSP DiagnosticSeverityは数値1〜4です。sourceのpublish serializationがenumをlowercase string、たとえば`"error"`として出すならwire schemaと一致しません。内部Rust enumとして文字名を使うこと自体は問題ありませんが、serialization boundaryでnumericへ変換する必要があります。

parser側のInputPositionはline/columnが1始まりで、columnはgrapheme基準でした。deriveのrange conversionは1を引いてLSPへ写します。しかしLSP characterはUTF-16 code unit基準であり、grapheme数とは一致しません。ASCIIでは同じでもemojiや結合文字でずれます。単なる0/1 base変換では足りません。

### 25.1 walkthrough 101: negative position
<!-- walkthrough -->

`position(-2, -9)`は0,0へclampされます。invalid argument errorにはなりません。upstream bugを隠す可能性と、defensive boundaryとしての利点があります。

### 25.2 walkthrough 102: reversed range
<!-- walkthrough -->

start 5:10、end 2:1のRangeを構成できます。constructorが順序を直さないためconsumerがrejectし得ます。range invariantのownerはcaller側に残ります。

### 25.3 walkthrough 103: severity
<!-- walkthrough -->

Error diagnosticをpublish JSONへ変換します。source出力が`"error"`なら、LSP 3.17の1とは異なります。unit testでserde JSON valueを直接assertし、host補完前の事実を固定します。

### 25.4 walkthrough 104: Unicode column
<!-- walkthrough -->

入力にBMP外emojiが1つあります。parser columnはgraphemeとして1列進みますが、LSP UTF-16では2 code unit進みます。そのため後続tokenのrangeが1つ左へずれます。source textを使ったUTF-16換算層が必要です。

## 26. publish JSONと`decode_message`

`encode_publish`はmethodとparamsを持つJSON objectをserializeしますが、top-levelに`"jsonrpc":"2.0"`を入れません。notificationとして必要なversion memberがないため、出力単体はJSON-RPC 2.0 messageとして不完全です。URIやdiagnosticsのshapeを作るhelperと読むべきです。

serialization失敗時は`{}`へfallbackします。所有された通常のserializable valueだけなら失敗する可能性は低いですが、failureをResultで返さず空objectに畳むpolicyは観測性を失います。callerは正当な空objectとcodec failureを区別できません。

```mermaid
flowchart TB
    IN["method + params"] --> SER{"serialize"}
    SER -->|ok| OBJ["JSON object"]
    SER -->|error| EMPTY["{} fallback"]
    OBJ --> MISS["no jsonrpc member"]
    RAW["incoming JSON"] --> DEC["decode_message"]
    DEC --> M["method string"]
    DEC --> P["BTreeMap<String,String> params"]
```

decodeはJSONをparseしてmethod stringを取り出し、paramsがobjectなら各top-level valueをStringへ変換します。JSON stringは中身をraw stringとして、number/object/array等はJSON textとして保存します。nested structureをtyped Valueのまま保持しません。`BTreeMap`なのでkey順はsortされます。

jsonrpc versionとidを検証せず、unknown methodもrejectしません。UnsupportedMethod error kindが定義されていても、このpathでは使われません。decodeの成功はmethodがsupport済みという意味ではなく、最小envelopeを読み取れたという意味です。transportのContent-Length framingも対象外です。

### 26.1 walkthrough 105: publish notification
<!-- walkthrough -->

URIと1件のdiagnosticをencodeします。method/paramsは出力されますが、jsonrpc memberがありません。hostがmemberを追加するなら、その責務をintegration testで固定する必要があります。

### 26.2 walkthrough 106: nested params
<!-- walkthrough -->

paramsに`{"options":{"tabSize":4}}`を入れます。decode後の`options` valueはtyped mapではなく文字列`{"tabSize":4}`相当になります。consumerには2度目のJSON parseが必要です。

### 26.3 walkthrough 107: scalar string
<!-- walkthrough -->

params `{"query":"abc"}`はvalue文字列`abc`となり、引用符を含みません。一方number 3は`"3"`となります。型情報がString表現へ畳まれます。

### 26.4 walkthrough 108: unknown method
<!-- walkthrough -->

method `evil/custom`でも構文が合えばdecode成功します。dispatch layerがallowlistを検査しなければUnsupportedMethodにはなりません。codecとrouterを分けます。

### 26.5 walkthrough 109: id
<!-- walkthrough -->

request ID 42を含むmessageをdecodeしても、return modelにIDがなければresponse correlationできません。このhelperをrequest serverへ直接使うにはmodel拡張が必要です。

## 27. `Derive::collect`とparser execution

<a id="runtime-lsp-derive-embedded-route"></a>

deriveはparser definitionと実行時metadataからcompletion、hover、semantic token、outlineを生成します。`collect`は新しいParseStateを作ってparserを実行しますが、返ったReplyの成功/失敗を主結果として扱わず、stateに蓄積したmetadataとobserved tokenからmodelを作ります。失敗したparseでも途中までの情報がprojectionへ出得ます。

```mermaid
flowchart LR
    SRC["source"] --> ST["new ParseState"]
    PAR["Parser<T>"] --> RUN["run once"]
    ST --> RUN
    RUN -.Reply ignored.-> X["not the derive result"]
    RUN --> META["state metadata + observed tokens"]
    META --> MODEL["DeriveModel"]
```

これはeditor supportには合理性があります。編集中のsourceは常に不完全であり、parse失敗だけで全completionを捨てると使いにくくなります。しかし、failure位置より後のmetadataがないこと、recovery設定をどうするか、staleな部分情報をcapability trueにするかどうかを理解して使う必要があります。

collectが新しいdefault stateを作ることはRunConfig差にも関係します。packrat、recovery、profile等をcallerが選ぶ通常runと同じとは限りません。derive modelは「このparserをこのsourceへdefault metadata収集実行した結果」です。

### 27.1 walkthrough 110: parse成功
<!-- walkthrough -->

keywordとrule metadataを登録するparserがsource全体に対して成功します。Reply valueはmodelへ入らず、keyword completionやrule outlineが作られます。AST内容ではなくmetadataが入力です。

### 27.2 walkthrough 111: parse失敗
<!-- walkthrough -->

途中でerrorになっても、それ以前に登録したkeyword metadataがstateに残っていればcompletionへ出ます。modelの存在をparse成功の証明にはしません。

### 27.3 walkthrough 112: side effect parser
<!-- walkthrough -->

parser callbackが外部counterを増やす場合、derive collectでも一度実行されます。静的なgraph introspectionだけではありません。editor requestの頻度でside effectが繰り返される危険があります。

### 27.4 walkthrough 113: default config差
<!-- walkthrough -->

production runではrecoveryが有効で、derive collectではdefaultで無効な場合、観測されるmetadata量が変わり得ます。capability不足をparser定義不足と誤診しません。

## 28. completion・outline・semantic token・hover

completionはmetadataのKeywordとSymbolだけを選び、nameとkindのpairでdeduplicateしてsortします。RuleやToken metadataはcompletionになりません。hoverはRule/Tokenのうちdocumentationが空でないものを選んでsortしますが、duplicate dedupはしません。consumerごとにfilter policyが違います。

semantic tokenはobserved tokenから作り、観測順を保ちます。標準LSPのwire representationは前のtokenとのline/startの差分を使う整数列ですが、runtime modelはabsolute rangeを持つ中間表現です。hostがdelta encodingする必要があります。

```mermaid
flowchart TB
    META["parser metadata"] --> C["Keyword/Symbol -> completion"]
    META --> H["Rule/Token + docs -> hover"]
    META --> O["Rule edges -> outline"]
    TOK["observed tokens"] --> S["semantic token ranges"]
    C --> MODEL["DeriveModel"]
    H --> MODEL
    O --> MODEL
    S --> MODEL
```

outlineはRule metadataをnode候補にし、どのruleのchildにも現れないruleをrootとします。nameでsortし、再帰build時にcurrent pathのvisitingを持ちます。cycleに再遭遇するとそこでleaf nodeを返して無限再帰を避けます。この点はobject parent lookupより堅牢です。ただし全ruleが一つのcycleを作るとroot候補がゼロになり、build開始点がなくoutline全体が空になります。

共有childが複数のparentから参照されれば、各subtreeへ複製されます。graphを一意なnodeのDAGとして返すのではなく、tree projectionとして返します。同名ruleのdedupがなければ、sort後もduplicateが残り得ます。

range conversionはparserの1始まりのline/columnから`saturating_sub(1)`します。0が来てもunderflowせず0になりますが、UTF-16変換はしません。source spanのbyte fieldもLSP Positionへ直接は保持されません。

capabilitiesは各vectorが空でないかで決まります。parserがfeatureを理論上supportするかではなく、今回collectしたmodelに項目があったかというdata-dependent flagです。空sourceやparse failureでcapabilityがfalseへ変わり得ます。

### 28.1 walkthrough 114: completion dedup
<!-- walkthrough -->

同名・同kindのkeywordを二回登録します。completionは一件になります。同名でもkindがSymbolならpairが異なるため、二件残る可能性があります。

### 28.2 walkthrough 115: hover duplicate
<!-- walkthrough -->

同じRule metadataとdocを二回登録します。hover側にdedupがなければ二件残ります。completionのpolicyを横展開して想定しません。

### 28.3 walkthrough 116: outline cycle
<!-- walkthrough -->

root R→A→B→AならRがrootなのでbuildは開始でき、二度目のAをleafにして止まります。cycle情報をerrorとして返さず、有限treeとして打ち切ります。

### 28.4 walkthrough 117: all-cycle
<!-- walkthrough -->

A→B、B→Aだけなら双方がchild集合に入りrootがありません。visiting logicへ到達せずoutlineは空になります。cycle-safeとcycle-visibleは違います。

### 28.5 walkthrough 118: shared child
<!-- walkthrough -->

R1→C、R2→CならC nodeは二つのtree下へ複製されます。editor側でnode identityを共有するmodelではありません。

### 28.6 walkthrough 119: Unicode token
<!-- walkthrough -->

emojiの後のobserved tokenをsemantic rangeへ変換します。grapheme column-1をcharacterにするため、UTF-16 clientでは位置がずれます。ASCII testだけでは検出できません。

### 28.7 walkthrough 120: envelope
<!-- walkthrough -->

derive envelopeはformat `lsp-derive`、version 1、full source string、model cloneを持ちます。大きなsourceを毎回clone/serializeするcostと、source中のsecretをartifactへ含めるriskを考慮します。

## 29. `EmbeddedLspRegistry`のroute解決

embedded registryはsource spanとDSL ID、root/path、LspServerを持つrouteをVecへ登録します。unregisterやreplace APIはありません。`register_route`はDSL IDから標準root/pathを組み立てますが、graph registrationはcaller提供のarbitrary root/pathを信頼します。route schema validationはありません。

```mermaid
flowchart TB
    REG["Vec<EmbeddedLspRoute>"] --> R1["route 0 span + server"]
    REG --> R2["route 1 span + server"]
    POS["cursor InputPosition"] --> FIND["iter().find(span_contains)"]
    R1 --> FIND
    R2 --> FIND
    FIND --> FIRST["first registered match wins"]
```

resolveはVecを登録順に`find`します。最も狭いspan、最も深いnested DSL、最も新しいregistrationを選ばず、最初に対象位置を含むrouteを返します。outer routeを先に登録するとinner routeへ到達しません。overlap policyがsource orderに露出しています。

containmentはInputPositionのline/columnだけを使い、byteは見ません。start lineではstart column未満を除き、end lineではend column超過を除きます。endと同じcolumnは含むinclusive判定です。parser Spanをhalf-openと読む他のcomponentとの境界でoff-by-oneが生じます。multilineの中間lineではcolumnを問わないのは自然ですが、矛盾したbyte/line/columnを渡してもline/column側が勝ちます。

### 29.1 walkthrough 121: single route
<!-- walkthrough -->

span 1:1〜1:5を登録しcursor 1:3を解決します。routeが返ります。返り値はregistryをborrowする`&EmbeddedLspRoute`で、registry変更中に保持できません。

### 29.2 walkthrough 122: end boundary
<!-- walkthrough -->

cursorがend 1:5と等しいとcontainsになります。parserのhalf-open spanならこの位置は直後であり、本来outsideと期待するclientがあり得ます。boundary testを明示します。

### 29.3 walkthrough 123: nested route
<!-- walkthrough -->

outer 1:1〜10:1を先に、inner 3:1〜4:1を後に登録します。cursor 3:5はouterを返します。specificity sortがないためです。

### 29.4 walkthrough 124: registration逆順
<!-- walkthrough -->

innerを先に登録すれば同じcursorでinnerを返します。semanticがregistration orderに依存することをintegration ownerが知る必要があります。

### 29.5 walkthrough 125: inconsistent byte
<!-- walkthrough -->

cursorのbyteをsource末尾、line/columnをroute内部に設定します。resolverは内部と判定します。InputPosition invariantがupstreamで守られないと誤routeになります。

### 29.6 walkthrough 126: clone registry
<!-- walkthrough -->

registryをcloneした後、一方へrouteを追加します。Vecとroute値がcloneされる設計なら、他方へ新routeは現れません。route内のLspServerはvalue cloneです。process-wide shared registryではありません。

## 30. `TestError`・`TestEvent`とglobal buffer

<a id="runtime-test-snapshot-fuzz-events"></a>

test facadeはassertion helperを提供するだけでなく、失敗をdiagnosticへ変換し、runnerが後から取得できるeventを蓄積します。`TestError`はkind、message、case name、context等を持つdomain errorです。diagnostic projectionの安定codeは一律`test.failed`で、kindごとの細分類をcodeへ保存しません。case nameはextensionsへ入りますが、豊富なcontextのすべてが投影されるわけではありません。

`TestEvent`は成功/失敗、case、時刻、optionalなactual/expected/span等を表します。failure eventのdiagnostic codeも`test.failed`です。actualやexpectedはerror contextに特定のkeyがあるときだけ反映されます。TestErrorを作れば自動的に全fieldがeventへserializeされるわけではありません。

```mermaid
flowchart TB
    TE["TestError kind + message + context"] --> DG["GuardDiagnostic code=test.failed"]
    TE --> EV["TestEvent"]
    DG --> DB["global diagnostics buffer"]
    EV --> EB["global events buffer"]
    EB --> TAKE["take_test_events: clone + clear"]
    DB --> TAKED["take_test_diagnostics: clone + clear"]
```

snapshot store、audit events、test diagnostics、test eventsはそれぞれprocess-wideなLazy Mutexに置かれます。この選択はC ABIやrunnerからdrainしやすい一方で、parallel test isolationを自動的には提供しません。同じcase/snapshot名、取得順、前のtestで未drainのdataが互いに干渉します。globalはtest module内でprivateであってもprocess lifetimeを持ちます。

`take_*`はlock内のVecをcloneしてclearするdestructive drainです。2つのconsumerが順に呼ぶと、後のconsumerは空の結果を受け取ります。queueからownershipをmoveするのではなくcloneするため、clone costも発生します。Mutex poison時は`into_inner`で回復するpolicyで、actor receiverやGC cleanupとは異なります。

eventはoptionalな環境変数が指すJSONL fileへも追記されます。file open、serialization、writeの失敗は無視され、in-memory buffer側の成功を返します。disk logを必須監査証跡とするにはfail-openすぎます。pathをprocess global environmentから読むため、parallel process設定にも注意します。

### 30.1 walkthrough 127: 一件の失敗
<!-- walkthrough -->

assertion mismatchからTestErrorを作りfailure eventとdiagnosticをrecordします。runnerが二つのtake関数を呼べば各bufferは空になります。再度呼ぶと同じeventは得られません。

### 30.2 walkthrough 128: context欠落
<!-- walkthrough -->

error contextへ独自key `parser.rule`を入れます。TestErrorのdebug出力では見えても、event変換がそのkeyを選ばなければTestEventには含まれません。projection schemaを拡張するか、generic context mapを保持する必要があります。

### 30.3 walkthrough 129: parallel collision
<!-- walkthrough -->

test AとBが同時にeventをrecordし、Aがglobal takeを呼びます。AはBのeventも受け取りbufferをclearし得ます。case IDによるfilterをdrain前に行うcollector designが必要です。

### 30.4 walkthrough 130: poison recovery
<!-- walkthrough -->

event Mutexがpoisonされても、takeはinner Vecを回収します。stateが完全であるかは保証されませんが、test diagnosticsを可能な限り残すpolicyです。production stateのstrictnessとは目的が異なります。

### 30.5 walkthrough 131: JSONL書込失敗
<!-- walkthrough -->

環境変数のpathが書込不能なdirectoryを指します。record APIはdisk errorを返さず、memory eventを残します。CIがfile artifactだけを収集すると記録が消えたように見えるため、runner側でfileの存在を別途検査します。

### 現行補足――現行版追補: test bodyとartifact sinkの失敗を両方残す {#cycle2-v18-test-callback-failures}

test runnerはordinary Rust panicをtest boundaryで捕捉し、`TestErrorKind::Panic`と`body.panic` causeへ変換します。panic payloadは所有messageとして保持され、failure eventとdiagnosticの双方へ接続されます。panicがprocess unwindとしてFFIや別testへ漏れることも、成功eventへ変わることもありません。

JSONL sinkはopen、serialize、write、flushを別phaseとして扱います。memory sinkへのevent保存が成功してもfile sinkが失敗すれば全体は`ArtifactSinkFailure`です。さらにbody failureとsink failureが同時に起きた場合、後の失敗で先の失敗を上書きしません。`TestError.causes: Vec<TestFailureCause>`が複数causeを順に保持し、`failure_count`をstructured contextへ残します。

DSL callbackも同じ「panicを成功にしない」原則に従いますが、回復policyは一律ではありません。audit hookは補助観測なので、panic後にhookを無効化して本体stateへの再侵入を防ぎます。Actor mailboxとVM trace/execは現在のoperationをabortします。errorには`callback_identity`と`callback_policy`があるため、test reportはdomain failureと観測sink failureを区別して表示できます。

検証では、panicするtest body、write/flushを選択的に失敗させるsink、memory成功/file失敗、bodyとsinkの二重失敗、audit/Actor/VM callback panicを個別に注入しています。ここでのoracleは「processが落ちなかった」だけではありません。非zero/domain error、event、diagnostic、cause数、callback identity、後続hook状態がdecision recordどおりであることを確認します。

### 現行補足――Cycle 4追補: test stateを名前空間で隔離する {#cycle4-v18-test-isolation}

process内snapshot storeへ`"same"`というkeyを置くtestを並行実行すると、値が同じなら偶然成功し、違えば別testのfixtureでmismatchします。store全体をtest終了時にclearする対策も、同時に走る他testの証拠を削除します。必要なのはglobal resetではなく、所有する行だけを識別できるnamespaceです。

`TestIsolationGuard::begin(label)`は単調sequenceを加えたthread-local namespaceをpushします。snapshot keyは`namespace::name`、test eventはcase prefix、audit/diagnosticはextension `test.isolation.namespace`を持ちます。Dropはそのnamespaceに属する値だけをretain filterで除去し、thread-local stackを元へ戻します。panic unwindでも同じDropが走ります。

fixtureは8 threadが同名snapshotのrecord/verifyを各100回行います。panic fixtureはsnapshotだけでなくaudit、diagnostic、test eventを生成してからpanicし、catch後に当該namespaceが4つのbufferすべてから消えたことを確認します。oracleはglobal storeが空であることではありません。他testの値を残したまま、自分のnamespaceだけが消えることです。

## 31. snapshot policy・store・normalize・audit

snapshot testは、現在の出力を以前保存した期待値と比較する方式です。Verifyは既存値と比較し、Recordは未登録なら作成して既存なら比較し、Updateは上書きします。runtime facadeのsnapshotはprocess-wideなHashMapをstoreとして使い、file-based snapshot directoryそのものではありません。名前がkeyで、namespaceやtest module IDを自動付加しません。

```mermaid
stateDiagram-v2
    [*] --> Lookup
    Lookup --> MissingError: Verify + missing
    Lookup --> Compare: Verify + exists
    Lookup --> Insert: Record + missing
    Lookup --> Compare: Record + exists
    Lookup --> Replace: Update
    Compare --> Pass: equal after normalize
    Compare --> Mismatch: different
    Insert --> Audit
    Replace --> Audit
```

policyはnewline normalizationとmax bytesを持ちます。normalizationが有効ならCRLFと単独CRをLFへ統一します。cross-platform snapshotには有用ですが、protocolがCRLFを意味的に区別するtestでは差を隠します。max bytesはUTF-8 byte lengthで測り、文字数ではありません。日本語の1文字は通常複数byteになるため、見た目の長さが同じでもlimitに早く到達します。

snapshot hashは標準libraryのDefaultHasherを使います。これはprocess内比較やevent識別には使えても、algorithmのversion間安定性やcryptographic collision resistanceを契約しません。artifact名、cache key、security integrityとして長期保存するなら、SHA-256等の明示的なalgorithmが必要です。

Record/Updateでは現在のUTC timestampを持つaudit eventをrecordします。同じ入力でもtimestampは再現しないため、golden serializationへevent全体を含めるとdeterminismを失います。snapshot storeにはpublic clear/take APIが見当たらず、process中に同名keyが残ります。test isolationはunique nameかprocess分離に依存します。

### 31.1 walkthrough 132: Verify missing
<!-- walkthrough -->

空storeでname `x`をVerifyします。MissingSnapshot errorになります。実値を期待値として自動採用しないためCIでfail closedになります。

### 31.2 walkthrough 133: Record twice
<!-- walkthrough -->

初回のRecord `abc`はinsertします。2回目のRecord `def`は上書きせずmismatchになります。RecordをUpdateの別名とは考えません。

### 31.3 walkthrough 134: Update
<!-- walkthrough -->

既存`abc`へUpdate `def`を行います。storeはdefになり成功eventを出します。reviewなしにCIでUpdateを使えば期待値を実装へ追従させてbugを隠します。

### 31.4 walkthrough 135: newline
<!-- walkthrough -->

期待値`a\r\nb`、実測値`a\nb`で、normalizeがtrueなら一致します。falseならmismatchです。policyをtest purposeに合わせます。

### 31.5 walkthrough 136: UTF-8 limit
<!-- walkthrough -->

max bytes 4に対して日本語2文字を渡すと、表示上は2文字でも6byte程度になりlimit超過になります。error messageにbytesとcharactersの単位を明記します。

### 31.6 walkthrough 137: global name
<!-- walkthrough -->

別moduleのtestが双方とも`output`というnameをRecordします。後のtestは前のsnapshotと比較されます。`module_path::case::output`のようなstable namespacingをcallerが行います。

### 現行補足――Cycle 5追補: snapshot hashはalgorithm名まで証拠に含める {#cycle5-v18-snapshot-hash-version}

snapshot storeのentryは本文と64-bit hashを持ち、mismatch diagnosticや`snapshot.updated`監査eventへhashを載せます。旧`DefaultHasher`は1つのprocess内のHashMap用途には使えても、別toolchainや将来実装をまたぐ永続formatを約束するものではありません。同じ本文の監査値をedition間で比較するなら、algorithmをsource上で固定し、出力にも版を残す必要があります。

現行`snapshot_hash`はUTF-8 byte列へFNV-1a 64-bitを適用します。版名は`fnv1a64-v1`であり、空文字は`0xcbf29ce484222325`、`hello`は`0xa430d84680aabd0b`になります。二つのgolden vectorは実装を書き換えた時の偶然のdriftを検出します。これは内容同一性の高速指標であり、攻撃者に対する署名ではありません。

監査eventには`snapshot.hash.version`を追加し、`SnapshotUpdated`の必須metadata keysにも含めています。hash値だけを保存すると、algorithm変更後に同じ数値列を同じ意味として比較してしまいます。版をevent envelopeへ入れることで、consumerは`version + value`を一組として扱えます。

本文のsnapshot valueは引き続き正本です。hash collision時に本文比較を省略しません。format migrationでは旧hashを暗黙に新algorithmと解釈せず、版のない記録をlegacyとして分類します。test infrastructureの小さな関数でも、外へ観測値を出した時点でversioned wire contractになります。

<!-- racpeh-current-edition-20260825 -->

## 32. `test`・`table_test`・`fuzz_bytes`・shrink

`test_with(policy, name, body)`はbodyを一度実行し、成功/失敗eventを記録します。しかしpolicy引数は`_policy`として未使用です。test bodyがsnapshot policyを暗黙継承するわけではありません。さらにordinary body panicをcatchしないため、failure eventをrecordするbranchへ到達せずunwindします。fuzzとはpanic policyが違います。

`table_test`はcase列を順にrenderしてexpected stringと比較します。最初のmismatchでreturnし、残りのcaseを実行しません。helper自身がTestEventをrecordするわけでもありません。全caseの差分reportを得るにはaggregate設計が要ります。

```mermaid
flowchart TB
    CFG["FuzzConfig seed/max_cases/max_bytes"] --> RNG["deterministic LCG"]
    RNG --> BYTES["generated byte vector"]
    BYTES --> BODY{"body result"}
    BODY -->|Ok| NEXT["next case"]
    BODY -->|Err or panic| SHR["greedy byte removal shrink"]
    SHR --> FAIL["FuzzFailure / FuzzCrash"]
```

fuzzはseedからdeterministicなlinear congruential generator（LCG）を進めます。zero seedは固定fallback constantに置換されます。`max_cases.max(1)`により0指定でも一件走ります。`max_bytes.max(1)`のあと、長さを`rng % max_bytes`で決めるため、範囲は0以上max_bytes未満です。指定上限ちょうどの長さは生成されません。max_bytesが0または1なら常にempty inputになります。

bodyは`catch_unwind`で囲われ、Errならfuzz failure、panicならfuzz crashへ変換されます。失敗inputはgreedy shrinkされます。各byteを除いた候補が「任意のErrまたはpanic」を返せば採用します。同じerror kind、message、stack、propertyを保つかを確認しないため、縮小途中で別のfailureへ変質し得ます。minimal inputは「何か失敗する」基準であって、元のpropertyのminimal counterexampleとは限りません。

case count以外のbudgetはありません。bodyの実行が一度でも無限loopすれば、max_casesでは止められません。shrink回数やwall timeにも明示的なlimitがなく、入力lengthに応じて多数のcallbackを呼びます。untrusted parserをfuzzするなら、process timeoutやsandboxを外側に置きます。

### 32.1 walkthrough 138: ordinary test panic
<!-- walkthrough -->

`test_with` bodyがpanicします。TestErrorへ変換されずfailure eventも保証されません。runnerのpanic hookやRust test harnessが捕捉する別laneになります。

### 32.2 walkthrough 139: table first failure
<!-- walkthrough -->

三caseのうち二件目がmismatchします。三件目のrendererは呼ばれません。error contextは二件目だけで、全差分一覧ではありません。

### 32.3 walkthrough 140: zero cases
<!-- walkthrough -->

FuzzConfigでmax_cases=0としても`.max(1)`により一件実行します。「disabled」を0で表せません。無効化flagを別に持つ必要があります。

### 32.4 walkthrough 141: max bytes one
<!-- walkthrough -->

max_bytes=1では`rng % 1`が0なので全caseがemptyになります。一byte入力を含めたいなら少なくとも2を指定する必要があります。API名から期待されるinclusive upper boundとは異なります。

### 32.5 walkthrough 142: deterministic seed
<!-- walkthrough -->

同じ非zero seed、同じconfig、pure bodyなら同じinput sequenceになります。failure contextのseed hexから再現できます。code変更でgenerator call回数が変わればsequenceも変わります。

### 32.6 walkthrough 143: failure変質
<!-- walkthrough -->

元のinput `[255,0]`がErrorA、`[255]`がpanic、emptyがOkだとします。shrinkerは`[255]`を「still failing」として採用し、final classificationが元のErrではなくpanic側へ変わり得ます。同一predicate fingerprintを渡す設計が改善策になります。

### 32.7 walkthrough 144: body hang
<!-- walkthrough -->

最初のinputでbodyが永久loopします。catch_unwindはpanicだけを捕捉する仕組みであり、timeoutではありません。max_casesがあっても次のcaseへは進めません。thread/process isolationが必要です。

## 33. `DslCase`・`DslExpectation`・`AstMatcher`

<a id="runtime-test-parser-expectation-golden"></a>

parser test DSLはcase name、source、expectationを一つの`DslCase<T>`にまとめます。expectationはAst、AstRest、AstSpan、Recovered、Metrics、Error、Goldenを持ちます。`test_parser`はcaseを順にdefault runし、最初のfailureで止まります。成功caseごとにpassed event、failure時に一件のfailure eventとdiagnosticをrecordします。

```mermaid
flowchart TB
    CASE["DslCase source + expectation"] --> RUN["run_with_default(parser)"]
    RUN --> AST["Ast / Rest / Span"]
    RUN --> REC["Recovered / Metrics"]
    RUN --> ERR["Error expectation"]
    RUN --> GOLD["GoldenCase"]
    AST --> MATCH["AstMatcher"]
    MATCH --> EXACT["Exact"]
    MATCH --> ANY["Any"]
    MATCH --> PAT["Debug-string pattern"]
```

default runに固定されているため、RunConfigをcaseごとに変えられません。Metrics expectationがminimum recovery等を見るとしても、defaultでprofileが無効ならprofile dataがない可能性があります。`min_recoveries=0`ならNoneでも下限を満たすような判定になり、metric実測を保証しません。

Ast matcherのExactはPartialEq等で値一致、Anyは成功値なら任意、PatternはDebug stringに対する簡易patternです。ListとRecord matcherもASTをstructuralにtraverseするのではなく、Debug文字列を組み立てたpatternで比較します。field order、Debug implementation、whitespace normalizationに依存します。表面上は型付きmatcherであっても、pattern laneはserialization-like contractです。

`matches_pattern`のwildcardは`...`だけで、各literal断片が順に現れるかを見ます。regex、escaping、alternativeはありません。先頭/末尾にwildcardがなければanchor相当になります。Debug文字列中のliteral `...`にmatchさせるためのescapeもありません。

### 33.1 walkthrough 145: Exact
<!-- walkthrough -->

integer parserの結果42へExact(42)を適用します。値比較で成功します。Debug formatting変更に影響されません。

### 33.2 walkthrough 146: Any
<!-- walkthrough -->

parserが任意のASTで成功すれば、Anyは値内容を見ません。ただしmatch_astがdiagnosticsを先に拒否するなら、成功値があってもdiagnostic付きの結果は失敗し得ます。

### 33.3 walkthrough 147: Pattern
<!-- walkthrough -->

Debug `Call { name: "f", args: [1] }`へ`Call ... args: [1] ...`を当てます。断片順が合えば成功します。AST node typeをdowncastしていません。

### 33.4 walkthrough 148: List matcher
<!-- walkthrough -->

List([Pattern("1"),Pattern("2")])が期待Debug patternを作ります。実際のAST listをiteratorで二要素確認するわけではないため、Debug文字列中の別位置に同じ断片が並ぶ場合のfalse positiveをtestします。

### 33.5 walkthrough 149: case短絡
<!-- walkthrough -->

三caseのうち一件目が失敗します。二・三件目はparserすら実行されずpassed eventもありません。suite全体のcoverageをevent件数から測るときはshort circuitを考慮します。

## 34. error selection・position・code alias

Error expectationはparser runのGuardDiagnostic群からError severityだけを候補にします。positionを持つdiagnosticがあれば最大byte位置、つまりfarthest errorだけを選び、その集合でcode、message、position等をmatchします。positionなしdiagnosticは、positionありの最大候補が存在すると除外されます。全errorをunorderedに探す方式ではありません。

```mermaid
flowchart LR
    DS["diagnostics"] --> E["severity=Error only"]
    E --> POS{"positioned errors exist?"}
    POS -->|yes| MAX["retain maximum byte"]
    POS -->|no| ALL["unpositioned candidates"]
    MAX --> MATCH["code/message/position match"]
    ALL --> MATCH
```

farthest error heuristicはparser combinatorで一般的です。より多くの入力を解釈したbranchのerrorが有用だという考えに基づきます。ただしrecoveryが後方でsecondary errorを出すと、root causeより後のerrorが選ばれる可能性があります。test DSLはこのpolicyを契約化します。

code matchはdiagnosticのprimary codeだけでなく、extensions内の`codes`や`diagnostic.codes` arrayもaliasとして見ます。migration中のcode互換に便利ですが、extensionのvalue型が期待どおりでない場合は候補になりません。special `unexpected_eof`は期待token diagnosticがsource length位置にあればaliasとしてmatchします。EOF専用codeがなくてもsource末尾というcontextから解釈します。

positionはextensionsの`parser.position`等から読みます。前巻のbyte/line/column semantics（1始まり、grapheme column）を引き継ぎます。message条件はsubstringであり、完全一致ではありません。localizationや文面追加に強い反面、短すぎるsubstringは別errorにもmatchします。

### 34.1 walkthrough 150: farthest error
<!-- walkthrough -->

byte 3とbyte 8にError diagnosticがあります。期待codeがbyte 3側にあっても、byte 8側の候補だけをmatchするためcaseは失敗します。いずれかに存在すればよいという検索ではありません。

### 34.2 walkthrough 151: warning除外
<!-- walkthrough -->

Warning diagnosticだけが期待codeを持ちます。Error expectationはseverity filterでこれを除外します。warning test用のexpectationが別途必要です。

### 34.3 walkthrough 152: unpositioned
<!-- walkthrough -->

unpositioned fatal errorとpositioned syntax errorが共存します。farthest selectionはpositioned集合を採るためfatal codeがmatch対象外になり得ます。global errorsの優先policyを改善候補にします。

### 34.4 walkthrough 153: code alias
<!-- walkthrough -->

primary codeが新名で、extensionsのcodesに旧名があります。旧名の期待でもpassします。migration終了後にaliasを外すときは、test inventoryを更新します。

### 34.5 walkthrough 154: unexpected EOF
<!-- walkthrough -->

source lengthが10で、expected_tokens diagnosticのpositionがbyte 10なら、unexpected_eofの期待がpassし得ます。同じcodeでもbyte 7ならEOF aliasにはなりません。位置contextを含むaliasです。

### 34.6 walkthrough 155: message substring
<!-- walkthrough -->

期待message `token`は`unexpected token`にも`token budget exceeded`にもmatchします。codeとpositionを併用して曖昧性を下げます。

## 35. `GoldenCase`・fixture root・Verify限定

Golden testは入力fileと期待AST/error fileを組にして外部artifactを比較します。`GoldenCase`はsnapshot policyを持ちますが、public match pathはVerify以外を最初にrejectします。したがってsource下部にRecord/Update branchが存在しても、この入口からは到達不能です。dead branchまたは将来用implementationを公開機能として数えません。

```mermaid
flowchart TB
    G["GoldenCase"] --> MODE{"policy == Verify?"}
    MODE -->|no| REJ["reject: source-level supports verify only"]
    MODE -->|yes| ROOT["read REML_TEST_FIXTURE_ROOT"]
    ROOT --> CAN["canonicalize input + expected paths"]
    CAN --> INSIDE{"all inside root?"}
    INSIDE -->|no| ESC["fixture escape error"]
    INSIDE -->|yes| PARSE["parse input"]
    PARSE --> CMP["compare expected AST or error"]
```

validationはinput、expected AST、expected errorの全pathをcanonicalizeし、環境変数のfixture root配下にあることを確認します。canonicalizeにはfileが既に存在する必要があります。そのためRecordでmissing expected fileを作るという自然なworkflowは、mode gateだけでなくpath existence gateでも実現できません。Verify用security postureと更新workflowが同じfunctionに混在しています。

root containmentは`..`や既存symlinkによる単純escapeを防ぎます。ただしcheck後のfile置換というTOCTOU（Time Of Check to Time Of Use）や、trust boundary次第のsymlink raceは別問題です。test fixtureをuntrusted userが同時変更できる環境なら、directory file descriptor基準のopenなどが必要です。

parse成功時はASTのDebug snapshotとerror snapshotを扱います。parse error時はerror snapshotが中心で、AST expected pathは入口で存在checkされても内容比較されない経路があり得ます。全pathを毎case必須にするschemaは、success/errorいずれか一方だけが意味を持つcaseでもfixtureを要求します。

scenario JSONにはdisplay/absolute pathが入る可能性があり、machine固有のworkspace prefixをsnapshotへ混入させます。portable goldenではfixture root相対pathへ正規化すべきです。AST Debugもcompiler versionやfield順変更に敏感で、semantic format versionを持つserialized ASTの方がmigrationを管理しやすいです。

Debug normalizationは連続whitespaceをcollapseします。見やすさには有利ですが、ASTのString literal内にDebug表示されたspace差まで潰す可能性があります。構造と文字列内容を区別せず全文へ適用すると、false negativeを生みます。

### 35.1 walkthrough 156: Verify成功
<!-- walkthrough -->

root内にinputと期待fileがすべて存在し、parse結果のDebugが期待と一致します。caseはpass eventを記録します。path canonicalizationの成功もpreconditionです。

### 35.2 walkthrough 157: Update拒否
<!-- walkthrough -->

policyにUpdateを指定します。file比較前にVerify限定errorになります。下位の`apply_golden_snapshot`のUpdate armへは到達しません。source coverage toolでarmが未実行でも理由を説明できます。

### 35.3 walkthrough 158: Record missing
<!-- walkthrough -->

期待AST fileがない状態でRecordを指定します。mode gateで拒否され、仮に通してもcanonicalizeがmissing pathで失敗します。snapshot新規作成workflowとしては未完成です。

### 35.4 walkthrough 159: root escape
<!-- walkthrough -->

expected pathを`../outside.snap`にします。canonical pathがfixture root外ならrejectします。単なる文字列prefixではなくcanonical component containmentを見る点は安全側です。

### 35.5 walkthrough 160: symlink
<!-- walkthrough -->

root内のsymlinkが外部fileを指す場合、canonicalize後のpathはroot外となりrejectされます。check後にsymlink targetを差し替えるraceは、この比較だけで完全には防げません。

### 35.6 walkthrough 161: whitespace collapse
<!-- walkthrough -->

Debug snapshot内の文字列`"a  b"`と`"a b"`がnormalizationで同じになるなら、literal内容差をtestできません。parser AST用canonical serializerはstring fieldをescapeしたまま保つ必要があります。

### 35.7 walkthrough 162: absolute path portability
<!-- walkthrough -->

developer Aの`/Users/a/reml/...`をscenarioへ保存すると、CIの`/work/reml/...`と差が出ます。root-relative POSIX pathへ変換し、platform separatorも正規化します。

## 36. representative evidenceを読む

source commentaryはsourceを言い換えるだけで終わりません。どの主張が実行証拠で支えられ、どの主張が静的読解だけで、どの境界が未検証かを明示します。本巻の対象fileにはmodule内unit testがほぼなく、`cargo test --lib dsl::`で実行される4件は隣接する`ffi::dsl`のものです。`--lib lsp::`と`--lib test::`は0件でした。filter名が似ているだけのtestを直接coverageへ数えません。

一方、integration testとdoctestには代表証拠があります。`tests/async_runtime.rs`はin-memory actorのspawn/send/askとlink/monitor fail-closed、custom mailbox error mappingを確認します。`tests/authoring_test_contract.rs`はAstRest、AstSpan、Recovered、Metrics、fuzz seed/shrink、Golden fixture rootを確認します。`tests/parse_embedded.rs`はembedded specへLspServerを添えるconsumer pathを持ちます。さらにruntime crate全体のdoctest 1,077件中1,052件が成功し25件がignoredで、対象公開API例のcompile/run可能性を広く支えます。

```mermaid
flowchart TB
    CLAIM["source-level claim"] --> UNIT["target-local unit test"]
    CLAIM --> INT["integration consumer test"]
    CLAIM --> DOC["doctest"]
    CLAIM --> STATIC["static source inspection"]
    UNIT --> STRONG["direct dynamic evidence"]
    INT --> REP["representative path evidence"]
    DOC --> API["public example evidence"]
    STATIC --> GAP["unexecuted edge / design fact"]
```

証拠の強さを同一視しません。actor integrationが成功しても、handler panic、queue disconnect後のside effect、supervision ignoredをすべて試してはいません。Golden verify testがroot escapeをrejectしても、TOCTOU raceを防げることは証明しません。doctestはexampleの到達性に強いですが、global interferenceやperformanceには弱いです。

本巻で静的に確認した重要gapは、GC三strategyの同一algorithm、alloc value drop、object same-shape collision、VM IP非進行、LSP severity/stringとjsonrpc欠落、nested route first-wins、global snapshot collision、Golden Record/Update unreachableです。これらはsource branchが明確でも、regression protectionとしては新しいfocused testが望ましいです。

### 36.1 walkthrough 163: actor evidenceの限界
<!-- walkthrough -->

`actor_minimum_api_is_reachable`では、send後のaskが`ping`を返します。これはhandler成功後にqueue copyがある経路を支えます。しかしhandlerが副作用を持つか、supervisionが呼ばれるかはassertしません。test名とassertionを読んでcoverageを限定します。

### 36.2 walkthrough 164: authoring testの強み
<!-- walkthrough -->

typed expectation testは4つのexpectationを1つのsuiteで実行し、event数4と全passedをassertします。API reachabilityだけでなくprocess-wide event bufferとの結合を確認する代表証拠です。

### 36.3 walkthrough 165: fuzz evidence
<!-- walkthrough -->

seed `[1,2,3]`、1 case、max bytes 8でnon-emptyを失敗させ、seed hexとshrunk hex lengthをassertします。determinism/shrink contextを支えますが、failure-kind preservationはassertしません。

### 36.4 walkthrough 166: Golden evidence
<!-- walkthrough -->

temporary root内fixtureがpassし、outside temporary directoryがrejectされます。canonical containmentの通常経路を支えます。Update/Recordはtestされず入口で拒否されるという静的事実が残ります。

### 36.5 walkthrough 167: 0 testsの読み方
<!-- walkthrough -->

`cargo test --lib lsp::`が0件でexit code 0になります。これは「LSP tests passed」ではなく「filterに一致するlib testがなかった」という意味です。reportではpass count 0と明記します。

### 36.6 walkthrough 168: doctestの読み方
<!-- walkthrough -->

公開constructorの例がcompileと実行に成功します。negative boundaryやlong-running loopはdoc exampleには置きにくいです。doctest数をsemantic branch coverageへ変換しません。

### 現行補足――Cycle 4追補: schedule順序をbarrierで作る {#cycle4-v18-deterministic-schedule}

schedulerのwake/cancel/shutdown競合を時間sleepで作ると、host負荷がtest結果へ入ります。新fixtureはworker readyとreleaseの二つの`Barrier`を使います。workerが判定点へ到着した後、controllerがcancel/shutdown flagを設定し、release barrierで一度だけ進めます。shutdownをcancelより優先するpolicyを固定し、wake、cancel、shutdownを100回ずつ反復します。

これはproduction schedulerが完全に決定的になったという意味ではありません。production codeを置換せず、修正時に競合条件を再現するための最小protocolを得た段階です。以後のtestは「何ミリ秒待てばたぶん競合する」ではなく、どの状態遷移の直前で止め、何を設定し、どのeventを期待するかを記述できます。

## 37. 横断case: embedded object DSLをparse・derive・testする

ここまで十のtargetをcomponent別に読んできました。最後に、設定file中の小さなobject query DSLを題材として一つのflowへ再接続します。入力は`user.name`、parserは`user`をSymbol metadata、`.`をtoken、`name`をSymbol metadataとして読み、AST `Get(User,"name")`を返すとします。object runtimeにはshape ID 10、table `User`、method `name`を持つhandleがあります。

第一段階はparseです。InputPositionはbyte 0、line 1、column 1から始まり、成功spanはsource末尾まで進みます。parser test DSLのAstMatcher ExactでASTを確認し、AstRestでrestがemptyであること、AstSpanで0..9相当であることを確認します。ここでAstRestがresult span end byteからsourceをsliceするため、parser消費位置とAST span endが一致する設計にする必要があります。

第二段階はderiveです。parser metadataから`user`と`name`のcompletionを作り、observed tokenをsemantic tokenにします。sourceがASCIIなのでgraphemeとUTF-16の差は表面化しません。Unicode identifierへ変えた追加caseが必要です。埋込みrouteをconfig file内のspanへ登録し、editor cursorをruntime LSP capabilityへつなぎます。

第三段階はobject dispatchです。AST evaluatorがobjectとmethod名を取り、MethodCacheを通じてpointerを解決します。shape ID 10がUser tableに対して一意であるというinvariantを守ります。methodがString payloadを返すならPayload型とargument Vecの表現を設計します。arity 0をcall前に検証するか、method内で検証します。

第四段階は観測とtestです。dispatch attempt audit、test passed/failed event、optional JSONLをcorrelation IDで結びます。現AuditPayload/TestEventに共通case IDがなければcontextへ追加します。snapshotへ結果`"Alice"`をRecordするlocal更新toolと、CIのVerifyを分けます。process-wide global名にはfixture pathとcase名を含めます。

```mermaid
sequenceDiagram
    participant Src as config source
    participant P as Parser
    participant D as Derive/LSP
    participant T as test_parser
    participant O as Object dispatch
    participant A as Audit/Event
    Src->>P: "user.name"
    P-->>D: metadata + spans
    P-->>T: AST + diagnostics
    T->>O: evaluate Get
    O->>A: dispatch attempt
    O-->>T: "Alice"
    T->>A: passed event
```

このflowでownerを列挙します。source stringはparser run、metadataはParseStateからDeriveModel、route VecはEmbeddedLspRegistry、payloadはObjectHandle、function pointerはDispatchTable/MethodCache、test eventsはprocess-wide bufferが所有します。値を一つの「DSL runtime」が魔法のように運ぶのではありません。各境界でclone、move、borrow、global保存が起きます。

failure propagationも列挙します。parse errorはGuardDiagnosticからtest Error expectationやLSP diagnosticへ投影されます。object method not foundはDispatchErrorでありparser diagnosticへ自動統合されません。audit hook panicはdispatch Resultを越えてunwindします。test body panicもTestEventへ自動変換されません。end-to-end runnerがこれらを一つのreportへまとめるならcatch/adapterを明示します。

### 37.1 walkthrough 169: happy path
<!-- walkthrough -->

ASCII inputをparseしExact ASTがpass、derive completion二件、cursor route解決、object method success、snapshot Verify一致となります。各段の出力をassertし、最終値だけで途中projectionを代用しません。

### 37.2 walkthrough 170: syntax error
<!-- walkthrough -->

入力`user.`でnameが欠けます。parserのfarthest diagnosticがEOF位置にあり、test DSLのunexpected_eof aliasがmatchします。deriveはReply失敗を無視して、途中のmetadataから`user`のcompletionを出し得ます。test failureとeditor usefulnessが両立します。

### 37.3 walkthrough 171: Unicode identifier
<!-- walkthrough -->

入力`利用者.名前`をparseします。byte span、grapheme column、LSP UTF-16 characterをそれぞれ計算して比較します。ASCII happy pathでは隠れていたcoordinate conversion gapを検出します。

### 37.4 walkthrough 172: nested DSL
<!-- walkthrough -->

outer template内にobject queryを埋め込み、outer routeを先に登録します。cursorがouterへ解決され、inner completionが出ません。specific route優先へresolverを変えるtest caseになります。

### 37.5 walkthrough 173: shape collision
<!-- walkthrough -->

別table Adminにもshape 10を誤付与し`name`を先にcacheします。User queryがAdmin pointerを呼ぶ可能性があります。end-to-end値が違うことでcache key bugを表面化させます。

### 37.6 walkthrough 174: method panic
<!-- walkthrough -->

`name` methodがpanicします。DispatchError RuntimeFailureにはなりますが、test runnerがErrをadapterでTestErrorへ変換しないとfailure eventになりません。domain error変換層を追加します。

### 37.7 walkthrough 175: audit panic
<!-- walkthrough -->

dispatch audit hookがpanicします。method catchへ到達しないためouter runnerがcatchしなければsuite全体がunwindします。observer isolationのend-to-end testを置きます。

### 37.8 walkthrough 176: snapshot name collision
<!-- walkthrough -->

別fixtureもsnapshot `result`を使います。global storeが共有されmismatchします。fully qualified case IDをkeyにすることでcomponentを跨いだ干渉を除きます。

## 38. 症状からsourceへ戻る診断術

長いsourceを順に眺めるより、症状をstate、phase、ownerへ分解してanchorへ戻る方が速いです。最初に「返り値が誤っている」「処理が止まる」「観測だけが誤る」「別testと干渉する」「位置がずれる」のどれかを決めます。次にoperation直前のstateと最初に期待から外れたbranchを探します。

actor sendがhangするなら、handlerが長いのか、sender Mutex待ちか、receive側と混同しているかを分けます。sendはhandler同期実行なのでthread dumpでcallback stackが見えればscheduler不足ではありません。receive hangならsender生存とqueue empty、receiver Mutex ownerを見ます。supervision callbackが呼ばれないならin-memory spawnerがargumentを無視するsourceへ戻ります。

GC memory metricが小さすぎるなら`size_of_val`とdeep sizeを区別します。値が早くdropされたならalloc entry fieldにTがないことを確認します。collect後もhandleがあるのはtoken lifetimeとentry lifetimeの分離です。root auditがあるのにentryが残らないなら別heap/no entry/poison branchを調べます。

objectで誤ったmethodが呼ばれるなら、cacheを無効化して再現が消えるかを見ます。消えるならshape/table keyを疑い、消えなければparent lookup/registrationを疑います。stack overflowならparent cycle、ArityMismatchが出ないならcall側metadata不在、panicがResultにならないならaudit/lookup/invokeのどこで起きたかを分けます。

VMが止まらないなら最初にIP traceを連続二件比較します。同じIPならexecが進んでいません。IPが進むのに止まらなければjump/frame操作、bytecode lengthを調べます。traceが最後に残りauditがないならtrace後panic、auditまで残りexec side effectがないならaudit hook panicを疑います。

LSP clientがmessageをrejectするならraw JSONでjsonrpc memberとseverity型を見ます。位置ずれがASCIIでなくemojiだけならUTF-16 conversion、span末尾一文字だけrouteが違うならinclusive/half-open差、nested DSLだけ誤serverならfirst registration winsを調べます。

testが単独passしsuiteでfailするならglobal snapshot/event buffer、環境変数fixture root、drain順を調べます。fuzzがemptyしか出さないならmax_bytes 0/1、再現failureが別種類ならshrink predicate、Golden updateが動かないならVerify mode gateとcanonicalize existenceを確認します。

```mermaid
flowchart TB
    SYM["observed symptom"] --> TYPE{"kind"}
    TYPE --> HANG["hang/progress"]
    TYPE --> WRONG["wrong value/route"]
    TYPE --> OBS["audit/diagnostic mismatch"]
    TYPE --> INT["test interference"]
    TYPE --> POS["position mismatch"]
    HANG --> IP["actor lock or VM IP"]
    WRONG --> CACHE["handle/cache/lookup"]
    OBS --> PROJ["emit point/projection"]
    INT --> GLOBAL["process-wide state/env"]
    POS --> COORD["byte/grapheme/UTF-16/end policy"]
```

### 38.1 walkthrough 177: actor hang triage
<!-- walkthrough -->

send callが返りません。stackにuser handlerがあれば同期handler、Mutex lockなら他sender、channel recvなら実はask/receive pathです。API名だけでmailbox schedulerを疑いません。

### 38.2 walkthrough 178: GC audit mismatch
<!-- walkthrough -->

root auditはありますが、collectでreleaseされます。handleがentry missing時にpinされた、またはlock poisonで更新がskipされた可能性をsource orderから絞ります。

### 38.3 walkthrough 179: object wrong result
<!-- walkthrough -->

cache clear後だけ正常になります。method map登録よりcache key collisionの可能性が高いです。shape ID、table ID、method nameをlogへ追加します。

### 38.4 walkthrough 180: VM high CPU
<!-- walkthrough -->

traceにIP 0が無限に並びます。exec callbackのreturn直前のstateをinspectし、last frameのIPを増やします。core patchで盲目的に増やすとjump semanticsを二重適用するため、contractを先に決めます。

### 38.5 walkthrough 181: editor severity error
<!-- walkthrough -->

client logが「expected number, got string」と報告します。runtime internal enumではなくencode boundaryを直します。numeric mapping（1〜4）をtestします。

### 38.6 walkthrough 182: parallel flaky test
<!-- walkthrough -->

単独ではeventが一件、suiteでは三件得られます。takeがprocess-wide bufferをdrainしています。serial markerだけで隠すか、scoped collectorへ設計変更するかを選びます。

## 39. 現行設計から導く代替案とsource変更演習

source commentaryの到達点は、実装を批評して終えることではありません。現在のinvariantを壊さずにどこをどう変え、どのtestで保証するかを読者が設計できることです。ここでは破壊的な全面rewriteではなく、境界ごとの小さな変更演習を置きます。

### 39.1 actor: delivery意味論を選ぶ

現行のin-memory sendはhandle-then-enqueueです。典型的なmailboxへ近づけるならenqueue後にworkerがhandlerを呼ぶ必要があり、thread lifecycle、shutdown、backpressure、failure supervisionが新たに必要になります。単に二行を入れ替えるとqueue copyをreceiverが読むだけでhandler ownerが消えます。まず現在の「processed message journal」という意味をdocumentationへ固定するか、actor runtimeへ拡張するかを選びます。

演習ではbounded sync channel、worker join handle、shutdown messageを追加します。testではsend return前後のhandler timing、full mailbox、handler panic後のsupervisor invocation、receive semanticsを確認します。既存の`ask`がprocessed copyを期待するなら、migration impactを評価します。

### 39.2 GC: metadata trackerとcollectorを名で分ける

現行APIを安全に保つ最小変更は、`GcRef`を`AllocationHandle`等へrenameし、値を保持しないことを型名で示すことです。本当に値を保持するならentryをtype-erasedな`Box<dyn Any + Send>`等にする案がありますが、typed deref lifetimeとMutex guardの問題が生じます。moving collectorを目指すならhandle tableとborrow API、generationが必要です。

演習ではまずDropProbe testを追加して現状を固定し、次に`GcHeap<T>`としてhomogeneous valueをmapに持つprototypeを作ります。collect時のDrop、pin scope、stale handle error、strategy別algorithmをtestします。既存のaudit bytesの意味変更をversioningします。

### 39.3 object: cache identityをruntime-ownedにする

table constructorでprocess-wide stable table IDを発行し、ObjectHandleのshapeとともにcache keyへ入れます。cache entryへresolved table IDも保存すれば、auditでprovenanceを説明できます。parent chainがimmutableならgenerationは不要ですが、mutationを将来許すならtable versionを加えます。

lookupにはdepth budgetまたはvisiting ID setを渡します。cycle error codeをMethodNotFoundと分けます。arity metadataをMethodEntry structへ持たせ、call前に検査します。plain function pointerを維持すればcache copy特性は保てます。

### 39.4 VM: `StepOutcome`で進捗を型にする

exec returnを単なるVmStateから`StepOutcome { state, control }`へ変更し、controlをNext、Jump(ip)、Halt等にする案があります。coreがIP更新を一元化し、execのsilent no-progressを防げます。既存の自由なframe manipulationが必要なら、少なくともbefore/after IPが同じ場合のbudget checkを入れます。

traceのraw pointerについては、stepへ`Option<&mut dyn FnMut(...)>`を直接渡せるlifetime設計を再検討し、unsafeを除けるか試します。runにmax_stepsとcancellationを追加し、Haltedをsuccess outcomeにします。testはempty、Next二件、Jump、Halt、budget、trace panic policyを網羅します。

### 39.5 LSP: wire modelをprotocolへ合わせる

internal modelとwire DTOを分けます。wire notificationはjsonrpc 2.0、method、paramsを必須fieldとしてserde structで表し、serializationはResultを返します。DiagnosticSeverityはnumeric reprへ明示変換します。decodeもid/jsonrpc/typed paramsを保持し、method allowlistはrouter層で検査します。

position変換はsource textとbyte offsetを受け、prefixのUTF-16 code unit数を数えます。range orderingとhalf-openをvalidationします。Embedded registryはcontainsするroute全件から最小spanまたは最大nest depthを選びます。登録順tie-breakをdocumentします。

### 39.6 test: scoped stateと更新toolを分ける

global bufferを`TestContext`へ移し、test/parser/snapshot APIsがcontext参照を受けるとparallel isolationが明確になります。C ABI用にはcontext handleを発行し、legacy global facadeはdefault contextへdelegateできます。takeはclone+clearでなく`mem::take`にすればcopyを避けられます。

Golden verify readerとsnapshot updaterを別command/APIへ分けます。updaterはroot配下の未存在leafを安全に作るためparentをcanonicalizeし、atomic temp-write/renameを使います。Verifyはread-onlyを維持します。Debug normalizationでなくversioned JSON schemaを採用し、pathはroot-relativeにします。

```mermaid
flowchart LR
    NOW["current implicit invariant"] --> NAME["make owner explicit"]
    NAME --> TYPE["encode in type/config"]
    TYPE --> TEST["focused regression test"]
    TEST --> MIG["compatibility migration"]
    MIG --> DOC["update source commentary/spec"]
```

### 39.7 walkthrough 183: cache patch順序
<!-- walkthrough -->

最初にcollision failing testを追加し、table IDを発行してkeyへ追加し、testをpassさせたうえでinvalidate scopeを改善します。testなしでkeyを変えるとbug再現条件を失います。

### 39.8 walkthrough 184: severity patch
<!-- walkthrough -->

internal enumのDebug/Displayを変えず、wire serializerだけ1〜4へ変更します。Rust callerの互換を保ち、protocolだけ修正します。publish JSON snapshotを更新します。

### 39.9 walkthrough 185: Golden updater
<!-- walkthrough -->

Verify pathからUpdate armを無理にreachableにせず、`reml test --update`専用ownerを作ります。CI APIは引き続きwrite権限を持ちません。安全境界とauthoring ergonomicsを分離します。

### 39.10 walkthrough 186: actor migration
<!-- walkthrough -->

既存askがsend済みmessageをreceiveするcontractをcompat modeとして残し、新actor systemはreply channelを別にします。semverやfeature flagなしに意味を反転しません。

### 39.11 walkthrough 187: test context
<!-- walkthrough -->

各Rust testが`TestContext::new(case_id)`を持ち、events/snapshotsをその中に保存します。parallel実行してもdrain対象が分かれます。C ABI handle release testも追加します。

## 40. 九anchor、用語、次巻への橋

本巻を読み終えた読者は、actor、GC、object、VM、LSP、testという大きな名詞を知っただけでは不十分です。sourceを開かずとも、各操作のowner、state、分岐、未保証を説明し、症状から九anchorへ戻れなければなりません。最後にanchorを再接続します。

`runtime-dsl-facade-audit-diagnostic`では、facadeが共通の入口を提供してもerror familyは統一されず、OnceCell audit hookはprocess-wideでpanicが隔離されないことを学びました。eventは発火位置のattemptを表し、成功の証明ではありません。

`runtime-dsl-actor-mailbox-supervision`では、ActorDefinitionがhandler panicをResult化する一方、MailboxBridge callbackは直接呼ばれ、in-memory sendはhandlerを同期実行してからcopyをqueueへ入れることを学びました。supervision argumentはdefault systemで未使用です。

`runtime-dsl-gc-handle-root-collection`では、GcRefがvalue referenceではなくmetadata tokenであること、allocが実値を保存せず直後にdropすること、pinがroot_countを操作し、collectがentry metadataだけを消すことを学びました。strategy三種は現状ではlabelです。

`runtime-dsl-object-dispatch-cache`では、local→parent recursion、function pointer、caller-supplied shape ID、table identityのないcache key、全clearによるinvalidate、invokeだけのpanic containmentを学びました。safe Rustの中にもsemantic collisionとunbounded recursionがあります。

`runtime-dsl-vm-step-trace-progress`では、初版後の修正でstepがexec前にIPを進め、exec callbackがbranch時のoverride ownerになったこと、終了がout-of-range fetchであること、trace/audit panicがexec catchの外にあること、runにbudgetがないことを学びました。generic VM coreの保証は具体的なopcode semanticsより小さいです。

`runtime-lsp-diagnostic-jsonrpc`では、LspServerがcapability valueであり、runtime helperは完全なserverではないことを学びました。severity string、jsonrpc memberの欠落、paramsの文字列化、notes/extensionsの脱落はwire/projection境界の課題です。

`runtime-lsp-derive-embedded-route`では、deriveがReplyよりParseState metadataを採り、失敗途中でもmodelを作り得ること、outline cycle/root、graphemeとUTF-16、routeのfirst-match/inclusive endを学びました。

`runtime-test-snapshot-fuzz-events`では、process-wide store/buffer、snapshot三mode、newline/byte limit、ordinary panicの非捕捉、LCG length上限のexclusive性、failure種を保たないshrinkを学びました。

`runtime-test-parser-expectation-golden`では、Debug-string matcher、farthest error、code alias、result span由来のrest、default run、Verify限定のGoldenとfixture containmentを学びました。

### 40.1 用語集

**facade** は複数componentを簡潔な入口へまとめる表面であり、背後の意味論を自動統一するものではありません。**owner** は値、state、policy、failureの最終責任を持つcomponentです。**handle** は別storage内の対象を識別する小さなtokenで、値や生存保証そのものとは限りません。

**metadata** は実行対象そのものでなく、名前、span、root count、byte size等の説明情報です。**projection** は内部情報の一部をconsumer向けschemaへ写す操作で、写さないfieldは失われます。**audit** は操作を観測するevent経路で、emit位置によってattemptとsuccessの意味が変わります。

**actor** はmessageをmailbox経由で処理する並行modelです。**mailbox** はmessage delivery endpoint/queue、**supervision** はactor failureを観測しrestart等の方針を適用する仕組みです。本実装のin-memory bridgeが典型modelの全要素を持つとは限りません。

**garbage collection** は到達不能storageを自動回収する仕組み、**root** は到達性探索の起点、**pin** は対象を回収対象から外すlifecycle operationです。本sourceのGCはroot count metadata trackerで、値storageを持ちません。

**dispatch** はmethod名から実装を選ぶ操作、**shape ID** は同じdispatch layoutを識別するcaller-providedの値、**method cache** は解決結果を再利用するmapです。cache correctnessはkeyが必要なidentityをすべて含むことに依存します。

**bytecode** はVMが順にfetchする命令列、**instruction pointer (IP)** は現在/次命令index、**call frame** はcallごとのcontrol state、**trace** はstep observerです。**progress** は反復が停止条件へ近づく性質で、loop return trueだけでは証明されません。

**LSP** はeditorと言語server間のprotocol、**JSON-RPC** はそのmessage envelope、**capability** はserverが提供するfeature宣言です。**UTF-16 code unit** はLSP Position characterの単位で、UTF-8 byteやgrapheme clusterと異なります。

**snapshot test** は現在の出力と保存された期待値を比較するtest、**golden fixture** はfileとして管理する代表入出力、**fuzzing** は多数の生成入力でpropertyを探るtest、**shrinking** は失敗入力を小さくする過程です。failure predicateを保たなければ別のbugへ縮む可能性があります。

**process-wide state** は単一のtest objectではなくprocess lifetimeで共有されるstate、**poison** はMutex lock保持中のpanicの記録、**fail closed** は機能を実現できないとき成功を装わず失敗するpolicy、**TOCTOU** はcheckとuseの間に対象が変わるraceです。

### 40.2 最終walkthrough 188: 未知のAPIを読む手順
<!-- walkthrough -->

新しいruntime facadeを見つけたら、(1) fieldが実値かhandleかmetadataか、(2) cloneがdeep copyかArc共有か、(3) global lifetimeか、(4) callbackは同期かblockingか、(5) panic catchはどこか、(6) auditは実行前後どちらか、(7) progress/budget ownerは誰か、(8) projectionで何が落ちるか、(9) direct testは何件か、の順に確認します。この九問が本巻の再利用可能な読解法です。

### 40.3 walkthrough 189: 「実装済み」を判定する
<!-- walkthrough -->

enum variant、constant、error kind、unreachable branchがあるだけでは実装済みとしません。call site、state mutation、consumer到達性、dynamic testを結び付けます。GC strategy、actor audit constant、UnsupportedMethod、Golden Updateがその反例です。

### 40.4 walkthrough 190: 次巻へ証拠を渡す
<!-- walkthrough -->

次の分冊がruntime外部adapterやtoolingを扱うなら、本巻からはLspServerがtransportを持たないこと、test bufferがglobalであること、domain errorが未統合であることというboundaryを渡します。次巻ではhost側が何を補うかをsourceで確認し、ここでは推測して埋めません。

### 40.5 読了時の自己確認

読者は次の問いへsource-levelで答えられるべきです。in-memory actorでmessageはいつhandlerへ届き、いつqueueへ入るでしょうか。GcRefは何を保持し、入力Tはいつdropされるでしょうか。object cacheが別のtableを混同する条件は何でしょうか。VM stepはいつIPを進め、branch execは何を上書きするでしょうか。runtime LSP JSONにおいてprotocol envelopeとして足りないfieldは何でしょうか。emoji後のrangeがずれる理由は何でしょうか。nested routeの優先順位は何で決まるでしょうか。snapshot RecordとUpdateはどう違うでしょうか。fuzz max_bytesがinclusiveでない理由は何でしょうか。Golden Update branchへpublic pathから到達できるでしょうか。

答えは概念説明だけでは足りません。該当field、branch、call order、ownerを挙げられることが「ソースコード完全解説」を読み終えた基準です。本巻は十fileの全行を逐語訳する代わりに、5,132行へ戻るための九anchor、190件の実行walkthrough、componentを跨ぐ一つのcase studyを提供しました。これにより読者は未掲載のconstructorやhelperも同じ方法で読み、名前が約束するように見える機能と、sourceが実際に保証する意味を区別できます。

### 40.6 十fileを再読するためのsource reading cards

ここでは本巻を閉じてsourceを開くときの読解票を、targetごとに残します。これは目次の繰返しではありません。上から下へ読むときに何を紙へ記録し、何を見つけても早合点せず、どの隣接ownerまで辿るべきかを示す作業手順です。

**T0476 `dsl/mod.rs`**です。最初にmodule宣言と再exportを分けて印を付けます。再exportされた型の定義ownerはこのfileではありません。次にerror kindからdiagnostic codeへのmappingを表にし、messageとcodeの安定性を別欄にします。AuditPayload constructorが共通fieldを挿入する位置、各event kind定数、OnceCell setter、emit callの順に読みます。最後に全repositoryで各定数の参照を検索し、「定義あり・発火なし」を見つけます。定数のdocumentationだけでcoverageを主張しません。隣接ownerはGuardDiagnosticと個別domain errorです。

**T0474 `dsl/actor.rs`**です。型宣言だけを先に読み、ActorDefinition、MailboxBridge、SupervisionBridge、Actorの四つが何を所有するかを一行ずつ書きます。各callbackのtrait、Send/Sync、Arc、引数のmoveを確認します。次にpublic methodを「直接callback」「catch付きcallback」「ActorSystemへ委譲」に分類します。panic testを考えるときはhandlerとmailbox callbackを別にします。最後に`runtime/async_bridge.rs`へ移り、default spawnerの実行順とsupervisionの使用有無を確かめます。actor.rsだけではqueue semanticsを確定できません。

**T0475 `dsl/gc.rs`**です。struct fieldから読み始めます。GcEntryにT、Box、pointerがないことを最初に確認します。alloc bodyではvalueが最後にどこへmoveされるか、`size_of_val`の対象、entry insert後のscopeを追います。pinではheap mismatch、missing entry、poisonの三branchを別々に書き、audit発火位置と照合します。RootScope Dropは通常methodと異なりerrorを返せない点を意識し、countとroots setの更新条件を読みます。collect predicateにstrategy matchがあるか検索し、なければ三variantをalgorithmとして数えません。

**T0477 `dsl/object.rs`**です。type aliasまたはMethodEntryの正確なsignatureを写し、closure capture可否とObjectHandleのmoveを判断します。DispatchTable fieldからparent graphが単一edgeであること、builderのduplicate insert/parent overwriteを読みます。lookupはlocal hit、parent recursion、terminal missの三段にし、cycle guardの有無を見ます。MethodCache keyを括弧付きtupleとして紙に書き、正しさに必要だが欠けているidentityを列挙します。Object::callはaudit、cache、lookup、record、invokeの実順序へ番号を振り、catchの括弧がどこまでを囲うか確認します。

**T0478 `dsl/vm.rs`**です。BytecodeBuilderの便利methodより、VmCore::stepを先に読みます。IPを取得した直後からreturnまで、stateのownershipを矢印で追います。`ip + 1`がfetch後・trace前に書かれることを確認し、branch execがその値を上書きする条件を読みます。trace、audit、execの順序とそれぞれのpanic boundaryを色分けします。exec signatureがstateを値で受けるならErr時にstateが返るかを見ます。run loopではfalse以外の停止条件、step counter、deadline、cancellationを検索します。raw pointerはunsafe blockだけでなく、作成元borrowのscopeと再利用回数まで読みます。

**T0506 `lsp/mod.rs`**です。まずprotocol schemaと思わず、内部DTOとしてfieldを列挙します。Position constructorのnegative policy、Range ordering check、LspServer fieldを確認します。diagnostic conversionでは入力の全fieldと出力の全fieldを左右に置き、消えたnotes/extensionsを明示します。encode結果を具体的なJSON objectへ展開し、jsonrpc、id、severity型をLSP仕様と比較します。decodeではJSON ValueがどのStringへ変換されるかを型別に追い、UnsupportedMethodのcall siteを検索します。transport framingが別ownerか不在かを断定する前にrepository全体を検索します。

**T0504 `lsp/derive.rs`**です。入口collectでparser Replyがどのvariableへ入り、その後参照されるかを追います。ParseState metadataの種類ごとにcompletion、hover、outline、semantic tokenへのfilterを表にします。dedup keyとsort keyを同じだと思わず、個別に読みます。outlineはroot抽出とrecursive buildを分離し、全cycleとroot付きcycleの二fixtureを頭で実行します。span conversionではbyte、line、columnの元単位とLSPの期待単位を書きます。capability flagがstatic parser featureか今回のmodelのnon-empty判定かを確認します。

**T0505 `lsp/embedded.rs`**です。registry containerの型とregistration API二種を読みます。routeを更新・削除するmethodがあるか検索します。resolveのiterator combinatorが`find`なら最初のmatch、`min_by`ならspecificity等、選択policyを実codeから特定します。span containmentはstart/end line、column、byteを一fieldずつ使っているか確認し、end equalityのbranchを実値で評価します。nested、overlap、same span、multiline、矛盾positionの五caseを作ります。parser Spanがhalf-openなら境界変換ownerを決めます。

**T0608 `test/mod.rs`**です。file先頭のLazy staticを数え、各globalのkey、value、clear方法、poison policyを書きます。TestErrorからdiagnostic/eventへのprojectionで失われるcontextを確認します。snapshotはmodeごとのmissing/existing matrixを作り、normalizeとbyte limitが比較前後どちらかを見ます。test_with、table_test、fuzz_bytesはpanic catch、event record、短絡条件を横並びにします。LCGの剰余式から実際のlength rangeを計算し、configuration名の上限を信用しません。shrinkerは「同じ失敗」をどう定義するかをcallback判定から読みます。

**T0607 `test/dsl/mod.rs`**です。DslExpectation enumをcase splitの索引にし、各armがrun resultのどのfieldを読むかを記録します。AstRestならReply restかspan endか、Recoveredならdiagnosticを許すか、Metricsならprofile Noneをどう扱うかを見ます。AstMatcherは型構造を再帰するのかDebug stringへ畳むのかを実装まで追います。Error expectationはseverity filter、farthest selection、code alias、EOF special caseの順に読みます。Goldenはmode gate、root取得、canonicalize、existence、parse、compareの順で、Record/Update armへの到達経路をcontrol-flowとして証明します。

この十票に共通する最後の欄は「未保証」です。sourceに書かれていない機能を欠陥と決めつける欄ではなく、callerが外側で補う必要のあるcontractを書きます。actorならscheduler/supervision、GCならvalue storage、objectならshape uniqueness、VMならIP progress、LSPならwire transport、testならisolation/update workflowです。外側のownerが実際に補っているなら、そのfileとtestへのlinkを追記します。補っていないなら新しい計画項目にします。

### 40.7 読解票をreviewへ変換する

reviewでは各票から一つずつ「反証可能な文」を作ります。たとえば「異なるtableへ同じshape IDを付けてもcacheは正しい」ではなく、「table Aをcacheした後、同shapeのtable Bを呼ぶとBのfunctionが選ばれる」と書きます。testが失敗すれば主張が偽だと分かります。GCなら「DropProbeはcollectまでdropされない」、VMなら「execがIPを変更しなくてもrunは終了する」、LSPなら「publish JSONはLSP 3.17 clientがそのまま受理する」という形にして現sourceと照合します。

反証可能性は批判のためだけにあるのではありません。将来実装が改善されたとき、本巻の記述を更新すべき箇所を自動的に知らせます。DropProbeがcollectまで生存するようになればGC章の中心事実が変わったということです。severityが数値になればwire gapが閉じたということです。Golden updaterが別ownerとして追加されればVerify限定の説明は残しつつauthoring workflowを追記できます。このように解説書もsourceと同期する保守対象になります。

最後にreviewerはtestの不在も記録します。0件filterは赤ではなく「動的根拠なし」という状態です。静的に明白なbranchを説明することはできますが、変更耐性は低いです。重要度、再現cost、hangやglobal mutationのriskを見てfocused testへ変換します。特にVM non-progressはbounded step test、object collisionは二table test、GC value dropはDropProbe、nested routeはregistration順testなら短く安全に固定できます。

### 40.8 変更差分を読むための九つのinvariant review

将来この巻を更新するときは、行数やpublic symbolの増減だけでなく、九anchorごとのinvariantが変わったかをreviewします。invariantとは、ある操作の前提が満たされる限り常に成立すると実装が期待する性質です。明示的なassertがなくてもcache keyやcallback順序に埋め込まれています。ここでは各anchorについて、変更差分が何を壊し得るかを具体化します。

**facade/audit/diagnostic invariant**では、すべてのAuditPayloadに`event.kind`が存在するという性質はconstructorを経由するcall siteにだけ成立します。新しいpayloadをstruct literalやraw mapで作る変更があれば共通fieldを欠く可能性があります。hook setterをreset可能にする変更はtest isolationを改善する一方、emit中の交換、古いArc callbackの生存、plugin unload後のfunction pointerという新しいlifetime問題を生じさせます。catch_unwindを追加する変更ではpanicを無視するのかDslErrorへ変換するのかを決め、domain operationがすでにside effectを行った位置も記録します。diagnostic codeを細分化する場合は、consumer testの旧code互換を検討します。

review用の反証例は三つです。一つ目は、constructorを通らない新eventにもevent.kindがあるかどうかです。二つ目は、hookがpanicしてもobject/VM operationの実行有無がpolicyどおりかどうかです。三つ目は、二componentの異なるerror kindが同じstable codeへ投影されても必要なdomain contextが残るかどうかです。これらに答えられない差分は、観測機能の追加に見えて実行意味論を変えている可能性があります。

**actor/mailbox/supervision invariant**では、現in-memory pathの中心はhandlerの成功がqueue送信の前提になるという順序にあります。worker thread化、channel種類の変更、Mutex除去はいずれもdelivery semanticsを変えます。bounded channelにするとhandler成功後にfull errorが生じ、side effect済み・未queueという現在のdisconnectと同種のpartial stateが増えます。enqueue-firstにするとsend成功後のhandler failureを誰が受け取るかが変わります。supervisionを有効化するなら、handler Errとpanic、mailbox disconnect、worker panicのどれをfailure eventとするかを定義します。

reviewではmessageを一度だけ処理する性質、queueで観測される値がoriginalかcloneか、複数sendの順序、receiver cloneの公平性、shutdown時のblocking解除を確認します。ActorDefinition callbackのArc共有を変更してinstance stateをdeep cloneするならClone boundと既存capture semanticsが変わります。`send`をasync化してもhandlerが内部でblockingすればexecutor threadを止めるため、signatureだけでnon-blockingを宣言しません。

**GC handle/root/collection invariant**では、現状の最も強い事実はentryがTを持たないことです。値storageを追加する差分は望ましい機能追加になり得ますが、GcRef clone、Deref lifetime、Mutex guard、Send/Sync、destructor panic、collect中callbackといった広い契約変更を伴います。root_countとscope roots vectorが一対一に増減する性質はduplicate pinで成り立ちますが、missing entryやpoisonで崩れます。pinをResult化する変更はsilent no-opを閉じる一方、generated callerへerror handlingを追加します。

strategy別algorithmを実装する場合、Arenaのscope全解放、RefCountのhandle clone/drop、MarkAndSweepのgraph edge追跡は同じAPIでは表し切れない可能性があります。現在のpin countを三方式へそのまま流用して名前だけのbranchを増やしても意味論は変わりません。reviewでは値のdrop時点、entryのdrop時点、handle stale検出、cross-heap error、audit released countの単位を方式ごとに確認します。

**object dispatch/cache invariant**では、cache hitが正しいためには同じkeyの全objectが同じmethod pointerへ解決される必要があります。table IDをkeyへ加える変更はcollisionを閉じますが、parent tableだけでmethodが定義される場合にchild table IDでcacheするのかresolved table IDでcacheするのかを選びます。後からparentの差替えを許すなら、table IDだけではstaleになります。immutable builder outputを維持すること自体がcache invariantの一部です。

method closureを許可するためentryをArc trait objectへ変えると、cache copy、Send/Sync、environment lifetime、panic boundaryが変わります。arity metadataを追加するとvariadic methodやdefault argumentの表現が必要になります。cycle guard追加では同一tableの再訪をcycleとするか、DAGの共有childを許すかをvisiting pathとvisited globalで分けます。object methodがObjectHandleをconsumeする既存signatureをborrowへ変えるなら、method内mutationとpayload interior mutabilityもreviewします。

**VM step/trace/progress invariant**では、現contractにおいてexecが返したstateのlast frame IPが次のfetchを決めます。core側のincrementを追加すると、既存execもincrementして二命令飛ばす可能性があります。migrationでは旧exec wrapper、versioned behavior、StepOutcomeへの変換のいずれかが必要です。Haltedをnormal outcomeへ変える場合、現在Halted Errを期待するcaller testを更新し、failure diagnostic codeとの互換を考えます。

budget追加は単純な安全改善に見えますが、stepを一単位と数えるか、trace/auditを含むか、nested call frameごとかVM全体かでobservable behaviorが変わります。trace callbackをcatchするとdebugger bugがVM failureから切り離されますが、callbackがstateを変更できる設計なら継続安全性がありません。raw pointer除去のrefactorではborrowをloop iterationへ再borrowできるか、FnMut再入を禁止できるかを確認します。

**LSP diagnostic/JSON-RPC invariant**では、wire準拠の修正においてinternal structを直接serdeする既存consumerが最も壊れやすいです。severityをstringからnumberへ変えるならprotocol laneだけを新DTOにし、人間向けのdebug/log表現は維持できます。jsonrpc memberを追加するとsnapshotが変わりますが、notification/request distinction、id absence/presenceを型で表せます。decode paramsをtyped Valueへ戻すと、現在Stringを期待するrouterのmigrationが必要になります。

position変換はsource textなしにUTF-16へ正確に変換できません。Rangeだけを受けるexisting APIへsource providerを追加するか、parser段階でbyte offsetを保持する必要があります。line endingsもclient documentとparser sourceが同一のnormalizationかを確認します。diagnostic notes/extensionsをrelatedInformation/dataへ写す場合、secretや巨大payloadをeditorへ漏らさないschema allowlistが要ります。

**derive/embedded route invariant**では、derive collectがparse failureでも途中のmetadataを使う性質がeditor responsivenessへ寄与します。Replyを厳密に検査してfailure時にemptyにする変更は、correctnessの改善に見えてcompletionを劣化させます。代わりにmodelへpartial/complete flagやdiagnosticsを付ける案があります。dedup/sortの変更はeditorの表示順を変えるため、stable order testを置きます。

route specificityを導入するなら、span lengthをbyte差、line/column tuple、nest depthのどれで測るかを決めます。矛盾するInputPositionを先にvalidationしないと、byte最小とline containmentが食い違います。inclusive endをhalf-openへ直す差分は隣接route境界のroutingを変えるので、`[a,b)`と`[b,c)`のcursor bをどちらへ送るかをassertします。unregister追加では、borrowed route referenceのlifetimeとregistry mutationを両立できるAPIが必要です。

**snapshot/fuzz/events invariant**では、global stateをcontext化する変更において、既存free functionがdefault contextへ委譲する期間を設けられます。default contextをparallel testが共有する問題は残るため、新APIの利用をlint/documentationで促します。snapshot hashをstable algorithmへ変える場合は、過去hashとの比較をversion fieldで区別します。newline normalizationの順序や、byte limitをnormalizationの前後どちらで測るかもartifact互換に影響します。

fuzz generatorを改善すると同seedのsequenceが変わります。reproduction artifactにはgenerator version、config、shrunk input自体を保存し、seedだけに依存しません。length上限をinclusiveへ直すと新しい最大長caseが増え、以前passしたsuiteが失敗する可能性がありますが、それはcoverage増加として説明します。shrink predicateを同一のfailure kindへ狭める場合、kindだけで足りるかcode/message/property IDまで必要かを決めます。time budgetはslow machineでflakyにならないよう、step/callback budgetとの併用を検討します。

**parser expectation/golden invariant**では、AstMatcherをstructural化するとDebug formatへの依存を減らせますが、既存Patternの柔軟な部分一致を互換variantとして残す価値があります。AstRestをReply restへ直すにはrun resultがrestを公開する必要があり、AST span endと消費endが違うparserのtestを先に置きます。Recovered expectationがdiagnosticを許すpolicyへ変わるなら、fatal Errorとrecovery Warningを区別します。

Golden updaterを実装してもVerifyのread-only invariantを壊しません。更新commandはmissing leafを扱えるがroot escapeを許さず、temp fileを同directoryへ作ってatomic renameし、diffをuserへ見せます。expected ASTとexpected errorをsuccess/error別にoptional化するとfixture schema migrationが必要になります。absolute scenario pathをrelativeへ直すと既存goldenの一括更新が発生するため、schema versionを上げてreaderが旧形式を説明可能にします。

### 40.9 invariant reviewの完了条件

一つの差分についてreviewが完了したと言えるのは、変更symbolがcompileしたときではありません。変更前invariant、変更後invariant、影響するconsumer lane、失敗時の観測、focused test、documentation/specの六点が揃ったときです。public APIを変えない内部refactorでもcall orderやglobal lifetimeが変われば意味論変更になり得ます。逆に型名やmodule配置が大きく変わっても、この六点が保存されるならbehavioral compatibilityを説明できます。

本巻の文章量を支えているのは概念の水増しではなく、このような反証例、ownership、failure phase、migration impactです。source code一行に対して常に長い説明が必要なのではありません。しかし短い`find`がnested routeの優先順位を決め、短い`size_of_val`がGC bytesの意味を決め、欠けている`ip += 1`がVM停止性を決める場合、一行の周囲に十分な技術的説明が必要になります。評価の高い技術書が提供する厚みとは、同じ結論の言い換えではなく、読者が未知の変更へ判断を移せるだけの因果と境界です。

### 40.10 performanceとsecurityを別章へ追い出さない

runtime sourceの性能問題と安全性問題は、機能説明の後に付ける注意書きではありません。同じownershipとcall orderから導かれます。actor sender Mutexは順序を簡単にするが、handler時間だけ他のsenderを止めます。GC metadataは実値を保持しないのでcollectionは軽いが、memory safetyやdeep memory accountingを提供しません。object cacheはlookupを速くするが、identity不足でsemantic correctnessを失い得ます。VM observerは一命令ごとの可視性を高めるが、hook costとpanic surfaceを増やします。

LSP deriveがfull sourceをenvelopeへcloneする設計も、単なるmemory costとだけは捉えません。sourceにcredentialや個人情報が含まれればartifact/logへの露出surfaceになります。diagnostic extensionsをwireへ追加する改善も同じで、情報量を増やせばdebuggabilityは上がるが、内部pathやuntrusted payloadをeditorへ渡します。projectionは「捨てるほど悪い、残すほど良い」ではなく、consumer contractとdata classificationで選びます。

test global bufferはallocationと接続を簡単にする一方、parallel case間の情報混線を起こします。これはflaky testという品質問題だけでなく、multi-tenant embeddingで別requestのactual/expectedを誤ったconsumerへ渡すprivacy問題にもなります。fixture root canonicalizationはtest convenienceとfilesystem boundaryを結ぶsecurity checkです。Update workflowを追加するときはwrite authorityをVerify callerへ暗黙に拡大しません。

performance reviewでは、回数、保持量、blocking時間、探索深さの四つを測ります。回数はVM step auditやderive collect、保持量はunbounded actor queueやfull source envelope、blocking時間はhandler/recv/Mutex、探索深さはparent lookupやoutline buildです。平均値だけでなく上限がsourceでboundedかを問います。budgetがないならbenchmarkが速くてもadversarial inputへの保証はありません。

security reviewでは、入力validation、authority、isolation、failure policyの四つを測ります。shape ID、graph route、InputPositionはcallerを信頼する入力です。process-wide hookとenvironment fixture rootはauthorityが広いです。global bufferとshared callbackはisolationを弱めます。silent no-op、fail-open file logging、fail-closed link/monitorはfailure policyが異なります。component名から一律のpolicyを想定せず、branchごとに記録します。

この二つのreviewを機能testへ結び付けます。unbounded性は小さなunit testだけで完全証明できないが、budget parameterの境界はtestできます。privacyはsecret markerをenvelope/diagnosticへ流し、許可fieldだけが出ることをassertできます。blockingはtimeout付きintegration test、isolationはparallel context test、authorityはroot escapeとsymlink fixtureで確認できます。性能・安全性・機能を同じsource walkへ置くことで、読者は「正しく動く」だけでなく「どの条件まで正しく動けるか」を説明できます。

### 40.11 実践lab 1: actorの実行順を観測する

最初のlabでは、一般的なactorの知識を持ち込まず、in-memory implementationの順序を実測します。fixtureは`Arc<Mutex<Vec<String>>>`のlog、文字列messageを受けるActorDefinition、spawn後のMailboxBridgeです。handlerは受け取ったmessageに`handled:`を付けてlogへpushします。test threadはsend直前に`before-send`、send return直後に`after-send`をpushし、最後にreceiveして`received:`をpushします。

期待logは`before-send`、`handled:ping`、`after-send`、`received:ping`の順になります。重要なのは四つの文字列の存在ではなく、handler entryがsend returnより前に来る点です。典型的なenqueue-only sendなら`after-send`がhandlerより前でもよいが、現sourceでは許されません。このtestはscheduler timingに依存せず一threadで決定的に書けます。receiveはsend後なのでblocking hangもしません。

次にhandler failureを追加します。message `reject`ならlogへ`started:reject`を残してErrを返します。sendはErrとなり、receiveを同threadで呼ぶとempty queueで止まるため、`try_receive`がない現surfaceでは別threadとtimeoutを使うか、custom channel endpointを直接観測します。ここから、negative testを安易にblocking APIへ書く危険も学べます。実用的にはhandler error後に正常message `next`をsendし、その後receiveが`next`であることをassertすればrejectがqueueへ入らなかったことをboundedに示せます。

handler panic版では`catch_unwind`によりActorErrorになること、queueへcopyされないことを同じ方法で示します。ただしcaptureしたMutexをlockしたままpanicさせるfixtureは、その後のlog lockまでpoisonしてtest意図を濁します。panic前の観測にはAtomicUsizeを使い、state recovery testは別にします。一つのfixtureへ多くのfailureを詰め込まず、panic containmentとpoison recoveryを分離するのが良いtest設計です。

最後にsupervision callbackへcounterを置きます。in-memory spawnへ渡し、handlerを失敗させてもcounterが0であることをassertします。これは未実装を永続仕様として固定するためではなく、現在のbehaviorを可視化するcharacterization testです。将来supervisionを実装する変更ではこのtestを削除せず、期待値を1へ変え、どのfailure kindでcallbackが呼ばれるかを追加します。変更者は赤testを「壊れた古いtest」ではなく意味論変更のreview入口として使えます。

このlabが保証しないものも明記します。複数senderの公平性、長時間stress、channel memory上限、custom spawner、OS thread cancellationは対象外です。一つの決定的な順序testがactor subsystem全体を証明するわけではありません。しかしsendの中心的な意味を四つのeventで固定するため、単なるconstructor doctestよりはるかに強いです。

### 40.12 実践lab 2: GCの値lifetimeをDropProbeで確かめる

GC labのfixtureは`Arc<AtomicUsize>`を持つDropProbeです。Drop実装がcounterを1増やします。空heapとRootScopeを作り、probeを`Gc::alloc`へ渡します。alloc return直後、pin前、collect前にcounterが1であることをassertします。これにより値がentryへ格納されずfunction末尾でdropされるというsource読解を動的に固定できます。

このtestではGcRef型が返るため、初学者は「refがあるのにdropされたのはunsafeではないか」と疑います。GcRefにDerefやgetがなく、handle/heap IDしか公開しないため、drop済みTへaccessするmemory safety pathがありません。問題は名前から期待するstorage semanticsと実装の差であり、dangling Rust referenceを作っているという主張ではありません。この言い分けをtest commentへ残します。

次のfixtureでは三つのhandleを作り、一つを同scopeへ二回pinします。内部root_countがprivateで直接assertできない場合、scope生存中にcollectしてentry数を公開audit released countから推測し、scope drop後に再collectして残りがreleaseされることを見ます。ただしprocess-wide audit hookはOnceCellでtestごとに交換できません。既存suiteへ入れるなら一つのcollectorを全testで共有し、case IDでfilterするか、private unit testとしてstateを直接確認する方がisolatedです。この設計判断自体がglobal observerの制約を示します。

cross-heap pinはheap Aのhandleとheap Bのscopeを使います。現在はErrにならずB scopeを返すため、Aをcollectするとentry metadataはreleaseされます。errorを期待するtestではなくsilent no-opのcharacterization testになります。改善patchでpinをResult化したら、compile errorになるcallerをmigrationし、InvalidHeap kindとdiagnostic codeを新たにassertします。

missing entry pinはさらに微妙です。Aのhandleをcollect後に同heap scopeへpinし、次のcollectのreleased countが0であることを確認します。root auditだけを見れば成功に見える可能性があるため、audit eventとstate outcomeを両方取ります。このfixtureはobserverがstate truthを完全に表さない反例になります。hookを一度しか設定できないため、test processの順序依存を避ける設計も必要です。

strategy matrixは同じ操作列をArena、RefCount、MarkAndSweepへ適用します。release結果が同じでstrategy labelだけ違うことをassertします。将来algorithmが分岐したときはこの同値testが失敗します。そのときは三つの正しい期待へ分割し、Arena scope、Ref clone/drop、Mark graph edgeという新しいinputを加えます。variant名だけ変えて同じtestを三回呼ぶのではなく、方式固有のobservable semanticsを設計してからtestを更新します。

### 40.13 実践lab 3: object cache collisionを最小化する

object labではPayloadを単純な整数にし、method Aは100、method Bは200を返すようにします。二つのDispatchTableへ同じmethod名`value`を登録し、二つのObjectHandleへ同じshape ID 7を与えます。共有のMethodCacheを空の状態から始め、Aの呼び出しが100、続くBの呼び出しが200になることをassertします。現在のkeyがshapeとmethod名だけなら二つ目が100となり、red testがcollisionを直接示します。

このfixtureでPayloadの内容を100と200にしてmethodがpayloadを返すだけでは、誤ったpointerでもBのpayloadである200を返してしまい、bugが隠れます。function pointer自体の差が出るよう、methodはpayloadと無関係なtagを返すか、payloadに対して異なる演算を行う必要があります。test fixtureがcache identityとpayload identityを混同しないことが重要です。型安全な誤dispatchはcrashしないので、return semanticsで観測します。

次にaudit hookへ現在のtable nameを記録します。Bの呼び出し時にauditはBを示すのにreturnはAのtagとなれば、observabilityとexecution provenanceの乖離を示せます。ただしOnceCellの制約があるため、このassertには独立したprocess testまたは共有collectorを使います。cache hit/missのfieldがpayloadにないなら、auditだけからcollisionの原因を断定できないことも確認します。

修正案のtable IDをkeyへ加えた後、最初のred testがgreenになります。さらに同一table・同一shapeの二つのobjectでは二回目がcache hitであることをperformance counterで確認します。correctness修正のためにcacheを常に無効化してgreenにしただけではないことを示します。invalidate(A)が全clearする現在のbehaviorを維持するなら、Bのentryもmissになるtestをcharacterizationとして残します。selective invalidationへ変える場合は期待値を更新します。

parent cycle testは同じlabへ無理に含めません。cycle constructionがpublic immutable builderだけでは困難なら、unit testでprivate fieldへaccessするか、cycleを作れる実際のAPIがないことをsource上の制約として記録します。理論上Arc graphがcycleを持ちうるという一般論と、public APIから到達可能なexploitを区別します。それでもlookupにdepth budgetがない事実は、将来のconstructor変更に対するriskとして残ります。

arity testではmethod pointerがargs lengthを自分で検査してArityMismatchを返すfixtureと、検査せず成功するfixtureを並べます。Object::callが前処理しないことを示せます。改善後はMethodEntryへexpected arityを持たせ、methodが呼ばれなかったことをAtomic counterでassertします。error kindが存在するだけの状態から、facade invariantとして強制される状態への変化をtestで表現します。

### 40.14 実践lab 4: VM progressをhangさせず検証する

初版baselineのnon-progressは、`run`を直接呼ぶとtest processを永久loopさせてしまったため、bounded stepで反例化しました。SCC2-ED2の回帰fixtureでは、三つの命令、空のstate、stateをそのまま返すexecを用い、`run`が終了してexec回数が3、最終IPが3になることをassertします。

branch版ではexecがpre-increment済みのIPをjump先で上書きします。直進fixtureとbranch fixtureを分けることで、core progressとopcode semanticsを混同しません。out-of-range fetchでtrace/auditが発火しない性質は変更されていません。

exec panic testはstepがVmError RuntimeFailureを返すことをassertします。trace panic testではouterの`catch_unwind`をtest harness側に置き、VmError laneに入らないことを示します。audit panicはprocess-wide hookを使うため、isolated processが適します。三つを同じ「panic is caught」testへまとめるとcatch boundaryの差を失います。sourceでcatchが囲う式とtest caseを一対一にします。

state喪失を示すには、execがstackへsentinelをpushしてからErrを返します。public resultがVmErrorだけならsentinelを回収できません。このbehaviorをassertする直接の手段は「stateが返らない」という型signature自体であり、runtime testで値を見ることは不可能です。compile-fail documentationやAPI reviewを証拠にし、無理にunsafe captureでstateを覗きません。必要ならexecが外部のArc logへpushしたことだけを確認し、副作用が発生済みである点を示します。

budget patchのred testはrunへmax_stepsを渡せる新API設計から始めます。Noop non-progressが指定回数でBudgetExceededになり、trace件数が上限と一致することをassertします。0を一命令も許さない値にするか、minimum oneへclampするかはFuzzConfigのように曖昧にせず契約を決めます。jump loopも同じbudgetを消費します。normal haltはbudget errorより先に成功します。

raw trace pointer refactorではbehavior testだけでunsafe除去を証明できません。compiler/lintでunsafe block数を確認し、Miri等を追加証拠にする余地があります。reentrant callbackを許すかはFnMut alias contractの設計問題で、禁止するならrunning flagでdetectしてstructured errorにします。testではcallback内から同じVMを再実行し、期待するerrorをassertします。単なる「通常のtraceが呼ばれた」だけではunsafe invariantを十分に覆いません。

### 40.15 実践lab 5: LSP wireと座標をprotocol単位で検査する

LSP labはRust structのfield equalityで終えず、serialization後のJSON Valueを検査します。Error diagnostic一件をpublishし、top-level `jsonrpc`が文字列`2.0`、methodがpublishDiagnostics、paramsがobject、severityが数値1であることをprotocol oracleとしてassertします。現在の実装ではjsonrpcの欠落とseverityがstringであることによりredになります。このtestは完全なserver接続を必要とせず、wire schemaの差を局所化します。

修正ではinternal enumへserde renameを直接付け替えるより、wire DTO変換を追加します。そうすればdebug表示や既存のRust consumerを保てます。serialization failureを`{}`へfallbackせずResultで返すAPIにすると、caller migrationが必要になります。testでは正常なJSONだけでなく、error laneが隠蔽されないことをsignatureやfixtureで確認します。通常、owned stringやnumberだけではserde failureを起こしにくいので、custom serializerを注入できない設計ならfallback branchが事実上未試験であることを記録します。

decode labではparamsにstring、number、nested object、arrayを一つずつ入れます。現在のreturnがBTreeMap Stringなら、期待値はraw string、`"3"`、nested JSON text、array JSON textとなります。key順がsortされることも確認します。次に不正なjsonrpc version、missing method、unknown method、idありを渡し、どれがErrでどれが無視されるかを記録します。UnsupportedMethod enumの存在ではなく、実際のbranchに基づいて期待値を作ります。

座標labは`"😀x"`をsourceにします。parserのInputPositionがemojiの後をgrapheme column 2と表すなら、0始まりへ引いて1になります。一方UTF-16 clientではemojiが二つのcode unitなので、xのcharacterは2です。この差を具体的にassertします。修正後のconverterはsource prefixとbyte offsetを受け、UTF-16 encode lengthを数えます。line内だけをsliceし、byte offsetがUTF-8 boundaryかを検査します。CRLF normalizationがparserとclientで同じかどうかも別caseにします。

Range labではnegative clamp、reversed start/end、zero-width、multilineを試します。negative clampを互換維持するならwarning/auditが必要か判断します。reversed rangeはconstructor errorに変えるかnormalizeするかを選びます。勝手にswapするとupstream bugを隠すので、protocol boundaryではInvalidRange errorが明確です。zero-width diagnosticは正当なのでrejectしません。

最後に、raw messageを実際のLSP clientへ送るE2Eはこのunit labの外にあります。Content-Length framing、request ID、document URI/version、cancellationはhost ownerでtestします。局所的なwire DTO testがgreenでも、server準拠を宣言しません。逆にE2E failure時は、まずこの小さなschema testでcodecとtransportを分離できます。

### 40.16 実践lab 6: deriveとnested routeのeditor scenario

derive labではmetadataを意図的に重複登録するparserを作ります。Keyword `if`を二回、Symbol `if`を一回、doc付きRule Rを二回、docなしTokenを一回登録します。collect後、completionはKeyword pair一件とSymbol pair一件、hoverはRule duplicateが二件残り、docなしTokenは含まれないという現在のpolicyをassertします。これにより、dedupとfilterをconsumerごとに分離して理解できます。

parse failure版はmetadata登録後にfailするparserです。ReplyがErrでもcompletionが残ることをassertします。これを不正な成功modelと見るのではなく、partial editor dataという設計意図としてmodelへ明示的なflagを加える改善を考えます。flag追加後のtestでは`partial=true`とdiagnosticsに加えて、項目が空にならないことも確認します。編集中のsourceに対する有用性を保ちながら、consumerへ信頼度を伝えられます。

outline graphは三つのfixtureに分けます。R→A→Bのtreeは一つのrootとnested childを返します。R→A→B→AはRをrootとする有限treeを返し、再訪したAがleafになります。A↔Bだけのall-cycleはrootがなくemptyになります。改善案としてrootのないcomponentからlexicographically first nodeをsynthetic rootにするなら、cycle markerを付けないと通常のtreeと区別できません。testではnode数だけでなくmarker/pathもassertします。

route scenarioではouter span 1:1〜10:1、inner span 3:1〜4:1をouter-firstとinner-firstの二通りの順序で登録します。cursor 3:5の結果が登録順で変わる現在のbehaviorを固定します。specificity patch後はどちらの順でもinnerになります。tie caseとして同一spanの二routeを置き、first/last/errorのどれを採用するかを別途決めます。sortのunstable tieに委ねません。

end boundaryは隣接route A 1:1〜1:5、B 1:5〜1:9で試します。現在のinclusive policyではcursor 1:5が両方に含まれるためfirst winsになります。half-open修正後はBだけになります。parser Spanとの整合を取るならhalf-openが自然ですが、既存consumerがend cursorを内側と期待する可能性があるため、その点をmigration noteに残します。

InputPositionのbyteを意図的に矛盾させるcaseも必要です。line/columnがinnerでbyteがouterの場合、現在のresolverはinnerと判定します。validation追加後はInvalidPositionを返すか、sourceからline/columnを再計算します。registryはsource textを持たないため単独で再計算できず、upstreamにinvariantを要求する方が簡潔です。APIがOptionしか返さない場合、invalidとno routeを区別できないことも設計課題になります。

### 40.17 実践lab 7: test global stateとfuzz shrinkを隔離する

test facade labではparallel interferenceを意図的に作ります。二つのthreadをbarrierで揃え、各threadが異なるcase eventをrecordしたあと、一方がtakeを呼びます。取得したVecに二caseが入り、他方のtakeが空になる可能性を観測します。schedule依存でflakyなassertにする代わりに、record完了のbarrier後にmain threadがtakeして二件取得され、二回目のtakeで0件になることをassertすれば、global drain semanticsを決定的に示せます。

snapshot collisionでは、同じprocess内でRecord `output=alpha`を行い、別caseでRecord `output=beta`を行ってmismatchになることを確認します。store clear APIがないため、このtest nameはprocess内で一意にし、繰り返し実行時の残存も考慮します。random nameを使うと再現性を失うため、module pathと固定case IDを組み合わせます。context化patch後は二つのTestContextが同じlocal nameを独立して保存できることをassertします。

ordinary `test_with`のpanicはouter catch_unwindで捕捉し、その後のtake eventsにfailureが追加されていないことを確認します。ただし、他のtest eventがglobalに残っていると判定できないため、事前drainとserial実行が必要です。この不便さ自体がcontext化の動機です。改善後はtest_with内部でpanicをTestErrorへ変換しfailure eventを一件記録するpolicyにするか、panicはharnessへ任せるpolicyにするかを明示します。

fuzz length testではmax_bytesを1、2、8に設定して多数のcaseを生成し、bodyが受け取ったlengthを外部のMutex Vecへ記録します。1では0のみ、2では0または1で2が出ないこと、8では最大7以下であることをassertします。特定のseedで全lengthが現れることまでは保証しないため、全caseでupper boundに到達しないことを確認します。inclusive patch後は剰余を`max_bytes+1`相当にし、overflowと0のpolicyを決めます。

shrink failure変質fixtureでは、input内容に応じて異なるTestErrorKindを返します。元のinputではAssertionFailed、byte削除候補ではFuzzCrash相当のpanicとなるようpropertyを作ります。final error/contextが別のfailureをminimalとして採用してしまうことを観測します。改善後はoriginal failureのfingerprintをshrink predicateへ渡し、同じkindだけを採用します。messageの一致まで要求するとdynamic detailで縮まないことがあるため、property IDをTestErrorへ追加する案が安定します。

JSONL fail-open testでは、一時directory内のdirectory pathやpermission拒否pathを環境変数へ設定し、memory eventは残る一方でfile artifactが生成されないことを確認します。環境変数はprocess-wideなのでparallel testと競合します。そのため、scoped environment lockまたはsubprocessを使います。production runnerでJSONLが必須なら、library APIをResult化するだけでなく、CIがwrite failureをexit codeへ反映するE2Eも必要です。

### 40.18 実践lab 8: parser expectationとGolden更新を安全に設計する

AstRest labでは、消費位置とresult span endが異なるcustom parserを作ります。たとえば、入力全体を消費しつつ、返すAST spanは先頭一文字へ限定します。現在のtest DSLが`result.span.end.byte`からrestをsliceしている場合、実際には全消費していてもsource後半をrestと判定します。この赤testはReply restを公開しないrun result設計まで遡ります。修正ではtest helperだけで推測せず、parse resultへconsumed end/restを正式に保持します。

Recovered labは成功ASTとrecovery diagnosticを同時に返すparser fixtureを使います。`match_ast`がdiagnosticsの存在を一律拒否するならRecovered expectationも失敗する可能性があります。期待variantの名前だけで「recoveryを許す」と決めつけず、実際のbranchをtestします。改善ではfatal Error、recovery Warning/Info、recovered flagを分離し、Recoveredは許容code/countを指定できるようにします。Astは引き続きdiagnostic-freeを要求できます。

farthest error labではbyte3にroot cause、byte8にrecovery由来のsecondary errorを置きます。期待codeを切り替え、選択policyがbyte8だけを見ることを示します。別fixtureでpositionなしのfatalとpositionありのsyntax errorを共存させ、fatalが候補から落ちる現在のbehaviorを確認します。改善案は、severity/class priorityをpositionより優先するか、expectation側でselection policyを選べるようにすることです。

Debug pattern labでは、String literal内に二重spaceと単一spaceを持つASTを用意し、normalize後に区別できるかを確認します。Record matcherについても、field orderを変えたDebug implementationで壊れるかどうかを確認します。structural matcherへ移行するならTへvisitor traitを要求するか、serde Valueへ変換するcontractが必要になります。generic Tに対して完全なstructural traversalを追加制約なしで提供できるわけではありません。

Golden Verify labでは、temporary root内にinput/AST/errorを作ってpassさせたうえで、root外path、root内から外へのsymlink、missing expected file、Update modeがそれぞれrejectされることを確認します。環境変数設定はsubprocessまたはglobal lockで隔離します。scenarioのabsolute pathがsnapshotに入る場合、別のtemporary rootで同じ内容を作ると差が出ることをportable failureとして示します。

安全なupdaterは、Verify functionへhidden flagを足すのではなく別のownerに分けます。入力pathはroot内のexisting fileとしてcanonicalizeします。新規expected fileはleaf自体をcanonicalizeできないので、existing parent directoryをcanonicalizeしてroot containmentを確認し、leaf nameにseparatorやspecial componentがないことを検査します。同じdirectoryへexclusive temporary fileを書き出し、flushと必要に応じたfsyncを行ったうえでrenameします。既存fileを上書きするときはdiffとbackup policyをcallerへ提示します。

updater testでは、missing leafの作成、existing update、root escape、symlink parent、write途中のfailure、rename failureを扱います。Verify testでは更新後のartifactをread-onlyで比較します。二つのAPIを分けることで、CI tokenやsandboxへwrite authorityを与えず、developer authoringだけを便利にできます。Record/Updateのenum armがsourceにあるという理由だけで、security boundaryを曖昧にしたままreachableにはしません。

八つのlabに共通する型は、最初に現在のbehaviorを最小fixtureで反証可能にし、次に観測の限界を明示し、最後に改善後の期待を別testとして設計することです。これにより読者は本巻をAPI紹介として消費せず、source変更へ移れます。文章の厚みも同じ結論の反復ではなく、fixture選択、blocking回避、global隔離、型signatureの限界、migration testという実務上の判断へ使われます。

### 40.19 実践lab 9: auditを成功logと誤読しない

audit labでは一つのcollectorへsequence numberとpayloadを保存します。object、GC、VMを順に呼び、各eventがdomain operationのどの時点で出るかを外部side effectと比較します。object methodは外部counterを増やしてから成功します。collector eventのsequenceがcounter増加より前ならdispatch attemptであり、method completionではありません。methodをMethodNotFoundへ変えてもeventが残ることを確認すれば、成功logではないことが明確になります。

GC allocではDropProbeとaudit sequenceを組み合わせます。allocation auditがあっても値はreturn時にdropされるため、eventをlive object inventoryへ数えられません。root auditはmissing entry pinでも発火し得ます。release auditはentry map removal後にhookへ渡るため、hook panic時にcallerが失敗してもstateは既に変わっている可能性があります。observer failureとtransaction rollbackを別にtestします。

VMではtrace collector、audit collector、exec logへそれぞれsequenceを振ります。正常stepはtrace、audit、execの順になります。trace panicなら後二つはなく、audit panicならexecだけがありません。exec panicなら前二つが残りVmErrorになります。四fixtureを並べるとcatch boundaryがevent列として見えます。単に各callbackが一度呼ばれたとassertするより、障害時のprefixを契約にできます。

process-wide OnceCellはこのlabを難しくします。一つのtest binaryで最初に設定し、全scenarioのpayloadへcase IDを追加できるならfilterします。追加できないならscenarioをsubprocessごとに分けます。test順へ依存してsetterのAlreadySetを無視する方法は、別testのhookを誤って観測するので避けます。global APIのtestability不足をunsafeなresetで迂回する前に、productionでも複数embedding instanceを必要としないか検討します。

改善案はhook panicをcatchしてaudit failure counterへ送ること、operation resultとcorrelationできるcompletion eventを追加すること、scope付きsubscriberを許すことの三つです。ただしcompletion eventを追加するとevent volumeが倍になり、success/failure payload schema、method result privacy、GC released handlesの露出を決める必要があります。観測を増やす変更にもperformanceとsecurityのreviewが要ります。

testではattempt IDを発行し、attemptとcompletionが一対一であること、failure時にもcompletion statusがあることをassertします。hook自体が壊れた場合はこの一対一を作れないため、operation結果側のmetricと照合します。audit systemを絶対的なtruth sourceにせず、欠落を検知できるsequence gapやdropped countを持たせます。これが「eventを出す」から「運用で信頼できる観測」への設計差です。

### 40.20 実践lab 10: 一つのfailureを三projectionで追う

最後のlabはparser errorをtest diagnostic、runtime LSP diagnostic、JSONL eventへ流し、情報がどこで失われるかを追います。fixture diagnosticはstable code、Error severity、message、byte/line/column、note二件、extensionsにexpected tokensとcase IDを持ちます。sourceにはemojiを含め、coordinate変換も同時に観測します。

test DSLはError expectationでfarthest candidateを選び、code alias、message substring、positionを判定します。TestErrorへ変換した後のGuardDiagnosticはcodeが`test.failed`へ粗くなり、case name以外のcontextが落ちる可能性があります。ここで元parser codeとtest execution codeを同じfieldに押し込むと原因分類を失います。`test.failed`をouter code、parser codeをcause/contextとして保持する階層modelが必要です。

runtime LSP projectionは元diagnostic code/message/severity/rangeを写しますが、notes/extensionsを落とします。さらにgrapheme columnから0始まりへ引くだけならemoji後のUTF-16位置がずれます。publish serializationではseverity型とjsonrpc envelopeも検査します。同じ元errorでもtest runnerはcase中心、editorはdocument range中心であり、必要fieldが違います。完全copyではなく目的別projectionであることを明示します。

JSONL TestEventはactual/expected等の既知context keyだけを選ぶならparser expected tokensやnotesを含みません。file writeがfail-openならmemory bufferとartifactの内容も一致しません。labではmemory event、serialized line、LSP JSONを三つのJSON Valueとして比較し、各fieldが「保持」「変換」「意図的省略」「実装欠落」のどれかに分類される一覧をreview noteへ残します。

修正は全projectionへ巨大なextensions mapを無条件copyすることではありません。共通Cause DTOにorigin、stable code、source span、safe context allowlistを持たせます。notesはLSP related information、test reportのdetailsへ必要に応じて写します。path、source全文、secret-like valueはredaction policyを通します。coordinateはsource text ownerがUTF-16へ変換し、test側はbyteを正本として残します。

regression testは一つのgolden JSONへ三出力をまとめるより、projectionごとに必須fieldと禁止fieldをassertします。schema versionを持たせ、field追加が意図的reviewを要求するようにします。message全文は文言改善で壊れやすいのでcodeとstructured causeを中心にし、人間向けsnapshotは別にします。emoji、positionなしglobal error、multiple notes、large extension、unknown code aliasをparameterized caseにします。

このlabにより、errorが一つだからdiagnosticも一つの型で十分、という単純化を避けられます。domain error、test failure、editor diagnostic、audit eventはconsumerとauthorityが異なります。大切なのは情報を一切落とさないことではなく、どのownerがどの情報を必要とし、何を安全に公開し、lossをどのschema/testで説明するかです。V18の三consumer層はこの一件のfailureで再び接続されます。

読者はこの追跡結果を、実装変更時の確認票として保存できます。新しいfieldを足したときは三出力へ自動伝播すると仮定せず、各projectionの目的、公開範囲、位置単位、failure policyを再判定します。
