# Remlコンパイラ・ソースコード完全解説 V03

> **2026-09-21 current差分:** `conductor` / `channels` / `execution` / `monitoring` の専用keywordと `~>` は廃止対象である。旧語彙を説明する後続箇所はbaseline履歴であり、現行lexer/parserの契約ではない。

## sourceを意味のある断片へ変える――span・token・lexer

## 1. parserより一歩手前から始める

コンパイラへ渡されるプログラムは、最初はただの文字列です。人間には`let price = 0x2A`が、変数を束縛する宣言、名前、代入記号、十六進整数に見えます。しかしRustから見れば、frontendが受け取る値は連続したUTF-8 byteからなる`&str`にすぎません。文字列自身は、`let`が予約語であることも、空白を構文から捨ててよいことも、`0x`が基数接頭辞であることも知りません。

この隔たりを最初に埋めるのが字句解析器、英語でlexerです。字句解析とは、入力を文法上扱いやすい最小単位へ区切り、それぞれに種類と位置を与える処理です。その単位をtokenと呼び、元の入力中でtokenを構成した綴りをlexemeと呼びます。たとえば`let price = 0x2A`からは、概念的に`KeywordLet`、`Identifier("price")`、`Assign`、`IntLiteral(base=Hexadecimal, "0x2A")`が作られます。空白はtoken間の境界を作りますが、この実装では公開token列に残りません。

字句解析を「正規表現で単語を切るだけ」と考えると、Remlの実装の重要な半分を見落とします。入力には入れ子のblock commentがあり、delimiterの数が可変なraw stringがあり、複数行stringがあります。識別子にはASCIIだけでなく複数の書記体系、絵文字、zero width joinerが現れます。非NFC表現や表示方向を変えるBidi制御は安全性の問題になります。壊れた一文字に出会っても、IDEやparserのために残りのtokenを返す必要があります。したがって中心課題は、認識だけでなく、位置、所有権、追加情報、安全性、回復、必ず前進するという性質を一つの経路にまとめることです。

この巻ではまだparserの文法に入りません。parserは「次のtokenは`KeywordLet`か」「この式の終端はどこか」と問う側であり、lexerはその問いに答えられるtoken列を作る側だからです。両者の境界を先に明確にすると、後のparserコードで起こる失敗が、字句の失敗なのか構文の失敗なのかを判断しやすくなります。

```mermaid
flowchart LR
    A["UTF-8 source &str"] --> B["lexer: 区切り・分類・位置付け"]
    B --> C["tokens"]
    B --> D["recoverable errors"]
    B --> E["security warnings"]
    C --> F["parser"]
    D --> F
    E --> G["CLI / LSP diagnostic"]
```

図の三本の出力を意識してください。Remlの`LexOutput`はtokenだけを返す型ではありません。`tokens: Vec<Token>`、`errors: Vec<FrontendError>`、`warnings: Vec<FrontendDiagnostic>`を同時に返します。エラーが一件あれば全結果を`Err`にして捨てるAPIではなく、可能な限りtoken列を構築した上で、何が不正だったかも別channelへ残します。これは後段の回復処理に直結する設計です。

本巻の中心となる問いは次の一文に集約できます。「借用したUTF-8 sourceは、どのように前進保証付きで走査され、絶対byte span、意味を保つtoken metadata、回復可能なerror、Unicode安全性warningへ変換されるのか」です。この問いを、public facadeからhelperへ降り、具体入力の各byteを追い、最後にtestと変更手順へ戻る順番で解きます。

## 2. sourceの所有者とlexerの借用

<!-- book-anchor:frontend-source-facade -->

最初に読むpathは`compiler/syntax/src/lexer/mod.rs`です。ファイル冒頭には認識規則より先に`SourceBuffer` traitが置かれています。

```rust
pub trait SourceBuffer {
    fn as_str(&self) -> &str;
}

impl SourceBuffer for String {
    fn as_str(&self) -> &str {
        String::as_str(self)
    }
}

impl SourceBuffer for &str {
    fn as_str(&self) -> &str {
        self
    }
}
```

pathは`compiler/syntax/src/lexer/mod.rs`、symbolは`SourceBuffer`です。このtraitが抽象化しているのは、高機能なfile objectではありません。「入力全体を`&str`として見せられる」という一点だけです。標準実装は所有文字列`String`と借用文字列`&str`に対して提供されます。path、file name、line index、encoding detectorを持たないことは欠落ではなく、現時点のlexer境界の正確な狭さを示します。

Rustの所有権の観点では、`String`はheap上のbyte列を所有し、`&str`はその一部または全部を借用するviewです。lexerは入力を変更せず、解析中にだけ読みます。そのため、入力をcloneして所有する必要はありません。`SourceBuffer::as_str`が返す参照の寿命は元の値に束縛され、lexerが元のsourceより長生きすることを型が許しません。

この契約を使う薄いwrapperが同じファイル末尾の`Lexer<'input>`です。

```rust
pub struct Lexer<'input> {
    source: &'input str,
}

impl<'input> Lexer<'input> {
    pub fn new(source: &'input impl SourceBuffer) -> Self {
        Self { source: source.as_str() }
    }

    pub fn run(&self) -> LexOutput {
        lex_source(self.source)
    }
}
```

`'input`はlexerの実行時間を計る値ではありません。参照`source`が有効である範囲をコンパイラへ伝えるlifetime parameterです。`Lexer::new`は`SourceBuffer`そのものをfieldへ保存せず、そこから得た`&str`だけを保存します。`run`もsourceを消費しないため、同じwrapperから複数回解析できます。オプション付き経路は`run_with_options`から`lex_source_with_options`へ委譲します。

<!-- walkthrough -->
### ウォークスルー1――所有`String`から借用して結果を所有する

`let source = String::from("let x = 1;");`を考えます。`Lexer::new(&source)`へ渡されるのは`String`への参照です。generic引数は`String`として解決され、その`SourceBuffer`実装が内部bufferを`&str`として見せます。`Lexer`のfieldはこのbufferを借用します。`run`中はsourceをcloneせず、sliceを参照してtokenを作ります。

一方、返る`LexOutput`はsourceを借用しません。`Token`が綴りを必要とする場合、後で見る`Option<String>`として所有し、保存します。したがって`LexOutput`を得た後で`Lexer`をdropしても結果は使えます。設計を図にすると、sourceから結果への全面copyではなく、解析中はborrowとし、公開結果に必要な断片だけをowned projectionとする形になります。

```mermaid
flowchart TB
    S["String owns UTF-8 buffer"]
    R["&str borrow"]
    L["Lexer<'input> stores borrow"]
    O["LexOutput owns Vec<Token/Error/Warning>"]
    X["selected lexeme copied to String"]
    S --> R --> L
    L --> O
    S -. "必要な綴りだけ" .-> X --> O
```

ここでzero-copyという語を慎重に使う必要があります。source全体をlexerへ渡す部分はzero-copyですが、結果が完全にzero-copyという意味ではありません。identifier、keyword、literal、unknown tokenなどはlexemeを`String`として持ちます。sourceの寿命から結果を独立させる代償として選択的allocationが起きます。operatorのようにkindだけで意味が確定するtokenはlexemeを持たず、不要なcopyを避けます。

crate外から見える境界は`compiler/frontend/src/lib.rs`が決めます。ここでは`pub mod lexer`を公開し、`Span`やtoken型をre-exportします。また`pub type SourceId = u32`を定義します。ただしV03のlexer APIは`SourceId`を引数に取らず、各`Token`もsource IDをfieldに持ちません。source identityはfrontend全体の語彙として存在しますが、lexerが生成する位置は一つの入力内のbyte offsetだけです。複数fileを扱うconsumerは、どのsourceをlexした結果かという対応を外側で保持しなければなりません。

この点を「lexerがsource mapを完備している」と読み替えてはいけません。現在保証されるのは単一`&str`内の絶対offsetです。line/column、UTF-16 position、file pathへの変換は別責務であり、本巻後半で境界として再確認します。

## 3. Span――文字列のどこだったかを失わない

<!-- book-anchor:byte-span-contract -->

tokenの種類だけでは良い診断を作れません。`Unknown`が分かっても、それがsourceのどこにあったか分からなければ下線を引けません。parserが複数tokenを一つの式へまとめるときも、その式が元のsourceのどの範囲を占めるかを合成したいところです。この位置契約を担うのが`compiler/syntax/src/span.rs`の`Span`です。

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub const fn new(start: u32, end: u32) -> Self {
        if end < start {
            Self { start, end: start }
        } else {
            Self { start, end }
        }
    }
}
```

spanは範囲を表します。Remlの範囲は`[start, end)`という半開区間です。左端startを含み、右端endを含みません。`4..13`ならbyte offset 4から12までの9 byteを覆います。半開区間は、長さが単純に`end - start`になり、隣り合う範囲`0..3`と`3..5`が重ならず接続し、空範囲を`n..n`で表せるという利点を持ちます。

constructorは`end < start`をpanicや不正値にせず、`start..start`へclampします。たとえば`Span::new(10, 3)`は`10..10`になります。この選択は逆転した入力を正しい範囲へ並べ替えるのではありません。開始位置を保持したempty spanへ縮めます。callerのbugを完全に検出する設計ではないため、逆転させた原因を追いたい処理ではconstructor前の検証も必要になります。

fieldが`usize`ではなく`u32`であることにも意味があります。processのaddress幅とは独立した小さな値としてcopyしやすく、serializationも安定します。一方、4 GiBを超える単一入力は表現できず、lexerでは`usize`の`text.len()`やrangeを`as u32`で変換しています。現在のsource size policyがこの上限を明示的に検査するわけではないため、巨大入力を扱う変更では無言の切り詰めを検討対象にしなければなりません。これは通常入力で観測されたbugではなく、型とcastから分かる境界条件です。

### UTF-8では「三文字」と「9 byte」が同時に正しい

`let 解析器 = 1`をbyte単位で並べます。ASCIIの`l`、`e`、`t`は各1 byte、空白も1 byteなので、識別子はoffset 4から始まります。漢字`解`、`析`、`器`はUTF-8で各3 byte、合計9 byteです。したがってspanは`4..13`になります。文字数だけを数えて`4..7`とすると、Rustのsource sliceと一致せず、診断の位置も後続tokenの開始も壊れます。

```mermaid
flowchart LR
    A["l 0..1"] --> B["e 1..2"] --> C["t 2..3"] --> D["space 3..4"]
    D --> E["解 4..7"] --> F["析 7..10"] --> G["器 10..13"]
    G --> H["space 13..14"] --> I["= 14..15"]
```

`lexer_identifier.rs`の`ascii_profile_reports_unicode_rejection`は、まさにこの値をassertします。`解析器`をASCII profileで拒否したdiagnosticのspanについて、startが4、endが13であることを検査します。`lexer_unicode_identifier.rs`ではこの検査をさらに一般化しています。成功caseでは`token.span.len() as usize == expected_lexeme.len()`を検査します。失敗caseではUnknown tokenとdiagnosticのspan一致およびbyte長一致を検査します。Rustの`str::len()`が返すのはUnicode scalar数ではなくUTF-8 byte数なので、testのoracleも実装契約と揃っています。

<!-- walkthrough -->
### ウォークスルー2――長さ、空span、EOF

`Span::len`は`end.saturating_sub(start)`を返します。constructorを経由せずfield literalで逆転値を作ることはpublic fieldゆえ可能ですが、saturating subtractionならunderflowせず0になります。`is_empty`は`start == end`を判定します。通常tokenは少なくとも1 byteを覆いますが、EOFは入力の終わりという位置を指すsentinelであり、文字を消費しません。長さ15 byteのsourceならEOF spanは`15..15`となります。

sentinelとは、通常データと同じ列へ置く特別な終端値です。token consumerはvectorの範囲外を毎回特別扱いする代わりに、`TokenKind::EndOfFile`を見て終了できます。EOFがzero-widthであるため、最後の実tokenと重ならず、それでも「source末尾」という診断位置を持てます。

### 値と位置を一緒に運ぶ`SpanTagged<T>`

同じfileにはgenericな`SpanTagged<T>`もあります。これは`value: T`と`span: Span`を組にします。`map`はspanを保ったまま中身だけを関数で変換します。たとえば字句値を別の中間値へ変えるとき、位置を手作業で付け直す際に失う事故を減らせます。

```rust
pub fn map<U>(self, f: impl FnOnce(T) -> U) -> SpanTagged<U> {
    SpanTagged {
        value: f(self.value),
        span: self.span,
    }
}
```

ここでtagged valueはtokenと同じものではありません。tokenはkind、任意のlexeme、literal metadataという字句解析固有の構造を持ちます。`SpanTagged<T>`は任意の値へ位置を添える汎用的な道具です。両者を区別すると、後段のASTがすべてtoken構造を引きずらずに位置だけを継承できる理由が見えます。

## 4. Token――分類、綴り、literal情報を分ける

<!-- book-anchor:token-data-contract -->

`compiler/syntax/src/token.rs`は458行あり、その大半を`TokenKind`のvariantが占めます。長い列挙を丸暗記する必要はありません。重要なのは、公開tokenがどの種類の情報をどこに保持するかです。

```rust
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub lexeme: Option<String>,
    pub literal: Option<LiteralMetadata>,
}
```

`kind`はparserが最初に見る分類です。`KeywordLet`、`Identifier`、`LParen`、`IntLiteral`、`Unknown`、`EndOfFile`などがあります。`span`は元sourceの位置です。`lexeme`は識別子名やリテラル表記など、種類だけでは復元できない綴りを保持します。`literal`はリテラルを後段で扱うための構造化された補助情報です。

この四つのfieldを、同じ情報の重複と考えてはいけません。入力`0xFF`に対し、kindは「整数literal」という文法分類を伝えます。lexemeはunderscoreや大文字小文字を含む元表記`0xFF`を保ちます。literal metadataは基数がhexadecimalであることを伝えます。spanはsourceのどこに表記されたかを伝えます。どれか一つだけでは、parser、診断、artifact出力、後段変換の要求を同時に満たせません。

```mermaid
flowchart TB
    S["source slice: 0xFF"] --> K["kind: IntLiteral"]
    S --> X["lexeme: Some(0xFF)"]
    S --> M["literal: Int base=Hexadecimal"]
    S --> P["span: start..end"]
    K --> T["Token"]
    X --> T
    M --> T
    P --> T
```

constructorは情報量に応じて三段階あります。`Token::new`はkindとspanだけを取り、lexemeとliteralを`None`にします。括弧や`+`のようにkindから表記と意味が確定するtokenに向いています。`Token::with_lexeme`は綴りを所有します。identifier、keyword、Unknownなどに使われます。`Token::with_literal`はlexemeに加えてmetadataを持たせます。

<!-- walkthrough -->
### ウォークスルー3――同じsourceから異なる形のTokenができる

入力`let total = 0b1010 + value;`を考えます。`let`は`push_keyword`を通り、`KeywordLet`とlexeme `"let"`を持ちます。`total`と`value`は`Identifier`で、それぞれの名前を持ちます。`=`、`+`、`;`は`Token::new`で作られ、lexemeを持ちません。`0b1010`は`IntLiteral`、raw lexeme、`LiteralMetadata::Int { base: Binary }`を持ちます。最後にempty spanのEOFが加わります。

keywordにも固定綴りを保存する点は、operatorとの差として目を引きます。kindから`let`を復元できるため理論上必須ではありませんが、現在のhelperの`push_keyword`はstatic textを`with_lexeme`へ渡します。consumerは「すべてのtokenにlexemeがある」と仮定してはならず、逆に「keywordにはない」と仮定してもいけません。正しい契約は`Option<String>`であり、kindごとの実態はtestまたはconstructor callで確認します。

### literal metadataは値そのものではない

整数の`IntBase`はBinary、Octal、Decimal、Hexadecimalの四つのvariantを持ちます。stringの`StringKind`はNormal、Raw、Multilineを持ちます。`LiteralMetadata`は`Int { base }`、`Float`、`Char`、`String { kind }`を区別します。

ここには整数値42やdecode済みstring内容は入りません。たとえば`"a\\n"`のlexemeはquoteとbackslashを含むraw表記であり、実際の改行文字へ変換した値ではありません。raw stringではescapeの意味が違い、multiline stringでは改行を許します。この段階で共通の`String`値へ潰すと、後段が必要とする表記上の種類を失います。そのためlexerは「どう書かれていたか」と「どのliteral categoryか」を保存し、意味値への解釈を先送りします。

`lexer_token_coverage.rs`の`int_literal_bases_are_preserved`は、`0b1010 0o755 42 0xFF`からmetadataを抽出し、Binary、Octal、Decimal、Hexadecimalの順であることを検査します。`string_kinds_are_distinguished`はnormal、raw、multiline、charが少なくとも一つずつ現れることを検査します。ただし、数値が正しく計算されることやescapeが正しくdecodeされることは検査していません。この「保存」と「解釈」の境界がtestの保証範囲にも現れます。

### `Unknown`は情報の墓場ではない

`TokenKind::Unknown`は、lexerが何もできなかったという印だけではありません。規則外のslice、ASCII profileで拒否した識別子、Unicode preparationに失敗した識別子について、spanとraw lexemeを保持する回復用tokenです。parserからは正常な識別子として扱えませんが、diagnosticと位置を対応づけ、後続tokenへ進む材料になります。

対照的に`Whitespace`と`Comment`というpublic variantは`TokenKind`に存在するものの、現在のmain lexerは空白とcommentをskipし、通常の`LexOutput`へそれらを積みません。enumにvariantがあることと、特定のentrypointが実際にそれを生成するかどうかは別です。sourceを読むときは型の可能集合だけでなくconstructor siteを検索しなければなりません。この習慣は、後のparserやMIRでも重要になります。

次節から、これらの公開値を作る内部認識器`RawToken`へ入ります。公開`TokenKind`と内部`RawToken`は一対一の重複ではありません。前者はconsumer契約、後者は`logos`に認識規則を与える実装上の中間分類です。その違いが、長いmatchとmetadata enrichmentの理由になります。

## 5. `RawToken`――宣言した規則が競合するとき

`RawToken`は`#[derive(Logos)]`を付けたprivate enumです。lexer generatorとは、tokenの固定文字列や正規表現を宣言すると、それを高速に認識する走査器を生成する道具です。Remlは`logos` crateを使い、`#[token("let")]`や`#[regex(...)]`をvariantへ付けます。public APIではないため、parserは`RawToken`を見ません。生成器が返した粗い分類を`lex_source_with_options`が公開`Token`へ変換します。

規則は大きく五つの群に分かれます。空白とline comment、予約語、演算子・区切り、literal、identifierです。block commentと四種の引用literalは、開始delimiterだけを宣言し、その後をcallbackで走査します。予約語はidentifierより前に書かれているから勝つ、と単純に理解してはいけません。`logos`は固定token、regexの一致長、明示priorityなどを使って競合を解決しており、source上の記述順だけで決まるわけではありません。

### 最長一致は一文字ずつ返すことではない

字句解析でいうmaximal munch（最長一致）とは、同じ位置から複数の規則が一致するとき、可能な限り長い字句を一つのtokenとして選ぶ原則です。Remlでは`.`、`..`、`...`がそれぞれDot、DotDot、Ellipsisとして宣言されています。入力`...`をDot三個に区切るのではなく、Ellipsis一個にします。同様に`->`はMinusとGtではなくArrow、`=>`はAssignとGtではなくDoubleArrow、`<=`はLtとAssignではなくLeになります。

```mermaid
flowchart TD
    I["current source starts with ..."] --> A["Dot matches 1 byte"]
    I --> B["DotDot matches 2 bytes"]
    I --> C["Ellipsis matches 3 bytes"]
    C --> W["longest match wins"]
    W --> O["RawToken::Ellipsis / span length 3"]
```

<!-- walkthrough -->
### ウォークスルー4――`...`、`..`、`.`を追う

入力を`a...b .. c.`とします。先頭の`a`はIdentifierで、spanは`0..1`です。次のremaining sliceは`...b .. c.`から始まり、三つの規則のうちEllipsisが3 byteを消費してspan `1..4`になります。`b`は`4..5`です。空白をskipした後、DotDotが`6..8`、次の`c`が`9..10`、最後のDotが`10..11`となります。各回に新しいremaining sliceを作っても、公開spanが元sourceの絶対位置になる理由は7節で読みます。

fixity指定子にも競合があります。`:prefix`、`:postfix`、`:infix_left`、`:infix_right`、`:infix_nonassoc`、`:ternary`は一つのtokenとして宣言され、単独の`:`もColonとして宣言されます。長い固定tokenが一致すれば、ColonとIdentifierへ分解されません。parserはfixity指定を文字列の連なりではなく一つのkindとして受け取れます。

### numeric regexとpriority

FloatLiteralは小数点形式と指数形式の二つのregexを持ちます。IntLiteralは2進、8進、16進、10進のregexを持ちます。`0xFF`ではhex規則が`0`だけのdecimal規則より長く一致します。`42e3`では指数付きfloat規則がdecimal integerより長く一致します。明示priorityは、generatorが同程度と判断するregexの曖昧性を解く手掛かりになります。

priorityを「言語仕様上の演算子優先順位」と混同してはいけません。ここでのpriorityは同じsource位置に対する字句規則の競合を解決します。`*`が`+`より先に計算されるという構文・意味上のprecedenceはparser以降の責務です。lexerはStarとPlusというtokenを順に返すだけです。

数値regexはseparator `_`を許しますが、値を検証・変換しません。`[0-9][0-9_]*`は末尾underscoreも形として取り得ます。ここで受理されたからといって、Remlの最終的なnumeric literalとしてすべて意味的に有効だと解釈してはいけません。字句層の規則、parserの構造、後段の値変換や仕様制約は別のGateになり得ます。

### identifier規則が安全性文字も取り込む理由

identifier regexはUnicodeの`XID_Start`と`XID_Continue`を基礎にしつつ、ZWJ、variation selector、extended pictographic、emoji component、複数のBidi制御文字も後続部分として取り込みます。XIDはUnicodeが識別子に適する文字を分類するpropertyであり、ASCIIの`[A-Za-z_]`を多言語へ広げたものと考えられます。ただし、「regexへ含める」ことは「安全な識別子として承認する」ことと同義ではありません。

Bidi制御を最初から規則外文字として1 byteずつ落とすと、前後の文字列との関係やraw identifier全体をUnicode validationへ渡しにくくなります。Remlは問題を含む連続sliceをいったんIdentifier候補として取り込み、`prepare_identifier_token`で構造化された診断へ変えます。認識の集合を意図的に広げ、受理判定を後段で厳しくする二段構えです。

単独の`_`には`#[token("_", priority = 4)]`があり、Identifier regexではなく、より具体的なUnderscoreへ分類されます。一方、`_aux`はidentifier regexに一致します。wildcardとしてのunderscoreと、underscoreから始まる通常名を区別できます。

## 6. 正規表現の外へ出るscanner

正規表現は固定的な局所patternに強いですが、対応するdelimiterまで任意長を読む処理や入れ子構造には専用stateを用いるほうが分かりやすいです。Remlは`lex_block_comment`、`lex_string_literal`、`lex_raw_string`、`lex_multiline_string`、`lex_char_literal`というcallbackを置いています。`logos`が開始delimiterを認識した時点でcallbackが呼ばれ、`lex.remainder()`から残りを調べ、`lex.bump(n)`で追加byteを消費します。

### block commentはdepthを持つ

```rust
fn lex_block_comment(lex: &mut LogosLexer<RawToken>) -> Option<()> {
    let mut depth = 1usize;
    let mut offset = 0usize;
    let bytes = lex.remainder().as_bytes();
    while offset + 1 < bytes.len() {
        match (bytes[offset], bytes[offset + 1]) {
            (b'/', b'*') => { depth += 1; offset += 2; }
            (b'*', b'/') => {
                depth -= 1;
                offset += 2;
                if depth == 0 { lex.bump(offset); return Some(()); }
            }
            _ => offset += 1,
        }
    }
    None
}
```

正規表現だけで一般の入れ子を扱いにくい理由は、閉じ`*/`が何番目の開き`/*`に対応するかを数える必要があるからです。callback開始時点で外側の`/*`はすでに認識済みなので`depth = 1`で始めます。remainder中で新しい`/*`を見ればdepthは2になり、`*/`を見れば1へ戻ります。0になった位置だけが外側commentの終端です。

<!-- walkthrough -->
### ウォークスルー5――入れ子commentの状態表

`/* outer /* inner */ tail */`の先頭の`/*`の後を考えます。`outer `を通過してもdepthは1のままです。内側の`/*`で2になります。`inner`後の最初の`*/`では1になるためreturnしません。`tail`後の次の`*/`で0となり、そこまでのoffsetを`bump`して成功を返します。comment全体は最終token列へpushされず、次の非comment文字から解析が続きます。

```mermaid
stateDiagram-v2
    [*] --> Depth1: outer /* recognized
    Depth1 --> Depth2: nested /*
    Depth2 --> Depth1: inner */
    Depth1 --> Done: outer */
    Done --> [*]
```

ただしmain loopは後で見る`consume_skippable`によって先頭のblock commentを手動消費するため、通常経路では多くのcommentが`RawToken::BlockComment` callbackへ到達しません。二つの実装が存在するのは、generatorのskip再帰を避けるためmain loop側へskipを寄せた履歴と、RawToken規則としてのcallbackが共存しているためです。comment仕様を変更するなら片方だけ直して完了とはできません。

### 通常stringとcharはescape stateを一bit持つ

`lex_string_literal`は`escaped: bool`を持ち、remainderを`char_indices()`で走査します。直前がbackslashなら次の文字をdelimiterとして扱わず、escapedを元に戻します。escapedでない`"`を見つけたら、そのUTF-8 byte indexに1を足してbumpし、成功します。終端前に改行またはcarriage returnに出会うと失敗し、末尾まで閉じquoteがなければ失敗します。

char scannerも同じ構造で、quoteだけが`'`です。ここでscannerが検査するのは閉じdelimiterとescapeによるdelimiter無効化であり、charの内容がUnicode scalar一個か、escape sequenceが言語として有効かまでは検査しません。名前が`lex_char_literal`でも、値の妥当性に関する全責務を持つわけではありません。

<!-- walkthrough -->
### ウォークスルー6――escaped quoteを閉じdelimiterと誤認しない

source fragmentを`"a\\\"b"`とします。開始quoteは`logos`が消費します。remainderの`a`ではescaped=falseということです。backslashでtrueということです。次のquoteはescaped branchで読み飛ばし、falseへ戻すため閉じません。`b`を通過し、その後のquoteで初めてbumpして成功します。module内test`lex_handles_escaped_string_literal`は、実際のReml式中のstring tokenが一個でerrorがないことを検査します。

### raw stringはhashの個数がdelimiterの一部になる

RawTokenの開始regexは`r#*"`です。`lex_raw_string`は開始slice中の`#`を数えます。hash_countが2なら、閉じdelimiterはquoteだけでも`"#`でもなく`"##`です。remainderをbyte走査し、quoteを見つけるたびに直後に同数のhashがあるか比較します。一致したらquoteとhashをまとめてbumpします。

これにより、raw stringの内容は通常stringのようなbackslash escapeを必要としません。内容中にquoteを含めたい場合は外側のdelimiterのhashを増やせます。module内の`lex_handles_hash_raw_string_literal`は、hash付きraw stringが一つのStringLiteralとなり、metadataがRaw、lexemeがsource表記と同じであることを確かめます。

### multiline stringは三連quoteを探す

`lex_multiline_string`はremainderの連続3 byteがすべてquoteかを調べます。通常stringと異なり、newlineを失敗扱いにしません。開始も閉じも`"""`なので、scannerが閉じを見つけるまで走査を進めます。escape stateはないため、内容中の三連quoteが終端になります。

```mermaid
flowchart LR
    N["normal: opening quote"] --> NE["backslash escape state"] --> NQ["unescaped quote closes"]
    R["raw: r + N hashes + quote"] --> RH["quote + same N hashes closes"]
    M["multiline: triple quote"] --> MQ["next triple quote closes"]
    C["char: single quote"] --> CE["backslash escape state"] --> CQ["unescaped single quote closes"]
```

四つのscannerを比較すると、同じStringLiteral kindへまとめる前に`StringKind`を残す必要性が明白になります。開始・終了条件が異なり、同じ内部文字列でも解釈規則が違うからです。

## 7. main loop――局所認識をsource全体へ貼り直す

<!-- book-anchor:lexer-main-loop -->

本巻の中心symbolは`lex_source_with_options`です。publicな`lex_source`はdefault optionsを渡すだけで、実際のstateと分岐はこの関数に集まります。初期stateは`offset = 0`と三つの空vectorです。

```rust
let mut offset = 0usize;
let mut tokens = Vec::new();
let mut errors = Vec::new();
let mut warnings = Vec::new();

while offset < text.len() {
    let skipped = consume_skippable(&text[offset..]);
    if skipped > 0 {
        offset += skipped;
        continue;
    }
    // recognition follows
}
```

`offset`は次の未処理byte位置です。loop条件も`text.len()`もbyte単位なのでspan契約と揃います。毎回`&text[offset..]`というremaining sliceを作ります。Rustの`str` indexingはbyte indexを使いますが、indexがUTF-8 code point境界でなければpanicします。offsetは空白のASCII byte走査か、`logos`が返す有効なslice終端によって進むため、その境界を保つことが重要です。

### なぜ空白とcommentを手動でskipするのか

RawToken側にも空白とline commentへ`logos::skip`が付くが、commentにはcallbackもあります。source commentは「logosのSkip再帰を避けるため」と明記し、loop先頭で`consume_skippable`を呼びます。このhelperはspace、tab、CR、LF、`//`からnewline前まで、入れ子`/* ... */`をまとめて消費します。返値はsource先頭からskipできたbyte数です。

skip後はtokenもdiagnosticも作りません。offsetだけを加算し、loop先頭へ戻ります。この`continue`は、skipした直後の残りを同じ`logos` instanceへ任せるのではなく、新しいremaining sliceで認識し直すことを意味します。結果として公開tokenのspanを計算する基準offsetが常に明確になります。

### local rangeをabsolute spanへ変換する

```rust
let mut lexer = RawToken::lexer(&text[offset..]);
let result = match lexer.next() {
    Some(token) => token,
    None => break,
};
let range = lexer.span();
let abs_range = (offset + range.start)..(offset + range.end);
let span = Span::new(abs_range.start as u32, abs_range.end as u32);
let consumed = range.end.max(1);
```

新しい`RawToken` lexerから一つのtokenだけ取り出します。ここが一般的な「一つのlexerを最後までiteratorとして回す」形と異なります。各反復でremaining sliceを起点0とするlexerを作り、最初の結果だけを使います。その`lexer.span()`は元source全体ではなくslice内のlocal rangeです。したがって、両端に現在のabsolute `offset`を足します。

<!-- walkthrough -->
### ウォークスルー7――skip後のlocal `0..3`をabsolute `6..9`へする

入力`let   foo`を考えます。最初のloopではoffsetが0で、KeywordLetのlocal rangeは`0..3`、absoluteも`0..3`、consumedは3となり、offsetは3へ進みます。次のloopで`consume_skippable`が空白3 byteを返し、offsetは6になります。次のremaining sliceは`foo`であり、Identifierのlocal rangeは再び`0..3`です。しかしabsolute rangeは`(6+0)..(6+3)`、つまり`6..9`になります。この加算を忘れると、すべてのtokenがslice先頭付近に重なってしまいます。

```mermaid
flowchart TB
    A["absolute source: let___foo"] --> O["offset = 6"]
    O --> S["remaining slice: foo"]
    S --> R["logos local range: 0..3"]
    O --> P["add offset to both ends"]
    R --> P
    P --> X["public Span: 6..9"]
```

### 前進保証としての`max(1)`

streaming scannerやparserで最も危険なbugの一つは、失敗時に入力位置を進めず同じ状態を永遠に繰り返すことです。これをforward progressの欠如といいます。Remlは`consumed = range.end.max(1)`とし、generatorがerrorを返してrange終端が0だった場合にも最低1を確保します。

通常tokenならrangeは1以上です。規則外入力でも`logos`が該当sliceをerror rangeとして返します。`max(1)`は防御的な最後の保証であり、match後に`offset += consumed`することで次の反復へ進みます。ここで1は一文字ではなく1 byteである点には注意が要ります。ただし、`logos`のerror spanが非ASCII scalar全体を覆うという通常契約と組み合わされています。無条件に任意のUTF-8文字の途中へoffsetを置くための処理ではありません。

main loopには特別なearly `continue`もあります。ASCII profile違反では`push_ascii_error`後に関数内で`offset += consumed`してからcontinueします。これを忘れるとloop末尾の共通加算を飛ばして停止します。逆に共通加算と二重に行うと次tokenを飛ばします。control flowを変更するときは、各`continue`経路がoffsetを誰に更新させるかを表にして確認すべきです。

### EOFはloopの外で一度だけ付ける

入力をすべて処理した後、`Span::new(text.len() as u32, text.len() as u32)`を作り、`TokenKind::EndOfFile`をpushします。空sourceでもwhileへ入らずEOF一個が返ります。errorがあってもEOFは付きます。これによりconsumerは正常・回復経路を問わず終端を同じ方法で扱えます。

`LexOutput`へ三つのvectorをまとめてreturnすると、source借用は結果に残りません。main loopは認識、enrichment、diagnostic収集、回復、終端契約を一つに束ねるownerです。次節では巨大なmatchを、単なるvariant一覧ではなく、公開情報を増やす変換として読みます。

## 8. internal categoryから公開tokenを組み立てる

main loopの`match result`は数百行あります。予約語ごとのarmを一行ずつ説明しても理解は深まりません。責務群で読むと、keyword、identifier、literal、operator/punctuation、skip、errorの六群になります。

keyword群は`push_keyword(&mut tokens, span, TokenKind::..., "...")`を呼びます。helperは`Token::with_lexeme`を使うだけです。長いmatchには言語の予約語surfaceを明示的に対応させる利点がある一方、新keyword追加時にRawToken、TokenKind、match、parser、testの同期が必要になります。

operatorとpunctuation群は多くが`Token::new`を直接pushします。`NotEq`だけはinternal variant名とpublic variant名`NotEqual`が異なります。名前の機械的一致を仮定した自動変換ではなく、armが契約の対応表になっています。fixity指定子はkeyword helperを使い、固定lexemeも保存します。

<!-- walkthrough -->
### ウォークスルー8――四基数をmetadataへ濃縮する

IntLiteral armは`lexer.slice()`でraw lexemeを得て、`detect_int_base`へ渡します。helperは先頭2 byteが`0b/0B`、`0o/0O`、`0x/0X`のどれかを調べ、それ以外をDecimalとします。その結果を`LiteralMetadata::Int { base }`へ包み、`Token::with_literal`で保存します。

入力`0b1010 0o755 42 0xFF`では、regexが四つをそれぞれ一つのtokenにし、helperがBinary、Octal、Decimal、Hexadecimalを選びます。underscoreを含む`0xFF_FF`でも基数検出は先頭だけを見ればよく、raw lexemeはそのまま残ります。ここでは桁を整数へfoldしないのでoverflowも起こりません。値域の診断ownerは後段です。

FloatLiteralはmetadataが単なる`Float`で、decimal/exponentの詳細を構造化しません。Charは`Char`、三つのstring scannerはpublic kindをすべて`StringLiteral`へ揃えつつ、metadataのNormal/Raw/Multilineで差を保持します。`collect_string_lexeme`はabsolute rangeで`text[range]`を切り出し、owned `String`へcopyします。scannerがlocalに得た範囲を絶対範囲へ直してから元textをsliceするため、skipや先行tokenがあっても正しい綴りになります。

```mermaid
flowchart LR
    R["RawToken"] --> K["keyword: fixed lexeme"]
    R --> I["identifier: prepared owned name"]
    R --> L["literal: raw lexeme + metadata"]
    R --> O["operator: kind + span"]
    R --> U["recognition error: Unknown + error"]
    K --> T["Vec<Token>"]
    I --> T
    L --> T
    O --> T
    U --> T
```

`Ok(RawToken::BlockComment)`と`Skip`は何もpushしません。main loop先頭の手動skipが通常ownerですが、内部tokenとして到達しても公開列から除外する二重の防御になっています。`Err(_)`では`FrontendErrorKind::UnknownToken { span }`をRecoverableとしてerrorsへ積み、同じspanと`lexer.slice()`を持つUnknown tokenを積みます。失敗を記録しながら、loop末尾でoffsetを進めます。

ここまででASCII中心のtoken化経路はつながりました。identifier armだけは、regex一致後にprofile、正規化、安全性、大小文字分類という追加Gateを通ります。次の二節では、この処理を「Unicode対応」という一語で済ませず、受理、error、warningが分かれるsource branchとして読みます。

## 9. Unicode識別子――「文字として読める」と「名前として受理する」の間

Unicode対応を、`str`がUTF-8だから自動的に終わる問題だと考えてはいけません。Rustの`&str`はbyte列が有効なUTF-8であることを保証しますが、その文字列がプログラム識別子として一貫し、安全で、言語規則に合うことまでは保証しません。見た目が近い文字、複数の正規化表現、表示方向を変える制御文字、locale依存の処理があるからです。

Remlのidentifier armは、まずprofileを調べます。`IdentifierProfile`はdefaultのUnicodeとAsciiCompatの2つのvariantから成り、`FromStr`は`unicode`、`ascii`、`ascii-compat`、`ascii_compat`を受け付けます。`LexerOptions`はこのprofileと任意の`LocaleId`を持ちます。profileは認識regex自体を差し替えるのではなく、候補sliceが得られた後の受理判定を変えます。

Unicode profileの中心helperは`prepare_identifier_token`です。

```rust
fn prepare_identifier_token(
    slice: &str,
    span: Span,
    options: &LexerOptions,
) -> Result<String, Box<FrontendError>> {
    let unicode = UnicodeStr::from(slice);
    let result = match options.identifier_locale.as_ref() {
        Some(locale) => unicode_text::prepare_identifier_with_locale(&unicode, Some(locale)),
        None => unicode_text::prepare_identifier(&unicode),
    };
    result.map(|text| text.into_std()).map_err(|err| {
        Box::new(unicode_error_to_frontend(span, err, slice,
            options.identifier_locale.as_ref(), options.identifier_profile))
    })
}
```

frontendはruntimeの`reml_runtime::text`へ依存し、borrowed sliceを`UnicodeStr` facadeへ変換します。localeがあればlocale付き関数、なければ標準関数を呼びます。成功値は標準`String`へ変換され、tokenが所有するlexemeになります。失敗値はruntime固有errorのまま漏らさず、frontend spanとoptionsを加えた`FrontendError`へ投影します。

ここで「prepare」を単純なlowercase変換と誤解しないことが重要です。成功testにはアクセント付きLatin、CJK、emoji ZWJ sequence、Arabic ZWJ、Greek uppercase、Turkish localeが含まれます。失敗testには非NFC結合列、Bidi制御、未対応localeが含まれます。名前を一つの規則でASCIIへ畳み込むのではなく、Unicode text subsystemが定める識別子準備契約へ委譲します。

### NFCと見た目が同じ文字列

Unicodeでは、`é`を一つのprecomposed scalar U+00E9で表すことも、`e` U+0065の後にcombining acute accent U+0301を置くこともできます。画面上は同じに見え得ますが、UTF-8 byte列は異なります。このような同値表現を一定の形へそろえる規則の一つがNormalization Form C（NFC）です。

現行testは、precomposedな`café`を成功caseとし、`cafe\u{0301}`を失敗caseとします。後者をlexer内で黙ってNFCへ書き換えるのではなく、errorとraw Unknown tokenとして残します。これはsourceに書かれたbyteとtoken spanの対応を維持し、見えない正規化を名前解決へ持ち込まないfail-closedな挙動です。

### ウォークスルー9――非NFC identifierがUnknownになるまで

<!-- walkthrough -->

入力を`let cafe\u{0301} = 1`とします。RawToken regexは`c`からcombining markまでをIdentifier候補として取り込みます。spanはASCII部分5 byteとcombining mark2 byteを含みます。Unicode profileなのでASCII拒否branchは通りません。先頭`c`はlowercaseなので候補kindはIdentifierになるが、kindはまだpushされません。

`prepare_identifier_token`がruntimeへ渡すとNFC契約違反の`UnicodeError`になります。`unicode_error_to_frontend`はUnexpectedStructureを作り、それがerrorsへ追加されます。identifier armは同じraw sliceとspanを持つ`TokenKind::Unknown`をtokensへ追加します。つまり失敗はtokenを消滅させず、正常Identifierへの昇格だけを止めます。testはerrorが一件であること、Unknown lexemeが元の非NFC列であること、Unknownとerrorのspanが一致することを確認します。

この順序から、`is_upper_identifier_start`による候補分類がUnicode validationの成功を保証しないことも分かります。大小文字分類はtoken kindを選ぶための局所判断、prepareは識別子全体の受理判断です。

### `UpperIdentifier`はASCII専用ではない

`is_upper_identifier_start`は先頭charを取り、ASCIIなら`is_ascii_uppercase`、非ASCIIならUnicode-awareな`is_uppercase`を呼びます。Greekの`Δοκιμή`はUpperIdentifierになります。CJKの文字はuppercase性を持たないためIdentifierになります。これは型名か値名かという後段規約に使える字句分類ですが、名前全体のcase foldingではありません。

先頭だけを見るため、`parseExpr`はIdentifier、`EffectOp`はUpperIdentifierです。contextual keywordである`operation`や`pattern`はRawTokenに固定keyword規則を持たず、通常Identifierとして返ります。contextual keywordとは、いつでも予約される語ではなく、特定の構文位置でだけ特別な意味を持つ語です。lexerが専用kindへ早期固定せず、parserが文脈で判断する設計です。

### localeはtokenのfieldではなく準備時の入力である

`LexerOptions.identifier_locale`は`Option<LocaleId>`です。成功したtokenはlocale fieldを持ちません。localeはidentifierを準備するときのpolicy inputであり、結果lexemeへ反映された後はtoken構造から消えます。失敗時にはrequested localeが診断detailへ残ります。この非対称性は、成功経路を軽く保ちつつ、失敗を再現する情報を診断へ残す選択と読めます。

`lexer_unicode_identifier.rs`では、`tr-TR`の指定下でdotless iを含む識別子が成功し、`az-Latn`は未対応localeとして失敗します。後者のmessageには`lex.identifier_locale`とrequested tagが含まれます。testはlocale一般の正しさを証明するのではなく、少なくとも一つのsupported routeと一つのunsupported routeの契約を固定します。

```mermaid
flowchart TD
    A["RawToken::Identifier candidate"] --> P{"profile"}
    P -->|AsciiCompat and non-ASCII| AE["error + Unknown"]
    P -->|Unicode or ASCII slice| K["candidate lower/upper kind"]
    K --> U["runtime prepare_identifier"]
    U -->|error| UE["UnicodeDetail + error + Unknown"]
    U -->|success| T["owned prepared lexeme token"]
    T --> C["optional confusable detection"]
    C -->|safe/allowed| O["token only"]
    C -->|mixed scripts threshold| W["token + W6101 warning"]
```

## 10. 拒否と警告を分けるUnicode安全性

<!-- book-anchor:unicode-diagnostic-detail -->

Unicodeに関する事象をすべてerrorにすると、多言語の正当な名前を過剰に拒否します。逆にすべてを許すと、reviewerが見誤る名前や表示方向攻撃を見逃します。Remlは少なくとも三種類へ分けます。profile policyへの明白な違反、identifier preparationの失敗、準備には成功するが紛らわしいscript混在です。

### ASCII compatibilityは最初の非ASCII code pointを報告する

AsciiCompatで候補sliceが非ASCIIなら`push_ascii_error`へ進みます。helperは`lexeme.chars().find(|ch| !ch.is_ascii())`で最初の非ASCII scalarを選び、`U+XXXX`形式のmessageを作ります。先頭文字が非ASCIIか、途中から非ASCIIかで「識別子の先頭に使用できない」と「識別子に使用できない」を分けます。profile名`ascii-compat`もmessageへ入れます。

### ウォークスルー10――`解析器`をASCII profileで拒否する

<!-- walkthrough -->

source `let 解析器 = 1`では候補sliceは9 byte、spanは`4..13`です。profile branchは`!slice.is_ascii()`を満たします。最初の非ASCII charは`解` U+89E3で、それが識別子の先頭でもあるため、messageは先頭code pointの拒否になります。error kindはUnexpectedStructure、recoverabilityはRecoverable、unicode detailは`None`です。これはruntime Unicode preparationの失敗ではなくfrontend profile policyによる拒否だからです。

同じspanとlexemeを持つUnknown tokenをpushし、offsetを9 byte進めてcontinueします。後続の`=`と`1`もtoken化されます。focused testはmessageに`U+89E3`と`profile=ascii-compat`があること、spanが`4..13`であること、Unknownに`解析器`があることをassertします。単にerrorsが非emptyという弱いtestではなく、policy説明に必要な具体情報を固定しています。

### Bidi制御はidentifier全体を準備段階で拒否する

Bidi（bidirectional text）は、右から左へ書く文字と左から右へ書く文字の表示順を制御する仕組みです。RLO、LRI、RLI、LREなどの制御scalarは、sourceの論理順と画面の見え方を大きく変え得ます。RawToken regexはこれらを候補内へ取り込み、runtime preparationがinvalid identifierとして拒否します。

`foo\u{202E}bar`ならraw lexeme全体がUnknownとして残り、messageにU+202Eが現れます。ほかにU+2066、U+2067、U+202Aのcaseもmatrix testにあります。制御文字だけをUnknownとして前後を2つのidentifierへ分裂させないため、diagnosticは問題を含む名前全体へspanを置けます。

### runtime errorへfrontend文脈を足す`UnicodeDetail`

`compiler/syntax/src/unicode.rs`の`UnicodeDetail`は、`UnicodeErrorKind`、任意offset、phase、raw、locale、profileを持ちます。builder形式の`with_phase`、`with_raw`、`with_locale`、`with_profile`で文脈を加えます。`unicode_error_to_frontend`はruntime errorからdetailを作り、phaseを`lex.identifier`に固定し、元綴りとprofile、指定localeを入れます。

このdetailが必要なのは、人間向けmessageだけでは機械consumerが原因を安定して分類しにくいからです。`unicode_diagnostic_code`はruntimeの失敗種別を安定したcodeへ写します。たとえばInvalidUtf8は`unicode.invalid_utf8`、UnsupportedLocaleは`unicode.unsupported_locale`、InvalidIdentifierは`unicode.invalid_identifier`です。表示文言が改善されてもcodeとkindでfilterやLSP投影を保てます。

<!-- book-anchor:lex-error-contract -->

lexerが使う`FrontendErrorKind::UnexpectedStructure`はmessage、任意span、任意UnicodeDetailを持ちます。unknown recognitionには専用`UnknownToken { span }`があります。`Recoverability::Recoverable`は、診断を出した後もtokenizationまたはparser processingを継続できるというfrontend policyを表します。errorが軽微という意味ではなく、処理継続可能性の分類です。

### confusable warningは受理を取り消さない

confusableとは、別の文字や書記体系でありながら人間の目には紛らわしく見えるものを指します。たとえばLatinの`a`とCyrillicの一部の文字を混ぜた名前は、review時に単一scriptの名前に見える可能性があります。Remlの`detect_confusable_identifier`は準備成功後にだけ呼ばれ、warningを返し得ます。

helperはまずruntimeの`segment_graphemes`でgrapheme cluster列を得ます。grapheme clusterは利用者が一文字として知覚しやすい単位で、複数code pointから成ることがあります。各clusterのscriptを数えますが、ASCII数字とunderscoreだけのcluster、Emojiは混在判定から除きます。scriptが一種類以下ならwarningなしとします。HanとKanaだけの二種混在も日本語の自然な名前として許可します。

残りの混在について、最多scriptをprimaryとし、`1 - primary_count / total`でmix ratioを計算します。定数`CONFUSABLE_WARN_RATIO`は0.2で、異種script比率が20%未満ならwarningにしません。20%以上なら`build_confusable_warning`がcode W6101、domain Security、note、JSON extensionを持つdiagnosticを作ります。

### ウォークスルー11――受理tokenとW6101を同時に返す

<!-- walkthrough -->

Latin文字中心の名前に、見た目の近いCyrillic文字を十分な比率で混ぜた入力を考えます。RawTokenはidentifier候補として一続きに取り込み、Unicode preparationが成功すればIdentifier tokenを先にpushします。続いて、grapheme script countsがLatinとCyrillicを含み、Han/Kana例外に該当せず、mix ratioが0.2以上であれば、warningをwarnings vectorへpushします。

結果はerror + Unknownではありません。正常なIdentifier token + warningです。warning extensionにはidentifier raw、primary_script、mixed_scripts、mix_ratioが入り、noteには人間向け説明があります。consumerはcompileを続けながらsecurity warningを表示できます。この三channel設計により、受理可能性と注意喚起が混同されません。

```mermaid
flowchart LR
    I["prepared identifier"] --> S["segment graphemes"]
    S --> N["ignore digits/_ and Emoji"]
    N --> C["count ScriptCategory"]
    C --> A{"one script or Han+Kana?"}
    A -->|yes| OK["no warning"]
    A -->|no| R["mix ratio"]
    R -->|below 0.2| OK
    R -->|0.2 or more| W["W6101 Security warning"]
```

閾値方式には限界もあります。Unicode consortiumの完全なconfusable skeleton比較そのものではなく、script categoryの混在比率を使うheuristicです。単一script内のlook-alikeや20%未満の混在は、このwarningだけでは捕捉されません。本文で「Unicode spoofingを完全に防ぐ」と断言せず、sourceが実装する検知範囲を正確に述べる必要があります。

## 11. 壊れた入力でも終端へ到達する

lexerの品質は、正しいprogramを速くtoken化できることだけで決まりません。編集中のsourceでは、quoteや括弧が一時的に閉じていなかったり、未知の記号が混じったりします。IDEはそのたびに全解析を捨てるのではなく、可能な位置に診断を置き、後続の名前や宣言も見つけたいところです。

RawToken recognitionの`Err(_)` branchはUnknownToken errorとUnknown tokenを同時に作ります。identifier preparationのerror branchもUnexpectedStructureとUnknownを作ります。ASCII branchも同じ形に収束します。原因型は異なりますが、consumerから見れば「問題spanがtoken列に穴を開けず、診断と対応する」という共通の回復契約があります。

### ウォークスルー12――未知記号の前後を保持する

<!-- walkthrough -->

`let x = \ y`のように、通常literal外では規則を持たないbackslashが現れる入力を考えます。`let`、`x`、`=`までは正常tokenになります。backslash位置で`logos`がerrorを返し、UnknownTokenとlexeme `"\\"`のUnknownが同じspanで作られます。`consumed`に従ってoffsetが進み、空白skip後の`y`もIdentifierになります。最後にEOFが付きます。

parserはUnknownを見て別のsyntax diagnosticを出す可能性がありますが、lexerの責務は未知byteを黙って削除せず位置付きで渡すところまでです。diagnostic統合時には重複抑制が必要になり得るものの、そのownerはparser driver側であり、V04で扱います。

### 未終端delimiterの境界を過大評価しない

custom scannerは閉じdelimiterを見つけられないと`None`を返し、recognition failureにつながります。ただし、空白・commentはmain loop先頭の`consume_skippable`でも処理されます。未終端block commentの厳密な消費rangeとdiagnosticは、callbackだけを読んで断定できません。手動skip側がどこまでのoffsetを返すかは、実際のtoken artifactまたは専用testで確認すべき領域です。

現行のfocused testはescaped normal stringとhash raw stringの成功caseを持ちますが、全種類のunterminated literal/commentについてerror spanを固定するmatrixは持ちません。したがって本書は、「callbackがNoneを返せる」「main loopがerrorを回復可能に扱う」というsource上の事実と、「すべての未終端caseが理想的な一診断になる」という未保証の主張を分けます。これはEvidence reviewで重要な節度です。

### 空入力にもEOFがある

空文字列ではwhile条件が最初からfalseとなり、errorsとwarningsは空、tokensには`EndOfFile`一個だけが入ります。そのspanは`0..0`です。空入力を「tokenが一つもない」と仮定するconsumerは契約違反になります。この仕様は、parser cursorがEOFを安全にpeekできる設計につながります。

「回復可能」という語は、結果が成功扱いになることを意味しません。`LexOutput`自体は`Result`ではないため、callerが`errors.is_empty()`を確認し、parser diagnosticやCLI exitに反映する必要があります。構造が継続可能性を提供し、最終的にcompileを許可するかは上位policyが決めます。

## 12. source formatting・source identity・位置表示の境界

<!-- book-anchor:source-format-boundary -->

`tools/fmt/src/mod.rs`には`format_document_text`があります。名前からはlexerの前処理のように見えますが、これが無条件にlexing pipelineへ挿入されていると説明してはいけません。この関数はdocument textを整形する独立utilityであり、CRLFと単独CRをLFへ変え、各行末のspace/tabを落とし、余分な末尾blank lineを除き、非空文書にterminal newline一個を保証します。

### ウォークスルー13――整形するとspanが変わる

<!-- walkthrough -->

入力`let x = 1;  \r\n`をformatすると、行末space二個が消え、CRLF二byteがLF一byteになります。整形後sourceをlexすると、token kindは同じでもEOF byte offsetは小さくなります。整形前sourceに対して作ったspanを整形後sourceにそのまま使えば位置がずれます。

したがって「formatしてからlexする」なら、その整形済みtextが位置契約のsource正本になります。「元fileのbyte位置を診断したい」なら、変換mappingを別途持たない限りsilent normalizationを挟めません。現在のlexer APIはmappingを受け取らず、渡された`&str`に対してのみ正確なspanを返します。

source format testはcomment内容を壊さないこと、二回適用しても結果が変わらない冪等性を検査します。冪等とは`f(f(x)) == f(x)`となる性質で、formatter保存を繰り返しても改行が増減し続けないことを保証します。一方、このtestはlexerとのspan mappingを保証しません。二moduleの責務が分かれている証拠でもあります。

`SourceId = u32`はfrontend crate rootにありますが、`Span`はsource IDを含みません。複数fileを同時に扱う診断では、`SourceId`と`Span`を外側の構造で組み合わせる必要があります。span単独の`4..13`は、どのfileか分からなければglobal locationになりません。

lineとcolumnもSpanのfieldではありません。人間向け表示ではbyte offsetをline/columnへ変換するsource lookupが必要です。さらにLSPではUTF-16 code unit基準のpositionを使う場面があり、これはUnicode scalar数ともUTF-8 byte数とも一致しません。lexerのbyte spanを直接LSP columnと呼んではなりません。変換ownerは診断/LSP側です。

```mermaid
flowchart TB
    F["source file / document"] --> ID["SourceId: which source"]
    F --> TXT["exact &str passed to lexer"]
    TXT --> SP["Span: UTF-8 byte range"]
    ID --> LOC["consumer location"]
    SP --> LOC
    TXT --> MAP["line / UTF-16 mapping owned elsewhere"]
    MAP --> LOC
```

この境界を理解すると、lexerへline number fieldを追加する変更の重さが分かります。全tokenへ重複情報を持たせるのか、source mapで遅延計算するのか、改行正規化前後をどう扱うのかを設計しなければなりません。現実装は小さなbyte spanを広く運び、表示時にsourceと再結合する方向にあります。

### 12.1 `TokenKind`を文法語彙の地図として読む

TokenKindの長いenumは、予約語を一個ずつ暗記する表ではありません。どの段階で語彙の差を固定するかを示すpublic contractです。大きく見ると、名前とliteral、宣言・module語彙、非同期・effect・actor語彙、制御構文、fixity、operatorとdelimiter、補助tokenに分かれます。

名前群ではIdentifierとUpperIdentifierを分けます。これは同じlexeme fieldを持ちながら先頭caseによるcategoryを前計算する設計です。Int、Float、Char、Stringはliteral categoryをkindでも分け、詳細をLiteralMetadataへ置きます。kindだけを見てもparserがどのliteral productionへ進むか決められ、metadataを見れば表記categoryを失いません。

module・宣言群にはmodule、use、as、pub、self、super、let、var、const、mut、move、fn、type、struct、enum、alias、new、trait、impl、externがあります。すべてを「keyword」と平坦化した一variantにしてlexeme比較する設計も可能ですが、Remlはvariantを分けます。parserのmatchは文字列比較をせずexhaustive enum patternを使えるため、typoしたliteralをcompile timeに見つけやすいです。一方、variant追加はpublic serialization shapeとconsumer matchへ波及します。

async、await、yield、spawn、join、effect、handler、conductor、actor、channels、execution、monitoringのような語は、Remlが一般的な式言語だけでなく並行・effect・orchestration surfaceを字句語彙として持つことを示します。lexerがそれらの意味を理解するわけではありません。`effect`を見てもeffect operation tableを作らず、KeywordEffectを返します。語彙の存在とsemantics ownerを分けて読みます。

if、then、else、match、when、with、for、in、while、loop、return、defer、unsafe、perform、do、handle、where、true、false、break、continue、recは制御・式構築へ使われます。true/falseがBoolLiteral kindではなくKeywordTrue/Falseであることも公開設計です。後段はこのkindからboolean式を作ります。literal metadataにはBool variantがないため、token consumerがInt/Stringと同じ処理を期待してはいけません。

fixity指定子を独立kindにした設計は、colonから始まる文字列をparserが分解し直す必要をなくします。`:infix_nonassoc`は一tokenであり、ColonとIdentifierに分かれません。operator declarationを読むparserはkindでassociativity categoryを選べます。ただし`keyword_literal`はfixityも含むため、関数名の「keyword」を自然言語より広く、固定文法literalの逆引きとして理解する必要があります。

operator群にはpipe二種、単一delimiter、assign/arrow、算術、比較、論理、range、underscoreがあります。Ampersandはlogical and `&&`とは別です。Bar `|`とLogicalOr `||`、Assign `=`とEqEq `==`、DotとDotDotとEllipsisのようにprefix関係が多いです。enum分類は認識後の結果であり、競合解決はRawToken側にあります。

CommentとWhitespaceは補助tokenとして型にありますが、main lexerはskipします。これは将来lossless formatter用lexerや別entrypointが同じTokenKindを再利用できる余地とも読めますが、現行sourceにそのconsumerがあると推測してはいけません。EndOfFileは実source sliceを持たないsentinel、Unknownは回復sliceを持ち得る異常categoryです。同じ「補助」でも役割が違います。

### 12.2 `keyword_literal`は逆写像だが完全なpretty printerではない

`TokenKind::keyword_literal`はselfをmatchし、keywordとfixityに対して`Some(&'static str)`を返し、それ以外にはNoneを返します。static strなので呼び出しごとにallocationせず、返値はprogram lifetimeを持ちます。この関数をtoken全体のsource復元器とみなしてはいけません。

Identifierはlexemeを見なければ綴りが分からずNoneになります。IntLiteralもraw lexemeが必要なためNoneになります。PlusやArrowはkindから固定表記を復元できそうですが、この関数の対象外なのでNoneです。名前どおりkeyword/fixityのliteralだけを扱う部分写像です。

Token自身がkeyword lexemeを持つ場合、`token.lexeme.as_deref()`と`token.kind.keyword_literal()`の二経路が同じ文字列を返し得ます。前者はlexerが結果として所有した観測値、後者はkind定義に埋め込まれた正準値です。正常な固定keywordでは一致すべきですが、Token structはpublic fieldなのでconsumerが手作業で不一致tokenを構築することを型は防ぎません。constructorもkindとlexemeの整合性validationをしません。

この不変条件を強くしたければ、fieldをprivateにする、kind別constructorを設ける、debug assertionまたはvalidationを追加するといった選択肢があります。しかし、test fixtureやserde出力、parserがfieldへ直接accessする現在の利用状況を調査する必要があります。現在の契約は柔軟ですが、整合性の責任をconstructor callerに置きます。

### 12.3 serializationで省略されるfield

Token、TokenKind、IntBase、StringKind、LiteralMetadata、SpanはSerializeをderiveします。Tokenの`lexeme`と`literal`には`skip_serializing_if = "Option::is_none"`があります。operator tokenをJSON化するとnull fieldを出すのではなくkey自体を省略し得ます。artifact consumerは「常にlexeme keyがありnullか文字列」と仮定せず、missingを扱う必要があります。

enumのdefault serde representationはderive設定に従います。rename attributeがないためRust variant名が外部shapeへ現れます。`NotEqual`とinternal RawToken::NotEqの差は公開JSONではNotEqual側になります。RawTokenはSerializeをderiveせずprivateなのでartifactへ漏れません。

schema featureの有無も区別します。Token型群はこのfileではSerializeだけをderiveし、UnicodeDetailは`cfg_attr(feature = "schema", derive(schemars::JsonSchema))`を持ちます。Cargo featureがcompile時にschema生成能力を変えても、lexer recognition ruleが変わるわけではありません。V02で見たcompile-time featureとruntime optionの違いがここにも現れます。

serialization可能であることはdeserialize可能であることを意味しません。TokenはDeserializeをderiveしていません。artifactはfrontendから外へ出すviewであり、任意JSONから信頼されたTokenを復元する入口ではありません。この非対称性は、token input validationを持たないこととも整合します。

### 12.4 constructorのgeneric引数とallocation point

`with_lexeme`と`with_literal`はlexemeに`impl Into<String>`を取ります。callerが`&'static str`を渡しても最終fieldはStringなのでallocation/copyが起きます。callerが既存Stringをmoveすればbufferを再利用できる可能性があります。main lexerのkeyword helperはstatic strを渡すため、keywordごとに小さなStringを所有します。

identifier preparationはruntimeから得たowned textをStringにし、そのStringを`with_lexeme`へ渡します。コード上は`lexeme` localをvalueで渡すためmoveでき、同内容をもう一度copyする必要はありません。Unknown branchはborrowed sliceを渡すためString化します。literalの`lexer.slice()`や`collect_string_lexeme`もowned fieldへ入ります。

TokenがCloneをderiveするため、token vectorをcloneすればlexeme Stringもdeep cloneされます。CLI artifact生成やparserへ渡す経路で不必要な全vector cloneがないかはperformanceの調査点になります。一方、Cloneの存在はtest fixtureや複数consumerへ渡す実装を単純にします。APIの便利さとallocation costのtrade-offです。

### 12.5 `UnicodeDetail`は診断再現用の小さな記録である

UnicodeDetailの六つのfieldを順に見ます。`kind`は必須で、InvalidUtf8、UnsupportedScalar、UnsupportedLocale、InvalidIdentifier、InvalidRange、DecodeFailure、EncodeFailureのいずれかです。lexer identifier経路で主に現れるのはInvalidIdentifierとUnsupportedLocaleですが、moduleはdiagnostic/parser共有なので広いruntime error kindを表せます。

`offset: Option<u32>`はUnicode operation内部で問題が起きたbyte位置です。これは必ずしもsource全体のabsolute Span startと同じ座標系ではありません。`UnicodeError::offset()`からu32へtry conversionし、収まらなければNoneになります。frontend spanは問題slice全体、detail offsetはその内部またはoperation入力内の位置という二層になり得ます。diagnostic rendererは両者を混同しません。

`phase`はerrorがどの処理で起きたかを示します。`from_error`はruntime error自身のphaseを所有Stringとしてcopyし、lexer bridgeはそれを`lex.identifier`で上書きします。getterは未設定ならkindに応じ、InvalidIdentifierは`lex.identifier`、UnsupportedLocaleは`lex.locale`、その他は`unicode`を返します。fieldがOptionでもgetterが常に`&str`を返せるのはdefault policyがあるからです。

`raw`は問題となった生断片をowned Stringで持ちます。source全体ではなくidentifier sliceを保存するため、diagnosticをsource bufferから独立してserialize・投影しやすいです。ただし秘密情報を含む長大identifierやログpolicyを考えるconsumerは、rawを無条件に外部送信するかどうか検討する必要があります。

`locale`は指定されたcanonical locale tag、`profile`はunicodeまたはascii-compatのpolicy名を持ちます。lexer Unicode error bridgeはlocaleがSomeのときだけcanonical stringを追加し、profileは常に追加します。ASCII profile違反はこのbridgeを使わずUnicodeDetailがNoneなので、すべてのidentifier errorがprofile fieldを持つわけではありません。

builder methodはselfをvalueで受け、fieldを更新してselfを返します。mutable referenceを外へ漏らさず、`UnicodeDetail::from_error(&err).with_phase(...).with_raw(...).with_profile(...)`と組み立てられます。各Stringはownedなので元errorやoptionsがdropしてもdetailが残ります。

### 12.6 kind label、diagnostic code、messageの三層

`kind_label`はsnake_caseの短いlabel、`unicode_diagnostic_code`は`unicode.` prefix付きのstable codeを返します。InvalidIdentifierなら`invalid_identifier`と`unicode.invalid_identifier`です。FrontendErrorのhuman messageはさらに具体的で、runtime error messageやrequested locale、offsetを含みます。

三層を分ける理由はconsumerが違うからです。人間は「Unicode識別子の正規化に失敗しました」のような文を読みます。structured logやextensionはkind labelをdata valueに使えます。filter、suppress、documentation linkはdiagnostic codeを安定keyにできます。文言変更をcode変更へ直結させません。

`unicode_error_to_frontend`はInvalidIdentifier、UnsupportedLocale、その他でmessage templateを分けます。UnsupportedLocaleではlocaleがなければ`und`をfallbackにしますが、通常そのerrorでlocaleがNoneになるかはruntime契約次第です。offsetがあれば末尾に`(offset N)`を加えます。UnexpectedStructureのunicode fieldへdetailを入れ、recoverabilityはRecoverableで固定します。

### 12.7 `FrontendErrorKind`のvariantはphase専用と共有の中間にある

UnknownTokenはlexer専用に近くspan必須、MissingTokenはparser向けでexpected文字列とspanを持ちます。UnexpectedStructureはmessage、任意span、任意UnicodeDetailを持ち、lexerとparserのより複雑な失敗を受けられます。InternalStateはpackrat cache矛盾など実装bug候補をmessageで表します。

`FrontendError::message()`はkindからhuman textを生成します。UnknownTokenは固定文を返し、MissingTokenはexpectedを埋め込みます。UnexpectedStructureは格納済みmessageをcloneし、InternalStateはprefixを付けます。返値が`&str`ではなくStringなのは、format生成またはcloneが必要だからです。

recoverabilityはkindから自動導出されず、constructor callerが明示します。同じUnexpectedStructureでも状況によりFatalを選べる設計です。lexerの三つのfailure branchはRecoverableを選びます。kindとrecoverabilityの組合せを型が制限しないため、consumerはkindだけで継続可否を決めずfieldを見ます。

### 12.8 source lifetimeとdiagnostic lifetime

Lexerはsourceをborrowしますが、FrontendErrorとFrontendDiagnosticは必要情報をowned valueとして持ちます。UnknownTokenはSpanだけ、UnexpectedStructureのmessageはString、UnicodeDetailのraw/locale/profileもStringです。LexOutputはsource lifetime parameterを持ちません。

このためeditorがdocument bufferを更新しても、以前のLexOutput object自体はRust上有効であり続けます。ただしspanが新documentの位置として意味を保つわけではありません。所有権上の有効性とversion上の鮮度は別問題です。LSP consumerはdiagnosticがどのdocument versionに対するものかを外側で管理する必要があります。

sourceをborrowするtoken設計なら古いbufferがdropできずversion管理へ影響します。現在のowned projectionはその結合を避けますが、raw lexeme copyとmemory使用を伴います。architecture choiceを評価するとき、単一batch compileだけでなくincremental/editor consumerも考えます。

### 12.9 byte offsetを安全にsliceへ戻す条件

Spanが任意のpublicなu32二値である以上、すべてのSpanが`&text[start..end]`として安全に使えるとは限りません。endがtext lengthを超えている、start/endがUTF-8 scalarの途中にある、別のsourceに由来する、あるいは逆転したfield literalであるといった可能性があります。lexer自身が作ったspanはgenerator rangeとoffsetから得られるため境界を満たしますが、deserializeや外部からのconstructionを将来許すならvalidationが必要になります。

`collect_string_lexeme`はabs_rangeを直接textのindexに使います。このrangeは直前のlexer spanから作られるというpreconditionに依存します。public utilityとして任意のrangeを取る関数ではなくprivate helperであることが、不変条件を局所化しています。

diagnostic rendererがspanをsourceへ戻すときは、source ID/version、bounds、char boundaryを確認するか、span producerを信頼できる閉じた経路に限定します。byte spanの単純さはvalidation不要を意味しません。

### 12.10 `format_document_text`の全分岐

関数は空入力を特別扱いし、空Stringを返します。一般分岐の最後でterminal newlineを付ける設計でも、空fileだけはnewline一個には変えません。空fileを保存しても勝手に一byteのfileにならない契約です。

非空入力はまずCRLFをLFへ置換し、次に残る単独CRをLFへ変えます。順序が逆だとCRLFをLF二個にしてしまうため、この順番には意味があります。その後LFで行に分割し、各lineの末尾にあるspaceとtabだけをtrimします。leading whitespace、行中の空白、comment markerには触りません。

末尾がempty lineである間、vectorからpopします。これにより、terminal newlineでsplitした最後のempty、複数のblank line、spaceだけだったがtrimでemptyになった行が除かれます。全lineが消えた場合はnewline一個を返します。したがって、spaceだけの非空documentは空Stringではなくnewline一個になります。元からemptyの場合だけ空Stringです。この差は明示的なbranchの結果です。

lineが残ればLFでjoinし、最後にterminal LFを一個pushします。内部のblank lineはvectorの中間に残るため維持されます。comment内容も行末tabだけはtrimされるため、「commentを完全なbyte列として保持する」という意味でのlosslessではありません。module commentにあるlossless normalizationは行内容を構文木から再構築しないという意味であり、改行形式とtrailing whitespaceは意図的に変えます。

unit testのfixtureには、module行末のspace、comment行末のtab、CRLF、末尾blank lineがすべて含まれます。期待値では二行の内容がLFで終わり、余分な空白がありません。二回目のformat結果が一回目と同じこともassertします。lexerはcommentをskipするため、token kindだけならformat前後で同じになる可能性が高いですが、byte spanは変わります。この二つを同時に押さえることが、責務境界の理解につながります。

### 12.11 formatting前後の診断を取り違えない

formatterが整形結果をpreviewし、そのtextを新しいdocument versionとしてlexerへ渡すなら、返るspanはpreviewに対して正しい位置を指します。元のdocumentへ同じspanを描画してはいけません。CRLF一箇所につき後続のbyte offsetが一つずれ、trailing spaceの削除でも行末以後がずれるからです。

位置mappingを作るなら、単なる全体の差分値では足りません。各置換・削除点より後ろで累積差が変わります。さらにUTF-16 positionへ変換するなら、Unicode文字ごとのunit数も必要です。V03のsource formatterもlexerもこのmappingを返しません。consumerがformatとdiagnosticを同時表示する機能を作るときの設計課題です。

### 12.12 source facadeの「小ささ」を維持する利点

SourceBuffer traitは`as_str`という一つのmethodだけであるため、Stringやborrowed str以外のropeやmapped fileを追加する場合も、最終的に連続した`&str`を提供できれば実装できます。一方、非連続なropeから毎回flattenするcostや、そのbuffer lifetimeは実装側の責任になります。trait名だけからrandom access abstractionを期待してはいけません。

Lexer wrapperもsource referenceという一つのfieldだけで、cacheやcurrent offsetを持ちません。`run`ごとに先頭から解析するstateless facadeです。incremental lexingを加えるなら、このwrapperへoffsetを足すだけでは不十分です。前のtoken state、literal/commentの途中、edit前後のspan、Unicode warning cacheをどう再利用・無効化するかを設計する必要があります。

現在の小ささには、同じinput/optionsなら副作用なしに同じ結果を得やすいという利点があります。LexOutputのvector allocation以外に外部stateを書き換えず、localeもvalueとして渡します。testが並列実行しやすく、call siteが結果の所有権を明確に持てます。

### 12.13 全経路ラボ――一行をbyte 0からEOFまで追う

ここまで個別に見た部品を、`let 解析器 = 0x2A |> emit`という一行へ統合します。末尾にはLF一個があるものとします。全体は29 byteです。`let`が0から3、spaceが3から4、日本語識別子が4から13、spaceが13から14、assignが14から15、spaceが15から16、hex literalが16から20、spaceが20から21、pipeが21から23、spaceが23から24、`emit`が24から28、LFが28から29です。

最初の反復はoffset 0です。`consume_skippable`は0を返します。remaining slice全体に対してRawToken lexerを作り、KeywordLetがlocal `0..3`で得られます。absolute spanも`0..3`、consumedは3です。keyword armはTokenKind::KeywordLetとlexeme `let`をpushし、loop末尾でoffsetを3にします。

二回目はoffset 3です。remainingの先頭がspaceなのでskip helperが1を返し、offsetを4へ進めてcontinueします。この反復ではRawToken lexerを作りません。空白tokenも作られません。

三回目はoffset 4です。RawToken identifier regexは三つの漢字を一つの候補として取り、local rangeは`0..9`です。文字数3ではなくbyte長9です。absolute rangeは`4..13`、consumedは9です。Unicode profileなのでASCII rejectionはありません。先頭`解`はuppercaseでないため、candidate kindはIdentifierです。runtime preparationが成功し、owned lexeme `解析器`を持つTokenをpushします。script countsはHan一種類なのでconfusable warningは出ません。offsetは13になります。

四回目はspaceを1 byte skipしてoffsetは14になります。五回目はAssignのlocal `0..1`をabsolute `14..15`へ変換し、Token::newでlexemeなしのtokenをpushします。次のspace後、offsetは16になります。

`0x2A`ではIntLiteral regexが4 byteを取ります。decimal regexが先頭`0`へ一致できても、hex全体の長い一致が選ばれます。detect_int_baseは先頭二byte`0x`からHexadecimalを返します。Tokenはkind IntLiteral、span `16..20`、lexeme `0x2A`、literal metadata Int/Hexadecimalを持ちます。

offset 20のspaceを飛ばしてoffsetは21になります。`|>`ではPipeForwardが2 byteを取り、Bar一個ではありません。Token::newなのでspan `21..23`以外の追加情報はありません。space後の`emit`はIdentifier、span `24..28`、owned lexemeを持ちます。ASCIIだけでもUnicode profileでは同じprepare関数を通ります。

最後のLFはoffset 28でskipされ、offset 29となります。while条件`29 < 29`がfalseになり、loop外でEOFをspan `29..29`としてpushします。最終的なtokensは7個、errorsは0、warningsは0です。空白を数えなければ実token6個にEOF一個です。

<!-- walkthrough -->

このウォークスルーで確認すべきなのは、各tokenの内容だけではありません。skipだけの反復もoffsetを進めます。local rangeは毎回0から始まり得ます。日本語identifierのconsumedは9です。literalだけがbase metadataを持ちます。pipeはlexemeを持ちません。LFを消費してからEOF位置をsource lengthへ置きます。このように、個別のhelperの説明が一つのloop invariantへ統合されます。

### 12.14 loop invariantを反復の前後で書く

loop invariantとは、各反復の開始時に常に成り立ち、処理後も次の反復へ保存される条件です。`lex_source_with_options`では、第一に`0 <= offset <= text.len()`です。第二に`text[..offset]`はすでにskipまたはtoken/errorとして処理済みです。第三にtokens内の非EOF spanは処理済みprefix内にあり、原則としてsource順です。第四にerrors/warningsも処理済みspanだけを参照します。第五にoffsetはUTF-8 boundaryです。

skip branchはskipped prefixがspace/commentであることを確認し、offsetをそのbyte数だけ増やすため不変条件を保ちます。recognition branchはlocal rangeをabsoluteへ変換し、そのsliceをtokenまたはUnknownとして表現します。offsetをconsumedだけ増やすので処理済みprefixが伸びます。early continueするASCII branchも自前で増やします。

EOFはloop invariantの対象外で、loop終了後のpostconditionです。tokens末尾がEndOfFile、spanがsource lengthのempty range、すべての入力prefixが処理済みとなります。errorがあってもpostconditionを保つことがconsumerを単純にします。

変更reviewでは、追加branchがこの不変条件を破らないか問います。warningだけを出してtokenをpushし忘れる、error後にoffsetを進めない、scannerがrange外をbumpする、local spanをabsoluteにしない、EOFを二回pushする、といったbugを具体的に検出できます。

### 12.15 時間計算量をsourceから控えめに読む

main loopは入力prefixを順に進むため、表面的にはsource byte数に比例します。space/comment helperも進んだbyteを再訪しない通常caseではlinearです。custom scannerも各literal/comment内容を終端まで走査します。しかし各反復で新しいRawToken lexerを作り一tokenだけ取るため、generator initialization costがtoken数に比例します。

raw string scannerはquote候補ごとにhash_count分を比較します。content長をn、hash数をhとすれば、quoteが多いworst caseでは概ねn掛けるhの比較になり得ます。通常hは小さいですが、syntaxが任意多数のhashを許すならadversarial inputの観点があります。scannerがhash数に上限を置いているかはこのfunctionからは読み取れません。

confusable detectionは成功したUnicode identifierごとにgrapheme segmentationを行い、HashMapでscript countsを作ります。ASCII identifierもUnicode profileならprepare後に検知関数へ進みます。`segment_graphemes`の内部costはruntime実装に依存するため、V03だけから完全なcomplexityを断言しません。識別子数と長さが大きいsourceでは、字句recognition以外のcostになり得ます。

allocationはtokens/errors/warnings vectorの成長、lexeme String、UnicodeDetail、warning notes/extensions、script HashMapで起きます。vector capacityを事前にsource lengthから正確に推定するのは難しいです。optimization前にはtoken数、平均lexeme長、Unicode比率、warning有無のrepresentative benchmarkを用意します。

### 12.16 手動skipとgenerator skipの二重性を保守する

RawTokenのSkipには空白regexとline comment regexが`logos::skip`付きで宣言されます。一方、main loopは同じ対象を`consume_skippable`で先に除きます。この二重性について、どちらかが完全にdead codeだと即断して削除すると、別のRawToken利用やedge caseを壊す可能性があります。RawTokenはprivateなので、利用箇所をrepository全体で検索し、main loop以外の利用がないか確かめます。

block commentでも、RawToken callbackとmanual helperの双方が入れ子depthの処理を実装しています。正常に閉じたcommentについては挙動を一致させる必要があります。未終端時はcallbackがNoneを返すのに対し、manual helperは戻りbyte数を計算するため、failure semanticsが特にずれやすいです。

整理するなら、一方を唯一のownerにしてもう一方を削るだけでなく、line/block/whitespaceの成功と未終端、nested、comment直後のtoken、EOFをtestで固定します。将来formatter用にcomment tokenを残すなら、skip optionをconfigurationにするarchitectureも検討します。現在のparser向けentrypointはlossy token streamです。

### 12.17 literal delimiterをbyteで走査する理由と制約

raw/multiline scannerはASCII delimiterだけを探すため、byte走査が自然です。UTF-8の非ASCII byte列中にASCII quote byteがcontinuation byteとして現れることはありません。UTF-8 continuation byteは0x80以上だからです。そのため、内容のUnicode scalar境界をdecodeせずにquoteを安全に見つけられます。

normal/char scannerは`char_indices()`を使います。escape対象のbackslash、quote、newline、CRはいずれもASCIIですが、indexがUTF-8 byte offsetとして得られるため、非ASCII contentを1 scalarずつ飛ばせます。`idx + 1`でquoteの1 byteを含めます。

raw scannerのhash countは、開始sliceのcharsをfilterして求めます。開始regexに現れる文字がASCIIだけなのでbyte countでも同じですが、hash文字数を数える意図が明確です。閉じ候補の比較にはremainder byte sliceのgetを使うため、末尾で長さが不足してもpanicせずfalseになります。

multiline scannerの条件は、offset + 2がlength未満の間だけ3 byteを読むというものです。終端候補が末尾に2 byteしかなければ失敗します。成功時はoffset + 3だけbumpして三連quote全体を含みます。このoff-by-one境界は、empty multilineやcontent末尾にquoteが1個・2個・3個ある場合のtestで固定したいです。

### 12.18 error objectとwarning objectの構造差

lexer errorsは`FrontendError`で、kindとrecoverabilityを持ちます。一方、warningは`FrontendDiagnostic`で、severity、domain、code、notes、extensionsを持ちます。なぜ両方を同じenum vectorにしないのでしょうか。errorはparser recoveryと共有する制御情報であるのに対し、warningは表示・filter・security metadataを豊かに持つdiagnostic modelだからです。

confusable warningはDiagnosticSeverity::WarningとDiagnosticDomain::Securityを明示し、code W6101に加えて`unicode.confusable` codeもpushします。note kind `confusable`にprimary/mixedの説明を置き、extension JSONにmachine-readable fieldsを置きます。単一のmessage Stringだけの場合より、consumerの選択肢が多いです。

Unicode preparation failureでは、現段階ではFrontendErrorのUnexpectedStructure内にUnicodeDetailを埋め込みます。上位のdiagnostic builderがこれをFrontendDiagnosticへ投影する可能性があります。lexer単体ではerrorsとwarningsの型が異なるため、callerは単純にchainする前に変換を行う必要があります。この境界が、V04のparser driverでのdiagnostic統合へ続きます。

error vectorとwarning vectorにはそれぞれ発生順にpushされますが、異なるvector間のglobal orderは表現されません。同じspanのerrorとwarningがある場合に表示順を決めるのはconsumerです。現在、identifier preparation failure時はconfusable detectionへ進まないため、同じidentifierに対して両方は出ません。

### 12.19 identifier armのcontrol flowを一行ずつ再構成する

identifier armはmain match中で最もbranchが多いです。最初に`lexer.slice()`を借ります。次にAsciiCompatかつ非ASCIIであれば、errorとUnknownをpushし、offsetを進めてcontinueします。この時点では大小文字分類もruntime preparationもconfusable detectionも行いません。profile policyによってここで短絡します。

その次に、sliceが単独underscoreかを調べるbranchがあります。RawTokenには単独underscore専用の規則が高いpriorityで存在するため、通常はRawToken::Underscore armへ行くと考えられますが、防御的な処理としてIdentifier armにも残っています。このbranchはtoken push後にcontinueする一方、branch内でoffsetを更新しません。もし実際に到達すれば共通のoffset加算を飛ばすため、forward progress上の注意点になります。固定規則のpriorityにより到達不能であることに依存しているように見えますが、規則変更時にはtestで確認すべき箇所です。

単独underscoreでなければ先頭charを取り、空ならunderscoreをfallbackにします。ただしIdentifier regexは空文字列に一致しないため、このfallbackは防御的な処理です。次にuppercase判定でcandidate kindを決め、prepare関数を呼びます。成功時だけcandidate kindのtokenをpushし、Unicode profileならconfusable検知を行います。AsciiCompatでASCIIとして成功した場合はconfusable検知を省きます。

prepare失敗時は、boxed errorをdereferenceしてerrorsへmoveし、raw sliceのUnknownをpushします。このbranchはcontinueせず、match後の共通offset加算へ進みます。ASCII rejectionとUnicode rejectionは最終結果が似ていても、offset更新のownerが異なります。refactoringで2つのbranchを共通helperへ寄せるなら、control flowも統一する必要があります。

この読み方は、functionを上から眺めるだけでなく、各branchについてtoken push、error push、warning push、offset update、continueの五列を表にする方法です。複雑なscanner loopをreviewするときに再利用できます。

### 12.20 `consume_skippable`を小さなlexerとして読む

helperはbyte index `i`を0から進め、現在byteで四つに分岐します。space、tab、CR、LFなら1増やします。slashの次がslashなら2増やし、LFまたは末尾まで進みます。slashの次がstarならdepth 1で開始し、nested open/closeを数えます。それ以外ならouter loopをbreakして、最初の非skip byte位置を返します。

line comment branchはnewlineそのものを内側loopで消費しません。しかしouter loopへ戻ると現在byteがLFなのでwhitespace branchが1増やします。結果としてcommentとその改行をまとめてskipします。file末尾にnewlineがなければiはlengthになり、そのまま返ります。

block comment branchは閉じdelimiterを見つけてdepth 0になるとinner loopをbreakします。その後もouter loopを続けるため、直後のspaceや別のcommentも同じ呼び出しでまとめて消費できます。`/*a*/ //b\n x`なら、block、space、line comment、newline、spaceまでが1回のskipped countに入り、xで止まります。

この「連続した全trivia prefixをまとめる」性質により、main loopは空白一文字ごとに新しいRawToken lexerを作りません。triviaとは、構文意味には通常影響しないがsource中に存在する空白やcommentを指します。ただしformatterやcomment attachmentではtriviaも意味を持ち得るため、parser向けlossy streamに限定した用語です。

未終端block commentでは、inner conditionが末尾近くでfalseになった後、明示的なerrorを作らずouterの判断へ戻ります。最後の1 byteの扱いはcontentに依存し得ます。これが、専用のfailure testなしに理想挙動を断言しないと先に述べた理由です。manual helperを認識器として使うなら、成功byte countだけでなくfailure情報も返す型へ変える案があります。

### 12.21 lexemeを保存する理由をconsumer別に分ける

parserはIdentifier名とliteral表記を必要とします。diagnosticは不正名やliteralをmessageへ引用したいです。token artifactはcompile pipelineの観測用にraw表記を出したいです。formatterは元表記を保ちたい場合があります。これらのconsumer要求がlexeme fieldを正当化します。

一方、すべてのtokenへsource sliceをcopyすればmemoryを浪費します。括弧、comma、単一operatorはkindとspanで足ります。必要ならsourceとspanから復元できますが、LexOutputがsourceを所有しないため、後でsourceなしにartifactを作るconsumerには復元できません。現在の選択は「可変または診断上重要な綴りを所有し、固定記号は省略」に近いです。

keyword lexemeの所有はこの原則の境界例です。固定綴りですが、push_keywordは保存します。artifactの一貫性、既存consumer、単純なhelperが理由候補ですが、sourceに設計理由の明記はありません。本文は観測事実と推測を分けます。optimizationでkeyword lexemeをNoneにするなら、JSON差分とconsumer testを先に調べます。

APIの形から、normalization後のidentifier lexemeは元sourceと常に同一とは限らない可能性を考慮します。ただし固定testは非NFCをrejectし、成功caseではexpected lexemeとの一致をassertします。現baselineでどの成功入力が変換されるかは、runtime testを追加調査しない限り断言しません。raw source復元にはspanと元text、semantic nameにはprepared lexemeという二つの情報源を保つのが安全です。

### 12.22 literalを早く値へしないことの診断上の価値

整数をlexerで即座にmachine integerへ変える設計では、巨大値がoverflowしたときにlexer errorにするかbig integerを使うかの判断が必要になります。Remlはbase metadataとraw lexemeを残すため、後段が期待型や任意精度policyを見て値を解釈できます。separator位置の詳しい診断でもraw表記へ戻れます。

floatもIEEE valueへ即変換しないので、丸め、NaN spelling、overflowを字句認識と分離できます。Char/Stringもescape decode前の表記を残します。error messageで「このescapeが不正」とsourceの該当部分を指すにはraw spellingが重要です。

代償は、複数consumerが同じdecodeを重複実装する危険です。正準literal lowering ownerを後段に一つ定め、parser、typechecker、interpreterが別々にparseしないarchitectureが望ましいです。本巻はlexerがその値変換ownerではないことまでを確定し、後段実装は別分冊で追います。

### 12.23 よくある五つの誤読

第一の誤読は、Spanをcharacter indexと呼ぶことです。正しくはUTF-8 byte offsetの半開区間です。第二は、RawTokenとTokenKindを同じenumの内部・外部名とだけ考えることです。実際にはscanner resultからmetadata付き公開値へのenrichmentがあります。

第三は、Unicode profileが任意のUnicodeを許すと考えることです。XID候補、runtime preparation、NFC/Bidi policyがあります。第四は、Recoverable errorならcompile成功と考えることです。lexerは継続材料を返すだけで、上位がexitを決めます。第五は、test suite名から完全網羅を推測することです。assertion fieldとnegative caseを読まなければ保証範囲は分かりません。

さらに、source formatterをlexerの暗黙の前処理、SourceIdをToken内field、Comment variantを通常生成token、String metadataをdecoded value、priorityを演算子precedenceと読む誤りがあります。いずれも隣接概念を一語でまとめた結果です。本巻では型fieldとcall siteへ戻ることで区別しました。

### 12.24 V03で確定した事実と残した問い

確定した事実は次のとおりです。

- sourceはborrowされ、公開結果はownedです。
- spanはbyte半開区間です。
- main loopはremaining sliceを一tokenずつ認識し、triviaを手動skipしてabsolute spanへ加算します。
- EOF、identifier三分岐、literal metadataはsourceとfocused testから追跡できます。

sourceから推論できても、専用の動的testで固定されていない点もあります。

- 全unknown inputでの最小前進と、全unterminated delimiterのrange。
- RawToken identifier arm内にある単独underscore branchの到達可能性。
- 4 GiB超castと、raw stringの大量hashに対するresource上限。

これらは読者に隠さず、変更時の調査点として残します。

本書の「完全」は、未知を消すことではありません。どの主張が型とbranchで確定し、どれがtestで再現され、どこから先が推論・未保証かをsource levelで位置づけることです。その区別が、実装を安全に読むための最終的な道具になります。

### 12.25 token列を読むための実践的な手順

実際のdebugでは、最初から1,225行のlexerを読み直す必要はありません。まず問題sourceを最小化し、期待token列をkind、span、lexeme、literalの四列で手書きします。次にLexOutputのerrorsとwarningsを別列へ置きます。期待と観測の最初の相違点を探せば、認識、位置、enrichment、diagnosticのどの層かを絞れます。

kindが違いspanは正しいならRawToken競合またはmain match mappingを見ます。span終端がdelimiter一個分ずれるならscanner bumpを見ます。先行空白の長さだけ全spanがずれるならabsolute加算またはskip offsetを見ます。kind/spanが正しくlexemeだけ違うならprepare_identifier、collect_string_lexeme、constructorへの引数を見ます。tokenは正しくerrorだけ欠けるならfailure branchと上位diagnostic投影を見ます。

Unicode caseではsourceを見た目だけでcopyせず、code point列とUTF-8 byte列を表示します。precomposedとcombining form、LatinとCyrillicのlook-alike、通常spaceとzero width scalarは画面で区別しにくいです。test sourceにescape表記を使い、message fragment、raw lexeme、span byte長を一緒にassertします。

literal caseでは開始delimiter、内容、閉じdelimiter、直後tokenを別々に記録します。直後tokenを置くのはscannerが過剰consumptionしていないことを検査するためです。EOFだけを後ろに置くcaseと正常identifierを置くcaseの両方があると、未終端時の回復範囲も分かりやすいです。

### 12.26 設計の選択を代案と比較する

一つの`logos` iteratorを最後まで回す代案に対し、現在の実装はremaining sliceごとに一tokenを取ります。この形は手動skipとabsolute offsetを統合しやすく、failureごとに新しいgenerator stateから再開できます。代償は、tokenごとのlexer初期化と、local-to-absolute変換を自前で正しく行う必要があることです。

tokenがsourceをborrowする代案に対し、現在の実装はowned lexemeを選びます。結果をsource lifetimeから独立させられるため、diagnosticやartifactを保持しやすいです。代償はallocationです。line/columnをtokenへ埋める代案に対し、byte spanだけを持ちます。小さく合成しやすい一方、表示時にsource mapが要ります。

不正入力で即returnする代案に対し、UnknownとRecoverable errorを選びます。editor experienceと複数診断に有利な一方、cascade diagnosticとconsumer complexityが増えます。Unicode混在を全面拒否する代案に対し、一定条件をwarningにします。国際化を保ちますが、heuristicの限界をdocument化しなければなりません。

これらは絶対的な優劣ではありません。Remlの現在のconsumer、runtime Unicode subsystem、CLI/LSP、parser recoveryに合う組合せとしてsourceに現れています。変更提案では、代案の一面だけを強調せず、所有権、診断品質、compatibility、performance、testabilityの全軸を比較します。

### 12.27 読者がsourceへ戻るためのsymbol索引

source入力境界を再確認するなら`SourceBuffer::as_str`、`Lexer::new`、`Lexer::run_with_options`を起点にします。位置なら`Span::new`、`Span::len`、`SpanTagged::map`です。token情報なら`Token::new`、`Token::with_lexeme`、`Token::with_literal`、`TokenKind::keyword_literal`を見ます。

認識規則ならprivate enum`RawToken`のattribute、複雑delimiterなら五つの`lex_*` callback、triviaなら`consume_skippable`です。全体stateなら`lex_source_with_options`のoffset初期化、skip、lexer.span、abs_range、match、共通加算、EOFを順に読みます。

identifierなら`IdentifierProfile::from_str`、`prepare_identifier_token`、`is_upper_identifier_start`、`push_ascii_error`です。安全性warningなら`detect_confusable_identifier`、`is_allowed_script_mix`、`build_confusable_warning`です。error detailなら`unicode_error_to_frontend`、`UnicodeDetail::from_error`、`unicode_diagnostic_code`です。

この索引は本文を短縮するためではなく、本文で理解した因果を実fileで再現する入口です。symbol名が将来変わっても、source borrow、byte position、recognition、enrichment、recoveryという責務で新ownerを探せるようになることが到達点です。

## 13. testを読む――通った件数よりassertionの形を見る

testは実装説明の脚注ではありません。ある入力に対して、どの出力fieldを契約として固定しているかを示す実行可能な読解資料です。ただしtest名や成功件数だけでは保証範囲を判断できません。fixture、options、tokenの探し方、assertion、検査していない値まで読む必要があります。

現行sourceに対して三つのintegration test binaryをfocused実行しました。`lexer_identifier.rs`は5件、`lexer_token_coverage.rs`は6件、`lexer_unicode_identifier.rs`は2件で、合計13件が成功しました。module内lexer unitは4件、source format unitも4件が成功しました。件数は実行時点の観測であり、本節の目的は数字を並べることではありません。なぜ各testが別々の契約を固定するのかを読みます。

### test helperはpublic APIの利用例である

三つのtest fileはいずれも`LexerOptions`を組み立て、`lex_source_with_options`を直接呼ぶhelperを持ちます。これはCLI設定やparserを通さず、lexer単体の入力と出力を観測するtest seamです。test seamとは、大きなsystemの一部を分離して刺激・観測できる境界を指します。

`collect_tokens(source, profile)`はlocaleをNoneにしてprofile差だけを変えます。`lex_unicode(source, locale)`はprofileをUnicodeに固定し、locale差だけを変えます。optionsの二軸を一度に変えないため、失敗原因を特定しやすいです。新しいoptionを追加する場合、こうしたconstructor literalをすべて更新する必要があることもsource searchで分かります。

`first_non_eof_token`はEOF以外の最初のtokenを選びます。空であればpanicするため、「入力caseは少なくとも一つの実tokenを返す」というtest前提が明示されます。`find_token`はkindとlexemeの両方を比較します。kindだけを比較すると、別のidentifierを誤って成功と見なす可能性があるからです。

### ASCII成功matrixが固定するもの

`ascii_profile_accepts_basic_identifiers`は`foo`、`_aux`、`parseExpr`、`parse_expr`、`var123`をcase tableにします。それぞれerrorsが空、最初の非EOF token kindがIdentifier、lexemeが期待値と一致することを検査します。

このtestから、underscore開始と途中のunderscore、digit後続、camelCaseがASCII compatibilityで受理されると分かります。しかし単独underscoreのUnderscore分類、先頭digitの拒否、すべてのASCII punctuationはこのtestの保証外です。一つのmatrixを「ASCII lexical grammar全体」と過大評価しません。

### 多言語成功matrixが固定するもの

`unicode_profile_accepts_non_ascii_identifiers`は日本語、Greek、Cyrillic、Koreanを含みます。日本語の`れむる`、KatakanaとKanjiの`ユーザー_識別子`、Cyrillic lowercase、KoreanはIdentifier、Greek uppercaseはUpperIdentifierです。各caseでerrorsが空であり、期待kindとlexemeのtokenが存在することを確認します。

これは「任意Unicode文字が使える」という保証ではありません。RawTokenのXID系property、runtime prepare policy、Bidi拒否などの制約があります。成功caseは代表scriptのpositive evidenceです。negative evidenceは別testが担います。

### 非NFC testは名前に反して保存ではなく拒否を検査する

`unicode_profile_preserves_normalized_identifiers`というtest名だけを読むと、非NFC入力がNFCへ変換されるように思えるかもしれません。本文を読むと、combining sourceがUnexpectedStructureを持ち、Unknown lexemeへ元の`cafe`+combining markが保存されることを検査します。ここでpreserveされるのは正常化済み成功名だけではなく、失敗時のraw evidenceです。

同じtest後半はArabic identifier中のZWJが成功token lexemeに残ることを確認します。非NFC combining markとZWJを一括して「非ASCII制御」と扱っていません。runtime policyにより前者は拒否、後者は許容されるcaseがあります。

### contextual keyword testがlexer/parser境界を固定する

`context_keywords_are_tokenized_as_identifiers`は`operation`と`pattern`がIdentifierとして存在し、`KeywordOperation`または`KeywordPattern`として残っていないことを検査します。TokenKind enum側に歴史的・将来的variantが存在しても、現在のRawTokenとmain matchが専用keywordを生成しないことを実行で固定します。

このtestを削除してRawTokenへ固定keywordを追加すると、一見lexer testが整理されてもparserの文脈解釈を壊し得ます。contextualityは複数moduleにまたがる契約であり、lexer変更時にparser regressionを走らせる理由になります。

### token coverageは「全variant coverage」ではない

`lexer_token_coverage.rs`という名前も、実際の検査範囲を慎重に読む必要があります。ここで検査しているのは、Unicode identifier、UpperIdentifier、ASCII拒否、整数基数、string kind、二つのpipe tokenです。TokenKindの全variantを一つずつ生成するexhaustive tableではありません。

整数testはtokensを順に走査し、literal metadataがIntであるもののbaseだけを集めます。lexeme、span、errorsはassertしません。したがってbase orderは強く固定しますが、separator spellingや数値validationには別のtestが必要です。

string testは四つのbooleanを立て、Normal、Raw、Multiline、Charがすべて見つかることをassertします。各lexemeの内容、span境界、escape decode、token順は検査しません。module内のraw string testがlexemeを補いますが、全literalのdelimiter range matrixにはなっていません。

pipe testは`|>`と`~>`のkindが存在することを検査します。周囲のidentifierのspanや、`|`単独との競合は未検査です。新しいoperatorの追加時にこのtest styleを拡張するなら、単なる存在確認だけで十分か、最長一致とspanも固定すべきかを判断する必要があります。

### Unicode success/error matrixは最も強いspan oracleを持つ

`lexer_unicode_identifier.rs`はcase structにname、identifier、expected lexeme/kindまたはmessage fragments、localeを持ちます。table-driven testとは、処理骨格を一つにして入力と期待値をdata tableへ並べる形式です。case追加時にassertionを複製せず、すべて同じ強さで検査できます。

success matrixは、errorsが空であること、期待tokenが存在すること、lexemeが一致すること、そして`span.len() == expected_lexeme.len()`であることを検査します。CJK、emoji family ZWJ sequence、Arabic ZWJのように見た目の文字数とbyte長が大きく異なるcaseが含まれるため、byte span契約への強い回帰防止になります。

error matrixは、errorsが空でないだけでなく、ちょうど一件であることを検査します。さらにUnexpectedStructureのspan、message fragment、期待するraw Unknownを確認します。最後に、Unknownとdiagnosticのspanの一致、およびraw UTF-8 byte長との一致を検査します。failureを単なる拒否ではなく、診断と回復tokenの整合性として固定しています。

### ウォークスルー14――一つのfailure caseをassertion順に読む

<!-- walkthrough -->

`bidi_rlo` caseでは、identifierが`foo\u{202E}bar`、expected Unknownも同じraw、message fragmentが`U+202E`、localeがNoneです。testは`let {identifier} = 1`を組み立てます。lexerがerrorを出さなければ最初のassertで失敗し、errorが二重発行されても次のassertで失敗します。

error kindがUnknownTokenなど別variantならpattern matchでpanicします。messageがgenericでcode pointを失えばfragment assertで失敗します。Unknownを作らなければtoken searchで失敗します。diagnosticがidentifier全体、Unknownが制御文字一個だけという不一致もspan equalityで失敗します。最後にUTF-8 byte長との一致を検査します。この一本のcaseが、classification、message evidence、recovery token、位置という四層を同時に守ります。

### unit test filter実行から分かること

`cargo test --manifest-path compiler/frontend/Cargo.toml --lib lexer::tests::`を実行すると、libraryのunit test 4件が成功しました。`--lib`を付けないfilter実行では、Cargoが同packageのintegration binaryも起動し、名前に一致せず0件として報告することがあります。大量の`0 tests`を失敗や全test実行と読み違えてはいけません。

同様に`cargo test --manifest-path compiler/frontend/Cargo.toml --lib source_format::tests::`では現行4件が走ります。Gate記録ではcommandのexit 0だけでなく、何件がselectedされ、何件がfiltered outされたかを書きます。focused testは調査速度と原因分離に優れますが、frontend full suiteの代替ではありません。

### まだ足りないtestを本文で隠さない

現行のproperty testは未知文字、Unicode、未閉鎖literal/commentを含む入力で、非EOF tokenの正span、順序、入力境界、EOF位置を固定します。ただし各未閉鎖delimiterの診断code・message・回復tokenを個別に固定するtable、すべてのoperator最長一致、Span逆転clamp、4 GiB cast境界は引き続き弱い領域です。source読解から期待挙動を説明できる部分はありますが、実行契約として固定するなら追加testが必要です。

本書の役割はtest不足を実装済み保証へ言い換えることではありません。現在のsourceから確実に言えること、実行testが再現したこと、今後testで固定すべきことを分けます。この区別が、読者に安全な変更判断を与えます。

## 14. lexerを変更する――一行追加が波及する範囲

lexerはfrontend入口に近いため、小さな分類変更がparser、formatter、diagnostic、artifact、testへ広がります。変更ガイドでは「どのfileを編集するか」だけでなく、どの不変条件を再確認するかを扱います。

### scenario A: 新しい予約語を追加する

仮に`select`を常時予約語へ加えるとします。最低限、`TokenKind`へKeywordSelect、`RawToken`へ`#[token("select")]`、main matchへpublic token変換を追加します。さらにparser側でそのkindを消費する構文を追加し、token artifact serializationやdebug表示がderive任せで問題ないか確認します。lexer positive testだけでなく、従来`select`をidentifierとして使っていたprogramにとってbreaking changeになることも評価します。

重要な問いは、本当に常時予約すべきかです。`operation`や`pattern`のように特定構文だけで意味を持つならcontextual keywordとしてIdentifierのままparserで判断する選択があります。RawTokenへ追加すれば既存変数名を全contextで奪います。言語仕様の予約語表、compatibility policy、parser recoveryを同時に見ます。

最長一致について、固定keyword`select`とidentifier`selectValue`を比較します。generatorは長いidentifier全体を選ぶ必要があります。testには`select`単独がkeyword、`selectValue`がidentifierという対を置きます。case-insensitive languageではないため`Select`の期待分類も明記します。

### scenario B: 新しい複合operatorを追加する

`??`を追加するならTokenKind、RawToken、main match、parser precedence/fixityへ波及します。既存Question `?`があるため、`a??b`がQuestion二個ではなく新token一個になる最長一致testが必要です。`???`をどう切るかも境界caseになります。

lexer priorityとparser precedenceを別々に設計します。RawToken priorityは`??`を一tokenとして認識させるためのものであり、parser precedenceはそのtokenが加算やpipeとどう結合するかを決めます。片方の数値をもう片方へ流用する概念ではありません。

operatorは通常`Token::new`でlexemeなしになります。diagnosticやformatterが元表記を必要とするならkindから正準表記を得るmappingがあるか確認します。将来operator aliasを許すなら、同kindへ複数綴りを写してlexemeを捨てる設計で情報が足りるか再検討します。

### scenario C: literal syntaxを増やす

byte stringやinterpolated stringを追加する場合、単にregexを一本加えるだけとは限りません。開始delimiter後にescape、nesting、interpolation braceを追うならcustom scannerまたはlexer modeが必要になります。公開TokenKindを既存StringLiteralへまとめるのか新kindにするのか、StringKindへvariantを増やすのかをconsumer要求から決めます。

scannerについては、成功時にどこまでbumpし、失敗時にどのrangeをUnknownにするかを設計します。raw lexemeをquote込みで保存する現契約、absolute span、UTF-8境界を維持します。interpolation内部を一つのString tokenにするならparserが内部式を見られず、分割tokenにするならscannerがmode stackを持ちます。言語機能の見た目より大きなarchitecture判断です。

testは成功caseだけでなく、empty content、delimiterそのものを含むcontent、escape、newline、Unicode、unterminated、直後の正常token、EOFを組み合わせます。metadata categoryだけをassertしてspanを見ないと、scannerが閉じdelimiterを一byte多くまたは少なく消費するbugを見逃します。

### scenario D: identifier policyを変える

Unicode受理規則を変える場合、RawToken regexとruntime`prepare_identifier`の二層を確認します。regexが候補へ取り込まなければruntime policyまで届きません。regexを広げてもruntimeが拒否すればUnknownになります。どちらがdiagnostic ownerかを意識しない変更は、問題名を複数tokenへ分裂させたり、構造化UnicodeDetailを失ったりします。

confusable thresholdを変えるなら、false positiveとfalse negativeのtrade-offを記録します。Han/Kana例外、digits/underscore/Emoji除外、script countというheuristic全体の前提を見直します。W6101 codeとJSON extensionはmachine consumer contractなので、messageだけでなくstructured fieldsのregression testを用意します。

AsciiCompatへ新しい許容文字を入れるならprofile名との整合性を問います。ASCIIという語を保ったまま非ASCIIを許すのか、新profileを作るのかで設定compatibilityが変わります。`FromStr` alias、RunConfigからの経路、CLI error、test fixtureも更新対象になります。

### scenario E: tokenを借用型へしてallocationを減らす

現在のTokenはlexemeを`String`として所有します。これを`Token<'a> { lexeme: Option<&'a str> }`に変えれば、identifierとliteralのcopyを減らせる可能性があります。しかしLexOutput全体にsource lifetimeが伝播し、parser ASTやdiagnostic artifactがsourceより長く生存できなくなります。正規化済みidentifierが元のsliceと同一でない場合、borrowだけでは表現できません。

`Cow<'a, str>`ならborrowまたはownedを選べますが、serialization、derive、public API、consumer lifetimeが複雑になります。performance変更はallocation countだけで判断せず、結果の所有独立性、runtime normalization、CLI artifact生成、incremental frontendでのsource lifetimeを比較します。

測定なしに「copyが遅い」と断言しません。現在のloopは各tokenごとにRawToken lexerを再生成し、必要なlexemeをallocateするため、optimization候補はあります。しかし実programで支配的なcostがUnicode preparation、parser、typecheckのどこにあるかをbenchmarkで確認する必要があります。

### scenario F: spanを`u64`またはsource付きへ変える

4 GiB超のsourceや大規模なgenerated fileに正式対応するなら、Span fieldを`u64`/`usize`に広げる案があります。ただし、この変更はserialization schema、diagnostic JSON、AST/MIR field、memory footprint、全constructor callに波及します。lexerの`as u32` castを直すだけでは終わりません。

source IDをSpanに埋め込む案は、位置の自己完結性を高める一方、すべての小さなspanのサイズを12 byte以上に増やし、同一source内のrange合成時にもID整合性が必要になります。別の`SourceSpan { source_id, span }`を境界で使う案もあります。どの層がmulti-file identityを必要とするかを先に調査します。

line/columnをfieldに追加する案は、source edit後の陳腐化、Unicode column単位、CRLF normalizationといった課題を抱えます。byte rangeを正本としてline indexから遅延導出する現在の方針には理由があります。変更時はLSP positionの単位を含むconsumer契約を調べます。

### 変更時の共通checklist

1. RawTokenが候補をどのrangeで認識するか。
2. main matchがどのTokenKind/lexeme/metadataに変換するか。
3. offsetは全branchで一度だけ正しく進むか。
4. errorとUnknownのspanは一致するか。
5. EOFは常に末尾に一個だけか。
6. Unicode profile、locale、warningに意図しない差がないか。
7. parserが期待するkind、contextual keyword、precedenceを壊さないか。
8. focused positive/negative/boundary testとfrontend regressionを実行したか。
9. specificationとtoken artifactのpublic shapeを更新したか。
10. source formatやLSP mappingを誤ってlexerの責務に混ぜていないか。

### debugの入口

不正なtoken kindなら、最初にRawToken宣言とmain matchの両方を検索します。spanがずれるなら、skip前後のoffset、`lexer.span()`のlocal range、abs_rangeを表示します。literalが途中で切れるなら、callbackの`bump`量とdelimiter byte数を確認します。Unicode errorなら、raw slice、profile、locale、UnicodeDetailのphase/kind/offsetを確認します。warningが出ないなら、grapheme clusterごとのScriptCategoryと除外条件、ratioを調べます。

token artifactを使えるCLI経路は、parserに入る前の観測に便利です。ただしCLIが同じsourceを別目的で再lexする可能性、artifact formatting、configuration propagationを確認し、library APIの結果と同一だと無条件に仮定しません。最小のlibrary testは原因を絞り込み、CLI traceは実consumer経路を確かめます。両者は役割が違います。

## 15. 読解を自分の変更判断へ変える

本巻で追った流れは、次の八段階です。

1. borrowed sourceからremaining sliceを切り出します。
2. skippable prefixを除きます。
3. RawTokenで一候補を認識します。
4. local rangeをabsolute byte spanに変換します。
5. 公開Tokenに情報を加えます。
6. error/warningを別channelに集めます。
7. 必ずoffsetを進めます。
8. EOFで閉じます。

この一覧は索引であって解説の代わりではありません。各動詞が具体的な型、branch、不変条件を持つことを見てきました。

### 理解確認1――位置の単位

`let café = 1`で`café`のspanを求めてみます。`let`の3 byteと空白1 byteでstartは4になります。`c`、`a`、`f`は各1 byte、precomposed `é`はUTF-8で2 byteなので長さは5、endは9です。文字数の4を使ってendを8としてはいけません。combining formならbyte長もvalidation結果も変わります。

### 理解確認2――三channel

ASCII profileで日本語識別子を含むsourceをlexした結果を説明します。tokensには前後の正常token、拒否された名前のUnknown、EOFがあります。errorsにはUnexpectedStructureがあり、warningsとは別です。compile継続可否を最終決定するのはcallerですが、lexer loop自体はRecoverableとして後続へ進みます。

confusable script混在なら、準備に成功したIdentifier tokenがあり、errorsは増えず、warningsにW6101が入ります。この二つのcaseを同じ「Unicode診断」とだけ呼ばず、出力channelとtoken kindの差を説明できれば設計を理解しています。

### 理解確認3――localとabsolute

offset 100のremaining sliceでgeneratorがrange `2..7`を返す状況を考えます。通常はslice先頭にskip対象が残らないためstartは0になることが多いですが、一般式はabsolute `102..107`です。consumedはrange.endの7であり、次のoffsetは107になります。absolute endを再度加えて207にしてはいけません。

### source-reading演習A――新しいtokenのconstructor siteを数える

`TokenKind::Whitespace`、`Comment`、`Unknown`、`EndOfFile`をrepositoryで検索し、どのentrypointが実際にconstructorとしてpushするかを区別します。enum declaration、pattern match、test期待値、生成siteを分類します。型にvariantがあるだけでは通常のlexerが生成する証拠にならない、という原則を確認します。

### source-reading演習B――未終端raw stringを固定するtestを設計する

hash数0、1、2の開始delimiterに対し、閉じdelimiter欠落とhash数不足を入力にします。期待するUnknown span、error count、後続tokenの有無を先に決めます。現在sourceの実挙動をprobeし、望ましい言語契約と違うならtestだけを現状追認せず、改善issueとして分けます。成功caseとfailure caseで同じraw spelling preservationを比較します。

### source-reading演習C――confusable ratioを手計算する

grapheme clusterごとのscript countsを仮定し、primary 4、mixed 1ならratio 0.2でwarning境界に達することを計算します。primary 5、mixed 1なら約0.166でwarningなしになります。digits、underscore、Emojiを分母に入れないこと、Han/Kana二種はratio計算前に許可されることをsourceと照合します。

### source-reading演習D――allocation mapを作る

source `let x = r#"text"# + 42`について、borrowとallocationの地図を作ります。source全体の所有者、remaining slice、RawToken lexerをまず描きます。次にkeyword、identifier、raw string、integerの各lexemeを加えます。`Token::new`のoperatorとEOFにはlexeme allocationがありません。Unicode prepareが同じ見た目のStringを返してもowned conversionがあることを確認します。

### 次巻への橋

lexerが返すtoken列は、まだprogramの木ではありません。`KeywordLet Identifier Assign IntLiteral`という並びは分かっても、どこまでが一宣言で、式がどうnestし、欠けたdelimiterからどう回復するかはparserが決めます。V04ではtoken cursor、AST constructor、文法関数、diagnostic統合、recovery metadataを読みます。

そのとき本巻の四つの契約が前提になります。token列末尾にはEOFがあります。各tokenは元のsourceのabsolute byte spanを持ちます。Unknownがあっても後続tokenが存在し得ます。lexer errors/warningsはtoken列と別channelで返ります。parser codeで不可解なbranchに出会ったら、この入力契約に戻るとよいです。

## 章末要約

Reml lexerは`logos`への薄い委譲ではありません。`SourceBuffer`と`Lexer<'input>`でsourceを借用し、`Span`でUTF-8 byte半開区間を固定し、`Token`で分類・綴り・literal metadataを分けます。RawTokenは固定token、regex、priority、custom scannerで候補を認識します。main loopは手動skip、local-to-absolute変換、forward progress、enrichment、diagnostic収集、EOF付与を担います。

Unicode識別子はregex一致だけで受理されません。profile、runtime preparation、locale、大小文字分類を通り、失敗はUnicodeDetail付きerrorとUnknownになります。confusable script混在は成功tokenを残したままSecurity warningとなります。この区別では、多言語性、安全性、回復性を一つのbooleanに潰しません。

testは代表caseでこの契約を固定しますが、全delimiter failureや全operatorを網羅してはいません。変更時は認識規則だけでなく、公開kind、metadata、span、offset更新、diagnostic、parser consumer、仕様、positive/negative/boundary testを一緒に見ます。ここまで追えて初めて、token追加やUnicode policy変更を「コンパイルが通る」以上の根拠で判断できます。
