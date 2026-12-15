# Remlコンパイラ・ソースコード完全解説 V17

## runtime stdlib parse・embedded parser・operator/plugin/FFI

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

## 0. parser combinatorは「関数を組み立てる言語」である

設定fileから`timeout = 10 + 5 * 2`を読みたいとします。最終的に欲しいのはkeyと整数式を持つASTです。しかし解析器が最初から「設定file全体」という巨大な関数なら、数値、識別子、演算子、改行、error recoveryを再利用できません。parser combinatorは、文字列の一部分を認識する小さなparserを値として作り、それらを直列、選択、繰返し、変換で合成する方法です。「combinator」とは、部品を受け取って同種の新しい部品を返す構成子をいいます。

Reml runtimeでは中心値が`Parser<T>`です。直観的には「現在の`ParseState`を受け、`T`か`ParseError`を返す関数」だが、実際の返り値`Reply<T>`には入力消費とcommitの二bitがあります。この二bitが、`timeout`を識別子として少し読んだ後で別の文法へ戻れるかを決めます。成功値だけを見るAPI観ではruntime parserの半分しか見えません。

本巻の対象sourceは13,142行あります。中心の`combinator.rs`は5,910行、C ABIの`ffi.rs`は5,441行です。全行を順に言い換えるのではなく、次の一本の因果を繰り返し使います。

```mermaid
flowchart LR
    A["source text"] --> B["Input view"]
    B --> C["Parser<T>"]
    C --> D["Reply<T>"]
    D --> E["ParseState update/restore"]
    E --> F["ParseResult / CST / diagnostic"]
    F --> G["Rust caller or C ABI host"]
```

どのAPIを読むときも、開始offset、成功/失敗、`consumed`、`committed`、終了offset、state副作用、所有者を問います。これで`many`の無限loop、`or`の予想外の右枝抑止、recovery後の診断、CST trivia、FFI releaseまで同じ言葉で説明できます。

### 0.1 walkthrough 1: 最小の問い
<!-- walkthrough -->

入力`"abc"`に`identifier_value()`を実行します。開始位置はbyte 0、line 1、column 1です。成功値は`"abc"`、restはbyte 3、spanは0..3、`consumed=true`、`committed=false`になります。この六項目を答えられることを最初の基準にします。

### 0.2 walkthrough 2: 値だけでは足りない
<!-- walkthrough -->

`"abX"`へ`tag("ab").then(tag("c"))`相当を適用します。左は2 byte消費して成功し、右は`X`で空失敗します。合成全体は開始入力へstateを戻すが、Replyは`consumed=true`を保持します。外からoffsetだけ見れば0へ戻っていても、`or`は右の代替枝を試しません。この差が本巻の核心です。

## 1. frontend parserとruntime `std.parse`の所有責務

V04で読んだfrontend parserはReml言語そのものをASTへ変換するcompiler内部のparserです。本巻の`runtime/src/parse/`は別ownerで、Reml programがDSLや設定形式を解析するためのgeneric runtime libraryとC ABIを提供します。両者が「parse」と呼ばれても、入力、型、release、公開surfaceが違います。

frontend parserはcompiler process内でsource file、token、AST、diagnosticを扱います。runtime parserは`Parser<T>`の`T`をcallerが選び、`RunConfig`でpackrat/recovery/layout等を変え、C ABIでは`ParseValue(*mut c_void)`へ型を消します。runtime側の失敗はcompiler syntax errorだけでなく、user-defined DSLの失敗、capability不足、resource budget、invalid foreign pointerの境界を含みます。

```mermaid
flowchart TB
    SRC["Reml source file"] --> FP["frontend parser / V04"]
    FP --> CAST["compiler AST"]
    PROG["running Reml program"] --> RP["runtime std.parse / V17"]
    RP --> UAST["user DSL value/CST"]
    HOST["generated/native host"] --> ABI["parse FFI"]
    ABI --> RP
```

`std.parse`仕様は`Parser<T>`を`fn(&mut State) -> Reply<T>`として説明します。sourceはこれを`Arc<dyn Fn(&mut ParseState) -> Reply<T> + Send + Sync>`として実装します。仕様の関数型へ、共有ownership、thread trait、stable ID、memo、observerを加えたものが実装です。

### 1.1 walkthrough 3: 二つのparserを混同しない
<!-- walkthrough -->

Reml source自体の閉じ括弧欠落はfrontend parserの責務です。実行中に読み込んだ`app.conf`の閉じ括弧欠落はruntime `ParseError`の責務です。同じspan表示でも、前者のcallerはfrontend driver、後者は`run`またはFFI runnerです。

### 1.2 walkthrough 4: user-selected `T`
<!-- walkthrough -->

Rust callerは`Parser<i64>`、`Parser<String>`、`Parser<MyAst>`を作れます。C ABIへ出ると`FfiParser = Parser<ParseValue>`へ収束します。genericの型安全性はFFI tag/layout安全性へ置換されるため、境界で監査する項目が増えます。

### 現行補足――RPPETH追補: runtime ownerと公開MIR保持levelを分ける {#rppeth-v17-parse-owner-boundaries}

runtime combinatorはcontrol、Recovery、CST、Streamingのowner意味論を持ちます。通常MIRはそのうちcontrol、Recovery、`run_with_cst`、`sep_by`を選定実装したということです。所有CSTは`source-slice-lossless`であり、runtimeのtoken/trivia tree全体と同一ではありません。

`run_with_cst_shared`とprocess-global CST handle storeにはcanonical dispose、generation/stale検出、idempotent releaseがないためdeferredです。Streamingも内部runnerとcapability guardは存在するが、Feeder/StreamingConfig constructor、continuation lifecycle、cancel/error/buffer policyの公開operationがありません。owner testの存在を公開ABI完成へ読み替えません。

## 2. 八target・八anchor・三つの公開面

`parse/mod.rs`は七moduleを宣言し、主要型と関数を再exportするRust facadeです。`combinator`が実行意味論、`cst`が具体構文、`embedded`がDSL境界、`meta`がparser graph、`op_builder`が宣言的演算子表、`plugin`が登録/capability、`ffi`がC ABIを所有します。

```mermaid
flowchart LR
    M["parse/mod.rs"] --> C["combinator"]
    M --> CST["cst"]
    M --> E["embedded"]
    M --> META["meta"]
    M --> OP["op_builder"]
    M --> PL["plugin"]
    M --> FFI["ffi"]
    C --> CST
    C --> E
    C --> META
    C --> OP
    FFI --> C
```

三つの公開面を分けます。第一はRustの`reml_runtime::parse`で、generic型と全ownerを扱えます。第二はRemlの`std.parse`仕様面で、typed configやcombinator名を定義します。第三はexported C symbolsで、opaque handleと`reml_parse_result_t`を使います。Rustに関数が存在すること、仕様に名前があること、generated codeからsymbolへ到達できることは同義ではありません。

### 2.1 walkthrough 5: `run_shared`
<!-- walkthrough -->

`run_shared`はRust facadeから再exportされ、`Arc<str>`を受けて全体copyを避けます。C ABI runnerは`reml_string_t`をdecodeしてRust `String`を作るので同じzero-copy入口ではありません。performance主張は公開laneごとに限定します。

### 2.2 walkthrough 6: `plugin`はcombinatorではない
<!-- walkthrough -->

`with_capabilities(required, parser)`はrequiredをglobal registryで順に検証し、成功時に元の`parser`値をそのまま返します。入力を読むparser wrapperではありません。名前が`with_`でも実行時parser stateを包む`with_space`とは責務が異なります。

## 3. `Input`: `Arc<str>`を共有するoffset view

<a id="parse-input-reply-parser-state"></a>

`Input`はsourceを切り刻んだ`&str`の連鎖ではありません。`Arc<str>`で全入力を共有し、現在位置を`byte_offset`、`line`、`column`として値で持ちます。cloneはsource bytesをcopyせず、Arc countと三つの整数を複製します。backtrackingで開始入力を保存する操作が比較的軽い理由です。

```rust
pub struct Input {
    source: Arc<str>,
    byte_offset: usize,
    line: usize,
    column: usize,
}
```

ここで「view」とは、同じstorageのどこから読むかを示す小さな値です。`advance`はselfを変更せず、進んだ新しいInputを返します。`ParseState`が現在viewを所有し、Replyもrest viewを返します。この二重表現は冗長に見えるが、combinatorが開始viewを保持してrollbackできます。

```mermaid
flowchart LR
    ARC["Arc<str>: abc + newline + あ"] --> I0["Input offset=0"]
    ARC --> I1["Input offset=3"]
    ARC --> I2["Input offset=4"]
    I0 -.clone.-> I0B["rollback snapshot"]
```

`remaining_checked`は`source.get(offset..)`を使い、offsetがUTF-8境界でなければ`None`を返します。`remaining`はそれを`expect`するのでpanicします。`Input`のsource/offsetはprivateだが、`advance(bytes)`へ文字の途中となるbyte数を渡せます。debug assertionだけでなく`get(start..end).expect`もあるためrelease buildでも不正境界はpanicになり得ます。

### 3.1 walkthrough 7: ASCII view
<!-- walkthrough -->

`Input::new("abc")`を2 byte進めます。元Inputはoffset 0のまま、新Inputはoffset 2、remainingは`"c"`です。両者は同じArc sourceを持ちます。

### 3.2 walkthrough 8: 日本語のbyte数
<!-- walkthrough -->

`"あb"`の`あ`はUTF-8で3 byteです。`advance(3)`は成功してcolumnを2へ進めます。`advance(1)`は文字途中をendにするのでpanic境界です。codepoint一個だから1を渡す、という誤読をしません。

### 3.3 walkthrough 9: 過大advance
<!-- walkthrough -->

`advance(100)`はavailableまで`min`されます。`"abc"`ならoffset 3で止まり、範囲外にはなりません。過大値をerrorにするstrict APIではなく、末尾clamp policyです。

### 3.4 walkthrough 10: cloneとlifetime
<!-- walkthrough -->

開始Inputをlocalに保存し、stateへ進んだInputを設定しても、開始InputのsourceはArcにより生存します。rollbackはborrowed sliceの寿命を再構成せず、保存viewをcloneして戻せます。

## 4. byte・line・grapheme column・Span

`InputPosition`のbyteは0始まり、line/columnは1始まりです。columnは単純byte数でもUnicode scalar数でもないです。ASCII区間はbyte数を足し、非ASCIIの改行後tailは`Str::iter_graphemes().count()`を使います。graphemeは利用者が一文字と知覚するまとまりで、`e`と結合accent、複数codepointのemojiを一列として数え得ます。

`advance`はslice内の改行を数えます。ASCII fast pathでは最後の改行以後のbyte数をcolumnへ足します。非ASCII pathでは`char_indices`で改行を探し、最後の改行後だけgrapheme countを加えます。開始columnからの増分を扱うため、改行のない非ASCII sliceでも既存columnへgrapheme数を足します。

```rust
pub struct InputPosition {
    pub byte: usize,
    pub line: usize,
    pub column: usize,
}

pub struct Span {
    pub start: InputPosition,
    pub end: InputPosition,
}
```

Spanはhalf-open rangeとして読みます。startは最初の位置、endはrestの位置です。`start_input.span_to(&rest)`が中心constructorで、文字列を直接所有しません。後からsource断片が要る場合は二つのInputからbyte差を使うhelperが必要になります。

```mermaid
flowchart LR
    P0["byte0 line1 col1"] -->|"a"| P1["byte1 line1 col2"]
    P1 -->|"newline"| P2["byte2 line2 col1"]
    P2 -->|"emoji grapheme"| P3["later byte line2 col2"]
```

### 4.1 walkthrough 11: ASCII newline
<!-- walkthrough -->

開始1:1で`"ab`+改行+`cd"`を全て進めます。byteは5、lineは2、columnは3になります。改行後`c`,`d`の二列と1始まりを合わせます。

### 4.2 walkthrough 12: CRLF
<!-- walkthrough -->

Inputのline更新はLFだけを改行として数えます。CRLFではCRが改行前columnへ一度加わるが、後続LFでlineを進めcolumnを1へresetし、最終tailで決まります。途中位置を観測するparserではCRとLFの分割advanceに注意します。

### 4.3 walkthrough 13: emoji grapheme
<!-- walkthrough -->

複数scalarからなるemojiを一括して非ASCII sliceとしてadvanceすればtailのgrapheme iteratorが一列と数えます。途中のscalar境界ごとに別々にadvanceすると各sliceのsegmentation文脈が失われ、一括時と同じcolumnになるとは限りません。incremental advanceの未検証境界です。

### 4.4 walkthrough 14: zero span
<!-- walkthrough -->

`ok(value)`や`position()`は入力を消費せず、start=endのzero-width spanを返します。zero spanは「位置情報なし」ではなく「この位置で起きた非消費操作」です。

### 4.5 walkthrough 15: spanのownership
<!-- walkthrough -->

Spanは二つのpositionを値として所有し、sourceへの参照を持ちません。ParseErrorへ安全に長期保存できる反面、該当source textをSpan単体から復元できません。

## 5. `Reply<T>`、`Parser<T>`、`ParseResult<T>`

`Reply<T>`は内部の一回実行結果です。Okはvalue、span、consumed、committed、restを持ちます。Errはerror、consumed、committedだけを持ちます。Errにrestがないので、失敗後のstate位置を採用するか開始へ戻すかはcombinatorが明示的に決めます。

```rust
pub enum Reply<T> {
    Ok { value: T, span: Span, consumed: bool,
         committed: bool, rest: Input },
    Err { error: ParseError, consumed: bool,
          committed: bool },
}
```

`consumed`は入力を進めた経路であること、`committed`は代替へ戻さない意思を表します。二つは独立なので四状態があります。空失敗だけが通常の`or`で右枝を許します。消費していなくてもcut後なら右へ行かず、消費していてもattemptで空失敗へ変えれば右へ行けます。

```mermaid
stateDiagram-v2
    state "unconsumed / uncommitted" as UU
    state "consumed / uncommitted" as CU
    state "unconsumed / committed" as UC
    state "consumed / committed" as CC
    UU --> CU: input advance
    UU --> UC: cut failure
    CU --> UU: attempt failure
    CC --> UU: attempt failure
```

`Parser<T>`はIDとclosureのArcを持ちます。cloneしてもIDとclosureを共有します。`Parser::new`はglobal AtomicU32からfresh IDを取り、`with_id`はwrapperに同じIDを維持できます。IDはPackrat keyとmeta keyなので、同じ意味のparserをcloneすることと、新しいparserをnewすることはcache上も異なります。

`ParseResult<T>`はrunnerが外へ返す集約で、value/spanをOption、diagnosticsをVec、recovered、legacy_error、profileを持ちます。Replyが一stepの制御情報なのに対し、ParseResultはsessionの観測結果です。成功値とrecovery診断が同時に存在し得ます。

### 5.1 walkthrough 16: pure success
<!-- walkthrough -->

Ok、consumed=true、committed=falseのReplyはrunnerで`Some(value)`とspanになります。stateに蓄積診断がなければdiagnosticsは空、recovered=falseです。

### 5.2 walkthrough 17: recovered success
<!-- walkthrough -->

recovery combinatorが代替値を返すとReplyはOkになり得るが、元errorはstate diagnosticsへpushされ、state.recovered=trueになります。最終ParseResultはvalueあり、diagnosticsあり、recovered=trueという三点を持ちます。

### 5.3 walkthrough 18: legacy error
<!-- walkthrough -->

runnerが失敗し`cfg.legacy_result=true`なら、同じParseErrorがdiagnostics先頭とlegacy_errorへ複製されます。二つの別failureではありません。件数を二重に数えません。

### 5.4 walkthrough 19: Parser clone
<!-- walkthrough -->

`let q=p.clone()`ではq.id()==p.id()です。同一offsetでpackratが有効なら同じMemoKeyを使います。独立した観測名が必要ならcloneだけでは足りないです。

### 5.5 walkthrough 20: fresh IDのwrap境界
<!-- walkthrough -->

AtomicU32はrelaxedで増えるがsourceにoverflow処理はないです。通常runで40億parserを作らないという現実的前提はあるが、ID一意性を数学的に永久保証する型ではありません。長時間生成stressは未検証です。

## 6. `ParseState`の状態群とsnapshot強度

`ParseState`は単なるInput cursorではありません。RunConfig、space/layout/identifier、memo、active parser、left recursion root、diagnostics、recovery counters、observer、CST builder、meta registry、observed tokens、DSL stack、context bridge、embedded LSP registry、resource countersを一runで可変所有します。

```mermaid
flowchart TB
    PS["ParseState"] --> CUR["input / lex / layout"]
    PS --> CTRL["memo / active / LR roots"]
    PS --> ERR["diagnostics / recovery"]
    PS --> VIEW["CST / meta / observed tokens"]
    PS --> DSL["DSL path / context / LSP"]
    PS --> BUD["profile / budgets"]
```

combinatorが失敗時に`state.set_input(start_input)`するだけなら、入力位置しか戻りません。すでに追加されたdiagnostic、CST token、meta child、observer countまで自動transaction rollbackされるとは限りません。一方、left recursion seed-growingは`ParseStateSnapshot`を作り、より広いstateをclone/restoreします。したがって「backtrackingはstateを戻す」という一般論を、全fieldの原子性へ拡張してはいけません。

stateとReply restの同期も重要です。primitive parserは多くの場合state.set_input(rest.clone())してReplyを返します。combinatorも子Replyのrestをstateへ設定します。runnerは最終Reply restをもう一度stateへ設定します。sourceを変更するとき、Replyだけ正しくてstate cursorが古い、または逆というbugを防ぐ必要があります。

### 6.1 walkthrough 21: thenのrollback
<!-- walkthrough -->

左成功後、stateはleft_restへ進みます。右失敗時、thenはstateをstart_inputへ戻します。ただしReply consumedは左または右のORでtrueを保ちます。cursor rollbackとcontrol historyは別です。

### 6.2 walkthrough 22: with_space scope
<!-- walkthrough -->

`with_space`はprevious spaceをcloneし、新spaceを設定してinner parserを実行し、結果にかかわらずpreviousへ戻します。Rust panicがinnerからunwindした場合に復元するRAII guardではないため、panic containmentは別問題です。

### 6.3 walkthrough 23: diagnostic side effect
<!-- walkthrough -->

左枝がstateへdiagnosticをpushして空失敗し、`or`が右枝を試した場合、inputは戻ってもdiagnosticが残る可能性をsource/testで確認する必要があります。ParseStateを純粋関数のcursorと仮定しません。

### 6.4 walkthrough 24: CST side effect
<!-- walkthrough -->

attempt対象がtokenをCST builderへrecordして後で失敗した場合、`attempt`自体はinputしか戻しません。CSTのlossless性をbacktracking全般へ主張する前に、token record timingとsnapshot範囲をtestします。

### 6.5 walkthrough 25: runごとのisolation
<!-- walkthrough -->

`run`は新しいParseStateを作るのでmemo/diagnosticsはrun間で共有しません。ただしParser closure、typed lex space global map、environment-backed debug flagなどprocess-wide要素は別に存在します。

## 7. `map`・`then`・`and_then`

<a id="parse-combinator-backtracking-recovery"></a>

`map`は成功値だけを変換し、span、consumed、committed、restを保存します。失敗はそのまま運びます。値変換が入力制御を変えないという契約です。ただしmapper自身の外部side effectはframeworkのrollback対象ではありません。

`then`は左を実行し、そのrestへstateを進めて右を実行します。両方成功なら開始から最終restまでを新spanにし、consumed/committedをORします。どちらか失敗ならstateを全体開始へ戻します。右のerror位置は保持されるので、表示位置まで開始へ戻るわけではありません。

```mermaid
sequenceDiagram
    participant T as then
    participant L as left
    participant S as ParseState
    participant R as right
    T->>L: parse(start)
    L-->>T: Ok(left, left_rest)
    T->>S: input = left_rest
    T->>R: parse(left_rest)
    alt success
      R-->>T: Ok(right, rest)
      T-->>T: Ok tuple, span start..rest
    else failure
      R-->>T: Err(error)
      T->>S: input = start
      T-->>T: Err with combined flags
    end
```

`and_then`は左valueから次Parserを動的に作るflatMapです。lengthをparseし、そのlengthだけbytesを読むparserを作る用途が典型です。control flowはthenに似るが、closure`f(value)`の実行と新parser生成が挟まります。C ABIではmapper callbackがparser handleを返し、nullならfail parserへ変えます。

### 7.1 walkthrough 26: map
<!-- walkthrough -->

digit parserが文字`'7'`、span 0..1を返し、mapが整数7へ変換します。restとflagsは不変です。

### 7.2 walkthrough 27: then成功
<!-- walkthrough -->

`tag("let").then(space())`を`"let x"`へ実行します。左rest byte3、右がspace一字を消費し最終rest byte4、全span 0..4、consumed=trueになります。

### 7.3 walkthrough 28: then右失敗
<!-- walkthrough -->

同parserを`"letX"`へ実行します。左は消費成功、spaceはbyte3で失敗します。stateはbyte0へ戻るがerror.positionはbyte3、Reply consumed=trueです。

### 7.4 walkthrough 29: commitの合成
<!-- walkthrough -->

左がOkかつcommitted=trueなら右が成功しても合成Okのcommitted=trueになります。commitは失敗時だけのfieldではなく、後続failure時に代替を抑止する履歴として成功Replyにも運ばれます。

### 7.5 walkthrough 30: and_then length
<!-- walkthrough -->

入力`"3abc"`で最初のdigitから3を得て、`take(3)`相当parserを作ります。動的parserはoffset1から`abc`を読み、全spanは0..4になります。lengthが100なら後段failureと左消費が合成されます。

## 8. `or`・`cut`・`attempt`の四状態

`or`は左優先です。左成功なら右を見ないです。左が`consumed=false && committed=false`のときだけ開始へ戻して右を試します。どちらか一方がtrueなら左errorを返します。これは仕様の「空失敗だけが代替可能」と一致します。

`cut`はinner失敗のcommittedを無条件にtrueにします。成功Replyのcommittedは変更しません。従って「ここまで見たらこの文法だ」と決める地点を置くには、どのparserにcutを掛けるかを慎重に読みます。

`attempt`はinner失敗を開始位置へ巻き戻し、consumed=false、committed=falseへ変えます。commitさえ解除する強いescape hatchです。広い範囲をattemptで包むと、深いfailureを捨てて高価な代替を試し、診断と性能を悪化させます。

```mermaid
flowchart TD
    L["left Err"] --> C{"consumed or committed?"}
    C -->|no| R["restore start; try right"]
    C -->|yes| E["return left Err"]
    A["attempt inner"] --> F{"inner Err?"}
    F -->|yes| U["restore; flags false/false"]
    CUT["cut inner Err"] --> K["committed true"]
```

### 8.1 walkthrough 31: keyword候補
<!-- walkthrough -->

左`tag("let")`、右`tag("lex")`を`"lex"`へ適用します。tag実装がprefix不一致を消費せず返すなら右が試され成功します。

### 8.2 walkthrough 32: prefix消費後failure
<!-- walkthrough -->

左が`l`,`e`を逐次消費してから`t`を期待し`x`で失敗する場合、consumed=trueなら右`lex`を試しません。文字列比較がatomicかcombinator列かで選択意味論が変わります。

### 8.3 walkthrough 33: attemptで救う
<!-- walkthrough -->

前の左枝を`attempt()`で包みます。failure時にbyte0へ戻し空失敗へ変えるため右`lex`が成功します。同時にbacktrack counterが増え、budget対象になります。

### 8.4 walkthrough 34: cutで構文を固定する
<!-- walkthrough -->

`if`を認識後にopening parenthesisがない場合を考えます。括弧parserのfailureをcutすれば一般identifier文法へ戻らず、「ifの後に括弧」という局所errorを残せます。

### 8.5 walkthrough 35: cut成功の誤読
<!-- walkthrough -->

`parser.cut()`は成功時にcommitted=trueへするわけではありません。sourceではOkのcommittedをそのまま返します。成功後に必ずcommit pointを立てたいなら`cut_here`との構成を確認します。

### 8.6 walkthrough 36: attemptとside effect
<!-- walkthrough -->

attemptはinputとReply flagsを戻すが、mapperが外部counterを増やした事実まで戻しません。parser closureをpureに近く保つ理由です。

## 9. `opt`・`choice`・lookahead・not-followed-by

`opt`はinnerの空失敗を`Ok(None)`へ変えるが、消費/commit失敗はerrorとして残します。optionalと「どんな失敗も無視する」は違います。`choice`はparser列を`or`で畳むため、途中枝のconsumed/committedが後続候補を止めます。

lookaheadは成功値とspanを得てもinputを開始へ戻し、Ok flagsをfalse/falseにします。失敗時もinputを戻すがcommittedは保持します。negative lookaheadはinnerが空失敗なら成功し、inner成功なら「後続禁止」errorになります。innerが消費/commit失敗した場合はそのerrorを伝えるので、単純な論理否定ではありません。

```mermaid
flowchart LR
    START["start"] --> LA["lookahead p"]
    LA --> TEMP["p inspects ahead"]
    TEMP --> RESTORE["restore input"]
    RESTORE --> OK["Ok consumed false"]
    RESTORE --> ERR["Err committed preserved"]
```

### 9.1 walkthrough 37: optional absent
<!-- walkthrough -->

sign parserを`"123"`へ実行し、先頭に符号がなく空失敗します。optはNoneをzero spanで返し、number parserが同じbyte0から続けられます。

### 9.2 walkthrough 38: optional malformed
<!-- walkthrough -->

符号開始後に必須tokenを読む複合parserが消費して失敗した場合、optはNoneにせずerrorを返します。optional構文の内部不備を隠しません。

### 9.3 walkthrough 39: empty choice
<!-- walkthrough -->

空Vecからchoiceを作る経路は「候補なし」のfailure parserになるかをsourceで確認します。FFI choiceはlen<=0をnullでなくこのchoiceへ渡すため、hostはvalid parser handleを受け得ます。

### 9.4 walkthrough 40: positive lookahead
<!-- walkthrough -->

`lookahead(tag("let"))`は`"let x"`でvalue/spanを返してもrestはbyte0です。その後の実parserが同じ文字をもう一度読みます。packrat有効なら同ID/offsetの再計算がmemo hitになり得ます。

### 9.5 walkthrough 41: forbidden suffix
<!-- walkthrough -->

keyword parserは`letx`を`let`+`x`として受けないため、後続がidentifier continueでないことをnegative lookaheadで確認できます。Unicode profileでcontinue集合が変わる点をV14境界へ接続します。

### 9.6 walkthrough 42: committed lookahead failure
<!-- walkthrough -->

lookahead内でcut後failureになればinputは戻るがcommitted=trueが残ります。`or`の右枝は抑止されます。非消費だから必ず安全に分岐できる、とは限りません。

## 10. `many`・`many1`・`repeat`と空成功

繰返しcombinatorの最大riskは、bodyが入力を進めず成功する「空成功」です。`many(ok(1))`が値1を無限に追加し続けるのを防ぐため、実装はOkでも`consumed=false`ならParseErrorにします。空成功は成功/失敗ではなく進行性の問題です。

`many`はcurrent_input、values、any_consumed、any_committedを持ちます。bodyが空失敗なら現在までのvaluesで成功します。bodyが消費またはcommitして失敗したら全体失敗し、stateを開始へ戻します。`many1`はmany成功後にVecが空なら「1回以上」をerrorにします。

`repeat(min,max)`はmax到達で成功し、body空失敗時にvalues.len()>=minなら成功します。max=Noneは上限なしだが空成功guardが停止を保証します。min/maxのFFI decoderは負値やmax<minを別の失敗へ縮約する境界を持ちます。

```mermaid
stateDiagram-v2
    [*] --> TryBody
    TryBody --> Append: Ok consumed
    Append --> TryBody: below max
    Append --> Success: max reached
    TryBody --> Success: empty Err and enough values
    TryBody --> Failure: consumed or committed Err
    TryBody --> EmptySuccessError: Ok unconsumed
```

### 10.1 walkthrough 43: many digits
<!-- walkthrough -->

digit bodyを`"123x"`へ適用します。1,2,3で三回消費し、xで空失敗します。manyはvalues `[1,2,3]`、span0..3、rest xで成功します。

### 10.2 walkthrough 44: zero occurrence
<!-- walkthrough -->

同じmanyを`"x"`へ適用します。最初から空失敗なので空Vec、zero span、consumed=falseで成功します。

### 10.3 walkthrough 45: many1 zero occurrence
<!-- walkthrough -->

many1なら前例の空Vecを検出しfailureへ変えます。error positionとstate開始位置をtestで固定します。

### 10.4 walkthrough 46: empty success body
<!-- walkthrough -->

`ok(1).many()`は最初のOkでconsumed=falseを検出し「繰り返し本体が空成功しました」と失敗します。無限loopしないことが安全contractです。

### 10.5 walkthrough 47: committed body failure
<!-- walkthrough -->

二回値を得た後、bodyがcut failureになります。manyは途中二値を返さず全体failureにし、committedを保持します。partial valuesは公開されません。

### 10.6 walkthrough 48: repeat max zero
<!-- walkthrough -->

repeat(min0,max0)はbodyを一度も呼ばず空Vec成功になります。実装loopのmax checkがbodyより前にあることを読みます。

### 10.7 walkthrough 49: repeat min不足
<!-- walkthrough -->

min3で二件後に空失敗すると「指定回数の繰り返しに失敗」となります。元body errorでなく新しいgeneric errorへ置換され、expected token詳細を失い得ます。

## 11. `sep_by`・`many_till`とtrailing separator

`sep_by`は最初のitemを特別扱いします。最初が空失敗なら空Vec成功、消費/commit失敗なら全体失敗です。一件得た後はseparator、itemを交互に読みます。separator成功後にitemが空失敗すると「区切りの後に要素が見つかりません」と消費failureになります。trailing commaを許すparserではそのままのsep_byを使わず、grammarを別構成します。

separator自身の空成功もguardされます。区切りが入力を進めなければloopが止まらないからです。separatorが空失敗すれば、それまでのvaluesで正常終了します。最後に試したseparator errorは捨てられ、成功へ変わります。

`many_till(item,end)`は各loopでendを先に試します。end成功ならend自体を消費したrestで成功します。endが空失敗ならitemを試します。endが消費/commit失敗ならitemへ行かず全体failureです。

```mermaid
flowchart TD
    FIRST["parse first item"] -->|empty Err| EMPTY["Ok empty"]
    FIRST -->|Ok consumed| SEP["parse separator"]
    SEP -->|empty Err| DONE["Ok values"]
    SEP -->|Ok consumed| ITEM["parse next item"]
    ITEM -->|Ok consumed| SEP
    ITEM -->|empty Err| TRAIL["Err trailing separator"]
```

### 11.1 walkthrough 50: comma list
<!-- walkthrough -->

`"a,b,c"`はitem a、comma、b、comma、cを読み、末尾でseparatorが空失敗して三値成功となります。

### 11.2 walkthrough 51: trailing comma
<!-- walkthrough -->

`"a,"`ではcomma成功後、次itemが末尾で空失敗します。sep_byは一値成功に丸めず、trailing separator errorを返します。

### 11.3 walkthrough 52: separator empty success
<!-- walkthrough -->

sepに`ok(())`を使うと、最初のitem後にseparatorがconsumed=falseで成功し専用errorになります。itemだけのempty-success guardでは足りないです。

### 11.4 walkthrough 53: first item consumed failure
<!-- walkthrough -->

最初のitemがprefixを読んで失敗すれば、空listとして成功しません。malformed first elementを「listなし」と誤認しません。

### 11.5 walkthrough 54: many_till empty end
<!-- walkthrough -->

入力先頭でendが成功すればitemは一度も実行されず空Vecを返します。endが消費するtokenなら全体consumed=trueになります。

### 11.6 walkthrough 55: end prefix failure
<!-- walkthrough -->

end parserが一部を消費して失敗するとitemへfallbackしません。end候補が共通prefixを持つならattempt範囲を検討します。

### 11.7 walkthrough 56: unterminated block
<!-- walkthrough -->

endが最後まで空失敗し、itemもEOFで空失敗するとmany_tillはitem errorを返します。明確な「終端なし」を出したければlabel/recoveryで文脈を加えます。

## 12. `chainl1`・`chainr1`とcall順

`chainl1(term, op)`は最初のtermを読み、その後`op term`を繰り返して左から畳みます。`1-2-3`は`(1-2)-3`で-4になります。`chainr1`は右側の連鎖を構築し、`1-(2-3)`のように右から適用します。結合性とは、同じ優先順位の演算子列を括弧なしでどちらへgroup化するかという規則です。

operation parserは`BinaryOp<T>`、すなわち`Arc<dyn Fn(T,T)->T>`を値として返します。token認識とAST/value構築を分けられます。C ABIではparserが返すParseValueをfunction pointerとみなし、`reml_call`でlhs/rhsを渡します。null callbackはunit fallbackになる経路があり、Rustの型安全性とは保証が違います。

```mermaid
flowchart LR
    T1["term 1"] --> OP1["op minus"]
    OP1 --> T2["term 2"]
    T2 --> OP2["op minus"]
    OP2 --> T3["term 3"]
    T3 --> L["chainl groups left"]
    T3 --> R["chainr groups right"]
```

### 12.1 walkthrough 57: left subtraction
<!-- walkthrough -->

`1-2-3`をchainl1で読みます。acc=1、最初のopでacc=-1、次でacc=-4になります。function適用順をtoken順と混同しません。

### 12.2 walkthrough 58: right subtraction
<!-- walkthrough -->

chainr1では右側`2-3=-1`を先に組み、`1-(-1)=2`となります。同じtokensでも結果が違うのでfixityは表示metadataでなく意味論です。

### 12.3 walkthrough 59: operator absent
<!-- walkthrough -->

最初のtermだけ成功しopが空失敗なら、一termの値で成功します。chainl1の「1」は一つ以上のtermを要求するという意味です。

### 12.4 walkthrough 60: operator後term欠落
<!-- walkthrough -->

`"1-"`でopを消費した後termが空失敗すれば全体は消費failureになります。`1`だけ成功としてtrailing operatorを残さないことをtestします。

### 12.5 walkthrough 61: callback side effect
<!-- walkthrough -->

BinaryOp closureがcounterを更新する場合、backtrackingで構文をやり直してもcounterは自動rollbackされません。AST constructorをpureにする方がparser制御と整合しやすいです。

### 12.6 walkthrough 62: deep right chain
<!-- walkthrough -->

chainr1が再帰実装なら長い右結合列でstackを消費し得ます。target sourceの実装とstress testを確認し、一般的な「trampoline対応」という仕様語を無条件に保証しません。

## 13. recovery mode、同期点、skip loop

recoveryは失敗を消す仕組みではありません。元errorを診断として残し、同期点まで入力を進め、代替値で上位grammarを継続する仕組みです。sourceの`recover_with_payload`はまずinner parserを実行し、成功なら何も変えません。失敗時、`recover_config.mode`がCollectでなければ開始入力へ戻して元Replyを返します。defaultはrecovery無効です。

Collectならcursorを開始へ戻し、`until` parserを現在cursorで試します。untilが成功しても入力を消費しなければ「recover until が空成功しました」というfailureにします。同期parser自身が進行しなければ同じ場所で永久loopするからです。untilが空失敗すると、cursorの先頭Unicode scalar一個分だけ進めて再試行します。

```mermaid
stateDiagram-v2
    [*] --> Inner
    Inner --> Success: Ok
    Inner --> OriginalError: Err and mode not Collect
    Inner --> TrySync: Err and Collect
    TrySync --> Recovered: sync Ok consumed
    TrySync --> SyncError: sync Err consumed/committed
    TrySync --> AdvanceScalar: sync empty Err
    AdvanceScalar --> TrySync
    AdvanceScalar --> OriginalError: EOF or limit
```

cursor進行は`char_indices().next()`の最初のchar長を使います。UTF-8 byteを一つずつ進めずscalar境界を保ちます。`recover_resync_bytes`は進んだbyte数をsaturating addします。limit以上になった時点で元errorへ戻るが、比較が`>=`なのでlimitちょうどの扱いをtestで確認する必要があります。

同期成功後、`match_sync_token(cursor, rest)`は同期parserが消費した文字列を得ます。設定sync tokenに完全一致、prefix一致、最後は実消費文字列へfallbackします。diagnosticへRecoverMetaを付け、state diagnosticsへpushし、recovery counter、recovered flagを更新し、代替値`with`をOkとして返します。spanは元failureのstartから同期後restまでです。

### 13.1 walkthrough 63: recovery disabled
<!-- walkthrough -->

malformed fieldをrecoverで包んでもdefault RunConfigでは元failureが返ります。APIを呼んだだけで回復が有効になるわけではありません。

### 13.2 walkthrough 64: semicolon同期
<!-- walkthrough -->

入力`bad ??? ; next`でfield parserが先頭失敗し、untilがsemicolonを消費します。cursorはUnicode scalarごとに進み、semicolon位置で同期成功します。代替field値、span先頭からsemicolon後、diagnostic一件、recovered=trueになります。

### 13.3 walkthrough 65: sync empty success
<!-- walkthrough -->

untilに`ok(())`を渡すと開始位置で成功するがconsumed=falseです。recoveryは専用errorを返し、無限loopを防ぎます。

### 13.4 walkthrough 66: sync committed failure
<!-- walkthrough -->

until parserがprefixを消費するかcutして失敗すると、cursorを次scalarへ進めずsync errorを返します。元grammar errorより同期grammar errorが表へ出ります。

### 13.5 walkthrough 67: EOFまで見つからない
<!-- walkthrough -->

sync tokenがなければcursorはEOFまで進みます。最後に元error、元consumed/committedを返し、state inputは開始へ戻ります。途中scan byteはcounterへ残る可能性があります。

### 13.6 walkthrough 68: multi-byte scan
<!-- walkthrough -->

日本語文字を含む壊れた領域でも一回のadvanceはchar.len_utf8()です。byte途中にcursorを作らないが、grapheme clusterを一単位で飛ばすわけではありません。

### 13.7 walkthrough 69: max diagnostics
<!-- walkthrough -->

同期成功しても既存diagnostics.len()がmax_diagnostics以上なら回復せず元failureへ戻ります。新diagnosticをpushした後に超過する設計ではなく、push前guardです。

## 14. insert/context/FixIt/panic block

`recover`、`recover_until`、`recover_with_default`は同じengineへRecoverActionの違いを渡します。`recover_with_insert`はaction Insert、inserted token、`ParseFixIt::InsertToken`を付けます。重要なのは、sourceが入力文字列へ実際にtokenを挿入するわけではないことです。同期点までskipし、caller提供の代替値を返し、「挿入すると直る」というmachine-readable提案を診断へ載せます。

`recover_with_context`はcontext文字列をmetadataへ持ちます。RunConfig recover notesがtrueなら同じcontextをhuman notesにも複製します。metadataとnoteは別consumer向けです。`recover_missing`はinsertのaliasで、異なるalgorithmではありません。

`panic_until`のpanicはRust panicではありません。compiler constructionでいうpanic-mode recovery、すなわち同期点まで大きくskipする回復戦略です。`panic_block(open,close)`はopen/closeのnestを考慮するsync parserを構築します。用語をunwind/catch_unwindと混同しません。

```mermaid
flowchart LR
    E["original ParseError"] --> M["RecoverMeta"]
    M --> A["action default/skip/insert/context"]
    M --> S["sync text"]
    M --> C["context"]
    E --> F["FixIt InsertToken"]
    M --> D["state diagnostics"]
    F --> D
```

### 14.1 walkthrough 70: missing semicolon
<!-- walkthrough -->

`recover_missing(sync, ";", default_ast)`はdiagnosticへinserted `;`とFixItを付けるが、source bufferを変更しません。CSTへsynthetic tokenが追加される保証もsourceで別確認が要ります。

### 14.2 walkthrough 71: context note off
<!-- walkthrough -->

contextはRecoverMetaに存在してもnotes設定がfalseならParseError.notesへは出ないです。structured consumerはrecover extensionを、human formatterはnotesを読む可能性があります。

### 14.3 walkthrough 72: context note on
<!-- walkthrough -->

notes=trueならcontextがplain DiagnosticNoteへ投影されます。metadataとnoteの二箇所に同じ文言があるため、別error二件と数えません。

### 14.4 walkthrough 73: nested panic block
<!-- walkthrough -->

open `{`、close `}`で壊れたblock内にさらに`{...}`があれば、depthを増減して外側closeまで同期する設計を期待します。quote/comment内braceをどう扱うかはsync parserの字句能力に依存します。

### 14.5 walkthrough 74: replacement value ownership
<!-- walkthrough -->

`with.clone()`が各回復成功で返るため、TはCloneを要求します。巨大ASTのdeep clone costやshared node設計を考慮します。

## 15. ParseErrorからGuardDiagnosticへの投影

`ParseError`はmessageとpositionだけでなくsource_dsl、embedded metadata、expected_tokens、recover、fixits、notes、stable code候補、JSON extensionsを所有します。これは表示済み文字列ではなく「素の解析事実と提案」を集約する型です。

```rust
pub struct ParseError {
    pub message: String,
    pub position: InputPosition,
    pub expected_tokens: Vec<String>,
    pub recover: Option<RecoverMeta>,
    pub fixits: Vec<ParseFixIt>,
    pub code: Option<&'static str>,
    pub extensions: Map<String, Value>,
    // source_dsl, embedded metadata, notes も保持する
}
```

`to_guard_diagnostic`はpositionを`parser.position`、expectedを`parser.syntax.expected_tokens`へ置きます。明示codeがなければexpected空で`parser.syntax.error`、非空で`parser.syntax.expected_tokens`を選びます。recoverは`recover` object、fixitは`fixits` array、notesはDiagnosticNoteへ投影します。user extensionsは既存canonical keyを上書きせず追加されます。

embedded metadataがあればdsl id、parent、graph、spanをextensionsとaudit metadataへ加えます。metrics feature有無でhelper実装は分岐するが、feature-offにもlocal projectionがあります。featureなしだからDSL metadataが完全に消える、とは言えません。

```mermaid
flowchart LR
    PE["ParseError"] --> GD["GuardDiagnostic"]
    PE --> POS["parser.position"]
    PE --> EXP["expected_tokens"]
    PE --> REC["recover"]
    PE --> FIX["fixits"]
    PE --> DSL["dsl graph/span audit"]
```

### 15.1 walkthrough 75: generic syntax error
<!-- walkthrough -->

expected tokenなし、明示codeなしならcodeは`parser.syntax.error`、domainは`parser`、severityはErrorになります。

### 15.2 walkthrough 76: expected tokens
<!-- walkthrough -->

expectedが`)`と`,`ならarrayとして保持され、auditにはcount 2が入ります。sourceのbuilderは重複排除やsortを必ず行うとは限らないため、順序・重複はproducer契約も見ます。

### 15.3 walkthrough 77: numeric overflow
<!-- walkthrough -->

`numeric_overflow_error`はcode `parser.number.overflow`、radix/target/min/max extension、min/max notesを作ります。digitsはmessageへ入ります。表示とmachine metadataの両方を追います。

### 15.4 walkthrough 78: extension collision
<!-- walkthrough -->

callerが`parser.position`をcustom extensionsへ入れてもprojectionのcanonical positionが先に存在するため上書きされません。custom keyが無条件優先するわけではありません。

### 15.5 walkthrough 79: embedded failure
<!-- walkthrough -->

子DSL errorはsource_dsl、parent id、root/path/depth/edges、embedding start/end/mode/spanを持ち得ます。単一positionだけでなく、どのDSL境界内の失敗かを診断consumerが再構成できます。

## 16. `require_eof`、legacy result、profile output

runner`run`は新ParseStateを作りparser.parseします。budget_errorがstickyに立っていればReplyより優先してfailureへします。Reply Okならstateをrestへ設定し、`require_eof`がtrueかつrestが空でなければ「未消費の入力が残っています」というerrorへ変えます。partial parseを許すparserでもrunner設定が全入力消費を要求できます。

その後、state diagnosticsを結果へextendし、recovered flagをORします。observer profileがあればresultへ付けます。profile output pathがあればJSONをfilesystemへ書き、失敗時はstderrへ出すだけでparse result自体をfailureへしません。profiling artifact failureとgrammar failureは別channelです。

`run_with_cst`はCST modeをconfig extensionで有効化し、成功時に`CstOutput { ast, cst }`を返します。builderがなければ`CstNode::empty()`へfallbackします。CST欠落をrunner errorにするstrict contractではありません。

### 16.1 walkthrough 80: require_eof true
<!-- walkthrough -->

integer parserを`"12x"`へ実行して12まで成功しても、rest `x`があるため最終valueはNoneになり未消費errorになります。

### 16.2 walkthrough 81: require_eof false
<!-- walkthrough -->

同入力でfalseならvalue 12とspan0..2を返します。ただしParseResultにrest fieldはないです。仕様の`run_partial`を期待するcallerは現行Rust facadeを別確認します。

### 16.3 walkthrough 82: recovered + eof
<!-- walkthrough -->

recoveryが同期点まで進み代替値を返しても、その後restが残りrequire_eofを満たさなければ最終valueなしになり得ます。stateに回復diagnosticも残り、複数原因を読む必要があります。

### 16.4 walkthrough 83: profile write failure
<!-- walkthrough -->

parser計算が成功しprofile pathへの書込みがpermission errorでも、stderr messageだけでParseResult valueは保たれます。CIでartifact必須ならrunner外で存在確認が要ります。

### 16.5 walkthrough 84: empty CST fallback
<!-- walkthrough -->

CST収集を有効化してもtoken helperを通らないcustom parserならbuilderが空rootまたはfallbackを返します。AST成功がsource text完全保存を意味しません。

## 17. input/depth/backtrack/memo/AST/recovery budget

resource limitは`RunConfig.extensions["limits"]`の数値keyから読みます。`max_input_bytes`は最初のparser invocationでremaining lengthと比較します。`max_ast_nodes`という名前だが実装counterは`parser_invocations`であり、実AST node数そのものではありません。名前と計測対象を区別します。

`max_depth`は`active_parsers.len()`と比較します。再帰call stackの全frame数と完全一致するとは限りません。`max_backtracks`はattemptがrecord_backtrackするたび増え、limitを「超えた」時にerrorなので境界は`>`です。`max_memo_entries`は新key挿入前のmemo.len()>=limitでsticky errorを立てます。

budget errorは最初の一件だけ保存されます。`set_budget_error`は既にSomeなら置換しません。以後`enter_resource_scope`がcloneしたerrorをcommitted failureとして返し、runnerもparse後にtakeしてReplyより優先します。このsticky designで、深いcombinatorがerrorを別成功へ丸めることを防ぎます。

```mermaid
flowchart TD
    CALL["Parser::parse entry"] --> INC["invocations += 1"]
    INC --> CHECK["input / nodes / depth"]
    CHECK -->|exceeded| STICKY["budget_error = first error"]
    ATT["attempt failure"] --> BT["backtrack += 1"]
    BT --> STICKY
    MEMO["memo_put new key"] --> STICKY
    STICKY --> FAIL["committed Err / runner override"]
```

### 17.1 walkthrough 85: input bytes
<!-- walkthrough -->

limit3でUTF-8日本語一文字3 byteは通り、ASCII4字は失敗します。文字数ではなくremaining().len()のbyte数です。

### 17.2 walkthrough 86: AST node名称
<!-- walkthrough -->

一つのAST nodeを作るため十個のhelper parserを呼べばinvocationsは十以上になります。`max_ast_nodes=5`を「出力node最大5」と説明しません。

### 17.3 walkthrough 87: backtrack境界
<!-- walkthrough -->

limit0では最初のrecordでcount1>0となりerrorになります。limit1なら一回は許し二回目でerrorとなります。

### 17.4 walkthrough 88: memo limit zero
<!-- walkthrough -->

memo空でも新keyを入れようとするとlen0>=limit0なのでerrorになります。既存key更新なら`!contains_key`がfalseで挿入可能です。

### 17.5 walkthrough 89: first error wins
<!-- walkthrough -->

depthを先に超え、その後memoも超えてもsticky codeはdepthのままです。複数budget violationを集約する型ではありません。

### 17.6 walkthrough 90: snapshot外counter
<!-- walkthrough -->

ParseStateSnapshotにはparser_invocations、backtrack_count、budget_error、observerが含まれません。seed-growingでstateをrestoreしても計算cost counterを巻戻しません。これはresource accountingには自然だが、完全transaction snapshotではありません。

## 18. `ParserId`とPackrat `MemoKey`

<a id="parse-packrat-left-recursion-resource"></a>

Packrat parsingは、同じparserを同じ入力位置で再実行した結果をmemoizeし、backtrackingによる再計算を避ける方式です。keyは`(ParserId, byte_offset)`です。valueは`Box<dyn Any + Send + Sync>`に型消去した`MemoizedReply<T>`または左再帰seedです。

```rust
pub type MemoKey = (ParserId, usize);
pub type MemoEntry = Box<dyn Any + Send + Sync>;
pub type MemoTable = HashMap<MemoKey, MemoEntry>;
```

keyにRunConfig、space、DSL context、generic TのTypeIdは入りません。一runの途中で同ID/offsetに対する意味を変えるwrapperがあるとcache整合性が問題になります。このため`memo_allowed`やstate設計を読む必要があります。memo hitのReplyはcloneされ、value TもCloneを要求します。

### 18.1 walkthrough 91: repeated lookahead
<!-- walkthrough -->

同じparser IDをoffset0で二度lookaheadし、packratが有効なら二回目はmemo hitになり得ます。observerはhit/missを数えます。

### 18.2 walkthrough 92: cloneとmemo
<!-- walkthrough -->

Parser cloneは同IDなのでmemoを共有します。似たclosureを`Parser::new`で作り直すとfresh IDで別entryになります。

### 18.3 walkthrough 93: offset違い
<!-- walkthrough -->

同じidentifier parserでもbyte0とbyte10は別MemoKeyです。input contentが同じsubstringでも位置が違えば共有しません。

### 18.4 walkthrough 94: type downcast mismatch
<!-- walkthrough -->

同keyに別Tのentryが入れば`downcast_ref`が失敗しmemo_getはNoneになります。型衝突をstructured errorにせずcache miss風に扱います。正常設計では同ParserIdが一つのTへ固定されることが前提です。

## 19. memo hit/missと型消去の代償

Parser::parseはresource scope後にkeyを作ります。packratかつmemo_allowedならmemo_getし、見つかればhitを記録して即returnします。見つからなければmissを記録します。left recursionを許さない通常経路ではactive setへkeyを入れ、closureを実行し、setから外し、memo_putします。

memo Replyはvalue、error、rest Inputをclone保持します。大きなAST値を直接Tにするとmemo entryごとのclone/retention costが増えます。Arc node等を使えばcloneは軽くなるが、run終了までmemoが全entryを保持します。Packratの線形時間という説明には、grammar条件とmemory O(parser positions)の代償があります。

### 19.1 walkthrough 95: error memo
<!-- walkthrough -->

失敗Replyもmemoizeされます。同じ位置で同じparserを再試行してもclosureを動かさず同errorをcloneします。state side effectがclosure内にあれば二回目には再現されないため、purityが重要です。

### 19.2 walkthrough 96: memo budget
<!-- walkthrough -->

limit到達時、memo_putはentryを入れずbudget errorをstickyにします。直前のReply自体はcallerへ戻り得るがrunnerがbudgetを優先してfailureにします。

### 19.3 walkthrough 97: memory retention
<!-- walkthrough -->

長い入力で多数位置を試すと、rest InputはArc sourceを共有するがTやerror Stringはentryごとに保持します。source copyゼロとmemo全体memory小は同義でないです。

## 20. left recursion guardとseed-growing

左再帰とは、parser Aが入力を進める前に再びAを呼ぶ文法です。単純再帰ではstack overflowします。packrat無効またはstrategy Offでactive同keyを検出すると、sourceは`left recursion` errorをcommitted=trueで返します。これが安全guardです。

seed-growingは最初にfailure seedをmemoへ置き、Aのbodyを一度実行し、成功が入力を進める限りそのReplyをseedへ更新して再実行します。再帰参照はmemo seedを読み、前回までの最良結果を使います。進行量が増えなくなった固定点で停止し、最も遠く進んだstate/Replyを採用します。

```mermaid
stateDiagram-v2
    [*] --> InsertFailureSeed
    InsertFailureSeed --> RunBody
    RunBody --> SaveBest
    SaveBest --> RestoreStart
    RestoreStart --> RunAgain
    RunAgain --> SaveBest: progress increases
    RunAgain --> RestoreBest: progress not greater
    RestoreBest --> MemoizeFinal
    MemoizeFinal --> [*]
```

進行量helperはOkならrest.byte_offset、Errならstart_offsetを返します。名前は「消費byte数」風だがabsolute offsetで比較します。最初のbestがstart offsetなら成長なしとして即returnします。Autoではseedが実際に再帰参照されたかused flagを見て、使われなければ通常結果で終えます。

### 20.1 walkthrough 98: direct left recursion off
<!-- walkthrough -->

`expr := expr '+' number | number`をoffset0で呼び、exprがoffset0のまま再入します。active keyを検出しOffならcommitted left-recursion errorとなります。

### 20.2 walkthrough 99: initial seed
<!-- walkthrough -->

Onではkeyへ空failure seedを置きます。body内の再帰exprはseedを読み、最初はfailureなのでfallback numberが`1`まで進みます。これが最初のbestです。

### 20.3 walkthrough 100: second growth
<!-- walkthrough -->

開始へrestoreしseedに`1`成功を置いてbodyを再実行します。再帰exprが`1`を返し、その後`+2`まで読んでprogressが増えます。bestを`1+2`へ更新します。

### 20.4 walkthrough 101: fixed point
<!-- walkthrough -->

次回`+`がなければprogressが前回以下となります。loopを止めbest_stateへ戻し、final Replyを通常memoへ置きます。

### 20.5 walkthrough 102: failure seed used flag
<!-- walkthrough -->

Autoでbodyが実は左再帰を使わなければseed memoは読まれずused=falseです。追加growth loopを省略します。performance optimizationであり、結果定義と区別します。

## 21. snapshot/restore・停止・auto/on/off

seed-growingのsnapshotはinput、diagnostics、DSL/context/LSP、recovered、active/root、recovery counters、lex/layout、meta/observed/CSTをcloneします。一方memo、observer、invocation/backtrack/budget、auto roots、left-recursion memo trackingは含まれません。algorithmが消すべきsemantic side effectと、累積すべきcost/control stateを選別しています。

各growth前にroot以外でmark後に追加したmemoをclearします。古い下位parser結果を残すと、新しいseedでさらに成長できないからです。root key自体はseedとして維持します。loop後はbest_stateをrestoreするため、最後の「進まなかった試行」が残したdiagnostic/CSTを採用しません。

strategy Onは許可rootを広く扱い、Autoはactive同keyを検出したparser IDをauto rootへ登録します。Offはguardします。いずれもleft recursion enabled条件にpackratが必要です。設定でleft_recursion Onだけにしてpackrat falseならseed-growingしません。

### 21.1 walkthrough 103: packrat false + On
<!-- walkthrough -->

left_recursion settingがOnでも`left_recursion_enabled = packrat_enabled && strategy != Off`なのでfalseになります。active再入をどのguardが止めるかを実装条件で確認し、設定名だけで支持済みと判断しません。

### 21.2 walkthrough 104: best diagnostics
<!-- walkthrough -->

成長途中の試行がerrorをdiagnosticsへpushしても、より良いbest snapshotが選ばれればその時点の一覧へ戻ります。最後の失敗試行の副作用を出力へ混ぜない狙いがあります。

### 21.3 walkthrough 105: observerは累積
<!-- walkthrough -->

snapshotにobserverがないため、捨てたgrowth試行のhit/miss/backtrackもprofileへ残ります。profileは最終semantic pathだけでなくalgorithm work量を測ります。

### 21.4 walkthrough 106: budgetは累積
<!-- walkthrough -->

parser_invocationsも戻りません。seed growthが多ければmax_ast_nodesという名のinvocation budgetへ早く達します。左再帰を使うgrammarではlimit校正が必要です。

### 21.5 walkthrough 107: non-growing grammar
<!-- walkthrough -->

bodyが空成功だけならbest_progressはstart offsetと等しく、growthせず返ります。空成功を左再帰で無限に成長させません。

### 21.6 walkthrough 108: indirect recursion
<!-- walkthrough -->

A→B→Aの間接左再帰でどのIDがauto rootになり、Bのmemoがclear対象になるかはdirect caseより複雑です。既存testがdirectだけなら間接支持を主張しません。

<a id="parse-cst-meta-observation"></a>

## 22. CST builderは捨てた空白を後から拾う箱ではない

抽象構文木（AST）は、後段の評価やコード生成に必要な構造だけを残します。たとえば識別子の左右に空白が一つあったか三つあったか、コメントが演算子の前に置かれたか後ろに置かれたかは、通常のASTには不要です。しかしformatter、source-to-source変換、IDEのrename、コメントを保存した自動修正では、その「不要だった情報」が必要になります。具体構文木（CST）は、構文を認識した結果に原文由来のtokenとtriviaを結び付けるための表現です。

`cst.rs`の実装は、一般的な任意階層CST builderより意図的に小さいです。`CstBuilder`が持つのは、確定済み`nodes`、まだ所属先が決まっていない`pending_trivia`、開始位置`start`、最後に追加されたtokenの終端`end`です。開きノード・閉じノードを管理するstackも、grammar ruleごとのbranch構築APIもないです。`push_token`は一つのtokenを、一つの`CstNode`で包みます。最後の`finish`がそれらのtoken nodeを`root`の子へ並べます。この形を先に理解しないと、型名`CstNode`から「式、項、primaryの階層まで自動的に復元される」と読み違えます。

`Token`は`kind`、原文`text`、`Span`を所有します。`Trivia`も`TriviaKind`、`text`、`Span`を所有します。どちらも入力`Arc<str>`へのslice参照ではないので、解析終了後に元入力viewの寿命へ縛られません。一方、文字列を所有値へ移す分だけallocation/copyの費用があり、大きな文書で「CSTを有効にしたときだけ遅い」という症状を考える際の候補になります。型の`Clone`は深い構造を複製し得ます。snapshot/restoreがCST builderをcloneする設計と合わせれば、backtrackingが多いgrammarでの費用はtoken数だけでは決まりません。

### 22.1 pending triviaの所有先

`push_trivia(trivia, trailing)`は、どちらの値でも必ずtriviaを`pending_trivia`へpushします。`trailing == true`で、かつ既存nodeがあれば、同じtriviaのcloneを直前nodeの`trivia_trailing`にもpushします。したがってtrailing指定された空白は、直前tokenの末尾と、次に来るtokenの先頭の双方へ現れ得ます。これは同じobjectを共有するaliasではなく、同値の所有copyを二か所へ載せる「共有付着」です。

次の`push_token`は`mem::take`でpending全体を取り出し、新nodeの`trivia_leading`にします。builder側のpending vectorは空のvectorへ戻ります。tokenのspanとkindはnode用にcloneされ、token自身は`CstChild::Token`へmoveされます。`end`はtoken spanの終端で更新されます。root spanの終端はtriviaの終端ではなく最後のtoken終端なので、末尾コメントまでroot spanが延びるとは限りません。

この付着規則に「コメントは必ず次tokenに属する」「改行は必ず前tokenに属する」という言語意味はないです。callerが`trailing`をどう渡したかと、呼び出し順が結果を決めます。`TriviaKind::Whitespace`、`Comment`、`Layout`は分類を保持するが、kind自体が付着方向を決めません。formatterが独自のコメント所属規則を必要とするなら、このCSTをそのまま意味モデルにせず、spanと行関係から再分類する層が必要です。

### 22.2 finishの三つの終わり方

入力にtokenが一つ以上ありpendingが空なら、`finish`はnode列をそのままrootのboxed childへ移します。pendingが残り、nodeがあるなら、pendingを最後のnodeのtrailingへ`append`します。tokenが一つもないのにtriviaだけあるなら、root自身のleadingへpendingを移します。完全に空ならrootのleadingもchildrenも空で、spanは`start`からcallerの`fallback_end`になります。

`end`が一度でも設定されればfallbackは使われません。そのため、最後のtoken後に大量のtriviaを記録してもroot span endは最後のtoken endです。spanを「rootに所有された全原文の範囲」とみなすconsumerは、この差を補正しなければなりません。反対に、spanを「構文上意味のあるtoken範囲」と読むなら現実装と整合します。型だけではどちらの定義か分からず、`finish`の分岐が答えです。

### 22.3 walkthrough 109: 先頭コメント
<!-- walkthrough -->

開始位置0でcommentを`trailing=false`としてpushし、その後`let` tokenをpushします。commentはpendingから`let` nodeのleadingへmoveされます。rootのleadingではありません。tokenが来なければ同じcommentはroot leadingになるため、同じtriviaでも後続tokenの有無で格納場所が変わります。

### 22.4 walkthrough 110: token間の空白
<!-- walkthrough -->

`x` token、空白triviaを`trailing=true`、`+` tokenの順に追加します。空白のcloneは`x` node trailingへ入り、元値はpendingを経て`+` node leadingへ入ります。consumerが両方を直列出力すると空白を二重出力します。どちらか一方を正準所有者と決めるか、spanで重複を除く必要があります。

### 22.5 walkthrough 111: triviaだけの入力
<!-- walkthrough -->

空白とコメントだけをpushしてfinishします。childrenは空、root leadingに二要素、root endはfallbackとなります。`CstNode::empty()`とはkindもtriviaも異なります。空AST用のplaceholderと、空白だけを保存したrootを混同しません。

## 23. `run_with_cst`と「lossless」の保証範囲

CSTを返すrunnerの価値は、ASTを別経路でもう一度parseするのではなく、一回のparser実行中に記録したtoken/triviaをASTと組にして返せる点にあります。`CstOutput<T>`は`ast: T`と`cst: CstNode`を所有するだけの単純なcontainerであり、両者のnode間対応表は持ちません。このため「このAST nodeを生成したCST nodeはどれか」を逆引きしたいconsumerには、AST側span、parser metadata、または別の対応層が必要になります。

ここでlosslessという語を慎重に使う必要があります。`CstBuilder`は渡されたtokenとtriviaのtextを捨てません。しかし、入力全体を自動scanして未記録byteを拾う仕組みではありません。parser経路がtokenを認識してもCST記録APIを呼ばなければ、そのtextはCSTへ現れません。失敗してbacktrackした枝の記録はsnapshotで戻され得ます。回復時にskipされた文字列をtriviaまたはerror nodeとして記録しなければ、やはり欠落します。したがって保証は「記録された要素について所有情報を保つ」であり、「任意parserをCST modeで走らせるだけで原文をbyte-for-byte再構成できる」ではありません。

この差はテスト設計へ直結します。本当にlosslessを主張するなら、CSTの全leafとtriviaをspan順に正規化して原文へ戻し、元入力と一致するpropertyを、成功・回復・コメント・Unicode・末尾triviaについて確認する必要があります。現target群のunit/integration証拠だけで、その普遍命題までは支持できません。本書では「CST出力」と「完全なround-trip保証」を分けて記述します。

またCST builderはParseState snapshotに含まれます。`attempt`は入力だけを単純に戻す箇所がある一方、左再帰growthはより広いsnapshotを復元します。どのcombinatorがどの強度でstateを戻すかによって、失敗枝のCST記録が残るかどうかが変わる可能性があります。CSTのbugを見たら`cst.rs`だけでなく、記録を呼ぶtoken parserと、周囲のstate rollbackを同じcall chainで追うべきです。

### 23.1 walkthrough 112: ASTは正しいがCSTが空
<!-- walkthrough -->

literal parserが入力を進めてASTを返すがCST token記録をしない場合を考えます。run自体は成功し、ASTも期待値になります。builderはnodeなしでfinishされ、CST rootは空になります。runnerの成功はlossless性の証明ではありません。

### 23.2 walkthrough 113: 最後のコメントとroot span
<!-- walkthrough -->

`x //note`をparseし、`x` tokenと末尾commentが記録されたとします。finishでcommentは最後node trailingになるが、root endは`x` token endのままです。consumerがroot spanだけ切り出すとcommentを含めません。trivia spanも読まなければなりません。

### 23.3 walkthrough 114: backtrackしたtoken
<!-- walkthrough -->

左枝がtoken `ab`を記録した後に失敗し、右枝へ戻ります。入力だけが戻りCST builderが戻らない経路ならghost tokenが残り得ます。広いsnapshotをrestoreする経路なら消えます。実際の保証を判断するには、token記録APIから最寄りの`or`/`attempt`までsourceを追い、テストでCST childrenを直接assertします。

## 24. ParserMetaRegistryは実行結果ではなくgrammarの観測図である

`meta.rs`の`ParserMeta`は、parser ID、kind、name、任意doc、子parser ID列、任意token kindを持ちます。ASTやReplyとは異なり、何をparseしたかではなく「どのparserがどの名前と関係を持つか」を記述します。`ParserMetaKind`は`Rule`、`Keyword`、`Symbol`、`Token`の四種です。`ObservedToken`はこれと別で、実際に観測されたtokenのkind文字列とspanを持ちます。定義時のgrammar graphと実行時のtoken traceを一つの型に押し込まない設計です。

registryは`HashMap<ParserId, ParserMeta>`です。`register`はentry APIを使い、IDが未登録なら渡されたkind/name/token_kindで作ります。すでに登録済みならkindとnameを書き換えず、既存`token_kind`が`None`の場合だけ新しいtoken_kindを入れます。したがって「後からより詳しいrule名で登録し直す」といった更新APIではありません。最初の登録が正準になり、後続登録はtoken kindの穴埋めに限定されます。

これはwrapper combinatorが同じParserIdを引き継ぐか、新IDを得るかを読む理由でもあります。同IDへ異なる名前を登録しても後勝ちにはなりません。表示名が予想外なら、registryの最終状態だけでなく、そのIDを最初にregisterしたconstruction pathを探します。`ParserId::fresh`の発行時点とmetadata decoratorの順序が、UIに出る名称を決めます。

`add_child`はparent entryが存在するときだけ動き、`children.contains`で重複を防いでからpushします。child自体がregistryに存在するかは検証しません。このためdangling child IDを型レベルでは防がず、parent未登録時の呼び出しもerrorではなくno-opです。重複抑止は線形探索なので、子が極端に多い合成parserを何度も登録する場合は二次的な費用になり得るが、通常のgrammar graph規模では順序を保つ単純さが利点になります。

`values()`はHashMapのvalues iteratorをそのまま返します。登録順、ID順、名前順は保証しません。debug dumpや生成documentationで順序が必要ならconsumerがsortします。snapshot testにvaluesの生順を固定すると、実行やhash seedの差で不安定になります。これはoperator builderが`IndexMap`で登録順を明示的に保つ設計との重要な対比です。

### 24.1 doc normalizationの小さな意味差

`normalize_doc`は`text.lines()`で行を反復し、各行に`trim_end`を適用してLFでjoinします。CRLFは`lines`によって行境界として扱われ、出力はLFへ揃います。行末のspace/tabは消えます。一方、末尾改行そのものを保存する関数ではありません。`"a\n"`と`"a"`はいずれも`"a"`になり得ます。空行の内部はjoinによって残るが、原文のnewline表現や末尾newline有無をCSTのように保存する目的ではありません。

doc stringは診断や可視化に使う説明文であってsource sliceではないため、この正規化は合理的です。ただしformatterの原文保存処理に転用してはいけません。同じ「文字列を整える」helperでも、documentation canonicalizationとlossless text preservationは反対の要件を持ちます。

### 24.2 walkthrough 115: 二度目のregister
<!-- walkthrough -->

ID Pを`Rule, "expr", None`で登録し、後から`Token, "plus", Some("operator")`で登録します。最終kind/nameはRule/exprのまま、token_kindだけoperatorになります。二度目のnameが採用されると仮定したdebug UIは誤ります。

### 24.3 walkthrough 116: parent未登録
<!-- walkthrough -->

`add_child(P, C)`をPのregister前に呼びます。関数は何も返さず、関係も保存しません。その後Pをregisterしても過去のchildは復元されません。construction orderに依存するsilent lossであり、graph欠落の調査点になります。

### 24.4 walkthrough 117: docの末尾改行
<!-- walkthrough -->

`"first  \r\nsecond\t\r\n"`をnormalizeします。行末空白とCRが消え、行間はLF一つになり、末尾newlineは出力されません。これは正規化としては成功だが、入力再現には使えません。

### 現行補足――Cycle 5追補: parser metadataの順序をIDで固定する {#cycle5-v17-parser-meta-order}

`ParseMetaRegistry::values()`を観測・snapshotへ使うなら、`HashMap`のiteration orderは契約にできません。現行registryは`BTreeMap<ParserId, ParserMeta>`を使い、`ParserId`へ`Ord`を追加しました。20を先に、10を後に登録しても列挙は10、20になります。これは登録順を意味順にした変更ではありません。parser identityという既存の安定keyをprojection順の正本にした変更です。operator overrideなど、順序自体がsemantic priorityになり得る別mapは同時に変更せず、独立した仕様判断として残します。

## 25. observer、profile、debugを「答え」と取り違えない

parser observerは、memo hit/miss、backtrack、rule enter/exitのような実行事実を外へ観測させます。profile出力は、最終ASTの一部ではなく、そこへ到達するために実行した仕事の測定です。前節までに見たとおり、左再帰seed-growingのsnapshotはobserverを巻き戻しません。最終採用されなかったgrowth試行も計数へ残ります。これはprofileがsemantic pathではなくalgorithmic workloadを示すという意味で正しいです。

一方、診断調査で「observerに三回出たから、そのruleがASTに三nodeある」と結論してはいけません。backtrack、lookahead、memo miss、左再帰growthにより、同じoffsetの同じparserが複数回観測されます。memo hitならclosure本体を再実行せず結果だけ返す可能性もあります。観測回数、parser invocation budget、AST node数は別の量です。特に`max_ast_nodes`という設定名に対して実装カウンタがparser invocationを数える箇所は、名称と測定対象の差を明記して運用する必要があります。

debug環境変数やtraceは、実装分岐を可視化する助けになるが、公開契約そのものではありません。出力文言、順序、stderr/stdout、release buildでの有無をconsumer APIとして固定しません。再現報告には、入力、RunConfig、parser構築、基準commit、最終Reply/diagnosticとともに補助traceを添えます。traceだけを証拠にすると、observerの非巻戻し性やHashMap順序に引きずられます。

### 25.1 walkthrough 118: lookaheadの二重観測
<!-- walkthrough -->

lookaheadでkeywordを確認し、その後本parseでも同じkeyword parserを走らせます。ASTには一tokenでもobserver enterは二回になり得ます。memo設定とID共有によって二回目がhitならclosure実行回数はさらに別になります。

### 25.2 walkthrough 119: failure branchのprofile
<!-- walkthrough -->

`attempt(long_form).or(short_form)`でlong_formがほぼ末尾まで進んで失敗し、short_formが成功します。最終ASTはshortだけだがprofileにはlongの費用も含まれます。これはnoiseではなく、遅さを説明する重要な値です。

<a id="parse-embedded-dsl-graph-context"></a>

## 26. embedded DSLは入力内にもう一つの入力座標系を作る

embedded parserは、host言語の入力中にある区間を切り出し、別のparserへ渡します。`EmbeddedDslSpec<T>`はDSL ID、開始/終了文字列を持つ`EmbeddedBoundary`、inner `Parser<T>`、任意LSP server、`EmbeddedMode`、`ContextBridge`を所有します。これらは単なるdelimiter parserより広い情報だが、各fieldが宣言されていることと、そのpolicyがこのmoduleで強制されることは区別しなければなりません。

`EmbeddedBoundary::match_start`と`match_end`は、現在の`remaining()`が指定文字列で`starts_with`なら、その文字列のbyte長だけ`advance`した新しいInputを返します。regex、token boundary、Unicode正規化は介在しません。start/endがUTF-8文字列なので通常の構築ではadvanceは文字境界になるが、空delimiterも型では禁止されていません。空startは常に一致し、空endを`find`すれば最初の位置0になります。builder validationがない以上、caller側のspec検証事項です。

`embedded_dsl`の主要経路は、まずstart prefixを照合します。不一致なら入力を消費していない通常failureです。一致すると`content_start`を記録し、残り文字列に対して`find(end)`を行います。見つかるのは最初のbyte位置であり、escape、quote、nested delimiterを理解しません。たとえばendが`}}`なら、inner DSLのstring literal内にある`}}`も終了とみなします。複雑な境界規則が必要なら、delimiter検索をlanguage-aware scannerへ置き換えるか、境界を表現できる別APIが要ります。

endが見つからなければ、開始delimiterを読んだ後なので`consumed=true`のParseErrorを作ります。一方source上のcommit flagはfalseであり、「消費した失敗」と「cut済み失敗」は別のまま保たれます。error spanはcontent startから入力末尾まで、metadataにはDSL識別や境界情報が付きます。このfailureを外側の`attempt`で包むかどうかによって、host grammarが別解釈へ戻れるかが変わります。

endが見つかれば、その手前を`content` sliceとして取り出します。inner parse用には`ParseState::new(content, outer config clone)`を新しく作ります。ここが座標系の切替点です。inner parserから見えるbyte offset 0は文書先頭ではなく、開始delimiter直後です。lineも1、columnも1から始まります。outerの現在offset、既存memo、CST builder、observer、budget counterをそのまま共有するstate viewではありません。configはcloneされるが、実行状態は分離されます。

新stateにはDSL ID、親path、context bridgeが設定され、inner parserが実行されます。outer inputは、成功経路ではcontentとend delimiterを越えた位置へ進みます。この順序を読む際は「outerを先に終端まで進めてからinnerを実行する」といった概念化ではなく、実際にどのInputがReply restとなるかを見ます。innerのrestはinner slice内の相対viewで、outerのrestには直接使えません。

### 26.1 require_eofの二重境界

outer RunConfigの`require_eof`はinner stateにもcloneされるが、embedded経路はinner parser成功後のrestが空かを明示的に確認します。inner parserがcontentのprefixだけを受理し、残りがあればembedded全体をfailureにします。ここでいうEOFはhost文書のEOFではなく、end delimiter直前のcontent EOFです。host側はその後に通常のsyntaxを続けられます。

### 26.2 walkthrough 120: 単純な境界
<!-- walkthrough -->

host入力が`{{x+1}};`、start/endが`{{`/`}}`ならcontentは`x+1`です。inner offset0はhost byte2に対応します。inner成功後のouter restは`;`から始まります。inner Reply restをouter restだと扱うと位置も残量も誤ります。

### 26.3 walkthrough 121: string中の終了記号
<!-- walkthrough -->

`{{ print("}}") }}`では最初の`}}`がstring中でも`find`に選ばれます。inner contentが途中で切れ、inner parserは未閉鎖stringを報告し得ます。これはinner grammarのbugではなくboundary scannerの能力限界です。

### 26.4 walkthrough 122: 終了欠落
<!-- walkthrough -->

`{{x+1`ではstart一致後にendが見つかりません。failureはconsumedだがcommittedではありません。spanはcontent startからhost EOFということです。outer choiceが右枝を試せるかは`or`のconsumed規則と周囲の`attempt`に従います。

### 26.5 walkthrough 123: innerの部分成功
<!-- walkthrough -->

content `123 junk`をnumber parserが`123`まで読んで成功します。require_eofが有効ならembeddedは残り` junk`を理由に失敗します。無効ならAST 123で成功し得るが、未消費contentをどう扱うかをcallerの契約として明示する必要があります。

## 27. 相対diagnosticをhost座標へ戻し、graphを失わない

inner parserが返す位置はcontent座標なので、そのままIDEへ出すと文書先頭付近へ誤表示されます。`shift_position(base, relative)`はbyteへbase byteを加え、lineへ`relative.line - 1`を加えます。同一inner一行目ではcolumnもbase columnへ`relative.column - 1`を足します。inner二行目以降のcolumnはrelative columnをそのまま使います。開始delimiter後がhost行の途中にある場合だけbase columnが効き、改行後はinnerの列1がhostでも列1になる、という変換です。

`EmbeddedDslGraph::from_parent_path`は親pathをcloneして現在dsl_idをpushします。rootはpath先頭、depthは長さ−1、edgesは隣接pairのwindowsから作ります。親pathが空なら現在IDがroot、depth0、edgeなしになります。このgraphは一般的な任意有向graphではなく、現在nodeまでの一本のpathをedge列へ展開したものです。同じDSL IDを入れ子にすればpathには同じ文字列が複数回現れ、IDだけでnodeを一意に識別できません。

inner diagnosticは位置をshiftされたうえでDSL metadataとgraph情報を付加されます。変換済みdiagnosticはEmbeddedNodeの一覧に載るだけでなく、cloneがouter stateにもpushされます。そのためcallerがouter ParseResult diagnosticsとnode diagnosticsの両方を無条件に連結すると重複し得ます。どちらを正準の表示源にするか、diagnostic IDまたはspan/codeでdeduplicateするかを決める必要があります。

成功時の`EmbeddedNode`はdsl_id、直近parent ID、graph、host上のspan、mode、boundary、AST、diagnostics、has_lspを持ちます。現在のこの経路では`cst`は常に`None`として構築されます。configでCST出力を有効にしただけでembedded nodeのCSTが埋まると期待してはいけません。inner stateにCST記録があっても、それをfinishしてnodeへ載せる接続が必要です。

### 27.1 walkthrough 124: 行途中から始まるinner error
<!-- walkthrough -->

hostの3行目column11からcontentが始まり、inner 1行目column4でerrorならhost columnは14になります。inner 2行目column4ならhost columnは4であり14ではありません。`shift_position`のline分岐を省くと複数行errorが右へずれます。

### 27.2 walkthrough 125: nested graph
<!-- walkthrough -->

親pathが`[host, sql]`で現在IDがregexなら、pathは`[host, sql, regex]`、root host、depth2、edgeはhost→sqlとsql→regexになります。graphは兄弟sql nodeや過去の別pathを含みません。session全体のgraphが必要ならnodeごとのpathを集約します。

### 27.3 walkthrough 126: diagnosticの二重表示
<!-- walkthrough -->

inner errorがshiftされ、node diagnosticsとouter state diagnosticsへ複製されます。UIが両方を表示すると同じerrorが二回見えます。sourceでは意図的な二つの観測面なので、表示層でどちらを読むかが問題です。

## 28. ContextBridge、mode、LSPはmetadataだけで完結しない

`ContextBridge`は`Inherit(Vec<String>)`または`Custom(Arc<dyn Fn() + Send + Sync>)`です。型はcustom handlerを共有し並行呼出し可能にするが、handlerの成功/失敗を返す`Result`ではなく、引数も戻り値もないです。このmoduleでstateへbridgeを設定することと、実際に必要な時点でhandlerを呼び、panicを隔離し、context valueを転送することは別です。対象source経路に呼出しが見えなければ、「custom bridgeが実行される」とまでは本巻の証拠から主張しません。

`EmbeddedMode::ParallelSafe`、`SequentialOnly`、`Exclusive`も、nodeとdiagnostic metadataへ残ります。しかしenumをmatchしてlockやschedulerを動かすコードがこのembedded parse経路にないなら、排他性を宣言しただけで実行順序は変わりません。policy fieldは重要な入力だが、enforcement ownerを見つけるまでsecurity/concurrency保証に昇格させません。これはplugin capability requirementにも通じる読み方です。

LSP serverがspecにあれば、inner parse成功時にrouteが登録され、`has_lsp`がtrueになります。failure時には成功nodeがないため同じ登録結果を期待できません。LSP routeのlifetime、同一IDの上書き、文書close時の解除はembedded node型からは分からず、LSP registry ownerを追う課題です。ここで保証できるのは、成功経路がroute登録を試み、その有無をboolに写す接続までです。

outer stateのDSL stackを扱う補助経路は、親IDをpushし、処理後にpopする直列手順になっています。RAII guardや`catch_unwind`で必ずpopする形でなければ、callback panic時のstack復元は型で保証されません。Rustの通常`Result` returnならpopまで進めても、panicは別です。FFI callbackやcustom handlerを追加する際には、panic containmentとstack cleanupを同時に設計すべきです。

### 28.1 walkthrough 127: Exclusiveを二つ起動
<!-- walkthrough -->

二つのspecがExclusiveを持つだけでは、このparser関数内にmutex取得はないです。caller schedulerがmodeを読まなければ並列実行され得ます。enum値の存在を排他実装の証拠にしません。

### 28.2 walkthrough 128: custom bridgeのpanic
<!-- walkthrough -->

Custom handlerが将来呼ばれpanicした場合、`Fn()`はerror値を返せません。外側でcatchしなければparse processまでunwindし、手動push/popのstackが残る可能性があります。安全な拡張ではguardとpanic-to-diagnostic変換が必要になります。

### 28.3 walkthrough 129: failureとLSP
<!-- walkthrough -->

inner parserが診断付きで失敗します。位置shiftとouter diagnostic反映は必要だが、成功nodeの`has_lsp`は得られません。エラー編集中にもlanguage serviceを動かしたい設計なら、route登録をparse成功へ結び付ける現在の境界を再検討します。

<a id="parse-operator-builder-expression"></a>

### 現行補足――Cycle 5追補: EmbeddedModeをmetadataから実行制約へ移す {#cycle5-v17-embedded-mode-guard}

`EmbeddedDslSpec.mode`は以前から`ParallelSafe`、`SequentialOnly`、`Exclusive`を区別し、診断metadataにも名前を残していたということです。しかし`embedded_dsl`の中心は最終的に`spec.parser.parse(&mut embedded_state)`を直接呼ぶだけで、modeはschedulerへ影響しなかったということです。宣言と実行が分離した典型例です。

現行はparse直前にglobal coordinatorからRAII guardを得ます。`ParallelSafe`はexclusive ownerがいなければ入れます。`SequentialOnly`は同じ`dsl_id`を所有する別threadがいる間だけ待つため、異なる直列DSL同士まで不必要に一列化しません。`Exclusive`は現在threadが既に持つ再入分を除き、他threadのactive executionが0になるまで待ちます。nested embedded parserが同threadでguardを取り直せることは、親子DSLの実行に必要です。

stateはactive総数、thread別depth、DSL別sequential owner、exclusive owner/depthを持ちます。Dropは対応するdepthを減らし、0でowner entryを除き、condition variableで待機者を起こします。mutex poisonは中身を回収します。testは時間sleepで処理順を推測せず、先行guardを保持したまま別threadのattemptをchannelで確認し、短いtimeout内にacquire通知が来ないこと、release後には来ることを検査します。parallel同士には逆のoracleを置きます。

## 29. OpBuilderは演算子parserではなく宣言の検証器である

演算子優先順位の実装には二つの層があります。`op_builder.rs`の`OpBuilder`は、priority、fixity、token文字列を集め、検証済み`OpTable`とRunConfig用JSONを作る宣言層です。`combinator.rs`の`ExprOpLevel<T>`と`expr_builder`は、実際のoperator parserとAST構築関数を合成する実行層です。この二つを同一視すると、OpTableへ`"+"`を登録しただけでliteral parserやAST加算関数まで作られる、と誤解してしまいます。

`FixitySymbol`はPrefix、Postfix、InfixLeft、InfixRight、InfixNonassoc、Ternaryの六種で、`keyword()`はDSL表記を返します。`OpBuilder`内部は`IndexMap<i64, LevelDefinition>`であり、priorityごとに一つのfixityしか持てません。同priorityへ同fixityを再登録すればtoken列へ追記するが、別fixityなら`LevelConflict`になります。この制約は`ExprOpLevel`が一level内に複数fixity vectorを持つこととの設計差です。宣言DSLではpriorityをfixityごとに分ける必要があるが、実行型は複合levelを表現できます。

通常のprefix/postfix/infixはtoken列が空なら`EmptyTokenList`で拒否されます。ternaryはhead/midのちょうど二文字列を一組とし、個数が違えば`InvalidTernaryTokenCount`になります。同じternary priorityを再登録すると新しいpairが追加されます。文字列自体が空か、互いにprefix関係か、別priorityで重複しているかはここでは検証しません。したがってbuilder成功は「構文的なcollection条件を満たした」ことを示し、grammarの曖昧性がないことまでは示しません。

`build(self)`はbuilderをconsumeします。IndexMap entryを登録順付きの中間値へ変え、priority降順、同priorityなら登録順でsortします。ただし同priority異fixityは事前に拒否されるため、同priorityの複数entryは通常存在しません。出力`OpTable`は高priorityから並びます。`to_run_config_extension`は各levelをJSON objectへし、`operator_table` arrayを返します。fixity文字列はcolonなしの`prefix`等、ternary operatorは二文字列arrayになります。

このJSONは実行parserの完全な直列化ではありません。AST関数closure、space parser、operand labelは含まれません。後段のoverride decoderが主にfixity順とcommit flagを読むだけなら、token文字列やpriorityがすべて実行時再構築へ使われるとは限りません。producerが書くfieldとconsumerが読むfieldを対で確認するのが、configuration source読解の基本です。

### 29.1 walkthrough 130: 同priorityの追記
<!-- walkthrough -->

priority70へInfixLeft `+,-`、続けてInfixLeft `*`を登録します。levelは一つのままoperator順は`+,-,*`になります。priorityだけで数学的慣習を推測せず、入力順がchoice順へどう渡るかを実行層で追います。

### 29.2 walkthrough 131: fixity conflict
<!-- walkthrough -->

priority10へPrefix `-`を入れた後、Postfix `!`を入れます。後者はLevelConflictとなりbuilderは更新されません。同じbinding powerにprefixとpostfixを置きたいなら別priorityへ分けるか、実行層を直接構築します。

### 29.3 walkthrough 132: ternaryの空文字
<!-- walkthrough -->

`["", ":"]`は個数二なのでbuilder validationを通り得ます。空head parserが実行層でどんな空成功を起こすかは別問題です。個数validationをdelimiter妥当性validationへ読み替えません。

## 30. priority tableからExprOpLevelへ至る変換

`expr_builder(atom, levels, config)`が返すParserは、construction時に最終parserを一度だけ固定するのではありません。返されたclosureがparseされるたび、その`ParseState.run_config`からoverrideをdecodeし、spaceとlevel順を選び、内側parserを組み立ててから実行します。RunConfig依存の柔軟性と引き換えに、各runでparser graph構築の費用が生じ、fresh ParserIdやmetadata/memoとの関係も注意点になります。

override decoderは`extensions["parse"]["operator_table"]`をarrayとして読み、各elementの`fixity`文字列だけを順に集めます。colon付きとなし、`infixl`/`infix_left`など複数の綴りを受理し、不明値はskipします。`commit_operators`またはcamelCaseの`commitOperators`をboolとして読みます。priorityやoperators fieldをここで参照しない点が重要です。OpTable JSONを渡しても、runtimeにすでに渡された`ExprOpLevel`のoperator closureを、JSON tokenから新規生成する処理ではありません。

`reorder_levels`は各ExprOpLevelを`split_by_fixity`し、fixityごとの`HashMap<FixitySymbol, VecDeque<_>>`へ入れます。overrideに並んだfixityごとにqueue先頭を一つ取り出し、その後、残った全queueを`HashMap.values_mut()`順にdrainします。overrideが全levelを完全に列挙しない場合、残余fixity群の相対順はHashMap iterationに依存し得ます。priority順を暗黙に復元する処理ではありません。

さらにoverrideに同じfixityが一度しかなければ、そのfixity queueの先頭levelだけが指定位置へ移り、二個目以降は残余drainへ回ります。したがってfixity sequenceは「全levelの安定sort key」ではなく、queueから先頭を一個ずつ摘む命令列として読む方がsourceに忠実です。決定的なoverrideを望むなら、全split levelを必要回数だけ列挙する設計か、priority/元indexを明示してstable sortする実装が必要になります。

spaceは`config.space`が優先され、なければstateに登録されたspace parserを使います。atomは`with_space`され、各levelも`with_space(&space)`で変換されます。空白消費がoperatorの前後どこで起きるかはこのwrapper実装へ依存するので、式parser本体だけを見て「spaceは一度」と仮定しません。最後にbase atomからlevelを列挙順に一つずつ`build_level`で包みます。内側に先に適用されたlevelと外側に後から適用されたlevelのどちらが強く結合するかは、例を実行して確認します。

### 30.1 walkthrough 133: overrideの未知fixity
<!-- walkthrough -->

JSONに`fixity: "infix_middle"`があってもdecodeはerrorを返さずskipします。operator_table自体はSomeとなり、既知fixityが空でもreorderは残余HashMap drainを行います。typoをfail-fastにしたいならschema validationを前段に置きます。

### 30.2 walkthrough 134: commitのcamelCase
<!-- walkthrough -->

snake_caseがなければ`commitOperators`も読みます。両方あれば先の`commit_operators`が優先されます。config structの値よりRunConfig override boolが優先され、falseは明示的にPreserveへ戻します。

### 30.3 walkthrough 135: 一部だけの並替え
<!-- walkthrough -->

prefix、二つのinfix、postfix levelがありoverrideが`[postfix]`だけなら、postfix queue先頭は先頭へ出ります。残るprefix/infixの順は元levels全体の安定順ではなくbucket iterationの影響を受けます。再現性調査では完全overrideかどうかを記録します。

## 31. prefix、postfix、infix、ternaryをclosureの適用順で読む

`apply_prefix_postfix`はprefix parserを`many`で先に集め、core termを一つparseし、postfix parserを`many`で集めます。prefix関数は収集順をreverseしてfoldし、postfix関数は入力順のままfoldします。入力`--x!!`ならprefixが左からp1,p2、postfixがq1,q2として、値は概念的に`q2(q1(p1(p2(x))))`になります。最もtermに近いprefixが先に作用し、最も右のpostfixが最後に作用します。

`build_level`はCommitOperators時、各operator parserを`p.then(cut_here()).map(...)`で包みます。cutはoperatorが成功した直後に置かれるため、その後operandが欠けたfailureをcommittedにする狙いです。operator parser自身が失敗した場合にはcutへ到達しません。commitが「このlevelへ入った瞬間」ではなく「operator認識後」であることが、代替grammarへ戻れる範囲を決めます。

infixはchoiceを作った後、infixlがあれば`chainl1`、なければinfixr、さらに無ければinfixnを選ぶif/else chainです。一つのExprOpLevelに複数種のinfix vectorが同時にあれば、優先順位はinfixl > infixr > infixnとなり、後二者は使われません。通常は`split_by_fixity`やcaller構築規約で分離される想定でも、型は混在を許します。nonassoc helperはtermの後にoperator+termを高々一回optionalにするため、同じlevelの連鎖を受け付けない方向だが、余り入力の扱いとrequire_eofによって最終診断が変わります。

ternaryは`OnceLock<Parser<T>>`をArcで共有し、自己参照parserを構築します。condition termの後、ternary opを選び、head、true branch term、mid、false branch recursive parserを読みます。false側に同じternary parserを使うので右結合になります。operatorがなければ`or(ok(cond))`で単純termへ戻ります。

ただし現行`ternary_choice`の選択parserを詳細に読むと、level内opsをloopしつつ、各`op_parser`は入力を照合せず即座にそのop cloneを空成功で返します。したがって複数ternary descriptorがあっても最初のdescriptorが常に選ばれ、そのdescriptorのhead/mid parserが後段で実際に照合されます。最初のheadが合わないと、選択段階で次descriptorへ進むのではなく、全ternary適用がfallback conditionへ戻る可能性があります。commentの「最初にマッチしたもの」と実コードの「最初を返してからmatchする」には差があります。これは断定的に仕様bugと決める前にtestを追加すべき候補だが、source読解上は隠してはいけません。

### 31.1 walkthrough 136: prefixの順
<!-- walkthrough -->

prefix `-`を符号反転、`~`をbit反転として`-~x`をparseします。収集は[-,~]、reverse foldなのでまず~(x)、次に-(~x)となります。左から単純foldすると逆の木になります。

### 31.2 walkthrough 137: commit後のoperand欠落
<!-- walkthrough -->

`1 +`で`+` parserが成功した直後にcutが成功し、その後rhs termが失敗します。CommitOperatorsならfailureはcommitされ、式全体を別grammarへ戻すことを抑止します。Preserveならoperator parser自身のflagsに従います。

### 31.3 walkthrough 138: nonassocの二回目
<!-- walkthrough -->

`a < b < c`でnonassoc levelは最初の`a < b`までを作り、二個目を同levelでconsumeしません。top-level require_eofなら`< c`の残りがerrorになります。require_eofなしならprefix成功として値が返る可能性があり、「非結合違反」の専用診断になるとは限りません。

### 31.4 walkthrough 139: 二種類のternary
<!-- walkthrough -->

同levelに`? :`と`if else`がこの順である場合、入力`x if y else z`でも選択parserは最初の`? :` descriptorを返します。そのhead `?`が失敗するとcondition単体へfallbackし、二番目が試されない可能性をtestで固定する必要があります。

<a id="parse-plugin-capability-registration"></a>

## 32. parse plugin facadeはloadの所有者ではなく検問所である

`plugin.rs`は88行の薄い公開面であり、plugin artifactの読込、署名、sandbox、bundle整合性を再実装しません。`register_plugin`は新しい`PluginLoader`を作って`register_manifest`へ委譲し、`register_bundle`もloaderのbundle登録へpolicyとともに委譲します。したがってparse facadeを通した登録の挙動を理解するには、ここで入口とerror変換を確認した後、実ownerであるruntime plugin moduleへ移ります。本巻のtargetは接続点であり、plugin subsystem全体の完全解説を重複させません。

`PluginCapabilityRequirement`はcapability ID、`StageRequirement`、required effect文字列列を所有します。`with_capabilities(required, parser)`はglobal `CapabilityRegistry::registry()`を得て、requirementsを入力順に一つずつ`verify_capability_stage`へ渡します。すべて成功すれば元のparser値をそのまま返します。wrapper parserを作ってparse時ごとに再検証する関数ではありません。

この時点差は重要です。capability registryが後から変化しても、すでに`with_capabilities`を通過したparserへ自動revoke checkは入りません。反対にconstruction時に不足していれば、parser本体を一度も実行せずerrorになります。security policyとして十分かはcapability registryのlifetimeとmutation規約次第で、関数名だけからcontinuous enforcementを推測しません。

複数requirementの途中で失敗すればそこでreturnし、後続は検証しません。返るerrorは最初の失敗であり、全不足capabilityのaggregateではありません。入力順を変えれば表面化する最初の診断が変わり得ます。`plugin_failure_diagnostic_code`はPolicyViolation、IntegrityFailure、CompatibilityFailure、RuntimeFailureをそれぞれ安定した四文字列へ写し、`plugin_error_diagnostic_code`はPluginErrorからclassへ分類して同じmapを使います。詳細messageと安定codeを分ける設計です。

integration testがstage mismatchをfail closedとして確認していても、それはregistry verificationの一経路を支持します。実artifact load、悪意あるnative code隔離、署名chain、全effect組合せは別ownerと別test matrixです。薄いfacadeほど「testが通った範囲」と「委譲先を含む大きな主張」の境界を明記します。

### 32.1 walkthrough 140: requirementなし
<!-- walkthrough -->

空sliceとparser Pを渡します。loopは一度も回らずPがそのまま返ります。新ParserId、wrapper、実行時overheadは生じません。

### 32.2 walkthrough 141: 二番目で失敗
<!-- walkthrough -->

最初のcapabilityはstage/effectを満たし、二番目がstage mismatch、三番目も不足とします。返るのは二番目のerrorだけで三番目は未確認です。設定UIで全不足を一度に見せたいなら別のaggregate APIが必要になります。

### 32.3 walkthrough 142: 登録と利用許可
<!-- walkthrough -->

`register_plugin`成功はmanifest登録の成功であり、そのpluginが要求する全capabilityを任意stageで使えることと同義ではありません。利用地点で`with_capabilities`を通し、stage/effectを別に検証します。

<a id="parse-ffi-value-handle-runner"></a>

### 現行補足――RDEPETH追補: plugin ABIとembedded parserの共有境界 {#rdepeth-v17-plugin-embedding}

WASM pluginは`reml.bytes.v1`、entrypoint allowlist、長さ・memory・fuel・trapを検査し、公開MIRからinvokeできます。native test doubleは実loaderから分離され、未選定platformではfail-closeします。埋め込みparserの結果は`reml.embedding-map/1`でhost/localへ双方向投影し、generationとnested segment identityを失いません。

## 33. FFIでは型安全の代わりに所有権表が必要になる

`ffi.rs`はRust parser APIをC ABIへ橋渡しする5,000行超のtargetです。`reml_parse_parser_t`、`reml_parse_rec_cell_t`、`reml_parse_run_config_t`、`reml_parse_error_t`はzero-sized private fieldを持つopaque宣言で、C側は中身をdereferenceせずhandleとして扱います。ところが実pointerの背後はすべて同じallocation方式ではありません。parser/rec cellはArc、ParseErrorやconfig/builderはBoxまたはstatic参照です。型名がopaqueでもrelease規約は統一されていません。

`reml_string_t`はdata pointerとsigned i64 length、`reml_parse_result_t`はvalue pointerとdiagnostics pointerだけを持ちます。resultにrest、consumed、committed、diagnostic countはないです。Rustの豊かなParseResultをC境界で縮約するため、どの情報が落ちるかを公開契約として把握する必要があります。

`ParseValue(*mut c_void)`はReml runtime valueへのraw pointerをcopy可能な小さなwrapperにし、unsafeでSend/Syncを実装します。compilerはpointer先のlifetime、参照count、並行アクセスを検証できません。`Debug`と`PartialEq`はruntime type tagを読み、int/float/bool/char/stringだけでなくarray、record、ADTをraw layoutへcastして再帰的に辿ります。tagと実layoutが食い違うpointer、解放済みpointer、cycleを含むcontainerでは、安全なRust value同様の保証はないです。unsafe implは安全性を生み出すものではなく、hostへobligationを移す宣言です。

parser constructorは`Arc<FfiParser>`を`Arc::into_raw`してhandleにします。`parser_from_ptr`はstrong countを一つincrementし、`Arc::from_raw`で一時handleを復元し、その中のFfiParserをcloneして返します。一時Arcはscope末尾でdropされるため、increment分と相殺され、元handleのstrong countは保持されます。返ったFfiParser cloneは内部Parser closureを共有するが、外側Arc handleそのものをcallerへ返してはいません。

公開retainは`Arc::increment_strong_count`、releaseは`Arc::decrement_strong_count`を直接呼びます。nullはno-opだが、異種handleを渡す、retainされていないpointerを二度releaseする、最後のreleaseと別threadの利用をraceさせる行為は未定義動作になり得ます。C header/API documentationは「constructorで1 owner、copy時retain、各ownerが一度release」を明文化すべきです。

ParseErrorは`Box::into_raw`で返します。`parse_error_ref_from_ptr`はborrowするが、`parse_error_from_ptr`は`Box::from_raw`でconsumeします。公開error releaseもBoxを回収します。どの関数がborrowし、どの関数がconsumeするかを名前だけで判断せず実装を見ます。precedence builderもBoxだがparser handle型へcastされ、build時にconsumeされる特殊handleです。同じC型pointerに見えてparser releaseを呼べばallocation型を取り違える危険があります。

### 33.1 文字列decoderとlegacy fallback

`string_from_ptr`はpointer自体がnullなら空文字を返します。構造体pointerはalignmentされていない可能性を考慮し`read_unaligned`で値copyし、`AbiStrInput`でdata/lengthを検証してlossy UTF-8 decodeします。不正な負length等でdecodeが失敗すると空文字へfallbackします。invalid UTF-8はreplacement characterを含むowned Stringになり得ます。入力エラーと正当な空文字が同じ結果に畳まれるため、厳密ABI validationが必要な入口では別途error channelが要ります。

runtime valueからの`string_from_value`はまずtype tagがSTRINGか確認し、unboxしたsliceを同じくlossy decodeします。非string/nullはNone、decode errorもNoneだが、invalid byteそのものはlossy成功になる場合があります。stringをCへ返すhelperはVecのbuffer pointerを取り出して`mem::forget`します。本module内の対応するbuffer releaseが見えない経路では、外部runtime boxが所有を引き継ぐのか、別allocator APIが解放するのかを確認しなければなりません。少なくともこのhelper単独から対称解放を証明できません。

### 33.2 array、list、recordのdecoder

list decoderはtagがARRAYなら`AbiSliceInput`でitems pointerとsigned lengthを検証し、失敗時は空vectorへfallbackします。それ以外はpointerを`reml_list_node_t`として、null tailまでraw linked listを辿ります。後者にはcycle detectionやnode count上限がなく、壊れたtailは無限loopまたはinvalid dereferenceになり得ます。type tagで「list node」を確かめる分岐でもないので、host ABIの形が前提です。

record fieldはindex文字列を作り`reml_field_access`へ渡す経路と、private layoutへcastしてfield_count/valuesを読む経路があります。コメントprofile等のdecoderはfield indexがschemaのsorted orderであることを前提にする箇所があります。たとえばcomment pairはend、nested、startの順に読みます。source language上の宣言順ではなくABI schema順が正準なら、producerとconsumerの両側を同時に変更しなければなりません。

### 33.3 walkthrough 143: retainしたalias
<!-- walkthrough -->

constructorでhandle Hを得て別ownerへ渡す前にretainします。owner A/Bが一度ずつreleaseすれば最後にdropされます。retainなしで二者がreleaseすれば二回目は解放済みpointerを扱います。

### 33.4 walkthrough 144: 負の文字列長
<!-- walkthrough -->

data null、length -1の構造体をstring_from_ptrへ渡します。Abi decoder失敗は空Stringへ畳まれ、parserは空入力をparseします。ABIエラー診断はresultへ自動で出ないです。このlegacy fallbackを互換契約としてtestが固定しています。

### 33.5 walkthrough 145: cycle list
<!-- walkthrough -->

list nodeのtailが自分自身を指すと、while loopはnullへ到達しません。通常のReml allocatorがcycleを作らないことが前提でも、外部C callerをtrust boundaryに置くなら上限かvisited setが防御候補になります。

### 現行補足――現行版追補: linked list decodeを有限にし、ownershipを省略不能にする {#cycle2-v17-list-ownership}

`decode_linked_list_nodes`はvisited address setとnode limitを持ちます。nodeを読む前に同じaddressが既出なら`Cycle`、値数が上限へ達したら`NodeLimitExceeded`を返します。self-cycle、複数node cycle、上限ちょうど/超過、正常順序を別fixtureで検査します。array representationも負length、null/nonzero、alignmentを共通ABI adapterで検査し、listとarrayのどちらも無制限な`Vec`構築へ進みません。

既定上限65,536は「その件数なら常に安全」という意味ではなく、一foreign valueがruntimeを無限走査・無限allocationへ導くことを防ぐresource policyです。任意addressがreadableかはRustだけで証明できず、Safety節はcaller obligationとして残ります。cycle detectionとpointer validityを混同しないという本巻の警告は、実装後も有効です。

FFI wrapper側ではpointer結果に`FfiOwnershipContract`を要求し、allocator domainとdestructor、nullability、success/error/callback transferを一組でvalidateします。正常返却だけでなく、executor失敗やcallback失敗で一時allocationが誰に残るかをledger化したということです。ABI inventoryとparity checkerは、この局所契約をheader/Rust/native exportのrepository横断検査へ接続します。

したがってhost sequenceの読み方も変わります。bind時にcontractが完全であることを確認し、call時にnullabilityと返却tagを検査し、successなら指定ownerが対応destructorを呼び、errorならtransfer規則に従ってproducer側収支が0であることを見ます。単に`free`らしいsymbolを検索するのではなく、同じallocation domainかを台帳で照合します。

### 現行補足――Cycle 3追補: header parserを「関数名抽出器」から契約生成器へ進める

`parse_aggregates`はtypedef付き・named・anonymous structとenumを先に収集し、その名前集合をfunction parameterの型解決へ渡します。struct fieldはsource宣言順とReml型、enum variantは明示または連番の判別値としてmanifestへ残ります。生成`.reml`にもrepr(C)契約commentと型宣言を置き、その後に`extern "C"`関数を描画します。

一方、union、bitfield、非整数enum式を推測しません。unsupported aggregateまたはunresolved includeが一件でもあれば、functionだけの部分生成物を書かずrun全体を失敗させます。`compile_commands`のdefineは簡易conditional preprocessingへ、include pathはquoted include解決へ使われます。これはclang frontendの代替ではなく、受理できるsubsetと拒否する境界をmanifest/diagnosticで説明できる段階です。

### 現行補足――Cycle 4追補: parse FFI v2 envelopeとbuffer owner {#cycle4-v17-parse-ffi-v2}

legacy `reml_parse_run`はvalueとdiagnosticsの二pointerだけを返します。null parser、invalid UTF-8、grammar failure、streaming backend未接続をcallerが構造的に区別する余地が小さいです。既存symbolを壊さず、Cycle 4では`reml_parse_run_v2`と`reml_parse_run_stream_v2`を追加しました。

v2 envelopeは`abi_version=2`、status、value、diagnostics、diagnostic_countを持ちます。statusはOk、ParseError、InvalidParser、InvalidInput、CapabilityUnavailableを分けます。入力の`reml_string_t`はcall中だけborrowし、null/length/UTF-8をstrictに検査します。invalid bytesを空文字列としてparserへ渡しません。

返却用parse stringは`Box<[u8]>`としてowner registryへ登録し、`reml_parse_string_release`がpointer identityで一度だけ回収します。同じ値を二度releaseするとfalseになり、未知pointerをallocatorへ渡しません。ここでnative `reml_box_string`へ移したbufferはruntime objectの参照count ownerに属するため、parse string releaseと混ぜないです。見た目が同じ`reml_string_t`でも、borrowed input、parse-owned output、native boxed payloadでは解放者が違います。

現行v2のdiagnostic_countはlegacy内部結果を包むため0/1です。複数diagnostic配列を返すには、配列object自体のrelease symbolと各要素のlifetimeを含むversioned list ABIが要ります。この残件を「count fieldがあるから対応済み」とは扱いません。streaming unavailableも同様にcapability statusで明示し、未接続機能を空成功へ見せません。

### 現行補足――RIECH現行版追補

公開AOTでは`bind_library -> bind_fn -> F64 call`がrepository sentinelと`libm/cos`を実行します。Rust注入executorはtest doubleでありproduction証拠ではありません。pointer/length、ownership、callback、unloadはscalar成功から一般化せず、owner・再開条件・最初のfixture付きdeferredです。

## 34. FFI combinator、再帰cell、runnerの情報圧縮

FFI combinator群はraw handleを`parser_from_ptr`でRust Parserへ戻し、`then`、`or`、`many`、`recover`等の本体へ委譲し、新しいFfiParser handleを返します。null入力に対する方針はAPIごとにnull、unit parser、failure parserなどを取り得るため、一括して「null-safe」と呼びません。callbackを受けるmap/and_then/operatorは`reml_call`へraw pointerとargument arrayを渡します。Rust型境界を越えたcallbackがpanicするか、nullを返すか、参照countをどう移すかはadapter規約が担います。

`RecCell`は`Mutex<Option<FfiParser>>`をArcで共有し、先にplaceholder parserを作って後からtargetをsetできます。これはC ABIで再帰grammarを組み立てるためのindirectionです。cell parser実行時にlockしてtargetをcloneし、lockを解放してから実parserを呼ぶので、再帰中ずっとmutexを保持する設計ではありません。unset cellを実行した場合のfailure、二度setの扱い、cell handleのretain/releaseを個別に確認します。mutex poisonはinnerへ復帰する方針の箇所があり、panicの事実を完全なfailure isolationと同一視しません。

precedence FFIはさらに所有権が特殊です。precedence constructorが`Box<PrecedenceBuilder>`をparser opaque pointerへcastして返し、level callback中は一時`Box<LevelBuilder>`をraw pointerで渡します。callback終了後に回収し、levelをbuilderへ積みます。buildは元builder pointerを`Box::from_raw`でconsumeし、expr parser handleへ変えます。一度buildしたpointerを再利用または通常parser releaseへ渡してはいけません。この違いをC型だけで防げないため、typestate的なAPI documentationが必要です。

`reml_parse_run`はparser handleをcloneし、inputをlossy decoderでString化し、config nullならstatic default、非nullならRunConfig pointerとしてborrowします。入力budgetを前検査し、Rust `combinator::run`を呼びます。Rust resultのdiagnosticsが複数でも、C resultのdiagnostics fieldへ入れるのは最初のParseErrorをBox化したpointerだけです。valueはParseValueのraw pointer、失敗はnullということです。成功値がnull/unit表現を使う場合との区別はABI規約に依存します。

`run_with_cst`も同様だが、成功時はAST pointerをcanonicalizeし、CstNodeをruntime側handle storeへ預け、その整数handleをboxして、二field record `[ast, cst]`を作ります。CSTそのもののtree pointerをCへ直接渡すのではありません。record field名schemaやCST handle release APIをconsumerは別途知る必要があります。diagnosticはやはり最初の一件です。

`diagnostics_first_message`はresult diagnosticsをParseError pointerとしてborrowし、messageを`reml_string_t`へします。このreturned bufferの所有規約も文字列helperのallocation方針と合わせて確認します。result struct自体にdiagnostic list countがない以上、この関数名どおり最初だけがABI surfaceです。

streaming entry `run_stream`と`resume`はsymbolが存在するが、feederやcontinuationを使わず、value nullと`runtime.capability.unavailable` messageのParseErrorを返します。これは未実装をsilent successやnull-onlyにせずfail closedで示すguardです。symbol availabilityをfeature availabilityと同一視せず、診断code/messageまたはcapability negotiationを読みます。

### 34.1 walkthrough 146: null parser run
<!-- walkthrough -->

runへnull parserを渡すとvalue/diagnosticsともnullのresultになります。ParseError handleすらないため、callerが「diagnostics nullなら成功」と判定すると誤ります。valueとdiagnosticsの組合せ契約が必要です。

### 34.2 walkthrough 147: 複数回復診断
<!-- walkthrough -->

Collect modeでRust resultに三診断があってもFFI diagnosticsは先頭一件だけです。FFI consumerから三件を列挙するAPIはこのresult layoutにないです。Rust APIの回復能力とC表示能力を分けて評価します。

### 34.3 walkthrough 148: CST handle
<!-- walkthrough -->

CST run成功値はASTそのものではなく二field recordで、第二fieldはCstNode storeの整数handleです。通常runと同じ型だと思ってAST pointerとして直接unboxするとlayoutを誤ります。

### 34.4 walkthrough 149: stream symbolの存在
<!-- walkthrough -->

dynamic linkerが`reml_std_parse_run_stream`を見つけてもstreaming runtimeが使えるとは限りません。呼出結果はvalue null、位置0のstructured ParseErrorとなります。feature probeはsymbol lookupだけでなくcapability resultを確認します。

### 34.5 walkthrough 150: callbackのnull返却
<!-- walkthrough -->

operator callback wrapperは`reml_call`結果がnullならunit ParseValueへfallbackします。host callbackの失敗と意図したunitを区別するerror channelはないです。ASTが突然unitになる症状ではcallback pointer、arity、return ownershipを先に調べます。

## 35. representative testを「仕様の例」ではなく「支持範囲」として読む

sourceを理解した後はtestへ戻り、自分の解釈が実行証拠と一致するかを確かめます。ただしtest名を仕様文の代わりに読むのではなく、入力、構築したparser、config、assertしたfield、assertしなかったfieldを分解します。あるtestが成功値だけをassertしていれば、diagnostic数、CST、profile、owner解放まで同時に保証したことにはなりません。

`parse_combinator.rs`の冒頭には、tag、消費後failure、空成功、非消費failure、committed failure、digitといった小さなtest parserが定義されます。production lexerの複雑さを切り離し、Reply flagsの分岐を狙い撃ちするfixtureです。`or_short_circuits_after_consumed_error`は左枝のconsumed errorで右枝が使われないこと、`attempt_rewinds_consumption_for_alternatives`はattemptでfallbackが可能になること、`cut_blocks_fallback_even_when_empty`は空failureでもcommitが右枝を止めることを支持します。三つを並べると、consumedとcommittedを一つのbooleanとして理解できない理由が実行例になります。

`many_reports_empty_success_body`は空成功bodyを無限反復せずerrorにする停止条件を固定します。`chainl1_is_left_associative`と`chainr1_is_right_associative`は同じdigit/operator列から異なる畳込みをassertします。ここで確認されるのはbinary chain helperであり、prefix/postfix、mixed fixity、ternary、RunConfig reorderを含むexpr_builder全体ではありません。operator subsystemのtest gapを「chain testがあるから十分」と埋めません。

左再帰testはrecursive grammarをRecCell等で構築し、seed-growingがexpressionをparseする代表経路を支持します。direct caseが通ることは重要だが、間接recursion、nullable recursion、複数root、budget境界、memo型衝突を網羅しません。profile testsはpackrat/backtrack metricsが有効時に集まり、defaultではprofileが無効であることを分けています。default設定を明示したnegative testは、機能testと同じくらい契約上価値があります。

recovery群はdefault無効、Collectでsync tokenへ進むこと、committed failureも回復できること、default/insert/context action metadata、FixIt、nested panic block、notes、max recoveries、max resync bytesを個別にassertします。回復は分岐が多いため、一つの巨大scenarioより小さいtestの集合が原因局所化に向きます。一方、nested/overlapping sync、Unicode大規模入力、CSTとの相互作用、回復後のmemo再利用は追加matrix候補です。

### 35.1 embedded testsの読み分け

`parse_embedded.rs`は単純なboundary成功、end欠落、child errorのsource DSL設定、空入力でstart boundary error、親IDの成功/失敗metadata、nested graph path、LSP route graphを分けています。成功testがASTとrestを、failure testがmessage/metadata/spanを、nested testがpath/depth/edgeをassertする構成なら、embeddedの座標変換とgraphの理解を具体化できます。

それでも、delimiter escape、empty delimiter、同一dsl ID再帰、inner partial success、mode scheduler、Custom handler invocation/panic、EmbeddedNode CSTはtest名一覧に現れません。これは直ちに不具合という意味ではなく、現在の動的証拠がその主張を支持しないという意味です。本書の「未保証」は悲観ではなく、次に追加すべきtestを指す索引です。

### 35.2 pluginとCST ABI tests

plugin integrationはregisterとcapability成功、stage mismatchのfail-closed/policy code、bundleが最低限audit eventを出すことを確認します。effect不一致や複数requirement順、registry mutation後のparser、artifact sandboxまでは別です。CST ABI reproは通常runがstring payloadを返すbaselineと、run_with_cstがそれと比較可能なASTを含むことを検証します。CST treeの全token/trivia round-trip、handle解放、複数diagnosticはこのreproの射程外です。

### 35.3 testを追加するときの五点セット

parse testには少なくとも、開始入力、config差分、期待value/rest、期待diagnostic position/code/flags、観測しない事項を書きます。FFI testならさらにallocation ownerとrelease順を加えます。症状を再現するだけのtestと、contractを固定するtestを分け、偶然のdebug文言やHashMap順序をassertしません。nondeterminismを疑う場合は同一processで一回通すだけでなく、複数processまたは明示seedで再現します。

### 35.4 walkthrough 151: test名よりassertを見る
<!-- walkthrough -->

`embedded_dsl_registers_lsp_routes_with_graph_path`が通っても、routeが文書closeで解除されるassertがなければlifetime保証ではありません。test bodyでregistryのどのfieldを読むかまで確認します。

### 35.5 walkthrough 152: negative default
<!-- walkthrough -->

`recover_is_disabled_by_default`は、回復APIが存在してもdefault RunConfigでsilent recoveryしないことを固定します。positive Collect testだけではdefault policyを説明できません。

## 36. 横断case: 設定DSLをparseし、式を組み、CSTと診断をFFIへ返す

ここまでの部品を一つの読解caseへまとめます。host文書に`query {{ price * qty + tax }}`というembedded式があり、operator tableはprefix、乗算、加算、ternaryを定義し、plugin capabilityでdecimal演算を許可し、C ABI callerがCST付き結果を受け取るとします。このcaseの目的は新しい実装を提案することではなく、owner境界を跨ぐとき情報がどう変形するかを追うことです。

最初のhost parserはInputのArc sourceとoffset viewを持ち、`query` keywordを読みます。token parserがCST記録を行えばkeyword tokenと後続spaceがbuilderへ入ります。embedded startへ到達するとouter stateのDSL pathを基にspecが実行され、最初の`}}`までがcontentとなります。inner stateは`price * qty + tax`を新しいoffset0入力として持ち、outer memo/profile/CSTと同じものを自動共有しません。

inner expr_builderはRunConfig overrideをdecodeします。OpTable producerがpriorityとtokenをJSONへ入れていても、consumerがfixity順だけを読むなら、実際のoperator parser closureは事前のExprOpLevelから来ります。乗算levelと加算levelをどの順にwrapするかでASTが決まります。`*`と`+`がCommitOperatorsなら、operator後にrhsが欠けた場合はcommit failureとなり、別のhost interpretationへ簡単には戻りません。

`with_capabilities`はこのparse呼出しの内側で毎回gateするのではなく、parserを構成する地点でdecimal capabilityのstage/effectを検証して元parserを返します。registryがその後変わる運用なら再検証ownerを別に定めます。plugin registration成功とdecimal capability検証成功も別eventです。

inner parseが`price * + tax`で失敗したとします。`*`成功後のrhsでerrorとなり、位置はinner byte位置で作られます。embedded layerがcontent startをbaseにhost座標へshiftし、DSL graph metadataを付け、node/outer diagnosticsへ写します。recoveryがCollectなら同期点までskipしてreplacement ASTを返せるが、FFI runnerは最終diagnosticsの先頭しかC resultへ載せません。

CST付きrunnerが成功値を得ると、AST pointerとCST store integer handleを二field recordへします。しかしembedded nodeの`cst`が現経路でNoneなら、outer CSTにembedded内部tokenがどの粒度で含まれるかは記録接続次第です。「run_with_cstを呼んだ」だけではinner sourceの完全CSTを保証しません。C callerはrecordからASTとhandleを正しいschema順で取り出し、各handle/valueの所有規約に従います。

この横断caseから分かるのは、単一の`parse`という動詞の中に少なくとも六つの座標・所有面があることです。outer Input、inner Input、Reply rest、CST span、shift済みdiagnostic、FFI raw pointerです。bug reportが「位置がずれた」「値がnull」「演算子が弱い」だけでは、どの面の問題か特定できません。各境界で入力値と出力値を表にして追うと、調査対象を一targetへ絞れます。

### 36.1 walkthrough 153: 正常経路のowner handoff
<!-- walkthrough -->

source Arcはouter Inputが共有し、innerはcontentから新stateを作ります。inner ASTはEmbeddedNodeへmoveされ、outer parserの値となります。FFIではParseValue raw pointerがresultへ露出し、CST nodeはstoreへ移って整数handleになります。それぞれのdrop/release ownerは同じではありません。

### 36.2 walkthrough 154: 二番目のerrorが見えない
<!-- walkthrough -->

Collect recoveryで`*`後と`+`後の二errorを得ても、Rust outer resultには二件、FFI resultには先頭一件となります。IDEがRust APIを使う場合とforeign hostがC ABIを使う場合で表示能力が異なります。

### 36.3 walkthrough 155: operator overrideの誤解
<!-- walkthrough -->

JSONのpriorityを入れ替えたがfixity array順が同じなら、decode consumerがpriorityを読まず挙動が変わらない可能性があります。producer JSONだけを見ず`decode_operator_table_override`のread setを確認します。

## 37. 症状からsourceへ戻る診断術

### 37.1 「右の選択肢が試されない」

まず左failureのconsumedとcommittedを観測します。左が一文字でもconsumeしたなら`or`は右を試しません。cutを通過していれば空failureでも止まります。意図的に戻したい区間だけattemptで包み、state副作用が入力と同じ強度で戻るかを確認します。とりあえず全枝へattemptを付けると、誤入力を遠くまで別解釈して診断品質と性能を悪化させます。

recovery wrapperがある場合は、choice fallbackより先にCollect回復がfailureを成功へ変えていないかも見ます。committed failureでもrecoveryが処理するtestがあるので、「cutしたから必ず最終失敗」とは限りません。Reply flags、RunConfig recovery mode、wrapper順序を一緒に記録します。

### 37.2 「columnだけ日本語やemojiでずれる」

byte offset、line、grapheme columnを別々に比較します。InputPositionのcolumnはbyte数でもUnicode scalar countでもなくgrapheme基準で更新される経路があります。embeddedならinner一行目だけbase columnを加えるshift分岐もあります。LSP側がUTF-16 code unitを要求するなら、runtime grapheme columnからさらにprotocol座標へ変換するownerが必要です。

source sliceをbyte offsetでadvanceする箇所ではUTF-8境界を守っているかを確認します。delimiter.len()はUTF-8文字列prefixに一致した直後なら境界だが、外部i64 byte countを受けるtake APIは別です。panicとParseErrorを混同せず、release buildとinvalid FFI inputも再現条件へ入れます。

### 37.3 「回復後に幽霊token/diagnosticが残る」

ParseStateの何をsnapshotしたかを調べます。attemptの入力巻戻し、left recursionの広いsnapshot、recovery skipのstate更新は同一ではありません。CST builder、meta、observed token、diagnostics、DSL stack、memo、observer counterの各fieldがrollback対象か一覧にします。最終採用されなかった枝のsemantic stateが残るならsnapshot不足、profileだけが残るなら累積設計かもしれません。

最小testは、左枝が一つtoken/diagnosticを記録して失敗し、右枝が成功する形にします。最終CST childrenとdiagnosticsを直接assertします。成功ASTだけではghost side effectを検出できません。

### 37.4 「parserが急に極端に遅くなる」

profileを有効にし、invocation、backtrack、memo hit/miss、左再帰growthを分けます。memo無効で指数的choiceになったのか、memo有効でもParserIdがrunごとに再生成されhitしないのか、CST snapshot cloneが重いのか、recoveryが一文字ずつ長距離scanするのかで対策が違います。`max_ast_nodes`到達なら実装上parser invocationを数えている可能性を考え、実AST sizeだけを測りません。

expr_builderは各parse時にinner parserを再構築します。RunConfig overrideを使う柔軟性が必要ないhot pathなら、構築回数をprofileする価値があります。embeddedはcontentを切り出して新stateを作るため、outer packrat memoがinner parseを直接高速化するとは限りません。

### 37.5 「演算子の結合順が実行ごとに変わる」

overrideが一部fixityだけを指定していないかを確認します。reorder後の残余bucketはHashMap iteration順です。全fixity/levelを明示した入力でも同fixityが複数queueにある場合は指定回数を確認します。debug logは補助にし、実際のASTを複数processで比較するtestを作ります。

同一levelへinfixl/infixr/infixnが混在していればif/elseで一種だけ選ばれます。OpBuilder経由ならsame priority conflictで混在しにくいが、ExprOpLevel直接構築やsplit前には可能です。priorityの数値とwrap順も合わせて調べます。

### 37.6 「二番目のternaryだけ認識されない」

ternary descriptor選択parserがtokenをmatchする前に最初のopを空成功で返すことを確認します。単一ternary testが通っても複数descriptor selectionを支持しません。二種類のheadを逆順にしたtestを追加し、期待する「最初にmatchしたもの」ならchoiceをhead parse込みで構築する修正候補を検討します。

### 37.7 「embedded blockが文字列の途中で切れる」

inner lexerより先に`remaining.find(end)`を見ます。quote/escape/nesting-awareでないため、end textの最初の出現が境界です。boundaryを一時的に衝突しにくい文字列へ変えて症状が消えるなら有力です。恒久対応はinner grammar情報を境界scannerへどう渡すかというAPI設計になります。

### 37.8 「Exclusiveなのに同時実行された」

EmbeddedModeを読むscheduler/enforcerをsource全体で探します。nodeへ値が保存されるだけなら宣言metadataです。call siteがmodeを無視して並列spawnしていないか、同一dsl ID単位か全DSL単位かを確認します。enumのdocumentationだけをlock存在の証拠にしません。

### 37.9 「FFIではdiagnosticが一件しか出ない」

Rust recoveryの問題ではなく`reml_parse_run`の`.diagnostics.first()`によるprojectionである可能性が高いです。C ABIにlist handleを追加する、別列挙APIを設ける、現互換surfaceでは先頭のみと明記する、のどれを選ぶかはABI versioning課題です。既存fieldの意味を黙ってlist pointerへ変えるとold callerを壊します。

### 37.10 「FFI呼出し後にcrashまたはleakする」

pointer種別ごとにconstructor、retain、borrow、consume、releaseを時系列へ書きます。parser ArcとParseError Box、precedence builder Box、CST store handle、Reml value refcountを別色で扱います。SCC2-ED2のnative object refcountは32bit atomicで、retainはrelaxed、最後のrelease判定はacquire-release fetch-subの直前値で行います。これでcounter更新競合は閉じるが、誤ったowner対応、循環参照、foreign allocator、invalid pointerは別問題として残ります。null fallbackがerrorを隠していないか、string bufferの解放ownerがあるか、linked listがcycle/invalid tailでないかも調べます。Miriがforeign runtimeを直接扱えなくても、pure Rust owner helperのunit testとASan対応host harnessを分けて作れます。

### 37.11 walkthrough 156: symptom mapを一段ずつ狭める
<!-- walkthrough -->

「parseが失敗する」から始めず、value nullか、diagnostics nullか、Rust APIでも再現するか、embedded外でも再現するか、overrideなしでも再現するかを順に切ります。境界を一つ外すたびtarget候補が減ります。

### 37.12 walkthrough 157: debug outputを外して再現
<!-- walkthrough -->

REML_PARSE_DEBUGを有効にするとtimingや出力量が変わります。最終reproはdebugなしでもvalue/diagnostic assertionで失敗する形にし、traceは原因説明の補助artifactとして保存します。

## 38. 現行sourceから導ける設計代替案

この節の目的は現行実装を否定することではありません。小さなruntime parserは、理解しやすさ、互換性、実装速度のために意図的なtrade-offを持ちます。代替案を考えることで、現在の各行が何を簡単にし、何をcallerへ委ねているかが明瞭になります。変更案には必ず、守る公開契約、増えるstate、失敗時の復元、性能、test migrationを添えます。

### 38.1 Inputを検証済みoffset型にする

現行InputはArc sourceとusize offsetを持ち、remaining sliceはoffsetがUTF-8境界であることを前提にします。代替案はconstructor/advanceをprivate化し、`ByteBoundary`のような検証済みnewtypeを通さなければoffsetを作れないようにすることです。外部byte countを受けるAPIは`Result<Input, BoundaryError>`を返し、panicをParseErrorへ投影できます。

利点はunsafeでないcallerにも境界不変条件が型で見えること、fuzzでinvalid offsetを扱いやすいことです。欠点は高頻度advanceの分岐、既存APIのsignature変更、ASCII fast path設計です。prefix一致後の既知lenのように安全性を局所証明できる内部経路にはunchecked helperを限定し、public ABIでは必ずvalidateする折衷もあります。

### 38.2 Replyに失敗restを持たせるか

現行Errはrestを持たず、callerがParseState inputとflagsから復元を制御します。代替としてErrにもfailure positionのInputを持たせれば、どこまで読んだかをvalueとして追いやすくなります。一方、backtrack先とfarthest error位置は別なので、単一restでは意味が曖昧になります。`failure_at`と`resume_from`を分けるか、現在のParseError.position + state snapshotを維持する方が明確かもしれません。

変更時にはor、attempt、cut、recovery、memo seedの全match armを見直す必要があります。Reply enumのfield追加はRust source互換だけでなく、Debug/test fixtureにも波及します。表現を豊かにするだけでrollback correctnessが自動的に改善するわけではありません。

### 38.3 transactional ParseState

attemptが入力だけを戻し、左再帰が広いsnapshotを使う非対称を整理する代替は、state mutationをtransaction logへ記録し、combinatorごとにcommit/rollbackする設計です。CST token push、diagnostic追加、DSL stack、meta child追加をundo可能なoperationにします。大きなVec/HashMapをcloneするsnapshotより差分が小さくなる可能性があります。

しかしmemo/observer/budgetのようにrollbackすべきでない累積stateもあります。全fieldをtransaction化するとprofileが最終pathだけになり、resource limitをbacktrackで回避できる穴が生じります。semantic state、control state、accounting stateの三分類を型または別structで表し、transaction対象を明示する必要があります。

### 38.4 typed memo arena

現行memoはParserId/offset等をkeyに型消去valueを保存し、取得時downcastします。代替はparser constructionごとにtyped slotを割り当てるarena、または`Parser<T>`が型固有memo table handleを持つ設計です。型衝突をcompile-timeまたはslot boundaryで減らせるが、heterogeneous parser graphを一stateで扱うためのerasureはどこかに残ります。

ParserId wrap、parallel fresh ID、runごとのexpr parser再構築も同時に考えます。IDを単なるu32からprocess-wide 64-bitへ広げるだけの小変更と、stable grammar node IDをconstruction graphから付ける大変更は分けて評価します。memo hit率の測定なしに複雑なarenaへ移るべきではありません。

### 38.5 recoveryをscanner protocolにする

現在のrecoveryはsync parserを一文字ずつ試し、必ず進むこととbyte上限で停止します。代替はlexerがtoken boundary列を提供し、recoveryがtoken単位でskipするprotocolです。comment/string中のsync文字を誤認しにくく、large inputで速くなります。一方、lexer自体が壊れている場合やscannerless grammarでは使えません。

両者を統合するなら、`RecoveryCursor`が次candidate位置を返し、char scanner、token scanner、delimiter-aware scannerを実装できる形が考えられます。candidateが同じoffsetを返したときの停止、budget accounting、CST skipped trivia/error node記録をprotocolに含めます。単にsync parserを高速化するだけではghost state問題を解きません。

### 38.6 lossless CSTの二つの方向

第一案は入力sourceをrootが丸ごとArc共有し、token/trivia nodeはspanだけを持つslice-based CSTです。原文round-tripは未cover gapもsource sliceから復元でき、text copyを減らせます。しかしsource lifetimeがCST lifetimeになり、編集差分や複数documentを跨ぐnode移動が難しくなります。

第二案は現在のowned textを維持し、record APIをすべてのconsume primitiveへ集約します。入力offsetが進むたびcoverage intervalを記録し、finish時にgapがあればerror nodeまたはraw triviaとして補います。完全性を動的に検証できるが、lookahead/backtrackのtransactionと重複付着規則が複雑になります。どちらでも「lossless」のproperty testを契約に入れ、成功例の目視だけで済ませません。

trailing triviaを前後nodeへcloneする現方式は便利だが、直列化の正準面が曖昧です。edge objectとしてtoken間triviaを一か所に持ち、前後nodeがindexで参照する案なら重複出力を防げます。ただしpublic CstNode shapeを変えるmigrationが必要になります。

### 38.7 deterministic metadataとoperator reorder

ParseMetaRegistryのvaluesを決定順にしたいだけなら、APIでsorted iteratorを追加するのが小さい変更です。HashMapをIndexMapへ置換すると登録順を保存できるが、最初のregisterが正準という規約とconstruction nondeterminismをそのまま可視化する可能性があります。documentation生成ではname/IDで明示sortする方が目的に合うこともあります。

operator reorderは残余bucketをHashMap values順にせず、元level indexとsplit suborderを各partへ持たせ、overrideで選ばれなかったものを元順でstable appendできます。さらにoverrideをfixity列ではなくlevel ID/priority列にすれば同fixity複数levelを一意に指定できます。既存JSON互換のため、旧fieldをdecodeした後にwarningを出し、新schemaを優先する段階移行が必要です。

### 38.8 ternary selectionを実matchへ結び付ける

複数ternaryを正しく選ぶ最小修正は、descriptorを空成功で返すparserをchoiceするのではなく、各descriptorのhead parserを実行してdescriptorとhead消費済み状態を返すことです。ただし`apply_ternary`もheadをparseしているため、二重consumeを避けて構造を変える必要があります。たとえばoperator parserのvalueを`(build, mid)`にし、headはchoice段階で消費します。

choice順、共通prefix、attempt、commit operatorの意味をtestで固定します。`?`と`??`がある場合、短い方を先に置くとlong tokenを分断し得ます。longest matchをbuilderがsortするか、宣言順を尊重しcaller責任にするかを仕様化します。単一ternaryの既存挙動と右結合を回帰testに残します。

### 38.9 embedded boundaryを戦略objectにする

start/end文字列だけでなく、`BoundaryScanner` traitがcontent endとescape情報を返す案があります。SimpleFirstMatchは現互換、Quoted、Nested、Custom lexer aware等を実装できます。scannerはrelative byte位置を返すためUTF-8境界validationが必要で、budgetとcancellationも受け取るべきです。

inner parser自身にend detectionを任せ、残りがend parserで始まることを確認する方式もあります。これはinner grammarがstring/commentを理解した自然な位置で止まれる一方、inner parserがend delimiterを通常tokenとしてconsumeしない設計が要ります。outer/inner双方のerror precedenceを定めないと、end欠落時のmessageが不安定になります。

### 38.10 EmbeddedModeのenforcement owner

modeを実効化するなら、parser関数内でglobal mutexを取るより、document/session schedulerがDSL taskを投入する前に読む方が責務分離しやすいです。ParallelSafeは自由、SequentialOnlyはdsl_idごとのqueue、Exclusiveはsession-wide permit、といったkeyを明示します。parseが同期関数のままなら、modeは将来の非同期分析taskにだけ適用される可能性もあります。その場合documentationを「parse実行の排他」と誤読されない名称にします。

Custom ContextBridgeは`Fn() -> Result<ContextDelta, BridgeError>`のようにし、panicをboundaryでcatchしてdiagnostic化する案があります。context valueに機密情報が含まれるならcapability checkと監査eventも必要です。handlerがSend+Syncだから安全、という現状以上のpolicyを型へ持ち込むことになります。

### 38.11 FFIをtyped handle headerへ寄せる

Arc parser、Box error、Box builderをすべて異なるopaque C型にしても、C callerはcastできます。防御を増やす案は、各allocationにmagic、kind、ABI version、atomic refcountまたはdestructor functionを持つ共通headerを置き、entryでkindを検証することです。誤handleをParseErrorへ変換しやすい反面、allocation overheadとABI複雑性が増えます。

Rust側で`#[repr(C)]`のversioned resultを設け、status enum、value、diagnostic list handle、rest positionを持たせる案もあります。既存`reml_parse_result_t`を変更せず`_v2` symbolとして追加し、old first-diagnostic surfaceを保ちます。stringもborrowed inputとowned outputを別typeにし、owned bufferには明示releaseを提供します。allocatorを跨いでCのfreeを呼ばせないことが重要です。

### 38.12 streamingを半実装にしない

stream symbolがfail-closedでunavailableを返す現状は、null continuationを返して後でcrashするより明確です。実装するならfeeder ownership、chunk境界のUTF-8、partial token、memoのchunk lifetime、CST spanのabsolute offset、continuation cancel/release、resource budget継続を一つのprotocolとして設計します。通常run parserを単にchunkごとに再実行するだけでは、左再帰やlookbehind、diagnostic位置が一致しません。

### 38.13 walkthrough 158: 小変更と大変更を分ける
<!-- walkthrough -->

HashMap残余順の不安定さには、元indexでsortする小修正と、override schemaをlevel ID化する大変更があります。まず再現testを置き、小修正で契約を安定させ、schema移行は別RFCにします。

### 38.14 walkthrough 159: 互換facadeを残す
<!-- walkthrough -->

FFI v2がdiagnostic listを返しても、既存runは先頭一件のまま保てます。内部Rust ParseResultを共通にし、projectionだけversion別にすることでsemantic parserを二重実装しません。

## 39. source変更演習: 読んだ契約を壊さずに手を入れる

以下の演習は答えのpatchを暗記するためではありません。変更前にowner mapを作り、red test、最小実装、focused test、広い回帰、文書更新の順を経験するためのものです。各演習で「実装できた」だけでなく「何をまだ証明していないか」を記録します。

### 39.1 演習A: 複数ternaryを選択できるようにする

最初に二種類のternary descriptorを同levelへ置き、二番目のheadを使う入力が現在どうなるかをtestで再現します。単一descriptor、右結合、head後のbranch欠落、共通prefixもfixtureに含めます。修正はhead matchとdescriptor選択を同じparser branchへまとめ、`apply_ternary`との二重head parseを除きます。

CommitOperatorsがternary head/midにも適用されていない現状を同時に変えるかは別判断にします。scopeを広げるとfailure flagsが変わります。まずselection bugだけ直すなら既存commit意味を保持し、将来課題を明記します。test名には期待ASTだけでなく二番目descriptorを選んだ事実が分かる名前を付けます。

### 39.2 演習B: operator reorderを決定化する

複数fixityと同fixity複数levelを作り、overrideが一部だけのcaseをsubprocessで繰り返すtestを用意します。現象が一processで安定しても、期待する元順を明示assertします。`reorder_levels`へ元indexを保持し、override選択後の残余を元index順にappendします。

HashMapをIndexMapへ替えるだけでは、split_by_fixityの返却順とbucket insertion順に新しい暗黙契約を作ります。期待順をpriorityなのか入力level順なのか仕様とOpBuilder producerを確認します。RunConfigに未知fixityがある場合のskip挙動は既存互換として残すか、warning/errorへ変えるかを別testにします。

### 39.3 演習C: CST round-trip propertyを作る

まず記録APIを使う最小token/space/comment parserで、CSTからspan順にtextを一度だけ連結するhelperをtest側に作ります。trailing triviaの前後重複をどう正規化するかを決め、先頭trivia、末尾trivia、trivia-only、Unicode、backtrack、recoveryをtable testにします。原文一致が崩れるcaseを「builder bug」「caller未記録」「意図的skip」に分類します。

production codeをいきなり全面変更せず、coverage gapを検出するinstrumentationから始めます。root sourceを保持しない現型では、未記録byteを復元できないため、span intervalのunionが入力範囲をcoverするかを検査するだけでも価値があります。保証できるparser subsetをdocumentationに明記します。

### 39.4 演習D: embedded quoted delimiter

simple boundaryの互換testを残し、inner string中のend markerをskipするscanner testを追加します。escapeされたquote、multibyte delimiter、newline、end欠落、budgetを含めます。EmbeddedBoundary structへmodeを足すならClone/Debug/public constructionへの影響を確認します。

位置shiftはscanner変更とは独立であるべきです。content_startとend offsetが変わっても、inner diagnosticのbase変換testが通ることを確認します。LSP route span/graph、parent failure metadataも回帰させます。delimiter scannerがpanicした場合のcleanup方針も決めます。

### 39.5 演習E: plugin capabilityを実行時再検証するwrapper

既存`with_capabilities`のconstruction-time意味を壊さず、`with_dynamic_capabilities`のような別APIを設計します。返すParser wrapperがparse直前にregistryを検証し、失敗をParseErrorへどう写すかを定めます。PluginError class code、stage/effect details、consumed/committed flagsを選ぶ必要があります。

registry lockをparse hot pathで毎回取る性能、TOCTOU、parserが並行実行される場合のrevoke意味を検討します。static requirementなら既存APIが適切で、dynamic revokeが必要な場面だけ新APIを使います。機能追加を全callerへ強制しません。

### 39.6 演習F: FFI diagnostic list v2

新しいopaque diagnostic list handleとlength/get/release API、またはversioned resultを設計します。ParseError cloneをVecへ所有させ、item borrow中にlistをreleaseしてはいけない規約を明記します。message stringのowned/borrowed境界も同時に決めます。

Rust側で二診断を生成するrecovery parserを走らせ、v1は先頭一件、v2は二件、各position/code/metadataが一致することをtestします。null parser、input budget failure、成功警告、empty diagnosticsも含めます。C harnessまたはABI reproでlayoutとreleaseを確認し、Rust unit testだけでforeign calling conventionを完了扱いにしません。

### 39.7 演習G: linked list decoderへ上限を入れる

cycle listを直接dereferenceするtestはprocessをhang/crashさせ得るので、decoderを`max_nodes`付きの内部safe-ish iteratorへ切り出し、controlled fixtureでlimit errorを返す設計にします。現APIがVecを返してinvalid時空Vecへfallbackするなら、error channel追加の互換影響を考えます。少なくともbudget上限到達を空入力と区別できるinstrumentationが望ましいです。

array decoderのAbiSliceInputと同じsigned length validationをlinked listにも適用できるわけではありません。listにはlength fieldがないため、RunConfig limitまたはABI固定上限が必要です。visited pointer setはcycleを正確に検出するがmemoryを使い、Floyd法はcycleだけでinvalid pointerを防げないです。

### 39.8 演習H: parser handle misuseを検出するdebug build

opaque handle allocationをregistryへ登録し、kind、generation、live/deadをdebug時だけ追跡します。retain/release/build/consumeでregistryを更新し、二重releaseやprecedence builderをparserとして使うcaseをdiagnosticへします。production ABIのpointer layoutを変えずに検出支援を足す案です。

registry自身のmutex、process終了時leak report、pointer再利用によるgeneration誤認を設計します。foreign callerのinvalid arbitrary pointerをregistry lookupするだけならdereferenceせず拒否できます。debug支援をmemory safety保証と呼ばず、release buildではhost obligationが残ると記します。

### 39.9 演習I: budget名称と測定対象を揃える

`max_ast_nodes`がparser invocationを数える現状を、実装をAST node countへ変えるか、設定名を`max_parser_invocations`へ移行するか比較します。AST型Tはgenericでnode数をruntimeが自動に知れないため、前者にはexplicit accounting hookが要ります。後者は設定schema/diagnosticの互換移行が要ります。

短期にはdiagnosticとdocumentationで実測対象を明示し、新名aliasを追加してold nameをdeprecatedにする案が現実的です。left recursion growth、memo hit、lookaheadがどのようにcountされるかをtestで固定します。名称だけ変えてbudget bypassが起きないことを確認します。

### 39.10 演習J: ContextBridgeをpanic-safeにする

DSL stack push/popをRAII guardへし、normal success、ParseError failure、custom handler panicの三経路でstackが元へ戻るtestを作ります。panicをcatchするならpayloadを安定ParseErrorへ変換し、process abort panic strategyではcatchできない点を記します。handlerが呼ばれる正確な時点と一回性もcontractにします。

Inherit keysの実value転送とCustom handlerの関係、nested DSLで親/子handlerを呼ぶ順、Exclusive mode lock中にhandlerを呼んでdeadlockしないかも検討します。cleanupだけの小修正とcontext protocol実装の大変更を分けます。

### 39.11 演習共通の完了条件

red testが変更前に意図した理由で失敗し、変更後に通ることということです。既存focused testsとruntime lib testsが通ることということです。公開型/API/diagnostic code/FFI symbolを変えたなら仕様とmigration noteが更新されることということです。owner表と未保証一覧が更新されることということです。performance-sensitive変更なら代表benchmarkまたはprofile比較があることということです。これらを満たして初めて「sourceを読んで直した」と言えます。

### 39.12 walkthrough 160: testなしの一行修正を避ける
<!-- walkthrough -->

HashMapをIndexMapへ一行置換して挙動が安定したように見えても、期待順が何かを固定していません。先にfailureを観測するtestを置き、変更が偶然ではなく契約を満たすことを示します。

### 39.13 walkthrough 161: ABI変更はversionを跨ぐ
<!-- walkthrough -->

diagnostics fieldを単一ParseErrorからVec pointerへ黙って変えず、新symbol/resultを追加します。old harnessとnew harnessを同じbuildで通し、互換facadeのprojectionを確認します。

## 40. 八anchorを再接続し、次のsourceへ進む

この分冊の読解は、runtime parserを単なるcombinator一覧としてではなく、状態、位置、補助構文情報、拡張境界、ABI所有権の連鎖として捉えることを目標にしたということです。最後に八anchorを、読者がsourceへ戻るための問いとして再接続します。

`parse-input-reply-parser-state`では、InputがArc sourceのoffset viewであること、位置がbyte/line/grapheme columnを分けること、Replyのconsumed/committedが独立すること、ParseStateがsemantic/control/accounting stateを同居させることを読んです。parserの「関数型らしい外見」の下で、可変stateと所有権が実行意味を決めます。

`parse-combinator-backtracking-recovery`では、thenのstate同期、orの右枝条件、cutのcommit、attemptの巻戻し強度、反復の空成功停止、Collect recoveryのskip/limit/FixItを追ったということです。combinator名から一般論を当てはめず、Reply flagsとsnapshot fieldをmatch armごとに読む方法が中心です。

`parse-packrat-left-recursion-resource`では、ParserIdとoffsetを含むmemo key、型消去値のdowncast、seed-growingのfailure seed、最良進行snapshot、Auto/On/Offとpackrat条件、累積budget/profileを結び付けたということです。最終ASTだけでは、固定点へ至る試行と費用は見えません。

`parse-cst-meta-observation`では、token単位node、pending triviaの前後付着、root span、記録された情報に限定されるlossless性、grammar metadataとobserved tokenの分離、HashMap順、doc normalizationを確認しました。AST外情報も一種類ではなく、原文、定義graph、実行traceで寿命と目的が異なります。

`parse-embedded-dsl-graph-context`では、最初のend文字列を探すboundary、inner offset0の新座標系、diagnostic shift、path型graph、node/outerへの診断複製、CST None、mode/context/LSPのenforcement境界を読んです。metadata fieldの存在とscheduler/securityの実装を区別する態度は、拡張機構全般に通用します。

`parse-operator-builder-expression`では、宣言OpBuilderのvalidationと実行ExprOpLevelを分け、JSON consumerがfixity/commitだけを読むこと、HashMap残余順、prefix reverse/postfix forward、infix選択、ternary自己参照と複数descriptor候補を追ったということです。priorityという数値より、parserを内側から包む順とclosure適用順が最終ASTを説明します。

`parse-plugin-capability-registration`では、thin facadeがPluginLoaderへ委譲し、global registryをconstruction時に順次検証して元parserを返すこと、最初のfailureと安定diagnostic codeを確認しました。registration、capability verification、実行時revoke、artifact isolationは別々の所有責務です。

`parse-ffi-value-handle-runner`では、opaque pointerの背後にArc/Box/static/store handleが混在すること、ParseValueのunsafe Send/Sync obligation、lossy string、list/record decoder、retain/release、RecCell、precedence builder consume、first-diagnostic projection、CST record、stream unavailableを辿ったということです。FFIではRustの型検査が消えるのではなく、owner tableとversioned contractへ置き換わります。

### 40.1 読者がsourceを開く順序

新しいparse bugに遭遇したら、最初に公開runnerとRunConfigを確認し、次に最小combinatorとReply flags、ParseState mutation、対象補助module、最後にFFI projectionを追います。embeddedならouter/inner座標表、operatorならlevel変換表、pluginなら委譲先、FFIならallocation/release表を作ります。5,000行のffi.rsを先頭から漫然と読むより、症状からexport symbol→converter→Rust combinatorへ逆向きに辿る方が速いです。

変更を加えるときはstatic source、focused unit/integration test、広いruntime test、仕様文書、ABI harnessを証拠層として分けます。一層が通っただけで他層の保証を代用しません。未確認事項を残すことは不完全な説明ではなく、根拠の境界を正しく示す完全解説の一部です。

### 40.2 次巻への橋

runtime parseはDSL、LSP、test infrastructureから利用される基盤です。次巻でそれらのownerを読む際、ここで得た問いを持ち越します。どのparser ID/metadataがtoolingへ露出するかということです。embedded LSP routeは誰がlifetimeを管理するかということです。diagnosticのruntime位置をprotocol位置へ誰が変換するかということです。test harnessはRust APIとC ABIのどちらを通るかということです。stub capabilityを利用可能と誤認していないかということです。

本巻だけで全consumerの答えを先取りしません。代わりに、runtimeが渡す値と渡さない値、保証する順序と保証しない順序、所有するallocationとcallerへ移すobligationを明確にしたということです。これが次のtargetをsource code levelで読むための座標軸になります。

### 40.3 walkthrough 162: 最終確認
<!-- walkthrough -->

任意のparse結果について、入力座標、Reply flags、state rollback、CST/meta、diagnostic projection、最終ownerの六点を説明できるか確認します。一つでも「たぶん」であれば、対応anchorのsymbolへ戻ります。

### 40.4 walkthrough 163: 完全解説の意味
<!-- walkthrough -->

全5,000行を逐語訳することではなく、readerが未掲載symbolへ到達しても、型、owner、分岐、state mutation、失敗出口、test支持範囲を自力で追えることを完成条件とします。その読解法を八target全体へ適用できれば、この分冊はsourceへの索引ではなくsourceを読むための技術書になっています。

### 40.5 本巻で使った用語をsourceの動作へ戻す

最後に、用語を一行定義で済ませず、現行sourceで観測できる操作へ戻しておきます。用語集は本文の代用品ではなく、本文のcall chainへ再入する入口です。

**入力view**とは、source文字列全体をcopyした別文字列ではなく、同じ`Arc<str>`と現在byte offsetの組です。`advance`は新しいviewを返し、`remaining`はoffset以降を示します。embedded inner inputはこの意味での単なるouter viewではなく、content sliceから作った新しいParseStateの入力です。この違いがmemo、budget、座標の分離を生みます。

**消費**とは、成功したかどうかではなく、枝が入力を進めた事実をReply flagへ残すことです。**commit**とは、alternativeへ戻ることを禁止するcontrol decisionであり、入力進行量とは独立します。`cut_here`は幅ゼロでもcommitを作れ、`attempt`はfailure時にconsumed/committedを解除して開始入力へ戻します。recoveryはcommitted failureさえreplacement成功へ変え得るため、commitはprocess終了命令ではありません。

**snapshot**とは、ParseState全体の無差別cloneではありません。どのfieldを復元し、どのcounterを累積するかを選んだalgorithmic boundaryです。左再帰growthでCST/diagnosticをbest試行へ戻しながらobserver/budgetを戻さないのは、semantic outputと実行費用を分けるためです。別combinatorの巻戻し強度をsnapshotという語だけで同一視しません。

**Packrat**とは「一度parseしたら常に再実行しない」という漠然としたcacheではありません。ParserId、offset、space/layout等を含むMemoKeyと、型消去Replyを結び付けます。configuration、key構成、memo clear、value downcastが一致したときに初めてhitが意味を持ちます。左再帰では途中のfailure seedも同じmemo機構へ置かれ、通常の完成cache以上の役割を担います。

**seed-growing**とは、再帰を単に許可してcall stackを深くすることではありません。最初にfailure seedを置き、再入時には現在seedを返し、bodyが以前より遠くへ進む間だけbestを更新する固定点計算です。進まないnullable結果を停止し、採用されない試行のsemantic stateを捨てます。direct testの成功から任意の間接左再帰まで自動的に保証されるわけではありません。

**trivia**とはparserが無視した文字の総称ではなく、kind、owned text、spanを持ってCST builderへ明示的にpushされた値です。記録されなかった空白はtrivia nodeになりません。trailing指定された一値が前node trailingと次node leadingへcloneされるため、保存と直列化の正準所有は別問題になります。

**lossless**とは、本巻では少なくとも二段階に分けます。builderへ渡されたtoken/triviaのowned textを保持する局所的性質と、元入力の全byteを順序・重複なしに再構成できるend-to-end性質です。現型とrunnerの存在は前者を支えるが、後者には全consume経路の記録とround-trip propertyが要ります。

**parser metadata**はparser定義のID、name、kind、doc、child関係であり、**observed token**は一回の実行で認識されたkind/spanです。前者のHashMap values順は非決定、最初のregisterがname/kindの正準、後者はbacktrackやlookaheadを含む実行観測になり得ます。documentation graphとprofile traceを同じ順序の一覧として扱いません。

**embedded graph**はsession全体の任意graph storeではなく、親pathへ現在dsl_idを足して得た一本のpath、depth、隣接edgeです。同じIDがpath内に反復しても型は拒否しません。diagnosticへ付いたgraphはerrorがどの埋め込み文脈から来たかを示すが、全兄弟nodeを列挙しません。

**位置shift**とはbyteへbaseを加えるだけではありません。一行目のcolumnにはhost base columnを加え、二行目以降はinner columnをそのまま使います。runtime columnがgrapheme基準なら、LSP UTF-16座標への変換はさらに別境界です。positionという同じ語の値でもprotocolと単位を併記します。

**fixity**は演算子がoperandのどこに現れ、どう結合するかの分類です。OpBuilderのfixity文字列は宣言validationに使われ、ExprOpLevelのparser/functionが実ASTを作ります。RunConfig overrideがfixityを読むことは、JSON tokenからoperator parserを生成することではありません。producer fieldの存在とconsumer read setを分けます。

**capability gate**はpluginが登録済みかだけを見る名前ではありません。ID、stage requirement、effect集合をglobal registryで順にverifyし、成功時に元parserを返すconstruction-time検問です。実行中の継続監視、revoke、artifact sandboxをこの一関数へ含めません。

**opaque handle**はpointer先が安全になったことを意味せず、C headerからlayoutを隠した値です。parser Arc、error Box、builder Box、CST integer storeは異なるowner規約を持ちます。opaqueであるほど、constructor・retain・borrow・consume・releaseの表がpublic型情報の代わりになります。

**fail closed**は機能がないとき何も返さないことではなく、利用可能に見せず明示failureへ落とす方針です。streaming symbolは存在してもvalue nullとcapability unavailable ParseErrorを返します。plugin stage mismatchも成功parserを返しません。ただしnull parser runのvalue/diagnostics両nullのように、明示errorが弱い別経路まで一括してfail closedとは呼べません。

この用語対応を使えば、readerは新しいsymbolに出会ったときも、まず「これは入力viewを変えるのか、Reply flagを変えるのか、stateを記録するのか、projectionで情報を落とすのか、ownerを移すのか」と問えます。名前を知っている状態から、source上の効果を説明できる状態へ移ることが、本巻の専門用語説明の到達点です。

### 40.6 実践lab 1: UTF-8入力viewと座標更新を分離する

最初のlabでは`"a😀é\n終"`を一つの入力として使います。ここでemojiはUTF-8で複数byteかつUTF-16で二code unit、`é`はbase letterとcombining markからなる一grapheme、改行後の漢字も複数byteです。目的は最終位置を暗記することではなく、byte offset、line、grapheme columnがそれぞれ何を数え、どのconsumerへ渡るかを段階ごとに確認することにあります。

`Input::new`直後はsourceを`Arc<str>`で所有し、offsetは0、line/columnは1始まりです。cloneしたInputは文字列をdeep copyせず同じArcを共有します。testでは直接pointer identityへ依存するより、片方をadvanceしても他方のoffsetとremainingが変わらないこと、双方のsource lifetimeが一方のlocal drop後も保たれることを見ます。viewの値semanticとstorage sharingを分けます。

ASCII `a`だけをadvanceするとbyteとcolumnはいずれも一増えます。emoji全体を一回でadvanceするとbyteはUTF-8 lengthだけ進み、columnはgrapheme一つ分進みます。次の`é`をbaseとcombining markへ分けて複数回advanceした場合と、一つのsliceでadvanceした場合のcolumnが同じかは、grapheme segmentationがslice境界のcontextを保つかに依存します。sourceがincremental advanceを許すなら、この差をdirect testへ置きます。一般的なUnicode説明で「結合文字は一列」と言うだけでは実装のincremental behaviorを保証できません。

改行を含むsliceではlineを増やしcolumnを1へresetします。CRLF、単独CR、LFを別caseにし、どのbyteをnewlineと認識するかを見ます。parser sourceとeditor documentがnewline normalizationを別々に行うと、同じbyte offsetでもlineがずれます。Inputの座標はruntime parser内部のtruthであり、LSP Positionへ直接castできるprotocol値ではありません。

非UTF-8境界advanceは最も重要なnegative caseです。emojiの二byte目をendにする長さを渡すと、`str::get`やexpectの位置でpanicし得ます。private offset fieldだからsafeだと判断せず、public advanceが任意usizeを受けるかを見ます。test process全体を落とさないようouter `catch_unwind`で境界panicを捕捉し、元Input viewが変更されていないことも確認します。改善案でResult化するならInvalidBoundary errorにrequested byteとnearest valid boundaryを含めるかを決めます。

Span labでは開始Inputを保存し、進んだrestとの`span_to`を作ります。Spanがsourceへの参照を持たず二positionだけを所有するため、後でtext断片を復元するにはoriginal source ownerが必要です。zero-width parserはstart=endのSpanを返し、これはpositionなしではありません。diagnostic、CST、ObservedTokenが同じSpan型を使っても、source storageを共有するとは限りません。

最後にembedded inputと比較します。outer sourceのcontent rangeをsliceして`Input::new`し直すなら、inner offset0はouter byte0の別viewではありません。inner memo key、input budget、spanは新座標系で、outerへ返すときにbase shiftします。単純にArc sourceとoffsetを共有するcaseと、sliceから新しいArc/str ownerを作るcaseを同じ「view」と呼ばず、constructor callまで追います。

このlabのregression testはASCII、emoji、combining sequence、newline、invalid boundary、zero span、inner rebasingを別assertへします。最終line/column一組だけをsnapshotすると、どの更新規則が壊れたか分かりません。各advance後のbyte/line/column/remainingを記録し、parser columnとLSP UTF-16を別oracleにします。

### 40.7 実践lab 2: consumedとcommittedの四状態を一つのgrammarで作る

Replyの四状態をenum一覧として覚える代わりに、同じ右枝へ到達する四つの左parserを作ります。rightは`tag("ab")`成功をexternal counterへ記録するparserとします。left Aは入力を読まずfail、left Bは`tag("a")`成功後に`tag("x")`でfail、left Cは空位置でcutしてfail、left Dは一文字消費後cutしてfailします。各leftを`or(right)`へ接続し、入力`"ab"`へ適用します。

Aはunconsumed/uncommittedなのでrightが実行され成功します。Bはconsumed/uncommittedであり、stateが開始位置へ戻って見えてもReply consumedが右枝を抑止します。Cはunconsumed/committedなのでoffset0でもrightへ進みません。Dは両方trueで当然右を抑止します。counterを使えば最終Resultだけでなくrightが呼ばれたかを確認できます。

次にBを`attempt`で包みます。failure時に開始snapshotへ戻し、consumed/committedをalternative可能な状態へ変えるならrightが実行されます。ただしsnapshotがParseStateの全fieldを巻き戻すかは別です。diagnostics、CST pending trivia、observer event、budget counter、backtrack countをbefore/afterで比較します。offsetだけ戻ることをtransactional rollbackと呼びません。

`cut`の位置も変えます。`tag("a").then(cut_here()).then(tag("x"))`なら一文字進んだ後commitします。`cut_here().then(tag("a")).then(tag("x"))`なら開始からalternativeを禁止します。最終failure positionが同じでも、どのprefixをgrammar authorが確定したかが違います。error messageやexpected tokensをmergeするpolicyにも影響します。

`opt`は非消費・非commit failureだけをNone成功へ変えるのか、consumed failureも飲み込むのかをfixtureで確認します。`lookahead`は成功値を返してoffsetを戻すが、observer/CST/budgetまで戻すかを検査します。negative lookaheadはinner成功をouter failureへ反転するため、expected labelとpositionがどこから来るかを見ます。zero-width操作は「副作用なし」と同義でないです。

then chainでは左成功後のright error flagsがどう合成されるかを見ます。左が一文字消費しrightがempty failureなら、right単体はunconsumedでも全体はconsumedになります。commitも左/右のどちらかから伝播します。combinatorのreturn armでbooleanをORするのか、明示的に上書きするのかをsourceで確認します。consumerが最終offsetだけを見るとこのhistoryを失います。

diagnostic labでは四failureへ同じmessageを付け、code、position、expected、contextを比較します。attempt後にrightのdiagnosticだけが残るか、左failureとmergeされるか、cutがfarthest error selectionへどう影響するかを見ます。Reply flagsはcontrol flowだけでなく、読者へどのfailureを見せるかの入口でもあります。

変更testを設計するときはtruth tableを一つの大きなsnapshotへせず、right called、final success/error、final rest、consumed、committed、diagnostic position、累積counterを列にします。新combinatorを追加したら四stateすべてへ適用し、一般的parser libraryの挙動を推測で当てはめません。

### 40.8 実践lab 3: 空成功、recovery、budgetを一つの停止性問題として読む

反復とrecoveryとresource budgetは別featureに見えるが、共通質問は「このloopは一回ごとに何を進め、進まないときどう止まるか」です。fixture grammarはcomma区切りidentifier列を読み、誤tokenをskipして次commaへ同期し、最大件数と回復回数を制限するものにします。入力は`"a,?,b,,c"`から始めます。

正常な`sep_by(identifier, comma)`ではaを読みcommaを消費し、次itemへ進みます。separatorを読んだ後itemが失敗したとき、trailing separatorを許すvariantか、全体failureか、separator前へ戻すかをsource armで確認します。二連commaではempty itemを値として許すparserか否かでstateが変わります。separator parser自体が空成功するfixtureも作り、bodyとseparatorの双方へprogress guardがあるかを見ます。

`many(ok(value))`はbodyが成功してもrestが同じです。値をVecへpushし続ければmemoryを使い切るため、sourceがempty successをstructured errorへするか、停止成功にするかをtestします。error code、consumed flag、既に集めたpartial valuesを返すかも契約です。単にtimeoutしなかったというtestでは停止理由が分かりません。

recovery Collectを有効にして`?`を誤tokenとします。failure positionからsync parserを一文字ずつ試し、commaを見つけたらskip spanとFixItをdiagnosticへ加え、replacement valueで続行します。最初のsync試行がempty successする場合、recovery loopにもprogress guardが必要です。sync tokenをconsumeするか、次のmain parserへ残すかでbの読まれ方が変わります。

回復offでは最初の`?`で終了し、Collectではb/cまで進みます。Panic modeがあるならcommitやpanic blockがどこまで回復を禁止するかを比較します。回復値がASTへ入ってもCSTへ誤tokenを保持するか、diagnostic spanだけ残すかを見ます。成功valueの存在をerror-free parseと同一視しません。

budgetはinput bytes、parser invocation、backtrack、memo entry、AST node、recovery/resync等を別counterとして持ちます。fixtureで各limitを0、1、境界ちょうど、境界+1へします。`max_ast_nodes`という設定名が実際にはparser invocationを数えるなら、testは名称でなくincrement call siteをoracleにします。recovery中のsync試行がどのcounterを消費するか、attemptでsemantic stateを戻してもcounterが累積するかを確認します。

limit error時のstateも重要です。aまでのpartial Vec、CST token、diagnostics、profile sampleがResultへ残るか、全てerrorへ畳まれるかを調べます。budget error codeへlimit、observed、phaseが入るとdiagnosisしやすいです。単一`resource_exhausted`だけでは入力が長いのかgrammarがbacktrackしたのかを区別できません。

property testでは「continueしたiterationは必ずoffset、remaining budget、有限なwork queueのいずれかを単調に減らす」というvariant functionを置きます。sourceでその証明が難しければmax iteration budgetを最後の防壁にします。empty success、nullable left recursion、sync empty success、callback reentryを同じ停止性inventoryへ並べます。

このlabはhappy pathの値列だけでなく、各iterationのstart/end offset、body/separator結果、recovery count、budget snapshot、diagnostic countをeventとして記録します。最終errorから逆算するより、最初に進捗が止まったiterationを特定できます。

### 40.9 実践lab 4: Packratと左再帰を固定点計算として観測する

Packrat labでは同じParserを同じoffsetで二度呼ぶgrammarを作り、parser bodyのexternal counterを数えます。memo offなら二回、onなら二回目がhitしてcounterが増えないことを期待します。ただしMemoKeyにspace/layout/configが含まれるなら、同offsetでもstate差で別entryになります。key fieldを一つずつ変えてhit/miss matrixを作ります。

memoized Replyがvalueだけでなくrest、span、flags、semantic state snapshotをどこまで復元するかを確認します。first runでdiagnosticやObservedTokenを記録し、hit時に同じeventを再emitするか、stateをsnapshotから戻すかを見ます。cache hitで値だけ返しside effectを再生しないなら、profileとCSTがcold runと異なる可能性があります。memoizationの正しさはAST equalityだけで測れません。

型消去storeはParserId/offsetから`Any`相当valueへ入れ、取得時にTへdowncastします。ParserId一意性が崩れたり、同IDを異なるTへ使えばhitがmissまたはpanic/errorになります。ID発行counterのprocess lifetime、clone parserがIDを共有するか、新wrapper combinatorが新IDを持つかを確認します。pointer identityとstable parser identityを混同しません。

左再帰fixtureは`expr := expr "+" number | number`、入力`"1+2+3"`とします。通常の再帰callならexprがoffset0で自分を呼び続けます。seed-growingでは最初にoffset0のfailure seedをmemoへ置き、再入時はそのseedを返します。base numberが1まで進んだらbestをoffset1へ更新し、再試行で`1+2`、さらに`1+2+3`へ伸ばします。次の試行がoffsetを伸ばさなければ固定点としてbestを採用します。

観測logにはiteration、seed end offset、candidate end offset、best更新、snapshot採用を入れます。最終ASTだけでは一回で右再帰的に読んだのかseedが成長したのか分かりません。associativityもAST treeでassertします。左再帰をsupportしたことと左結合を保証したことは別です。

nullable left recursionはcandidateが成功してもoffsetを進めません。valueだけ変化するgrammarでbest判定がoffset比較だけなら停止はするが、期待するsemantic fixed pointを得ない可能性があります。offset同値時に何をtie-breakするか、diagnostic/CSTが新candidateへ置換されるかを見ます。indirect cycle A→B→Aもdirect fixtureの成功から一般化しません。

state snapshotはgrowth iteration間の核心です。失敗した試行がpushしたdiagnostic、CST node、meta、DSL stackを次試行へ残すとghost情報になります。一方、budget/observerを巻き戻すと実workを過少計上します。snapshot fieldをsemantic output、control state、accounting stateへ分類し、restore対象をtestします。best snapshot adoption後のstateがbest Reply restと一致することをassertします。

Auto/On/Off strategyは名前で決めず条件を読みます。packrat offでもleft recursion Onが独自memoを使うか、Autoがparser metadata/guardからdetectするか、Offがstructured errorかstack overflow riskかをfixtureで確認します。config matrixの一cell成功を全modeへ拡張しません。

resource testではmax memo entries、growth iteration、depth、backtrackを低くします。limit failure時にin-progress seedをstoreから除くか、次runへpoisoned entryが残るかを見ます。ParseStateがrunごとに新規ならleak scopeは一runだが、shared state APIならcleanupがさらに重要です。

改善patchを作る際は、direct left recursion、indirect、nullable、failure after partial growth、memo hit with CST、budget abortの六fixtureを分けます。parser body counter、best offset、final tree、diagnostics、CST interval、budgetをassertし、単なる「1+2+3がparseできた」でfixed-point implementation全体を承認しません。

### 40.10 実践lab 5: CSTを原文復元器だと思う前に記録経路を監査する

CSTの品質を確かめるlabでは、最初から大きなRemlファイルを投入しません。識別子、空白、行コメント、演算子、改行、二つ目の識別子だけからなる短い入力を用意し、grammarの各primitiveがCST builderへ何を記録するかを一つずつ追います。入力例を`alpha /* note */ +\n beta`とし、byte range、token kind、token text、leading/trailing triviaを表へ転記します。ASTが二項演算として正しくても、この表に原文の全byteが一度ずつ現れるとは限りません。

最初に`CstBuilder`の所有値を読みます。pending triviaはまだ右側tokenが決まっていない空白やcommentを一時保持します。次のtokenが追加されるとleading triviaへ移され、直前tokenのtrailingへもcloneされる設計なら、同じtriviaが隣接する二nodeから参照されます。これはeditorが「tokenの後ろ」と「次tokenの前」の両方から辿れる利便性を与えるが、nodeを順に連結するだけの復元器には重複を生みます。

そこで復元algorithmを二種類作ります。一つ目は各tokenのleading、text、trailingを素朴に連結します。二つ目はspan intervalをsource順に並べ、同じrangeを一度だけ採用します。両者を原文と比較すると、CSTの保存表現とlossless projectionを分ける必要が分かります。source自身をrootが所有していないなら、記録されなかったrangeはどちらのalgorithmでも復元不能です。

trivia-only入力も重要です。tokenが一つも追加されなかった場合、pending triviaをrootへ移すのか、empty rootだけを返すのか、builder finishの分岐を読みます。先頭BOM、末尾改行、空ファイル、commentだけのfileを別fixtureにします。通常のtoken fixtureが通っても、finish時の残余処理は別のcontrol pathです。

次にbacktrackingを加えます。左枝はidentifierとspaceを記録した後で失敗し、右枝が同じ位置から成功するgrammarにします。`attempt`がinputだけを戻してbuilder stateを戻さないなら、失敗枝のghost tokenや二重triviaが残ります。snapshot前後でnode数、pending trivia、root span、observed tokenを記録し、どのcombinatorがCST transactionを提供するかを確認します。関数名がbacktrackingを示しても、補助出力まで自動的にtransactionalとは限りません。

recovery fixtureでは未知token`?`をskipし、後続identifierへ同期します。誤tokenをCST tokenとして保持するのか、trivia扱いするのか、diagnostic spanだけに残すのかを区別します。formatterには原文保持が必要でも、semantic ASTにはreplacement nodeだけ欲しい場合があります。単一の「CSTあり」というbooleanでは、この差を説明できません。

metadataとの境界も測ります。`ParserMeta`はgrammar定義時のID、label、doc、子関係を表し、`ObservedToken`は実行中に遭遇したtokenを表します。CST nodeはsource occurrenceです。同じ`+`でも、metadataには一つのparser definition、observationには複数回のevent、CSTには入力上の複数nodeが現れ得ます。三者の件数を一致させるassertは誤りです。

registryがHashMapを使う場合、iteration順をsnapshot fileへ直接焼き付けません。安定表示が必要ならParserId、source span、登録indexなど契約として選んだkeyでconsumer側をsortします。doc normalizationも末尾空白除去や改行統一をするため、source commentのbyte-perfect copyとは目的が違います。UI表示用documentと原文復元用triviaを同じfieldへ押し込めません。

このlabの合格条件は「CSTが原文と一致した」だけではありません。全source rangeのcoverage、重複range、gap、backtrack後のghost、recoveryで意図的に失ったrange、metadata/observation/CSTの寿命を説明できることが必要です。losslessという語を使うなら、どのparser APIで記録された入力subsetについて、どのprojection algorithmで成立するのかまで限定します。

### 40.11 実践lab 6: 埋め込みDSLを二つの座標系と三つの所有者で追う

埋め込みDSLのlabには、outer sourceの前にemojiと改行を置き、その後へDSL blockを配置します。inner contentにも改行と構文errorを入れます。これによりouter byte、outer line/grapheme column、inner byte、inner line/grapheme columnが同時に異なります。ASCII一行だけでは、単純なoffset加算の誤りを発見できません。

最初にboundary scannerの責務を限定します。現行のsimple boundaryがend delimiterの最初の文字列一致を採用するなら、inner string literalやcomment中の同じ文字列も終端になります。これは必ずしもscanner bugではなく、boundary契約の能力限界です。quoted/escaped/nested構造を理解する責務をouter scannerへ足すのか、inner parserが終端直前で止まるprotocolへ変えるのかで設計は大きく異なります。

fixtureを四つに分けます。単純終了、string内の擬似終了、nested block、終了欠落です。各caseでcontent range、end range、outer rest、innerへ渡したsliceを記録します。終了欠落時にouter failureを返すのか、EOFまでinnerへ渡してinner diagnosticを優先するのかもcontractです。二つのerrorを同時に作れるなら、どちらをprimaryにし、もう一方をrelatedへするかを決めます。

inner parserはcontent sliceから新しいInputを作るため、inner offset 0はouter file offset 0ではありません。inner diagnosticのstart/endへcontent start byteを足すだけでbyteは変換できても、line/columnは同じ方法では直りません。inner line 1ならouter content開始lineとcolumnを基準にし、inner line 2以降ならcolumn基準は改行後にresetされます。emojiやcombining sequenceがprefixにあればbyteとdisplay columnの差も残ります。

`shift_position`を読むときは、position structの各fieldを個別に追います。byte offset、line、grapheme columnの変換式をfixture表へ書き、end positionにも同じ規則が使われるかを見ます。zero-width diagnostic、複数行span、inner EOF errorを含めます。LSPへ渡す段階ではUTF-16 code unitへさらに変換されるため、runtime grapheme columnをそのままprotocol characterと呼びません。

三つの所有者とはouter parser、embedded node/graph、tooling consumerです。outer parserはboundaryを消費し、inner resultをouter Replyへ統合します。embedded nodeはAST、optional CST、diagnostics、DSL pathを保持します。tooling consumerはgraphとLSP routeをdocument lifetimeへ結び付けます。runtimeがroute metadataを作っただけで、incremental document更新後のspan再配置やserver側cache invalidationまで保証したことにはなりません。

nested DSLではpathが親IDから子IDへ伸び、同じdsl_idが再帰的に現れる可能性があります。graph node identityをdsl_idだけにすると衝突するため、pathまたはoccurrence IDが必要になります。parent failureへchild diagnosticを複製する場合、graph node側とouter result側の二経路で同じerrorを表示しないdedup keyも要ります。message textだけでdedupすると同文の別位置errorを失います。

ContextBridgeとEmbeddedModeはfieldが存在することと実効性を分けて読みます。Inherit指定があっても、実valueをinner ParseStateへcopyするcall siteがなければmetadataに留まります。SequentialOnlyやExclusiveがあっても、同期parse関数内でlockやscheduler dispatchがなければ並行制御ではありません。安全性を評価するときはenum declarationではなくconsumerを探します。

custom context handlerがpanicするfixtureでは、DSL stack push後にpanicしたときpopされるかを見ます。RAII guardがなければ次のparseへ古いpathが漏れます。panicをcatchしてParseErrorへ変える場合も、abort panic strategy、payloadの情報漏洩、lock poisoningを考慮します。Send+Syncというtrait boundはcleanupやcapability policyを保証しません。

合格条件は、inner error一件をouter editor位置まで手計算でき、途中の全変換ownerを指せることです。さらにsimple boundaryで意図的に扱えない入力、graphのidentity、mode/contextの未enforce部分を未保証として列挙します。成功ASTだけを確認して「埋め込み言語対応」と評価しません。

### 40.12 実践lab 7: 演算子builderを宣言順からAST適用順まで展開する

演算子labでは、prefix二種、postfix二種、左結合infix、右結合infix、nonassoc、ternaryを含む小さなtableを作ります。priorityの数値だけを見て完成ASTを予想せず、`OpBuilder`がvalidation後にどの`ExprOpLevel`列へ変換され、`expr_builder`がその列をどの順にwrapするかを紙へ展開します。

まず同priorityへ異なるfixityを登録し、builderがmergeを拒否するerrorを確認します。同priority・同fixityなら複数operatorを一levelへまとめられます。ternaryではhead/midのpair数や空候補がvalidation対象になります。宣言builderで拒否される入力は実行parserへ届かないため、runtime parse errorとbuilder configuration errorを同じdiagnostic経路にしません。

prefixはtokenを読む順とclosureを適用する順が逆になり得ます。入力`!!x`で外側/内側のASTをassertします。postfixは`x??`で読んだ順に適用する可能性があります。sourceのiterator direction、collect後のreverse、foldの向きを追います。名前がprefix/postfixであることから適用順を推測しません。

infixにはoperand parserとoperator parserの失敗が交互に現れます。左結合なら`a-b-c`を`(a-b)-c`、右結合なら`a^(b^c)`へするが、どの再帰callがsame levelとnext tighter levelを受け取るかで決まります。operatorを消費した後にright operandが失敗したとき、CommitOperators設定がfailureをcommitするかも確認します。

nonassocでは`a<b<c`を二項一回まで成功させてrestを残すのか、二番目operator位置で専用errorにするのかが重要です。`require_eof`を外したrunnerなら前者が見かけ上成功し得ます。level parser単体とpublic runnerの両方をtestし、nonassoc契約をEOF checkへ偶然依存させません。

ternaryはhead、middle expression、mid delimiter、right expressionを読みます。複数descriptorが同levelにあるとき、最初のhead parserだけで候補を決め打ちしていないかを見ます。共通prefixを持つ二descriptor、二番目だけがmatchする入力、mid欠落、nested ternaryを別fixtureにします。headをcandidate選択時とapply時に二度consumeしないこともoffset traceで確かめます。

RunConfig override consumerがfixityとcommitしか読まないなら、JSONにpriority名やassociativityらしいfieldが存在しても実行順は変わりません。producer schemaの全fieldがconsumerで使われると思わず、deserialize後のfield accessを検索します。未知fixityをskipする挙動も、設定typoをsilent no-opにするriskがあります。

override後の残余levelをHashMap iterationから取り出すと、元宣言順が失われます。単一processで毎回同じ順でも、hash seedや構築順が変われば結果は不安定になり得ます。元index付きvectorへ保持し、選択済みを除いた後に元indexでsortする案なら期待順を明示できます。IndexMapへ型を替えるだけでは、どの挿入順を契約とするかは自動で決まりません。

AST testに加え、operator parserの呼出順、各closure適用順、failure flags、rest、diagnostic codeをevent logへします。表の宣言、validation済みlevel、override後level、wrap順、実行時event、最終ASTという六段を比較すれば、configurationの問題とparser combinatorの問題を切り分けられます。

### 40.13 実践lab 8: plugin能力検証の時点をregistrationと実行に分ける

plugin facadeのlabでは、登録済み能力集合を持つglobal registryと、一つの能力を要求するparserを用意します。能力ありで`with_capabilities`を呼び、その後registryから能力をrevokeしてparserを実行します。実行が成功するなら、このAPIはconstruction-time verificationであり、毎runのauthorization wrapperではありません。

逆に能力なしでconstructionすると、最初の不足能力でPluginErrorまたは安定code付きParseErrorへなります。要求列が複数なら順番を変え、どのfailureを代表として返すかを見ます。all missingを集めるAPIでないなら、先頭一件という契約を本文へ明記します。HashSet iterationに依存していれば代表errorが不安定になるため、入力要求順を保持する方が診断しやすいです。

返されたparserのID、metadata、closure identityを比較し、元parserをそのまま返すのかwrapperを作るのかを確認します。元parserならruntime overheadはないが、revokeは反映されません。wrapperなら毎回lock/lookupの費用、TOCTOU、並行revokeの意味を設計する必要があります。static manifest requirementとdynamic session permissionを別APIへ分ける理由がここにあります。

`register_plugin`や`register_bundle`がPluginLoaderへ委譲するthin facadeなら、parse moduleのtestで証明できるのはargument forwardingとerror mappingまでです。artifact signature、sandbox、dependency resolution、native loadはloader側の責務であり、この分冊の三testから保証を拡張しません。facadeが小さいほど、その外側owner mapが重要になります。

global registry testは並列実行の影響を受けます。fixture前後で状態を保存・復元し、test threadの共有を避けます。lock poisoning、同名plugin再登録、partial bundle failureを別caseにします。途中まで登録して後半で失敗した場合にtransactional rollbackするか、部分登録を残すかはregistration contractです。

diagnostic mappingではplugin error kind、stage、effect、capability名、source positionの有無を確認します。configuration時errorには入力位置がないことが自然であり、offset 0を実source errorのように表示すると誤解を生みます。toolingはoriginをmanifest/plugin/runtime inputへ分けて表示できる方がよいです。

dynamic APIを追加する演習では、parse開始直前のsnapshotだけを認可とするのか、長時間parserの途中でもrevokeを効かせるのかを先に決めます。後者は各effect pointでcheckが必要で、parse wrapper一枚では足りないです。capability verificationをsandbox enforcementと呼びません。能力名を確認することと、host resourceへの不正accessを物理的に遮断することは別です。

このlabの合格条件は、registration、construction-time verification、runtime authorization、artifact isolationの四層へ各symbolを配置できることです。enumやAPI名だけでsecurity propertyを推測せず、checkが行われるcall siteと、その後に権限状態が変化できる時間窓を示します。

### 40.14 実践lab 9: FFIをallocation ledgerと失敗注入で読む

FFI labではexported symbol一覧から始めず、parserを一つ作成してrunし、結果とerrorを解放する最小host sequenceを選びます。各callの前後でallocation ledgerへpointer、Rust側実体、owner count、borrow期間、release symbol、consume有無を書きます。opaque pointerが同じ見た目でも、Arc parser、Box error、Box builder、static config、external ParseValue storeは同じ規則では扱えません。

parser handleは`Arc<FfiParser>`をraw pointerへしたものなら、retainはstrong countを増やし、releaseは一countを落とします。converterが一時的にstrong countを増やしてcloneし、raw ownershipを戻す手順もあります。成功pathだけでなくnull、二重release、release後reuse、別kind pointerの誤渡しをledgerへ書きます。後四つはRust unit test内で直接実行するとUBになり得るため、型付きhost wrapper、subprocess、sanitizer等の安全な検査境界を選びます。

Box builderはbuild時に`Box::from_raw`でconsumeされる可能性があります。build後のpointerをreleaseしたり再利用すれば二重所有になります。API名だけではborrowかconsumeか分からないため、constructorと全terminal symbolを対で読みます。level builderのpointerがcallback中だけ有効なら、callback外へ保存するhost codeも違反です。

ParseValueはtagとpayload layoutが一致するというhost obligationを持ちます。Rust側でunsafe Send/Syncが実装されていても、foreign objectがthread-safeになったわけではありません。string lengthが負、pointer null、invalid UTF-8、record key重複、linked list cycleというfailureを注入し、空値へのfallbackと明示errorを区別します。lossy conversionがinvalid inputをempty stringへ畳むなら、正当なempty stringと観測上区別できません。

linked list decoderは終端nullまでpointerを辿ります。cycleがあれば停止せず、arbitrary pointerならdereference前検証も困難です。最大node budget、visited set、host-provided lengthのいずれを契約へ加えるか比較します。Floyd法はcycle検出のmemoryを抑えるがinvalid pointer safetyは与えません。ABI boundaryの安全性をalgorithm一つで解決したと考えません。

recursive parser cellはplaceholder handleを先に作り、後からtarget parserを設定します。unset cell実行、二回設定、cell自身への設定、相互再帰、target release後実行をfixtureにします。Arcがtarget lifetimeを保持するのかborrow pointerだけかで必要なhost順序が変わります。左再帰supportの有無はRecCellの存在だけでは決まらず、runtimeのseed-growing経路も通る必要があります。

runner resultがdiagnosticを一件だけprojectionするなら、Rust ParseState内に複数diagnosticがあってもC hostには先頭しか見えません。recoveryで二件作り、Rust APIとC ABIの件数、code、positionを比較します。v2でlist handleを加えるならold result layoutを黙って変更せず、新symbolまたはversion fieldを使います。list itemのborrow期間とlist releaseもowner表へ足します。

returned string bufferはRust allocatorで確保されたものをCへ渡すなら、対称release symbolが必要です。length/capacityを失ってpointerだけを返す設計では安全にVecへ戻せません。Cの`free`を使わせるのもallocator mismatchになります。全exportで「誰が、どのallocatorで、いつ解放するか」を検索し、releaseが見つからない経路はleak riskとして残します。

stream symbolがunavailable errorを返す現状は、半端なcontinuationを返すよりfail-closedです。実装評価にはchunk境界UTF-8、partial token、memo lifetime、absolute span、continuation cancel/release、budget継続が必要です。通常runnerをchunkごとに呼ぶだけでは同じparse semanticsになりません。

最終的に、最小host sequenceのledgerで全countが0または意図したshared ownerへ戻り、各失敗注入がcrashやhangでなく定義済み出口へ着くかを評価します。ただしraw arbitrary pointerやconcurrent releaseまで通常testが証明しないなら、その限界を明記します。FFI完全解説とはunsafeを安全と言い換えることではなく、Rustの型検査からhostへ移ったobligationを一件ずつ可視化することです。
