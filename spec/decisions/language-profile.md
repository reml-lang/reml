# RCLP-0 正準表記decision

現在の対応範囲は仕様・API 参照資料を優先します。

- 作成日: 2026-09-19
- 状態: **approved / RCLP-G0 close、D007・D013は2026-09-19追補承認**
- 入力: alias・互換表記実態調査
- 対象計画: Reml 正準言語プロファイル・互換構文収束計画

## 1. 判断一覧

| ID | 状態 | 判断 |
| --- | --- | --- |
| RCLP-D001 | approved | default / strict / legacy readerを分離し、edition未導入中はprofileで選ぶ |
| RCLP-D002 | approved | 再代入は`:=`、初期化は`=`を正準にする |
| RCLP-D003 | approved | record literalは`:`、`=`はreader-only互換、punningは維持する |
| RCLP-D004 | approved | effect invocationは`perform`を正準、`do`をreader-only互換にする |
| RCLP-D005 | approved | match guardは`when`を正準、`if`をreader-only互換にする |
| RCLP-D006 | approved | 公開文字列型名は`Str`、`String` / `Text`はreader-only互換にする |
| RCLP-D007 | approved | 固定幅型は`Int8` / `UInt8` / `Float32`形式、`Int` / `UInt` / `Float`は64bit型のtransparent aliasとし、pointer幅整数は用途別型へ分解する |
| RCLP-D008 | approved / revised by D013 | module segment`.`、static slot`::`、runtime member`.`を維持し、absolute rootは明示anchorへ改訂する |
| RCLP-D009 | approved / revised by D013 | trait methodはexplicit、inherent methodはreceiver form、witness完全形は`via(...)::item`とする |
| RCLP-D010 | approved | spelling aliasとboundary forwarder / package relocationを別lifecycleにする |
| RCLP-D011 | approved | formatter結果を`canonical` / `normalization_only` / `unchanged` / `failed`で区別する |
| RCLP-D012 | approved | default warning、strict error、削除は観測条件充足後とする |
| RCLP-D013 | approved | 推奨案Iを採用し、root domain・static selection・runtime member・trait witnessを別構文へ分離する |

`approved`はRCLP-1以降へ渡す固定方針であり、仕様・実装を変更済みという意味ではない。
D007は初回G0ではsemantic gapを理由にdeferしたが、2026-09-19の利用者判断で名称・identity・
pointer幅型の公開方針を承認した。current実装が幅を消去する事実は解消していないため、正準writerや
互換warningはidentity実装より先行させない。
D013はpath/member再設計調査の推奨案Iを承認したpost-G0 decisionであり、D008/D009の履歴を削除せず
profile次版の生成契約を改訂する。

## 2. 個別decision

### RCLP-D001: profile / edition / compatibility mode

- 現行挙動: 言語editionを選ぶmanifest / CLI契約は確認できず、parserは互換構文を常時受理する。
- 判断: `default`は互換表記をwarning付きで受理、`strict`はerror、`legacy-reader`は古いsourceの
  読み込み専用とする。editionが存在しない間はcanonical profile versionで選び、将来editionを導入した
  時点でprofileとの対応表を追加する。
- FixIt: profile選択自体には付けない。各互換entryが個別FixItを所有する。
- owner: package / CLI contract、parser entrypoint、language spec。
- 再確認条件: package manifestにlanguage editionを追加する設計が始まった時。

### RCLP-D002: reassignmentとinitialization

- 証拠: `:=`は全source 35件。`=`再代入は少なくとも`.reml` positive fixtureに3件ある。
- 現行挙動: statement parserは`:=`と`=`を同じassignment ASTへ落とし、元tokenを保持しない。
- 判断: mutable reassignmentのgenerated formは`:=`、binding / const / default / field initializationは
  `=`とする。statement位置の`=`再代入だけをcompatibilityとする。
- FixIt: parserがassignment roleとtoken spanを確定できた場合だけ、`=`から`:=`へのtoken rewriteを許す。
- 2026-12-05 JST 追記。N194で再代入文の正準表記を `=` に変更した。式の位置での再代入は診断する。
  N194の採用仕様
- owner: parser AST / diagnostic / formatter。

### RCLP-D003: record field separator

- 証拠: 1,982 exampleをparser ASTでrole分類し、1,906件の解析成功sourceからrecord literal 508個、
  record pattern 11個、record type / declaration 632個を確認した。literal fieldは`:` 1,106件、
  `=` 306件、punning 44件で、明示separatorの78.3%が`:`である。parse不能76 sourceの補助scanも
  `:`候補357件、`=`候補25件であり、判断を逆転させる兆候はない。
- 現行挙動: grammarとparserはliteralの`:` / `=`を同じ`RecordField`へ落とし、separator provenanceを
  保持しない。type / declarationとpatternは`:`、type field defaultは`=`を役割として持つ。
  通常callのnamed argument 112件と属性named argument 74件は`=`、Conductor named argument 3件は
  `:`であり、recordとは別roleである。
- 判断: record literalの明示fieldは`:`をgenerated form、`=`をreader-only compatibilityとする。
  record type / declaration / patternの`:`、通常call / 属性named argumentとdefault valueの`=`、
  Conductor named argumentの`:`、punningは維持する。
- 2026-12-05 JST 追記。通常の関数・メソッド呼び出しの名前付き引数はN196で `:` に変更した。
  N196の採用仕様
- FixIt: parserがrecord literal field spanを保持した場合だけ、separator `=`から`:`へのtoken rewrite。
  default、attribute argument、named argument、assignmentには適用しない。
- owner: parser AST / diagnostic / formatter。
- 仕様drift: formal grammarの通常`Arg`は`:`を記載するが、構文仕様例とparserは`=`である。
  RCLP-1までに通常callとConductor DSLを別productionとして同期する。

### RCLP-D004: effect invocation

- 証拠: `perform`は全source 45件、`do`は37件。仕様は`perform`を正準と明記する一方、grammarと
  parserは両方を受理する。
- 現行挙動: 両者は同じ`Expr::perform`へ落ち、`do` provenanceもdeprecated diagnosticもない。
- 判断: generated formは`perform`、`do`はreader-only compatibilityとする。
- FixIt: token spanとeffect invocation roleをparserで保持した後、`do`から`perform`へのtoken rewrite。
- owner: parser AST / diagnostic / formatter / spec examples。

### RCLP-D005: match guard

- 証拠: `when`は全source 9件、`if`はRust inline fixture 1件。`.reml`の`if`は0件。
- 現行挙動: `if` provenanceを`guard_used_if`で保持し、`pattern.guard.if_deprecated` warningを返す。
- 判断: generated formは`when`、`if`はdefault warning / strict errorのcompatibilityとする。
- FixIt: `if` guard tokenから`when`へのtoken rewrite。
- owner: parser / diagnostic / formatter。
- fixture: nested itemだったtestをtop-levelへ移し、`cargo test --test spec_core
  match_guard_with_if_emits_deprecation_warning`で1件通過を確認した。

### RCLP-D006: string型名

- 2026-09-19 revision: 初回判断の`String`から`Str`へ正準名を変更した。利用者指示、current
  `BuiltinType::Str`、stdlib surface、既存sourceの多数表記を一致させるためである。
- 証拠: 正本仕様同期後の全sourceで`String` 223件、`Str` 4,556件、`Text` 904件。typecheckerは3表記を
  `BuiltinType::Str`へ正規化し、内部displayも現在は`Str`である。
- 判断: 公開source、diagnostic、hover、stdlib signature、formatterのgenerated formは`Str`。
  `String` / `Text`はreader-only compatibilityとする。内部`BuiltinType::Str`と公開表記が一致する。
- FixIt: type positionと解決できる場合だけidentifier rewrite。利用者定義の同名symbolには適用しない。
- owner: typeck / diagnostic display / formatter / LSP / stdlib signatures。

### RCLP-D007: numeric型名

- 2026-09-19 revision: 初回の`deferred`から`approved`へ変更した。承認されたのは公開型体系と
  移行方向であり、current compilerが実装済みという意味ではない。
- 証拠: `Int`と`i64`等、`Float`と`f32` / `f64`等が併用される。仕様は言語レベル型と幅付き型を
  別レイヤとして説明するが、current typecheckerには複数の幅付き表記を同一builtinへ落とす箇所がある。
- 現行挙動: Typed ASTはsource annotationを文字列として残すが、型identityを`Int` / `UInt` / `Float`へ
  消去する。MIR / backend carrierはsigned integer `i64`、unsigned integer `i64`、float `double`で、
  `isize` / `usize`もpointer幅へ追従しない。`as iN`等のcast targetだけはbitsを保持する。
- 判断:
  1. 公開固定幅型の正準名は`Int8` / `Int16` / `Int32` / `Int64`、`UInt8` / `UInt16` /
     `UInt32` / `UInt64`、`Float32` / `Float64`とする。
  2. `Int` / `UInt` / `Float`はそれぞれ`Int64` / `UInt64` / `Float64`と同一identityを持つ
     組み込みtransparent aliasとする。targetによって幅を変えない。
  3. 文脈のない整数・小数literalの既定型は`Int` / `Float`とし、展開後identityは`Int64` /
     `Float64`とする。実行設定による既定identity変更はcanonical profileでは許可しない。
  4. 一般公開の`isize` / `usize` / `ISize` / `USize`を正準数値型にしない。論理的な件数・indexは
     原則`Int`、layout問い合わせは`MemoryLayout<T>`、raw memoryは`MemorySize` / `MemoryOffset` /
     `MemoryAddress`、C ABIは`CSize` / `CPtrDiff`へ用途別に分解する。
  5. `iN` / `uN` / `fN`と短縮大文字形はreader-only compatibility候補とする。ただし、独立width
     identityと移行先が実装されるまでwarning、formatter rewrite、deprecated分類を有効化しない。
- 表示: 一般的な推論・diagnosticは`Int` / `UInt` / `Float`を使用できる。ABI、layout、serialization
  contractは`Int64` / `UInt64` / `Float64`へ展開する。formatterはauthorが選んだaliasを意味推測で
  相互変換しない。hoverはaliasと展開先を併記する。
- 非同一性: 異なるbit幅、signedness、float formatは別identityとし、Typed AST→MIR→artifact→backendで
  losslessに保持する。`Int`と`Int64`だけは同一identityであり、両方への重複implを許さない。
- 命名分類: `MemoryLayout<T>`、`MemorySize`、`MemoryOffset`、`MemoryAddress`、`CSize`、`CPtrDiff`は
  型名なのでPascalCaseとする。layout取得をfree / associated functionとして提供する場合は
  `memory_layout<T>()` / `size_of<T>()` / `alignment_of<T>()`のようなsnake_caseとする。型と関数を
  同じPascalCase表記で曖昧にしない。
- 移行制約: `USize`利用箇所は件数、index、byte量、address、C ABIを解決してから移行する。
  `USize`から単一型への字句置換を禁止する。
- owner: type system / ABI contract / MIR / backend。
- 実装計画: RCLP-D007 numeric type migration。
- N0追補decision（2026-09-19）:
  1. 型付きの数値operand間には暗黙promotionを行わない。二項演算はtransparent alias展開後のidentityが
     同じ場合だけ成立する。符号、幅、integer / floatの違いは明示変換を要求する。
  2. 数値literalは型確定までuntyped valueとして保持し、期待型があればその型へspecializeする。期待型が
     なければ整数は`Int`、小数は`Float`とする。範囲外は型検査時のcompile errorとし、truncateしない。
  3. `cast(value as Type)`は明示したtrapping conversionである。整数の範囲外、負値からunsigned、
     floatから整数へのNaN / infinity / 範囲外はstable runtime diagnosticで停止する。integer→floatと
     float幅変更のIEEE丸めは明示castの契約に含める。失敗を値として扱う場合は`TryFrom`、wrap / saturateを
     求める場合は名前付き`wrapping` / `saturating` APIを使い、`as`へ暗黙に混ぜない。
  4. 通常の整数演算overflowはdebug / releaseの双方で同じstable diagnosticにより停止する。定数式の
     overflowはcompile errorとし、wrapping / saturating演算だけが別結果を返す。
  5. diagnosticの推論結果は`Int` / `UInt` / `Float`を使用できるが、明示annotationはsource aliasを
     provenanceとして保持する。hoverは`Int (= Int64)`のようにaliasと展開先を併記し、reflection、ABI、
     serialization fingerprintは展開後の`Int64`等をidentityとする。
  6. `MemorySize` / `MemoryOffset` / `MemoryAddress`は相互にも一般整数にも暗黙変換しないopaque builtin
     nominal typeとする。`CSize` / `CPtrDiff`もC ABI幅を持つ別nominal typeであり、ABI loweringだけが
     target carrierへ写像する。変換は検査付きAPIを通す。
  7. layout問い合わせの正準面は`MemoryLayout<T>`型のassociated valueとし、式位置では
     `type(MemoryLayout<T>)::size` / `::alignment` / `::stride`と書く。返り値は`MemorySize`である。
     同義のPascalCase関数や`size_of<T>()`を同時に正準面へ置かない。
- N0 close: 上記7項目によりidentity、推論、変換失敗、overflow、表示、用途型、layout取得を固定した。
  実装が異なる間は互換warningやcanonical rewriteを開始しない。

### RCLP-D008: path separator

- 2026-09-19 revision: D013によりabsolute rootとstatic owner規則を改訂した。以下の初回判断のうち
  module内segment`.`、runtime member`.`、static item`::`は維持し、先頭`::`は正準形から外す。
- 証拠: parserのqualified identifierは`.` / `::`をともに受理し、内部名を`::`へ結合する。
  仕様上はmodule path、absolute root、member access、associated projectionが別roleである。
- 初回判断: module path segmentは`.`、absolute module rootだけ先頭`::`、value member accessは`.`、
  inherent / trait associated itemと`<Type as Trait>::Item`は`::`をgenerated formとした。
- 改訂判断: profile次版ではcurrent packageを`root`、toolchain builtinを`builtin`、dependencyを
  `package(Alias)`で明示する。module path内部は`.`、固定static ownerから宣言slotへの選択は`::`、
  runtime value memberは`.`とする。先頭`::`はreader-only compatibility候補であり、字面だけで
  `root` / `builtin` / `package`のいずれかへ変換しない。static/value間fallbackとcasing分類を禁止する。
- FixIt: AST roleだけで確定できるpathに限定する。名前解決が必要な曖昧pathはsemantic editとする。
- owner: parser AST / resolver / formatter / LSP generator。

### RCLP-D009: trait call surface

- 2026-09-19 revision: D013によりwitnessを明示する完全形を追加し、旧projection正準形を改訂した。
- 証拠: 型検査成功したlocal trait / impl example 38 sourceで、trait explicit 14件、trait receiver 7件、
  inherent receiver 30件を確認した。専用fixtureではexplicit / receiver trait methodが同じcalleeと
  impl identityへ収束し、trait associated、inherent receiver、inherent associatedを別kindへ解決した。
- 判断: `approved`。trait receiver methodのgenerated formは`Trait::method(receiver, ...)`、trait
  associated functionは`Trait::function(...)`、inherent receiver methodは`receiver.method(...)`、
  inherent associated functionは`Type::function(...)`とする。
- 互換性: trait receiver sugarはacceptedのまま維持するが、公式generatorは出力しない。現時点では
  deprecated warningを出さない。
- 改訂判断: `Trait::method(receiver, ...)`はtrait slotとSelf推論を表す省略形として維持する。
  Selfとtrait引数をsourceへ固定する完全形は`via(Trait for Type)::method(receiver, ...)`とする。
  associated type / constは`via(Trait for Type)::Item` / `::CONST`を生成形とする。receiver無しtrait
  functionはwitnessが一意と証明できる場合だけ`Trait::function(...)`を生成し、明示制約を持つsourceを
  省略形へ縮めない。inherent receiverは`receiver.method(...)`、receiver無しは`Type::function(...)`、
  unbound inherent method値は`Type::method`とする。
- FixIt: syntax-only formatterでは変換しない。resolved trait / impl identityを再検証するsemantic code
  actionだけを許す。
- owner: resolver / typed AST / formatter / LSP。

### RCLP-D010: stdlib / package alias

- 証拠: logical catalogは259 entries、v3 family projectionは137 surfaces / 263 aliases。
  qualified compatibility spellingは全sourceで86種類・131件。`removalAuthorized: true`は0件。
- 全件分類: 同義spelling 187、role / boundary差65、historical semantic fallback 7、未分類0。
  裸名1,647 lexical hitsはalias利用の証拠にならないためfalse positive観測として分離する。
- 判断: `constructor-alias` / `callable-path` / `constant`はspelling lifecycle、
  `boundary-forwarder` / `package-relocation`はAPI境界lifecycleとして別管理する。portable APIの正準rootは
  `std.*`とし、`official.*` / `profile.*` / `internal.*`は所有境界であって単純aliasとみなさない。
- FixIt: spellingだけで意味保存できるentryに限定する。target profileやpackage dependencyが変わる移行は
  semantic editまたはmanual migrationとする。
- owner: contracts / resolver / diagnostics / package system。
- 注意: `Core.*`等の旧namespaceはcurrent registryで受理を証明できず、存在を推定してはならない。

### RCLP-D011: formatter未対応時

- 証拠: current `FormatMode`は`SyntaxAwareSelectedSlice`と`NormalizationOnly`の2状態で、前者は
  semantic fingerprint一致を確認するが、stable syntax全体のcanonical coverageを意味しない。
  library / CLI各4件のfixtureでcurrent分岐、idempotence、stale source拒否、reportを固定した。
- 判断: machine statusを`canonical` / `normalization_only` / `unchanged` / `failed`に分ける。
  canonicalは完全parse、対象profile coverage、意味fingerprint一致、idempotence成立時だけ返す。
- FixIt: 対象外。失敗・未対応時はsourceを破壊せず、canonical成功と報告しない。
- owner: formatter API / CLI report schema。

### RCLP-D012: warningからerrorへの移行

- 証拠: match guardだけが現状deprecated warningを持ち、他aliasの多くはsilent acceptanceである。
  stdlib catalogは削除承認済みentryを持たない。
- 判断: default profileではwarning、strict profileではerror。defaultでerrorへ上げる条件は、
  canonical writerと安全なmigration手段が提供済み、公式corpusの利用0、最低1 release cycleの告知、
  external compatibility観測完了のすべてとする。削除には別途`removalAuthorized`承認を要求する。
- FixIt: entry固有の`fix_kind`に従い、安全性を一括仮定しない。
- owner: release policy / diagnostic registry / compatibility catalog。

### RCLP-D013: root / static selection / runtime member / witness

2026-12-05 JST 追記。標準と自パッケージの `use` の起点、および通常のモジュール・型・値の選択はN193の方針に従う。 [N193の採用仕様](../source/decisions/rationale.md#n193-名前参照の起点とドット表記)

- 入力: Reml path・member再設計調査。
- 判断: 調査の推奨案Iを採用する。
- 正準role:
  1. module containmentとanchored path内部は`.`。
  2. runtime valueのfield / inherent receiver操作は`.`。
  3. static ownerから宣言slotへの選択は`::`。
  4. current package / builtin / dependencyの起点は`root` / `builtin` / `package(Alias)`。
  5. trait witnessの明示は`via(TraitRef for Type)::item`。
  6. generic ownerを式位置で選択する場合は`type(Generic<Type>)::item`。
  7. effect operationは`perform effect.path::operation(args)`。
  8. qualified declaration名を生成せず、`module app.api`内のsimple declarationとして所有を表す。
- 名前解決: static namespaceとvalue namespaceを分離し、片方で失敗しても他方へfallbackしない。
  casingをowner kindの判定へ使用しない。裸static headはcurrent module宣言または明示useの固定bindingに限る。
- import: namespace importとitem importを区別し、正準useはanchorを明示する。旧base entryの公開面展開は
  versioned公開面を解決するsemantic migrationとし、文字列置換しない。
- compatibility: 先頭`::`、旧dot static selection、旧colon value selection、trait receiver、
  `<T as Tr>::Item`、qualified declarationは役割別compatibility候補とする。warning開始とstrict error化は
  migration tool・fixture・猶予条件を満たしたmilestoneで別途有効化する。
- formatter: 新構文のAST roleからの出力はsyntax-only。旧構文からの変換はDefId、witness、effect、
  evaluation plan、package lockを再検証するsemantic editとする。未証明時はcanonical成功を返さない。
- PMW-0追補decision（2026-09-19）:
  1. `root` / `builtin` / `self` / `super`はpath headで後続`.`を伴う場合、`package`は
     `package(Alias).`、`via`は`via(TraitRef for Type)::`、`type`は`type(TypeExpr)::`の形に限り
     contextual keywordとする。それ以外の位置では通常identifierとして扱い、casingでは判定しない。
  2. `for`は`via(...)`内部だけのcontextual separatorであり、通常identifier namespaceを予約しない。
  3. receiver metadataは宣言DefIdに`none` / `value` / `mutable_value`として固定し、impl、call site、
     formatterが再推測しない。trait receiver糖衣もこのmetadataとresolved witnessが揃う場合だけ解決する。
  4. role registryの正準nodeは`path_anchor`、`module_descend_separator`、`static_slot_separator`、
     `runtime_member_separator`、`witness_owner`、`generic_type_owner`、`effect_operation_separator`、
     `declaration_ownership`とし、static/valueの探索失敗を相互fallbackさせない。
  5. generic static ownerは常に`type(TypeExpr)::item`であり、`MemoryLayout<T>`にも同じ規則を適用する。
  6. canonical fixtureとlegacy fixtureは同じ期待ASTとして混在させず、class、期待role、migration kindを
     manifestで分離する。
- owner: parser / CST / resolver / typeck / formatter / LSP / package / effect / test discovery。
- 実装計画: RCLP-D013 migration plan。
- PMW-0 close evidence: canonical / legacy role fixture manifestと
  `reml.canonical-language-profile/1` contractが、全role、owner、diagnostic、migration kindを分離して保持する。

## 3. RCLP-G0 closure

D001〜D012をapprovedとして固定した。D007はG0 close時点ではowner・再開条件付きdeferredだったが、
2026-09-19追補で公開型体系をapprovedへ更新した。
全alias候補の分類はalias候補分類台帳、
formatter現状はcurrent formatter mode matrixを
証跡とする。RCLP-0ではaccepted syntax、formatter output、stdlib lifecycle entryを削除していない。

## 4. 追補: ラムダの表記（2026-12-27）

- 判断: ラムダの正準表記を `(params) => body` とし、引数が1個の名前か `_` だけなら括弧を省けることにする。縦棒の `|params| body` と `|| body` は、互換期間を置かずに拒否する。
- 型: 仮引数の型と戻り値型は `(x: int) -> int => body` のように書ける。`match` のガードと生成節の反復元では、括弧の外にある最初の `->` を区切りとして読む。`fn(...) { ... }` と `fn(...) = expr` も引き続き使える。
- レコードの欄だけで使えた `{ f: (x) -> body }` は、文法にない書き方だったので取り除く。
- 理由: 縦棒は `||` 演算子、直和型、`match` のアームの区切りと同じ記号で、引数のないラムダが `||` 演算子に見えていた。
- 登録: `syntax.lambda.untyped-form` と `compat.lambda.bar`（`language.lambda.bar_retired`、書き換え案あり）。
- 版: プロファイルは7のままにする。版を上げると lock ファイルの edition も変わるが、旧表記を読み続ける版を設けないため、分ける必要がない。
- 規則の正本は[無名関数（ラムダ）](../values/expressions.md#c5-無名関数ラムダ)と[文法](../grammar/grammar.md#4-式)である。
- owner: parser / diagnostic / formatter / language spec。
