# Reml コンパイラ・ソースコード完全解説 V12

> **2026-09-21 current差分:** runtime capability検証の現行名は `CapabilityRequirementSet` / `verify_requirement_set` である。旧名を持つABI/aliasは撤去対象で、embedding mapと明示DSL exportはgraphから独立して維持する。

> **2026年12月の変更。** アクター、監査の型、設定の互換、環境情報の照会の公開 APIは、標準ライブラリを三層に分けたときに外しました。該当する節は、当時のソースの解説として残しています。現在の公開 API は [標準ライブラリの保守](../../../../libraries/std/maintenance.md) を参照してください。

## Runtimeを「標準関数の置き場」ではなく信頼境界として読む

V11では、共有MIRがtarget固有のLLVM IRへ変わり、検証されたときだけruntimeとlinkされるところまでを読みました。本巻ではlinkの反対側へ立ちます。backendが`reml_*` symbolをcallした先で、raw pointerはどのようにRust値へ変わり、どのauthorityが必要かを誰が判定し、OS/plugin operationの成功と失敗をどの形式で返し、何をauditへ残すのか。これがruntime coreの問いです。

runtimeは大きいです。Tier AのSCC2-6対象だけで108ファイル、約2MBあり、`lib.rs`だけで650KBを超えます。しかし、これを関数辞典として読むと構造を見失います。外部要求を次の五つの面で追います。

1. 表現面: C ABI、opaque handle、embedding context、RunConfigを安全なRust値へ変換する。
2. authority面: capability、stage、effect、manifest、plugin policyを検査する。
3. mechanism面: runtime bridge、scheduler、plugin engine、platform APIを実行する。
4. lifecycle面: register、load、attach、invoke、cleanup、release、rollbackを管理する。
5. observation面: stable error、diagnostic、audit envelope、metricを残す。

題材には「埋め込みhostがpluginをloadし、filesystem operationを要求する」流れを使います。hostはABI versionを渡してcontextを作り、manifest/RunConfigをloadします。plugin bundleはsignature、artifact digest、sandbox、stage/effectを検査されます。capability registryが`io.fs.read`を確認し、platform bridgeがfile operationを行います。成功でも拒否でもauditが残り、handle/contextが所定のownerにより解放されます。この一本の流れを分解すれば、108ファイルが同じ目的に向けてどう協働するかが見えます。

## 1　runtime facadeの外形

### 1.1 `lib.rs`はABI surfaceとRust module graphを重ねる

`runtime/src/lib.rs`は多くのmoduleを公開し、同時にC ABI exportを集約します。source languageから見たstandard runtime、Rust内部API、backendがcallするnative symbol、embedding hostがcallするC ABIが同居するため、同じfunction名でも利用境界を確認する必要があります。

facadeを読む最初の作業は、return型とownershipを分類することです。Rust `Result<T,E>`を返す内部function、`#[no_mangle] extern "C"`でinteger statusを返すfunction、raw pointer/lengthを返すlegacy ABI、version付き`AbiResult`を返すchecked ABIは、failureとlifetimeの表現が違います。安全な内部helperをC exportが薄く包む場合もあれば、compatibilityのためlegacy behaviorを保つ場合もあります。

### 1.2 runtime crateのfeatureとbuild/link境界

runtime manifestはmetrics、numeric、time等の領域featureとnative link/build dependencyを持ちます。V12はcore pathを扱いますが、featureがないとAPI実装が`FeatureUnavailable`を返す場面があります。compileできたsymbolの存在と、そのfeatureのsemantic実装が利用可能であることを区別します。

build scriptはnative archive/objectとRust runtimeのlink条件を作ります。既知baselineではFiber audit hook 7 symbolの未解決がruntime test binary linkを阻害した時期があります。SCC2-ED2ではnative-only consumerへGCC/Clang weak fallbackを置き、Rust runtime同時link時はstrong hookが優先されるようownerを分けて解消しました。`cargo test --no-run`と全integration testは成功しましたが、この結果をcross target全般や外部host独自のlink lineへ無条件に一般化してはなりません。

native object headerの参照カウントも改善cycleで変わりました。`reml_object_header_t.refcount`はC11/MSVC対応の32bit atomic型となり、retainはrelaxed、releaseはacquire-release、直前値が1のthreadだけがdestructorへ進みます。headerの8-byte layoutを維持するABI testと4-thread stressは成功しました。これは循環参照を解くcollectorではなく、worker間で同じobjectへretain/releaseが到達したときのcounter競合を閉じる変更です。

<!-- walkthrough -->
### 1.3 walkthrough 1: backend callからruntime ownerを探す

V11のIRに`declare @reml_runtime_unicode_to_casefold`があるとします。まずruntime `lib.rs`またはUnicode bridgeでexportを検索し、argumentのpointer/length、return ownership、free counterpartを読みます。次に`abi.rs`のdecoder利用、audit/capability guard、native allocatorを追います。symbol名一致だけでは、null、UTF-8、変更なしborrowed/ownedの契約は分かりません。

### 1.4 root facadeと領域facadeの境界

`capability/mod.rs`、`runtime/mod.rs`、`platform/mod.rs`、`system/mod.rs`は、それぞれdescriptor/registry、実行bridge、OS adapter、standard system facadeを再exportします。root `lib.rs`へ全algorithmを戻すのではなく、C ABI compatibility symbolだけがrootへ残る場合があります。変更時は正本ownerとcompatibility facadeを区別し、同じpolicyを二箇所へ実装しません。

```mermaid
flowchart LR
  B["backend generated call"] --> L["runtime lib/C ABI facade"]
  H["embedding host"] --> L
  L --> A["ABI decoder"]
  L --> C["capability/runtime core"]
  C --> P["plugin/platform/system"]
  P --> O["owned result + audit"]
```

<a id="runtime-abi-embedding-root"></a>

### 現行補足――2026-08-23追補――runtime ownerとMIR owner

コレクションのnative/runtime ownerとMIR interpreterの値モデルは別実装です。公開MIRのMap/Set/Iterはcapabilityを要求しない純粋sliceとして動きますが、Vec/Table/Cell/RefやI/O collectorはmut/mem/io等のruntime境界を持ちます。MIRで値が返ることからruntime ABI、embedding所有権、監査契約の一致を推測しません。

## 2　raw ABI入力を検査可能な値へ変える

### 2.1 raw pointerの安全性は一つのcheckでは得られない

C ABIでは、pointerとlengthが別引数になり、Rustのsliceや`&str`が持つ不変条件は消えます。`abi.rs`はdecoderとpanic sanitizerを集約します。commentが明記する通り、保証できるのはnull/length/alignment/UTF-8等であり、pointerが実際に読み取り可能なmemoryを指すこと自体はcaller契約に残ります。非nullだから安全、alignmentが合うから有効、とは言えません。

`AbiErrorCode`はnegative length、null+nonzero、overflow、invalid UTF-8、panic、null handle、magic/version/type/generation mismatch、released、misalignment、feature unavailable等をstable stringへ変換します。pointer addressやpanic payloadをerrorへ含めません。これは、機密/ASLR情報の漏洩と、Rust内部panic文字列へのABI依存を避けるためです。

### 2.2 pointer/lengthのdecision tree

長さが負なら`NegativeLength`です。i64をusizeへ変換できなければoverflowです。lengthが0ならnull pointerをempty sliceとして許す契約があり得ますが、nonzeroでnullなら拒否します。要素sliceならpointer addressが`align_of::<T>()`の倍数か調べます。byte列をStringとして使うなら最後にstrict UTF-8 decodeを行います。

```mermaid
flowchart TD
  I["ptr + i64 length"] --> N{"length < 0?"}
  N -->|yes| EN["negative_length"]
  N -->|no| U{"usize conversion?"}
  U -->|no| EO["length_overflow"]
  U -->|yes| Z{"length == 0?"}
  Z -->|yes| E["empty value"]
  Z -->|no| P{"ptr non-null/aligned?"}
  P -->|no| EP["null or misaligned"]
  P -->|yes| F{"UTF-8 required?"}
  F -->|invalid| EU["invalid_utf8"]
  F -->|valid/no| V["borrowed Rust view"]
```

<!-- walkthrough -->
### 2.3 walkthrough 2: nullとzero lengthをemptyとして扱う

callerが`data=null, length=0`を渡します。decoderはmemoryをdereferenceせずempty slice/stringを返します。これはC APIでempty bufferにnullを使える契約を便利にします。一方、`data=null, length=1`は同じnullでも拒否します。条件をpointerだけで判定すると正しいempty入力を拒否するか、危険なnonempty入力を受理します。

<!-- walkthrough -->
### 2.4 walkthrough 3: negative lengthをusizeへcastしない

`length=-1`を`as usize`でcastすると巨大な正数になり、`from_raw_parts`が途方もないsliceを作ろうとします。decoderはcast前にnegativeを検出し、`runtime.abi.negative_length`を返します。整数変換順序がmemory safetyへ直結する例です。

<!-- walkthrough -->
### 2.5 walkthrough 4: f64 sliceのalignmentを検査する

byte addressが4の倍数だが8の倍数でないpointerをf64 sliceとして受けると、architectureによってunaligned accessまたはRust UBになります。decoderは要素alignmentを先に検査し`misaligned_pointer`を返します。ただし8の倍数でもallocation範囲内とは保証できません。この残存preconditionをSafety文書へ明記します。

<!-- walkthrough -->
### 2.6 walkthrough 5: invalid UTF-8をlossy変換しない

identifier、manifest、diagnostic codeのように正確なtext identityが必要なABIでは`String::from_utf8_lossy`を使わずstrict decodeします。invalid byteをreplacement characterへ変えると、capability IDやpathが別名へ化け、policy lookupが意図せず変わります。error code`runtime.abi.invalid_utf8`で拒否します。

### 2.7 checked result envelope

`AbiResult`はABI version、status、value pointer、borrowed static error codeを固定layoutで返します。success時はstatusが0でerror codeはemptyです。error時はstatusが1でvalueがnull、error codeはstable error codeになります。`AbiF64Result`、optional f64、linear model record、owned handle resultも同じ原則を型別に持ちます。

statusとvalueを両方見る必要があります。error時のscalar 0.0は意味を持ちません。Optionalの`has_value=0`はsuccess Noneとerrorの双方で現れうるため、先にstatusを見ます。C側がzeroだけを見て成功/Noneと誤認しないようheader/APIを同期します。

<!-- walkthrough -->
### 2.8 walkthrough 6: panicをstable errorへ正規化する

checked entryは`catch_unwind(AssertUnwindSafe(...))`でRust panicを捕捉し、`AbiErrorCode::Panic`へ変換します。panic payloadやbacktraceをC境界へunwindさせません。`AbiResult::caught`は正常値、通常AbiError、caught panicを二段Resultから一つのenvelopeへ畳みます。panic後も内部global stateが一貫する保証は別であり、poisoned lock等を無条件に継続しません。

### 2.9 versioned opaque handle

`AbiHandle<T>`はmagic、ABI version、kind、valueをBoxで所有し、`Box::into_raw`でopaque pointerとして渡します。borrow時にはnull、magic、version、kindを検査し、expected型が一致する場合だけ`&T`または`&mut T`をoperation closureへ渡します。consume/releaseでは`Box::from_raw`で所有権を取り戻し、一回だけdropします。

```mermaid
flowchart LR
  R["Rust T"] --> B["Box<AbiHandle<T>>"]
  B --> O["opaque *mut c_void"]
  O --> H["magic/version/kind check"]
  H -->|borrow| BR["temporary &T / &mut T"]
  H -->|consume| C["Box::from_raw + T"]
  C --> D["drop/release once"]
```

<!-- walkthrough -->

### 2.10 walkthrough 7: diagnostic builderをdiagnosticとして使わない

callerが`DiagnosticBuilder` kindのhandleを、完成した`Diagnostic`を要求するentryへ渡します。pointerが有効でmagic/versionも一致していても、kindが異なるため`handle_type_mismatch`になります。Rustのgeneric castだけで`T`を信じると、異なるlayoutを読んでUBになります。runtime tagはtype erasure後の最低限の動的型検査です。

<!-- walkthrough -->
### 2.11 walkthrough 8: owned handleを一回だけreleaseする

最初のreleaseでは、header検査後にBoxを復元してdropします。同じraw pointerを再度渡すこと自体がcaller contract違反であり、freed memoryのheaderを読む危険があります。別のgeneration registryを持つchecked owned handleではreleased/generation mismatchを検出できますが、すべてのlegacy pointerがuse-after-freeを安全に検出できるわけではありません。C API文書では「release後はpointerを使用しない」ことを必須条件にします。

### 2.12 generationが防ぐABA

allocatorが解放されたaddressを別objectへ再利用すると、pointer値だけでは古いhandleと新しいhandleを区別できません。`AbiOwnedHandle { pointer, generation }`はowner registryが発行した世代をcallerへ返し、操作時に照合します。addressが同じでもgenerationが異なればstale handleとして拒否します。これはpointerの一般的な有効性の証明ではありませんが、managed handle registry内のABAを減らします。

### 2.13 `anyhow.rs`互換facade

rootの`anyhow.rs`はerror convenience/compatibilityを提供しますが、C ABIのstable error contractは`AbiErrorCode`やdomain errorがownerです。内部のcontext-rich errorをそのままABI文字列へ露出すると、version compatibilityを壊します。内部chainはdiagnostic/auditへ、外向きの判定はstable codeへ分けます。

## 3　embedding contextのlifecycle

### 3.1 contextはhost sessionの所有単位である

`RemlEmbedContext`はABI version、loaded source、last errorを持ちます。`reml_create_context`がBoxを作成し、callerへ所有権を移します。loadがsourceをcontextへ置き、runがloaded stateを使い、last error accessorがcontext内のCStringへのborrowed pointerを返し、disposeがBoxを回収します。同一contextは内部可変であり、thread-safeではないと文書化されています。

現状commentはPhase 4最小flowで、load/runの雛形です。実compiler/execution engine全体を内包する完成embeddingと過大評価しません。重要なのはABI version、target、argument、state、error、audit、ownershipの骨格です。

```mermaid
stateDiagram-v2
  [*] --> Created: reml_create_context
  Created --> Loaded: reml_load_source
  Loaded --> Loaded: load replacement
  Loaded --> Ran: reml_run
  Created --> Error: run before load
  Error --> Loaded: valid load
  Created --> Disposed: reml_dispose_context
  Loaded --> Disposed: reml_dispose_context
  Ran --> Disposed: reml_dispose_context
```

<!-- walkthrough -->
### 3.2 walkthrough 9: ABI mismatchでcontextを作らない

hostが`0.2.0`を渡し、runtimeが`0.1.0`を要求する場合、statusは`AbiMismatch`となり、out pointerへ有効なcontextを置きません。auditにはentrypointとrequested ABIを記録します。近いversionだからといって受理してfield layoutを推測することはしません。version negotiationを将来導入するなら、supported rangeとfeatureを構造化します。

<!-- walkthrough -->
### 3.3 walkthrough 10: null out pointerを先に拒否する

ABI stringが正しくても`out_context=null`なら結果を書き込めないため、InvalidArgumentとなります。C stringを読む前にout pointerを検査することで、不必要なinput dereferenceを避けます。失敗時のauditではABIをunknownとするなど、読めた情報だけを記録します。

<!-- walkthrough -->
### 3.4 walkthrough 11: load前runをcontext errorへする

created直後にrunすると、loaded sourceはNoneの状態です。process panicやnull dereferenceにはせず、contextのlast errorを設定してError statusを返します。callerは`reml_last_error`でborrowed messageを読み取ります。次のvalid loadでerror stateをどうclear/updateするかはsource contractで確認します。

### 3.5 last error pointerの寿命

last errorはcontext内の`CString`がownerであり、返される`*const c_char`はborrowedです。次の`set_error`またはcontextのdisposeで無効になります。callerがfreeしてはいけません。長く保持するならcopyします。C APIではowned/borrowedの一語がmemory safetyを決めます。

<!-- walkthrough -->
### 3.6 walkthrough 12: NULを含むerrorをsanitizeする

`CString::new`は内部NULを拒否します。`set_error`は失敗時に`unknown error`へfallbackするため、last error accessorが不正なC stringを返すことはありません。元の詳細は失われるため、内部のdiagnostic/auditへ別途残す余地があります。C文字列との互換性を優先したfallbackです。

### 3.7 supported target gate

embeddingは`is_supported_target`でtarget条件を確認し、対象外であればUnsupportedTargetを返します。compileできるcfgとhost runtime supportは分けて扱います。このgateだけでgenerated programのtarget compatibilityやnative library availabilityが保証されるわけではありません。V10/V11のtarget/link gateと重ねて適用します。

### 3.8 embedding audit

各entrypointは`native.embed.*` metadataを持つAuditEventをprocess-wideのMutex Vecへ記録し、`take_embed_audit_events`がdrainします。これにより、create/load/run/disposeの成功・失敗を再構成できます。takeが消費的である場合、2つのconsumerが同じeventsを独立して取得できません。production sinkへのforwardingとtest bufferの責務は区別します。

<!-- walkthrough -->
### 3.9 walkthrough 13: disposeをauditしてからownerを回収する

validなcontext pointerをBoxへ戻してdropし、entrypoint/ABIのauditを残します。auditの作成にcontext fieldが必要なら、free前にcopyします。nullのdisposeをidempotentなno-opにするかInvalidArgumentにするかはAPI contractで固定し、callerとtestを一致させます。

### 3.10 runtime bridge ABI

`runtime_bridge_abi.rs`はbridgeのregister/describe/acquire、capability verify、conductor contractの結果をC ABI用のowned handleへ包みます。platform helper failureは`PlatformError::CapabilityDenied`等へ変換します。ABI decoder、domain policy、result envelopeの三層を分けることで、pointer errorとcapability denialを同じstatus文字列へ潰しません。

### 3.11 Unicode casefold bridge

casefold FFIは入力をABI decoderで検査し、Unicode処理へ渡します。変換結果が元と同じ場合にborrowedの入力を返すのか、常にowned allocationを返すのか、変更時だけnative allocator所有のdataを返すのかをcaller契約で明示します。出力pointerとlengthだけではownershipが分からないため、release functionまたはresult tagが必要です。

<!-- walkthrough -->

### 現行補足――Cycle 4追補: embedding handleのthread owner {#cycle4-v12-embedding-affinity}

`RemlEmbedContext`はCからopaque pointerに見えますが、内部には生成時の`ThreadId`が保存されます。load、run、last_error、disposeは最初に現在のthreadとownerを比較します。違反はpanicやlock待ちではなく、追加されたstable status `WrongThread = 5`で拒否されます。last_errorでも、wrong threadからは内部文字列を借用させません。

内部stateは`Mutex<RemlEmbedState>`へまとめられています。ただし、このMutexを「どのthreadからでも使える」というpermissionと解釈してはなりません。同期は内部可変状態の一貫性を守るmechanismであり、public policyはthread-affineのままです。policy検査を先に行い、その後でstateをlockする順序が重要になります。

disposeもowner threadだけが`Box::from_raw`へ進みます。wrong threadからのdisposeはpointerを生かしたまま拒否され、ownerが後で正しく解放できます。解放済みpointerをもう一度渡すdouble-disposeは、C callerが既に無効なpointerを参照する問題であるため、現行layoutだけでは安全に検出できません。generation付きregistryを導入するまではcaller obligationとして残ります。

### 3.12 walkthrough 14: invalid UTF-8をcasefoldへ入れない

byte列がUTF-8でなければ、Unicode algorithmを呼ばずにABI errorを返します。lossy decodeしてcasefoldすると、入力byteのidentityを失い、security normalizationが予期せぬ文字列へ作用します。decoderがalgorithmのpreconditionを担います。

## 4　capabilityをdescriptorとhandleへ分ける

### 4.1 capabilityはbooleanでない

Reml runtimeのcapabilityは「利用可能=true」というflagではありません。`CapabilityDescriptor`はID、stage、effect scope、metadata/provider、manifest path、last verified timestampを持ちます。個別capability型はIO adapter/operation、scheduler/model、sandbox/security、memory、process、signal、hardware等の追加metadataを持ちます。

descriptorは共通query/verificationに必要なpolicy面、handleは実体/個別metadataへ到達するmechanism面です。この分離によりregistryは異種capabilityを一つのindexへ置きつつ、必要なconsumerは型付きhandleへdowncastできます。

### 4.2 17種類の`CapabilityHandle`

handle enumはGC、IO、async、fiber、collections、audit、metrics、memory、security、native、plugin、actor、process、system、signal、hardware、realtimeを列挙します。各variantは`descriptor()`で共通descriptorを返し、`kind()`で動的型、`as_io()`等で安全なoptional referenceを返します。誤ったkindをerrorとして返す変換APIもあります。

```mermaid
flowchart TD
  H["CapabilityHandle enum"] --> D["common CapabilityDescriptor"]
  H --> I["IoCapability metadata"]
  H --> S["SecurityCapability metadata"]
  H --> P["PluginCapability metadata"]
  H --> F["Fiber/Async/Process/... metadata"]
```

<!-- walkthrough -->
### 4.3 walkthrough 15: IO handleをsecurityとして読まない

registryからIDでhandleを得たconsumerが`as_security()`を呼ぶとNoneになります。descriptor effectに`security`文字列が含まれてもvariantはIOのままです。effect tagとhandle kindを同一視しません。型付き操作が必要ならexpected/actual kindを持つerrorにします。

### 4.4 provider metadata

`CapabilityProvider`はbuiltin、plugin等の供給元を区別し、security metadataはisolation level、permission、sandbox profile、signatureを持ちます。plugin由来のdescriptorにはmanifest pathやverification timestampが重要になります。ID/stage/effectが同じでもproviderが違えばaudit/更新policyが異なりえます。

### 4.5 個別laneを読む方法

actor/async/fiber/gc/IO/memory/process/realtime等のfileは、多くがdescriptorと固有metadataを組にしたimmutable capability型を定義しています。全getterを逐語説明するより、不変条件を読みます。constructorがdescriptor kindとmetadataを一致させるか、外部からdescriptorを差し替えられるか、default metadataが実targetを偽らないか、registry builtin factoryが正しいvariantを作るかを見ます。

<!-- walkthrough -->
### 4.6 walkthrough 16: IO capabilityのoperation集合を確認する

`io.fs.read` builtinはFileSystem adapter、Read operation、Stable stage、`io`/`fs.read` effectを持ちます。`io.fs.write`はWriteと`mem`を追加します。IDだけを見てread/writeを許可せず、descriptor effectと固有operation metadataを一致させます。consumerがWrite operationを要求してread handleを得たら拒否します。

<!-- walkthrough -->
### 4.7 walkthrough 17: TLSがないtargetでfiberを登録しない

`builtin_capabilities`はtargetがthread-local storageを支援するか調べ、trueならruntime.fiberを追加してnative hookへ1を渡し、falseなら登録せずhookへ0を渡します。compile featureだけでfiberを利用可能とはしません。target-dependent registrationはcapability list/audit/cache identityへ反映されます。

### 4.8 capability security profileの順序

sandbox profileは厳格度順を持ち、plugin policyが要求profileと実profileを比較します。文字列のalphabetical orderでは比較しません。profile名追加時は順位、serialization、default、production permissive判定を同時に更新します。

### 現行補足――RFESH追補: runtime authority・continuation・panic境界 {#rfesh-v12-runtime-safety}

runtimeはfrontendのeffect名だけを信用せず、非local declarationのcapability ID、stage、grant、scopeを照合します。`local` effectが未処理のままnative fallbackへ到達することも許可しません。legacy-unresolved metadataからauthorityを作らないという規則は、互換readerとruntimeの双方で守ります。

continuationはsingle-shotであり、null resume、多重resume、未処理operationを決定的なruntime failureにします。focused testはresume後の値とresumeしないmatching boundary abortを別caseで固定します。panic exportは`panic(ptr)`を正準ABIとし、embeddingがcatchしてstable errorへ変換する場合だけ外向きpanic effectを閉じます。索引はeffect handler runtime、continuation consumed state、capability registry/verification、panic export、audit metadataです。

## 5　process-wide registryを安全に使う

### 5.1 singletonの構造

`REGISTRY`は`Lazy<RwLock<Option<&'static CapabilityRegistry>>>`でprocess全体のinstanceをcacheします。registry内部もentriesとaudit eventsを別`RwLock`で守ります。初期化時にbuiltin capabilityと有効なplugin manifestを取り込みます。test reset用lockとleaked storageがあり、通常参照とresetを直列化します。

singletonは便利ですが、test isolation、environment dependency、parallel mutation、lifetimeを複雑にします。`&'static`を得るためinstanceをleakする設計では、process lifetimeと同じであることを前提にします。test resetで既存referenceをdanglingにしないため、古いregistryを保持する工夫があります。

### 5.2 entriesはmapとordered keysを併用する

`CapabilityEntries`はID→entryのHashMapと登録順Vecを持ちます。lookupはmap、describe/CLIの安定順はordered keysを使います。map iterationだけでは順序が不定になります。登録重複を拒否し、成功時だけ両方を更新する必要があります。

```mermaid
flowchart LR
  R["register handle"] --> K{"ID exists?"}
  K -->|yes| E["duplicate error + audit"]
  K -->|no| M["insert map"]
  M --> O["append ordered_keys"]
  O --> A["registration audit"]
```

<!-- walkthrough -->
### 5.3 walkthrough 18: duplicate IDを上書きしない

pluginがbuiltin `io.fs.read`と同じIDを登録しようとします。後勝ちで上書きすればtrusted builtin policyがplugin metadataへ置換されます。registryはduplicate errorを返し、既存entryとordered listを保ちます。provider/stageが同じでも明示的更新APIなしには拒否します。

### 5.4 builtin listはtarget/runtime contractのsnapshot

builtin factoryにはfilesystem/network、memory/security、async、process/signal/system、native platform symbols、time、collections Ref、audit/metrics、native embedding capabilityが並びます。StageはStable/Beta/Experimentalが混在し、effect scopeも異なります。listはドキュメントだけでなくactual registry stateを作るsource of truthです。

ただし個別stdlib implementationの存在とbuiltin登録の一致には別のauditが必要です。descriptorがあるがsymbol/operation未実装、実装があるがdescriptor未登録というdriftをtestします。V13以降でconsumer側を詳しく読みます。

<!-- walkthrough -->
### 5.5 walkthrough 19: reml_capability CLIでregistryを観測する

`reml_capability list --format json`はschema version付きでdescriptor一覧を出します。ID、stage、effect、provider、metadataを確認できます。これはruntime processが組み立てたregistryの観測であり、OS permissionや外部service到達性のprobe結果ではありません。JSON orderが登録順で安定することはdiffに有用です。

### 5.6 audit eventの二つのsink

`record_audit_event`はまず`REML_EFFECT_LOG_PATH`へ一行JSONをappendし、未設定/書込み不能ならstderrへfallbackし、さらにin-memory Vecへpushします。外部log failureでcapability verification本体をpanicさせない一方、stderr副作用がtest/outputへ混ざります。

file appendとmemory pushは一つのatomic transactionではありません。file write後にlock poison等でmemory記録が失敗する可能性、複数processのappend interleave、disk fullを考えます。audit delivery保証をat-most/at-least-onceのどれとするかは別設計です。

<!-- walkthrough -->
### 5.7 walkthrough 20: effect log pathが開けない場合

親directoryが存在しないpathまたは権限拒否ならopenに失敗し、同じlineをstderrへ出します。その後memory auditへ記録します。capability allow/denyのresult自体はlog pathの可用性で変えません。security-critical auditを必須にするmodeならfail-closed policyを別に設計する必要があります。

### 5.8 test resetとparallelism

`reset_for_tests`はglobal stateを入れ替えるため、parallel testから無秩序に呼ぶと別testのregistryが変わります。専用`REGISTRY_TEST_LOCK`で通常参照とresetを直列化し、old registryをdropせず保持します。test helperがあることをproduction hot reload APIと解釈しません。

<!-- walkthrough -->
### 5.9 walkthrough 21: environment plugin manifestをtest間で隔離する

<!-- walkthrough -->
環境変数から追加 capability を読むテストは、値を設定して assertion を置くだけでは不十分です。registry は process-wide であり、環境変数も process-wide であるため、並列テストが同じ二つの状態を共有します。読むべきものは個々の assertion より、test helper が取得する mutex、registry の reset、環境変数の退避と復元の順序です。退避前に上書きすれば呼出し元の環境を失い、reset 前に mutex を解放すれば別テストが途中状態を見ます。ここは製品コードの singleton 設計が試験設計へ直接現れる場所です。

<a id="runtime-capability-stage-registry"></a>

## 6　Stage、effect、manifest を一つの検証経路として読む

### 6.1 Stage は版番号ではなく利用許可の強さである

`StageId` は `Experimental`、`Alpha`、`Beta`、`Stable` の四値を持ち、導出された `Ord` だけに依存せず `stage_rank` で比較規則を明示します。これは enum の宣言順変更を互換性規則と取り違えないための小さい防波堤です。Stage が表すのは実装の新旧ではありません。ある capability を、どの程度の安定性を期待する呼出し元へ露出してよいかという契約です。

`StageRequirement` の二つの形は意味が異なります。`Exact(Beta)` は Stable を拒否します。これは一見奇妙ですが、Beta 固有の試験や移行作業を行う利用者にとっては必要な指定です。`AtLeast(Beta)` は Beta と Stable を受け入れます。Stage を単純な最小バージョンとして扱うと、この差を失います。

```rust
match self {
    StageRequirement::Exact(expected) => rank(actual) == rank(expected),
    StageRequirement::AtLeast(threshold) => rank(actual) >= rank(threshold),
}
```

### 6.2 walkthrough 22: `beta` と `at_least:beta` を区別する

<!-- walkthrough -->
文字列 parser は接頭辞のない `beta` を `Exact(Beta)` にします。したがって設定ファイルで `beta` と書いた利用者は Stable 実装を自動的には受け入れません。読解では `FromStr`、`Display`、serde 表現を往復して確認します。表示が `exact(beta)` なのに parser が `exact:beta` を受けるような非対称も、診断メッセージを設定へコピーする際の注意点になります。仕様文だけでなく、この文字列表現の境界までが利用者契約です。

### 6.3 Stage probe は判定結果だけでなく証拠を残す

runtime bridge registry は capability 名、要求 Stage、実際の Stage、成否、metadata を `BridgeStageRecord` として残します。ここで重要なのは、判定と記録を別々の呼出し側へ任せないことです。拒否された場合にだけ記録を忘れると、最も調査したい失敗が監査から消えます。`record_stage_probe_with_metadata` は、判定時点の入力を snapshot として持たせる役を担います。

```mermaid
flowchart LR
  R["StageRequirement"] --> P["probe"]
  A["actual StageId"] --> P
  P -->|match| H["handle取得"]
  P -->|mismatch| E["診断"]
  P --> S["BridgeStageRecord"]
  S --> O["audit / debug"]
```

### 6.4 walkthrough 23: Stage mismatch の発生地点を特定する

<!-- walkthrough -->
Stage mismatch を見たら、capability の登録値だけを直してはいけません。まず要求を作った manifest または bridge descriptor、次に registry に登録された実値、最後に probe record の三点を比較します。要求が `Exact` か `AtLeast` かも確認します。この三角測量により、古い manifest、誤った builtin descriptor、単なる表示上の取り違えを分離できます。修正対象は最終的な比較式ではなく、誤った事実を供給した層です。

### 6.5 effect は実行した操作の分類である

capability は「何を使えるか」、effect は「何を起こそうとしているか」を表します。File capability を取得できることと、write effect が許可されることは同じではありません。descriptor に required effects を持たせる設計は、API 名だけから副作用を推測しないためにあります。execution bridge は required capabilities と required effects の双方を確認し、どちらか一方を満たしただけでは取得を成功させません。

この区別は監査にも効きます。capability acquisition は権限の取得を示し、effect record は操作の試行または実行を示します。同じイベント列へ潰すと、「権限を持っていたが使わなかった」と「権限なしで試みて拒否された」を区別できません。

### 6.6 walkthrough 24: required effect の欠落を API 不在と誤診しない

<!-- walkthrough -->
bridge の取得が失敗したとき、`describe_bridge` が descriptor を返すなら登録自体は成功しています。次に required capabilities、required effects、target profiles、required stage の順で見ます。effect が足りない場合、関数シンボルや native library を探しても直りません。拒否は実装探索より手前の policy 層で起きているからです。エラー variant と diagnostic metadata に不足集合が保存されるかを確認すると、層を越えた誤診を避けられます。

### 6.7 manifest は宣言を runtime descriptor へ翻訳する

manifest bridge の仕事は JSON/TOML の構文解析だけではありません。外部表現にある capability 名、Stage、effect、build/plugin 情報を runtime が検証できる型へ写し、不足・重複・不正値を診断へ変換します。ここで「文字列を通した」ことと「意味が成立した」ことを分けます。serde が成功しても、未知の capability、矛盾する artifact route、満たせない target profile は意味検証で拒否されえます。

```mermaid
flowchart TD
  T["manifest text"] --> D["deserialize"]
  D --> S["schema / field validation"]
  S --> C["capability・stage・effect 解決"]
  C --> B["bridge/plugin descriptor"]
  B --> G["registry gate"]
  D -. syntax error .-> X["diagnostic"]
  S -. semantic error .-> X
  C -. unresolved .-> X
  G -. runtime mismatch .-> X
```

### 6.8 walkthrough 25: parse success 後の failure を追う

<!-- walkthrough -->
manifest の読み込みが失敗したという報告に対して、最初から parser を読むのは効率が悪いです。エラーが `PluginLoadError`、manifest validation、registry/bridge error のどこから変換されたかを見ます。parse success の後に capability class が解決され、artifact precedence が選ばれ、signature と sandbox が検証されます。したがって入力ファイルが構文的に正しくてもロードは失敗します。エラー変換が元の分類と manifest path を保持しているかが、診断品質の要点です。

### 6.9 target profile は cfg と同じではない

Rust の `cfg(target_os = ...)` は、そのバイナリにどの実装をコンパイルするかを決めます。manifest や bridge descriptor の target profile は、コンパイル済み runtime が対象 artifact を利用してよいかを決めます。前者は build-time、後者は run-time の境界です。両者を同じ名前で扱うと、Linux で Windows artifact を拒否する正常動作を「コードがコンパイルされていない」と誤解します。

### 6.10 walkthrough 26: capability gate の完全な読み順

<!-- walkthrough -->
完全な読み順は、宣言の parse、ID の正規化、descriptor lookup、Stage 判定、target 判定、effect 判定、handle の取得、audit 記録です。各段階は前段の成功を前提にし、失敗した場合は後段を実行しません。特に audit は成功だけを記録するのではなく、拒否の理由を観測可能にする必要があります。この順序を紙に書き出すと、108 ファイルを横断する処理も一つの検証 pipeline として読めます。

## 7　診断、監査、metrics を「観測の三層」として読む

<a id="runtime-audit-diagnostics-metrics"></a>

### 7.1 三層は同じログの別名ではない

診断は、呼出し元が次に何を直すべきかを伝える構造化された失敗です。監査は、誰がどの gate を通過したか、あるいは拒否されたかを後から追跡する記録です。metric は回数、時間、量を集約して傾向を見る観測値です。一つの `println!` に三役を負わせると、利用者向け文言の変更が監査 parser を壊し、cardinality の高い path が metric backend を圧迫します。

| 層 | 主な問い | 代表的な寿命 | 個別識別情報 |
|---|---|---|---|
| diagnostic | 今回なぜ失敗し、何を直すか | 呼出し／CLI 実行 | 必要な範囲で保持 |
| audit | どの判断がいつ行われたか | process または永続 sink | policy に従って保持 |
| metric | 全体として増減しているか | 集約 window | 原則として抑制 |

### 7.2 GuardDiagnostic は gate の語彙を統一する

Stage guard、system API、DSL、errors API がばらばらの文字列を返すと、同じ拒否が異なる分類になります。`GuardDiagnostic` と diagnostic API は code、message、metadata を組み立てる共通路を提供します。code は機械的な分岐に使い、message は人が読みます。metadata は requested/actual stage、capability、target、manifest path など、その場でしか得られない文脈を運びます。

### 7.3 walkthrough 27: message ではなく code から調べる

<!-- walkthrough -->
利用者からエラーメッセージの一部だけが届いた場合でも、ソース探索は文言より diagnostic code を優先します。文言は翻訳や説明改善で変わりうるが、code は tooling と test の契約です。code を生成する constructor、metadata を追加する bridge、最終表示を行う CLI の順に追うと、意味と表現を分離できます。文言にしか現れない情報があれば、構造化 metadata へ移す候補です。

### 7.4 audit bridge は領域イベントを共通 envelope へ写す

embedding、capability registry、plugin、system は異なる event を生みます。audit bridge は、それらを timestamp、category、action、outcome、details のような共通 envelope へ移します。ただし領域固有の意味を捨ててはいけません。plugin signature rejection と Stage mismatch を単なる `failed` に潰せば、監査は件数しか答えられません。

```mermaid
flowchart LR
  E["embedding"] --> A["audit envelope"]
  C["capability"] --> A
  P["plugin"] --> A
  S["system"] --> A
  A --> M["memory snapshot"]
  A --> F["effect log / sink"]
  A --> D["diagnostic metadata"]
```

### 7.5 walkthrough 28: audit sink failure を本体 failure と分ける

<!-- walkthrough -->
監査ファイルを開けないときの方針は領域ごとに勝手に決めません。操作を fail-closed にするのか、stderr と memory sink へ退避して本体を継続するのかは threat model に依存します。registry の effect log は fallback を持つが、それを plugin signature 検証へ無条件に適用してよいわけではありません。コードを読む際は sink の失敗が戻り値へ伝播する箇所と、fallback event 自体が記録されるかを確認します。

### 7.6 metric point は label の境界を守る

metric は値だけでなく label 設計が重要です。capability ID や outcome のような有限集合は label に向くが、絶対 path、自由形式 message、plugin が与える任意文字列は cardinality を無制限に増やします。`metric_point` は測定名、値、限られた属性を構造化します。この層を通すことで、個別事象は audit、集約可能な分類は metric という分担を保てます。

### 7.7 walkthrough 29: 一件の plugin failure を三層へ投影する

<!-- walkthrough -->
signature digest が一致しない事例を考えます。diagnostic は plugin ID、期待した検証方針、修正の方向を示します。audit は install route、algorithm、失敗分類、時刻を記録します。metric は `plugin_verify_total{outcome="digest_mismatch"}` のような有限 label に対して値を一つ増やします。manifest 全文や署名値を metric label に入れません。三つの出力を並べると、何をどこへ置くべきかが明確になります。

### 7.8 Stage guard の観測は判定と同じ transaction に置く

gate 判定後、別関数で metric と audit を記録すると、途中 panic や early return で観測が欠落します。理想的には判定結果を値にし、その値から diagnostic/audit/metric を派生させます。現在の実装を読むときも、「判定した branch の全てが観測へ到達するか」を確認します。成功 path だけに counter があり拒否が見えない、という偏りは運用時に重大です。

### 7.9 walkthrough 30: missing observation を test する

<!-- walkthrough -->
guard test は戻り値だけでなく、記録された event と metric point を回収します。成功、Stage 不足、capability 不在、target 不一致の各ケースで category と outcome を確認します。global collector を使うなら reset と排他が必要です。順序を契約にする必要がなければ集合として比較し、順序が因果を表すなら sequence を明示的に assertion します。

### 7.10 監査データそのものを新しい攻撃面にしない

監査へ raw source、secret、署名 material、環境変数値を無制限に入れると、観測系が情報漏えい経路になります。system env の操作では key と outcome だけで十分な場合が多いです。plugin path も canonical absolute path が必要か、論理 locator で足りるかを検討します。sanitize は panic message だけの問題ではありません。永続化される全ての details が信頼境界を越えます。

### 7.11 walkthrough 31: audit event の情報最小化をレビューする

<!-- walkthrough -->
新しい event field を追加するレビューでは、デバッグに便利かだけでなく、値の出所、寿命、sink のアクセス制御、cardinality、再識別可能性を問います。source text を残したい要求には hash、長さ、安定した error code で代替できないか検討します。必要な文脈を失わず、秘密を保存しない設計が目標です。

## 8　runtime execution bridge と structured concurrency

<a id="runtime-execution-bridge-scope"></a>

### 8.1 bridge は backend と OS の間の意味境界である

backend が生成する call は低水準でも、runtime bridge は単なる関数 pointer table ではありません。descriptor に Stage、required capabilities/effects、target profile、metadata を持たせ、取得時に policy を検証します。handle は検証済みという事実を表します。この形により、backend は個々の OS 条件や plugin policy を再実装せず、runtime が一貫した拒否と監査を提供できます。

### 8.2 descriptor、registry、handle の三段階

descriptor は「何が必要か」、registry は「何が登録されているか」、handle は「この取得では条件を満たしたか」を表します。descriptor を直接実行可能 object として露出すると、検証前の記述と検証後の権限が同じ型になります。三段階は capability registry と同じ読み方ができます。

```mermaid
stateDiagram-v2
  [*] --> Described: descriptor生成
  Described --> Registered: 重複・形式検査
  Registered --> Acquired: stage/capability/effect/target成功
  Registered --> Rejected: gate失敗
  Acquired --> Invoked: bridge呼出し
  Rejected --> [*]
  Invoked --> [*]
```

### 8.3 walkthrough 32: duplicate bridge を初期化失敗として読む

<!-- walkthrough -->
同じ ID の bridge 登録を上書きすると、初期化順によって実体が変わります。`register_bridge_rejects_duplicate_id` は map の都合を試すのではなく、起動の決定性を守る試験です。重複時の descriptor を audit/diagnostic に出す場合も、秘密を含む metadata を丸ごと表示しません。builtin と plugin の衝突なら provider 情報を示すのが有効です。

### 8.4 task scope は子 task の所有者を失わない

structured concurrency の中心は、task を spawn できることではなく、誰が終了を待ち、誰が取消し、どこへ失敗を返すかです。`task_scope` は子を scope に登録し、scope 終了時の join/cancel 規則を持ちます。detached task を暗黙に許すと、embedding context の dispose 後にも処理が残り、handle や callback の寿命を超えます。

### 8.5 walkthrough 33: scope failure と child failure を分ける

<!-- walkthrough -->
子 task が失敗した場合、失敗を最初の一件で返すか、全件を集約するか、兄弟を cancel するかをコードから確認します。panic と通常 error が同じ path に正規化されるかも重要です。scope の cleanup が error return より前に実行されること、cancel token が子へ伝播すること、join 中の二次失敗を黙殺しないことを読みます。

### 8.6 async scheduler は公平性と進行保証を持つ

scheduler の queue 操作だけを見ても async runtime は理解できません。wake が失われないこと、同じ task が無制限に queue を占有しないこと、shutdown 時に新規 enqueue を拒否すること、host thread と fiber lane の関係を見ます。単一 thread で動く試験が通っても、wake と cancel の race は残ります。

```mermaid
sequenceDiagram
  participant T as Task
  participant W as Waker
  participant Q as ReadyQueue
  participant S as Scheduler
  T->>S: Pending
  S-->>T: control返却
  W->>Q: enqueue(task id)
  S->>Q: dequeue
  S->>T: poll
  T-->>S: Ready / Pending
```

### 8.7 walkthrough 34: wake-before-park を検査する

<!-- walkthrough -->
典型的な lost wake は、scheduler が「ready でない」と判断してから park flag を立てるまでの間に wake が来ることで起きます。実装では state transition が atomic または lock で直列化されているか、wake 側が既に queued の task を重複登録しないかを見ます。試験では deterministic hook を使って境界へ wake を挿入できるとよいです。単なる timeout test は再現性が低いです。

### 8.8 fiber runtime は target-dependent capability である

fiber は全 target で同じ primitive を持つとは限りません。そのため registry は `cfg` と target lane に応じて builtin を登録します。登録されていない target で fallback 実装があるように装うより、capability absence を明示する方が安全です。呼出し側は Stage と capability を probe し、thread または async task へ代替するか、明確に拒否します。

### 8.9 walkthrough 35: fiber 不在を panic にしない

<!-- walkthrough -->
fiber handle の `expect` や unreachable branch を見つけたら、上流 gate が型または制御フローで必ず保証しているか確認します。単に「この target では登録されるはず」というコメントだけでは弱いです。target matrix test、registry snapshot、明示的な error conversion のどれが保証を担うかを特定します。

### 8.10 signal bridge は async-signal-safe な境界を守る

signal handler から allocator、lock、formatting、一般の Rust callback を呼ぶことは危険です。runtime signal 層は OS handler では最小限の通知だけを行い、通常の実行文脈で event へ変換する必要があります。system signal API が便利な callback を提供していても、handler context と scheduler context の境界を確認します。

### 8.11 walkthrough 36: signal の二段配送を追う

<!-- walkthrough -->
登録時は signal number の検証、OS handler の設置、runtime subscription の保存を追います。配送時は handler が atomic flag、pipe、queue のどれへ通知し、誰がそれを読み、どの scope に callback を enqueue するかを見ます。解除時は pending event と handler 復元の順序を確認します。この三つを一続きに読まないと lifetime bug を見逃します。

### 現行補足――Cycle 3追補: mailboxのlock ownershipと容量

旧`ActorSystem::in_memory`は`Mutex<Receiver>`をlockしたまま`recv()`で待っていました。これはstate保護と外部待機を同じcritical sectionに置く設計です。現行実装ではReceiverを専用workerが単独所有し、各`receive`は容量付きrequest queueへone-shot reply senderを渡します。blocking receiveはworker内で起き、public closureはcore mutexを保持しません。

message queueも`mpsc::channel`から既定1024件の`sync_channel`へ変わりました。handlerをmutex外で呼んだ後、`try_send`が満杯なら`MailboxUnavailable`を返します。複数receiveのbarrier testは2件を待機させてから2 messageを送り、両方が完了することを確認します。ここでの保証はFIFOとbounded rejectionであり、mailbox overflowを成功やsilent dropへ変換しません。

### 現行補足――RACPEH現行版追補: bounded schedulerとscope cleanup

<!-- book-anchor:racpeh-v12-scheduler-scope-cleanup -->

高水準`ManagedScheduler`はworker数とqueue capacityを注入し、non-blocking admission、Backpressure、pending count、明示shutdown、全worker joinを提供します。legacy FFI schedulerもbounded sync queueを使い、senderを閉じてworker/timerをjoinします。process終了へ任せたdetached workerを正常shutdownとみなしません。

TaskScopeはnormal/error/panic/timeout/cancelの全出口でchildへ取消要求を伝え、終了をjoinしてからscopeを解放します。timeoutは返却だけで対象処理を消さず、cancel要求後の回収を所有します。nativeのstream constructor、actor callbackが未接続の場合は、入力やcallbackを捨てて成功扱いとせず、fail closedにします。raw pointer jobのtyped handle化と複数workerの公平性はresidualです。

### 8.12 unsafe operations は capability と Rust safety の両方を要する

`unsafe_ops` という名前は、Rust の `unsafe` を使う操作と、Reml policy 上の unsafe effect を同じものに見せやすいです。しかし両者は直交します。Rust 側で memory-safe な実装でも raw process 操作は policy 上危険になり得ます。逆に policy が許可しても pointer invariant を破ってよいわけではありません。コードレビューでは capability/effect gate と `unsafe` block の安全性コメントを別々に検証します。

### 8.13 walkthrough 37: unsafe block の局所契約を書く

<!-- walkthrough -->
unsafe block の前で、pointer の非 null、alignment、長さ、所有権、alias、呼出し規約、対象 lifetime のどれを上流が保証したか列挙します。capability handle を持つことはこれらの証明になりません。証明が複数関数へ散っているなら checked wrapper へ集約する候補です。ABI decoder がその好例です。

### 8.14 shutdown は逆順の ownership walk である

runtime の終了では新規取得を止め、task を cancel/join し、plugin invocation を止め、bridge/handle を解放し、audit を flush します。初期化順をそのまま繰り返してはいけません。依存される側を先に破棄すると、cleanup が既に失われた capability を呼びます。embedding dispose を入口に、この逆順を追うと ownership graph の実体が見えます。

### 8.15 walkthrough 38: dispose 後の callback を再現する

<!-- walkthrough -->
context 内で遅延 task を開始し、dispose と競合させる試験を考えます。期待するのは use-after-free ではなく、dispose が join する、callback が generation mismatch で拒否される、または明示的な cancel error になることです。試験が単に sleep へ依存すると不安定なので、barrier で callback 直前に停止させて順序を制御します。

## 9　plugin lifecycle を検証 pipeline として読む

<a id="runtime-plugin-lifecycle-policy"></a>

### 9.1 plugin loader は dynamic library opener ではない

`PluginLoader` は bundle/manifest を読み、install route と artifact precedence を決め、署名と digest を検証し、capability class と sandbox profile を解決し、登録を行います。dynamic library を開く処理はこの pipeline の後半にすぎません。前半を飛ばして path を直接開く経路があれば、検証 bypass になります。

```mermaid
flowchart TD
  L["locator / bundle path"] --> M["manifest load"]
  M --> R["install route"]
  R --> A["artifact precedence"]
  A --> D["digest / signature"]
  D --> C["capability class"]
  C --> S["sandbox evaluation"]
  S --> G["registration"]
  G --> I["invoke"]
  D -. reject .-> X["diagnostic + audit"]
  S -. reject .-> X
```

### 9.2 install route は provenance である

bundle、registry、legacy manifest などの route は単なる UI 表示ではありません。どの locator を信頼し、どの署名 policy を要求し、どの cache を利用できるかに影響します。`PluginInstallRouteContext` が route と locator を一緒に運ぶのは、後段で provenance を失わないためです。

### 9.3 walkthrough 39: legacy path fallback を見つける

<!-- walkthrough -->
`uses_legacy_module_path` や legacy manifest branch を見つけたら、互換性のために何を緩和しているか確認します。署名を省略するのか、artifact 選択だけ旧形式へ戻すのかでは危険度が違います。fallback を使った事実が module info と audit に残るか、将来削除できる warning があるかも読みます。

### 9.4 artifact precedence は曖昧性を決定性へ変える

一つの manifest に複数 artifact がある場合、target、runtime、format、明示 path の優先順位が必要です。単に最初の要素を採用すると manifest の並べ替えが実行物を変えます。`resolve_runtime_artifact_precedence` と route 解決は、候補の一致条件と tie-break を一箇所へ集約します。

### 9.5 walkthrough 40: 同順位 artifact を拒否する

<!-- walkthrough -->
二つの artifact が同じ target/profile に一致する fixture を作ります。実装が一意性を要求するなら ambiguity error、明示 priority を持つなら高い方、安定した secondary key を持つならその規則を assertion します。ファイルシステム列挙順へ依存してはなりません。診断には候補の論理 ID を出し、秘密を含む絶対 path は必要性を検討します。

### 9.6 digest と signature は別の問いに答える

digest は読み込んだ bytes が期待値と一致するかを答えます。signature は、その期待値または manifest を信頼された主体が承認したかを答えます。digest 一致だけでは配布元を認証できず、signature 検証だけでも実際にロードする artifact と署名対象の binding が曖昧なら不十分です。`PluginSignature`、algorithm、status、artifact digest の関係を追います。

### 9.7 walkthrough 41: verify 対象 bytes を特定する

<!-- walkthrough -->
署名検証関数を読むとき最重要なのは暗号 API の名前ではなく、どの bytes をどの canonicalization で検証するかです。manifest 全文、特定 field、artifact digest の連結など対象を特定し、ロード直前の artifact がその digest と結び付くことを確認します。検証後に path を再解決すると TOCTOU が生じるため、open handle または検証済み bytes を後段へ渡す設計が望ましいです。

### 9.8 verification policy と permissive exception

`VerificationPolicy` は strict/permissive のような方針を sandbox profile へ写します。permissive exception に期限があるのは、恒久的な bypass へ変質させないためです。期限判定、override の出所、audit event を一緒に読みます。時計の扱いと timezone も境界条件になります。

### 9.9 walkthrough 42: expired exception を fail-closed にする

<!-- walkthrough -->
期限直前、期限ちょうど、期限後の三点を固定時計で試します。parse error や時計取得失敗を「期限内」と見なしてはなりません。exception の所有者、理由、期限を audit へ残し、secret token は残しません。permissive が選ばれたという事実を metric の有限 label に投影することもできます。

### 9.10 sandbox evaluation は OS sandbox の証明ではない

`evaluate_sandbox` は policy constraint と profile/override の整合を評価します。これが成功しても、process が実際に OS sandbox 内で実行されたことを自動的に証明するものではありません。設定上の許可判定、runtime capability 制限、OS-level isolation は別の層です。本書ではコードが保証する範囲を超えて「安全に隔離される」とは主張しません。

### 9.11 walkthrough 43: sandbox reject reason を安定化する

<!-- walkthrough -->
拒否理由は自由形式文字列ではなく `SandboxRejectReason` と安定 code で表します。新しい constraint を追加するときは、既存 code の意味を変えず variant を増やします。diagnostic、audit、metric が同じ分類から派生するかを確認します。OS-level error をそのまま code に使うと platform ごとに契約が変わります。

### 9.12 capability class は plugin の権限上限を決める

manifest と bundle entry から capability class を解決し、要求 capability をその上限と照合します。登録時にだけ検査して invocation 時に再確認しない設計では、policy reload や handle の寿命に注意が必要です。逆に毎回全 manifest を読むと TOCTOU と性能問題を増やします。検証済み registration/handle に snapshot を持たせるのが中間解になります。

### 現行補足――RDEPETH追補: plugin trust・sandbox・registry cache {#rdepeth-v12-plugin-trust}

runtime は canonical digest 一致を integrity、Ed25519 envelope と local trust set・失効・期限の検証成功を signature verified として区別します。WASM bridge は allowlist、ABI、memory bounds、fuel、trap、cleanup を検査します。registry 取得は最大 3 試行、20/40ms backoff、300 秒 TTL、16 件上限、atomic rename、短時間 lock を備えます。hosted key transparency と remote revocation 配布は、運用 owner の確定を再開条件とします。

### 9.13 walkthrough 44: register と invoke の境界を追う

<!-- walkthrough -->
`register_manifest_with_context` から生成される registration、module info、runtime artifact を追い、invoke がどの ID でそれを引くかを見ます。登録後に manifest file を書き換えても挙動が変わらないなら snapshot 型です。変わるなら再検証が必要です。failure class が load/verify/register/invoke のどこを示すかも確認します。

### 9.14 error taxonomy は復旧方法を表す

`PluginLoadError`、`PluginError`、`PluginInvokeErrorCode`、`PluginFailureClass` が分かれているのは冗長だからではありません。I/O・parse、policy/登録、ABI invocation、集約診断という異なる復旧単位を表します。上位へ変換するときに元 error を文字列へ潰すと、retry 可能性や利用者の修正箇所が失われます。

### 9.15 walkthrough 45: failure class から operator action を導く

<!-- walkthrough -->
digest mismatch は再 download または配布元確認、unknown capability は manifest 修正、target artifact 不在は package 再構成、invoke ABI mismatch は plugin/runtime の組合せ修正が必要です。各 variant が diagnostic metadata と suggestion を生成できるかを見ます。すべてを「plugin load failed」にまとめないことが、運用可能な loader の条件です。

### 9.16 plugin audit を lifecycle の両端で回収する

`take_plugin_audit_events` はテストや host がイベントを回収する入口です。take が drain なのか snapshot clone なのかで意味が変わります。drain なら複数 consumer が競合し、snapshot なら保持量が増えます。production sink と test collector を区別し、collector の都合が監査保証そのものだと誤解しません。

### 9.17 walkthrough 46: verify rejection の side effect を固定する

<!-- walkthrough -->
無効署名の bundle を渡し、registration が増えないこと、module が open されないこと、audit rejection が一件残ること、metric が failure を数えることを確認します。loader が途中で cache file を作るなら cleanup/rollback も対象です。「エラーを返した」だけでは、部分的な登録や artifact の残留を見落とします。

### 9.18 plugin policy の変更は互換性変更である

default verification policy、許可 algorithm、artifact precedence、sandbox profile のいずれを変えても、同じ bundle の受理結果が変わります。これは内部 refactor ではなく runtime compatibility の変更です。変更時は migration、diagnostic、audit code、fixture、release note を同時に確認します。本書後半の config migration は、この policy 変更を安全に運ぶ仕組みです。

## 10　config、manifest、migration を変更管理として読む

<a id="runtime-config-manifest-migration"></a>

### 10.1 configuration は parser の出力ではなく由来付きの決定である

runtime config の値は default、Stage profile、manifest、環境変数、CLI、明示 API から供給され得ます。最終値だけを見ると、なぜその policy になったか説明できません。`ResolvedConfigCompatibility` や `ResolvedPluginPolicy` が source を保持するのはこのためです。設定解決は `Option<T>` を順番に `or` する処理ではなく、precedence と provenance を同時に計算する処理として読みます。

### 10.2 plugin policy precedence

`resolve_plugin_policy_precedence` は CLI/explicit input、環境変数、manifest/default といった候補を定められた順で選びます。Stage と mode を別々の source から合成できるか、片方が不正なとき全体を拒否するかは重要な契約です。production Stage と permissive mode の組合せを検出する補助関数は、構文的に有効でも運用上危険な組合せがあることを示します。

```mermaid
flowchart TD
  E["explicit / CLI"] --> R["policy resolver"]
  V["environment"] --> R
  M["manifest"] --> R
  D["stage default"] --> R
  R --> P["ResolvedPluginPolicy"]
  P --> S["source + stage + mode"]
  P --> W["prod-permissive warning/gate"]
```

### 10.3 walkthrough 47: precedence を値と source の組で試す

<!-- walkthrough -->
table-driven test では各候補の有無を組み合わせ、最終 mode だけでなく `PluginPolicySource` を assertion します。環境値が parse 不能な場合に下位 default へ静かに落ちるなら、typo が security policy を変えます。無効値を診断して拒否するか、fallback した事実を監査する必要があります。source の試験は説明可能性を守る試験です。

### 10.4 compatibility profile は許容構文の集合である

config compat は「古い設定を読む」一個の flag ではありません。comment、trailing comma、unquoted key、duplicate key、number format の各規則を持ちます。strict JSON、relaxed JSON、strict TOML、relaxed TOML はそれらの組です。profile を Stage から選ぶ設計は、安定化に伴って許容範囲を狭めるまたは固定する政策を明示します。

### 10.5 walkthrough 48: relaxed parser を本 parser と取り違えない

<!-- walkthrough -->
compatibility layer が trivia を認識して diagnostic を作るだけなのか、実際に source を正規化して parser へ渡すのかを確認します。trailing comma を「許可」と報告しても underlying parser が拒否すれば機能しません。逆に正規化で削除するなら source span の対応がずれ得ます。fixture loader、compat resolver、実 parser、diagnostic builder の接続を通して読みます。

### 10.6 duplicate key policy は data loss policy である

duplicate key を first-wins、last-wins、reject のどれにするかは表面的な構文差ではありません。値を黙って失う規則です。security-sensitive な plugin policy が二重に書かれた場合、攻撃者と reviewer が異なる値を見る可能性があります。Stable profile では拒否し、compat mode でも diagnostic/audit を残す設計が望ましいです。

### 10.7 walkthrough 49: duplicate key の位置と key path を保つ

<!-- walkthrough -->
入れ子の config で同じ末尾 key が重複したとき、`CompatibilityDiagnosticBuilder::key_path` が完全な path を保持するかを見ます。source path、format、profile、Stage、detail が diagnostic metadata に揃えば、利用者はどの互換規則が働いたか理解できます。値そのものが secret なら metadata に含めません。

### 10.8 manifest model は build と run と plugin を同居させる

`Manifest` は project、dependency、DSL、build、registry、run、plugin を束ねます。この大きな model は便利ですが、領域をまたぐ制約を生みます。run capability と plugin artifact、DSL export signature と Stage bounds、target triple と build profile の整合を validator が担います。builder が型を作れることは manifest が有効であることを意味しません。

### 10.9 walkthrough 50: builder `finish` 後に validate する

<!-- walkthrough -->
Rust API の `ManifestBuilder::finish` は construction の終了であり、意味検証の成功ではありません。test や host code が builder を使う場合も `validate_manifest` を通します。必須 project field、schema version、build profile、DSL Stage bounds を確認します。builder に validation を組み込む選択肢もあるが、parse した manifest と同じ validator を共有することが重要です。

### 10.10 schema version compatibility は semver と同一ではない

project package の semantic version と、manifest schema version は別の軸です。前者は package release、後者は reader/writer contract を表します。`ensure_schema_version_compatibility` が比較する範囲と、未知 minor field の扱いを読みます。単なる文字列比較では `10` と `2` の順序を誤り、semver parser を使っても独自 schema policy と一致するとは限りません。

### 10.11 walkthrough 51: reader が新しい minor を読む場合

<!-- walkthrough -->
現 runtime が schema 1.2、manifest が 1.3 の場合を考えます。未知 field を無視せず意味に影響するなら fail-closed が必要です。forward-compatible とするなら、必須 semantics が feature flag で宣言される仕組みが要ります。major mismatch、minor ahead、minor behind、malformed の fixture を分け、diagnostic code と suggestion を固定します。

### 現行補足――RPDEH現行版追補

promotion request v2はunknownごとにclaim、impact、owner、recheck、expiry、安全なfallbackを要求します。`verify_promotion_v2`は欠落項目、期限切れ、evidence digest不一致、ownerのないwaiverをfail-closedにします。`verify_promotion_document`はv1/v2をschemaで振り分け、v1 decision bytesを維持します。`reml release verify`は外部配布を行わないread-only verifierです。

### 10.12 normalized runtime artifacts と legacy module path

plugin section は新しい artifact list と旧 module path を正規化して同じ後段へ渡します。正規化は入力形式の差を消すが、由来まで消してはいけません。`uses_legacy_module_path` と compatibility note が残ることで warning と migration を提供できます。新旧両方がある場合の precedence も曖昧にしません。

### 10.13 walkthrough 52: 新旧 field の同時指定を扱う

<!-- walkthrough -->
artifact list と legacy module path が同時指定された manifest を試します。新形式優先、明示拒否、内容一致時だけ許可のいずれかを仕様化します。黙って旧形式を選ぶと migration 済みのつもりで古い binary をロードします。normalized list、compat warning、loader の route が同じ結論を持つか確認します。

### 10.14 run config は immutable update で extension を保つ

`RunConfig::with_extension` や `with_compat` は元 config を破壊せず更新版を返します。manifest override を適用する際、未知 extension を落とさないことが重要です。構造体を一から作り直す実装は、別 subsystem が追加した extension を消しやすいです。clone-and-update のコストと、設定 snapshot の明確さとのトレードオフです。

### 10.15 walkthrough 53: override 後も unrelated extension を保存する

<!-- walkthrough -->
stream extension と独自 extension を持つ `RunConfig` に manifest override を適用し、対象 field だけが変わり、他は byte-equivalent な JSON/value として残ることを試します。compatibility layer の source も更新されるか見ます。値だけ同じでも source が manifest に変わるなら、説明用 metadata は更新されるべきです。

### 10.16 config facade は fixture から merge audit までを繋ぐ

`ConfigLoadService` は YAML stream fixture、schema hints、diagnostic payload、comparison、diff application をまとめます。fixture という名前から test-only と決めつけず、公開 API と利用箇所を確認します。`merge_maps_with_audit` は map merge の結果と change set を同時に返し、何が追加・変更・削除されたかを外部化します。

### 10.17 walkthrough 54: merge callback の純粋性を確認する

<!-- walkthrough -->
generic merge が値比較 callback を受ける場合、callback が順序依存の副作用を持たないことを前提にしているかを見ます。map iteration order が安定しない型なら change set の順序も非決定的になりえます。出力を sorted key へ正規化するか、test で集合比較します。監査 summary を人が差分として読むなら安定順が望ましいです。

### 10.18 change set は migration plan の入力である

`SchemaDiff` は `ChangeSet` と effect labels を相互変換し、追加・削除・型変更などを `ConfigChange` へ分類します。差分は単なるレポートではなく、migration step と risk 判定の根拠になります。変換往復で metadata を落とすと、migration の説明や audit が弱くなります。

```mermaid
flowchart LR
  O["old Schema"] --> D["SchemaDiff / ChangeSet"]
  N["new Schema"] --> D
  D --> P["MigrationPlan"]
  P --> C["cost / risk"]
  P --> B["backup"]
  B --> A["apply"]
  A --> V["verify"]
  V -->|failure| R["rollback"]
  V -->|success| S["summary + audit"]
```

### 10.19 walkthrough 55: diff round-trip を検証する

<!-- walkthrough -->
追加、削除、型変更、reorganization を含む change set を `SchemaDiff` へ変換し、再び change set へ戻します。順序を除いて意味が保存されるか、effect labels と metadata が残るかを見ます。round-trip が lossy なら、その損失が migration plan に影響しないことを明示します。

### 10.20 migration validation は実行前の拒否点である

`validate_migration` は schema 名の一致、field change、breaking change を調べ、`MigrationPlan` を作ります。plan の step は Add/Remove/Convert/Reorganize のような操作を表し、各 step が `breaking()` を返します。ここで unsafe な計画を拒否できれば、backup 後に初めて判明する失敗を減らせます。

### 10.21 walkthrough 56: remove field を breaking として伝播する

<!-- walkthrough -->
削除された field が migration step、plan の `has_breaking_changes`、risk level、summary、diagnostic の全てに breaking として現れるか確認します。一箇所でも false なら automation が無人適用する可能性があります。field に default または replacement mapping がある場合だけ条件付きで非 breaking にできるなら、その証拠を plan に保持します。

### 10.22 cost estimate は admission control の材料である

`estimate_migration_cost` は所要時間を正確に予言するものではありません。step 数、型変換、再編成などから相対的な負荷を示し、対話確認や maintenance window の判断材料にします。estimate を保証値として timeout に使うと環境差で失敗します。risk と cost は別軸で、安価だが破壊的な削除もありえます。

### 10.23 walkthrough 57: lossy conversion を明示する

<!-- walkthrough -->
`TypeConversionPlan::lossy` を含む計画では、converter 名、対象 field、fallback、検証方法を summary に出します。lossy flag が risk を引き上げるかを確認します。実行後 verification が値域や件数を検査できなければ、rollback 条件を決められません。

### 10.24 backup handle は rollback 能力の証明である

`backup_before_migration` が返す `BackupHandle` は、単なる path ではなく、どの payload をどの時点で保存したかを示します。migration 実行 API が backup handle を要求する設計なら、backup を忘れにくいです。現在の分離 API を使う場合、caller が backup→apply→verify→rollback の順序を守る必要があります。

### 10.25 walkthrough 58: backup failure 後に apply しない

<!-- walkthrough -->
書込み不能 directory や容量不足を模した backup failure を与え、migration apply が一度も呼ばれないことを確認します。監査には backup failure を残し、元 payload は変更しません。temporary file を使うなら失敗時の残骸と permission も検査します。

### 10.26 verify と rollback は一つの recovery protocol である

`verify_migration` は plan が適用された形だけでなく、利用者が必要とする invariant を検査します。失敗時に `rollback_migration` が backup payload を返すだけなのか、実ファイルへ原子的に戻すのかを区別します。名前から能力を過大評価してはいけません。caller の責任が残るなら API 文書と例で明示します。

### 10.27 walkthrough 59: rollback 自体の失敗を保存する

<!-- walkthrough -->
verification failure の後に rollback も失敗する二重故障を試します。最初の validation error を失わず、rollback error と backup location を追加情報として返す必要があります。単一 `?` で上書きすると根本原因が消えます。operator が手動復旧できる診断を設計します。

### 10.28 atomic plugin install cache

install cache は schema version、更新時刻、entry、capability bootstrap を持ちます。`save_plugin_install_cache_atomic` は途中書込みで JSON を壊さないための境界です。temporary file、flush、rename、permission、同一 filesystem という atomicity の前提を確認します。Windows と POSIX で rename semantics が異なる点も platform 層へ繋がります。

### 10.29 walkthrough 60: cache schema mismatch を bootstrap しない

<!-- walkthrough -->
未知 schema version、duplicate plugin ID、不正 capability を含む cache を読み、`validate` が bootstrap payload の生成前に拒否することを試します。cache は権限情報の近道になりうるため、「壊れていれば空として続行」が常に安全とは限りません。fallback するなら拒否と再構築を audit します。

### 10.30 project root discovery は trust boundary である

current directory から `.reml` cache path を探す処理は、単なる便利関数ではありません。symlink、親 directory、権限、異なる project の cache 混入を考えます。`find_plugin_install_project_root` がどこで探索を止めるか、見つからないとき current directory を採るかを確認します。host embedding では process CWD 自体が期待と異なる場合があります。

### 10.31 walkthrough 61: symlink をまたぐ project root を試す

<!-- walkthrough -->
real project と symlink 経由の working directory を用意し、cache path が同じ canonical root を指すか、意図的に論理 path を保つかを確認します。security 判断に path を使うなら canonicalization failure と race を扱います。test fixture は temporary directory 内で作り、利用者の実 cache を触りません。

## 11　platform と system を portability boundary として読む

<a id="runtime-platform-system"></a>

### 11.1 三層構造: system API、capability lane、platform primitive

`system` は Reml が理解する process、signal、env、daemon の意味を提供します。`capability/system` はそれを registry と Stage/effect policy へ接続します。`platform` は POSIX、macOS、Windows の primitive と error を統一します。この三層を一つにすると、OS error code が言語 API へ漏れ、policy gate が platform ごとに重複します。

```mermaid
flowchart TD
  U["Reml std.system / host"] --> S["system semantic API"]
  S --> C["system capability lane"]
  C --> P["platform facade"]
  P --> X["POSIX"]
  P --> M["macOS"]
  P --> W["Windows"]
  X --> E["PlatformError"]
  M --> E
  W --> E
  E --> D["system diagnostic/audit"]
```

### 11.2 PlatformError は OS 差を消し過ぎない

`PlatformErrorKind` は共通分類、`PlatformError` の code は OS 固有の追加証拠です。kind だけなら portable な分岐ができ、code があれば詳細調査できます。message にしか errno/GetLastError を残さないと機械処理できません。逆に code だけを公開すると OS ごとに利用者コードが分岐し、抽象化が崩れます。

### 11.3 walkthrough 62: spawn failure を共通 kind へ写す

<!-- walkthrough -->
存在しない program、permission denied、resource exhaustion を platform 実装で起こし、それぞれが共通 kind と原 code を持つか確認します。POSIX と Windows の code 値が違っても kind の意味は揃えます。unknown error で panic せず、`Other` と code として保存します。

### 11.4 target lane は compile target の snapshot である

`current_target()` は OS、architecture、family などを `TargetInfo` にまとめます。この値は実行中 host の動的検出ではなく、多くの場合 compile target を反映します。cross-compiled binary では build machine と異なります。manifest artifact selection や capability registry はこの区別を守る必要があります。

### 11.5 walkthrough 63: host と target を混ぜない

<!-- walkthrough -->
CI で Linux host から Windows target を check する場合、test binary は実行できないが cfg branch の型検査はできます。`current_target` の期待値を build host から生成しません。compile-time constants または target-specific fixture を使います。本書の現行確認が macOS 上だけなら、Windows runtime behavior は未検証と明記します。

### 11.6 POSIX process lifecycle

`spawn` は program/args を OS process へ変え、`PosixProcess` が pid と child handle を所有します。`wait(&mut self)` と `kill(&mut self)` が mutable receiver を取るのは lifecycle state を変えるからです。wait 済み process の再 wait、kill 後 wait、drop 時 zombie 回収をどう扱うかを見ます。

### 11.7 walkthrough 64: kill 成功と終了確認を分ける

<!-- walkthrough -->
signal を送れたことは process が終了したことを意味しません。`kill` 後に `wait` して status を回収する必要があります。既に終了した process、permission がない process、PID reuse の境界も考えます。高位 `ProcessHandle` が OS child handle を保持すれば、裸 PID より identity を保ちやすいです。

### 11.8 Windows handle は明示 close と Drop の二重防護を持つ

`Kernel32File` や `Win32Process` は raw HANDLE の所有者です。`close(&mut self)` が handle を invalid state へ移し、Drop が未 close を回収する設計なら二重 close を避けられます。zero/null/`INVALID_HANDLE_VALUE` の違い、CreateFile の共有 mode、wait result の変換を読みます。

### 11.9 walkthrough 65: close 後の handle state を検査する

<!-- walkthrough -->
close が成功した直後に内部 handle を無効 sentinel に設定することを確認します。OS close が失敗したときに所有権を保持するか、再試行できるかも契約です。Drop では error を返せないため、明示 close が失敗を観測する唯一の路になる場合があります。test は target 専用で、非 Windows では compile check と設計レビューに留めます。

### 11.10 macOS module は POSIX に対する差分である

macOS は POSIX primitive を多く共有するが、Darwin/Cocoa 固有 API も持ちます。`platform/mac` を POSIX のコピーにせず、共通路から外れる最小差分として読みます。process ID のような薄い wrapper でも error model を共通化する価値があります。Cocoa 呼出しには thread affinity や Objective-C ownership が加わりえます。

### 11.11 walkthrough 66: cfg で消える code を review する

<!-- walkthrough -->
現在の target でコンパイルされない branch は IDE 上で赤くならないことがあります。target-specific `cargo check --target ...`、CI matrix、binding signature の一次資料を使います。実行できないことを成功と数えず、「型検査済み」「link 未確認」「実機未確認」を分けて記録します。

### 11.12 system Command と SpawnOptions

高位 `Command` は program、args、environment、working directory などを意味のある値へまとめ、`SpawnOptions` が stdin/stdout/stderr や detached behavior を制御します。入力 path の encoding、空 program、NUL、environment inheritance を platform call より前に検査します。これにより OS ごとの曖昧な error を利用者向け diagnostic へ変えられます。

### 現行補足――2026-08-24 RTUCEH追補――Unicode component版とregex capability境界 {#rtuceh-v12-unicode-capability}

Unicode挙動を単一versionへ畳みません。現行componentはsegmentation 16.0、normalization 17.0、Rust char table 17.0、width 15.1、regex syntax Unicode 16.0です。cache、golden、監査metadataは、挙動を所有するcomponent名とversionを記録し、いずれかの更新時に該当oracleだけを再生成します。

regexのcurrent範囲はliteral、HIR node上限、compile、is_match、範囲検証です。timeout、flags、audit、JIT capability、custom Unicode classはplannedであり、設定fieldや設計文書の存在をruntime authorityへ読み替えません。公開MIR成功からnative embeddingのallocator、audit sink、capability一致も推測しません。

<!-- racpeh-current-edition-20260825 -->

### 現行補足――RNDPECH追補: network handle lifecycleとpreflight

runtime network ownerはHTTP client、UDP socket、TCP stream/listenerをmagicとtag付きhandleで検証します。TCP read/write/shutdownはcapability guard後にhandleを検査し、closeはhandleを失効させます。二重closeとclose後readは正常値にせず、partial read、EOF、half-closeをloopback oracleへ固定しています。

HTTP client configは同期constructorの中で不正値を記録し、request時にnetwork I/Oより先に`net.http.invalid_client_config`を返します。HTTPSはinvalid URLではなくTLS transport未提供の`net.http.tls_unavailable`です。監査成功とremote業務成功は別の観測として残します。

### 11.13 walkthrough 67: environment inheritance を明示する

<!-- walkthrough -->
options が environment map を持つとき、それが親環境へ追加されるのか、親環境を完全置換するのかを確認します。security-sensitive process では暗黙の `PATH`、loader variables、credentials の継承が問題になります。空 map と未指定を異なる値として表せる API が望ましいです。audit に環境値を記録せず、継承 mode と key 数程度に留めます。

### 11.14 ProcessError は context を積み重ねる

`ProcessErrorKind` は spawn/wait/kill などの分類を持ち、`with_context` は program や操作段階を追加します。platform error の kind/code を失わず上位へ写すことが要点です。Display message だけへ flatten すると CLI では読めても、plugin bridge や embedding host が分類できません。

### 11.15 walkthrough 68: error conversion chain を紙に描く

<!-- walkthrough -->
存在しない command を例に、OS error→`PlatformError`→`ProcessError`→`GuardDiagnostic`→embedding status の変換を追います。各段階で kind/code/context/source chain のどれが残るか記録します。最後の ABI status が整数でも、context の last error または structured diagnostic handle から詳細を得られる必要があります。

### 11.16 signal payload を高位 detail へ変換する

runtime signal info は signal number、送信元、付加値など platform-dependent な情報を持ちます。`from_runtime_info` はそれを `SignalDetail` と `SignalPayload` へ変換し、system API の安定した表現にします。欠落情報を zero で捏造せず `Option` や variant で表します。

### 11.17 walkthrough 69: unknown signal payload を保存する

<!-- walkthrough -->
新しい OS payload variant または未対応 code を受けた場合、panic せず unknown/raw 分類へ落とします。raw value を公開するなら安全な幅へ copy し、pointer を高位 object に残しません。audit は signal class と delivery outcome を持ち、任意 payload の秘密性を考慮します。

### 11.18 env API は process-global mutation である

環境変数の get/set/remove は簡単に見えますが、process-wide mutable state です。複数 thread、plugin、embedding host が共有し、値は Unicode でない可能性もあります。Rust standard library の環境変更に関する safety/同期条件を確認し、runtime capability gate と scope policy を置きます。

### 11.19 walkthrough 70: env mutation の rollback guard

<!-- walkthrough -->
一時的に環境を変える操作では元の `OsString` 相当を保存し、正常・error・panic の全 path で復元します。UTF-8 `String` に変換して保存すると非 Unicode 値を失います。並列操作を許さないなら global lock の範囲を明示します。監査には key と action を残し、value は原則残しません。

### 11.20 daemonization は platform と lifecycle の複合操作

daemon は process fork/session、working directory、file descriptor、signal、pid file など複数の状態を変えます。`DaemonConfig` がこれらをまとめても、すべての platform で同じ意味になるとは限りません。unsupported target は明示 error にし、成功したふりをする stub を避けます。

### 11.21 walkthrough 71: partial daemonization を回復する

<!-- walkthrough -->
pid file 作成後、stream redirect で失敗する場合を考えます。作成済み資源を逆順に cleanup し、親 process へ失敗を伝える必要があります。実装がまだ最小 skeleton なら、その保証を本書で過大に述べず、未実装 branch と将来の不変条件を区別します。

### 11.22 process/signal audit metadata

`ProcessAuditInfo` と `SignalAuditInfo` は領域 event を共通 `AuditEnvelope` へ挿入します。event enum により spawn/requested、started、waited、killed、signal registered/delivered などを区別します。program args や signal payload をどこまで保存するかは情報最小化と調査可能性のトレードオフです。

### 11.23 walkthrough 72: lifecycle event の因果順を確認する

<!-- walkthrough -->
process spawn→started→kill requested→waited の event を correlation ID で結べるかを見ます。timestamp だけで並べると同時 process を混同します。PID は再利用されるため、識別には runtime handle generation または session ID が望ましいです。失敗した spawn に対して started event を出さないことも assertion で確認します。

### 11.24 portability の完了条件

共通 trait/API が存在するだけでは portability 完了ではありません。各 target branch の compile、link、実行、error mapping、resource cleanup、監査、documented unsupported の七点を確認します。本巻の現行証拠は実行 host に制約されるため、cross-target の未確認項目を evidence ledger に残します。

### 11.25 walkthrough 73: target matrix を evidence ledger にする

<!-- walkthrough -->
行に POSIX/macOS/Windows、列に compile、link、spawn、wait、kill、signal、file、daemon を置き、pass/ignored/unsupported/unverified を区別します。空欄を pass と解釈しません。新しい platform 実装はこの ledger の一列ずつを埋め、すべてを一度に「対応済み」と宣言しません。

## 12　FFI DSL、native facade、CLI を外縁として読む

<a id="runtime-ffi-native-cli-test"></a>

### 12.1 二つの FFI 境界を分ける

本巻には root ABI/embedding と runtime FFI DSL の双方が現れます。前者は host が Reml runtime を呼ぶ外向き ABI、後者は Reml/runtime が native library を呼ぶ内向き FFI です。pointer、calling convention、ownership という危険は共通しますが、信頼方向が逆です。外向き ABI は不正な host 入力を防ぎ、内向き FFI は宣言と実 symbol の不一致から runtime を守ります。

```mermaid
flowchart LR
  H["host application"] -->|embedding ABI| R["Reml runtime"]
  R -->|FFI DSL wrapper| N["native library"]
  H -. raw pointer input .-> A["ABI decoder"]
  R -. signature / ownership .-> F["FFI validator"]
  A --> R
  F --> N
```

### 12.2 FfiType は ABI layout の宣言である

`FfiType` の `I32`、`F64`、pointer などは Reml の意味型そのものではありません。native ABI での幅、alignment、passing convention を表します。`ptr(inner)` と `const_ptr(inner)` は pointee と mutation intent を記述しますが、pointer の有効性や lifetime を自動証明しません。struct/enum では `FfiRepr` と integer representation が layout contract を決めます。

### 12.3 walkthrough 74: `int` の幅を言語型から推測しない

<!-- walkthrough -->
C の `int`、Rust の `isize`、Reml の整数を名前だけで対応させません。DSL constant `INT` が `I32` であること、target ABI の C int と一致する前提、符号、return extension を確認します。platform-dependent な `long` や `size_t` には固定幅との違いを表す型が必要です。fixture では boundary 値を往復させます。

### 12.4 function signature は arity と variadic を持つ

`FfiFnSig` は parameter list、return type、variadic flag をまとめます。argument count の検査は call 前に行えますが、variadic argument の default promotion まで型だけで保証するのは難しいです。`FfiCallSpec::to_signature` は MIR/manifest 由来の label を型へ変換し、未知 label を `FfiError` にします。

### 12.5 walkthrough 75: unknown MIR type を bind 前に拒否する

<!-- walkthrough -->
存在しない型 label を含む call spec を与え、library open や symbol lookup より前に `parse_mir_ffi_type` が拒否することを確認します。診断には offending label と call ID を持たせますが、manifest 全文は不要です。parse error と unsupported ABI type を別 code にすると、frontend/backend の不一致と単なる typo を分けられます。

### 12.6 library handle は symbol より長生きする

`FfiLibrary` は `FfiLibraryHandle` を所有し、`FfiRawFn` は library label、symbol、signature と call handler を持ちます。実 dynamic symbol が library unload 後も呼ばれないよう、raw function が handle の lifetime/ownership を保持する必要があります。単に function pointer を copy して library を drop すると dangling code pointer になります。

### 12.7 walkthrough 76: bound function の owner を追う

<!-- walkthrough -->
`bind_library`→`bind_fn`→`FfiRawFn` の field を追い、library handle が Arc 等で共有されるか、現在は executor abstraction に委ねられるかを確認します。mock call handler の test が通ることと、実 loader の unload safety は別です。未接続なら native export volume の課題として境界を明記します。

### 12.8 symbol lookup は名前と signature の二要素である

OS loader は多くの場合 symbol 名しか検証せず、実 signature を返しません。したがって manifest/DSL の signature が誤っていても lookup は成功し、call で undefined behavior になり得ます。runtime validator は内部整合を検査できますが、外部 library の header と一致する証明には生成 binding、ABI metadata、integration test が要ります。

### 12.9 walkthrough 77: lookup success を型安全と呼ばない

<!-- walkthrough -->
同名 symbol に誤った return type を宣言する negative fixture を考えます。安全に実行して crash を観測する試験ではなく、生成元 metadata/header comparison で事前に拒否する仕組みを設けます。runtime が検証できない範囲を API 文書に明示し、`unsafe` 相当の capability/effect を要求します。

### 12.10 raw function と wrapped function

`FfiRawFn` は低水準 signature と executor を持ち、`FfiWrappedFn` は `FfiWrapSpec` に基づく ownership、call mode、argument/return validation、audit metadata を加えます。wrapper は便利な adapter ではなく policy enforcement point です。`wrap` が失敗しうるのは、raw signature と ownership spec が矛盾するからです。

```mermaid
stateDiagram-v2
  [*] --> LibraryBound
  LibraryBound --> SymbolBound: name lookup
  SymbolBound --> RawFn: signature付与
  RawFn --> WrappedFn: ownership/call-mode検証
  WrappedFn --> Called: argument検査
  Called --> Returned: return検査
  Called --> Failed: executor error
```

### 現行補足――現行版追補: FFI ownershipとcallback panicを型付き境界にする {#cycle2-v12-ownership-callback}

`FfiWrapSpec`のpointer結果は、`Ownership` label一つでは足りません。現行の`FfiOwnershipContract`はsuccess ownership、allocator/destructor pair、nullability、error時transfer、callback時transferをまとめます。Owned/Transferredならallocation domainとdestructorが必要であり、pointer戻り値でcontractを省略したwrapperは登録時にfail-closedとなります。failure fixtureはproducerが確保した一時値をerror前にreleaseし、allocation ledgerが0へ戻ることを確認します。

この型は任意のforeign pointerを安全にする魔法ではありません。argumentのlifetime、実libraryのABI、host側がdestructorを一度だけ呼ぶことは別のobligationです。しかし「成功時はcaller owner、失敗時はproducer release、callback中だけborrow」という規則をsourceとtestが同じ語彙で扱えるようになり、allocator mismatchや暗黙transferをreviewで検出できます。

DSL audit、Actor mailbox、VM trace/exec callbackにはpanic isolationも追加されています。各境界は`catch_unwind`でRust panicを捕捉し、callback identityとpolicyを持つdomain errorへ変換します。audit hookは`disable-hook`として以後の呼出を止め、Actor/VMは`abort-operation`として現在の処理を失敗させます。panicを成功へ変えるのでも、破損したstateで続行するのでもありません。

diagnostic extensionには`callback_identity`と`callback_policy`が残ります。これにより利用者は「VMが失敗した」だけでなく`vm.trace`がpanicし処理を中断したことを識別できます。FFI境界までunwindを流さず、同時に原因をlossy messageへ潰さないという二つの要求を満たします。current host testはこの隔離を裏付けますが、全callbackのthreadingやforeign unwindまで証明するものではありません。

### 現行補足――Cycle 4追補: root cleanupとobject探索の有限性 {#cycle4-v12-dsl-finite-boundaries}

`RootScope::drop`はmutex poison時にcleanupを省略せず、`PoisonError::into_inner`でstateを回収してroot countを減らします。監査payloadの`dsl.gc.poison_recovered`は、通常解放と回復付き解放を区別します。Dropで新しいpanicを起こさず、同時にrootを永久保持へ変えないpolicyです。

Object parent lookupは再帰から反復へ変わり、pointer identityのvisited setと1024段の上限を持ちます。cycleや異常に深い連鎖は`ResolutionLimit`（diagnostic code `dsl.object.resolution_limit`）になります。methodが存在しない通常の`None`と、探索構造が不正で打ち切られた失敗を混同しないため、checked入口として`try_lookup`が追加されています。

### 現行補足――RIECH現行版追補

native runtimeのFFI DSLは固定の`cos`分岐ではなく、OS dynamic loaderでlibraryとsymbolを解決します。初期call bridgeは非variadicの`F64 -> F64`だけで、missing library/symbol/signatureをcall前に拒否します。handleはprocess lifetimeであり、安全なunloadを実装済みとはしません。

### 12.11 walkthrough 78: wrapper 作成時と call 時の検査を分ける

<!-- walkthrough -->
signature/spec の静的矛盾は `wrap` 時に拒否し、argument value の型や個数の不一致は call 時に拒否します。return value の不一致は executor/native 側の contract violation として別 code にします。この三つを同じ `InvalidArgument` に潰すと、修正担当が分かりません。test は各段階で executor が呼ばれたかどうかも assertion します。

### 12.12 Ownership は allocator agreement を含む

borrowed/owned/transferred のような ownership label だけでは十分ではありません。誰が、どの allocator と destructor で、いつ解放するかが契約です。Reml runtime allocator で確保した memory を C library の `free` へ渡すことは一般に保証されません。`Ownership::as_str` は audit 用の表示ですが、その文字列の背後に具体的な cleanup path が必要です。

### 12.13 walkthrough 79: transfer 後の二重解放を防ぐ

<!-- walkthrough -->
owned argument を native 側へ transfer した場合、executor の成功後に caller handle を無効化します。call が失敗したときに所有権が移ったかどうかは ABI 契約次第であり、曖昧なままでは安全な rollback ができません。spec に「成功時のみ transfer」等を持たせ、generation/consumed state を試します。mock executor で success/failure の両 path を確認します。

### 12.14 FfiValue は動的値の tag を守る

`FfiValue` は integer、float、pointer、void などを一つの enum にまとめます。call 前の `validate_arguments` と call 後の `validate_return_value` が、signature と tag を照合します。数値を暗黙変換すると overflow が起きたり、NaN payload や signedness が失われたりするため、必要なら明示的な conversion plan を別層に置きます。

### 12.15 walkthrough 80: arity mismatch で executor を呼ばない

<!-- walkthrough -->
parameter が二つの wrapper に一つまたは三つの値を渡し、`FfiErrorKind`、diagnostic code、audit outcome を確認します。mock executor の call counter が zero のままであることを assertion します。拒否後にも call wrapper metadata が「attempted」として残るかどうかは監査方針に従います。

### 12.16 executor injection と global state

`set_ffi_call_executor` は実呼出しと test double を切り替える seam です。一度だけ設定可能か、process-wide か、thread-safe かを読みます。テストが executor を交換できない設計なら並列 isolation は容易ですが、初期化順に依存します。交換可能なら restoration guard と exclusive lock が必要です。

### 12.17 walkthrough 81: executor 初期化競合を試す

<!-- walkthrough -->
二つの thread が同時に executor を設定し、ちょうど一つが成功するのか、同一 instance の再設定を許すのかを仕様化します。失敗が panic ではなく安定した `FfiError` になることを見ます。production 初期化後に plugin が executor を差し替えられないことは security boundary でもあります。

### 12.18 FFI audit は宣言と実行を結ぶ

library label、symbol、signature、wrapper ownership、call mode、outcome を audit envelope に入れます。raw pointer value や引数 bytes は原則入れません。`mark_call_wrapper`、`insert_wrapper_audit_metadata`、`insert_call_audit_metadata` が同じ event を段階的に豊かにするなら、key collision と上書き規則を確認します。

### 12.19 walkthrough 82: wrapper audit metadata の完全性

<!-- walkthrough -->
正常 call、argument rejection、executor failure、return mismatch を実行し、各 event に library/symbol/signature/call mode/outcome が含まれているかを比較します。失敗前にしか得られない値を後段だけで追加しようとすると欠落します。秘密情報や高 cardinality の field は除外します。

### 12.20 native facade は intrinsic の意味を固定する

`native/mod.rs` は `llvm.sqrt.f64`、`ctpop`、`memcpy` などの名前と signature を定数化し、Rust fallback/実装と audit metadata を繋ぎます。backend が intrinsic 名を組み立てるのではなく共有定数を使えば typo を減らせます。ただし LLVM intrinsic の正しい lowering と link は backend 巻の責務で、本巻は runtime facade の契約を扱います。

### 12.21 walkthrough 83: intrinsic name と signature の組を試す

<!-- walkthrough -->
`sqrt_f64` を呼び、結果だけでなく audit に定数名と `(f64) -> f64` が入ることを見ます。`ctpop_i32` と `ctpop_i64` の名前と幅が取り違えられていないかを boundary bit pattern で確認します。NaN、負の zero、全 bit set のような値は算術的な意味の契約を明らかにします。

### 12.22 memcpy は単純な intrinsic ではない

copy length、source/destination pointer、overlap、alignment、volatile の条件があります。名前と signature を記録するだけでは memory safety を保証しません。safe facade が slice を受けて範囲を確認するのか、raw pointer API が unsafe contract を要求するのかを区別します。overlap がありうるなら memcpy ではなく memmove semantics が必要です。

### 12.23 walkthrough 84: zero-length copy の pointer 規則

<!-- walkthrough -->
長さ zero のときに null pointer を許すかどうかは root ABI と同じ境界問題です。Rust の slice construction は zero length でも dangling/non-null 条件を持つ場合があるため、先に zero を処理して dereference や slice 化を避けます。source/destination overlap の negative test は実際の UB を起こさず、checked facade の range 判定を試します。

### 12.24 CLI DSL は capability 観測の入口である

`CliBuilder`、`flag`、`arg`、`command`、`build`、`parse` は小さな CLI specification を構成します。runtime 内に持つ理由は、capability/diagnostic/audit と同じ型を使って host tool を作るためです。CLI parser 自体が language compiler の parser と同じ複雑さを持たないよう、責務を option/argument/subcommand に限定します。

### 12.25 walkthrough 85: spec build と argv parse を分ける

<!-- walkthrough -->
duplicate option name や矛盾する spec は build 時に、未知の option や必須 argument の欠落は parse 時に拒否するのが自然です。現在の API が `build` で Result を返さないなら、どの矛盾を constructor が防ぎ、どれを parse が報告するかを確認します。利用者の入力 error と開発者の spec error は別 kind にします。

### 12.26 CLI diagnostics と audit collector

`take_cli_diagnostics` と `take_cli_audit_events` は parser 実行後の補助観測を回収します。戻り値の error だけで十分に見えますが、複数の warning、compat notice、監査を別 channel で返す用途があります。global collector なら library embedding での同時 CLI session に注意します。

### 12.27 walkthrough 86: unknown flag の一回性

<!-- walkthrough -->
未知の flag を含む argv で、parse error が一件、diagnostic collector に対応するものが一件、audit に rejection が一件入るかを見ます。同じ error conversion を二度通して duplicate diagnostic を生成しません。次の parse 前に take/drain または session reset されることも確認します。

### 12.28 `reml_capability` は registry の実測器である

capability CLI は runtime 初期化後の builtin/plugin registry を JSON 等で出力します。これは静的な一覧表ではなく、target cfg、環境 manifest、plugin cache の影響を受けた snapshot です。documentation generator がこの出力を使うなら、決定的な順序と schema version を持たせます。

### 12.29 walkthrough 87: capability JSON の再現性

<!-- walkthrough -->
同じ環境で二回実行し、timestamp 等を除く JSON が一致するかを見ます。ordered keys が output order を固定し、plugin manifest の map 順に依存しないことを確認します。秘密を含む provider metadata は公開 view から除外します。target 差は fixture snapshot を分けます。

### 12.30 CLI から embedding までの error surface

CLI は exit code と stderr、embedding は integer status と last error、Rust API は typed Result を使います。中心の error taxonomy から各 surface へ変換し、意味を揃えます。exit code 1 と embedding status 3 が数値として一致する必要はありませんが、diagnostic code と failure class は対応づけられるべきです。

### 12.31 walkthrough 88: 一つの failure を三 surface で比較する

<!-- walkthrough -->
Stage mismatch を Rust API、capability CLI、embedding host から発生させます。typed variant、CLI diagnostic JSON、last error/structured handle に同じ capability、required/actual Stage、stable code が現れるか比較します。surface 固有の文言差は許しても、原因分類を失いません。

### 12.32 外縁コードの読了条件

FFI/CLI/native の各 module について、入力検査、型変換、所有権、実行、error 変換、audit、test seam の七点を説明できれば読了です。symbol が存在する、関数が数行であるという理由で読み飛ばしません。外縁の薄い wrapper は、異なる世界の契約が最も密に接する場所です。

## 13　横断ケーススタディで runtime を再構成する

### 13.1 ケースA: host が source を load して一つの capability を使う

このケースは embedding context の作成から始まります。host は ABI version と out pointer を渡し、decoder が null/alignment を確認します。context は empty loaded state と last error buffer を所有します。source load では pointer/length/UTF-8 を検証し、成功時だけ owned source を context へ保存します。run は load 済み invariant を確認して compiler/runtime bridge へ進みます。

生成コードが capability を要求すると registry が ID を引き、Stage/effect/target を照合し、handle を返します。実行後、audit と metric が結果を記録します。最後に dispose が task を閉じ、context を解放します。この一往復だけで ABI、ownership、registry、bridge、observation の五領域が繋がります。

```mermaid
sequenceDiagram
  participant H as Host
  participant A as ABI decoder
  participant C as EmbedContext
  participant R as Registry
  participant B as RuntimeBridge
  participant O as Audit/Metrics
  H->>A: create(version,out)
  A->>C: checked create
  H->>A: load(ptr,len)
  A->>C: owned UTF-8 source
  H->>C: run
  C->>R: acquire capability
  R->>B: verified handle
  B->>O: outcome
  H->>C: dispose
```

### 13.2 walkthrough 89: ケースAの失敗注入表

<!-- walkthrough -->
ABI version mismatch、invalid UTF-8、load 前の run、unknown capability、Stage mismatch、bridge invocation failure、dispose 競合を一つずつ注入します。各ケースで後段が実行されないこと、last error が更新されること、audit outcome が一件あること、resource count が元へ戻ることを確認します。複数の失敗を一度に入れず、拒否地点を特定できる表にします。

### 13.3 ケースB: plugin bundle を install して invoke する

project root から install cache path を解決し、cache schema を検証します。bundle locator と manifest を読み、route/provenance を付与します。target に合う runtime artifact を一意に選び、digest と signature を検証します。plugin policy precedence と sandbox constraint、capability class を照合し、registration と module info を生成します。invoke は registration snapshot と bridge handle を使います。

この経路で重要なのは、file path を各段階で再解決しないこと、検証済み artifact と実際に開く bytes を結び付けること、登録前の失敗で registry を汚さないことです。audit は route から invocation まで correlation できる必要があります。

### 13.4 walkthrough 90: ケースBの transaction boundary

<!-- walkthrough -->
manifest parse、artifact select、digest、signature、sandbox、registration の各段階の直後に failure hook を置きます。cache temporary file、registry entry、open module、audit buffer の状態を記録します。commit point が registration のどこにあるかを明示し、それ以前は完全 rollback、それ以後は unregister/cleanup protocol を要求します。

### 13.5 ケースC: config schema を変更して安全に移行する

old/new schema を比較し、change set と migration plan を生成します。breaking/lossy step があれば unattended apply を止めます。cost/risk summary を提示し、元 payload を backup します。plan を適用した結果を新 schema と domain invariant で検証します。失敗すれば backup から rollback し、二重故障なら双方の error を operator へ返します。

### 13.6 walkthrough 91: ケースCの crash consistency

<!-- walkthrough -->
backup 完了前、backup 後、apply 中、verify 中、commit summary 書込み中の crash を想定します。再起動時に temporary/backup marker から状態を判別できるかを見ます。現在の API が in-memory payload だけを扱うなら、disk transaction を保証しないことを明示し、caller の journal 責任を文書化します。

### 13.7 ケースD: process を起動し signal で終了する

system `Command` を検証し、system capability と effect を取得し、platform spawn を呼びます。`ProcessHandle` は OS handle と runtime identity を所有します。signal request では signal capability を別に検証し、platform primitive へ写します。kill/request 成功後に wait で終了を回収し、process/signal audit event を correlation ID で結びます。

### 13.8 walkthrough 92: ケースDで PID reuse を避ける

<!-- walkthrough -->
process 終了後に同じ PID が再利用されても、古い `ProcessHandle` から signal を送れないことを理想契約とします。OS child handle、generation、exited state のどれが identity を守るか確認します。public API が裸の PID を受け取る場合は race を完全には防げないため、保証範囲を狭く書きます。

### 13.9 ケースE: FFI wrapper を通して native 関数を呼ぶ

manifest/MIR spec を `FfiFnSig` へ変換し、library を bind、symbol を lookup、ownership spec で wrap します。call では arity/tag を検査し、executor が native 境界を越え、return tag を再検査します。audit は宣言・wrapper・結果を結び、error は typed FFI error から diagnostic へ変換されます。

### 13.10 walkthrough 93: ケースEの責任分界

<!-- walkthrough -->
誤った type label は spec producer、symbol 不在は package/deployment、argument tag 不一致は caller、native crash は外部 code/ABI、return tag 不一致は executor/binding の責任です。error taxonomy がこの分界を表せるか確認します。すべてを plugin failure へ flatten しません。

### 13.11 横断ケースから見える共通 pattern

五ケースは、未検証表現→typed representation→policy gate→owned handle→mechanism→observation→cleanup という同じ骨格を持ちます。runtime の 108 ファイルはこの各段階を領域別に実装しています。したがって新 module を読むときも、どの段階を担当し、前後の型は何かを問えば位置を見失いません。

```mermaid
flowchart LR
  U["untrusted / external representation"] --> T["typed checked value"]
  T --> P["policy gate"]
  P --> H["owned/verified handle"]
  H --> M["mechanism"]
  M --> O["diagnostic・audit・metric"]
  M --> C["cleanup / rollback"]
  P -. reject .-> O
```

### 13.12 walkthrough 94: 新機能を共通 pattern へ置く

<!-- walkthrough -->
新しい network primitive を追加すると仮定します。raw address/config の検査、network capability/effect、verified socket handle、platform mechanism、audit/metric、close/cancel をそれぞれ誰が担当するか先に表へ置きます。mechanism の関数だけ実装して完了としません。この方法は設計レビューとコード探索の双方に使えます。

## 14　108 target のソースアトラス

この章はファイル一覧の水増しではありません。読者が障害や変更要求から最初に開くファイルを選び、次にどこへ進むかを判断するための索引です。各項目は「所有する責務」「読解上の注意」「隣接先」の順で記します。行数の大きい `lib.rs` や `plugin.rs` を最初から通読するより、この依存方向を使って狭い入口から入ります。

### 14.1 root、ABI、embedding

- `abi.rs` は raw pointer、slice、UTF-8、result envelope、opaque handle を checked representation へ変える。FFI 由来の crash を調べる最初の入口であり、呼出し側の `embedding.rs` と generation を消費する release API へ進む。unsafe block 単体ではなく、その直前の長さ・alignment・ownership 判定まで読む。

- `anyhow.rs` は runtime 内で利用する error compatibility facade である。便利な context 付与が typed error/diagnostic code を文字列へ潰していないかを見る。上位 API が復旧判断を要する領域では、元 error source と分類を保持する。

- `embedding.rs` は host session の context、load/run/dispose、last error、audit を所有する。ABI status の意味、context 内 source の寿命、未 load 時の run、target gate、dispose 競合を追う入口である。decoder は `abi.rs`、実行は runtime bridge、公開 export は `lib.rs` へ接続する。

- `lib.rs` は crate module graph と非常に広い公開 facade を重ねる。ここで実装を読むより、公開名がどの module の owner を re-export しているかを確認する索引として使う。feature/cfg による API surface 差、C ABI export、test module の境界を確認する。

- `run_config.rs` は実行時設定 snapshot、extension、compatibility layer、manifest override を所有する。override 後に unrelated extension と provenance が残るかが焦点である。config facade/manifest と runtime execution の間を繋ぐため、両側から参照される。

- `runtime_bridge_abi.rs` は runtime bridge の結果を C ABI で扱える値へ写す。Rust enum/Result の layout を外へ直接晒さず、stable discriminant と owned payload を定める。allocate/free の対、version、null result を `abi.rs` と並べて読む。

- `runtime_capability.rs` は root facade から capability registry/guard を利用する橋である。backend や embedding が個別 lane の内部型へ依存しないようにする。薄い wrapper でも Stage/effect metadata を落としていないか確認する。

- `unicode.rs` は runtime root で共有する Unicode primitive/表現を持つ。casefold FFI が呼ぶ純粋処理と、text subsystem の高位 API を混同しない。Unicode version と allocation behavior は ABI 出力の互換性に影響する。

- `unicode_casefold_ffi.rs` は raw UTF-8 input、casefold、owned output の外向き境界である。不正 UTF-8、NUL、出力長、解放 API、panic sanitizer を `abi.rs` と同じ順で確認する。文字列処理が memory safety 検査の代わりにはならない。

### 14.2 capability core と個別 lane

- `capability/mod.rs` は capability subsystem の module graph と facade である。新 capability を追加するとき、実装ファイルだけでなく re-export、handle variant、builtin registration、verification を結ぶチェックポイントになる。

- `capability/contract.rs` は capability contract の形、要求・提供の比較に用いる語彙を持つ。manifest/bridge が作る要求と registry descriptor の接点として読み、文字列 ID だけの一致に縮退していないか確認する。

- `capability/descriptor.rs` は ID、Stage、provider、operations/effects、metadata など authority の記述を所有する。descriptor は実 OS handle ではなく、何を提供すると宣言したかを表す値である。constructor の default が過大権限を与えないかを見る。

- `capability/handle.rs` は 17 種類の typed handle を一つの enum へ束ねる。match の網羅性は新 variant 追加時の更新点を示す。descriptor との対応と、handle clone が実 resource ownership を複製しないことを確認する。

- `capability/registry.rs` は process-wide registry、map/ordered key、duplicate rejection、audit sink を所有する。初期化、read/write lock、poison、environment plugin loading、test reset が並列性の焦点である。registry は capability の存在を管理し、OS 操作自体は行わない。

- `capability/registry_builtin_lane.rs` は target と runtime feature に応じた builtin 一覧を構築する。新 lane の descriptor/handle を追加したのにここへの登録を忘れると取得不能になる。登録順は CLI snapshot と監査再現性へ影響する。

- `capability/verification_lane.rs` は Stage、effect、manifest/contract を組み合わせて要求を検証する。成功・拒否の両方が audit/diagnostic へ到達するかを見る。比較規則そのものは `stage.rs`、descriptor lookup は registry へ委ねる。

- `capability/audit.rs` は capability 登録・取得・拒否の領域 metadata を作る。provider や要求 effect を保持しつつ、秘密や任意 path を無制限に入れない。共通 envelope は root audit/diagnostics bridge へ接続する。

- `capability/actor.rs` は actor runtime の availability と操作集合を descriptor/handle にする。actor mailbox 実装の本体ではなく capability lane なので、実 mechanism の保証を metadata から過大推測しない。

- `capability/async_runtime.rs` は async scheduler/bridge を利用可能にする authority を記述する。scheduler の公平性や wake safety は runtime module の責務であり、ここでは Stage、provider、operations、取得規則を読む。

- `capability/collections.rs` は collections runtime の機能群を capability として公開する。collection algorithm 自体は後続分冊の責務であり、本巻では descriptor と effect classification、builtin 接続に限定する。

- `capability/fiber_runtime.rs` は target-dependent fiber availability を表す。unsupported target で偽の fallback handle を作らず、builtin list から欠落させるか明示拒否する。`runtime/fiber.rs` と cfg matrix を往復する。

- `capability/gc.rs` は GC 操作・観測の authority を記述する。GC implementation の停止時間や安全性を descriptor が保証するわけではない。operations と Stage が高位 caller の期待に合うかを見る。

- `capability/hardware.rs` は CPU/端末等の hardware access を分類する。probe と privileged operation を分け、情報取得にも fingerprinting の観点があることを audit metadata 設計へ反映する。

- `capability/io.rs` は read/write/flush 等の I/O operations を capability として列挙する。File、network、console といった mechanism の差を一つの boolean に潰さず、required effects と scope を確認する。

- `capability/memory.rs` は allocation/memory operation の authority を表す。allocator ownership と raw pointer safety は別契約である。FFI ownership spec や native memcpy と隣接するが、許可 handle は unsafe proof ではない。

- `capability/metrics.rs` は metric emit/snapshot 等の利用許可を記述する。観測データの cardinality や backend reliability は diagnostics metric layer の責務である。観測 capability を本体操作の gate と循環依存させない。

- `capability/native.rs` は native/FFI/intrinsic 境界の authority を分類する。native call を許すことと個別 signature が安全なことを分離し、FFI DSL wrapper の検査へ接続する。

- `capability/plugin.rs` は plugin load/invoke/manage の authority を記述する。plugin の capability class と runtime operator の plugin capability を取り違えない。loader policy と execution bridge がこの handle を消費する。

- `capability/process.rs` は spawn/wait/kill の operations を明示する。spawn を持つから signal も自動許可、という権限拡大を避けるため signal lane と分かれる。system process と platform primitive へ接続する。

- `capability/realtime.rs` は timing/priority 等の realtime 要求を表す。通常 scheduler の async capability とは保証が違い、OS が提供しない target もある。Stage と supported target を重点的に読む。

- `capability/security.rs` は security-related operation と profile の authority を記述する。名前だけで runtime 全体の安全性を保証する型ではない。plugin sandbox evaluation や audit policy の入力の一つとして扱う。

- `capability/signal.rs` は signal register/send/observe の権限を分ける。handler context の async-signal safety は `runtime/signal.rs`、OS mapping は platform/system lane に委ねる。

- `capability/system.rs` は platform info、env、daemon 等の system surface を束ねる。個別操作を粗い all-system handle に縮退させないよう operations を確認する。system lane の unsupported branch と一致する必要がある。

- `stage.rs` は四つの Stage、Exact/AtLeast、parse/display/rank を所有する。Stage mismatch の調査では要求の生成元、登録実値、ここでの比較を三点セットで読む。enum declaration order を暗黙契約にしない実装が要点である。

### 14.3 audit と diagnostics

- `audit/mod.rs` は共通 event/envelope と sink に関わる基礎型を持つ。領域固有 field を共通化し過ぎず、timestamp/category/action/outcome/correlation の最低限を定める。collector の drain/snapshot semantics と production persistence を分けて読む。

- `diagnostics/mod.rs` は diagnostic subsystem の facade である。code/message/metadata/source span の owner を探す索引として使い、個別 builder は下位ファイルへ進む。

- `diagnostics/diagnostic_api.rs` は host/runtime が構造化 diagnostic を構築・回収する public surface を持つ。message の表示と machine-readable code を分離し、ABI/CLI が同じ原因分類を共有できるかを見る。

- `diagnostics/audit_bridge.rs` は diagnostic と audit の情報を相互に運ぶ。diagnostic を監査へ丸ごと copy して秘密を残さないこと、audit failure を元操作 failure と取り違えないことが焦点である。

- `diagnostics/dsl.rs` は diagnostics を DSL から扱うための型・builder を提供する。DSL の自由形式 metadata に上限/正規化があるか、runtime core の code taxonomy を維持するかを確認する。

- `diagnostics/errors_api.rs` は error 値と diagnostic の接続を担う。source chain、kind、stable code、suggestion を変換時に保存する。`Display` 文字列だけを渡す branch は情報損失点として読む。

- `diagnostics/metric_point.rs` は metric 名、値、有限 attribute の構造化点である。個別 path/message を label に入れない境界を守り、audit の個別事象と分担する。

- `diagnostics/stage_guard.rs` は Stage 判定の拒否を一貫した diagnostic/metric/audit へ投影する。Exact/AtLeast の語彙と requested/actual metadata が揃うかを見る。判定そのものと観測が離れ過ぎていないか確認する。

- `diagnostics/system_api.rs` は process/signal/env/platform failure を高位 diagnostic へ変換する。OS code を metadata として保持しつつ portable kind と修正案を提供する。platform message の丸写しで終わらない。

### 14.4 config と plugin policy

- `config/collection_diff.rs` は schema/config change を `SchemaDiff` と `ChangeSet` の間で変換する。migration plan の根拠となるため、round-trip の損失、effect label、順序を読む。

- `config/compat.rs` は strict/relaxed profile、trivia、duplicate key、number policy、違反 diagnostic を所有する。許容構文の bundle と provenance を扱い、parser 本体と混同しない。

- `config/facade.rs` は load fixture、schema hints、compare/apply、map merge、change-set 出力を結ぶ。公開 fixture API の実利用、安定順、temporary path、environment guard の lifecycle が焦点である。

- `config/manifest_bridge.rs` は大きな manifest model、TOML parse、builder、validation、capability extraction、DSL/build/plugin normalization を持つ。parse success と semantic validity を分け、legacy path の由来を保存する。

- `config/migration.rs` は plan、step、breaking/lossy、cost、backup、verify、rollback、summary を所有する。個々の関数を別々に呼ぶ caller が recovery protocol を守るか確認する。

- `config/plugin_install_cache.rs` は project-local install cache の schema、validation、bootstrap、root discovery、atomic save を担う。cache を権限 bypass にせず、schema mismatch と partial write を拒否する。

- `config/plugin_policy.rs` は Stage default、mode、source、precedence、environment parsing、prod-permissive 検出を持つ。値と source を組で追い、不正な env によって policy が静かに変更されないようにする。

- `config/plugin_registry.rs` は registry plugin metadata の JSON parse/validation を担当する。runtime registry 登録より手前の外部表現境界であり、unknown/duplicate/shape error の分類を保つ。

### 14.5 runtime execution と plugin lanes

- `runtime/mod.rs` は execution subsystem の facade である。公開 re-export と module graph を確認し、実処理は各 lane へ降りる。循環依存を避ける境界として読む。

- `runtime/api.rs` は host/backend が runtime を利用するための高位 API を所有する。入力値から bridge/task/plugin へ進む orchestration と error conversion が焦点で、mechanism を再実装しない。

- `runtime/bridge.rs` は bridge descriptor、registry、Stage probe record、acquire、diagnostic metadata を持つ。duplicate rejection と verified handle の意味が中核である。

- `runtime/runtime_bridge_lane.rs` は bridge を capability/runtime の lane として接続する。core registry と実行 API の adapter であり、required capability/effect metadata を落とさない。

- `runtime/capability_probe_lane.rs` は実行直前の capability/Stage probe をまとめる。probe record、失敗 diagnostic、fallback 選択を追い、未検証 handle が mechanism へ渡らないことを確認する。

- `runtime/async_bridge.rs` は async operation と scheduler/host callback の橋渡しを担う。wake、cancel、result ownership、embedding dispose を跨ぐ lifetime が焦点になる。

- `runtime/async_scheduler.rs` は ready queue、poll、wake、shutdown と進行保証を所有する。単体 queue より state transition と lost wake、重複 enqueue、公平性を読む。

- `runtime/fiber.rs` は fiber lifecycle と target primitive の adapter である。capability absence、stack/resource ownership、join/cancel、unsupported target の扱いを確認する。

- `runtime/io_handler.rs` は execution engine が I/O request を capability/IO subsystem へ渡す入口である。request/result の ownership、effect gate、cancel、partial I/O error を追う。I/O implementation 本体は別分冊境界である。

- `runtime/signal.rs` は OS handler と通常 scheduler 文脈の間を橋渡しする。handler 内の最小操作、queue/flag、subscription lifetime、unregister race が焦点である。

- `runtime/std_concurrency_runtime.rs` は標準 concurrency surface を runtime task/async/fiber mechanism へ繋ぐ。stdlib API の意味説明は後続分冊、本巻では scope と handle の所有に限定する。

- `runtime/task_scope.rs` は child ownership、join/cancel、failure propagation を持つ。scope 終了後に detached task が残らないか、複数 error をどう集約するかを読む。

- `runtime/unsafe_ops.rs` は policy 上 unsafe な操作の gate/audit と、局所的な Rust unsafe 境界を接続する。capability handle と memory safety proof を混ぜない。

- `runtime/plugin.rs` は bundle manifest、signature/digest、artifact、sandbox、loader、registration、error taxonomy、audit collector を統合する。大きいため public type と loader methods から入り、route→artifact→verify→register の順で読む。

- `runtime/plugin_action_contract.rs` は plugin manager action の要求・結果 contract を定める。文字列 action を unchecked dispatch せず、allowed transition と required fields を型で表す。

- `runtime/plugin_audit_fields.rs` は plugin lifecycle で共有する audit key/field の語彙を集約する。lane ごとの綴り違いと情報漏えいを防ぎ、stable analytics contract を守る。

- `runtime/plugin_bridge_base_lane.rs` は plugin bridge 共通の descriptor/要求検証を持つ。native/Wasm の差より前に適用する policy をここへ置き、各 lane の bypass を防ぐ。

- `runtime/plugin_bridge_native_lane.rs` は native artifact の bridge を担当する。library/symbol/ABI/ownership は FFI DSL と接続し、native code を sandbox 成功と同一視しない。

- `runtime/plugin_bridge_wasm_lane.rs` は Wasm artifact の bridge と metadata を扱う。module hash、bundle hash、target/runtime profile、instance lifecycle を native lane と異なる mechanism として読む。

- `runtime/plugin_contract_request_lane.rs` は外部/manager request を typed contract へ変える。欠落 field、unknown action、capability request を登録前に拒否する入口である。

- `runtime/plugin_contract_response_lane.rs` は manager/bridge result を安定 response へ写す。error code、failure class、audit correlation を失わず、内部 object を外へ直接公開しない。

- `runtime/plugin_execution_bridge.rs` は検証済み registration を実 invoke mechanism へ渡す。invoke 中の panic/error、timeout/cancel、return ownership、module lifetime を読む。

- `runtime/plugin_manager_action_lane.rs` は install/load/enable/disable/invoke 等の action dispatch と state transition を持つ。不正な順序を明示的な error にし、文字列分岐の default success を避ける。

- `runtime/plugin_manager_bundle_lane.rs` は bundle path/manifest/cache と manager state を繋ぐ。検証済み artifact と登録 transaction、rollback が焦点である。

- `runtime/plugin_manager_policy_lane.rs` は resolved policy を manager action へ適用する。config source、permissive exception、sandbox profile を invocation まで保持する。

- `runtime/plugin_runtime_manager.rs` は plugin 集合と lifecycle state の所有者である。lock granularity、duplicate ID、unload 中の invoke、shutdown cleanup、audit correlation を中心に読む。

### 14.6 platform と system

- `platform/mod.rs` は共通 facade 向けに OS 実装を選択する cfg 境界である。unsupported target の compile error/stub policy と、public API の一貫性を確認する。

- `platform/error.rs` は portable kind、message、raw code を持つ。errno/GetLastError を保存しつつ、上位 system code が OS 数値へ依存しないようにする。

- `platform/target_lane.rs` は compile target の snapshot を `TargetInfo` にする。build host の動的情報と混ぜず、manifest artifact/capability registration の入力にする。

- `platform/posix/mod.rs` は POSIX submodules の facade、`libc.rs` は raw libc 接続を担う。unsafe call の局所 contract、errno capture のタイミング、C string/NUL、fd ownership を確認する。

- `platform/posix/process.rs` は spawn、wait、kill と child ownership を持つ。kill と終了回収を分け、drop/zombie、再 wait、PID identity を読む。

- `platform/posix/signal.rs` は高位 signal enum を POSIX number への変換と send 処理へ繋ぐ。未知/unsupported signal、pid validation、errno mapping を扱い、handler registration 本体と区別する。

- `platform/mac/mod.rs` は macOS 差分の facade、`darwin.rs` は Darwin primitive、`cocoa.rs` は Cocoa 接続を持つ。POSIX 共通路へ置けない差だけを隔離し、thread/ownership 前提を明記する。

- `platform/windows/mod.rs` は Windows facade、`win32.rs` は file/process HANDLE 操作を担う。invalid sentinel、UTF-16 path、close/Drop、wait code、GetLastError の即時 capture が焦点である。

- `system/mod.rs` は process/signal/env/daemon/platform-info の高位 facade である。Reml 向けの意味と capability lane を探す入口として使う。

- `system/audit.rs` は process/signal event と共通 envelope の field を組み立てる。correlation、PID reuse、args/env/payload の情報最小化を確認する。

- `system/process.rs` は `Command`、`SpawnOptions`、`ProcessHandle`、typed error を所有する。platform primitive の上で input validation、lifecycle、context を提供する。

- `system/process_lane.rs` は system process API を capability/Stage/effect gate へ接続する。spawn/wait/kill の個別 operation が適切な権限を要求するか見る。

- `system/signal.rs` は runtime signal info を安定 `SignalDetail/Payload` へ変える。raw pointer を保持せず、unknown/optional data を正直に表す。

- `system/signal_lane.rs` は register/send/observe を signal capability と runtime bridge へ繋ぐ。handler context の制限と通常 callback の境界を保つ。

- `system/env.rs` は environment get/set/remove の意味を提供し、`env_lane.rs` は capability/effect/audit を適用する。非 Unicode、process-global mutation、parallelism、secret logging を中心に読む。

- `system/daemon.rs` は daemon config と高位 lifecycle、`daemon_lane.rs` は target support と capability gate を繋ぐ。部分失敗時の cleanup と unsupported の明示が重要である。

- `system/platform_info_lane.rs` は target/platform 情報を system capability 経由で公開する。compile target と runtime-detected value の由来を metadata に残し、fingerprinting/audit を考慮する。

### 14.7 運用・FFI・試験入口

- `cli/mod.rs` は小さな CLI spec/parser、typed error、diagnostic/audit collector を持つ。spec error と argv error、global collector isolation、安定 code を確認する。

- `bin/reml_capability.rs` は registry snapshot を運用者へ出す。target/plugin 環境を反映した実測器として、JSON schema、順序、exit code、秘密の除外を見る。

- `bin/net_loopback_harness.rs` と `bin/std_net_loopback_harness.rs` は native/runtime と std surface の loopback smoke を支える補助 binary である。製品 daemon ではなく test harness として、timeout、address、cleanup、exit status を読む。sandbox 内の network 拒否と実装 failure を分ける。

- `ffi/mod.rs` は FFI subsystem facade、`ffi/dsl/mod.rs` は型、signature、library/raw/wrapped function、ownership、executor、audit、error を実装する。外部 library の真の ABI を型だけで証明できない境界を明記する。

- `native/mod.rs` は LLVM intrinsic 名/signature、Rust facade、native audit metadata を持つ。backend lowering、実 C export、allocator agreement は別責務であり、ここでは facade の値と観測を検証する。

- `test_support.rs` は runtime test fixture、global state reset、mock/guard を共有する。test だけの便宜 API が production module を緩めないこと、panic 時にも環境と registry を復元することを確認する。

### 14.8 walkthrough 95: アトラスを使った探索演習

<!-- walkthrough -->
「Windows だけ plugin invoke が Stage mismatch になる」という報告を受けたら、まず `plugin_execution_bridge` の error metadata、次に `plugin_manager_policy_lane` の resolved policy、`capability/verification_lane` の要求、`registry_builtin_lane` の target-dependent 登録、`target_lane` の値を追います。いきなり `win32.rs` を直しません。OS 差が mechanism ではなく登録/policy metadata から生じる可能性を先に除外します。

## 15　試験コードを実装契約として読む

### 15.1 pass 数ではなく、どの境界を閉じたかを問う

runtime crate の test が多数 pass しても、それだけで全 target、native link、sandbox、race が保証されたとは言えません。試験証拠は、対象、build feature、target、実行 host、link の有無、ignored、外部資源、failure injection を伴って読みます。本章では unit test を仕様の補助線として用い、何が未検証かも同時に記録します。

### 15.2 test pyramid を runtime 向けに組み替える

純粋な Stage/parse/diff は unit test が有効です。registry/plugin/config は global state と filesystem を含む component test が必要です。embedding/FFI/platform は ABI/link/process/network を含む integration/smoke が必要になります。cross-target は compile check と実機試験を分けます。上層だけを増やすのでも、mock だけで満足するのでもなく、危険な境界ごとに最小の実証を置きます。

```mermaid
flowchart TD
  U["pure unit: Stage・parse・diff"] --> C["component: registry・plugin・migration"]
  C --> I["integration: embedding・FFI・process"]
  I --> S["smoke: linked binary・loopback・CLI"]
  S --> X["target matrix / 実機"]
  X --> E["evidence ledger"]
```

### 15.3 Stage の table-driven test

四つの actual Stage と Exact/AtLeast の全組合せは小さな真理値表にできます。代表例だけでは rank の端や Exact の意味変更を見逃します。parse については大小文字、前後の whitespace、空文字列、未知の値、接頭辞のみの入力、表示からの round-trip を含めます。serde representation は `FromStr` と同じとは限らないため別に確認します。

### 15.4 walkthrough 96: Stage 真理値表を生成する

<!-- walkthrough -->
expected rank から期待値を計算する test helper と、production `satisfies` が同じ関数を共有してはいけません。test 側は明示 table を持ち、実装の誤りを複製しません。失敗 message に requirement、actual、expected を出し、どの cell が壊れたか一目で分かるようにします。

### 15.5 ABI decoder の境界値

pointer test は null/non-null だけでは足りません。length の zero、negative、最大付近、積の overflow、misalignment、invalid UTF-8、interior NUL、dangling handle、wrong magic/version/kind、released generation を扱います。実際に不正 pointer を dereference して crash を期待せず、dereference 前に判定できる境界を fixture で作ります。

### 15.6 walkthrough 97: zero length の二つの表現

<!-- walkthrough -->
`null + 0` と `non-null + 0` の双方を渡し、仕様上 empty とするなら同じ成功値になるかを見ます。`null + positive` は拒否します。長さを bytes と element 数のどちらで受けるかを型ごとに確認し、`f64` なら multiplication overflow と alignment を別ケースにします。

### 15.7 panic sanitizer の試験

panic を故意に起こす callback/closure を ABI boundary 内で実行し、process が unwind を外へ漏らさず stable status/result を返すことを確認します。panic payload が `&str`、`String`、その他の型である場合を分けます。message に secret/source 全文を漏らさず、last error が有効な NUL-terminated buffer になるかを見ます。

### 15.8 walkthrough 98: panic 後も context を使えるか

<!-- walkthrough -->
一回の run で sanitizer が panic を捕捉した後、context が poisoned/failed state になるのか、次の load/run を許すのかを仕様化します。再利用可能なら内部 partial state が rollback されている必要があります。再利用不可なら以降の操作を一貫した context error で拒否し、dispose だけは成功させます。

### 15.9 opaque handle の state-machine test

create→borrow→take/release の正常 path に加え、wrong type、wrong ABI version、double release、borrow after release、stale generation を試します。address reuse を allocator 任せで再現する必要はなく、generation を明示的に変えた fixture で ABA 防止を検証できます。並列 borrow/release が許されないなら API/lock で明示します。

### 15.10 walkthrough 99: destructor call count

<!-- walkthrough -->
drop counter を持つ payload を handle に入れ、正常 release、error return、panic sanitizer、context dispose の各経路でちょうど一回 drop されることを assert します。leak と double free の双方を一つの counter で検出できます。FFI 側に free API が複数ある場合は wrong-free が kind check で拒否されるかも見ます。

### 15.11 registry test の隔離

global registry、environment、audit collector、FFI executor は process-wide state を共有します。test ごとの reset だけでは、並列実行中に他の test の中間状態を消してしまいます。共有 mutex を取得し、元の状態の退避から setup、operation、assert、restore まで全体を囲みます。panic 時の restoration には RAII guard を使います。

### 15.12 walkthrough 100: test lock の範囲をレビューする

<!-- walkthrough -->
helper が lock guard を返さず、内部での setup 後すぐに解放していないかを確認します。assertion と collector drain まで lock 内に置きます。environment restoration を lock 解放より後にすると、別の test が一瞬誤った値を見てしまいます。lock poisoning 時に安易に inner を使うか、test failure を明示するかも決めます。

### 現行補足――2026-08-24 RTDTIH実装同期

runtime 境界では test operation の resource policy と診断 emit を分離します。snapshot は fixture root 外へは書き出さず、通常の verify でも更新しません。fuzz は case・byte budget を強制し、failure artifact を再現可能な範囲で保存します。diagnostic `4.0.0` writer は source SHA/version を保持し、audit・CLI・LSP が同じ完成値を共有します。budget 超過、stale source、transport failure については、product failure と infrastructure failure を混同せずに返します。

### 15.13 registry snapshot test の更新規則

builtin ID 一覧の snapshot は、意図しない追加・削除と順序変更を検出します。ただし target cfg によって内容が異なるため、一枚の golden file を全 OS で共用しません。新しい capability を追加する際は、descriptor、handle、builtin lane、verification、CLI output、docs のすべての更新をレビューし、snapshot だけを機械的に更新しません。

### 15.14 walkthrough 101: snapshot diff を意味差分へ変える

<!-- walkthrough -->
ID が一つ増えたときは、provider、Stage、operations、effects、target condition も assertion します。JSON の textual diff が field order の違いだけなら、canonical serializer を直します。削除の場合は、互換 alias/deprecation と manifest 利用者への影響を確認します。

### 15.15 plugin verification の fixture design

valid bundle を一つ copy し、1 field ずつ壊します。manifest syntax、schema、artifact target、ambiguous precedence、digest、signature algorithm、signature bytes、expired exception、sandbox constraint、capability class の各観点を分離します。複数の破損を同時に入れると最初の拒否しか観測できず、後段の branch が未試験になります。

### 15.16 walkthrough 102: signature fixture を自己言及させない

<!-- walkthrough -->
test が production の署名生成/正規化関数を使って expected signature を作ると、同じ bug を共有してしまいます。可能なら固定の既知 vector、独立 tool、標準 test vector を使います。algorithm 名だけでなく、signed bytes と public key identity も fixture metadata に記します。

### 15.17 plugin partial-effect assertion

verification rejection test では error variant に加え、registry entry がないこと、cache commit がないこと、module open counter が zero であること、temporary file が cleanup されていること、audit rejection があることを確認します。成功 test は逆に、registration、module info、invoke、unload/shutdown cleanup まで通します。lifecycle の途中で test を終えません。

### 15.18 walkthrough 103: loader hook の粒度

<!-- walkthrough -->
filesystem や dynamic loader 全体を巨大な mock にせず、artifact bytes read、signature verifier、module opener、registry commit の境界に小さな hook を置きます。mock が production path を飛び越えないことが重要です。hook は test feature/private module に閉じ込め、production で差し替え可能な security bypass にしません。

### 15.19 migration property test

schema diff と plan は、小さな schema を生成して「同一 schema は空 plan」「add field は元の field を消さない」「remove は breaking」「rename mapping は一意」「plan apply 後の verify」を property として試せます。任意の文字列生成では無効な schema ばかりになるため、valid schema generator と mutation generator を分けます。

### 15.20 walkthrough 104: rollback invariant

<!-- walkthrough -->
任意の valid payload と、途中の step で失敗する injector を用意し、rollback 後の payload が開始時と byte-equivalent または semantic-equivalent になることを確認します。順序や formatting を保存しない migration なら equivalence の定義を明示します。backup handle が別の schema/session のものなら拒否します。

### 15.21 atomic save の fault injection

temporary create、write、flush、rename の各段階で失敗を注入し、old cache が完全なまま残っているか、temporary の残骸が識別可能かを確認します。実 filesystem の容量不足を無理に起こすよりも、writer/filesystem adapter を用います。directory fsync が durability 要件に含まれるかも明示します。

### 15.22 walkthrough 105: concurrent cache writer

<!-- walkthrough -->
2 つの writer が異なる entry を同時に保存する場合、last-writer-wins、file lock、compare-and-swap/version のどれを採用するかを契約化します。atomic rename は破損を防ぎますが、lost update は防ぎません。更新時刻だけで conflict を検出するなら、時計の衝突も考慮します。

### 15.23 scheduler test を時間から状態へ変える

`sleep(10ms)` 後に task が終わることを期待する test は遅い環境で不安定になり、race の位置を固定できません。barrier、manual waker、deterministic queue、virtual clock を用いて wake-before-park、cancel-during-poll、shutdown-after-enqueue を再現します。timeout は deadlock 防止の最終保険にします。

### 15.24 walkthrough 106: cancel と Ready の競合

<!-- walkthrough -->
task が result を commit する直前に cancel を発行し、契約が Ready 優先か cancel 優先かを固定します。どちらでもよいのではなく、resource cleanup と caller expectation に整合する一つを選びます。二重 callback と result leak がないことを counter で検証します。

### 15.25 signal test の安全な代替

実 signal は process 全体へ影響し、test runner を終了させ得ます。mapping と queue は pure/component test で、実 handler は専用の harness process で試します。parent が child を起動し、ready handshake 後に signal を送り、exit/report を回収します。timeout 時は child を確実に cleanup します。

### 15.26 walkthrough 107: signal harness protocol

<!-- walkthrough -->
handler の設置前に signal を受けないよう、child は ready byte/line を返します。parent はそれを待ってから signal を送信し、child は通常文脈で受信 event を出力して終了します。stdout protocol と diagnostic stderr を分け、exit code、signal number、event count を assertion します。

### 15.27 process test と外部環境

存在する command 名を `PATH` から探す test は環境依存です。test fixture 自身の helper binary を build し、絶対 path で起動します。working directory、env inheritance、stdout/stderr、exit status、kill/wait を制御します。sandbox が process spawn を拒否した場合は product failure と区別します。

### 15.28 walkthrough 108: helper binary の契約

<!-- walkthrough -->
helper は echo、sleep-until-signal、exit-with-code のような最小 subcommand を持ち、network や shell に依存しません。parent は protocol version を渡し、異なる build artifact の混在を検出します。test 終了後に child が残っていないか確認します。

### 15.29 platform target test の四段階

第一段階は current host の unit/component です。第二段階は別 target の `cargo check` です。第三段階は cross link です。第四段階は emulator/CI/実機での実行です。第二段階の成功を第四段階と同じ「対応」とは書きません。target standard library/toolchain 不在、linker 不在、実行環境不在も evidence の制約として記録します。

### 15.30 walkthrough 109: `cfg` branch coverage report

<!-- walkthrough -->
各 target file の public function を列挙し、current host test、cross-check、実機 test ID を対応させます。未対応 stub が成功値を返すなら negative assertion を追加します。compile されない private helper も target check で型検査される配置か確認します。

### 15.31 FFI DSL test の mock と native smoke

mock executor は arity/tag/ownership/error/audit を安全に試せますが、calling convention、symbol lookup、library lifetime を証明しません。小さな C/Rust fixture library を link/load する smoke を別に持ちます。allocator を跨ぐケースは専用の allocate/free pair で試します。

### 15.32 walkthrough 110: native smoke の最小集合

<!-- walkthrough -->
固定幅整数の加算、f64 round-trip、const input pointer、owned output+destructor、意図的な symbol absence を用意します。struct-by-value や variadic は target ABI 差が大きいため、対応を宣言するなら別の fixture が必要です。crash を成功条件にする negative test は避けます。

### 15.33 embedding smoke は別言語 caller で行う

Rust 内から `extern "C"` 関数を呼ぶ test は ABI surface の一部しか検証しません。C 等の host fixture を compile/link し、header declaration、symbol visibility、calling convention、result layout、free pair を確認します。Rust test と host smoke の双方が必要です。

### 15.34 walkthrough 111: header drift を検出する

<!-- walkthrough -->
export 定数/型から header を生成するか、checked-in header と Rust definition の size/alignment/discriminant を static assertion で検証します。ABI version を変えずに layout が変われば test を失敗させます。host が古い version を渡した場合の rejection も実 caller から試します。

### 15.35 CLI golden test

CLI は exit status、stdout machine output、stderr diagnostic を別々に assertion で検証します。JSON は parse 後に canonical value で比較し、human text の検証は安定 code と重要な fragment に限定します。locale/color/path により変わる部分を golden file へ無理に固定しません。

### 15.36 walkthrough 112: stdout を汚さない

<!-- walkthrough -->
`reml_capability --output json` の正常時に stdout が一つの JSON document、stderr が空または明示的な warning だけであることを確認します。effect/audit fallback が stdout に出ると pipeline を壊すため、出力先を stderr または別の sink に限定します。失敗時も partial JSON を出しません。

### 15.37 ignored test を存在しないことにしない

ignored test は skip 理由、再開条件、owner、関連 issue/packet を持つべきです。外部 library 不在、flaky、未実装、破壊的といった理由はそれぞれ意味が異なります。試験集計では pass と分け、長期間 ignored のままなら実装保証から除外します。

### 15.38 walkthrough 113: ignored inventory

<!-- walkthrough -->
test listing から ignored test の名前を抽出し、理由コメントと実行コマンドを evidence ledger に記します。現在の環境で安全に実行可能なら明示指定して結果を取ります。失敗しても通常の suite が緑だった事実で隠しません。

### 15.39 feature matrix

default feature だけで compile/test すると optional metrics/native/plugin lane が腐ります。feature ごとの相互作用は組み合わせ爆発を起こすため、default、no-default、重要な各 feature の単独、代表的な複合を選びます。feature が public API を変えるなら doc build も含めます。

### 15.40 walkthrough 114: feature-off の facade

<!-- walkthrough -->
feature を切ったとき `lib.rs` が存在しない型を re-export しないか、builtin registry が capability を登録しないか、CLI が unavailable を明示するかを確認します。stub success で機能があるように見せません。manifest が feature-required artifact を要求した場合の diagnostic も試します。

### 15.41 evidence ledger の書き方

各行に command、commit、host/target、features、result、pass/ignored、artifact/log、解釈、未確認を記します。「cargo test 成功」の一行では native link と platform coverage が分かりません。再実行可能な command と、観測事実から導いた限定的な結論を分けます。

### 15.42 walkthrough 115: 証拠から主張を作る

<!-- walkthrough -->
Stage unit test 全 pass なら「Stage 比較の現在の test matrix は pass」と書けます。「全 capability が安全」は導けません。macOS の process test pass から Windows support は導けません。証拠の射程を一段ずつ限定する練習が、ソース解説の信頼性を守ります。

## 16　障害診断と変更の実践

### 16.1 症状を層へ分類する

runtime 障害が、入力/表現、policy gate、registry/state、mechanism、observation、cleanup のどこで起きたかを分類します。message に `plugin` とあっても loader の問題とは限らず、config precedence や Stage registry が原因かもしれません。最初に stable code、failure class、audit event、last successful transition を集めます。

### 16.2 walkthrough 116: 二分探索ではなく gate walk

<!-- walkthrough -->
処理順に沿って、各 gate の入力と出力を記録します。parse 済みか、descriptor があるか、Stage が合うか、effect があるか、target が合うか、handle が発行されたか、mechanism が呼ばれたかを yes/no で埋めます。最初の no が修正候補であり、その後段を変更しません。

### 16.3 「capability がない」

まず ID の正規化と CLI snapshot を確認します。次に builtin/plugin provider、target cfg、feature、environment manifest、duplicate rejection を見ます。存在するが取得できない場合は Stage/effect/contract mismatch であり、不在とは別です。registry audit に lookup と rejection の分類が必要になります。

### 16.4 walkthrough 117: target-dependent missing

<!-- walkthrough -->
macOS にはあるが Linux にはない capability を比較するとき、snapshot diff、`registry_builtin_lane` の cfg、descriptor provider、target lane を追います。意図された unsupported なら fallback/diagnostic を改善し、登録忘れなら handle/mod/facade/test を一式更新します。

### 16.5 「同じ manifest なのに policy が違う」

resolved value だけでなく source を出します。CLI、env、manifest、Stage default の precedence を調べ、invalid env の fallback を確認します。process manager や IDE が環境変数を注入している場合、shell での再現と embedding host での再現が異なります。

### 16.6 walkthrough 118: provenance report

<!-- walkthrough -->
debug output に stage/mode/source を secret なしで出し、二つの環境を比較します。manifest path と schema version、env key の存在（値は必ずしも出さない）、explicit override の有無を記録します。違いが見つかったら precedence 実装より先に入力由来を修正します。

### 16.7 「plugin の署名が突然失敗する」

artifact bytes、canonicalization、digest、signature algorithm/key、install route、cache を順に確認します。path が同じでも file 内容や symlink target が変わり得ます。検証対象の digest と実際にロードされる artifact の binding を調べます。clock は期限付き exception にだけ関係し、digest mismatch を時計で説明しません。

### 16.8 walkthrough 119: digest pipeline の採取

<!-- walkthrough -->
秘密 key や署名 material を出さず、artifact logical ID、size、computed digest、expected digest、route、target profile を採取します。検証前後で file metadata/path が変わっていないかを見ます。再 download で直った場合も cache corruption と配布元変更を区別します。

### 16.9 「plugin は登録されるが invoke できない」

registration と invocation の gate は異なります。module info、artifact route、bridge descriptor、required runtime capabilities/effects、ABI version、manager state を調べます。unload/disable と競合していないか、registration snapshot が古い policy を持っていないかも見ます。

### 16.10 walkthrough 120: state transition history

<!-- walkthrough -->
install→verified→registered→enabled→invoking の event を correlation ID で並べます。最後の成功 state と最初の拒否 action を特定します。manager lock の外で module handle を使う場合、unload が同時に lifetime を終えていないか ownership を追います。

### 16.11 「embedding host が時々 crash する」

ABI version、pointer/length/alignment、handle magic/kind/generation、threading、callback lifetime、dispose race を優先して確認します。panic sanitizer が捕捉するのは Rust unwind であり、undefined behavior や foreign exception、process abort は救えません。crash dump の instruction pointer と最後の audit event を対応させます。

### 16.12 walkthrough 121: 最小 host reproducer

<!-- walkthrough -->
GUI や大規模 host から切り離し、create/load/run/error/free/dispose だけの C fixture に縮小します。同じ buffer lifetime と thread interleaving を保ちます。ASan 等を使う場合は runtime/host 双方の build 条件を記録します。Rust unit test だけにすると再現しなくなるなら ABI declaration/layout の差を疑います。

### 16.13 「last error が文字化けまたは変わる」

last error pointer の有効期間、次の API call による上書き、NUL、UTF-8、host copy のタイミングを見ます。pointer を保存して後から読む host は契約違反になりえます。owned diagnostic handle を提供する場合は free pair と generation を使います。

### 16.14 walkthrough 122: error lifetime probe

<!-- walkthrough -->
失敗直後に pointer/length を copy し、次の成功/失敗 call 後に元 pointer を読むケースを分けます。仕様が「次 call まで有効」なら host fixture で明示します。thread ごとか context ごとかも確認し、別 context の call で変わらないことを試します。

### 16.15 「migration 後に一部設定が消える」

diff、plan、lossy conversion、merge order、unknown extension の保存、verification、summary を追います。parse/serialize の round-trip で comment/order が失われることと、意味を持つ field が失われることを分けます。backup payload と change set が最重要証拠です。

### 16.16 walkthrough 123: missing field の所在

<!-- walkthrough -->
old payload に field があったか、diff が remove/rename と認識したか、plan step が生成されたか、apply output に存在したか、serializer が出力したかを順に確認します。最初に消えた段階を直します。rollback 前に failure artifact を保存し、調査証拠を失わないようにします。

### 16.17 「cache JSON が壊れる」

atomic save の temporary/flush/rename、複数 writer、filesystem、process crash を確認します。JSON serializer の bug と partial write を区別します。old file と temp file の mtime/size/schema、writer audit を採取します。直接上書き path が残っていないか全 call site を検索します。

### 16.18 walkthrough 124: writer を一つにする

<!-- walkthrough -->
`PLUGIN_INSTALL_CACHE_RELATIVE_PATH` と save/open/write call を `rg` で探し、atomic helper を迂回する path を列挙します。writer API を module-private にし、更新は read-merge-validate-atomic-save を通します。concurrent update policy を test します。

### 16.19 「task が終了しない」

ready queue、waker、park flag、scope child list、cancel token、blocking I/O、signal wait を調べます。thread dump と scheduler state snapshot を取り、最後に poll された task と wake source を特定します。timeout を増やして隠しません。

### 16.20 walkthrough 125: stuck task の ownership graph

<!-- walkthrough -->
scope→task→resource→waker/queue の reference graph を描きます。cycle で drop されないのか、wake を失って queue にいないのか、blocking call 中なのかを切り分けます。cancel 後も child count が減らないなら join/result commit path を追います。

### 16.21 「signal を受けると deadlock する」

handler 内の lock/allocation/logging、通常文脈への handoff、scheduler wake、unregister を見ます。handler が共通 audit sink の lock を取る設計は危険です。handler では signal-safe な flag/pipe だけを使い、詳細 event は consumer が作ります。

### 16.22 walkthrough 126: handler-call graph audit

<!-- walkthrough -->
OS handler entry から呼ばれる関数を全て列挙し、allocation、mutex、format、I/O、panic の可能性がある箇所に印をつけます。安全性が不明な wrapper は呼びません。test harness で高頻度 signal と shutdown を競合させ、event loss/duplicate/lockup を測ります。

### 16.23 「Windows だけ close/wait に失敗する」

HANDLE sentinel、ownership move、二重 close、wait return code、GetLastError capture、UTF-16 path を確認します。POSIX fd/PID の仮定を共通層へ持ち込みません。current host で再現できなければ cross-check と Windows 実機証拠を分けます。

### 16.24 walkthrough 127: raw code の保存

<!-- walkthrough -->
`PlatformErrorKind` へ変換する前後で GetLastError が別 API call により上書きされていないか見ます。失敗直後に capture し、kind と raw code の双方を diagnostic metadata へ渡します。message formatting は capture 後に行います。

### 16.25 「FFI call の戻り値がおかしい」

MIR type label、`FfiFnSig`、calling convention、symbol、target ABI、argument promotion、return tag、library version を確認します。lookup success は signature 一致を保証しません。mock executor が通っても native smoke が必要です。

### 16.26 walkthrough 128: ABI mismatch の非破壊診断

<!-- walkthrough -->
実 call を繰り返して crash を観測する前に、header/binding metadata、symbol dump、size/alignment static assertion、fixture version を比較します。特に struct-by-value と variadic を避けて最小 scalar call に縮小します。誤 signature の実行は未定義動作なので diagnostic 手段にしません。

### 16.27 capability を追加する変更

ID と責務を定め、descriptor/handle variant/個別 lane/mod re-export/builtin registration/verification/audit/CLI snapshot/test/docs を更新します。Stage、provider、operations、effects、target cfg を明示します。既存の粗い capability に operation を足すか、新 capability に分けるかは最小権限で判断します。

### 16.28 walkthrough 129: capability 追加レビュー

<!-- walkthrough -->
manifest から要求できるか、runtime bridge が handle を消費するか、unsupported target の挙動、duplicate ID、feature-off、audit metadata、deprecation path をチェックします。descriptor だけ登録して実 mechanism がない placeholder を Stable にしません。

### 16.29 Stage を上げる変更

Alpha→Beta/Stable は enum 値の書換えだけではありません。semantics、error、target behavior、test/evidence、manifest requirement、plugin policy default、documentation を確認します。`Exact(Alpha)` 利用者は Stage 上昇で拒否されるため、AtLeast との違いが互換性影響になります。

### 16.30 walkthrough 130: Stage promotion impact search

<!-- walkthrough -->
capability ID、Stage constructor、manifest fixture、Exact/AtLeast requirement、snapshot、diagnostic golden を検索します。Stable へ上げた後に Experimental target branch が残るなら promotion を止めます。release note に Exact 利用者の migration を書きます。

### 16.31 plugin policy default を変える変更

default mode 変更は既存 bundle の受理を変えます。production/dev Stage、env/manifest override、permissive exception、audit/metric、cache bootstrap を matrix で試します。security 強化でも既存 workflow を突然壊すため、診断と移行期間が要ります。

### 16.32 walkthrough 131: policy rollout

<!-- walkthrough -->
まず warning/audit、次に opt-in strict、最後に default strict の段階を設計します。各段階で source を表示し、override の期限を設けます。permissive exception が恒久化しないための telemetry を用意しますが、plugin ID の機密性も考慮します。

### 16.33 manifest field を変更する

schema version、serde alias/default、validator、normalizer、builder、compat diagnostic、migration、plugin loader、fixtures を更新します。field rename では新旧同時指定時の規則を定めます。parse できることと意味が同じであることを別々に試します。

### 16.34 walkthrough 132: field rename の終端

<!-- walkthrough -->
旧 field のみ、新 field のみ、両方が同値、両方が異値、どちらもなしの各ケースを試します。旧形式の使用を metadata/audit に残し、削除する version を決めます。normalization 後に loader が旧 field を直接読まないよう、call site を検索します。

### 16.35 ABI surface を変更する

既存の struct layout、enum discriminant、function signature は、ABI version を据え置いたまま変更しません。新 API/field は versioned structure、size field、別 symbol などで導入します。Rust header、C fixture、symbol visibility、free pair、old host rejection/compatibility を更新します。

### 16.36 walkthrough 133: ABI change checklist

<!-- walkthrough -->
`repr(C)`、size/alignment、field offset、integer width、calling convention、nullability、ownership、threading、panic、version negotiation をレビューします。Rust 同士の test だけで完結させず、旧 header の host fixture を link/run します。破壊的変更であれば symbol/version を分けます。

### 16.37 platform を追加する

target lane、cfg facade、error mapping、process/file/signal primitives、system lanes、capability registration、unsupported daemon 等を段階的に実装します。compile、link、実機を別 milestone にし、stub success を避けます。resource ownership と raw error capture は最優先です。

### 16.38 walkthrough 134: 新 target の最初の vertical slice

<!-- walkthrough -->
target info→一つの harmless primitive→PlatformError→system API→capability→CLI/test まで縦に通します。全 API の空 stub を先に作るより、一経路の ownership/error/audit を完成させます。その後 process wait/kill、signal、file を増やします。

### 16.39 audit field を追加する

値の出所、必要性、機密性、cardinality、寿命、sink access、schema compatibility を確認します。領域固有の key 定数へ追加し、diagnostic/metric と役割を分けます。missing/default をどう解釈するかを consumer と合意します。

### 16.40 walkthrough 135: audit schema evolution

<!-- walkthrough -->
旧 event を新 reader が読めるか、また新 event を旧 reader が未知 field を無視して読めるかを試します。必須の semantics を field 追加だけで変えません。PII/secret review と retention の確認を通し、golden snapshot は意味を確認したうえで更新します。

### 16.41 runtime 変更の最終 checklist

変更対象の typed representation、authority、mechanism、ownership、error、diagnostic、audit、metric、cleanup、target、feature、ABI、migration、test、documentation を一行ずつ確認します。すべてが必要とは限りませんが、「該当なし」の理由を言えるようにします。この checklist は大きな runtime を横断するための完成条件です。

### 16.42 walkthrough 136: 小さな変更で checklist を使う

<!-- walkthrough -->
新しい diagnostic code 一つでも、既存 code との互換、metadata、CLI/ABI surface、audit duplication、golden test を確認します。小変更だから checklist を省くのではなく、該当項目が少ないことを速く証明します。変更量と影響量は同じではありません。

## 17　設計上の選択を批判的に読む

### 17.1 global registry か explicit context か

process-wide registry は取得が容易で、builtin 初期化と CLI 観測を一箇所にまとめられます。一方で、複数の embedding context、test isolation、異なる tenant/policy、dynamic reload を同一 process で扱いにくくなります。explicit context registry なら隔離と依存注入が明確になりますが、API の引数伝播と所有 lifetime が増えます。

現実的な移行案は、`Registry` instance を本体とし、`global()` を default convenience とする形です。embedding context は instance を所有または共有し、root facade は global を使えます。ただし registry handle の ABI/lifetime、builtin 初期化の重複、plugin registration の可視範囲を定める必要があります。

### 17.2 walkthrough 137: registry instance 化の影響

<!-- walkthrough -->
`global()`、free function facade、runtime bridge、plugin manager、CLI、test reset の call site を列挙します。context parameter をどこまで渡すか、Arc cycle が生じないか、audit collector を instance に含めるかを設計します。移行中に global と instance の二重登録を防ぐ guard が必要です。

### 17.3 descriptor と handle の分離は維持すべきか

この 2 つの型は記述と権限を分け、検証 bypass を型で見つけやすくします。短い API では冗長に見えますが、plugin/target/Stage/effect が増えるほど価値が上がります。改善点は handle が検証 snapshot や provider generation をどこまで持つかであり、descriptor へ mechanism pointer を詰める方向ではありません。

### 17.4 walkthrough 138: stale handle policy

<!-- walkthrough -->
registry reload 後も古い handle を使えるかを決めます。snapshot semantics なら取得時の policy を最後まで守り、resource lifetime を保持します。revocation semantics なら generation/token を invocation ごとに確認します。両者を曖昧に混ぜると、ときどき拒否されたり権限が残留したりします。

### 17.5 Exact Stage は必要か

AtLeast だけなら通常の安定性要求は簡単ですが、特定 Stage の behavior/diagnostic を検証する migration tooling が表現できません。Exact はその用途を支える一方、promotion が互換性の破壊になります。manifest 利用者には通常 AtLeast を推奨し、Exact は test/migration の明示的な用途に限定する説明が有効です。

### 17.6 walkthrough 139: Exact 利用状況を測る

<!-- walkthrough -->
manifest inventory と audit record から Exact requirement の capability/用途を集計します。raw manifest path/tenant を metric label にせず、Stage/領域別件数にします。promotion 前に利用者へ migration を案内できる証拠を作ります。

### 17.7 audit collector の drain API

`take_*_events` は test では便利ですが、複数 consumer による production observation には弱いです。1 つの consumer が drain すると、他の consumer が見られなくなります。broadcast/subscription、bounded ring buffer、sink interface などの選択肢があります。無制限 memory collector は DoS のリスクを伴い、bounded collector は drop policy と loss metric を必要とします。

### 17.8 walkthrough 140: bounded audit buffer

<!-- walkthrough -->
capacity 到達時に oldest/newest のどちらを落とすか、また security rejection を優先するかを決めます。drop count を metric にし、event 自体を生成する再帰を避けます。slow consumer が本体 operation を block するかどうかも、threat model に基づいて選びます。

### 17.9 large `plugin.rs` の分割

1 ファイルに manifest 型、artifact、signature、sandbox、loader、error、audit があると lifecycle を一続きに検索できる利点はありますが、変更衝突が起きやすく、責務境界も見えにくくなります。型だけ機械的に分けるのではなく、verification、artifact resolution、registration transaction、diagnostics の ownership 単位で module 化します。

分割時の危険は、private invariant を public helper にして bypass path を増やすことです。`PluginLoader` の一つの orchestration を保ち、下位 service は検証済み型を要求します。module 数を増やすことが設計改善ではなく、呼出し可能な状態遷移を狭めることが改善です。

### 17.10 walkthrough 141: plugin module 分割案を検証する

<!-- walkthrough -->
既存の public item と call graph を分類し、各 module の入力/出力型と visibility を書き出します。artifact opener が `VerifiedArtifact` だけを受け取るようにするなど、bypass を型で防ぎます。移動だけの commit と behavior change を分け、既存 tests を先に固定します。

### 17.11 strings か newtype か

capability ID、plugin ID、target triple、semantic version、diagnostic code は文字列として外部化されます。しかし内部まで全て `String` だと、取り違えや未正規化、空文字列、case 差の問題が増えます。newtype なら constructor で検証でき、serde/display の処理も一箇所に集中できます。一方で、大量の clone/変換と public API migration がコストになります。

### 17.12 walkthrough 142: newtype 導入候補

<!-- walkthrough -->
同じ関数に複数の `&str` が並び、順番を入れ替えても compile が通る箇所を探します。ID の正規化/validation が複数の call site に重複しているものを優先します。外部 ABI は文字列のままでも、decoder の直後で newtype に変換します。

### 17.13 environment configuration の限界

env は CLI/CI で便利ですが、process-global で型がなく provenance も弱いうえ、embedding host が予期せず継承します。explicit config object を優先し、env は facade で一度だけ読んで resolved source を保持します。library core の深い関数が随時 env を読む設計は再現性を下げます。

### 17.14 walkthrough 143: env read inventory

<!-- walkthrough -->
runtime 内の `std::env`/`var`/`var_os` call を検索し、初期化時の snapshot と随時 read に分類します。随時 read は explicit input へ置換できるか検討します。test support の一時 env 操作は production path と分けます。

### 17.15 typed error と diagnostic の境界

typed error はプログラムの制御と source chain、diagnostic は利用者への説明と source location/suggestion を担います。低位 module が早過ぎる段階で最終文言を作ると context が足りず、高位が文字列だけ受け取ります。低位は kind/code/data を返し、boundary adapter が context を加えて diagnostic にするのが基本です。

### 17.16 walkthrough 144: error flattening hotspot

<!-- walkthrough -->
`map_err(|e| ... e.to_string())`、`anyhow!`、format だけの conversion を検索し、元の kind/source が必要な path を特定します。すべてを排除するのではなく、最終 CLI 表示では許容、plugin/ABI bridge の前では構造保持、という境界を定めます。

### 17.17 fail-open と fail-closed

監査 sink failure、cache corruption、unknown config、signature unavailable、optional metric backend では方針が異なります。security authorization と artifact integrity は通常 fail-closed、観測補助は fallback/継続の余地があります。availability と safety のトレードオフは module ごとではなく threat model から決めます。

### 17.18 walkthrough 145: failure policy matrix

<!-- walkthrough -->
行に signature、sandbox constraint、capability lookup、audit file、metric sink、install cache、optional platform info を置き、failure 時の continue/reject/fallback、diagnostic、audit、metric を記します。実装 branch が matrix と一致するか review します。

### 17.19 atomicity の三種類

file atomicity は partial bytes を防ぎます。transaction atomicity は registry/cache/module の複数状態を一括 commit/rollback します。semantic atomicity は利用者から新旧どちらか一貫した policy が見えることを意味します。atomic rename 一つで plugin install 全体が atomic になったとは言えません。

### 17.20 walkthrough 146: commit point を命名する

<!-- walkthrough -->
plugin registration と migration に、prepare、validate、commit、rollback の状態を明示します。commit 前は外部 reader に見えず、commit 後の failure は補償 action を要求します。audit event も prepared と committed を区別します。

### 17.21 platform abstraction の厚さ

薄過ぎる facade は OS code/semantics を高位へ漏らし、厚過ぎる facade は OS 固有能力を最小公倍数へ削ります。portable kind と raw code、共通 lifecycle と target-specific extension の二層が妥当です。unsupported を型/Result で明示し、同名 API が target ごとに全く違う保証を持たないようにします。

### 17.22 walkthrough 147: platform 差の配置

<!-- walkthrough -->
新しい OS feature が来たら、全 target 共通 semantics、optional extension、OS raw primitive のどこへ置くか決めます。共通 facade の boolean option に無理に押し込まず、capability/target profile で availability を表します。

### 17.23 unsafe の集約

raw ABI、libc/Win32、dynamic FFI は unsafe を避けられません。unsafe block を facade の奥へ集約し、checked value と owned wrapper を外へ返します。巨大 unsafe function 一つにするのではなく、各 block の局所 contract が短く証明できる単位にします。

### 17.24 walkthrough 148: unsafe surface metric

<!-- walkthrough -->
unsafe block/function の数だけで品質を測らず、外部から未検証値が到達する path、block 前の check、返す型、test/fuzz を inventory 化します。同じ pointer invariant が繰り返されるなら decoder/wrapper へ集約します。

### 17.25 完成した runtime 読解モデル

runtime を読むとき、まず外部表現と所有者を見つけます。次に authority を記述する descriptor と実権限 handle を分けます。Stage/effect/target/policy gate の順序を追い、mechanism の platform/FFI/async contract を読みます。最後に diagnostic/audit/metric と cleanup/rollback を確認します。このモデルは個々のファイル名が変わっても有効です。

## 付録A　本文で使った専門用語

### ABI（Application Binary Interface）

別々にコンパイルされた program/library が binary level で呼び合う契約です。関数名、calling convention、integer 幅、struct layout、alignment、ownership などを含みます。Rust の型が同じに見えても `repr(C)` や versioning がなければ C host との安定 ABI にはなりません。

### alignment

値を置く address が満たすべき倍数条件です。`f64` pointer が非 null でも alignment を満たさなければ、slice 化や load が未定義動作になり得ます。ABI decoder は dereference より前に検査します。

### opaque handle

内部 object の layout を外部へ見せず、pointer/token と version/kind/generation で参照する方式です。host は専用 API を通じて利用・解放します。型違い、古い世代、二重解放を検出しやすいです。

### ABA 問題

ある address の object A が解放され、同じ address に別の object B が置かれたとき、address 比較だけでは古い参照が有効に見える問題です。generation を handle に持たせて object 側と比較すると検出できます。

### capability

実行主体が特定の種類の操作を利用できるという権限・能力の記述です。本実装では descriptor、registry、typed handle、Stage/effect/target 検証を通じて扱います。関数が存在することや OS が対応することとは別です。

### descriptor

ID、provider、Stage、operations、effects、metadata 等で capability/bridge/plugin の要求または提供内容を記述する値です。検証済み実 resource handle とは分けます。

### effect

計算が外部状態へ起こす作用の分類です。read、write、process spawn 等を authority と照合し、同じ capability 内でも操作ごとに制限します。capability は利用可能性、effect は試みる作用という違いがあります。

### Stage

機能契約の安定段階であり Experimental、Alpha、Beta、Stable の順を持ちます。`Exact` は一致だけ、`AtLeast` は閾値以上を受け入れます。単なる package version ではありません。

### provenance

値や artifact がどこから来たかという由来です。resolved config の source、plugin install route、manifest path などが該当します。最終値だけでなく由来を保持すると、precedence と信頼判断を説明できます。

### precedence

複数候補が同時にあるときどれを採るかの優先規則です。config の CLI/env/manifest/default、plugin artifact の target/format 等に用います。配列順や filesystem 列挙順へ偶然依存させません。

### manifest

project、build、run、capability、plugin artifact 等を宣言する外部文書です。deserialize に成功しても意味検証に成功したわけではなく、schema/Stage/target/contract の validation が続きます。

### sandbox

実行可能な操作や資源を制限する隔離機構またはその policy です。runtime の `evaluate_sandbox` が policy 整合を確認しても、OS-level isolation が実際に有効である証明とは別です。

### digest と signature

digest は bytes の要約であり、同一性の検査に用います。signature は信頼主体が対象 bytes/digest を承認したことを公開鍵等で検証します。署名対象と実ロード artifact の binding が重要です。

### TOCTOU

Time Of Check To Time Of Use の略で、検査時と使用時の間に対象が差し替わる競合です。artifact path を検証後に再 open すると起こりえます。検証済み bytes/open handle を後段へ渡すことで、競合の余地を狭めます。

### structured concurrency

子 task の lifetime を親 scope に結び、終了・取消し・失敗伝播の所有者を明確にする考え方です。暗黙の detached task を避け、scope 終了時に子を join/cancel します。

### waker と lost wake

waker は待機 task が再度 poll 可能になったことを scheduler へ通知します。状態確認と park の隙間で通知を失うと task が永遠に再開しません。atomic state transition と deterministic race test が必要です。

### async-signal-safe

OS signal handler 内から安全に呼べる操作の制約です。一般の allocation、mutex、formatting、多くの I/O は安全ではありません。handler は flag/pipe 等への最小通知に留め、通常文脈で処理します。

### diagnostic

今回の失敗原因と修正方法を利用者/tooling に伝える構造化情報です。stable code、message、metadata、location、suggestion 等を持ちます。監査や metric と目的が異なります。

### audit

どの判断・操作がいつ、どの結果で起きたかを後から追跡する記録です。権限を与えるものではありません。秘密の最小化、correlation、sink failure、retention を設計します。

### metric と cardinality

metric は回数・時間・量を集約する観測値です。label の値の種類数を cardinality と呼び、任意の path/message を入れると無制限に増えます。有限分類を label にし、個別詳細は audit に置きます。

### fail-open / fail-closed

検証や補助機構が失敗したとき処理を継続するのが fail-open、拒否するのが fail-closed です。signature/capability authorization は通常 closed、optional metric sink は継続可能など、threat model で選びます。

### RAII guard

Rust の scope/drop を利用し、lock 解放、環境復元、temporary cleanup 等を正常・error・panic の全 path で実行する object です。test isolation と resource ownership に有効です。

### generation

handle/object の世代番号です。同じ pointer/ID が再利用されても古い handle を拒否します。registry reload や resource lifecycle の stale reference 検出にも使えます。

### snapshot semantics と revocation semantics

取得時の policy/資源を handle が保持し最後まで使えるのが snapshot semantics、後の policy 変更で既存 handle も無効化するのが revocation semantics です。どちらを採るかで invocation 時の generation check と利用者期待が変わります。

### atomicity

途中状態を外部へ見せない性質です。file の partial write 防止、複数 state の transaction、一貫した意味の公開は別レベルです。atomic rename だけでは registry と cache を含む install 全体は原子的になりません。

### idempotence

同じ操作を複数回行っても一回と同じ結果になる性質です。cleanup、retry、migration で重要ですが、double release のように明示 error とする方が misuse 検出に適する場合もあります。

### calling convention

引数を register/stack のどこへ置き、誰が stack を戻し、return をどう受けるかという呼出し規約です。型名が一致しても calling convention が違えば FFI call は壊れます。

### ownership transfer

resource を解放する責任が caller から callee 等へ移ることをいいます。成功時だけ移るか、失敗時も移るか、allocator/destructor は何かを契約化します。曖昧さは leak と二重解放を生みます。

### correlation ID

複数 subsystem/event を一つの request、process、plugin lifecycle として結ぶ識別子です。timestamp/PID だけでは並行処理や再利用を区別できません。秘密を含まないランダム/世代付き ID が用いられます。

### feature gate と target cfg

feature gate は build configuration で optional code/API を選び、target cfg は OS/architecture 等で実装を選びます。runtime の Stage/capability gate は実行時の利用許可であり、三者を混同しません。

## 付録B　読了後の演習

### 演習1　capability acquisition の図を再作成する

任意の capability を一つ選び、manifest requirement、descriptor、builtin/provider、Stage/effect/target verification、handle、mechanism、audit を実ファイルと symbol で結びます。本文の一般図を写すのではなく、実 ID と error variant を入れます。

### 演習2　拒否を一段ずつ注入する

同じ操作に unknown ID、Stage mismatch、effect missing、target mismatch を与え、diagnostic code、audit outcome、metric label、後段 call count を比較します。拒否理由が flatten されていたら改善案を作ります。

### 演習3　plugin transaction をレビューする

loader の route から registration までの side effect を列挙し、各 failure point で残る state を表にします。commit point と rollback を提案し、verified artifact と open artifact の binding を説明します。

### 演習4　embedding host を書く

C 等で create、invalid version、load、run、last error copy、dispose、double dispose rejection を試す最小 host を作ります。Rust unit test と異なる ABI/header/link の問題を記録します。

### 演習5　platform evidence matrix を埋める

current host と一つの別 target について compile/link/run を分け、process spawn/wait/kill と error mapping の証拠を記します。実行できない項目は unverified とし、推測で pass にしません。

### 演習6　global state を洗い出す

registry、audit/diagnostic collector、environment、FFI executor、plugin manager の初期化・reset・lock・lifetime を一覧化します。複数 embedding context で干渉するものを特定し、instance 化の優先順位を提案します。

### 演習7　error conversion chain を改善する

一つの `to_string` flattening path を選び、低位 kind/source から high-level diagnostic/ABI status まで情報を保つ型変換を設計します。public compatibility と test 更新を含めます。

### 演習8　migration の二重故障を試す

verification failure と rollback failure を同時に注入し、最初の原因、復旧失敗、backup location を失わない error を設計します。operator が次に行う手順まで diagnostic に含めます。

## 付録C　読解セッションの進め方

### C.1 30分で入口を作る

最初の30分では巨大ファイルを読み切ろうとしません。報告された public API または diagnostic code を `rg` で探し、その owner module、入力型、戻り error、直前の gate、直後の mechanism を五行で記録します。次に source map の八 anchor のどこかを選びます。ここまでで仮説を一つに固定せず、「入力不正」「policy 拒否」「state 競合」「mechanism failure」の候補を残します。

観測可能な事実も同時に集めます。CLI JSON、diagnostic metadata、audit event、target/feature、manifest schema、resolved policy source、handle generation などです。message だけをコピーしません。再現 command と commit を書き、環境変数や current directory が結果へ影響する場合はその由来を記録します。

### C.2 90分で一経路を閉じる

次の一時間では happy path と最初の失敗 path を入口から cleanup まで追います。関数を呼出し順に並べ、各境界で型がどう変わるかを書きます。`&str` が `CapabilityId` になる、descriptor が verified handle になる、raw error が `GuardDiagnostic` になる、といった変換です。型が変わらず文字列/汎用 map のまま進む場所は invariant が弱い候補になります。

最後に対応 test を読み、本文で想定した境界が assertion されているかを見ます。なければ test 案を作りますが、診断依頼だけなら実装を勝手に変更しません。再現できない場合も、どこまで実行し、何が sandbox/link/target に阻まれたかを証拠として残します。

### C.3 walkthrough 149: 一ページ読解記録

<!-- walkthrough -->
一枚に「症状」「入口 symbol」「入力表現」「gate」「owner/handle」「mechanism」「error conversion」「observation」「cleanup」「現行 test」「未確認」を書きます。plugin digest failure なら locator→manifest→artifact→digest→rejection audit までが一枚になります。記録が複数ページへ散る場合は、問題を小さい経路へ分割します。

### C.4 一日で変更案を作る

変更案には修正行だけでなく、壊れた invariant、なぜ既存 test が検出しなかったか、新しい証拠、互換性と rollout を含めます。global state や ABI に触るなら影響範囲を広く取り、純粋 Stage parser の修正なら局所化できます。変更前に baseline test/metrics を取り、既存 failure と新規 regression を混ぜません。

reviewer が追えるよう、source atlas の owner と隣接先に沿って diff を分けます。たとえば plugin policy resolver、manager adapter、diagnostic、test を別の論理 commit/節として説明します。巨大 `plugin.rs` の行番号だけを示すより、lifecycle のどこを変えたかを示します。

### C.5 walkthrough 150: change hypothesis

<!-- walkthrough -->
「env の無効値が silent fallback して permissive default になる」を例にします。invariant は「明示入力の parse failure は下位 policy へ黙って落ちない」ということです。修正は resolver の typed error と source metadata、diagnostic、table test、CLI/embedding conversion です。影響は既存 typo 利用者が起動 failure になることなので migration message が必要、と書きます。

### C.6 コード引用の読み方

短い match や struct 定義を引用したら、各 arm/field の意味だけで終えません。どの caller が値を作り、どの branch が拒否され、どの invariant を型が表せず、どの test が保証するかを書きます。引用が長いほど理解が深いわけではありません。数行の checked conversion を起点に前後十数ファイルを説明できる方が完全解説に近いです。

### C.7 walkthrough 151: 引用を三方向へ展開する

<!-- walkthrough -->
`StageRequirement::satisfies` の数行から、上流の manifest parser、横の rank/Display、下流の bridge probe/diagnostic/test へ三方向に辿ります。同じ方法で `save_plugin_install_cache_atomic` なら入力 cache validation、filesystem primitive、reader/bootstrap、fault test へ広げます。

### C.8 不在を読む

ソース読解では「あるもの」だけでなく「ない保証」を探します。sandbox evaluation 後の OS enforcement がない、mock FFI test はあるが native smoke がない、Windows module は compile されるが実機 test がない、audit event はあるが bounded retention がない、といった不在です。不在は即 bug ではありません。scope 外、未実装、caller 責任、意図的 trade-off のどれかを evidence と文書から判断します。

### C.9 walkthrough 152: negative capability statement

<!-- walkthrough -->
各章の終わりに「この層は何を保証しないか」を一文で書きます。registry は OS 操作成功を保証しません。digest は signer identity を保証しません。atomic rename は lost update を防ぎません。panic sanitizer は UB を捕捉しません。否定文が書けない場合、層の境界をまだ理解していません。

## 付録D　重要 invariant 一覧

### D.1 ABI invariant

null/length/alignment を検査するまで raw pointer から参照を作りません。長さの符号と積 overflow を確認します。外部 enum/layout は versioned か stable discriminant を持ちます。panic/unwind を C boundary へ出しません。owned allocation には対応 free を一つ定めます。handle は magic/version/kind/generation を検査し、release は一回だけ所有権を消費します。

### D.2 embedding invariant

context は create 成功後だけ host へ公開されます。load は checked UTF-8 を owned state にします。run は loaded state と target/bridge gate を要求します。last error の lifetime は明記され、別 context と混線しません。dispose は新規 work を止め、子 task/callback を閉じてから所有 object を解放します。

### D.3 capability invariant

ID は一意で、duplicate は上書きしません。descriptor は provider/Stage/operations/effects/target を正直に記述します。handle は検証成功後だけ発行します。unsupported target は capability 不在または明示 error であり、成功 stub にしません。成功・拒否の双方を観測できます。

### D.4 registry invariant

map と ordered key の内容は一致します。builtin 初期化は決定的かつ一回です。plugin/environment 追加は validation 後に commit します。read 中に無断 mutation しません。test reset は排他されます。effect/audit sink failure policy は明示され、fallback が元 outcome を偽りません。

### D.5 plugin invariant

manifest parse と semantic validation を分けます。artifact selection は target/profile に対して一意です。検証対象の bytes/digest と実ロード artifact を結び付けます。signature/sandbox/capability class による拒否判定前に module を実行しません。registration commit 前の失敗は部分 state を残しません。manager state transition と unload/invoke lifetime を直列化または所有型で守ります。

### D.6 config/migration invariant

precedence は値と provenance を同時に決めます。invalid explicit/env input を黙って下位へ落としません。unknown extension は無関係な override で消しません。diff→plan は breaking/lossy 情報を保存します。backup 成功前に apply しません。verification failure は rollback へ進み、rollback failure でも元原因と backup を失いません。

### D.7 platform/system invariant

OS failure は portable kind と raw code を保持します。raw code は失敗直後に capture します。process handle は wait/kill/close state を所有し、二重 close を防ぎます。signal handler は signal-safe な最小操作だけを行います。environment mutation は process-global であることを同期・監査へ反映します。cross-target の未検証を成功と呼びません。

### D.8 FFI invariant

signature は bind/call 前に解析されます。symbol lookup 成功を signature safety と同一視しません。library handle は bound function より短命になりません。wrapper は arity/type/ownership を確認し、transfer の成功/失敗規則を定めます。argument rejection 時は executor を呼びません。return tag も検査し、audit に pointer/secret bytes を残しません。

### D.9 observation invariant

diagnostic は修正可能な code/context、audit は判断の履歴、metric は有限分類の集約を担います。三者を自由形式ログへ潰しません。security-sensitive field は最小化します。collector の bounded/drain semantics を明示します。観測に失敗しても authorization を迂回させません。

### D.10 concurrency invariant

task の owner scope が明確です。wake を失わず、重複 enqueue を制御します。cancel と Ready の優先を決めます。shutdown 後に新規 work を受けません。dispose/unload と callback/invoke が resource lifetime を越えません。test は sleep ではなく状態境界を制御します。

### D.11 walkthrough 153: invariant から test を作る

<!-- walkthrough -->
各 invariant を「前提」「操作」「観測」に変換します。たとえば「artifact selection は一意」なら、同順位二候補を前提に loader を実行し、ambiguity error、module open zero、audit rejection を観測します。文章の保証を assertion へ落とせない場合、用語が曖昧か観測 seam が不足しています。

### D.12 walkthrough 154: invariant から review comment を作る

<!-- walkthrough -->
cache save が直接 file truncate/write へ変更された diff に対し、「atomic helper を使うべき」だけでなく、「write failure 時も旧 cache が完全という D.6 の invariant を破り、bootstrap authority が壊れた JSON から作られうる」と具体化します。impact と failure path を示す review は実装者が判断しやすいです。

### D.13 invariant の更新

実装変更で invariant 自体を変えることはありえます。たとえば stale plugin handle を snapshot から revocation semantics へ変える場合です。そのときはコードだけでなく public contract、diagnostic、audit、migration、race test、本付録を更新します。既存 invariant に合わないからといって実装が必ず誤りなのではなく、契約変更として扱われているかが問いです。

### D.14 walkthrough 155: contract change record

<!-- walkthrough -->
旧 invariant、新 invariant、変更理由、影響する caller、移行、feature/Stage rollout、test/evidence を一枚にまとめます。handle invocation ごとの generation check が増える性能影響も測ります。security 改善という理由だけで互換性と availability の説明を省きません。

## 結語　runtime を読めるということ

Reml runtime を読めるとは、公開関数の名前を知ることではありません。raw pointer や manifest text がどの checked type になり、どの authority と policy を通り、どの owned handle が mechanism を動かし、失敗と判断がどう観測され、最後に何が解放・rollback されるかを説明できることです。

本巻は 108 target を、ABI/embedding、capability/Stage、診断・監査・metric、execution、plugin、config/migration、platform/system、FFI/native/CLI の八つの読解 anchor へまとめました。個々の file は独立した小物ではなく、この信頼境界の異なる断面です。読者はソースアトラスと横断ケースを行き来することで、大きな facade からでも失敗地点と ownership を見失わずに進めます。

この読み方は、未知の機能が追加された後にも使えます。新しい file 名や capability ID を暗記する必要はありません。外部表現を受ける入口、検証済み表現への変換、authority を決める registry/policy、resource を所有する handle、実処理を行う mechanism、判断を残す観測、終了時の cleanup を探せばよいのです。七つのいずれかが見つからないなら、本当に不要なのか、別 subsystem が所有するのか、実装が未完成なのかを問えます。

また、完全解説は現行コードを正当化するための文書ではありません。global singleton の隔離、plugin transaction の commit、bounded audit、cross-target evidence、FFI の実 library smoke など、現状から読み取れる設計上の緊張と未確認範囲を示しました。読者がコードに敬意を払いながらも批判的に読めること、保証と便宜を区別できることが目標です。

最後に、runtime の安全性は一つの `unsafe` block や一つの sandbox flag で成立しないことを強調したいと思います。検査順、型の区別、最小権限、所有権、決定的な state transition、失敗時の原子性、証拠の残し方が連鎖して初めて信頼境界になります。一つの層が強くても隣接層が文字列や raw pointer を無検査で迂回させれば連鎖は切れます。ソースコードレベルの理解とは、この連鎖を入口から解放まで具体的な symbol と試験で示せることなのです。

同時に、コードがまだ証明していないことも明確にしました。policy sandbox evaluation は OS isolation の証明ではなく、current host の test は全 platform の実機保証ではなく、FFI signature 型は外部 header の真実を自動検証せず、監査は権限を与えません。この否定の精度は、完全解説に不可欠です。実装の範囲と証拠の射程を正しく語れるとき、読者は runtime を変更し、試験し、障害を切り分ける準備ができます。
