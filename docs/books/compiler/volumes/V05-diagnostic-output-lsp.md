# Remlコンパイラ・ソースコード完全解説 V05――diagnostic・output・LSP

> **2026-09-21 current差分:** LSPは `std.concurrency.plan.*`、`ExecutionGraph`、graph/ABI schemaを補完・hoverする。旧宣言のsymbol/completionは現行面から撤去し、移行はformatterではなく専用migration actionが担う。

## 1. errorを表示するまでがコンパイラである

V04では、壊れたsourceからParserDriverが部分ASTと`FrontendDiagnostic`を返すところまで追いました。しかし診断は、構造体を一つ作れば読者へ届くわけではありません。code、severity、domain、span、expected token、note、fix-itを整え、必要ならfilterと監査policyを通し、source byte offsetを行・列へ変え、Human/JSON/LSPのどれかへ投影する必要があります。LSPではさらにContent-Length frame、JSON-RPC、document version、UTF-16位置という別の契約が加わります。

本巻の中心は、次の一本の流れです。

```mermaid
flowchart LR
    P["parser/type/config producer"] --> D["FrontendDiagnostic"]
    D --> B["DiagnosticBuilder"]
    B --> J["schema JSON"]
    J --> O{"output format"}
    O --> H["Human"]
    O --> C["CLI JSON"]
    O --> L["LSP Diagnostic"]
    L --> F["Content-Length frame"]
    F --> E["editor"]
```

ここで「診断」と「出力」を区別します。診断modelは問題の意味を保存します。出力は、そのmodelを特定consumerのschemaへ変えます。message一行だけを診断と呼ぶと、IDEが修正案を出すためのrange、automationが分類するcode、localizerが使うmessage key、監査が使うmetadataが見えなくなります。

LSPも単なるJSON出力形式ではありません。CLIの`--output lsp`は完成したdiagnostic JSONをpublishDiagnostics風の通知へ変えます。一方、stdio serverはinitializeからsession stateを持ち、didOpen/didChangeでmemory上のsourceを更新し、requestごとにparseやtext scanを行います。この二つは同じhelperを一部共有しますが、同一の実行経路ではありません。

### 読解の四層

第一層は`diagnostic/model.rs`の意味modelです。第二層は`json.rs`と`output`のprojectionです。第三層は`lsp/frame.rs`と`protocol.rs`のtransportです。第四層は`server.rs`と`session.rs`のstateful language serviceです。

問題を切り分ける時もこの順を使います。codeがないならproducer/model、JSON fieldがないならprojection、editorがresponseを読めないならframe/protocol、didChange後だけ結果が古いならsession/serverを見ます。すべてを「LSP bug」と一括りにしません。

### ウォークスルー1――missing operandの旅

<!-- walkthrough -->

`fn f() = 1 +`をparseすると、V04で見たexpected expression errorが生まれます。parserはmessage、Parser domain、Error severity、code、span、recoverability、expected summaryを持つFrontendDiagnosticを構築します。Builderが必須fieldを検査しIDを付けます。JSON projectionがprimary locationとexpected objectを作ります。

Human出力なら`error: ...`、file:line:column、code、localization labelへ縮約されます。JSON出力ならstructured fieldsをenvelope内に保存します。LSP投影ならseverityを数値1にし、0-based range、code、source、messageをtop-levelへ置き、元diagnostic全体を`data.diagnostic`へ残します。同じ問題でもconsumerごとに見える形が違います。

## 2. `FrontendDiagnostic`――文字列ではなく問題のレコード

<!-- book-anchor:diagnostic-model-contract -->

`FrontendDiagnostic`はmessageを中心に、多数のoptional/collection fieldを持ちます。これを「fieldが多いstruct」として暗記するのではなく、identity、classification、location、explanation、action、recovery、audit、extensionの八群に分けると読みやすいです。

### identityとclassification

`id: Option<Uuid>`は一件を識別します。`code`は代表code、`codes`は関連code一覧です。`push_code_value`は最初のcodeを代表にし、同一文字列をcodesへ重複追加しません。codeは表示用短文ではなく、filter、catalog、automationが参照するstable keyです。

severityはError/Warning/Info/Hint、domainはParser/Type/Lsp/Config等です。未設定severityを読む`severity_or_default`はErrorへfallbackしますが、Builderは未設定を拒否します。fallbackが存在することと、正規producerが省略してよいことは同義ではありません。

`SeverityHint`はRollback/Retry/Ignore/Escalateで、重大度とは別の行動提案です。Errorだから必ずRollback、WarningだからIgnoreと固定せず、producerが必要な時だけ設定します。

### primary spanは値と有効flagの組である

span field自体はprivateな`Span`ですが、`has_primary_span` booleanを別に持ちます。zero spanは「位置0の空範囲」と「位置未設定」の両方になり得るため、値だけでは区別できません。`set_span`は値とflagを更新し、`clear_primary_span`はdefault spanへ戻してflagをfalseにします。consumerは`primary_span() -> Option<Span>`を使います。

この設計はJSON default locationにも影響します。spanなしdiagnosticを0:0へ投影する経路と、locationをnullにする経路をprojection helperごとに確認します。zeroを見て必ずsource先頭のerrorと決めつけません。

### secondary spanとspan trace

primaryは主なunderline、`secondary_spans`は関連位置とoptional messageです。たとえば重複定義なら新しい定義をprimary、以前の定義をsecondaryにできます。`span_trace`はStreamingのTraceFrame列で、単一位置では表せない位置の由来を持ちます。

secondary span、noteのspan、hintのspan、fix-itのspanは別fieldです。JSON projectionも別arrayへ出します。IDEが「関連情報」と「編集」を混同しないための区別です。

### explanationとaction

`DiagnosticNote`はlabel、message、optional spanを持ちます。本文を補足しますが、自動編集ではありません。`DiagnosticHint`はmessageだけでなくID、title、kind、span、payload、複数actionを持てます。`DiagnosticFixIt`はInsert/Replace/Deleteのclosed enumで、target spanと必要ならtextを所有します。

InsertにもSpanを使います。通常はstart=endのempty spanを想定できますが、constructorがそれをruntime validationするわけではありません。Replace/Deleteもsource boundary内かをmodelだけでは検査しません。fix-itを実際に適用するconsumerは範囲検証とversion一致を必要とします。

```rust
pub enum DiagnosticFixIt {
    Insert { span: Span, text: String },
    Replace { span: Span, text: String },
    Delete { span: Span },
}
```

### recovery情報

`recoverability`はFatal等の回復可否を表します。expectedについてはtokens、locale args、humanized、message key、typed alternatives、summaryが並びます。一見重複していますが、旧表示field、localization、structured JSON、merge処理ごとにconsumerが異なります。

`set_expected_tokens`へempty Vecを渡すと、空のままにはしません。placeholder tokenを入れ、empty用message keyとhumanized textを設定します。「expectedなし」と「expected setが空である回復diagnostic」を表示上区別するpolicyです。

### auditとextension

`audit_metadata`はflatな追加metadata、`audit`はmetadata、audit_id、change_set、capabilityを束ねるenvelopeです。`extensions`はdomain固有JSONを入れるopen mapで、config、unicode、recover等が使います。typed coreとopen extensionを併用し、共通consumerとdomain consumerの双方に対応します。

open mapは拡張性を持つ一方、key collisionと型不一致をcompile時に防げません。producerはnamespace objectを使い、consumerはValueの型を検査します。`merge_extensions`は同keyを後のvalueで上書きするため、merge orderも契約になります。

### ウォークスルー2――一件の多位置診断

<!-- walkthrough -->

重複bindingを想定します。messageを「名前xが重複しています」、codeを`pattern.binding.duplicate_name`、severityをError、domainをParserまたは適切なlanguage domainにします。二回目のxをprimary、最初のxをsecondary spanにし、「最初の束縛」というnoteを付けます。新名へのReplace fix-itをhint actionへ入れられます。

Human出力は現在この全情報を表示するとは限りません。JSONはsecondary、notes、hints、fixitsを別fieldへ出します。LSP top-levelはrange/message/codeを中心にしますが、元JSONをdataへ残します。この差を理解すれば、modelに情報があるのにCLIで見えない問題をproducerでなくrendererへ分類できます。

## 3. `DiagnosticBuilder`――必須fieldと同一地点の集約

`DiagnosticBuilder`はVecの薄いwrapperではありません。必須field検証、UUID付与、parse expectedのspan-based indexを担当します。producerが直接Vecへpushすればこの契約を迂回できるため、driverがBuilderを使う理由を理解します。

### 三つの必須field

`ensure_fields`はseverity、domain、codeの順に検査します。codeは代表codeがなくてもcodesが非emptyなら通ります。messageはconstructorで常にStringを持ちますが、empty stringをrejectしません。spanも必須ではありません。

```rust
if diagnostic.severity.is_none() { return Err(MissingSeverity); }
if diagnostic.domain.is_none() { return Err(MissingDomain); }
if diagnostic.code.is_none() && diagnostic.codes.is_empty() {
    return Err(MissingCode);
}
```

このvalidationはschemaの全fieldを検査するのではありません。code形式、domain-code整合、span boundary、fix-it validityは別責務です。「Builderを通ったから完全にvalid」と拡大解釈しません。

### IDはpush時に補われる

必須fieldを通過すると`ensure_id`を呼びます。callerがIDを設定済みなら保持し、なければUUID v4を生成します。同じ診断を別Builderへcloneしてpushすれば既存IDを保持しますが、同内容を再構築すれば別IDになります。content-addressed identityではありません。

snapshot testでrandom UUIDをそのまま比較すると不安定になります。fixtureではnil/fixed IDを先に設定するか、fieldをmaskします。audit IDとは別fieldなので混同しません。

### parse expected index

Builderは`BTreeMap<(u32,u32),usize>`を持ちます。対象はexpected message keyが`parse.expected`またはempty版で、primary spanがある診断だけです。同じstart/endなら既存indexを見つけます。

現在の`push_internal`は同keyがあると新しいdiagnosticで既存slotを置き換えます。単純にexpected alternativesを自動unionするわけではありません。StreamingRecoverController等が`push_with_index`でslotを取得し、`merge_expected_summary_at`を明示的に呼ぶ経路でsummaryをmergeします。

`merge_parse_expected` flagの分岐を読むと、falseの場合にも後段で同じparse expected keyの既存slotを置換するコードがあります。したがってfield名だけから「falseならduplicateを全部残す」と断言できません。actual branchとtestで契約を確かめる必要があります。

### ウォークスルー3――同一spanに二つの期待候補

<!-- walkthrough -->

span 10..10で最初に`)`期待のdiagnosticをpushします。BuilderはIDを付けてVec index 0へ保存し、mapへ(10,10)→0を入れます。次にidentifier期待のdiagnosticを通常pushすると、同keyなのでindex 0を新diagnosticで置換します。Vec lengthは1のままです。

一方、controllerが最初のpush indexを保持し、第二summaryを`merge_expected_summary_at(0, summary)`へ渡せば、FrontendDiagnostic側のcollectorが既存と追加のalternativesをsort/dedupして反映します。置換とmergeは別operationです。

### ウォークスルー4――必須field欠落

<!-- walkthrough -->

`FrontendDiagnostic::new("x")`だけをpushするとMissingSeverityになります。severityだけ足せばMissingDomainになります。domainも足せばMissingCodeになります。三つを揃えるとpushに成功し、IDがSomeになります。focused integrationの4件はcomplete diagnosticの受理と三つの欠落を個別に確認します。

このtestが保証するのは必須field validationであり、JSON schemaの全fieldやmessage catalogの存在までは保証しません。test名から範囲を広げません。

## 4. expected token――候補を文字列の山にしない

<!-- book-anchor:diagnostic-recover-contract -->

V04のparser errorは、Chumsky expected setを`ExpectedTokenCollector`へ渡していました。V05ではcollector内部を読みます。目的は候補を安定順にし、重複を消し、表示文とlocalization引数とstructured kindを同じsourceから作ることです。

### 九種類の候補

Keyword、Token、Class、Rule、Eof、Not、Custom、TypeExpected、TraitBoundがあります。`fn` keyword、`)` token、identifier class、expression ruleは見た目が文字列でも意味が違います。JSONはkind labelとraw labelを保存でき、UIがstyleを変えられます。

sort priorityはKeywordが最初、Token/Eof、Class/Type、Rule/Trait、Not、Customの順です。同priorityではraw labelの辞書順です。Vec insertion orderではないため、異なるparser alternative順でも安定表示を狙えます。

### normalizeはsortしてdedupする

collectorはpush時には重複を許します。summarize時にclone、sort、dedupします。ExpectedTokenはvariantも含めてEqなので、Keyword("if")とCustom("if")はraw labelが同じでも別候補として残ります。表示上同じに見える場合があり、producer分類の一貫性が重要になります。

locale_argsはnormalized alternativesのraw label列から作ります。humanizedはquoted labelを使い、一件なら「ここでXが必要」、複数なら読点と「または」を使います。候補が非常に多いstreaming expression summaryは長文になり得ます。truncate policyはこのfunctionにはありません。

### empty summary

候補が空ならmessage keyは`parse.expected.empty`、humanizedは固定の「ここで解釈可能な構文が見つかりません」になります。alternativesとlocale argsはemptyです。FrontendDiagnosticへapplyするとplaceholder tokenが旧fieldへ入ります。summary本体とlegacy display fieldsでempty表現が違います。

### summary merge

`merge_with`はalternativesが空なら相手をcopyし、双方に候補があればmerge/sort/dedupします。humanizedとcontext noteはselfがNoneの場合だけ相手を採用します。候補をmergeした後にhumanized全文を必ず再生成するわけではありません。この点は、alternativesと表示文が完全同期すると仮定するconsumerへの注意点になります。

FrontendDiagnosticの`merge_expected_summary`はcollectorを作り直し、新しいsummaryをoverwriteするため別の挙動を持ちます。似た名前のmergeを一つの契約として説明せず、callerを追います。

### ウォークスルー5――順序と重複

<!-- walkthrough -->

Custom("式")、Keyword("if")、Token(")")、Keyword("if")、Class("identifier")をこの順でpushします。summarize後はKeyword if、Token `)`、Class identifier、Custom 式の順で、重複したifは一件になります。raw tokensは`["if",")","identifier","式"]`、structured alternativesはkindを保ちます。

このstable orderingがJSON snapshotとUI表示を安定させます。ただしlocale側が引数順に意味を持つなら、priority変更は表示互換性変更になります。

### streaming default set

`streaming_expression_summary`はcontinue/defer/do等のkeyword、punctuation、literal class、identifier classを固定配列でcollectorへ入れます。actual parser cursorから計算した候補ではなく、expression開始の代表setです。`force_streaming_expected`は既存expectedをこのsetへ上書きします。

したがって「streaming診断のexpectedはその地点の完全なgrammar state」と説明してはいけません。fallbackとして入力継続の手掛かりを提供します。

## 5. note・hint・fix-it――説明と編集を分ける

診断を親切にする時、messageを長くするだけでは構造化consumerが困ります。原因、関連位置、学習用補足、自動修正を別fieldへ分けます。

### noteは補足文

DiagnosticNoteはlabelとmessageを必須にし、spanはoptionalです。labelは機械codeほど強い契約ではないが、JSONでは独立fieldになります。span付きnoteなら「この宣言に由来する」のように関連位置を示せます。

secondary spanにもmessageがあるため役割が似ます。secondaryは位置関係が中心、noteは説明が中心と考えるとよいです。rendererが両方をどう表示するかは別途確認します。

### hintはaction containerにもなる

DiagnosticHintはsimple messageから作れる一方、ID/title/kind/span/payload/actionsを追加できます。code action UIへ直接投影しやすい構造です。しかしserverのexpected-token code actionは必ずしもDiagnosticHint.actionsだけを読むわけではなく、diagnostic expected fieldから挿入textを組み立てる別経路もあります。

modelに汎用fix-itがあることと、LSP serverがすべてのfix-itを自動公開することは別です。producer、JSON projection、LSP code action builderの三点を追います。

### Insert/Replace/Deleteのspan semantics

Insertはempty spanへtextを挿入、Replaceはrangeをtextへ置換、Deleteはrangeを削除する意図を持ちます。enum method `kind`と`text`でJSON化できます。DeleteのtextはNoneです。

Spanはbyte offsetだがLSP TextEdit rangeはUTF-16です。投影時にsourceが必要になります。JSON fix-itがbyte由来の1-based line/columnを持ち、それを単に0-basedへ変換するだけならnon-ASCIIでずれる可能性があります。位置systemはaction safetyの一部です。

### ウォークスルー6――missing `)`の修正案

<!-- walkthrough -->

EOF位置20..20をprimary/Insert spanにし、text `)`のfix-itを作ります。expected summaryにもToken(")")を入れます。JSONにはexpected alternativeとfixitが別々に出ます。LSP serverのexpected-token code actionはlabel `)`をinsert textへ変換することもできます。

二経路が同じeditを生成してもsourceは違います。一方はproducerが明示したfix-it、他方はexpected labelからのheuristicです。UIが「安全な修正」として同格に扱うかどうかにはpolicyが必要になります。

### 適用直前のFixIt検証

診断生成時に正しかったbyte spanも、利用者が編集した後のdocumentへそのまま適用できるとは限りません。現行実装は適用境界に`FixItTarget`を置き、生成元のsource identityとversionを適用先のURI、version、本文と照合します。さらに`start <= end <= source.len()`と両端のUTF-8文字境界を確認し、成功時だけ`ValidatedDiagnosticFixIt`を得ます。

LSP側は検証済み値からversion付き`documentChanges`を作ります。source不一致、version不一致、範囲外、UTF-8文字の途中はtyped errorとして拒否し、現在本文へoffsetをclampしません。clampしても診断が意図したtokenとの対応は回復しないためです。この検証はFixItの最終適用境界を守るものであり、renameやreferencesのsemantic identity全体を保証するものではありません。

診断writerの正準wireは`4.0.0`です。各診断は`position_encoding = utf8-byte`、1基底、排他的終了に加え、source path、SHA-256、document versionを持ちます。`DiagnosticBuilder`とLSP値射影は共通fixture identityと照合され、builderが一回の`finish`で完成させたcore値を、emit側がHuman、JSON、UTF-16のLSP range、version、related informationへ投影します。同じ位置値をconsumerごとに独自生成しないことが同期契約です。

## 6. filter――表示量を減らしても意味を書き換えない

<!-- book-anchor:diagnostic-filter-policy -->

`DiagnosticFilter`は最小severity、include patterns、exclude patternsを持ちます。filterはFrontendDiagnosticそのものではなくdiagnostic JSON `Value`を判定します。つまりprojection後のfield名と文字列が入力契約です。

### severity rankの向き

Error、Warning、Info、Hintをrank化し、診断のrankが設定したmin severityより低優先ならrejectします。enumの大小関係を日本語の「以上」から直感的に判断せず、`if diag_rank > self.min_severity { false }`という実際の比較を読みます。defaultはHintなので全severityを通します。

JSONにseverityがない場合は`error`へ、未知labelもErrorへfallbackします。欠損diagnosticが強いseverityとして残るfail-safe寄りのpolicyです。

### candidateはcodeだけではない

`diagnostic_candidates`はcode/domain等からpattern照合候補を作ります。includeがnonemptyのときは、少なくとも一つ一致しなければrejectします。次にexcludeが一つでも一致すればrejectします。includeとexcludeが同時に一致した場合はexcludeが勝ちます。

patternはASCII lowercaseへ正規化し、wildcard matchを行います。`parser.*`のようなnamespace filterを作れます。一般的なregex engineではなく独自wildcardであるため、supported metacharacterをsource/testで確認します。

### assignmentとJSON設定

CLI風の`key=value`ではseverity/include/excludeを一件ずつ追加します。previous filterを渡せば設定を累積します。JSONではseverity stringとinclude/exclude collectionを読みます。JSON pathがunknown keyをrejectするかは実装を個別に確認し、CLI parserと同一とは仮定しません。

### ウォークスルー7――includeとexclude

<!-- walkthrough -->

min Warning、include `parser.*`、exclude `parser.experimental.*`とします。`parser.syntax.expected_tokens` Errorはseverityを通り、include一致・exclude不一致で通過します。`type.mismatch` Errorはinclude不一致で落ちます。`parser.experimental.foo` Errorはinclude一致後にexcludeで落ちます。`parser.style` Infoは最初のseverity判定で落ちます。

判定順を理解すると、なぜある診断が消えたかを一段ずつ説明できます。最終的なbooleanだけをログに残すより、severity/include/excludeのreasonを観測できるとdebugしやすいです。

### experimental stage policy

filter.rsにはdiagnostic filterのほか、extensions内のstage metadataを見てunacknowledged experimental診断のseverityをdowngradeするpolicyがあります。nested stage mapとflattened keyの双方を検出します。これは診断を落とすfilterではなく、severityを書き換えるpolicyです。

focused testではflattened keyの検出とdowngradeを確認しました。一般的なinclude/excludeの全組合せをこの2件が保証するわけではありません。unit testsを別に数える必要があります。

### 表示filterと成功判定を分ける

CLI pipelineはfilterを適用する前に`unfiltered_exit_code`と`can_publish_mir`を確定します。MIRを公開できるのはparse-onlyでなく、`TypecheckReport::can_publish_mir()`が真で、未filterのdiagnostic集合にerrorがない場合だけです。その後で表示用filterやaudit policyを適用しても、この成功判定は再計算しません。

この順序により、利用者が表示から除外したerrorを「存在しないerror」とは扱いません。filterはoutput projectionのpolicyであり、compiler semanticsのauthorityではありません。統合testでは、表示から除外されるtype errorでもexit statusは失敗となり、MIR fileを公開しないことを照合します。

## 7. audit policyとformatter――表示とは別の記録契約

<!-- book-anchor:diagnostic-formatter-audit -->

診断filterが利用者へ何を見せるかを決めるのに対し、AuditPolicyは監査へ残すかどうか、どのlevelか、保持日数、PII匿名化を扱います。両方にinclude/excludeがあっても目的が違います。

### audit level

Off/Error/Warning/Info/Debug/Traceの六段階があり、diagnostic severityからError/Warning/Info/Debugへmapします。HintはDebugになります。Traceはdiagnostic severityから直接生まれず、より詳細なaudit event用の上限として存在します。

defaultではlevelはWarning、retentionなし、PII匿名化はfalseです。`anonymize_pii` assignmentは`1|true|on`だけをtrueとし、それ以外の文字列は明示的なerrorにせずfalseとします。typoがsilent falseになる可能性を設定UIで考慮します。

### applyの二結果

AuditEnforcementはdroppedとanonymizedを返します。level/patternで対象外ならdroppedになります。匿名化を実行すればanonymizedになります。元JSONをmutableに受けるため、policy判定だけでなく内容を書き換えます。

PIIと見なす具体的なfield、hash/mask方式、retention metadataの格納先についてはapply本体を読みます。ここでは「匿名化flagがある」ことから完全なprivacy保証へ飛躍しません。free-form messageやextensionsにPIIが残る可能性もtest対象になります。

### FormatterContext

formatterはtimestamp、run ID、input path、run config等のcontextからaudit metadataを完成させます。current timestampを生成し、既存値を正規化し、audit ID、channel、build ID、sequence、workspace root、commit hint、change setを補います。

metadata finalizationは純粋なformattingだけではありません。環境変数、現在時刻、atomic sequence、workspace pathに依存し得ます。同じdiagnosticを二回formatしても、byte-identicalになるとは限りません。deterministic snapshotではcontextを固定します。

### UUIDとbuild ID

audit labelがUUIDとしてparseできればそれを使い、できなければhash由来のUUIDへ変換するhelperがあります。build IDはtimestamp、existing ID、commit hintから組み立てます。値が存在しても、repository commitに厳密に対応するとは限りません。

`next_audit_sequence`はprocess内sequenceであり、複数processを跨ぐglobal orderではありません。監査consumerはtimestamp/audit ID/channelと組み合わせます。

### ウォークスルー8――診断表示と監査記録

<!-- walkthrough -->

Warning診断をHuman出力へ表示しつつ、level ErrorのAuditPolicyを適用すると、利用者には見えてもauditではdroppedになり得ます。逆にdiagnostic filterでUIから除外しても、別の順序でaudit policyを適用すれば記録へ残せます。

どちらを先に適用するかはcallerのpipeline次第です。filter.rsに二型が同居していることを、常に同時適用される証拠とは見なしません。

### audit timestampのepochを固定する

`finalize_audit_metadata`が付与するtimestampはformatter内の`unix_days_to_date`へ到達します。Unix日数をJulian dayへ変換するときは、Unix epochに対応するJulian day number `2_440_588`を加えてからGregorian日付へ変換します。このoffsetがなければ0秒を1970年ではなく紀元前の日付へ写してしまいます。

回帰testは0秒、2000年2月29日、`i32::MAX`秒の2038年境界を表として固定します。formatが日付らしく見えるだけではepochずれを検出できません。時間表現の変更では、既知のepoch、閏日、境界値を値として照合します。

## 8. message catalog――codeと文言の関係

診断codeはstable key、messageは人向けの文です。`messages` moduleはpatternと言語のstatic registry、configのtyped constructorを提供します。すべてのdiagnostic codeが一つの巨大catalogから生成されるわけではありません。

### module facade

<!-- book-anchor:diagnostic-message-facade -->

`find_message`は最初にpattern registryを、見つからなければlanguage registryを線形検索します。同じcodeが両方にある場合はpattern側が優先されます。返される共通templateはcode/title/message/severityのcopyであり、domain、span、recoverability、extensionsは含みません。

検索計算量はregistry長に比例しますが、実際の件数とcall frequencyを測らずに性能問題と断定しません。static sliceは共有参照で読み取り、ownership allocationを必要としません。

### language registry

<!-- book-anchor:diagnostic-message-language -->

parserやtypecheck等のcodeを`LanguageDiagnosticMessage`として持ちます。`find_language_message`はexact string equalityで一致する最初のentryを返し、namespace prefix fallbackやlocale selectionはしません。registryの並びに意味はないというcommentがある一方、duplicate codeがある場合は最初のentryが実質的に優先されるため、duplicate validationが望ましいです。

### pattern registry

<!-- book-anchor:diagnostic-message-pattern -->

Active Pattern、guard、binding、regex、range、slice等のcodeを持ちます。`pattern.guard.if_deprecated`はWarningで、V04のMatchArmにある`guard_used_if`からpost-checkが生成できます。parserがsurface choiceを一bit保存したことが、catalog messageへつながります。

### config constructor

<!-- book-anchor:diagnostic-message-config -->

configはstatic template検索だけでなく、`missing_manifest`、`schema_mismatch`、`compatibility_unsupported`というconstructorを持ちます。expected/actual、path、key path、source、profile、format、compatibility、diff、feature guardをtyped metadataからextensionsとaudit metadataへ複製します。

`schema_mismatch`はdynamic値をmessageへ埋め込み、同時に`extensions.config.schema`へstructuredなexpected/actualを入れます。これにより、automationは文字列をparseし直さずに比較できます。config metadataはnamespace objectとflat audit keyの両方へ入るため、consumer別のアクセスを支えます。

### module facade

<!-- book-anchor:diagnostic-module-facade -->

`diagnostic/mod.rs`はmodelをprivate moduleに置きつつ`pub use model::*`し、effects/filter/formatter/json/messages/recover/unicodeを公開します。外部consumerは内部のfile配置ではなくmodule APIへ依存できます。facadeが短いのは責務が小さいからではなく、公開面を集約する役割を担っているためです。

### ウォークスルー9――config schema mismatch

<!-- walkthrough -->

expected `1.0`、actual `0.9`、manifest path、profile strictを渡します。constructorはError/Config/Fatalとcodeを設定し、messageへ両versionを埋め込みます。extensions.configにschemaとpath/profileが入り、audit_metadataにflatなconfig.path/profileが入ります。Builderを通せばIDが付きます。

Human rendererはmessage/code/location/localizationが中心であるため、structured schemaが直接見えない可能性があります。JSON/LSP dataならextensionsを保てます。この出力差はmodel生成の欠落によるものではありません。

## 9. Unicode診断――byte、文字、書記素、表示幅を分ける

<!-- book-anchor:diagnostic-unicode-projection -->

V03では、lexerがUnicode security errorとbyte spanを作る経路を追いました。診断表示では、一つの「位置」を複数の尺度へ投影します。UTF-8 byte offset、Unicode scalar value数、grapheme cluster数、terminal display width、LSP UTF-16 unitは同じではありません。

### `UnicodeSpanMetrics`の役割

metricsはrefined span、original span、absolute/relative byte offset、display width、grapheme start/end、snippetを持ちます。FrontendDiagnostic coreへすべてを直接追加せず、Unicode extensionとaudit metadataを組み立てる途中のtyped valueにします。

original spanはproducerが付けた範囲、refined spanはUnicodeDetailのrelative offsetを使って問題のgraphemeへ絞った範囲です。`integrate_unicode_metadata`はrefined spanがあればdiagnosticのprimaryを上書きします。metadataを追加するだけでなく、後続rendererが見る主位置も変えるpassです。

### span clamp

`clamp_span`はstart/endが逆でもmin/maxで整列し、source lenへclampします。u32のspanをusizeへ変換した後にslice boundaryを考えます。source len内でもUTF-8 character boundaryでないoffsetならRust sliceはpanicし得るため、上流spanがtoken boundaryにあるという前提が残ります。

「長さへclampしたから任意byte offsetで安全」とは言えません。fuzz testではsource boundaryだけでなく`is_char_boundary`を含むinvariantを検査します。

### relative offsetから一書記素を選ぶ

detail offsetがあればbase startへ足し、base end以内へclampします。tailをUnicode runtime `Str`でgrapheme iterationし、最初のgraphemeをsnippetにします。endはそのUTF-8 byte lengthだけ進めます。offset自体がgrapheme boundaryである前提も検証点になります。

graphemeは利用者が一文字と感じるまとまりで、combining markやemoji sequenceは複数のUnicode scalarや複数のbyteからなります。display widthはterminal column数であり、grapheme countとも一致しません。

### global grapheme position

source先頭からhighlight startまでのprefixのgrapheme数を数えてstart indexとし、snippetのgrapheme数を足してendにします。この計算はdocument全体基準であり、line内のcolumnとは別です。metadata consumerは名前だけでLSP positionと解釈しません。

### ウォークスルー10――結合文字をhighlightする

<!-- walkthrough -->

sourceに`e`とcombining acute accentからなる表示上の`é`があるとします。UTF-8 bytesは複数、Unicode scalarは2、graphemeは1になり得ます。producer spanがtoken全体、detail relative offsetがこのgrapheme先頭を指すなら、refined spanはgraphemeの全byteを覆い、snippetは表示上の一文字、display widthはterminal計算結果、grapheme spanは一要素になります。

JSON primaryのline/columnは別のLineIndexでbyte差を使います。Unicode extensionのgrapheme metadataが存在するからといって、primary columnも自動でgrapheme単位になるわけではありません。

### metadataの二経路

extension objectにはkind、phase、absolute/relative offset、refined/original span、grapheme span、display width、snippet、raw等を入れます。audit metadataにもUnicode情報とsource全体のgrapheme statsを追加します。UIと監査で同じ事実を異なるschemaから読みます。

source全体のgrapheme stats計算は診断一件ごとに行われる可能性があります。performanceを論じるなら、Unicode diagnosticの件数とsource sizeを変えてbenchmarkします。静的に「高コスト」とは断定しません。

## 10. `LineIndex`――JSON位置はLSP位置ではない

<!-- book-anchor:diagnostic-json-projection -->

`LineIndex`はsourceを一度走査し、各newline直後のbyte offsetを`starts`へ保存します。offsetから該当lineをbinary searchし、line startとの差をcolumnにします。戻り値はline/columnとも1-basedです。

```rust
(
    idx as u32 + 1,
    (clamped - line_start) as u32 + 1,
)
```

column差はbyte数であり、Unicode scalar countでもUTF-16 unitでもありません。ASCII sourceでは三者が一致するためtestが通りやすいです。非ASCIIの位置は必ず別のfixtureにします。

### offset clamp

入力offsetがsource lenを超えればlenへclampし、最終lineの末尾位置を返せます。offsetがnewline byte上なら直前lineの末尾側、newlineの次のbyteなら次lineのstartとしてbinary searchされます。

line start listは0を必ず含むため、empty sourceでもindex 0が存在し、line_col(0)は(1,1)になります。spanなしprimaryのdefault mapは0,0なので、位置0の実spanとは表示上区別できます。

### locationとprimary

`span_to_location`はfile、line、column、end line/columnのflat objectを作ります。一方、primaryはstart_line/start_colというfield名を使い、runtimeの`span_highlight`が成功すればline text、highlight text、indicator等も追加します。両者は似ていますが、field名と情報量が違います。

`build_frontend_diagnostic`は両方を同じpayloadに入れます。consumerがどちらを正本にするか決める必要があります。Human rendererはprimary、他consumerはlocationを読む可能性があります。

### spanなしの非対称

spanがない場合、locationはNullですが、primaryはfileと0位置を持つobjectです。この非対称により、`primary`の存在チェックだけではreal spanの有無を判断できません。source modelの`has_primary_span`は、JSONへ直接booleanとしては出力されません。

LSP conversionはprimary objectがあれば0-based rangeへ変換するため、spanなしのdefault primaryも0:0のrangeになります。editor上ではsourceの先頭に見えます。data内のoriginal diagnosticを見てもhas flagは出力されていないため、位置不明を明示するschemaの改善余地があります。

### ウォークスルー11――日本語の後ろの位置

<!-- walkthrough -->

sourceの1行目を`あx`とします。UTF-8では`あ`が3 bytes、xが1 byteです。そのため、xのSpanは3..4になります。LineIndexはstart_col 4、end_col 5を返します。文字columnなら2..3、UTF-16 columnなら`あ`は1 unitなので0-basedで1..2です。

CLI LSP conversionがJSONのprimary columnから単に1を引くとcharacterは3..4になり、LSPが期待するUTF-16基準とは一致しません。この実装経路はASCIIでは正しく動作しますが、non-ASCII文字が前にあるとずれます。本文では理想仕様ではなく、固定実装の制約として明記します。

### line/column変換を一箇所と思わない

session.rsはincoming LSPのUTF-16 positionをUTF-8 byteへ正しく変換するhelperを持ちます。references scanはbyte columnからUTF-16へ変換します。一方、`span_to_lsp_range`とCLI outputのrangeはLineIndexのbyte columnを0-based化します。方向とhelperによって単位が異なります。

```mermaid
flowchart TD
    S["Span: UTF-8 bytes"] --> J["LineIndex: 1-based byte column"]
    J --> C["CLI/Human/JSON"]
    J --> L1["一部LSP投影: 0-based byte column"]
    P["incoming LSP: UTF-16"] --> B["session helper: byte offset"]
    B --> T["source edit"]
    R["reference byte match"] --> L2["UTF-16 conversion"]
```

この混在はV05の最重要境界です。「LSP serverはUTF-16対応」と機能全体を一括で評価せず、incoming edit、diagnostics、symbols、referencesを個別に検証します。

## 11. schema JSON――modelをconsumer用objectへ展開する

`build_frontend_diagnostic`は`FrontendDiagnosticPayload`を受け取り、schema version、timestamp、domain label、LineIndex、input path、source、extensions、audit metadata、recoverabilityなどを組み合わせます。診断model単体をserde deriveで直列化するのではなく、projection contextを明示的に受け取ります。

### なぜpayloadが必要か

FrontendDiagnosticのSpanだけではfile名、line/column、source highlightを作れません。timestamp/domain label/schema versionもcaller policyを含みます。payload structにまとめることで長い引数listを名前付きにし、projectionをpure functionに近づけます。

ただしUUID generationやUnicode metadata integration、audit finalizationはこのfunctionより前に行います。build functionが全diagnostic preparationを担うわけではありません。

### core fields

出力はmessage、severity、severity_hint、domain、code/codes、recoverabilityを持ちます。IDはOptionをstringまたはnullへ変換します。effective codesには、codesが空でなければそのclone、空ならrepresentative code、どちらもなければ`unknown`を入れます。これは、Builderを迂回したdiagnosticでもJSON上のcodes arrayが空にならないようにするためのfallbackです。

### location fields

primary、location、span_trace、secondary、notes、hints、structured_hints、fixitsをそれぞれ変換します。hintはsimple版ではmessage/actionsだけを持ち、structured版ではdefault ID/title/kind、span、payload、actionsを持ちます。同じhintが2つのfieldへ重複して投影されます。

default structured IDはarray indexから`hint-0`のように決まり、titleは明示title→message→`Hint N`の順で選ばれます。kindはactionがなければinformation、あればquick_fixです。arrayの順序を変えるとdefault IDも変わるため、external referenceに使うならproducerがexplicit IDを設定します。

### expectedとrecover extension

expected fieldはmessage key、humanized、locale args、structured alternatives、optional context noteを持ちます。extensions.recoverはexpected tokensとmessage/contextを別のshapeで持ちます。callerは`build_recover_extension`の結果をextensionsへ入れます。

重複は互換性やconsumerの用途のためですが、更新漏れによって差が生じ得ます。canonical sourceはExpectedTokensSummaryであり、各projection helperがそこから生成するのが望ましいです。実際にはlegacy expected fieldsやnote fallbackも読み込みます。

### ウォークスルー12――expected JSON

<!-- walkthrough -->

Token(")")とClass("identifier")、humanized、context「関数引数内」を持つsummaryを適用します。expected.alternativesは各objectにtoken/label/hint/kindを持ち、locale_argsにはraw labelが2件入り、context_noteも入ります。recover extensionはexpected_tokens arrayとmessage/contextを持ちます。

LocalizationKeyはtop-levelのmessage_keyがなければexpected.message_key/locale_argsへfallbackします。Human rendererはそのdisplay labelを1行で表示できます。

### JSON objectを安定contractとして扱う

Valueを多用するため、Rust compilerはfield typoを検出しません。そのため、snapshot、roundtrip、schema validationが必要です。`json_roundtrip` integrationはCliEnvelopeをserde JSONで往復変換し、Human fixture shapeを確認しますが、FrontendDiagnostic payloadのすべてのnested fieldを網羅するわけではありません。

schema変更ではproducer JSON、filter candidates、LocalizationKey、LSP converter、snapshot、external toolsを同時に検索します。1つのfield renameが複数のconsumerへ波及します。

## 12. CLI envelope――診断列に実行文脈を付ける

<!-- book-anchor:output-cli-projection -->

1件ごとのdiagnostic JSONは、CLI実行全体を表しません。`CliDiagnosticEnvelope`はcommand、phase、run ID、diagnostics、summary、exit codeをまとめます。現在commandはCheck、phaseはReportingのそれぞれ1つのvariantのみですが、enumにすることで将来の拡張点を置きます。

### constructorでcatalog metadataを投影する

`new`は受け取ったdiagnosticsをそのまま保存せず、各Valueへ`project_catalog_metadata`を適用します。runtime catalogでdomain+codeを解決できれば、docs URL、default message/severity/domainをcatalog objectへ入れます。既存のdocs_urlはor_insertで保持します。

Frontend message registryとruntime diagnostics catalogは別のsystemです。前節の`find_message`をCliEnvelope constructorが呼ぶわけではありません。複数のcode catalogを1つの辞書として説明しません。

### summary

summaryはinputs、started/finished timestamp、optional artifact、free stats map、DSL embeddingsを持ちます。diagnosticsが問題の列なら、summaryは実行単位のcontextです。DSL embeddingはID、span、mode、parent/root/path/depth/edges、LSP routeの有無を保存します。

埋め込みDSLの詳細は別巻ですが、output schemaが単一のReml fileだけを前提にしていないことが分かります。Human rendererはsummaryの全fieldを表示せず、JSON consumerがそれらを利用します。

### exit code

Success 0、Failure 1、Warning 2をlabel+valueで保持します。一般的なUnix conventionではwarningでも0を使う設計があり得ますが、ここでは2です。process exitを決めるcallerとenvelope fieldを一致させる必要があります。

診断severityからCliExitCodeを自動導出するmethodはこの型にはありません。callerがpolicyに従って選びます。Warning diagnosticがあるからといって必ずwarning exitになるとは、modelだけから断定しません。

### ウォークスルー13――二診断の実行envelope

<!-- walkthrough -->

1つの入力main.remlにErrorとWarningがあり、callerがfailure exitを選びます。Envelopeはrun UUID、2つのdiagnostic、timestamps、stats、exitのlabel failure / value 1を保存します。catalogで解決できるcodeにはdocs metadataが追加されます。

Human出力の末尾は`[Check] diagnostics=2, exit=failure`になります。JSONはsummaryもすべて保存します。LSP outputはdiagnostic通知とlogMessageを別のJSON lineとして出力し、summaryの大部分をpublishDiagnosticsへ入れません。

### facade

<!-- book-anchor:output-module-facade -->

`output/mod.rs`はcliとlocalization moduleを公開し、LocalizationKeyをre-exportする短いfacadeです。consumerは`output::LocalizationKey`を利用でき、file配置に依存しません。V05はこの公開境界もtargetとしてanchor化します。

## 13. 四つの出力形式――同じ情報を同じ形では出さない

`OutputFormat::parse`は、trimとASCII lowercase変換を行ったうえでhuman/json/lsp/lsp-deriveを受け付けます。defaultはJsonです。unknown値が渡された場合は、許容候補を含む日本語のerror stringを返します。このerror自体はFrontendDiagnosticではなく、Result<String>によるCLI option validationです。

```mermaid
flowchart TD
    E["CliDiagnosticEnvelope"] --> F{"OutputFormat"}
    F -->|Json| J["stdout: one-line envelope"]
    F -->|Human| H["stderr: compact text"]
    F -->|Lsp| L["stdout: publish + log JSON lines"]
    F -->|LspDerive| D["stdout: derive envelope"]
```

### JSON

serde_jsonでEnvelopeを1行にserializeしてprintlnします。pretty printではありません。stdoutをmachine channelとして使います。timestampやUUIDが変動すればbyte outputも変わります。

### Human

stderrへ出力します。各diagnosticからseverity、message、primary location、code、LocalizationKeyのdisplay labelを出力し、空行を入れます。secondary、notes、fixits、audit、extensions等は現在のcompact rendererでは全面表示しません。最後にcommand、件数、exit labelを出力します。

Humanが情報を捨てるのはmodel不備ではなくrenderer policyです。改善するならstructured fieldsから段階表示し、snapshotを更新します。

### LSP

input pathをfile URIへ変換し、publishDiagnostics通知を1行、window/logMessage通知を1行出力します。stdio serverのContent-Length framingは使いません。これはLSP-shaped JSON outputであって、interactive LSP transport sessionではありません。

diagnosticの変換では、severity stringを1〜4へmapし、code/message/source、range、dataを作ります。dataには元のdiagnosticのclone、structured hints、docs/catalog/localizationを入れます。top-levelが簡潔でも、情報の多くをdataへ保持します。

rangeは、primaryの1-based line/byte columnから1を引いて求めます。先に述べたnon-ASCII UTF-16制約があります。primaryが欠落している場合は0 rangeになります。

### LSP derive

runtimeの`DeriveModel`から`LspDeriveEnvelope`を作ります。modelがNoneなら明示errorになります。通常のdiagnostic envelopeを変換する経路ではありません。parse driver実行時だけ利用するというnoteを守ります。

### ウォークスルー14――同じdiagnosticの比較

<!-- walkthrough -->

code `parser.syntax.expected_tokens`、message、primary、expected、fix-itを持つ1件を考えます。Humanにはmessage/location/code/localizationが見えます。JSONには全nested objectが含まれます。LSPではtop-levelにrange/severity/code/messageが置かれ、data内に元のJSONとstructured hintsが入ります。LSP deriveはこのEnvelopeを使わず、別のmodelが必要です。

「LSP出力はJSON出力の別名」ではありません。projectionとtransportの意味が違います。

## 14. localization――文言ではなく再構成の鍵を運ぶ

<!-- book-anchor:output-localization-contract -->

LocalizationKeyはoptionalなmessage key、optionalなlocale、argsを所有します。翻訳済み文字列を返すcatalogではなく、別のconsumerが文言を選ぶための材料です。

### 抽出優先順位

`from_diagnostic`はtop-levelの`message_key`を先に見て、なければ`expected.message_key`へfallbackします。localeはtop-levelだけを参照し、locale argsはtop-level→expectedの順で参照します。expectedのnested objectがV04 parser diagnosticの主要なsourceになります。

array内のnon-string entryは無視し、残りだけを返します。array自体でなければNoneになります。strict validationではなくbest-effort extractionです。malformed JSONがsilent emptyになる可能性をconsumerが考慮します。

### `to_value`とdisplay

key/locale/argsがすべてemptyならNullになります。それ以外は存在するfieldだけをobjectへ入れます。Human用のdisplayは`key=...`、`locale=...`、`args=[...]`をcommaで結びます。これは翻訳されたmessageではなく、debug labelです。

### ウォークスルー15――expected fallback

<!-- walkthrough -->

top-levelにmessage_keyがなく、expectedに`parse.expected`とargs `fn`、`identifier`があるJSONを渡します。LocalizationKeyはnested値を採用し、localeはNoneになります。to_valueはmessage_keyとlocale_argsだけを含み、display labelはkeyとargsを示します。

LSP conversionはこのvalueをdata.localizationへ入れます。clientはmessageをそのまま表示してもよいですし、key/argsを使ってlocaleに応じて再構成することもできます。ただし、Reml server自身がここで翻訳を実行するわけではありません。

## 15. stdioのフレーム境界――JSONの前にバイト列がある

<!-- book-anchor:lsp-frame-contract -->

LSPの中身はJSON-RPCですが、stdioから直接JSON objectを一つずつ読めるわけではありません。改行や空白はJSON自体にも現れるため、message境界を別の規約で示す必要があります。`lsp/frame.rs`はその最小のtransport層です。

wire上では、ASCIIのheader行、空行、指定バイト数のpayloadがこの順に並びます。

```text
Content-Length: 58\r\n
Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n
\r\n
{"jsonrpc":"2.0","id":1,"method":"shutdown"...}
```

`read_lsp_frame` は`BufRead`の所有権を奪わず、`&mut R`を逐次消費します。最初からEOFなら`Ok(None)`であり、これはserver loopの通常終了を表します。headerを一部でも読んだ後のEOFは中断されたframeなので`UnexpectedEof`になります。同じEOFでも文脈によって意味が異なります。

header行は`read_until(b'\n')`でbyte vectorとして読み取り、完全な`\r\n`または`\n`だけの行をheader終端とします。UTF-8にできないheaderは`InvalidHeaderEncoding`で拒否します。行にcolonがない場合は無視し、colonがあってもnameが`Content-Length`以外なら無視します。nameの比較はASCII case-insensitiveであるため、`content-length`も受理します。

この「未知headerは無視、核心headerは厳密」という線引きは互換性に寄与します。`Content-Type`を理解しなくても現在のpayloadは読めます。一方、`Content-Length`がない、複数ある、または十進`usize`にparseできない場合は、境界を一意に決められないためerrorになります。複数のheaderが同じ数値であっても拒否される点に注意が必要です。

lengthを得た後は、その数だけ`Vec<u8>`を確保して`read_exact`します。ここで数えるのは文字数ではなくbyte数です。日本語を含むpayloadは、UTF-8文字数よりbyte数が大きくなります。`payload.len()`を書き出す`write_lsp_frame`はこの差を自然に正しく扱います。書き出しはheader、payload、`flush`までを1回の関数contractにしています。

```mermaid
flowchart LR
    B["BufRead"] --> H["header行を\nまで読む"]
    H --> C{"Content-Lengthは一つか"}
    C -->|no| E["LspFrameReadError"]
    C -->|yes| R["N bytesをread_exact"]
    R --> P["Vec<u8> payload"]
    P --> J["JSON decodeはserver層"]
```

### ウォークスルー16――日本語messageのlength

<!-- walkthrough -->

payloadを`{"message":"構文エラー"}`とします。Rustの`str::len`とJSON serialize結果の`Vec<u8>::len`はUTF-8 byte数を返すので、`write_lsp_frame`は正しい`Content-Length`を書けます。見た目の文字数を手でheaderに入れると、readerはpayloadの途中でframeを切り、次のheader読み取りも壊します。transport testは文字列の比較だけでなくbyte長を含めるとよいです。

### module facadeが固定する公開面

<!-- book-anchor:lsp-module-facade -->

`lsp/mod.rs`は`frame`、`protocol`、`server`、`session`を公開します。ひとまとまりのLSP subsystemに見えますが、それぞれの責任は分かれています。frameはbyte境界、protocolはJSON形状、sessionはopen document状態、serverはそれらとparser/outputを結ぶorchestratorです。

ファイルを分けたこと自体より、依存の向きが大切です。frameはReml ASTを知らず、protocolはdocument storeを知りません。sessionはparserを呼ばず、受信したtextを更新します。serverだけが各層を組み合わせます。従ってframe parserのtestにcompiler fixtureは不要であり、DocumentStoreのtestにstdioは不要です。

## 16. JSON-RPCの型――IDのあるmessageとないmessage

<!-- book-anchor:lsp-jsonrpc-contract -->

`lsp/protocol.rs`はJSON-RPC 2.0全体の汎用libraryではなく、Reml LSPが使う最小限の型です。`JSONRPC_VERSION`は`"2.0"`です。`JsonRpcId`は`#[serde(untagged)]`の`Number(i64)`と`String(String)`を持ちます。LSP clientが数値IDを使っても文字列IDを使っても、responseが同じIDを保てます。

requestは`jsonrpc`、`id`、`method`、optionalな`params`を持ちます。notificationはほぼ同じですが、`id`がありません。responseは`id`と、optionalな`result`、optionalな`error`を持ちます。constructorはsuccessでresultだけ、failureでerrorだけをSomeにするため、通常の作成経路で両方が同時に出ることはありません。`Value::Null`は「result fieldがあり値はnull」であり、`None`による「fieldがない」とはserialize結果が異なります。`shutdown`は前者を使います。

`JsonRpcMessage`もuntagged enumでRequest、Notification、Responseを包みます。serdeはJSONの形がどのstructに合うかでvariantを選びます。requestとnotificationの決定的な差は`id`です。`id` fieldがある`initialize`はRequest、ない`initialized`はNotificationになります。名前の似た二つを別のmessage kindとして扱うことが、LSP lifecycleを読む第一歩です。

```mermaid
classDiagram
    class JsonRpcMessage
    class JsonRpcRequest {
      id
      method
      params
    }
    class JsonRpcNotification {
      method
      params
    }
    class JsonRpcResponse {
      id
      result
      error
    }
    JsonRpcMessage <|-- JsonRpcRequest
    JsonRpcMessage <|-- JsonRpcNotification
    JsonRpcMessage <|-- JsonRpcResponse
```

`jsonrpc` fieldはStringで、deserialize時に`"2.0"`と一致するかをcustom validationしません。constructorは必ず正しいconstantを入れますが、外部入力は型がStringなら通ります。responseもpublic fieldなので、constructorを使わず直接structを作ればresultとerrorの両方をSomeにできます。つまり型は基本形状を与えますが、JSON-RPC specificationの全invariantを型レベルで強制するものではありません。

### ウォークスルー17――requestとnotificationの違い

<!-- walkthrough -->

clientが`{"jsonrpc":"2.0","id":"open-1","method":"textDocument/didOpen",...}`を送ったとします。method名はnotification用でも、形に`id`があるためRequestとしてdecodeされます。dispatchに`didOpen`のrequest armはないのでmethod-not-found responseになります。逆に`initialize`からidを除くとNotificationになり、特別なarmに一致せず無視されます。method名だけでなくmessage shapeがprotocol semanticsの一部です。

## 17. server loopとlifecycle――一本の同期ループを読む

<!-- book-anchor:lsp-server-dispatch -->

`run_stdio_server` はreader、writer、`LspServerState`を一つの同期loopに置きます。frameがある限り、byte payloadを`JsonRpcMessage`へdeserializeし、`dispatch_message`のoutcomeを処理します。`Outbound(Vec<Value>)`なら各Valueをbyteにserializeし、一件ずつContent-Length frameで書きます。`Continue`は送信なし、`Exit`はloopをbreakします。

outboundがvectorなのは、一つの入力から複数messageを送れる設計だからです。現在の`didOpen`/`didChange`/`didSave`は一つの`publishDiagnostics`をvectorへpushします。params decodeに失敗するとclosureが走らず、空vectorが返ります。requestのinvalid paramsでも、多くのIDE featureはprotocol errorではなくnullまたは空配列をsuccessとして返します。一方executeCommandとcustom dry-runは`JSONRPC_INVALID_PARAMS`を返します。error policyは一律ではありません。

server stateは`session: LspSessionState`と`documents: DocumentStore`だけを持ちます。sessionの初期値は`WaitingInitialized`です。`initialize` requestはcapabilitiesを返しますが、そのarm自体ではsessionを変えません。`initialized` notificationで`Initialized`、`shutdown` requestで`ShutdownRequested`、`exit` notificationで`Exited`になります。

```mermaid
stateDiagram-v2
    [*] --> WaitingInitialized
    WaitingInitialized --> WaitingInitialized: initialize / capabilities
    WaitingInitialized --> Initialized: initialized
    Initialized --> ShutdownRequested: shutdown / null
    ShutdownRequested --> Exited: exit / loop break
    Initialized --> Exited: exit / loop break
```

この図は典型経路を示しますが、実装がその順序を厳密に強制すると読んではいけません。dispatchのfeature request armは`state.session`をguardに使いません。initialize前にhoverを送る、shutdown後にcompletionを送る、initializedなしでexitするといったinputも、match armのある通りに処理されます。enumは観測可能な状態を記録しますが、transition tableを完全にenforceするstate machineではありません。

initialize responseはincremental text syncに相当する`change: 2`、hover、completion、definition、references、rename、document/range formatting、code action、signature help、execute command、document/workspace symbol、semantic tokens full、inlay hintを宣言します。semantic token legendの順序はtoken data内のindexとのcontractになります。experimentalには`reml/commandDryRun`とprotocol versionを載せます。serverInfo versionはCargo package versionからcompile timeに入ります。

unknown requestはcode -32601、message `Method not found`、dataにmethod名を持つfailure responseになります。unknown notificationやserverが受け取ったresponseは最後のwildcardで`Continue`になります。これもIDの有無が振る舞いを分ける例です。

### ウォークスルー18――一セッションのframe列

<!-- walkthrough -->

1. `initialize` request ID 1を送る。serverはcapabilitiesをID 1で返し、stateはWaitingInitializedのまま。
2. `initialized` notificationを送る。responseはなく、stateはInitialized。
3. `didOpen` notificationでversion 1とtextを送る。DocumentStoreが更新され、parserを走らせたpublishDiagnostics frameが一件返る。
4. unknown request ID `x`を送る。ID `x`のmethod-not-found responseが返る。
5. `shutdown` request ID 2でstateがShutdownRequested、result null。
6. `exit` notificationでstateがExitedになりloopを抜ける。

frame readerが読めない場合や、responseをserializeまたはwriteできない場合は、`LspServerError`としてloop全体からreturnします。一方、frame境界を読み取れた後のJSON decode失敗はcode `-32700`、ID nullのparse-error responseへ変換し、次のframeへ進みます。fixtureは不正JSON frameと正常なshutdown requestを連結し、二つのresponseと`ShutdownRequested`への遷移を確認します。Content-Length不正や途中EOFはframe境界自体を確定できないため、従来どおりtransport errorです。

## 18. DocumentStore――editorの現在本文を保つ

<!-- book-anchor:lsp-session-document-store -->

LSPでcompilerが読むsourceは常にdisk上のfileとは限りません。editorで未保存の文字を打った直後にdiagnosticやcompletionが必要だからです。`DocumentStore`はURIをkeyに`OpenDocument`をHashMapへ保持し、server featureが共通で読む現在textを与えます。

OpenDocumentにはURI、optional language ID、current version、text、optional last-saved versionがあります。`didOpen`は全fieldを初期化し、同じURIのentryを置き換えます。last-savedはNoneから始まります。close用のparamsやremove methodは現在のstoreになく、server dispatchも`didClose`を扱いません。一度openしたdocumentはsession中storeに残ります。

`didChange`はURIがなければempty text、language ID Noneのentryをその場で作ります。各content changeをvectorの順番で検証して適用し、すべて成功したときだけversionと本文を更新します。rangeなしは明示的な全文置換です。rangeありはLSP位置をbyte rangeに変換し`String::replace_range`します。`rangeLength`はdeserializeして保持できますが、適用時に照合しません。

rangeが不正な場合のpolicyは特に注意が必要です。現行実装は作業用textへ変更列を順番に適用し、一件でも位置変換に失敗すれば変更バッチ全体を拒否します。受信した断片textをdocument全文として扱わず、store上の本文とversionを以前の値に保ちます。client/server versionやrange conversionの不整合を調査するときは、変更が反映されないfail-close経路とログを最初に確認します。

`didSave`もunknown URIならversion 0、empty textのentryを作ります。optional full textがあれば本文を上書きし、その後`last_saved_version = Some(entry.version)`とします。save paramsにversion fieldはないので、現在保持するversionを保存済みと見なします。

### UTF-16からUTF-8 byte offsetへ

LSP Positionは0-based lineと0-based UTF-16 code-unit columnです。Rust Stringのslice/replace_rangeはUTF-8 byte offsetとchar boundaryを必要とします。session層は次の順で両者を繋ぎます。

1. `line_start_offset`が`char_indices`でnewlineを数え、指定lineのUTF-8 byte開始位置を得る。
2. 次のnewlineまでをline sliceとする。
3. `utf16_column_to_byte_offset`が各charの`len_utf16()`を加算し、指定columnに対応するbyte indexを返す。
4. line startとline-local byte indexを足し、document全体のoffsetにする。

BMP内の日本語`あ`はUTF-8で3 bytes、UTF-16で1 unitです。emojiの多くはUTF-8で4 bytes、UTF-16で2 unitsです。surrogate pairの真ん中に当たるcolumnは`units > column`となりNoneになります。これはRust charの中間をbyte offsetにできないため、正しい拒否です。

```mermaid
flowchart LR
    P["LSP Position: line, UTF-16"] --> LS["line_start_offset"]
    LS --> U["utf16_column_to_byte_offset"]
    U --> O{"char境界か"}
    O -->|yes| B["UTF-8 byte offset"]
    O -->|no| N["None"]
    N --> R["変更バッチ全体を拒否"]
```

### ウォークスルー19――emojiを範囲置換する

<!-- walkthrough -->

textが`let icon = "🌱";\n`で、clientが芽だけを別のemojiに置換するとします。芽の前までのASCII文字はそれぞれUTF-16で1 unit、芽は2 unitsです。startは芽の先頭、endはstart+2です。converterはstartでemojiのUTF-8先頭、endで次のquoteのbyte offsetを得てreplace_rangeできます。endをstart+1にするとsurrogate pairの中間なのでNoneとなり、変更バッチ全体を拒否します。既存documentの本文とversionは変わりません。

storeの`iter`はHashMapの非決定的なiterationをそのまま公開せず、参照pairをvectorに集めURI昇順にsortします。workspace symbol、references、renameの出力を再現しやすくする小さながら重要な工夫です。

## 19. publishDiagnostics――parserの結果をeditorへ戻す

document notificationを受けたserverは、store更新後のOpenDocumentを`build_publish_diagnostics_notification`へ渡します。その中で`collect_parser_diagnostics_json`がdefault RunConfigからParserOptionsを作り、memory上のtextをparseします。diskのURIを再度openしないため、未保存の最新文字列が対象です。

parse resultの各`FrontendDiagnostic`は、このserver専用の`frontend_diagnostic_to_json`を通ります。domainがなければParser、primary spanがなければ0..0を設定します。formatterの現在timestampを入れ、extension `diagnostic.v2`にtimestamp、`lsp_mode: true`、nil UUIDのrun IDを記録します。recover extensionが作れるなら、既存keyがない場合だけinsertします。expectedも共通JSON builderから構築します。

schema versionはstable `4.0.0`です。input pathにはdocument URI文字列を`Path::new`した値を渡し、source SHA-256とdocument versionを同じ診断へ保持します。ここではfile URIからOS pathへdecodeしていません。audit metadataは空map、auditはNullで、CLI envelope constructorのcatalog/audit enrichmentを通る経路とは異なります。同じparser diagnosticでも、interactive serverとCLIでenvelope contextが完全に同じとは限りません。

得られた共通diagnostic JSON配列は`output::cli::build_lsp_publish_diagnostics`に渡ります。つまりserverはLSP diagnosticのprojectionを別実装せず、CLIと共有します。`didOpen`と`didChange`は通知に含まれるversionをそのまま発行し、`didSave`はstoreに残るdocument versionを発行します。clientはURIとversionによって古いdiagnosticを判定できます。

```mermaid
flowchart TD
    N["didOpen / didChange / didSave"] --> S["DocumentStoreを先に更新"]
    S --> P["ParserDriver: memory text"]
    P --> D["FrontendDiagnostic"]
    D --> J["common diagnostic JSON"]
    J --> L["LSP Diagnostic projection"]
    L --> O["publishDiagnostics notification"]
```

### 座標contractの混在

diagnosticのcommon JSONは`LineIndex::line_col`を使い、1-based lineと1-based byte columnを`primary.start_col`/`end_col`へ入れます。LSP projectionはそこから1を引き、0-based `character`として出します。しかしLSPのcharacterはUTF-16 code unitsです。ASCIIだけの行ではbyte countとUTF-16 countが等しいため正しく見えますが、先行するnon-ASCII文字があると差が出ます。

serverの`span_to_lsp_range`も同じLineIndexを使うため、AST spanから作るdefinition、document symbol等のrangeに同じ問題があります。一方、DocumentStoreの受信editはUTF-16からUTF-8へ正しく変換します。references scannerもbyte positionからUTF-16へ変換して送ります。Reml LSPの位置処理は「全てbyte」でも「全てUTF-16対応」でもなく、経路ごとに混在しています。

この問題を修正するとき、最後の`saturating_sub(1)`だけを変えてはいけません。spanはsource全体のbyte offsetなので、line startを得てその行のstartからspan offsetまでをcharとして読み、`len_utf16`を累積する共通converterが必要です。diagnostic、hover、code action、definition、symbolsの全callerを同じcontractへ移し、日本語とemojiのtest fixtureを追加するべきです。

### ウォークスルー20――行頭の日本語とdiagnostic

<!-- walkthrough -->

一行が`あ + )`で、`)`の開始spanがUTF-8 byte offset 6とします。行頭`あ`は3 bytes、spaceが1 byte、`+`が1 byte、spaceが1 byteです。common JSONの1-based start_colは7、LSP projectionはcharacter 6を出します。しかしUTF-16では`あ`は1 unitなので、`)`のcharacterは4です。editor上のrangeが2 columns右へずれます。ASCII fixtureだけでは検出できません。

### hoverはdiagnostic viewである

hoverはAST symbolのtypeを調べる機能ではなく、現在のdocumentを再parseしてdiagnostic JSONを作り、cursorがprimary range内にあるdiagnosticを探します。messageとcodeをMarkdownで返し、rangeもprimaryから作ります。該当rangeがなければ、diagnosticsの先頭をrangeなしhoverで返します。diagnosticが一件もなければnullを返します。

このfallbackにより、cursor下のsymbolと関係ないparser errorが文書の別位置にあってもhoverが出る場合があります。「hover対応」を「型や定義の情報が出る」と読まないでください。この実装でdiagnosticがデータの中心であることが、hoverの処理からも分かります。

## 20. completionとcode action――expected tokenをIDE行動へ変える

completion requestはparams、documentのいずれかがなければ空配列を返します。documentがあればparser diagnosticsを再収集し、各diagnosticの`expected.alternatives`を走査します。alternative labelをBTreeSetでdeduplicateし、kindがkeywordならLSP CompletionItemKind 14、classなら7、その他なら1にmapします。detailに`reml_frontend expected {kind}`を入れます。

このcompletionは成功ASTからscope内のvariableを列挙するものではありません。parserが「ここでkeywordかidentifierを期待した」と報告すると、その代替候補をdocument全体のcompletion itemにします。cursorがどのdiagnostic付近かをfilterしないため、別位置のexpected tokenも候補に入ります。BTreeSetは既出labelの判定用で、itemの出力順はdiagnosticとalternativeの走査順に従います。

もう一つの経路として、cursor直前のqualified path prefixを抽出します。LSP位置をbyte offsetへ変換し、それより前を逆方向に読んでASCII alphanumeric、underscore、dotが続く範囲を得ます。prefixが`std.math`で始まれば、共有`STD_MATH_SURFACE`からStableでcanonical memberがprefix matchするentryをcompletionに追加します。detailにはsignature ID、spec owner、featureを入れ、dataにはAPI IDとcontract versionを入れます。ここはparser expectedではなくstdlib contractがsource of truthです。

```mermaid
flowchart LR
    C["completion request"] --> D["parser diagnostics"]
    D --> E["expected alternatives"]
    C --> P["cursor直前prefix"]
    P --> M["stable std.math surface"]
    E --> I["CompletionItem配列"]
    M --> I
```

code actionもexpected tokenを利用しますが、こちらはrequest rangeとdiagnostic rangeの交差を確認します。その前にfull document formatterの結果が元textと異なれば、同じ整形を直接WorkspaceEditで適用するactionと、`reml.formatDocument` commandを実行するactionの二つを追加します。つまり整形可能な文書では、parser error rangeに関係なくformat actionsも常に候補になります。

expected alternativeのquick fixはlabelをtrimしてbacktickを除きます。empty、`identifier`、`expression`、24文字超、空白を含むlabelは挿入textにしません。通ったlabelをdiagnostic rangeのstartに挿入します。1 diagnosticあたり最大5 alternatives、最終actions全体を20件にtruncateします。parserがtokenを期待することと、それを無条件に入れればprogramが直ることは同じではありません。このactionはsyntactic suggestionです。

### ウォークスルー21――閉じ括弧のquick fix

<!-- walkthrough -->

`fn f() { call(1, 2; }`でparserが`)`をexpected alternativeに入れ、primary startがsemicolon位置とします。cursorと同じzero-length rangeでcodeActionを要求するとintersectionが成立し、`Insert ')'`のWorkspaceEditが返ります。`)`は空白なし、24文字以下なのでfilterを通ります。しかしprimary startがbyte column由来で日本語が先行すると、request UTF-16 rangeとintersectionしない可能性があります。座標bugは表示だけでなくaction availabilityにも波及します。

### executeCommandとdry-run

initializeは`reml.formatDocument`と`reml.refreshDiagnostics`をexecute commandとして宣言します。argumentの先頭はURI文字列、`textDocument.uri`を持つobject、または`uri`を持つobjectのいずれでも取れます。format commandはstore内documentを整形し、変化がなければempty changes、あればfull-range WorkspaceEditを返します。server自身がdocument textを書き換えたりdiskへ保存したりはしません。applyはclientの責任です。refresh commandはnotificationをpushするのではなく、URI、diagnostics、versionをrequest resultに返します。

custom `reml/commandDryRun`は同じcommand IDを受け、affected files、preview edits、side-effect class、rollbackable、confirmation requirementをもつprotocol payloadを返します。formatは`workspace-edit`、refreshは`none`です。documentがstoreになくてもformat dry-runはaffected URIと空previewをsuccessで返します。unsupported commandやURIなしはinvalid params errorになります。dry-runは「実行して後で巻き戻す」のではなく、pureにpreviewを組み立てる経路です。

## 21. definition、references、rename――名前が同じことと同じsymbolであること

definition requestはまずcursor位置をUTF-8 offsetへ変換し、その前後のASCII alphanumeric/underscoreを識別子として抽出します。cursorが識別子直後にある場合は一byte戻って探します。Unicode identifierは`is_ident_byte`に入りません。ここで得たのは名前文字列だけで、scopeやnamespaceのidentityはありません。

documentをparseし、成功valueのModuleから同名definition spanを線形探索します。top-level functions、simple variable patternのlet/var、const、function signature、typeとsum variants、struct、enumとvariants、traitが対象です。impl method、nested binding、field、local variable等の全定義を汎用に解決するものではありません。最初に一致したspanを返します。別open documentの定義を探さないため、cross-file definitionでもありません。

referencesはさらに単純です。同じ抽出でsymbol stringを得た後、storeの全open documentsをURI順に走査します。各行のASCII identifier wordsをscanし、文字列が完全一致する位置をlocationにします。この経路はASTもtype inferenceもsyntax indexも使いません。comment、string literal、影付けされた別binding、type/value namespaceの同名を区別しません。

scannerが得るstartはbyte columnですが、location作成時に行先頭からそこまでの`char::len_utf16`を合計します。endもword末までを変換します。referencesの位置はnon-ASCII先行文字に対しLSP contractに合います。definitionの`span_to_lsp_range`と対照的です。

`context.includeDeclaration` がfalseなら、request documentのASTから定義locationを一件得てreferencesから除外します。しかし除外側のrangeはbyte-column由来、scan側はUTF-16由来です。non-ASCII先行文字があるとValueの等値比較が成立せず、declarationが残る可能性があります。defaultはtrueなのでcontextがないとdeclarationも含みます。

renameはnew nameをtrimし、先頭がASCII alphabeticまたはunderscore、残りがASCII alphanumeric/underscoreであること、かつReml keywordでないことを検証します。元symbolも同じidentifier validationを通し、new nameと同じならnullを返します。その後referencesと同じtext scannerで全一致を集め、URIごとのTextEdit配列を`changes` mapにします。

```mermaid
flowchart TD
    P["cursor Position"] --> N["ASCII identifier text"]
    N --> D["definition: current ASTの先頭同名"]
    N --> R["references: 全open textの同名word"]
    R --> X["rename: 各locationをnewTextに"]
```

### ウォークスルー22――同名の別bindingをrenameする

<!-- walkthrough -->

file Aに`let count = 1`、file Bの別functionに`let count = 2`、それぞれのcommentに`count`があるとします。Aのuse位置で`count` → `total`を要求すると、scannerはAとBの定義・利用・commentの全wordをlocationにします。WorkspaceEditをclientが適用すれば全て`total`になります。これはcompilerのname resolutionに基づくsemantic renameではありません。実用上の危険性をUIとテストで明示する必要があります。

definitionがAST、references/renameがtext scanという差は、機能を一つずつ追加した履歴を示すと同時に、将来のname resolution serviceの共通化ポイントを示します。symbol identityをURI、namespace、definition span、scopeと結び、definitionとreferenceが同じindexを読むようになれば、renameはreference結果を安全にeditへ写像できます。

## 22. 整形、signature、symbol、token、hint――小さなIDE機能の実装学

### document formattingとrange formatting

full document formattingは`crate::source_format::format_document_text`へ委譲します。変換後のtextが元のtextと同じなら空配列を返し、異なればdocument全体のrangeを一つのTextEditで置換します。full rangeのend lineはnewline正規化後の最後のline index、end characterは最後の行のUTF-16 unitsです。CRLFやCRをLFとして計算するため、clientとserverの改行表現の対応もテスト対象です。

range formattingはより限定的です。UTF-16 rangeをbyte offsetsへ変換し、selected textを取り出します。改行をLFに正規化し、各行末のspaceとtabを除き、元のselectionがnewlineで終わっていれば結果にもnewlineを保ちます。構文treeに基づいたindent調整やoperator spacingはしません。request rangeをそのままresponse editのrangeに使います。無効なrangeや変化がない場合は空配列を返します。

full formatterとrange formatterは同じ「formatting」でもalgorithmが違います。全文整形した一部分と、その範囲だけをrange formattingした結果が同じとは限りません。機能名でなく呼び出し先と差分の作り方を追うのがsource-levelの読み方です。

### signature helpはcursor前の括弧から始まる

signature helpはcursorより前のtextを左からscanし、open parenthesisをstackへpushし、closeでpopします。最後に残った最内側のopen parenthesisの直前からASCII identifierのcalleeを抽出します。引数領域では`()`, `[]`, `{}`のnested depthを数え、depth 0のcomma数をactive parameter indexにします。

このscanはstring literal、comment、escaped quoteを認識するlexerではありません。文字列内のparenthesisやcommaもstructureとして数えます。calleeもqualified path全体ではなく、open parenthesis直前のidentifier byte列だけです。その名前でcurrent document ASTのtop-level functions、`DeclKind::Fn`、extern functions、trait functions、impl functionsを探します。

functionが見つかればgeneric parameters、parameters、return type、async/unsafe prefixをrenderしたsignature labelを作ります。各parameter labelはpattern、optional type annotation、optional default valueを含みます。activeSignatureは常に0、activeParameterはcomma scanの結果です。overload候補が複数あっても、どれが最適かをtype-checkしません。

### ウォークスルー23――nested callのactive parameter

<!-- walkthrough -->

cursorが`outer(first, inner(a, b), thi|rd)`のvertical bar位置にあるとします。parenthesis stackは`outer(`、`inner(`の順にpushし、innerの`)`でpopするため、outerのopenが残ります。そこからcursorまでのcommaのうち、innerのdepth内のcommaは数えず、outer直下の二つを数えます。activeParameterは2です。ただし`"a,b"`が引数にあると、quoteを理解しないためcommaを誤計数します。

### DocumentSymbolとWorkspaceSymbol

document symbolはdocumentをparseし、Moduleが得られたときASTの主要declarationをhierarchyへ写像します。module header、effectsとoperations、active patterns、let/varのsimple variable pattern、const、functions、typesとsum variants、structとfields、enumとvariants、traitとitems、implとitems、extern、handler、conductor、nested module、macro、actor specを異なるLSP SymbolKindで表します。

`range`はdeclaration全体、`selectionRange`は原則として名前のspanです。childrenにfield、variant、trait method、impl member等を持たせます。implのnameは`impl Trait for Target`または`impl Target`をrenderし、namespace kindとします。source上の開始位置、名前の順にsortします。

workspace symbolはstoreの全open documentsをそれぞれparseし、parseに成功したModuleのdocument symbolsを再利用します。childrenを再帰的にflattenし、parent名をdotで結んだcontainerNameを作ります。queryがemptyなら全件、そうでなければcase-insensitive substringまたはfuzzy subsequenceに一致するnameを残します。fuzzyはqueryの各文字がcandidate中に順序通り現れるかだけを見ます。scoreやrankingはありません。URI、line、character、nameの順にsortし、200件にtruncateします。

workspaceと呼びますが、filesystem treeを走査したりpersistent indexを読んだりしません。未open fileはsymbol検索に出ません。その代わり、open documentの未保存変更は直ちに反映できます。parseはrequestごとに全documentで実行され、cacheはありません。document数やsource量が増えたときのcost modelはこのloopから読めます。

### semantic tokensはline scannerで作る

semantic token builderはparser ASTではなく、各行のASCII identifier wordsをscanします。Reml keyword listにあるwordはtoken type 0です。そのkeywordがdeclaration keywordならcontextを一時保持し、次のwordをfunction、variable、typeのいずれかとし、declaration modifier bit 1を付けます。`fn`の次はfunction、`let/var/const`の次はvariable、`type/struct/enum/trait`の次はtypeです。

raw tokenはline、UTF-16 start、length、token type index、modifier bitsetの五つ組です。startはbyte-to-UTF16変換しますが、lengthは`word.len()`のbyte数です。ただしscanner対象のwordがASCIIのみなので、現状はbyte lengthとUTF-16 lengthが等しくなります。その後LSPのdelta encodingに変換します。前のtokenと同じ行ならstartの差、新しい行なら行頭からのstartを入れます。

scannerはcommentやstringを飛ばさないため、`"fn fake"`の`fn`やcomment内の`let`もkeyword tokenになり得ます。declaration contextは次のwordでtakeされるため、modifier、attribute、特殊構文が挟まると意図と異なる可能性があります。initialize legendと数値indexは同時に更新しなければ、clientが別のkindとして着色します。

### inlay hintは「推論結果」ではない

inlay hint builderもline scannerを使います。隣接するword pairの先頭が`let`, `var`, `const`なら、次のwordを名前とみなします。名前と`=`の間にcolonがなく、後続textに`=`があれば、名前の直後に`: inferred`というkind 1のhintを出します。initializerのtypeを推論して`i32`や`String`を表示するものではありません。annotationが省略されたら固定labelを置くsyntactic markerです。

request paramsにrangeが含まれても、`build_inlay_hint_response`はURIしか抽出せずdocument全体のhintsを返します。commentやstring中のword、pattern構造、modifierの間でfalse positive/negativeが起こり得ます。「inferred」という文字列からtype inference engineの出力と推定してはいけません。

```mermaid
flowchart LR
    T["open document text"] --> F["formatter"]
    T --> S["signature text scan + AST lookup"]
    T --> Y["AST document symbols"]
    T --> K["line scan semantic tokens"]
    T --> I["line scan inlay hints"]
```

### ウォークスルー24――`let name = 1`を三つの機能が読む

<!-- walkthrough -->

DocumentSymbolはparser ASTからsimple variable pattern `name`をVARIABLE kindで返します。SemanticTokensはline scannerで`let`をkeyword、次の`name`をdeclaration modifier付きvariableにします。InlayHintは`name`と`=`の間にcolonがないため、名前の後に`: inferred`を出します。同じ一行でも、AST、lexical scan、heuristic scanという異なる根拠から三つのUI要素が作られます。bugを調べるときは表示の見た目ではなく、この入力経路を分けます。

## 23. parser ASTからsyntax index入力へ――LSPと並ぶ別のadapter

<!-- book-anchor:parser-syntax-index-adapter -->

`parser/index_adapter.rs`はfrontendのModule ASTを`reml_syntax::index`の軽量DTOへ変換します。`reml_syntax`が`reml_frontend`に依存しない構造を保つため、frontend AST型を知るadapterはfrontend側に置かれます。symbol/dependencyの最終生成とline/column変換はsyntax crate側の`extract_project_items_from_ast`の責任であるとdoc commentに明記されています。

entry point `syntax_index_input_from_module(path, module)`はpath、module name、optional module span、imports、symbolsを持つ`SyntaxAstIndexInput`を作ります。module headerがあればpath renderの先頭`::`を除いた名前を使います。headerがなければinput path末尾の`.reml`を除き、slashをdotへ置換します。backslashは置換せず、`.reml`の除去も末尾に対するcase-sensitiveな一回だけです。

use treeはPathとBraceの二形状を再帰変換します。simple pathのtargetはqualified path、bindingはaliasがあればalias、なければpath末尾です。kindは`use`です。brace itemがglobならbase target、bindingはNone、kindは`glob`です。named itemはbaseとnameをdotで結び、aliasがあればbindingを差し替え、nested itemsをさらに追います。spanはaliasもしくはbinding名のspanをsyntaxのstart/endへそのまま移します。

symbolはtop-levelの`module.functions`と`module.decls`から集めます。functionはkind `fn`、namespace `value`です。constは`const`/`value`です。typeは`type`/`type`で、sum bodyのvariantを`variant`/`value`として追加します。traitは`trait`/`type`です。let/varはキーワードの違いを保持せず、両方ともkind `let`、namespace `value`にします。qualified nameは`{module_name}.{name}`、container nameはNoneです。

pattern bindingの抽出は深いです。variable、tuple、orの全variants、recordのexplicit valueまたはshorthand key、constructor args、guardのinner pattern、`name @ pattern`のnameとinner、slice elements、named rest、rangeのoptional endpoints、active patternのoptional argumentを再帰的に辿ります。literal、wildcard、regexはbindingを生みません。or-patternで同じ名が複数variantに出ても、adapter自身はdeduplicateしません。

```mermaid
flowchart LR
    A["frontend Module AST"] --> M["module identity"]
    A --> U["UseTree recursion"]
    A --> P["declarations + pattern bindings"]
    M --> I["SyntaxAstIndexInput"]
    U --> I
    P --> I
    I --> X["reml_syntax project extraction"]
```

### LSP symbolとsyntax indexを同一視しない

serverのWorkspaceSymbolはこのadapterを呼びません。open documentを直接parseし、server.rs内のより広いDocumentSymbol変換をflattenします。references/renameもadapterではなくtext scannerを使います。従ってsyntax indexがtype/value namespaceを持っていても、現在のLSP renameはそれを利用しません。

逆にadapterはsymbol種別が限定的で、struct、enum、impl、extern、effect、handler、conductor、macro、actor spec等の`DeclKind`はwildcardで無視されます。DocumentSymbolはそれらの多くを扱います。一方adapterのlet/varはrecursive patternから複数bindingを取れるが、serverの`symbol_from_decl`は`PatternKind::Var`のみです。両者はそれぞれ強い部分と抜けが異なります。

### ウォークスルー25――destructuring patternのindex

<!-- walkthrough -->

`let (head, [first, ..rest]) = value`をparseしたModuleをadapterへ渡します。tupleの第一elementから`head`、slice elementから`first`、named restから`rest`を得て、三つの`SyntaxAstSymbol`を作ります。全てkind `let`、namespace `value`で、qualified nameはmodule名付きです。同じsourceをLSP DocumentSymbolに渡すと、simple variable patternでないため、このlet declarationに対するsymbolは返されません。

## 24. テストから読み直す――contractの固定点と空白

sourceを読んだ後は、testを「正しさの証明」とひとくくりにせず、どのcontractを固定し、何を固定していないかを読みます。frame testはpayload read、initial EOF、missing Content-Length、write/read roundtripを覆います。duplicate length、invalid integer、invalid UTF-8 header、short payloadはerror variantとしてsourceにあるが、同じmoduleのunit testに専用caseがありません。これは実装されていないという意味ではなく、regressionを直接固定するfixtureを追加する余地があることを示します。

protocol testはrequest/notificationのuntagged deserialize、success responseにresultだけが出ること、constructorsがversionを入れることを見ます。wrong `jsonrpc` version、result/errorの両方、fractional/null ID等のnegative shapeはここでは固定していません。serde shapeとspec validationの境界をテスト追加時に決める必要があります。

session testはopen→range change→saveのversion/text/last_saved、UTF-16 columnを含むchange等を見ます。不正なUTF-16 range、存在しない行、始終端が逆転したrangeでは、変更バッチ全体を拒否して既存本文とversionを保つことも確認します。didChangeのversion逆行やskipを拒否しない現行動作、didSave unknown URI、didClose非対応も同様に、policyを変える前にcharacterization testを置くべき境界です。

serverの大きなtest moduleは、initializeから各featureまでstdio frameを通した応答を広く覆います。この種のtestはdispatch、params decode、document store、parser、projection、frame writeを一本で通るため、結合の退行に強いです。一方、failure時にどの層が原因か切り分けるには、frame/protocol/session/helperの小さなunit testと組み合わせる必要があります。

### ウォークスルー26――stdio testを一行ずつ読む

<!-- walkthrough -->

initialize testはrequest JSON byte列を作り、productionの`write_lsp_frame`でinput bufferへframe化します。Cursor readerとVec writerで`run_stdio_server`を最後まで走らせ、outputを再び`read_lsp_frame`で一frame取ります。`JsonRpcResponse`へdecodeし、ID、errorがNoneであること、capabilitiesの特定keyをassertします。これによりframe長、JSON shape、dispatch arm、capability declarationを一度に確認できます。ただしclientが実際にcapabilityに従ってrequestを構成できるか、UTF-16表示が正しいかまでは証明しません。

### 変更時の最小検証行列

diagnostic modelを変えたらbuilder、filter、JSON roundtrip、CLI/LSP regressionを通します。LineIndexやprimary projectionを変えたらASCIIだけでなく、日本語、combining sequence、emoji、CRLFを含むfixtureでJSONとLSP rangeを比較します。DocumentStoreを変えたらfull change、複数incremental changes、UTF-16、invalid range、unknown URI、saveを分けて確認します。

feature helperを変えたら、そのfeature response testだけでなくpublishDiagnosticsがdidChange後のtext/versionを見ていることも確認します。semantic token legendを変えたらinitialize responseとencoded token type indexの両方を変えます。syntax index adapterを変えたらimportのtarget/binding/alias、symbol kind/namespace、nested pattern、headerなしpathを固定します。

```mermaid
flowchart TD
    C["change"] --> U["small unit tests"]
    C --> S["stdio server regression"]
    C --> N["non-ASCII position fixtures"]
    C --> K["contract/schema snapshots"]
    U --> J["behavior judgment"]
    S --> J
    N --> J
    K --> J
```

テストがpassしたという事実は、そのtestが質問したcontractに実装が答えたことを示します。質問していないUTF-16経路、scope identity、disk workspace、malformed lifecycleまで自動的に正しいことにはなりません。完全解説では、greenな数だけでなく、何を測り何が未測定かまで言語化します。

## 25. 終端間ケーススタディ――一文字の誤りがeditorのquick fixになるまで

ここまでは層ごとにsourceを読んできました。今度は一つのinputを固定し、lexer/parser以後のdiagnostic経路を終端間で追います。sourceは次のようにfunction callの閉じ括弧を落としたものとします。

```reml
module demo.main

fn main() {
  print(add(1, 2;
}
```

parserがsemicolon前後で`)`を期待してrecoveryしたとします。まずparserは単なるerror stringではなく、code、severity、domain、span、expected tokens、recoverabilityを持つdiagnosticを組み立てます。expected alternativeの`)`はstructured kind/labelになり、humanized summaryはreader向けのmessageに利用できます。recoveryに成功してASTの続きをparseできても、diagnostic自体が消えるわけではありません。

DiagnosticBuilderへpushすると、必須classificationが検証されます。IDがnilならUUIDを割り当て、primary spanをkeyにparse expected indexを更新します。同じspanに別ruleからのexpected diagnosticが既にあれば、alternativesを統合して同位置のmessage数を抑えます。この時点で「括弧がない」という事実は、表示文字列より豊かなrecordとして保持されます。

interactive LSPのdidOpen経路なら、serverは通知paramsを`DidOpenTextDocumentParams`へdeserializeし、DocumentStoreへURI、language ID、version、このtextをinsertします。その直後storeからOpenDocumentを借り、default RunConfigで再parseします。parserが元のdiagnosticを作った後、server converterがdomain/span/timestamp/extension/recover/expectedを補い、common JSON builderへ渡します。

common JSONにはmessageだけでなく、primary、location、structured expected、notes、hints、fixits、extensions等が入ります。LineIndexはsemicolon位置のbyte offsetからline/byte-columnを作ります。sourceがASCIIだけなら、このcolumnは後のLSP UTF-16 columnと偶然一致します。`build_lsp_publish_diagnostics`はseverityを数値へ変換し、primaryから0-based rangeを作り、code/message/sourceとdataを持つLSP Diagnosticにします。

publishDiagnostics notificationはversionとURIを付けてValueになり、server loopがJSON byteにserializeします。frame writerがpayload byte lengthをContent-Lengthへ入れ、header、空行、payloadをwriterへ書いてflushします。editorはこの通知を受け、rangeにred underline、messageにproblem textを表示できます。

次にuserがその範囲でcode actionを開きます。requestはIDを持つのでnotificationではなくJsonRpcRequestにdecodeされます。dispatchが`textDocument/codeAction`を選び、URIから同じOpenDocumentを取ります。serverは再びparser diagnosticsを作り、request rangeとdiagnostic rangeが交差するかを確かめます。structured expectedから`)`を取り、filterを通し、primary startのzero-length insert editを作ります。

responseのresultには`Insert ')'`というtitle、kind `quickfix`、URIごとのWorkspaceEditが入ります。serverはこのeditを適用しません。editorがuserの選択後にtextを更新し、その結果をdidChangeでserverへ返します。DocumentStoreはUTF-16 rangeをUTF-8 byte rangeへ変換して`)`を挿入し、versionを更新します。その後の再parseで該当diagnosticが消え、空または残りのdiagnosticsをpublishします。

```mermaid
sequenceDiagram
    participant E as Editor
    participant F as Frame/JSON-RPC
    participant S as Server/Store
    participant P as Parser/Diagnostic
    participant O as Output projection
    E->>F: didOpen(version 1, broken text)
    F->>S: typed notification
    S->>P: parse memory text
    P->>O: FrontendDiagnostic + expected ')'
    O-->>E: publishDiagnostics
    E->>F: codeAction(range)
    F->>S: typed request
    S->>P: reparse and inspect expected
    S-->>E: WorkspaceEdit: insert ')'
    E->>F: didChange(version 2)
    F->>S: UTF-16 edit -> UTF-8 text
    S->>P: reparse corrected text
    P->>O: diagnostic removed
    O-->>E: publishDiagnostics(version 2)
```

この一往復で同じdocumentが最低三回parseされます。didOpenのpublish、codeActionの候補構築、didChange後のpublishです。diagnostic cacheやincremental parseはありません。現実のUXを調べるには、一回のparser速度だけでなく、一user actionが何回parseを引き起こすかを数える必要があります。

### ウォークスルー27――quick fix後もerrorが残る場合

<!-- walkthrough -->

`)`を挿入するだけで括弧の対応が直らないsourceを考えます。expected alternativeはparserがその地点で受理できたtokenを表すが、program全体の正しいrepairを証明しません。editorがeditを適用しdidChangeすると、parserは次の不整合を新しいdiagnosticとしてpublishします。quick fixの成否は「diagnostic数が0になるか」ではなく、意図した構文に近づいたかでuserが判断します。

## 26. diagnostic contractの設計判断――なぜfieldが多いのか

FrontendDiagnosticを見て「message、span、severityの三つで足りる」と考えると、後続consumerの要求を見落とします。human rendererは読者に短く伝えることを、JSON consumerは機械判定を行うことを求めます。IDEはrangeをhighlightしてquick fixを適用すること、audit consumerは実行条件とpolicyを追跡すること、localization consumerはmessage keyとargsから別言語を再構成することを求めます。一つのrecordがこれらの共通原本になります。

identityとclassificationを分けると、UUIDはその発生instanceを指し、code/domain/severityは発生種別を指します。同じcodeが一回の実行で三回発生すれば、codeは同一でIDは異なります。これにより、consumerはcodeでgroupingし、IDで個別に選択できます。representative codeとcodes配列の両方を持つのは、一件に複数の関連codeを統合する余地を保ちつつ、従来のconsumerが一つのcodeを読めるようにするためです。

primary spanと`has_primary_span`の二重表現は、defaultの0..0と「本当にsource先頭のzero-length spanを指している場合」を区別するためのものです。RustのSpanだけでoptionalを表さずflagを持つ構造のため、fieldを直接clone/serializeするcodeはflagの意味も必ず引き継ぎます。serverがspanのない状態で0..0をsetすると、以後は「有効なsource先頭」として処理されます。これはfallback policyがmodel semanticsを変える例です。

secondary span、span trace、notesは似ていますが、責務が異なります。secondaryは別のsource locationとlabelの組、traceはmacro expansionなどの経路を追う構造、noteは位置情報を持たない追加説明です。これらすべてを改行を含む文字列としてmessageに埋め込むと、IDEが別のlocationをclickableにしたり、rendererがtraceをfoldしたりできません。

hintとfix-itの区別も同じです。hintは「このように考えるとよい」という説明にとどまる可能性があります。一方、fix-itはInsert/Replace/Deleteとspan/textによる編集操作です。structured actionを持つhintもあるため境界は完全に排他的ではありませんが、consumerは「読む」と「適用する」という異なるUXに写像できます。

expected tokensをstructuredにすると、human rendererは「`)`またはidentifierを期待」と出力でき、completionはkeyword/class/tokenをkind付きitemへ変換でき、code actionは安全な短いliteral labelだけを挿入できます。もとのparserが作った意味を一度文字列にflattenすると、後段は文言を再parseするしかありません。structured fieldは後段の推測を減らします。

audit metadata、audit envelope、extensionsは、core schemaを不安定化せずに運用情報を足すための層です。しかしextensionが便利だからといって、すべてを名前なしJSONへ入れるとconsumerが依存できません。`diagnostic.v2`や`recover`のようにkeyと内部shapeをcontractとして記録し、既存keyを上書きするか`or_insert`するかもpolicyとして選びます。

### ウォークスルー28――新しいdiagnostic fieldを足す前に

<!-- walkthrough -->

suppression reasonを記録したいとします。まず、それが全diagnostic consumerに必要なcore classificationなのか、特定policyだけのextensionなのかを決めます。次にmodel、builder/default、JSON builder、schema fixture、CLI envelope、human/LSP projection、roundtrip testを検索します。fieldをstructに足すだけではJSON consumerに届かず、JSONに足すだけではhuman consumerに届きません。「どのconsumerが何に使うか」を先に書き出すと、fieldの置き場所を判断しやすくなります。

### 原因を構造で残す

原因が一つなら、利用者が最初に直すprimary diagnosticを一件に絞ります。sum constructorのpayloadの個数違いでは`type.sum.constructor_arity_mismatch`を、return branchの衝突では`language.inference.return_conflict`をprimaryにし、同じ原因から派生した一般的な`type.mismatch`を重ねません。抑制は単なる件数削減ではなく、因果の重複を除く処理です。

trait解決では候補なし、複数候補、同一identityの重複をstable codeで分けます。`extensions`の`trait_requirement`、`trait_candidates`、`trait_cause`は、rendererがmessageを再解析せずhuman note、machine action、telemetryへ投影するための構造です。impl宣言の契約不適合とcall-siteのmissing witnessも別の修正行動として扱います。

`?`のpropagate違反も`extensions["type.propagate"]`へoperand、必要なcontainer/error、実際のreturn/error、boundaryを保持します。effect metadata違反は既存`extensions["effects"]`へdeclarationとprovenanceをmergeし、stage traceやcapability列を上書きしません。新しい診断情報を足すときは、既存extensionの所有権とmerge policyまで契約に含めます。

## 27. consumerごとの情報予算――すべてを表示しない理由

diagnostic modelが豊かであることと、各outputがそのfieldをすべて表面へ出すことは別です。human terminalでは一瞬で読み取れる必要があり、errorが百件あるときに一件ごとのaudit JSONを展開すると核心が埋もれてしまいます。machine JSONは人間の視認性よりlosslessな再利用を優先できます。LSPは、clientのstandard UIに合わせるtop-levelと、Reml固有情報を保つdataを分けます。

Human rendererの現在のpolicyでは、severity、message、primary location、code、localization labelを中心に表示し、最後にsummaryを出します。secondary、notes、fixitsがmodelにあっても、すべてを表示するわけではありません。これを「診断が情報を持っていない」と誤読すると、parserへ同じ文言を追加して重複させてしまいます。表示が足りないなら、まずJSON原本に情報があるかを確かめたうえで、renderer policyを変更します。

JSON envelopeはdiagnosticsにrun ID、command、phase、summary、exit、artifact、stats、DSL embeddingsなどの実行文脈を付けます。一つのdiagnosticだけをfileへ保存するより、どのinputをどのcommand/phaseで処理し、何件出てどのexitになったかを再構成しやすいです。一方、timestamp、UUID、environment由来のformatter contextが含まれると、byte-for-byte deterministicにはなりません。そのため、snapshot testでは可変fieldを固定するか正規化します。

LSP diagnosticはtop-levelの`range`, `severity`, `code`, `source`, `message`でstandard clientに表示可能にし、`data`に元のdiagnostic、structured hints、docs/catalog/localizationなどを持ちます。clientがdataを知らなくても基本表示はでき、Reml extensionがそれを知っていれば詳細へ展開できます。standard fieldへReml固有のnested objectを無理に入れないことで、互換性を保ちます。

CLIの`--output lsp`とinteractive serverは同じprojection helperを使いますが、transportとsession semanticsが異なります。CLIはstdoutへpublishDiagnostics JSON lineとlogMessage JSON lineを出力し、Content-Lengthを付けません。versionも1に固定されます。一方、interactive serverはrequest/notificationを受け、document versionを追跡し、各JSONをframeに入れます。shell pipeline向けのLSP-shaped outputと、editor protocolとしてのLSP serverは、同じmethod名が出ても交換可能ではありません。

LSP deriveはさらに別系統で、runtime DeriveModelが必要です。diagnostic envelopeの別rendererではありません。OutputFormat enumに並ぶことで「同じdataの四表現」と思いやすいですが、sourceを追えばinput modelが異なることがわかります。enum variantの並びより、emit functionの引数とerror conditionが真のcontractを示します。

```mermaid
flowchart TD
    M["rich diagnostic model"] --> H["Human: 読むための選択"]
    M --> J["JSON: 実行文脈付き保存"]
    M --> L["LSP Diagnostic: standard + data"]
    D["DeriveModel"] --> LD["LSP derive envelope"]
```

### ウォークスルー29――「hintがterminalに出ない」を調べる

<!-- walkthrough -->

まずparser直後のFrontendDiagnosticにhintがあるかをtest/debug outputで確かめます。次にcommon JSONのhints/structured hintに残っているか、CLI envelopeで欠落していないかを確認します。JSONにはありHumanにはないなら、問題はrenderer policyにあります。ここでparser messageにhintを連結するとJSON/LSPで重複します。Human rendererでnotes/hintsの表示順、件数上限、indentationを設計し、snapshotを更新するのが局所的な修正です。

## 28. cost、同期性、失敗境界――小さいserverの運用特性

`run_stdio_server` にはasync runtime、thread pool、channelはありません。readerから1つのframeを読み、decodeし、featureを完了し、outboundをwrite/flushしてから次のframeを読みます。この単純さによってstateの排他制御が不要になり、DocumentStoreを通常のHashMapとして扱えます。応答順序も入力順序どおりに決まり、raceの分析も小さく済みます。

その代わり、重いrequestが次のmessageをblockします。workspace/symbolはopen documentすべてをrequestごとにparseします。references/renameはすべてのtextを行とword単位でscanします。didChangeは更新後に即座にparseし、publishDiagnosticsを構築します。userが高速に入力し、clientが毎keystrokeでdidChangeを送ると、serverはすべてのintermediate versionを順番にparseします。queueにnewer versionがあるときにold workをcancelする機構はありません。

completion、hover、codeAction、refreshDiagnosticsもそれぞれ独立にparserを走らせます。DocumentStoreがASTやdiagnosticをversion付きでcacheしないため、直前のdidChangeでparseした結果を次のrequestが再利用しません。cacheの追加は単なる速度改善に見えますが、URIとversionをkeyにし、RunConfig/ParserOptionsの差、diagnostic timestamp、nil run ID、source textの所有権をどう扱うかがcontractになります。

frame readerはContent-Lengthとして読んだ`usize`分のvectorをただちに確保します。maximum frame sizeのpolicyはありません。stdio peerが信頼できるlocal editorだけという前提なら簡潔ですが、untrusted transportに転用すると過大なlengthによるmemory pressureを招きます。このserverをTCPに繋ぐ、web serviceから公開するなどの変更は、transport typeの差し替えだけでなく入力信頼境界の変更です。maximum header bytes、maximum payload、timeout、cancellation、authenticationを再設計します。

DocumentStoreも保持するdocument数やtext sizeに上限がなく、didCloseでentryを除きません。long-lived sessionで多数のfileを開閉するとstoreのentryは増え続けます。workspace symbolやrenameの走査対象も増えます。didClose supportは単にHashMap::removeを足すだけでなく、initializeのopenClose declarationと現在の非対応状態との不整合を解消する変更です。close時にempty diagnosticsをpublishするか、unsaved状態を捨てるかも決めます。

failureは層によってsessionへの影響が異なります。frame I/Oとresponse encode/writeは`LspServerError`となりserver loopからreturnします。不正なJSON payloadはparse-error responseを返して次のframeへ進みます。不正なrequest paramsは多くのfeatureでnull/empty successとなりsessionは続きます。unknown requestはmethod-not-found responseで続き、unknown notificationは無視して続きます。invalid incremental rangeはserverを止めず、変更バッチを拒否してdocumentを以前の状態に保ちます。「不正入力」が一つのpolicyで扱われるわけではありません。

```mermaid
flowchart TD
    I["input anomaly"] --> F{"layer"}
    F -->|frame / JSON| STOP["server returns error"]
    F -->|unknown request| RESP["-32601 and continue"]
    F -->|many invalid params| EMPTY["null/empty and continue"]
    F -->|bad edit range| REPL["replace full text and continue"]
    F -->|unknown notification| IGN["ignore and continue"]
```

このpolicyのばらつきは必ずしも誤りではありません。interactive featureでparamsが一時的に取れないとき、毎回error popupを出すより候補なしで継続する方がUX上良い場合があります。executeCommandはuser actionの成否を明確に返すため、invalid paramsが適切です。重要なのは、各分岐を意図的なpolicyとしてtest/documentationに固定することです。

### ウォークスルー30――大きなworkspaceで何が繰り返されるか

<!-- walkthrough -->

100個のopen documentがあるsessionでworkspace/symbolを要求します。store iteratorはURI順に100件を列挙し、各textに対してParserDriverを実行し、AST symbolを生成してflatten/filterします。結果は200件にtruncateされますが、truncate前のparseとsymbol構築は100 filesすべてで行われます。queryが非常に狭く結果が1件でもparse costは減りません。次の同じrequestでも再parseします。改善を測るならresult countだけでなく、parse回数、total source bytes、latency percentileを計測します。

## 29. 変更レシピ――機能を足すときのsource map

### 新しいLSP requestを足す

例として`textDocument/prepareRename`を足すとします。まずinitialize capabilitiesのrenameProviderをbooleanからprepare supportを持つobjectへ変えるか、現行clientとの互換性を調べます。session.rsにparams typeを足すか、既存のRenameParamsの一部を共用します。server dispatchにrequest armを足し、build functionでmissing/invalid params、unknown document、identifierなし、keyword、rangeの各policyを決めます。

現在のrenameと同じ`extract_identifier_at_position`を使えばASCII limitationも引き継ぎます。それを解消するなら、prepareRenameだけを新しいscannerにするのではなく、definition/references/rename/signature/semantic tokenのidentifier contractを共通化する別の変更として切ります。response rangeはLSP UTF-16で表す必要があるため、byte-to-UTF16 helperを使います。stdio integration testでinitialize capabilityとrequest responseの両方を固定します。

dispatchのarmを足すだけでは完了しません。method not foundが返らないこと、IDを保つこと、paramsがないときのsemantics、shutdown前後の状態policy、non-ASCII range、open documentなし、malformed JSONというprotocolの外縁を一つずつ言語化します。LSP機能は1つのhelperではなく、capability、typed params、dispatch、state、position、response、testの縦断切片です。

### 新しいdiagnostic output fieldをLSP dataへ出す

まずFrontendDiagnosticに既にfieldがあるか、common JSON builderが出しているかを確かめます。LSP conversionの`convert_to_lsp_diagnostic`はinput diagnosticをcloneし、catalog metadataをprojectします。そのdataに元のdiagnosticのcloneが残るなら、Reml-aware clientはそこから新しいfieldを読める可能性があります。それでもdedicatedな`data.foo`が必要かは、client contractとpayload duplicationを比較して決めます。

top-levelのLSP Diagnosticのstandard fieldに対応する情報なら、LSPが期待するshapeと型に合わせます。Reml固有のfieldをtop-levelに足すとgeneric clientが無視するだけの場合もありますが、schema validatorやstrict clientとの関係を考え、dataに隔離します。CLIの`--output lsp`とinteractive serverがhelperを共用するため、両方のsnapshot/regressionを確認します。

### UTF-16 rangeを一本化する

修正の起点はSpanとsourceからLSP Rangeを作る共通helperです。Span start/endはUTF-8 byte offsetなので、source boundaryへclampするだけでなくUTF-8 char boundaryを確保します。各offsetについてline startを求め、line幅ではなくline startからoffsetまでのUTF-16 unitsを数えます。newlineはline番号に吸収し、characterには含めません。CRLFをどう数えるかはDocumentStoreのconverter/full rangeと合わせます。

common diagnostic JSONの`primary.start_col`をbyte columnのまま保つなら、LSP projectionはprimaryだけからUTF-16へ再構成できません。source textとraw byte spanをprojectionへ渡すか、common JSONにbyte offset/UTF-16 columnの別fieldを持たせるか、serverで直接FrontendDiagnosticからLSPへ変換するかという設計選択が生じます。LineIndexのcolumn semanticsを黙って変えるとJSON consumerのcontractを壊します。

必要なtestはASCII、BMP日本語、supplementary-plane emoji、combining mark、multi-line、empty span、line end、out-of-range span、CRLFです。diagnostic publish、hover range、codeAction intersection/insert、definition、DocumentSymbol/WorkspaceSymbol、includeDeclaration=falseのreference除外を同じfixtureで見ます。1つのhelperを直しても、独自にprimary JSONからrangeを作るcode action/hover経路が残ればbugは残ります。

### semantic tokenをASTへ移行する

現行のline scannerは速く単純ですが、comment/stringを識別せず、declarationの次のwordというheuristicです。lexer tokenを使うだけでcomment/stringの分離とkeyword rangeは改善できますが、function declarationかfunction callか、type名かvalue名かを正確に分けるにはAST/name resolutionが必要になります。「ASTへ移行」を一段階と考えず、lexer-based lexical tokens、AST declaration/use、resolved semantic identityの三段階に分けます。

LSP semantic tokenはrelative encodingなので、raw tokensをsource orderにsortしてからdelta化します。AST visitorの走査順が必ずsource orderとは限りません。overlapやduplicate span、zero-length、multi-line tokenをどうするかも決めます。initialize legendのindexとraw token typeの数値を同じmoduleのconstant/tableから生成すれば、手動のずれを減らせます。

### ウォークスルー31――didCloseを完成させるchecklist

<!-- walkthrough -->

session.rsに`DidCloseTextDocumentParams`を足し、DocumentStoreにremoveまたはclose methodを足します。server dispatchにnotification armを足し、params decode成功時にentryを除きます。close後にworkspace symbol/references/renameがそのfileを走査しないことを確かめます。client上の既存diagnosticをclearするならempty diagnosticsとURIをpublishします。unknown URIのcloseをidempotentにするかも固定します。stdio testでopen→close→workspace symbol、open→error publish→close→empty publishを通します。initializeは既に`openClose: true`なので、この変更はcapabilityと実装を一致させます。

## 30. 症状から追うデバッグ手帳

### diagnosticの文言が期待と違う

最初にcodeとdomainを確認します。表示文言がmessage catalog由来か、parserが直接構築したものか、config typed constructorによるものかで修正箇所が変わります。catalogならpattern registryかlanguage registryかを`find_message`の探索順に従って見ます。同じkeyが両registryにあるならpattern側が先に見つかります。文言をlanguage側だけ変えても表示が変わらないときは重複keyを検索します。

message本文は正しく、localization labelがない場合、top-level `message_key`/locale argsとnested expectedを別々に見ます。LocalizationKeyはtop-level keyを優先し、ないときだけexpected keyへfallbackします。localeはexpectedからfallbackしません。「message keyが取れたからlocaleも同じobjectから取る」という対称的なalgorithmではありません。JSONの実objectを見ずにdisplay labelだけから推定しません。

catalog default messageとdiagnostic actual messageも分けます。CLI envelope/project conversionはcode/domainからcatalogをresolveし、default_messageをmetadataとして足しますが、actual messageをdefaultで上書きするわけではありません。LSP dataにcatalog messageとactual messageの両方があるとき、clientがどちらを表示したかも調べます。

### diagnosticが二件出る、または一件に潰れる

同じprimary spanかをまず数値で比較します。DiagnosticBuilderのparse expected indexはspanをkeyにするため、message/codeが異なっても同位置のexpected diagnosticは統合/置換対象になります。`merge_parse_expected`の設定名だけを見てfalseならduplicateを保つと推定せず、pushの二つの分岐を追います。現行実装ではfalseでもsame-spanを置き換える経路があります。

二件出る場合はspanの一byte差、spanなしflag、recovery後のcursor position、Unicode refinementを見ます。見た目で同じ文字を指しても、一方がzero-length insertion point、一方がtoken全体ならspan keyは異なります。Unicode diagnosticが一書記素にrefineした後と前でも違います。JSONのline/columnだけでなくraw start/endをデバッガで見ます。

### underlineやcode actionが右にずれる

再現sourceからASCII以外の先行文字を取り除いてずれが消えるかを見ます。消えるならbyte/UTF-16 contractの可能性が高いです。common JSONのprimary column、LSPのcharacter、source行先頭からspanまでのUTF-8 bytes、Unicode scalar values、UTF-16 unitsを並べます。emojiではbyte 4/UTF-16 2、BMP日本語ではbyte 3/UTF-16 1、combining sequenceでは見た目1 graphemeに複数code pointという差が出ます。

publishDiagnosticsだけずれるなら`lsp_range_from_primary`経路、definition/document symbolもずれるなら`span_to_lsp_range`経路、referencesは正しいなら`byte_column_to_utf16_column`が比較対象になります。didChangeの挿入位置がずれるならsession.rs/server.rsの`lsp_position_to_byte_offset`を見ます。同じ症状名でもinboundとoutboundは逆変換なので、調べるhelperが異なります。

code actionだけ出ないなら、diagnostic rangeとrequest rangeのintersectionを数値で見ます。expected alternativeがあるか、label filterにより`identifier`/`expression`、空白あり、24文字超で落ちていないか、一diagnosticの5件上限、全体20件上限でtruncateされていないかを順に見ます。

### didChangeを送ってもdocumentが更新されない

DocumentStoreのinvalid-range拒否を疑います。受信paramsのline/character、server更新前text、UTF-16-to-byte conversionのstart/endを記録します。lineが範囲外、columnが行末超え、surrogate pairの中間、start > endのいずれかでNoneになり得ます。Noneなら変更バッチ全体を拒否するため、挿入文字が`)`一つでもdocument本文とversionは以前のままです。clientとserverのtext version不一致は位置ずれの原因になり得ますが、versionの単調性自体は別のpolicyです。

clientが送る`rangeLength`は現行実装で検証しません。rangeとlengthの不一致からserverが検知することはできません。document versionも単調増加を検証せず通知値で上書きします。ログを足すならsource全文を出してsecretを漏らすのではなく、URI、version、text byte length、range、conversion result、change byte lengthを出します。

### hover/completionの内容がcursorと無関係

hoverはdiagnostic rangesを順に見ますが、一致がないと先頭diagnosticをrangeなしで返します。従ってdocumentのどこにcursorを置いても同じerrorがhoverするなら、fallbackの仕様通りです。これを変えるなら、range matchなしはnullにするか、nearest diagnosticを返すか、symbol hoverへfallbackするかをUX policyとして決めます。

completionのexpected alternativesはdiagnostic rangeやcursorでfilterしません。documentの別のerrorが期待するkeywordが候補に出るのは現行algorithmの直接的結果です。std.math candidatesだけが出る、または出ないときはcursor直前prefixの抽出を見ます。qualified pathに使えるのはASCII alphanumeric/underscore/dotで、Stable entryだけがcanonical member prefixに一致します。

### renameがcommentや別scopeを変える

sourceのname resolutionを調べる前に、`build_identifier_reference_locations`がtext scannerであることを確認します。`scan_identifier_words`はquote/comment stateを持たず、ASCII wordを全て返します。renameはこのlocationsをそのままWorkspaceEditにします。何故commentが変わったかは「ASTがcommentをsymbolと判定した」からではなく、ASTを通っていないからです。

definitionが正しい場所へ飛ぶからrenameもsemanticだと推定してはいけません。definitionはcurrent Module ASTの`find_definition_span`を使う別経路です。feature名が関連していてもimplementation serviceは共通ではありません。安全に改良するならrenameにconfirmationを足すだけでなく、reference identityをname-resolution済みindexへ結びます。

```mermaid
flowchart LR
    SYM["observed symptom"] --> SHAPE["wire/JSON shape"]
    SHAPE --> STATE["store + version"]
    STATE --> MODEL["diagnostic/AST model"]
    MODEL --> PROJ["renderer / LSP projection"]
    PROJ --> UI["client behavior"]
```

### ウォークスルー32――ログを層の間に置く

<!-- walkthrough -->

didChange後にquick fixが出ない症状を調べます。入力frameのpayload length/method/version、DocumentStore更新後text length/version、parser diagnostic数/code/raw span、common JSON primary/expected、LSP range、codeAction request range/intersection、filter後insert labelsの順に記録します。これで「diagnosticが作られない」「JSONでexpectedが消える」「rangeが交差しない」「label filterで落ちる」を分けられます。最終responseだけをprintしても欠落がどこで起きたかは分かりません。

## 31. fileとsymbolの読解地図

V05のsourceは一枚岩ではありません。読み始める場所を症状に応じて選ぶと、server.rsの大きさに圧倒されにくいです。diagnosticの情報保有ならmodel、構築ならbuilder、期待tokenのrecovery semanticsならrecover、件数制御ならfilter、JSON locationならjson、Unicode highlightならunicode、運用記録ならaudit/formatterから入ります。

message directoryではconfig/language/patternがregistry/constructorを分け、facadeがconsumer用APIを束ねます。実際のdiagnostic codeを検索し、そのconstructorがmessage catalogを使うか直接messageを入れるかを見ます。registryにentryを足しても、callerがそのkeyを参照しなければ何も変わりません。逆にcallerがliteral messageを入れるならcatalogのdocumentation metadataとactual wordingが分離し得ます。

outputは`output/cli.rs`が大きいですが、読み方は入力model→envelope constructor→format dispatch→individual renderer→helperの順です。いきなり`emit_lsp_output`だけ読むと、catalog metadataがいつ入ったか、diagnosticsがどこでcloneされたかを見落とします。`CliDiagnosticEnvelope::new`が単なるfield assignmentでなくprojection/enrichmentをすることが要点です。localizationは隣のsmall moduleですが、humanとLSP dataの両方に波及します。

LSPは次の順で読むとよいです。

1. `frame.rs`でbyte boundaryとEOF/errorを理解する。
2. `protocol.rs`でrequest/notification/responseのshapeとIDを理解する。
3. `session.rs`でparams types、Position semantics、DocumentStore更新を理解する。
4. `server.rs` の`run_stdio_server`と`dispatch_message`で統合点を見る。
5. 対象featureの`build_*_response`を読み、そこからhelperへ降りる。
6. server testでwire上のcontractを照合する。

server.rsを上から下まで一度に記憶する必要はありません。dispatchはmethod名からbuilderへのindexとして使えます。builderはparamsをdecodeし、storeからdocumentを取り、実質algorithm helperを呼びます。そのhelperがAST、diagnostic JSON、text scanのどれを使うかに印をつけると、featureの信頼境界が見えます。

```mermaid
flowchart TD
    Q{"question"} -->|wireが壊れる| F["frame.rs / protocol.rs"]
    Q -->|textが古い・壊れる| S["session.rs"]
    Q -->|method応答| D["server dispatch + builder"]
    Q -->|diagnosticの意味| G["diagnostic/*"]
    Q -->|CLI/JSON/LSP表示| O["output/*"]
    Q -->|project index| A["parser/index_adapter.rs"]
```

syntax index adapterはLSP directoryの外にあります。workspace symbolでproject-wide behaviorを改善したいとき、adapterが存在するからserverが既に使っていると思い込みません。call-siteを`rg syntax_index_input_from_module`で確かめます。共通化は「似たDTOがある」ことではなく、実際のcall graphが結ばれていることで判定します。

### ウォークスルー33――「workspace symbolにstructが出ない」

<!-- walkthrough -->

まずdocumentSymbol requestで同じstructが出るかを見ます。出るならAST parseと`symbol_from_struct_decl`は動いています。workspace symbolはopen documentsだけを対象にするため、そのURIがDocumentStoreにあるか、parse_result.valueがSomeかを見ます。queryのsubstring/fuzzy match、flatten時のselectionRange、200件truncateも見ます。parser/index_adapterのstruct非対応はこのLSP経路には直接関係しません。似た名前のindex機能へ飛ぶ前にcall graphを固定します。

## 32. ソースリーディング演習――答えを実装から導く

この節の目的はAPI名の暗記ではありません。症状からentry pointを選び、型、分岐、変換、testを根拠に現行動作を説明する練習です。各問はまずsourceを開いて自分の答えを書き、その後に解説と照合してほしいです。

### 演習1――Content-Lengthは何を数えるか

次のpayloadには日本語が含まれます。headerに入れるlengthはRustの`chars().count()`、grapheme count、UTF-16 units、UTF-8 bytesのどれでしょうか。また、lengthより1 byte短いpayloadしかreaderにないときは何が返るでしょうか。

```json
{"jsonrpc":"2.0","method":"window/logMessage","params":{"message":"構文エラー"}}
```

解説: `write_lsp_frame` は`payload.len()`を使うのでUTF-8 byte数です。readerもその数だけ`Vec<u8>`を作り`read_exact`します。本文が短いと`std::io::ErrorKind::UnexpectedEof`由来の`LspFrameReadError::Io`になります。frame moduleはpayloadをUTF-8 JSONとして解釈しません。JSON decodeはserver loopの次の層です。

### 演習2――notificationにIDを付ける

`textDocument/didOpen`に`id: 9`を追加したJSONをserverへ送ります。documentはstoreに入るでしょうか。publishDiagnosticsは返るでしょうか。それ以外のresponseはあるでしょうか。

解説: untagged `JsonRpcMessage`はIDのあるshapeをJsonRpcRequestとしてdecodeします。dispatchのdidOpen armはNotificationにしかありません。Requestのmethod別armにdidOpenがないためunknown requestのarmに進み、ID 9のmethod-not-found errorを返します。storeは更新されずpublishDiagnosticsも出ません。method stringだけではなくmessage variantがmatchの一部です。

### 演習3――severityのないJSONをfilterする

severity fieldのないdiagnostic JSONにminimum severity Warningのfilterを適用すると残るでしょうか。severityがunknown stringのときはどうでしょうか。includeにcodeがあり、excludeにも同じcodeがあるときはどうでしょうか。

解説: JSON severityがmissingまたはknown labelでない場合、filterはError相当にfallbackします。ErrorはWarning minimumを満たすため残ります。include/excludeはcodeだけでなくcandidate fieldsを照合しますが、同じcandidateが両方にあればexcludeが優先されて除外されます。filterはFrontendDiagnosticではなくJSON projectionに対して動くことも答えに含めます。

### 演習4――same-span mergeの予測

同じspanに期待keyword `fn`と期待token `}`の2件のdiagnosticをpushします。最終diagnostic数、alternatives順、humanizedの再構成について説明してください。また、`merge_parse_expected=false`にしたら2件保持されると言い切れるでしょうか。

解説: builderのsame-span indexが既存diagnosticを見つけ、structured expectedをcollectorに集めてnormalizeする経路なら一件になります。priorityによりkeywordがtokenより前に並びます。FrontendDiagnostic mergeはcollectorからsummaryを再構成するためalternativesとhumanizedを対応させます。一方`ExpectedTokensSummary::merge_with`の一般method単体は常にhumanizedを再計算するとは限りません。`merge_parse_expected=false`でもpushの別分岐がsame-spanを置き換えるため、二件保持とは言い切れません。option名ではなくcontrol flowを読みます。

### 演習5――不正なUTF-16 edit

textが`🌱x`、range start/endともline 0 character 1で、change textが`!`です。更新後のtextを予測してください。

解説: emojiはUTF-16で2 unitsなのでcharacter 1はsurrogate pairの中間です。`utf16_column_to_byte_offset`はunitsがcolumnを越えた瞬間Noneを返します。range-to-byte conversionが失敗すると`apply_content_changes`は変更バッチ全体を拒否します。更新後textは以前の`🌱x`のままで、versionも更新しません。これは一件だけを黙って無視して残りの変更を適用する動作とも異なります。

### 演習6――LineIndexのcolumn

source lineが`日本X`で、`X`の開始byte offsetをLineIndexへ渡します。1-based columnはいくつでしょうか。LSP characterとして正しい0-based値はいくつでしょうか。また、現行projectionは何を出すでしょうか。

解説: `日`と`本`は各3 UTF-8 bytesなのでXのoffsetは6です。LineIndexはline startとbyte offsetの差に1を足し、1-based column 7を返します。LSPのUTF-16では2文字が各1 unitなのでXの0-based characterは2です。現行projectionは7から1を引いた6を出します。ずれは4 unitsです。

### 演習7――completionの出所を分類する

completion resultに`)`と`std.math.sin`が同時に含まれています。それぞれのsource of truth、filter条件、detail/dataの特徴を説明してください。

解説: `)`はparser diagnosticのstructured expected alternativesから来ます。labelでdeduplicateされ、expected kindによりLSP item kindを選び、detailに`reml_frontend expected ...`を持ちます。cursor位置のdiagnosticだけにfilterしません。`std.math.sin`はcursor直前のprefixが`std.math`で始まるとき、shared STD_MATH_SURFACEのStableかつcanonical-member prefix matchから来ます。detailにsignature/spec/feature、dataにAPI ID/contract versionを持ちます。1つの配列にあっても根拠は異なります。

### 演習8――referencesのdeclaration除外

source行の定義名より前に日本語があり、`includeDeclaration: false`とします。declarationがreferencesに残る可能性を、2つのrange生成経路から説明してください。

解説: excluded declaration locationはAST spanを`span_to_lsp_range`へ渡し、LineIndexのbyte columnからcharacterを作ります。reference scanner側はwordのbyte start/endを`byte_column_to_utf16_column`でUTF-16へ変換します。non-ASCIIが先行するとrange JSONが等しくならず、`is_excluded_location`のURI+range完全一致がfalseになります。そのためdeclarationが残り得ます。

### 演習9――renameの安全性を評価する

`value`を`type`にrenameしようとする場合と、`value2`へrenameする場合を比べます。後者が構文上受理されてもsemanticに安全とは言えない理由も説明してください。

解説: `type`はReml keyword listにあるため`is_rename_identifier`がfalseとなり、responseはnullになります。`value2`はASCII identifier grammarを満たしkeywordでないため候補になります。しかしlocationはopen documents全体のtext scannerが同名wordを集めたもので、scope、binding identity、namespace、comment/stringを区別しません。new nameのlexical validityとedit setのsemantic validityは別問題です。

### 演習10――DocumentSymbolとsyntax indexの差

destructuring let、struct、effect、sum typeが1つのmoduleにあります。LSP DocumentSymbolと`SyntaxAstIndexInput.symbols`のどちらが各項目を保持するかを表にしてください。

| 項目 | DocumentSymbol | Syntax index adapter |
|---|---|---|
| destructuring letの各binding | simple Var以外は出ない | recursive patternで出る |
| structとfields | hierarchyで出る | 現在対象外 |
| effectとoperations | hierarchyで出る | 現在対象外 |
| sum typeとvariants | hierarchyで出る | type/variantとして出る |

解説: この差は一方が古いと単純に結論できません。consumerとDTOの目的が異なり、call graphも独立しています。workspace symbolはDocumentSymbol経路を使い、syntax adapterは使いません。差を埋めるなら、どのconsumer contractのために何を共通化するかを先に決めます。

### 演習11――試験がgreenでも何を追加するか

stdio server testsがinitialize、hover、completion、definition、references、rename、formatting、code actions等でpassしたとします。それでも優先して追加する位置fixtureを3つ選び、どのfailureを検出するか説明してください。

解説例: 日本語が先行するdiagnostic/definitionでbyte-columnの誤用、emojiを含むdidChangeでsurrogate pairとUTF-8 boundary、non-ASCII先行定義の`includeDeclaration:false`で2つのrange converterの不一致を検出します。さらにcombining sequenceでgrapheme refinement/display width、CRLFでline/end rangeを見てもよいです。すでにあるASCII happy-pathと同じ形のテストを増やすより、異なる座標contractが分岐するfixtureを選びます。

### 演習12――実装を変えずにcontractを書く

didChange unknown URI、didSave unknown URI、initialized前のfeature request、shutdown後のfeature requestの現行動作を説明し、それぞれを「保持する仕様」「将来変えたい挙動」「未決定policy」のどれにするか判断してください。

解説: 現行でdidChange unknown URIはempty documentを作ってchangesを適用し、didSave unknown URIはversion 0/emptyを作りoptional textを入れ保存済み0にします。session stateはdispatchのfeature armsをguardしないためinitialize/shutdown順序外でもrequestを処理します。どれを保持するかはsourceから自動的に決まりません。characterization testで現行を固定し、LSP compatibility、client実態、error recovery UXを根拠にpolicyを判定します。「現行こう動く」と「こう動くべき」を分けることが演習の主眼です。

## 33. 本文で使った用語をsourceに結び直す

付録の用語集だけに意味を逃がさないため、ここではV05の中心語を「一般的な定義」で終わらせず、Reml sourceでどの型・関数・分岐に対応するかまで結び直します。

### diagnostic

compilerが発見した問題、注意、情報、提案を表すstructured recordです。Remlでは`FrontendDiagnostic`が中心型で、message stringだけでなくID、code(s)、severity、domain、primary/secondary span、trace、recoverability、notes/hints/fixits、expected、audit、Unicode metrics、extensionsを持ちます。「error」はseverityの一つであり、diagnostic全体と同義ではありません。warning/info/hintもdiagnosticです。

### diagnostic codeとID

codeは`parser.syntax.expected_tokens`のように問題種別をconsumerが安定して識別する名前です。catalog lookup、filter、documentation link、test assertionに使います。IDは1回の発生instanceを区別するUUIDです。同じcodeが複数回出てもIDは異なります。DiagnosticBuilderはIDがnilのときpush時に補います。codeで同種問題をgroupingし、IDで個別発生を追跡します。

### severityとdomain

severityは問題の強さや提示優先度を表し、Error、Warning、Info、Hintを持ちます。filterはrankでminimumを判定し、LSP projectionはそれぞれ1から4の数値へmapします。domainはParser、Config等、どのsubsystemが診断を所有するかの分類です。codeとdomainの組はcatalog resolutionに使われます。severityが表示色、domainがfile pathという単純な関係ではありません。

### span、location、range、position

spanはcompiler source内のUTF-8 byte offsetの半開区間です。startを含み、endを含みません。locationはpath、line、columnを持つ人間/JSON向けの座標です。LSP Positionは0-based lineと0-based UTF-16 code-unit character、Rangeはstart/end Positionの組です。同じsource位置を表しますが、単位とbaseが違います。RemlのLineIndexは1-based line/byte-columnを作るため、1を引くだけでLSP Rangeにはなりません。

primary spanはdiagnosticの主要位置、secondary spansは原因や対応先等の追加位置です。selectionRangeはDocumentSymbol中でnameだけを選択するrange、rangeはdeclaration全体です。用語が似ているからといってfieldを代用しません。

### Unicode scalar value、UTF-8、UTF-16、grapheme cluster、display width

Rust `char`が表すUnicode scalar value、Stringの保持形式であるUTF-8 bytes、LSP characterの単位であるUTF-16 code units、userが一文字と見ることの多いgrapheme cluster、terminal上の占有列であるdisplay widthは、それぞれ別の数え方です。`あ`はUTF-8 3 bytes/UTF-16 1 unit、多くのemojiは4 bytes/2 units、combining markを含む表示文字は複数scalarで1 graphemeになります。Unicode diagnostic refinementはgraphemeを扱い、DocumentStoreはUTF-16→UTF-8を扱い、LineIndexはbyte columnを扱います。

### recoveryとrecoverability

recoveryはparserがerrorを見つけた後もtokenのskip/insert等でparseを続け、後続diagnosticやpartial ASTを得るための処理です。recoverabilityはそのdiagnosticから続行可能かfatalかのclassificationです。recover extensionはstrategy、skipped tokens等をJSON consumerへ運びます。「recoverable」は、programが正しい、実行可能である、diagnosticを無視してよいという意味ではありません。compilerが分析を続けられるという意味です。

### expected tokenとalternative

parserが現在位置で受理できた構文要素です。keyword、literal token/EOF、class/type、rule/trait、negative/custom等をstructured variantで表します。alternativesはsort/dedupされ、humanized message、completion item、quick fixの根拠になります。expectedは「これを挿入すればprogram全体が必ず直る」というrepair proofではありません。local parser stateの受理可能集合です。

### note、hint、fix-it、code action、WorkspaceEdit

noteは位置のない追加説明です。hintは改善の手がかりで、structured actionを持つ場合もあります。fix-itはdiagnostic model上のInsert/Replace/Deleteとbyte Spanです。code actionはLSP requestへ返すuser-selectable actionで、quickfixやsource formattingを含みます。WorkspaceEditはURIごとのTextEditをclientに適用させるLSP objectです。Remlのcode actionは現在、modelのfix-itをそのまま射影するのではなく、expected labelから新しいinsert editを作る経路が中心です。

### projection、envelope、renderer

projectionは一つのmodelからconsumer向けの別shapeを作る変換です。common diagnostic JSONやLSP Diagnostic conversionが該当します。envelopeはdiagnostic配列にcommand、phase、run ID、summary、exit等の実行文脈を付けた外側containerです。rendererはHuman/JSON/LSP等の実際の出力表現へ落とす層です。projectionでfieldが消えたのか、rendererが表示しないだけなのかを切り分けるとdebugが速いです。

### catalog、message key、locale args

catalogはdiagnostic code/domainに関連付くdefault message、default severity/domain、docs URL等のregistryです。message keyは翻訳/文言templateを識別する安定keyです。locale argsはplaceholderへ埋める文字列の列です。actual messageは現在diagnosticに格納された表示文字列です。catalog defaultとactual、message keyとtranslated textを同一視しません。LocalizationKeyはkey/locale/argsを運びますが、その場で翻訳するcatalog実行器ではありません。

### audit、metadata、extension

auditはdiagnosticがどのpolicy/実行文脈で記録されたかを追跡する情報です。filterが今回の表示候補を減らすのに対し、audit policyは何をどの詳細度で記録するかを決めます。metadataはbuild ID、sequence、environment等の付加情報です。extensionはcore schemaを毎回変えずにnamespaced additional dataを運ぶmapです。便利ですが、key、version、shape、上書きpolicyをcontractとして持たないと利用できません。

### JSON-RPC request、notification、response

requestはmethod/paramsに加えIDを持ち、serverは同じIDでresultまたはerror responseを返します。notificationはIDを持たずresponseを要求しません。responseはIDとresult/errorを持ちます。Remlの`JsonRpcMessage`はuntagged enumで、method名ではなくJSON shapeからvariantを選びます。didOpenにIDを足すとnotificationではなくrequestとしてdispatchされます。

### frameとtransport

frameはstream中の一つのmessageの境界を示すheader+payloadの単位です。Reml stdio LSPはContent-Lengthのpayload byte数で境界を決めます。transportはmessageを運ぶ経路で、ここではstdin/stdoutです。JSON-RPCはmessage semantics、LSPはmethod/capability/data model、frameはbyte boundaryであり、三つをひとまとめに「LSP JSON」と呼ぶとfailure層が見えなくなります。

### document version、open document、workspace

document versionはclientが付けるtext更新の版です。Reml storeは単調性を検証せず最後のdidChange値を保持します。open documentはURI、language ID、version、memory text、last saved versionを持ち、disk fileとは限りません。workspaceは一般にproject全体を指し得ますが、現在のReml workspace/symbolやreferencesの実質対象はDocumentStoreにあるopen documentsのみです。名前からfilesystem-wide indexと推定しません。

### AST、text scan、syntax index、name resolution

ASTはparserがsource構文をnodeとspanで表したtree/aggregateです。DocumentSymbolとdefinition/signatureの一部が使います。text scanはsource文字列を直接走査する方式で、references/rename/semantic tokens/inlay hintsの現行実装に使われます。syntax indexはproject symbol/dependency向けの軽量DTO/索引経路で、parser index adapterがASTからinputを作ります。name resolutionは名前の使用をscope/namespace上の特定definition identityへ結ぶ処理です。現在のLSP references/renameはsyntax indexもname resolution済みidentityも使いません。

### capability、provider、experimental protocol

capabilityはinitialize responseでserverがclientに宣言する機能です。provider boolean/objectはhoverProvider、semanticTokensProvider等の有効化とoptionを示します。宣言があることと、実装が全てのsemanticを高精度で満たすことは別です。experimental protocolはstandard LSPにないReml固有method/contractをversion付きで宣言する場所です。`reml/commandDryRun`が該当し、protocol stringをpayloadにも持ちます。

## 34. 本分冊を読み終えた後の見取り図

Reml compilerのdiagnosticは、parserが作ったerror messageを`println!`で出力するだけの付属物ではありません。source analysisの中間成果物であり、machine-readable JSON、human terminal、audit record、localized client、IDE hover/completion/code actionへ分岐する中心的なrecordです。fieldが多いのは複雑さのための複雑さではなく、後段がparserの意味を再度推測せずに済むよう情報を保存しているためです。

builderは必須classificationとidentityを保証し、same-span expectedを集約します。recoverはparserが続行した事実と期待候補を構造化します。filterはJSONの表示候補を減らし、auditは別policyで記録します。Unicode moduleはbyteだけでは説明できないgrapheme/display metricsを足します。JSON builderはsource spanをconsumer contractへ展開します。そのどの段階でも、一度消したstructureを後から安定して復元することはできません。

CLI envelopeは個々のdiagnosticを実行文脈に結びつけ、catalog metadataをprojectします。Human/JSON/LSP/LSP deriveはenum上で並びますが、情報予算、transport、ときにはinput modelまで異なります。同じ構造を四種のpretty printにしているわけではありません。consumerが何を必要とし、何を標準fieldへ置き、何をdata/extensionに保つかをprojectionが決めます。

interactive LSPはそのprojectionの上にtransport、JSON-RPC、session state、memory documentを積み上げます。frameはbyte数でmessage境界を復元し、protocol typeはIDの有無でrequest/notificationを分け、server loopは一件ずつ同期処理します。DocumentStoreはeditorの未保存textを持ち、UTF-16 editをUTF-8 Stringへ適用します。これらを飛ばしてfeature builderだけを読むと、そのfeatureがどのtext/versionに対して動いたかを見失います。

LSP feature群はひとつのsemantic engineを共有していません。hover/completion/code actionはdiagnostic JSON、definition/signature/document symbolはASTの一部、references/rename/semantic token/inlay hintはtext scanを主に使います。formattingはsource formatterまたはline-end normalization、std.math completionはshared API contractを使います。UI上は同じlanguage serverから提供されるため一貫して見えますが、正確性と限界は機能ごとに異なります。

この分冊で最も重要な具体的注意点は座標系の混在です。inbound didChangeとreference scannerはUTF-16/UTF-8変換を行います。しかしcommon JSON、LSP diagnostic projection、AST `span_to_lsp_range`はbyte columnをLSP characterに流す経路を持ちます。ASCIIでは差が隠れ、日本語やemojiで現れます。「Reml LSPはUTF-16対応」と全体を一言で評価せず、変換経路を一本ずつ確かめます。

もう一つの重要な注意点はsemantic identityです。definitionがASTを使い、workspace symbolがhierarchyを返すからといって、references/renameがtype-resolvedとは限りません。現在はopen document textの同名ASCII wordsを集めるため、comment/string/別scope/別namespaceも変え得ます。これは「実装が小さい」という抽象的な評価ではなく、rename WorkspaceEditを適用するuser dataに直結する具体的な境界です。

parser syntax index adapterは将来のproject-wide semantic serviceの材料になりますが、現在のLSPがそれを使うとは限りません。adapterはuse imports、functions、const/type/trait/let/var、sum variants、recursive pattern bindingsを軽量DTOへ写します。DocumentSymbolはより広いdeclaration hierarchyを扱いますが、destructuring bindingには弱いです。二つの差を埋めるときは、すべてを一つのDTOに押し込む前に、consumerが必要とするidentity、hierarchy、namespace、freshnessを定義します。

```mermaid
flowchart TD
    SRC["editor / source text"] --> PARSE["ParserDriver"]
    PARSE --> DIAG["FrontendDiagnostic"]
    PARSE --> AST["Module AST"]
    DIAG --> JSON["common diagnostic JSON"]
    JSON --> CLI["CLI renderers"]
    JSON --> IDE1["hover / completion / code action"]
    AST --> IDE2["definition / signature / symbols"]
    SRC --> IDE3["references / rename / tokens / hints"]
    AST --> IDX["SyntaxAstIndexInput"]
    SRC --> STORE["DocumentStore"]
    STORE --> PARSE
```

読者がこの図を見て、それぞれのarrowに対応する関数と変換単位をsourceから指せるなら、V05の目標は達成されています。新しいdiagnostic fieldを足すときはmodelからconsumerまでのarrowを追えます。LSP rangeを直すときはspan/byte/UTF-16の単位をarrowごとに記録できます。renameを改良するときはtext scan arrowをresolved identityのserviceへ差し替え、definition/references/renameで共有します。

完全解説とは、すべての行を同じ長さで言い換えることではありません。型が保つinvariant、関数が行うprojection、fallbackが変えるsemantics、位置単位、consumerが捨てる情報、testが固定する範囲を、実装に戻れる形で示すことです。V05を読み終えた読者は、「error messageを変える」「LSPに一機能足す」という見た目上の一作業の背後に、どのcontractと回帰テストがあるかを自力で追えるはずです。

## 35. 実装境界カタログ――保証と非保証を対で読む

最後に、「対応している」という短い言葉を、sourceが実際に保証する範囲まで分解します。このカタログは実装の欠点リストではありません。現行contractを正しく利用し、変更時にどの境界を広げるのかを判断するための対照表です。

### diagnostic model

保証すること: FrontendDiagnosticは複数consumerに必要なidentity、classification、source location、explanation/action、recovery、audit/extensionの容器を提供します。builder経由でpushすればseverity/domain/codeの必須性を検証し、nil IDを補い、same-span expectedをindexで扱います。

保証しないこと: public fieldや別constructorを通じたあらゆるinvalid stateをRust typeだけで排除すること、fix-it spanがsource boundary/UTF-8 boundaryであること、message/code/catalogがsemanticに常に一致すること、same-spanが常に別問題ではないことまでは保証しません。builder validationがあることとmodel全体がunrepresentable-invalid-state設計であることは別です。

### expected/recovery

保証すること: expected alternativeはvariant/kind/labelを持ち、priority sortとdedupができます。parserの同位置の期待集合を一diagnosticへ統合し、JSON、completion、code actionが再利用できます。recoverability/recover extensionは続行可能性とstrategyを運びます。

保証しないこと: expected alternativeのいずれかを挿入すればprogramが直ること、humanized summaryがすべてのmerge helper呼び出し後に常にalternativesと同期していること、recovery後ASTがuserの意図したASTであること、recoverable diagnosticがcompile successを意味することは保証しません。

### JSONとlocalization

保証すること: common builderはFrontendDiagnosticとsource/LineIndex/contextからconsumer向けobjectを作ります。structured expected/recover、primary/location、hints/fixits、extensions/auditを運べます。LocalizationKeyはtop-level keyを優先しexpected keyへfallbackし、tolerantにargsを抽出します。

保証しないこと: locationなしdiagnosticで`location` nullと`primary` zero objectが同じsemanticsになること、columnがUnicodeの見た目幅またはLSP UTF-16であること、malformed localization arrayがerrorとして見えること、key/argsからその場でtranslated textが生成されることは保証しません。tolerant extractionはstrict schema validationではありません。

### CLI output

保証すること: envelopeはdiagnosticsとrun/command/phase/summary/exitを結び、catalog metadataをprojectできます。Humanはstderrのcompact text、JSONはstdoutの一行object、LSPはstdoutの二JSON lines、LSP deriveはDeriveModel用envelopeとして出力します。default formatはJSON、exit valueはsuccess 0/failure 1/warning 2です。

保証しないこと: 四formatが同じfieldをlosslessに持つこと、Humanがnotes/fixits/auditすべてを表示すること、timestamp/UUID/environmentを含むoutputがbyte-deterministicなこと、CLI LSP linesがContent-Length付きinteractive sessionとしてそのまま利用できること、LSP deriveがdiagnostic envelopeから作れることは保証しません。

### frame/JSON-RPC

保証すること: frame readerはinitial EOFを通常終了とし、Content-Lengthが一つでparse可能ならexact bytesを読みます。missing/duplicate/invalid length、invalid header encoding、short frameをerrorにできます。writerはpayload byte lengthをheaderに書いてflushします。protocol typeはnumber/string ID、request/notification/responseをserialize/deserializeできます。

保証しないこと: maximum frame size、timeout、cancellation、untrusted peerに対するresource defense、incoming `jsonrpc` stringが必ず2.0であること、public response fieldからresultとerrorの両方を持つobjectを作れないことは保証しません。malformed JSON payloadだけは-32700、ID nullのparse-error responseへ変換し、次のframeを処理します。headerやshort frameの失敗はtransport errorとして区別します。

### session/document sync

保証すること: didOpenはURIのcurrent text/version/language IDを初期化し、didChangeはcontent changesを順番に適用して最終versionを保存し、didSaveはoptional textとlast-saved versionを更新します。valid PositionはUTF-16 columnからUTF-8 byte boundaryへ変換できます。store iteratorはURI順で決定的に並びます。

保証しないこと: didChange/didSave前にdidOpenがあること、versionが単調増加すること、rangeLengthが照合されること、didCloseでentryが除去されること、disk fileとmemory textが常に同じであることは保証しません。invalid rangeに対しては現在、変更バッチ全体を拒否し、本文とversionを更新しないfail-close動作になります。

### server lifecycle/dispatch

保証すること: serverはWaitingInitializedから始まり、initialized/shutdown/exitをenum状態に記録します。known requestsにはID付きresponse、unknown requestには-32601、document notificationsにはpublishDiagnostics、exitにはloop terminationを提供します。stdio loopは1 messageずつ同期的に処理し、outbound vectorの各messageを別frameで送ります。

保証しないこと: initialize前やshutdown後のfeature requestをstate guardで拒否すること、async/concurrent request、work cancellation、diagnostic/AST cache、params invalid policyが全methodで同じであること、unknown notificationをclientへ通知することは保証しません。enumがあることとstrict state machineであることは同義ではありません。

### IDE diagnostics/completion/actions

保証すること: didOpen/change/save後のcurrent memory textをparseし、common JSONからpublishDiagnosticsを作ります。hoverはdiagnostic message/codeを表示できます。completionはexpected alternativesとstable std.math contractからitemsを作ります。code actionはformat edit/commandとrangeに交差するexpected labelのinsert fixを最大20件返します。dry-runはpreviewとside-effect classを返します。

保証しないこと: hoverがtype/symbol documentationであること、completionがcursor scopeの全定義を候補にすること、expected insertでprogramが直ること、diagnostic rangeがnon-ASCIIでUTF-16として正確なこと、executeCommandがserver store/diskへeditを自動適用することは保証しません。

### navigation/refactoring

保証すること: definitionはcurrent document ASTの対象declarationから先頭の同名spanを返します。referencesは全open documentのASCII same-name wordsをURI/位置順に返します。renameはnew nameのASCII identifier/keyword validationを行い、そのlocationsをWorkspaceEditにします。reference scannerの出力rangeはbyte-to-UTF16変換します。

保証しないこと: cross-file definition、scope/namespace/type-resolved references、comment/stringの除外、Unicode identifier、semantic rename safety、definitionとreferenceが同じidentity serviceを使うこと、non-ASCII位置でincludeDeclaration=falseが必ずdeclarationを除外できることは保証しません。

### symbols/tokens/hints/index

保証すること: DocumentSymbolは広いAST declarationをhierarchyにし、WorkspaceSymbolはopen documentsの成功ASTからflatten/query/sortし最大200件返します。semantic tokenはkeywordと一部declarationをdelta encodingします。inlay hintはannotationのないsyntactic let/var/const候補に`: inferred`を出します。syntax index adapterはimports、一部symbols、recursive pattern bindingsを軽量DTOへ写します。

保証しないこと: WorkspaceSymbolがfilesystem全体やpersistent indexを検索すること、semantic tokenがcomment/stringを除外しname resolution済みkindを表すこと、inlay hintに実際の推論typeが出ること、request rangeだけにhintを制限すること、LSP workspace symbol/referencesがsyntax index adapterを利用することは保証しません。

### 周辺toolchainへ運ぶstable problem

MIR prelink拒否は、engine未実装の`unsupported_operation`、pathと`StdApiId`の不整合を示す`registry_error`、wire破損の`artifact_invalid`、起動基盤の`infrastructure_error`へ分けます。detailsにはpath、ID、stage、engine、ownerを保持し、JUnitではunsupportedをfailure、それ以外の基盤・artifact系をerrorへ投影します。HTTPやTCP/UDPのdirect operation failureもcanonical operation pathを残し、型契約不足、capability拒否、feature無効、runtime I/O失敗を一つの「network失敗」へ丸めません。

DSL export、plugin trust/invoke、Conductor plan、embedding projectionもstable codeとphaseを保持します。埋め込み診断は`reml.embedding-map/1`のgeneration、nested segment、UTF-8 byte span、UTF-16 position、変換区間から投影します。mappingがstale、ambiguous、surrogate途中、text driftなら親文書の近似位置を返さずfail closeにします。

engine inspectとrunは同じpreflight problem生成を使い、feature、executor、toolchain、policyの失敗phaseをstable codeで分けます。native stdout/stderrは各1 MiBを保持し、超過後もdrainしてdiscarded byte数と完全性をoutcome v2へ残します。architecture検査も`architecture.dependency.forbidden`等のstable code、source path、line、column、rule IDを`reml.architecture-report/1`へ出します。未知module、循環、重複module、parse partial/failed、期限切れ例外は別problemです。human表示はJSON contractのprojectionであり、IDEとCLIが独自に同じ判定を再実装しないことが境界の要点です。

保証/非保証の対を書くと、改善の大きさが見えます。例えばhoverのrange fallbackをnullにすることは局所policyの変更です。一方semantic renameはidentifier extractionだけでなく、parser/name resolution、project index、document freshness、cross-file identity、WorkspaceEdit、testsを跨ぎます。「renameの精度を上げる」という一文の要求がどの境界を広げるかを、このカタログから逆算できます。

また、非保証はそのまま「必ず実装すべき機能」の一覧ではありません。stdio-only serverにuntrusted-network defenseが不要な場合、簡易inlay markerで必要を満たす場合、open-document workspaceが意図的な場合もあります。要求と利用環境を確かめ、非保証を新しい保証へ変える価値があるかを判定します。ソースコード完全解説は現行実装を批判するためではなく、意図的な次の設計を可能にするために境界を明るくするものです。

### Static Traits v1追補: proofとdependency source境界

trait failureは`trait_requirement`、candidate、cause、nested proofをJSON/human/LSPへ同じauthorityから投影します。hoverは選択implとassociated type slotを示し、code actionは不足method/const/typeを区別します。implementation navigationはopen documentを検索し、`initializationOptions.reml.traitArtifacts`で検証した未オープンdependencyもidentity解決します。source mapがなければ偽のLocationや空成功を返さず、`typeclass.lsp.source_unavailable`、reason、package/trait/impl identityを持つJSON-RPC errorを返します。
