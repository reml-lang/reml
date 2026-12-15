# P50 interop portable-std test-only 005 architecture判断

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-11  
状態: C2c完了 / C3 formal closure準備中

## 結論

raw 8 APIは、plain address ABIを維持した個別loweringでは実装しない。次の4要素を一つのversioned boundaryとして採用する。

1. target確定済みの`size` / `align`とcanonical `Copy` witnessを持つgeneric layout dictionary
2. `address` / `allocation_id` / `generation`を持つprovenance token
3. allocationごとのlive lifetime、read/write permission、initialized byte rangeを持つruntime registry
4. `UnsafeError { kind, message, location }`をReml owned recordとして返すResult ABI

scalar型の推測、plain pointerだけを受けるweak C symbol、検査前の`memcpy` / dereferenceは正準providerとして数えない。全境界が接続されるまで8 APIの公開routeはstable unsupportedを維持する。

## 変更前監査で確定した欠落

- frontend typed ASTは`reml.trait-witness/1`を保持し、`Copy` impl identityと型代入を表現できる。
- frontend MIRは`dict_refs`を出力するが、共有`MirDictRef`はwitness payloadを保持せず、LLVM backend readerは`dict_refs`を読み捨てている。
- 関数envelopeにはgeneric parameterとhidden layout parameterのABI記述がない。したがってgeneric関数本体内の`T`をcall-siteの具体型から復元できない。
- backendの型token mappingは未知型・多くのaggregate・`Ptr<T>`をplain pointerへ消去する。call結果型だけからpointee layoutを推測できない。
- runtimeのRust参照実装は`size_of::<T>` / `align_of::<T>`を利用できるが、公開native boundaryには同等の辞書がない。
- dormant weak C bridgeはallocation identity、generation、権限、初期化範囲、owned errorのいずれも運ばない。

## 採用した実装単位

### C2a: MIR transport

- additiveなversioned raw-memory descriptorを共有MIR契約へ追加する。
- trait witnessをlosslessにbackend readerへ渡し、`Copy`はtrait名の文字列推測ではなくwitness identityで確認する。
- generic関数にはhidden layout parameterを明示し、具体型呼出ではbackendがtarget DataLayoutから辞書を構築する。
- descriptor欠落、未知型、witness不一致はcompile-time diagnosticでfail-closedにする。

2026-09-11の第1段として、共有`MirDictRef`へ型付きtrait witness carrierを追加し、backend readerのschema/impl identity検証まで接続した。第2段では共有関数envelopeへ`reml.generic-layout-param/1`を追加し、frontend schemeの量化変数、canonical `Copy` obligation、消去前引数型tokenをbackend内部MIRとsignature preloadまで保持した。schema、型変数束縛、辞書parameter、trait identityの検査もbackend readerへ追加した。

物理搬送は通常のsource引数へ追加しない。既存closure ABIは`(env, argc, argv)`であり、function wrapperがsource `argc`だけから通常引数を復元するためである。direct callは関数ABIのhidden末尾parameterへdescriptorを渡し、同じ関数を第一級値にした場合はdescriptor bundleをclosure `%env`へ捕捉し、wrapperがそこからhidden parameterを復元する。未具体化のgeneric関数値やtarget layoutを確定できない型はcompile-time diagnosticでfail-closedにする。このcall-site materializationとwrapper復元がC2aの残作業である。

第3段では、backendがcalleeの消去前parameter tokenと具体call引数型を構造照合し、target DataLayoutからlayoutを解決する経路を追加した。descriptorは複数量化変数を保持できる一つのReml RC bundleへまとめ、direct ABIの末尾hidden parameterへborrowし、call後に一時ownerを解放する。wrapperは通常引数を従来どおり`argv`から復元し、bundleだけを`%env`からhidden parameterへ転送する。第一級generic関数値はinstantiated function型からbundleを生成してclosure envへ保持し、generic callerはcurrent bundleをretainして転送する。native側には`reml_raw_type_layout_v1_t`とbundle new/set/getを追加し、固定32-byte layoutとclosure retainをC testで確認した。未解決型は成果物公開を止める診断となり、C2aは完了した。

### C2b: runtime/native ABI

- `RawPointerToken`と`RawTypeLayout`のversioned C ABIを定義する。
- borrow開始時にregistryへ登録し、scope cleanupでrevokeする。foreign allocationは所有providerが登録・revokeする。
- read/copy/fillの前にrange overflow、liveness、permission、initialized range、alignment、Copy witnessを検査する。
- failureはstatic error codeやnullではなく、公開3-field `UnsafeError` owned recordを持つ`Result::Err`へ変換する。

2026-09-11にC2bを完了した。tokenは固定32-byteの`reml_raw_pointer_token_v1_t`、layoutは固定32-byteの`reml_raw_type_layout_v1_t`としてC headerとRust `repr(C)`を一致させた。registerはtokenとowned scope ownerを返し、ownerのlast-dropがglobal registryをrevokeする。offset / validate / revokeを同じversioned boundaryへ接続し、schema・host幅・range overflow・liveness・permission・initialized range・alignment・Copy witnessをdereference前に検査する。各関数の戻り値はowned `Result<(), UnsafeError>`で、Err payloadは公開constructor順のkind、owned message、`Option::None` locationから成る3-field recordである。focused 4件、native C test、runtime全651件がPASSした。

### C2c: backendと実行証拠

- `addr_of`と`debug_repr`からtoken生成・観測を接続する。
- `check_alignment` / `bounds_check`をregistry検証へ接続する。
- `read`、2種のcopy、`fill`はdescriptorとowner cleanupが通った後だけ接続する。
- Darwin arm64 AOTでsuccess、null、misalignment、out-of-bounds、uninitialized read、readonly write、stale generation、overlap拒否を固定し、Wasmはprovider不在をfail-closedにする。

第1段として、LLVMの`ptr`形状を変えずにprovenanceを運ぶopaque handle tableをruntimeへ追加した。handleはsynthetic prefix付きのbit patternであり、それ自体をdereferenceせず`RawPointerToken`へ解決する。`register_handle_v1`はRC scope ownerとhandleを同時に返し、`offset_handle_v1`は同一allocation identityの派生handleを発行し、`validate_handle_v1`はtoken解決後に既存の全事前検証を行う。scope owner解放後もhandle tableのtombstoneからstale generationを判定できるため、解放済みowner headerへ触れず`UseAfterFree`を返せる。次段でbackendのcustom loweringとlexical scope cleanupへ接続する。

第2段として、`addr_of<T>`をbackend custom loweringへ接続した。具体型はtarget DataLayoutからsize/alignmentを復元し、ローカルallocaまたは一時値のaligned spillを`register_handle_v1`へ渡す。戻されたowned登録結果は呼出直後に解放し、scope ownerだけを生成地点の最内lexical scopeへ隠しbindingとして保持する。借用元より短い寿命は許容する一方、分岐内で定義されたownerを外側cleanupから参照しないための保守的規則であり、scope外へescapeしたhandleはstale generationとして拒否される。native AOT successとWasm provider不在のfail-closedを確認した。残り7 APIのregistry検証・memory access接続は未完了である。

第3段として、guard 3 APIとmemory 4 APIのconcrete target loweringを接続した。runtimeのflattened handle ABIは、read/copy/fillの全range、permission、initialized range、alignment、Copy witness、byte overflow、stale generation、nonoverlapを事前検証し、検査成功後だけ実memoryへcommitする。`read`結果はconcrete Bool / 64-bit integer / 64-bit floatをowned Result payloadへ変換し、copy/fillはbyte列を操作する。pointer carrierのResult payloadは現行ADT destructorが一律owner解放するためcompile-time fail-closedにする。実Reml fixtureで8 helperをLLVMへ出力し、Darwin arm64 link/runとWasm fail-closeを確認した。

第4段として固定32-byte layout descriptor v2へcarrier discriminatorを追加し、v1 ABIを温存したままgeneric bundle生成をv2へ移行した。generic本体はhidden bundleからsize / align / Copy bit / carrier kindを読み、boxed scalar payloadとraw handle value spillを明示的に選択して`addr_of` / alignment / `read` / copy 2種 / `fill`を同じregistry-first ABIへ接続する。pointer readはregistry登録済みopaque handleだけを許可し、`inc_ref` / `dec_ref`もregistry照合後にnon-owning no-opとするため、prefix推測や未検証header dereferenceを行わない。実Reml generic fixtureのMIR→LLVM検証とgeneric `Int` callのnative link/runをPASSした。

最終段でauthoring catalogのraw 8面を個別の`custom_llvm` v2 hookへ昇格し、生成routeを10 direct / 10 custom / 6 unsupportedへ更新した。backend側の手書きstaged例外は削除し、生成routeが唯一の公開execution contractとなる。Wasmは同じ8面をnative FFI unsupportedとして成果物生成前に拒否する。post-promotionのcontracts 328件、backend 298件（3 ignored）とbackend clippyはPASSした。

## C1で実装したruntime foundation

`runtime/src/runtime/unsafe_ops.rs`へ以下を追加した。

- `RawTypeLayout { size, align, copyable }`
- `RawPointerToken { address, allocation_id, generation }`
- `RawAccess::{Read, Write}`
- `RawMemoryRegistry::{register, offset, validate, revoke}`

registryはmemory accessより先に、range計算overflow、allocation範囲、read/write permission、initialized range、ABI alignment、Copy witness、live generationを検査する。revoke後の派生tokenは`UseAfterFree`で拒否する。

対象unit test 3件はPASSした。runtime全体integration testは既存`text_stream`のfeature不整合、`-D warnings` clippyは既存6警告で停止したため、C1の合格根拠には含めない。

## 非完了境界

C1はarchitectureとruntime検証核の採用判断であり、8 APIの公開実装完了ではない。complete / input-ready件数、direct-native件数、P50 queueは変更しない。C2a〜C2cと正式G0〜G11を通るまでclosureしない。
