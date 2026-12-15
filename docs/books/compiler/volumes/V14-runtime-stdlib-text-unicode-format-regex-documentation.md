# Remlコンパイラ・ソースコード完全解説 V14

## runtime stdlib text・Unicode・format/regex・documentation

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

## 0. 「一文字」を数える前に

テキスト処理の難しさは、UTF-8をdecodeできれば終わるという点にはないです。「文字」という日常語が、実装では少なくともbyte、Unicode scalar value、extended grapheme cluster、表示cell幅という異なる単位へ分かれることにあります。`é`は一つのprecomposed scalarにも、`e`とcombining acute accentという二scalarにも書けます。家族の絵文字は複数scalarをZWJで結んだ一graphemeになり得ます。terminal上の表示幅はさらにUnicode scalar数と一致しません。

Reml runtimeの`std.text`は、この違いを一つの巨大文字列型へ隠しません。`Bytes`、`Str<'a>`、text `String`、`Scalar`でrepresentationと所有権を分け、`GraphemeSeq`で人が一文字と感じる単位を作り、検索APIでは`ByteIndex`と`GraphemeIndex`を名前で分けます。正規化、locale、case、identifier security、width変換は、それぞれ異なる意味変換として独立します。

本巻はAPI一覧ではありません。bytesがどこでUTF-8として検証され、borrowがどこでownedになり、copy/transferがどのeffectへ記録されるかを追います。次にNFCとcasefoldを区別し、grapheme cacheの共有stateとaudit metadataを読みます。その上でsearch、span、regexが同じbyte offsetを安全に扱えているか、pretty rendererが幅をどう判断するか、documentation toolが実際には何を「doctest」と呼ぶかを検証します。

```mermaid
flowchart TD
  B["byte sequence"] -->|UTF-8 validation| S["Unicode scalar sequence"]
  S -->|segmentation| G["grapheme clusters"]
  G -->|width tables / corrections| W["display width"]
  S -->|normalization| N["canonical / compatibility form"]
  S -->|case + locale| C["case-mapped text"]
```

### 0.1 walkthrough 1: `é`を四つの単位で数える

<!-- walkthrough -->
NFD表現`e\u{301}`はUTF-8で3 bytes、2 scalar、1 graphemeです。表示幅は通常1だが、rendererと環境の幅規則に依存します。`len_bytes`、`chars().count()`、`iter_graphemes().count()`、`UnicodeWidthStr`相当を混ぜないです。

### 0.2 正本と証拠の範囲

説明対象は固定コミットのRust runtimeです。Unicode segmentation/normalization/widthは外部crateと同梱dataを利用するため、アルゴリズム全体をReml独自実装と書きません。Rust unit testの成功は、frontend canonical API、backend symbol、native allocatorを通るcompiled E2Eを自動では証明しません。

## 1. 公開facadeからownerへ降りる

`text/mod.rs`はbase、diagnostic、effect、extension、grapheme、span、Unicode errorを再exportします。`base_lane.rs`はString/Str/Bytes/Scalar、builder、case、compare、identifier、locale、normalize、search、widthに加え、IO text stream型も入口へ見せます。`extension_lane.rs`はpretty、regex、templateをまとめます。lane fileは処理を複製せず、公開surfaceを編成します。

```mermaid
flowchart LR
  M["text/mod.rs"] --> B["base_lane"]
  M --> D["diagnostics_lane"]
  M --> E["effects_lane"]
  M --> X["extension_lane"]
  M --> G["grapheme_lane"]
  B --> O["owner modules"]
  X --> O
  G --> O
```

facadeを「中身のないfile」としてcoverageから落とすと、利用者がどの名へ到達できるかを説明できません。一方、re-exportをowner実装と二重に数えるべきでもないです。本巻ではbase/mod facadeを値モデルanchor、各laneを対応するowner anchorへ割り当てます。

### 1.1 walkthrough 2: `text::String`の定義へ到達する

<!-- walkthrough -->
利用者のimportは`reml_runtime::text::String`です。`mod.rs`→`base_lane.rs`→`text_string.rs`の順にre-exportをたどり、標準`std::string::String`ではなくwrapperの`String { inner }`へ着きます。

### 1.2 名前衝突を読む

text wrapperの`String`とRust標準`String`が同じ名なので、sourceでは`String as TextString`や`std::string::String`を使い分けます。このaliasは別representationを作りません。どのconstructorがeffectを記録するかはalias名でなく実際のmethod ownerを読みます。

<a id="text-value-bytes-builder"></a>

## 2. text value model: Bytes、Str、String、Scalar

### 2.1 `Bytes`は「UTF-8文字列」ではない

`Bytes`は`Vec<u8>`を所有します。型の説明にUTF-8境界との統合が書かれていても、default `from_vec`は`Lenient`であり、invalid UTF-8を保持できます。したがって`Bytes`の不変条件は「任意byte列を所有する」であり、「常にvalid UTF-8」ではありません。UTF-8保証は`decode_utf8`、`into_utf8`、Strict constructorの成功後に成立します。

```rust
pub struct Bytes {
    data: Vec<u8>,
}

pub enum Utf8ValidationMode {
    Strict,
    Lenient,
}
```

この分離はIOや圧縮境界に必要です。decode前のpayloadを保持する型へvalidityを早く要求すると、invalid inputの位置やraw dataを扱いにくいです。反対にtext operationへBytesを直接渡すなら、どの入口がvalidation ownerかを明示しなければなりません。

### 2.2 walkthrough 3: invalid byte `0xFF`

<!-- walkthrough -->
`from_vec_with_mode(vec![0xff], Strict)`は`InvalidUtf8`、offset 0、phase `bytes.from_vec.strict`を返します。Lenientは`Bytes`を返します。そのBytesを`decode_utf8`または`into_utf8`へ渡すと後段で同じinvalidityを検出します。

### 2.3 copyとtransfer

`from_slice`はsliceを`to_vec`で複製し、`record_mem_copy(len)`を呼びます。`from_vec`はVec所有権を移し、`record_transfer()`を呼びます。どちらも最終bytesが同じでも、allocation/copy contractとeffectが違います。`into_vec`は所有Vecを返すが、そのmethod自体は追加effectを記録しません。

```mermaid
flowchart LR
  S["&[u8]"] -->|copy + mem bytes| B1["Bytes"]
  V["Vec<u8>"] -->|move + transfer| B2["Bytes"]
  B1 -->|borrow| D["decode_utf8 -> Str<'_>"]
  B2 -->|consume| O["into_utf8 -> Str<'static>"]
```

### 2.4 walkthrough 4: `slice(1..4)`

<!-- walkthrough -->
範囲外とstart>endを先に拒否し、valid範囲なら`&data[start..end]`を取り、再びcopyします。BytesなのでUTF-8 char boundaryは要求しません。multi-byte scalarの途中だけを切ることもでき、decode時に初めて失敗します。

### 2.5 `Str<'a>`はCowによる二つの寿命

`Str<'a>`は`Cow<'a,str>`を包みます。Borrowedなら入力`&str`の寿命へ束縛され、Ownedなら内部に標準Stringを持てます。`Str<'static>`はstatic literalだけを意味せず、owned Cowなら外部borrowなしで`'static`として保管できます。

```rust
pub struct Str<'a> {
    inner: Cow<'a, str>,
}
```

`as_str`はselfへのborrowを返し、`into_owned`はCowのowned化結果をtext Stringへ移します。Borrowed caseではここでcopyが起き得るが、`into_owned`自身はtext effectを記録しません。つまりすべての実allocationが完全にeffectへ現れるわけではありません。effectは現行APIが選んだ観測でありallocator profilerではありません。

### 2.6 walkthrough 5: borrowedからownedへ

<!-- walkthrough -->
stack上の標準Stringから`Str::from(source.as_str())`を作るとborrowedです。`into_owned`後のtext Stringはsource drop後も生きります。そのためCowがcopyします。公開値のlifetime安全性はRustが保証するが、copy metricの完全性は別問題です。

### 2.7 `Str::to_bytes`の二重計上防止

`to_bytes`は自分で`record_mem_copy(len)`を呼び、`Bytes::from_slice_untracked`を使います。通常の`Bytes::from_slice`を呼ぶと同じcopyを二度記録するため、内部untracked constructorが必要になります。testは3 bytesで`mem_bytes == 3`をassertします。

### 2.8 walkthrough 6: untrackedは無検証ではない

<!-- walkthrough -->
`from_slice_untracked`のuntrackedはeffect計測を省略する意味であり、ownershipやbounds safetyを迂回するunsafe APIではありません。sliceからVecへのcopyは通常通り行います。

### 2.9 text `String`の所有契約

text `String`は標準Stringを一fieldに持ち、常にvalid UTF-8です。`from_std`は所有移動でeffectなし、`from_slice`はcopyを記録します。`to_bytes`はcopy、`into_bytes`はtransferを記録してVecを移します。`push_str`のreallocationはeffectへ明示記録されません。

```rust
pub struct String {
    inner: std::string::String,
}
```

「wrapperはゼロコスト」と一括りにしません。representationは薄くてもconstructorごとの観測、Result signature、conversion pathが意味を足しています。`into_bytes`は現在失敗しないのに`UnicodeResult<Bytes>`を返します。将来拡張またはsurface統一の余地であり、呼び出し側は現在の実装を根拠にunwrapしてよいかを公開契約と合わせて判断します。

### 2.10 walkthrough 7: `String::to_bytes`と`into_bytes`

<!-- walkthrough -->
前者は`&self`を保ちBytesをcopyしmem effectを出します。後者はselfをconsumeし内部Vecを移してtransferを出します。同じ`b"text"`でも元Stringの利用可否とeffectが違います。

### 2.11 `Scalar`が拒否する値

Rust `char`はUnicode scalar value、すなわち0..=0x10FFFFからsurrogate rangeを除いた値を表します。`Scalar(char)`はその保証を利用します。`from_u32(0xD800)`は`char::from_u32`がNoneとなり`UnsupportedScalar`、phase `scalar.from_u32`を返します。

Unicode code pointという語はsurrogateも含む数値空間を指し得るが、scalar valueはsurrogateを除きます。UTF-16 code unitとも違います。Reml Scalarを16-bit characterとして扱ってはなりません。

### 2.12 walkthrough 8: 絵文字scalarとgrapheme

<!-- walkthrough -->
U+1F642は一Scalarとして生成できます。しかし家族絵文字は一Scalarではなく複数ScalarとZWJから成ります。Scalar APIだけで「ユーザーが見る一文字」を表せないためGrapheme層が必要になります。

### 2.13 byte比較とcodepoint比較

`eq_bytes`は`as_bytes()`、`eq_codepoint`は`chars()`の列を比較します。入力がどちらもvalid UTF-8 `str`なら、scalar列が等しいとUTF-8 encodingも一意に等しいため、現行二関数のbool結果は実質同じです。後者は正規化同値を提供しません。NFD `Cafe\u{301}`とNFC `Café`はいずれもfalseになります。

### 2.14 walkthrough 9: 比較APIの誤読

<!-- walkthrough -->
「codepoint比較なら見た目が同じ文字を等しいとする」と推測しません。canonical equivalenceが必要なら両辺を同じnormalization formへ変換してから比較します。case-insensitiveならcasefoldも別途必要です。

## 3. TextBuilder: 可変構築とfinish時の所有移動

`TextBuilder`は`Vec<u8>` bufferと局所`EffectSet`を持ちます。push対象がBytes、Str、grapheme stringでも最終的にはbyte列をextendします。各pushは追加byte数をmem_bytesへ加え、nonzeroならmut effectを立てます。`with_capacity`と`reserve`も要求量をmemとして記録するが、実際にallocatorが増やしたbyteと一致するとは限りません。

```rust
pub struct TextBuilder {
    buffer: Vec<u8>,
    effects: EffectSet,
}
```

### 3.1 walkthrough 10: 三回push

<!-- walkthrough -->
`b"ab"`、`"cd"`、`"ef"`をpushすると局所mem_bytesは6となります。Bytesの作成がthread-localへ記録したeffectとbuilder局所effectは別です。どのcollectorが両方をunionするかを確認せず、6がprocess全体copy量だと解釈しません。

### 3.2 reserveは「実allocation量」ではない

`reserve(additional)`はadditionalが正なら必ずその値を記録してからVec::reserveします。既にcapacityが十分でも記録します。これは要求されたmemory effectの近似であり、capacity deltaの計測ではありません。`with_capacity`もallocatorのroundingを観測しません。

### 3.3 finishのallocation reuse

`finish_with_effects`はbuffer pointerをdebug buildで保存し、effectsへtransferを付け、`Bytes::from_vec(buffer)?.into_string()?`と変換します。最終Stringのpointerが元bufferと同じことをdebug_assertします。Vec<u8>から標準Stringへの成功変換はallocationを再利用できます。

```rust
let string = Bytes::from_vec(self.buffer)?.into_string()?;
debug_assert_eq!(string.as_str().as_ptr(), ptr);
```

ただしBytes::from_vecはlenientなので、builderへ`push_bytes`でinvalid byteを追加できます。validationは`into_string`で行われます。finishがfallibleである理由はここにあります。

### 3.4 walkthrough 11: invalid builder

<!-- walkthrough -->
Lenient Bytesに0xFFを入れ、builderへpushしfinishします。buffer構築は成功し、finishのUTF-8 validationでInvalidUtf8になります。builderはselfをconsumeしているため失敗後のbuffer回収APIはないです。

### 3.5 walkthrough 12: debug assertionの保証範囲

<!-- walkthrough -->
pointer equalityはdebug buildでのみ検査され、公開semantic contractではありません。allocatorや標準変換変更でcopyへ変わっても値は正しい可能性があります。性能contractとして固定するならrelease benchmarkまたは明示testが必要です。

<a id="text-effect-error-diagnostic"></a>

## 4. effectとauditを主値から分離する

text operationはthread-local `TEXT_EFFECTS: Cell<EffectSet>`と`TEXT_AUDIT_METADATA: RefCell<VecDeque<JsonMap<...>>>`へ観測を記録します。mem、transfer、unicode、auditはbit/byte countとして蓄積され、takeで読み出すと初期化されます。audit metadataはqueueから全payloadをpopし、一つのmapへextendします。

```mermaid
flowchart LR
  O1["text operation"] --> E["thread-local EffectSet"]
  O2["log_grapheme_stats"] --> E
  O2 --> Q["thread-local metadata queue"]
  E -->|take + reset| C["collector / test"]
  Q -->|drain + merge| C
```

### 4.1 thread-localの意味

thread-localなので別threadの操作は同じslotへ入りません。同じthread上の独立requestは、take/reset境界を正しく置かないとeffectが混ざります。async taskがthreadを移動するruntimeではlogical task localとは一致しない可能性があります。本巻は現行threadモデルを説明し、task isolationを主張しません。

### 4.2 walkthrough 13: takeはsnapshotでなくconsume

<!-- walkthrough -->
copyを一回記録し`take_text_effects_snapshot`を呼ぶと値を得るがslotはPUREへ戻ります。直後の二回目は空になります。debug UIが観測しただけで下流collectorの証拠を奪う可能性があります。

### 4.3 audit payload mergeの衝突

複数payloadを`JsonMap::extend`するので同じkeyは後の値が前を上書きします。複数grapheme statsを一batchにlogしても、履歴arrayとして保持されず最後の同名field相当になります。queueは順序を持つがmerge結果はeventsの列ではありません。

### 4.4 walkthrough 14: 二つのstats

<!-- walkthrough -->
`log_grapheme_stats("A")`と`log_grapheme_stats("🙂")`を同じthreadで呼び、一度takeします。`text.grapheme_stats`が二件のarrayになるとは限りません。current `extend`なら後payloadが同名keyを置換します。

## 5. UnicodeError: kind、offset、phase、source

`UnicodeError`はkindとmessageに加え、optional byte offset、static phase、optional boxed IoErrorを持ちます。offsetの単位はbyteでありgrapheme indexではありません。phaseはconstructor既定の`unicode`から`lex`や`bytes.from_vec.strict`へ上書きされます。IO streamingでdecode failureをwrapできるようsourceを保持します。

```rust
pub struct UnicodeError {
    kind: UnicodeErrorKind,
    message: String,
    offset: Option<usize>,
    phase: &'static str,
    source: Option<Box<IoError>>,
}
```

### 5.1 kind taxonomy

InvalidUtf8、UnsupportedScalar、UnsupportedLocale、InvalidIdentifier、InvalidRange、DecodeFailure、EncodeFailureがあります。recoverabilityはkindだけでは決まりません。InvalidUtf8でもlenient replace policyを持つIO consumerなら回復でき、identifier security境界では拒否すべきです。

### 5.2 walkthrough 15: offset 3の意味

<!-- walkthrough -->
`foo\u{202E}bar`でforbidden bidi controlはUTF-8上のbyte offset 3にあります。ASCII prefixなのでscalar/grapheme indexも偶然3だが、prefixが日本語なら一致しません。diagnostic metadataには単位を明記します。

## 6. ParseErrorとGuardDiagnosticへの投影

diagnostics moduleはInvalidUtf8をU1001、UnsupportedScalarをU1002、UnsupportedLocaleをU1003、その他をU1099へ写します。ParseErrorにはphase/kind/span/offset extensionを入れ、GuardDiagnosticへ変換後、phaseがlex/normalizeならdomain parser、それ以外はtextにします。

```mermaid
flowchart LR
  U["UnicodeError"] --> P["ParseError + Span"]
  P --> G["GuardDiagnostic / Diagnostic"]
  U -->|kind| C["U1001/U1002/U1003/U1099"]
  U -->|phase| D["parser or text domain"]
```

feature `metrics`ではUnicodeDiagnostic aliasが別diagnostic型を指します。呼び出し側が具体型の内部へ依存するとfeature差が表面化するため、公開helper経由で扱います。

### 6.1 walkthrough 16: normalize failureのdomain

<!-- walkthrough -->
InvalidUtf8相当をphase `normalize`でdiagnostic化するとcode U1001、domain parserになります。Unicode operationだから常にdomain textではありません。phaseによる分類は運用routingへ影響します。

### 6.2 diagnostic metadataとaudit metadata

diagnosticは失敗を修正する利用者向け、audit metadataは操作観測向けです。`insert_utf8_range_metadata`はstart/end/lengthをsaturating subtractionで作り、invalid orderでもunderflowしないが、range妥当性を証明はしません。

<a id="text-normalization-locale-identifier-case"></a>

## 7. Unicode normalizationを意味変換として読む

NormalizationFormは正準constructor `Nfc/Nfd/Nfkc/Nfkd`を区別します。大文字の`NFC/NFD/NFKC/NFKD`は次期majorまでの互換aliasです。Nfc/Nfdはcanonical equivalence内の合成/分解、Nfkc/Nfkdは互換文字を縮約し得ます。Nfkcは見た目や用途が違う文字を同じ表現へ近づけるため、表示原文を保存する操作と識別子比較準備を同一視しません。

`normalize`は入力text Stringをconsumeします。既に指定formなら元の標準Stringをそのままwrapperへ戻しcopy effectなしということです。変換が必要なら`unicode_normalization` iteratorをcollectし、出力byte長をmem copyとして記録します。

### 7.1 walkthrough 17: NFDからNFC

<!-- walkthrough -->
`e\u{301}`をNFCにすると`é`になります。inputは3 bytes、outputは2 bytesということです。effectはoutput len 2を記録し、読んだbyte数や一時allocation総量ではありません。

### 7.2 walkthrough 18: already normalized fast path

<!-- walkthrough -->
ASCII `reml`をNFCへ渡すと`is_nfc`がtrueで、owned bufferを返します。値は新しいwrapperへ移るが内容copyは行いません。identityを公開しないため、pointer reuseは実装詳細です。

### 7.3 normalizationが解決しないもの

NFCはcase difference、confusable、bidi control、script mixingを解決しません。identifier moduleがNFC検査とbidi拒否を別に持ち、grapheme statsがscript mixを観測する理由です。

## 8. LocaleIdはBCP 47の最小subset

LocaleId::parseはtrimし、hyphenで分割し、先頭languageを小文字、2-letter regionを大文字、4-letter scriptをtitle case風にします。言語subtagは2〜8 ASCII alphabeticを要求します。これは完全なBCP 47 parserではなく、current tableへ接続する最小canonicalizationです。

known tableは`und`、`ja-JP`、`tr-TR`、planned `az-Latn`、planned `zh-TW`を持ちます。scopeはCase/Width、statusはSupported/Partial/Planned、fallbackも記録します。parse成功とoperation support成功は別段階です。

```mermaid
flowchart LR
  R["raw locale id"] --> C["canonicalize"]
  C --> L["LocaleId"]
  L --> T["lookup table"]
  T --> S["scope support"]
  S -->|supported| O["case / width operation"]
  S -->|planned/partial| E["UnsupportedLocale + fallback"]
```

### 8.1 walkthrough 19: `JA-jp`

<!-- walkthrough -->
空白をtrimし`ja-JP`へcanonicalizeします。CaseとWidth両scopeがsupportedなので両操作へ進めます。

### 8.2 walkthrough 20: planned locale

<!-- walkthrough -->
`az-Latn`は構文としてparseできるがCase support確認でUnsupportedLocaleとなり、fallback `tr-TR`をmessageへ示します。LocaleIdの存在は実装済みlocaleの証明ではありません。

## 9. case mappingとcasefold

to_upper/to_lowerは先にlocale Case supportを検査し、標準Unicode mappingまたはTurkish Iの特例を適用します。RemlのUCD変換表を参照し、一つのスカラ値から複数のスカラ値が得られる場合はまとめて出力します。変換結果が元owned stringと同じならcopy effectなし、違えば出力lenを記録します。

`to_casefold` は Unicode 17.0.0 の `CaseFolding.txt` の `C` と `F` を適用します。入力の正規化を伴わないため、全角の `Ａ` は全角の `ａ` になります。採用版と提供元は `reml version --unicode` で確認できます。

### 9.1 walkthrough 21: `ß`

<!-- walkthrough -->
default uppercaseで`ß`は`SS`へ展開し得ます。casefoldでも`ss`へ縮約します。byte長とscalar数が変わるため、元spanを単純に変換後へ移せません。

### 9.2 walkthrough 22: Turkish I

<!-- walkthrough -->
tr-TRでは`i→İ`、`ı→I`、lowerでは`I→ı`、`İ→i`を特別扱いします。default localeのmapping結果をトルコ語identifier比較へ流用できません。

### 9.3 casefoldの比較順序

互換文字と大小文字の差を両方揃える検索キーには、NFKCと完全な Case Folding を明示的に適用します。原文は表示用に保持します。変換結果だけを保存すると互換文字差やcaseを復元できません。identifier securityでもcasefoldとNFC requirementの順序を仕様化する必要があります。

## 10. identifier preparationはnormalizeではなくvalidate

`prepare_identifier`は入力を自動NFC化しません。`is_nfc`で非NFCを拒否します。次にchar_indicesでLRM/RLM、embedding/override、isolate control rangeを探し、見つければInvalidIdentifierをbyte offset付きで返します。成功時だけ`TextString::from_slice`でcopyします。

```rust
if !is_nfc(value) {
    return Err(UnicodeError::new(
        UnicodeErrorKind::InvalidIdentifier,
        "identifier must be NFC normalized",
    ).with_phase("lex"));
}
```

自動修正ではなく拒否することで、source spellingの差をcompilerが黙って同一化しません。NFCにすれば全て安全という意味でもないです。confusable skeleton、mixed-script policy、default-ignorable全般はこのfunctionの範囲外です。

### 10.1 walkthrough 23: 非NFC identifier

<!-- walkthrough -->
`cafe\u{301}`は見た目がCaféでもInvalidIdentifierとなります。callerがnormalizeして再試行するか、diagnosticでNFC formを提案するかは上位責務です。

### 10.2 walkthrough 24: locale checkの順序

<!-- walkthrough -->
planned `az-Latn`とASCII `foo`を渡すと、文字列validationより先にUnsupportedLocaleを返します。複数失敗候補がある入力では先行gateがdiagnosticを決めます。

<a id="text-grapheme-cache-statistics"></a>

## 11. grapheme cluster: 人が見る文字に近い単位

extended grapheme clusterはscalar列をcursor移動・削除等に適したまとまりへ分割する規則です。必ず自然言語上の一文字と一致するわけではないが、byte/scalarよりUI操作へ近いです。実装は`unicode-segmentation`へ分割を委譲し、各clusterへbyte length、display width、emoji flag、script category、directionを付けます。

`Grapheme<'a>`のclusterはCowであるが、current builderはsource sliceをBorrowedとして入れます。`GraphemeSeq<'a>`はcluster vectorと先頭byte offsetのArc、total bytes、cache metricsを持ちます。

### 11.1 walkthrough 25: ZWJ sequence

<!-- walkthrough -->
`👩‍💻`はwoman、ZWJ、laptopの複数scalarからなるがsegmentationでは一clusterになります。byte_lenは大きく、grapheme countは1ということです。span highlightの列も1進みます。

### 11.2 display widthのminimum 1

`make_grapheme`は`UnicodeWidthStr::width(cluster).max(1)`とします。zero-width clusterでも少なくとも1としてstatsへ入ります。これはterminal表示の絶対真理ではなく、current UI向けpolicyです。

## 12. GraphemeSeqのindex変換

`byte_offsets`は各cluster先頭だけを持ちます。`grapheme_index_for_byte`はbinary_search exact matchなので、cluster内部byte offsetにはNoneを返します。一方`grapheme_at_byte_offset`はinsertion positionの直前clusterを返し、内部offsetでも包含clusterを返します。この二methodは似ているが契約が違います。

### 12.1 walkthrough 26: emoji内部offset

<!-- walkthrough -->
emoji cluster開始が1、終了が複数byte後なら`grapheme_index_for_byte(2)`はNone、`grapheme_at_byte_offset(2)`はemojiを返し得ます。exact boundary判定とcontainment lookupを混同しません。

### 12.2 walkthrough 27: end offset

<!-- walkthrough -->
`byte_offset >= total_bytes`なら`grapheme_at_byte_offset`はNoneです。end-exclusive spanのendをlookupして最後clusterを得ようとしてはいけません。

## 13. global offset cache

cacheは`OnceLock<Mutex<IndexCacheStore>>`でprocess globalに初期化されます。keyはDefaultHasherによるbytes hashで、entryにもlen/hash、Arc offsets、generation/versionを持ちます。Unicode versionとlocal CACHE_VERSIONが合えばhit、違えばVersionMismatch、なければMissです。

```mermaid
stateDiagram-v2
  [*] --> Lookup
  Lookup --> Hit: hash/len/version match
  Lookup --> VersionMismatch: entry exists but version differs
  Lookup --> Miss: no matching entry
  Miss --> Stored: segment + offsets + generation
  VersionMismatch --> Stored: rebuild
```

entryは元bytesを保持せず、hash collision時に内容完全比較できません。lenと同じhashの異なるbytesが理論上衝突すれば誤offset再利用の可能性があります。DefaultHasher衝突は稀でも、correctness cacheなら原文またはsecondary proofを持つ代替があります。

### 13.1 walkthrough 28: missからhit

<!-- walkthrough -->
cache clear後に同じStrを二回segmentします。一回目はmiss/store、二回目はhitしArc offsetsをcloneしてcluster slicesを再構築します。cacheはGrapheme object自体ではなくoffsetだけを共有します。

### 13.2 poison時の挙動

lock取得が失敗するとfetchはMiss相当、storeは保存せず処理を続けます。cache障害で主操作を失敗させないfail-open designです。ただしobserved cache metricsは変わります。

## 14. script・direction・emoji statistics

ScriptCategoryはLatin/Han/Kana/Arabic/Emoji/Otherの6 bucketで、完全なUnicode Script property分類ではありません。cluster内scalarを簡易rangeで分類し、emoji検出ならEmojiを優先します。directionもArabicだけRTL、Emoji neutral、他LTRという粗いmodelであり、Unicode Bidirectional Algorithmのparagraph resolveではありません。

GraphemeStatsはcount、bytes、display width、average、emoji ratio、primary/mix、rtl ratio、cache情報、Unicode versionを持ちます。空入力ではratioを0にします。`log_grapheme_stats`は値を返すだけでなくaudit effectとmetadata queueへpayloadを加えます。

### 14.1 walkthrough 29: mixed script

<!-- walkthrough -->
`かなA🙂ا`は5 graphemeでKanaが2、他3 categoryに分かれます。primary Kana、mix ratio >0、rtl ratio >0となります。この統計だけでidentifierを拒否はしません。

### 14.2 walkthrough 30: metadataのversion

<!-- walkthrough -->
metadataは`unicode_version`と`version`へ同じ文字列を入れ、cache version/generationも別に持ちます。Unicode data versionとcache schema versionを混同しません。

<a id="text-search-span-width"></a>

## 15. search APIの二つのindex

TextPatternはLiteral(Str)またはGraphemeSeq(Vec<Str>)です。`find`はどちらでも最終的にByteIndexを返し、`find_grapheme`はGraphemeIndexを返します。type aliasはどちらもusizeなのでcompile時の強い分離ではなく、名前上の規約に留まります。

literal findは標準str::findでbyte offsetを得ます。grapheme sequenceはcluster列をnaive sliding windowで比較し、見つかったgrapheme indexをbyte_offset_atで変換します。

### 15.1 walkthrough 31: `a🙂b`

<!-- walkthrough -->
literal `b`のByteIndexはemojiの4 bytesを含むため5、GraphemeIndexは2です。同じusize 2をbyte indexとしてsliceするとemoji内部に入る可能性があります。

### 15.2 empty pattern policy

findはempty literalをSome(0)、empty GraphemeSeqもSome(0)とします。一方replaceはempty patternをInvalidRangeとして拒否します。検索と置換で無限挿入問題が違うためです。

### 15.3 replaceの正規化契約

literal replaceは標準String::replace、grapheme sequence replaceはclusterを再連結します。どちらも自動normalizationしません。replacementと隣接combining markの組合せでgrapheme境界が変わる可能性があるが、出力はvalid UTF-8です。

### 15.4 walkthrough 32: overlapping pattern

<!-- walkthrough -->
grapheme patternが一致するとindexをpattern lenだけ進めるためnon-overlapping left-to-right replaceとなります。`aaa`で`aa`を置換すれば先頭一致後に一cluster残ります。overlap全探索ではありません。

## 16. span_highlightはbyte入力をgrapheme列へ投影する

start/endをsource.lenへclampし、該当行のbyte rangeを求め、`str::get`でline/prefix/highlight sliceを取得します。非UTF-8 char boundaryならgetがNoneとなり、function全体がNoneを返します。panicではありません。

ASCIIはbyte lenをcolumn countに使い、non-ASCIIはgrapheme iteratorで数えます。columnは1-based、end-exclusive相当です。zero-length highlightでもmarkerを一つ出します。

```mermaid
flowchart LR
  R["byte start/end"] --> C["clamp to source len"]
  C --> L["find line byte range"]
  L --> G["safe str::get slices"]
  G --> N["count graphemes"]
  N --> H["1-based columns + indicator"]
```

### 16.1 walkthrough 33: non-boundary offset

<!-- walkthrough -->
三byte文字の2byte目をstartにするとsource.get(prefix range)またはhighlight rangeがNoneとなります。呼び出し側は「範囲外」と「UTF-8非境界」を同じNoneから区別できません。

### 16.2 walkthrough 34: line crossing

<!-- walkthrough -->
endが次行まで伸びてもhighlight_endは最初のline_endへclampされます。multi-line diagnostic全体ではなく、一行分の表示helperです。

## 17. width mapping: glyph変換と表示幅補正

WidthModeはNarrow、Wide、EmojiCompatということです。`width_map_with_stats`はgraphemeごとにoriginal widthを測り、ASCII全半角、句読点、kana/濁点をmappingし、EastAsianWidth dataとcurated correction CSVでcorrected widthを決めます。

mappingとmeasurementを分けて読みます。WideはASCIIをfullwidth code pointへ変え、halfwidth kanaをfullwidthへ合成します。EmojiCompatはWide mappingに加え、特定sequenceのwidth correctionを使います。出力textとstatsは同じ操作から返るが、corrected_widthは出力byte長ではありません。

### 17.1 walkthrough 35: ASCII wide roundtrip

<!-- walkthrough -->
`Hello World`をWideでfullwidthへ、NarrowでASCIIへ戻します。値roundtripが成立しても、すべてのUnicode互換文字で可逆とは限りません。

### 17.2 walkthrough 36: kana dakuten

<!-- walkthrough -->
halfwidth `ｶﾞ`はsegmentationとmappingでfullwidth `ガ`へ合成されます。Narrowでは`ガ`を`ｶ`とhalfwidth dakutenへ展開します。scalar数とbyte長が変わります。

### 17.3 unchanged pathにもcopyがある

changedがfalseなら`TextString::from_slice(str_ref.as_str())`を返すためcopy effectが記録されます。changedならbuffer構築後に明示`record_mem_copy(buffer.len())`し`from_std`で返します。どちらもowned outputが必要なのでzero-copy returnではありません。

### 17.4 dataset panic boundary

includeされたEastAsianWidth/CSVはLazy初期化時に`expect`でparseします。不正なrepository dataはruntime errorではなくpanicになり得ます。ユーザー入力ではないbuild assetとみなす設計だが、dataset更新にはtestが必要です。

<a id="text-regex-template-extension"></a>

## 18. regex extension laneの現在地

RegexOptionsはliteralと`max_ast_nodes`、RunModeはstart/end byte offsetとfind_allを持ちます。compileは`regex-syntax`で構築したHIRを反復走査し、node数を`max_ast_nodes`と比較します。非ASCII一文字も一nodeであり、pattern byte長とは別単位です。literalなら`regex::escape`後にRegexBuilderへ渡します。

### 18.1 walkthrough 37: literal option

<!-- walkthrough -->
pattern `a.b`をliteral=falseならdot wildcard、trueなら文字通りdotとしてcompileします。上限は実際にcompileするHIRのnode数で判定します。

### 18.2 runのcaptureとremainder

start/endの範囲内、順序、UTF-8 char boundaryを先に検証し、`text.get(start..end)`が成功した範囲だけをhaystackにします。不正範囲は`regex.range.invalid`へ構造化されます。正常範囲では最初のcapturesだけを処理し、spanを元text byte offsetへ戻します。remainderは全体matchのendからrequested endまでということです。no matchならrequested range全体がremainderになります。

`find_all` fieldはcurrent `run`で参照されません。API surfaceに存在しても実装済みと主張しません。

### 18.3 walkthrough 38: capture offset rebasing

<!-- walkthrough -->
start_at=6のslice内でmatch start 0なら公開span startは6ということです。capture groupごとにoptional span/valueを同じ順序で積みます。group 0も含みます。

### 18.4 非UTF-8境界の構造化失敗

multi-byte scalar内部のstart/end、範囲外、start>endは、いずれもslice前に拒否されます。診断は値そのものをpayloadへ漏らさず、範囲と失敗種別を構造化します。任意byte offsetでpanicしないことを境界testで固定したということです。

```mermaid
flowchart TD
  O["start/end Option<usize>"] --> C["clamp to len"]
  C --> Q{"start <= end"}
  Q -->|no| X["empty haystack"]
  Q -->|yes| S["direct string slice"]
  S -->|non-char boundary| P["InvalidRange diagnostic"]
  S -->|valid boundary| R["regex captures"]
```

### 18.5 walkthrough 39: safe alternative

<!-- walkthrough -->
`text.get(start..end)`を使いinvalid range diagnosticを返す、またはoffsetを前後char boundaryへ丸める案があります。丸めは利用者指定を変えるためsilentに選ばずcontractを決めます。

### 18.6 error taxonomyと実装範囲

RegexErrorKindにはUnsupportedUnicodeClass、UnsupportedFlag、Timeout、CapabilityRequiredもあるが、current compileはTooManyNodesとSyntaxだけを生成します。将来variantの存在はtimeout/JIT/capability enforcement実装の証拠ではありません。

## 19. template laneはliteral保存器

TemplateFilterRegistryはempty unit型、TemplateProgramはsource Stringだけということです。compileは`{%`を含むcontrol blockをParseErrorとして拒否し、それ以外をそのまま保存します。render_to_stringはcontext Mapを使わずsource cloneを返します。

### 19.1 walkthrough 40: contextは未使用

<!-- walkthrough -->
template `hello {{name}}`とname contextを渡してもcurrent laneは置換しません。control blockでなければsource literalがそのまま返ります。一般的template engineの期待を持ち込みません。

### 19.2 diagnostic codeの粗さ

ParseErrorとRenderFailureはいずれも`template.render.failure`へ写ります。phaseをprogrammaticに区別したいconsumerには情報が不足します。enumは保持されるがdiagnostic変換で畳み込まれます。

<a id="text-pretty-cst-layout"></a>

## 20. Pretty Doc algebra

DocはText、Line、Softline、Concat、Nest、Groupの六variantです。これは完成文字列ではなく、改行候補を含むlayout treeです。Groupは可能ならFlat、収まらなければBreakを選びます。Nestは改行後indentを増やし、現在columnへ即時空白を足すわけではありません。

```mermaid
classDiagram
  class Doc
  Doc <|-- Text
  Doc <|-- Line
  Doc <|-- Softline
  Doc <|-- Concat
  Doc <|-- Nest
  Doc <|-- Group
```

### 20.1 renderer stack

再帰ではなく`Vec<DocFrame>` stackを使います。Concatではrightを先、leftを後にpushしてleftから処理します。Groupでは現在stackをcloneし、対象docをFlat modeで積んで`fits`を試します。収まればFlat、そうでなければBreak frameを積みます。

### 20.2 walkthrough 41: 幅10と幅5

<!-- walkthrough -->
`group(text("let") + nest(2, softline + text("x = 1")))`は幅10で`let x = 1`、幅5で改行し二space indentになります。Softlineだけがmodeでspace/newlineを切り替えます。

### 20.3 text width

Textのcolumn加算はUnicodeWidthStrで測ります。grapheme moduleの`.max(1)`やwidth correction tableと完全に同じpolicyではない可能性があります。formatterとdiagnosticの列幅を統一したい変更では、複数ownerを同時に調べます。

### 20.4 CstPrinterはformatting ruleを発明しない

CstPrinterはnode childrenとleading/trailing triviaを順にDoc::Textへします。Whitespace/Comment/Layoutをそのまま保持し、token textもそのままということです。現行はCST roundtrip preserving printerに近く、構文から標準spacingを再構成するformatterではありません。

### 20.5 walkthrough 42: trivia保存

<!-- walkthrough -->
commentと空白を含むCSTをdoc化すると、trivia textが順序通りConcatされます。Group/Softlineを自動挿入しないためwidthを変えても元trivia由来のlayoutは基本変わりません。

<a id="text-documentation-doctest"></a>

## 21. documentation toolのデータモデル

DocItemはname、summary、body、examples、DocPageはitemsということです。DocErrorはkind/messageとGuardDiagnostic変換を持ちます。global `Mutex<Vec<...>>`にdiagnosticとAuditEventを蓄積し、takeで`mem::take`して空にします。

text prettyのDocとdocumentationのDocItemは別概念です。名前が似てもlayout algebraとAPI文書modelを混同しません。

### 21.1 `///` scanner

extractはsource.linesをpeekableにし、連続`///`行を一blockとして集めます。その後空行をskipし、次の一行だけから`fn `prefixの関数名をheuristic抽出します。struct、enum、pub fn、attributeを完全parseしません。

```mermaid
flowchart TD
  L["source lines"] --> P{"line starts ///"}
  P -->|yes| B["collect consecutive doc lines"]
  B --> N["consume next non-empty source line"]
  N --> F["heuristic fn name"]
  B --> D["summary/body/code fences"]
  F --> I["DocItem"]
  D --> I
```

### 21.2 walkthrough 43: `pub fn`の名前

<!-- walkthrough -->
`extract_item_name`はtrim後`fn `だけを見るため、`pub fn add`からnameを取れません。summaryがあればrender titleはsummaryになるためtestで気づきにくいです。Rust parser互換documentation extractorではありません。

### 21.3 summary/body/examples

最初の非code lineをsummary、後続通常lineをbodyへ入れます。triple backtickでin_codeをtoggleし、中の行をexampleへまとめます。language tagはfence lineごと捨てます。unclosed fenceでも末尾code_linesをexampleとして採用します。

### 21.4 walkthrough 44: 二つのcode fence

<!-- walkthrough -->
一Doc blockに二つのfenced codeを置くとexamples lenは2ということです。fence外の最初の行だけsummary、残りは改行を保つbodyになります。

## 22. Markdown/HTML rendering

render_markdownは各itemのsummary優先titleとbodyを改行で繋ぐだけで、見出しmarkerやexample code fenceを再出力しません。render_htmlはsection/h1/pを作り、title/bodyの`&<>"'`をescapeします。body内の改行をparagraphへ分割しません。examplesもHTMLへ出しません。

### 22.1 walkthrough 45: HTML injection防止

<!-- walkthrough -->
summary `<script>`は`&lt;script&gt;`になります。escapeは文字ごとに行い、既存entityの`&`も`&amp;`になります。これはHTML fragmentのtext nodeとして安全化する最低限で、URL属性等は扱いません。

### 22.2 consuming API

renderはDocPageをconsumeします。MarkdownとHTMLの両方が必要ならpage.cloneが必要で、testもcloneします。large docsではcopy costがあるがeffect記録はないです。

## 23. current doctestはmarker validator

`run_doctest`はexample数を数え、example文字列に`doctest:fail`が含まれるかだけを見ます。Reml compilerを起動せず、codeをparse/typecheck/runしません。失敗markerがあればDocError、diagnostic、failed audit、なければok auditを記録します。

```mermaid
flowchart LR
  P["DocPage examples"] --> C["count examples"]
  P --> M{"contains doctest:fail"}
  M -->|yes| E["DocError + diagnostic"]
  M -->|no| O["Ok"]
  E --> A["audit result=failed"]
  O --> B["audit result=ok"]
```

### 23.1 walkthrough 46: 見かけ上の成功

<!-- walkthrough -->
構文的に壊れたReml codeでもmarkerがなければ成功します。したがって「doctest test pass」はcompiler実行証拠ではなく、extract/render/marker/audit rootの接続証拠です。

### 23.2 global bufferの隔離

doc diagnostics/auditはprocess global Mutexでthread-localではありません。parallel tests/requestが同じbufferへ書くとtakeの所有者が他requestのeventも消費し得ます。lockはdata raceを防ぐがrequest isolationを提供しません。

### 23.3 walkthrough 47: failure audit

<!-- walkthrough -->
marker付きexample一件でrunするとErr、diagnostic一件以上、audit metadataにresult failedとexample countが入ります。takeを二回呼ぶと二回目は空になります。

## 24. 入口から出口までの横断case

### 24.1 user textをdiagnosticへ表示する

raw bytesをStrictで受け、Stringへdecodeし、必要ならidentifier validationを行い、byte Spanをspan_highlightでgrapheme columnへ変換します。失敗はUnicodeError→ParseError→GuardDiagnosticへ投影します。各段でindex unitを明記します。

```mermaid
flowchart LR
  B["Bytes"] --> U["decode UTF-8"]
  U --> I["identifier checks"]
  I --> S["byte Span"]
  S --> H["grapheme columns"]
  I -->|error| D["diagnostic"]
```

### 24.2 walkthrough 48: 日本語prefixとbidi control

<!-- walkthrough -->
日本語prefix後のbidi controlではUnicodeError offsetはbyte単位で大きくなります。span_highlightへ同じbyteを渡すとprefix grapheme数を数えて人向けcolumnにします。offsetをそのままcolumnとして表示しません。

### 24.3 normalized search key

表示原文を保持し、検索条件に合わせて正規化と Case Folding を適用した別の文字列を検索キーに使います。match spanをfolded textから原文へ戻すには単純byte offsetでは足りないです。mapping tableがないcurrent APIでは、変換後検索を原文highlightへ直結できません。

### 24.4 walkthrough 49: `Straße`

<!-- walkthrough -->
casefoldで`strasse`となりßが2 scalarへ展開します。folded byte spanの末尾を原文byteへそのまま適用するとずれます。検索key同値とsource span trackingを別設計にします。

### 24.5 documentationからHTMLへ

source line scanでDocPageを作り、HTML escapeしてfragmentを出し、doctest markerを検査してauditを残します。pretty Doc rendererはこの経路に使われません。二つのdocument systemを名前だけで接続しません。

### 24.6 walkthrough 50: 28 targetの流れ

<!-- walkthrough -->
facadeからvalue owner、Unicode transform、grapheme/search/format、doc toolへ進み、各失敗をdiagnostic/effect/auditへ戻します。source atlasで全targetがこの流れのどこに位置するか確認します。

## 25. source atlas

### 25.1 値・facade群

T0610 base lane、T0611 builder、T0612 bytes、T0614 compare、T0626 mod facade、T0630 scalar、T0633 Str、T0635 Stringは`text-value-bytes-builder`へ属します。値representation、公開到達性、copy/transfer、strict/lenient、builder finishを一続きで読みます。

### 25.2 effect/diagnostic群

T0616 diagnostics、T0617 diagnostics lane、T0618 effects、T0619 effects lane、T0620 error、T0636 unicode bridge laneは`text-effect-error-diagnostic`へ属します。laneはowner functionを再exportし、feature aliasとcollector接続を作ります。

### 25.3 transformation/security群

T0613 case、T0624 identifier、T0625 locale、T0627 normalizeは`text-normalization-locale-identifier-case`ということです。順序を変えると結果だけでなく最初のerrorが変わります。

### 25.4 grapheme群

T0622 graphemeとT0623 grapheme laneは`text-grapheme-cache-statistics`ということです。1225行のownerを単なるsegment helperとして扱わず、cache、statistics、auditを含めます。

### 25.5 index/width群

T0631 search、T0632 span_highlight、T0637 widthは`text-search-span-width`ということです。byte/grapheme/display widthの変換点をownerとします。

### 25.6 extension群

T0621 extension lane、T0629 regex、T0634 templateは`text-regex-template-extension`ということです。surfaceにあるfuture field/variantとcurrent behaviorを分けます。

### 25.7 pretty/doc群

T0628 prettyは`text-pretty-cst-layout`、T0473 docは`text-documentation-doctest`ということです。前者はlayout algebra、後者はAPI documentation modelです。

## 26. testを保証範囲で読む

`cargo test ... text::`はbuilder、bytes、case、compare、diagnostics、grapheme、identifier、locale、pretty、regex、scalar、search、span、template、String、width等をまとめて覆います。各testは小さなcontractを示すが、Unicode全data、hash collision、parallel isolation、compiled routeを保証しません。

### 26.1 walkthrough 51: Bytes tests

<!-- walkthrough -->
copy/transfer effect、strict invalid、lenient accept、sliceを覆います。invalid lenient Bytesをbuilder finishする横断caseや巨大allocation failureは直接覆いません。

### 26.2 walkthrough 52: grapheme tests

<!-- walkthrough -->
script mix/direction、double-ended iterator、audit metadata、word/sentence boundaryを覆います。cache collision、version mismatch注入、多thread stressは未確認です。

### 26.3 walkthrough 53: regex tests

<!-- walkthrough -->
basic compile/match/span、syntax diagnostic、non-char-boundary、start>end、範囲外、HIR node limitを覆います。find_all、timeout、capture上限は未実装または未網羅です。

### 26.4 walkthrough 54: doc root test

<!-- walkthrough -->
extract、Markdown/HTML、markerなしdoctest successを一つのroot testで確認します。marker failure、HTML escape、global buffer isolation、実compiler executionは保証しません。

## 27. 障害から逆向きに読む

### 27.1 `regex.range.invalid`診断

regex runは範囲外、逆転、non-char boundaryを`regex.range.invalid`へ分類します。別のdirect string sliceで同じpanicが出る場合は、boundsだけでなく`is_char_boundary`/`get`を検索します。span_highlightはNoneを返すため、consumerごとのfailure carrierも比較します。

### 27.2 walkthrough 55: 最小再現

<!-- walkthrough -->
text `é`のstart_at=1をregex runへ渡し、processがpanicせず`InvalidRange`を返すことを確認します。start>end、end>lenとの診断code共通性とmetadata差も比較します。

### 27.3 見た目が同じのに比較false

NFC/NFDの差を確認します。eq_codepointはcanonical equivalenceを見ないです。必要なformを選び、原文保存とのtrade-offを考えます。

### 27.4 文字列の「3文字目」がずれる

APIがByteIndex、GraphemeIndex、scalar iterator、display columnのどれか確認します。type alias usizeだけではcompilerが防げないです。source pathとfield名へ単位を付けます。

### 27.5 effect件数が消えた

take APIを二consumerが呼んでいないか、threadを移動していないか、untracked internal pathか、builder局所EffectSetかを確認します。値成功と観測成功を別にtestします。

### 27.6 audit statsが一件しかない

metadata queueをdrain時にmap extendしているため、同名keyが上書きされます。event列が必要ならVec/Object配列へ表現変更します。

### 27.7 locale parse成功後にoperation失敗

canonicalize成功とtable scope/statusを分けます。planned entryはparse可能だがensureで拒否します。fallbackは自動適用でなくmessage提案です。

### 27.8 formatterがwidthで折れない

CstPrinterがSoftline/Groupを挿入しているかを見ます。現行はtrivia text保存中心なので、render widthだけ変えても元のliteral whitespaceを再構成しません。

### 27.9 doctestが壊れたcodeを通す

run_doctestはmarker検索でcompilerを呼びません。実行runnerを期待する仕様とのgapであり、test bugと誤認しません。

## 28. 変更workflow

### 28.1 value conversion追加

ownership、borrow lifetime、UTF-8 validation時点、copy/transfer effect、failure後に元valueを回収できるか、facade re-export、testを決めます。

### 28.2 walkthrough 56: zero-copy slice型

<!-- walkthrough -->
BytesSliceを追加するならparent lifetime/Arc owner、range、decode borrow、Send/Sync、effectを定義します。既存Bytes::sliceのcopy contractを黙って変更しません。

### 28.3 Unicode form追加

enum、is_normalized、normalize match、effect、external crate support、serialization/canonical APIを同時修正します。form名だけ追加してunreachable fallbackを置きません。

### 28.4 locale追加

canonical ID、Case/Width scope、Supported/Planned、fallback、special mapping、dataset、testを揃えます。tableへSupportedを足すだけで正しいlinguistic mappingが実装されるわけではありません。

### 28.5 grapheme cache変更

key correctness、Unicode/cache version、eviction、memory bound、poison behavior、parallel contention、stats metadata compatibilityを検査します。

### 28.6 regex range修正

bounds、char boundary、start>end、empty range、diagnostic kind、capture rebasing、remainder、panic regression testを更新します。byte offsetをgrapheme offsetへ変更するなら破壊的API変更です。

### 28.7 template機能追加

parser、AST/program、context lookup、escaping、filter registry、capability、sink、error phase、resource budgetを設計します。source cloneだけのcurrent laneから一機能ずつ契約を開きます。

### 28.8 pretty rule追加

Doc algebra、fits cost、Unicode width、CST trivia preservation、idempotence、goldenを確認します。標準formatterへ進むならCstPrinterの「元text保持」と新ruleの優先順位を決めます。

### 28.9 real doctest runner追加

example language、wrapper生成、frontend/backend/interpreter選択、timeout/capability、expected failure syntax、diagnostic span、audit、parallel isolationを定義します。marker contractとのcompatibilityを保つかversionを分けます。

## 29. 設計を別の形にすると何が変わるか

### 29.1 indexをnewtypeにする

ByteIndex/GraphemeIndexがtype alias usizeなので取り違えをcompile時に防げないです。newtypeならAPI境界が強くなるが、arithmetic/conversionとserializationが増えます。SpanBytesは既にstructなので、search indexにも同じ強度を適用する案があります。

### 29.2 walkthrough 57: newtype変換

<!-- walkthrough -->
`ByteIndex(5)`からGraphemeIndexへはGraphemeSeqを必要とするfallible conversionにします。単純`as usize`を公開すると型分離の価値を失います。

### 29.3 effectをvalueに添える

thread-localの代わりに`Observed<T>{value,effects,audit}`を返せばrequest isolationと所有者が明確になるが、全API signatureが重くなります。現在のEffectful wrapper/collectorとの整合を考えます。

### 29.4 cache keyに原文を持つ

hash/lenだけでなくArc<[u8]>またはweak intern keyを保持すればcollisionを照合できます。memory増加、retention、lookup costがtrade-offになります。correctnessとperformance cacheを分ける考えもあります。

### 29.5 full Unicode propertyを使う

script/direction/emoji range heuristicをUnicode property crate/dataへ置き換えると精度は上がるが、version、binary size、update processが増えます。statsをsecurity verdictに使うなら簡易分類の限界を特に明示します。

### 29.6 regex rangeをtyped spanにする

validated CharBoundarySpanをconstructorで作りrunへ渡せばpanic boundaryを一箇所へ閉じ込められます。byte consumerとのinterop、end-exclusive、empty、source identityを型へ含めるか検討します。

### 29.7 pretty rendererをstreamingにする

現在はDoc treeとstack cloneでfitsを試します。巨大Docではclone costがあります。reference frame、arena、bounded lookahead、stream sink案があるが、Groupの将来layoutを判断するため一定の先読みが必要です。

### 29.8 doc extractorをparserへ接続する

heuristic line scanをfrontend CST/ASTへ接続すればpub fn/struct/attribute/spanを正確に得られます。一方runtime crateがfrontendへ依存するcycle/層違反を避けるためDTOやtooling ownerを別crateに置く案があります。

## 30. 不変条件

### 30.1 representation

- text String/Strの`str`内容はvalid UTF-8。
- Bytesは任意byte列を許し、decoded viewの成功後だけUTF-8保証。
- Scalarはsurrogateを含まないUnicode scalar value。
- GraphemeSeq offsetsはcluster先頭のascending byte boundary。
- Regex capture SpanBytesは元textのbyte offsetへrebasedされる。

### 30.2 ownership

- borrowed Strはsourceより長生きしない。
- owned Str<'static>とStringは外部borrowを持たない。
- `to_*` copy pathは元値を保持し、`into_*` transfer pathはconsumeする。
- TextBuilder finishはselfをconsumeし、成功時owned Stringを返す。

### 30.3 observation

- thread-local effectsはtakeで消費される。
- audit metadata queueはdrainで空になる。
- doc global buffersはMutexでdata raceを防ぐがrequest isolationは別。
- diagnostic code/domainはkind/phase mappingに従う。

### 30.4 walkthrough 58: invariantをtestへする

<!-- walkthrough -->
property testで任意valid Stringのinto_bytes→into_string roundtrip、任意Bytes strict成功ならdecode成功、Grapheme offsetがchar boundary、span_highlightがpanicしないことを検査します。

## 31. 実践演習

### 31.1 演習A: index表を作る

`Aé👩‍💻e\u{301}`について各byte boundary、scalar index、grapheme index、display widthを表にします。search/regex/spanへ同じ部分を渡し結果を比較します。

### 31.2 walkthrough 59: boundary test generator

<!-- walkthrough -->
全0..=len offsetを生成し`is_char_boundary`別に分類します。safe APIはpanicせずNone/error、direct slice APIは既知panic候補として隔離します。

### 31.3 演習B: effect law

from_slice/to_bytes/into_bytes/normalize unchanged/changed/width unchanged/changedを実行しmem bytes、transfer、unicodeを記録します。実allocation profilerと一致しない理由を説明します。

### 31.4 演習C: normalization matrix

NFC/NFD/NFKC/NFKD、casefold、upper/lowerの順序を変え、値とbyte長を比較します。非可換な例を探し、identifier policyへどの順序が必要か論じります。

### 31.5 演習D: cache law

clear後のmiss/hit、異なるtext、同じlen、parallel segmentationを試します。cache利用の有無でcluster/offset値が同じことをassertし、metricは別assertにします。

### 31.6 演習E: regex boundary regression

multi-byte textの全start/end組をcatch_unwind下で実行し、panic pairを列挙します。修正後はinvalid boundaryが構造化errorになることをtestします。

### 31.7 演習F: pretty law

render widthを0から増やし、Groupが一度flatになった後に狭いlayoutへ戻らないかを見ます。TextのUnicode widthとoutput行幅を比較します。

### 31.8 演習G: doc heuristic限界

fn、pub fn、async fn、struct、attribute、空行、複数doc block、unclosed fenceを入力しDocPageを表にします。何を仕様化し、何をparser移行までunsupportedとするか決めます。

### 31.9 walkthrough 60: real doctest acceptance

<!-- walkthrough -->
markerなし成功だけでなくparse error、type error、runtime error、timeout、expected failure、capability拒否を別結果にします。auditにはengineと例spanを含めます。

## 32. 専門概念をコードへ結び直す

### 32.1 UTF-8

Unicode scalarを1〜4 bytesで符号化する可変長encodingです。byte indexはO(1) sliceに向くがscalar/grapheme位置と一致しません。Rust strはvalid UTF-8を保証し、非char boundary sliceをpanicさせます。

### 32.2 code pointとscalar value

code pointはUnicode番号空間の位置、scalar valueはsurrogateを除く有効値です。Scalar(char)は後者ということです。UTF-16 code unitは別の16-bit単位です。

### 32.3 grapheme cluster

ユーザー知覚文字へ近いscalar列ということです。combining markやZWJ sequenceをまとめます。`unicode-segmentation` versionで境界が変わり得るためcacheにUnicode versionを持ちます。

### 32.4 normalization

等価なscalar列の表現をformへ揃えます。canonicalとcompatibilityを区別します。暗号hash、identifier、検索、表示のどこで使うかでformが違います。

### 32.5 bidi control

表示方向を制御する非表示scalarということです。source codeで視覚順と論理順をずらすriskがあり、identifier preparationは選定rangeを拒否します。完全なbidi algorithmではありません。

### 32.6 Cow

borrowedまたはownedの値を同じ型で扱うcopy-on-write containerということです。Strはmutation APIを公開しないが、into_owned時のcopy回避/実行をCowに委ねます。

### 32.7 display width

terminal cell等で占める幅の近似ということです。byte/scalar/grapheme数と別で、emoji/ambiguous widthは環境依存があります。current width table/correctionは一つのpolicyです。

### 32.8 pretty-printing algebra

Text/Line/Concat/Nest/Group等の組合せからlayout候補を作り、幅でflat/breakを選ぶ方法ということです。CST保存printerとcanonical formatterは別責務です。

### 32.9 doctest

通常は文書中のcode例をcompile/runして検証する仕組みを指します。しかしcurrent runtime `run_doctest`はfailure marker検査であり、名称より実装contractを読む必要があります。

## 33. 章末の理解確認

1. BytesのLenientとStringのUTF-8 invariantを説明できるか。
2. Str<'static>がowned値を持てる理由を説明できるか。
3. byte/scalar/grapheme/display widthの例を作れるか。
4. NFC、NFKC casefold、bidi拒否が別操作である理由を言えるか。
5. grapheme cache hitが何を共有し、何を再構築するか追えるか。
6. span_highlightとregex runの非boundary挙動差を説明できるか。
7. template、CstPrinter、doctestのcurrent limitationを過大主張せず説明できるか。

### 33.1 walkthrough 61: 一時間の変更準備

<!-- walkthrough -->
対象functionのindex単位、ownership、normalization、effect、diagnostic、cache/global state、dataset、test、compiled routeを一枚に書きます。空欄をsourceで埋めてから変更します。

## 34. 次巻への接続

textはIO、parse、time、LSP、native ABIの共通基盤です。次のIO/path/time巻ではBytes↔Stringのstreaming decode、BOM、chunk boundary、locale time format、path securityへ接続します。parse巻ではCST/embedded/FFI、native巻ではcasefold callbackとallocator ownershipを再接続します。

本巻の答えは、Remlが「文字列」を一型へ押し込めていないことです。raw Bytes、valid UTF-8、borrow/own、Scalar、Grapheme、display widthを段階に分け、normalization/security、effect/diagnostic、search/format/docをその上に置きます。同時に、type alias index、hash-only cache、regex direct slice、literal template、marker doctestというcurrent境界も存在します。読者が保証と境界をsourceから区別できることが、text領域の「ソースコード完全解説」です。

## 35. 値変換を一行ずつ追う

ここまでの値モデルを、constructorごとの前提・状態変化・失敗後所有権へ展開します。text系のbugは、変換後の文字列だけをassertしていると見逃しやすいです。同じ値を返す二経路でも、元値の生存、allocation、validation、effect、error originが違うからです。

### 35.1 `Bytes::from_vec_with_mode`

最初の分岐はmodeです。Strictなら`std::str::from_utf8(&vec)`を借用検査し、失敗時はVecをBytesへ入れる前にreturnします。UnicodeErrorはvalid_up_toをoffsetにし、phaseを`bytes.from_vec.strict`とします。成功またはLenientならtransferを記録し、Vecをfieldへmoveします。

ここで失敗時のVecはerrorに同梱されません。標準`FromUtf8Error`なら元Vecを回収できるが、UnicodeErrorへの変換で失われます。巨大bufferを修正して再試行したいconsumerには意味のある違いです。

#### 35.1.1 walkthrough 62: Strict成功の二段検査

<!-- walkthrough -->
Strict constructorで成功したBytesは、その時点ではvalid UTF-8です。Bytesは内部mutationを公開しないので以後もvalidityを保ちます。しかし型自体に「Strict済み」のmarkerはなく、別Lenient Bytesと同じ型です。downstreamはprovenanceを型から判別できず、decode時に再検査します。

#### 35.1.2 walkthrough 63: 失敗したVecの回収

<!-- walkthrough -->
`vec![0xff; 1_000_000]`をStrictへ渡して失敗すると、UnicodeErrorから元Vecは取り出せません。retry APIが必要なら`Result<Bytes,(UnicodeError,Vec<u8>)>`やseparate validate-borrow APIを検討します。

### 35.2 `decode_utf8`と`into_utf8`

borrowed decodeは`std::str::from_utf8(&self.data)`を使い、成功した`&str`からborrowed Strを作ります。Bytesは残ります。owned decodeは`std::string::String::from_utf8(self.data)`へVecを渡し、成功時にowned Strを作ります。失敗時の標準errorからvalid_up_toだけを抜き、やはり元Vecは捨てます。

```mermaid
flowchart TD
  B["Bytes"] --> D{"decode API"}
  D -->|&self| R["borrowed Str tied to Bytes"]
  D -->|self| O["owned Str<'static>"]
  R --> V["Bytes remains usable"]
  O --> X["Bytes consumed"]
```

#### 35.2.1 walkthrough 64: lifetimeで防ぐdangling view

<!-- walkthrough -->
decode_utf8のStrをBytesより外へ返そうとするとRust lifetimeが拒否します。StrがCowでも、Borrowed variantの`'a`はBytes borrowへ束縛されます。runtime checkではなく型検査で防ぐ境界です。

### 35.3 `String::from_bytes`

Bytesをconsumeして`into_utf8`し、得たStrを`into_owned`します。owned Strなので追加copyなしでtext Stringへ移るはずだが、公開contractは値と所有権でありpointer identityを約束しません。Strict provenanceは不要で、ここがactual validation ownerになります。

### 35.4 `String::push_str`

排他的`&mut self`により同時mutationはRust上防がれます。だがcapacity growthをtext effectへ記録しません。`from_slice("a")`後に巨大文字列をpushしても、thread-local mem_bytesは最初の1だけの場合があります。このeffect modelをresource quotaへ直接使うならcoverage gapになります。

#### 35.4.1 walkthrough 65: effect coverage gapを測る

<!-- walkthrough -->
effectsをclearし、空の`from_std(String::new())`を作り、1MiBをpushします。値lenとmem effectを比較します。観測されないallocationを「0 byte allocation」と報告しません。

### 35.5 Cloneのcopy cost

text StringとBytesはderive Cloneで、内部String/Vecをdeep cloneします。clone methodへ明示effect hookはないです。Str CloneはCow::Borrowedなら軽く、Cow::Ownedならowned Stringをcloneします。この非対称もeffectへ現れません。値のAPIにCloneがあるだけでzero-copy shared stringではありません。

#### 35.5.1 walkthrough 66: 三つのclone

<!-- walkthrough -->
Bytes、owned text String、borrowed Strを同じbyte長でcloneし、pointer relationとeffectを比較します。値は等しいがBytes/Stringは別allocation、borrowed Strは同じsource sliceを指します。owned Str cloneは別allocationになります。

## 36. TextBuilderのresource accountを精査する

builderの局所EffectSetは、thread-local effectと違いbuilder valueへ所有されます。`effects()`はCopy snapshotを返すだけでresetしません。`finish_with_effects`は局所setへtransferを立てて返すが、Bytes::from_vecがthread-local transferも記録します。consumerが両方をunionすれば一回の所有移動を二面から観測する可能性があります。

### 36.1 capacityとwritten bytesの混在

with_capacity(16)でmem_bytes 16、4 bytes pushでさらに4、reserve(32)でさらに32となります。値は4 bytesでもmem_bytes 52です。このfieldは現在のlive capacityでも累積actual allocationでもなく、requested/written量の混合指標になります。

#### 36.1.1 walkthrough 67: accountの意味を表にする

<!-- walkthrough -->
各operationの前後でbuffer len/capacityとeffects.mem_bytesを記録します。capacity allocator roundingを含み、effectはrequested byteを含みます。どの数値をquota/metricへ使うか決めます。

### 36.2 invalid UTF-8を入れられる入口

push_strとpush_graphemeはRust strなのでvalid UTF-8を保持します。push_bytesだけが任意Bytesを入れられます。method名はbytesを許すため意図的だが、builderを「常にtext」とみなすとfinish failureを見落とします。push_graphemeも渡されたstrが実際に一graphemeか検証しません。

#### 36.2.1 walkthrough 68: `push_grapheme("ab")`

<!-- walkthrough -->
API commentは一graphemeを想定するがruntime checkはなく、二graphemeの`ab`も追加できます。TextBuilderのinvariantはvalid byte sequenceを最終検証することで、grapheme countではありません。

### 36.3 failure atomicity

finishはselfをconsumeするため、UTF-8 errorでもcallerにbuilderは戻りません。主値は生成されず、局所effectsも返りません。一方Bytes::from_vecがtransferをthread-localへ記録した後にinto_stringで失敗するため、失敗操作にもtransfer effectが残り得ます。resourceが最終的にdropされたことと「transfer成功」の意味を調整する必要があります。

#### 36.3.1 walkthrough 69: failure effect

<!-- walkthrough -->
invalid bufferでfinishを失敗させ、thread-local effectをtakeします。transferが記録されるか確認し、局所effectsが取得不能であることを記録します。成功のみを表すeventと内部所有移動を表すeffectを区別します。

### 36.4 builder再利用設計との比較

現行finishはconsumeするのでallocationを再利用した新builderを返しません。大量の小textを繰り返す用途では`finish_reset`や`clear`が候補になるが、返したStringとbuffer allocationを同時所有できません。copyしてbuilderを残すか、String drop後にpoolへ戻す別ownerが必要です。

## 37. UnicodeErrorを障害chainとして読む

UnicodeErrorのsourceはIoErrorだけに固定されます。regex/template errorやstd Utf8Errorを保持せず、text streamとの接続を優先した形です。Clone可能にするためIoErrorもcloneできる前提です。標準Error traitの`source()`実装ではなく同名inherent getterだけなら、generic error chain consumerが自動追跡できるかを別途確認する必要があります。

### 37.1 phaseはstatic str

phaseを`&'static str`にすることでallocationなしで安定labelを持てるが、動的substageやplugin名は入れられません。診断aggregationには有限labelが有利です。callerが任意Stringを入れられないためcardinality explosionを抑える効果もあります。

### 37.2 code mappingの情報圧縮

InvalidIdentifier、InvalidRange、DecodeFailure、EncodeFailureはすべてU1099になります。kind extensionは残るためprogrammatic consumerはそこで区別できるが、codeだけを見るdashboardは一群になります。stable code taxonomyを増やす変更では互換性とcatalogを更新します。

#### 37.2.1 walkthrough 70: codeとkindの二軸

<!-- walkthrough -->
InvalidRangeとInvalidIdentifierをdiagnostic化し、codeはいずれもU1099、extensionsのunicode.kindは異なることを確認します。code一つをerror kindの完全表現と扱いません。

### 37.3 Spanとerror offset

ParseErrorへ渡すSpanはcallerが持つsource位置、UnicodeError.offsetはoperation内部inputのbyte位置です。両者の座標系が同じとは限りません。substring decodeならoffsetはsubstring相対、Spanはfile absoluteかもしれません。現在のconverterは加算せず両方をmetadataへ置きます。

#### 37.3.1 walkthrough 71: substring decode

<!-- walkthrough -->
file byte 100から始まるpayload内offset 3で失敗した場合、実file byteは103だがconverterは自動計算しません。callerがSpanを正しく構築するか、base offset metadataを足す必要があります。

### 37.4 metrics featureによる型差

cfgでUnicodeDiagnostic aliasが`crate::diagnostics::Diagnostic`またはGuardDiagnosticになります。function signatureのalias名は同じでも、downstream trait/serializationが異なる可能性があります。featureなしtestだけでmetrics buildを保証しません。

## 38. effect metadataをtransactionとして考える

主操作が値を返し、別slotにeffectを残す設計は暗黙の二出力です。値取得後にpanicしてtakeしなければslotは次操作へ残ります。take後に値commitが失敗すれば観測だけ先に消費されます。DB transactionのようなatomicityはないです。

### 38.1 operation scope

安全に使うにはoperation開始前に旧slotを処理し、操作、値/error、effects/auditを一つのscopeで回収するwrapperが必要になります。nested operationではinner takeがouter観測を奪うため、stacked scopeやgeneration IDが候補になります。

```mermaid
sequenceDiagram
  participant C as Caller
  participant T as Text API
  participant E as TLS effects
  C->>E: clear/take old
  C->>T: operation
  T->>E: record mem/unicode/audit
  T-->>C: value or error
  C->>E: take current
  E-->>C: EffectSet + metadata
```

#### 38.1.1 walkthrough 72: nested take

<!-- walkthrough -->
outer operationがcopyを記録した後、callback内でsnapshot helperを呼びます。callbackがtakeするとouter callerの最終takeは空または後半分だけになります。reentrant API設計でのriskを示します。

### 38.2 audit metadataのschema

`text.grapheme_stats` object、`text.utf8.range` object、`collector.effect.audit` boolが入ります。field名は外部consumer contractになり得ます。内部struct fieldをrenameするだけでもmetadata compatibilityを確認します。

## 39. normalizationを具体的なscalar列で読む

### 39.1 canonical composition/decomposition

NFDはprecomposed文字をbaseとcombining markへ分解し、canonical orderを整えます。NFCはcanonical decomposition後に可能な組を合成します。全文字が一scalarへ合成されるわけではありません。

#### 39.1.1 walkthrough 73: Angstrom sign

<!-- walkthrough -->
U+212B ANGSTROM SIGN、U+00C5 Å、`A`+ringはcanonical/compatibility relationを持ちます。各formでscalar列とbytesを出し、見た目だけで同値を判断しません。

### 39.2 compatibility normalization

NFKC/NFKDはfullwidth Latin、ligature、circled digit等をcompatibility equivalentへ変え得ます。幅変換と一部重なるように見えるが、WidthModeはcurrent mapping tableとdisplay policy、NFKCはUnicode normalization propertyに基づく別operationです。

#### 39.2.1 walkthrough 74: fullwidth A

<!-- walkthrough -->
`Ａ`をNFKCすると`A`へ、WidthMode::Narrowでも`A`へなり得ます。結果が同じ例でもeffect、対象範囲、locale/width statsは異なります。APIを置換可能と一般化しません。

### 39.3 normalization stabilityとUnicode version

外部crateのUnicode data versionに依存します。標準は既存文字のnormalization stabilityを重視するが、新文字追加でsupport範囲は広がります。build dependency更新時はgoldenとidentifier acceptanceを再検証します。

### 39.4 transform span mapping

normalizationがbyte数/scalar数を変えるため、元source Spanを変換後textへそのまま適用できません。compilerがnormalized identifier内部表現を使うなら、original spellingとmappingを別に保持する設計が必要になります。

## 40. Locale tableをpolicyとして読む

locale parserはsyntax、tableはcapability policy、case/width moduleはmechanismです。三層を分けることで、構文的に正しい未知localeをどこで拒否するか、fallbackを提案だけにするか自動適用するかが明確になります。

### 40.1 canonicalization details

空segmentはfilterで落とされるため`en--US`が`en-US`として受理され得ます。数字subtagはそのまま、その他ASCII alphabetic以外の混在を完全には厳格検査せずlowercaseするbranchもあります。完全validatorではないという境界を具体入力でtestします。

#### 40.1.1 walkthrough 75: doubled hyphen

<!-- walkthrough -->
`en--US`、`en_US`、`x-private`等をparseし、current subsetの受理/拒否を記録します。BCP47一般論から期待値を決めず、source branchを読みます。

### 40.2 fallbackの非実行

unsupported_localeはmessageへ`try ... instead`を加えるだけで、operationをfallback localeで再実行しません。自動fallbackは結果意味を変えるため、呼び出し側の明示選択が必要です。

### 40.3 scope mismatch

tr-TRはCaseのみsupportedでWidthはfalseです。Width API自身がLocaleIdを引数に取らないcurrent surfaceではscope tableのWidth checkがどこで使われるかを追う必要があります。将来fieldがあることとcurrent call pathを分けます。

## 41. case mappingのallocationと同値

default_caseはinput.len capacityでbufferを作るが、uppercase expansionにより再allocationし得ます。Turkish mappingも同じです。出力が元と等しければ、既に作ったtransformed bufferを捨てて元owned bufferを返します。この場合計算と一時allocationはあってもcopy effectを記録しません。

#### 41.1 walkthrough 76: unchanged lowercase

<!-- walkthrough -->
既にlowercaseのASCIIをto_lowerへ渡します。transformed Stringは一度構築されるが、equality後に元ownedを返しeffectなしということです。effectはallocation実績ではなくsemantic change/copy outputの近似です。

### 41.2 完全な Case Folding とコピーの計測

`to_casefold` は変換表の写像を適用し、結果を `folded == owned` で比較します。同じ値なら元の文字列を返し、変化した場合は結果のバイト長をコピー量として記録します。

### 41.3 locale-sensitive casefold

`to_casefold` はロケールに依存しない完全な Default Case Folding を行います。Turkish identifierをcase-insensitive比較するときにlocale case mappingとcasefoldのどちらを使うかは上位仕様が決めます。両者を混ぜるとdotted Iで結果が変わります。

## 42. identifier securityの保証と空白

prepare_identifierはNFCと選定bidi controlsだけを見ます。identifier開始/継続文字、reserved word、zero-width joiner、variation selector、confusable、mixed script、default ignorable、normalization stabilityは別層です。function名からUnicode identifier profile全体を保証すると解釈してはいけません。

### 42.1 byte offsetの生成

`char_indices()`は各scalarのUTF-8先頭byteを返します。forbidden range発見時にそのoffsetを保存するので、少なくともchar boundaryです。span_highlightへ渡しやすいが、source全体でなくStr slice相対です。

#### 42.1.1 walkthrough 77: non-ASCII prefix

<!-- walkthrough -->
`名\u{202E}x`ではbidi offsetは`名`の3 bytes後、3となるがgrapheme indexは1です。prefixを二文字にすると差がさらに広がります。

### 42.2 copyはvalidation成功後

locale/NFC/bidiのいずれかで失敗するとTextString::from_sliceへ到達せずmem copyを記録しません。成功時にはinput bytesをowned Stringへcopyします。validationのread costはeffectに含まれません。

### 42.3 automatic normalizationとのtrade-off

自動NFCは利用者に便利だが、source spelling差を隠し、diagnostic spanとsymbol table keyの対応を複雑にします。拒否は明示的だが、editor/formatterがfixを提供する必要があります。current選択はrejectです。

## 43. Graphemeの構築を分解する

`build_clusters_with_offsets`は`source.grapheme_indices(true)`を一度走査し、offsetとGraphemeを同時に作ります。`build_clusters_from_offsets`はcache offsetsからstart/endを計算し、直接sliceします。cached offsetsが現sourceのvalid boundaryであることをhash/versionへ信頼します。

### 43.1 `make_grapheme`

display width、emoji heuristic、script heuristicを順に求め、directionはscriptから決めます。clusterがArabic scalarとLatin scalarを混ぜる特殊caseでも一つの代表scriptだけになります。cluster内全script histogramではありません。

### 43.2 emoji heuristic

contains_emojiの具体range/variation/ZWJ判定を読む必要があります。emoji presentationはUnicode property、variation selector、sequence dataで複雑であり、rangeだけのheuristicはfalse positive/negativeを持ち得ます。本稿はstats用途の簡易flagとして扱います。

#### 43.2.1 walkthrough 78: text presentation selector

<!-- walkthrough -->
同じbase scalarにVS15/VS16を付けた入力でis_emojiとdisplay widthを比較します。terminal renderingとheuristic結果が一致する保証はないです。

### 43.3 script primary tie

ScriptHistogram::primaryはcountが`>`のときだけ更新するためtieではALLの先にあるcategoryが勝ちます。ALL順はLatin, Han, Kana, Arabic, Emoji, Otherということです。mixed textのprimaryは言語的優先ではなくbucket order tie-breakです。

#### 43.3.1 walkthrough 79: 1対1 tie

<!-- walkthrough -->
Latin一clusterとKana一clusterならLatinがprimaryになります。入力順ではなくenum bucket順で決まります。audit consumerがprimaryをpolicyに使うならtie情報が不足します。

### 43.4 directionの粗さ

Arabic categoryのみRTLなのでHebrewはOther→LTRになり得ます。NeutralもEmojiだけということです。これはUAX #9解決ではありません。field名`rtl_ratio`をsecurity判定へ直接使いません。

## 44. GraphemeSeqのAPI law

### 44.1 offsets length

non-empty sourceではclusters lenとoffsets lenが一致し、各offsetはcluster先頭、最初は0です。emptyでは両方0ということです。total_bytesはsource.lenということです。cache hitでも同じlawを守らなければなりません。

### 44.2 getとiterator

getはbounds外None、iterはslice iteratorを返しDoubleEnded/ExactSizeということです。IntoIterator実装がowned/borrowedのどちらを持つかでGrapheme lifetimeとclone costが変わるため、consumer codeを読みます。

### 44.3 byte containment

`grapheme_at_byte_offset`はoffsetがcluster内部の任意byteでも前clusterを返すが、offsetがinvalid UTF-8 continuationかどうかを別に検査しません。このAPIはcontainmentとして有用です。一方exact mappingには`grapheme_index_for_byte`を使います。

#### 44.3.1 walkthrough 80: combining cluster内部

<!-- walkthrough -->
`e\u{301}`のcombining mark先頭byteも同じgraphemeに含まれます。exact cluster startは0だけ、containmentはmark bytesでもfirst Graphemeを返します。

## 45. Cacheの正しさ・性能・寿命

### 45.1 unbounded entries

IndexCacheStoreはHashMapでeviction/size limitが見当たりません。異なるtextをsegmentし続けるとoffset Arcをprocess lifetimeに保持します。entryは原文を持たないがoffset vectorは長さに比例します。cache clearはtest helperで、production policyとして自動実行されません。

#### 45.1.1 walkthrough 81: cache growth

<!-- walkthrough -->
一万個の異なる短文をsegmentし、entry数とmemoryをtest-only inspectionで測ります。機能の正しさとretention riskを分けます。public clearをproductionで乱用するとhit率と並行性に影響します。

### 45.2 generation overflow

AtomicU32をRelaxedでincrementし+1します。debug overflow behaviorやwrap後のgeneration uniquenessを検討します。generationはcache correctness keyではなくmetrics/identity用途に見えるため、wrapの影響をfield consumerで確認します。

### 45.3 mutex contention

segmentation自体はlock外で行うがfetch/storeでglobal Mutexを取ります。同一hot textのmany threadsではArc cloneは軽い一方lock競合があります。sharded cache、thread-local cache、DashMap等の代替にはmemory duplicationとのtrade-offがあります。

### 45.4 hash collision

entry lookupはHashMap key hash値、entry len/hash再確認のみで、bytes equalityなしということです。correctness-critical offsetsの再利用としては理論的collision riskがあります。collision testを作るにはDefaultHasher preimage探索が難しいため、構造的proofまたはkeyをbytesへ変える方が強いです。

## 46. Word/Sentence segmentationとIter

`segment_words`と`segment_sentences`はunicode-segmentationのboundary iteratorからStrを作り、V13で扱ったruntime Iterへ載せます。返すStr lifetimeとIter closureのownershipを追います。grapheme cacheはこれらのword/sentence pathでは使わない可能性があります。

#### 46.1 walkthrough 82: punctuation付きsentence

<!-- walkthrough -->
複数言語と句読点を含むinputでsegment結果を収集します。自然言語tokenizerやmorphological analyzerではなくUnicode boundaryであることを確認します。

### 46.2 error model

segment_graphemesはUnicodeResultだがvalid Str入力なのでcurrent pathはerrorを返しません。future validationを見越したsignatureです。callerが毎回error branchを持つ価値とAPI統一を考えます。

## 47. Statisticsを監査へ投影する意味

GraphemeStatsは可観測なcharacteristicであり、contentそのものをauditへ出さずにlength/script/ratioを記録できます。ただしmetadataから言語・内容傾向を推測できるprivacy riskもあります。audit policyはpayloadを「非機密」と自動認定すべきでないです。

### 47.1 ratioのdenominator

emoji_ratio、primary_ratio、rtl_ratioはいずれもgrapheme_countを分母にします。bytesやscalar countではありません。emptyではdivisionせず0ということです。avg_widthもgrapheme count分母です。

#### 47.1.1 walkthrough 83: 巨大emoji sequence

<!-- walkthrough -->
一つの長いZWJ family clusterはgrapheme_count 1、emoji_ratio 1、total_bytes大、avg_widthはcurrent width一件分になります。bytes量とratioを同時に見なければresource負荷を判断できません。

### 47.2 cache metricのper-call性

GraphemeSeqへcache_hits/cache_missが入るが、process累積か当該lookupの0/1かをconstructor branchで確認します。metadata field名だけから累積counterと推測しません。

### 47.3 audit queueの後勝ち

複数statsが同じmetadata keyを持つためmerge時に最後が残ります。合計/平均を作りません。batch auditを要件にするならevent配列、operation ID、timestampを別に持ちます。

## 48. Searchのalgorithmとcomplexity

literal検索はRust標準str::find/replaceへ委譲され、UTF-8 byte列上でsubstringを探します。valid UTF-8 patternのmatch start/endはchar boundaryになります。GraphemeSeq検索はpatternとinputをcluster列にし、各startでpattern全要素を比較する素朴なO(nm)です。大量patternや長い繰返しにはKMP等の代替があるが、cluster equalityとlifetimeを扱う必要があります。

### 48.1 LiteralとGraphemeSeqの意味差

Literalはbyte substringだが、pattern自体がvalid strなのでscalar途中でmatchしません。しかしgrapheme途中のscalar列へmatchすることはあります。たとえばcombining markだけをliteral patternにすればNFD cluster内部で見つかります。GraphemeSeqはcluster全体の列だけを比較します。

#### 48.1.1 walkthrough 84: combining markだけを探す

<!-- walkthrough -->
inputのbase letterとcombining acute accentの列へ、combining accentだけをliteral patternとしてfindするとbase letterの直後のbyte offsetを得ます。一方GraphemeSeq patternとしてaccent単体を渡してもinput clusterはbaseとaccent全体なので一致しません。この違いはbugではなくpattern単位の差です。

### 48.2 `find_grapheme`のliteral path

literal findで得たbyte indexを`grapheme_index_for_byte`へ渡します。このmethodはexact cluster startだけを受理するため、cluster内部literal matchはNoneになります。`find`はSome(byte)、`find_grapheme`はNoneという組合せがあり得ます。

#### 48.2.1 walkthrough 85: SomeからNone

<!-- walkthrough -->
上のcombining mark例でliteral findはSome、find_graphemeはNoneになります。API名から同じmatchの単位変換が必ず成功すると考えません。

### 48.3 GraphemeSeq patternのwell-formedness

patternは`Vec<Str>`であり、各Strが一graphemeであることを検証しません。`Str::from("ab")`一要素をpatternにすると、input cluster一つと文字列`ab`を比較するため通常一致しません。利用者が二clusterを一elementへ詰めても自動segmentされません。

#### 48.3.1 walkthrough 86: pattern encoding

<!-- walkthrough -->
pattern vecの二要素`a`,`b`と、一要素`ab`を同じinputへ適用します。前者は二cluster sequence、後者は一cluster文字列として扱われます。constructorでsegmentする別APIが必要か評価します。

### 48.4 replacement effect

replace結果は`TextString::from_std(output)`で作るためthread-local mem effectを明示記録しません。literal標準replaceもallocationするが同様です。text module内でもresource observation coverageは関数ごとに不均一です。

### 48.5 non-overlapとempty

literal String::replaceも通常non-overlapping、grapheme版もmatch時にpattern len進みます。empty patternを拒否するのは出力が位置ごとに挿入される標準behaviorを採用しない明示policyです。findはemptyを0とします。

## 49. Span highlightの座標系を厳密に読む

SpanHighlightはline 1-based、column_start/end 1-based grapheme units、line_text/highlight_text、indicatorを持ちます。endはhighlight grapheme数を加えた値で、末尾非包含として解釈できます。LSP UTF-16 code unitではありません。

### 49.1 line start計算

ASCII fast pathはbytesをoffsetまでenumerateしnewlineでline番号とstartを更新します。non-ASCII pathはchar_indicesでidxがoffset以上ならbreakし、newline scalarだけを見ます。offsetがchar内部でも前のcharまで走査してline startを返すが、その後safe getが失敗します。

### 49.2 CRLF

line_endはline feedを探すのでline_textにはその直前のcarriage returnが残る可能性があります。column/highlightがcarriage returnまで届くcaseやindicator表示を確認します。IO readerがCRLFを正規化するかは別ownerです。

#### 49.2.1 walkthrough 87: CRLF line

<!-- walkthrough -->
carriage returnとline feedを含む二行sourceのfirst line highlightで、line_textにcarriage returnが残るかを実測します。CLI出力へ制御文字が残るならrender policyを決めます。

### 49.3 tab width

prefix grapheme countはtabを一grapheme/一columnとして数え、terminal tab stop幅へ展開しません。indicatorのspace数と実表示位置がずれる可能性があります。pretty rendererのUnicodeWidthStrとも異なるpolicyです。

#### 49.3.1 walkthrough 88: tab prefix

<!-- walkthrough -->
tabの後にidentifierを置いてhighlightします。column_startは2になるがterminalではtabが複数cellへ進みます。diagnostic renderer側でtab expansionを行うか、span helperへtab policyを追加する必要があります。

### 49.4 wide glyphとindicator

columnはgrapheme countで、CJK/emojiのdisplay widthを使いません。prefixにwide graphemeがあるとindicator space数がterminal cell位置より小さいです。field commentはgrapheme単位と明記するため、display alignmentを別責務と理解します。

#### 49.4.1 walkthrough 89: wide prefix

<!-- walkthrough -->
wideな漢字一文字の後のASCIIをhighlightするとcolumn_startは2だが、monospace terminalで漢字が2cellsならASCIIは3cell目です。GraphemeIndexとDisplayColumnの差を示します。

### 49.5 zero-length range

highlight_graphemesが0でもmarker_len 1としてcaret相当を`~`一つで示します。column_endはcolumn_startということです。insertion point diagnosticに有用だが、range lengthとindicator lengthが一致しない例外です。

## 50. Width mapping data path

width moduleはcode内KANA_TABLE、includeされたwidth correction CSV、Unicode UCD EastAsianWidth dataを同時に使います。compile時に文字列として埋め込まれ、Lazyで初回利用時にparseされます。data更新はsource code diffだけでなくembedded file diffも説明対象です。

```mermaid
flowchart LR
  K["KANA_TABLE"] --> M["map grapheme"]
  E["EastAsianWidth data"] --> W["corrected width"]
  C["width_corrections.csv"] --> W
  M --> O["mapped String"]
  W --> S["WidthMapStats"]
```

### 50.1 WidthMode parse

FromStrはtrim後、`Narrow`、`Wide`、`EmojiCompat`のcase-sensitive exact labelだけを受けます。他はunit errorということです。user-facing diagnostic contextは持ちません。CSV parseはexpectするためlabel typoがpanicになります。

### 50.2 original_width

各input graphemeを`UnicodeWidthStr::width(...).max(1)`で加算します。control/combining only clusterも最低1ということです。corrected widthはNarrowならwidth、Wide/EmojiCompatならwidth_cjkを基礎にします。Ambiguous classをWide側で2とするpolicyが含まれます。

### 50.3 corrections_appliedの数え方

値mappingがCow::Ownedなら一回incrementし、EastAsian overrideでwidthが変わればさらに一回、curated sequence correctionがあればさらに一回増えます。同じgraphemeで複数incrementし得るため「変更されたgrapheme数」とは限りません。

#### 50.3.1 walkthrough 90: correction countの上限

<!-- walkthrough -->
値変換とwidth overrideの両方が適用されるgraphemeを探し、grapheme_count 1に対しcorrections_appliedが2以上になり得るか確認します。field名だけから割合を計算しません。

### 50.4 Cow storage pattern

map_graphemeがOwnedを返すとlocal storageへ入れ、その参照をiteration内でbufferへpushします。Borrowedならsource clusterを使います。storage variableはlifetimeをiteration末まで保ちます。

### 50.5 kana mark合成

wide_graphemeはlast_entryを保持し、halfwidth dakuten/handakutenに出会うと直前full kanaをbuffer.popしてvoiced文字へ置換します。`String::pop`は最後scalarを除くため、full kana一scalarを安全に戻します。対応のないmarkならspacing markへ変換します。

#### 50.5.1 walkthrough 91: mark単独

<!-- walkthrough -->
inputがhalfwidth dakutenだけならlast_entry Noneでfullwidth markへ変換されます。前に非kanaがあれば合成しません。grapheme segmentationがdakutenと前scalarをどうまとめるかも結果に影響します。

### 50.6 full→halfの展開

voiced full kanaはbase half kanaとhalfwidth mark二scalarへ展開します。buffer capacityは元byte lenだが出力byte数が増減し得ます。標準Stringが必要ならreallocateします。effectは最終buffer lenだけを記録します。

### 50.7 binary search comparator

EastAsian overrideのbinary_search_byはcodeがentry.startより小さいとGreater、大きいとLessを返します。rangesはstartでascending sortされるため、標準binary_search_byが期待するorderingとの整合をproperty testで確認する必要があります。代表testが通っても全range lookupを証明しません。

#### 50.7.1 walkthrough 92: UCD oracle

<!-- walkthrough -->
embedded rangesの各start/end/middle scalarでlookupを呼び、linear scan oracleと比較します。binary comparatorの向きとrange overlapを検査します。

## 51. Regex compile gateを分解する

### 51.1 `max_ast_nodes`の名称と実体

実装は`regex-syntax` HIRを反復走査してnodeを数えます。一つのmulti-byte literalは一nodeで、量指定や連接は別nodeを増やします。したがってfield名と測定単位が一致します。regex crate自身のsize/nest limitとは別のReml側budgetです。

#### 51.1.1 walkthrough 93: ASCIIと日本語pattern

<!-- walkthrough -->
ASCII一文字と日本語一文字が同じnode数になること、`a+`の量指定が追加nodeを持つことを示し、byte長をnode数へ誤用していないことを検査します。

### 51.2 literal escape後のsize

上限はescape前なのでmetacharacterが多いliteral patternはescape後sourceが長くなるが追加gateなしということです。RegexBuilder内部limitへ委譲します。外向きTooManyNodesとSyntax errorの分類が実resource原因を完全には表しません。

### 51.3 RegexHandle clone

regex crateのRegex cloneが内部compiled programをどう共有するかはdependency契約に依存します。derive Cloneを見てfull recompilationやdeep copyと推測しません。Reml wrapperはprivate fieldでcompile済みRegexを保持します。

## 52. Regex runを状態表で読む

runは`Result<RegexMatch, RegexError>`を返します。不正範囲は`InvalidRange`、正常no-matchはempty spans/capturesとremainder range、matchはcapture列とremainderを返します。範囲診断は`regex.range.invalid`として決定的に投影されます。

| input状態 | current結果 |
| --- | --- |
| start/end範囲外 | `InvalidRange` |
| start > end | `InvalidRange` |
| non-char boundary | `InvalidRange` |
| no match | empty capture、range全体remainder |
| match | first capture set、match後remainder |
| find_all=true | current pathでは未参照 |

### 52.1 optional capture

captures.iterはgroup 0を含み、optional group不成立ならspans/capture_valuesへNoneを同じ位置でpushします。二vectorはparallel arraysで、長さとindex対応がinvariantです。

#### 52.1.1 walkthrough 94: optional group

<!-- walkthrough -->
pattern `(a)?b`を`b`へ実行し、group0はSome、group1はNone、vector lengthsは2を確認します。None groupがvectorから省略されるわけではありません。

### 52.2 remainderの意味

全体match spanのendからrequested endまでで、match前prefixは含みません。名前だけでは「unconsumed全部」に見えるが、prefixを捨てます。parser-style incremental useではstart_atを適切に進める必要があります。

#### 52.2.1 walkthrough 95: prefixの消失

<!-- walkthrough -->
`xxabyy`で`ab`をmatchするとremainderは`yy`範囲、`xx`は別fieldに残りません。capture spanからprefixを再構成できるがAPIは直接返しません。

### 52.3 diagnostics field

RegexMatchにdiagnostics Vecがあるがrunは常に空ということです。runtime warning/timeout等を将来入れるslotであり、現在の成功経路にdiagnostic生成はないです。存在だけを「警告対応済み」と書きません。

### 52.4 panicとFFI

Rust callerならpanicをcatchできる場合があるが、C ABIを越えてunwindすると危険です。native wrapperはpanic sanitizerを使う必要があり、それでもinvalid byte boundaryを構造化RegexErrorへする方が望ましいです。V12 ABI境界との接続点です。

## 53. Regex diagnostic conversion

kindごとにstable-looking string codeを選び、domain regex、severity Error、notes/extensions/audit_metadata空でGuardDiagnosticを作ります。RegexErrorのkind自体はdiagnosticへ構造化extensionとして残らずcodeへ畳み込まれます。

### 53.1 Timeout variant

Timeout codeはあるがregex crate callへtimeout/scheduler/cancelを実装していません。CapabilityRequiredも同様です。error enumの将来予約と実行mechanismを区別します。

### 53.2 Syntax message

regex crateのerror文字列をそのままmessageへ使うためdependency versionで文言が変わり得ます。testはcode/domainをassertし、全文message goldenへ過剰依存しません。

### 53.3 Unsupported variants

UnsupportedUnicodeClassとUnsupportedFlagをcompileが明示生成しないため、regex crateがsyntax errorとして返す場合はRegexErrorKind::Syntaxになります。enum taxonomyとcurrent classifierのcoverageを別に表にします。

## 54. Templateのprogram representation

TemplateProgramがsource String一fieldなので、compile済みAST、placeholder table、escape context、source mapを持ちません。compileの唯一の構文gateはsubstring`{%`ということです。closing markerやinterpolation markerは解析しません。

### 54.1 false positive/negative

literal textとしてcontrol markerを表示したい場合も拒否します。escape syntaxはないです。逆に壊れたinterpolation markerは受理しliteral出力します。current laneはcontrol block unsupported marker filterと呼ぶ方が正確です。

#### 54.1.1 walkthrough 96: four templates

<!-- walkthrough -->
plain、interpolation風、control block風、unclosed interpolation風の四入力をcompile/renderし、結果を表にします。一般template parserの期待をtest oracleにしません。

### 54.2 context ownership

render_to_stringはpersistent Mapをvalueで受けるがunderscore引数として未使用ということです。Map構築costとownershipは発生し得るのにoutputへ影響しません。将来lookupを追加する際、duplicate policyやkey normalizationをV13 collection contractと合わせます。

### 54.3 source clone

renderはprogram.source.cloneなので毎回allocation/copyします。text effectには記録しません。大量render用途ではArc<str>やsink write、builderが候補だが、現在はsimple owned Stringを返します。

### 54.4 error code

ParseErrorもRenderFailureも`template.render.failure`ということです。parseとrenderを分けるstable code、phase extension、source spanがありません。real parser導入時のmigration pointです。

## 55. Pretty Docの意味論を手で評価する

### 55.1 Text

文字列をそのままoutputへpushし、text_widthだけcolumnへ加えます。Textにnewline文字が含まれてもDoc::Lineとして処理されず、column resetを行わない可能性があります。constructorは任意Stringを受けるため、Text内newline invariantを強制しません。

#### 55.1.1 walkthrough 97: Text内newline

<!-- walkthrough -->
改行を内包したTextをrenderし、outputは改行するがinternal columnが最後の行幅へresetされるかを追います。後続Groupのfits判定へ影響し得ます。Line variant使用をcaller contractにするか検討します。

### 55.2 Line

modeに関係なくnewlineし、frame.indent個spaceを出します。fitsではLineに出会うとtrueを返します。現在行だけに収まるかを見るため、hard line以降は評価不要という考え方です。

### 55.3 Softline

Flatでspace一つ、Breakでnewlineとindentということです。group外のroot modeはBreakなので単独Softlineはnewlineになります。名前から常にsoft spaceと考えません。

### 55.4 Nest

frame indentへsaturating_addします。非常に大きいusizeでもoverflowせずMAXへ飽和するが、実際にpush_indentで巨大allocationを試みるriskがあります。public `nest(i64)`はnegativeを0へ、正をusizeへするのでi64::MAXまで入ります。

#### 55.4.1 walkthrough 98: negative/huge indent

<!-- walkthrough -->
negativeは0として正常、巨大positiveはresource riskです。semantic normalizationとresource limitを別に設ける必要があります。

### 55.5 Concat stack order

LIFOでright後、left後にpushします。順序を逆にするとoutputが反転します。iterative rendererへ変更する際の典型的bug pointです。

### 55.6 Group trial clone

現在のpending stack全体とdoc subtreeをcloneしてfitsへ渡します。nested Groupが多いとallocation/clone costが増えます。Doc::Text Stringもcloneされるため、trialは軽いpointer walkではありません。

#### 55.6.1 walkthrough 99: deeply nested group

<!-- walkthrough -->
千段Group/Concatを構築しrender time/allocationを測ります。recursion stack overflowは避けてもcloneによる二次的costを評価します。

## 56. `fits`のdecision boundary

remainingが負ならfalseということです。Text幅を引き、LineまたはBreak Softlineに出会うとtrue、Flat Softlineは1引きます。Group encountered時はFlat frameとして展開します。これは「この行で次hard breakまで収まるか」を近似します。

### 56.1 Unicode width

`text_width`がUnicodeWidthStrをどう呼ぶかを確認します。改行/control/combiningの扱い、CJK ambiguous、emoji sequenceはspan/width moduleと一致しない可能性があります。formatter outputのline cell上限を厳密保証するなら統一WidthPolicyが必要です。

### 56.2 negative width

public renderはnegative widthを0にします。empty Text以外はGroupがbreakしやすいが、hard Textはwidthを超えてもtruncateしません。widthはlayout preferenceでありoutput size hard limitではありません。

#### 56.2.1 walkthrough 100: unbreakable token

<!-- walkthrough -->
100-cell Textをwidth10でrenderしてもそのまま100-cell出ります。formatterはtokenをsplitしません。hard limitと誤解しません。

## 57. CST preservation path

CstPrinterはnode leading trivia、children、trailing triviaの順ということです。child nodeは再帰、tokenはtext、trivia三kindは全てtextへします。source span、token kind、syntax semanticはlayout decisionに使いません。

### 57.1 concat_allの形

Vecをdrainしleft foldでConcat treeを作るため、多数childではleft-deep treeになります。iterative renderは対応できるがclone/fits costに形が影響します。balanced concatへの変更はoutput順を保ちながら性能を改善できます。

### 57.2 empty node

docs空ならempty Textになります。renderで空ということです。Noneやerrorではありません。empty CSTのroot testはこのpathを覆います。

### 57.3 formatterへの発展

canonical formattingにはtoken間spacing、line break candidate、nest/group挿入、comment attachmentが必要です。現行CSTのtriviaを全保持しつつruleを適用すると、元whitespaceとgenerated Softlineが二重になります。preserve modeとformat modeを分ける案があります。

## 58. Documentation extractorのscanner state

source.linesはline terminatorを落とします。doc blockのindentはtrim_startで失われ、doc prefix後一spaceだけstripします。複数spaceは残ります。連続block後、次のnonempty source lineを必ず一つconsumeするため、その行が対象宣言でなくても次scanから失われます。

### 58.1 adjacent doc blocks

最初block後の次lineが別commentやattributeなら一行consumeして名前なしDocItemを作り、その後scanが続きます。attributeの次のfnは新doc prefixでないため素通りし、nameが結び付きません。

#### 58.1.1 walkthrough 101: attribute付きfunction

<!-- walkthrough -->
doc comment、attribute、functionの順でextractします。candidateはattributeでnameなし、function lineは通常scanでskipされます。AST/CST接続が必要な例です。

### 58.2 prefix removal

prefix検査後にtrim_start_matchesを使うため、slashが多数続く行では複数のdoc prefix相当を除く可能性があります。通常のdoc comment grammarと差が出ります。exact strip_prefix一回の代替を検討します。

#### 58.2.1 walkthrough 102: six slash

<!-- walkthrough -->
slash六個から始まる行をstripし結果を確認します。source languageがこれをdoc commentとして許すか別仕様と照合します。

### 58.3 item name heuristic

trim後`fn `だけをstripし、opening parenthesisまたはwhitespaceまでをnameにします。generic functionではtype parameterをnameに含める可能性があります。qualified/method/operator等も完全には扱いません。

### 58.4 Resultが常にOk

extract signatureはResultだがcurrent implementationはErrを返しません。unclosed fenceも回復してexampleにします。将来strict modeを入れる余地だが、callerのerror handlingは現在dead branchです。

## 59. `parse_doc_lines`のfence machine

stateは`in_code: bool`だけということです。fence markerの数、backtick長、language、indentを追いません。trim_end後にfenceで始まればtoggleするので、code内で同じmarkerから始まるliteralを表しにくいです。closing fence種類がopeningと一致する必要もないです。

```mermaid
stateDiagram-v2
  [*] --> Prose
  Prose --> Code: fence start
  Code --> Prose: next fence
  Code --> Code: collect line
  Prose --> Prose: summary then body
  Code --> [*]: EOF stores unterminated example
```

### 59.1 blank first line

summary.is_emptyで判定するため、最初のdoc lineが空だとsummaryへ空を入れ、次の非empty lineでもまだis_emptyなのでsummaryになります。複数空行のbody位置が直感とずれる可能性があります。

### 59.2 examplesとrender

extractはexamplesを保存するがMarkdown/HTML rendererは無視します。doctestだけが読みます。文書出力にcode例が載らないため、「抽出できる」と「renderされる」を分けます。

#### 59.2.1 walkthrough 103: example消失

<!-- walkthrough -->
code fence付きDocPageをMarkdown/HTML化し、example codeがoutputにないことを確認します。仕様が表示を要求するならrenderer変更が必要です。

## 60. Documentation global state

DOC_DIAGNOSTICSとDOC_AUDIT_EVENTSはstatic Mutex<Vec>で、lock poison時recordは黙って落ち、takeはunwrap_or_defaultで空を返します。観測失敗で主doctest結果を変えないfail-open方針です。

### 60.1 timestamp fallback

audit timestampはUTC nowをRFC3339 formatし、失敗なら1970 epoch stringへfallbackします。timestamp format failureとdoctest resultを混同しないが、fallbackを示すmetadataはないです。

### 60.2 event kind

metadataにevent kind、doctest result、example countを入れ、AuditEnvelope/Eventへします。capability等はNoneということです。実compiler executionを追加するならengine/capability/timeoutを拡張します。

### 60.3 parallel ownership

Mutexでpush順はlock acquisition順になるが、request IDがありません。takeは全eventを一括消費します。testをparallel実行すると他test eventが混ざる可能性があり、root testが件数を厳密assertしない理由になり得ます。

#### 60.3.1 walkthrough 104: 二thread doctest

<!-- walkthrough -->
二threadでsuccess/failureを同時実行し、片方がtakeします。両eventを取る可能性を示します。per-request handleやthread-localとの比較材料にします。

### 60.4 markerのsubstring semantics

example内のcomment、string literal、説明文でもfailure marker substringがあれば失敗します。expected failure directiveのparserではありません。case-sensitiveです。

#### 60.4.1 walkthrough 105: string literal marker

<!-- walkthrough -->
exampleがfailure markerを文字列literalとして含むだけでも失敗します。実行結果ではなくtext marker検査だと明示します。

## 61. テストをmoduleごとの契約として読む

test数は品質の一指標だが、入力空間とassertionを読まなければ保証範囲になりません。text suiteの各testは短く、代表値を明確に固定します。その代わり、全Unicode scalar、全boundary、全locale、全dataset rowを網羅するわけではありません。ここでは既存testを、setup、operation、assertion、未保証へ分解します。

### 61.1 String effect tests

`from_str_records_mem_effects`は旧effectをtakeしてclearし、4-byte ASCIIをfrom_sliceし、mem flagとmem_bytes 4をassertします。constructorの一経路を正確に固定します。empty stringがeffectなしになること、multi-byteでbyte数を使うこと、Clone/push_strは覆いません。

`into_bytes_records_transfer`はfrom_sliceで生じたmem effectをclearしてからinto_bytesし、transfer flagだけを見ます。Bytes value、mem flag不在、失敗不能contractは別testではありません。

#### 61.1.1 walkthrough 106: test前clearの意味

<!-- walkthrough -->
前testまたはsetupのfrom_slice effectを残すとassertが偽陽性になります。thread-local testはoperation直前clearと直後takeを一組にします。

### 61.2 Str test

`to_bytes_records_mem_effects_once`は3-byte ASCIIでmem_bytes 3をassertし、internal untracked constructorが二重加算しないことを守ります。borrowed/owned Cow両variantの値とcopy cost差は直接比較しません。

### 61.3 Bytes tests

from_slice/sliceはcopy byte数、from_vecはtransfer、Strict invalidはkind/offset、Lenient invalidはraw byte保持を固定します。slice testはASCIIなのでscalar途中sliceのvalidity deferred contractを示しません。decode_utf8/into_utf8 success/failure roundtrip testを追加できます。

#### 61.3.1 walkthrough 107: Bytes property

<!-- walkthrough -->
任意Vecに対しStrict成功なら標準from_utf8成功、Strict失敗offsetは標準valid_up_toと同じ、Lenientは元Vecとbyte equalityを保つというpropertyを定義します。

### 61.4 Builder tests

三pushでmem_bytes 6、finishでpointer reuse/transferを確認します。pointer equalityはtest自体がprivate bufferへaccessできるmodule内だから可能で、public consumer contractとして型から分かりません。invalid push_bytes、reserve account、empty finish、huge capacity failureは未保証です。

### 61.5 Scalar tests

ASCII Aのvalid caseとsurrogate start 0xD800のinvalid caseを覆います。最大scalar 0x10FFFF、surrogate end 0xDFFF、範囲外0x110000、emoji conversionをmatrixに加えると境界が明確になります。

#### 61.5.1 walkthrough 108: scalar boundary table

<!-- walkthrough -->
0、D7FF、D800、DFFF、E000、10FFFF、110000を入力し、Rust char oracleと一致させます。format messageのU+桁表示も確認します。

### 61.6 Compare tests

NFDとNFCを両functionでfalseとassertします。valid UTF-8上でeq_bytesとeq_codepointのboolが同じという現状を示すが、それを意図したAPI差のなさとして承認するか、将来codepoint normalizationを入れるかは別判断です。

### 61.7 Normalizeのtest gap

module内に明示`#[cfg(test)]`が見当たらず、String doc testや他moduleから間接的にNFC例を通します。四form、fast path effect、compatibility exampleをfocused unitで固定するとdependency updateを検出しやすいです。

### 61.8 Case tests

既定の大小文字変換、トルコ語の点付きI、未対応ロケール、完全な Case Folding を検査します。共有変換表の試験では単語末尾のギリシャ語シグマも確認します。

#### 61.8.1 walkthrough 109: differential case test

<!-- walkthrough -->
大小文字変換の検証は同じUnicode版の参照実装と照合します。トルコ語の写像と完全な Case Folding は、それぞれの期待値を使って照合します。

### 61.9 Locale tests

canonicalize、empty/invalid language、planned localeを覆います。scope Case/Width全table、fallback message、doubled separator、unknown but syntactically valid localeをmatrix化できます。

### 61.10 Identifier tests

非NFC、bidi control、normal Unicode、locale precheck順を固定します。全forbidden range endpoint、各control、non-ASCII prefix offset、許可される隣接controlを追加すればrange typoを検出できます。

#### 61.10.1 walkthrough 110: range endpoint test

<!-- walkthrough -->
各FORBIDDEN_BIDI_RANGESのstart/end、その直前/直後を生成します。禁止集合と実functionの一致をassertし、offsetはUTF-8 byte oracleで計算します。

## 62. Grapheme testsを統計とcacheへ分解する

### 62.1 script mix/direction

`かなA🙂ا`の5 cluster、primary Kana、mix>0、rtl>0をassertします。ratio exact値、tie、Hebrew、emptyを固定しません。range heuristic変更時に代表分類のregressionを捕捉します。

### 62.2 double-ended iterator

front/backからclusterを取ることでGraphemeSeq iterがDoubleEndedで順序を守ることを示します。IntoIteratorのowned/borrowed variantやoffset relationは別です。

### 62.3 audit effect

effectsとaudit metadataを事前clearし、log_grapheme_stats後にaudit flagとJSON fieldsを確認します。takeの消費性、二event merge、別thread isolationは未確認です。

### 62.4 word/sentence boundaries

Unicode segmentation crateの代表入力をcollectして期待列と比較します。自然言語の正解全般を保証せず、dependency versionにより標準boundaryが変わる可能性があります。

#### 62.4.1 walkthrough 111: cache value law

<!-- walkthrough -->
clear後miss sequenceとhit sequenceのclusters、offsets、total width、stats semantic fieldsを比較し、cache metricだけが違うことをassertします。

### 62.5 cache version mismatch test

private generation/versionへtest moduleからaccessできるなら、旧version entryを注入しrebuild/eviction metricを確認します。現行public APIだけではversion mismatchを作れないため、未到達branchになりやすいです。

### 62.6 cache collision test

DefaultHasher collisionを直接生成する代わりに、cache key strategyをtrait/helperへ分けtest fake hashを注入します。content equality checkを追加すればcollisionでも正しいmiss/rebuildになります。

### 62.7 concurrency test

同じtextと異なるtextをmany threadsでsegmentし、value lawとpanic/deadlock不在を確認します。test helper clearを並行中に呼ぶraceもbehaviorを決めます。Mutex poison recoveryのfail-open pathはcatch_unwind付き注入が必要です。

## 63. Search・span・width tests

### 63.1 search代表test

literal byte index6、emoji sequenceのgrapheme index1、emoji全置換をassertします。empty、overlap、internal combining match、pattern item不正、normalization差を追加すると単位contractが見えます。

#### 63.1.1 walkthrough 112: metamorphic search

<!-- walkthrough -->
GraphemeSeq patternが見つかった場合、返るgrapheme indexをbyte_offset_atへ変換した値がfindのByteIndexと一致する、というlawをwell-formed patternに限定して検査します。

### 63.2 span tests

日本語identifierとemoji ZWJでcolumnをgrapheme countとしてassertします。非-boundary None、range outside clamp、multi-line、empty、tab、wide prefix、CRLFを追加するとdisplay policyが明確になります。

### 63.3 width tests

ASCII wide/narrow、half/full kana、emoji correctionを覆います。全KANA_TABLE entry roundtrip、UCD range lookup、correction CSV全row、unchanged path effect、corrections_applied semanticsは別testが必要です。

#### 63.3.1 walkthrough 113: data-driven kana test

<!-- walkthrough -->
private KANA_TABLEの各base/voiced/semi-voicedについてwide/narrowを往復します。不可逆が意図的なentryは理由付き例外にします。

### 63.4 width dataset integrity

parseにexpectがあるため、unitでLazyを強制初期化し全rangeがascending/non-overlap、widthが妥当、CSV sequence/mode/valueがparse可能とassertします。production初回panicをCIへ前倒しします。

## 64. Regex・template・pretty tests

### 64.1 regex root

basic pattern、is_match、run capture value/spanを確認します。default rangeとgroup0だけです。literal option、max limit、optional group、no match remainder、range rebaseを追加します。

### 64.2 syntax diagnostic

unclosed parenthesisをcompileしてdiagnostic code/domainをassertします。dependency messageをassertしないのでversion耐性があります。TooManyNodes等の各kind→code mappingはtable testが適します。

#### 64.2.1 walkthrough 114: boundary panic regression

<!-- walkthrough -->
修正前はcatch_unwindでpanicを再現するknown-failure test、修正後はResult/errorをassertするregressionへ変えます。通常suiteをpanicさせないよう隔離します。

### 64.3 template root

plain literal compile/renderとcontrol block拒否diagnosticを確認します。context interpolationを期待しないcurrent contractを明示するtest名が重要です。将来実装時は旧test期待を更新するversioning判断が必要になります。

### 64.4 pretty root

Groupがwide widthでflatになる代表caseとextension lane exportを確認します。narrow breakはdoc exampleで示されてもunit assertionを増やせます。hard Line、nested Group、negative width、wide glyph、Text内newline、CST trivia roundtripを別にします。

#### 64.4.1 walkthrough 115: layout goldenの粒度

<!-- walkthrough -->
output全文goldenに加え、各行display width、token順、comment保持をpropertyとしてassertします。whitespace変更の意図をレビューしやすくします。

## 65. Documentation testを実行契約へ近づける

既存一件はdoc blockからitemを抽出しMarkdownにsummary、HTMLにsectionがあり、markerなしrunがOkであることを確認します。機能rootとして有用だが、DocError/diagnostic/auditのfailureを通りません。

### 65.1 extractor matrix

private helperを含むunitなら、indent、multiple block、empty summary、pub fn、attribute、generic、unclosed fence、examples数を直接assertできます。public behaviorを固定するものとheuristic implementation detailを分けます。

### 65.2 render escape

HTML five characters、body newline、empty title/name、example omissionをtestします。Markdownはformat自体をほとんど足さないため、期待するoutput仕様を先に決めます。

### 65.3 failure marker

markerをcode line、comment、string literal、case variationへ置き、substring/case-sensitive contractを示します。diagnostic code/kind、audit result/count、take二回目空をassertします。

### 65.4 global test isolation

各test開始時にtakeしてbuffer clearし、終了時も回収します。parallel test interferenceを避けるにはserial guardまたはrequest IDが必要ということです。Mutexだけではlogical isolationになりません。

#### 65.4.1 walkthrough 116: exact event assertionの前提

<!-- walkthrough -->
他test eventをclearせずevents len==1をassertするとflakyになり得ます。process-global stateを持つtestはownership protocolをfixtureにします。

## 66. Mutation testで分岐の強さを測る

line coverageだけでは、assertが分岐条件を本当に固定するか分かりません。mutation testは比較演算子、effect call、offset rebasing、mode branch等を意図的に変え、testが落ちるかを見ます。

### 66.1 候補mutation

- Strictの`==`を`!=`へ。
- Bytes sliceのstart>end check削除。
- identifier `is_nfc`反転。
- forbidden range endpointをexclusiveへ。
- Turkish I mapping一行削除。
- Grapheme primaryの`>`を`>=`へ。
- cache version check常時true。
- search byte_offset conversionをindex直返し。
- regex spanへstart加算を削除。
- pretty Concat push順を逆転。
- HTML escapeのampersand branch削除。

#### 66.1.1 walkthrough 117: 生存mutation

<!-- walkthrough -->
mutationがtest suiteを通ったら即bugとは限らないが、contractの未検証部分を示します。重要不変条件ならfocused testを追加し、heuristicなら未固定として文書化します。

## 67. Property testのgenerator設計

Unicode property testは任意bytesと任意valid strを分けます。任意bytesはdecode failureを含み、任意strはRustがvalid UTF-8を保証します。grapheme cluster generatorを自作せず、valid strをsegmentして境界を得るとoracle循環に注意します。

### 67.1 roundtrip properties

- valid String→Bytes→Stringは値を保つ。
- Scalar→char→u32は元値を保つ。
- normalizeを同じformで二回行うと値が同じ。
- case transform後もvalid UTF-8。
- Grapheme clusters連結は元strになる。
- offsetsで切った各clusterはsegmentation結果と同じ。
- wide→narrowは定義済subsetで元へ戻る。

### 67.2 failure properties

- invalid Strict BytesはpanicせずError。
- span_highlightは任意offsetでpanicしない。
- regex runは現状任意offset propertyを満たさずknown boundaryを露呈する。
- Doc extract/renderは任意sourceでpanicしないことを目指せる。

#### 67.2.1 walkthrough 118: shrink

<!-- walkthrough -->
regex boundary failureはmulti-byte一scalarと内部offsetまでshrinkできます。巨大random textのまま残さず、最小反例をtraceへ保存します。

## 68. Dataset update test

Unicode dataはversioned dependencyです。更新時にはsource codeが変わらなくてもsegmentation、width、case、normalization結果が変わり得ます。versionをmetadataに出すだけでなく、update手順とgolden差のreviewが必要です。

### 68.1 version inventory

unicode-segmentationのUNICODE_VERSION、normalization crate version、EastAsianWidth filename 15.1.0、width correction CSVの独自version有無を一覧にします。複数versionが混在すると一つの「Unicode version」で全挙動を表せません。

### 68.2 golden selection

全UCDをgoldenへ複製せず、boundary/range edge、既知言語、emoji sequence、security controlを代表fixtureにします。external conformance suiteを利用できるならlicense/sizeを確認して別evidenceにします。

#### 68.2.1 walkthrough 119: version bump review

<!-- walkthrough -->
dependency update前後でgrapheme/width/normalize/caseの差分を分類します。標準更新、bug fix、Reml heuristic差、unexpected regressionを分けます。

## 69. 性能試験を意味論から分ける

### 69.1 allocation

String/Bytes clone、from_slice、builder finish、normalize unchanged/changed、case unchanged/changed、replace、width、template render、Doc cloneをbenchmarkします。effect mem_bytesではなくallocator計測を別に使います。

### 69.2 asymptotic workload

GraphemeSeq pattern O(nm)、left-deep Doc with nested Group、unbounded cache、long doc line scan、regex compile上限を測ります。平均的短文だけでworst-caseを隠しません。

### 69.3 concurrency

grapheme cache global Mutexとdoc global buffersをmany threadsでstressします。throughputだけでなくvalue correctness、deadlock、poison、event attributionを見ます。

### 69.4 resource limits

TextBuilder capacity、pretty width/indent、doc source/example count、template source、grapheme cache entries、width dataset parseには統一budgetがありません。untrusted input境界でどこにlimitを置くか決めます。

#### 69.4.1 walkthrough 120: benchmarkを契約化しない

<!-- walkthrough -->
一machineのmicrosecond値をsemantic testへ入れず、回帰thresholdと環境をevidenceへ記録します。計算量/retentionの構造的説明を本文に残します。

## 70. compiled routeの検証階層

Rust unit testはowner functionを直接呼びます。Reml programから同じAPIへ着くにはfrontend stdlib surface、type/effect、MIR call、backend route、runtime/native symbol、ABI value conversionが必要です。text facadeのRust exportはその一層だけです。

```mermaid
flowchart LR
  S["Reml source"] --> F["surface/typecheck"]
  F --> M["MIR canonical call"]
  M --> B["backend route"]
  B --> N["native/Rust bridge"]
  N --> T["text owner"]
  T --> O["value/effect/diagnostic"]
```

### 70.1 route testの入力

ASCIIだけではbyte/grapheme/allocator問題が出ないです。NFD/NFC、Turkish I、emoji ZWJ、invalid range、regex syntax、width kana、doc failureを層別に選びます。invalid raw BytesをReml surfaceが構築できるかも確認します。

### 70.2 ABI ownership

owned Stringをnativeへ渡す際、pointer/len、allocator、drop callback、UTF-8 validationを決めます。Rust text String layoutをCへ公開しません。V12のchecked ABI decoderと後続native巻へ接続します。

### 70.3 walkthrough 121: semantics pass / route fail

<!-- walkthrough -->
Rust `to_casefold` testがpassしてもbackend symbol未接続ならcompiled programは失敗します。二軸でjudgmentし、route未確認をsemantic failureにもしません。

## 71. 保守ケースA: regexの非境界panicをerrorへ変える

最初に公開signatureを変えられるか判断します。現在`run`はRegexMatchを直接返すため、構造化RegexErrorを返すなら`Result<RegexMatch,RegexError>`への破壊的変更になります。互換wrapperを残しdiagnostics入りRegexMatchを返す案もあるが、panic相当の失敗と正常no-matchが同じ型へ混ざります。

### 71.1 validation order

start/endのlen clamp、start>end、char boundaryをどの順で判定するか決めます。範囲外値をclampしてboundaryになれば受理する現行behaviorを保つか、元値がrange外ならInvalidRangeとするかで互換性が変わります。start>endをempty no-matchにするかerrorにするかも明示します。

### 71.2 error taxonomy

RegexErrorKindにInvalidRangeがありません。UnsupportedFlag等を流用せず追加し、diagnostic code `regex.range.invalid`等を設けます。start/end/lenをextensionsへ入れればdebugしやすいが、source text自体をauditへ漏らしません。

### 71.3 capture invariants

validation後のvalid sliceでは既存capture rebasingを維持します。start/endがchar boundaryでもgrapheme boundaryでないcaseは許すか決めます。regex crateはscalar境界のvalid str sliceとして動くが、UI spanはcluster内部になり得ます。

#### 71.3.1 walkthrough 122: 受入matrix

<!-- walkthrough -->
ASCII valid、multi-byte valid boundary、scalar内部、start>end、end>len、empty、grapheme内部scalar boundaryの七caseを表にし、panic 0、期待error/no-match、capture offsetをassertします。

### 71.4 downstream更新

extension lane re-export、canonical surface、FFI wrapper、callerのunwrap、test、diagnostic catalog、既知observation SCC2-O-correctness-0006の状態を更新します。Rust unitだけ直してcloseしません。

## 72. 保守ケースB: TextEffectをrequest scopedにする

thread-localをrequest-scoped collectorへ変える目的は、async task移動、nested take、複数consumer競合を解消することです。最も明示的なのはcontext/observerを引数へ渡すことだが、全text APIへparameterが広がります。task-local storage、RAII scope、Observed<T> returnという代替があります。

### 72.1 RAII scope案

scope開始時に旧slotをstackへ退避し、新EffectSet/queueを開始します。drop時に結果を親へmergeするか、handleからtakeします。panic時にもdropされます。nested scopeとreentrancyを扱えるが、thread移動はできません。

### 72.2 explicit context案

`TextContext { effects, audit, policy }`を`&mut`で渡せばowner明確だが、pureに見えるcompare/searchまでcontextが必要か選別します。contextなしconvenience APIを残すと二経路の観測差が生まれます。

### 72.3 compatibility

既存`take_text_effects_snapshot`をdeprecated facadeとして残し、新context経路へ移行します。内部untracked constructorの役割もcontext二重記録防止へ変わります。collectorとのunion ruleを文書化します。

#### 72.3.1 walkthrough 123: nested operation acceptance

<!-- walkthrough -->
outer String conversion中にinner grapheme statsを実行し、inner scopeは自分のauditを得て、outer scopeはpolicy通り子effectを含みます。二回takeによる消失がないことをtestします。

## 73. 保守ケースC: grapheme cacheへ上限を入れる

上限はentry数、offset総byte、原文byte、LRU memoryのどれかで定義できます。短文一万件と巨大文十件はentry数だけではresourceが違います。offset VecのcapacityとArc clone中のlive entryを数える必要があります。

### 73.1 eviction policy

LRUはhitごとにorder更新が必要でlock write contentionを増やします。FIFO/generation-basedは単純だがhot entryを落とし得ます。bounded random evictionもあります。cacheはsemantic resultへ影響しないことが第一不変条件です。

### 73.2 Arcとeviction

HashMapからentryを消しても既存GraphemeSeqがArc offsetsを保持していればmemoryは解放されません。evictionは新lookupから外すだけで、即時free保証ではありません。metricはevicted entryとactually freed bytesを区別します。

### 73.3 key correctness

上限変更と同時にhash collision完全照合を入れるならdiffが大きくなります。まずkeyをArc<[u8]>またはowned Stringへし、memory accountにkey bytesを含めます。security-sensitive adversarial inputならhasher choiceも検討します。

#### 73.3.1 walkthrough 124: cache equivalence

<!-- walkthrough -->
capacity 0、1、largeで同じinput列をsegmentし、cluster/offset/stats semantic値が同一、hit/miss/evictionだけが違うことをproperty testします。

## 74. 保守ケースD: identifier security profileを拡張する

confusable/mixed-script/default-ignorableを追加する場合、prepare_identifier一関数へboolを積むよりProfile/Policy型を導入します。compiler identifier、user label、domain名では許容規則が違います。strict一択にすると既存source compatibilityへ影響します。

### 74.1 validationとnormalization

現行は非NFCを拒否します。UTS #39風skeletonを作るならNFKD/casefold等の内部変換を行うが、返すcanonical identifierと警告用skeletonを分けます。原文、NFC key、confusable skeletonの三値が必要になり得ます。

### 74.2 script mixing

GraphemeStatsの6 bucket heuristicをsecurity判定へ再利用してはいけません。Unicode Script/Script_Extensions property、Common/Inherited、allowed combinationsを用います。Unicode data versionをpolicy結果へ記録します。

### 74.3 diagnostic

InvalidIdentifier一kind/U1099では理由が粗いです。forbidden bidi、non-NFC、confusable、mixed scriptをsubcode/extensionで分け、source byte spanとfix suggestionを出します。visible textへcontrolをそのまま埋め込まないescapeも必要です。

#### 74.3.1 walkthrough 125: compatibility rollout

<!-- walkthrough -->
既存corpusをaudit-only modeで走らせ、warning件数、false positive、module/APIを調査します。次にnew code error、legacy warning等のstage rolloutを設計します。

## 75. 保守ケースE: width policyを統一する

spanはgrapheme count、prettyはUnicodeWidthStr、width moduleはUCD/correctionを使います。CLI diagnosticとformatterでcaret/line widthがずれる根本原因は複数policyです。`DisplayWidthPolicy`を共通ownerにし、ambiguous width、emoji、tab、control、minimum widthをparameter化する案があります。

### 75.1 environment

terminal locale/fontでambiguous/emoji widthは変わります。完全に正しい一値ではなく、Narrow/Wide/EmojiCompat profileをconsumerが選びます。LSPはUTF-16 positionでありdisplay widthとは別なので共通化しません。

### 75.2 source mapping

widthを数えるだけでなく、byte offset→display column mappingが必要です。graphemeごとのstart/endとwidth prefix sumを作ればspan indicatorへ使えます。tabはcurrent columnに依存するため単純prefix sumではなくtab stop計算が要ります。

#### 75.2.1 walkthrough 126: unified indicator

<!-- walkthrough -->
tab、漢字、emoji ZWJ、combining markを含むlineでbyte spanからdisplay columnへ変換し、rendererと同じpolicyでindicatorを作ります。grapheme column fieldは別名で残します。

## 76. 保守ケースF: real template engineへ進む

最初にsyntax scopeを限定します。interpolationだけ、filter、control block、include/macroの順に段階化できます。現行`{%`拒否を外すだけではparseせず危険です。

### 76.1 ASTとsource span

TemplateProgramにLiteral/Interpolation等のnodeとbyte spanを持ちます。UTF-8 boundaryはparserが保証し、diagnosticはtemplate source相対Spanを持ちます。context keyはtext normalization/case policyを明示します。

### 76.2 escaping

HTML、shell、JSON等のcontextでescape規則が違います。render_to_stringがplain textだけならautoescapeしないことを明記し、HTML rendererは別typed sinkにします。filter registryが安全性labelを持つ案もあります。

### 76.3 resource/capability

includeやuser filterはIO/compute/capabilityを必要とします。recursion、output byte、loop iteration、timeoutへbudgetを設けます。TemplateErrorにphase/span/sourceを追加します。

#### 76.3.1 walkthrough 127: interpolation MVP

<!-- walkthrough -->
literalと一つのkey lookupだけを実装し、missing key、unclosed marker、empty key、Unicode key、output sizeをtestします。control blockは引き続き構造化unsupported errorにします。

## 77. 保守ケースG: canonical formatterへ進む

CstPrinterのsource-preserving contractを別modeとして残し、FormatPrinterはsyntax node kindからDocを構築します。comments/trivia attachmentはtoken間positionとline relationを保持します。format後parse treeのsemantic equivalenceを検証します。

### 77.1 idempotence

`format(format(source)) == format(source)`は主要lawです。ただしparser recovery、不完全source、line ending、final newlineをpolicy化します。CST roundtripとAST semantic equalityを両方見ます。

### 77.2 width

unbreakable tokenはwidth超過を許します。string literalやcommentをsplitするかは言語仕様へ影響します。Group/Nest ruleをsyntax constructごとにgolden化します。

### 77.3 performance

left-deep ConcatとGroup stack cloneを改善し、Doc TextをArc/borrowedへする案があります。source lifetimeをDocへ持つとformatter pipelineの所有権が複雑になります。

#### 77.3.1 walkthrough 128: let expression format

<!-- walkthrough -->
短いletは一行、width不足ならassignment RHSをnestして改行します。comment前後、Unicode identifier、long unbreakable literalを含むgoldenを作ります。

## 78. 保守ケースH: real doctest runner

documentation toolはruntime内heuristicから、compiler/toolingを呼ぶorchestratorへ責務を移す可能性が高いです。runtimeがfrontendへ依存するとcrate cycle/肥大化を起こすため、DocPage DTOとrunner traitを分離します。

### 78.1 example metadata

language tag、source byte span、item path、attributes、expected outcome、hidden setup linesを保存します。現在parse_doc_linesがlanguage tagを捨てるためdata modelから拡張します。

### 78.2 execution stages

extract→classify language→wrapper→parse→typecheck→execute→compare→diagnostic/audit→cleanupということです。engineはinterpreter/native/Wasmから選び、capabilityはdefault denyということです。timeoutとoutput budgetを必須にします。

```mermaid
flowchart LR
  E["Doc example + span"] --> W["wrapper"]
  W --> P["parse/typecheck"]
  P --> R["sandboxed run"]
  R --> C["expected result compare"]
  C --> D["diagnostic + audit"]
  D --> X["cleanup"]
```

### 78.3 expected failure

単なるsubstring markerでなく、compile_fail、should_panic、expected diagnostic code等を構造化attributeにします。source内literalとの誤検出を防ぎます。既存markerをcompatibility aliasとしていつまで保つか決めます。

### 78.4 isolation

global Vecではなくrun IDごとのResult bundleを返します。audit sinkへもrun/item/example IDを付けます。parallel実行でevent attributionを保ちます。

#### 78.4.1 walkthrough 129: parse failure example

<!-- walkthrough -->
壊れた例のfile-relative spanをDoc source spanへmapし、U-code diagnosticを文書行へ表示します。wrapper挿入行によるoffsetを補正します。

## 79. 保守ケースI: Unicode dependencyを更新する

Cargo dependencyとembedded UCD fileのversionを同時に監査します。unicode-segmentationだけ更新しEastAsianWidth 15.1を残すことは可能だが、metadataの単一`unicode_version`が何を表すか曖昧になります。

### 79.1 update inventory

normalization、segmentation、width、regex Unicode classes、Rust std char mappingのdata source/versionを記録します。runtime binaryが複数versionのsemanticsを持つことを許すか、release単位で揃えるか決めます。

### 79.2 compatibility classification

新emoji sequenceのgrapheme count変更、width変更、identifier normalization、case mapping、regex class membershipを分類します。serialization/cache version、golden、display snapshotへ影響します。

### 79.3 cache invalidation

Grapheme cache versionはcompileされたUNICODE_VERSIONを含むのでprocess restart/build updateで新cache entryになります。cacheはmemory onlyのためdisk migrationはないです。将来persistent cacheにするならversion keyが必須です。

#### 79.3.1 walkthrough 130: release note evidence

<!-- walkthrough -->
変更した代表scalar/sequenceと旧新結果、影響API、意図、testを一覧化します。「Unicode更新」の一語でbehavior差を隠しません。

## 80. 保守ケースJ: error taxonomyを拡張する

UnicodeErrorのU1099集中、Templateの同code、Regex future variant未到達を整理します。ただvariantを増やすだけではdiagnostic/serialization/FFI/caller matchが壊れます。stable discriminantを外へ出しているか確認します。

### 80.1 layered errors

低層kindはInvalidUtf8等、domain contextはidentifier/normalize/stream、presentation codeはU1001等です。一enumへ全contextを足すより、source errorとoperation contextを分ける案があります。

### 80.2 source chain

IoErrorだけでなくRegex/Template/Parse等をgeneric sourceにするならtrait objectはCloneを難しくします。enum source、Arc error、diagnostic snapshotのいずれかを選びます。

### 80.3 FFI

C ABIへerrorを出す場合、Rust enum layoutを直接公開せずstable code/message/metadata handleにします。native callerがoffset単位を知る必要があります。

#### 80.3.1 walkthrough 131: InvalidRange追加

<!-- walkthrough -->
regex range errorを追加し、Rust enum、diagnostic code、JSON、native status、tests、docs、known observationを一緒に更新します。

## 81. コードレビューの観点

### 81.1 単位

変数名`index`、`len`、`width`だけでなくbyte/scalar/grapheme/display/UTF16を明示します。usize alias間の代入を重点的に見ます。start/endはinclusive/exclusiveを確認します。

### 81.2 ownership

to/into、Cow borrowed/owned、Clone、Arc cache、global buffer、builder consumeを追います。値成功だけでcopy/retentionを判断しません。

### 81.3 validation

raw Bytes→UTF-8、u32→Scalar、locale syntax→support、identifier NFC/bidi、regex range、doc markerのどこで何を検証するかということです。clampがvalidationを置き換えていないかを見ます。

### 81.4 observation

effect、audit、diagnostic、stats、global/TLS scope、take/reset、failure時記録を確認します。主値と観測のatomicityを問います。

### 81.5 data/version

external crate、include data、cache version、diagnostic schema、audit keysを確認します。source fileだけのdiffで完結しません。

#### 81.5.1 walkthrough 132: review commentの根拠

<!-- walkthrough -->
「Unicodeに弱い」ではなく、「regex runはlen clamp後にis_char_boundaryを検査せずdirect sliceするためstart=multi-byte内部でpanic」とpath/symbol/input/結果を示します。

## 82. 運用診断playbook

### 82.1 panic

backtraceでregex direct slice、width dataset expect、pretty huge indent、cache lock poison originを分類します。input-derivedかrepository data/config-derivedかを分けます。

### 82.2 memory growth

grapheme cache entry、String/Bytes clone、builder reserve、Doc Group clone、template render clone、global audit buffersを調べます。effect mem_bytesだけをheap truthにしません。

### 82.3 wrong column

byte/grapheme/display/UTF16、tab、wide glyph、CRLFを確認します。span helperとLSP converterを取り違えません。

### 82.4 wrong equality/search

normalization form、casefold/locale、literal vs GraphemeSeq、cluster internal match、original→transformed span mappingを調べます。

### 82.5 missing audit

thread、take順、queue merge、lock poison、global vs TLS、feature aliasを調べます。operation成功とobserver drainを別traceにします。

### 82.6 flaky doc test

global buffers、parallel execution、timestamp、marker substring、test前clearを調べます。current marker validatorがcompiler nondeterminismを持つと誤診しません。

#### 82.6.1 walkthrough 133: incident record

<!-- walkthrough -->
症状、最小input、index単位、thread/request、feature、Unicode/data version、source owner、test result、未確認境界を一枚に残します。

## 83. 横断実例1: source identifierを受け入れる

入力はUTF-8 bytesとしてreaderから来ると仮定します。Bytesはraw payloadを所有し、Strict decodeでStrへします。次にprepare_identifierがlocale support、NFC、bidi controlを検査し、成功時にowned text Stringを作ります。symbol tableへ入れる前にfrontend側のidentifier文字規則とreserved word検査が続きます。

### 83.1 normal ASCII

ASCIIはUTF-8/NFCでbidi controlなしということです。from_bytesの所有移動、prepare_identifierのcopyにより少なくとも二つのrepresentationを通ります。zero-copyを求めるならidentifier keyのownerを見直す必要があります。

### 83.2 NFD input

decodeは成功するがprepare_identifierはInvalidIdentifier、phase lexを返します。diagnostic converterはdomain parser、code U1099、kind extension invalid_identifierを作ります。自動normalizeしません。

### 83.3 bidi input

NFCでもforbidden controlがあればbyte offset付きerrorということです。spanをfile absoluteへ合わせるにはpayload baseを加味します。controlをmessageにvisible form U+XXXXで出すのは安全な選択です。

### 83.4 unsupported locale

文字列を見る前にUnsupportedLocaleとなります。fallback提案を表示できるが自動変換はしません。複数errorの優先順位はlocale→NFC→bidiです。

#### 83.4.1 walkthrough 134: failure priority matrix

<!-- walkthrough -->
planned locale、非NFC、bidiを組み合わせた8入力を作り、最初のerror kind/phase/offsetを表にします。validation順変更がdiagnostic compatibilityに与える影響を理解します。

## 84. 横断実例2: Unicode-aware検索とhighlight

原文Str、TextPattern、search結果、span_highlightを繋ぎます。literal findはByteIndexを返すためhighlightへ直接渡せます。ただしpattern match endもbyte lenで計算し、両端がchar boundaryであることを利用します。GraphemeSeq findはGraphemeIndexなのでbyte_offset_atで変換します。

### 84.1 literal whole grapheme

emoji ZWJ全体をliteralにすると標準findはcluster start byteを返し、endもvalid boundaryということです。highlightは一grapheme列を返します。

### 84.2 literal subcluster

ZWJ sequence内の一scalarをliteral検索するとchar boundary matchは得るがgrapheme内部です。highlight prefix/highlightを個別segmentすると、切断したscalarが一graphemeとして数えられ、元line segmentationのcolumnとの関係が変わり得ます。cluster-aware highlightには原line全体のoffset mapが必要です。

#### 84.2.1 walkthrough 135: subcluster highlight

<!-- walkthrough -->
family emoji内の一person scalarだけを検索・highlightし、column_start/endとline全体GraphemeSeqを比較します。部分scalarの表示が独立glyphになる保証もないです。

### 84.3 normalized search

原文とpatternを同formへnormalizeすればcanonical equivalentを見つけやすいが、変換後byte offsetを原文へ戻せません。変換時にsource mapを作るか、cluster単位でnormalized keyを持つindexが必要になります。

### 84.4 regexとの比較

regex capture SpanBytesは原文byteへrebaseされるため、normalizationを内部で行わない限りmappingは保てます。pattern Unicode classとgrapheme boundaryは別で、regex matchがclusterを分断し得ます。

## 85. 横断実例3: textをterminalへ整形する

入力をgrapheme segmentし、WidthMode profileでmapping/width statsを得て、Pretty Docへ入れ、renderします。ここでwidth moduleが出したcorrected widthをpretty rendererへparameterとして渡すAPIはなく、prettyは自分でUnicodeWidthStrを再計測します。同じprofileにならない可能性があります。

### 85.1 fullwidth conversion後

ASCIIをWideへ変えるとoutput code pointsがfullwidthになり、prettyのUnicodeWidthStrも通常2cellsとして数えます。width parameterが元text基準ならline breakが変わります。値変換とlayoutだけを分けたい場合、変換せずwidth policyだけ選ぶ方がよいです。

### 85.2 emoji correction

WidthMapStatsがcurated correction 4を示してもpretty text_widthが2等を返せばGroup decisionが違います。統一policyなしにstatsをlayout保証へ使いません。

#### 85.2.1 walkthrough 136: width disagreement probe

<!-- walkthrough -->
width correction CSVの全sequenceでWidthMapStats corrected widthとpretty rendererが使うtext_width相当を比較し、差を一覧化します。期待差かbugかpolicy ownerが判断します。

### 85.3 indicatorとの接続

span_highlightはgrapheme count分spaceを出すため、pretty-rendered wide textとcaretがずれます。CLI最終rendererがdisplay widthに展開するならhelper indicatorをそのまま使いません。

## 86. 横断実例4: text統計をauditへ運ぶ

StrをsegmentしStatsを作り、logでTLSへeffect/metadataを積み、collectorがtakeします。主Stats value、EffectSet、JSON metadataの三表現が同じ操作から生まれます。

### 86.1 valueとmetadataの一致

metadata builderはStats fieldsを複製します。field追加時にstructとmetadataを同時更新しないと値と観測がずれます。cache_hit_ratioはmetadata側でderivedされ、Statsに直接fieldがありません。

### 86.2 operation ordering

stats計算成功後にrecordするのでcurrent pathではfailure時auditなしということです。segmentが将来fallibleになった場合、失敗auditが必要か決めます。値返却後にTLS recordがpanicする可能性はRefCell borrow conflict等で理論上あります。

### 86.3 privacy

primary script、RTL/emoji ratio、lengthはcontent特徴を漏らします。audit sinkのretention/access policy、sampling、redactionを決めます。payloadに原文を含めないことだけで無条件安全ではありません。

#### 86.3.1 walkthrough 137: two-consumer race

<!-- walkthrough -->
metric exporterとcollectorが同じthreadでtake APIを順に呼び、先のconsumerだけがpayloadを得ます。observer ownershipを明示します。

## 87. 横断実例5: API文書を生成して検査する

sourceをextractしDocPageをclone、一方をMarkdown、他方をHTMLへrenderし、元pageまたはcloneをrun_doctestへ渡します。renderがpageをconsumeするため順序とcloneが必要です。

### 87.1 extraction loss

line endings、indent、fence language、item source span、attributesがDocPageに残りません。後段renderer/runnerは失われた情報を復元できません。pipelineの早い段階で必要metadataを保持します。

### 87.2 output loss

examplesはrendererに出ないです。DocItem nameもsummaryが非emptyならtitleに使われません。API signatureやlinkも生成しません。簡易fragmentとしての契約です。

### 87.3 test loss

runnerはmarker以外のsyntax/semanticsを見ないです。三段のlossを理解すると、実documentation systemへの拡張箇所が見えます。

```mermaid
flowchart TD
  S["source"] -->|line heuristic; spans/attrs lost| P["DocPage"]
  P -->|examples omitted| H["Markdown/HTML"]
  P -->|marker only| T["doctest result"]
```

#### 87.3.1 walkthrough 138: provenance table

<!-- walkthrough -->
source line、DocItem field、Markdown fragment、HTML fragment、doctest auditの各列へ何が残るかを書きます。必要情報が最初に消えるstageをownerにします。

## 88. 横断実例6: failureをdiagnosticへ統一する

UnicodeError、RegexError、TemplateError、DocErrorは別taxonomyとconverterを持ちます。共通GuardDiagnosticへ到達してもcode/domain/extensionsの豊かさが違います。

### 88.1 Unicode

Span、phase、kind、offset、sourceを持ち、ParseErrorを経由します。比較的richです。

### 88.2 Regex

kind→code/domain/message、notes/extensions空ということです。source spanがありません。compile callerがpattern locationを後付けする必要があります。

### 88.3 Template

parse/renderを同codeへ畳み、spanなしということです。current literal laneなので最低限だが、拡張前にtaxonomyを強化します。

### 88.4 Doc

DocError kind→diagnosticとglobal buffer記録ということです。run ID/spanがありません。auditは別global bufferということです。

#### 88.4.1 walkthrough 139: common UI

<!-- walkthrough -->
四errorを同じdiagnostic rendererへ渡し、code/domain/message/notes/extensions/auditの欠損を比較します。共通型へ入ったことを情報同等性と誤解しません。

## 89. APIごとのindex単位一覧を文章で読む

Bytes len/sliceはbyteということです。Str len_bytesはbyteということです。Stringにはscalar/grapheme len public methodがありません。UnicodeError offsetはbyteということです。Grapheme byte_offsets/total_bytesはbyte、lenはgraphemeということです。search findはbyte、find_graphemeはgraphemeということです。Regex SpanBytes/start/endはbyteということです。span_highlight入力はbyte、出力columnはgraphemeということです。WidthStatsはgrapheme countとdisplay widthということです。Pretty render widthはdisplay width近似ということです。Doc extractorはline iterationでsource byte spanを保持しません。

この一覧は表を暗記するためでなく、functionをつなぐたびにconversionが必要かを問うためのものです。usizeからusizeへそのまま渡せることは意味が合う証拠ではありません。

### 89.1 walkthrough 140: illegal wiring

<!-- walkthrough -->
find_grapheme結果をregex start_atへそのまま渡す誤例を作ります。ASCIIでは偶然動き、emoji前後でpanic/誤位置になります。非ASCII regression fixtureの価値を示します。

## 90. 所有権ごとのAPI一覧を文章で読む

`from_slice`はborrowed inputからowned outputへcopy、`from_vec`はowned inputをmove、`decode_utf8`はborrowed view、`into_utf8`はconsumeしてowned view、Str::into_ownedはCowに応じcopy/move、String::to_bytesはcopy、into_bytesはmove、normalize/caseはowned inputをconsumeしunchangedならbufferを再利用、builder finishはbufferをStringへmove、render/template/docは多くがowned clone/consumeです。

所有権の語彙があると、「同じ結果文字列だから置換可能」という判断を避けられます。callerが元値を必要とするか、failure後retryするか、audit/resource計測をどうするかがsignatureに現れます。

### 90.1 walkthrough 141: retry可能性

<!-- walkthrough -->
borrowed decodeは失敗後もBytesを持ちます。owned decode/Strict constructor/TextBuilder finishは元bufferをerrorから回収できません。repair/retry要件に応じAPIを選びます。

## 91. state scopeごとの分類

text String/Bytes/Str/Scalarは値内state、TextBuilderは局所mutable state、effect/auditはthread-local、grapheme cacheとdoc buffersはprocess-global、RegexHandle/TemplateProgram/Doc treeはcaller-owned、Unicode datasetsはprocess-static Lazy/constです。

同じruntime text領域でも共有範囲が六種類あります。concurrency reviewでは「text moduleはthread-safe」という一文では足りないです。値型はSend/Syncでもglobal queue attributionが安全とは限らず、Mutex cacheがrace-freeでもmemory boundを保証しません。

### 91.1 walkthrough 142: scope diagramを描く

<!-- walkthrough -->
一requestがStringを作り、grapheme cacheを使い、TLS auditを残し、doc global eventを取る例で、値/thread/process/staticのownerとcleanupを図にします。

## 92. failure policyごとの分類

Bytes StrictはError、Lenientはdefer、spanはNone、regex rangeは一部normalize/一部panic、locale plannedはError+fallback suggestion、identifier non-NFCはreject、normalize unchangedはsuccess fast path、cache lock failureはsilent miss、doc lock failureはsilent observation loss、template unsupported markerはError、doctest markerはError+global recordsです。

failure policyは一貫して一種類でなく、境界の目的で選ばれています。外部untrusted rangeでpanicするregexは高risk、cache observation fail-openは主値継続のtrade-offです。

### 92.1 walkthrough 143: policy review

<!-- walkthrough -->
新APIを追加するとき、reject/defer/clamp/None/fallback/panic/fail-openのどれかを選び、隣接APIとの違いを文書化します。暗黙に標準library behaviorへ任せません。

## 93. reader lab: 小さなsource tour

一時間でtext全体を読むなら、最初にmod/base laneで公開名、String/Str/Bytesでrepresentation、effects/errorで観測、normalize/identifierでsecurity、graphemeでindex、search/regex/spanで境界、pretty/docでconsumerを見ます。6766行をfile順に全部読むより、値が通る一本のpathを作ります。

### 93.1 tour 1: raw to owned

Bytes::from_vec→into_utf8→Str::into_owned→String::to_bytesを追い、どの段でvalidation/copy/transferが起きるかannotateします。

### 93.2 tour 2: identifier failure

prepare_identifier→UnicodeError→unicode_error_to_parse_error→GuardDiagnosticを追い、offset/span/domain/codeをannotateします。

### 93.3 tour 3: grapheme observation

segment_graphemes→cache→GraphemeSeq::stats→log→TLS metadata→take laneを追います。

### 93.4 tour 4: unsafe range

search/regex/spanのrange handlingを並べ、standard findが返すboundary、direct slice、safe getを比較します。

### 93.5 tour 5: rendered artifact

Pretty Doc renderとDocPage render_htmlを並べ、同名Doc概念が接続していないことを確認します。

#### 93.5.1 walkthrough 144: tour report

<!-- walkthrough -->
各tourで入口型、owner、state、単位、正常出口、失敗出口、観測、test、未確認を八列にします。

## 94. よくある誤読への回答

### 94.1 Bytesはvalid UTF-8か

常には違います。Lenient/default from_vecはinvalidを保持できます。decode成功後のStr/Stringがvalidです。

### 94.2 Strは常にborrowedか

違います。Cow::Ownedを持て、Str<'static>として外部borrowなしにできます。

### 94.3 codepoint比較はcanonical equalityか

違います。chars列のexact equalityで、NFC/NFDを揃えません。

### 94.4 grapheme countはdisplay widthか

違います。一clusterが複数cellsまたはpolicy上の幅を持ちます。

### 94.5 LocaleId parse成功はoperation supportか

違います。table scope/status gateが後にあります。

### 94.6 casefoldは完全なUnicode algorithmか

current実装はNFKCと簡易mappingであり、完全data tableと断定しません。

### 94.7 regex max_ast_nodesはAST node数か

current checkは`regex-syntax` HIRのnode数です。

### 94.8 find_allは実装済みか

fieldはあるがrunで参照されません。

### 94.9 CstPrinterはcanonical formatterか

current pathはtoken/trivia text preservingで、format ruleをほぼ発明しません。

### 94.10 doctestはcodeを実行するか

current pathはfailure marker substringを検査するだけです。

## 95. 完全解説としての読み切り条件

読者は全6766行を暗記する必要はありません。しかし28 targetを8責務へ配置し、次の判断をsourceで裏付けられる必要があります。

- raw/valid、borrow/own、copy/transferを区別する。
- byte/scalar/grapheme/display/UTF16のうち該当単位を特定する。
- transformが値とspanをどう変えるか説明する。
- security gateの順序と未保証profileを示す。
- local/TLS/global/static stateのownerとdrain/dropを示す。
- panic/Error/None/clamp/fail-openのpolicyを示す。
- effect/diagnostic/audit/statisticsのconsumerを分ける。
- unit testとcompiled/native evidenceの範囲を分ける。

#### 95.1 walkthrough 145: 未知functionへの適用

<!-- walkthrough -->
text領域へ新functionが追加されたと仮定し、上の八問に答えます。答えられない項目を「無関係」とせず、契約が欠けているか調査します。

## 96. 概念対比: byteとcode unitとscalar

byteはstorage/UTF-8 encodingの8-bit単位で、Bytes、len_bytes、SpanBytes、UnicodeError offsetが使います。code unitはencodingの基本単位で、UTF-8ならbyte、UTF-16なら16-bit unitです。Unicode scalarはabstract character値でRust char/Reml Scalarが表します。LSP positionがUTF-16 code unitなら、text runtimeのbyte offsetをそのまま渡せません。

UTF-8で一scalarは1〜4bytes、UTF-16では一またはsurrogate pair二unitsです。surrogate code point自体はScalarとして無効だが、UTF-16 encodingのpair componentとして現れます。この区別を知らないと、0xD800拒否を「Unicode文字を一部拒否するbug」と誤解します。

#### 96.1 walkthrough 146: 三encoding位置

<!-- walkthrough -->
ASCII、BMP漢字、supplementary emojiを並べ、UTF-8 byte offset、UTF-16 unit offset、scalar indexを計算します。LSPとruntime spanを接続するときのconversion fixtureにします。

## 97. 概念対比: scalarとgraphemeとglyph

scalarはUnicode番号、grapheme clusterはユーザー操作向けのscalar列、glyphはfont/shaping engineが描く図形です。一graphemeが複数glyph、一glyphが複数scalarを表すことがあり、ligatureやcomplex scriptでは単純でないです。Reml runtimeはGraphemeまで扱うがfont shaping/glyph IDを扱いません。

display widthもglyph geometryそのものではなくterminal cell近似です。`Grapheme::display_width`やWidthMapStatsからpixel widthを得られません。GUI layoutならfont engineが別ownerになります。

#### 97.1 walkthrough 147: ligature

<!-- walkthrough -->
`fi`がfontで一ligature glyphになっても通常二graphemeです。grapheme cursorとglyph cursorを混同しません。

## 98. 概念対比: canonical equality、compatibility、case-insensitive

canonical equalityはNFC/NFDで揃えられる等価性、compatibility normalizationはfullwidth/ligature等をさらに縮約、case-insensitive equalityはcasefold等を加えます。三者は包含関係のように使える場面があるが、目的と情報損失が違います。

表示名は原文、symbol keyはNFC exact、検索keyはNFKC casefold、security skeletonは別algorithmというように複数表現を持つ設計が自然です。一つのnormalized Stringで全用途を賄うと復元・span・policyが崩れます。

#### 98.1 walkthrough 148: key設計

<!-- walkthrough -->
原文、NFC、NFKC casefoldを三fieldとして作り、値例ごとに同一/差を表にします。どのfieldをhash/equality/displayへ使うか指定します。

## 99. 概念対比: validation、sanitization、normalization

validationは入力が契約を満たすか判定、sanitizationは危険/不正部分を除去・escape・置換、normalizationは等価表現をformへ揃えます。prepare_identifierはvalidation、normalizeはnormalization、render_htmlのescapeはsanitizationに近いです。Width mappingは表示互換変換です。

非NFC identifierを自動NFCにするとvalidationからnormalizationへpolicyが変わります。bidi controlを削除して受理するとsanitizationになり、source spellingの意味を変えます。変更reviewでは関数名よりこの分類を見ます。

## 100. 概念対比: borrow、move、copy、clone

borrowはownerを移さず参照、moveはownerを移し元bindingを使えなくする、copyはbytes/valueを複製、cloneは型が定める明示複製でdeep/sharedのどちらもあり得ます。Str Cow cloneはvariantでcostが変わり、Regex cloneはdependency内部共有の可能性があります。

text APIのto/into namingはcopy/consumeの手掛かりだが、Rust規約であって完全なeffect保証ではありません。`into_owned`はBorrowedならcopy、Ownedならmoveになります。method名だけでzero-copyと断定しません。

#### 100.1 walkthrough 149: ownership trace notation

<!-- walkthrough -->
各値へowner ID、borrow arrow、copy double line、move arrowを付け、Bytes→Str→String→Bytesの二経路を描きます。drop地点とfailure時消失も書きます。

## 101. 概念対比: thread-safeとrequest-isolated

Mutex/atomic/thread-localによりdata raceを防げても、requestごとのeventが混ざらないとは限りません。grapheme cacheはsharedだがsemantic valueがinput keyで分かれます。doc buffersは全request eventsを一Vecへ積み、takeが一括消費するためisolatedでないです。TLS effectはthread間分離するが同threadの複数requestを分けません。

安全性、liveness、isolation、determinism、resource boundを別軸で評価します。`Send + Sync`やMutexの存在は四者全部の証明ではありません。

#### 101.1 walkthrough 150: concurrency checklist

<!-- walkthrough -->
共有stateごとにlock/atomic、key/request ID、cleanup、poison、bound、orderingを埋めます。空欄を「thread-safe」で覆いません。

## 102. 概念対比: cacheとmemoizationとinterning

cacheは再計算を避ける捨ててもよい派生値、memoizationはfunction input→resultの保存、interningは同じ値をcanonical identityへ集約します。grapheme offset storeはmemoization cacheに近く、text identityをinternしません。hitしてもGrapheme cluster objectsを再構築します。

cache correctnessにはkey equalityとversion、performanceにはhit/eviction、resourceにはbound、concurrencyにはlockが必要ということです。値意味論がcache有無で変わらないlawを優先します。

## 103. 概念対比: diagnostic、audit、metric、stats

diagnosticは利用者が修正する問題、auditは操作履歴、metricは運用集約、statsは対象データの特徴量です。GraphemeStatsはstats、JSON queueへ入るとaudit payload、cache hit ratioはmetric的、UnicodeError変換はdiagnosticです。同じfieldが複数用途へ流れてもretention/privacy/cardinalityが違います。

raw stats valueを返すこととauditへ記録することを`grapheme_stats`/`log_grapheme_stats`で分けています。観測を望まないpure-ish consumerは前者を選べます。

#### 103.1 walkthrough 151: consumer map

<!-- walkthrough -->
一つのgrapheme operationについて、application、diagnostic UI、audit sink、metrics backendが読むfieldを分けます。全consumerに同じJSONを送りません。

## 104. 概念対比: fail-openとfail-closed

cache lock失敗で再計算するのはfail-open、identifier security gateで拒否するのはfail-closed、doc audit lock失敗でeventを落とし主結果を続けるのはobservationに対するfail-openです。どちらが正しいかは守る資産で変わります。

security validation、UTF-8 safety、ABI boundaryは通常fail-closedが必要ということです。performance cacheはfail-openが可用性に有利ということです。compliance auditが必須ならevent記録失敗も主操作を失敗させるpolicyが必要かもしれません。

## 105. 概念対比: clamp、reject、round

range外とinvalid boundaryを`InvalidRange`にするregex、invalid boundaryをNoneにするspan、Bytes rangeをErrorにするsliceがあります。rounding char boundaryはcurrent実装にないです。rejectはcaller bugを明示し、roundは位置意味を変えます。

start/endの単位とtrust levelに応じpolicyを選びます。untrusted user numeric rangeでpanicは避けます。compiler内部で不変条件違反を早期panicさせる設計とは区別します。

#### 105.1 walkthrough 152: range policy table

<!-- walkthrough -->
同じstart>end、end>len、non-boundaryをBytes slice、span、regexへ渡し、Error/Noneのfailure carrierを表にします。統一可能な範囲とconsumer固有の互換性を論じります。

## 106. 概念対比: facade、lane、owner

facadeは利用者入口、laneは関連APIをstage/feature/extension単位にまとめる薄い公開層、ownerはstate/algorithmを実装するfileです。base_laneの一行re-exportも公開契約の一部だが、algorithm説明はownerへ降ります。

同じsymbolをfacadeとownerの二targetとして数える場合、coverageの役割を分けます。本巻はre-export targetを公開到達性、owner targetを深いwalkthroughとして8anchorへ一意にまとめたということです。

## 107. 概念対比: placeholder surfaceと実装済み機能

RegexRunMode.find_all、RegexErrorKind::Timeout、TemplateFilterRegistry、Template context、DocError Result等、将来拡張を見越したsurfaceがあります。型/field/variantの存在はそれを生成・参照するpathの存在を証明しません。

source readingではdefinition searchに加え、constructor、match arm、field read/write、testを検索します。writeのみ/readなし、variant生成なしならcurrent placeholderとして文書化します。

#### 107.1 walkthrough 153: use-site audit

<!-- walkthrough -->
find_allをrepository全体で検索し、definition/construct/test/consumerを分類します。未使用fieldを「対応済み」と書きません。

## 108. 概念対比: heuristicとconformance

script range、emoji detection、locale canonicalization、doc scannerはheuristic/minimal subsetです。normalization/segmentationは外部Unicode libraryへ委譲し標準conformanceに近いが、Reml wrapper policyが加わります。widthはUCDとcurated correctionの混合です。

heuristicは必ず悪いのではありません。対象scope、false positive/negative、version、fallbackを明示すれば実用的です。security verdictやlanguage correctnessへ昇格するときconformance evidenceを増やします。

## 109. 編集時の重複監査

本巻では同じ事実を異なる目的で再訪したということです。前半はcode path、後半はtest、保守case、横断例、概念対比です。単なる言い換えになっていないか、各再訪が新しい問いへ答えるかを確認します。

### 109.1 値モデルの再訪

2〜3節はrepresentation、35〜36節はbranch/failure effect、61節はtest、90節はownership一覧、100節は概念対比です。各節は用途が違います。最終編集で同一例の不要な反復は削ります。

### 109.2 indexの再訪

15〜17節はAPI、48〜50節はalgorithm/data、63節はtest、84〜85節は横断、89節は接続一覧、96〜97節は概念です。byte/grapheme/display差を別視点で深めます。

### 109.3 limitationの再訪

regex panic、template literal、marker doctestは導入、深読、test、保守case、誤読回答へ現れます。各場所でfact、原因、証拠、改善、読者判断の役割を持ちます。

## 110. 分冊の受入前セルフレビュー

### 110.1 source fidelity

- 28 targetが8anchorへ一意に対応するか。
- code抜粋が固定コミットと一致するか。
- external crateへ委譲するalgorithmをReml独自と書いていないか。
- placeholder field/variantを実装済みと書いていないか。
- known regex boundaryを修正済みと書いていないか。

### 110.2 reader fidelity

- 初出用語を本文で説明したか。
- abstract Unicode一般論をReml symbolへ戻したか。
- 正常値だけでなくfailure/ownership/effectを追ったか。
- sourceを変更する読者がtest/consumerを選べるか。
- doc/template/prettyを一括「format」とせず違いを示したか。

### 110.3 evidence fidelity

- focused text/docとdefault suiteの実行結果を記録したか。
- test集合の重複を単純加算していないか。
- current host/Rust semanticsとcompiled/native routeを分けたか。
- Unicode全conformance、cache collision、parallel isolationを未確認としたか。

#### 110.3.1 walkthrough 154: claim sampling

<!-- walkthrough -->
高リスク主張を各anchorから一つ選び、source symbol、test/trace、限界を三点セットでreviewします。

## 111. 変更後の再検証コマンドを選ぶ

text ownerだけならfocused `cargo test ... --lib text::`、docなら`doc::`、diagnostic feature差ならmetrics/numeric等該当feature、facade/ABI影響ならdefault runtime suite、compiled routeならfrontend/backend/native smokeを追加します。format後にcargo fmt/clippyを実装変更scopeで行います。

documentationだけの本巻執筆ではRust sourceを変更しないためfmt/clippyは必須でないが、本文の事実確認にtestを使います。実装bugを発見しても本計画へ無断でfixを混ぜず、既知observationと境界として記録します。

### 111.1 walkthrough 155: regex doc changeの検証

<!-- walkthrough -->
本文だけ直した場合も既知panicを再現する破壊的testを通常suiteへ追加せず、既存trace/sourceを照合します。実装修正taskならfocused regressionとfull suiteを行います。

## 112. 本巻の設計地図を圧縮する

最下層に任意Bytesとvalid str/Scalarの境界があります。その上にowned/borrowedとbuilderがあります。normalization/locale/case/identifierが値を検証・変換し、graphemeがUI単位とcache/statsを作ります。search/span/widthがindexと表示へ、regex/template/prettyがextension/formatへ、docがsource commentをartifact/auditへ運びます。effect/error/diagnosticは全経路の横にあります。

```mermaid
flowchart TB
  A["arbitrary Bytes"] --> B["UTF-8 boundary"]
  B --> C["String / Str / Scalar / Builder"]
  C --> D["normalize / locale / case / identifier"]
  C --> E["grapheme + cache + stats"]
  E --> F["search / span / width"]
  C --> G["regex / template / pretty"]
  C --> H["doc extract / render / doctest"]
  I["effect / error / diagnostic / audit"] --- C
  I --- D
  I --- E
  I --- G
  I --- H
```

## 113. 最終結語

テキスト実装を読むとき、最初に問うべきは「どの文字列関数か」ではなく、「値はどの単位と保証を持つか」です。Bytesはrawか、strはvalidか、offsetはbyteか、cursorはgraphemeか、幅はどのprofileか、変換はcanonicalかcompatibilityか、ownerはborrowかmoveかということです。この問いを確定して初めて関数の結果を評価できます。

Reml runtimeは多くの境界を型とmoduleで可視化しています。BytesとString、Strとowned String、ScalarとGrapheme、ByteIndexとGraphemeIndex、UnicodeErrorとdiagnostic、raw statsとaudit logを分けたということです。一方、type aliasの弱さ、effectのthread-local消費、cacheのhash/retention、regex direct slice、width policyの分散、placeholder template、heuristic documentation runnerという実装上の限界もあります。

完全解説の価値は、設計を無条件に称賛することでも、限界を列挙して終わることでもないです。normal path、failure path、所有権、観測、test、未証明範囲を一つの地図へ置き、読者が変更の影響を予測できるようにすることです。UTF-8 boundaryを直せばregex/diagnostic/ABIを、widthを直せばgrapheme/span/prettyを、doctestを直せばparser/engine/capability/auditを同時に見ます。本巻を読み終えた読者がその連鎖を自力で辿れるなら、28 targetは一覧ではなく保守可能な実行モデルになっています。

#### 113.1 walkthrough 156: 読了確認

<!-- walkthrough -->
未知のUnicode bug reportを一つ想定し、raw input、単位、transform、shared state、failure policy、diagnostic、test、compiled routeを順に特定します。各判断へsource ownerを一つ以上結び付けられれば本巻の到達点を満たします。

## 114. 代表call chain 1: raw bytesからStringへ

入口を`Bytes::from_vec`に置くと、default Lenient→transfer記録→Bytes所有となります。次に`String::from_bytes`→`Bytes::into_utf8`→標準String::from_utf8→owned Str→`Str::into_owned`→text Stringです。invalidityはfrom_vecではなくinto_utf8で現れます。Strict入口なら最初のconstructorで止まります。

sourceを開く順は`bytes.rs`のconstructor、`effects.rs`のrecord_transfer、bytesのinto_utf8、`str_ref.rs`のowned、`text_string.rs`のfrom_bytesです。errorを追うなら`error.rs`のinvalid_utf8、`diagnostics.rs`へ進みます。

### 114.1 failure後の値

Lenient Bytesを変数で保持し`decode_utf8(&self)`すれば失敗後もraw bytesをinspectできます。`String::from_bytes(self)`ではconsumeされ、UnicodeErrorからraw bytesを回収できません。debug toolはborrowed decode、application pipelineはowned decodeという選択があり得ます。

#### 114.1.1 walkthrough 157: call chain注釈

<!-- walkthrough -->
各arrowにborrow/move、validation、effect、error時ownerを注記します。値だけのsequence diagramにしません。

## 115. 代表call chain 2: identifierからdiagnosticへ

`prepare_identifier_with_locale`はoptional LocaleIdを`ensure_locale_supported(Case)`へ渡します。成功後、`is_nfc`、`char_indices().find(is_forbidden_bidi)`、`TextString::from_slice`の順です。失敗UnicodeErrorをcallerがSpan/phaseとともに`unicode_result_to_diagnostic`へ渡し、ParseError→GuardDiagnosticへします。

このchainではphaseが二箇所にあります。non-NFC error自身のphaseはlexだがconverterにもphase引数があります。converterは渡されたphaseをmetadata/domainへ使うため、error.phaseと引数が食い違う可能性があります。現在converterが`err.phase()`を優先するか、外引数だけを使うかをsourceで確認し、caller conventionを定めます。

### 115.1 diagnostic source位置

UnicodeError offsetはidentifier slice内、Spanはparser source positionです。converterは両者を保存するが自動合成しません。lex token全体Spanと内部control offsetから正確なsubspanを作る責務はcaller側に残ります。

#### 115.1.1 walkthrough 158: phase disagreement

<!-- walkthrough -->
phase lexのUnicodeErrorをconverter phase normalizeへ渡し、出力domain/extensionsを記録します。どちらが正本かをAPI docsで明示する改善点になります。

## 116. 代表call chain 3: grapheme cacheからauditへ

`log_grapheme_stats`→`grapheme_stats`→`segment_graphemes`が入口です。segmentはbytesをhashしてcache lookupし、hitならoffset Arcからclustersを再構築、miss/version mismatchならunicode-segmentationでoffsetを作ってstoreします。GraphemeSeq::statsがwidth/script/direction/cacheを集約し、effects::record_audit_event_with_metadataがJSON queueへ入れます。

取り出しは`effects_lane`の公開test/snapshot helperまたはcollector接続から`take_audit_metadata_payload`へ進みます。queue merge後、同名keyの複数eventは後勝ちになります。value Statsとdrained JSONを比較するとmetadata mappingの抜けを検出できます。

### 116.1 lock境界

cache Mutexはlookup/storeの短い範囲、stats計算はlock外、audit queueはthread-local RefCellです。process-global lockとthread-local borrowという二種類の競合が同じcall chainに存在します。

#### 116.1.1 walkthrough 159: hit pathとmiss path

<!-- walkthrough -->
同じinputを二回通し、lock、segmentation、Arc clone、cluster rebuild、stats、TLS recordの有無をbranchごとに並べます。hitでもcluster metadata計算は行います。

## 117. 代表call chain 4: searchからdisplayへ

Literalなら`search::find`が標準str::findでByteIndexを返します。match endはpattern byte lenを加えます。`span_highlight`はline byte rangeを求めsafe getし、prefix/highlightをgrapheme countへ変換しindicatorを作ります。display cell alignmentが必要ならwidth policyへさらに渡す必要があるがcurrent helper chainにはないです。

GraphemeSeq patternなら`find_grapheme_sequence_start`→segment→sliding comparisonでGraphemeIndexを得ます。byte highlightへ渡す前にGraphemeSeq::byte_offset_atでstartとpattern末尾endを求めます。末尾は次cluster offsetまたはtotal_bytesです。

### 117.1 pattern resultとoriginal lifetime

searchはoriginal Strをborrowするが返すindexはplain usizeなのでsource identityを持ちません。別Stringへ適用してもcompilerは止めません。validated Span型ならsource ID/hashを含める案があります。

#### 117.1.1 walkthrough 160: source mix-up

<!-- walkthrough -->
同長の二Stringの一方で得たByteIndexを他方のhighlightへ使い、validだが誤位置になる例を作ります。bounds/char boundary validationだけではsource identityを保証できません。

## 118. 代表call chain 5: Docからlayoutへ

Pretty側は`text`/`softline`/`concat`/`nest`/`group`でDoc treeを作り、render→stack→fits→Unicode width→Stringを返します。CST入口ならCstPrinterがtoken/triviaをDoc::Textへします。Documentation側はextract→DocPage→render_markdown/render_htmlであり、Pretty Docを通りません。

両者を統合するならDocPageからPretty Docへ変換する新adapterが必要です。Markdown/HTMLはescaping/markup semanticsを持つため、plain layout Docへ入れる段階とmarkupを出す段階を分けます。HTML text node escape前後でdisplay widthも変わるため、source title幅とserialized fragment byte長を混同しません。

### 118.1 doctestのbranch

同じDocPageをrun_doctestへconsumeし、failure marker検索→DocError/diagnostic/global bufferまたはok auditへ分かれます。rendererの成功はdoctestの成功を意味せず、doctest成功もcode semanticsを意味しません。

#### 118.1.1 walkthrough 161: 二つのDocを型で区別する

<!-- walkthrough -->
pretty::Docとdoc::DocPageのconstructor/consumer/outputを並べ、名前以外の共通点と非接続を説明します。

## 119. 代表call chain 6: regex captureからdiagnosticへ

compileはsize近似gate→literal escape→RegexBuilder→RegexHandle、失敗ならRegexError→to_diagnosticです。runはvalidatedとは限らないbyte range→direct slice→captures→parallel span/value vectors→remainderです。compile errorはResultだがrun range errorはResultに載らない非対称があります。

syntax failureにはpattern source Spanがないため、frontend/template等のcallerがdiagnosticへsource locationを添えるadapterを持つ必要があります。Regex diagnostic extensionsが空のままならpattern length/optionsも失われます。

### 119.1 captureを次のrunへ渡す

remainder.startはmatch endなので次runのstart_atへ使えます。ただしzero-length matchではstartが進まずloopが停止しない可能性があります。current runはfind_allを実装しないためcaller loopが進行保証を持つ必要があります。

#### 119.1.1 walkthrough 162: zero-length regex

<!-- walkthrough -->
empty match可能patternでspan/remainderを調べ、反復consumerが同じstartを繰り返さない進行ruleを設計します。byte boundaryを次scalarへ進める場合もend-of-textを扱います。

## 120. 本巻から引き渡す未証明事項

第一に、regex non-char-boundary panicと`max_ast_nodes`のbyte長代用はRTUCEHで修正され、任意byte offsetとASCII／非ASCII node計数の回帰testを持ちます。残るregexの未実装はtimeout、audit、JIT capability、flags、custom classです。第二に、grapheme cacheのhash collision、unbounded retention、version mismatch/concurrencyは静的読解中心で、stress/property evidenceが不足します。第三に、effect/auditのTLS consumeとdoc global bufferのrequest isolationは単体test成功から証明できません。

第四に、casefold/script/emoji/locale/doc scannerはcurrent subset/heuristicであり、Unicode/BCP47/rustdoc完全conformanceを主張しません。第五に、width三policyの一致、embedded data全row、pretty pathological tree、real doctest executionは未確認または未実装です。第六に、Rust runtime semanticsからcompiled/native canonical routeとallocator ownershipへの縦断は後続巻に残ります。

これらは分冊を未完成にする隠れTODOではありません。現行実装の保証境界を確定し、改善または後続監査へ渡す事項です。読者は「未証明」と「失敗確定」と「未実装」と「本巻外」を区別できます。

### 120.1 walkthrough 163: boundary ledger

<!-- walkthrough -->
各事項をconfirmed limitation、plausible risk、unimplemented surface、out-of-scope evidenceへ分類し、source/trace/testと次ownerを付けます。

## 121. 再読の三経路

実装を初めて学ぶ読者は0〜23節で値からdocumentationまで順に読みます。bugを診断する読者は27、48〜60、82、114〜120節を症状から逆引きします。変更する読者は28〜31、61〜81を読み、source/test/compatibilityを決めます。概念を整理する読者は83〜108で複数moduleを横断します。

一冊としての分量は、同じAPIを長く言い換えるためではありません。representation、algorithm、failure、test、保守、横断、概念の各層で別の問いへ答えるために使います。最終編集ではこの役割がない段落を削り、削除後も9万字帯と読者到達点を満たすか再計測します。

## 2026-08-24 RTUCEH changed-symbol索引 {#rtuceh-v14-symbol-index}

| 関心 | 正準source／asset | 本巻で読む契約 |
| --- | --- | --- |
| frontend text surface | `compiler/analysis/src/typeck/driver/stdlib_surface/values/text.rs` | Result、effect、constructor alias |
| typed projection | `compiler/contracts/data/stdlib_typed_contract_projection.json` | path、fingerprint、failure、status、availability |
| MIR dispatch | `compiler/interpreter/src/lib.rs` | Bytes、Unicode、GraphemeSeq、regex handle、operation count |
| public prelink | `compiler/execution/src/mir_run.rs` | manifest identityとengine availability |
| regex safety | `runtime/src/text/regex.rs` | range検証、`regex.range.invalid`、HIR node上限 |
| replace semantics | `runtime/src/text/search.rs` | Literal／GraphemeSeq、空pattern、Result |
| component版 | `runtime/Cargo.toml`とRTUCEH台帳 | segmentation 16.0、normalization 17.0、char 17.0、width 15.1、regex 16.0 |
| 教材oracle | `docs/books/programming/examples/V07`と`docs/books/programming/examples/manifest.csv` | B001〜B012のcheck／test／run |

変更時はこの順でownerを辿り、仕様、typed projection、MIR availability、境界fixture、二冊のcurrent claimを同じ変更単位で更新します。
