# Remlコンパイラ・ソースコード完全解説 V15

## runtime stdlib IO・path・time

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

> **2026年12月の変更。** 入出力の記録（`log_io`、`log_io_event`）は、標準ライブラリを三層に分けたときに外しました。該当する節は、当時のソースの解説として残しています。現在の公開 API は [標準ライブラリの保守](../../../../libraries/std/maintenance.md) を参照してください。

## 0. 外部世界は再現できない——だから境界を設計する

純粋な計算は、同じ入力へ同じ規則を適用すれば同じ答えを得られます。ファイル、環境変数、OSの変更通知、時計はそうではありません。読み始めた直後に別processがfileを消すことがあります。`read`は要求した長さ未満で成功することがあります。wall clockは管理者や時刻同期で前後します。watcherは同じ編集をplatformごとに異なるevent列として伝え得ます。runtimeの仕事は、この不安定さを隠して「必ず同じ」と装うことではありません。不安定な外部状態へ触れた場所、許可した権限、得られた部分値、失敗時点、観測時刻を、上位層が判断できる値へ変えることです。

V15では三つのlibraryを一続きで読みます。`std.io`はbyteの流れとresource寿命を扱います。`std.path`はOSが解釈する名前を値とpolicyへ変えます。`std.time`は観測時刻を表現し、実時計を差し替え可能なproviderへ包みます。三者を結ぶのは「境界の事実を失わない」という設計原則です。たとえばcopyの途中でwriterが失敗したなら、単に`write failed`では足りません。どのoperationで、どのcapabilityを通り、何byteまで処理し、どのeffectを観測したかが必要になります。timezoneを解決できなければ、指定名だけでなく、platform、`TZ`、locale、要求stageが診断材料になります。

```mermaid
flowchart LR
    U["Reml / Rust caller"] --> G["capability guard"]
    G --> O["OS・filesystem・clock"]
    O --> V["Bytes・PathBuf・Timestamp"]
    V --> C["context・effect・metrics"]
    C --> D["diagnostic・audit"]
```

ここで四つの語を先に区別します。capabilityは「この操作を行う権限や成熟度の条件を満たすか」という実行前のgateです。effectは「この経路がどの種類の外界作用を起こしたとruntimeが記録したか」という観測です。contextはoperation、path、処理byte数など、失敗を位置づける値です。diagnosticはそれらを利用者やtoolが消費できるcode、domain、metadataへ投影した結果です。capabilityが通ったからといってOS callが成功するとは限りません。effect bitが立ったからといって実際に指定byte数を転送したとも限りません。この差を保ったままsourceを読みます。

### 0.1 walkthrough 1: 存在しないfileを読む
<!-- walkthrough -->

`File::open("missing.reml")`では、最初に`io.fs.read`がBeta以上であるかを検証します。権限が通った後、`std::fs::File::open`が`NotFound`を返します。前者はsecurity/availabilityの判断、後者は外部状態の結果です。`IoError`はkindを`NotFound`へ写し、contextに`file.open`、path、capability、blocking I/O effectを保持します。二段階を一つの「open失敗」に潰さないため、読者はguardとsyscallの両方を追います。

### 0.2 walkthrough 2: 同じtestを再現する
<!-- walkthrough -->

system clockを使うtestが`now()`を比較すると、二回目は別の値になります。`VirtualClock::with_start`をglobal providerへinstallすれば、開始値と進行を制御できます。ただしglobal `CLOCK`はprocess-wideであり、別testと同時に差し替えると互いに干渉し得ます。決定性を得る設計が、同時にtest isolationという新しい責務を生みます。

### 0.3 本巻が「完全解説」と呼ぶ範囲

14,000行を逐語訳するのではありません。33 targetすべてをowner mapへ置き、中心state machine、ownership、failure、platform branchをsymbol単位で読みます。単純getterはまとまりとして扱う一方、blanket trait impl、TLS buffer、watcher thread、path security、clock provider、timezone/formatは分岐を追います。sourceにない保証は補いません。とくにDST、canonical filesystem containment、compile-and-native E2Eは未確認として残します。

## 1. 公開facadeから九つのownerへ降りる

`runtime/src/io/mod.rs`は公開名を束ねるfacadeです。ここだけ読むと`File`、`Reader`、`Writer`、`watch`、`decode_stream`が同じ層の機能に見えます。しかし実際のownerは異なります。capability stageは`adapters.rs`、byte transferは`reader.rs`/`writer.rs`/`mod.rs`、error payloadは`context.rs`/`error.rs`、resource lifetimeは`scope.rs`、concurrencyは`watcher.rs`、監査保持は`watcher_audit.rs`が担います。

`path/mod.rs`も同じで、値型とgeneric diagnosticを持つ一方、文字列styleは`string_utils.rs`、列挙は`glob.rs`、securityは`security.rs`へ分かれます。`time/mod.rs`は値、provider、global state、extensionを所有し、timezone、format、diagnostics、effectsを別moduleへ委譲します。この分割を覚える最短経路は、API名ではなく変化するstateを探すことです。

```mermaid
flowchart TD
    I["io/mod.rs facade"] --> IA["adapters・bridge"]
    I --> IS["Reader・Writer・File・buffer"]
    I --> IE["context・error・effects"]
    I --> IW["scope・watcher・audit"]
    P["path/mod.rs"] --> PS["string_utils"]
    P --> PG["glob"]
    P --> PC["security"]
    T["time/mod.rs"] --> TC["clock state"]
    T --> TZ["timezone"]
    T --> TF["format・locale"]
    T --> TD["effects・error・diagnostics"]
```

### 1.1 walkthrough 3: `copy`のownerを探す
<!-- walkthrough -->

公開exportは`io/mod.rs`自身にあり、`copy`のloopも同じfileにあります。ただしbufferの取得と返却は`buffer.rs`、各`read`/`write`のcapabilityとeffectはtraitのblanket impl、失敗metadataは`IoError::map_context`が担います。一つの関数を理解するのに四fileを往復します。source mapの価値は、この往復を「どこにあるか」だけでなく「誰が何を決めるか」へ変える点にあります。

### 1.2 walkthrough 4: `timezone`のownerを探す
<!-- walkthrough -->

public `time::timezone`は一行でprivate moduleへ転送します。実際のguard、限定IANA表、offset parser、local lookupは`time/timezone.rs`にあります。error fieldとdiagnostic codeは`time/error.rs`、環境snapshotは`io/env.rs`です。timeの失敗がio moduleの値を利用するのは、環境観測を一か所へ集約したためです。

### 1.3 module名と仕様名

commentにはsource-level renameやcompat facadeの履歴が残ります。`IoOpenMode`はeffect handler向けcompat表現で、`FileOptions`の全情報を逆変換できません。`PathBuf`はRust標準型と同名なので、本稿では必要に応じてruntime `path::PathBuf`と`std::path::PathBuf`を明記します。似た名前を同じ契約だと仮定しません。

### 現行補足――RFCPEH現行版追補: Path・I/O・environment/timeの公開MIR slice

<!-- book-anchor:rfcpeh-v15-public-files-system-slice -->

RFCPEHで公開MIRへ固定したのは、Pathの字句解析・正規化・root逸脱拒否、flags/configの純粋な最小操作、scoped reader/writerとcopy、environment.get、time.nowです。Pathのroot検査は字句的sliceであり、symlinkやTOCTOUまで保証しません。I/Oはfilesystem、環境はenvironment、時計はtime capabilityを個別に要求します。

決定的テストでは環境mapとepochを明示し、通常I/Oテストでは出力先を一時directoryへ限定します。能力なしの拒否、未知フラグ、不明profile、root逸脱、callback失敗後のhandle失効を成功例と対にします。このsliceの成功から、近接APIやAOT/JIT/Wasmまで対応済みへ広げてはなりません。

## 2. capability、effect、context、diagnosticを混同しない

capability guardは実行前条件を検証します。`FsAdapter::ensure_read_capability`は`io.fs.read`と`AtLeast(Beta)`、effect scope `io`/`fs.read`を`guard_io_capability`へ渡します。成功したguardからactual stageを取り出し、process-wide `OnceCell<StageId>`へ保存します。以後同じcapabilityではregistryを再度guardせず、保存stageをbridge probeへ記録して成功します。このcacheは高速化であると同時に、registryが実行中に変化しても既存cacheが追従しないという意味を持ちます。

effectは別の軸で、`IO_EFFECTS`というthread-local `Cell<EffectSet>`へ蓄積します。`record_io_operation`の`_bytes`引数は現行実装で使われず、blocking I/O bit/counterを立てるだけです。buffer allocationはmemとbyte countを記録します。`take_io_effects_snapshot`はcopyを返す「閲覧」ではなく、値を取り出して`PURE`へ戻すconsume操作です。

contextはeffectの保存容器になり得ますが、常に最新とは限りません。`IoContext::new`は生成時timestamp、empty effect、operationだけを持ちます。callerが`with_path`、`with_capability`、`with_bytes_processed`を順に加えます。成功時にTLS snapshotを捨てる経路もあれば、失敗時だけcontextへ付ける経路もあります。contextにbitがないことは、そのprocessでI/Oが一度もなかった証明ではありません。

```mermaid
sequenceDiagram
    participant C as Caller
    participant A as FsAdapter
    participant R as Registry
    participant O as OS
    participant E as TLS effects
    C->>A: ensure_read_capability
    A->>R: first guard only
    R-->>A: actual Stage
    C->>E: record_io_operation
    C->>O: read/open
    alt failure
      C->>E: take snapshot
      C-->>C: IoError + IoContext
    else success
      C->>E: take/reset or retain in owner context
    end
```

### 2.1 walkthrough 5: cache hit
<!-- walkthrough -->

最初の`File::open`がread capabilityをStableで通すと、`IO_FS_READ_STAGE`へStableが入ります。二回目は`guard_io_capability`を呼ばず、`record_bridge_stage_probe(capability, requirement, Stable)`だけを行います。後からregistry設定をBeta未満へ変えても、このadapter pathはcacheを無効化しません。実行中のcapability revocationを期待する設計ではありません。

### 2.2 walkthrough 6: snapshotを二回取る
<!-- walkthrough -->

一回readを記録して`take_io_effects_snapshot()`を呼ぶと、最初は`io=true`, `io_blocking=true`を含みます。直後の二回目は空になります。testが先行操作のeffectを消してからassertするのはこのためです。複数libraryが同じthreadでsnapshotを奪い合うと、結果は観測順に依存します。

### 2.3 walkthrough 7: watcher threadのeffect
<!-- walkthrough -->

watcher event loopは専用threadで`record_async_io_operation`を呼びます。caller threadから`take_io_effects_snapshot`を呼んでも、そのevent effectは見えません。watcherは別途`WatcherEventRecorder`へeventを保存するので、cross-threadの証拠はaudit snapshotから取ります。TLSと共有auditを同じ観測器だと思うと、eventが「消えた」ように見えます。

### 2.4 diagnosticはoperationでcodeを選び直す

`IoErrorKind::InvalidInput`のdefault codeは`io.invalid_input`ですが、context operationが`path.glob`なら`path.glob.io_error`、`watch`を含むなら`io.watcher_error`になります。kindとcodeは一対一ではありません。kindは低水準分類、codeは利用者が修正する責務を示す分類です。

<a id="io-capability-file-contract"></a>

## 3. FsAdapterのStage cache

`FsAdapter`はzero-sized typeで、`global()`がstatic `OnceCell<FsAdapter>`から同じ参照を返します。実体にstateはなく、各capabilityのstage cacheはfile末尾の別staticにあります。read/writeはBeta以上、permission modify/readはStable exact、symlink queryはBeta以上、symlink modifyとsecurity policyはStable exact、buffered I/OはBeta以上です。`WatcherAdapter`も同じ形でnative watcher、recursive、resource limitを分けます。

```rust
fn ensure_stage(
    &self,
    cache: &OnceCell<StageId>,
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> IoResult<()> {
    if let Some(stage) = cache.get() {
        record_bridge_stage_probe(capability, requirement, *stage);
        return Ok(());
    }
    match guard_io_capability(capability, requirement, required_effects) {
        Ok(guard) => {
            let stage = guard.actual_stage();
            let _ = cache.set(stage);
            record_bridge_stage_probe(capability, requirement, stage);
            Ok(())
        }
        Err(err) => Err(capability_error_to_io(capability, err)),
    }
}
```

重要なのはcacheが「guard結果全体」ではなく`StageId`だけを持つ点です。required effects、policy revision、caller identityは保存しません。最初の成功をprocess lifetimeへ一般化します。これは現行runtime registryを静的な起動時構成として扱う設計には合いますが、動的sandbox tokenには合いません。

### 3.1 walkthrough 8: permission readとfile read
<!-- walkthrough -->

`File::metadata_at`は`io.fs.read`だけでなく`fs.permissions.read`も検証します。前者はfile内容やmetadataに触れる一般I/Oを、後者はpermission情報というsecurity-sensitive fieldの取得を表します。二つのcontextを作りますが、最終的なOS errorにはpermission contextを渡します。どのguardが失敗したかでcapability fieldが変わります。

### 3.2 walkthrough 9: capability errorの圧縮
<!-- walkthrough -->

registryの`CapabilityError`は`IoErrorKind::SecurityViolation`へ変換され、messageに元のerrorを埋め込みます。要求stageとactual stageの詳細はbridge registryのprobeまたは元のmessageに依存します。失敗時には成功probeがないため、`IoError`単体にはactual stageが構造化されない場合があります。TimeErrorのcapability field構造とは対称ではありません。

### 3.3 walkthrough 10: recursive watcher
<!-- walkthrough -->

`WatchLimits.max_depth=None`は無制限なのでrecursive capabilityを要求します。`Some(0)`だけがnon-recursive、`Some(1)`以上もrecursiveです。「制限を指定しない」は権限が少ない既定値ではなく、最も広い監視を要求する既定値です。`watch()`はdefault limitsを渡すため、recursive Stable exactが必要になります。

### 3.4 bridge metadata

成功stageは`RuntimeBridgeRegistry`へ`io::{capability}` bridge idとして接続されます。後で`IoError::into_diagnostic`がcontext capabilityを見つけると、`bridge.stage.required`、`bridge.stage.actual`、`bridge.capability`をaudit metadataへ足します。error発生地点とguard成功地点が時間的に離れていても、capability名で再結合します。

## 4. FileOptionsとFile handle

`FileOptions`はread、write、append、truncate、create、create_new、optional `FilePermissions`を所有します。`new()`の既定はread=trueです。builderの`append(true)`などは関連flagを自動で完全整合させるのではなく、`write_enabled()`が五つのwrite系flagのORを返します。実際の妥当性は`std::fs::OpenOptions::open`にも委ねられます。

`File::create`は名前に反して「必ず新規作成」ではありません。渡されたoptionsをOpenOptionsへ適用し、write capabilityとpermission modifyを先に要求します。optionsでreadが有効ならread capabilityも要求します。成功するとOS handle、元pathのowned copy、`FileHandleGuard`を一つの`File`へ閉じ込めます。

```mermaid
flowchart LR
    O["FileOptions"] --> G1["write capability"]
    G1 --> G2["permissions modify"]
    G2 --> G3{"read_enabled?"}
    G3 -->|yes| GR["read capability"]
    G3 -->|no| OO["OpenOptions::open"]
    GR --> OO
    OO --> F["File { handle, path, guard }"]
```

### 4.1 walkthrough 11: default options
<!-- walkthrough -->

`FileOptions::new()`はreadだけが有効です。しかし`File::create(path, default)`を呼ぶと、関数は先にwrite capabilityとpermission modifyを要求し、その後read capabilityも要求してから、read-only OpenOptionsで既存fileを開こうとします。API名とoptionsの意味がずれます。読み取りだけなら`File::open`が意図を明確にします。

### 4.2 walkthrough 12: Appendのround-trip
<!-- walkthrough -->

`options_from_mode(Append)`はappend=true、create=true、read=falseを作ります。これを`mode_from`へ戻すと、getterがread/write_enabledしかないため`Write`になり、Appendには戻りません。CreateとTruncateも同様で、facade commentでは将来のgetter追加が予定されています。compat mappingをserialization round-tripに使ってはなりません。

### 4.3 walkthrough 13: create_new conflict
<!-- walkthrough -->

既存pathに対して`create_new(true)`でopenすると、capabilityは通ってもOSが`AlreadyExists`を返します。`IoErrorKind`にはAlreadyExists variantがなく、fallbackで`InvalidInput`へ圧縮されます。messageは元のstd errorを保ちますが、kindだけでは競合を識別できません。

### 4.4 FileMetadataはsnapshot

size、readonly、is_dir、permission、created/modified/accessed timeは取得時点のcopyです。fileが後で伸びても値は更新されません。OSが時刻を提供しない、または変換できない場合は`None`へ畳みます。feature `time`または`metrics`が有効ならReml `Timestamp`、そうでなければtype aliasとして`SystemTime`を使うため、compile featureがpublic field getterの実型へ影響します。

### 4.5 walkthrough 14: Unix mode
<!-- walkthrough -->

Unixでは`FilePermissions::from_metadata`が`MetadataExt::mode()`を保存し、open時は`OpenOptionsExt::mode()`へ渡します。値自体のmask検証は行いません。Windows attributesは別のcfg branchです。macOSでのtest成功からは、Windowsのattribute適用を証明できません。

### 4.6 walkthrough 15: FileのDrop
<!-- walkthrough -->

`Drop for File`は`record_fs_sync_operation()`を呼びますが、`handle.sync_all()`や`sync_data()`は呼びません。したがってeffect上はfs_syncが記録されても、durability syscallの実行証拠にはなりません。これは観測semanticsと実operationの差として高リスクです。明示的な永続化が必要なら`sync_all`を呼びます。

### 4.7 walkthrough 16: leak counter
<!-- walkthrough -->

File構築時に`FileHandleGuard::new()`がAtomic counterを増やし、guardのDrop時に減らします。counterはOS handle tableを直接数えるのではなく、このwrapperを通ったlive owner数を数えます。`std::fs::File`を直接使うconsumerやcloneされたraw handleは含まれません。

## 5. Reader/Writerのprogress contract

`Reader`と`Writer`はRust標準traitに似せたruntime traitです。blanket implementationにより、あらゆる`T: std::io::Read`がReml `Reader`になります。method callではread capabilityを検証し、要求buffer長をeffect recorderへ渡し、標準readを呼びます。成功時はTLS effectをtakeして捨て、失敗時だけcontextへ付けます。このためcallerが成功operation後に外からsnapshotを取っても空であることがあります。

`read`の成功値0はEOFを意味し得ます。`read_exact`だけは目標bufferが埋まる前の0を`UnexpectedEof`へ変えます。short readは失敗ではなく、loop継続です。Reader contractの中心は「一回で全部読む」ではなく「進捗0、部分進捗、errorを区別する」ことです。

```mermaid
stateDiagram-v2
    [*] --> NeedBytes
    NeedBytes --> NeedBytes: read n, 0 < n < remaining
    NeedBytes --> Done: read fills remaining
    NeedBytes --> UnexpectedEof: read 0 before full
    NeedBytes --> Failed: Err
```

Writerの`write_all`も同じ発想で、partial writeならsliceを進めます。空でないsliceに対して`write`が0を返したときだけ`WriteZero`で止めます。error時には、それまでの`total_written`をcontextに上書きします。

```mermaid
stateDiagram-v2
    [*] --> Pending
    Pending --> Pending: write n, slice = slice[n..]
    Pending --> Done: slice empty
    Pending --> WriteZero: write 0
    Pending --> Failed: Err + bytes_processed
```

### 5.1 walkthrough 17: 4byteを2byteずつ読む
<!-- walkthrough -->

custom readerが毎回最大2byteを返しても、`read_exact([0;4])`は二回readして成功します。各blanket readがcapabilityを呼ぶため、初回はregistry guard、二回目はstage cache hitになります。effect snapshotも各read成功時にconsumeされます。

### 5.2 walkthrough 18: premature EOF
<!-- walkthrough -->

2byteしかないreaderへ4byte bufferを渡すと、最初に2、次に0が返ります。生成される`UnexpectedEof`は`IoError::new`だけで作られ、read helperのpath/capability/effect contextを自動では引き継ぎません。この便宜的なerrorは詳細が薄いです。

### 5.3 walkthrough 19: read_to_endのmemory
<!-- walkthrough -->

8KiB capacityのVecと8KiB stack chunkを使い、EOFまで伸長します。入力上限はありません。untrusted streamを読むとmemory budgetを超え得ます。commentではmem effect計測について述べていますが、このmethod自身は`record_buffer_allocation`を呼ばず、underlying readのI/O effectも成功時にconsumeされます。commentと実観測の強さを分けます。

### 5.4 walkthrough 20: zero writer
<!-- walkthrough -->

writerが最初から0を返すと、`write_all`は`WriteZero`、operation `write_all`、bytes_processed=0を返します。二回目で0なら、それまでの値を残します。0が返ることは、busy loopを防ぐためにprotocol violationとして扱われます。

### 5.5 walkthrough 21: write_bytesの所有
<!-- walkthrough -->

`write_bytes(&mut self, bytes: Bytes)`はBytesを値で受け取りますが、内部ではsliceを一回writeするだけです。partial writeでも残りを返さず、戻り値は書き込めた数です。全部書き込む必要があれば`write_all_bytes`を使います。型をmoveしたことと、全contentを転送したことは別です。

### 5.6 flushのguard

blanket `Writer::flush`はwrite capabilityを再検証しません。`record_io_operation(0)`だけを行って標準flushを呼びます。任意の`T: Write`に対して最初のoperationとしてflushだけを呼べるので、write guardが必ず先行するとは限りません。現行契約の非対称点です。

<a id="io-reader-writer-copy-buffer"></a>

### 現行補足――Cycle 5追補: EOFまで読むAPIにもresource contractがある {#cycle5-v15-bounded-reads}

`read_to_end`は便利ですが、EOFが来るまで`Vec`を増やすというresource policyを暗黙に持ちます。file sizeが既知とは限らず、pipeやsocketは終了しないこともあります。現行の`Reader::read_to_end`は既定16 MiBを上限とし、明示的な`read_to_end_with_limit(max_bytes)`へ委譲します。chunkを追加する前に`buffer.len().checked_add(read)`を行い、算術overflowと上限超過を`IoErrorKind::LimitExceeded`に変換します。上限ちょうどは成功し、上限+1は部分`Bytes`を返しません。

行読み取りも同じ問題を持ちます。改行なしの巨大入力は、内部bufferが4 KiBでも`line_buffer`へ累積されます。`BufferedReader`は既定1 MiBの`max_line_bytes`を保持し、`with_max_line_bytes`で明示的に変更できます。newlineが現在のchunkにあるbranchと、chunk全体を継ぎ足すbranchの両方で、extendより前に累積長を検査します。0 byteの上限は設定ミスとして`InvalidInput`になります。

新しい`LimitExceeded`はnative I/O ADTにも渡ります。既存variantのtag 0〜10を動かすとABI consumerの意味が変わるため、新variantは末尾tag 11へ追加しました。文字列codeは`io.limit_exceeded`です。ここにはbuffer pool全体のquotaや、自動でdiskへspillするpolicyは含まれません。一操作の返却値を有限にする契約と、process全体のmemory accountingは別のownerを持ちます。

上限を読解するときは数値だけでなく、検査の時点を見ます。追加後に検査すれば一時的に上限を越えてallocationし、失敗時に部分stateを作ります。追加前にchecked lengthを作る現行順序が、resource failureを観測可能かつfail-closeにしています。

<!-- rfcpeh-current-edition-20260824 -->

### 現行補足――RNDPECH追補: TcpStreamをReader/Writer意味論へ接続する

TCP facadeの`read`は上限1〜16 MiBで一回のreadを行い、要求数未満でも成功とし、peer終了を空BytesのEOFとして返します。`write`は一回で受理したbyte数を返し、callerがpartial writeの残量を進めます。`shutdown(Read|Write|Both)`は方向別の終了、`close`はhandle lifetimeの終了です。

この意味論は`std.io`のpartial I/O原則と整合しますが、TcpStreamそのものを汎用Reader/Writer trait実装へ昇格したわけではありません。would-block scheduler、非同期cancel、全socket optionはdeferredであり、現行証拠は同期native loopbackに限定します。

## 6. copyとTLS 64KiB buffer

`copy`は64KiB bufferをleaseし、readerが0を返すまで`read`→`write_all`を繰り返します。totalは`u64::saturating_add`なので、理論上overflowしてもerrorではなく`u64::MAX`に張り付きます。read errorではそれまでのtotal、write errorでもwrite開始前のtotalをcontextへ入れます。chunk途中のpartial write countは`Writer::write_all`側のcontext更新に依存し、outer `map_context`が同じfieldをtotalで上書きする可能性を読む必要があります。

```rust
let mut total: u64 = 0;
let mut buffer = IoCopyBuffer::lease(64 * 1024);
loop {
    let read = reader.read(&mut buffer[..])?;
    if read == 0 { break; }
    writer.write_all(&buffer[..read])?;
    total = total.saturating_add(read as u64);
}
Ok(total)
```

`IoCopyBuffer::lease`はTLS Vec poolを検索し、`len() >= min_capacity`の最初のbufferを`swap_remove`します。見つからなければ`Vec::with_capacity`を呼び、その後`resize(min_capacity, 0)`でlengthを確保します。Drop時、poolが8本未満なら全byteをzero fillして返します。8本以上ならpoolへ返さず通常どおりDropします。

```mermaid
flowchart TD
    L["lease(64KiB)"] --> Q{"TLS poolにlen十分?"}
    Q -->|yes| S["swap_remove"]
    Q -->|no| N["Vec::with_capacity + resize"]
    S --> U["copyで使用"]
    N --> U
    U --> D{"Drop時 pool < 8?"}
    D -->|yes| Z["fill(0)して返却"]
    D -->|no| F["Vecを解放"]
```

### 6.1 walkthrough 22: buffer reuse
<!-- walkthrough -->

同じthreadでcopyを二回順番に行うと、最初のbufferはzero化されてpoolへ戻り、二回目のcopyで再利用できます。別threadからは見えません。capacityが大きいbufferを小さいrequestへ使うと`len`も大きいままなので、BufferedReaderのcapacity getterが返す値は要求値より大きくなり得ます。

### 6.2 walkthrough 23: pool上限
<!-- walkthrough -->

九つのbufferを同時にleaseして逆順にdropすると、最初の八本がpoolへ入り、九本目は捨てられます。上限は総memory byteではなく本数です。1MiB buffer八本ならthreadあたり約8MiBを保持し得ます。全thread合計の上限はありません。

### 6.3 walkthrough 24: zero fillの意味
<!-- walkthrough -->

poolへ戻るbufferだけは全lengthを0にするため、次のoperationへ旧file contentが残りにくくなります。poolが満杯で破棄されるbufferはzero fillせずallocatorへ返します。これはmemory sanitizationの完全保証ではなく、再利用pool内部のdata hygieneです。

### 6.4 walkthrough 25: copy_runtime_bridge_paths
<!-- walkthrough -->

path-to-path helperはread、write、permission modifyを先にguardし、標準Fileを直接open/createします。その後`copy`を行い、destinationのflush、permission同期へ進みます。source/destination contextをoperation名で再割当てします。Rustの`io::File` wrapperではなく`StdFile`を使うため、`FileHandleGuard` counterには現れません。

### 6.5 walkthrough 26: permission同期失敗
<!-- walkthrough -->

byte copyとflushが成功した後、source metadata取得またはdestination permission設定が失敗すると、関数全体はErrになります。しかしdestination fileとcopied bytesは既に存在し得ます。transactional rollbackはありません。callerは「Errなら何も変わっていない」と仮定してはなりません。

## 7. BufferedReaderの二つのbuffer

`BufferedReader<R>`はinner reader、`IoCopyBuffer`、`start`、`end`、`IoContext`を所有します。内部bufferの未消費領域は半開区間`start..end`です。`available = end.saturating_sub(start)`とし、consumeは要求量とavailableの小さい方だけ進め、完全消費時にstart/endを0へ戻します。リングbufferではなく、空になったら先頭からrefillするlinear bufferです。

constructorは要求capacityを4KiB以上へ切り上げ、1MiB超なら拒否します。0を指定しても4KiBになります。buffered capabilityを先にguardし、mem allocation effectを記録し、TLS snapshotをcontextへ移します。poolからより大きいVecを再利用した場合、context capacityはnormalize値で初期化された後、実buffer `len()`でusage updateされるので最終値は実lease長になります。

```mermaid
flowchart LR
    B["buffer bytes"] --> S["start"]
    S --> A["available region"]
    A --> E["end"]
    E --> X["unused tail"]
    R["read(buf)"] --> C["copy min(buf.len, available)"]
    C --> M["consume and maybe reset"]
```

### 7.1 walkthrough 27: capacity 1KiB
<!-- walkthrough -->

`buffered(cursor, 1024)`は4KiBへ正規化されます。contextにはcapability `memory.buffered_io`、mem effect、少なくとも4096のmem_bytes、BufferStatsが入ります。小さいrequestをそのまま尊重するAPIではなく、syscall回数削減の下限policyを持ちます。

### 7.2 walkthrough 28: capacity 1MiB+1
<!-- walkthrough -->

上限超過はcapability guardより前に`normalize_capacity`で`InvalidInput`になります。context operationは`buffered_reader`、capabilityはbuffered IOですが、TLS effectを消費していません。error contextはfixed empty labelsなので、この失敗が前のoperation effectを誤って引き継ぐことはありません。

### 7.3 walkthrough 29: direct read
<!-- walkthrough -->

callerが100byte bufferへreadし、内部availableが4096なら100byteだけcopyしてstartを100進めます。inner readerは呼ばれません。この成功に新しいI/O effectはありませんが、contextには最後のrefill時のeffectが残っています。API call単位とOS call単位を分けるbufferingの本質です。

### 7.4 walkthrough 30: CRLF
<!-- walkthrough -->

`read_line`はLF位置までを別`Vec<u8>`へappendし、LFをconsumeします。末尾がCRなら一byte popします。CRだけで終わるfileは改行扱いせず、CRをcontentとして残します。newline policyはLF delimiter + optional preceding CRです。

### 7.5 walkthrough 31: blank line
<!-- walkthrough -->

buffer先頭がLFならpositionは0、何もappendせず1byte consumeし、空StringをSomeで返します。EOFのNoneとは区別されます。二つの空行ならSome("")が二回、その後Noneになります。

### 7.6 walkthrough 32: bufferを跨ぐ長行
<!-- walkthrough -->

改行なしの4KiB chunkを何度も読むと、各chunkを`line_buffer`へcopyします。内部buffer再利用によりsyscall bufferは固定ですが、返却するowned lineのVecは行長まで成長します。1MiB capacity上限は一行長の上限ではありません。untrusted single-line inputには別budgetが要ります。

### 7.7 walkthrough 33: invalid UTF-8 line
<!-- walkthrough -->

line delimiterまでbyteを消費した後に`String::from_utf8`が失敗します。Errを返しても該当line bytesは内部readerから既に消費済みであり、retryして別strategyへ切り替えるAPIはありません。contextはbuffered readerのcloneですが、invalid offsetを専用fieldに持ちません。

<a id="io-buffered-context-diagnostic"></a>

## 8. IoContextとIoErrorの診断投影

`IoContext`はerror messageの補助文字列ではなく、operationを中心にした構造化snapshotです。operation/helper/capabilityは`&'static str`、pathはowned standard PathBuf、bytesはoptional u64、timestampはfeatureに応じた値、effectはcopy、buffer/watch/globはowned statsです。static文字列に限定したことで任意plugin operation名を直接格納できない一方、cloneが軽く、danglingしません。

`BufferStats`はcapacity、fill、last fill timestampを、`GlobStats`はpattern/offending pathを、`WatchStats`はqueue size/delayを持ちます。sizeはu32へclampされるため、4GiB超の論理値は上限へ飽和します。timestampは更新時点の観測であり、OS event発生時刻そのものとは限りません。

`IoError`はkind、message、optional path、boxed context、platform、featureを所有します。source `std::io::Error`そのものは保持せず、kindと文字列へ変換します。`Error::source()`で元OS error chainを辿る設計ではありません。kind mappingは多数のstd kindを11分類へ圧縮します。AlreadyExistsなどはInvalidInputになります。

```mermaid
flowchart TD
    E["IoError"] --> K["kind + message"]
    E --> C["IoContext"]
    C --> P["path / operation / helper"]
    C --> F["effects / bytes"]
    C --> S["buffer / glob / watch stats"]
    E --> D["IntoDiagnostic"]
    D --> X["extensions.io"]
    D --> A["audit_metadata io.*"]
```

### 8.1 walkthrough 34: operation code selection
<!-- walkthrough -->

InvalidInputでもoperationが`watch.limits`なら`contains("watch")`で`io.watcher_error`になります。`buffered_reader`は`buffer`と`read`を含むので`io.read_error.buffered`になります。`file.sync_all`では、operationが`sync_all`ではなく`file.sync_all`であるため、`contains("write")`に該当せず、`matches!(operation, "sync_all"...)`にも一致しません。default kind codeへ落ちます。commentが意図するsync write codeと実文字列の差を検査すべき箇所です。

### 8.2 walkthrough 35: path precedence
<!-- walkthrough -->

IoError自身のpathがあれば、context pathより優先します。watcher backend errorが`with_path`で直接pathを付ける場合と、File errorがcontextにpathを持つ場合を統一して表示するためです。同じerrorへ異なるpathを二箇所から入れると、outer pathが優先されます。

### 8.3 walkthrough 36: audit key flattening
<!-- walkthrough -->

extensionsでは`io` objectの下にbuffer/watch/glob objectを置きます。auditでは`io.buffer.capacity`、`io.watch.delay_ns`のようにflat keyへ展開します。consumerは二形式を混同できません。effectの全fieldも`io.effects.*`へ複製され、schema追加時は両方のencoderを更新する必要があります。

### 8.4 walkthrough 37: bridge stage join
<!-- walkthrough -->

context capabilityが`io.fs.read`なら、`attach_bridge_stage_metadata`がprocess registryから最新のprobeを探します。errorが別threadで作られた場合もregistryは共有されます。一方、capability名のprobeがまだない場合やclearされた場合はstage keyが欠けます。そのため、metadataの存在を常に仮定しません。

### 8.5 error contextの上書き

`with_context`は既存contextを置換し得る一方、`map_context`は既存contextが存在するときだけ変換します。helperがouter layerで`copy`へ変わる場合、inner operation/pathをどう保持するかはcall site次第です。error enrichmentは単調にfieldが増えるだけではなく、責務境界で再解釈されます。

<a id="io-text-stream-unicode"></a>

## 9. UTF-8 text streamのincremental state

V14でBytesとStringの型契約を読みました。本節ではbyte streamがvalid UTF-8のowned textへ変わる時間軸を追います。`decode_stream`はchunk Vec、pending buffer、output String、`total_consumed`、`bom_checked`、`reached_eof`を持ちます。UTF-8の1文字がchunk境界を跨ぐため、read一回ごとにStringへ変換してはなりません。`Utf8Error::error_len() == None`は「末尾が不完全で次のbyteを待てる」ことを示します。

```mermaid
stateDiagram-v2
    [*] --> ReadChunk
    ReadChunk --> CheckBom: bytes appended
    CheckBom --> ReadChunk: BOM判定に3byte未満
    CheckBom --> Decode
    Decode --> ReadChunk: incomplete suffix
    Decode --> Decode: valid prefix / replace invalid
    Decode --> Done: EOF and empty
    Decode --> Failed: invalid + Error
```

decode開始時に`reset_io_effects`が現在threadの過去のI/O effectを破棄します。その後、underlyingの`Reader::read`自体が成功時のsnapshotをtakeして捨てるblanket implである場合は、直後に`record_io_operation(read)`をもう一度呼び、text effectへmergeします。これは二重計数の回避ではなく、readerの成功snapshotが外から見えないためdecode layerで再記録する設計です。

### 9.1 walkthrough 38: BOMが一byteずつ届く
<!-- walkthrough -->

Auto/Requireでbuffer長が3未満かつEOFでなければ、`bom_checked`はfalseのまま次のreadへ戻ります。`EF`、`BB`、`BF`が揃うと先頭3byteをdrainしてtrueになります。Ignoreでは最初からcheckedで、BOMは通常のU+FEFFとしてoutputへ残ります。

### 9.2 walkthrough 39: 空stream + Require
<!-- walkthrough -->

EOFかつbufferが空の場合、`handle_bom`はRequireでもerrorを返さずchecked=trueにします。その後、空のままbreakして空Stringで成功します。commentにある「BOM必須、欠落時error」という説明に対し、空streamの実挙動は例外となっています。1byte以上の非BOM入力であればmissing errorになります。

### 9.3 walkthrough 40: BOM prefixだけでEOF
<!-- walkthrough -->

入力が`EF BB`で終わると、Require branchではreached_eofかつnonemptyの条件によりmissing BOM errorになります。Autoならchecked=trueにした後、pending bytesを不完全なUTF-8末尾としてErrorまたはReplaceへ渡します。同じbyte列でも、BOM policyとinvalid policyの二段階で判断されます。

### 9.4 walkthrough 41: emojiを二chunkに分ける
<!-- walkthrough -->

🙂の4byteを2+2で読みます。最初の`from_utf8`はerror_len=None、consumed 0、needs_more=trueとなるためbufferを保持します。二回目で4byteが揃い、valid suffixとしてoutputへappendします。`total_consumed`はbufferからdrainしたbyte数だけ増えます。

### 9.5 walkthrough 42: invalid byte + Error
<!-- walkthrough -->

valid prefixの後にFFがあると、prefixをoutputへ移し、次のiterationでvalid_up_to=0、error_len=Some(1)となりUnicode eventを記録します。Error strategyでは、`total_consumed + consumed`をbyte offsetにした`InvalidUtf8`（phase `io.decode`）を返します。partial outputは返しません。

### 9.6 walkthrough 43: invalid byte + Replace
<!-- walkthrough -->

同じFFに対してU+FFFDを一つpushし、error_len分だけ進みます。複数のinvalid byteが一つのerror_lenとして報告されれば、replacementも一つです。lossy decodeはbyte単位の一対一置換ではありません。

### 9.7 walkthrough 44: incomplete suffix + Replace
<!-- walkthrough -->

EOFでbufferが残りneeds_moreであれば、Unicode eventへ残byte数を記録し、ReplaceではU+FFFDを一つpushしてbufferをclearします。2byte不足でもreplacementは一つです。Errorならoffsetはpending suffixの開始位置です。

### 9.8 walkthrough 45: encode chunkが文字境界を切る
<!-- walkthrough -->

`encode_stream`はvalid StrのUTF-8 bytesを固定byte数でsliceします。slice indexはoffset+chunk_sizeで、chunk_sizeは256以上の任意の値です。UTF-8文字の途中でも`&bytes[offset..end]`はbyte sliceなのでpanicせず、Writerへ断片を渡せます。受信側がstreamとして再構成すれば正しい結果になります。各writeがtext character境界である保証はありません。

### 9.9 walkthrough 46: empty encode
<!-- walkthrough -->

textが空でもinclude_bomなら先にBOMを書き、その後flushします。BOMなしでもflushは呼びます。flush errorはEncodeFailureへ変換されます。`UnexpectedEof` kindだけはphaseを`io.decode.eof`へ上書きしますが、encode errorでUnexpectedEofが起きた場合でも同じ条件によりdecode.eofになるため、phase判定に非対称なriskがあります。

### 9.10 I/O error source

`map_io_error`はIoErrorをUnicodeErrorのsourceとして保持します。messageにはoperationとbytes_processedを複製します。V14のUnicodeError source chainが実際に使われる代表例です。ただし、成功時のeffect mergeとfailure時のmergeの順序に依存しており、他のI/O operationが同threadでinterleaveするとsnapshot境界が曖昧になります。

<a id="io-scope-env-audit"></a>

## 10. scope、environment、audit log

I/O resourceは成功値だけでなく終了時点を設計しなければなりません。`ScopeGuard<T,F>`はvalueと`FnOnce(T)`をそれぞれOptionに入れ、Drop時に両方をtakeしてcleanupを一度だけ呼びます。`into_inner`はcallbackをtakeして無効化し、valueを返します。これはRAII、つまりresource acquisition is initializationの汎用形です。

```mermaid
stateDiagram-v2
    [*] --> Armed
    Armed --> Released: into_inner / callback removed
    Armed --> Cleaned: Drop / FnOnce(value)
    Released --> Dropped: value owned by caller
```

`with_file`はmodeをFileOptionsへ変換してFileを作り、callbackへ`&mut File`を渡します。callbackがErrを返してもFileのlocal変数はscopeを抜けるとDropします。`with_temp_dir`は一意なpathをcreateして`TempDirGuard`をcallbackへ渡し、終了時にrecursive deleteします。panic unwindでもDropは走りますが、process abortでは保証されません。

### 10.1 walkthrough 47: ScopeGuardの通常Drop
<!-- walkthrough -->

value=temporary handle、callback=closeを入れます。scope終了時にon_dropとvalueをtakeし、callbackへmoveします。callback内部でpanicすればDrop中のpanicになります。既にunwind中ならdouble panicでabortし得るため、cleanup callbackはpanicしない設計が望ましいです。

### 10.2 walkthrough 48: into_inner
<!-- walkthrough -->

callbackを破棄してvalueを取り出すので、resource responsibilityがcallerへ移ります。leakではなく明示的なdisarmですが、callerがcleanupを忘れる可能性は増えます。API名だけでなくownership transferとして読みます。

### 10.3 walkthrough 49: with_file callback失敗
<!-- walkthrough -->

callbackがIoErrorを返すとそのerrorがそのまま返ります。File Dropはhandle counterを減らします。しかしDropが記録したfs_sync effectはcallback error contextへ自動mergeされません。cleanup観測と主errorは別系統です。

### 10.4 walkthrough 50: temp directory cleanup失敗
<!-- walkthrough -->

`TempDirGuard::drop`は`let _ = remove_dir_all`でerrorを捨てます。callbackがOkでもdirectoryが残り得ます。一方、ResourceGuardはその後dropしてcounterを減らすので、leak trackerは0でもdisk resourceが残る可能性があります。counterはwrapper lifetime、cleanupの成功、OS resourceの存在を同一視しません。

### 10.5 walkthrough 51: unique temp path
<!-- walkthrough -->

`env::temp_dir()`へsanitized prefix、process id、AtomicU64 suffixを結合します。slash/backslashだけをunderscoreへ変えます。異なるprocessではpidで区別し、同一processではcounterで区別しますが、古いprocessの残骸やcounter再起動と競合した場合のcreate raceはOS resultで検出します。

### 10.6 environment snapshot

`time_env_snapshot`は`TZ`、次に`LC_TIME`、なければ`LANG`を読みます。trim後に空ならNoneとし、non-Unicodeも`env::var` errorとしてNoneへ畳みます。snapshotは取得時のowned Stringで、後からenvironmentを変えても更新されません。environment mutation自体はprocess-globalであり、並列testでset/removeするとraceします。

### 10.7 walkthrough 52: LC_TIMEが空
<!-- walkthrough -->

LC_TIME="  "はNoneになり、`or_else`によりLANGへfallbackします。LC_TIMEがnon-Unicodeでも同じくNoneで、LANGが使われます。invalid encodingと未設定を診断上区別できません。

### 10.8 audit log

`log_io_event`はIoLogEventを`IoAuditRecord`へ変換し、caller提供のsinkへborrowで渡します。event name、path、bytes、capability、severity、message、duration、environment、platform、wall timestampをmetadataへ入れます。sinkは`Result<(), Box<GuardDiagnostic>>`を返し、失敗をcallerへ伝えます。

### 10.9 walkthrough 53: duration overflow
<!-- walkthrough -->

duration nanosecondsをu64へ`try_from`し、失敗時はu64::MAXへ飽和します。millisecondsは`as u64`で変換します。`std::time::Duration`は非負ですが、極端値では下位bitへのcast semanticsに注意が要ります。recordは精密計測器というより有限JSON schemaへの投影です。

### 10.10 walkthrough 54: wall clockがepoch前
<!-- walkthrough -->

SystemTime::nowがUNIX_EPOCH前ならtimestamp文字列は"0"になります。errorを返さずsentinelへ畳みます。record timestampとIoContext timestampが同じsource/単位とは限りません。

<a id="io-watcher-thread-audit"></a>

## 11. watcherを開始するまで

watcherはV15で最も長い所有権経路を持ちます。入力pathをcanonicalizeし、失敗なら元pathを保持します。空listと不存在を先に拒否し、native capabilityとplatform featureを検証します。default `WatchLimits`はmax_depth=Noneなのでrecursive capabilityも要求します。limit fieldが一つでもあればresource-limit capabilityを要求します。

exclude patternをcompileし、event channel、queue depth AtomicUsize、backend watcher、audit recorder、command channel、shared stateを構築します。最後に`std-io-watcher` threadをspawnし、JoinHandleをstate mutexへ保存してWatcherを返します。途中で失敗した場合、local backendやsenderは通常Dropするが、spawn前後のどこまでresourceが成立したかを追います。

```mermaid
flowchart TD
    P["paths + limits"] --> V["existence validation"]
    V --> C["native / recursive / limits capability"]
    C --> G["compile exclude glob"]
    G --> Q["event channel + queue depth"]
    Q --> N["notify backend + watch paths"]
    N --> A["audit + command state"]
    A --> S["spawn std-io-watcher"]
    S --> W["Watcher"]
```

### 11.1 walkthrough 55: nonexistent path
<!-- walkthrough -->

path canonicalizeは失敗して元値を残し、続くexists checkでInvalidInputになります。capability guardより前なので、権限不足より入力不在が先に報告されます。「存在を漏らしたくない」というsecurity policyの場合には、この順序が情報leakになり得ます。

### 11.2 walkthrough 56: default watch
<!-- walkthrough -->

`watch([dir], callback)`はlimitなしに見えるが、None depthをunlimited recursiveと解釈します。native Beta以上とrecursive Stable exactを要求します。最小権限で直下だけ監視したいcallerは`max_depth=Some(0)`を明示します。

### 11.3 walkthrough 57: rate limit 0
<!-- walkthrough -->

`Some(0)`ではuses_resource_limits=trueになるためcapabilityを要求するが、RateLimiter constructorでは`filter(|v| *v > 0)`によりNoneへ変わり、実際は無制限になります。0を「全event拒否」と読むと逆になります。validationでも拒否されません。

### 11.4 walkthrough 58: poll backend
<!-- walkthrough -->

environment `REML_WATCHER_BACKEND=poll`がcase-insensitiveに一致すると100ms poll intervalのPollWatcherを選びます。それ以外はRecommendedWatcherです。backend名の未知値はerrorにせずrecommendedへfallbackします。environment typoを検知しません。

### 11.5 walkthrough 59: backend callback
<!-- walkthrough -->

notify callbackはqueue depthを先にincrementし、InstantとResultをchannelへsendします。send失敗時だけdecrementします。event payloadのpath数とは無関係に、backend callback一回を一つのqueue itemと数えます。

## 12. watcher threadのevent loopとfilter

thread loopはまずcommand channelをnonblockingで確認し、次にevent channelを100ms timeoutで待ちます。event受信時にqueue depthをdecrementし、backend Errならdelay/queue metricsをIoErrorへ入れ、shared errorへ保存して終了します。成功eventはpathごとにdepth、exclude、kind、rateを評価し、許可されたものだけuser callbackへ同期送出します。

```mermaid
sequenceDiagram
    participant N as notify callback
    participant Q as mpsc queue
    participant W as watcher thread
    participant U as user callback
    participant A as audit recorder
    N->>Q: (Instant, Event), depth++
    Q->>W: recv, depth--
    W->>W: depth/exclude/kind/rate
    W->>U: callback(event) synchronously
    U-->>W: return
    W->>A: record event + delay
```

### 12.1 walkthrough 60: access event
<!-- walkthrough -->

notify `EventKind::Access`は`WatchEvent::from_kind`でNoneになり、callback/auditへ届きません。ただしhandle_event末尾のasync effectとmetrics更新はevent全体について行います。delivered listは空でaudit totalは増えません。

### 12.2 walkthrough 61: rename
<!-- walkthrough -->

ModifyKind::NameはModified一種類へ畳みます。rename元とrename先がpathsに二つ含まれれば、各pathへModifiedを作り得ます。高水準enumにrename pairはありません。consumerがatomic renameを再構成できる保証はありません。

### 12.3 walkthrough 62: exclude pattern
<!-- walkthrough -->

glob `Pattern::matches_path`はevent path全体へ適用します。base-relativeへstripしてから照合していません。pattern `target/**`がabsolute event pathに一致しないことがあります。callerはbackend path形式を考慮する必要があります。

### 12.4 walkthrough 63: depth
<!-- walkthrough -->

event pathをcanonicalizeし、失敗時はparentだけcanonicalizeしてfilenameを戻します。baseからstripできたrelative component数をu8 limitと比較します。base自身は常に許可します。directory eventとfile eventでcomponent数の意味は同じだが、symlink/canonicalizationで見かけのdepthが変わり得ます。

### 12.5 walkthrough 64: rate window
<!-- walkthrough -->

一秒より古いInstantをfrontから捨て、window長がlimit以上ならeventをdropします。境界条件は`> 1s`なのでちょうど1秒のentryは残ります。drop countはauditへ記録されず、callbackが来なかった理由を後から区別できません。

### 12.6 walkthrough 65: slow callback
<!-- walkthrough -->

callbackはwatcher thread上で同期実行されます。500ms止まるとqueueが増え、次のeventのdelayが大きくなります。rate limiterの`now`はevent処理開始時に一度取るため、一つのnotify Event内の複数pathは同じ時刻として数えます。callback panicはthreadをunwindさせるがshared errorへ変換されず、close時のjoin panicがUnexpectedEofになります。

### 12.7 effect snapshotの行方

handle_eventは専用threadのTLSへasync effectとwatch metricsを記録し、watch metricsだけ直後にtakeして捨てます。I/O effectはtakeしないのでthread内に蓄積するが、thread終了とともに消えます。外部からの主要な観測手段はaudit recorderです。

### 現行補足――Cycle 3追補: watcher burstとfilesystem transaction

watcherのOS callbackは既定1024件の`sync_channel`へ`try_send`します。受理時だけqueue depthを残し、満杯ならdepthを戻してoverflow counterを増やします。workerはcounterを観測すると`OutOfMemory`分類のIO errorへ変換して停止し、`Watcher::close`が失敗を返します。coalesceやsilent dropを選ばないため、監視漏れを成功として扱いません。

filesystem側では、PID名を事前確認して作る方式から、random create-new workspaceとdestination claimへ移りました。native artifactはcomplete markerとdirectory syncを持ち、backupが残った起動では新版markerの有無で新版採用か旧版復元を決めます。path文字列のcanonicalizeだけで競合を解決せず、「誰がclaimを持ち、どの状態がdurableか」をfileとdirectoryの状態として読みます。

## 13. close、audit ring、failure ownership

`Watcher`は`WatcherHandle`を一つ所有し、handleは`Arc<WatcherState>`を持ちます。cloneされたhandleがあっても`Watcher::drop`は同じstateへcloseを呼びます。closeはcommand senderをOptionからtakeしShutdownを一度送ります。JoinHandleもOptionからtakeして一度joinします。その後stored errorをtakeして返します。二回目以降は概ね何もせずOkになります。

```mermaid
flowchart LR
    W["Watcher / handles"] --> S["Arc<WatcherState>"]
    S --> C["Mutex<Option<command sender>>"]
    S --> J["Mutex<Option<JoinHandle>>"]
    S --> E["Arc<Mutex<Option<IoError>>>"]
    S --> A["WatcherEventRecorder"]
    CL["close"] --> C
    CL --> J
    CL --> E
```

### 13.1 walkthrough 66: explicit close
<!-- walkthrough -->

`watcher.close()`はselfをconsumeし、内部のhandle.closeを呼びます。return後にselfのDropも走り、Dropから二回目のcloseが呼ばれますが、sender/JoinHandle/errorは既にtake済みなので通常はOkになります。idempotenceはOptionのtakeで実現されます。

### 13.2 walkthrough 67: handleが先にclose
<!-- walkthrough -->

cloneされたhandleがcloseするとthreadをjoinし、元のWatcherはまだ値として存在していますが、監視は終わっています。元のWatcherのaudit snapshotはstateに残るrecordを読めます。livenessとowner lifetimeは一致しません。

### 13.3 walkthrough 68: backend error
<!-- walkthrough -->

event channelでnotify Errを受けると、IoErrorをshared errorへ保存してthreadが終了します。callerがcloseするまでerrorは表面化しません。WatcherをDropするだけだとclose resultを捨てるので、errorは観測されません。reliabilityが必要なら明示的なcloseを使います。

### 13.4 walkthrough 69: mutex poison
<!-- walkthrough -->

command/join/error mutexのlockは`expect`なので、poison時にpanicします。backend errorはResult化されますが、internal synchronization failureはResultになりません。public `close`のErrors documentationより広いpanic boundaryがあります。

### 13.5 audit ring

`WatcherEventRecorder`はbase pathsと`Arc<Mutex<State>>`を持ち、stateはtotal_eventsとVecDequeで構成されます。eventごとにtotalをsaturating_addし、capacity 64を超えたらfrontを捨てます。snapshotはrecent eventをcloneします。totalとrecent lengthは一致する必要はありません。

### 13.6 walkthrough 70: 100 event
<!-- walkthrough -->

100件のdelivery後、total_events=100となり、recentは最後の64件です。`is_empty`はtotalだけを見ます。JSON metadataには`io.watch.paths`、`events_total`、`events`を入れます。失われた先頭36件のdrop count専用fieldはありませんが、現在のsnapshotではtotalとrecent lengthの差から推測できます。

### 13.7 walkthrough 71: non-Unicode path
<!-- walkthrough -->

auditは`to_string_lossy`でpathをStringへ変換します。Unixのinvalid UTF-8 bytesはU+FFFDへ置換され、異なるraw pathが同じ表示になる可能性があります。監査JSONはraw OS path identityのlosslessな証拠ではありません。

### 13.8 OS差を隠しすぎない

supported platform checkはLinux/macOS/Windowsというcompile-time boolだけです。RecommendedWatcherのevent granularity、coalescing、rename、network filesystem対応は確認しません。現在のmacOSでのunit testの成功を、三つのplatformのwatch semanticsへ一般化することはできません。

<a id="path-value-string-glob-security"></a>

## 14. PathBufとPathの所有/借用

runtime `path::PathBuf`はstandard `PathBuf`を一つのfieldとして所有するnewtype、`Path<'a>`はstandard `Path`を借用するviewです。textのString/Strと同様にowned/borrowedを型で分けますが、OS pathは必ずしもUTF-8ではありません。表示時には`Cow<str>`のlossy変換を使います。`PathBuf::from_std`は検証を行わず、`TryFrom<&str>`や`path(Str)`はempty/NULを拒否します。constructor経路によってinvariantが異なります。

pathの「正規化」も一種類ではありません。runtime value method `normalize()`はhost OSの`std::path::Component`を使います。`normalize_path_str(text, PathStyle::Windows)`はhostに関係なくWindowsの文字列規則を実装します。`fs::canonicalize`は実filesystemへ問い合わせてsymlinkを解決します。これら三つを同じ操作としては扱いません。

```mermaid
flowchart TD
    S["&str / Str"] --> V["empty・NUL validation"]
    V --> P["runtime PathBuf owns std PathBuf"]
    P --> B["Path<'a> borrowed view"]
    P --> L["lexical normalize"]
    P --> C["fs::canonicalize: filesystem lookup"]
```

### 14.1 walkthrough 72: empty path
<!-- walkthrough -->

`path(Str::from(""))`はPathErrorKind::Emptyになります。一方、`PathBuf::new()`は空のinnerを作れます。public API自身が空pathを表現可能にしているため、「PathBufなら常に非空」はinvariantではありません。validation済みというdocは、推奨されるconstruction pathの契約です。

### 14.2 walkthrough 73: NUL
<!-- walkthrough -->

Rust StringはNULを含められますが、OS path syscallの多くはこれを拒否します。TryFromはbyte列に0があるかを検査し、NullByteとinvalid_inputを保持します。`from_std(OsString)`ならNULを含むplatform pathを未検証で包める可能性があります。

### 14.3 walkthrough 74: non-Unicode OS path
<!-- walkthrough -->

Unix OsStrのinvalid UTF-8はPathBuf内で保持できます。`components_as_strings`やdiagnosticではlossy変換を行うため、replacementが入ります。path equality/hashはinner bytesに基づきますが、audit表示は同一化し得ます。security identityを表示文字列で比較してはなりません。

### 14.4 walkthrough 75: join absolute segment
<!-- walkthrough -->

standard PathBufの`push`はabsolute segmentを受けるとplatform規則でbaseを置換し得ます。runtime `PathBuf::join`はsegmentにempty/NUL検査を行った後、pushしてnormalizeするだけで、absoluteは禁止されていません。`base=/safe`, `segment=/etc`なら結果は`/etc`になり得ます。security-sensitiveなjoinにはsandbox_pathを別途使います。

### 14.5 walkthrough 76: normalization to dot
<!-- walkthrough -->

相対の`a/..`はcomponentをpopして空になり、最後に`.`を入れます。absolute rootはroot separatorになります。`.`は「空文字列」ではなくcurrent directoryの意味を残すsentinelです。

### 14.6 PathErrorの二つのorigin

PathErrorはGenericまたはGlob contextをboxで持ちます。Globにはpatternとoffending pathがあります。effectはoptional boxed labelsで、generic validationには通常ありません。IntoDiagnosticはoriginによりcodeとmetadata構造を変えます。IoErrorと違い、platform/feature fieldを独立しては持ちません。

## 15. POSIX/Windows文字列正規化

`string_utils.rs`はfilesystemへ触れず、入力文字列を`NormalizedPath { style, root, components, is_absolute }`へparseします。Nativeはcompile targetによりPosix/Windowsを選びます。POSIXは`/`だけをseparator、Windowsは`\`と`/`の両方をseparatorとして扱います。Windows rootはdrive absolute/relative、UNC、root-relativeを区別します。

`apply_component`は空と`.`を捨て、`..`なら直前のnormal componentをpopします。popできない場合、relativeなら`..`を残し、absoluteならrootより上へは進めないため捨てます。このlexical algorithmはsymlinkの意味を知りません。`link/..`がfilesystem上でparentへ戻るとは限らない点がsecurityの核心になります。

```mermaid
flowchart LR
    I["input segment"] --> Q{"empty or . ?"}
    Q -->|yes| X["skip"]
    Q -->|no| P{".. ?"}
    P -->|no| A["append"]
    P -->|yes| R{"previous normal exists?"}
    R -->|yes| O["pop"]
    R -->|no, relative| K["keep .."]
    R -->|no, absolute| X
```

### 15.1 walkthrough 77: POSIX duplicate separator
<!-- walkthrough -->

`a//b/./c`はempty componentとdotを捨てて`a/b/c`になります。末尾separatorの情報もNormalizedPathには残りません。directory intentを末尾slashで表すconsumerにとってはlossyです。

### 15.2 walkthrough 78: leading parent
<!-- walkthrough -->

relative `../../a`は二つの`..`を保持します。次に`b/..`が来ればbだけpopします。absolute `/../../a`ではrootを越えるparentを捨てて`/a`になります。入力にtraversal tokenがあった事実はnormalized resultから失われます。

### 15.3 walkthrough 79: Windows drive absolute
<!-- walkthrough -->

`c:\tmp\..\Log`はdrive C、absolute=true、components Logとなり`C:\Log`へrenderされます。drive letterは大文字化します。component caseは保持します。

### 15.4 walkthrough 80: Windows drive-relative
<!-- walkthrough -->

`C:foo`はdrive rootだがabsolute=falseです。renderは`C:\foo`ではなく実装上、root output `C:`の後、componentsがありoutがbackslashで終わらないためbackslashを足して`C:\foo`になります。この結果はWindowsのdrive-relative semanticsをabsolute風に変える可能性があります。sourceのrender ruleを実platform semanticsと再検証すべき境界です。

### 15.5 walkthrough 81: UNC
<!-- walkthrough -->

`\\server\share\dir`はserver/shareが両方必要で、欠ければInvalidEncodingになります。rootはUNCとしてrenderし、componentsを追加します。server/shareのcase normalizationはしません。

### 15.6 walkthrough 82: root-relative Windows
<!-- walkthrough -->

`\Windows\Temp`はdriveなしのroot-relativeですが、absolute=trueとして扱われます。`is_absolute_str`の意味は「完全にdriveが確定したabsolute」と同じではありません。Windows security policyではdrive contextを別途考える必要があります。

### 15.7 join_paths_str

partsを順にnormalizeし、後続のpartがabsoluteなら既存のresultを置換します。relativeならcomponentsへ追加して再度dot処理を行います。空のpartsやempty partのerror policyを読む必要があります。file system existenceは調べません。

### 15.8 walkthrough 83: absolute reset
<!-- walkthrough -->

POSIX parts `["/safe", "sub", "/etc"]`では、最後のabsoluteがそれまでの結果を置換して`/etc`になります。一般的なpath joinとしては自然ですが、sandbox joinとしては危険です。API利用側がsemanticを選びます。

### 15.9 relative_to

baseとtargetを同じstyleでnormalizeし、root/style compatibilityを検査してshared prefix長を数えます。baseの残りcomponent数だけ`..`を出し、target remainderを続けます。Windowsのcomponent比較はASCII case-insensitive、POSIXはcase-sensitiveです。実filesystemがcase-insensitiveかどうかではなく、指定されたstyle policyで決まります。

### 15.10 walkthrough 84: case差
<!-- walkthrough -->

Windows styleで`C:\Users\A`から`c:\users\B`へのrelativeはroot/Usersを共有とみなし`..\B`になります。POSIX styleなら`Users`と`users`は別componentです。macOS volumeのcase sensitivityはNative styleの文字比較に直接反映されません。

## 16. globの列挙と順序

`path::glob`は入力validation、I/O effect記録、read capability guard、`glob_with` iterator構築、entry列挙、runtime PathBuf化、lossy文字列sortの順に進みます。MatchOptionsはcase-sensitiveで、separatorをliteral必須にせず、leading dotもliteral必須にしません。shell globと同じだと仮定せず、固定optionを見ます。

```rust
const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: false,
    require_literal_leading_dot: false,
};
```

capability guardとpattern parseの両方でI/O effectが立ちます。invalid patternでも「filesystemへ列挙した」とは限りませんが、path glob operationとしてI/O effectを持ちます。effectは実syscallの厳密なtraceではありません。

### 16.1 walkthrough 85: invalid bracket
<!-- walkthrough -->

不正なpatternはPathErrorKind::InvalidPattern、input、glob pattern、I/O effectを持ちます。diagnostic codeは`path.glob.invalid_pattern`で、auditにはpatternとeffectが入ります。offending pathはありません。

### 16.2 walkthrough 86: permission denial
<!-- walkthrough -->

read capabilityが失敗するとIoErrorをPathErrorKind::Ioへ変換します。元のIoErrorはsource chainとして保持しません。messageに埋め込み、pattern contextとsnapshot effectを付けます。security violation kindはPathError側でIoへ圧縮されます。

### 16.3 walkthrough 87: enumeration error
<!-- walkthrough -->

iterator内の1つのentryがerrorになると即座にErrを返し、それまで集めたmatchesは破棄します。partial result APIではありません。offending pathをlossy stringへ変換し、diagnosticへ残します。

### 16.4 walkthrough 88: order
<!-- walkthrough -->

filesystem列挙順はplatform依存なので、結果を`to_string_lossy`の辞書順でsortします。再現性は上がりますが、invalid Unicode path同士で置換後のstringが等しい場合のtie順はidentityを表しません。Rustのstable sortかどうかより、comparison keyのlossinessが先に問題になります。

### 16.5 dot fileとseparator

leading dotをliteral必須にしないため、patternのwildcardがhidden entryへ一致し得ます。separatorをliteral必須にしない設定の詳細はglob crate semanticsへ依存します。security filterとしてglobだけを使いません。

## 17. security policy、sandbox、symlinkの保証範囲

`SecurityPolicy`はallowed roots、allow_relative、allow_symlinks、name、digestを所有します。root追加時にlexical normalizeします。`validate_path`はsecurity capabilityをStable exactでguardし、inputをnormalizeし、残存ParentDir、relative policy、allowed root prefixを検査します。`sandbox_path`はabsolute rootを要求し、relative inputをrootへjoinし、prefix内か確認します。

```mermaid
flowchart TD
    P["input path"] --> G["security capability"]
    G --> N["lexical normalize"]
    N --> T{"parent component remains?"}
    T -->|yes| R["Traversal error"]
    T -->|no| A{"relative allowed?"}
    A -->|no| E["Relative denied"]
    A -->|yes| W{"within lexical allowed root?"}
    W -->|no| O["Outside root"]
    W -->|yes| OK["normalized PathBuf"]
```

この図の「lexical」が重要です。`starts_with`はcomponent prefixを比較しますが、symlink解決、mount、hard link、rename raceは見ません。security policyはpath文字列/構造のgateであり、OS handleをrootへ固定するopenat系sandboxではありません。

### 17.1 walkthrough 89: relative denied
<!-- walkthrough -->

policy defaultはallow_relative=falseです。`spec`はnormalize後もrelativeなのでInvalidInput/RelativePathDeniedになります。errorにはoffending、normalized、policy name/digest、security effectを付けられます。

### 17.2 walkthrough 90: allowed root
<!-- walkthrough -->

root `/workspace`、target `/workspace/src/main.reml`ならcomponent prefixで成功します。文字列prefix `/workspace2`はcomponent starts_withではfalseなので拒否されます。単純なstring prefixより安全です。

### 17.3 walkthrough 91: absolute traversal without roots
<!-- walkthrough -->

input `/safe/../etc`は先にnormalizeされ`/etc`になります。ParentDirは残りません。allowed rootsが空でrelative policyも関係なければ成功します。docの「traversal検出」は、normalize後に残るparentに限定され、入力tokenの存在を一律拒否しません。

### 17.4 walkthrough 92: sandbox relative escape
<!-- walkthrough -->

root `/sandbox`、input `../../etc`はnormalize後もleading parentが残るためTraversalで拒否されます。input `a/../../etc`も`../etc`となり拒否されます。一方`a/../etc`は`etc`となりroot内へjoinされます。これはlexically root内へ戻るため許可されます。

### 17.5 walkthrough 93: absolute replacement
<!-- walkthrough -->

sandbox_pathへabsolute `/etc`を渡すと、そのままresolvedにし、root prefix検査で拒否します。runtime PathBuf::joinのabsolute replacement riskを最終prefix checkが防ぎます。ただしroot自身がsymlinkならcanonical containmentではありません。

### 17.6 allow_symlinks field

SecurityPolicyはallow_symlinks getterを持ちますが、`validate_path`と`sandbox_path`はこのfieldを参照しません。symlink検査には別関数`is_safe_symlink`を明示的に呼ぶ必要があります。policyにfalseを設定しただけでpath traversal中のsymlinkが拒否されるとは限りません。

### 17.7 walkthrough 94: ordinary file
<!-- walkthrough -->

`is_safe_symlink`はsecurity capabilityとsymlink query capabilityをguardし、`symlink_metadata`がsymlinkでなければOk(false)を返します。falseは「危険」ではなく「symlinkではない」ということです。boolだけではsafe ordinary fileとunsafe linkを同じ二値軸へ置けないため、Errがunsafeを担います。

### 17.8 walkthrough 95: absolute symlink
<!-- walkthrough -->

targetがabsoluteならSymlinkViolation/SymlinkAbsoluteTargetで拒否します。relative targetはnormalizeし、parentが残ればSymlinkTraversalで拒否します。`dir/../file`はnormalize後にfileとなり許可されます。

### 17.9 TOCTOU

`is_safe_symlink`で確認した直後に別processがlinkを差し替え得ます。検査とopenは同じfile descriptor operationではありません。安全なboolを得たことは将来のopenを保証しません。高保証sandboxにはdirectory handle相対open、no-follow flag、post-open verificationなどが必要になります。

### 17.10 walkthrough 96: capability failure metadata
<!-- walkthrough -->

security policy guardの失敗時はPathSecurityErrorKind::CapabilityDenied、reasonにCapabilityDenied、capabilityに`security.fs.policy`、およびpolicy名/digestを持ちます。symlink queryの失敗時はcapability名が`fs.symlink.query`になります。IntoDiagnosticはkindごとのsecurity codeとflat audit keyを生成します。

### 17.11 security effect

PathSecurityErrorは生成時に、EffectSetへsecurity eventを一回記録したlabelsをboxで保持します。IO TLS effectをconsumeする設計ではなく、error固有の宣言的labelです。Path glob effectと同じ起源とは見なしません。

### 17.12 platform差

Windows drive、UNC、case、junction/reparse point、Unix symlink、macOS volume caseといった差を一つのlexical policyで完全には覆えません。本巻のcurrent testsはinvalid globとrelative violationの二件が中心で、実symlink raceやWindows pathは動的に証明されていません。

<a id="time-value-clock-extension"></a>

## 18. Timestamp/Durationの正規化

`Timestamp`と`Duration`はどちらも`seconds: i64`と`nanos: i32`を持つCopy値です。両者の違いはその意味にあり、TimestampはUNIX epoch上の点、Durationは二点の差または移動量を表します。constructorは合計nanosecondsをi128で計算し、Euclidean divisionによってsecondsと0以上1,000,000,000未満のnanosへ分解します。負値でもnanos fieldを負にしません。

```rust
let seconds = total.div_euclid(1_000_000_000);
let nanos = total.rem_euclid(1_000_000_000);
```

このcanonical formにより、deriveされたOrdが時間順と一致します。もし`(-1, -500_000_000)`のような非canonical表現を許せばfield比較が難しくなります。serde deriveはprivate fieldへ直接deserializeしますが、deriveされたDeserializeはconstructorを通らないため、noncanonicalなnanosを受け入れる可能性がある点は別途監査が必要です。型commentの「保証」はpublic constructorsに対して強く、deserialize経路のvalidationをsourceで確認しなければなりません。

```mermaid
flowchart LR
    P["seconds + nanos"] --> I["i128 total nanos"]
    I --> R{"representable range?"}
    R -->|no| E["TimeOverflow"]
    R -->|yes| D["div_euclid / rem_euclid"]
    D --> C["canonical seconds, 0<=nanos<1e9"]
```

### 18.1 walkthrough 97: positive carry
<!-- walkthrough -->

`Timestamp::try_from_parts(1, 1_500_000_000)`はtotal 2.5秒となり、`(2, 500_000_000)`へ正規化されます。from_partsは同じ処理のあと、errorならpanicする便宜APIです。

### 18.2 walkthrough 98: negative borrow
<!-- walkthrough -->

`Duration::from_parts(0, -1)`はtotal -1nsで、Euclidean分解によりseconds=-1、nanos=999,999,999となります。`is_negative`はseconds<0だけを見ますが、canonical formなので正しいです。nanosが正でも全体は負です。

### 18.3 walkthrough 99: negative half second
<!-- walkthrough -->

`Duration::from_parts(-1, 500_000_000)`は-0.5秒です。人がfieldを見て「-1.5秒」と読み違えやすい表現です。totalはseconds*1e9+nanosなので、正規化表現の規則を先に理解しておきます。

### 18.4 walkthrough 100: range edge
<!-- walkthrough -->

最大はi64::MAX秒+999,999,999ns、最小はi64::MIN秒ちょうどです。負側に対称な追加fractionはありません。`split_total_nanos`がinclusive rangeを検査します。

### 18.5 panic APIとResult API

`from_parts`、`add_duration`、free `duration_between`はoverflowでpanicします。`try_from_parts`、`checked_add_duration`はTimeErrorを返します。runtime外部入力やuntrusted timestampにはResult版を選びます。free `add_duration`もpanic版を呼びます。

### 18.6 walkthrough 101: duration_between extremes
<!-- walkthrough -->

i64::MIN秒とi64::MAX秒のTimestamp差はDurationの表現範囲を超え、`duration_between`はexpectでpanicします。Timestamp二点がそれぞれvalidでも、その差がvalidとは限りません。manual/system clockの通常近傍では問題になりにくいですが、fuzz入力では重要です。

### 18.7 SystemTimeのepoch前

`Timestamp::from_system_time`はduration_sinceが成功なら正の値、errorならerror.durationを負の値にします。UNIX_EPOCH-1nsはcanonicalな(-1, 999,999,999)になります。time crateのOffsetDateTime表現範囲はTimestampのi64全域より狭いので、format時に別のoverflowが起こり得ます。

## 19. ClockProviderとsystem clock

`ClockProvider: Send + Sync`はwall `now`、`monotonic_now`、`sleep_until`の三操作を持ちます。global `CLOCK`は`RwLock<ClockState>`でprovider Arc、mode、profileを保持します。callerはread lock中にproviderをcloneし、lockを解放してからmethodを呼びます。slow sleep中にglobal write lockを保持しません。

SystemClockAdapterは作成時の`Instant`と、同時点のSystemTime由来のTimestampをbaseとして保存します。wall `now`は毎回SystemTimeを読みます。monotonicは現在Instant-base Instantのelapsedをbase Timestampへ足します。戻り型をTimestampへ統一するため、monotonic valueにもepoch風の数が付きますが、意味はadapter起動時のwallを基準にした単調軸です。

```mermaid
flowchart TD
    S["SystemClockAdapter::new"] --> BI["base Instant"]
    S --> BT["base SystemTime Timestamp"]
    W["now"] --> SN["SystemTime::now"]
    M["monotonic_now"] --> EL["Instant::now - base Instant"]
    EL --> ADD["base Timestamp + elapsed"]
```

### 19.1 walkthrough 102: wall clock adjustment
<!-- walkthrough -->

OS wall clockが後ろへ調整されれば、二回の`now()`の戻り値は減少し得ます。monotonic_nowはInstantのelapsedに基づくため、同じadapter lifetimeの間は減少しません。これがtimeout計算にwallを使わずmonotonicを使う理由です。

### 19.2 walkthrough 103: adapter reinstall
<!-- walkthrough -->

`install_system_clock`は新しいSystemClockAdapterを作ります。monotonic baseが再設定されるため、reinstall前後でmonotonic Timestampの連続性は保証されません。modeは同じSystemでもprovider generationが変わります。

### 19.3 walkthrough 104: sleep zero
<!-- walkthrough -->

public `sleep(0)`はまずmonotonic_nowを呼び、deadline=currentにします。その後providerのsleep_untilがもう一度currentを取得し、deadline<=currentで即returnします。少なくとも複数のtime call metricが増え得ます。API一回とmetrics calls一回は同義ではありません。

### 19.4 walkthrough 105: sleep latency
<!-- walkthrough -->

System sleep_untilはcurrentを取得し、差をStdDurationへ変換してthread::sleepします。record_time_callにはsleep実時間を入れます。scheduler oversleepを補正せず、deadline到達後のactual currentを返しません。

### 19.5 metrics名の注意

`TimeSyscallMetrics`という名でもVirtualClock/ManualClockのmethodはzero latency callを記録します。callsはOS syscall数ではなくprovider time operation数に近いです。平均latency比較ではmodeを必ず一緒に見ます。

## 20. VirtualClockとManualClock

VirtualClockはMutex内にwall_nowとmonotonic_nowを持ちます。advanceは負のdurationを拒否し、両方へ同じdeltaを足します。sleep_untilはdeadlineがfutureならmonotonicをdeadlineへ設定し、同じ差をwallへ足します。実threadを寝かせないのでdeterministic testに向きます。

ManualClockは同じ二値にtick_quantumとauto_advanceを加えます。しかしManualClock自身はpublicなexternal tick methodを持ちません。auto_advance=falseのsleepはerrorになり、外部がproviderをdowncastしてstateを進めるAPIもtraitにはありません。名前上のmanual tickと実用経路の間には制約があります。

```mermaid
stateDiagram-v2
    state Virtual {
      [*] --> Ready
      Ready --> Ready: advance(delta)
      Ready --> Ready: sleep_until jumps exactly
    }
    state Manual {
      [*] --> Waiting
      Waiting --> Failed: future sleep and auto=false
      Waiting --> Advanced: future sleep and auto=true / ceil to quantum
    }
```

### 20.1 walkthrough 106: virtual independent origins
<!-- walkthrough -->

wall start=100秒、monotonic origin=0秒で作れます。1秒advanceした後はwall=101、mono=1になります。sleep deadlineはmonotonic axis上のTimestampとして渡します。二軸は同じnumeric rangeであっても混同しません。

### 20.2 walkthrough 107: virtual past deadline
<!-- walkthrough -->

deadline<=monotonicならstateを変えずOkとなります。time callはzero latencyで一回記録します。wallも戻りません。

### 20.3 walkthrough 108: manual quantum
<!-- walkthrough -->

quantum=10ms、現在0、deadline=15ms、auto=trueならsteps=ceil(15/10)=2となり、20ms進みます。deadlineを5ms overshootします。sleep後の時刻がdeadlineと等しいとは限らず、「少なくともdeadline」を保証します。

### 20.4 walkthrough 109: manual auto=false
<!-- walkthrough -->

future deadlineではSystemClockUnavailable kindのエラーを返します。TimeErrorKindにManualAdvanceRequiredがないため、clock availabilityのエラーへ集約されます。区別はmessageで行います。

### 20.5 walkthrough 110: invalid quantum
<!-- walkthrough -->

0または負のquantumはInvalidFormatになります。時間算術エラーではなく、configuration formatのエラーとして扱います。extension decodeの成功後、provider constructionで失敗する経路です。

### 20.6 Mutex poison

virtual/manualのstate lockがpoisonされた場合は、SystemClockUnavailableへ変換します。IO watcherの内部mutexがexpectでpanicするのと異なり、time providerはResultで返します。同じruntimeでもpoison policyは統一されていません。

## 21. global CLOCKとextension初期化

`CLOCK`はprocess-wideで、installはwrite lockを取りprovider/mode/profileを一括更新します。既存Arc cloneを取得済みのcallは旧providerを使い続けられます。installとcallが競合してもmemory safetyは守られるが、切替時点に線形な全callが新modeへ揃うとは限りません。

`TIME_EXTENSION_INIT: OnceLock<Result<(),TimeError>>`は、最初の`now`などの呼び出し時にenvironmentを一度だけ読みます。mode envがなければOkを保存します。invalid modeならErrを保存し、以後はそれをcloneして返し続けます。optionalなenv値のparse失敗は多くがNoneへ畳まれ、defaultへ進みます。

```mermaid
flowchart TD
    A["first now/monotonic/sleep"] --> O{"OnceLock set?"}
    O -->|yes| R["clone cached Ok/Err"]
    O -->|no| E["read REML_E2E_TIME_MODE"]
    E -->|absent| K["cache Ok, keep current clock"]
    E -->|invalid| F["cache Err forever"]
    E -->|valid| C["build config and install provider"]
    C --> K
```

### 21.1 walkthrough 111: invalid mode
<!-- walkthrough -->

`REML_E2E_TIME_MODE=warp`で最初にnowを呼ぶと、InvalidFormatがOnceLockへ保存されます。後からenvをsystemへ直しても、同じprocessではretryしません。restartするか、RunConfig applyの順序を考える必要があります。

### 21.2 walkthrough 112: invalid tick
<!-- walkthrough -->

mode=manual、tick ms=`abc`の場合はparse::<i64>().ok()でNoneになり、既定の1msを使います。typoはエラーになりません。modeだけがstrictで、他のfieldはlenientという非対称になっています。

### 21.3 walkthrough 113: invalid bool
<!-- walkthrough -->

auto advance=`yes`はNoneになり、manualのdefaultであるfalseを使います。将来sleepでエラーになるまで、configurationのtypoが表面化しません。

### 21.4 walkthrough 114: RunConfig apply
<!-- walkthrough -->

`apply_time_extension_from_run_config`はextensions["time"]をserde decodeしてproviderをinstallした後、OnceLockへOkをsetしようとします。すでにOnceLockがset済みならsetは無視されますが、providerのinstall自体は完了しています。以後、ensureは以前のcached Errを返す可能性があり、providerが変わってもpublicなnowが失敗し続ける境界を検討すべきです。

### 21.5 walkthrough 115: no extension
<!-- walkthrough -->

explicit applyでNoneの場合は、system clockを新規installし、mode Systemを返します。environment modeがあっても、この関数自体はenvを読みません。どちらが先に呼ばれるかでproviderが変わります。

### 21.6 global test isolation

time testsの中には、virtualをinstallして最後にsystemへ戻すものがあります。しかし、panicするとrestoreされません。Rust test runnerがtime testsを並列に動かすと、global stateへ同時に触れます。dedicated lockやRAII resetがsourceにない部分では、testの成功を強いparallel isolationの証拠にはしません。

## 22. time effectとmetrics

TIME_EFFECTS、TIME_METRICS、TIME_CLOCK_MODEはthread-localなCellです。provider operationは`record_time_call`でtime effectのbit/count、calls、total/max latencyを更新します。modeはpublic wrapperがglobal stateから読み取り、別のTLS cellへ書き込みます。metricsのtake時にはcurrent modeをsnapshotへ付け、metrics本体をdefaultへ戻します。ただし、mode cellはresetしません。

### 22.1 walkthrough 116: effectとmetricsを別々にtake
<!-- walkthrough -->

time effect snapshotを取ってもmetricsは残ります。metricsを取ってもeffectは残ります。この二つは独立したCellです。test setupでは両方をclearする必要があります。

### 22.2 walkthrough 117: empty metrics
<!-- walkthrough -->

callがなくても、take_time_syscall_metricsはensure initとrecord_current_clock_modeを行い、calls=0のままclock_mode=Some(Systemなど)を返します。modeが存在することは、callが存在することを意味しません。

### 22.3 walkthrough 118: cross-thread provider
<!-- walkthrough -->

providerはglobalなので、別threadからも同じmodeが見えます。しかし、metrics/effectsは各threadに分かれています。workerでnowを呼び、mainでtakeしてもcalls=0になり得ます。watcherと同じ観測境界です。

### 22.4 saturating metrics

callsとtotal latencyはsaturating addで加算され、maxは最大値を保持します。overflowでpanicしない代わりに、飽和した事実を示すflagはありません。長寿命のprocessでsnapshotを定期的にconsumeしないと、精度が落ち得ます。

<a id="time-timezone-format-diagnostic"></a>

## 23. timezone capabilityとfixed offset

`Timezone`はname Stringとoffset Durationだけを持ちます。zone rule、transition table、abbreviation historyはありません。`timezone(name)`はlookup capabilityをBeta以上でguardしたうえで、三件の限定IANA表、UTC/GMT/Z/Etc/UTC、およびUTC/GMT prefixまたは符号付きoffsetをparseします。localは別のcapabilityで、`OffsetDateTime::now_local()`から呼び出し時点のoffsetを一つ取得します。

```mermaid
flowchart TD
    N["timezone name"] --> G["time.timezone.lookup capability"]
    G --> I{"IANA fixed table?"}
    I -->|yes| T["Timezone(name, fixed offset)"]
    I -->|no| O{"UTC/GMT/signed offset?"}
    O -->|yes| T
    O -->|no| E["InvalidTimezone + env snapshot"]
```

### 23.1 walkthrough 119: Asia/Tokyo
<!-- walkthrough -->

case-insensitive lookupにより、nameはtable正準の`Asia/Tokyo`、offsetは+9hになります。DSTがないzoneなので現行例では実用値に近いものの、tzdb versionは持ちません。

### 23.2 walkthrough 120: Europe/London夏
<!-- walkthrough -->

tableは常に0です。夏時間の+1hを適用しません。timestampをJulyとしてもoffsetは変わりません。IANA名を保持することとIANA ruleを実装することは別です。

### 23.3 walkthrough 121: America/New_York夏
<!-- walkthrough -->

常に-5hで、夏の-4hになりません。convert_timezoneはfrom/to offset差だけをtimestampへ加えるため、civil time変換ではなく固定offset座標変換です。

### 23.4 walkthrough 122: `UTC+09:30`
<!-- walkthrough -->

hours/minutesをparseし、34200秒のoffsetとcanonical name `UTC+09:30`を作ります。±18hが上限で、18:01は最終range checkで拒否します。

### 23.5 walkthrough 123: `UTC+`
<!-- walkthrough -->

prefix後のspecが`+`でbodyが空なら、parse_offset_componentsはSome(0)を返します。`UTC-`も0として成功し、canonicalなUTCになります。表記として不完全でも現行parserは受け入れます。strict input validationを追加するなら、dataset/testを更新します。

### 23.6 walkthrough 124: local
<!-- walkthrough -->

localは現在時点のoffsetを取得し、canonicalな`UTC±HH:MM`名を作ります。zone identityや将来のtransitionは失われます。hermetic CIではnow_localが失敗し、TimeErrorへenvironment snapshotを付けます。testもfailureを許容しています。

### 23.7 convert_timezoneの意味

`ts + (to.offset - from.offset)`を計算します。一般的なinstant Timestampでは、timezone変換してもepoch値を変えず表示offsetだけを変える設計もありますが、現行APIは数値を移動します。これは「local wall coordinateの変換」として読む必要があります。命名だけからinstant-preservingとは仮定しません。

### 23.8 capability actual stage

timezone guard失敗時、TimeErrorにはrequiredとしてAtLeast Betaを入れますが、actualはNoneです。guard error detailをmessageに使います。IO bridgeの成功probe metadataとは別系統であり、stage audit schemaは統一されていません。

## 24. RFC3339/Unix/custom format

`TimeFormat`はRfc3339、Unix、Custom(String)の3種類です。format/parseの前にLocaleIdを`TIME_LOCALE_TABLE`と照合し、statusとformat supportを検査します。localeを省略するとundになります。locale承認後、RFC3339はtime crateのwell-known format、Unixは独自decimal、Customはpattern translatorとtime format_descriptionを使います。

```mermaid
flowchart LR
    V["Timestamp / Str"] --> L["validate LocaleId + status"]
    L --> K{"TimeFormat"}
    K --> R["time::Rfc3339"]
    K --> U["custom Unix decimal"]
    K --> C["ICU/native pattern resolver"]
    C --> D["time format_description"]
    R --> X["TextString / Timestamp"]
    U --> X
    D --> X
```

### 24.1 walkthrough 125: Unix 1.5
<!-- walkthrough -->

formatはtotal nanosのabsolute値をsecondsとnanosに分け、末尾zeroを削って`1.5`にします。parseはfractionを9桁に右paddingして500,000,000nsにし、round-tripします。

### 24.2 walkthrough 126: Unix -0.5
<!-- walkthrough -->

Timestamp canonical(-1,500,000,000)のtotalは-0.5秒です。formatはsignをtotalから取り、`-0.5`を出力します。parseはsignを整数+fraction全体へ掛けて同じcanonical formへ戻します。

### 24.3 walkthrough 127: bare sign
<!-- walkthrough -->

input `-`はsign=-1、digitsが空、seconds=0、fractionなしとなり、total 0で成功します。`+`も0、`.`もempty integer/empty fractionで0になり得ます。numeric grammarとしては厳密ではありません。current datasetがこのedgeを拒否する証拠はありません。

### 24.4 walkthrough 128: 10桁fraction
<!-- walkthrough -->

`1.1234567899`では、loopが全charのdigit性を検査しますが、最初の9桁だけを保存し、最後の9を捨てます。結果は1.123456789秒で、errorにもroundingにもなりません。precision loss policyを明記する必要があります。

### 24.5 walkthrough 129: RFC3339 offset
<!-- walkthrough -->

OffsetDateTime parserは入力offsetをinstantへ変換し、TimestampはUTC epoch nanosだけを持ちます。format側はTimestampからUTC OffsetDateTimeを作るため、出力は通常Z表記になります。元offset文字列はround-tripしません。

### 24.6 custom parse fallback

まずOffsetDateTimeとして試し、失敗した場合はPrimitiveDateTimeをUTCと仮定し、さらにDateだけの場合はmidnight UTCを仮定します。同じpatternがoffsetを含まない場合、暗黙にUTCになります。local timezoneは使いません。

### 24.7 walkthrough 130: date only
<!-- walkthrough -->

pattern `[year]-[month]-[day]`と`1970-01-02`はDate parseへ進み、00:00:00 UTC（epoch+86400秒）になります。localeやenvironment TZはoffsetに影響しません。

### 24.8 text effect

parse開始時はinput byte長、format成功時はoutput byte長を`record_text_unicode_event`へ渡します。time effectではなくtext Unicode effectに記録します。output前にformatが失敗した場合、Unicode eventが記録されない場合があります。

## 25. ICU風translatorとlocale table

Custom patternに`[`が一つでもあれば、time crate native記法としてそのまま返します。含まれていなければICU風tokenを訳します。対応しているのはy、M（数値）、d、H、m、s、Sだけで、textual month、timezone、weekday、12-hour/AM-PMなどは未対応です。同じletterのrun lengthを数え、subsecondは9桁へclampします。

### 25.1 walkthrough 131: `yyyy-MM-dd`
<!-- walkthrough -->

yyyyはfull year、MMはzero-padded numeric month、ddはzero-padded dayへ変換されます。hyphenはliteralとしてそのまま出力します。

### 25.2 walkthrough 132: `MMM`
<!-- walkthrough -->

Mのlength 3はtextual month unsupportedとしてInvalidFormatになります。ja-JPがsupportedでも日本語月名にはなりません。locale表のsupports_customは「すべてのlocale表現への対応」ではなく、subset translatorが利用可能という意味です。

### 25.3 walkthrough 133: quote
<!-- walkthrough -->

`yyyy'年'MM'月'`では、quote内のliteralをoutputへ直接追加します。二つのquoteは単一のapostropheになります。閉じquoteがない場合、consume_literalはEOFまで読み、Errorを返しません。unterminated quoteをstrictに拒否しません。

### 25.4 walkthrough 134: patternに`[`を含む
<!-- walkthrough -->

ICU literalとして`[`を含めたつもりでも、resolverはpattern全体をnative formatとして扱います。syntax modeを明示的なenumで持たずheuristicで選ぶため、mixed notationのerror位置が分かりにくくなります。

### 25.5 locale table

und、ja-JP、tr-TRはsupportedで、3つのformatすべてがtrueです。az-Latn、zh-TWはPlannedで、format別flagがtrueでもstatus checkが先に失敗します。fallbackは提案messageに使うだけで、自動fallbackはしません。表のcommentには別repository `kestrel`の絶対pathがSourceとして残っており、生成scriptのprovenanceが現repositoryから再現可能かは未確認です。

### 25.6 walkthrough 135: planned locale
<!-- walkthrough -->

az-Latn + RFC3339は、supports_rfc3339=trueでもstatusがPlannedのためInvalidFormatになり、`try tr-TR`をmessageへ入れます。feature availabilityとlocale parse成功を分けるV14の原則がtimeにも続いています。

### 25.7 walkthrough 136: unknown locale
<!-- walkthrough -->

LocaleIdとしてparseできてもtableにないen-USはunknown locale errorになります。一般的なRFC3339がlocale非依存に見えても、現行APIはtable登録を要求します。

## 26. TimeErrorからParseError/Diagnosticへ

TimeErrorは4つのkindとmessageに加え、timestamp、timezone、format pattern、locale、platform、capability、required/actual stage、environment timezone/localeを所有します。IntoDiagnosticはdomain runtime、kind default code、`extensions.time` object、flat `time.*` audit metadataを作ります。errorがsource chainを持つ設計ではありません。

`time_error_to_diagnostic`はphaseを受け、phaseがparseならdomainをparser、それ以外ならtimeへ変え、plain noteと`time.phase`/`time.kind`を追加します。`time_error_to_parse_error`はcallerが渡したSpanをstart/end metadataへ入れ、TimeError cloneのtime extensionを移します。Time parser自身が入力offsetを計算してSpanを作るわけではありません。

```mermaid
flowchart LR
    E["TimeError"] --> D["IntoDiagnostic: runtime"]
    E --> H["time_error_to_diagnostic"]
    H --> P{"phase == parse?"}
    P -->|yes| PD["domain parser"]
    P -->|no| TD["domain time"]
    E --> PE["ParseError + caller Span"]
```

### 26.1 walkthrough 137: invalid timezone
<!-- walkthrough -->

`UTC+99:99`ならTimeErrorへtimezone inputとenv snapshotを入れ、codeは`time.invalid_timezone`になります。extensionsとauditの両方にtimezoneを複製します。messageはkind名を自動prefixせず、constructorの内容を使います。

### 26.2 walkthrough 138: parse phase
<!-- walkthrough -->

custom parse失敗を`time_error_to_diagnostic(err,"parse")`へ渡すと、domainはparserになります。直接`err.into_diagnostic()`を呼んだ場合はruntimeのままです。同じerrorでも、call siteがdomainを決めます。

### 26.3 walkthrough 139: Span
<!-- walkthrough -->

input全体のSpanをcallerが渡せば、ParseErrorは全体を指します。TimeErrorはfractionの何文字目が不正かを持たないため、helperは精密なoffsetを再構成しません。詳細なparser diagnosticにはformat.rs側でpositionを保存する拡張が必要になります。

### 26.4 environment privacy

TZ/LC_TIME/LANGをauditへ入れるのはdebugに有用ですが、environment metadataはdeployment情報になり得ます。現行codeはredaction policyを持ちません。外部送信するaudit sink側でpolicyが必要です。

### 26.5 platform field

TimeError::new時に`std::env::consts::OS`をstaticに保存します。これは実行されるcross-compile targetの値であり、build hostの値ではありません。testはcurrent macOSだけを観測します。

## 27. 横断case: 設定fileを安全に読み、時刻付き監査を残す

ここまで部品ごとに読んできましたが、利用者の仕事は部品名を覚えることではありません。たとえばservice起動時に設定fileを読むという一見単純な仕事でも、実装上はpathの組み立て、sandbox判定、capability確認、handleのopen、byteのread、UTF-8 decode、時刻の取得、診断へのcontext付与が連鎖します。この節では、その連鎖を「どの保証を誰が与えるか」という観点から再構成します。

題材は、管理者が指定したrootの下にある`config/app.toml`を読み、処理時刻と結果を監査へ残す処理です。重要なのは、便利な一個の関数が安全性を一括して提供するとは考えないことです。`path::security`が与えるのはlexical containment、`FsAdapter`が与えるのはcapability stage確認、`File`が与えるのはhandle ownership、`Reader`が与えるのはpartial progressの抽象、`TextReader`が与えるのはincremental UTF-8、clockが与えるのは選択されたprovider上の現在値です。これらを合成したcall siteだけが、applicationとしての保証を定義できます。

```mermaid
flowchart LR
    I["root + relative input"] --> V["PathSecurityPolicy::validate_path"]
    V --> S["sandbox_path"]
    S --> O["File::open / FsAdapter guard"]
    O --> R["Reader / read_to_end"]
    R --> U["TextReader UTF-8 decode"]
    U --> C["ClockProvider::now"]
    C --> A["structured audit"]
    V -. lexical only .-> Q["symlink query / canonical policy"]
```

### 27.1 入力境界を先に固定する

最初にrootを信頼済みの設定値として固定し、利用者入力はrelative pathに限定します。`PathBuf::from_std`を通すだけでは空文字やNULのvalidationを必ずしも受けないため、どのconstructorを入口にするかを明記します。Windows文字列を受けるAPIなら`normalize_windows`、host pathを受けるAPIならcomponent basedのlexical normalizeというように、styleを曖昧にしません。

ここで`normalize`という名前だけを根拠に安全だと判断してはいけません。`a/../b`を`b`へ畳むことはできても、途中のcomponentがsymlinkであるか、mount pointを跨ぐか、check後にdirectory entryが置換されたかは分かりません。security policyの`allow_symlinks` fieldが存在していても、現行の`validate_path`と`sandbox_path`はそれを参照しません。したがって「falseにしたからsymlinkを拒否した」というレビュー結論は誤りです。

### 27.2 walkthrough 140: 正常なrelative path
<!-- walkthrough -->

入力rootを`/srv/reml`、relativeを`config/app.toml`とします。component列はParentDirを含まず、join後のlexical normalizeの結果は`/srv/reml/config/app.toml`となります。component-wiseの`starts_with(root)`が成立し、sandbox結果を返します。この時点でfileの存在、種別、symlinkの不在、read権限はまだ確認されていません。

### 27.3 walkthrough 141: `..`を含む入力
<!-- walkthrough -->

入力が`../../etc/passwd`なら、joinしてnormalizeしたcandidateはroot外へ出ます。security errorとなりopenへ進みません。これは明瞭な早期拒否です。一方、root内のsymlink `config/link -> /etc`を経由する`config/link/passwd`はlexicalにはroot内のままです。前者が防げた事実を後者の保証へ拡張してはなりません。

### 27.4 capability checkの粒度

openの前に`FsAdapter`は操作に応じたcapability guardを呼びます。readはBeta以上、permission read/modifyの一部はStable exactという違いがあります。StageIdの成功はprocess-wideな`OnceCell`へcacheされるので、同じ操作classの二回目以降はpolicy objectを再照会しません。長時間動作するprocess内でpolicyを動的に下げたい設計なら、このcacheは「高速化の詳細」ではなくsemanticsに関わります。

capabilityを確認できてもOS permissionが保証されるわけではありません。逆にOSが読めてもlanguage policyにより拒否されることがあります。診断ではrequired stage、actual stage、OS由来のIoError kindを混ぜずに持つ必要があります。利用者に「permission denied」とだけ表示すると、どちらを変更すべきか判断できません。

### 27.5 walkthrough 142: cache後のpolicy変更
<!-- walkthrough -->

最初のreadがBeta policy下で成功し、read StageIdがcacheされたとします。その後test doubleのpolicyをAlphaへ差し替えて同一processで再度readします。cache hit側はguardを再実行せずbridge probeだけを記録するため、二回目もstage判定を通過し得ます。この振る舞いをtestするならprocess-global状態を隔離するか、cacheを注入可能にする設計変更が必要です。

### 27.6 handle ownershipとcontext

openが成功したら`File`は標準library handle、表示用path、`FileHandleGuard`を所有します。error contextへpathを残したい場合、open前の候補pathとopen後のFileが持つpathのどちらを正準とするか決めます。相対入力をそのまま記録するとincident時にcwdが不明で再現できず、絶対pathを記録するとdeployment構造やtenant名を漏らし得ます。`IoContext`は構造を提供しますが、redaction policyまでは提供しません。

`File`のDropが`fs_sync` effectを記録する点にも注意します。これは実際に`sync_all` syscallを呼んだという証拠ではありません。durabilityが必要なら明示的なsync成功を業務結果に含め、Drop時のeffectを代替にしません。監査metricは観測したsoftware eventであり、hardwareへ永続化されたことの証明書ではありません。

### 27.7 walkthrough 143: open失敗
<!-- walkthrough -->

候補pathが存在しない場合、標準I/O errorはNotFoundへ圧縮され、IoErrorへpathとoperationを付加できます。元の`std::io::Error` source chainは保持されないため、OS固有のerrnoを後段で再取得できるとは限りません。診断要件がerrnoを必要とするなら、変換点でmetadataとして保存する変更が必要です。

### 27.8 byte列を最後まで読むとは何か

Reader contractでは一回の`read`が要求長より短くてもEOFではありません。設定file loaderは通常loopして0を受けるまで集めます。`read_exact`なら途中のEOFをUnexpectedEofとして扱いますが、可変長file全体を読むにはlengthを先に知る必要があります。metadata lengthを予約容量に使うことはできるものの、open後にfileが変化し得るため正確な終了条件にはなりません。

巨大fileへの防御もReader trait自身にはありません。`read_to_end`相当を無制限に使えばmemory exhaustionへ繋がります。設定fileならapplication側で最大byte数を定め、limit+1まで読んで超過を検出します。これは「外部入力を読む」機能の一部であって、performance tuningだけではありません。

### 27.9 walkthrough 144: short read
<!-- walkthrough -->

8 KiBのbufferを渡して最初のreadが120 byteを返します。loaderは120 byteで完了と判断せず、残りのcapacityまたは新しいbufferへreadを続けます。次に0が返ればEOFです。途中でInterrupted相当がどのkindへ写るか、retryを標準libraryへ任せるかcall siteで行うかもsource上で確認します。

### 27.10 UTF-8 decodeと失敗後state

byte列をTextReaderへ渡すと、BOMやmulti-byte sequenceがchunk境界を跨いでもstateを保ちます。Error policyではinvalid sequenceで失敗し、Replace policyではreplacement characterを出します。重要な違いは、line readerがinvalid UTF-8を検出した時点で内部line bufferをすでに消費している場合があることです。失敗後に同じreaderからraw bytesを回収できるとは仮定しません。

設定syntax parserへ渡す前に文字encoding policyを決めます。静かな置換はavailabilityを上げますが、identifierやsecretのbyteが変化して別の意味になる可能性があります。設定fileではErrorを選び、利用者向け文書入力ではReplaceを選ぶ、といったdomain別policyが必要です。

### 27.11 walkthrough 145: BOM分割
<!-- walkthrough -->

UTF-8 BOMの先頭二byteだけが最初のchunk、三byte目と本文が次のchunkに来ます。decoderは最初のchunkを文字として確定せずpending stateへ置きます。次のchunkでBOMと認識し、本文だけを返します。各chunkを独立に`from_utf8`する実装へ置換するとこのcaseが壊れます。

### 27.12 時刻を取得して監査へ束ねる

読み込み成功時刻を取るなら、wall clockかmonotonicかを選びます。人間向けaudit timestampにはwallが必要ですが、duration測定にはmonotonicが適します。system providerのmonotonic値は「起動時wall timestamp + Instant経過」で表現され、providerの再installではbaseが変わります。異なるprovider lifetimeを跨いだ値の比較を暗黙に行いません。

locale付き表示は監査の正準値と分けます。正準recordにはnormalized TimestampかRFC3339 UTCを用い、表示時にlocale/timezoneを適用します。`convert_timezone`はinstantを保った表示変換ではなくoffset差分だけtimestamp数値を変える実装なので、保存用timestampへ適用すると別instantとして扱われる危険があります。

### 27.13 walkthrough 146: audit record
<!-- walkthrough -->

recordに`candidate_path_hash`、read byte数、decode policy、clock mode、normalized timestamp、result codeを入れます。表示用messageにはlocalized timeを生成しても、正準timestampを上書きしません。effect metric snapshotはTLSかつ破壊的取得なので、record生成とmetrics exporterのどちらが先にsnapshotするかを決めます。

### 27.14 failure matrix

この一連の処理には少なくとも四つの失敗面があります。path policy拒否、capability拒否、OS I/O失敗、text/time変換失敗です。すべてをIoErrorへ潰すとdiagnostic domainが失われます。逆にすべてを別型のまま上へ漏らすとapplication APIが扱いにくくなります。境界型を作るなら、source domain、operation、safe path identity、required/actual capability、retry可能性を失わないsum typeが望ましいです。

「retry可能」はerror kindだけから決めにくいです。NotFoundはconfigurationでは恒久的ですが、watcher直後のatomic replaceでは一時的かもしれません。PermissionDeniedもOS policy変更待ちなのかlanguage stage不足なのかで対応が異なります。source code完全解説として重要なのは、enum一覧ではなく、判断に必要な情報がどの変換で落ちるかを追跡することです。

## 28. 横断case: watcherで更新を検出しvirtual timeでtestする

次の題材は、設定directoryを監視し、変更後に一定時間待って一度だけreloadするdebounce処理です。watcherとvirtual clockを組み合わせれば決定的testが書けそうに見えます。しかし現行実装ではwatcher backendが実threadとOS callback、clockはprocess-global provider、auditとmetricsはthread-localであり、単純にvirtual timeへ替えるだけでは完全な決定性は得られません。

### 28.1 event deliveryを四段に分ける

notify backendのcallbackはeventをmpscへ送り、専用threadが受信し、filter/rate limitを通して利用者callbackを同期呼び出しし、その後auditへ記録します。したがってslow callbackはbackend callbackそのものを直接止めなくても、channel backlogを増やします。channelがunboundedならmemory pressureが生じ、boundedへ変えればdrop/backpressure policyが新たに必要になります。

```mermaid
sequenceDiagram
    participant OS as OS/notify
    participant N as notify callback
    participant Q as mpsc queue
    participant W as watcher thread
    participant U as user callback
    OS->>N: raw event
    N->>Q: send
    Q->>W: recv
    W->>W: classify/filter/rate
    W->>U: synchronous callback
    U-->>W: return
    W->>W: append audit
```

### 28.2 walkthrough 147: burst更新
<!-- walkthrough -->

editorがtemporary fileを書き、renameし、metadataを更新すると、複数のraw eventが短時間に到着します。現行watcherはrenameをModified相当へ圧縮し、access eventを無視します。application callbackがModifiedごとにreloadすれば中間stateを読む可能性があります。debounce/coalescingは現行watcherの保証ではなく利用側の責任です。

### 28.3 recursion defaultを読む

optionsの`max_depth=None`は「深さ制限なし」であり、non-recursiveの意味ではありません。defaultでdirectory subtree全体を監視し得ます。巨大treeやbuild outputを含むrootではevent量が跳ね上がります。API名だけでdefault安全性を判断せず、constructorとbackend登録modeまで読みます。

### 28.4 walkthrough 148: depth誤認
<!-- walkthrough -->

利用者がNoneをdepth 0と誤認し、repository rootを渡します。target directoryの大量更新がqueueへ流れます。filterがpath patternを持っていてもbackend subscription自体の負荷をなくすとは限りません。明示的なdepthと監視root縮小の双方を検討します。

### 28.5 rate limit zeroの二重解釈

capability側では`max_events_per_second=Some(0)`がresource-limit capability要求を発生させる一方、RateLimiter側では0をunlimitedとして扱います。この不一致は値域仕様の問題です。0をdisable、unlimited、invalidのどれにするかを一箇所で定義し、guardとruntimeが同じ型を共有すべきです。

### 28.6 walkthrough 149: zero rate
<!-- walkthrough -->

Some(0)で開始すると高いstageを要求される可能性があるため、policy次第でstartが拒否されます。要求を満たして開始すると今度はeventを無制限に通します。この挙動は「毎秒0件」を期待したtestの想定と逆になります。boundary testにはcapability判定とevent deliveryの両方が必要です。

### 28.7 virtual timeが支配できる範囲

VirtualClockのsleepはtimestampを指定量だけ進めます。ManualClockはquantum単位へ切り上げます。しかしnotify backendのevent発生やmpsc schedulingはclock providerを参照しません。debounce実装がReml time APIを使っていても、event到着待ちがreal thread schedulingならtestには同期barrierが要ります。

clock providerはglobal RwLockに入り、Arc cloneを得た後はlock外で呼ばれます。test AがVirtualClockをinstallし、並行test BがSystemClockを期待すると干渉します。test module内mutex、serial runner、scoped provider APIの導入などでisolationを明示します。

### 28.8 walkthrough 150: ManualClock overshoot
<!-- walkthrough -->

quantum 10ms、現在0ms、debounce 25msならManualClock sleepは30msまで進みます。assertionをちょうど25msとすると失敗します。仕様が「少なくともdeadline」なら30msは正しいです。厳密値が必要なtestにはVirtualClock、scheduler stepを模擬したいtestにはManualClockを使い分けます。

### 28.9 callback failure ownership

利用者callbackがerrorを返す設計かpanicする設計かでthread寿命が変わります。watcher内部のmutex poisonは`expect`でpanicし得ます。closeはsender、join handle、errorをOptionからtakeし、一度だけ所有権を回収します。Dropはclose errorを捨てるので、callbackやjoinの失敗を観測したい利用者は明示closeを必須にします。

「RAIIだから安全」という説明では足りません。RAIIが保証するのはcleanup試行であり、その成功観測ではありません。TempDirも同様にbest-effort cleanupでerrorを捨てます。外部resourceのcleanupには、明示closeを結果へ含める厳格pathと、Dropによる最後の安全網を分ける設計が有効です。

### 28.10 walkthrough 151: close二回
<!-- walkthrough -->

一回目のcloseでsenderをdropし、threadをjoinし、保存errorを返します。二回目はOptionが空なので同じjoinを繰り返しません。idempotentに見えても、一回目のerrorを呼出側が捨てれば二回目では復元できません。error ownershipも一度きりです。

### 28.11 audit ringの意味

watcher auditはtotal countと最新64件を持ちます。長時間運用ではtotalが全体量、ringは直近sampleであり、全event ledgerではありません。rate limitでdropされたeventがauditに残らないなら、totalもbackend入力数ではなく通過後event数になります。どの地点でcountするかをmetric名に反映しなければ運用者が誤読します。

pathはlossy表示されるため、非UTF-8 pathのbyte identityを保存しません。security incident調査に完全なpathが必要ならOsStr byte相当をplatform-awareに符号化する別fieldが要ります。その場合もprivacy、容量、portable serializationのtrade-offが生じます。

### 28.12 walkthrough 152: 65件目
<!-- walkthrough -->

65件の通過eventを発生させるとtotalは65、ringには最新64件が残り先頭一件が消えます。snapshot consumerがring length 64を総件数とみなしてはなりません。snapshot後にringを破壊するかcloneするかも、watcher auditとTLS effect metricsで異なるため各関数を読みます。

### 28.13 決定的test harnessの設計

堅いharnessはOS watcherを直接使うintegration testと、event sourceをtrait化したunit testを分けます。unit側ではraw event列、clock provider、callback sinkを注入し、rename圧縮、filter、rate、debounce、audit順序を決定的に検査します。integration側では実filesystem操作を行い、backend差異を許容する集合・eventual assertionを使います。

virtual clockだけを注入して「決定的」と呼ばないことが肝要です。決定性を壊すsourceを列挙すると、OS event batching、thread scheduling、global provider、TLS metrics、filesystem timestamp精度、temporary directory cleanupが残ります。それぞれに同期点または許容範囲が必要です。

## 29. 33 target source atlasと変更影響

この分冊のTier Aは33 targetです。source atlasはfile一覧ではなく、変更の入口から隣接責務へ辿る地図として読みます。以下では九つのanchorごとに、最初に開くfile、次に読むfile、変更時に壊れやすい契約を示します。

### 29.1 io-capability-file-contract

`adapters.rs`（T0482）はfilesystem/watch operationをcapability requirementへ写す入口です。`bridge.rs`（T0483）はruntime bridge観測、`facade.rs`（T0490）は公開再export、`file.rs`（T0491）はhandle owner、`metadata.rs`（T0493）はmetadata投影、`options.rs`（T0495）はopen intent、`permissions.rs`（T0496）はpermission valueと適用を担います。

FileOptionsへflagを追加する変更はoptions.rsだけで終わりません。write intent判定、IoOpenModeへの投影、capability guard、標準OpenOptionsへの変換、diagnostic operation名、test matrixを同時に確認します。reverse mappingがAppend/Create/TruncateをWriteへ縮約する現状では、round trip testを追加しても完全一致を期待できません。その縮約が仕様か欠落かを先に決めます。

metadata field追加ではplatform failureをNoneにするのかerrorにするのかがpublic semanticsになります。Timestamp feature有無で型が変わる構成なら、feature matrixのcompile testも必要です。permission変更ではStable exact requirementが他のBeta操作と異なるため、広い「fs enabled」flag一個へまとめる変更はstage contractを壊します。

### 29.2 io-reader-writer-copy-buffer

`buffer.rs`（T0484）はTLS 64KiB buffer pool、`effects.rs`（T0487）はI/O観測、`mod.rs`（T0494）はmodule境界、`reader.rs`（T0497）はpartial read、`writer.rs`（T0502）はpartial writeとcopyを所有します。copy performanceを変えたいとき、buffer sizeだけを探すのではなく、pool返却時zero-fill、thread-local最大八個、error pathでの返却、copied countの型を読みます。

poolの上限はbyte budgetではなく個数です。将来可変長bufferを許すなら八個という制限だけではmemory上限になりません。zero-fillはreuse時の機密情報混入を減らしますが、返却前に全64KiBを書き潰すcostがあります。copy先へ書いたbyteは後続permission sync失敗でrollbackされないため、transactional copyという名前を付けません。

Reader/Writerのblanket implementationを変更するとstd trait実装済みの全型へ影響します。`write_all`のzero progressをerrorにする契約はinfinite loop防止であり、最適化で消してはなりません。flushがwrite capability guardを再実行しないのは、handle作成時guardを信頼する設計と見るか、動的policy変更への穴と見るかを明文化します。

### 29.3 io-buffered-context-diagnostic

`buffered.rs`（T0485）はcursorとline buffer、`context.rs`（T0486）は構造化context、`error.rs`（T0489）はerror kindとdiagnostic投影を担います。buffered readerをring bufferへ置換するなら、4KiB minimum、1MiB maximum、CRLF処理、invalid UTF-8時のconsume semantics、EOF後の返値をgolden testに固定します。

IoContextへfieldを増やす変更はserialization、display、diagnostic extensions、privacy reviewへ波及します。IoError kindを細分化するとstd::io::ErrorKind mappingだけでなくdiagnostic codeの安定性も変わります。operation matcherが`file.sync_all`と`sync_all`のような名前差に弱いなら、文字列heuristicを増やすよりtyped operation enumへ寄せる方が保守しやすいです。

### 29.4 io-text-stream-unicode

`text_stream.rs`（T0499）はBOM、pending byte、decode policy、encode chunkを一つのstate machineへ集めます。変更時の中心はchunk境界です。同じ入力を一括chunk、1 byteずつ、すべての二分割位置で与え、同じtextまたは同じerrorになるpropertyを検査します。Require BOMでempty streamが成功する現状や、encode側のUnexpectedEofがdecode.eofへ写り得る共有mappingは、互換性を決めてから修正します。

### 29.5 io-scope-env-audit

`env.rs`（T0488）はTZ/LC_TIME/LANG snapshot、`logging.rs`（T0492）はaudit output、`scope.rs`（T0498）はFnOnce cleanupとTempDir lifetimeを扱います。environment取得ではunset、empty、invalid Unicodeが同じ欠落へ潰れるため、診断を精密化するならenum化が必要になります。scopeのcounterはcleanup成功数ではなく観測event数として読みます。Drop errorを返せないRustの制約から、厳格cleanup APIを別に設ける余地があります。

### 29.6 io-watcher-thread-audit

`watcher.rs`（T0500）はbackend/thread/filter/rate/close、`watcher_audit.rs`（T0501）はlossy ringを所有します。変更影響は並行性に集中します。channelをboundedへ変える、callbackを非同期化する、auditをcallback前に移す、close timeoutを追加する、といった変更はいずれもevent orderingとfailure ownershipを変えます。stress testだけでなく、state遷移図を更新してreviewします。

### 29.7 path-value-string-glob-security

`glob.rs`（T0525）は列挙、`mod.rs`（T0526）はPathBuf/Path、`security.rs`（T0527）はlexical containment、`string_utils.rs`（T0528）はPOSIX/Windows文字列表現を担います。path bugではまず「host path」「明示style文字列」「canonical filesystem path」のどれを扱う関数かを特定します。三者のnormalizeを同義にしません。

glob option変更はmatchingだけでなくdotfile、separator、case、結果順序、non-UTF-8 loss、partial error policyへ波及します。security変更では、allow_symlinks fieldを実際のvalidationへ結ぶだけではTOCTOUが残ります。strong sandboxが目的ならdirectory handle相対openやplatform primitiveまで設計範囲が広がります。

### 29.8 time-value-clock-extension

`effects.rs`（T0639）はtime metrics、`mod.rs`（T0644）はTimestamp/Duration、provider、global CLOCK、extension初期化を含みます。値正規化を変える場合は負秒・負nanos・境界overflowをi128 oracleと比較します。便利演算がpanicしchecked variantがResultを返す二層契約を保ちます。

provider追加ではnow、monotonic、sleepの三操作を個別に定義します。global installは並行testを壊し、OnceLock extensionはinvalid environment結果まで恒久cacheします。設定reloadを支えるなら初期化一回という前提自体を見直す必要があります。

### 29.9 time-timezone-format-diagnostic

`diagnostics.rs`（T0638）はbridge、`error.rs`（T0640）はTimeError、`format.rs`（T0641）はRFC3339/Unix/custom、`format/icu.rs`（T0642）はpattern変換、`format/locale_generated.rs`（T0643）はlocale表、`timezone.rs`（T0645）はfixed offsetと限定IANAを担います。

IANA zone追加では、名前表へoffsetを一個足すだけではDST/historyを表現できません。locale追加でも、生成表のstatusとformat flagsだけではmonth name等が実装されるわけではありません。Unix parserのbare sign/dot受理、10桁以降切捨て、ICU unterminated quote受理をstrict化すると既存入力互換性が変わります。diagnostic span精度を上げるにはparserが位置情報を保存する必要があり、最後のadapterだけでは直せません。

## 30. representative testと証拠の限界

source読解はtestで観測できる契約へ接続して初めて強くなります。ただしtest通過は全platform、全schedule、全filesystemについての証明ではありません。この節では、何をどの層で確かめ、何を未保証として残すかを整理します。

### 30.1 focused testの役割

I/O module testはFileOptions mapping、Reader/Writer progress、buffered line、text chunk、scope、watcher optionなど局所契約を速く確認します。path feature testはcomponent normalize、Windows/UNC文字列、glob、sandbox rejectionを確認します。time feature testはnormalization、clock mode、format、timezone、diagnostic metadataを確認します。最後にruntime library全体を走らせ、feature間やglobal stateの干渉を観測します。

focused testの件数をfull suiteへ足して「総検証件数」としません。同じtestが重複するためです。報告ではcommand、feature、通過/失敗/ignored、経過時間を別々に保存し、full suiteを包含確認として扱います。

### 30.2 compile feature matrix

metadataの時刻型、path/time module公開、locale formatterなどはfeatureで形が変わります。defaultだけのtestではfeature-off compilationを保証しません。少なくともdefault、path、time、path+time、all relevant featuresの`cargo check`またはtestを設計します。ただし本分冊の検証で実行していないmatrixを実行済みと書きません。

### 30.3 property test候補

Timestamp正規化には、結果nanosが常に0以上10^9未満であり、総nanosecondsが入力と等しく、checked add/subがi128 oracleと一致するという性質があります。text streamにはchunk分割不変性、path lexical normalizeにはidempotence、Reader/Writer loopには有限progressまたは明示errorという性質があります。個別example testに加え、境界値生成でこれらを探索します。

globやWindows pathでは「正規化後renderして再parse」が完全round tripにならない場合があります。drive-relative semanticsを現行rendererが変えるなら、無理にround-trip propertyを置くのでなく、lossの存在をregression fixtureにします。property testは望ましい性質を発見する道具でもあり、現実を勝手に仕様化する道具ではありません。

### 30.4 concurrency testの限界

watcher race、global CLOCK、TLS metricsはschedule依存です。testを100回通してもrace不在の証明にはなりません。state machineを小さく分離してdeterministic unit testを増やし、loom相当のmodel、stress、実OS integrationを補完的に使います。thread sleepを長くするだけのtestは遅く、なおflakyになり得ます。

### 30.5 filesystem integrationの限界

temporary directory上のsymlink testは現在のOS/filesystem behaviorを観測します。case sensitivity、Unicode normalization、permission、rename atomicity、timestamp resolutionはplatformで異なります。macOS一台の結果をportable semanticsへ一般化しません。platform-specific expectationにはcfgと理由を添えます。

### 30.6 diagnostic snapshotの注意

diagnostic JSON snapshotはcode/domain/metadata shapeの後方互換を守るのに有効ですが、path、OS名、environment locale、message wordingが不安定要素になり得ます。安定fieldとinformational fieldを分け、必要なら値を正規化します。すべてをwildcardにすると重要な欠落を見逃します。

### 30.7 negative evidence

testが存在しないことも記録すべき証拠です。本分冊で特に残るのは、実symlink交換を伴うTOCTOU、watcher高負荷時のqueue上限、Drop cleanup失敗の外部観測、extension cached error後の再設定、DST transition、非UTF-8 pathのaudit identityです。これらを「未確認」と明記することは弱さではなく、保証境界を正確にします。

### 30.8 evidence ledgerの読み方

実行logにはbaseline commitとdirty stateを残します。source anchorはfile pathだけでなくsymbolまたはtest名へ結びます。結果が失敗した場合、今回の編集が原因かbaseline既知かを切り分けます。document作業でtestを修正しない場合でも、失敗を隠さずjudgmentへ載せます。

## 31. 症状からsourceへ戻る診断手順

運用時の入口はsource file名ではなく症状です。ここでは症状を観測層、最初の確認、次のownerへ落とします。闇雲にrepository全体を検索せず、値、権限、I/O、変換、観測のどこで期待が崩れたかを絞ります。

### 31.1 「読めるはずのfileがstage不足になる」

まずIoError/Diagnosticのrequired stageとactual stage、operation名を見ます。`adapters.rs`のoperation-to-requirement mapping、StageId cache hit、bridge probe順を確認します。OS permissionを先に変更してもlanguage capability拒否は直りません。逆に、NotFoundやPermissionDeniedは別問題なのでstageを上げても直りません。

再現が二回目だけ異なるならprocess-wide cacheを疑います。testを別processで走らせると消えるなら、policy差し替えとOnceCellの組合せが候補になります。cacheをflushできるAPIがない以上、同一process内の順序を証拠へ含めます。

### 31.2 「copyは失敗したのにdestinationが変わった」

copy本体のread/write loopと、その後に行うpermission syncを分けます。後段失敗にrollbackはないため、byteが既に永続化され得ます。temp fileへcopy、permission設定、sync、atomic renameというapplication-level transactionを検討します。`copy_runtime_bridge_paths`がruntime Fileを使わないならFile guard metricが増えないことも区別します。

### 31.3 「行を再試行したら一行飛んだ」

BufferedReaderのline bufferとUTF-8 decode順を見ます。invalid UTF-8検出前にdelimiterまでconsumeしていれば、同じreaderでretryしても元byte列は戻りません。error policyを先に選ぶか、raw byteを別bufferへ保存してからdecodeします。CRLF時のCR除去もraw fidelityが必要な用途では重要です。

### 31.4 「監視callbackが突然止まった」

backend callback、mpsc送信、専用thread、user callbackのどこまでeventが到達したかをauditで確認します。ただし、auditはcallback後に記録されるため、callback内でpanicが起きると当該eventが残らない可能性があります。thread join errorは明示的なcloseで取得し、Dropだけに任せません。mutex poisonによるexpect panicもstack traceの候補にします。

### 31.5 「rate limit 0なのに大量eventが来る」

options parseとcapability要求を確認した後、RateLimiterの0 branchを見ます。現行ではunlimitedとして解釈されます。documentationと実装のどちらを正すか決め、0/None/positiveの三値testを追加します。

### 31.6 「sandbox内判定なのに外部fileを読んだ」

記録されたcandidateのlexical componentを再現し、symlink/mount/reparse pointの有無を調べます。`allow_symlinks=false`がvalidate関数で参照されるかsourceを確認します。checkとopenが別syscallならTOCTOUを疑います。incident後のcanonicalize結果だけでは競合時の状態を復元できないため、strong guaranteeが必要ならarchitectureを変更します。

### 31.7 「Windows drive-relative pathが絶対風になった」

inputをhost PathBufへ直接渡さず、`string_utils`のparse modelとrenderを追います。`C:foo`と`C:\foo`は意味が違います。normalizeがseparatorを追加してしまうと、drive-relative semanticsが失われます。fixtureにはinput/output文字列だけでなくroot kindも保存します。

### 31.8 「時刻が後戻りした」

値がwall nowかmonotonicか、provider installが途中で起きたかを確認します。System wall clockは補正で後退し得ます。monotonic表現もprovider再installを跨げば同一baseとは限りません。business timestampとduration measurementを同じfieldで扱いません。

### 31.9 「sleep後の時刻が期待より進んだ」

Manual modeのquantumとround-upを確認します。25ms要求を10ms quantumで30msへ進めるのは設計どおりです。exact jumpが必要ならVirtual modeを選びます。Auto falseでfuture sleepがerrorになるcaseも設定snapshotへ残します。

### 31.10 「timezone変換後にinstantが変わった」

`convert_timezone`がdisplay offsetだけを変えるのか、timestamp数値へoffset差を加えるのかをsourceで確認します。現行は後者であり、instant-preserving formattingとは異なります。保存値はUTC timestampのまま保ち、formatterへtimezone contextを渡す設計を優先します。

### 31.11 「Unix時刻の不正入力が0になった」

inputが`-`、`+`、`.`のようなbare punctuationでないか確認します。parserのsplitと空integer/fraction処理がzero defaultを許しています。strict grammarへ変えるなら互換性noteとnegative testを加えます。10桁以降のfractionがsilent truncationされる点も丸めpolicyとして明示します。

### 31.12 「localeを追加したのに月名が出ない」

locale generated tableのstatus/flagsとICU translatorのtoken supportは別層です。tableをSupportedにしただけではMMMのtext monthは実装されません。pattern resolver、locale data、formatterの三点を変更します。generated commentの外部absolute provenanceも再生成手順へ直します。

## 32. 変更演習と次巻への接続

最後に、sourceを読んで得た知識を変更設計へ活かします。演習の目的は答えを暗記することではなく、変更前に不変条件、影響owner、test、未保証を言語化できるようにすることです。

### 32.1 演習A: bounded copy

最大16MiBだけcopyするAPIを追加します。ここでの問いは、limit到達を16MiBの成功とするか、source超過をerrorとするか、limit+1をどう観測するかです。TLS buffer poolは再利用できますが、copied countとdestination partial stateをerrorへ残す必要があります。permission sync失敗時にrollbackしない点も文書化します。

設計案は`copy_limited(reader, writer, limit, policy)`とし、policyにExactOrErrorとPrefixOkを持たせます。Readerがshort readしてもlimitまでloopし、Writer zero progressは既存contractどおりerrorにします。testは0、1、buffer境界、limit-1、limit、limit+1、途中read error、途中write errorを置きます。

### 32.2 演習B: strict text mode

Require BOMのempty streamをerrorにし、unexpected EOFのencode/decode operation名を分離します。既存利用者への互換性を考え、新しいStrict policy variantにするかmajor behavior changeにするかを決めます。chunk分割property testとempty/single/two-byte pending fixtureを追加します。

### 32.3 演習C: watcher backpressure

unbounded channelをboundedへ変えます。満杯時にdrop newest、drop oldest、block callback、coalesce pathのどれを選ぶかでsemanticsが変わります。notify callbackをblockするとbackendへ影響し、dropするとaudit completenessが変わります。dropped countをcallback前のatomic metricへ置き、close時に残queueをdrainするか決めます。

### 32.4 演習D: strong sandbox

lexical `starts_with`から、directory handle相対openへ進めます。Unixならopenat系、platformごとのno-follow primitive、component-by-component traversalを調査します。単一のportable `canonicalize then open`ではcheck-use raceが残ります。既存PathBuf APIは表示/値層として残し、secure handle APIを別ownerにする案が考えられます。

### 32.5 演習E: scoped clock

global providerによるtest干渉を減らすため、operationへ`&dyn ClockProvider`を渡すcore APIと、globalを使うconvenience wrapperへ分けます。scope guardでinstall/restoreするだけでは並行threadが同じglobalを見る問題が残ります。dependency injectionをどの層まで通すか、public APIのergonomicsと比較します。

### 32.6 演習F: timezone database

fixed offset表からIANA transition databaseへ移ります。zone identity、instantからoffsetを求めるlookup、local civil timeのambiguous/nonexistentの扱い、data version、更新方法が新しい責務になります。`convert_timezone`はinstantを変えずpresentation contextを変えるAPIへ再設計します。Tokyoのように現在DSTがないzoneだけのtestでは足りず、New Yorkのspring gap/fall overlapを置きます。

### 32.7 演習G: precise parse span

Unix/custom/ICU parserの内部errorへbyte offsetとexpected tokenを持たせます。最後にcaller Spanへ合成する際、UTF-8 byte offsetとcharacter columnを混同しません。TimeErrorのdomain metadataを保ちながらParseErrorへ変換します。snapshot testではcodeだけでなくspan start/endも固定します。

### 32.8 レビュー用不変条件

I/Oでは、partial progressをEOFと誤認せず、zero progressで無限loopせず、Drop effectをsyscall成功と呼びません。pathでは、lexical normalizeをfilesystem containmentと呼ばず、styleを暗黙に混ぜません。timeでは、nanosecondsをcanonical rangeへ保ち、wallとmonotonicを区別し、timezone表示で保存instantを変えません。観測では、TLS snapshotのconsumerを一つに決め、lossy ringを全履歴と呼びません。

これらの不変条件は抽象的な標語ではありません。それぞれreader.rs、writer.rs、file.rs、security.rs、string_utils.rs、time/mod.rs、timezone.rs、effects.rs、watcher_audit.rsの具体的branchへ戻れます。review commentには不変条件名だけでなく、壊れる入力例と対応symbolも添えます。

### 32.9 本文中の用語をもう一度結ぶ

capabilityは「実行を許す段階」、OS permissionは「platform resourceへの権限」、effectは「起きた操作の観測」、diagnosticは「失敗を利用者へ投影した値」です。lexical pathは文字componentの計算、canonical pathはfilesystemを照会した結果、secure resolutionは競合を含めてhandleへ到達する手続きです。wall clockは暦上の現在、monotonic clockは経過測定、virtual/manual clockはtestで制御する時間源です。

用語集だけに定義を追い出さず、各sourceの文脈で繰り返した理由は、同じ単語が異なる保証を背負うからです。「同期」「正規化」「監査」「安全」といった語は特に危険です。何を同期したか、どの表現へ正規化したか、どの地点のeventを監査したか、どのattack modelに安全かを補語付きで書きます。

### 32.10 次巻への接続

I/O、path、timeは外部世界からbyte、名前、順序を取り込みます。その先でcompilerやruntimeはbyte列を数値へparseし、DSLへ渡し、language serviceやtest supportから利用します。次巻ではnumeric/parse系を中心に、値変換の成功・overflow・diagnostic位置をsource levelで追います。本巻のReader progress、UTF-8 state、TimeError spanという境界は、そのまま次のparse contractの入力になります。

読者が本巻を終えた時点で得るべき能力は、APIの呼び方だけではありません。file readが失敗したときcapability、OS、decodeを分離し、watcherが取りこぼしたときthreadとauditの順序を追い、sandbox claimをlexical/symlink/TOCTOUへ分解し、時刻異常をprovider/normalization/timezone表示へ分解できることです。その分解をsource fileとsymbolへ結べるなら、「runtime stdlibを使える」から「runtime stdlibを変更しても保証を守れる」段階へ進んだと言えます。

## 33. API契約を呼出側から読む

source codeを完全に理解しようとすると、つい定義側だけを詳しく読みます。しかし契約は定義と利用の間にあります。公開関数が何を返すかだけでなく、呼出側が返値をどう解釈し、何を無視し、どこで再包装するかを追う必要があります。この節ではI/O、path、timeの代表APIを「事前条件、成功後条件、失敗後state、観測副作用、未保証」の五列で読みます。

### 33.1 File openの契約

事前条件は、pathがOS APIへ渡せること、FileOptionsが矛盾しないこと、対応capabilityが満たされることです。成功後はFileがhandle guardを所有し、read/writeの可否はopen modeに依存します。失敗後はhandleが返らず、IoErrorへoperation/path/contextが投影されます。ただし元errnoの全情報を保持するとは限りません。

観測副作用としてbridge probeやeffect metricがありますが、それらの記録位置はOS syscallの前後で同一ではありません。metricの増加を成功後条件へ読み替えません。未保証は、pathのsymlink安全性、file内容の不変性、open後のpermission維持、Drop時のdurabilityです。

### 33.2 walkthrough 153: read flagなしのread
<!-- walkthrough -->

write-only optionで開いたhandleへreadを試みます。capability guardを通過してもOS handle modeにより失敗します。診断は「read capability不足」ではなくI/O kindになるべきです。FileOptionsのintentと実handleの権限を別々に追います。

### 33.3 metadataの契約

metadata取得はsnapshotであり、その直後のfile状態を固定しません。length、file type、permissions、timestampsは取得時点の観測です。Timestampへの変換が失敗したfieldをNoneへ落とす場合、Noneは「時刻が存在しない」「platformが提供しない」「変換に失敗した」を区別しません。呼出側が厳格性を必要とするなら、optional fieldだけでは足りません。

metadata lengthを元にexact allocationしても、concurrent writerが伸縮できます。regular fileかどうかもopen handleとpath lookupのどちらへ紐づくかでrace特性が違います。security-sensitive codeではpath metadataとhandle metadataを混同しません。

### 33.4 permissionsの契約

permission valueはportable abstractionとplatform固有情報の折衷です。read-only flagを変更してもACLやowner、sandbox policyまで包括的に表しません。permission modifyがStable exact capabilityを要求するのは、単なるwriteとは別の権限面を持つためです。

copy後のpermission適用が失敗した場合、destination byteは残り得ます。この失敗後stateをAPI documentへ書きます。利用者が「all or nothing」を必要とするなら、temporary pathとrenameを含むprotocolを上位で作ります。rename自体のatomicityもfilesystem境界やplatformに依存します。

### 33.5 Readerの契約

Reader::readの成功値nは0以上buffer長以下です。0は通常EOFですが、空bufferを渡した場合にも0になり得るため、call siteが空bufferでEOF判定しないようにします。nが正ならそのprefixだけが初期化・更新されたbyteであり、残りの古い内容を読みません。

一回のshort readはfailureでもEOF証明でもありません。network、pipe、buffered source、interrupted schedulingでは自然に起こります。loopはprogressを数え、error時に既に得たprefixを捨てるか返すかをAPIごとに決めます。`read_exact`は必要量未満をerrorにするため、部分byteの可視性を文書化します。

### 33.6 walkthrough 154: 空buffer
<!-- walkthrough -->

長さ0のsliceへreadし0が返ります。これをEOFとしてstreamを閉じる実装は誤りです。次に非空bufferで再試行すればdataが得られる可能性があります。property testでは空buffer操作がsource positionを進めないことを確認します。

### 33.7 Writerの契約

Writer::writeは全byteを消費する保証を持ちません。nだけ進め、残りを再送します。Ok(0)が続くwriterに対し`write_all`がloopし続けないようzero progressをerrorにします。途中まで外部へ出たbyteはerrorで取り消されません。

flushはlanguage bufferをOSやdeviceへ押し出す操作ですが、永続媒体への同期と同義ではありません。現行flush経路がwrite capability guardを再実行しないなら、open時の権限をhandle lifetimeへ引き継ぐ設計です。動的revokeを目標にするならhandle operationごとのguardが必要になりますが、costとcache semanticsも変わります。

### 33.8 BufferedReaderの契約

内部buffer capacityは4KiBから1MiBへclampされます。利用者指定が小さすぎる場合はminimumへ上がり、大きすぎる場合はrejectまたは上限処理というbranchをsource/testで確認します。bufferはstart/end cursorを持つ線形領域で、消費後のcompaction/refill timingがread call数に影響します。

line APIはdelimiterを除くか含むか、CRLFのCRを除くか、EOF直前のdelimiterなしlineを返すかを契約にします。現在のtestはblank line、CRLF、last lineを押さえます。巨大なdelimiterなし入力に対するline buffer上限は見当たらず、利用側limitが必要です。

### 33.9 TextReader/TextWriterの契約

incremental decoderのstateは一回のmethod callを越えて生き残ります。途中byteを保持している間は、入力を消費していますが、文字を出していません。EOFでpending sequenceが残る場合のpolicyを明示します。BOM policyもfirst chunkだけでなくstream全体の先頭状態に適用します。

encode結果をbyte chunkへ分けると、一つのUnicode scalarのUTF-8 byte列がchunk境界で分かれ得ます。それはbyte streamとして合法ですが、各chunkを独立UTF-8 stringと仮定するconsumerには不都合です。chunk型がbytesなのかtext fragmentなのかを型と文書で揃えます。

### 33.10 ScopeGuardとTempDirの契約

ScopeGuardはFnOnce cleanupを一度だけ呼ぶownership utilityです。cleanup closureがpanicした場合のunwind中二重panic、明示dismissの有無、move後のownershipを読みます。TempDirはDropで削除を試みてもerrorを返せません。counterが増えてもdirectory消滅の証明になりません。

test fixtureではDrop頼みだけでなく、終了後にpath不在をassertします。ただし失敗時にartifactを残して調査したい場合もあり、keep optionとcleanup policyを分けます。security上secretを含むtemporary fileならbest-effortだけでは不十分です。

### 33.11 PathBuf/Pathの契約

owned PathBufとborrowed Pathの関係はRust標準の発想に近いですが、runtime wrapper固有のvalidationとnormalizationがあります。`from_std`がvalidationを迂回するなら、wrapper型を持つだけで「検証済み」とは言えません。validated subtypeが必要かを検討します。

joinはabsolute rhsをどう扱うか、empty componentを保つか、separator styleをhostへ寄せるかを確認します。display stringはround trip identityではありません。非UTF-8 pathをlossy conversionした後にsecurity decisionへ使いません。

### 33.12 Globの契約

globはpatternに合うpath集合を返しますが、列挙中errorを部分結果とともに返すか、全体を失敗にするかで利用者体験が変わります。現行はpartial matchesを捨てます。結果をlossy stringでsortするなら、異なるOsStrが同じ表示へ潰れ得ます。

leading dotとseparatorのliteral requirementがないdefaultは、shell globの感覚と異なる可能性があります。設定file探索に使うならhidden fileを意図せず含めないかtestします。case sensitivityもfilesystemのcase behaviorとは別のmatcher optionです。

### 33.13 ClockProviderの契約

providerはwall now、monotonic、sleepを一組で提供しますが、三者の相互関係は実装ごとに異なります。SystemClockのmonotonicはwall base+elapsed、VirtualClock sleepはexact jump、ManualClockはquantum round-upです。「ClockProviderだから同じ時間挙動」とは言えません。

sleepはreal blockingかlogical advanceかも違います。production codeがsleep中に他threadへ譲ることを期待するとVirtualClockでbusy loopが露呈しない場合があります。provider contractにblocking/scheduling propertyを持たせるか、scheduler abstractionと分けます。

### 33.14 Timestamp/Durationの契約

canonical representationはsecondsとnanosecondsをEuclidean normalizationし、nanosを0以上10^9未満へ置きます。たとえば-1 nanosecondはseconds -1、nanos 999,999,999となります。人間の直感的な符号分解と異なりますが、比較と算術を一貫させます。

convenience arithmeticがoverflowでpanicしchecked variantがerrorを返すなら、外部入力にはcheckedを使います。Deserializeがderived implementationなら不正な非canonical pairを直接構築できないか監査します。constructorだけが不変条件を守ってもserialization入口が迂回すれば型全体の保証にはなりません。

### 33.15 Timezone/formatの契約

timezone parserが受けるIANA名は限定集合で、固定offset表です。歴史的transitionやDSTを一般には扱いません。`local()`が現在offsetだけを捕捉するなら、将来日時をformatする際もzone ruleは更新されません。zone identityとoffset valueを別型にする理由がここにあります。

formatはRFC3339、Unix、Customでgrammarとstrictnessが違います。locale tableのSupportedはCustom translatorがすべてのCLDR表現を扱う意味ではありません。診断にはpattern、locale、timezoneを持てても、精密なparse位置は内部parserが保存しなければ得られません。

## 34. failure propagationを一行ずつ追う

失敗解説では最終messageだけを見ると情報消失を見逃します。発生点からpublic errorまで、型が変わるたびに「残るfield、落ちるfield、新たに加わるfield」を記録します。この読み方はsource変更のreviewにも、incidentのobservability設計にも使えます。

### 34.1 OS errorからIoErrorへ

標準I/O操作が`std::io::Error`を返します。変換ではErrorKindをruntime IoErrorKindへ圧縮し、message、operation、path、contextを加えます。圧縮によってraw_os_errorやsource chainが落ちるなら、後段ではerrno固有の分岐ができません。portable APIとしては利点ですが、debug metadataとしては不足し得ます。

次にIntoDiagnosticがdomain、code、message、extensions、audit metadataへ投影します。operation文字列からcodeを選ぶheuristicが完全一致なら、prefix付きoperationで別codeになります。error constructorごとにoperation naming conventionを統一するかtyped enumを導入します。

### 34.2 walkthrough 155: sync operation名
<!-- walkthrough -->

発生点が`file.sync_all`であるのに対し、matcherが`sync_all`だけを認識するとgeneric I/O codeになります。利用者向けのmessageに同期失敗であることが残っても、machine routingが変わります。snapshot testはmessageだけでなくcodeとoperation metadataを検査します。

### 34.3 capability errorの投影

capability拒否にはrequired stageとactual stageが必要です。bridge probe metadataが記録されても、cache hitか実guard実行かを区別できるか確認します。拒否時はOS syscallへ到達していないため、PermissionDeniedへ混ぜません。retry方針もpolicy更新待ちとfilesystem permission変更待ちで異なります。

### 34.4 text decode errorの投影

invalid UTF-8ではinvalid byte位置、pending state、decode policy、stream offsetが診断価値を持ちます。現行errorがそれらすべてを保持しないなら、caller Spanは入力全体しか指せません。Replace policyではerror自体が出ずreplacement countだけが観測可能かもしれません。lossy recoveryを選んだ事実をauditへ残すと後の原因分析に役立ちます。

### 34.5 watcher内部errorの所有

backend setup errorはstart callerへ同期的に返せます。thread開始後のerrorは共有slotへ保存してclose時に返すか、callbackへ通知する必要があります。Dropでは返せません。channel send失敗はreceiver終了を示し、backend callback側で誰が観測するかが問題になります。

join panicを一つのIoErrorへ変換するとpanic payloadやbacktraceが落ち得ます。library境界としてpanicを封じる利点とdebug可能性を比較します。少なくともthread名、phase、last audit sequenceをmetadataへ加えると位置が絞れます。

### 34.6 security errorの投影

root escape拒否では元input、normalized candidate、root、拒否理由を持つと診断しやすいですが、絶対pathの公開はprivacy riskになります。利用者向けmessageと管理auditを分けます。symlink query失敗は「unsafe」と「判定不能」を区別します。判定不能をsafeへ倒しません。

### 34.7 time provider errorの投影

ManualClock auto=falseでfuture sleepを要求した場合、errorはmode、current、target、quantumを持つと再現できます。extension environment parse失敗ではvariable名とsafe value representation、cached状態を残します。OnceLockへErrが入った後は設定修正しても再試行されないため、最初のerrorがprocess lifetimeを支配します。

### 34.8 parse/format errorの投影

TimeErrorからParseErrorへ移すとdomainがparserへ変わり、caller supplied Spanが付きます。これは元errorの意味を失う変換ではなく、compiler pipeline上の位置を加えるadapterです。TimeError cloneを使うならmetadataの重複とsize、source identityの扱いを見ます。

format errorは入力timestamp不正、timezone不正、locale未対応、pattern不正、range外を区別します。すべてInvalidFormatにまとめると利用者の修正箇所が分かりません。kindを増やす場合はdiagnostic code stabilityを保つmigrationが必要です。

## 35. security review: threat modelからsourceへ戻る

path securityを「`..`を消したから安全」で終わらせないため、攻撃者が何を制御するかを先に置きます。入力文字列だけを制御する場合、同一machineでdirectory entryを交換できる場合、network filesystemやprivileged helperを跨ぐ場合では必要な保証が違います。

### 35.1 threat A: 文字列だけが敵対的

rootは信頼済みでfilesystem treeは変化しないと仮定します。この範囲ではabsolute input拒否、ParentDirによるescape、Windows prefix/UNC、NUL、empty path、separator混在を正規化・validationで扱えます。component-wise comparisonは文字列prefix比較と異なり、`/safe-root2`の誤受理を避けます。

それでもUnicode confusableやcase foldingは表示上の欺瞞を残します。security decisionはlossy displayではなくnative componentに対して行い、UIには引用・escapeを使います。glob pattern injectionも別の側面であり、入力をpatternとして扱うかliteral pathとして扱うかを型で分けます。

### 35.2 threat B: symlinkを事前配置できる

candidateがroot内でも途中componentのsymlinkが外を向き得ます。`allow_symlinks` flagを読み飛ばす現行実装では拒否されません。各componentのsymlink metadataを調べる方法は、検査後に交換できる攻撃者がいなければ有用ですが、競合攻撃には足りません。

canonicalizeは存在するpathに対して実体を解決できますが、新規作成先や末尾不存在では扱いが難しいです。また、canonicalize後からopenまでに交換され得ます。保証文には前提を付け、「検査時点の既存pathについてroot内実体を確認」と限定します。

### 35.3 threat C: 同時交換できる

強い攻撃者にはdirectory handleを起点にcomponentを一つずつno-followで開き、最終handleへ到達するprotocolが必要になります。platform API差をruntime adapterへ閉じ込めます。path stringを再解決するoperationを後で行うと保証が切れるため、検証済みhandleを以後のread/writeへ渡します。

Rustの型では`SandboxRootHandle`と`ResolvedFileHandle`のようなcapability-bearing ownerを作り、表示pathを付随情報にする案があります。これにより「検証済みPathBuf」を持ち回って再openする誤りを減らせます。

### 35.4 threat D: resource exhaustion

securityはescapeだけではありません。recursive watcher、unbounded channel、unbounded line buffer、globの巨大match集合、copyの無制限byte、audit pathの巨大文字列はresource exhaustionの側面を持ちます。limitは個数、byte、depth、rate、時間のどれかを明示します。0やNoneの意味を統一します。

buffer poolがthreadごとに最大八個でも、thread数が無制限ならprocess全体の上限にはなりません。watcherごとに専用threadとqueueを持つならwatcher count limitも必要になります。capability resource-limit stageと実runtime enforcementが一致しているかを横断reviewします。

### 35.5 threat E: information disclosure

IoContextの絶対path、environment TZ/locale、watcher lossy path、error message、temporary directory locationはdeployment情報を漏らし得ます。structured metadataに入った値はlog sinkで自動送信されるかもしれません。fieldごとにpublic、operator-only、secretのclassificationを持ちます。

hash化pathも低entropyなら辞書攻撃できます。tenant別saltやstable pseudonymが必要かを決めます。debug buildだけrawを残す方式はproduction incidentで情報不足になるため、secure operator channelを設ける方がよい場合があります。

### 35.6 threat F: audit spoofing

pathやoperationをmessageへ直接埋めるとnewline/control characterでlog行を偽装できます。structured loggerが正しくescapeするか確認します。lossy Unicode replacementにより異なるpathが同じ表示になる可能性もあります。audit identityとhuman displayを分けます。

### 35.7 security test matrix

POSIXではabsolute、`..`、symlink途中/末尾、dangling symlink、rename race、permission denied、non-UTF-8を置きます。Windowsではdrive absolute、drive relative、UNC、root relative、reserved prefix、separator混在、case差を置きます。共通にempty/NUL、巨大component、deep tree、glob metacharacterを置きます。

race testは再現性が低いため、それだけで保証しません。secure open protocolならmockable syscall sequenceとhandle identity testを持ちます。platform integrationは補助証拠とします。

## 36. observabilityを設計し直す

このruntimeにはeffect metric、bridge probe、IoContext、Diagnostic extension、watcher audit、loggingがあります。観測面が豊富であるほど、同じeventを別名で数えたり、snapshot consumer同士が奪い合ったりする危険も増えます。観測のsource of truthを定めます。

### 36.1 event taxonomy

requestは操作を試みたこと、successは外部操作が成功したこと、failureは失敗したこと、cleanup-attemptはDrop等で後始末を試みたこと、resource-stateはhandleやqueueの現在値です。`File` Dropのfs_sync effectは名前と実体がずれるためcleanup/drop observationとして再分類する方が明瞭です。

clock metricでvirtual/manual callもsyscall数に入るなら、provider_callとos_syscallを分けます。名前はdashboardの解釈を決めるpublic contractです。既存metric名を変える際はdual emit期間を設けます。

### 36.2 TLS metricの集約

thread-local counterはlock contentionを避けますが、thread終了時の回収と全thread集約が必要です。destructive snapshotを二つのconsumerが呼ぶと、後のconsumerは0を見ます。唯一のcollectorを決め、exporterとdiagnosticが同じsnapshot関数を直接呼びません。

watcher専用threadのTLS metricはmain threadから見えない可能性があります。callback後のaudit ringだけがcross-thread観測なら、effect metricと数が一致しないのは当然です。metric ownership diagramを運用文書へ載せます。

### 36.3 sequenceとcausality

同じfile reloadについてpath validation、open、read、decode、clock、auditを結ぶcorrelation idがなければ、並行requestのeventを混同します。IoContextへrequest idを追加するか、上位spanへぶら下げます。timestampだけで因果順序を決めません。wall clockは後退することがあり、thread間では同じ値を取ることもあります。

watcher eventでは、backend receive sequence、callback start/end、audit appendを分けるとqueue delayが測れます。最新64件のringだけでは長時間のpercentileを出せないため、aggregate histogramと併用します。

### 36.4 cardinality control

raw path、operationの自由文字列、locale、timezoneをmetric labelにするとcardinalityが爆発します。metricにはtyped operation/categoryを使い、詳細はtrace/logへ置きます。error messageをlabelにしません。diagnostic codeは比較的安定していますが、source-specific subtypeをどこまで増やすかについてbudgetを持ちます。

### 36.5 privacy and retention

watcher ring 64件という容量はmemory上限であってretention policyではありません。外部loggerへ流した時点で別の保持期間になります。environment snapshotやpathを含むrecordは削除要求・tenant分離を考えます。local debugとcentral telemetryでfield setを変えます。

### 36.6 observability acceptance criteria

一つの正常reloadについて、試行から成功までcorrelationできることです。一つの失敗について、capability/OS/decode/timeのdomainを区別できることです。watcher dropやqueue delayを観測できることです。cleanupの成功を試行数から誤推定しないことです。metric snapshotがconsumer順に依存しないことです。この五点をintegration testとdashboard queryで検証します。

## 37. 保守者のための変更手順

最後の節は、実際にこの33 targetへpatchを入れるときの読み順です。大きなruntime変更を安全にするのは、全fileを一度に覚えることではありません。変更する保証を一文で書き、owner、adapter、diagnostic、observability、testへ広げる反復です。

### 37.1 変更仮説を一文にする

「watcherのrate 0をinvalidにする」「Unix parserのbare signを拒否する」「sandbox openをsymlink-safeにする」のように、入力と期待結果を含む文にします。「改善する」「堅牢化する」だけではreview範囲を決められません。

次に互換性面を列挙します。成功していた入力が失敗するか、error codeが変わるか、metric名が変わるか、global stateが変わるか、platform差が出るかです。文書だけの修正でも現行挙動と望ましい挙動を分けます。

### 37.2 ownerから外側へ辿る

algorithm ownerを直し、公開facade/reexport、capability adapter、bridge、error/diagnostic、logging/effect、call sitesを検索します。たとえばTimeErrorのkindを追加するなら、format.rsだけでなくerror.rs、diagnostics.rs、parse adapter、snapshotを更新します。operation文字列の検索にはliteralとconstructorの両方を使います。

### 37.3 testを層別に置く

pure valueはunit/property、global providerはserialized test、watcher/fileはintegration、platform差はcfg fixture、diagnostic shapeはsnapshotへ置きます。一つの巨大testにすべてを詰めるとfailure位置が分かりません。focused commandとfull runtime suiteを両方走らせます。

### 37.4 source commentと本文を同期する

source commentは局所的なwhy、技術書本文は複数ownerを跨ぐ保証を説明します。rate 0 semanticsやDrop syncのような誤読しやすい箇所は両方に残します。generated locale tableは生成元と再生成commandをrepository内で再現可能にします。

### 37.5 reviewで問う五つ

失敗後に外部stateはどこまで変わるでしょうか。global/TLS cacheは次のtestやrequestへ何を残すでしょうか。metricは試行と成功のどちらを数えるでしょうか。path/time/textの表現変換で情報を落としていないでしょうか。platform差と攻撃者の同時操作をどこまで仮定するでしょうか。この五問に答えられないpatchは、正常系testが通っても設計reviewを終えていません。

### 37.6 release noteへ書くこと

API追加だけでなく、strictness変更、default recursion、rate zero、format grammar、timezone data、diagnostic code、metric名、cleanup semanticsを利用者へ伝えます。security修正では以前の保証範囲と残る限界を正確に書きます。過剰に「完全に安全」と表現しません。

### 37.7 完了判定

33 targetがsource mapの九つのanchorへ結ばれ、本文からsymbolへ戻れ、walkthroughが正常・境界・失敗を含み、focused/full testの実測が証拠台帳へ残り、未確認事項が明記されていることを確認します。文字量は内容の代わりではありませんが、一冊として読者を導くための十分な説明空間を確保したかを測る下限として使います。

本巻で何度も見たのは、便利な一語と実装の保証範囲のずれです。sync effectはdurabilityではなく、normalizeはsecure resolutionではなく、locale supportは完全な国際化ではなく、virtual timeは全並行性の決定性ではありません。保守者の仕事は、これらのずれを隠すことではなく、型、名前、診断、test、本文を通じて利用者が正しく判断できる形にすることです。

## 38. 対照トレースで境界条件を定着させる

正常例だけを一度追っても、どの分岐が契約を支えているかは見えにくいです。ここでは入力を一箇所だけ変えた二つの実行を並べます。差が現れる最初のsymbolを特定し、その後のerror、effect、外部stateがどう分岐するかを読みます。

### 38.1 readとwrite intent

対照Aはdefault FileOptions、対照Bはappend=trueです。Aはread intentとしてcapability readを要求し、標準OpenOptionsもreadを有効にします。Bはwrite_enabledがtrueとなり、facadeのIoOpenMode逆投影ではWriteへ縮約されます。append固有情報はこの時点で失われます。

診断やauditがIoOpenModeだけを保存すると、Bがoverwrite writeなのかappendなのか後から区別できません。open optionsの全flagをcontextへ残すか、mode enumを細分化するかが設計選択になります。機密性の問題は小さいですが、再現性への影響は大きいです。

### 38.2 walkthrough 156: appendとtruncate
<!-- walkthrough -->

append=trueとtruncate=trueを別々に作り、IoOpenModeへ変換します。どちらもWriteになり得ますが、OSでの結果は末尾追加と長さ0化で全く違います。round-trip mappingを設定保存に使いません。source of truthはFileOptionsです。

### 38.3 explicit closeとDrop

対照Aは操作完了後に明示的なsync/closeの結果を確認し、対照Bはscopeを抜けてDropへ任せます。Aでは失敗をcallerへ返せます。Bではhandle guard cleanupとeffect記録は行われても、sync syscallの成功を得られません。program終了直前ほど「Dropされた」ことと「永続化された」ことの差が重要になります。

### 38.4 read loopとsingle read

対照Aは一回のread結果をfile全体とみなし、対照Bは0までloopします。memory-backed testでは一回で全byteが返りAも通りやすいです。chunked test doubleで3 byteずつ返せばAの欠陥が露出します。test doubleは現実を単純化するだけでなく、許される最小progressを強制する役割を持ちます。

### 38.5 walkthrough 157: 7 byteを3,3,1で読む
<!-- walkthrough -->

sourceは`abcdefg`、各readの上限は3とします。stateは0→3→6→7と進み、次の0で終了します。各nがbuffer長未満でも継続します。累積countとdestinationの内容が一致し、余剰領域を追加しないことを確認します。

### 38.6 write loopとzero writer

対照Aは毎回1 byte進むwriter、対照Bは常にOk(0)を返すwriterです。Aは遅くても有限回で完了します。Bはwrite_allがzero progress errorを出さなければ無限loopになります。timeout testだけに頼らず、最初の0で期待するkindになることをunit testで確認します。

### 38.7 buffer reuseと新規確保

対照Aは同一threadでcopyを繰り返してTLS poolを再利用し、対照Bは毎回別threadで実行します。Aは最大8個のbufferを再利用でき、返却時にzero-fill costを払います。Bは各TLS lifecycleで確保し、thread終了時に解放します。benchmark結果はthread modelと共に報告します。

pool metricが個数だけなら64KiB固定の現在はbyteへ換算できますが、将来sizeが可変になると成立しません。実装の前提をmetric consumerへ埋め込みません。

### 38.8 UTF-8 ErrorとReplace

同じinvalid byte列をError policyとReplace policyへ渡します。Errorは処理を止めますが、どこまで内部cursorを消費したかを確認します。Replaceは処理を継続し、出力lengthやreplacement countが入力byte数と単純には対応しません。

security-sensitive identifierではReplaceにより二つの異なるbyte列が同じtextへ写る可能性があります。display用途とidentity用途を分けます。元byteをauditへ残す場合は、privacyへの配慮とsize limitを設けます。

### 38.9 walkthrough 158: invalid byteを挟む
<!-- walkthrough -->

ASCII `ab`、invalid byte、`cd`を入力します。Replaceなら`ab�cd`になり、Errorならinvalid byteの位置で失敗します。chunkをinvalid byteの直前で分けてもpolicyの結果が一致するかを確認します。line APIでは失敗後のcursor位置もassertします。

### 38.10 empty streamとRequire BOM

対照Aはempty stream、対照BはBOMなしのASCII一文字です。Require policyがBを拒否してもAを成功させる現行branchがあります。emptyに対して「encoding evidenceが不要」とする仕様なのか、抜けなのかを決めます。strict化する際は、空の設定fileの利用者へ影響します。

### 38.11 watcher defaultと明示depth

対照Aはmax_depth=None、対照Bは明示的な浅いdepthです。Aはrecursiveになります。Bはfilter対象を限定しますが、backendごとのdepth実装も確認します。default optionを構築するtestだけでなく、backend registrationの引数までassertします。

### 38.12 callback fastとslow

fast callbackではqueueが空に近く、audit timestampとbackend event時刻の差が小さいです。slow callbackではqueue待ちが増え、auditがcallback後になるため、遅延を含んだ時刻をevent発生時刻と誤認しやすいです。receive timestampとcallback start/endを分ければ診断できます。

### 38.13 walkthrough 159: callback内reload
<!-- walkthrough -->

callbackが同じ監視directoryへtemporary fileを書けば、新しいeventを生みます。無限feedbackを避けるため、出力path filter、generation id、debounceが必要になります。watcher coreはapplicationの自己生成eventを自動識別しません。

### 38.14 close成功とthread panic

正常closeではsenderのdropによりloopが終了し、joinが成功してerrorなしを返します。thread panicではjoin payloadを変換します。Drop経路なら変換結果を捨てます。testは明示closeを使い、panic原因とclose errorの対応を固定します。

### 38.15 POSIX absoluteとWindows root-relative

`/x`はPOSIX absoluteですが、Windowsの`\x`はcurrent drive root-relativeとしてdrive absoluteと異なります。host OS上のPathBuf parserへ両方を投げるとtest hostに依存します。明示的なstyle parserでroot kindを比較します。

### 38.16 drive-relativeとdrive-absolute

`C:foo`はdrive Cのcurrent directory相対、`C:\foo`はdrive root絶対です。normalize/renderがslashを挿入すると前者を後者へ変えます。security policyがabsoluteだけ拒否する場合、この変換順序で判定が変わり得ます。

### 38.17 walkthrough 160: UNC root
<!-- walkthrough -->

`\\server\share\dir\..\file`をparseします。server/shareをroot identityとして保ち、ParentDirがshareより上へ出ないようnormalizeします。render後にserverとshareの区切りを失いません。POSIXの二重slash規則を流用しません。

### 38.18 lexical pathとcanonical path

同じ`root/a/../b`はlexicalには`root/b`となります。`a`がsymlinkでも、ParentDir処理をfilesystem semanticsで評価すると結果が異なる場合があります。canonicalizeはfilesystemへ照会しますが、存在とpermissionを要求します。用途名にlexical/canonicalを含めると誤用が減ります。

### 38.19 sandbox escapeとsymlink escape

`../../outside`はlexical checkで拒否される一方、`inside/link/file`はlinkが外向きでも通り得ます。二つを同じnegative test groupへ置き、一方だけ成功したからといって「sandbox安全」とまとめません。保証表ではtraversal inputとfilesystem indirectionを別行にします。

### 38.20 SystemClockとVirtualClock

SystemClock sleepは実時間を使い、wall補正の影響を受けます。VirtualClock sleepは値を即座に進めます。deadline loopがsleep後に外部I/O完了を期待する場合、VirtualClockではI/O threadが動く同期点が別に必要になります。

### 38.21 walkthrough 161: provider再install
<!-- walkthrough -->

System providerからmonotonic値m1を取り、Virtual providerをinstallしm2を取ります。型は同じTimestampでもbase lineageが違います。m2-m1をdurationとして解釈しません。provider generationをdebug metadataへ持つ案があります。

### 38.22 VirtualClockとManualClock

Virtualは要求durationをexactに加算します。Manualはquantumへ切り上げ、auto=falseならfuture sleepを拒否します。scheduler simulationでovershootが意味を持つか、単なる決定的なnowが欲しいかで選びます。

### 38.23 valid envとinvalid env

extension modeの環境値がvalidならprovider設定を行い、OnceLockへ成功をcacheします。invalidならErr自体がcacheされ、その後環境を直しても再読み込みしません。起動設定のfail-fastには合いますが、hot reloadには合いません。RunConfig applyとの相互作用を同一process testで確認します。

### 38.24 positive nanosとnegative nanos

`(0,1)`はそのまま、`(0,-1)`は`(-1,999999999)`へ正規化されます。正規化前後でtotal nanosecondsは等しいです。符号表示をsecondsだけで決めると-1nsを負と認識できますが、duration formatがpairを独自に扱うと誤りやすいです。

### 38.25 walkthrough 162: 10^9 nanos
<!-- walkthrough -->

`(5,1_000_000_000)`は`(6,0)`になります。`(5,-1_000_000_000)`は`(4,0)`になります。Euclidean divisionを使う理由は、負の余りをcanonical rangeへ揃えるためです。Rustの除算/剰余をそのまま使う実装変更では、negative fixtureを必ず走らせます。

### 38.26 RFC3339とUnix decimal

RFC3339はcalendarとoffsetを表し、Unix decimalはepoch secondsとfractionを表します。前者はtime crate parserへ多くを委ね、後者は独自のgrammarを持ちます。strictnessの差を共通のTimeErrorだけから推測しません。

### 38.27 Unix `-0.1`とbare `-`

`-0.1`のtotal nanosecondsを正規化する処理と、bare signをzero defaultする処理は別のbranchです。負の小数を正しく正規化するtestが通っても、grammarの穴は残ります。lexical validationを先に置きます。

### 38.28 walkthrough 163: 10桁fraction
<!-- walkthrough -->

`.1234567899`を与えると最初の9桁だけをnanosにして末尾を捨てる現行挙動を確認します。round half evenでもerrorでもありません。financial/measurement domainでsilent truncationを許すかは上位仕様で決めます。

### 38.29 native customとICU風custom

patternに`[`が一つあれば全体をnative syntaxとして扱います。ICU literal中のbracketでもmodeが切り替わります。明示的なPatternSyntax enumを導入すればheuristicを除けますが、API変更になります。移行中はAuto/Native/Icuの三modeが考えられます。

### 38.30 locale supportedとtoken supported

ja-JPがSupportedでもMMMはunsupportedです。locale rowはformat family availability、translatorはtoken capabilityを表します。UIで「日本語対応」とだけ表示すると過大な期待を生みます。supported pattern subsetを公開します。

### 38.31 direct TimeErrorとparse adapter

同じTimeErrorを直接IntoDiagnosticすればruntime domain、parse adapterを通せばparser domainとSpanが付きます。log集計でdomainが変わることを理解します。根本のkindを`extensions.time.kind`で共通して追跡できるようにします。

## 39. 反例から導く設計原則

反例は実装を責めるためではありません。曖昧な説明を、入力と観測可能な差へ変えるために使います。ここでは本巻の主要原則ごとに、短い反例と改善方向を置きます。

### 39.1 「型に入ったから検証済み」ではない

PathBuf wrapperへ`from_std`で入る経路がvalidationを迂回します。Timestampがderived Deserializeで非canonical pairを受け入れ得るなら同様です。constructorが複数ある型では、すべての入口が不変条件を守るかを監査します。守れないならRaw/Validatedを型で分けます。

### 39.2 「cacheは性能だけ」ではない

StageId OnceCellとextension OnceLockは、最初の結果を後続callへ固定します。policyやenvironmentを動的に変えるtest/long-running serviceではsemanticsになります。cache key、lifetime、invalid resultの保持、reset方法をpublic behaviorとして扱います。

### 39.3 「metricが増えたから成功した」ではない

Drop effect、attempt記録、virtual provider callはいずれも実OSの成功と一致しない場合があります。event名にphaseを含め、success/failureを別のcounterにします。metricから保証を主張するときは、記録位置をsourceで確認します。

### 39.4 「Noneだから制限なし/無効」は一意でない

watcher max_depth Noneはrecursive、rate Some(0)はruntimeではunlimitedですが、capability側では制限要求になります。optional numeric fieldはAbsent、Unlimited、Disabled、Limited(n)のenumにすると意味を揃えやすいです。

### 39.5 「RAIIだからerrorも処理済み」ではない

Dropはcleanupを試みられますが、Resultをcallerへ返せません。File、Watcher、TempDirで同じ問題が形を変えて現れます。明示的なfinish/close/remove APIを用意し、Dropはfallbackとします。must-use guardやlintで厳格なpathを促せます。

### 39.6 「文字列表示がidentity」ではない

非UTF-8 pathのlossy表示、Windows drive-relative render、locale付き時刻表示は元のidentity/instantを完全には保存しません。operation keyやsecurity decisionへdisplay stringを使いません。native valueとpresentationを分けます。

### 39.7 「最新64件が履歴」ではない

ringはbounded sampleです。dropされたrate event、callback panic前のevent、65件より古いeventはありません。total count、drop count、persistent sinkを組み合わせ、各数の計測地点を定義します。

### 39.8 「global設定はtestごとに独立」ではない

CLOCK、Stage cache、extension initはprocessを共有します。Rust test runnerの並行実行では順序依存が生まれます。別process fixture、serial lock、dependency injection、resettable test-only stateを選びます。単独成功とsuite成功を両方確認します。

### 39.9 「timezone変換は表示だけ」ではない

offset差をTimestampへ加える実装はinstantを変えます。zone context付きformatterならinstantを保てます。API名に`shift_local_fields`と`format_in_zone`のような差を表します。storage値へ前者を誤用しません。

### 39.10 「supported localeは完全実装」ではない

生成表のSupportedとtoken translatorのsubsetは独立です。status、format family、token/data coverageを三層で表示します。planned rowでflagがtrueでもstatus checkが先に失敗する優先順も文書化します。

### 39.11 「parserがerrorなら位置も知る」ではない

TimeErrorがinvalid inputを知っていてもbyte offsetを保存しなければ、adapterはcaller Span全体しか付けられません。精密な診断では発生点で位置を集めます。後段のmessage解析で復元しません。

### 39.12 「正常test数が多いほど境界も安全」ではない

50件のtime filter testが通ってもDST databaseは実装されず、Unix bare signのnegative caseがなければ穴は残ります。件数より、contract matrixのどのcellを覆ったかを見ます。本分冊の証拠台帳も通過数と未保証を並べて記録します。

### 39.13 読者への最終チェック

次の問いにsource pathとsymbolで答えられるか確認します。FileOptionsのappend情報はどこで縮約されるでしょうか。copy bufferはいつzero-fillされるでしょうか。invalid UTF-8 lineの失敗後にcursorはどこにあるでしょうか。watcher eventはcallbackの前後どちらでauditされるでしょうか。allow_symlinksはvalidationへ効くでしょうか。Timestampの負のnanosはどう正規化されるでしょうか。ManualClockがovershootする理由は何でしょうか。Unix fractionの余剰桁はどうなるでしょうか。TimeErrorのSpanは誰が与えるでしょうか。

答えられない問いは失敗ではなく、source mapへ戻る入口です。完全解説とは全行を言い換えることではありません。変更や障害に直面した読者が、責務のowner、隣接する保証、情報が落ちる変換点、検証すべき反例へ自力で到達できる地図を持つことです。

## 40. source reading lab——一つの変更を最後まで設計する

この実習では「設定fileの安全なreload」という一つの要求を、実装可能な変更票へ落とします。完成codeを提示するのではなく、どのsourceをどの順で読み、どの判断を記録すべきかを示します。読者は自分のbranchでsymbol位置を確認しながら進めます。

### 40.1 要求を分解する

曖昧な要求は「指定root以下の設定fileを監視し、更新後100msの静穏期間を待ってUTF-8として読み、parse成功時だけ新設定へ入れ替え、UTC時刻付きで結果を監査する」と書き直します。ここにはpath containment、watcher recursion、debounce clock、bounded read、decode、parse transaction、auditという七つの契約があります。

さらに非要求を明示します。初版では敵対者による同時symlink交換を防げない、DST表示は扱わない、processを跨ぐ監査永続化は上位loggerへ任せる、といった境界です。非要求を書かないとreviewerは実装が欠けているのか意図的に範囲外なのか判断できません。

### 40.2 path入口を選ぶ

信頼済みrootは起動時に一度作り、利用者のrelative pathはvalidationを必ず通るconstructorへ渡します。`from_std`が検証を迂回するなら入口には使いません。host pathだけを受け付けるのか、Windows style設定をUnix hostでも解析するのかをAPIで分けます。

candidateはsecurity.rsのlexical containmentへ渡します。ここで`allow_symlinks=false`を設定して満足せず、field参照を検索します。現行で効かないなら、文書へlexical-onlyと明記し、起動時にcanonical root/candidateを確認する暫定策を採るか、secure handle resolutionを別taskへ切ります。

### 40.3 walkthrough 164: 設定pathのidentity
<!-- walkthrough -->

利用者入力`config/app.toml`、normalized absolute、canonicalized best-effort、監査用pseudonymの四つの値を混ぜません。openには検証後のcandidate、UIには相対入力、incident相関にはpseudonymを使います。canonical値が取得不能でもrelative入力まで失いません。

### 40.4 watcher optionを閉じる

監視対象は設定fileの親directory一段に限定します。max_depth=Noneのdefaultを使わず明示値を設定し、event filterで対象basenameとatomic replace用temporary patternを扱います。rate 0はunlimitedなので、正の上限またはNoneの意味を要求に沿って選びます。

renameがModifiedへ圧縮されるため、event kindだけで「完成file」と判断しません。callbackは重いreloadを直接行わず、reload requestをdebouncerへ送ります。現行watcher callback自体が専用threadで同期実行されるため、ここを短く保つとqueue backlogを抑えられます。

### 40.5 debounce state machine

stateはIdle、Pending(deadline,generation)、Reloading(generation)とします。eventごとにgenerationを増やしdeadlineをnow+100msへ更新します。deadline到達時に最新generationだけreloadします。reload中のeventは次generationとしてPendingへ残します。

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Pending: file event / set deadline
    Pending --> Pending: new event / move deadline
    Pending --> Reloading: deadline reached
    Reloading --> Idle: success or failure, no newer event
    Reloading --> Pending: newer generation exists
```

clockはcore state machineへ注入し、production wrapperがglobal providerを渡します。これによりVirtualClockでdeadline logicをtestできます。OS watcher integration testは別にし、real schedulingを許容します。

### 40.6 walkthrough 165: 三連event
<!-- walkthrough -->

t=0、30、80msにeventが来ます。deadlineは100、130、180msへ動きます。t=179ではreloadせず、180でgeneration 3を一回reloadします。VirtualClockならexact、ManualClock quantum 10msでもこの値は一致します。quantum 16msならovershootを許容するassertionにします。

### 40.7 bounded readを作る

設定上限を1MiBとします。File metadata lengthが上限超過なら早期拒否できますが、raceを考慮してread loopにもlimitを置きます。limit+1 byteを観測したらTooLargeとして失敗し、既存設定を保持します。途中I/O errorでも既存設定を保持します。

bufferはTLS copy poolを流用するか、parser向けVecへ直接読むかを比較します。copy poolは64KiB固定でreuseに利点がありますが、最終的に全byteをVecに持つならcopy回数も測ります。機密設定を含むbufferのzero-fill timingを確認します。

### 40.8 walkthrough 166: metadataは小さいがread超過
<!-- walkthrough -->

metadata時点で512KiB、その後writerが伸ばしてreadが1MiB+1になります。metadataだけで許可せずloop側が超過を拒否します。destination Vecにはprefixがありますが、parseへ渡さずdropします。監査にはactual observed lower boundを記録します。

### 40.9 decodeとparseをtransactionにする

UTF-8 Error policyで全byteをdecodeし、parseして新しい設定値を作ります。decodeまたはparseが失敗してもlive設定を変更しません。成功後にArc等のsnapshotを一度にswapします。これがapplication-level transactionであり、File read自体のtransactionではありません。

invalid UTF-8 errorにはbyte offsetがあるなら保存し、なければ全file Spanとして正直に示します。Replaceで続行しない理由は、設定key/value identityの変化を避けるためです。BOMはAllow/StripとしRequireにはしない、といったpolicyも要求へ書きます。

### 40.10 audit schemaを先に決める

recordはcorrelation id、watch generation、safe path identity、event receive monotonic、reload wall UTC、read bytes、decode policy、result domain/code、durationを持ちます。raw設定内容や絶対pathは入れません。durationは同一provider generationのmonotonic差から取ります。

watcher audit ringとは別にapplication reload recordを作ります。前者はevent delivery、後者は業務処理結果を表します。件数が一致しなくても構いません。metricsにはreload_success/failure、too_large、decode_error、parse_error、queue_delay、reload_durationを低cardinality labelで出します。

### 40.11 walkthrough 167: parse失敗
<!-- walkthrough -->

eventは正常に通過し、file read/decodeも成功、parserだけ失敗します。watcher auditはModifiedを一件、I/O metricはread成功、application auditはresult domain parserを記録します。live configuration generationは変わりません。すべてを「reload failed」一件へ潰すと原因層が消えます。

### 40.12 shutdown protocol

service停止時は新event受付を止め、pending reloadをcancelまたは完了し、watcherを明示closeし、audit exporterをflushする順を定めます。Drop順に任せるとwatcher join errorやlogger flush errorを失います。timeoutを設ける場合、どのresourceを強制放棄したか記録します。

TempDirを使うtestも明示cleanup結果を確認します。失敗時artifact保持optionがあるならsecret設定を含まないfixtureに限定します。実file permission testはplatform差をcfgで扱います。

### 40.13 test pyramid

pure debounce state machineはevent列とvirtual timestampsのtable testにします。bounded readerはshort read、limit境界、途中errorのtest doubleで検査します。decode/parse transactionはinvalid UTF-8とsyntax errorでlive generation不変を確認します。watcher integrationはtemporary directoryでeventual eventを待ちます。

global CLOCKを使うwrapper testは直列化し、core testは注入providerで並列可能にします。path security integrationはlexical escapeとsymlink escapeを分け、後者が未防御ならexpected limitationとして残します。full runtime suiteで他moduleへの干渉を見ます。

### 40.14 change impact checklist

実装時に触れる候補はT0526/T0527でpath value/security、T0500/T0501でwatcher/audit、T0482/T0483でcapability/bridge、T0491/T0495/T0497でopen/read、T0499でdecode、T0639/T0644でclock/effect、T0638/T0640でdiagnosticです。application parserは次巻の対象へ接続します。

すべてを一つのcommitへ詰める必要はありません。まず注入可能debounce core、次にbounded loader、次にwatcher adapter、最後にobservabilityという順に、各段で動くsliceを作ります。ただし最終acceptance testは全経路を結びます。

### 40.15 設計レビュー記録の例

決定: lexical containmentは提供しますが、strong symlink race防御は初版の範囲外とします。理由: portable secure handle APIが未整備であるためです。緩和: trust boundaryを管理者所有directoryへ限定し、起動時のcanonical checkと監査へのroot identity保存を行います。追跡task: directory-handle relative openを設計します。

決定: global clockをcoreへ直接読ませずproviderを注入します。理由: test isolationとdeadline logicの決定性を確保するためです。wrapperは既存global APIを使い互換を維持します。決定: UTF-8 Replaceを使いません。理由: 設定identityをsilentに変更しないためです。こうした記録がsource comment、test、本文の間を結びます。

### 40.16 完了後の障害訓練

運用前に四つのfaultを注入します。stage不足、read途中error、invalid UTF-8、callback thread panicです。各faultについてlive設定が保持され、domain/codeが正しく、相関recordが残り、shutdownがhangしないことを確認します。さらに1MiB+1、event burst、wall clock後退を入れます。

障害訓練は未知のすべてを証明しませんが、設計時に約束したfailure stateが実際に観測できるかを確認します。診断messageが分かりやすくてもmetricだけでは原因が見えない、あるいはerrorは返るが外部stateが部分変更される、といったずれを発見できます。

### 40.17 実習の結論

一つのreload機能を設計するだけで、本巻の九つのanchorの大半を横断したことになります。これはruntimeが過度に複雑だからではなく、外部世界との境界が本質的に複数の保証から成るからです。各保証をownerへ戻し、合成点でapplication contractを作ることがsource-level理解です。

API referenceなら関数名と引数を調べれば終わります。完全解説がさらに必要とされる理由は、成功後だけでなく失敗後state、cache lifetime、thread ownership、情報損失、攻撃者model、観測地点まで読者が判断しなければ安全な変更にならないからです。本巻の地図と反例を使えば、新しいI/O・path・time APIが追加されても、同じ問いを当てて責務を位置づけられます。

## 41. 本巻の読み返し方

最初からすべてを暗記する必要はありません。実務では症状や変更要求から該当anchorへ戻り、そこから隣接ownerを辿ります。最後に、用途別の再読経路を示します。

### 41.1 I/O APIを追加するとき

まずFileOptions、File、Reader/Writerのどこがownershipを持つか決めます。次にadaptersのcapability requirement、effectsの観測地点、IoContext/IoErrorの情報保持、facadeの公開面を確認します。外部stateが部分変更された後のerrorを必ず書きます。copyのように後段permission失敗があり得る処理では特に重要です。

bufferingを加えるなら、最大memory、partial progress、EOF、invalid data、reuse時の消去、thread-local総量を検討します。性能benchmarkだけで契約を決めず、zero progressや巨大lineという敵対入力を置きます。

### 41.2 watcher障害を調べるとき

eventがbackendへ来たか、mpscへ送られたか、threadで分類されたか、rate/filterを通ったか、callbackが戻ったか、auditへ入ったかの順に切り分けます。audit ringにないことをbackend未発生の証拠にしません。close errorを得るには明示的なcloseを使い、Dropに任せた実行との差を再現します。

負荷問題ではrecursive default、監視root、channel bound、callback時間、rate 0、ring容量を一緒に見ます。単一のevents-per-second値だけではqueue遅延やdrop地点は分かりません。

### 41.3 path/securityを変更するとき

入力がhost nativeか明示的なPOSIX/Windowsかを最初に固定します。lexical normalize、canonicalize、secure resolutionを別の箱として図にします。攻撃者がfilesystemを変更できるかを決め、保証をその前提へ限定します。

`allow_symlinks`のような設定fieldは宣言だけでなく使用箇所を検索します。lossy stringは表示専用とし、component identityやsecurity判定へ戻しません。Windows drive-relativeとUNCはPOSIX fixtureとは別に持ちます。

### 41.4 time bugを調べるとき

値がTimestampかDurationか、providerがSystem/Virtual/Manualのどれか、wallかmonotonicか、provider installを跨いだかを確認します。次にseconds/nanosのcanonical form、checked arithmetic、format grammar、timezone offset適用を分けます。

表示のずれで保存timestampを変更しません。IANA名を受けてもtransition databaseを持つとは限りません。locale statusとpattern token supportを分け、parse failureのSpanが発生点由来かcaller全体由来かを見ます。

### 41.5 test結果を読むとき

filter文字列はmodule境界と一致するとは限りません。実行されたtest名を保存し、通過件数だけで対象範囲を説明しません。global/TLS stateを持つsuiteでは単独実行と全体実行の双方を見ます。platform integrationの成功をportable proofと呼びません。

testがない境界は、未保証一覧へ残します。これは将来の優先順位を決める資料になります。特にTOCTOU、watcher overload、Drop failure、extension cached error、DST、非UTF-8 identityは独立して追跡する価値があります。

### 41.6 walkthrough 168: 新しいbug report
<!-- walkthrough -->

「reload後の時刻が一時間ずれ、ときどきfileも古い」という報告を受けます。最初からtimezone.rsだけを疑いません。file側はwatcher event順、debounce、read/parse transactionを、時刻側は保存UTC、convert_timezone、providerを分けます。correlation idで同じgenerationか確認し、二つのbugが一つのmessageに混ざっていないか切り分けます。

### 41.7 読解完了の基準

読者がsourceを閉じた状態で全実装を再現できることは基準ではありません。公開操作に対し、owner fileへ到達し、事前条件と失敗後stateを説明し、capabilityとOS permissionを分け、effectと成功証拠を分け、少なくとも一つの反例testを設計できることを基準にします。

さらに変更時には、局所algorithmだけでなくfacade、diagnostic、metrics、global cache、platform testへの波及を列挙できることが望ましいです。これらができれば、sourceが更新されても本巻の読み方を使って差分を再評価できます。

### 41.8 終章

I/Oはbyteを運ぶだけではなく、権限、部分進行、resource lifetimeを扱います。pathは文字列ではなく、platform規則とfilesystem identityとsecurity前提を扱います。timeは数値ではなく、正規化、時間源、暦表示、test制御を扱います。三領域を結ぶのがerrorとobservabilityです。

この構造を理解すると、外部世界の不確実さを一つの便利なAPIで消そうとしなくなります。代わりに、どの層で何を確かめ、何を値として保持し、失敗後に何が残り、何を未保証として利用者へ伝えるかを設計できます。Reml runtimeのsource codeは、その判断を具体的な型、branch、thread、cache、testとして記録しています。本巻はその記録を読めるようにするための分冊です。
