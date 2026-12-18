# Remlコンパイラ・ソースコード完全解説 V04

> **2026-09-21 current差分:** 旧 Conductor tail/section ASTは廃止対象である。現行parserは通常の関数呼出しを読み、canonical profileは旧宣言を `language.conductor.retired` で拒否する。

## token列から構文の木を作る――parser・AST・recovery

## 1. 順番だけでは表せない構造へ進む

V03でlexerはsourceをtoken列へ変えました。`fn answer() = 1 + 2 * 3`は、KeywordFn、Identifier、括弧、Assign、整数、Plus、整数、Star、整数、EOFという順序を持ちます。しかしこの列だけでは、加算と乗算のどちらが内側か、`answer`が関数名なのか呼び出し先なのか、括弧が引数listなのかtupleなのかをまだ表していません。

parserはtokenの順序へ文法を適用し、入れ子の構造へ変えます。文法とは「どのtoken列がどの構造として認められるか」を定める規則の体系です。Remlでは関数宣言、式、pattern、型、effect、handler、moduleなどの規則をRustのparser combinatorで組み立てます。成功すればAST、失敗しても可能なら部分AST、期待token、診断、trace、cache統計を返します。

`1 + 2 * 3`に対する望ましい木は、Plusの左が1、右がMul(2,3)です。単に左からtokenを三つずつ取ればPlus(1,2)を先に作り、その結果へ3を掛けてしまいます。parserはprecedence、すなわち演算子の結合の強さをgrammarの層として実装します。

```mermaid
flowchart LR
    T["TokenKind sequence"] --> G["grammar combinators"]
    G --> A["owned AST"]
    G --> E["parse errors / expected tokens"]
    A --> N["normalization"]
    E --> R["recovery controller"]
    N --> O["ParseResult<Module>"]
    R --> O
```

この巻の中心は10,474行の`parser/mod.rs`です。行数だけを見て各local parserを順に列挙すると、巨大な目次になります。代わりに、public entrypoint、token stream、combinator語彙、名前、pattern、expression precedence、type、declaration、module aggregation、normalization、recoveryという責務で読みます。一つの代表productionを深く理解すれば、同じ組合せで書かれた多くのproductionを自力で追えます。

parserの責務は「完全なprogramだけを受け取る」ことではありません。editorで入力中のsource、閉じ括弧がないsource、reserved keywordを誤用したsourceも来ます。Remlはlexer error、token-level diagnostic、Chumsky recovery、post-parse checkを一つの`ParseResult`へ統合します。ASTがSomeでもdiagnosticがあり得て、diagnosticがあっても部分ASTがあり得ます。成功をboolean一個で扱わない設計です。

本巻の問いは、位置付きtoken列をどのように所有ASTへ組み上げ、曖昧性と優先順位を解き、壊れた入力から何を回収するか、です。最初に出力であるASTを理解し、次に入口からgrammarへ降り、最後にfailure、streaming、変更手順へ戻ります。

## 2. ASTとCST――何を残し、何を捨てるか

<!-- book-anchor:parser-ast-contract -->

ASTはAbstract Syntax Tree、抽象構文木です。programの意味ある構造をtreeとして表し、表面上の一部の違いを抽象化します。CSTはConcrete Syntax Tree、具象構文木で、delimiter、keyword、comment、whitespaceなどsource上の具体的な構成をより忠実に保持します。

たとえば`1 + 2`と`1+2`は空白が違います。意味上は同じBinary Addなので、ASTでは同じ形になり得ます。CSTならPlus tokenと前後のtrivia位置を保持し、元sourceへlosslessに近く戻せます。formatter、refactoring、構文editorではCSTが有用ですが、typecheckやMIR loweringでは抽象化されたASTが扱いやすいです。

現行の`compiler/syntax/src/parser/ast.rs`には`Module`、`Decl`、`Expr`、`Pattern`、`TypeAnnot`、`Stmt`などのAST型があります。CSTという専用node体系はありません。parser結果にはV03の`Vec<Token>`も残りますが、lexerは通常commentとwhitespaceをskipします。したがって「Token列があるからlossless CST相当」とは言えません。

```mermaid
flowchart TB
    S["source text"] --> T["tokens: comment/whitespaceは通常skip"]
    T --> A["AST: semantic-shaped nodes + spans"]
    S -. "一部のraw spelling" .-> A
    A --> R["render: canonical/debug representation"]
    A -. "元の空白・comment・delimiter配置" .-> L["完全復元できない"]
```

### Moduleは一種類のitem listではない

`Module`はheader、uses、effects、functions、active_patterns、decls、exprsという複数のvectorを持ちます。source順のすべてを一つのenum listへ保存するのではなく、責務別に分類します。top-level itemの元の相対順序は、異なるvectorへ分かれると完全には保てません。spanをsortすれば近似的に戻せますが、型自体の主目的は後段がcategory別に処理しやすいことにあります。

ASTの`Module::render`はprogram sourceのpretty printerそのものではありません。testで`fn answer() = int(42:base10)`のような安定した構造表現を比較するために使われます。整数source`42`はAST上でvalueとbaseへ変わり、renderは内部categoryを明示します。元のspacingを復元しません。

### recursive typeがBoxを必要とする理由

`Expr`は`span: Span`と`kind: ExprKind`を持ちます。ExprKind::Binaryはleftとrightを`Box<Expr>`で所有し、CallはcalleeをBox、argsをVecで持ちます。Rustでenumが自分自身を値fieldとして直接持つとsizeが無限に再帰します。Boxはheap上の次nodeを指す固定size pointerを入れ、型sizeを有限にします。

Vecも固定sizeのbuffer descriptorをnodeへ置き、要素数が可変のchild listを所有します。tuple literal、call args、match arms、block statementsはVecが自然です。Option<Box<Expr>>はelseやbreak valueのような任意childを表します。

```mermaid
flowchart TD
    E["Expr span + kind"] --> B["Binary"]
    B --> L["Box<Expr> left"]
    B --> R["Box<Expr> right"]
    E --> C["Call"]
    C --> CE["Box<Expr> callee"]
    C --> CA["Vec<Expr> args"]
    E --> I["IfElse"]
    I --> IC["condition"]
    I --> IT["then"]
    I --> IE["Option<Box<Expr>> else"]
```

### AST spanはdelimiterを含むことがある

parserは`map_with_span`でChumsky rangeをReml Spanへ変えます。tupleやblockのparserをopening/closing tokenで囲んでからspanを取ればdelimiter込みになります。binary expressionは`span_union(lhs.span(), rhs.span())`で両端を合わせるため、operatorのspanを直接fieldに持たなくても式全体のrangeを表せます。

ただしすべてのnodeが同じspan規則とは限りません。Identはidentifier token、Functionはsignature開始からbody末尾、Moduleは各itemから計算するか、結果全体を使います。source transformationで正確なoperator位置が必要なら親spanだけでは不足し、token列を参照する必要があります。

### ウォークスルー1――`1 + 2 * 3`を所有木にする

<!-- walkthrough -->

parserはまずLiteral Int 1、2、3をそれぞれExprにします。multiplicative層が2、Star、3を見てBinary `*`を作ります。additive層は1、Plus、すでにできたMul nodeを見てBinary `+`を作ります。root Exprのspanは1のstartから3のendまでです。leftはLiteral 1、rightはBinary Mulで、そのchildrenが2と3です。

空白の有無はAST shapeへ入りません。Plus token自身もBinaryOpまたはoperator stringへ変換され、元token objectをchildにしません。ASTは計算構造を明確にする代わりに、concrete spellingの一部を捨てます。

### PatternとTypeも別のrecursive treeである

Patternは値を作る式ではなく、値を分解しbindingする形を表します。Var、Wildcard、Tuple、Record、Constructor、Guard、Binding、Or、Slice、Range、Regex、ActivePatternを持ちます。Expressionと似たtuple/recordがあっても意味と許可構文が違うため別enumです。

TypeAnnotはTypeKindを持ち、Ident、Literal、Array、App、Tuple、Record、Slice、Ref、Fn、Unionへ再帰します。式のCallと型のAppは見た目が似てもconsumerが違います。parserは同じtoken列の文脈に応じ、expression parser、pattern parser、type parserを使い分けます。

### CST不在を欠落ではなく契約として読む

本巻のタイトルにAST/CSTとあるのは、両者を実装済みと宣言するためではありません。source code完全解説として、どちらが存在し、どの情報が保持されるかを判断するためです。現行実装ではowned ASTとtoken/spanが中心で、lossless CSTはありません。formatterやrefactoringでconcrete triviaが必要なら、lexer modeやCST layerの追加はarchitecture変更になります。

## 3. 公開parser API――値だけでなく解析の証拠を返す

<!-- book-anchor:parser-api-contract -->

`compiler/syntax/src/parser/api.rs`はparser runnerの共通型を定義します。ここには二つの読み方が必要です。一つは`Input`、`State`、function pointer `Parser`、`Reply`という仕様上のFRP parser APIです。もう一つは実driverが外部へ返す`ParseResult`です。中心grammarはChumsky combinatorであり、`Parser<'src,T>` function pointer群で組まれてはいません。

### RunConfigは外部policyを所有する

RunConfigはrequire_eof、packrat、left_recursion、trace、merge_warnings、allow_top_level_expr、experimental diagnostic acknowledgement、legacy_result、locale、extensions、resolved compatibilityを持ちます。Defaultではrequire_eofがfalse、packratがtrue、left recursionがAuto、traceがtrue、merge warningsがtrue、top-level expressionがfalseです。

このfield一覧をすべてgrammar switchと考えてはいけません。`ParserOptions::from_run_config`が実際にどれを写すかを見る必要があります。packratとtraceはStreamingStateConfigへ、merge_warningsは`merge_parse_expected`へ、allow_top_level_exprは同名fieldへ、extensions中のlex profile/localeはlexer optionへ行きます。require_eofやleft_recursionなどは公開契約として存在しても、中心Chumsky grammarの分岐へ直接使われないものがあります。

`with_extension`は既存RunConfigをcloneし、namespace valueをclosureで更新した新値を返します。`insert_extension`はselfをconsumeして更新します。extensionsは`IndexMap<String, Value>`なのでstream chunkやlex identifierなどnamespacedな設定をschema固定field外に追加できます。柔軟性の代わりに、key typoはcompile-timeに検出されません。

### InputとStateはbyte source viewを表す

Inputはborrowed sourceとusize offsetを持ちます。`try_rest`は範囲外を`OutOfBounds`、UTF-8途中を`NotCharBoundary`として返します。`try_advance`はchecked addition、source length、文字境界を順に検査します。`rest`と`advance`はこれらのchecked APIを呼び、違反時にpanicする便利wrapperです。回復可能なcallerはchecked APIを選びます。

StateはInput、RunConfig、diagnostics、trace、memoを持ちます。memoは現在unit `()`で予約されています。`consume_to_end`は`len.saturating_sub(offset)`だけadvanceするため、非zero offsetからもsource末尾へ到達します。ここでsaturating subtractionは不正offsetを正当化するものではありません。外部構築したInputの表現可能性は`try_rest`または`try_advance`で先に検査します。

### Replyは成功・失敗とconsumptionを表す

Reply::Okはvalue、span、consumedを持ちます。Errはboxed ParseError、consumed、committedを持ちます。parser combinatorで重要な区別は、失敗前に入力を消費したか、別のalternativeへbacktrackしてよいかです。committed failureは「このproductionを選んだ後なので別解釈へ戻らない」という意図を表します。

しかし`mod.rs`のCutParserExt::cutは現在selfをそのまま返すno-op互換APIです。source中に`.cut()`が多数あっても、Chumskyへcommit semanticsを追加していると断言できません。Replyのcommitted fieldとgrammarのcut呼び出し、実際のrecovery behaviorを別々に読みます。

### ParseErrorはlegacy-compatibleな最小失敗表現

ParseErrorはat span、expected token list、context、committed、notes、UnicodeDetail、span_traceを持ちます。`parse_tokens`はChumsky errorのうち最初のものからlegacy_errorを一つ作ります。複数のdiagnostic全体は別のvectorに残るため、ParseErrorだけをすべての失敗とは考えません。

expectedは`ExpectedToken`というstructured valueで、単なるmessage文字列ではありません。contextやnotesはcallerが説明を足せます。span_traceはstreaming/packrat追跡と結合できます。Unicode detailも持てますが、すべてのparser errorに入るわけではありません。

### ParseResultは値と観測資料のenvelopeである

ParseResult<T>はvalue Option、span Option、diagnostics、recovered、legacy_error、farthest_error_offset、packrat cache/stats/snapshot、tokens、stream metrics、span trace、stream flow state、run config、parser trace eventsを持ちます。値だけの`Result<T,E>`よりはるかに広いです。

```mermaid
flowchart TB
    P["ParseResult<Module>"] --> V["value / span"]
    P --> D["diagnostics / recovered / legacy error / farthest"]
    P --> T["tokens"]
    P --> C["packrat cache/stats/snapshot"]
    P --> S["stream metrics/flow/span trace"]
    P --> R["run config / trace events"]
```

valueがSomeでもdiagnosticsが空とは限らず、recoveredがfalseでもlexer warningはあり得ます。callerは目的に応じ、AST利用可否、Error severity、recovery、exit policyを判断します。ParseResultWithRestはParseResultに任意の未消費Stringを添えますが、中心となる`ParserDriver::parse`はmodule全体+EOF grammarを使います。

### ウォークスルー2――成功結果をfieldごとに読む

<!-- walkthrough -->

`fn answer() = 42`をdefault parseするとvalueはSome(Module)、spanはsource全体、diagnosticsは空、tokensにはV03のtoken列、run_configはdefaultを保持します。AST renderは`fn answer() = int(42:base10)`になります。packrat/traceがdefaultで有効なためstatsやtrace資料も入り得ます。

「成功した」と言うとき、最低限valueがSomeであることとError diagnosticの不在を区別します。test`basic_roundtrip`はAST renderとdiagnostic countを比較しますが、すべてのmetrics値を固定してはいません。APIが持つfieldと各testが保証するfieldは別です。

## 4. ParserDriver――六段階を一つの入口へ束ねる

<!-- book-anchor:parser-driver-grammar-recovery -->

public入口である`ParserDriver::parse`はdefaultのRunConfigからParserOptionsを作り、`parse_with_options_and_run_config`へ渡します。後者は`parse_with_options`でParsedModuleを作り、補助Replyを組み、最終的なParseResultへ写します。中心処理は`parse_with_options`です。

### 第一段階: lexer optionを伝播する

ParserOptionsのlex profileとlocaleからLexerOptionsを作り、`lex_source_with_options`を呼びます。LexOutputをtokens、errors、warningsへ分解します。V03のUnicode policyがparser entrypoint経由でも有効になります。

`ParserOptions::from_run_config`はextensionsの`lex.identifier_profile`を文字列としてparseし、invalidならdefaultのUnicodeへ戻します。localeもLocaleId::parseの成功時だけSomeになります。不正な設定をparser diagnosticにするのではなくfallback/Noneにする経路です。configuration validationのownerを別に確認する必要があります。

### 第二段階: parse前diagnosticを集める

lexer errorsを`error_to_diagnostic`で変換したものとlexer warningsをDiagnosticBuilderへ追加します。さらにtoken列だけで検知できる三群を足します。`detect_handle_missing_with_tokens`、reserved identifier、invalid char literalです。

なぜすべてをgrammar errorへ任せないのでしょうか。特定のよくある誤りには、genericな「expected token」より具体的なcode/messageを出せます。lexerとparserの間にtoken lint layerを置く形です。DiagnosticBuilderはmerge_parse_expected optionにより期待候補の統合policyも持ちます。

### 第三段階: token grammarを実行する

`parse_tokens(&tokens, source, &streaming_state)`はAST、formatted parse errors、legacy error、trace events、parser diagnosticsの五つを返します。ここでChumsky grammarが動き、後で見るprefix先取りとnormalizationも行います。

### 第四段階: recovery checkpointを閉じる

StreamingRecoverControllerをstreaming_enabledで作り、checkpointを開始します。各parse errorをrecordし、flow stateがあればそのcheckpoint_end、なければcontroller自身のcheckpoint_endを呼びます。recovered flagはcontrollerから得ます。

streaming modeでは近接errorをcoalesceするpolicyがあります。non-streamingではすべて出すtestが別にあります。Chumskyが返すerror数と最終diagnostic数が常に同じとは限りません。

### 第五段階: metric/traceとpost-parse checkを集める

StreamingStateからpackrat cache entries、span trace、metrics snapshot、packrat snapshotを取ります。diagnostic builderをVecへ変換し、string interpolationなどのparser normalization diagnosticを追加します。span traceが非emptyなら、traceを持たない各diagnosticへ同じtraceのcloneを付けます。

ASTがSomeならeffect handler、effect operation、intrinsic attributeを検査し、top-level exprが非許可ならそのdiagnosticも集めます。名前からはsemantic diagnosticに見えるものもありますが、parser module内でsyntax-shaped ASTを検査する段階です。type correctnessの検査はまだ行いません。

### 第六段階: 所有結果を組む

ParsedModuleへtokens、diagnostics、recovered、ast、packrat/stream/trace資料をmoveします。`parse_result_from_module`はrun_configとlegacy errorを加え、value/span/farthest offsetを計算してParseResultにします。

```mermaid
flowchart TD
    A["source + options"] --> L["lex"]
    L --> PD["lexer + token pre-diagnostics"]
    PD --> G["parse_tokens / Chumsky"]
    G --> RC["recovery checkpoint"]
    RC --> PT["post-parse checks + trace"]
    PT --> PM["ParsedModule"]
    PM --> PR["ParseResult<Module>"]
```

### ウォークスルー3――lexer errorがparser resultへ入る

<!-- walkthrough -->

sourceにunknown tokenがあるとlexerはRecoverable FrontendErrorとUnknown tokenを返します。driverはerror messageを持つFrontendDiagnosticを作り、domain Parser、severity Error、span、code `parser.lexer.unknown_token`、lexer noteを付けます。その後もtoken grammarを実行します。

Unknown tokenのためgrammar errorも出る可能性があります。DiagnosticBuilderのmerge policyとrecovery controllerが最終diagnosticを調整します。重要なのはlexer errorで早期returnせず、ASTと後続diagnosticを得る機会を残すことです。

## 5. TokenをChumsky Streamへ変える

`parse_tokens`は最初に`parse_top_level_prefix(tokens)`を呼びます。module headerとuse宣言だけはChumskyのmodule parserへ渡す前にtoken cursor風helperで先取りします。そのconsumed indexより後ろのtokenをstreamにします。

### prefixが別経路である理由を観測する

TopLevelPrefixはheader Option、uses Vec、consumed usize、events Vecを持ちます。token先頭からmodule headerを一つ試し、その後useを繰り返します。失敗すればその位置でprefix scanを止めます。成功したheader/useはtrace eventも作ります。

module parserが作るModuleはheader None、uses emptyで初期化されます。parse成功後、`module.header = prefix.header.clone()`と`module.uses = prefix.uses.clone()`で戻します。つまりheader/useは同じgrammar tree内のproductionではなくspecial pathです。

この分離は変更時に重要です。use syntaxを直すなら`module_parser`だけ検索しても見つからず、`parse_use_decl_tokens`群を更新する必要があります。診断/recovery behaviorもChumsky productionと異なり得ます。

### token_pairsはkindとsource rangeだけを渡す

```rust
let token_pairs: Vec<_> = tokens
    .iter()
    .enumerate()
    .filter(|(index, token)| *index >= prefix.consumed
        && token.kind != TokenKind::Whitespace)
    .map(|(_, token)| {
        let span = token.span;
        (token.kind, (span.start as usize)..(span.end as usize))
    })
    .collect();
```

Chumsky stream elementはTokenKind、spanはRange<usize>です。Tokenのowned lexemeやliteral metadataを直接elementにしません。grammarで値が必要なとき、`source[span]`をsliceし直します。lexerで保存したlexemeではなく元sourceを正本にする箇所が多いです。

prefixで消費済みのindexを除き、Whitespaceも除きます。V03のmain lexerは通常Whitespaceを生成しませんが、防御的なfilterがあります。Commentに対するfilterはありませんが、Commentも通常は生成されません。EndOfFileは残し、module grammarが最後に`just(EndOfFile)`を要求します。

### Streamのend span

`Stream::from_iter(end..end, token_pairs.into_iter())`のendはsource lengthのempty rangeです。token iteratorが尽きた位置をChumsky error spanとして使えます。EOF token自身もstreamにあるため、実grammarはそのkindを消費します。

### ウォークスルー4――prefix付きmoduleのstream index

<!-- walkthrough -->

`module Demo\nuse std.io\nfn main() = 0`を考えます。lexer tokensの先頭からmodule header helperがpathとspanを作り、indexをその直後へ進めます。use helperがUseDeclを一つ作り、さらにindexを進めます。prefix.consumedはfn tokenのindexになります。

token_pairsにはfn以降だけが入ります。module parserはFunctionを含むModuleを作りますが、header/useは空です。parse後にprefix値を注入します。trace eventsはprefixのmodule/use eventsへAST traversal eventsをappendします。最終Moduleは三要素を持ちますが、それは二つの解析経路が合流した結果です。

### `parse_recovery`の二出力

Chumsky parserの`parse_recovery`は`Option<Module>`とerror vectorを返します。完全成功ならSomeと空のerrorです。回復できる失敗ならSomeとerror、回復不能ならNoneとerrorになり得ます。AST presenceだけをdiagnostic不在の証拠にはしません。

各Simple errorについてsource RangeをSpanへ変換し、expected summaryとmessageへformatします。streaming stateへerrorを記録し、最初のerrorだけlegacy ParseErrorにします。すべてのformatted errorはvectorとして返し、後段controllerへ渡します。

parse後にASTがあればnested match armsとstring interpolationをnormalizeします。trace eventsもprefix eventsから始め、AST traversalで追加します。このためparse_tokensは狭い「parser call wrapper」ではなく、prefix、stream、recovery mapping、normalization、traceという複合passです。

## 6. Parser combinatorを読むための最小語彙

parser combinatorは、小さなparserを値として作り、それらを組み合わせて大きなgrammarにする方法です。Remlの`module_parser`は一つの手書きwhile/switchではなく、Chumskyのcombinatorを連鎖させます。各local変数がgrammar productionに相当します。

### `just`は一tokenを認識する

`just(TokenKind::KeywordIf)`は次のinput kindがKeywordIfなら成功し、そのtoken kindを出力します。違えばexpected inputを含むSimple errorになります。tokenのlexeme比較ではなくenum equalityです。

`.to(value)`は認識結果を固定valueへ置き換えます。Plus tokenを`"+"`へ、KeywordTrueをtrueへ写せます。`.map`は前のparserの出力を関数で別型に変換します。`.map_with_span`は出力に加え、そのproductionが覆ったsource Rangeを受け取り、AST spanを作ります。

### 順番を作る`then`、片側を捨てる`ignore_then`

`a.then(b)`はaの後にbを要求し、出力をpair `(A,B)`にします。chainするとnested tupleになるため、map closureのpatternも`(((a,b),c),d)`のようになります。`a.ignore_then(b)`はaを認識するものの出力を捨て、bだけを返します。opening keywordやdelimiterをAST fieldに残さないときに使います。

`a.then_ignore(b)`は逆にaを残してbを捨てます。たとえば、identifierの後ろにclosing parenを要求しつつ、identifierだけを返す場合に使います。出力を捨てるのは認識条件から外すことではありません。closing tokenがなければparserは失敗します。

### 選択、任意、反復

`choice((a,b,c))`はalternativeを表します。先頭tokenや失敗位置に応じてどれかを試します。`.or_not()`は0回または1回で、出力をOptionにします。`.repeated()`は0回以上をVecにします。`.at_least(1)`を付ければ1回以上、`.separated_by(comma)`はseparator付き列、`.allow_trailing()`は末尾separatorを許します。

これらを自然言語へ戻す習慣が有効です。`expr.separated_by(Comma).allow_trailing().delimited_by(LParen,RParen)`は「括弧内にcomma区切りの式を0個以上、末尾comma可」と読めます。

### recursionはまだ完成していないparserを自分から参照する

式は括弧内に式を持ち、call argumentも式、if branchも式です。通常のRust value定義では自分を作り終える前にcloneできません。Chumskyの`recursive(|expr| { ... expr.clone() ... })`はplaceholderを与え、closure終了後に定義を閉じます。

patternとtypeもrecursiveです。再帰は必ずinputを消費する構造を通らなければ無限loopになります。たとえばtuple patternはLParenを消費してからchild patへ入ります。grammar reviewではrecursive referenceの前に何が進むかを見ます。

```mermaid
flowchart TD
    J["just token"] --> T["then / ignore_then"]
    T --> C["choice alternatives"]
    C --> R["repeated / separated_by / or_not"]
    R --> M["map / map_with_span -> AST"]
    M --> X["recursive reference closes grammar"]
```

### `cut`という名前と実装を分ける

一般にcut/commitは、あるprefixを認識した後の失敗で別alternativeへbacktrackしないための印です。良いerror位置とperformanceを得られる一方、誤った位置でcommitすると有効なalternativeを拒否します。

Remlは`CutParserExt`を定義していますが、`.cut()`はselfをそのまま返します。`delimited_with_cut`もopen後のinnerとcloseに対してcutを呼びますが、現行実装ではno-opです。codeの意図はcommit pointを示すものの、実挙動は通常のparserと同じです。

```rust
trait CutParserExt<I, O>: chumsky::Parser<I, O, Error = Simple<I>> + Sized {
    fn cut(self) -> Self { self }
}
```

したがって「閉じ括弧欠落後はcutによりbacktrackingしない」と断言しません。source commentでは互換APIとされています。将来Chumsky versionやcustom wrapperで本物のcommitへ変えるなら、全`.cut()` siteのalternative behaviorとdiagnosticが一斉に変わります。

### ウォークスルー5――tuple parserを日本語へ戻す

<!-- walkthrough -->

tuple literalは、open LParen、comma区切りで最低2個のrecursive expr（trailing comma可）、close RParenを要求します。成功出力elementsと全rangeからLiteralKind::TupleのExprを作ります。

`(a)`がtupleにならないのはat_least(2)だからで、別のparen_expr alternativeが単なるgroupとして処理します。`()`はunit_literal、`(a,b)`はtuple、`(a)`はgroupという三分岐が同じdelimiterを共有します。choice順と各productionの消費/失敗が曖昧性を解きます。

## 7. 名前・path・contextual keyword

identifierは単一のTokenKind::Identifierだけではありません。general `identifier` choiceはIdentifier、UpperIdentifier、KeywordSelf、KeywordMut、KeywordNewを受け、source spanから文字列をsliceします。`ident`はそれを`Ident { name, span }`へ包みます。

`lower_ident`はIdentifier、KeywordMut、KeywordSelfだけです。`upper_ident`はUpperIdentifierだけです。同じsource spellingでもgrammar contextにより受理parserが違います。keywordを名前として許す例外は明示choiceになっています。

### source sliceを再読する理由

Chumsky inputはTokenKindだけなので、identifier nameはstream elementにはありません。`map_with_span`のRangeで元sourceをsliceしてStringにします。ParseResultはsourceをborrowしないowned ASTになります。

この方法では、lexerがUnicode prepareしたlexemeと異なる値になる可能性があります。fixed testsでは成功identifierのrawとpreparedが一致するcaseが中心ですが、parserはtoken.lexemeを使いません。source spellingをAST nameとして保存する設計です。lexer normalization policyを変える場合、parserがprepared nameを使うべきか再検討が必要になります。

### qualified nameはseparatorを抽象化する

`separator`はDot一個、またはColon二個をunitへ写します。qualified identifierはfirst identと、separator後のtail ident反復をmergeします。`a.b.c`と`a::b::c`が共通の`QualifiedName`またはmerged Identになり得ます。merge helperはsegment nameとspanを結合します。

tailではKeywordMatchを名前`match`として許します。effect segmentではspawn/yield/join/awaitを許します。field accessではactor/new/then/match/spawnを許します。予約語例外は用途ごとに違い、単一の「keywordはdot後なら全部可」というruleではありません。

### contextual keywordはtoken kindとspellingの両方を受ける

V03で、`operation`と`pattern`がIdentifierとしてtoken化されるtestを見ました。一方TokenKindにはKeywordOperation/KeywordPattern variantも残ります。`context_keyword` helperは専用tokenを受けるalternativeと、lower_identのnameが期待文字列かを`try_map`で検査するalternativeを持ちます。

これにより現在のlexerのIdentifier出力と歴史的/別経路のkeyword kindを両方受けられます。`try_map`で別名ならSimple errorを返します。contextual keywordはlexical categoryではなくgrammar positionで確定することが、sourceに現れています。

### module pathはrootとrelativeを型で分ける

root pathはColon二個から始まり、dot区切りsegmentを最低1個持ちます。relative pathはSelf、Super連鎖、plain identのheadと後続segmentsを持ちます。`super.super.foo`はRelativeHead::Super(2)とsegment fooになります。

ModulePath enumはRootとRelativeを分け、RelativeHeadもSelf_、Super(count)、PlainIdentを分けます。path spellingを一つのStringへ潰さず、name resolutionがroot/relative semanticsを判断しやすくします。

### ウォークスルー6――`std.actor.match`をfield/pathとして読む

<!-- walkthrough -->

先頭の`std`は通常のIdentです。区切りのDotの後に続く`actor`は、文脈によりKeywordActorであってもfield_ident alternativeが受理します。続く`match`もqualified tail/field exceptionが受理します。ASTはnested FieldAccessまたはmerged pathになります。

同じKeywordActorであっても、top-level variable名として無条件に受理されるわけではありません。reserved identifier pre-diagnosticもtoken列を検査します。grammar exceptionとdiagnostic policyは別層であるため、受理されたことだけでwarning/errorの不在を断言しません。

## 8. Pattern grammar――値を作らず形を分解する

pattern parserは`recursive(|pat| ...)`で構築されます。literal、tuple、slice、constructor、wildcard、active pattern、record、variableをbaseにし、binding、range、orを上へ重ねます。

### literal patternとexpression literalの違い

true/false、integer、float、string、char、unitはLiteralを使う点でexpressionと似ています。一方、raw string patternは特別にPatternKind::Regexになります。通常のstringやmultiline stringはLiteral patternです。literalの値変換helperも一部共有します。

integer patternはsource sliceを`parse::<i64>()`で変換し、失敗した場合は0とし、baseはBase10固定です。V03のlexerは0xなどのbase metadataを保持していますが、このpattern pathではそれを使いません。non-decimal patternの意味を説明するときはこの実装差を隠さず、専用testの有無を確認する必要があります。

### tuple、slice、constructorはrecursive childを持つ

tuple patternは2要素以上を持ち、slice patternはcomma区切りのelementまたは`..`によるrestを持ちます。restには省略可能なIdentが付きます。constructor patternはQualifiedNameと省略可能な括弧付きargsを持ちます。argsがなくてもconstructor nodeになります。

wildcardの`_`はbindingを作らないPatternKind::Wildcard、通常のidentifierはVarになります。この両者の区別は、lexer段階のUnderscore/Identifier分類から継承します。

### recordはfieldとrestを一旦draft enumへする

recordの内容は、fieldまたはDotDotを同じseparated listで読むため、一旦localの`RecordPatternEntry` enumに入れます。その後のmap段階で、fieldsのVecとhas_restのboolに分けます。この中間enumはASTのpublic contractではなく、grammar構築上の便宜によるものです。

fieldは`key: pattern`またはkeyだけを受け取り、valueをOption<Box<Pattern>>にします。keyだけの場合は、shorthand bindingとして後段で解釈できます。なお、このmapがrest位置の重複や順序制約を検査しているわけではなく、複数のDotDotがあってもhas_restがtrueに畳まれ得る点はtest対象になります。

### bindingは`name @ pattern`と`pattern as name`

これら2つの表記を同じPatternKind::Bindingにまとめ、`via_at`のboolで区別します。spanはproduction全体のrangeになります。Boxのchildが元のpatternを所有します。source syntaxの差を完全に捨てず、boolで一部保存する例です。

rangeはstart/endをOption<Box<Pattern>>で持ち、DotDotの後にAssignがあればinclusiveをtrueとします。source上の表記は`..=`に相当しますが、lexerではDotDotとAssignの2 tokenになります。startなしやendなしも表せます。

最後にrange patternをBar区切りで1個以上取り、1個ならそのnodeをそのまま返し、複数ならPatternKind::Orで包みます。この位置ではBarがor-pattern delimiterになります。

### lambda parameterはOr patternを意図的に狭める

bar lambda `|x| body`では、Barがparameter list delimiterでもあります。通常のpattern parserをそのまま使うと、`|`をOr pattern separatorと誤解し得ます。そこでlambda用のrecursive parserでは、tuple、var、wildcardだけを受け付ける狭いgrammarを別に定義します。

これはcontext-sensitiveな曖昧性を、grammar variantを分けて解決する例です。新しいpatternを追加したときは、一般のpatternだけでなくlambda parameterでも許可するかを判断しなければなりません。

### ウォークスルー7――`name @ Some(x) | None`の木

<!-- walkthrough -->

left alternativeでは、binding parserがname `name`、At、child constructorのSome(x)を読み、Binding nodeを作ります。Barの後はconstructorのNoneになります。最終layerがこれら2つのvariantをPatternKind::Orで包みます。rootのspanは先頭のnameからNoneの末尾までです。

bindingのchildであるSomeは、constructorのargs VecにVar xを持ちます。Noneもargsが空のConstructorです。patternは値の計算順ではなく、matching alternativeとbinding scopeを表す木になります。

## 9. Expression atomからpostfix chainへ

expression parserもrecursive closure内で構築されます。最初の大きな仕事はatom、つまり単独で式の核になれるものを定義することです。identifier、literal、tuple/unit/paren、array/record/set、lambda、block、match、handler、inline asmなど多くのspecial formがchoiceへ入ります。

### literalはsourceを値とrawへ変える

IntLiteral parserは`parse_integer_literal`へsource sliceを渡します。このhelperはunderscoreを取り除き、`0b`、`0o`、`0x`からradixと`IntBase`を選び、`i64::from_str_radix`でchecked parseします。空のdigitsやoverflowの場合は`None`となり、callerが「整数リテラルがi64範囲外です」というparse errorへつなげます。現在の実装では、0へのsilent fallbackは行われません。ASTの`LiteralKind::Int`はvalue、raw、baseをまとめて持ちます。

Floatはraw Stringをそのまま保存し、即座にf64へ変換しません。StringはdelimiterからStringKindを判定し、`parse_string_literal_value`でquote除去とnormal escape展開を行います。Charも専用helperで値のStringを作ります。ここが、lexerがraw tokenを作り、parserが一段意味値へ近づける境界です。

### 括弧の三つの意味

unitはLParen+RParen、tupleはcomma区切りで2要素以上の並びです。paren expressionはLParen+expr+RParenで、専用nodeを作らずinnerのExprを返します。したがって`(x)`の括弧情報はASTから消え、spanがinnerのままになるかどうかもdelimited parserのmap方式に依存します。これはCSTであれば保持する情報です。

### postfixを一旦local enumへする

call、field、tuple index、index accessはbase atomの後ろに何個でも連鎖します。local enumのPostfixにCall(Vec<Expr>,Span)、Field、TupleIndex、Indexを入れ、`atom.then(postfix.repeated())`のfoldで左から木へ組み立てます。

`f(a).items[0]`なら、baseのfからCall、Field items、Index 0の順にaccを包んでいきます。各stepではspan_unionを行います。なお、callのcalleeがidentifier `resume`の場合、argsが0個または1個なら特別なExprKind::Resumeにし、argsが複数なら通常のCallへ戻します。このように、名前ベースのspecial formがpostfix fold内にあります。

Question tokenはcall_coreの後でrepeatedされ、1個ずつPropagate nodeで包みます。そのため`value??`はPropagate(Propagate(value))という木になり得ます。意味層が重複を拒否するかどうかはparserの範囲外です。

### ウォークスルー8――`service.fetch(x).items[0]?`

<!-- walkthrough -->

atomはIdentのserviceです。Field fetchによってFieldAccess(service,fetch)となり、Call(x)でCall(callee=そのFieldAccess,args=[x])になります。さらにField items、Index literal 0で順に包み、最後のQuestionでPropagateに包みます。

root spanはserviceの開始位置からquestionの終了位置までです。各中間nodeもprefix全体のspanを持ちます。この段階では評価順やmethod resolutionはまだ決めず、syntactic nestingだけを表します。

### unaryは右再帰になる

Not、Minus、Star derefとasync/await/yield/spawn/join/recはrecursive unary parserからchild unaryを取ります。`!!x`はNot(Not(x))、`await spawn f()`はAwait(Spawn(Call))になります。prefix operatorは右から内側へnestします。

asyncは省略可能なmove keywordを取り、ExprKind::Asyncにis_move boolを置きます。sourceのkeywordを別nodeにせず、flagへ抽象化します。

## 10. Precedence ladderとassociativity

precedenceは弱いoperatorが強いparserをoperandにする層で表されます。Remlの概略はcall/unary、cast、power、multiplicative、additive、range、comparison、equality、logical and、logical or、pipeです。後ろのpipeが最も弱い側になります。

```mermaid
flowchart BT
    C["call / postfix"] --> U["unary"] --> AS["as cast"] --> P["power ^"]
    P --> M["* / / / %"] --> A["+ / -"] --> R[".."]
    R --> CMP["< <= > >="] --> EQ["== !="]
    EQ --> AND["&&"] --> OR["||"] --> PIPE["|>"]
```

### 左結合はfold leftで作る

multiplicativeは最初のpowerと、operator+powerのrepeated listを取ります。`rest.into_iter().fold(first, |lhs,(op,rhs)| ...)`なので`a / b / c`は`(a / b) / c`になります。additive、range、logical and/or、pipeも同型のleft foldです。

associativityは同じprecedenceの連鎖をどちらへgroup化するかです。subtraction/divisionは通常left associativeで、fold leftが合います。pipeも左からdata flowを積みます。

### powerだけは右から木を作る

powerはoperandをVecへ集め、最後をrhsとしてpopし、残りを後ろからpopしてBinary `^`にします。そのため`a ^ b ^ c`は`a ^ (b ^ c)`になり、right associativeです。

これを普通のleft foldへ変えると数学的意味が変わります。precedence testはoperatorの種類だけでなく、連鎖方向もassertすべきです。

### comparison/equalityは一回だけ

comparisonとequalityはrestを`.or_not()`で0または1回にします。`a < b < c`をleft chainとして受けません。言語がchained comparisonを許さない設計です。後続tokenが余り、上位grammarでexpected errorになります。

### castはrepeatedで左から包む

unaryの後に`as type`を繰り返し、foldでExprKind::AsCastにします。cast targetはprimitive lowercaseの限定listまたはUpperIdentifier-based type applicationだけで、full TypeAnnot grammarより狭いです。`x as Foo as Bar`はAsCast(AsCast(x,Foo),Bar)になります。

### ウォークスルー9――`1 + 2 * 3 ^ 4 |> f`

<!-- walkthrough -->

power層が3^4を作ります。次にmultiplicativeが2*(3^4)を、additiveが1+[そのMul]を作ります。logical layersはoperatorがないため同じnodeをそのまま通します。最後にpipe層がleft全体とidentifier fからExprKind::Pipeを作ります。

rootはPipe、leftはAdd、AddのrightはMul、MulのrightはPowerです。token列の並びは平坦でも、AST depthがprecedenceを表します。spanは各foldでchild両端をunionします。

### custom operatorとの境界

ASTのBinaryOpにはCustom(String)がありますが、中心となるprecedence ladderで認識するoperatorは固定のTokenKind群です。任意のoperator declarationやfixityがこのladderへ動的に挿入されると即断してはいけません。FixityLiteralやcustom op表現のconsumerを別に追う必要があります。

### `cut`がno-opであるprecedence error

各operator後のrhs parserには`.cut()`が付きます。意図としては、`1 +`を見た後に別のalternativeへ戻らずexpressionの期待を報告するcommit pointです。しかし現在のcutはno-opなので、実際のerror mergeはChumskyの通常のbacktrackingとexpected summaryに依存します。文面の良さを、cut実装済みの証拠にはしません。

## 11. 制御構文とeffect構文――構文糖をASTの差へ落とす

expression parserのatomにはliteralやidentifierだけでなく、block、match、handle、inline assemblyまで入ります。一方、`if`と`perform`はprecedence ladderの入口側で別にchoiceされます。したがって「制御構文はすべてatom」という一枚岩ではありません。どの位置へparserを差し込むかは、後ろにpostfixを許すか、operatorのoperandになれるか、keywordを見た時点でどこまで構文を確定したいかという判断を含みます。

### blockはすべてをstatement列へ収める

波括弧blockのparserは`stmt`を繰り返し、各statementの後ろにsemicolonを0個以上許します。ASTの`ExprKind::Block`は単なる`Vec<Expr>`ではありませんが、専用の`final_expr` fieldも持ちません。保持するのはattributes、`Vec<Stmt>`、block内で発見されたdeferです。`{ prepare(); answer }`では`prepare()`も`answer`も`StmtKind::Expr`としてstatement列へ入ります。

したがって、末尾式がblock値になるという意味を必要とする後段は、最後のStmtとsource/構文規則から判断する必要があります。semicolon token自体や「semicolonがなかった」というflagはBlock ASTに保存されません。これは値指向のblockを説明するときに、一般的な言語設計を現実のAST fieldへ投影してはいけない代表例です。

```mermaid
flowchart LR
    S["{ prepare(); answer }"] --> P["block parser"]
    P --> ST["statements: prepare(), answer"]
    P --> F["derived defers"]
    ST --> B["ExprKind::Block"]
    F --> B
```

### `defer`は元の位置と抽出リストの両方から読める

AST helper `collect_block_defers`はstatement列を走査し、`StmtKind::Defer`のbodyをsource orderで集めます。これはdeferを実行順へ変換するloweringではありません。あくまでblockが含むdefer expressionへの索引であり、statement自身も残ります。cleanupを逆順実行するか、正常終了と異常終了をどう扱うかはparserの責任外です。

この二重表現を読むときは、`defers`だけを見て「deferがstatement列から除去された」と思ってはいけません。ASTは構文上の配置をstatementに残しつつ、consumerが見つけやすい補助collectionを持ちます。重複した所有値が後で同期不良を起こさないかは、AST変換を書く際のreview pointになります。

### `if`には二つの入口がある

`if_expr`はrecursive parserであり、条件の後にblockを置く通常形と、`then`を使うexpression-orientedな形を扱います。block styleの`else`側はblockだけでなく別の`if_expr`も受けられるため、`else if`の連鎖を右側へnestできます。ASTは`ExprKind::IfElse`としてcondition、then branch、optional else branchを所有します。

keyword列だけを見れば単純ですが、重要なのはbranchがどちらも`Expr`であることです。statement専用のif nodeではありません。結果として、branchの型を統合してif全体を値として扱う余地が生まれます。parserは型の一致を判定せず、構造だけを保証します。

### ウォークスルー10――`if ready then value else fallback`

<!-- walkthrough -->

`KeywordIf`でif parserへ入り、`ready`をconditionとして読みます。`KeywordThen`の後の`value`がthen branch、`KeywordElse`の後の`fallback`がelse branchになります。三つのidentifierは同じExpr parserを通りますが、親nodeのfieldへ入った時点で役割が固定されます。

結果は概念的に次の木です。

```text
If
├─ condition: Identifier("ready")
├─ then:      Identifier("value")
└─ else:      Identifier("fallback")
```

`then`や`else`tokenそのものはAST fieldになりません。したがってrenderが原文の書式を再現できるとは限りません。しかしspanを使えばconditionやbranchが原文のどこにあったかは追えます。

### loop、while、forは似ていてもnodeを分ける

無条件の`loop`はbodyだけを持ちます。`while`はconditionとbody、`for`はpattern、iterable expression、bodyを持ちます。三者を一つのLoop nodeとflagで表さず、ExprKindのvariantを分けることで、後段は構文の違いを再推測せずに済みます。なおForのRust field名は`start`と`end`ですが、parserはiteratorをstart、bodyをendへ格納しています。field名だけからrange loopと解釈せず、producerを読む必要があります。

`for item in items { ... }`では左辺がidentifier限定ではなくpattern parserを通ります。tuple destructuringやconstructor patternを許す範囲は、ここで選ばれたpattern grammarのvariantに依存します。`in`の右辺は通常のexpressionなので、callやpipeを含められます。parserがiterable性を検査するわけではありません。

```mermaid
flowchart TD
    K{"先頭keyword"}
    K -->|loop| L["body"]
    K -->|while| W["condition + body"]
    K -->|for| F["pattern + iterable + body"]
    L --> A["別々のExprKind"]
    W --> A
    F --> A
```

### matchはpattern、guard、bodyの三層を結ぶ

match armはpatternとbodyだけではありません。optional guardとaliasも含むことがあります。patternは入力値を分解し、guardはそのbindingを参照するboolean expression、bodyはarmが選ばれた時の値です。これらを一つの巨大expressionとして曖昧にせず、`MatchArm`のfieldに分けることで、意味解析が段階的に進められます。

optionalな先頭barや`with`/arrow tokenはparse時に消えます。indentationが親子関係の補正に使われても、その空白自体はMatch ASTへ保存されません。これもCSTではなくsemantic-oriented ASTを採用した結果です。

### ウォークスルー11――guard付きmatch arm

<!-- walkthrough -->

次の概念例を追います。

```reml
match value with
| Some(x) if x > 0 -> x
| _ -> 0
```

`value`はscrutineeです。最初のarmはconstructor pattern `Some`とsubpattern `x`を作り、`if`以降をguard expressionとして比較nodeにします。arrow後の`x`がbodyです。二番目はwildcard pattern、guardなし、integer bodyです。

ここで同じ文字`x`がpattern variableとidentifier expressionとして別nodeになる点が重要です。名前解決が両者を結び付けるのであり、parserは文字列とspanを保持するだけでscopeを確定しません。

### `perform`と`resume`は通常callとの差をASTへ刻む

`perform`はeffect operationの発火を表す専用expressionを作り、operation pathとargumentsを読みます。一方、handler内の`resume(...)`はpostfix call foldの特例です。calleeが単純identifier `resume`で、argumentが0または1個なら`ExprKind::Resume`へ変換されます。0引数の場合はunit literalを補い、2個以上なら通常のCallへ戻します。

この実装は文脈非依存です。つまり、parserは現在handler clauseの内側かを確認してからResumeを作っているわけではありません。`resume(x)`という表層形が専用nodeになります。合法な場所か、continuationの型が何かは後段が診断します。

### `handle`は処理対象とhandler clauseを結ぶ

handle expressionは処理されるbodyと、operationごとのhandler armを保持します。effect systemの意味は複雑でも、parserから見れば「どのoperation名に、どのparameter patternとbodyが対応するか」を木へ組み立てる仕事です。`resume`のspecial caseと組み合わさることで、後段は通常callの文字列比較をせずにcontinuation復帰を発見できます。

```mermaid
flowchart LR
    H["handle body"] --> C["handler clauses"]
    C --> O["operation + params + clause body"]
    O --> R["Resume node"]
    H --> E["Handle expression"]
    C --> E
```

### async/await/yield/spawn/joinはunaryの再帰に乗る

これらのkeyword expressionはunary parser内にあります。各keywordの後ろで同じunaryを再帰的に呼ぶため、`await spawn task()`のようなchainを木としてnestできます。`async`だけはoptional `move`を読み、`is_move` flagへ落とします。keyword spanとinner spanをunionしてnode全体の範囲にします。

precedence上、unaryはcall/postfixより外側、multiplicativeより内側にあります。したがって`await f(x) + y`はまずcall `f(x)`、次にAwait、最後にAddとなります。この順序はdocumentation上の雰囲気ではなく、parser definitionのnestingから読み取ります。

### 制御構文を追加するときの三つの質問

新しいcontrol formを加えるときは、第一にどのprecedence layerへ入れるか、第二に既存variantへdesugarするか専用AST variantを作るか、第三にspanと回復点をどこへ置くかを決めます。専用variantは後段を明瞭にしますが、visitor/render/traceの全分岐更新を要求します。早期desugarは後段の処理を減らしますが、原構文の診断位置を失いやすいです。

そして`.cut()`を付けただけでcommit recoveryが完成したと考えてはなりません。現在のextensionはselfを返すだけなので、構文追加時のnegative testが不可欠です。

## 12. 型構文――再帰する注釈を`TypeAnnot`へ固定する

expressionとは別に`type_parser`というrecursive parserがあります。型は名前だけではなく、literal type、tuple、slice、array、record、function、reference、application、unionを含みます。すべての入口は最終的に`TypeAnnot { span, kind, annotation_kind }`へ揃います。

`annotation_kind`は構文の意味付けに補助情報を載せる場所ですが、多くのparser constructorは`None`で初期化します。つまりこのfieldが存在することと、parse直後から分類済みであることは別です。consumerは必ずactual producerを確認します。

### atom、arrow、unionの三段構成

型parserは大きく三段に読めます。atomが基本形を作り、arrow layerが関数型へ変換し、union layerがbarで複数variantをまとめます。expression precedenceの縮小版と考えるとよいです。

```mermaid
flowchart LR
    A["type atom"] --> AR["optional -> type"]
    AR --> U["one or more, separated by |"]
    U --> T["TypeAnnot"]
```

referenceはatom自身をoperandにします。`&mut T`はAmpersand、optional mut、atomの順で読み、`TypeKind::Ref { target, mutable }`となります。targetがfull union parserではなくatomであるため、複雑な型をreferenceにするときはdelimiterによるgrouping可否をgrammarから確かめる必要があります。

### 名前型と型適用

qualified identifierだけなら`TypeKind::Ident`、その後にangle bracketのargumentsがあれば`TypeKind::App`です。`Result<T, E>`のcalleeはqualified name、argsは再帰したTypeAnnot列になります。generic argumentの中へfunction typeやunionを入れられるのは、argsが`ty.clone()`を呼ぶためです。

simpleとappは共通prefixを持ちます。choice orderingとChumskyのbacktrackingがどちらを選ぶかに関わるため、`Foo<`で閉じ括弧がない場合のexpected setは重要なnegative testになります。ここでもcutは見た目ほどcommitを保証しません。

### tupleはlabelを持てる

tuple elementは`label: type`またはunlabeled typeで、ASTの`TypeTupleElement`はoptional labelと型を持ちます。値のtuple patternやtuple literalとは別parser、別nodeです。同じparenthesesでもcontextが型位置ならtype tupleになります。

arrow変換では左辺がtuple typeなら、各elementをfunction parameterへ展開し、label列も保存します。左辺がtuple以外ならparameter一個のfunction typeにします。したがって `(x: A, B) -> C`は二引数、`A -> B`は一引数として同じ`TypeKind::Fn`へ正規化されます。

### ウォークスルー12――`(left: A, B) -> Result<C, E>`

<!-- walkthrough -->

最初のparenthesesは二つの`TypeTupleElement`を作ります。第一要素のlabelは`left`、第二要素はNoneです。arrowを見つけるとtuple nodeをそのままparameter一個にせず、二つのparamsと`[Some(left), None]`のparam_labelsへ展開します。

return typeは`Result`をcallee、`C`と`E`をargsに持つAppです。最終nodeはFnで、spanはopening parenthesisから`E`の末尾までになります。

```text
Fn
├─ params: [Ident(A), Ident(B)]
├─ param_labels: [left, _]
└─ ret: App(Result, [C, E])
```

この変換後は「arrow左辺がtuple表記だった」という事実の一部がFn fieldへ分解されます。原文を完全に再現するCSTではないことがここでも分かります。

### `fn(...) -> ...`は直接Fnを作る

型atomにはkeyword `fn`で始まる別形式もあります。parentheses内のparameterはlabel付きまたはなしで、arrow後にreturn typeを読みます。こちらは最初から`TypeKind::Fn`を作ります。arrow shorthandと結果のAST表現が共通になるため、後段は二種類の表記を別扱いせずに済みます。

ただしsource-level formattingや表記選択を再現する必要があるtoolには不十分です。formatterがAST renderだけに依存できない理由の一つです。

### sliceとarrayはsemicolonで分かれる

`[T]`はSlice、`[T; N]`はArrayです。array lengthは任意のconstant expressionではなくIntLiteral tokenに限定され、`TypeArrayLength`がparsed numeric value、raw text、spanを保持します。rawを残すことには、underscoreなどの表記を参照できる利点があります。

一方、numeric conversionはsource sliceを`parse::<i64>()`して失敗時にdefault値を入れる実装です。lexerが受けるすべてのinteger表記をこの変換が正しく解釈するとは、この箇所だけからは保証できません。rawが残るので後段で再評価できますが、valueを信頼するconsumerにはtestが必要です。

### record typeにはdefault expressionが入る

record fieldはlabel、type、optional default expressionを持ちます。型grammarの内部からexpression parserを参照するため、二つのrecursive systemが接続されます。`{ timeout: Duration = default_timeout() }`の右辺は型ではなくExprです。

この設計によりschema的なfield宣言を一つのnodeにまとめられる一方、AST visitorがtypeだけを走査するだけではdefault expressionを見落とす可能性があります。依存関係収集やname resolutionではTypeKind::Recordのfield内expressionまで降りる必要があります。

### literal typeは値とrawの境界を持つ

StringLiteralとIntLiteralはtype atomとしても認識されます。stringはsource spanからdecoderを呼び、intはvalueとrawを保存します。expression literal、pattern literal、type literalに似たdecode codeがあるため、escapeやnumeric baseの仕様変更では三経路を横断して監査します。

同じtoken kindだから同じhelperを必ず通るとは限りません。完全解説で重要なのは、概念の同一性と実装経路の同一性を分けることです。

### unionは型とnamed payload variantを混在できる

barで区切るunion variantには通常のtypeだけでなく、identifierにrecordまたはtuple payloadを付けたvariantがあります。variant一個の場合、通常typeならそのtypeをそのまま返しますが、payload variantなら一要素のUnion nodeを保ちます。二個以上ならUnionになります。

このsingle-element optimizationはAST pattern matchingに影響します。consumerは「union parserを通ったものは必ずUnion」と仮定できません。`A`はIdentのまま、`Case(B)`はUnion variantになりえます。

### ウォークスルー13――record、array、unionを重ねる

<!-- walkthrough -->

概念例 `{ data: [Byte; 16], next: Node = empty } | End(Unit)` を考えます。左variantはrecord typeで、data fieldのtypeがArray、next fieldのtypeがIdent Nodeかつdefault ExprがIdentifier emptyです。右variantはname Endとtuple payloadを持つnamed variantです。

barが最外層なのでrootはUnionになります。array semicolonはtype boundary、record fieldのassignはdefault expression boundaryとして働きます。同じpunctuation-richな入力でも、recursive parserの現在位置によりnode種別が決まります。

### 型parserを変更したときの確認範囲

新variantをTypeKindへ足すだけでは終わりません。render、trait referenceへの変換、where clause、cast target、function signature、record default内visitor、trace、serializerが網羅的matchを持つ可能性があります。さらにexpressionの`as`はfull type parserではなく狭いcast targetを使うため、一般型構文を追加してもcastで使えるとは限りません。

parser sourceを読むときは「TypeKindにある」と「この文脈のparserで到達可能」を区別します。AST enumは能力の上限、各grammar入口は実際の到達経路です。

## 13. 宣言とモジュール――異質なitemを分類して格納する

module parserの後半は、関数、type、struct、enum、trait、impl、effectなど多数のdeclaration parserを組み立てます。一見すると長大な一覧ですが、共通部品は明瞭です。attribute list、visibility、generic params、where clause、parameter、type annotation、body expressionを組み合わせ、最終的にFunction、Decl、EffectDecl、ActivePatternDeclのいずれかにします。

### attributeとvisibilityは外側から包む

多くのdeclarationはまずattributeなしのraw parserを作り、その外で`attr_list.then(raw)`を行い、空でなければ`decl.attrs`へ代入します。visibilityは`pub`ならPublic、なければPrivateです。この二段構えにより、本体grammarとdecoratorを分離しています。

一方、すべてのtop-level itemが同じDecl型ではありません。FunctionやEffectはModuleの専用vectorへ入り、通常宣言はDecl vectorへ入ります。attribute付与を追加するときは対象のcontainer型を確かめる必要があります。

### parameterはpatternから始まる

function parameterは単なる名前ではなくpattern、optional type、optional defaultを持ちます。`&mut self`はreceiver専用parserがVar pattern `self`へ正規化します。通常parameterはblock向けpattern grammarを使うため、destructuring parameterを表現できます。

`Param.span`は現在pattern spanから作られます。default expressionの末尾までparameter全体を覆うとは限りません。このようなspan policyはdiagnostic underlineの粒度に現れます。field名がspanだからといって「構文全体のrange」と思い込まずにconstructorを読みます。

### generic boundは現ASTへ完全保存されない箇所がある

generic parameter parserはidentifierの後のoptional boundsを読みますが、map結果はidentifierだけで、読み取ったboundsを捨てます。一方、where clauseは`WherePredicate`として保存します。つまり、両方のsurface syntaxが同等の情報を保持するとは限りません。

これは将来仕様との差分を調べる重要な観測点です。parserがacceptすることとASTがsemantic informationを保存することは別です。完全解説は「構文を読める」とだけ書かず、どの値がmap closureから出ていくかまで追います。

### functionと`fn` declaration

function parserはsignatureとbodyからFunctionを作ります。signatureには名前、params、return type、effect annotation、async flag、generic params、where predicatesなどが集まります。body末尾までspanを広げ、attributeを外から付与します。

別に`fn_decl`としてDeclKindへ収める経路もあります。似た名前のparserが複数あるため、検索結果一件だけでRemlの全function syntaxを説明しません。最終Moduleで`functions`へ入るvariantと`decls`へ入るvariantを追い分けます。

### let、var、constは不変性だけの違いではない

let/varにはpattern、optional type、initializerなどを共有するhelperがあります。constはname、type、valueの制約をより宣言的に組み立てます。ASTのDeclKindが異なることで、後段はkeyword文字列を見ずにbinding policyを判断できます。

parser段階ではduplicate bindingやconst expression制限を網羅的に検査しません。ここで保証されるのは構文fieldが揃ったことまでで、意味上の合法性はsemantic passへ送られます。

### type、struct、enumはpayload shapeを保存する

type declarationはalias/default/bodyの形を選び、structはrecord風またはtuple風のbody、enumはvariantごとのpayloadを作ります。type parserで使った`VariantPayload`部品が再利用される箇所もあり、型注釈と宣言の表現が接続されます。

enum variantにattributeやdiscriminantがある場合、それぞれのfieldへ格納されます。単なる名前listではありません。sourceを読む際にはvariant parserのmap closureを見て、optional値がNoneになる条件とdefault補完の有無を確かめます。

### traitとimplは参照型への変換を挟む

trait referenceは一般TypeAnnotをparseしてから`TraitRef::from_type_annotation`で検証します。変換できなければcustom parse error「トレイト参照が必要です」を作ります。これはpure syntaxとlightweight structural validationの境界です。

where predicateもtype boundとtrait referenceを区別します。完全なtrait existenceやcoherenceはここでは分かりませんが、「trait referenceとして形が妥当か」はparser内で早く落とします。

impl bodyはmethodsや関連itemを保持します。Module直下のfunctionとimpl内methodが同じFunction構造を共有しても、owner contextは外側DeclKindが与えます。visitorがModule.functionsだけを見るとmethodを見落とします。

### effect declarationはoperation signatureの表である

effectはname、optional tag、operation listを持ちます。operation keywordは専用tokenだけでなくcontextual keyword helperを通ることがあり、operation nameにも一部keywordをidentifierとして認める入口があります。これはlexer分類とlanguage contextをparserで調停する例です。

operationはattributes、name、optional signature、spanを持ちます。body expressionではなく型signatureなので、handler implementationとの対応付けは後段の仕事になります。

### ModuleItemは一時的なsum type

最終assembly直前にprivate enum `ModuleItem`が定義されます。

```rust
enum ModuleItem {
    Effect(EffectDecl),
    Function(Function),
    ActivePattern(ActivePatternDecl),
    Decl(Decl),
    Expr(Expr),
}
```

各declaration parserの結果をこの一時enumへ包み、`collect_module_body`が五つのvectorへ振り分けます。これはheterogeneousなsource item列を、consumer向けにcategory別collectionへ変換する境界です。

```mermaid
flowchart TD
    I["source-order ModuleItem list"] --> C["collect_module_body"]
    C --> E["effects"]
    C --> F["functions"]
    C --> A["active_patterns"]
    C --> D["decls"]
    C --> X["exprs"]
```

### effect属性は通常のattribute列として保存する

正準effect宣言の`effect_stage`と`effect_realm`は、inline stage文法ではなく通常のattribute parserを通ります。`EffectDecl.attrs`がsource事実を所有し、strict/releaseでの意味判定は後段へ渡します。parser recoveryとrelease policyを混ぜない境界です。

### Conductor tailは引数値まで所有する

Conductor DSLのtailはstage名だけでなく`Vec<ConductorArg>`を持ち、各引数の名前、値、spanを保存します。構文受理後に値を捨ててnode数だけを数える経路は現在の実装ではありません。execution planへ届くまで、`ConductorDslTail`と`ConductorPipelineSpec`が引数を所有します。

### 分類するとcategory間のsource orderは失われる

collectorは各category内ではpush順を保ちます。しかしeffect、function、declが交互に現れた元の全順序は一つのlistとして残りません。たとえばfunction A、struct S、function Bならfunctionsは[A,B]、declsは[S]であり、Sが二つの関数の間にあった事実はvector位置だけでは分かりません。

各itemのspanをsortすれば大まかなsource orderを再構築できますが、それはstored orderではなくderived orderです。source-to-source toolがこのASTだけで安定した書き換えをする際の制約になります。

### ウォークスルー14――交互に並ぶ三宣言

<!-- walkthrough -->

```reml
fn first() = 1
struct Pair { left: Int, right: Int }
effect Log { operation write: fn(String) -> Unit }
```

module_item parserは順にFunction、Decl(Struct)、Effectへ包みます。collectorはfirstをfunctions、Pairをdecls、Logをeffectsへpushします。最終Module fieldの並びを上から読み上げると原文順になりません。

それでも個々のspanは原文位置を持ちます。diagnosticやsymbol indexはcategory別走査でよい一方、formatterやoutlineのsource order表示は全categoryを集めてspan sortする設計が必要になります。

### module headerとuseだけは別経路から戻される

Chumsky module parserが作るModuleは`header: None`、`uses: Vec::new()`です。これはheader/useを理解しないという意味ではありません。`parse_top_level_prefix`がtoken helperで先に読み、残りのtoken streamだけを主grammarへ渡し、成功後にheaderとusesを再注入します。

この二経路を知らないと、module parser closureだけを読んで「header未実装」と誤診します。逆に、prefix parserのconsumed indexがずれればmain stream開始点もずれるため、両者の契約は強いです。

```mermaid
flowchart LR
    T["all tokens"] --> P["prefix scan"]
    P --> HU["header + uses"]
    P --> R["remaining tokens"]
    R --> M["Chumsky Module"]
    HU --> J["reinjection"]
    M --> J
    J --> O["final Module"]
```

### top-level expression policyはparse後にも関わる

module_item choice自体にはtop-level expressionが含まれます。`ParserOptions`には`allow_top_level_expr`があり、driverのpre/post diagnosticやvalidationと組み合わせてpolicyを適用します。grammarがnodeを作れることと、設定下で診断なしに受理されることとは同一視しません。

recoveryのためにASTを構築してからpolicy errorを報告する設計なら、toolはpartial structureを利用できます。compiler pipelineはdiagnostic severityを見て後段を止められます。この分離はIDE耐性に寄与します。

### 宣言を一つ追加する実務手順

新しいdeclarationを追加するなら、token/lexer、AST node、body parser、attribute/visibility wrapper、ModuleItem mapping、collector destination、trace traversal、render、diagnostics、testsを一続きで確認します。ModuleItemへ入れ忘れると個別parserが存在してもtop-levelから到達不能になります。

さらにnested moduleのbodyも同じcollectorを使うため、top-levelだけ通る修正では不十分です。brace module内、trait/impl内、attribute付き、syntax error時という最低四経路をnegative/positive testに含めたいです。

## 14. ASTを読む技術――enumの一覧からownershipとspanへ進む

`ast.rs`は三千行を超え、variant一覧だけを眺めると辞書のように見えます。しかしASTをconsumerとして扱うには、nodeの所有権、recursive edge、source range、helper constructor、renderの役割を読む必要があります。

### `Expr`はspanとkindの薄い外殻である

expression本体は`Expr { span, kind }`で、形の差は`ExprKind` enumへ集約されます。binaryならBoxのleft/right、callならBoxのcalleeとVecのargs、literalならLiteral、identifierならIdentを持ちます。外殻にspanを置くことで、どのvariantでも共通に位置を取得できます。

Boxは「特別な意味」を示すのではなく、recursive enumのsizeを有限にするためにRust上必要なものです。Vecは可変長childrenを所有します。AST全体がsource stringをborrowせずowned Stringを持つため、ParseResultをsource lifetimeから切り離して保存しやすいです。

### Spanは半開区間として扱う

parserはChumskyの`Range<usize>`を`Span::new(start,end)`へ変えます。通常はbyte offsetの半開区間で、end自身は含みません。UTF-8 sourceではbyte offsetと文字数は一致しません。source sliceを取るときはboundaryが正しいことが前提になります。

parent nodeはしばしばchild spanのunionで作られます。operator tokenのspanを直接残さないBinaryでも、left開始からright終了までをnode spanにできます。逆にsynthetic nodeや補完値は同じspanを共有し、厳密なtoken originを表さないことがあります。

### constructor helperは正規化規則を隠している

`Expr::call`、`Expr::binary`、`Expr::literal`、`Expr::identifier`、`Expr::resume`などのhelperはboilerplateを減らします。しかし呼び出し側だけを見ると、どのvariantやoperator enumへ変換したかを見落とします。たとえばbinary helperが文字列operatorを`BinaryOp`へ変換するなら、未知文字列の扱いはhelper側のpolicyです。

source readingではparser closureからhelper definitionへ一段降ります。AST shapeを確定してからconsumerを追います。この順序が、表層文法の説明だけで終わらない「ソースコード完全解説」の基本動作になります。

### renderはcanonical/debug representationである

各nodeのrender methodは構造をtextへ戻しますが、原文保存formatterではありません。whitespace、comment、delimiter choice、category間orderなどASTが持たない情報は再現できません。literal rawを一部保持していても、tree全体がlosslessになるわけではありません。

renderはsnapshot、diagnostic補助、debugging、canonical表示には有用です。用途を限定して評価するべきで、CST printerの代替として期待すると設計の責任範囲を超えます。

### ウォークスルー15――ASTだけで戻せるもの、戻せないもの

<!-- walkthrough -->

原文を次のようにします。

```reml
fn f( x : Int ) = x  // identity
```

ASTにはfunction名、parameter pattern、type、body identifier、各spanが入ります。したがって「fはInt parameter xを受け、xを返す」ことは読み取れます。sourceが残っていればspanで元断片も切り出せます。

しかしAST単体からはparentheses内の余分なspace、double space、line commentを再構成できません。renderはおそらくcanonical spacingを選びます。これは欠陥というより、semantic compiler ASTの明示的なtrade-offです。

### `ModuleBody`の再利用とnesting

top-level Moduleとnested ModuleDeclは似たcategory vectorsを持つため、`ModuleBody`が再利用されます。collectorも共通です。recursive moduleを走査するtoolはModule.decls中のDeclKind::Moduleへ降り、bodyのeffects/functions/decls/exprsを再び巡回します。

top-level用visitorだけではnested symbolsを落とします。反対に共通visitorを作るならModuleとModuleBodyの入口差をadapterで吸収できます。

### StmtとExprの境界

Remlでは多くのcontrol formがExprですが、block内部にはStmtもあります。binding、expression statement、deferなどはStmtKindへ分類されます。ExprKind::BlockがStmt listを所有するため、expression visitorとstatement visitorは相互再帰になります。

「すべてexpression」という言語紹介を字義通りにRust ASTへ投影してはいけません。semantic modelとしてexpression-orientedでも、parser/ASTはsemicolonやbinding positionを明瞭にするためstatement nodeを持てます。

### PatternとExprは形が似ても交換できない

tuple、record、literal、constructorなどはPatternKindとExprKindの両方に似たvariantを持ちます。しかしpatternは値を作らず値を照合・分解します。identifierもpatternではbindingまたはconstructor文脈、expressionではname referenceになります。

parserが別のrecursive grammarを用意するのは、許容operatorやbinding ruleが違うためです。AST transformationでpatternをexpressionへ機械的にcastするのではなく、意味を明示した変換が必要です。

### 型annotation内にexpressionが潜む

先に見たrecord field defaultのように、TypeKindの下にもExprが入ります。attribute arguments、parameter defaults、enum discriminantにもexpressionがあります。visitorをenum名だけで分割するとcross-edgeを見落とします。

完全なtree walkerを書くなら「各fieldのRust型」を基準にします。`Expr`を含むfieldはどの上位nodeにあってもexpression visitorへ渡します。この機械的な観点は大規模ASTで抜けを減らします。

### AST変更の破壊半径

enum variant追加はRust compilerがnon-exhaustive matchを多数教えてくれます。しかしwildcard arm、serialization schema、JSON snapshot、documentation、Mermaid図、external consumersまでは自動で保証されません。field追加もstruct literalのcompile errorで一部を拾えますが、Defaultやbuilderが吸収するとsemantic更新漏れが残ります。

安全な変更ではparser positive testだけでなく、AST shape assertion、render snapshot、diagnostic negative test、trace traversal、nested occurrenceを揃えます。source code levelの理解とは、node definitionからproducerとconsumerの両方向へ線を引けることです。

## 15. parse後の正規化――一回で作れない木を整える

ChumskyがModuleを返しても、driverはすぐParseResultへ入れません。prefixの再注入に続いて、nested match armとstring interpolationを正規化します。これは「parse」の境界がcombinator一回の成功だけではないことを示します。

正規化には二種類あります。前者はmain grammarが作ったtreeの親子関係をsource indentationで補正し、後者はliteral string内部に埋め込まれた小さなsourceを再parseして専用nodeへ置き換えます。どちらもASTをmutableに巡回します。

```mermaid
flowchart LR
    A["raw AST"] --> N1["nested match normalization"]
    N1 --> N2["string interpolation normalization"]
    N2 --> T["trace traversal"]
    T --> R["ParseResult"]
```

### nested match armをindentationで補正する

delimiterだけでnestingが決まる文法ならparse treeの親子関係は閉じ記号で確定します。Remlのmatch arm列では明示的なclosing delimiterがなく、内側matchが外側に属するべき後続armを取り込むことがあります。`normalize_nested_match_arms`はModule内のfunction、active pattern、declaration、top-level expressionを巡回し、expression単位で補正します。

補正の判断材料はsourceとspanです。arm開始位置の行indentationを比較し、内側に入ったarmが外側と同じlevelへ戻っているならspillさせます。これはgeneric pretty-print normalizationではなく、specific grammar ambiguityへのpost-passです。

このpassを変更する際は、同じindent、tabとspace、空行、comment、三重nestを試す必要があります。source sliceを参照するため、spanの正確さも前提になります。

### ウォークスルー16――内側matchからarmを戻す

<!-- walkthrough -->

概念的に次のlayoutを考えます。

```reml
match outer with
| Outer.A -> match inner with
  | Inner.X -> 1
| Outer.B -> 2
```

combinatorの結果が`Outer.B -> 2`をinner matchの二番目のarmとして抱え込んだ場合、normalizerは`Outer.B -> 2`が`Inner.X`よりインデントが浅く、`Outer.A`と同じ深さであることをsourceから読み取ります。そして`Outer.B`のarmをinner armsから外し、outer armsへ戻します。

AST単体では元のindentationを持たないため、この判断はsource文字列が利用できるparse直後に行う必要があります。ParseResultを保存した後でsourceを捨てれば、同じ補正は困難になります。

### string interpolationは最初は通常stringである

lexer/main expression parserは、補間を含むnon-raw stringもまずLiteralKind::Stringとして作ります。normalizerがdecoded valueを`scan_interpolation_segments`へ渡し、textとexpression draftに分けます。raw stringはguardで除外されます。

scannerは`{{`と`}}`をliteral braceとして扱い、single `{`でdepthを一つ上げます。内側のnested braceもdepthで数えます。閉じないopening brace、対応しないclosing brace、empty `{}`はstructured parser diagnosticになります。

ここでscannerが扱うのはfull tokenizationではなくcharacter-levelのbrace balanceです。expression内のstringやcommentにbraceがある場合の挙動は、この単純scannerのtestで確認すべき境界になります。

### 埋め込み式はwrapper functionとして再parseされる

expression draftは単独expression parserへ直接渡されません。次の形のsourceを組み立てます。

```text
fn __reml_interpolation__() = {expression source}
```

それを`ParserDriver::parse`へ再投入し、最初のfunction bodyを取り出します。diagnosticが一件でもあれば、外側string spanを持つ「文字列補間内の式を解析できません」というfatal diagnosticへ包み直します。

これは再帰的にlexer、parser、post-normalizationを通ります。補間式自身が補間stringを含めば、inner parseでもnormalizerが働きます。再帰の深さとerror span policyを理解するうえで重要な実装事実です。

### inner spanは外側string spanへ上書きされる

wrapper sourceのoffsetはoriginal source offsetと対応しません。そのため、取り出したExpr treeへ`overwrite_expr_span`を再帰適用し、すべてをouter string spanへ置き換えます。これにより架空のwrapper位置を外へ漏らさずに済みますが、補間内の個別token位置も失われます。

診断がstring全体をunderlineするのはこのpolicyに整合します。一方、補間式中の特定operatorだけを精密に指すIDE機能には不足します。将来改善するなら、decoded string index、raw source index、wrapper prefix lengthのmappingを明示的に持つ必要があります。

### ウォークスルー17――`"answer = {a + b}"`

<!-- walkthrough -->

main parserはString literal nodeを作ります。scannerはそれをText `answer = `とExpr draft `a + b`へ分割します。wrapper parseでbodyはBinary Addになります。成功すると元のExprKindをInterpolatedStringへ置換し、segmentsはTextとboxed Exprになります。

Binaryと左右identifierのspanはすべてouter string literalと同じになります。木の意味構造は細かい一方で、位置構造は粗いです。この非対称を知っていれば、hoverのnode選択がstring全体へ寄る理由を追跡できます。

### 全variant巡回は保守コストを持つ

`normalize_expr_string_interpolation`はCall、Binary、IfElse、Match、Block、Handle、InlineAsm、LlvmIrなど多数のvariantへ手書きで降ります。新ExprKindを追加しwildcardで吸収してしまうと、その下のstringが正規化されない可能性があります。

さらにDeclKind::ImplやModuleは専用の再帰を持ちます。型record defaultのようなcross-edgeがすべて巡回されているかもreview対象です。AST visitor frameworkがない場合、こうしたpassごとの巨大matchが同期点になります。

### 正規化とdesugarを混同しない

ここでの正規化は主にtree shapeとembedded syntaxを整えます。forをwhileへ、pipeをcallへ落とすようなsemantic desugarとは段階が違います。元のExprKindを保つものが多く、後段はsource constructを認識できます。

pass boundaryを明記すると、bugの所在を切り分けやすいです。raw Chumsky ASTが誤っているのか、normalizerが誤移動したのか、semantic loweringが誤変換したのかを別々に観測できます。

文字列補間では一件でも未閉鎖brace、空式、inner parse errorがあればfatal diagnosticになります。normalizerは成功segmentだけを部分的な`InterpolatedString`へ置換しません。driverもfatal diagnosticがある結果ではmodule valueを`None`にします。recoveryは追加診断を得るための内部継続であり、publish可能な部分成功の別名ではありません。

## 16. エラー回復――失敗を一個の文字列に潰さない

parserの価値はvalid inputを木にするだけではありません。編集中sourceや誤記に対し、どこまでASTを返し、何を期待していたかをstructured informationとして返します。Reml parserはChumsky `Simple<TokenKind>`、整形済みerror、FrontendDiagnostic、legacy ParseErrorという複数層を持ちます。

```mermaid
flowchart LR
    C["Chumsky Simple"] --> F["FormattedSimpleError"]
    F --> D["FrontendDiagnostic"]
    F --> L["legacy ParseError"]
    D --> P["ParseResult diagnostics"]
    L --> P
```

### `parse_recovery`はASTとerror listを同時に返しうる

main grammarはall-or-nothingな`parse`ではなく`parse_recovery`を呼びます。戻り値はoptional ASTとerror listです。したがって、syntax errorがあってもrecoveryに成功した領域のModuleが得られる場合があります。driverはerrorをdiagnosticへ変換しつつ、ASTへの正規化とtraceを続けます。

`ParseResult.value.is_some()`だけでcompile successを判定してはいけません。diagnosticsのseverityも見ます。逆にerror一件でvalueを必ず捨てるconsumerはIDEが利用できるpartial structureを無駄にします。

### expected setを人間向けsummaryへする

`format_simple_error`はUnexpected/Unclosedを共通messageへ変換し、Customはそのmessageを使います。詳細は`build_expected_summary`がlabelとexpected token listから作ります。expression contextならtokenをそのまま羅列せず、expression用の期待候補へまとめます。

closing parenthesisが期待されれば「`(` に対応する `)` が必要です」、operator後のexpression contextなら「演算子の後に式が必要です」というcontext noteを付けます。machine-readable alternativesとhumanized noteを両方持つため、CLIとIDEが表示戦略を変えられます。

### ウォークスルー18――`fn f() = 1 +`

<!-- walkthrough -->

lexerはPlusまで正常にtoken化します。additive parserはPlus後にmultiplicative operandを要求しますが、EOFが来ます。Simple errorのexpected setがexpression contextとして要約され、parser diagnosticにexpected alternativesとcontext noteが入ります。

legacy ParseErrorは最初のmapped errorから一件だけ作られます。新diagnosticsは複数を保持できるので、両APIの情報量は同じではありません。`.cut()`はno-opであり、この地点へのcommit flagを実現している根拠にはなりません。

### 最初のerrorだけlegacy fieldへ保存する

mapped_errorsを作るloopで`legacy_error.is_none()`なら`build_parse_error`を呼び出します。以後のerrorsはdiagnosticsへ入りますが、legacy fieldは更新しません。互換API consumerはfirst errorしか見えず、新consumerはdiagnosticsを読むべきです。

`build_parser_reply`もASTがあればReply::Okを優先します。ASTがなければlegacy errorをBoxしてErrを返し、どちらもなければzero-span empty errorを作ります。FRP-like Reply layerとmain ParseResult layerのerror semanticsを同一と仮定しません。

### recovery controllerはcheckpointごとにまとめる

`StreamingRecoverController`はstreamingがdisabledなら各errorを即diagnosticへpushします。enabledならPendingRecoverへ蓄積し、次のerrorを`absorb`でmergeします。checkpoint_endで一件を確定し、limiterの上限を超える場合は最後のdiagnosticのexpected summaryへ統合します。

現在のlimiterはcheckpointあたり最大1件で生成されます。これはerrorを隠すだけの仕組みではなく、同じ破損地点から派生した期待候補を一つの診断へ凝集し、noiseを抑える仕組みです。ただし異なる根本原因まで同一checkpointに入るなら情報損失になりうるため、checkpoint boundaryが品質を決めます。

### recovered flagとdiagnostic countは別概念

controllerはrecord時に`recovered = true`にします。emit数がmergeで減ってもrecoveryが起きた事実は残ります。ParseResultのrecoveredは「診断が何件あるか」ではなく、回復経路を通ったかをconsumerへ伝えます。

warningやlexer diagnosticが存在してもparser recoveryを使っていない場合があります。status表示ではdiagnostics、severity、recoveredをそれぞれ読みます。

### lexer errorも同じ結果へ合流する

driverはgrammar前にlexer errors/warningsとtoken-based pre-diagnosticsを集めます。invalid character literal、reserved identifier、handle syntax不足など、token列だけで早く発見できるものがあります。parser errorだけを数えてParseResultの全問題を説明してはいけません。

post-ASTにもcfg/use/match guard/rec lambdaなどのcollectorが走ります。ParseResult diagnosticsは単一phaseの出力ではなく、lex、preparse、grammar recovery、normalization、postparse policyの合流点です。

```mermaid
flowchart TD
    L["lexer diagnostics"] --> B["DiagnosticBuilder"]
    P["token pre-checks"] --> B
    G["grammar errors"] --> B
    N["normalization errors"] --> B
    A["post-AST checks"] --> B
    B --> R["ParseResult"]
```

### farthest error offsetは診断spanから導出する

ParseResult構築時、全diagnosticのprimary span endの最大値を`farthest_error_offset`にします。parser internal cursorを直接保存するのではありません。spanなしdiagnosticは候補に入りません。

この値は「もっとも深くparseできたtoken位置」と厳密に同じとは限りません。lexerやpost-check diagnosticが遠い位置を持てば、それも最大値になりえます。field名だけでpackrat parserのfarthest failureと解釈しません。

### unclosed delimiterの診断を守る

`SimpleReason::Unclosed`も基本messageはUnexpectedと同じですが、expected summaryがclosing tokenとcontext noteを補います。括弧、brace、bracket、angle bracketは異なるgrammarに現れるので、少なくともfunction params、call args、type args、record body、match bodyを個別にtestします。

no-op cutの現状では、missing delimiter後に別alternativeが選ばれexpected setが広がる可能性があります。diagnostic snapshotはmessageだけでなくcode、span、alternatives、noteをassertするとregressionを見つけやすいです。

### 部分ASTの品質を測る

recovery testでは「errorが出た」だけでは足りません。error前後のfunctionが残るか、broken functionのheaderだけ残るか、次のtop-level declarationへ同期できるか、spanがzeroへ崩れていないかを確認します。IDE価値は診断数より残存treeの品質で決まります。

またnormalizerはpartial ASTにも走るため、欠損childを想定できるvariantだけを受け取るか検証します。panicしないことは最低条件であり、誤ったarm移動をしないことが次の条件になります。

## 17. packrat・trace・streaming――名前から実装以上を推測しない

parser周辺にはpackrat cache、span trace、stream metrics、stream flowがあります。これらは観測可能性とincremental処理の基盤に見えますが、現在の具体的なdata flowを読んで能力を評価する必要があります。

### `ParserOptions::from_run_config`のmapping

RunConfigのpackratはStreamingStateConfig.packrat_enabled、traceはtrace_enabledへ入ります。同じtrace値がParserOptions.streaming_enabledにも使われます。merge_warningsはmerge_parse_expected、allow_top_level_exprは同名field、lex extensionはidentifier profile/localeへ変換されます。

RunConfigにfieldが存在してもmain grammarのすべてが直接参照するわけではありません。left recursion modeなどpublic configuration layerにある値のactual consumerを検索し、未接続なら未接続として記述します。

### cache記録はparser全体のmemoizationと同義ではない

`record_streaming_error`と`record_streaming_success`はStreamingStateへPackratEntryをstoreし、その後warm consumerを模したlookupを行います。statsやsnapshotからcache activityを観測できます。しかし、このcodeだけを根拠にChumsky grammarの各recursive invocationがcache hitでparseを省略すると説明してはなりません。

現状読めるのは、成功/error spanに対するsampleとexpected summaryがcacheへ記録され、lookup metricsが増えることまでです。真のpackrat memoizationを主張するならgrammar evaluation pathがlookup結果を使ってoutputを返す箇所が必要です。

### trace eventは完成ASTを後から走査する

prefix parserはmodule header/use eventを作ります。main ASTについてはparse成功後に`append_module_trace_events`がModuleをcategory別に巡り、Expr Enter/Leave、effect enter/exit、handler accepted、operation resumeなどを追加します。

つまりevent列の一部はcombinatorが実時間にenter/leaveしたtraceではなく、完成ASTから再構成したsyntax traceです。backtrackingしたalternativeや失敗したbranchの全履歴を表すわけではありません。用途は構文要素の監査・可視化であり、parser profilerとは区別します。

### streaming runnerの所有状態

<!-- book-anchor:parser-streaming-runner -->

Continuationはbuffer、ParserOptions、RunConfig、StreamFlowState、cursor、chunk_sizeを所有します。`resume(more)`はmoreをbuffer末尾へappendし、同じrun functionへ渡します。StreamOutcomeはCompletedまたはPendingで、PendingはContinuationとDemandHintとmetaを返します。

DemandHintにはminimum bytes、preferred bytes、resume hint、reasonがあります。これはcallerとのflow-control contractであり、AST nodeではありません。

### 実際には毎回buffer全体をparseする

`run_stream_from_continuation`はnext cursorを計算しますが、ParserDriverへ渡す引数は`&continuation.buffer`です。`buffer[..next_cursor]`ではなく全体であり、前回ASTやChumsky continuationも再利用しません。cursorはPending/Completedを決める進行指標として働きます。

```mermaid
flowchart TD
    C["Continuation: whole buffer"] --> P["ParserDriver parses whole buffer"]
    C --> N["cursor += chunk_size"]
    P --> M["meta/result"]
    N --> Q{"cursor < total_len?"}
    Q -->|yes| D["Pending + DemandHint"]
    Q -->|no| O["Completed"]
```

したがって現在のrunnerを「chunkごとにtoken/ASTを増分再利用するincremental parser」と呼ぶのは正確ではありません。全buffer再parseを伴うscheduling facadeであり、flow stateと結果metadataを継続します。

### ウォークスルー19――chunk size 4、buffer length 10

<!-- walkthrough -->

初回はnext cursor 4を計算しますが、10 bytes全体をParserDriverへ渡します。cursor 4はtotal 10未満なのでPendingになります。resumeで追加文字がなくても次回は同じ10 bytes全体を再parseし、cursor 8で再びPendingになります。三回目も全体をparseし、cursor 10でCompletedになります。

これはpartial source 4/8/10 bytesを順にparseする挙動ではありません。testがPending回数を確認してもincremental AST reuseを証明しません。performance testではParserDriver call回数とinput lengthを測るべきです。

### chunk size 0は即Completed

extension `stream.chunk_size`がないか0ならnext cursorはtotal_lenとなり、一回のparse後にCompletedを返します。bufferがemptyでも同じ分岐です。resume hintはRunConfig extensionからoptional stringとして取るだけで、parser decisionへ影響しません。

### streaming recoveryとrunnerを分けて読む

StreamingRecoverControllerのenabledとStreamingRunnerのchunkingは関連しますが、別部品です。options.streaming_enabledはRunConfig traceから設定される経路があり、runnerはstream_flowをoptionsへ注入します。chunk sizeがpositiveだから必ず特定recovery modeになる、とfield名だけで結び付けません。

各layerのcontractを整理すると、Continuationは再開入力とcursor、StreamingStateはcache/trace metrics、RecoverControllerはdiagnostic coalescing、ParserDriverはfull parseを担当します。将来、真のincremental parserへ変える際もこの分離が移行点になります。

LSPのranged editを安全に適用できることと、incremental reparseは別の能力です。現行は不正UTF-16 rangeをfail-closeし、編集後sourceを全文再解析します。green tree、persistent parser cache、subtree identityは持たないため、batch結果との同値性を保つ方を選んでいます。streaming APIの存在をproduction incremental parserの証拠にしません。

## 18. テストから変更手順まで――読めたことを壊れにくさへ変える

source readingの完了条件は、主要enumを説明できるだけではありません。代表入力をtokenからASTへ追い、invalid inputのdiagnosticを予測し、変更時にどのtestを追加するか判断できることです。

### この分冊で確認したtest群

parser integrationとinline assembly parserを実行し、前者12件、後者2件が通過しました。streaming runner testは2件が通過しました。さらにlibraryの`parser::driver::` filterでは現行10件が選択されました。basic roundtrip、phase-1 samples、streaming recoveryに加え、base literal、interpolation scanner、delimiter failure、fatal時のAST非公開、非zero cursorを固定します。

これはfrontend全testの通過を意味しません。filterを誤って0件選択した実行も検証には数えません。「cargo testが成功した」ではなく何件が実行されたかを記録するのがevidenceの基本です。

### positive testはAST shapeまで見る

`parse.is_ok`相当だけでなく、Moduleのどのvectorへ入ったか、ExprKindのroot、operator association、span、optional fieldをassertします。特にcategory separation、arrow tuple expansion、resume special case、nested match normalizationは表層受理だけではregressionを見逃します。

precedence testなら`1 + 2 * 3`のrender文字列だけでなく、root Add/right Mulをpattern matchします。powerはright association、comparison chainはreject、postfix chainはsource orderという不変条件を明示します。

### negative testは診断構造を見る

missing operand、unclosed delimiter、invalid interpolation、bad trait reference、top-level expr policyを用意し、code、domain、severity、primary span、expected alternatives、context note、recoveredを確認します。message全文だけのsnapshotは文言改善で壊れやすく、構造的regressionと区別しにくいです。

partial ASTが返るcaseでは、次のdeclarationが残ることもassertします。recovery qualityを長期的に守るには、error countより同期後のtreeが重要です。

### source-mapに沿った変更の切り分け

public API契約を変えるなら`api.rs`、node shapeなら`ast.rs`、grammar/normalization/recoveryなら`mod.rs`、Pending/Completed contractなら`streaming_runner.rs`が主戦場です。ただし一ファイルだけで完結するとは限りません。producerとconsumerを検索し、coverage ledgerの対象を跨いで追います。

V04の範囲外であるindex adapterやLSP表示は次分冊で扱います。それでもparser changeがdiagnostic schemaやindex抽出へ影響する可能性はhandoffへ残します。分冊境界は依存関係の不存在ではなく、解説の中心を定めるための境界です。

### 読者演習1――新しいpostfixを設計する

optional chainingのようなpostfixを追加すると仮定し、TokenKind、Postfix enum、fold arm、ExprKind、span union、render、trace、visitor、precedence testを列挙してみます。call/index/fieldと同じsource-order foldへ入れてよいか、`?` propagationとの並びをどうするかを決めます。

実装前に`a?.b(c)[0]?`の期待ASTを手書きすると曖昧さが見えます。parser combinatorはその木を作る機械であり、木を決めずにchoiceだけ足すと後で意味がぶれます。

### 読者演習2――精密な補間spanを考える

現在はinner tree全体をouter spanへ上書きします。raw string token内のbyte offset、escape decode前後のmapping、wrapper prefixの三つをどう対応付ければ`a +`のPlusだけを指せるか設計します。UTF-8とescaped braceを含むcaseを忘れません。

source map objectを導入するなら、diagnosticとAST spanの双方が同じmappingを使うべきです。局所patchではなくposition modelの変更になります。

### 読者演習3――真のincremental parseへの移行

現runnerはwhole-buffer reparseです。token cache、changed range、parser memo table、AST subtree identity、diagnostic invalidationのどれをContinuationへ持たせるか考えます。cursorを実input slice boundaryとして使うだけでは、incomplete tokenやUTF-8 boundary、open delimiterの扱いが残ります。

現状のAPI名を保ったまま内部を進化させられる部分と、ParseResult/metrics contractの変更が必要な部分を分けます。この演習は「実装済み能力」と「将来設計」を混ぜない訓練でもあります。

### 最終読解地図

```mermaid
flowchart TD
    API["api.rs: contract"] --> D["ParserDriver"]
    D --> L["lexer + prechecks"]
    L --> G["mod.rs grammar"]
    G --> A["ast.rs owned AST"]
    A --> N["normalization"]
    N --> E["diagnostics + legacy error"]
    N --> TR["trace/cache metrics"]
    E --> R["ParseResult"]
    TR --> R
    SR["streaming_runner.rs"] --> D
```

この地図の中心は、ParserDriverが四種類の責任を束ねていることにあります。字句結果の受け取り、Chumsky grammarの実行、AST post-processing、診断とobservabilityの包装です。ASTはsemantic consumerに便利なowned treeだがlossless CSTではありません。recoveryはpartial treeを活かすが、cutは現時点でcommit semanticsを実装しません。streaming runnerは継続APIを持つが毎回full bufferをparseします。

この四つの限定を含めて説明できれば、読者は関数名から機能を想像する段階を越え、actual control/data flowから挙動を判断できます。新構文を追加するときも、tokenからgrammar、AST、normalizer、diagnostic、trace、stream wrapper、testまで変更線を引けます。それが本分冊の到達点です。

## 19. 公開APIを呼び出し側から読む――値、残入力、失敗位置

ここまでproducer側からparserを読んできました。今度はlibrary callerの立場へ反転し、`api.rs`の型が何を約束し、main driverとの間にどのような段差があるかを詳しく追います。この段差を理解すると、新しいentrypointを増やすときに既存の型を無理に流用せずに済みます。

### `Input`はsourceそのものではなくoffset付きviewである

`Input<'src>`は`&'src str`と現在offsetを組にします。sourceを所有しないためcloneが軽く、同じ文字列の異なる開始位置を表せます。`rest()`はoffset以後のsliceを返し、`is_empty()`はoffsetがsource length以上かで判定します。ここでoffsetはbyte単位であり、UTF-8 code point番号ではありません。

重要なのは、型自身が任意のoffsetを常にvalid UTF-8 boundaryへ矯正するわけではないことです。呼び出し側が日本語文字の途中を指すoffsetを作り`rest()`でindexすれば、Rust string slicingの前提に触れます。parserがtoken spanから得たboundaryを使う通常経路と、公開constructorを任意値で呼べる契約を分けて考える必要があります。

`advance`は増分をsaturating additionします。usize overflowでwrapしない利点はあるが、source lengthへclampすることとは違います。offsetが末尾を越えても`is_empty`はtrueになる一方、`rest`が安全になる保証は別です。この差はsmall helperの名前だけでは見えません。

### `State`は入力だけでなく設定と観測を束ねる

StateはInputを抱え、RunConfigやparser実行に必要な状態を運びます。古典的なstate-threading parserでは、各parserがStateをmutableに受け取り、成功なら値と消費位置を返し、失敗ならerrorを返します。Remlの`Parser<'src, T>` aliasも`fn(&mut State<'src>) -> Reply<T>`という形でそのモデルを表します。

しかしmain module grammarのcombinatorはChumsky stream上で動きます。したがってStateのmethodを読んだだけでは、実際のexpression parserが一tokenずつこのoffsetを更新すると結論できません。API vocabularyは公開contractや互換bridgeに使われ、grammar engineの内部状態はChumsky側にあります。

この二層は悪い重複と即断できません。callerへ安定したresult/config型を見せつつ、内部grammar libraryを交換するための境界になり得ます。一方、config fieldが両層で意味を持つならmapping漏れが起こります。設計評価にはproducer/consumer countが必要です。

### `Reply::Ok`の`consumed`を成功そのものと混同しない

Replyの成功variantはvalue、span、consumedを持ちます。成功したが入力を消費しないparserは理論上あり得ます。たとえばlookaheadやoptional parserのempty成功です。失敗variantはerror、consumed、committedを持ち、どこまでalternativeへ戻れるかを表現する語彙を備えます。

ところがmain bridge `build_parser_reply`はASTがあればsource全体spanと`consumed: true`を返します。個々のproductionが何文字消費したかを再現するものではありません。ASTがなければlegacy errorを使い、`committed`はそのerror fieldを写します。このReplyをfine-grained combinator traceとして読むのは用途外です。

### `ParseResult`はcompiler-facingな合流点である

ParseResultはoptional valueだけでなく、diagnostics、tokens、recovered、legacy error、farthest offset、packrat cache/stats/snapshot、stream metrics、span trace、flow state、RunConfig、trace eventsをまとめます。これは単純な`Result<Module, ParseError>`より大きいです。compiler、CLI、IDE、監査、性能観測という異なるconsumerが一回のparseから必要情報を選べます。

代償は、各fieldのorigin phaseが異なることです。tokensはlexer、valueはgrammarとnormalizer、diagnosticsは複数phase、trace eventsはprefixとAST後走査、packrat情報はStreamingState、run_configは入力設定のechoです。ParseResultをserializeしただけでは、どのfieldが因果上どこから来たかは説明されません。本分冊のdriver図が必要になる理由です。

### valueとdiagnosticsの四象限

callerは少なくとも四つの状態を考えます。valueあり・errorなしは通常成功です。valueあり・errorありはrecoveryされた部分ASTです。valueなし・errorありは構造を回収できない失敗です。valueなし・errorなしは通常想定しにくいが、bridgeはfallback errorを用意します。

warningだけがある場合はvalueあり・diagnosticありでもcompile可能かもしれません。したがって「diagnosticsがemptyか」だけでexitを決めずseverityとpolicyを見ます。`recovered`もdiagnosticの存在ではなくgrammar recoveryの経験を示します。API callerの正しい分岐はboolean一個では表せません。

```mermaid
flowchart TD
    R["ParseResult"] --> V{"value?"}
    V -->|yes| S{"error severity?"}
    V -->|no| F["parse failure handling"]
    S -->|none/warning| C["next compiler phase"]
    S -->|error| P["partial AST for tooling"]
```

### `require_eof`と実grammarのEOF

RunConfigにはrequire_eofがある一方、module parserはtoken stream末尾のEndOfFileを明示的に要求します。public config fieldがあるからといって、main Module parserがEOFをoptionalに切り替えるとは限りません。別のsmall parser APIや将来のentrypointがそのfieldを使う可能性もあります。

設定項目を解説するときはdefault値、mapping、actual branchの三点を揃えます。default表だけを掲載すると機能カタログになり、今回避けるべき前書き型の原稿へ戻ってしまいます。

### `consume_to_end`の前提を読む

State helperはsource全体長を現在offsetへ加えません。現行実装は`source.len().saturating_sub(offset)`で残byte数を求め、その分だけadvanceします。method名だけでなく式を読み、非zero offsetの具体値でも確認します。

たとえばlength 10、offset 3ならremainingは7、advance後は10です。専用test`consume_to_end_stops_at_source_length_from_nonzero_offset`がこの境界を固定します。ただしoffset 13のような不正Inputを末尾へclampする契約ではありません。checked Input APIで範囲とUTF-8境界を先に確かめます。

### API変更を互換性の観点で考える

ParseResultへfieldを追加するだけなら内部consumerはcompile errorで気づきやすいが、serde表現やexternal clientにはversioningが要ります。Replyのvariant field変更はpattern matchを壊します。RunConfig default変更はsource変更なしにparser behaviorを変えます。Input offset semantics変更はpublic helperのedge caseを変えます。

そのためAPI reviewでは、Rust compile compatibility、serialized data compatibility、behavioral default compatibility、diagnostic compatibilityを分けます。parserは入力が不正なときほどtoolingに使われるので、成功経路だけのsemver判断では足りません。

## 20. grammarを一行ずつ展開する――combinator式から手続きへ

combinator codeに慣れない読者には、method chainが一度に実行される魔法の式に見えます。実際には、小さなparserの入力・出力を型で接続したprogramです。ここでは典型的な形を手続きへ翻訳し、error位置とAST生成の瞬間を読みます。

### `then`は二つの結果をtupleにする

`p.then(q)`はまずpを読み、続く位置からqを読み、両方成功すれば`(p_value, q_value)`を返します。method chainが三段ならnested tupleになります。map closureのpatternにparenthesesが多いのは、このnested shapeを分解するためです。

たとえばif parserのheadはkeyword spanとcondition Exprのtupleを作ります。さらにthen branchをthenでつなぐと、closure patternは`((if_span, condition), then_branch)`となります。closureの括弧を追えば、それぞれの値を作ったparserを逆算できます。

### `ignore_then`と`then_ignore`はtokenを認識して捨てる

keywordやdelimiterは文法上必須でもAST valueとして不要なことが多いです。`keyword.ignore_then(p)`はkeywordを確認してpの値だけ返します。`p.then_ignore(close)`はpの値を保ちcloseを確認します。

「捨てる」とは、tokenを読まないという意味ではありません。missing closeならそのparserが失敗し、expected setへclose tokenが入ります。ただし成功ASTにはclose位置の専用fieldが残りません。syntax validationとconcrete preservationの差です。

### `or_not`は失敗をすべてNoneにするとは限らない

optional parserは対象が始まっていなければNoneで成功します。しかし対象prefixを一部読んだ後のfailureをどこまで戻すかはparser libraryのbacktrackingとcommit semanticsに依存します。Remlの`.cut()`がno-opである以上、「keywordを見た後は必ずhard error」という説明はsourceから出せません。

optional else、optional type annotation、optional defaultは、欠落が合法なNoneと、途中まで書かれた壊れた構文を区別する必要があります。negative testはprefixなしとprefixあり未完了を分けます。

### `repeated`はzero件成功による停止を持つ

item parserのrepeatedは、次itemが始まらない地点でlistを返します。module_itemがzero件でも、その後EOFがあればempty Moduleを作れます。逆に未知tokenが来た時、item listがそこで正常停止してEOF期待errorになるか、item内部errorになるかでdiagnosticの文脈が変わります。

repeated内parserが入力を消費せず成功すると無限loopの危険があります。combinator libraryは防御を持つ場合があるが、grammar writerは各iterationのprogressを確認します。optional parserだけをそのままrepeatedしないという基本則がここにあります。

### `separated_by`とtrailing comma

parameter、argument、tuple、record field、generic argumentはseparator parserを共有しますが、`.allow_trailing()`の有無は異なり得ます。`(a,b,)`を受けるかはAST Vecの型からは分かりません。production chainを見ます。

trailing comma tokenは成功後に消えるので、ASTだけでは有無を復元できません。一要素tupleの判定にcommaが意味を持つなら、tuple parser側が要素数や専用alternativeで構造差を保存する必要があります。

### `map_with_span`は入力rangeをnodeへ付ける

通常mapはvalueだけを見ます。map_with_spanはそのproductionが覆ったtoken stream rangeもclosureへ渡します。Rangeは`range_to_span`でcompiler Spanへ変換されます。child unionでspanを作るproductionと、parser rangeをそのまま使うproductionが混在します。

rangeには捨てたkeyword/delimiterも含まれる可能性があります。たとえばfunction typeのspanは`fn`からreturn type末尾まで、binary helperのspanはleft/right unionでoperator間を含みます。underlineの開始位置を調整するときはconstructor方式を確認します。

### recursive placeholderのdefine

expressionとtypeは互いを参照する箇所があります。先に`Recursive` placeholderを作り、後でdefinitionをdefineすることで循環を組み立てます。Rustの通常関数再帰とは違い、parser valueのgraphを初期化する手順です。

define前にcloneして各subparserへ渡すため、source上の宣言順は実際の文法依存順と一致しません。type record defaultがexpressionを呼び、expression castやlambda annotationがtypeを呼びます。相互参照を図にすると長大なmod.rsの見通しがよくなります。

```mermaid
flowchart LR
    E["Expr recursive handle"] --> T["type annotations/casts"]
    T["Type recursive handle"] --> D["record default Expr"]
    D --> E
```

### `.boxed()`は文法意味ではなくRust型を管理する

多数のchoiceとclosureを組み合わせるとparserのconcrete Rust型が巨大になります。boxedはtype erasure/heap allocationで扱いやすい型にします。precedenceやcommitを変えるoperatorではありません。

performanceを論じるならboxed箇所のallocationとdynamic dispatch候補を測る必要があるが、sourceにboxedがあるだけでbottleneckと断定しません。compile-time type sizeを抑える設計上の理由もあります。

### choice orderingを実例で読む

literalとidentifierのように先頭tokenが異なるalternativeはorderingの影響が小さいです。tuple/paren/unitのようにLParenを共有するalternativeは影響が大きいです。typed recordとrecord、function declarationとlambdaなどもprefixを共有します。

各alternativeがどこまで読んで戻れるか、map前にvalidationするか、try_mapでcustom errorにするかを確認します。orderingを変える修正はpositive acceptanceだけでなく、ambiguous inputのAST shapeとbroken prefixのdiagnosticを変え得ます。

### ラボ――`foo(1, 2).bar[0]?`を手続き化する

atomのidentifier parserがfooを返します。postfix repeatedの第一回はcall argsを読み、Postfix::Callを作ります。第二回はseparatorとfield identifierからField、第三回はbracket内Int expressionからIndexを作ります。repeated終了後、foldがそれらをbaseへ順番に適用します。

その後Question repeatedが一件あり、完成したIndex全体をPropagateで包みます。途中nodeのspanはbaseとpostfix spanのunionで伸びます。もし`bar`後の`[`が閉じなければIndex postfixが失敗し、どこまで既存Call/Fieldを部分ASTに残せるかはrecovery戦略の対象になります。

この一例だけで、atom、repeated、choice、fold、recursive Expr、span union、error boundaryが一続きになります。combinatorを理解する最短路はoperator名を暗記することではなく、一入力をnested tupleとfold accumulatorへ書き下すことです。

## 21. Pattern・Type・Exprを横断比較する――同じ記号、異なる役割

巨大grammarを網羅するにはvariantを順番に列挙するより、同じ表層記号が三つの文脈でどう変わるかを比較するとよいです。parentheses、bracket、brace、identifier、bar、literalはPattern、Type、Exprのすべてに現れるが、作るnodeと後段責務が違います。

### parenthesesはgrouping情報を失うことがある

expressionの`(x)`はinner Exprを返し、専用Paren nodeを作りません。tupleはcommaと要素数で別nodeになります。typeではparentheses内のTypeTupleElement列をTupleにし、arrow左辺ならFn paramsへさらに変換します。patternではtuple destructuringとしてPatternKindを作ります。

同じ`(x)`でも文脈によりgrouping、one-element tuple可否、parameter listの解釈が変わります。token列だけを局所的に見ず、caller productionがexpr/type/patternのどのhandleを要求しているかを見ます。

### bracketはcollection value、access、collection type、patternになる

expression atomのbracketはarray literalなどを作り、postfix位置のbracketはIndex accessを作ります。type位置の`[T]`はSlice、`[T; N]`はArrayになります。pattern位置ではslice/array destructuringとrest patternを表せます。

`a[b]`の二つのidentifierはtarget Exprとindex Exprであり、`[A; 4]`のAはTypeAnnot、4はTypeArrayLengthです。AST field型を見れば文脈差が明確になります。source formatterだけを作るならtoken差、typecheckerを作るならnode差が重要です。

### braceはrecordだけではない

expressionではblock、record literal、typed record literalなどがbraceを共有します。typeではrecord fields、declarationではstruct/effect/module/trait/impl bodiesがあります。patternでもrecord destructuringがあります。

先頭keywordやtype name、field colon/assign、body itemの形でalternativeが分かれます。braceを見た時点でcutして一形式へ固定できるとは限らず、現cutはno-opです。ambiguityを解消するのはchoice orderingと内部token sequenceです。

### identifierのuppercase/lowercase制約

constructor pattern、type name、module path、value variableでは期待されるidentifier categoryが異なります。parserはlower/upper/qualified helperを使い分ける一方、一部のkeyword tokenをfield名やpath segmentとして例外的に許します。lexerのTokenKind::Identifier一種だけで大文字規則の全貌は決まりません。

source sliceから実文字列を再取得してcaseやnameを作る経路では、Token.lexeme metadataが常に使われるわけではありません。identifier normalizationを変更するならlexer生成値とparser source rereadの両方を監査します。

### barはor-pattern、union、lambda、match arm markerになる

pattern grammarのbarは複数patternの選択を表し、Type grammarのbarはunion variantをまとめます。bar-lambdaではparameter delimiter、match armではoptionalな先頭markerになります。さらにpipe-forwardは別のTokenKindで、expression precedenceの最下層付近にあります。

記号表だけではこれらを区別できません。現在のrecursive parserと周囲のkeywordがcontextを与えます。error summaryでbarをhumanizeするときも、「union variant」「match arm」などのlabelを付けられるかが診断品質に影響します。

### literal decodeは三経路で一致を確認する

integerやstringはExpr literal、Pattern literal、Type literalになり得ます。意味的には同じsource spellingでも、各map closureが別のhelperや直接parseを使う場合があります。underscore除去、base prefix、escape、raw kind、overflowの処理が揃っているかを横断testします。

ASTにはraw textを残すvariantとdecoded valueだけのvariantがあります。rawを残せばdiagnosticやcanonicalizationで再解釈できるが、consumerがvalueだけを見ると不一致が顕在化します。literal仕様変更はlexer metadataだけで完結しません。

### Patternのbindingとconstructorを区別する地点

lower identifierは通常variable binding、upper/qualified nameはconstructorとして扱われやすいです。constructor後のparenthesesやrecord payloadがsubpatternsを所有します。wildcard underscoreは値をbindしない専用variantです。

or-patternでは各alternativeが同じbinding setを作るべきというsemantic制約があり得るが、parserは主にtreeを作ります。`Some(x) | None`でxが片側だけにある問題をsyntax errorにするかtype/semantic errorにするかは後段contractを確認します。

### range patternとbinary range expression

pattern rangeはlower/upper boundをpattern/literalとして保持し、値照合の範囲を表します。expressionの`..`はprecedence ladderでBinary operatorとしてfoldされます。似たtokenでもAST variantは異なります。

range expressionがrepeated left foldを許すなら`a..b..c`もnested Binaryになり得る一方、range patternの個数制約は別productionです。language spec上同じrange概念でもparser実装は二経路を持ちます。

### Typeのnamed union variantとEnum declaration

TypeKind::Unionはbarでnamed payload variantを持てます。Enum declarationもvariantとpayloadを持ちます。両者は似ているが、visibility、attributes、generic params、where clause、declaration identityの有無が違います。

consumerがexhaustiveness checkingを実装するとき、inline union typeとnamed enumの双方を共通semantic representationへlowerするかもしれません。しかしparser AST段階ではsource constructを分けて保存します。早すぎる統合はdiagnostic用spanやnameを失います。

### functionのparameter patternとfunction typeのparameter label

value-level Function parameterはPattern、optional TypeAnnot、default Exprを持ちます。function type parameterはoptional labelとTypeAnnotを持つが、destructuring Patternやdefault valueは持ちません。同じparentheses内のcomma listでも情報量が違います。

arrow shorthandがtuple element labelをFn.param_labelsへ移す正規化もあります。function declarationのParamとTypeKind::Fnのparamsを同じ型と仮定すると、pattern/defaultを表せないか、型側に不要情報を持ち込みます。

### 三文脈比較をdebugへ使う

unexpected tokenが出たとき、まずlexer TokenKind、次に現在の文脈handle、最後にそのhandleのchoice alternativesを確認します。たとえばrecord default expressionでtype error風のdiagnosticが出るなら、parserがcolon後のTypeからassign後のExprへ正しく切り替わったかを見ます。

AST JSONが期待と違うときは、同名variantではなくRust field型を追います。PatternのIdentとExprのIdentifierを混同していないか、TypeのLiteralとExprのLiteralを混同していないかを確かめます。この比較法は3,000行を超えるast.rsを実務的に横断する索引になります。

## 22. 宣言一件を最後まで追う――functionを例にしたproducer監査

宣言parserの一覧を理解したつもりでも、fieldがどこで生まれるかを説明できなければ変更には弱いです。ここではfunction一件を、decorator、signature、body、Module格納、traceという五段階に分解します。同じ読み方をstruct、trait、effectへ転用できます。

### 先頭attributeは本体より前に集める

attribute parserはnameとargument expressionを読み、`attr_list = attribute.repeated()`として宣言の前へ置かれます。本体raw parserはattributeを知らず、外側のmapが完成したFunctionまたはDeclへattrsを代入します。この順序により、attribute argument中のexpression errorとfunction signature errorは別のproductionから生じます。

attributeを新しい宣言種別で許すには、共通parserを定義しただけでは足りません。module_item choiceへ入れる最終parserがattr_list wrapperを通っているかを見ます。raw parserを直接mapすれば構文上attributeが到達不能になります。

### visibilityはabsenceをPrivateへ具体化する

`pub`はPublicへmapされ、optional結果のNoneはPrivateへ置き換えられます。ASTは「visibility keywordなし」をNoneで保持せず、semantic defaultを具体的enumへ正規化します。original spellingを再現する情報は減るが、後段はdefault計算を繰り返さずに済みます。

将来package visibilityなどを足すならTokenKindとenum variantだけでなく、absence defaultとの順序、nested module内policy、renderを更新します。Public/Privateの二値を前提とするconsumerも検索します。

### signatureは複数のoptional構文を束ねる

function名、generic params、parameter list、return type、effect annotation、where clause、asyncなどは一つずつ小parserとして作られます。then chainのnested tupleをmap closureがFunctionSignatureへ再配置します。ここはfieldの取り違えがcompile型だけでは見つからない場合があります。同型のVecやOptionが隣接するからです。

map closureを読むときは、tuple patternの各変数へ「どの直前parserから来たか」を注釈して紙に書きます。次にsignature constructorの同名fieldへ線を引きます。長いchainを目で横読みするより確実です。

### parameter spanはparameter全体ではない

Paramはpattern、optional type、optional defaultを持ちますが、constructorはspanにpattern.spanを入れます。`x: LongType = default()`でもParam spanはxだけを指し得ます。type/defaultは自身のspanを別に持ちます。

diagnosticがparameter全体をunderlineしたいなら、child spanをunionするかsource parser rangeを保存する必要があります。現fieldを使うconsumerの表示を確認せずにspan policyだけを変えると、snapshotやLSP rangeが変わります。

### generic inline boundsとwhere clauseの非対称

generic parameter parserは`T: TraitA + TraitB`を読み取ってもmap結果としてIdentだけを返します。where clauseはWherePredicateをVecへ保存します。したがってsyntax acceptance testだけではinline boundsの情報消失を検出できません。

AST shape testでgeneric parameterとboundsの両方を期待すれば、現在のmodelとの不一致が明らかになります。これは本文で実装を批判するためではなく、仕様を実装済みと誤報しないための観測です。改善するならGenericParam専用struct導入の破壊半径を見積もります。

### bodyはどのexpressionでもよい

function bodyにはblockに限定される経路と、equals後のexpressionを許す経路があります。literal一個、if、match、lambda、performもExprとして同じfieldへ入ります。型検査はbody rootの種類によらずreturn typeと整合させます。

body parserを狭める変更は表層文法だけでなく、interpolation wrapperが作る`fn __reml_interpolation__() = expr`にも影響します。内部synthetic sourceがpublic grammarを再利用しているため、function syntax変更時には補間testも回します。

### spanはsignature開始からbody終了へ広げる

Functionを組み立てる箇所ではsignature span startとbody span endから全体spanを作ります。leading attributeがfunction spanへ含まれるかはwrapperのmap方式次第で、attribute自身は個別spanを持ちます。visibilityやasyncがsignature startへ含まれるかどうかも、signature constructorで確認します。

source navigationで「宣言へジャンプ」はname span、「宣言全体をfold」はfunction span、「attributeを表示」はattribute spanを使い分けます。同じnodeに複数粒度の位置があるのはtoolingに有益です。

### ModuleItemへ包まれて初めてtop-levelへ届く

完成したFunction parserは`.map(ModuleItem::Function)`され、recursive module_item choiceへ入ります。この接続がなければunit testでfunction parser単体が成功してもfile parseから到達できません。private subparserを直接testしにくい構造では、top-level fixtureが接続testになります。

collectorはsource order listからfunctions vectorへpushします。nested moduleでも同じcollector closureを使います。functionがimpl itemの場合はModule.functionsではなくDeclKind::Implのitemsへ入るため、同じFunction型の所有経路が複数あります。

### traceは格納後にbodyへ降りる

append_module_trace_eventsはModule.functionsを走査し、parameter defaultがあればそのExprをtraceし、bodyもtraceします。signatureの型注釈すべてを同じ粒度でevent化するとは限りません。trace event coverageとAST coverageは一致しません。

新しいFunction fieldへExprを追加したらtrace walker、interpolation normalizer、nested match normalizer、semantic visitorが降りるかを確認します。owned treeへfieldを足すだけでは横断passが自動追従しません。

### function parse失敗を三地点に分ける

名前の前で失敗すればfunction alternative自体が選ばれない可能性があります。parameter開始後のmissing closeはRParen期待、return arrow後のmissing typeはtype期待、body introducer後のmissing expressionはexpression期待になります。同じ「関数が壊れた」でも同期地点が異なります。

次のtop-level declarationを残せるかは、どの地点でrecovery tokenを探すかに依存します。negative fixtureはheader、parameter、annotation、bodyを別々に壊します。診断文一種類で済ませるとpartial AST品質を測れません。

### structへ読み方を転用する

structならattribute/visibility/generic/whereまで共通し、bodyでrecord fieldsかtuple elementsを選びます。fieldにはname/type/default/visibility/attributeなどがあり得ます。Functionのparameter listを読んだ方法でseparated_by、trailing comma、span、map tupleを追えます。

違いはModuleItem::Declへ包まれDeclKind::Structになること、bodyがExprではなくfield dataであることです。normalizerがfield default expressionへ降りるかはFunction bodyと別match armを要します。

### effectへ読み方を転用する

effect declarationはname、optional tag、operation listで、operationはattribute、contextual keyword、name、optional type signatureを持ちます。Function bodyに相当するExprはありません。ModuleItem::Effectとして専用vectorへ入ります。

operation keywordのtoken化が専用KeywordOperationかIdentifierかという違いはhelperが吸収します。lexer vocabularyを変えた時にeffect parserだけが壊れる可能性があるため、contextual keyword testは宣言producerの接続testでもあります。

### 宣言監査のチェックシート

一件の宣言について、開始token、decorator、名前、generic、parameter/field、type、body、span、最終AST variant、ModuleItem wrapper、collector destination、nested occurrence、normalizer、trace、render、positive/negative testを埋めます。この十五項目を埋めれば、単なるvariant一覧より深いcoverageになります。

全宣言へ同じ長さの本文を割く必要はありません。共通構造をFunctionで精読し、struct/effectでは差分を説明します。情報量を保ちながら水増しを避ける方法です。

## 23. 回復結果を症例別に読む――診断一件の背後にある分岐

error recoveryは抽象的に「できる」と書くだけでは品質を評価できません。入力のどこが壊れ、lexerは何を返し、prefix scanはどこまで進み、ChumskyはASTを返したか、normalizerとpost-checkが何を追加したかを症例ごとに分けます。

### 症例A――未知文字がexpression中にある

lexerが未知文字をUnknown tokenとして残しつつFrontendErrorを作る経路では、ParserDriverはまずlexer diagnosticをbuilderへ入れます。その後token列をgrammarへ渡すため、parserもUnknown地点でexpected expression/operator errorを作り得ます。ひとつのsource mistakeからphaseの異なる複数診断が生じます。

consumerが単純に重複除去すると、lexer固有の原因説明かparser固有の期待候補を失います。driver側のmerge policyはcode、span、expected summaryを見て判断する必要があります。本文で「一エラー一診断」を前提にしない理由です。

### 症例B――function parameterのcloseがない

opening parenthesis後にparameterを読み、EOFまたはbody tokenへ到達するとRParenが期待されます。`delimited_with_cut`にはcutが見えますが、現実にはno-opなので、hard commitの保証ではありません。それでもChumskyのchoice/recoveryがRParenをexpected setへ入れ、context noteが対応するcloseを説明できます。

ASTが返るかは、回復でcloseを補えるかどうかと後続grammarに依存します。Function nodeがある場合もParam spanやfunction spanがsynthetic closeを正確に表すとは限りません。testではvalueの有無だけでなく、次宣言の残存とdiagnostic spanを確認します。

### 症例C――operatorの右辺がない

`1 +`ではadditive parserがPlusを認識した後にmultiplicativeを要求します。expected tokenの種類が多数に広がっても、expression context判定がliteral、identifier、opening delimiterなどを人間向けにまとめます。context noteはoperator後に式が必要と説明します。

もしPlusを認識する前へbacktrackして別productionが選ばれれば、EOF期待だけの診断になる可能性があります。no-op cutの影響を測るにはactual expected alternativesをsnapshotします。理想的なcommit semanticsを前提にtestを書きません。

### 症例D――top-levelでexpressionを書く

module_item grammarはExprを構築できます。`allow_top_level_expr`がfalseならdriverのpolicy diagnosticが後から付く経路があります。syntax treeは存在するがconfiguration上不許可という状態です。

この分離によりIDEはexpression nodeをhighlightできる一方、compilerはerror severityで進行を止めます。parser grammarからalternativeを削除してsyntax failureにする設計とはdiagnosticとpartial treeが異なります。設定可能policyには後検査の利点があります。

### 症例E――`handle`の`with`がない

handle parserはwith keywordをoptionalとして読み、`with_keyword` booleanをHandleExprへ保存します。つまりmissing withでもtreeを作り、別のdiagnostic collectorが欠落を報告できます。必須tokenをgrammar failureにせず、意図を回収して精密なmessageを出すerror-tolerant ASTの例です。

この方式ではAST consumerがdiagnosticを無視するとinvalid treeを正常構文として扱う危険があります。with_keyword fieldの意味とpost-checkを一緒にdocumentします。後段が常にfalseを拒否するかも検索対象になります。

### 症例F――文字列補間のbraceが閉じない

outer string token自体が閉じていればmain grammarはLiteralを作れます。その後scannerがinterpolation opening braceの未閉鎖を検出し、outer Expr span付きのdiagnosticを追加します。grammar error listではなくnormalization diagnosticです。

このとき、invalid flagによりInterpolatedStringへの置換を行わず元のLiteralが残ります。consumerはdiagnosticとともにfallback nodeを受け取ります。syntax highlightingはstringとして継続できますが、interpolation expressionは存在しません。

### 症例G――補間式内部だけが壊れる

brace balanceが正しくても`{a +}`のwrapper parseが失敗します。inner diagnosticのnotesをouter diagnosticへ移し、primary spanはstring全体になります。inner ParseResultのtokensやpartial ASTは外側の結果へ直接合成されません。

よってdiagnostic数やfarthest offsetはouter parseのmodelに従います。inner failure offsetをoriginal sourceへ正確に変換してはいません。これは明確な位置精度の制約であり、正常な補間AST生成とは分けて書きます。

### 症例H――match guardに不適切なkeywordを使う

match guard parserは`when`と`if`の双方を受け、どちらを使ったかをbooleanでMatchArmへ保存します。post-AST diagnosticはpolicyに応じて特定の表記を注意できます。両方を同じguard Exprへ正規化しつつsurface choiceの一bitを残す設計です。

すべてのconcrete syntaxを捨てるわけではないことが分かります。semantic差やmigration diagnosticに必要な表記だけselectiveに保存しています。CST不在と、source spelling情報が完全にゼロであることは同義ではありません。

### 症例I――複数errorが同じcheckpointに入る

streaming recoveryがenabledのとき、最初のFormattedSimpleErrorがPendingRecoverになり、次のerrorはabsorbされます。checkpoint endでlimiterが一件をemitし、追加の期待候補はsummaryへmergeされます。messageを単純連結するのではなくstructured expected setを保ちます。

同じspan周辺のalternative由来のerrorならnoise削減になります。離れたsource mistakeを同じcheckpointへ入れるなら一件に畳むべきではありません。checkpointを開始・終了するdriver位置を変更すると診断粒度が変わるので、件数snapshotが必要になります。

### 症例J――ASTなしだがlexer tokensはある

main grammarがModuleを回収できなくてもParseResultはtokensとdiagnosticsを保持できます。syntax highlighterや簡易outlineはtoken情報を利用できます。一方、legacy Replyはerror一件へ圧縮されます。

同じparse callでもconsumer APIの選択で利用可能な情報が違います。新しいtoolingはParseResultを基準にし、legacy APIは互換用途として扱うのが自然です。

### recoveryを測る三つの尺度

第一はdiagnostic precisionで、code/span/expected/noteが原因を指すかということです。第二はtree retentionで、error前後の宣言・式がどれだけ残るかということです。第三はstabilityで、一文字追加した編集中のsourceでdiagnosticとtreeが過度に揺れないかということです。

passed testの件数だけではこの三尺度を表せません。fixtureごとに期待ASTと診断構造を定義し、編集sequence testではprefixを一文字ずつ伸ばします。StreamingRunnerのPending sequenceとは別に、parse resultの安定性を測ります。

## 24. AST consumerを想定してproducerの契約を確かめる

ASTの意味はproducerだけでは完結しません。型検査、index、formatter、diagnostic、loweringがどのfieldを読むか想定すると、保存情報の不足や重複が具体的に見えます。本節はV05以後の実装を解説するのではなく、V04の出力契約をconsumerの質問で検査します。

### 名前索引は何を集められるか

Module.functions、effects、active_patterns、declsをcategory別に走査すればtop-level symbolを集められます。DeclKind::Moduleへ再帰し、Impl itemsとTrait itemsへ降りればnested symbolも取れます。各name Identのspanをdefinition locationに使えます。

ただしcategory間source orderは失われ、local bindingはPattern内にあります。AST indexがoutline順を保つなら全itemをspan startでsortします。commentによるsection groupingはCST/trivia不在のため復元できません。

### 型検査はPatternへbindingを登録する

Function Param、let/var Decl、for、match arm、lambda parameterはPatternを持ちます。PatternKindを再帰的に辿り、Varだけをbindingとして登録し、wildcardを無視し、constructor nameをvalue bindingと混同しません。or-patternのbinding集合の整合も見ます。

parserがname resolution済みIDを付けるわけではありません。Ident string/spanからscope-aware symbolを作るのはconsumerです。同名のxがpatternとbodyに現れてもpointer identityで結ばれてはいません。

### 型検査はBlockの末尾をどう読むか

BlockはStmt列だけを持ち、final_expr fieldやsemicolon flagがありません。consumerが最後のExpr statementをblock valueとして扱うなら、parserがseparatorの有無を保存しない現実との整合を確かめる必要があります。実装の型検査が常に最後のStmtを値とするのか、すべてunitにするのかは別のsourceで確認します。

本分冊が一般論として「末尾semicolonで型が変わる」と断言しないのはこのためです。AST contractが区別を保持しなければ、後段だけで完全復元できません。

### formatterはどこまでcanonical化できるか

Module/Expr/Typeのrenderを使えば構造からcanonical textを作れます。identifier、literal rawの一部、operator、child順は利用できます。しかしcomment、whitespace、parenthesized grouping、trailing comma、match arm先頭bar、visibility keyword absenceなどは完全には戻りません。

source-preserving formatterにはoriginal sourceとtoken/trivia map、またはCSTが必要です。AST renderをformatterと呼ぶ場合は「canonical re-render」であると用途を限定します。

### loweringはsurface nodeをどこでdesugarするか

Pipe、For、Handle、Perform、Propagateなど専用のExprKindが残ります。loweringはそれぞれをcore control flowやcall/effect operationへ変換します。parserで早期にdesugarしていないため、diagnosticはsurface construct spanを利用できます。

一方Resumeはparserのpostfix foldで既に通常のCallから専用nodeへ変わります。どこまでがparse-time normalizationでどこからがsemantic loweringかはvariantごとに異なります。pipeline図の一律な「ASTは表層そのまま」も正確ではありません。

### serializerはowned treeの利点とversioningを持つ

AST nodeはowned String/Vec/Boxを持ちSerialize deriveを備えるものが多いです。source lifetimeなしでJSON artifactを出せます。tagged enumによりkindを識別し、toolがtreeを読めます。

variant名やfield名の変更はserialized contractも変えます。internal refactorのつもりでもartifact consumerを壊す可能性があります。serde rename policy、default/skip field、schema featureを確認してversion strategyを決めます。

### diagnostic collectorはinvalid-but-shaped nodeを利用する

with_keywordがfalseのHandle、guard_used_if、top-level Exprなど、grammarがnodeを作ってからpolicy diagnosticを出す例があります。collectorはAST fieldを読み、一般的なsyntax errorより具体的なcode/messageを付けます。

この設計ではnormalizerやvisitorがinvalid nodeでもpanicしないことが必要です。semantic phaseへ渡す前にerror severityで止めるとしても、diagnostic collectorとtraceはすでにtreeを巡回します。

### trace consumerはsource-orderを期待できるか

append_module_trace_eventsはcategory別のvector順に巡ります。Moduleがcategory間のsource orderを保持しないため、event列も元の全順序にならない可能性があります。prefix eventsだけは先に入ります。

監査表示がsource orderを必要とするなら、spanでsortするか、parser実行時のeventを保持する設計が必要です。現在のtraceをcall-stack profilerやexact source chronologyとしては使いません。

### packrat snapshot consumerは何を判断できるか

entry sample、expectation summary、hit/miss/store metricsを観測できます。error/success spanにどの情報が記録されたかは見えます。しかし、grammar subparserごとのmemo hitがparse時間を削減したと因果推定するには情報が不足します。

performance dashboardはwall time、input size、ParserDriver call数、cache lookupが実結果を返した地点を追加測定します。metrics名だけから最適化効果を算出しません。

### IDEはpartial treeとtokenを併用する

ASTが残った範囲はsemantic outlineやsymbolに利用し、欠損範囲はtokenへfallbackできます。diagnostic spanとrecovered flagで表示を弱めます。補間式の全child spanがouter stringと同一なら、細粒度のselectionにはtoken/raw source scanが必要になります。

このようにParseResultがtokensとASTを同時に持つのは有用ですが、両者を結ぶnode-to-token mapは明示されません。span overlapで対応付けると、synthetic/overwritten spanのedge caseがあります。

### consumer質問から改善候補を記録する

Block separator情報、generic inline bounds、For field名、interpolation inner span、category間order、trace chronologyは、consumerの質問から見える改善候補です。本計画では実装を変更せず、事実と影響を説明します。

完全解説は美点だけを紹介する宣伝資料ではありません。actual ASTで可能なこと、追加sourceなしでは不可能なこと、field名とproducerの意味がずれることを示すことで、読者が安全な変更案を作れるようにします。

project索引もparser成功だけでは閉じません。`syntax_index_input_from_module`はASTからmodule宣言と`use`位置を`SyntaxIndexFile`へ射影します。execution側collectorはdiagnosticと回復状態を保持し、解析不能fileを文字列推測へ黙って降格しません。partial/failedをarchitecture reportへ残すことで、parser値の存在とrelease policy成功を別判定にします。

## 25. parserを壊さず変更する――fixture設計とデバッグの実践

最後に、読解結果を日常の変更へ落とします。parser bugは「この入力が通らない」という一点から始まっても、原因はlexer token、choice ordering、AST map、normalizer、post-check、consumer expectationのどこにでもあり得ます。順序を決めて観測すれば、長大なmod.rsでも闇雲なprint debugを避けられます。

### 最初にtoken列を固定する

期待したgrammar branchへ入らない時、まずlexer出力のkind、span、lexeme、literal metadataを見ます。contextual keywordが専用Keyword tokenかIdentifierか、`->`と`=>`、`.`と`..`、`|`と`|>`が想定どおりかを確認します。

parserへ入る前に間違っていればgrammar choiceを変えても直りません。逆にtoken列が正しければlexerを触らずparserへ範囲を絞れます。source slice再参照があるため、token kindだけでなくspanが正しいことも見ます。

### 次にentrypointとoptionsを固定する

`ParserDriver::parse`、`parse_with_options`、run config付きentrypoint、StreamingRunnerでは設定と包装が違います。同じsourceでもallow_top_level_expr、identifier profile、trace/recoveryが結果へ影響します。bug reportの再現にはentrypointとRunConfigを含めます。

StreamingRunnerのchunk sizeを変えて結果が違う場合も、毎回whole bufferをparseする事実を踏まえ、cursorによるoutcome差かflow/recovery option差かを分けます。partial slice grammarのbugと即断しません。

### prefix scanの境界を表示する

module header/use付近の問題なら`TopLevelPrefix.consumed`、header、uses、remaining token先頭を確認します。prefixがtokenを一つ多く消費するとmain grammarの最初のdeclarationが欠け、少なければuse tokenをmodule_itemが処理できずEOF errorになります。

header/use以外のsyntax bugではprefixがemptyであることを確認して次へ進みます。この境界を省くとmanual token parserとChumsky grammarのどちらを直すべきか迷います。

### 最小productionまで入力を縮める

function内の複雑なexpressionが失敗するなら、function wrapperを保ちながらbodyを問題のexpression一個へ縮めます。補間ならwrapper再parseの存在があるため、inner expression単独とstring内の二つのfixtureを作ります。typeならparameter annotationだけ、patternならmatch arm一件にします。

縮小時にsyntax contextを消してはいけません。identifierがpatternでは合法だがtypeでは違うように、同じtextでもentrypointが違います。最小化とは文字数をゼロへ近づけることではなく、問題productionへの経路を一つにすることです。

### AST assertionはrootからchildへ降りる

JSON全文snapshotは便利ですが、無関係なspanやfield追加で壊れやすいです。まずModule destination vectorのlength、次にroot variant、問題となるchild、最後にspan/flagをassertします。association bugならBinary treeの左右だけを明示します。

一方、serialization compatibilityを守るtestならfull snapshotが適切です。test目的を「grammar meaning」と「artifact shape」に分け、assert粒度を選びます。

### 成功fixtureと隣接失敗fixtureを対にする

`f(a,)`を受けるtestには`f(a`、`f(,)`、`f(a,,b)`を隣に置きます。`A -> B`にはmissing return type、tuple arrow、unionとの結合を置きます。`match ... with`にはarmなし、arrowなし、guard式なしを置きます。

positiveだけではchoiceが広すぎて不正入力を受けるregressionを見逃します。negativeだけでは正しいalternativeが狭くなり過ぎます。境界の両側を同じfixture familyとして管理します。

### span testはASCIIだけで終えない

parser spanはlexerのUTF-8 byte offsetを継承します。日本語identifier、emojiを含むstring、combining markを含むsourceでnode spanをsource sliceへ戻せるか確認します。character indexで期待値を書くと誤るのでbytesで計算します。

interpolationはinner spanをouterへ上書きするため、別の期待値になります。通常のidentifierの精密spanと補間childのcoarse spanを同じassert helperへ押し込みません。

### precedence tableをtest matrixへ変換する

各隣接layerについて`a low b high c`を作り、highが深くなることをassertします。add/multiply、multiply/power、comparison/range、logical/pipeを網羅します。同一operator三連鎖でleft/right associationも確認します。

comparison/equalityは二連結がoptional一回制限によりrejectされることをtestします。cast targetはfull Typeとの差をfixture化します。表を本文に載せるだけでなく、各edgeを機械的testへ対応付けると変更に強いです。

### choice ordering testはambiguous prefixを選ぶ

unit/tuple/paren、record/block、simple type/type app、identifier/context keywordなど共通prefixを持つ組を選びます。完全入力のAST shapeと、途中で切れた入力のexpected setを見ます。

alternative順を入れ替えるrefactorではこのmatrixを先に実行します。compileが通りvalid fixtureも通っても、broken prefixのdiagnosticが大きく後退することがあります。

### recovery testは次のdeclarationを必ず置く

壊れたfunction一件だけでは、parserがEOFまで捨てても気づきません。後ろに明確なvalid structやfunctionを置き、それがModuleへ残ることをassertします。前にもvalid declarationを置けばerror前後の保持を測れます。

複数broken itemを置くtestではcheckpoint mergeによりdiagnostic数が変わります。数だけでなく各primary spanが別原因を覆うかを見ます。

### normalizerはraw ASTとの差分を観測する

通常、public entrypointは正規化後のASTしか返しません。nested matchやinterpolationのbugでは、必要に応じてprivate helper近傍のunit testでraw parse直後とnormalization後を比較し、どちらのpassで形が変わったかを切り分けます。

interpolation scannerだけのtest、wrapper parse test、Module全体のtestを三層に分けると、brace scan、inner grammar、tree traversalのどこに原因があるかを特定しやすいです。巨大なend-to-end snapshot一件へ集約しません。

### panicをfailureとして明示する

invalid offsetのInput::rest、source span slicing、numeric parse、recursive normalizationにはpanicを起こし得る箇所があります。fuzz/property testではparse resultの正しさに加え、「panicしない」ことを最低限のoracleにします。任意のUTF-8 source、delimiter列、深いnestを生成します。

ただしpanicが0回であるだけではgrammar correctnessは保証できません。diagnosticが空のままvalueなしにならない、spanがsource lengthを超えない、loopが時間上限を超えないというinvariantも置きます。

### 深い再帰とresource上限を分ける

recursive Expr/Type/Patternは深いparentheses、unary chain、nested function typeでstackや時間を使います。正常な深さの受理testと、極端な入力のresource safety testを分けます。後者の失敗をlanguage syntax rejectionと混同しません。

boxed parserやowned AST allocationのcostはbenchmarkで測ります。入力長、node数、nest depthを独立変数にし、whole-buffer StreamingRunnerではresume回数も記録します。

### diagnostic変更はcodeと表示を分けてreviewする

expected summary algorithmを変えるとalternatives、humanized note、context noteが変わります。machine consumerがcodeを使い、CLIがmessage/noteを使うなら互換性が異なります。structured assertionとrendered snapshotを二本持ちます。

複数のexpected tokenの順序がset由来ならdeterminismも確認します。同じsourceを複数回parseしてJSONの順序が揺れると、snapshotとIDE表示が不安定になります。

### AST variant追加の実装順

最初にdesired AST treeとspanをfixtureで書きます。次にast.rsのvariant/helper/render、grammar producer、normalizer/trace visitor、serializer、semantic consumerを更新します。最後にpositive/negative/recovery testを通します。

grammarだけ先に書くと既存variantへの無理な押し込みが起こりやすいです。ASTだけ先に公開すると到達不能variantが残ります。fixtureを契約として両側を接続します。

### grammar refactorで意味を変えない方法

重複するcombinatorをhelperへ抽出する場合、acceptance language、AST shape、span、expected set、traceをbefore/afterで比較します。valid inputだけのequivalenceではerror behaviorの検証が抜けます。

特に`.boxed()`の追加、choice grouping、clone位置、label、or_not/repeated順序はRustの型を整えるだけに見えて、diagnosticやbacktrackingへ影響し得ます。小さいcommitとfocused matrixで差を観測します。

### デバッグ記録を将来の本文へ戻す

原因が分かったら、source path、symbol、入力、token列、raw/final AST、diagnostic、修正箇所、testを短いtraceとして残します。本書のwalkthroughはその記録を読者向けに編集したものになります。

一度きりのprint outputは消えますが、fixtureとtraceはbaseline更新時に再検証できます。完全解説を保守可能にするのは文章量だけでなく、主張を再生できるtestとの接続です。

### 最終チェック――読者が一人で調査を開始できるか

未知のparser bugに対し、読者はtoken、options、prefix、production、raw AST、normalizer、diagnostic、consumerの順で観測できます。各段階に代表symbolとtest oracleがあります。分からない用語を付録だけへ追いやらず、本文の具体的な入力を通じて意味を把握できるようになっています。

この状態なら、本文は目次でも機能一覧でもありません。実装を開き、一つの値がどこから来てどこへ渡るかを追跡するための作業台になります。分冊として必要な長さは、その追跡を正常系、失敗系、変更系で省略せず行った結果として生まれます。

## 26. 四ファイル読解実習――未知の構文を自力で説明する

本分冊を読み終えた読者が、本文に個別解説のない構文に出会ったとします。必要なのは索引で答えを探すだけでなく、同じ方法でsourceから説明を組み立てる能力です。ここでは仮に`unsafe` expressionを調べる手順を示します。目的は機能紹介ではなく、調査の再現可能な型を渡すことです。

### 一手目――AST variantから保存情報を確定する

まず`ast.rs`で`ExprKind::Unsafe`を検索します。bodyがBox<Expr>であり、専用flagやeffect tag listを持たないことを確認します。次にrenderとvisitorのmatch armを探し、どの表記へ戻し、どのchildへ降りるかを見ます。

この時点で言えるのは「Unsafe nodeはbody expressionを所有する」までです。どのsource syntaxが到達するか、bodyが必ずBlockか、attributeがどうなるかはproducerを読むまで保留します。enum commentを仕様全体として扱いません。

### 二手目――producerのchoice位置を見つける

`ExprKind::Unsafe`のconstructorを`mod.rs`で検索すると、attribute list、KeywordUnsafe、block expressionをthenするproductionへ着きます。map closureはleading attributesが空ならbodyをそのままBoxへ入れ、空でなければbodyがBlockのときに既存attributesとmergeします。

ここでbody parserが`block_expr`であるため、ASTの型上は任意のExprであっても、通常のproducerはBlockを入れることが分かります。AST能力とgrammar到達性の差です。unsafe productionが最終expression choiceのどこに置かれ、operator operandになれるかも上位choiceまで戻って確認します。

### 三手目――入力を最小化しtoken境界を確認する

`unsafe { action() }`とattribute付きの例を用意し、lexer tokenを確認します。unsafeがKeywordUnsafe、bracesがdelimiter、actionがIdentifierになります。attributeがunsafe nodeの外側に付くのか、block attrsへmergeされるのかをAST assertionで確かめます。

missing opening brace、missing closing brace、attributeだけでEOFに達する隣接失敗も作ります。`.cut()`が見える場合は実装がno-opであることを思い出し、expected setをactual testで確認します。

### 四手目――normalizerとtraceの横断matchを探す

string interpolation normalizerはUnsafe bodyへ再帰します。nested match normalizerとspan overwrite、trace walkerも同様に降りるか検索します。ひとつでも漏れていれば、unsafe block内だけ補間やmatch補正、event生成が欠ける可能性があります。

variant追加時にこの検索を機械化するなら、`ExprKind::`をmatchする主要visitor一覧を台帳化します。compilerがexhaustive matchで教える箇所とwildcardで隠れる箇所を分けます。

### 五手目――公開結果まで値を追う

ParserDriverはlexer diagnosticを集め、parse_tokensからModuleを受け取り、normalizerを通し、traceを追加してParseResultへ包みます。unsafe node自体が成功しても、body内のpolicy diagnosticやtop-level expression禁止によってerrorが追加され得ます。

したがって実習の期待結果はAST shapeだけではありません。tokens、value、diagnostics、recovered、trace eventsのうちどれをassertするか決めます。legacy Replyを使うなら情報がどう圧縮されるかも区別します。

### 六手目――説明文を六つの問いで組み立てる

調査結果は、入力は何か、どのtokenを要求するか、どのproductionが選ぶか、どのAST fieldへ保存するか、失敗時に何を返すか、変更時に何が波及するかの順で書きます。この順なら読者はsyntax表から実装へ降り、再び利用判断へ戻れます。

単に「unsafe blockをparseする」と書くだけでなく、attributes merge、Block到達性、visitor再帰、missing delimiter診断を含めます。これが要約と完全解説の差です。

### 同じ実習をtype aliasへ適用する

type aliasならDeclKindからproducerへ戻り、visibility、name、generics、assign、TypeAnnot、where clauseを追います。ModuleItem::Declとcollector destinationを確認し、inline generic boundsが保存されるかを見ます。consumerとしてtrait referenceやrender、serializerを探します。

unsafeと共通なのはAST→producer→input→横断pass→ParseResultの順です。違うのはExpr visitorではなくDecl/Type visitorを辿る点です。調査手順は共通化し、構文固有のfieldだけ深く調べます。

### 同じ実習をstreaming outcomeへ適用する

StreamOutcomeはAST variantではないので、公開enumからconstructor `run_stream_from_continuation`へ戻ります。buffer length、chunk size、next cursor、ParserDriver input、Pending条件を式で計算します。resumeがbufferへappendすることと、既存bufferを毎回全parseすることを分けます。

その後DemandHint、StreamMeta、flow signalのconsumerを探します。名称からnetwork streamやincremental grammarを想像せず、渡されたsliceと再利用されたstateを具体的に記録します。型からproducerへ戻る方法は同じです。

### 調査ノートに「確認済み」と「推論」を分ける

source lineで直接確認したfield、branch、callは確認済みです。choice orderingが診断品質を意図している、cache warm lookupが特定consumerを模す、といった目的解釈はcommentやtestがなければ推論です。専用fixtureを実行していないedge caseは未確認とします。

文章では三者を文体で曖昧にせず、「実装は〜する」「この構造から〜と読める」「専用testなしには保証しない」と書き分けます。読者は事実を利用し、推論を再検討できます。

### baseline変更時に再検証する単位

commitが進んだら全文を最初から書き直すのではなく、symbolと主張の対応を再検索します。AST variant、producer、normalizer、recovery、testの五点が変わった対象だけを再読します。anchorは行番号でなく責務へ付けます。

ただし巨大refactorでfile移動やgrammar engine交換が起きた場合、局所diffでは前提が崩れます。公開API二層、CST有無、cut semantics、streaming input sliceという高リスク境界を最初に再監査します。

### 読解完了の自己試験

新しい構文一件について、token列を手書きできるか、combinatorのnested valueを説明できるか、最終ASTを描けるか、span originを示せるか、broken prefixのdiagnosticを予想できるか、next declarationの回復をtestできるかを問います。

さらに、renderで失うconcrete情報、normalizerの影響、traceの順序、StreamingRunner経由との差、変更すべきtestを挙げます。すべて答えられればsource code levelで理解したと言えます。

### 分冊の結論

Reml parserは、Chumsky grammarだけを指す名前ではありません。公開config/result、lexerとの接続、manual prefix scan、owned AST、post-parse normalization、structured diagnostics、cache/trace state、streaming wrapperを含むsubsystemです。各部品の名前より、値が渡る方向を優先して読みます。

ASTは意味解析に適した構造を所有し、parentheses、trivia、category間順序などを選択的に捨てます。専用lossless CSTはありません。recoveryは壊れたsourceから部分木と期待候補を回収しますが、互換`cut`はcommitを実装していません。streaming APIは継続を表現しますが、現在のrunnerはwhole-buffer reparseです。

これらの制約を含めて理解することが、実装を過小評価せず過大評価もしない態度になります。読者はこの四ファイルを起点に、未知のproductionを調べ、producerとconsumerを結び、正常・失敗・変更の三経路をtestへ固定できます。そこで初めて「ソースコード完全解説」は、読む本であると同時に、コンパイラを安全に変えるための実用書になります。

そして、十分な本文量とは同じ結論の反復ではありません。本巻では一つの構文を受理できるという事実を、token、combinator、AST field、span、normalization、diagnostic、trace、consumer、testへ展開しました。この展開のどこかを省けば、読者は変更時に再びsource全体を手探りすることになります。逆に各接続が示されていれば、詳細な節は相互に参照でき、未知の構文にも方法を転用できます。分量はその接続を省略しなかった結果であり、それ自体を目的にはしていません。
