# Reml コンパイラ・ソースコード完全解説 V11

> **2026-09-21 current差分:** LLVMはtyped execution graphを未対応としてpreflight拒否する。旧plan向けmetadata-only module例外や構成要素scoreは現行契約に残さない。

> **2026年12月の変更。** `match` の正規表現パターンは、コンパイル時に照合表へ変換するようになり、PCRE2 と vcpkg は要らなくなりました。PCRE2 に触れる説明は、当時のソースの解説として残しています。現在の規則は [正規表現パターン](../../../../spec/values/patterns.md#正規表現パターン)、変換は [compiler/pattern-table](../../../../compiler/pattern-table/README.md) を参照してください。

## MIRをLLVM IRへ変える――型、制御フロー、検証、リンク

V10では、コンパイル済み成果物をどのengineへ渡し、実行結果をどう正規化するかを読みました。本巻では、その一段手前へ戻ります。frontendが作った共有MIRを、LLVMが受理できるmoduleへ変えるbackendです。ここは「MIRの構文をLLVMの構文へ置換する場所」ではありません。targetごとのpointer幅とABIを決め、source languageの値を具体的なmemory表現へ落とし、式の入れ子をSSAのbasic blockへほどき、runtimeとの呼出規約を合わせ、最後に公開してよいIRかを判定する場所です。

題材には、概念上次の関数を使います。

```reml
fn classify(x: int) -> int {
  let y = if x > 0 { x + 1 } else { 0 }
  match y { 0 => 10, n => n * 2 }
}
```

この短い関数にも、整数表現、比較、分岐、二つの値の合流、pattern検査、binding、乗算、returnというbackendの主要問題が含まれます。さらに文字列、配列、FFI、inline LLVMを加えると、data layout、runtime handle、native authority、検証が顔を出します。本巻は同じmoduleが入口から公開まで姿を変える様子を追い、個々のhelperをその変換の中へ位置付けます。

<!-- anchor: llvm-backend-manifest-feature -->

## 1　backend crateの外形から責務をつかむ

### 1.1 `lib.rs`は便利な再export一覧ではない

`compiler/backend/llvm/src/lib.rs`は、backendを外部から使う人に見せる語彙を決めます。公開moduleにはcodegen、diagnostics、FFI、integration、intrinsics、runtime link、target、type mapping、unstable、verifyが並びます。一方、`debug_metadata`はcrate-privateです。この非対称性は有意です。利用側はdebug metadataを直接組み立てず、integrationがsnapshotへ付加した結果を観測します。反対に`TargetMachineBuilder`や`Verifier`は、個別の検査や埋込み用途でも使える公開部品です。

公開facadeを機能別に読むと、backendの五層が見えます。

1. `TargetMachineBuilder`と`TypeMappingContext`が物理表現の前提を作る。
2. `CodegenContext`がMIRをmodule、function、declaration、globalへ変える。
3. `FfiLowering`、intrinsic、unstable関連型が特殊な呼出境界を管理する。
4. integrationが共有MIR wire形式を受け、snapshotを作る。
5. `Verifier`とruntime link APIが、公開可否と次のartifact変換を担う。

ここで`BackendDiffSnapshot`が公開されている点に注目します。backendの唯一の価値が`.ll`文字列なら、snapshotは不要です。Remlでは、関数ごとのIRだけでなく、lowered call、branch plan、basic block、debug expr対応、diagnostic、audit、metadataを一つの観測単位にします。この構造はtest fixtureであると同時に、生成過程を説明可能にする境界です。

### 1.2 manifestからcompile-time境界を読む

`Cargo.toml`はRust package metadata以上の情報を持ちます。libraryと`reml_backend` binaryが同じcrateにあり、共有contract crateへ依存し、`native-unstable`のようなfeatureでnative embeddingの許可条件をcompile時にも分けます。featureはruntime optionとは違います。MIRに正しいannotationがあっても、compiler自体が機能を含めずbuildされていれば通りません。この二重鍵は、信頼境界の大きいinline LLVMやinline assemblyを、入力だけで有効化させないためにあります。

<!-- walkthrough -->
### 1.3 walkthrough 1: library利用とCLI利用を分ける

入力がMIR JSON pathであるCLIは、引数を`CliArgs`へ解析し、targetを決め、`generate_snapshot_from_mir_json`を呼びます。入力が既に`Vec<MirFunction>`である埋込み利用は、public facadeの`generate_snapshot`へ直接進めます。両者は同じcodegen/verificationへ収束しますが、前者だけがwire preflightとprocess exit codeを所有します。したがってlibraryの`Err`をそのままCLI exit 1と考えてはいけません。入力契約違反はexit 2、生成後の非publishableはexit 1、公開可能ならexit 0という分類がCLIで付きます。

### 1.4 `CliArgs`をartifact公開契約として読む

`CliArgs`のfieldは少ないです。`mir_path`、出力先、module名、target、optimization level、`emit_on_error`です。少ないから単純なのではありません。ここに存在しないものは、CLIから自由に変更できません。たとえばdata layoutを任意文字列で注入するoptionはなく、tripleから`TargetSpec`を介して決まります。backend ABIも通常のCLI optionではありません。これは、互いに矛盾するtriple、layout、ABIを利用者が偶然作ってしまう余地を狭めます。

`--emit-llvm -`はstdout、path指定はfile、指定なしもstdoutです。生成後の`render_module_ir`はmodule ID、triple、data layout、declaration、global、functionを決まった順で連結します。snapshotが非publishableでも、`--emit-on-error`が明示されたときだけ、先頭へ`reml.backend.publishable = false`とlowering diagnosticをcommentとして残した調査用IRを書けます。commentがあるから安全なのではありません。exit statusはなお1であり、通常経路から隔離されていることが安全性の中心です。

```mermaid
flowchart TD
  A["parse CLI"] --> B{"wire input valid?"}
  B -->|no| E2["exit 2 / no IR"]
  B -->|yes| C["codegen + verify"]
  C --> D{"snapshot.passed?"}
  D -->|yes| E0["write IR / exit 0"]
  D -->|no, default| E1["no IR / exit 1"]
  D -->|no, emit-on-error| DBG["marked debug IR / exit 1"]
```

<!-- walkthrough -->
### 1.5 walkthrough 2: unknown optionは生成処理へ入れない

たとえば`--opt-level fast`を渡すと、parserは`0`、`1`、`2`、`3`、`s`のいずれにも一致しないため`Err("未知の最適化レベル")`を返します。target machineもMIR fileもまだ触りません。これは小さなfail-fastです。誤記をO2などへ黙って丸めると、生成物の再現条件が利用者の要求と食い違います。CLI grammarもartifact contractの一部なのです。

<!-- walkthrough -->
### 1.6 walkthrough 3: `native` targetをhost tripleへ解決する

`--target native`はLLVMへ文字列`native`を渡しません。`detect_default_triple`が`env::consts::OS`と`ARCH`を見て、Apple arm64、Apple x86_64、Windows MSVC、Linux GNUの内部enumへ落とします。以後は`Triple`がcanonical spelling、platform label、architectureを提供します。この時点の「native」は利便指定であり、snapshotへ記録されるのは具体的tripleです。再現ログに曖昧な`native`を残さない点が重要です。

<!-- anchor: llvm-backend-entry-integration -->

## 2　共有MIRをfail-closedで受け取る

### 2.1 integrationはdeserializeの薄いwrapperではない

`integration.rs`は約七千行あり、共有MIRの型をbackend内部の`MirExpr`、`MirPattern`、`MirFunction`へ変換します。単に`serde_json::from_reader`を一度呼ぶだけではありません。schema header、function envelope、pattern envelope、effect handler、extern/native construct、debug/plugin metadata、残存wire payloadを段階的に検査します。なぜ段階が多いのでしょうか。JSONが構文的に正しくても、backendが意味を誤解する形は多数あるからです。

たとえばparameterが古いbare string形式なら、Rustの寛容なenumで偶然読めるようにするより、`ParameterBareUnsupported`として明示的に拒否した方がよいです。spanやtypeが欠けたparameterを仮値で補うと、後段のdebug metadataとtype-directed loweringが異なるsourceを見てしまいます。入口の厳格さは利用者に不親切なのではなく、別version同士が「動いたように見える」ことを防ぐ互換性戦略です。

### 2.2 header検査とpayload検査を分ける

共有MIR envelopeにはschema versionがあります。最初にheaderだけを読み、backendが対応するversionか確認します。future versionを現行型でdeserializeしようとすると、新variantをunknownとして落とすか、defaultへ吸収する危険があります。header gateを先に置けば、backendは「理解できない契約」をpayload解釈前に拒否できます。

その後にpayloadの構造検査を行います。`validate_pilot_subset_variants`はfunctionとactive patternの式を走査し、literal、call、match、既知legacy kindを分類します。composite literalは別の検証へ委ね、scalar literalは共有型へdeserializeして形を確かめます。`validate_residual_wire_payloads`はidentifier、literal、module bindingなど、型変換後に情報欠落を起こしやすい残存payloadを調べます。この順序は「versionが合う」ことと「各値がbackendの受理部分集合に入る」ことを別の命題としています。

```mermaid
flowchart LR
  J["JSON bytes"] --> H["header/schema gate"]
  H --> E["envelope shape gate"]
  E --> V["variant/payload gate"]
  V --> D["shared contract deserialize"]
  D --> P["backend MirModuleSpec projection"]
  P --> G["generate_snapshot"]
```

<!-- walkthrough -->
### 2.3 walkthrough 4: future schemaをexit 2で止める

実行証跡X0003では、正常なfrontend MIRの`frontend-mir/0.2`を`0.3`へ変えました。backendは`backend.mir.schema_version.unsupported`を出し、exit 2で終了し、出力IRを作りませんでした。重要なのは、codegen後のVerifierが止めたのではない点です。未知schemaでは式やpatternの意味自体を信頼できないため、型layoutやLLVM命令へ触る前に止めます。`--emit-on-error`もこの段階を迂回できません。調査IRを作るための内部表現さえ、正しく構築できないからです。

<!-- walkthrough -->
### 2.4 walkthrough 5: missing versionも推測しない

version fieldがない入力を、現行versionとして扱う誘惑があります。しかしそのJSONが古い形式か、破損した現行形式か、手書きfixtureかは判別できません。CLI testはmissing schemaでexit 2、IR非公開を確認します。この方針により、versionless fileが偶然通った後、backend updateで意味を変えるという不安定さを避けます。

<!-- walkthrough -->
### 2.5 walkthrough 6: unsupported pilot variantをunknown式へ落とさない

式kindが共有schema上の新variantでも、現backendのpilot subset外なら`MirPilotSubsetError::UnsupportedVariant`になります。これを内部`MirExprKind::Unknown`へ変えてzeroを生成するだけでは不十分です。unknown recoveryは既知schemaの局所的なlowering失敗を複数診断するために使えますが、wire contractの未知variantは意味の読み違いなので入口errorにします。両者を分けることで、互換性errorはexit 2、実装漏れを含むlowering errorはexit 1となります。

### 2.6 `MirModuleSpec`はmodule全体の受渡票である

`MirModuleSpec`が持つのはfunctionだけではありません。module name、function、active pattern、extern binding、handler、module binding、plugin bootstrap、debug info、run config由来targetなど、codegenの判断に必要な周辺情報を集約します。wire型をそのまま各helperへ渡さず、一度backendが扱う形へ投影することで、後段はJSONのoptional fieldや複数表現を繰り返し解釈せずに済みます。

ここで「projection」は型推論のやり直しではありません。frontendが確定したtype tokenやqualified call、pattern lowering planを保ち、backendで必要なenumとlookup mapへ変えます。もしbackendがsource semanticsを独自推論すれば、frontendとbackendが異なる言語を実装してしまいます。integrationの責務は契約の検証と機械的な対応付けであり、新しい意味の発明ではありません。

<!-- walkthrough -->
### 2.7 walkthrough 7: module bindingの重複をmap上書き前に拒否する

`validate_residual_wire_payloads`はmodule bindingのname、type、function、spanを確認し、`BTreeSet`で重複名を検出します。後段の`collect_module_bindings`は`HashMap::insert`を使うため、事前検査がなければ後のbindingが前のbindingを黙って上書きします。入力に二つの定義があったという事実が消え、callがどちらへ向かったか説明できなくなります。したがって集合による重複検査は、map構築の単なる前処理ではなく、決定性を守るgateです。

<!-- walkthrough -->
### 2.8 walkthrough 8: plugin metadataをpolicy判定せず透過する

`BACKEND_METADATA_PASSTHROUGH_KEYS`にはplugin id、bundle hash、signature status、capability class、policy stage、sandbox profile、bridge stageなどが並びます。backendはこれらを許可・拒否するruntime policy engineではありません。値をsnapshot/auditに保ち、後続が判断できるようにします。ここでbackendが独自にsandbox許可を決めると、execution runtimeのcurrent policyと判定が二重化します。逆にこれらを捨てれば監査可能性を失います。透過は「何もしない」のではなく、責務境界を守った情報保存です。

### 2.9 success traceをbyte数ではなく境界で読む

X0002ではfrontendが17,963 byteのMIRを作り、backendが8,498 byteのLLVM IRを出力しました。byte数の減少は最適化率を意味しません。JSONにはfield名、span、構造化metadataがあり、LLVM IRは別表現だからです。価値のある事実は、frontend出力とbackend入力が同じ共有schemaに合意し、header/payload検査を通り、生成・検証後にexit 0で公開されたことです。このtraceはhost実行やruntime linkまでは証明しません。

<!-- anchor: llvm-target-type-layout -->

### 現行補足――RDEPETH追補: Conductorとnative pluginをLLVMで偽装しない {#rdepeth-v11-extension-fail-close}

backendはConductorの構成要素数から成功scoreを作る互換loweringを廃止し、`reml.conductor-plan/1`を実行できないAOT routeをpreflightで拒否します。native pluginでも、固定entrypointのtest doubleを実library実行として表示しません。WASM interpreterの成功はLLVM loweringや同一process native ABIの安全性を証明しないため、各routeのunsupportedを公開結果に残します。

## 3　target tripleから物理表現を決める

### 3.1 tripleはCPU名ではない

target tripleは一般にarchitecture、vendor、OS、environmentを組み合わせます。Remlの`Triple` enumはLinux GNU、Apple Darwin x86_64/arm64、Windows GNU/MSVC、Wasm unknown、WASI P2など、backendが支援する組合せを閉じた集合にします。文字列を各所で比較する代わりに、`is_wasm`、`canonical_arch`、`platform_label`の判断を一箇所へ集められます。

CPU architectureが同じx86_64でも、Linux GNU、Apple Darwin、Windows MSVCではsymbol、object format、calling convention、link command、data layoutの細部が異なります。したがって「x86_64だから同じIR」という理解は不正確です。LLVM instructionの多くは共通でも、module headerと外部境界が違います。

### 3.2 `TargetSpec`は整合する既定値の束である

`TargetMachineBuilder::for_triple`は`TargetSpec::for_triple`からCPU、default feature、data layout、ABIを同時に得ます。builderの各`with_*`は上書きを許しますが、通常経路ではtripleとlayoutが対応した初期状態になります。`from_run_config`はrequested targetからtripleを解決し、追加featureをmergeします。ここでfeature listの順序と重複をcanonicalに扱うことは、生成物と監査記録の再現性に関わります。

relocation modelはcodeをどこへ配置できるか、code modelはaddress範囲についてどの仮定を置くか、optimization levelは変換強度を表します。これらはsource semanticsを変えてはなりませんが、生成IRや後続code generationへ影響します。snapshotがtarget descriptionを記録するのは、同じMIRから異なる出力が出たときに原因を追えるようにするためです。

<!-- walkthrough -->
### 3.3 walkthrough 9: Wasm targetを32 bit layoutへ固定する

`Triple::Wasm32UnknownUnknown`からbuilderを作ると、canonical tripleは`wasm32-unknown-unknown`となり、data layoutはpointer componentが32 bitを表す形式になります。`Wasm32WasiP2`もLLVM側で認識するenvironment tripleを保ちます。CLI testは出力の`target triple`と`target datalayout`を直接確認します。hostが64 bitでも、`usize`相当やpointerをhost sizeで計算してはなりません。layoutはcompiler processではなく生成targetに従います。

### 3.4 `DataLayoutSpec`を文字列と計算APIの両方で読む

LLVM data layout文字列はendian、mangling、各address spaceのpointer size/alignment、integer alignment、native width、stack alignmentなどを符号化します。Remlはraw descriptionを保持しつつ、`pointer_size_bits(address_space)`と`pointer_abi_alignment_bits(address_space)`を提供します。address space固有の`p10:`があればそれを優先し、なければdefault `p:`を使い、それも省略されていればLLVMの既定へ戻ります。

このfallback順序が必要なのは、pointerが一種類とは限らないからです。GPUや特殊runtimeでaddress spaceごとの幅が違う可能性があり、Wasm layoutにも複数の小さいaddress space指定が現れます。現行Remlの多くの値はdefault pointerを使いますが、parserを「最初に見つかったp component」へ単純化すると別spaceの値を誤用します。

<!-- walkthrough -->
### 3.5 walkthrough 10: address space overrideを選ぶ

仮にlayoutが`p:64:64-p10:8:8`なら、address space 0のpointerは8 byte、space 10は1 byteです。`pointer_component(10)`は`p10`を選び、`pointer_component(0)`はdefault `p`を選びます。未知のspace 20に専用成分がなければdefaultへ戻ります。この挙動をtestが固定しているため、type mapping側は同じ文字列を再parseせずAPIを利用できます。

### 3.6 sizeとalignmentを分ける

sizeは値が占めるbyte数、alignmentは配置addressが満たす倍数制約です。`i64`は典型的にsize 8、alignment 8ですが、常に同じとは限りません。aggregateではfieldごとに次のalignment境界へoffsetを丸め、最後にaggregate全体も最大alignmentへ丸めます。この末尾paddingを忘れると、同型の配列で二番目の要素のalignmentがずれます。

```mermaid
flowchart LR
  T["Triple"] --> S["TargetSpec"]
  S --> D["DataLayoutSpec"]
  D --> P["pointer size/alignment"]
  D --> M["TypeMappingContext"]
  M --> L["TypeLayout size/align/description"]
  L --> C["load/store/call/aggregate lowering"]
```

<!-- walkthrough -->
### 3.7 walkthrough 11: row tupleの末尾paddingを計算する

`RowTuple([I64, Bool])`をnative System V layoutで考えます。開始offset 0へI64を置き、sizeは8、最大alignmentは8になります。Boolはalignment 1なのでoffset 8へ置き、暫定sizeは9になります。しかしtuple自体のalignmentは8なので、最終sizeを次の8の倍数である16へ丸めます。testは`(size, align) == (16, 8)`を要求します。9 byteとするとtuple配列の第二要素がoffset 9から始まり、I64 fieldのalignmentを破ります。

### 3.8 `RemlType`は意味型とABI表現の接点である

`RemlType`にはinteger、float、bool、char、pointer、string、array、slice、set、ref、unit、row tuple、ADTなどがあります。`TypeMappingContext::layout_of`は各型を`TypeLayout { size, align, description }`へ写します。descriptionはLLVM type spellingまたはbackend内部の分類を担い、size/alignmentはaggregate配置やABI判断に使います。

すべての高水準型をinline aggregateにするわけではありません。persistent Setはopaque runtime handleとしてpointer ABIを使います。`Ref`もpointerです。Sliceも現状はpointer layoutへ写ります。これは「集合の値が一つのaddressだけで意味的に完結する」という主張ではありません。runtimeが管理するobjectへのhandleをABI上pointerとして受け渡すという実装選択です。source semanticsと低水準表現を混同しないことが、backendを読む第一原則になります。

<!-- walkthrough -->

### 3.9 walkthrough 12: nativeとWasmでStringを比較する

native64ではStringの表現が`{ptr, i64}`、size 16、alignment 8となります。Wasm32では`{ptr, i32}`、size 8、alignment 4となります。文字列内容が変わるのではありません。pointerとlengthというtarget-sized fieldのsizeが半分になります。もしcodegenがlengthを常にi64で宣言し、runtime側がi32を期待すれば、field offsetとcall ABIがずれます。type mapping testはこの境界を具体値で固定します。

```mermaid
flowchart TB
  subgraph N["native64 String: 16 bytes"]
    NP["ptr: 8"] --> NL["len i64: 8"]
  end
  subgraph W["wasm32 String: 8 bytes"]
    WP["ptr: 4"] --> WL["len i32: 4"]
  end
```

<!-- walkthrough -->
### 3.10 walkthrough 13: fixed arrayのsizeを要素layoutから得る

`Array<I64, 6>`なら要素size 8、alignment 8なので、合計sizeは48、alignmentは8、descriptionは`[6 x i64]`になります。ここでは単純な掛け算でよいのですが、要素がpaddingを含むtupleなら、既に丸めた要素sizeを使う必要があります。source上のfield数やJSON byte数から配列strideを推測してはいけません。

<!-- walkthrough -->
### 3.11 walkthrough 14: ADTのtagと最大payloadを配置する

ADTはtag bit数をbyteへ切り上げ、各variant layoutの最大sizeと最大alignmentを求めます。payloadの開始offsetをpayload alignmentへ丸め、最後にADT全体を最大alignmentへ丸めます。小さいvariantも最大variant分のstorageを共有します。これは典型的なtagged union表現です。ただしconstructorのtag割当やruntime representationのすべてが`layout_of`だけで決まるわけではありません。`codegen.rs`のconstructor registryとpattern checkも同じtag conventionを共有しなければなりません。

### 3.12 `Unit`のdescriptionに惑わされない

現行の`layout_of(Unit)`はsize 0、alignment 1で、descriptionに`ptr`を置く箇所があります。一方、Verifierは関数layoutのsizeが0のとき、descriptionが`void`でなければ不正と見なします。このような局所表現は、contextによって「値としてのUnit」「関数returnとしてのvoid」「runtime placeholder」が分かれることを示します。読者が一つのdescriptionだけを言語仕様だと見なすと混乱します。変更時にはtype mapping、function return mapping、Verifierの条件を一緒に確認する必要があります。

## 4　module生成状態を所有関係から読む

### 4.1 `CodegenContext`は変換中の台帳である

`CodegenContext`はtarget machine、type mapping、生成関数、declaration、global、lowering diagnostic、module bindingやconstructor情報などをまとめます。関数を一つずつ文字列へ変換して連結するだけでは、同じruntime symbolを重複宣言したり、global string名が衝突したり、function間でconstructor tagが変わったりします。module全体で共有すべき状態をcontextが所有します。

`emit_function`は`MirFunction`を受けて`GeneratedFunction`を返しつつ、必要なmodule stateを更新します。`GeneratedFunction`には名前、return layout、calling convention、attribute、lowered call、branch plan、basic block、LLVM block、IRがあります。最終IRだけでなく、そこへ至った構造を保持するのは、検証と差分説明のためです。

### 4.2 `ModuleIr`はVerifierへ渡す意味のある単位である

`ModuleIr`はmodule名、target、function、LLVM declaration/global/function、target context、lowering diagnostic、metadataを集約します。Verifierは文字列化済みIRだけを正規表現で眺めるのではなく、構造化されたtargetと生成記録を併用します。たとえばWasm external symbolの検査ではdeclaration文字列からsymbolを抽出する一方、target class registryとmodule内参照を合わせて判定します。

```mermaid
flowchart TD
  CC["CodegenContext"] --> TM["TargetMachine"]
  CC --> TY["TypeMappingContext"]
  CC --> MD["module declarations/globals"]
  CC --> GF["GeneratedFunction[]"]
  CC --> LD["LoweringDiagnostic[]"]
  GF --> MI["ModuleIr"]
  MD --> MI
  TM --> MI
  LD --> MI
  MI --> VER["Verifier"]
```

### 4.3 SSA builderは名前生成器だけではない

LLVMのSSA（Static Single Assignment）では、各register名は一度だけ定義されます。sourceの`let y = ...`をそのままmutable local slotとする必要はなく、各演算結果へ新しいtemporary名を付けられます。`LlvmBuilder`はtemporary、label、globalの一意名、型情報、declaration、instruction列を管理します。branchごとに生成状態を分け、mergeでphiを作るときも、どのpredecessorがどの値を持つかを保持します。

SSAは「変数を書き換えられないLLVM」というだけではありません。control-flow graph上でdefinitionがuseをdominateする、つまりどの実行経路でもuseより前に同じdefinitionへ到達するという性質を作りやすいです。分岐で別々に定義された値は、merge blockのphiがpredecessor edgeごとに選びます。phiを忘れて片方のtemporaryをmergeで使えば、もう一方の経路では未定義になります。

<!-- walkthrough -->
### 4.4 walkthrough 15: module declarationを一度だけ登録する

二つのReml関数が同じ`reml_string_concat`を呼ぶ場合、各function loweringは同じruntime declarationを要求します。builder/contextが集合またはmapでdeclarationをcanonicalに登録し、module出力では一度だけemitします。呼び出しごとに文字列を追加すると同一定義の重複になり、signatureが少し違えばさらに危険です。宣言時の型を一箇所で決めることは、重複を除去する以上にABI整合を守る意味があります。

<!-- walkthrough -->
### 4.5 walkthrough 16: global stringへ一意名を与える

文字列literalはfunction内registerだけでは内容byteを表しにくいです。module globalへbyte列を置き、functionではpointerとlengthを組み立てます。二つの同じliteralを共有するか別globalにするかは実装戦略ですが、どちらの場合もsymbol名が衝突して異なるbyte列を同名にしてはなりません。builderのcounterやcontent keyは、このmodule-wide uniquenessを担います。

### 4.6 `EmittedValue`はoperand文字列より豊かである

値loweringの内部結果にはLLVM type、operand、前置instruction、pointerかscalarか、source type hintなどが必要になります。単なる`String`を返すと、call argumentでloadが必要か、aggregate pointerをそのまま渡すか、boolへcoerceできるか判断できません。`EmittedValue`は「既に得られた値」と「それを得るための命令」をまとめ、contextに応じたcoercion helperへ渡します。

ここで遅延評価と誤解してはいけません。前置instructionは最終blockへ順序どおり挿入される命令列であり、source languageのlazy semanticsを自動的に与えるものではありません。短絡演算のように実行されない枝が必要なら、命令リストではなくbasic blockを分けます。

<!-- walkthrough -->
### 4.7 walkthrough 17: integer literalをtyped operandへする

literal `42`は通常`i64 42`相当のscalarとなります。builderは新しい命令を必要とせず、型とimmediate operandを持つ`EmittedValue`を返せます。これをBoolが必要なbranch conditionへ直接渡さず、`ensure_bool_value`が比較や診断を選びます。型が偶然同じbit幅でも、integerとbooleanの意味を黙って同一視しません。

<!-- walkthrough -->
### 4.8 walkthrough 18: float literalをLLVMの表記へ正規化する

sourceのdecimal floatは桁区切りのunderscoreを除いて`f64`へparseし、LLVMが受理するdouble constant表記へ変換します。MIR interpreterも通常literalとliteral patternで同じseparator除去契約を共有するため、raw spellingを保持してもengineごとの値はずれません。NaN、infinity、負のzero、丸めは通常の十進文字列再出力で情報を失う可能性があるため、その扱いは`format_llvm_double`の責務になります。parse不能なら適当な0.0へ置換して成功扱いせず、recovery valueとpublish-blocking diagnosticを組にするべきです。

<!-- walkthrough -->
### 4.9 walkthrough 19: string literalをpointerとlengthへ分ける

`emit_string_literal_value`はglobal byte列を確保し、そのaddressとbyte lengthからtargetのstring aggregateを作ります。UTF-8文字数ではなくABIが要求するbyte数です。native64ならlength fieldはi64、Wasm32ならi32になります。sourceの一文字が複数byteでも、slice範囲やruntime functionが共有する単位を変えてはいけません。

<!-- walkthrough -->

### 4.10 walkthrough 20: tuple literalをfield順に配置する

tuple `(1, true)`では各要素を再帰的にlowerし、aggregate typeを決め、`insertvalue`またはtemporary storageへのstoreでfieldを配置します。field indexはsource順とtype layout順で一致する必要があります。要素loweringに副作用がある場合、評価順序も守ります。完成したaggregate operandだけを見れば簡単ですが、その前置instructionの順序がsource semanticsを担っています。

<!-- walkthrough -->
### 4.11 walkthrough 21: record field名をlayout順へ並べ直す

record literalはsource上の記述順とcanonical layout順が異なる可能性があります。`collect_record_layouts`とsource layout情報を使い、field名からindexへ写します。単にJSON配列順でLLVM structへ入れると、field access側のindexとずれます。同じrecord型の全construct/accessが一つのlayout registryを共有することが不変条件です。

<!-- walkthrough -->
### 4.12 walkthrough 22: local bindingをscalarとaggregateで分ける

scalar localならSSA operandを環境mapへ直接束縛できます。一方、pattern分解やwritebackを必要とするaggregateはpointer storageが便利な場合があります。`bind_direct_scalar_pattern_operand`、recursive binding、`ensure_*_pointer`群が分かれているのは、すべてをallocaに置く方式と、すべてをvalueに置く方式の中間を取るためです。読者は`ptr`を見ただけでsourceのreference型と決めつけず、「ABI/storage上pointerになった値」かを確認します。

<!-- walkthrough -->
### 4.13 walkthrough 23: coercion失敗をnullで隠さない

`ensure_i64_value`や`ensure_string_value`は、既知の変換だけを行います。予期しないLLVM typeを受けたとき、後続IRを組み立てるためzero/nullのrecovery operandを返すことはあります。しかし同時にtype expected/actualを持つlowering diagnosticを残します。recoveryは一回のcompileで複数の問題を報告する仕組みであり、snapshotの`passed`をtrueにする免罪符ではありません。

<!-- anchor: llvm-codegen-values-control -->

## 5　式をcontrol-flow graphへほどく

### 5.1 basic blockとterminator

LLVM functionはbasic blockの集合です。basic blockは途中に分岐を含まない直線的な命令列で、最後に必ず`ret`、無条件`br`、条件`br`、`unreachable`などのterminatorを持ちます。sourceの式は木として入れ子になりますが、LLVMでは分岐の行き先をlabelで結んだgraphにします。`LlvmBlock`がinstructionと`LlvmTerminator`を分けて持つのは、block末尾の不変条件を型とrenderingで明示するためです。

Reml側の`BasicBlock`は差分説明向けの簡易表現、`LlvmBlock`は実際のLLVM風命令を持つ表現です。二つがあることを無駄な重複と考えません。前者は読解可能なbranch planやsnapshotに適し、後者は型付き命令と正しいIR出力に適します。ただし両者が同じCFGを指す必要があり、testはlabelやterminatorの対応を確認します。

### 5.2 `if`を三blockへ変換する

値を返す`if cond { a } else { b }`の基本形はentry、then、else、mergeです。entryはconditionをi1へlowerし、then/elseへ条件分岐します。各枝は値を作り、正常継続するならmergeへ飛びます。mergeのphiは`[a_value, then_label]`と`[b_value, else_label]`を持ち、実際に来たpredecessorに対応する値を選びます。

```llvm
entry:
  br i1 %cond, label %then, label %else
then:
  %a = add i64 %x, 1
  br label %merge
else:
  br label %merge
merge:
  %y = phi i64 [ %a, %then ], [ 0, %else ]
```

この引用は説明用に短縮しています。実装ではexpr idを含むlabel、source location、coercion、defer、propagateの有無でblockが増えます。しかしphiの原理は変わりません。phiの入力labelは値を計算したblockそのものではなく、mergeへ直接入るpredecessorでなければなりません。枝の内部に追加blockができたときはlabel更新が必要です。

<!-- walkthrough -->
### 5.3 walkthrough 24: `classify`の最初のifをlowerする

入力`x`はlocal bindingからi64 operandとして得ます。`x > 0`はsigned integer compareを発行し、i1 temporaryを作ります。entryはこのtemporaryでthen/elseへ分かれます。thenは`add i64 %x, 1`の結果、elseはimmediate 0を持ちます。mergeでi64 phiを作り、そのoperandを`y`へ束縛します。どちらの枝も一度だけ評価され、選ばれなかった枝の命令は実行されません。

<!-- walkthrough -->
### 5.4 walkthrough 25: 片方がreturnするifではphi入力を作らない

`if cond { return 1 } else { 2 }`ではthen blockがfunctionを終えます。thenからmergeへのedgeがないため、phiへ`[1, then]`を入れてはいけません。elseだけが継続値2を提供します。実装のbranch kindとearly-exit判定は、正常値、propagate、panic、returnを区別し、`phi_sources`へ正常predecessorだけを追加します。入力数ゼロならmerge値自体が不要で、両枝が終端した可能性があります。

### 5.5 phiは「実行時に両方を評価して選ぶ」命令ではない

高水準の三項演算子を機械的に`select`へ変える場合とphiは違います。`select`は通常、両operandを計算済みとして一方を選びます。phiはcontrol-flow edgeによって値を選び、未選択branchの命令は実行されません。副作用、panic、外部callを含む枝ではこの違いが意味論を左右します。Remlのif loweringがblockを作るのは、単にLLVMの見た目を整えるためではありません。

<!-- walkthrough -->
### 5.6 walkthrough 26: branch値のLLVM型をmerge前に揃える

thenがi64、elseがi32のままでは一つのphiを作れません。`result_type`をMIR type tokenから決め、各branch値を`coerce_control_flow_value`で揃えます。安全な拡張・既定表現への変換なら命令を挿入し、対応不能ならtyped fallbackとblocking diagnosticを残します。phiを`ptr`へ雑に統一すればLLVM verifierを通せる場合があっても、言語上の型契約は失われるため採用しません。

### 5.7 短絡論理はbinary arithmeticと別経路である

`a && b`はaがfalseならbを評価しません。`a || b`はaがtrueならbを評価しません。これを通常の二項演算のように左右両方を先に`emit_value_expr`して`and`/`or`へ渡すと、bのcall、panic、mutationが不必要に実行されます。正しいloweringは左を評価するentry、右を必要時だけ評価するrhs、既知の短絡値とrhs値を合わせるmergeを作ります。

```mermaid
flowchart LR
  E["eval left"] --> C{"left for &&"}
  C -->|false| M["merge: false"]
  C -->|true| R["eval right"]
  R --> M
```

<!-- walkthrough -->
### 5.8 walkthrough 27: `ready && check()`でcallを遅らせる

`ready`をi1として読み、falseなら直接mergeへ飛びます。trueだけが`check()` blockへ入り、call resultを得てmergeへ進みます。phiは`[false, entry]`と`[%check_result, rhs]`を持ちます。call declarationがmoduleへ登録されることと、runtimeにcallが実行されることは別です。IRに宣言が存在しても、false経路ではcall instructionへ到達しません。

### 5.9 loopはback edgeを持つCFGである

`while cond { body }`はheader、body、exitを基本とし、body末尾からheaderへ戻るback edgeを持ちます。conditionをloop前に一度だけ計算してはいけません。毎iterationでheaderに入り直し、現在のbindingやmemoryからconditionを再評価します。loop-carried SSA valueがあればheader phiが初期値とback edge値を受けます。現行実装のlocal storage方式によってはalloca/load/storeを使う箇所もありますが、graph上の再評価点は同じです。

<!-- walkthrough -->
### 5.10 walkthrough 28: bodyがpanicする経路をback edgeへ繋がない

body内のifで一方がpanicし、もう一方だけ継続する場合、panic blockはruntime panic call後に`unreachable`またはfunction終端となります。継続blockだけがheaderへ戻ります。すべてのbody block末尾へ機械的に`br header`を追加すると、一つのblockに二つのterminatorを置くか、panic後にも実行が続くIRになります。terminatorを構造化型で持つ理由がここにあります。

### 5.11 block式はstatement列とtail値を分ける

Remlのblockはstatementを順に評価し、tail expressionがあればblock全体の値になります。`lower_block_statements_to_blocks`と`lower_stmt_to_blocks`は、let binding、式statement、deferなどを次labelへ繋ぎます。tailがif/match/propagateのようなcontrol-flowを作る場合、単一operandとして最後に付け足せないため専用経路へ委ねます。

statementがreturnやpanicで早期終了すれば、その後のstatementとtailへedgeを作りません。sourceに到達不能codeが残っていても、backendはCFGを壊す形で連結しません。到達不能診断の責務がfrontendにあるとしても、backendは有効な終端構造を守ります。

<!-- walkthrough -->
### 5.12 walkthrough 29: let binding後のtail ifへscopeを渡す

`{ let z = x + 1; if z > 3 { z } else { 3 } }`では、最初のstatement loweringがzをcurrent scopeへ登録します。tail if用にspawnしたbranch builderも、読み取り可能なscope/binding情報を引き継ぐ必要があります。一方、then内で新しく束縛した名前をelseや外側へ漏らしてはいけません。scope stackのpush/popはSSA名の一意性ではなく、source lexical scopeを守ります。

## 6　matchとpatternを検査・束縛・合流へ分ける

### 6.1 matchはswitch一命令とは限らない

integer literalだけのmatchならLLVM `switch`へ最適化できる場合があります。しかしRemlのpatternにはwildcard、binding、literal、tuple、record、constructor、or、range、slice、guard、active patternなどがありえます。これらは一つのmachine switchへ写りません。実装はarmごとにpattern check block、必要ならguard、binding、bodyを作り、missを次armへ送ります。

```mermaid
flowchart LR
  T["target evaluated once"] --> P1["arm1 pattern"]
  P1 -->|miss| P2["arm2 pattern"]
  P1 -->|hit| B1["arm1 bind/guard/body"]
  P2 -->|miss| PM["match miss"]
  P2 -->|hit| B2["arm2 bind/guard/body"]
  B1 --> M["result phi"]
  B2 --> M
```

### 6.2 targetを一度だけ評価する

match targetがfunction callなら、armの数だけ再評価してはいけません。最初にtargetをoperandまたはstorageへ固定し、全pattern checkが同じ値を見ます。`seed_match_target_binding`は、target exprとtypeに応じて後続pattern helperが参照できる状態を作ります。副作用がなくても、一度だけ評価する性質は性能だけでなく言語意味の一部です。

<!-- walkthrough -->
### 6.3 walkthrough 30: `classify`のmatchを二armへする

target yを一度評価します。第一arm `0`はicmp eqで0と比較し、trueならbody値10を作ります。falseなら第二armへ進みます。第二arm `n`は常にmatchし、target operandをnへ束縛し、`mul i64 %n, 2`を作ります。二つのbodyがmergeへ入り、phiが10または積を選び、function returnとなります。最後のbinding armがあるため通常missへ到達しませんが、backendは構造上のmiss blockを`unreachable`として置く場合があります。

### 6.4 pattern checkとbindingを分離する

patternが一致するか調べる前にlocal bindingを書き込むと、失敗したarmの値が次armへ漏れます。したがってcheckはconditionだけを作り、hit edgeのbind blockで名前を登録します。tuple/record patternでは、field pointer/valueを抽出し、nested patternを再帰的に検査してから、成功経路で各bindingを確定します。

or patternはさらに注意が要ります。左右どちらで成功しても、arm bodyから見えるbinding集合と型が一致しなければなりません。この条件は本来frontendで検査されますが、backendも左右のbindingを同じstorageまたはphiへ収束できる形を必要とします。

<!-- walkthrough -->
### 6.5 walkthrough 31: tuple patternでfieldを順に検査する

targetが`(Int, Bool)`なら、まずaggregateからindex 0のi64、index 1のi1を取り出します。pattern `(0, flag)`では最初のfieldを0と比較し、成功後に第二fieldをflagへ束縛します。第一検査失敗時にflag bindingは作りません。targetがpointer storageなら`getelementptr`とload、value aggregateなら`extractvalue`を使います。`ensure_tuple_element_pointer`が必要な文脈を吸収します。

<!-- walkthrough -->
### 6.6 walkthrough 32: record patternをfield名からindexへ変換する

pattern `{right: r, left: l}`がsource順を入れ替えて書かれても、record registryのcanonical orderでindexを引きます。rightのindexとleftのindexを得て各fieldを抽出し、r/lへ束縛します。pattern記述順をlayout順と誤認すると、型が同じfield同士ではLLVM verifierが通っても値が入れ替わります。これは検証だけでは見つけにくいsilent miscompileなので、layout registryとbehavior testが重要になります。

<!-- walkthrough -->
### 6.7 walkthrough 33: constructor patternでtagとpayloadを分ける

ADT targetからtagを読み、constructor registryで割り当てたtag値と比較します。一致した経路だけがpayload offsetへ進み、payload型へdecodeしてnested patternを適用します。tag不一致の値をpayload型としてloadすると、未初期化領域や別variantのlayoutを読む危険があります。tag checkは最適化可能でも、意味上はpayload accessをguardします。

### 6.8 guardはbinding後、body前に評価する

`n if n > 10 => ...`のguardはpatternが成功しnが束縛された後でなければ評価できません。guard falseはmatch全体の失敗ではなく次armへのmissです。したがってarmのgraphはpattern→bind→guard→bodyとなり、guard false edgeを次patternへ繋ぎます。body resultだけがmatch result phiへ入ります。

<!-- walkthrough -->
### 6.9 walkthrough 34: guard内panicを次armへ流さない

guard式がpanicする経路とfalseを返す経路は異なります。falseなら次arm、panicならfunctionの早期終端です。`emit_guard_cond`が単純i1しか返せない式形なら、control-flowを含むguard用loweringが必要になります。実装を拡張するときは、guardを通常operandへ押し込めてpanicをfallback falseにしません。

### 6.10 active patternと通常constructorを区別する

active patternは値のtagを直接見るだけでなく、matcher functionを呼び、その結果から成功とpayloadを得る可能性があります。integrationはactive pattern kindとjump targetを検証し、codegenはcall、成功判定、bindingを組み立てます。unknown kindや未知jump targetは`LoweringDiagnostic::unknown_active_pattern_*`となりpublishを止めます。適当なwildcardとして扱えば、拒否すべき値をarmが受理するため危険です。

<!-- walkthrough -->
### 6.11 walkthrough 35: match missをzero returnにしない

frontendのexhaustiveness検査をすり抜けた非網羅matchがあっても、backendのmiss blockを型のzero値へ繋ぐべきではありません。それは存在しない言語規則をbackendが作ることになります。現行の説明用blockは`match miss -> unreachable`を記録し、LLVM blockも`unreachable`にします。必要ならdiagnosticを追加し、少なくとも正常値として公開しません。

## 7　`defer`、propagate、panicのcleanup edgeを読む

### 7.1 `defer`は末尾へ命令を足すだけではない

`defer cleanup()`はlexical blockをどの出口から離れても実行される必要があります。正常tailだけなら末尾へcallを逆順で置けばよいです。しかしreturn、propagate、panic、ifの各branch、match armから抜ける場合、それぞれのexit edgeへcleanupを挿入しなければなりません。`defer_lifo`が明示されるのは、登録と逆順のLIFO実行を守るためです。

```mermaid
flowchart TD
  B["block body"] --> N["normal value"]
  B --> P["propagate residual"]
  B --> X["panic"]
  N --> D1["defer B; defer A"]
  P --> D2["defer B; defer A"]
  X --> D3["defer B; defer A"]
  D1 --> OUT["normal continuation"]
  D2 --> RES["residual return"]
  D3 --> PAN["panic termination"]
```

### 7.2 LIFOが必要な理由

resource Aを取得してclose Aをdeferし、その後resource Bを取得してclose Bをdeferしたなら、通常はBを先に閉じます。BがAを利用している可能性があるからです。source順にcleanupすると依存を逆に壊します。`emit_defer_lifo_instrs`は保存されたexpr idを逆順にlowerし、選ばれたexit blockへ命令を挿入します。

<!-- walkthrough -->
### 7.3 walkthrough 36: tail ifの両branchへdeferを複製する

block末尾が`if cond { 1 } else { 2 }`で、その前にdeferがあるとします。thenとelseはそれぞれ値を作った後、defer命令を実行してmergeへ進みます。merge後に一度だけdeferを置く方法も正常枝だけなら可能ですが、片方がpropagate/panicするとmergeへ到達しません。専用の`lower_block_tail_if_else_with_defer_*`はbranch kindごとにcleanupを配置し、正常phi sourceだけを収集します。

<!-- walkthrough -->
### 7.4 walkthrough 37: panic前にdeferを実行する

panic argumentを評価したあと、登録済みdeferを逆順で実行し、それからpanic runtime callへ進みます。argument評価自体がpanicする場合など、より深いcleanup semanticsはMIRが表現する順序に従う必要があります。backendがpanic callを先にemitして`unreachable`にすると、その後のcleanup instructionは到達不能となります。`lower_panic_value_to_named_block_with_defers`の順序が意味を持ちます。

### 7.5 propagateを「早期return演算子」として分解する

propagateはResult/Optionなどのcontainerを調べ、成功ならpayloadを取り出して式を続け、失敗ならresidualを包み直して現在のfunctionから返します。実装にはtype hintからflavorを推定し、成功条件、payload LLVM type、residual return表現を選ぶhelperがあります。単にcalleeのreturn operandをそのままreturnするとは限りません。呼出先と現在関数のcontainer型が、residual conversionを要求する場合があります。

<!-- walkthrough -->
### 7.6 walkthrough 38: successful propagateをpayloadへする

`parse()?`がsuccess variantを返したとします。backendはtag/statusを検査し、success blockでpayload fieldを抽出し、必要なら`infer_propagate_payload_llvm_type`とcoercionでexpected型へ合わせます。その値を後続式またはif/matchのphi sourceにします。container全体をi64として扱ってはいけません。

<!-- walkthrough -->
### 7.7 walkthrough 39: residual propagateでcleanup後にreturnする

failure variantならresidual blockへ進みます。現在blockにdeferがあれば先にLIFO順で実行し、現在関数のreturn型へresidualを変換して`ret`します。このblockから通常mergeへのedgeはありません。phi sourceへfailure operandを追加すると、実際には到達しない値または型の違うcontainerを混ぜることになります。

### 7.8 branch kindはCFG constructionの制御情報である

実装は式をNormal、Propagate、Panicなどへ分類します。これはsource型ではなく、後続edgeをどう作るかの制御情報です。同じResult型でも、単なる値として返す式と`?`で伝播する式ではbranch kindが違います。この分類は型tokenだけから決めず、MIR expr kindとtail位置を読み取って判断します。

<!-- walkthrough -->
### 7.9 walkthrough 40: binary operand内のpropagateを先に分岐する

`left()? + right()?`では、まずleft callを評価し、failureなら即returnし、success payloadだけがright評価へ進みます。rightも同様に分岐し、両payloadが得られたblockでaddします。左右を通常operandとして先に作り、最後にまとめてstatusを調べると、left failureでもrightの副作用が実行されます。これが、`lower_binary_with_propagate_to_blocks`が専用に用意されている理由です。

<!-- walkthrough -->
### 7.10 walkthrough 41: if condition内propagateをentry graphへ展開する

conditionが`is_ready()?`なら、Resultのsuccess payloadをboolへ変えた経路だけがthen/else分岐へ入ります。failureはfunction returnへ向かいます。ifのphiはthen/elseの正常値だけを受け、condition residualは含みません。nested control flowを一つのoperandへ潰さず、必要なwrapper blockを作る`lower_operand_expr_to_phi_blocks`がこの合成を助けます。

### 7.11 cleanupの重複生成と二重実行を区別する

IR text上、同じdefer callがthen blockとelse blockの双方に現れることがあります。これは実行時の二重実行ではありません。二つのblockは排他的で、選ばれたedgeだけが一回実行されます。反対にmergeと各branchの両方へ置けば二重実行になります。コードレビューでは出現回数ではなくCFG pathごとの実行回数を数えます。

### 現行補足――RFESH追補: backendのpropagateとpanic ABIをfail-closeにする {#rfesh-v11-backend}

propagate loweringはOption/Resultの既知layoutだけを受けます。unknown flavorをResultのtag/payload layoutとして生成すると、invalid producer artifactが実行可能machine codeへ化けるため、`backend.propagate.flavor_invalid`で停止します。frontend publish gateは第一防御、backend validatorはcrate境界の第二防御です。

panic/assert loweringはruntimeのnative正準`panic(ptr)` ABIへ揃えます。LLVM moduleへ宣言なしcallを残さず、Rust FFI側へ古い二引数を渡しません。walkthroughではassert trueがpanic branchを持ちながらexit 0、assert falseが`assertion failed`でexit 1になることをAOTで確認します。handler loweringではresume/returnがfallback callを生成しないことをIR testで固定します。索引はpropagate flavor validator、panic declaration、assert conditional branch、runtime link symbol、handler resume loweringです。

## 8　function、lambda、wrapperのABIを組み立てる

### 8.1 `build_function`はbody loweringの外枠を作る

function生成は名前、parameter LLVM型、return型、calling convention、attributeを決め、entryからbody graphを接続します。parameterはscopeへbindingされ、body expr mapを参照してloweringされます。最後に`LlvmFunction`がblockをrenderし、`define` headerとclosing braceを付けます。

function名はsource spellingをそのまま使えるとは限りません。module qualification、operator、Unicode、generated lambda、wrapperなどがsymbolへ安全に写る必要があります。引用符付きLLVM identifierを使う場合も、debug lookupやlink symbolとのcanonicalizationを揃えます。

<!-- walkthrough -->
### 8.2 walkthrough 42: parameterをimmutable scalar SSA値として束縛する

`classify(x: Int)`のparameter `%x`はi64であり、再代入やaddress取得を必要としなければalloca/store/loadを省き、`LocalBinding.value_operand = Some("%x")`としてscopeへ置けます。field分解やmutable writebackが必要ならpointer storageを使います。この区別により、optimization passへ任せきる前の段階で明瞭なIRを作ります。

### 8.3 lambdaはcaptureを明示parameterへ変える

source lambdaが外側の値を参照する場合でも、machine function単体にはlexical environmentが存在しません。そのため、MIRのcapture情報からenvironment pointerや追加parameterを持つgenerated functionを作り、code pointerとcapture dataを組み合わせてlambda valueとします。inline lambda用の生成結果はshared contextへ蓄積され、module function一覧へ後で追加されます。

<!-- walkthrough -->
### 8.4 walkthrough 43: captureしないlambdaを独立functionにする

`|n| n + 1`がcaptureを持たなければ、generated symbol、i64 parameter、i64 returnのfunctionを作れます。call siteはそのfunction pointerまたは直接symbolを使います。capture環境が不要でも、source/debug metadataではlambdaのexpr idとspanを保持し、生成symbolだけで読者を迷わせません。

<!-- walkthrough -->
### 8.5 walkthrough 44: capture値の所有権をcall後まで保つ

文字列やaggregateをcaptureするlambdaでは、単に現在のstack temporary addressを長寿命closureへ入れるとdangling pointerになります。現行表現がruntime handle、heap cell、限定されたinline呼出のどれを使うかを確認し、escapingかどうかをfront/backend contractで一致させます。本巻はruntime allocator内部を扱いませんが、backend側のcapture field型とcall ABIが寿命設計の接点になります。

### 8.6 entry wrapperはlanguage ABIとplatform ABIを分ける

Remlの`main`実装が直接C ABIの`main(int, char**)`と同じとは限りません。native用wrapper、Core Wasm reactor entry、Component string wrapper、WASI println wrapperなど、target/entry modelに応じた外枠があります。wrapperは引数と戻り値を変換し、必要なruntime initializationを接続します。V10で見たexecution targetは、ここで生成されるentry surfaceに依存します。

```mermaid
flowchart LR
  P["platform entry ABI"] --> W["generated wrapper"]
  W --> R["Reml function ABI"]
  R --> RT["runtime calls"]
```

<!-- walkthrough -->
### 8.7 walkthrough 45: native C main wrapperを作る

programのReml main実装名を内部symbolへ固定し、Cが要求する`main` symbolからcallするwrapperを作ります。Reml mainのreturnがUnitならplatform exit code 0へ写すなど、契約に沿った変換を行います。内部mainとwrapperを同名にすると再帰callまたは重複definitionになるため、implementation symbolとpublic entryを分けます。

<!-- walkthrough -->
### 8.8 walkthrough 46: Core Wasm reactorからnative main依存を除く

`wasm32-unknown-unknown`のprivate reactor entryは、native processのargc/argvやlibc startupを要求してはなりません。CLI testはWasm mainがprivate reactor entryとなり、native main dependencyを含まないことを確認します。tripleだけを変えてnative wrapperを再利用すると、Wasm validatorまたはexternal symbol gateで拒否されます。

### 8.9 optimization levelは意味論branchを増減させない

O0〜O3/OsでIRの細部や外部LLVM passは変わっても、native constructを一回だけemitし、同じpublish gateを通る必要があります。CLI testが各optimization levelでbranch出現回数を見るのは、最適化指定を処理する途中でintegration/codegenを二重実行しないことを確認するためでもあります。最適化は不正IRを正当化せず、Verifier前後の契約を弱めません。

<!-- anchor: llvm-builtins-intrinsics-ffi -->

### 現行補足――Cycle 3追補: bindgen aggregateとvariadicのABI境界

生成側はstruct field orderをmanifestの`order`として保持し、reprを`C/natural-alignment/field-order`と明示します。enumは現段階で`C/i32`と判別値を記録します。unionとbitfieldはlayout計算を推測せず`ffi.bindgen.unsupported_aggregate`で停止します。この情報はLLVM型を直接生成するものではありませんが、backendへ渡る前のheader contractをreview可能にします。

variadicも同じ原則に従います。MIR interpreterに余剰引数ABIがない間はload時に専用診断で拒否します。LLVMがvariadic function型を表現できることと、Remlのengine/runtimeが安全に呼べることは同義ではありません。bindgen、MIR、LLVM、runtimeの四層が共通のcall signatureを持つまで実行可能化しません。

## 9　callを四種類の境界へ振り分ける

### 9.1 source上のcall形だけではcalleeを決められない

MIRのcallは、Reml定義関数、標準API builtin、runtime operation、direct native symbol、FFI extern、intrinsicなどへ向かう可能性があります。すべてを`call @<source name>`にすると、symbol spelling、署名、ownership、target availabilityを取り落とします。backendはfrontendが与えたcanonical API id、qualified call情報、extern declaration、属性を読み、routeを選びます。

route選択とcall instruction生成を分けると理解しやすいです。まず「何を呼ぶか」を`BuiltinCallKind`やdirect symbolへ解決し、次に引数を期待ABIへ整形し、module declarationを登録し、最後にtyped callをemitします。解決できない場合を一般のexternal symbolへ黙ってfallbackすると、typoや未実装APIの発覚がlink時まで遅れ、Wasmではnative edgeが混入します。

```mermaid
flowchart TD
  C["MIR call"] --> K{"call identity"}
  K --> U["user/generated function"]
  K --> B["StdApiId builtin route"]
  K --> R["RuntimeCallId operation"]
  K --> D["direct native symbol"]
  K --> F["extern / FFI"]
  K --> I["LLVM intrinsic"]
  B --> A["ABI adaptation + declaration"]
  R --> A
  D --> A
  F --> A
  I --> A
```

### 9.2 canonical API IDが名前変更耐性を作る

`builtin_api_routes.rs`は`StdApiId`の数値IDを`BuiltinCallKind`へ写す生成済みmapです。巨大なmatchの数値だけを見ると読みにくいものの、役割は明確です。source pathの別名や表示名ではなく、contractsが定めるcanonical identityでbackend routeを固定します。parser、lex、diagnostic、runtime capability、platform process、asyncなど、多数のfamilyがここを通ります。

このfileを一件ずつ暗記する必要はありません。重要なのは三つの出口です。`resolve`はbackend内のbuiltin loweringへ、`resolve_runtime`はruntime operation registryを経た内部asyncなどへ、`resolve_direct_symbol`はcontractsが認めるnative symbolへ向けます。APIを追加するとき、どの出口に属するかを決めずに数値caseだけを足すと、ownershipやtarget policyが曖昧になります。

<!-- walkthrough -->
### 9.3 walkthrough 47: `std.parse.recursive`をdirect symbolへ解決する

testはcanonical pathから`StdApiId`を作り、`resolve_direct_symbol`が`reml_std_parse_recursive`を返すことを確認します。call siteはこのsymbolの宣言を一度登録し、parser handleのABIに合わせて引数をpointer化します。source pathを文字列置換してsymbolにすると、module separatorや将来のrenameでABI symbolが変わります。contracts registryを経ることでsource identityとnative identityを明示的に接続します。

### 9.4 builtin familyを表現形で分類する

標準APIが多くても、lowering上の反復パターンは整理できます。

- scalar constructor/accessorはinteger、bool、pointerを直接渡す。
- string APIは`{ptr, len}`を分解またはpointer化する。
- collection APIはopaque runtime handleとelement storageを渡す。
- parser combinatorはparser handle、callback/lambda、configを組み合わせる。
- diagnostic/audit builderはmutable opaque builder handleを段階的に更新する。
- platform/runtime capabilityはauthority tokenやstage metadataを要求する。
- async operationはtask/cancel tokenとpayload ABIを使う。

この分類により、新APIを似た名前ではなく似たABIの代表実装と比較できます。`ParseMany`と`ListSingleton`はどちらもcontainerを返しますが、callee、argument ownership、failure表現が違います。

<!-- walkthrough -->
### 9.5 walkthrough 48: `println`へStringを渡す

Reml Stringがvalue aggregateなら、runtime `println`の宣言がpointerとlengthの二引数を要求するのか、aggregate一引数を要求するのかをroute helperが固定します。`emit_string_method_call`や専用builtin pathは、target-sized lengthを取り出し、必要ならliteral global pointerを渡します。call returnがUnitなら、backend内部ではnull pointer風のUnit operandを作ることがあっても、runtime call自体のreturnがvoidなら不要なresult registerを作りません。

<!-- walkthrough -->
### 9.6 walkthrough 49: collection elementをpointer ABIへ適応する

Listへi64をpushするruntime APIがelement pointerを要求する場合、scalar operandを一時storageへstoreし、そのaddressを渡します。pointerを要求する理由は、generic element sizeやownership protocolをruntime側で統一するためです。逆に、既にpointer handleである値に対しては余分なpointer-to-pointerを作りません。`uses_list_push_ptr_abi`のような分岐はこの差を明示します。

<!-- walkthrough -->
### 9.7 walkthrough 50: parser combinatorへlambdaを渡す

`parser.map(lambda)`ではparser handleとcallback function/closure representationをruntime declarationへ合わせます。inline lambdaをgenerated functionとしてmoduleへ追加し、captureがあればenvironmentも渡します。callbackのreturn型がparser runtimeのerased pointer ABIへのboxingを要求する場合、call siteとgenerated function wrapperの両方が同じ規約を使う必要があります。

### 現行補足――RPB4I追補: trait dictionaryをLLVM境界へ運ぶ条件 {#rpb4i-v11-trait-dictionary-backend}

frontendと共有MIRは、generic trait consumerへdictionary tagを明示parameterとして渡し、callee内のmatchでimpl bodyを選ぶ契約を持ちます。LLVM backendがこの経路を受ける場合、parameter順、整数幅、identity table、unknown-tag rejectionをMIR interpreterと一致させなければなりません。最適化でmatchを静的callへ畳み込んでも、source-levelのmissing/ambiguousを任意implへ変えてはなりません。

今回のV04証拠はMIR interpreterまでであり、AOTは`execution.aot.toolchain_unavailable`、JITは`execution.jit.orc_unavailable`でした。そのため本追補は共有契約と昇格条件を記述し、LLVM実行済みとは主張しません。backend回帰にはqualified call、複数target dictionary、関数値・return・closure・再帰のfeature oracle、未知tag rejection、alias/newtype identityを含め、同じsourceをMIR/AOT/JITで比較します。

### 現行補足――2026-08-23追補――LLVM routeは別availability

LLVM builtin routeはcontractsの`runtime_operation`と`direct_native_symbol`から解決します。MIR interpreterのMap/Set/Iter実装追加はLLVM routeやnative symbolを自動生成しないため、AOT/JIT supportedの根拠にはなりません。coverage auditはcanonical identity、runtime owner、native symbol、各engine statusを別列で差分化し、未対応にはownerとreopen条件を残します。

### 現行補足――RIECH現行版追補

LLVM loweringは`bind_library`、`fn_sig`、`FfiLibrary.bind_fn`を正準native symbolへ写し、direct/desugared/method形を同じboxed-symbol C ABIへ収束させます。callable signatureがMIRにない`extern`宣言はLLVM型を推測せず、`backend.mir.extern.signature_contract_missing`を返します。

### 9.8 intrinsicは通常function名の別綴りではない

LLVM intrinsicは、LLVMが特別な意味と型規則を認識しているoperationです。`llvm.sqrt.f64`のように型suffixを持ち、target featureやbackend loweringによってmachine instruction、library call、別命令へ変わります。Remlの`intrinsics.rs`は属性からnameをparseし、実際の`IntrinsicSignature`とregistryの期待署名を比較し、target featureを調べて`Supported`、`Polyfill`、`SignatureMismatch`を返します。

`IntrinsicSignature`が`Vec<RemlType>`とoptional returnを持つのは、文字列化したLLVM signatureだけで比較しないためです。source/contract型の段階で一致を確認し、その後target type mappingへ落とします。`None` returnはvoid相当であり、Unit valueとの扱いをcall contextで調整します。

<!-- walkthrough -->
### 9.9 walkthrough 51: sqrt intrinsicの署名を照合する

関数が`intrinsic: llvm.sqrt.f64`を持ち、実署名が`(F64) -> F64`ならregistryの期待署名と一致します。targetが必要なfeatureをサポートしていればSupportedとしてdeclaration/callを作ります。引数がI64なら同じbit幅へbitcastして通すのではなくSignatureMismatchを記録します。平方根の意味はbit pattern操作ではなくfloating operationだからです。

<!-- walkthrough -->
### 9.10 walkthrough 52: target feature不足をpolyfillへ送る

intrinsic specにrequired featureがあり、`TargetMachine.features`に存在しなければPolyfillとなります。polyfill routeが定義されていればruntime/library実装へ向けられます。定義がなければpublish-blocking diagnosticにするべきで、unsupported intrinsic declarationをそのまま出して後続code generator任せにしません。Wasmとnativeで同じfeature名が同じ意味とは限らないため、`target_supports`がtarget contextを読みます。

### 9.11 inline LLVM/assemblyは二重鍵で許可する

`unstable.rs`は`unstable:asm`と`unstable:llvm_ir`を厳密にparseします。annotationが存在するだけでは足りず、compilerが`native-unstable` feature付きでbuildされている必要があります。typoした`asn`やprefixが長い`asm_typo`を受けないtestは、部分一致によるauthority拡大を防ぎます。

annotationは「このsourceが危険機能を意図して使う」という宣言、compile featureは「このcompiler配布物が危険機能を実装・許可する」という宣言です。二つを分けることで、通常compilerへ細工したMIRを渡すだけではnative fragmentを有効化できません。

<!-- walkthrough -->
### 9.12 walkthrough 53: annotationなしinline asmをfail closedにする

MIRにinline asm exprがあるにもかかわらず対応するannotationがない場合、integration/verificationはstable codeを持つdiagnosticを作り、snapshotを非publishableにします。codegenが調査用にfragment markerを一度emitしても、通常のCLIはIRを書き出しません。空asmやzero resultへ置換して成功させると、sourceが要求したnative side effectが消えるsilent miscompileになります。

<!-- walkthrough -->
### 9.13 walkthrough 54: feature無効時に正しいannotationも拒否する

annotationがkind/payloadまで正しくても、`native_unstable_enabled()`がfalseならDisabledです。CLI testはannotationがcompiler featureを迂回しないことを確認します。利用者へannotation missingとfeature disabledを区別したdiagnosticを返すことで、source修正とcompiler再buildのどちらが必要か分かります。

### 9.14 inline assemblyのconstraintはtarget-awareである

inline asmはinput/output operand、constraint、clobber、option、templateを持ちます。x86のregister classをAArch64へ渡してはいけません。Verifierはconstraint grammar、explicit register、reserved register、input/output conflictをtriple別に調べます。output writebackではLLVM result typeをMIR contractと比較し、scalarのalignmentを守ってlocal storageへ書きます。

```mermaid
flowchart LR
  M["MIR inline asm"] --> A["exact unstable annotation"]
  A --> F["compiler feature"]
  F --> C["target constraint/register checks"]
  C --> T["operand/result type checks"]
  T --> I["emit once"]
  I --> V["LLVM external verifier"]
```

<!-- walkthrough -->
### 9.15 walkthrough 55: x86 constraintをAArch64で拒否する

targetがAArch64であるにもかかわらずx86専用のconstraintまたはregisterを指定したMIRでは、template文字列が文法的に正しくてもtarget diagnosticを作ります。IR公開前にexit 1となります。cross compileでhost architectureを使って検査すると誤受理するため、必ず`module.target.triple`を参照します。

<!-- walkthrough -->
### 9.16 walkthrough 56: multiple outputの順序を保つ

inline asmが複数outputを返すと、LLVM resultはaggregateになりえます。MIR output listの順にextractし、それぞれのtyped destinationへalignment付きでwritebackします。set/mapでoutputを集約すると順序を失います。testは複数outputが指定順で一回だけemitされることを確認します。

### 9.17 raw LLVM IR fragmentにもtyped contractが必要である

inline LLVM expressionは任意の文字列をmoduleへ貼る機能ではありません。operand placeholder、result LLVM type、address space、side effect、native annotationを検査し、source/MIR typeとの対応を持たせます。pointerは単に`ptr`と見えても、address spaceが違えば互換ではありません。LLVM opaque pointer時代でも、address spaceはtypeの一部です。

<!-- walkthrough -->

### 9.18 walkthrough 57: operand type mismatchを公開前に止める

fragment templateがi32を期待する位置へMIRのi64 operandを挿入する場合、暗黙のtruncationを補いません。明示castがMIRにない限り、expected/actualを含むdiagnosticを作ります。CLI testはIR fileが作られないことまで確認します。外部LLVM parserが偶然別の解釈をする余地を入口で閉じます。

<!-- walkthrough -->
### 9.19 walkthrough 58: pointer resultのaddress space mismatchを止める

fragment resultが`ptr addrspace(10)`であるのに対しMIR contractがdefault `ptr`なら、同じaddress bit幅でも別型です。無条件の`addrspacecast`を挿入せず、許可された明示変換がなければblocking diagnosticにします。address spaceはGC、capability、memory regionなどの意味を持ちうるため、幅だけで同一視できません。

### 9.20 FFI loweringはcallee名よりABI計画を作る

`FfiCallSignature`はextern name、calling convention、argument/return `RemlType`、variadic flagを持ちます。`FfiLowering::lower_call`は型layoutを計算し、表示用signature、`FfiStubPlan`、audit tagsを持つ`LoweredFfiCall`を返します。ここで重要なのは、call instruction一行より、target triple、platform、architecture、ABI、ownership、register save areaを固定する計画です。

FFIはsource型が同じでもplatform ABIによって渡し方が異なりえます。小aggregateをregisterで渡すかmemoryへ置くか、variadic callでfloating argumentをどう扱うか、stack alignmentやreturn ownershipをどう記録するかが問題になります。現行実装がすべてのABI分類を完備していると仮定せず、planとtestが保証する範囲を読みます。

<!-- walkthrough -->
### 9.21 walkthrough 59: variadic `printf`署名を保持する

unit testはLinux GNU/System Vで`printf`、fixed argument I32、return I32、`variadic: true`を作ります。lowered signatureは`c::printf`、stub planのextern nameも`printf`になります。testは実際に可変引数をnative callして出力まで確認するものではありません。しかしvariadic bitをlegacy MIR fixtureに依存せず構造化署名で保持する境界を保証します。

### 9.22 register save areaを監査情報として残す

Apple targetsでは既定の`RegisterSaveArea`がGPR 8×8 byte、vector 8×16 byte、stack alignment 16などを持ちます。これはvariadic/bridge stubがregister引数を保存する必要のあるABI場面を説明します。値をhard-codeするだけでなく、stub planのtagsへ展開することで、生成物がどの仮定で作られたかを後から調べられます。

<!-- walkthrough -->
### 9.23 walkthrough 60: ownershipをstub planへ通す

foreign pointer returnを誰が解放するかは、LLVM型`ptr`からは分かりません。`FfiStubPlan.ownership`とbridge metadataのreturn ownership/wrap/release handler/RC adjustmentが、その契約を監査可能にします。現状`release_handler = none`なら、「自動で正しく解放される」と解釈せず、まさにhandlerがないという事実として読みます。

<!-- anchor: llvm-debug-bridge-metadata -->

## 10　metadataでsourceとABIの説明可能性を残す

### 10.1 debug metadataは実行命令と別の情報面である

debug metadataはsource file、line/columnまたはspan、function、parameter、local variable、instruction location、type labelをLLVM IRへ付けます。最適化やdebuggerはこれを利用しますが、通常はmetadataを除いてもprogramの計算意味は変わりません。したがってmetadata生成はcodegenの命令順を壊さず、生成済みsnapshotへ対応を付加するcrate-private処理として分離されています。

「意味を変えない」は「間違ってもよい」ではありません。誤ったvariable locationはdebuggerで別の値を表示し、source-level steppingを壊します。特にSSA temporaryとsource localの寿命、aggregate field、inlined/generated lambda、wrapperでは、名前の一致だけでは対応付けられません。

### 10.2 `DebugMetadataContext`の入力を三層に分ける

第一にMIR debug infoがsource file、span、expr id、bindingを供給します。第二にgenerated functionがLLVM block/instructionとexpr idの対応を持ちます。第三にtarget/type mappingがdebug type labelやpointer幅を決めます。`apply_debug_metadata_to_snapshot`はこれらを合わせ、function attachment、parameter/local declaration、instruction `!dbg`を組み込みます。

debug moduleがIR textを解析するhelperを多く持つのは、現行codegenが構造化命令とrender済み断片の両方を扱うためです。`parse_llvm_result_type`、parameter list split、identifier sanitization、instruction line判定は、braceやcommaで単純にsplitして壊さないようにしています。ただし長期的には構造化IR側に情報を保つほうが堅牢であり、text parser部分は変更時の注意点です。

<!-- walkthrough -->
### 10.3 walkthrough 61: parameterへdebug variableを付ける

MIR parameter xのname、type token、spanを取り、generated functionのLLVM parameter operandと対応させます。function scopeのdebug nodeを親にし、parameter番号を保持したlocal variable metadataとvalue declarationを作ります。symbol sanitization後の名前だけでlookupすると同名衝突しうるため、parameter positionとfunction identityも使います。

<!-- walkthrough -->
### 10.4 walkthrough 62: instructionへexpr id由来locationを付ける

`classify`のadd命令がMIR expr id 7から生成されたなら、`llvm_instruction_debug_expr_ids`の対応からsource spanを得て`!dbg` attachmentを付けます。一つのexprからcompare、branch、coercionなど複数命令が出る場合、同じlocationを共有できます。逆にphiのような合成命令は特定exprまたはmerge位置へ付け、存在しないsource lineを捏造しません。

### 10.5 type labelの正規化

debugger向け型名はLLVM spellingをそのまま表示するより、RemlのInt、String、tupleなどへ寄せたいです。しかしsource typeが失われている箇所では、pointerを任意の高水準型と断定できません。`normalize_debug_type_label`と`reml_type_debug_label`は既知のmappingを使い、opaqueなものはopaqueとして残します。見栄えのために誤った型を付けるより、限定的な情報を正確に示します。

### 10.6 bridge metadataはFFI計画の監査投影である

`BridgeMetadataContext`はtarget machineからtarget/platformを固定し、FFI stub planを順に記録します。各stubは1始まりのindex、extern name、生成stub/thunk symbol、target、calling convention、ABI、ownership、return handling、register save area tagsを持ちます。snapshotには`reml.bridge.*`、auditには`audit.bridge.*`として出力されます。

```mermaid
flowchart LR
  F["FfiStubPlan"] --> B["BridgeStubMetadata"]
  B --> S["snapshot reml.bridge.*"]
  B --> A["audit.bridge.*"]
  S --> R["review/diff"]
  A --> O["runtime/observability"]
```

<!-- walkthrough -->
### 10.7 walkthrough 63: extern名を安全なstub symbolへする

extern nameにdot、dash、空白などがあれば、alphanumericとunderscore以外をunderscoreへ変え、`reml_bridge_stub_<name>_<index>`を作ります。空名は`stub`へfallbackしますが、extern signatureの入口で空名を拒否すべきです。sanitizationはidentity validationの代替ではありません。同じsanitize結果になる二つの名前もindexで衝突を避けますが、監査にはoriginal extern nameを残します。

<!-- walkthrough -->
### 10.8 walkthrough 64: metadata値から改行を除く

auditのkey/valueを一行形式で出力するとき、外部名やownership文字列に改行が入れば偽のentryを注入できます。`sanitize_value`はtrimし、CR/LFをspaceへ置換します。これはLLVM symbolの安全化とは別で、ログ境界の構造を守ります。制御文字全般や長さ制限など追加のhardeningの余地は、現在の保証と分けて記します。

### 10.9 metadata透過の失敗を計算結果とどう扱うか

debug metadataの生成だけが失敗し、program semanticsは正しい場合にpublishを止めるかどうかはproduct policyです。一方、bridge ownership metadataの欠落は安全監査やruntime handoffに影響しえます。本実装を読むときは、metadata fieldごとに必須性を確認し、「metadataだから全部optional」とまとめません。snapshot testは存在と内容を固定し、Verifier/auditは必要な情報を別経路でも記録します。

<!-- anchor: llvm-diagnostics-verification -->

### 現行補足――Cycle 5追補: FFI bridge symbolを登録順から切り離す {#cycle5-v11-bridge-identity}

bridge metadataの旧symbolは`extern_name`をsanitizeし、末尾に`index + 1`を付けていました。同じ二つのplanでもcollectorへ渡す順序が逆ならsymbolが変わります。これはprogramの意味ではなく走査順がartifact identityに漏れる例であり、incremental cache、snapshot、監査差分を不必要に揺らします。

現行実装はplanから正準fingerprintを作ります。extern name、target triple、platform、arch、calling convention、ABI、ownership、register save areaのkey/valueを並べ、keyとvalueの長さも符号化します。単純なseparator連結では、値自身がseparatorを含むときに異なるplanが同じ文字列になるからです。このfingerprintにversion付きFNV-1a 64-bitを適用し、16進stable IDをstub/thunk symbolのsuffixにします。

同じfingerprintは同じ契約としてdedupeします。異なるfingerprintが同じstable IDへ到達した場合は、確率が低いという理由で続行せず`BridgeMetadataError`にします。codegenは`backend.ffi.bridge.identity_collision`をpublish-blocking diagnosticへ変換します。hashを暗号学的identifierと誤解せず、「短い名前へ縮約するが、衝突は元fingerprintで検査する」という二層構造で読みます。

metadata versionは2です。snapshot生成時にはstubをstable ID順に並べ、その後で表示用indexを付けます。登録順を反転した二つのcontextのsnapshotが完全一致するtestと、同一planを二度登録して一件だけ残るtestが、symbolだけでなく出力順も固定します。

## 11　生成できたIRと公開してよいIRを分ける

### 11.1 recoveryを持つloweringの狙い

compilerが最初の未知式で即座に停止すると、利用者は一箇所ずつ直して再実行しなければなりません。そこでbackendは、型の合うzero、false、nullなどのrecovery valueを置き、後続functionや式の診断を続ける場合があります。しかしrecoveryを含むIRはsource programの意味を表しません。`LoweringDiagnostic`の`recovery_generated`と`publish_blocking`が、この二面性を記録します。

`LoweringOutcome<T>`はvalueとdiagnosticを同時に持ち、`publishable()`はblocking diagnosticの有無だけを見ます。`Result<T, E>`の`Err`ではないため、valueを使って検査を継続できます。一方、valueが存在することをsuccessと解釈するAPI利用者を防ぐため、最終的なsnapshot/CLI gateが不可欠です。

### 11.2 構造化診断のfieldを読む

`LoweringDiagnostic`にはstable code、severity、function、expr id、source span、expected/actual type、recovery flag、publish flag、人間向けmessageがあります。stable codeはtestとtoolingによる機械的な分類に使い、人間向けmessageは説明を補います。function/expr/spanは同名errorが複数あるときにsourceへ戻るための座標です。expected/actualは「型が違う」以上に、どの契約をどの値が破ったかを示します。

severityとpublish flagを別fieldにする点も重要です。現状ではError/InternalErrorが通常blockingですが、概念上はwarningでもpolicyによりpublishを止める場合や、errorでも特定のdebug artifactだけ許す場合があります。判定を文字列`error`の検索に埋め込まず、明示的なflagにします。

<!-- walkthrough -->
### 11.3 walkthrough 65: unknown exprをtyped poisonへする

function mainのexpr id 7が未知kindなら、`LoweringDiagnostic::unknown_expr`はcode `backend.lowering.unknown_expr`、expected `supported MIR expression`、actual kind、recovery true、blocking trueを持つdiagnosticを作ります。codegenはexpected LLVM typeに応じたfallback operandで残りのblockを組み立てます。Verifierはこのdiagnosticを外向き`Diagnostic`へ移し、CLIは通常、IRを公開しません。

<!-- walkthrough -->
### 11.4 walkthrough 66: unknown patternをwildcardとして回復しても止める

pattern loweringが未知形を一時的にwildcard扱いすれば、CFGを最後まで構築して他のarmの問題を見つけられます。しかしwildcardは本来失敗する値まで受理する可能性があります。そのため、message自体で「wildcardとして回復したがartifactはpublishできない」と明示しつつ、diagnosticはblockingになります。回復戦略の危険性をdiagnostic contractに残した好例です。

### 11.5 legacy TODOを構造化へ移行する

既存codegenには`internal.backend.todo.*`形式の文字列診断が残ります。`from_legacy_todo`はprefixからstable codeを作り、token列から`function=`、`expr_id=`を抽出し、blocking recovery diagnosticへ変えます。これは段階的移行策であり、自由文parseを永続的な理想形とするものではありません。新しいloweringは最初から構造化constructorを使い、source spanと型を失わない方がよいです。

<!-- walkthrough -->
### 11.6 walkthrough 67: legacy await TODOから座標を保つ

message `internal.backend.todo.await: function=worker expr_id=12`を渡すと、codeは`backend.lowering.todo_await`、functionはworker、expr idは12になります。testはこの投影を固定します。token formatを変更するときにmigration helperとtestを同時に直さなければ、診断は出てもsource座標だけ消えます。

### 11.7 target diagnosticはrequestedとobservedを混同しない

`TargetDiagnosticContext`は`RunConfigTarget`と`PlatformInfo`を持ちます。requestedはCLI/project/MIR extensionが要求したOS、family、arch、ABI、feature、capability、stdlib/runtime versionです。observedはcompilerを動かしている環境または検出情報です。cross compileでは両者が違うのが正常なので、単純な不一致をすべてerrorにしてはいけません。

target machineを作る判断はrequested targetに従い、host toolchainを実行できるかの診断はobserved/tool availabilityを使います。`requested_payload`とplatform payloadをauditへ分けて残すことで、「どこ向けに作ったか」と「どこで作ったか」を追跡できます。

<!-- walkthrough -->
### 11.8 walkthrough 68: Wasm cross targetをhost mismatchとして拒否しない

macOS arm64上でWasm32を生成すると、requested archとobserved archは異なります。しかしこれはcross targetとして意図された状態です。VerifierはWasm固有のexternal symbol、pointer layout、native constructを検査し、host architectureの一致は要求しません。native execution laneがhost一致を必要とする判断はV10のorchestration側で行います。

### 11.9 `Verifier::verify_module`の検査順を読む

Verifierはまずpublish-blocking lowering diagnosticを外向きdiagnosticへ変換します。次にtarget report、空module、data layout、function layout、Wasm declaration、intrinsic、unstable use、inline asm/LLVM contractなどを検査し、auditを集めます。最後にdiagnosticが空ならpass、あればfailとします。

この順序は、lowering errorがあっても安全に検査できる範囲で追加の問題を収集する設計です。後段の検査がrecovery IRを本物とみなして過剰解析し、panicしないことも必要になります。internal verifier自身がクラッシュすれば、利用者のprogram errorをcompiler failureへ悪化させます。

```mermaid
flowchart TD
  M["ModuleIr"] --> L["blocking lowering diagnostics"]
  M --> T["target report/layout"]
  M --> W["Wasm external surface"]
  M --> N["native intrinsic/asm/LLVM"]
  L --> DS["Diagnostic[]"]
  T --> DS
  W --> DS
  N --> DS
  M --> A["AuditLog"]
  DS --> P{"empty?"}
  P -->|yes| PASS["passed=true"]
  P -->|no| FAIL["passed=false"]
```

<!-- walkthrough -->

### 11.10 walkthrough 69: empty moduleを通常は拒否する

function一覧が空なら`llvm.module.empty`を出します。ただしconductor専用など、metadataに`module.empty.allowed=conductor`がある場合は許可します。空moduleを常にerrorにするとmetadata-only artifactを作れず、常に許可するとfrontend/integrationがfunctionを落とした事故を見逃します。例外を明示的なmetadataに限定することで、意図と欠落を分けます。

<!-- walkthrough -->
### 11.11 walkthrough 70: data layout空文字列を拒否する

`TargetMachine.data_layout.description`が空なら`target.datalayout.missing`となります。LLVMがhost defaultを補う可能性には頼りません。host defaultはcross targetと一致しないからです。IR headerへ空または欠落したlayoutを出す前に、backend target contractの不備として止めます。

### 11.12 Wasm external symbolをclassifyする

Wasm moduleはhost native libraryを直接linkするnative executableではありません。VerifierはLLVM declarationからsymbolを取り、runtime registryでPortableCore、WasiImportなどのtarget classを調べます。Wasm unknown targetではPortableCoreだけを許し、WASI P2では初期support registryに載るWASI importも許します。分類不能で実際に参照されるexternal symbolはnative FFI edgeとして拒否します。

未参照のconstructor declarationをすべてnative FFIと誤認しない工夫もあります。大文字始まりのReml constructor namingや、identifier resolutionが残した未使用宣言を見分けます。一方、分類不能なsymbolがfunction IRから参照されるなら`target.wasm.native_ffi_unsupported`となります。文字列prefixだけで許可せず、registryと参照事実を合わせて判定します。

<!-- walkthrough -->
### 11.13 walkthrough 71: portable runtime symbolをCore Wasmで許す

declarationがregistry上でPortableCoreであり、generated functionがcallしているなら、Wasm32 unknownでも許可します。portableとはそのsymbolのimplementationまたはimport surfaceがCore artifact契約に含まれるという意味で、host libraryを偶然見つけられるという意味ではありません。V10のCore buildが最終surface validatorで再確認します。

<!-- walkthrough -->
### 11.14 walkthrough 72: 未分類native symbolをWasmで拒否する

extern `host_secret`をcallするIRがあり、registry classがない場合、Verifierはtarget tripleとsymbolをextensionに持つdiagnosticを作ります。constructor風の未参照宣言に対する例外は適用されません。これにより、nativeで動いたprogramをtripleだけWasmへ変え、ambient host functionに依存するartifactを作ることを防ぎます。

### 11.15 inline asm register conflictを局所文字列検査で終えない

constraintの有効性検査では、空白/comma、numeric tied operand、explicit register、clobber、target register classを調べます。さらに同じregisterを競合するinput/outputへ割り当てていないか、stack pointerなどのreserved registerを使っていないかを見ます。`canonical_register`はx86のaliasを同じ物理registerへ正規化し、表記が違う競合を検出します。

<!-- walkthrough -->
### 11.16 walkthrough 73: `%rax`と`eax`の競合を見つける

x86で一方が`rax`、他方が`eax`を要求しても、独立registerではありません。canonicalizationで同じrootへ写し、同時に割当不能なconstraintならdiagnosticにします。文字列完全一致だけでは部分register aliasを見逃します。AArch64でもx/w viewなどtarget固有の関係を考える必要があります。

### 11.17 auditはpass/failの理由を再構成する材料である

Verifierはsource command相当、triple、ABI、data layout、reloc model、target description、module名、compiler名、requested/observed payload、intrinsic、unstable、inline fragment、bridge metadataなどをrecordします。最後に`audit.verdict`にpass/failを記録します。auditはdiagnosticの代替ではありません。diagnosticは問題を伝え、auditは判断条件と利用機能を追跡します。

`AuditLog::record_value`がJSON valueを保持できるのは、feature/capability listを人間向け一行へ潰さず構造化して渡すためです。順序が意味を持たない集合はcanonical化し、同一buildでaudit diffが揺れないようにします。

<!-- walkthrough -->
### 11.18 walkthrough 74: failureでもtarget条件をauditに残す

unknown exprでpassしないmoduleでも、triple、ABI、data layout、module名をauditへ残します。これにより「同じerrorがWasm32だけで起きる」といった比較ができます。failureだからといってauditを空にすると、再現のための条件が最も必要な場面で失われます。

### 11.19 internal VerifierとLLVM verifierは別物である

Remlの`Verifier`はMIR contract、target policy、metadata、known LLVM fragmentの整合を検査します。一方、LLVMの`opt -passes=verify`や`llc`は、LLVM IR自体の型、dominance、instruction/terminator、target codegen可能性をより完全に把握しています。internal passだけでLLVMの全不変条件を再実装する必要はありませんが、外部toolを呼ぶ前にReml固有の文脈で良いdiagnosticを出す価値があります。

CLIはnative unstable fragmentを含む場合などに、LLVM 19 tool versionを確認し、external gateをtimeout付きで実行します。LLVM errorのlineから直前の`; reml.native ...` markerを探し、source fragmentへ対応付けます。tool stderrをそのまま見せるだけに比べ、どのnative constructが原因かを示せます。

<!-- walkthrough -->

### 11.20 walkthrough 75: LLVM verifierがphi型不一致を見つける

内部loweringのbugでphi resultがi64なのに一方のincomingがi32なら、LLVM verifierがmoduleを拒否します。CLIはそのIRをpublishせずexit 1にします。ここで外部errorを利用者のMIR schema errorであるexit 2へ分類しません。入力契約は通ったがbackend生成物が不正なので、compiler/lowering側のfailureです。

<!-- walkthrough -->
### 11.21 walkthrough 76: LLVM tool version 18を拒否する

tool自体が存在してもversion出力に`version 19.`がなければ`native.llvm.toolchain.version_unsupported`となります。version違いでparser/verifierの挙動が変わり、test済み条件とずれるからです。PATH先頭の任意の`opt`を無条件に利用せず、`REML_*` overrideとversion gateを組にします。

### 11.22 timeoutは不正IRとtool hangを分ける

external toolはsubprocessなので、入力により長時間停止したり、pipeを閉じなかったり、環境問題でhangしたりする可能性があります。CLIの`run_with_timeout`は10ms刻みでpollし、期限に達するとkill/waitして`timeout`を返します。これはV10の一般process supervisionほど完全なprocess group管理ではありませんが、backend verificationが無期限にCLIを止めないための局所防御です。

### 11.23 `emit-on-error`の使いどころ

nonpublishable IRは、phi、type、marker、declarationを開発者が調べるためには有用です。`--emit-on-error`はそのための明示optionで、IR先頭へfailure markerとdiagnostic codeをcommentで入れます。これをlink pipelineへ自動的に渡してはなりません。debug artifactの存在とpublish verdictをfile extensionだけで区別せず、exit statusとmarkerを確認します。

<!-- walkthrough -->
### 11.24 walkthrough 77: unknown exprのdebug IRを読む

CLI testはunknown expr入力をdefaultで実行するとexit 1かつfileなし、`--emit-on-error`ではexit 1のままfileがあり、内容にfailure markerがあることを確認します。開発者はtyped fallbackがどのblockへ入ったかを見られますが、そのIRを「backendが対応した」とは解釈しません。診断を消さずにfallbackだけ改善してもG5を通りません。

<!-- anchor: llvm-runtime-link-publish -->

## 12　LLVM IRからobjectと実行fileへ接続する

### 12.1 linkは一段の変換ではない

公開可能な`.ll`はまだ実行fileではありません。`compile_ir_with_llc`がLLVM IRをplatform objectへ変え、platform linker driverがobject、Rust runtime staticlib、native runtime archive、system library/frameworkを結合します。objectにはmachine codeと未解決symbol/relocationがあり、linkerが最終addressと依存を解決します。

```mermaid
flowchart LR
  IR["publishable .ll"] --> LLC["llc -filetype=obj"]
  LLC --> O[".o / .obj"]
  O --> LD["clang / clang-cl linker driver"]
  RR["Rust runtime staticlib"] --> LD
  NR["native runtime archive"] --> LD
  SYS["system libs/frameworks"] --> LD
  LD --> EXE["executable"]
```

### 12.2 `RuntimeLinkError`で段階と証拠を保つ

runtime library missing、Rust runtime missing、unsupported platform、command failure、I/O failureを別variantにします。command failureにはprogram、optional exit status、stdout、stderrを残します。signal terminationではstatus codeがNoneになりうるため、整数必須にしません。利用者は「link failed」という一文だけでなく、探索失敗かllc失敗かlinker失敗かを判断できます。

### 12.3 runtime library discoveryのprecedence

`find_runtime_library`はまず`REML_RUNTIME_PATH`を見て、存在すれば採用し、なければrepository/build/installの既定候補を順に調べます。Rust runtimeも別の`REML_RUST_RUNTIME_PATH`と候補を持ちます。環境変数が設定されていてもpathが存在しなければ既定候補へ進み、見つからない場合はerrorにenv値と全候補を含めます。

「envが設定されたら存在しなくても即失敗」とする設計もあり得ます。現行はfallbackを許すため、typoしたoverrideが既定libraryで動く可能性があります。再現性を厳格にするmodeを追加するなら、このprecedenceとdiagnosticを変更対象にします。

<!-- walkthrough -->
### 12.4 walkthrough 78: 明示runtime pathを優先する

unit testはtemporary dummy archiveを作り、`REML_RUNTIME_PATH`へ設定し、finderがそのpathを返すことを確認します。archive内容やlink可能性までは検査しません。これはdiscovery precedenceのtestであって、runtime binary compatibilityのtestではありません。

### 12.5 `llc` commandを最小に保つ

`compile_ir_with_llc`は`REML_LLC`または`llc`を選び、`-filetype=obj <ir> -o <obj>`を実行します。optimizationやtarget optionの多くはIR headerと前段target machineで固定済みです。失敗時はstdout/stderrをtrimして`CommandFailed`にします。CLI側のversion gateと直接API利用側の挙動が完全に同じかは注意が必要で、public `compile_ir_with_llc`単体は示されたcode上ではversion checkを内包しません。

<!-- walkthrough -->
### 12.6 walkthrough 79: llc failureでlinkerを起動しない

`link_with_runtime`は`compile_ir_with_llc(...).and_then(...)`でlinkを繋ぎます。llcが不正IRやtarget未登録で失敗すれば、link commandへ進みません。一時objectが部分生成されてもcleanupを試み、元のllc errorを返します。cleanup失敗でprimary errorを上書きしません。

### 12.7 static library順序に意味がある

Unix linkerはarchiveを左から走査し、その時点で必要なobjectを取り出すことがあります。生成object、Rust runtime、native runtimeの順序は任意ではありません。commentでは、Rust staticlibがbuild scriptでnative objectも含みうるため、Rust archiveを先に置き、含まれない配布形態だけnative archiveで補うことでparser ABIの重複symbolを避ける意図を説明しています。

unit testが単に「両pathを含む」だけでなく、Rust archive indexがnative archiveより前であることを確認するのはこのためです。link argumentの並べ替えをformatting cleanupとして行ってはいけません。

<!-- walkthrough -->
### 12.8 walkthrough 80: Linux link commandを組む

programは`clang`、argumentはobject、Rust runtime、native runtime、Unicode casefold symbolの強制参照、`-o` output、`-lc`、`-lm`となります。強制参照は、archiveから必要なobjectが落とされないようにするためのものです。実際のLinux環境で全symbolが解決しprogramが動くかは、command construction testだけでは保証しません。

### 12.9 macOSのSDKとframework

macOSでは`SDKROOT`があれば使い、なければ`xcrun --show-sdk-path`を試します。pathが得られれば`-isysroot`とlinkerの`-syslibroot`を付けます。CoreFoundation、CoreServices、System library、先頭underscoreを持つ強制symbolなど、Darwin固有のargumentがあります。SDK discovery失敗時にcommand生成自体は進む場合があり、実linkでtoolchain defaultに補われるか、失敗します。

<!-- walkthrough -->
### 12.10 walkthrough 81: macOS commandをargument順で検査する

unit testはclang program、object/runtime paths、Rust archiveが先に来ること、output、`-lSystem`、CoreFoundation/CoreServicesを確認します。test環境のSDKROOTによって追加argumentが変わりうるため、可変部分を過剰に固定しません。一方で、framework spellingの誤りを防ぐため、framework名やarchive順序は固定します。

### 12.11 Windowsはlinker driverとlibrary ecosystemが違う

Windowsは`clang-cl`または`REML_CLANG_CL`を使い、`-fuse-ld=lld`、`/Fe:`、`/link`、`/INCLUDE:`、必要ならVCPKG library path、PCRE2やWin32 system libraryを並べます。Unixの`-lfoo`へ統一しません。pathにdrive colonやbackslashがあるため、`OsString`を保ち、UTF-8 `String`へ早期変換しません。

<!-- walkthrough -->

### 現行補足――現行版追補: backendのsymbol集合をABI台帳へ接続する {#cycle2-v11-abi-parity}

backendがIRへdeclareするruntime symbolは、native archiveが定義するsymbol集合と自動的に同じになるわけではありません。feature、weak fallback、Rust export、C wrapper、platform stubにより、同名でも到達条件が異なります。Cycle 2のparity checkerはheader、Rust extern/export、native definitionを抽出し、単純な差集合ではなく`declared-only`、`defined-only`、`feature-unreachable`へ分類します。

説明可能な差分はallowlistへ置きますが、各entryは理由、owner、期限、再開条件を持ちます。期限なしの「既知差分」は新しいdriftを永久に隠すため認めません。現行hostではdeclared-only 2、defined-only 301、feature-unreachable 12が分類済みで、unexplainedとstaleは0です。この大きいdefined-only数は即削除対象を意味するわけではなく、backendが利用しないruntime surfaceも同じarchiveにあることを示します。

ORC entryの構造検査はbackend verificationの次にあるconsumer-side ABI gateです。LLVM moduleとしてvalidでも、executionが`extern "C" fn(i32, *mut c_void) -> i32`相当としてcastするentryが別signatureなら安全ではありません。したがってbackend module verification、ABI inventory、execution entry validationは重複ではなく、IR構造、repository surface、実呼出型という別の契約を守る三層です。

### 12.12 walkthrough 82: Windows output pathを`/Fe:`へする

`C:\temp\result.exe`は一つの`/Fe:C:\temp\result.exe` argumentになります。shell command文字列を組み立てず`Command`へ`OsString`を渡すため、空白を含むpathのquote規則をshellへ委ねずに済みます。testはpcre2 libraryも含むことを確認しますが、VCPKGの実在やABI versionまでは確認しません。

### 12.13 temporary objectのcleanup

`link_with_runtime`はtimestampを使うtemporary object名を作り、成功/失敗にかかわらず最後に`remove_file`を試します。cleanup errorは無視するため、primary compile/link resultを保てる一方、fileが残る可能性はあります。process id/randomnessを含まないtimestampだけの衝突可能性、system tempのsecurity、debug時のartifact保持は改善余地として分けて扱います。

### 12.14 runtime linkとV10 orchestrationの境界

このmoduleはcommand生成と同期実行を提供しますが、cache key、transactional publish、timeout/signal正規化、engine outcomeはV10のexecution crateが所有します。直接`link_with_runtime`を呼んでも、V10と同じ完全な監督が自動的に得られるわけではありません。重複するprocess logicを統合する変更は可能ですが、public APIとtest範囲を確認して行います。

## 13　テストを層ごとの保証として読む

### 13.1 2026年8月10日の全suite再実行

本巻の執筆中に次を実行しました。

```console
cargo test --manifest-path compiler/backend/llvm/Cargo.toml -- --nocapture
```

終了codeは0でした。library unitは110件中108 pass、2 ignoredでした。CLI integrationは21 pass、public boundaryは3 pass、plugin metadata passthroughは4 passでした。doc testは103件中101 pass、2 ignoredでした。したがって実行されたpassは合計237件です。ignored 4件はlibraryのMIR path dump 2件とbridge metadataの準備fixtureを要するdoc example 2件で、成功には数えません。

この件数は以前の調査packetに記録された108 unitと差があります。現行sourceではunit総数が110へ増えた一方、passは引き続き108です。計画書は過去の数字を転記せず、今回の実測をcurrent evidenceとして使います。

### 13.2 unit testが得意なこと

unit testは一つのhelperや局所不変条件を高速に固定します。data layoutのaddress space fallback、tuple末尾padding、Wasm pointer幅、unstable属性の厳密parse、variadic flag、link argument順、diagnostic field、register constraintなどです。失敗時に原因へ近いですが、MIR fileからCLI outputまで同じ経路を通るとは限りません。

codegen unit testの多くが`*_recovery_records_publish_blocking_diagnostic`という名前を持つことは設計の中心を示します。numeric zero、empty string、missing capture/guard/body、unsupported call arg/callee/collection/record、typed poisonなど、fallback値の存在だけでtestを終えず、blocking diagnosticを必須にします。

<!-- walkthrough -->
### 13.3 walkthrough 83: typed poison testを変更の警報として使う

新しいMIR typeを暫定zeroへlowerする変更を入れたとき、IR snapshotだけ更新してunit testを通そうとしてはいけません。既存testはrecovery sinkにstable diagnosticが入り、snapshot publishがfalseになることを期待します。正式supportを完成させるなら、zero pathを消し正しいvalueを作り、対応testを成功値のbehavior testへ置換します。

### 13.4 CLI testが固定する三種類の出口

CLI integrationはtemporary MIR fileとoutput pathを使い、process status、stderr、fileの有無、IR contentを確認します。valid MIRはexit 0でIRあり、schema/envelope/payload契約違反はexit 2でIRなし、lowering/verification failureはexit 1で通常はIRなし（emit-on-errorのときだけmarked IRあり）です。この三分類はlibrary unitだけでは保証できないpublic behaviorです。

function、pattern、effect handler、extern/native、conductor/plugin/debug envelopeのinvalid caseを別testにしているため、あるpreflight refactorが別envelopeを寛容にしてしまう事故を検出できます。test名が一件でも、table/loopで複数invalid fixtureを試すことがあるので、件数とcase数を同一視しません。

<!-- walkthrough -->
### 13.5 walkthrough 84: valid MIR testの限界を明示する

`valid_mir_exits_zero_and_writes_ir`は最小functionがsnapshotを通りIR fileになることを保証します。生成executableの実行、全builtin symbol解決、最適化後behaviorまでは保証しません。成功test一件を「LLVM backend完成」と読むのではなく、wire→publishの代表happy pathと読みます。

### 13.6 public boundary testは内部refactor耐性を見る

`backend_public_boundary.rs`は外部crateとして公開APIを使い、checked-in LLVM goldenと代表literal loweringを比較し、runtime symbol/native feature contractがfacadeから見えることを確認します。内部moduleを移動してもpublic use pathが保たれるか、line ending以外を過剰normalizeせずgolden差分を検出できるかが対象です。

golden testは強いですが、期待fileも同時に誤更新すれば意味を失います。差分レビューでは「なぜIRが変わったか」をMIR、target、ABI、diagnosticの観点で説明し、format変更と意味変更を分けます。

### 13.7 plugin metadata testは非責務を保証する

4件のplugin testはpassthrough keyにroute/policyが含まれ、bootstrap payloadがruntime callをemitし、plugin class/profile/policy metadata値だけでbackend verdictが変わらないことを確認します。これはsecurity policyを無視するtestではありません。最終policy判定はruntimeにあり、backendが値を捨てたり独自判定したりしないという責務分担のtestです。

<!-- walkthrough -->
### 13.8 walkthrough 85: policy metadata値を変えてIR verdictを比較する

同じ計算MIRでplugin policy metadataだけを変えた二入力をbackendへ渡します。両方のcodegen/verification結果はその値だけではpass/failを変えず、metadata outputには違いが残ります。execution時にはruntimeがcurrent policyで片方を拒否しえます。backend testのpassはplugin実行許可を意味しません。

### 13.9 external tool条件付きtestを読む

Wasm linkable moduleやnative inline asm/LLVM実行testは、必要なLLVM tool、target registration、host architectureがなければ早期returnする場合があります。Rust test harness上は`ok`と表示されても、重いbranchが実行されたとは限りません。test sourceのguardを読み、CI environment matrixや別reportで実行条件を確認します。

今回の21 CLI testが全passでも、外部LLVM 19 toolchainを用いた全targetのcompile/link/runを証明しません。とりわけ現在のdefault buildでは`native-unstable` featureが無効であり、正しいannotationも拒否するtestが中心になります。feature付きsuiteは別commandと環境証拠が必要です。

### 13.10 doc testはAPI例のcompile契約である

101 passのdoc testはpublic typeとmethodの例が現行APIでcompile/runできることを広く確認します。一方、多くの例はconstructしてfieldを見るだけで、semantic behaviorを深く検証しません。`no_run`は外部tool/runtimeを起動せずcompileだけを行い、`ignore`は実行されません。doc test数をbehavior coverageへ換算しません。

```mermaid
flowchart TB
  U["unit: local invariants"] --> C["CLI: public exit/artifact"]
  P["public boundary/golden"] --> C
  M["metadata responsibility"] --> C
  C --> X["external LLVM/link/run conditions"]
  X --> E["end-to-end evidence"]
```

### 13.11 test failureを読む順序

まずfailureがunit、CLI、golden、doc、external conditionalのどの層かを見ます。次にschema exit 2、publish exit 1、tool/link failure、behavior mismatchを分類します。IR diffならmodule header、declaration/global、function signature、CFG/phi、call ABI、metadataの順で比較します。複数testが一斉に落ちた場合、共通のtarget layout、route registry、snapshot publish flagから調べます。

## 14　一つのmoduleを入口から公開まで追う

### 14.1 case study A: `classify`をLinux x86_64へlowerする

frontendはcurrent schema header、module、function classify、parameter x、typed expr graph、match planを持つMIR JSONを出します。CLIはtarget `x86_64-unknown-linux-gnu`を`Triple::LinuxGNU`へ変換し、O2を選びます。integrationはheader、function envelope、identifier/literal/pattern payloadを検査し、`MirModuleSpec`へ変換します。

target builderはLinux specから64 bit pointer data layout、System V ABI、CPU/featuresを得ます。type mappingはIntをi64、Bool conditionをi1相当、function returnをi64へ対応付けます。codegen contextはfunction signature mapへ`classify(i64)->i64`を登録し、constructor/runtime declarationの共有tableを準備します。

entry builderはx parameterをimmutable scalar bindingへ置きます。比較`x > 0`はi64 signed greater-thanからi1を作ります。thenでadd、elseで0、mergeでi64 phiを作りyへ束縛します。matchはyを一度固定し、literal 0のpattern compare、binding nのfallback armを作ります。arm body 10とmul結果を二つ目のphiへ集め、ret i64します。

lowering diagnosticが空ならModuleIrへ進みます。Verifierはfunction非空、data layoutあり、function layout有効、native constructなしを確認し、target/auditを記録します。snapshotは`passed=true`となり、renderがmodule ID、triple、layout、function IRを出します。CLIはfileを書き、exit 0になります。この時点でLLVM IR公開までは確認できますが、object/link/runは別操作です。

<!-- walkthrough -->
### 14.2 walkthrough 86: case Aで不変条件を逆算する

出力が誤る地点を逆向きに見ます。ret値が誤るならmatch phi incomingとlabel、乗算operand、n bindingを確認します。yが誤るなら最初のif phiとcomparison predicateを確認します。target headerが誤るならCLI parse、TargetSpec、DataLayoutSpecを見ます。IR file自体がないならstderr codeでschema exit 2かpublish exit 1かを分けます。この逆向き読解は26,000行のcodegenから無関係なbuiltin helperを読む時間を減らします。

### 14.3 case study B: Wasm32で文字列を表示する

MIRにString literalとprintln typed API callがあります。targetはWasm32 unknownとします。integrationはtyped `StdApiId`を保持し、source spellingに依存せずbuiltin routeへ渡します。target layoutはpointer/lengthを32 bitにし、string globalと`{ptr, i32}` valueを作ります。println loweringはWasm private ABIに適したwrapper/runtime symbolへ向けます。

Verifierはdeclaration symbolをruntime target registryで分類します。PortableCoreなら許可し、native-only printlnや未分類symbolならblocking target diagnosticにします。native C main wrapper、argc/argv、libc依存が混ざっていないこともCLI testのprivate reactor契約で確認します。snapshot pass後も、V10のCore Wasm surface validatorとtoolchain stageが最終artifactを検査します。

<!-- walkthrough -->
### 14.4 walkthrough 87: case Bでhost pointer幅混入を見つける

IRのString typeが`{ptr, i64}`なら、まず`TypeMappingContext`がtarget data layoutから作られたかを見ます。literal helperだけi64をhard-codeした可能性もあるので、global constructとruntime declarationのlength型を比較します。headerだけ32 bitでbody callがi64ならLLVM verifierが通る署名を共に誤って作る可能性があり、behavior/ABI testが必要になります。

### 14.5 case study C: unknown exprを複数診断する

current schema内でbackend未対応のexprが二関数にあるとします。integrationが既知wire kindとして受理した後、codegenは各functionでexpected typeのfallbackを作り、function/expr id/spanを持つdiagnosticを共有sinkへ追加します。残りのIRを生成し、Verifierが二件を外向きdiagnosticへ変えます。

snapshotはfunction IRを持っていてもpassed falseです。default CLIはfileを書かずexit 1になります。emit-on-errorならfailure markerと二codeを含むIRを出します。利用者は一回で二箇所を直せますが、build systemはexit 1を見てartifactをcache/publishしません。これがrecoveryとfail-closedを両立する全体設計です。

<!-- walkthrough -->
### 14.6 walkthrough 88: case Cでdiagnosticが一件しか出ない原因を追う

最初のfunctionでRust `Err`を早期returnしていないか、shared sinkがbuilder clone間で同じ`Rc<RefCell<Vec<_>>>`を参照しているか、ModuleIrへ全件drainされるかを確認します。後のVerifierがcodeでdeduplicateしているなら、function/expr座標をkeyへ含めるべきか検討します。複数診断性を守るにはvalue recoveryだけでなくsink ownershipが重要です。

### 14.7 case study D: inline LLVM arithmeticをnativeで許可する

MIRはinline LLVM expr、typed input/output contract、`unstable:llvm_ir` annotationを持ちます。compilerは`native-unstable` feature付きでbuildされ、targetはhost nativeとします。integrationはannotationのexact kind、重複、payload、operand/result schemaを検査します。codegenはinputをexpected LLVM型へ揃え、templateへ一度だけ挿入し、result SSAを外側のReml valueへ対応付けます。

Verifierはfeature/annotation status、operand mismatch、pointer address space、result取得、target constraintsを検査し、auditへtemplate hashやuseを記録します。CLIはLLVM 19 `opt`等のversionを確認し、external verifierへIRを渡します。すべて通って初めてIRを公開します。native codeが実際にlink/runする保証には、llc、runtime link、host behavior testがさらに必要です。

<!-- walkthrough -->

### 14.8 walkthrough 89: case Dでfeatureだけ有効にしても足りない

compile featureがonでもannotationがなければ拒否します。annotationがあってもresult typeが違えば拒否します。internal検査が通ってもLLVM verifierが不正instructionを見つければ拒否します。三つのgateを一つのbooleanへ短絡すると、diagnosticが曖昧になり、将来どの責務を変更したか分からなくなります。

### 14.9 case study E: variadic FFI bridgeを計画する

extern `printf`のMIR宣言がC calling convention、fixed I32、return I32、variadicを持ちます。integrationはlegacy自由形式callを拒否し、shared extern envelopeから構造化signatureを作ります。FfiLoweringはtarget layoutでfixed argument/returnを計算し、stub planへextern名、triple、platform、arch、ABI、ownership、register save areaを入れます。

BridgeMetadataContextは一意のstub/thunk symbolを作り、snapshot/audit entryを残します。codegenが現状variadic FFIを完全実装せずpublish-blockingにする場合、planが作られたことをcall成功と誤認しません。unit testはvariadic bitとplan identityを保証し、実call ABIは別evidenceを要します。

<!-- walkthrough -->
### 14.10 walkthrough 90: case Eでplatform差を比較する

同じsignatureをLinuxとApple targetへlowerします。Linux planでは現行helper上register save areaがNoneとなり、AppleではGPR/vector領域が入ります。差はReml sourceからではなくtarget ABIから生じます。snapshot diffでtarget、ABI、area tagsを確認し、同じcache artifactを両targetで共有しません。

### 14.11 case study F: IRをLinux executableへlinkする

snapshot passのIRをfileへ書き、runtime pathを解決します。`llc -filetype=obj`がobjectを作ります。link commandはobject、Rust runtime、native runtime、forced Unicode symbol、output、libc/libmを並べます。linkerが未解決symbolを報告したら、IR declaration spelling、runtime archive export、archive順、target object formatを調べます。

成功後、一時objectは削除されます。実行結果のexit/stdout/stderr、timeout、cache publishはexecution orchestrationへ渡します。runtime link APIだけの成功をprogram test成功へ拡大しません。

<!-- walkthrough -->
### 14.12 walkthrough 91: case Fでundefined symbolを切り分ける

stderrのsymbolが`reml_*`なら、まずbuiltin/direct symbol registryとruntime export manifestを比較します。C++/platform symbolならsystem library/framework argumentを見ます。generated function symbolならname sanitization、visibility、wrapperを見ます。linkerを再実行する前に`nm`相当でarchiveの実symbolを確認するのが有効ですが、本巻の実測ではそこまで行っていません。

## 15　巨大な`codegen.rs`を迷わず読むための地図

### 15.1 行番号ではなくデータの姿で入口を選ぶ

`codegen.rs`は二万六千行を超え、上から読むとenum、表示、builder、function生成、制御lowering、builtin family、型推定、literal、patternが何度も現れます。これは単一algorithmではなく、MIR全surfaceをLLVMへ写す小さなtranslator群の集合です。調査対象を「どのsource expressionか」「値かcontrol flowか」「runtime callかnative fragmentか」「期待LLVM型は何か」の四問で絞ります。

たとえばrecord literalの値が誤るなら、入口は`emit_value_expr`からrecord literal helper、record layout collector、field pointer/value coercionです。matchでrecord patternが誤るなら、同じrecordでも`emit_pattern_cond`、`emit_record_field_expr`ではなくpattern field抽出、binding helperを読みます。名前にrecordが含まれる全functionを順に読む必要はありません。

```mermaid
flowchart TD
  Q["observed failure"] --> V{"value or CFG?"}
  V -->|value| K{"literal/local/aggregate/call"}
  V -->|CFG| F{"if/match/loop/cleanup"}
  K --> T["type hint + coercion + ABI"]
  F --> B["blocks + terminators + phi"]
  T --> D["decl/global/diagnostic"]
  B --> D
```

### 15.2 最上位の生成順

module generationは概ね次の情報依存を持ちます。最初に全functionからrecord layout、constructor名、function signature/return、module bindingを収集します。これらをshared contextへ置いてから各functionをbuildします。先に一つのfunctionを完全生成して後からregistryを更新すると、前のfunctionが後のfunctionやconstructorを知らないため、declarationやtagが入力順に依存してしまいます。

constructor registryが`BTreeSet`で候補名を集めてからtagを割り当てるのは、MIR JSONのfunction/arm traversal順によってtagが変わらないようにするためです。stable tagはpattern matchとconstructor生成だけでなく、golden、runtime interop、cache再現性にも影響します。built-in constructorとuser ADTが同名または類似名のときにtag namespaceをどう分けるかは、testが補います。

<!-- walkthrough -->
### 15.3 walkthrough 92: function順序を入れ替えてconstructor tagを比較する

同じconstructor集合を使う二つのmoduleで、function配列の順序だけを逆にします。registryがsorted集合から割り当てていれば、各constructor tagと生成IRの意味部分は同じになります。traversal時のcounterで割り当てているならtagが変わります。diffに変化が出たら、`collect_ctor_registry`、nested literal/pattern name collection、builtin constructor除外を調べます。

### 15.4 `LlvmSharedContext`とfunction builderのclone

shared contextはtype mapping、string pool、module declarations、record layout、module binding、constructor registry、function signatures、inline lambda output、diagnostic sinkを`Rc`で共有します。`spawn_builder`はfunctionごとのcounter、scope、parameter type、recursive binding stateを新しくし、module-wide stateをcloneした`Rc`で共有します。

この区別を誤ると二種類のbugになります。counterやscopeを全functionで共有すると、名前は一意でも前のfunctionのlocalが後のfunctionから見えてしまいます。反対にdeclaration/string pool/diagnostic sinkを深いcloneにすると、各functionでの追加が最終moduleへ集まりません。fieldごとに「function-localかmodule-sharedか」を読みます。

<!-- walkthrough -->
### 15.5 walkthrough 93: 第二functionのdiagnosticを失わない

二つのbuilderが同じ`Rc<RefCell<Vec<LoweringDiagnostic>>>`を持てば、どちらのrecoveryもmodule sinkへ残ります。`Vec`を値cloneすると各builderのprivate copyへ入り、最終contextが空のままになります。Rustのcloneが内容複製か参照count増加かは型で違うため、`.clone()`という表記だけで判断しません。

### 15.6 expression mapはID graphを木に戻す索引である

MIRではexprがIDで相互参照しており、function body、statement、call arg、match armがIDを持ちます。codegenは`HashMap<MirExprId, &MirExpr>`を作り、再帰helperがIDからnodeを引きます。ID missingは単なる`None`ではなく、frontend/integration contractの破損かpartial recoveryです。missing body/guard/capture用のdiagnostic testがあるのはこのためです。

再帰処理にはcycleの可能性もあります。通常のexpr graphは意図した再帰をlambda/rec cellとして表し、構造参照cycleを持たないはずですが、collection helperにはvisited setを使う箇所があります。untrusted/破損MIRを入口で検査し、codegenのrecursive walkでstack overflowを起こさない責務分担を確認します。

<!-- walkthrough -->
### 15.7 walkthrough 94: missing guardをfalseへしても公開しない

match armがguard IDを持つのにexpr mapにnodeがない場合、CFGを継続するためにfalse conditionを置けば次のarmを読めます。しかし、本来guardがtrueになる入力を失うため、blocking recovery diagnosticが必要です。guardなしとしてtrueにするよりfalseにする方が安全そうに見えても、どちらもsource semanticsではありません。

### 15.8 type hintの三つの出所

値のLLVM型は、MIR exprの`ty` token、function signature/return registry、literal/operation固有の既知型から得ます。`infer_expr_type_hint`はnested expressionを見てsource typeを推測し、`map_type_token_to_llvm`がtokenをtarget-specific spellingへ変換します。callはcallee registryまたはbuiltin routeからreturn型を得ます。

これらが食い違ったとき、便利そうな方を無言で選びません。frontend確定型が最優先であるべき箇所、ABI registryが優先する外部call、literal自身が形を決めるcompositeなど文脈が違います。expected/actual診断を残し、型契約の出所をaudit/debugできるとよいです。

### 15.9 scalar familyのlowering

integerはbase/幅/sign情報をMIR scalar literalから読みますが、Remlの通常Intはi64へ正規化されます。boolはLLVM branchではi1とし、runtime storage/APIが別幅を要求する場合に変換します。charはUnicode scalar値を整数表現へ変換し、不正surrogateや複数scalarのstringをcharとして受け入れません。floatはf64、Unitは文脈依存のvoid/null placeholderとなります。

arithmeticは型ごとにopcodeが異なります。integerの`add/sub/mul/sdiv/srem`とfloatingの`fadd/fsub/fmul/fdiv/frem`は、operator spellingだけで選びません。比較でもsigned/unsignedやfloatingのordered/unorderedによってpredicateが異なります。division by zeroやoverflow semanticsをruntime check、LLVM flag、language specificationのどこで担うかを確認します。

<!-- walkthrough -->
### 15.10 walkthrough 95: integer divisionにzero guardを入れる

`x / y`でlanguageがzero divisionをpanicと定めるなら、直接`sdiv`だけをemitするとLLVM undefined behaviorまたはtrapの分類が変わります。実装のbinary loweringが`/`と`%`を特別扱いする箇所で、zero compare、panic block、normal operation blockを探します。propagate/deferを含むならpanic edgeへcleanupを接続する必要もあります。

### 15.11 array、set、mapの違い

fixed arrayは要素数が型に入り、LLVM aggregateまたはstorageへinline配置できます。dynamic collectionはruntime handle、length/capacity、tree/hash nodeなどを隠します。Setはtype mapping上opaque pointer、Map constructorはruntime symbolへ向きます。三者を「複数要素型」として同じliteral helperへまとめると、ownershipとlayoutを壊します。

array literalではelement型を決め、各elementを同型へcoerceし、index順に配置します。parse choiceのようにarray literalが特定builtinの入力構文として解釈されるspecial pathもあります。一般array値とDSL的arrayをcallee contextで分け、literal単体の見た目だけでrouteしません。

<!-- walkthrough -->
### 15.12 walkthrough 96: 空arrayの要素型をMIRから得る

要素が一つもなければ最初のelementから型推定できません。exprのtype tokenまたはexpected call parameterからelement型を得ます。情報がなければ`[0 x ?]`を任意のi64にせず、unknown type diagnosticを作ります。空文字列や空collectionのrecoveryをblockingにするunit testがこの穴を守ります。

### 15.13 tupleとrecordのidentity

tupleはpositionがidentity、recordはfield name/layout registryがidentityです。どちらもLLVM structになっても、tuple access `.0`とrecord access `.name`は別helperを通ります。structural recordはnominal type nameを持たないことがあり、integrationは`type_name`をoptionalとして許しつつfield keyを厳格に検査します。

record layoutをfield name sortでcanonicalにするtestがある一方、source evaluation orderはsource layoutに従う必要があります。field storage orderとfield expression評価順を一つのsortで同時に変えると、副作用順が変わります。`record_layouts`と`record_source_layouts`が分かれる理由をここに見ます。

<!-- walkthrough -->
### 15.14 walkthrough 97: record layoutをsortしても評価順を保つ

sourceに `{b: effect_b(), a: effect_a()}` と書かれており、canonical storageがa,b順であっても、言語がsource順評価ならeffect_bを先に呼びます。各field expressionをsource orderで評価して一時値に保持し、storage insertだけcanonical indexへ行います。IRの`insertvalue`順だけを見てcall順を誤解しません。

### 15.15 constructor registryの候補収集

constructor名はliteral、pattern、nested record/array、inline JSON nodeなど複数場所に現れます。collectorは大文字等のcandidate規則とbuiltin除外を使い、nested nodeを再帰的に調べます。見落とすとconstruct側がfallback tag、match側が別tagを使います。余分に拾うとtag番号がずれる可能性があるため、候補規則もABIの一部です。

text pattern constructor tagがuser ADTと干渉しないtest、nested constructor patternがchild tagも検査するtestは、平坦なtop-level happy pathより重要です。nested payloadをopaque pointerで扱う場合も、同名constructorを別armから誤再利用しない局所identityが要ります。

<!-- walkthrough -->
### 15.16 walkthrough 98: nested constructorを二段検査する

pattern `Some(Ok(n))`では外tag Someを確認してpayloadを得てから、内tag Okを確認してnを束縛します。外tagだけで成功扱いすると`Some(Err(e))`もarmへ入ってしまいます。unit test名`nested_constructor_pattern_checks_child_constructor_tag`はこの二段性を固定します。

### 15.17 identifier解決の優先順位

identifierはlocal scope、parameter、recursive binding、module binding、defined function、constructor、builtin/direct APIなど複数のnamespaceへ向きます。優先順位を誤ると、local shadowingが効かない、constructorをfunctionとして呼ぶ、module bindingがsource spellingで解決されるといった問題になります。integrationがtyped qualified callとmodule binding metadataを渡すのは、backendの文字列heuristicを減らすためです。

emojiやUnicode identifierはLLVM symbolとしてquote/sanitizeが必要で、debug/source nameはoriginalを保ちます。integration testがemoji identifierのIRを確認するのは見た目の問題だけではなく、parserからbackendまでidentityを落とさない境界を確かめるためです。

<!-- walkthrough -->

### 15.18 walkthrough 99: localがbuiltin名をshadowする

local binding名が`println`でも、callee exprがlocal function valueを指すならtyped identityに従いlocalを呼びます。source spellingが`println`というだけでBuiltinCallKindへ送るとshadowingを破ります。逆にcanonical StdApiIdが与えられたcallはalias spellingでもbuiltinへ解決します。unit test群がsource spellingに依存しないことを確認します。

### 15.19 direct callとindirect call

defined function symbolが静的に分かればdirect `call @symbol`を作り、signature registryで引数/returnを検査します。lambda/closure/function valueならfunction pointerを通すindirect callとなり、calling conventionとenvironment parameterを含む型が必要です。LLVM opaque pointer下でも、opaque pointerを通じたcallではfunction typeがcall instruction側に必要になります。

unsupported callee recovery testは、callee identityが取れないときにnull function pointerを呼んでruntime crashさせず、blocking diagnosticとfallback valueを作ることを要求します。call instruction自体をemitしないことも重要です。

### 15.20 recursionとrec cell

再帰関数はmodule symbolとして直接自己callできる場合と、local recursive parser/lambdaのようにself-reference cellを要する場合があります。builderは`rec_binding_name`、`rec_cell_operand`、`rec_cell_in_use`、inline overrideをfunction-local stateとして持ちます。再帰cellを使わなかった場合に不要なruntime allocationを出さず、使った場合は初期化前参照を避けます。

<!-- walkthrough -->
### 15.21 walkthrough 100: recursive parser constructorをtyped routeで呼ぶ

`std.parse.recursive`はdirect native symbol registryへ解決され、rule callbackを包むcell/wrapperを作ります。source名の再帰localと標準API identityを分け、generated inline symbolをstableにします。再帰cellのpointer型、callback署名、runtime ownershipの三つが合わなければ、parse開始前にcrashし得ます。

### 15.22 effect handlerとresume

effect handlerは通常call/returnだけでなく、perform siteからhandler entryへ制御を移し、continuationをresumeする表現を持ちます。integrationはhandler declaration/entry/parameter envelopeを検査し、codegenはhandler function、target function、resume stubを生成します。effect blockを未知TODOへ落とさないtestと、resume/returnがfallbackしないIR testがあります。

本巻ではeffect semantics全体を再説明しないが、backend上はgenerated function familyとcontrol transfer ABIとして読みます。continuation payload、handler parameter、return clauseの型が一致すること、およびresumeが一回/複数回可能かという契約をruntimeと共有します。

<!-- walkthrough -->
### 15.23 walkthrough 101: handler returnを通常function returnと分ける

handlerのreturn clauseはhandled computationの正常完了を包みます。現在のgenerated handler function自体から即returnするだけでは、outer continuationへ正しい値を返せない場合があります。MIR handler planが示すtarget symbolとwrapperを追い、resume stub/return pathがどのABIへ合流するかを見ます。

### 15.24 並行処理とruntime operation ID

async sleep、timeout、cancel tokenなどはpublic standard API IDとinternal runtime call IDが別namespaceにあります。unit testはtyped IDで分離されることを確認します。同じ表示名や近い数値をstring matchすると、public policy/checkを経るcallとcompiler内部primitiveを混同します。

task runtime callを一つemitしただけで並行処理の意味が完成したとはしません。scopeの出口での待合せ、suspension point、capture lifetime、cancellation、panic propagationはruntime/後続分冊との境界です。

### 15.25 debug markerとIR commentの役割

生成IRには差分説明やnative source対応のcommentが含まれます。commentはLLVM semanticsを変えないが、test/goldenとfailure markerが依存します。formatだけ変える場合もpublic diagnostic toolがmarkerをparseしていないか検索します。`llvm_source_marker`はexternal stderrのline番号から直前の`; reml.native`を探すため、marker位置と一行形式に意味があります。

### 15.26 `describe`系と本物のIRを区別する

`BasicBlock::describe`、`BackendFunctionRecord.branch_plans`、`LoweredFfiCall::describe`は人間向けsnapshotであり、その文字列自体がLLVMへ渡るとは限りません。`LlvmInstr::describe`と`LlvmFunction::describe`はIR renderingへ近いです。検索で同じ語が出ても、観測用logを直しただけでは実行IRが変わるとは限りません。変更後はどのcollectionが`render_module_ir`へ入るかを追います。

### 15.27 performance最適化を入れる前の基準

builderは多くのString、Vec、HashMap、Rc<RefCell>を使うため、大規模moduleでallocation costが出ます。しかし最初にprofileし、正しさの観測面を失わない変更を選びます。たとえばIR textを逐次streamするとmemoryは減るが、後からdebug metadataを挿入してVerifierへ構造を渡す設計を変えることになります。declaration dedupやstring pool canonicalizationは性能と決定性の双方へ効きます。

並列function codegenは魅力的だが、shared `Rc<RefCell>`はthread-safeでなく、constructor/declaration orderも決定的にmergeする必要があります。`Arc<Mutex>`へ機械的に置換するより、read-only registryを先に確定し、function-local resultを並列生成し、sorted reduceでmodule stateを統合する設計が考えられます。

<!-- walkthrough -->

### 15.28 walkthrough 102: function並列化で診断順を安定させる

各functionがlocal diagnostic Vecを返し、最終的にMIR function orderまたはfunction name/expr idでsortして結合します。thread完了順でappendすると同じ入力のstderr/goldenが揺れます。declarationとglobalもcanonical keyでmergeし、signature conflictはdedupではなくerrorにします。

## 16　症状からsourceへ逆引きする診断レシピ

### 16.1 最初にartifact段階を確定する

「backendが動かない」という報告だけでcodegenを開きません。MIR fileができたか、backendがexit 2/1/0のどれか、`.ll`があるか、`llc`がobjectを作ったか、linkerがexecutableを作ったか、programが起動したかを順に確認します。一番手前で欠けたartifactが、調査開始点です。

MIRなしならfrontend/V08以前、exit 2ならintegration wire gate、exit 1ならlowering/verification/tool gate、exit 0だがIR不正ならrender/output pathまたは検査漏れ、objectなしならllc、executableなしならruntime discovery/link、実行behavior不正ならABI/runtime/semantic loweringを疑います。後段errorが前段artifactの誤りから生じることはあるが、段階分類で探索範囲を狭められます。

### 16.2 case 1: `backend.mir.schema_version.unsupported`

stderrにrequested/current versionがあるかを確認します。frontend binaryとbackend binaryが同じrepository revision/build artifactか、fixtureが手書きでversionを固定していないかを見ます。integrationのheader typeとcontractsのcurrent constantを比較します。backendをfuture schemaへ一時的に寛容化するのではなく、新schemaのvariant/envelope差を読み、projectionを更新してからsupport versionを上げます。

versionだけ書き換えて再実行する方法は、調査用にも注意が要ります。payloadが本当に旧schema互換なら境界の次のerrorを見られるが、成功したとしてもschema互換性を証明しません。正式なmigration toolかfrontend再生成を使います。

### 16.3 case 2: envelope errorが一件ずつしか出ない

preflight functionがfail-fastの`?`を使うか、複数ownerを走査してstable codeをcollectするかを見ます。CLI testにはfunction/pattern/effect/extern/conductor等の複数invalid shapeを一度に試すものがあります。利用者へ全errorを返す契約なら、header/versionのように以後解釈不能なerrorだけ早期returnし、独立fieldのshape errorは収集する設計にします。

ただし壊れた親objectの子fieldを無理に読むとnoiseが増えます。function name欠落ならplaceholder owner名を使うか、そのfunction内の子検査を止め、次functionへ進みます。複数診断は「可能な限り多く」ではなく「信頼できる独立な問題を多く」です。

### 16.4 case 3: exit 1だがlowering diagnosticが見えない

Verifierのtarget/LLVM/native diagnosticかもしれません。stderrのstable codeとsnapshot `diagnostics`、`lowering_diagnostics`を分けて見ます。lowering sinkが空で`passed=false`ならtarget report、empty/layout、Wasm external、intrinsic/unstable、inline constraintを調べます。外部LLVM gateならtool stderrとnative markerがあります。

CLI renderingがdiagnostic categoryを落としている可能性もあります。libraryで`generate_snapshot_from_mir_json`を呼びpretty JSONを保存し、CLI stderrと比較します。内部snapshotにあるならpresentation問題、内部にもないならverification collection問題です。

### 16.5 case 4: `emit-on-error`のIRがLLVM parserでさらに壊れる

recoveryは型の合う値を目指すが、backend bugがあるとdebug IR自体がparse不能になり得ます。最初のLLVM error lineへ行き、直前の`reml.native` marker、function、block、instructionを特定します。blockにterminatorが二つ、phi incoming labelがpredecessorでない、operand型不一致、undefined temporary、duplicate declarationを順に見ます。

recovery diagnosticが既にあるからdebug IRの構造まで保証不要、とはしない方が調査性は高いです。ただし「debug IRがLLVM verifierを通る」を絶対条件にすると、未知constructからtyped recoveryを作れない場面で複数診断を失います。目標と必須gateを文書化します。

### 16.6 case 5: phi nodeのincomingが足りない

merge blockへ入るpredecessorをCFGから列挙し、phiのlabel集合と比較します。正常branch、nested merge、cleanup後のblock、guard successなど、値を計算した元のblockと直接のpredecessorが異なる場合があります。panic/return/propagateのようにmergeへ到達しないblockは除外します。

helperが返す`(value, label)`のlabelを確認します。branch内部にcoercion blockを追加したのに、古いbody labelをphi sourceへ返していないかを見ます。LLVMのerrorが「PHI node entries do not match predecessors」なら、値の型だけでなくlabel集合の問題です。

<!-- walkthrough -->
### 16.7 walkthrough 103: nested ifのinner mergeをouter phiへ渡す

outer thenがinner ifなら、outer mergeへ直接branchするのはinner merge blockです。outer phiのincomingはinner then/elseではなく`[inner_phi, inner_merge]`になります。`lower_operand_expr_to_phi_blocks`がwrapper/merge labelを返す箇所を追い、二つのinner branch値をouterへ直接追加していないか確認します。

### 16.8 case 6: dominance error

LLVMが「instruction does not dominate all uses」と報告する場合、temporaryを定義したblockを通らない経路でuseしています。branchの片方だけで作ったvalueをmerge後にphiなしで使った場合、loop bodyのvalueをheaderで初期incomingなしに使った場合、guard/binding blockのlocalを次のarmから参照した場合などの可能性があります。

scope mapにoperandが存在することとCFG dominanceは別です。Rust builderのscope clone上で値が見えても、LLVMのexecution pathで定義済みとは限りません。値環境へ「定義block」情報を持たせるか、control-flow merge helperだけが外へ値を返す規則を守ります。

### 16.9 case 7: recordの同型fieldが入れ替わる

LLVM verifierはi64 field同士の交換を検出できません。MIRのrecord fields、`record_source_layouts`、canonical `record_layouts`、construct時のindex、access/pattern時のindexを比較します。goldenにfield名のcommentがあれば利用し、behavior testでは各fieldへ異なるsentinel値を入れます。

すべて0や同値のfixtureはこのbugを隠します。`a=11, b=22`をconstructし、accessとpatternの両方を試します。sourceの記述順も逆にしたcaseを加え、評価順によるside effectとstorage layoutを別々に検証します。

### 16.10 case 8: constructor matchが特定function順で壊れる

tag registryの収集順依存を疑います。同じconstructor集合でfunction/arm順をshuffleし、snapshot tagを比較します。nested inline literal collectorが一部の形を見落とすと、順序によって後からcandidateが追加されます。registryをcodegen前の全module scanで凍結し、生成中に新しいtagを割り当てません。

同名constructorが異なるnominal typeに存在できるなら、nameだけをkeyとするglobal registry自体が不十分です。qualified type identityをkeyにするか、frontendがcanonical constructor IDを渡す設計が必要になります。現在のsource/testがどの制約を置いているかを先に確認します。

### 16.11 case 9: nativeでは動くがWasmでexternal symbol error

diagnostic extensionのsymbolとruntime target classを調べます。builtin routeがnative direct symbolを選んだのか、portable wrapperが未登録なのか、未使用のdeclarationをVerifierが参照済みと誤判定したのかを切り分けます。generated IR内のcallを検索し、declarationだけか実参照かを確認します。

解決策はsymbolをallowlistへ足すこととは限りません。runtime implementationがWasm-compatibleでなければ、portable polyfill、WASI import、compile-time rejectionのいずれかを設計します。名前だけallowするとlink/instantiateで後から失敗します。

### 16.12 case 10: target tripleはWasmだがlengthがi64

IR headerのdata layout、`TypeMappingContext::target_sized_integer_type`、String/ParseResult layout、runtime declaration、wrapperのflatten/liftを順に比較します。target machine builderで`with_triple`によりtripleだけを変更し、data layoutを旧Linuxのまま残している使い方も疑います。`for_triple`はbundleを作りますが、`with_triple`単体が他のfieldを自動で再設定するかどうかはsourceで確認する必要があります。

public builderが矛盾状態を許すなら、`build()`時のvalidation、または`with_triple`がspec全体を更新する設計を検討します。ただしcustom layoutを意図的に指定する利用者との互換性があるため、変更にはAPI policyを要します。

### 16.13 case 11: link時だけduplicate symbol

IR内のduplicate definition、Rust staticlibとnative archiveの同一object、forced symbol、wrapper/public entryの重複を切り分けます。まずlink commandのarchive順と実pathを出力し、各archiveのsymbol tableを調べます。runtimeのcommentにRust archiveを先行させて重複を回避する意図が示されているため、順序変更が入っていないか確認します。

declarationの重複はLLVM段階で見つかることが多いですが、同名のdefinitionが別archiveにある問題はlink時だけ現れます。featureやbuild scriptによってRust staticlibへnative objectが同梱されるかが変わるなら、配布形態ごとのtest matrixが必要になります。

### 16.14 case 12: link commandは正しいがruntime libraryが古い

symbol missingまたはABI crashが、backend sourceではなくruntime revision mismatchから生じることがあります。RunConfigTarget/auditの`runtime_revision`、archiveのbuild metadata、compiler commitを比較します。finderはfileの存在しか確認しないため、同名の古いarchiveを`REML_RUNTIME_PATH`で指定するとそのまま選ばれます。

artifact manifestにruntime revision/hashを含め、link前にcompatibility checkする改善が考えられます。現行の保証が存在検査だけなら、本巻でもversion整合を保証しているとは書きません。

### 16.15 case 13: debug localが別SSA値を指す

最適化前のIRでlocal name、alloca/result、expr id attachmentを追います。debug insertionがalloca直後、SSA result直後、entry label直後のどこへ置かれるかをtest名から確認します。text parserがnested commaを誤ってsplitするとfunction parameterの対応がずれるため、struct/aggregate parameterのfixtureを見ます。

計算結果が正しく、debug表示だけ誤るなら、codegenのsemantic pathを先に書き換えません。修正範囲を`debug_metadata.rs`のlookup/sanitization/type normalizationへ限定し、metadataを除いたIRがbyte-identicalか確認します。

### 16.16 case 14: audit順序が毎回変わる

HashMap/HashSet iterationをそのままsnapshotへ出していないかを見ます。plugin metadata、feature/capability、declaration、constructor、bridge extrasをkeyでsortします。auditはsemantic setでも、golden/diff/cache inputに使うならcanonical orderが必要です。

要素をsortする際、link argumentやsource evaluation orderのように順序に意味を持つ配列までsortしてはいけません。集合と列を型/APIで区別します。`BTreeMap/BTreeSet`の利用箇所は決定性を意図している可能性が高いです。

### 16.17 case 15: testはpassだが外部toolが実行されていない

test sourceのavailability guard、PATH、`llvm_tool_has_registered_target`、feature cfg、host arch条件を見ます。logに実command/versionがあるか、単にearly returnしたかを確認します。必要なら明示的なrequired環境を持つCI jobを作り、skipをtest failureまたは別statusとして報告します。

今回の再実行記録では、CLI test名にWasm linkable/native behaviorが含まれていても、すべての外部branchの実行を個別logで証明していません。したがって読者は237 passを広いregression evidenceとしつつ、toolchain E2Eの独立した証拠を要求すべきです。

## 17　変更シナリオから同時修正範囲を導く

### 17.1 scenario A: 新しいscalar型`I128`を追加する

共有MIR type tokenと`RemlType`へI128を追加し、`parse_reml_type`、`TypeMappingContext::layout_of`でtarget alignmentを決めます。literal parse/format、arithmetic/comparison opcode、zero fallback、call arg/return mapping、debug type label、intrinsic signature renderingを更新します。FFIでI128を値渡しできるかはplatform ABI分類を確認し、未対応ならFFIだけblockingにします。

testにはnative/Wasm layout、literal golden、if phi、tuple padding、function boundary、unsupported FFIを含めます。単独のliteralが出力できたことで完成とせず、aggregate fieldとcall boundaryを試します。runtimeがI128 operationを必要とするならexport/ABIも同期します。

### 17.2 scenario B: 新しいtarget tripleを追加する

`Triple` enum、parse/display/platform/canonical arch、`TargetSpec`のCPU/features/data layout/ABI、run config mapping、target diagnostics、VerifierのWasm/native分類、inline asm register rules、FFI register area、runtime link platformを検討します。CLI `parse_target`とexecution target resolverも同期します。

object/link supportが未完成でもIR-only targetとして追加する選択はできます。その場合、どのAPIまでpassし、どこでstable unsupported errorにするかを明記します。tripleをenumへ足しただけで`Platform::Unknown`へ落ちる状態を「support」と呼びません。

<!-- walkthrough -->
### 17.3 walkthrough 104: RISC-V target追加の最小test matrix

canonical triple/data layout、pointer size、one scalar function IR、inline asm constraintの受理/拒否、native-only runtime symbol、llc target registration guard、link unsupported diagnosticを用意します。実linker/runtimeが整うまではIR generation passとlink rejectionを別testにします。hostでのRISC-V実行は未確認として残します。

### 17.4 scenario C: 新しいMIR expressionを追加する

contracts wire enum、schema/version方針、integration preflight/deserialize/projection、codegen valueまたはCFG path、type inference、debug expr mapping、diagnostic、snapshot/goldenを更新します。式がearly exitやnested controlを含むなら`emit_value_expr`へoperandとして押し込まず、block loweringとbranch kindを設計します。

unknown expr recovery testを正式なbehavior testへ変え、old backendがnew schemaをどう拒否するかも確認します。schema versionを上げないcompatible extensionなら、unknown variantのforward compatibility policyを明確にします。

### 17.5 scenario D: 新しいpatternを追加する

shared pattern envelopeとkind、integration validation/projection、summary、condition generation、binding collection/recursive binding、match plan、debug localを更新します。patternは「一致判定」と「成功時binding」を分け、guard、or pattern、nested aggregate、unknown recoveryを試します。

exhaustivenessはfrontendの責務であっても、backend missを正常なzeroとして扱いません。新patternがactive matcher callを伴うなら、target availabilityとside effectの一回性もtestします。

### 17.6 scenario E: builtin APIを追加する

canonical API manifest/IDを先に作り、generated routeを更新します。`BuiltinCallKind`、callee resolution、argument adaptation、return type inference、runtime declaration、Wasm target class、runtime exportを同期します。source spelling fallbackを加えず、alias/qualified pathでもtyped IDが同じrouteへ行くtestを書きます。

collection/string/callback/capabilityのどのABI familyか分類し、似たrepresentative helperを再利用します。pointer ownership、target-sized length、error/residual表現を明示します。runtime symbolがない状態でdeclarationだけ追加しません。

<!-- walkthrough -->
### 17.7 walkthrough 105: `std.text.byte_len`追加を追う

StdApiIdからBuiltinCallKindへ解決し、String `{ptr,len}`のlen fieldだけを返すなら、target-sized整数からReml Int i64へzero-extendするか、API自体がtarget-sized型を返すかを仕様で決めます。Wasm32でi32をそのままi64 function returnへ使わず、明示的な変換とtestを置きます。native/Wasm双方のgoldenを比較します。

### 17.8 scenario F: intrinsicを追加する

registry specへname、expected signature、required featureを追加し、attribute parseがexact nameを扱うか確認します。Supported時のdeclaration/call、Polyfill route、SignatureMismatch diagnostic、target feature testを用意します。LLVM version 19が認識するspelling/overload規則を公式LLVM仕様で確認する必要があります。

fast-mathやundefined behaviorに関わるintrinsicなら、source semanticsが許すflagだけを付けます。性能目的でNaN/overflow規則を黙って弱めません。

### 17.9 scenario G: FFI ownership policyを追加する

`FfiStubPlan`のownership、return wrap/release/RC adjustment、bridge metadata version、audit tags、codegen stub、runtime bridgeを更新します。metadata VERSIONを上げるか、optional fieldとして後方互換にするかを決めます。foreign allocationを解放するhandler symbolがtargetでlink可能か、Wasmでは拒否するかを検証します。

testではmetadata文字列だけでなく、success/failure pathのretain/release回数、null return、panic、callback lifetimeの検証を必要とします。現行unitのplan testより強いE2Eが必要な領域です。

### 17.10 scenario H: inline asm registerを追加する

target tripleごとのconstraint grammar、canonical register alias、reserved set、conflict、clobber、output writeback type/alignmentを更新します。compile featureとannotation gateは維持します。targetのLLVM backendが受理するconstraint spellingを外部tool testで確認します。

register名をallowlistへ足すだけでは、同じ物理registerのalias conflictを見逃します。AArch64 x/w/v、x86 full/subregister、stack/frame pointerの予約条件を整理します。

### 17.11 scenario I: debug metadataを改善する

MIR debug schema、expr id対応、parameter/local insertion、type metadata dedup、generated wrapper/lambda scopeを確認します。semantic IRからmetadataを除いた比較、`llvm-dwarfdump`/debugger等の外部検証、最適化level別locationを試します。text parser helperを変更するならnested aggregate/quoted identifier testを増やします。

### 17.12 scenario J: linker argumentを変更する

platformごとのargument order、archive symbol extraction、framework/system library、SDK/VCPKG discovery、path `OsString`、forced symbol、output spellingを確認します。command construction unit、実link smoke、runtime behaviorを分けます。macOSだけ直してLinux/Windows testを壊していないか、全suiteを回して確認します。

security上、environment overrideを使うcommand/pathはauditへ記録し、untrusted projectがcompiler processのenvを変更できる脅威modelを別途考えます。linker response fileやarbitrary flagの追加はauthority面積を広げます。

### 17.13 scenario K: `emit-on-error`をbuild systemへ統合する

debug artifactを通常のoutput path/cacheへ置かず、明示的なdebug directoryとnonzero statusを保ちます。manifestにpublishable false、diagnostic digest、compiler versionを記録します。後続のllc/linkを自動起動しません。IDEがIR previewを表示する用途と、build artifactをconsumerへ渡す用途を型/APIで分けます。

### 17.14 scenario L: LLVM tool invocationを共通process supervisorへ移す

V10のtimeout、signal、stdout/stderr drain、process group処理を再利用できる可能性があります。CLIの現行10ms poll/kill semantics、error code/marker、tool version gateを新APIへ写します。library APIがexecution crateへ依存してcycleを作らないかを確認し、lower-level process utilityへ抽出するかを設計します。

移行testではtimeout、nonzero、signal、大量のstderr、missing tool、wrong versionを比較します。error message wordingだけでなく、exit taxonomyとartifactの非公開を維持します。

## 18　設計上の緊張関係をsourceから考える

### 18.1 文字列IRと構造化IR

文字列IRは実装を始めやすいです。LLVM C++ APIへのlink依存を減らし、goldenで読みやすく、生成断片を直接確認できます。一方、型、dominance、address space、metadata attachmentをRust型で完全には保証できず、text parserや外部Verifierへ依存します。現行backendは`LlvmInstr`/`LlvmBlock`の構造と、render済みfragment/declaration文字列の中間にあります。

全面的にLLVM bindingへ移す選択も、全面的に独自typed IRを強化する選択もあります。前者はLLVM version coupling、unsafe FFI、build配布を増やします。後者はLLVM grammar/type systemの再実装面積を増やします。重要なのは「文字列だから悪い」「bindingだから安全」と短絡せず、どの不変条件をinternal type、Reml Verifier、external LLVMのどこで守るかを列挙することです。

### 18.2 fail-fastと複数診断

未知のschema/versionに対してはfail-fastが正しいです。意味を解釈できないからです。既知schema内の独立したloweringのunsupportedは、typed recoveryで複数診断を出せます。この二つを同じerror handling utilityへ統一すると、schemaを危険な形で回復するか、loweringを一件ずつしか報告しないかのどちらかになります。

境界を決める基準は「後続が信頼できる型とcontrol shapeを持つか」です。unknown scalar operationでもexpected return型が分かればzero recoveryを作れます。未知のpattern envelopeでbinding集合も分からなければ、wildcard recoveryは調査用に限り、publishを止めます。future schemaでkindの意味自体が変わりうるならcodegenへ入れません。

### 18.3 recovery valueとpoison

LLVM自身にもpoison/undefの概念があるが、Remlのtyped fallback `0`/`false`/`null`はそれと同じではありません。具体値を入れることで後続instructionをwell-typedにしやすい一方、誤って公開されると決定的だが間違ったbehaviorになります。LLVM poisonを使えばoptimizationで未定義的に広がり、debugしにくいです。現行は具体fallbackとblocking flagを組にします。

この設計ではpublish flagの伝播が最重要になります。sinkを落とす、diagnosticをwarningへ変える、snapshot constructionでfilterする変更が、fallbackそのものより危険です。testが「zeroが出た」ではなく「blocking diagnosticが出た」を見るのは、重点の置き方として正しいです。

### 18.4 frontendを信頼することとbackendで検査すること

frontendは型、exhaustiveness、schemaを正しく作るはずだが、backendはfile境界で別process/toolから入力を受けます。古いfrontend、手書きfixture、破損cache、将来versionが来るため、wire shapeを検査する必要があります。一方、型推論や全意味検査をbackendで再実装すると二重source of truthになります。

backend検査は、自己の安全な変換に必要なpreconditionと、LLVM/runtime ABI境界に集中します。function parameterにtype/spanがある、pattern kindが既知、call identityがtyped、result typeがoperandと合う、といった条件です。source-level name resolution ruleそのものを再判断しません。

### 18.5 target既定値とcustomizability

`TargetMachineBuilder`は整合するspec bundleを提供しつつ、triple、CPU、feature、reloc、code model、layout、ABIを個別に上書きできます。研究やcross toolchainには柔軟ですが、矛盾した構成も作れます。public APIをどうhardeningするかについては、builder fieldをprivateのままbuild validationを行う、unsafe/custom constructorを分ける、warning/auditを出す、といった選択肢があります。

CLIはoptionを絞り、矛盾面積を小さくします。一方、library利用者には大きな自由度があります。この差を文書化し、CLI testだけでpublic builderの全組合せが安全だとはみなしません。

### 18.6 opaque runtime handleと高水準最適化

String、Set、Map、parser、taskなどをopaque pointer/aggregateとしてruntimeへ委ねると、backendは内部layoutを知らないため、ABIが安定しやすいです。反面、要素のescape、alias、immutabilityをLLVMへ伝えにくく、inline/stack allocationなどの最適化が制限されます。

runtime handleへ`nonnull`、`noalias`、readonly等のattributeを付ければ性能が上がる可能性があるが、runtime ownershipと例外/null表現に対して真でなければmiscompileになります。attributeは願望ではなく証明済み契約として付けます。Verifier/auditとruntime testsで裏付けます。

### 18.7 SSA valueとstack slot

immutable scalarをSSA valueにするとIRが簡潔で、mem2reg前でも良いです。aggregate/pattern/writebackはstack slotが扱いやすいです。すべてallocaにすると実装は統一できるが、debug metadata、alignment、load/store、performanceが増えます。すべてSSAにするとmutable/reference/indirect ABIのphiが複雑になります。

現行`LocalBinding`がpointerとoptional value operandを併存させるのはpragmaticなhybridです。bug調査では「このlocalはどちらのmodeか」を最初に見ます。writeback helperがvalue-only localへstoreしようとするならstorage materializationが必要になります。

### 18.8 specialized control loweringとgeneric composition

`if`、match、propagate、deferの組合せごとに専用helperが増えるとcode量が膨らみます。generic CFG builderへ統合すれば重複を減らせるが、cleanup edge、phi label、early exitの微妙な差を抽象化しすぎる危険もあります。現行の多数の`lower_*_with_propagate_*`は、対応caseを明示する代わりに保守面積を増やしています。

改善案は、各式loweringが`ControlOutcome { normal: Option<ValueEdge>, exits: Vec<ExitEdge> }`のような構造を返し、block/defer layerがedgeへcleanupを写す設計です。ただし大規模rewriteはgoldenだけでなくbehavior、diagnostic、debug metadataを保つ必要があります。まず反復する不変条件をtestで固定してから抽象化します。

### 18.9 direct symbol tableとgenerated routing

generated numeric matchは高速で、canonical manifestから同期できるが、人間にはIDの意味が読みにくいです。手書きstring matchは読みやすいが、alias/typo/renameで不安定になります。生成fileにcanonical path commentを付け、generator sourceとstale checkを整えることで、両者の長所を得られます。

code reviewではgenerated fileだけでなく、manifestやgeneratorの変更も確認します。数値caseを手編集して次のgenerationで消える状態を避けます。testは代表canonical pathからIDを生成してrouteを確認し、magic numberをtestへ重複させません。

### 18.10 internal verifierと外部LLVMの重複

operand/result type mismatchをinternalで検査し、LLVM verifierも同じ問題を見つけることがあります。重複の価値はdiagnostic contextにあります。internalはMIR function/expr/span/expected source typeを知っており、外部はLLVMの全規則を正確に知っています。internal検査を削ると利用者はIR lineだけを受け取ることになり、外部検査を削ると未知のLLVM不変条件を見逃します。

両方のerrorを重ねてnoiseにしないため、internal blocking時にも外部toolを走らせるかどうかのpolicyを決めます。emit-on-error調査では外部errorも有用ですが、通常compileでは既知のinternal errorだけで止める方が速く明瞭かもしれません。現行CLIの実際の順序をtestで固定します。

### 18.11 auditの豊富さと機密性

target、path、toolchain、plugin metadata、native template hashは再現性に有用だが、絶対path、environment、外部symbol名が機密情報を含む場合があります。audit sinkを外部送信するならredaction policyが必要です。backendのsanitizeは改行等の構造保護であり、privacy redactionではありません。

hashだけにすれば内容を隠せますが、低entropy値には辞書攻撃が可能であり、path troubleshootingも難しくなります。local detailed auditとshared redacted auditを分け、field classificationをcontractに持つ設計が考えられます。

### 18.12 link convenienceとreproducibility

runtime finderのrepository候補、PATHのllc、xcrun SDK discovery、VCPKG_ROOTはlocal developmentを便利にします。一方、同じcommandでもmachineごとに違うtool/libraryを選び得ます。release buildではtoolchain/runtime hashをlockし、明示的なpath、version check、auditを必須にするmodeが望ましいです。

convenience fallbackを削除するだけでは開発体験が悪化します。profileでdevelopment/reproducibleを分け、後者ではmissing explicit inputをfail closedにします。V10のcache fingerprintへtool/runtime identityを含めることも同時に必要になります。

### 18.13 platform別link codeと共通化

Linux/macOS/Windowsのcommandは共通のobject/runtime/outputを持つが、argument grammar、system dependency、SDK discovery、symbol prefixが違います。共通builderで無理にflagを抽象化するとplatform-specific orderが見えにくくなります。重複を許して各branchを読みやすく保つ価値があります。

共通化するなら、意味levelの`LinkPlan { objects, archives_in_order, forced_symbols, system_dependencies, sdk }`を作り、platform rendererへ渡します。単なる`Vec<String>`のappend helper共通化より、監査とtestがしやすいです。

### 18.14 metadata versioning

bridge metadata VERSIONはconsumerがfield集合と意味を解釈する手掛かりです。field追加がoptionalで後方互換ならversionを維持できる場合もありますが、ownership semanticsやindex/spellingを変えるならversionを上げます。snapshotとaudit prefixで同じversionの意味を共有します。

debug metadataはLLVM schema/node形式にも依存します。compiler内部snapshot schemaとLLVM metadata versionを混同せず、consumerごとのcompatibility boundaryを定めます。

### 18.15 security boundaryとしてのnative construct

inline asm/LLVMはmemory、syscall、control flowを言語安全性の外から操作できます。annotationとcompile featureは意図しない利用を防ぐが、信頼できないsourceをfeature付きcompilerでcompile/runして安全になるsandboxではありません。target constraint/type verificationもmalicious semanticsを止めません。

execution側のisolation、symbol/capability policy、code review、配布compiler profileが必要です。本巻のpublish gateはcompiler integrityと明示policyを守る層で、完全なnative sandboxではありません。

## 19　読者演習――sourceを自分で追跡する

### 19.1 演習1: minimal functionの完全trace

current frontendで`fn main() -> Int { 42 }`のMIRを生成します。header、function envelope、expr ID/type/spanを確認し、backend snapshotのfunction record、layout、basic/LLVM block、IR、auditへ同じ情報がどう投影されたか表にします。CLI stdout出力とfile出力をbyte比較します。

次にliteralをBool、String、Unitへ変えます。どのtype layout、global、declaration、return representationが変わるか説明します。期待解答はIR listingだけではなく、target/data layoutとhelper名を含みます。

### 19.2 演習2: ifのphiを手で描く

`if x > 0 { x + 1 } else { x - 1 }`のCFGを紙に描き、各blockのterminatorとphi incomingを記します。片方を`return 0`へ変え、phi入力とpredecessor集合がどう変わるか説明します。さらにthenをnested ifにし、outer phiがinnerのどのlabelを参照すべきか答えます。

### 19.3 演習3: `defer`を各exit pathへ配置する

二つのdefer、正常tail、propagate、panicを含むblockを作ります。全pathを列挙し、各deferが逆順に一回だけ実行されることをCFGで示します。IR text内のcall出現数とruntime pathごとの実行回数が異なることを説明します。

### 19.4 演習4: record layoutと評価順

同型の二fieldへ異なる値を入れ、source順をcanonical field順と逆にします。snapshot IRでcall/evaluation順とinsert/access indexを追います。field accessとrecord patternが同じcanonical indexを使うか確認します。source orderをsortしてよい箇所と悪い箇所を区別します。

### 19.5 演習5: schema rejectionを再現する

正常なMIRをcopyし、schema version、parameter span、pattern kind、module binding重複を一つずつ壊します。exit code、stderr stable code、output fileの有無を記録します。複数の独立したerrorを同時に入れ、どこまで収集され、どのheader errorで早期停止するか説明します。調査後のfixtureは正式入力へ混ぜません。

### 19.6 演習6: target layoutを比較する

Linux64、Apple arm64、Wasm32 unknownの`TargetMachine::describe`、data layout、pointer/String/tuple/ADT layoutを表にします。host architectureとtarget layoutを混同しないよう、同じhost processから複数targetを生成します。`with_triple`と`for_triple`の挙動差もsource/testで確認します。

### 19.7 演習7: builtin routeを一件追う

canonical API manifestから一つのparser combinatorまたはdiagnostic APIを選びます。StdApiId、generated route、BuiltinCallKind、emit helper、runtime declaration、runtime exportを繋ぎます。source alias spellingを変えてもtyped IDで同じrouteになるtestを考えます。

### 19.8 演習8: recovery IRを安全に調べる

unknown expr fixtureをdefaultと`--emit-on-error`で実行し、status、file、failure marker、typed fallback、diagnosticを比較します。debug IRをLLVM parser/verifierへ渡し、追加errorがあればMIR exprへ逆引きします。debug artifactを通常build/cacheへ入れない手順を記します。

### 19.9 演習9: Wasm external surface

portable runtime symbol、未参照constructor宣言、実参照の未分類externを一つずつ含むmoduleを比較します。Verifierのsymbol extraction、registry class、参照検出、diagnostic codeを説明します。WASI P2で追加許可されるinitial runtime symbolと、任意のWASI importの違いを調べます。

### 19.10 演習10: FFI planをplatform比較する

同じfixed/variadic signatureをLinux、macOS、Windows targetへlowerし、`LoweredFfiCall::describe`、stub plan、audit tags、bridge snapshotを比較します。register save area、calling convention、ABI、ownershipのうち現行実装が具体化するものと、まだ実call testが必要なものを分けます。

### 19.11 演習11: link commandを実行せず監査する

三platformの`generate_link_command`へspaceを含むpathを渡し、programと各`OsString` argumentを列挙します。archive順、output flag、system library、forced symbolを説明します。shell文字列へjoinした場合にquote問題が起きる理由を示します。

### 19.12 演習12: test coverageの主張を校正する

今回の237 passをunit、CLI、boundary、metadata、docへ分けます。ignoredとexternal conditional branchを列挙し、「確認済み」「条件付き」「未確認」の三列を作ります。Wasm link testがokでもtool unavailableで早期returnしうることをsourceから確かめます。

## 20　用語を実装の関係として定着させる

### 20.1 ABI

Application Binary Interfaceは、machine code同士が関数を呼び、値を配置し、symbolを解決する約束です。sourceのfunction型より具体的で、register/stack、alignment、calling convention、name、ownershipを含みます。Remlでは`TargetMachine.backend_abi`、`FfiStubPlan`、runtime declaration、wrapper、linkerが同じABIを共有します。

### 20.2 alignmentとpadding

alignmentは配置addressの制約、paddingは制約を満たすため値の前後へ置く未使用領域です。row tuple `(I64, Bool)`が9 byteの内容でも16 byte strideになる例がこれを示します。padding byteの値を意味dataとして読まず、layout計算をtarget data layoutへ従わせます。

### 20.3 basic block、CFG、terminator

basic blockは途中分岐のない命令列、CFGはblockをbranch edgeで結んだgraph、terminatorはblockの出口を決める最後の命令です。Remlのnested expressionはloweringでCFGになり、if/match/loop/defer/propagateがedge構造を作ります。

### 20.4 dominanceとphi

definitionがuseをdominateするとは、entryからuseへ至る全pathがdefinitionを通ることです。branchごとの値は互いをdominateしないため、merge blockのphiがpredecessor edgeごとに値を選びます。phiは両branchを実行するselectではありません。

### 20.5 lowering

loweringは高水準表現を低水準表現へ変えることですが、意味を削除することではありません。RemlではMIR expression/pattern/callをtarget-specific LLVM型、命令、block、ABIへ変換します。対応不能時のrecoveryは診断継続用で、publish可能なloweringではありません。

### 20.6 intrinsic、builtin、runtime call、FFI

intrinsicはLLVMが特別に認識するoperation、builtinはcompilerがcanonical API IDから専用loweringする標準操作、runtime callはReml runtime実装へ向かうcall、FFIは外部ABIとの境界です。同じLLVM `call`命令に見えても、解決、signature、target availability、ownershipが違います。

### 20.7 target tripleとdata layout

tripleはarchitecture/vendor/OS/environmentのidentity、data layoutはendian、pointer幅、alignment等の物理配置規則です。通常は`TargetSpec`で整合するbundleですが、概念として別です。host tripleではなく生成targetのlayoutを使います。

### 20.8 relocationとlink

object内のsymbol addressが未確定な箇所をrelocationとして残し、linkerが複数object/archive/system libraryを結合して解決します。runtime linkはLLVM IRの型検証とは別段階で、archive順やplatform flagが意味を持ちます。

### 20.9 debug metadataとaudit

debug metadataはsource location/variable/typeをgenerated instructionへ対応させる情報、auditはtarget、toolchain、feature、bridge/policy等の判断条件を記録する情報です。どちらも計算命令とは別ですが、debugging、説明責任、再現に重要です。

### 20.10 fail-closedとpublishable

fail-closedは判断不能または契約違反時に安全側（ここではartifact非公開）へ倒すことです。publishableはIR文字列が存在することではなく、blocking lowering/verification diagnosticがなく、必要なgateを通過した状態を指します。`emit-on-error` artifactは存在してもpublishableではありません。

## 21　本巻の結論

LLVM backendを理解する鍵は、巨大な`codegen.rs`をすべて同じ深さで読むことではありません。一つのMIR moduleが、wire contract、target/layout、module registry、value/CFG lowering、call/ABI、metadata、複数のverification、publish、object/linkという境界を通る順を守ることです。各境界には入力の信頼度と、守る不変条件があります。

入口のschema gateは未知の意味を拒否します。target/type mappingはhostから独立した物理表現を決めます。builderはmodule-wide identityとfunction-local SSAを分けます。if/match/defer/propagateは式の見た目をbasic block、edge、phiへ変えます。builtin、intrinsic、FFI、native fragmentは同じcallに見えても別のauthorityとABIを持ちます。metadataはsourceとbridge計画を説明可能にします。lowering recoveryは複数診断のために存在し、VerifierとCLI gateがそれを公開成功から隔離します。最後にllcとplatform linkerがruntimeを結びます。

この流れを身につければ、新しいsyntaxやAPIの追加で「codegenのmatch armを一つ足せば終わり」と考えなくなります。schema、型layout、control edge、runtime symbol、target policy、diagnostic、test、linkを同時に見ることができます。それが「ソースコード完全解説」が目指す理解です。全行の言い換えではなく、読者自身が未解説のhelperへ到達し、その正しさと不足をsource levelで判断できる地図を手にすることです。

次巻では、このbackendが呼び出すruntimeとnative ABIの側へ進みます。ここでopaque handleだったString、collection、parser、effect、async、platform operationが、runtime内部でどのような所有権、memory、error、concurrencyの契約を実装するかを読みます。本巻のcall declaration、FFI plan、link commandは、その対岸を読むための入口になります。

## 付録A　公開structをfield単位で読む

### A.1 `BackendDiffSnapshot`

snapshotを読むときは、まず`passed`とdiagnosticを見てからIRを見ます。module名、target triple、data layoutは生成条件です。function recordはreturn layout、calling convention、attribute、lowered call、branch/basic/LLVM block、instructionとdebug expr ID、IRを持ちます。module declaration/globalはfunction外の依存です。metadata/auditはplugin/bridge/native/target条件を補います。

二つのsnapshotを比較する際、IRだけ一致してもauditやbridge ownershipが変われば同一artifact contractとは限りません。逆にdebug location IDだけが変わり計算IRが同じ場合、semantic regressionとは限りません。fieldを計算意味、ABI、診断、観測の四群へ分けてdiffします。

### A.2 `TargetMachine`

`triple`はtarget identity、`cpu`と`features`はinstruction selection可能性、`reloc_model`は配置、`code_model`はaddress仮定、`opt_level`は最適化、`data_layout`は型配置、`windows_toolchain`はplatform tool path、`backend_abi`はcall/layout contractです。`describe()`は概要を一行にしますが、Windows toolchainの全pathなどを含むとは限りません。

同じtripleでもCPU/features/optが違えばmachine codeが変わりえます。同じdata layoutでもOS/link ABIが違えば互換とは限りません。cache identityをtriple一つに集約しません。

### A.3 `TypeLayout`

`size`はbyte単位、`align`もbyte単位、`description`はLLVM/内部表現の説明です。descriptionだけからsizeを再計算せず、三つのfieldの整合をtestします。opaque pointerのdescriptionはpointeeの高水準identityを失うため、source type tokenを別途保持します。zero-size typeはfunction returnとvalue storageで扱いが違います。

### A.4 `GeneratedFunction`

nameはLLVM symbol identityへつながり、layoutはreturn layout、calling convention/attributeはcall boundary、lowered callはFFI/builtinの観測、branch plan/basic blockは高水準CFGの説明、LLVM block/IRは低水準生成物です。debug expr ID mappingが命令数と対応しなくなればmetadata attachmentがずれます。

functionをclone/serializeするとき、IRだけ保存して他のfieldを再構築できるとは仮定しません。constructor registryやmodule declarationはmodule側にあり、function単独では完結しません。

### A.5 `LoweringDiagnostic`

codeは機械契約、severityは分類、function/expr/spanは位置、expected/actualは違反した型/形、recoveryはIRへ代替値を入れた事実、publish flagはartifact gate、messageは人間向けの説明です。stable codeを日本語messageのsubstringへ置換しません。位置がないpolicy errorも、functionやnative kindをextension/actualへ残します。

diagnosticをdeduplicateするならcodeだけをkeyにしません。同じunknown exprが複数function/IDにあれば全て必要です。messageだけ違う同一位置の派生errorをまとめるpolicyは別途設計します。

### A.6 `VerificationResult`

`passed`はdiagnosticが空であることと一致する現行verdict、`diagnostics`は外向きerror、`audit_log`は条件と利用情報です。audit verdictも持つため、boolとの不一致をtestすべきです。将来warningをdiagnostic Vecへ含めるなら、空判定だけでpassedを決める設計を見直す必要があります。

### A.7 `FfiCallSignature`と`LoweredFfiCall`

signatureはextern名、calling convention、引数/戻り型、variadicという入力契約です。lowered resultは表示用signature、return layout、stub plan、audit tagsを持ちます。argumentごとのclassified ABI locationが必要になればfield追加が考えられます。現在のlayout一個だけを「全引数ABI分類済み」とは解釈しません。

### A.8 `FfiStubPlan`

extern名、target triple、platform、arch、callconv、ABI、ownership、optional register save areaを持ちます。これはbridge生成と監査の計画であり、外部library path、symbol version、thread safety、error conventionの全ては含みません。consumerが必要とする契約はfield化し、free-formのaudit stringだけにしません。

### A.9 `RunConfigTarget`

OS/family/arch/ABI/vendor/env/profile/triple、featureとrequirement、capability、stdlib/runtime version、diagnostics、extraを持ちます。`features`は有効化、`feature_requirements`は要求であり同じ集合ではありません。capabilityはbackendがplugin policyを最終判定するためでなく、requested contextの記録とtarget diagnosticに使います。

`extra`は拡張に便利ですが、重要な契約が永久にstring mapへ残ると型安全とversioningを失います。安定したfieldは正式memberへ昇格し、unknown extraの透過/拒否policyを定めます。

### A.10 `AuditLog`

ordered entry列として見るかkey-value mapとして見るかをconsumerで統一します。同一keyが複数stub/useに現れるため、単純mapへcollectすると後の値だけ残る可能性があります。`audit.bridge.stub`の複数entryはsequenceとして保持します。検索、pretty print、JSON投影が重複keyをどう表すか確認します。

## 付録B　確認済み・推論・未確認を分ける

### B.1 本巻でsourceとtestから確認したこと

- current schema/wire envelopeはbackend入口で検査され、代表invalid入力はexit 2かつIR非公開になる。
- unknown expr/pattern、typed recovery、native policy違反はpublish-blocking diagnosticを残す。
- Linux/Apple/Windows/Wasmのtarget specとdata layoutがあり、Wasm32のpointer/String layoutは32 bitになる。
- if/match/propagate/defer用のblock/phi loweringがあり、nested constructorやtyped poison等の局所testが通る。
- canonical typed API IDからbuiltin/direct/runtime routeを解決し、source spelling非依存のtestがある。
- inline asm/LLVMはannotation、compile feature、target/type/constraint、external LLVM gateの対象になる。
- bridge/debug metadata、target audit、plugin metadata透過の実装とtestがある。
- runtime linkはllc、platform別command、runtime discoveryを提供し、argument construction testが通る。
- 2026年8月10日のdefault suiteで237 pass、ignored 4、failure 0だった。

### B.2 sourceから妥当と推論した設計意図

- `BackendDiffSnapshot`はtest convenienceだけでなく、生成・診断・監査を結ぶ説明可能性の境界である。
- concrete recovery valueとblocking flagの組合せには、複数診断とsilent miscompile防止を両立する狙いがある。
- `TargetSpec` bundleとCLI option制限は、triple/layout/ABI矛盾の面積を減らす。
- module-wide registryの事前収集とsorted setは、入力順によらないconstructor/declaration決定性を狙う。
- debug metadataをcrate-privateにした配置は、semantic codegenとsource対応付加を分ける意図を示す。
- Rust runtime archiveをnative archiveより先に置く順序は、commentとtestどおり重複symbol回避と不足補完を狙う。

これらはsource構造とcomment/testからの推論であり、正式なdesign decision recordが別にあるとは主張しません。変更時はmaintainerの意図と現行仕様を再確認します。

### B.3 本巻で未確認のこと

- LLVM 19 native toolchainを用いた全CLI conditional test branchの実行有無。
- `native-unstable` feature有効buildでの全inline asm/LLVM targetのcompile、link、run。
- Linux、macOS、Windows全platformでcurrent runtime archiveを使ったend-to-end executable成功。
- 全26,000行のbuiltin/parser/lex/async/effect helperの各branch behavior。
- variadic FFIの実register/stack受渡しとforeign callback/ownership lifecycle。
- optimized O1/O2/O3/Os後のdebug location品質とbehavior equivalence。
- cross target objectを実machine/emulatorで実行した結果。
- malicious native fragmentに対するsandbox性。annotation/featureはsandboxではない。
- repository外install layout全形態でruntime discoveryが成功すること。

### B.4 未確認事項を「将来の成功」と書かない

技術書はsourceの可能性と実測を区別します。functionが存在する、unitがcommandを組む、conditional testがokになることは、実環境で外部toolとruntimeが成功した事実ではありません。本巻は未確認項目を欠点隠しとしてではなく、次の検証を正しく設計する境界として残します。

一方、未確認があるから何も分からないわけでもありません。wire rejection、layout計算、publish diagnostic、route identity、command argumentは局所testとsourceで強く確認できます。保証を層に分けることで、過大評価と過小評価の両方を避けます。

## 付録C　保守作業の最終checklist

変更を提出する前に、次を順に確認します。

1. shared contract/schemaとbackend projectionのversion、unknown形の拒否を確認したか。
2. target triple、data layout、ABI、pointer widthをhost既定から分離したか。
3. source type、LLVM type、runtime ABI typeの三つを明示したか。
4. value loweringが副作用の評価順を保つか。
5. CFGの全blockにterminatorが一つあり、phi labelが直接predecessorと一致するか。
6. return/panic/propagate/deferの各exit edgeを扱ったか。
7. pattern check前にbindingを漏らさず、nested tag/fieldを検査したか。
8. canonical typed IDを使い、source spelling heuristicを増やしていないか。
9. runtime declaration、symbol registry、runtime export、Wasm target classを同期したか。
10. FFI/native変更にannotation、feature、type、constraint、ownership、auditがあるか。
11. recovery pathは必ずstable publish-blocking diagnosticを残すか。
12. debug/bridge/plugin metadataを捨てず、policy責務をbackendへ誤移動していないか。
13. internal Verifierとexternal LLVMのどちらが新不変条件を検査するか決めたか。
14. default failureでIRを公開せず、debug artifactもexit 1/markerを保つか。
15. link argumentのplatform spelling、archive順、system dependency、`OsString`を守ったか。
16. unit、CLI、public boundary、metadata、doc、必要なexternal/E2Eを再実行したか。
17. testのearly return/ignoredを成功branchとして報告していないか。
18. snapshot/golden差分をformat、metadata、ABI、semantic CFGに分類して説明したか。
19. auditへ再現条件を残しつつ、機密情報の扱いを検討したか。
20. 確認済み、推論、未確認をhandoffで分けたか。

このchecklistはすべての変更で全項目を修正せよという意味ではありません。該当しない項目を理由付きで除外し、該当する境界を見落とさないための索引です。小さなbuiltin追加でもtarget classとruntime exportは該当し、debug comment修正ならABI/linkは通常非該当になります。影響範囲を説明できること自体が、source levelでbackendを理解した証拠となります。

最後に、調査記録には再現commandだけでなく、使用したtarget、feature、外部toolの有無、skip条件、入力MIRのschema、出力artifactのpublish verdictを残します。後日の読者が同じpass件数だけを見ても、どのbranchが実行されたかは分からないからです。sourceへのfile/関数参照、stable diagnostic code、代表IRの短い抜粋を組み合わせれば、実装が変わった後も判断の根拠を再点検できます。解説書の役割は結論を固定することではなく、結論へ至る検証可能な道筋を保存することです。

### Static Traits v1追補: 依存implのLLVM境界

backendが受け取る時点で依存impl methodとhelperはpackage namespace済みの共有MIR functionです。LLVM loweringはtrait候補を再探索せず、qualified callに保存されたimplementation symbolを通常callとしてlowerします。frontendのproof/witness検証が第一防御、MIR schema・function/impl registry検証が第二防御です。AOT oracleはIR生成だけでなくlink済みprogramの実行とlogical witness auditまで要求します。
