# 形式文法（EBNF）

Reml の生成規則を定めます。名前解決、型・効果の検査、評価の規則は、各機能の章を参照してください。

[構文別の適合例](cases/core/README.md)と[規則ごとの入力と期待値](../../tests/conformance/matrix.md)を使って、受理する構文と拒否する構文を確認できます。

<a name="15-形式文法bnf"></a>

[記法](#0-記法)と[トップレベル](#1-トップレベル)から読み始められます。旧構文一覧を参照した場合も、生成規則はこの章に従います。

| 確認したいこと | 参照先 |
| --- | --- |
| ソース単位と宣言 | [`CompilationUnit`・`TopDecl`](#1-トップレベル)、[宣言](#2-宣言)、[`TestDecl`](#第一級test宣言) |
| 文とブロック | [`Stmt`・`StmtSep`・`Block`](#3-文とブロック)、[`TestBlock`](#テストブロック) |
| 式・パターン・型 | [`Expr`・`PipeExpr`](#4-式)、[`MatchArm`](#4-式)、[`Pattern`](#5-パターン)、[`Type`](#6-型式) |
| 字句、予約語、文末 | [ソーステキストと字句](../source/source-text.md) |
| 式・パターンの評価 | [式と評価](../values/expressions.md)と[パターン](../values/patterns.md) |
| 型の同一性、推論、トレイトの要求 | [値と型](../values/values-and-types.md)、[型推論](../values/type-inference.md)、[トレイト](../values/traits.md) |
| 効果、所有権、安全性の条件 | [効果と Capability](../control/effects.md)と[束縛と所有権](../control/bindings-and-ownership.md) |
| 属性の登録名・対象・引数の条件 | [属性契約](../compile-time/attributes.md) |

**後続決定との同期。** 本章に残った古い表記は、対応する決定と説明章を照合して改めます。

importの起点は、標準ライブラリの層 `base`、`std`、`vendor` と、`package`、`package(Alias)` です。 [N193の設計決定](../source/decisions/rationale.md#n193-名前参照の起点とドット表記)

未確定の差は実行台帳のE06と関連課題に記録します。

parserが受理することだけを理由に、未記載の構文を正準形へ追加するものではありません。

## 0. 記法

以下の表は生成規則の読み方を示します。記号をソースへ書くかどうかは、引用符の有無で区別してください。

この章では、選択・省略・繰り返しを表せる EBNF を使います。

次の記号は文法を説明するためのもので、引用符で囲んだ終端記号と区別します。

| 記法 | 読み方 |
| --- | --- |
| `A ::= B` | 非終端記号 `A` を、右辺 `B` で定義します |
| `A B` | `A`、`B` の順に並べます |
| `A \| B` | いずれか一方を選びます |
| `( ... )` | 文法上のまとまりです。括弧そのものをソースへ書く場合は `"("` / `")"` と表します |
| `{ ... }` または `X*` | 0回以上繰り返します |
| `{ ... }+` または `X+` | 1回以上繰り返します |
| `[ ... ]` または `X?` | 省略するか、1回だけ置きます |
| `"token"` | 終端記号です。引用符内の字句をソースへ記述します |
| `CamelCase` | 非終端記号です。対応する生成規則または字句定義を参照します |
| `/* ... */` | 文法の説明です。これ自体を空文字や任意のトークンとする生成規則ではありません |

たとえば `ModuleHeader? UseDecl* TopDecl*` は、省略可能なヘッダ、0件以上のimport、0件以上の宣言を、この順に並べる形です。

`?` / `*` / `+` は直前の要素へ作用します。

ソースの演算子として書く場合は、`"?"` / `"*"` / `"+"` のように引用符で囲みます。

字句の定義は、次のように読み合わせます。

| 記号 | 定義の所在・意味 |
| --- | --- |
| `Ident` / `UpperIdent` / `LowerIdent` | [リテラル & 字句要素](#7-リテラル--字句要素)と[識別子とキーワード](../source/source-text.md#a3-識別子とキーワード)。`LowerIdent` は `UPPER_IDENT` 以外の識別子であり、ASCIIの小文字だけに限りません |
| `StringLiteral`などのリテラル | [リテラル & 字句要素](#7-リテラル--字句要素)、[データリテラル](../source/source-text.md#a4-データリテラル)、[文字・文字列の規則](../values/text-and-unicode.md) |
| `NL` | [リテラル & 字句要素](#7-リテラル--字句要素)の文末記号。改行と`;`、式を継続する改行の条件は[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)に従います |

空白とコメントは[空白・改行・コメント](../source/source-text.md#a2-空白改行コメント)に従って処理します。

改行をすべて無条件に捨てるわけではありません。

行末が文を終えるか、式の一部として続くかは[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)で確認してください。

文書内の定義が不足する非終端記号の整理はF66で継続します。 実行台帳のF66

## 1. トップレベル

最初にファイル全体の並びを示し、次にモジュールパス・import・属性の条件を説明します。構文の形と、解析後に行う検査を分けて読みます。

`CompilationUnit` は1ファイルの構成を表します。

ヘッダは高々一つで、その後にimportを置き、続けて通常の宣言またはtest宣言を置きます。

通常宣言の後にimportを置く形は含みません。

ヘッダ省略時のidentityや、複数sourceを結合する条件は[モジュールとインポート](../source/modules.md#b1-モジュールとインポート)で確認してください。

```ebnf
CompilationUnit ::= ModuleHeader? UseDecl* TopDecl*
TopDecl         ::= PubDecl | TestDecl

ModuleHeader   ::= "module" ModulePath NL
ModulePath     ::= Ident { "." Ident }

UseDecl        ::= ["pub"] "use" UseTree NL
UseTree        ::= UsePath ["as" Ident]
                 | UsePath "." UseBrace
UsePath        ::= RootPath
                 | RelativePath
RootPath       ::= "std" ["." ModulePath]
                 | "package" ["(" Ident ")"] "." ModulePath
RelativePath   ::= RelativeHead "." ModulePath
RelativeHead   ::= "self"
                 | SuperPath
SuperPath      ::= "super" { "." "super" }
UseBrace       ::= "{" UseItem { "," UseItem } [","] "}"
UseItem        ::= Ident ["as" Ident] [ "." UseBrace ]

PubDecl        ::= Attrs? ["pub"] Decl NL*
/* TestDeclの定義は、章末「第一級test宣言」を参照。 */
Decl            ::= ValDecl
                  | ComptimeLetDecl
                  | ConstDecl
                  | FnDecl
                  | ActivePatternDecl
                  | TypeDecl
                  | StructDecl
                  | TraitDecl
                  | ImplDecl
                  | ExternDecl
                  | EffectDecl
                  | HandlerDecl

Attrs           ::= AttrForm+
AttrForm        ::= "@" (AttrItem | "[" AttrItem { "," AttrItem } [","] "]")
AttrItem        ::= "cfg" "(" CfgPredicate [","] ")"
                  | Ident [AttrArgs]  /* cfg 以外 */
AttrArgs        ::= "(" [AttrArg { "," AttrArg } [","]] ")"
AttrArg         ::= Ident ":" Expr | Expr
CfgPredicate    ::= Ident ":" StringLiteral
                  | ("all" | "any") "(" [CfgPredicate { "," CfgPredicate } [","]] ")"
                  | "not" "(" CfgPredicate [","] ")"
                  | "(" CfgPredicate ")"
```

`Attrs` の位置で `@` に `[` が続くと、同じ付与先の[属性](../compile-time/attributes.md#1-正準構文と-namespace)を一つ以上まとめて指定できます。二つの字句の間に通常の空白やコメントを挟めます。囲みの中でも項目間のコンマは必須です。パターンの `pair @ [x, y]` の `@` は引き続き束縛を表します。

`ModulePath` は、`.`で区切ったモジュールの部分名です。

参照時には、現在のパッケージの `package`、標準ライブラリの `std`、依存先の別名を使う `package(Alias)`、相対参照の `self` や `super` を起点にします。

`super.super` は親へ二段遡る指定です。

到達する親の有無とpackageの境界は、名前解決で検査します。

`TopDecl`の`TestDecl`は通常の`PubDecl`には含めず、非公開のmodule itemとして扱います。

生成規則は[章末の第一級test宣言](#第一級test宣言)を定義元とし、同じproductionをここで重複定義しません。

importの枝は、次のように区別します。

| 形 | 導入する対象・条件 |
| --- | --- |
| `UsePath ["as" Ident]` | パスが指すモジュールまたは公開項目を導入します。`as` はローカルな別名です |
| `UsePath "." UseBrace` | モジュールや公開項目を列挙します。入れ子は、そのモジュール内の項目を列挙します |

対象の存在、可視性、導入名の衝突、定義の識別は名前解決で検査します。

`pub use` は再公開の形で、詳細は[可視性と `use` が導入するシンボル（名前制約）](../source/modules.md#b2-可視性と-use-が導入するシンボル名前制約)に従います。

属性の引数は位置引数と `name: value` の名前付き引数を含み、どの組合せを許すかは[属性カタログ](../compile-time/attributes.md#3-versioned-catalog)の個別スキーマで検査します。`@cfg` の照合条件は、論理演算子の内側でも `key: "value"` と書きます。

括弧内が空の形も、属性ごとの引数条件を免除するものではありません。

**旧導入表記。** `use` で起点に `root`、`builtin`、先頭の `::` を指定した場合や、項目区切りに `::` を使った場合は構文診断を出します。移行時には元の定義を確認し、上の `UsePath` とドットによる項目選択を使います。 [N193の設計判断](../source/decisions/rationale.md#n193-名前参照の起点とドット表記)

起点を省略した `use` は、参照先の起点を明示するよう案内します。`module` 見出しはパッケージ内の名前を宣言し、先頭の `::` や導入用の `self`、`super`、`package(Alias)` を拒否します。

2026-10-31に選定したCLIでは、旧表記、空の群、未使用のglob・未知itemが受理される一方、`super`の親判定にも経路差があります。

上の拒否条件を満たす実装・検査の追補は、実行台帳F19へ引き継ぎます。

warning開始や互換入力の一律拒否を、新たに決定したものではありません。

### 1.1 共通構成要素

型パラメータと型引数の形を先に確認し、whereが表す要求と型検査との関係へ進みます。

```ebnf
GenericParams   ::= "<" Ident { "," Ident } ">"
GenericArgs     ::= "<" Type { "," Type } ">"
WhereClause     ::= "where" Constraint { "," Constraint }
Constraint      ::= Type ":" TraitRef
```

`GenericParams` は宣言が導入する型パラメータ名、`GenericArgs` は型の参照時に与える型引数です。

上の基本形では、どちらも1個以上を並べます。スコープと具体化は[型変数とスコープ（ジェネリクス）](../values/type-inference.md#a3-型変数とスコープジェネリクス)、型引数の個数の検査は[種（Kind）（型の型の確認）](../values/type-inference.md#a5-種kind型の型の確認)を参照してください。

`WhereClause` は型・traitの要求を付けます。`TraitRef`は[宣言](#2-宣言)で定義します。

`where` の制約は `where T: Trait` の形で、一つの制約にトレイトを一つ書きます。型引数を持つトレイトは `where T: Convert<U>` のように書きます。`+` などの演算子を型パラメータに使うときの制約は、[型パラメータの演算](../values/traits.md#generic_operators)に示します。意味は[トレイトを用いた型の制約（`where` 句）](../values/traits.md#b3-トレイトを用いた型の制約where-句)が定めます。

要求が満たされるかの検査は型システムの規則であり、生成規則だけでは判定しません。

空の型パラメータ列、末尾コンマ、制約の区切りの正準形と互換入力は F113 に記録しています。 実行台帳

## 2. 宣言

まず各宣言の形を示し、その直後に適用条件と意味検査を説明します。実装との差は「照合」の注記と課題IDで追跡します。

[トップレベル](#1-トップレベル)の `Decl` から参照する宣言を示します。値束縛、通常の関数、型・trait・impl、外部関数、効果とhandlerを分けて読みます。

`AssignStmt` と `DeferStmt` は宣言とは別の文であり、ここに定義があることだけでトップレベルへ置けるわけではありません。ブロック内の配置は[文とブロック](#3-文とブロック)に従います。

**値束縛・定数・再代入・後始末**

```ebnf
ValDecl         ::= ValBinding NL
ValBinding      ::= ("let" | "var") Pattern [":" Type] "=" Expr
ComptimeLetDecl ::= "comptime" "let" Ident [":" Type] "=" Expr NL
ConstDecl       ::= "const" Ident ":" Type "=" Expr NL
AssignStmt      ::= LValue AssignOp Expr
AssignOp        ::= "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "**="
                  | "&=" | "|=" | "^=" | "<<=" | ">>=" | "&&=" | "||="
DeferStmt       ::= "defer" (AssignStmt | Expr)
```

`ValDecl` はパターンで値を束縛し、型注釈は省略できます。`var` の再代入には文の位置で `=` または複合代入記号を使います。複合代入記号の文字は続けて書きます。`let` の再代入は不変束縛違反です。`defer` には再代入も指定できます。 [複合代入の評価順](../values/expressions.md#複合代入)

パターンの型と網羅性は[パターンと `match` の静的検査](../values/patterns.md#パターンと-match-の静的検査)、代入対象の条件は[値の置換と格納先への書き込み](../control/bindings-and-ownership.md#値の置換と格納先への書き込み)の規則に従います。`Pattern` や `LValue` という形だけで、すべての束縛・代入が許可されるわけではありません。

添字を含む左辺は `LValue` として解析します。対象の型と書き込み権限で、`xs[i]` を更新できるかを判定します。たとえば `var xs: int[3]` の要素には直接書き込めます。 [配列とスライスへの書き込み](../control/bindings-and-ownership.md#値の置換と格納先への書き込み)

`ConstDecl` は単純名と型注釈を必須とします。所有者は `module` ヘッダで表します。

`ComptimeLetDecl` はモジュールに名前付きのコンパイル時値を宣言します。公開する場合は `pub comptime let` と書きます。 [名前付きコンパイル時値](../compile-time/comptime.md#2-名前付きコンパイル時値)

旧 `QualifiedName` による宣言名は、[RCLP-D013](../decisions/language-profile.md)に従う互換入力の照合対象です。受理される旧名を、正準の新しい宣言形へ混ぜません。

トップレベルの初期化と結果の保持は[モジュール値の初期化](../source/modules.md#モジュール値の初期化)、文末の `NL` は[記法](#0-記法)と[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)を参照してください。

`defer expr` は、現在のブロックを抜ける際に実行する後始末の予約です。複数の予約は逆順（LIFO）で実行します。

正常完了、`return`、`try`、`panic`、`break`、`continue` と後始末の関係は [ブロックと変数スコープ](../values/expressions.md#c6-ブロックと変数スコープ) と [リソース安全（`defer`）](../control/failure-and-cleanup.md#d3-リソース安全defer) に従います。

**通常の関数の基本形**

```ebnf
FnDecl          ::= FnSignature FnBody
FnBody          ::= "=" Expr | Block
FnSignature     ::= "fn" Ident [GenericParams] "(" NamedParams? ")" [RetType] [WhereClause] [EffectAnnot]
NamedParams     ::= NamedParam { "," NamedParam } [","]
NamedParam      ::= Param | Ident BindingIdent ":" Type ["=" Expr]
BindingIdent    ::= Ident
Params          ::= Param { "," Param }
Param           ::= Pattern [":" Type] ["=" Expr]
RetType         ::= "->" Type
EffectAnnot     ::= "!" "{" EffectTags? "}"
EffectTags      ::= EffectTag { "," EffectTag } [","]
EffectTag       ::= EffectTagHead { "." EffectTagSegment }
EffectTagHead   ::= Ident | "unsafe"
EffectTagSegment ::= Ident
```

関数は単純名で宣言し、所有モジュールはヘッダで示します。本体は `= Expr` または `Block` のいずれかです。

ブロックの値・スコープは[ブロックと変数スコープ](../values/expressions.md#c6-ブロックと変数スコープ)、型と戻り値は[関数宣言](../values/expressions.md#関数宣言fn)と[型推論](../values/type-inference.md)の規則に従います。

| 部分 | 読み方・条件 |
| --- | --- |
| `GenericParams` | 宣言が束縛する型パラメータです。型引数やtrait要求との区別は[共通構成要素](#11-共通構成要素)を参照します |
| `NamedParams?` / `NamedParam` | 引数は0個以上です。明示ラベルと内部の単純な束縛名を並べる場合は型注釈を伴います。`BindingIdent` は変数に使える単純名で、`_` とレシーバーの `self` を除きます。通常の `Param` はパターンと、省略可能な型注釈・既定式を持ちます |
| `RetType` | 戻り値の型注釈です。省略時の推論と、明示した型に本体が適合するかどうかは型規則で扱います |
| `WhereClause` | [共通構成要素](#11-共通構成要素)の型・trait要求です。要求の構文と、それを証明できるかの検査を分けます |
| `EffectAnnot` | 効果タグの集合を記述します。`unsafe` や `io.async` もタグとして使えます。タグの意味や利用条件は[効果タグの分類](../control/effects.md#効果タグの分類)を参照してください |

通常の生成規則に含まれない修飾は[`unsafe` の境界](../boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)を参照してください。外部関数とメソッドは、それぞれの宣言規則に従います。

修飾を付けたこと、署名を解析できたこと、各実行方式で実行できることは別に確認します。

空の `EffectTags` は `!{}` と書き、空の効果上限を指定します。注釈を省略した場合は、関数本体と呼出し先から効果を推論します。 [効果行の型付け](../control/effects.md#c6-副作用effectシステムへの接続)

効果注釈は一つだけ書き、`where` 句がある場合はその後ろに置きます。

**アクティブパターン**

```ebnf
ActivePatternDecl ::= "pattern" "(|" Ident ("|)" | "|_|)")
                      "(" ActiveParamList? ")" "=" Expr NL
ActiveParamList ::= Param { "," Param }
```

完全パターンの名前は `(|Name|)`、部分パターンの名前は `(|Name|_|)` です。閉じ方は二つの選択肢であり、部分パターンの末尾へさらに `|` を加えません。引数は前述の `Param` と同じ型注釈・既定式の形を使います。

部分パターンは `Option<T>` を返し、`Some` は一致、`None` は不一致を表します。完全パターンは変換後の値 `T` を返します。

適用・網羅性は[宣言の種類](../source/modules.md#b4-宣言の種類)、効果は[アクティブパターンの効果扱い（ドラフト）](../values/patterns.md#c3-アクティブパターンの効果扱いドラフト)に従います。型としての `Option` と、本体に直接constructorが現れるかを区別してください。

helper経由の返却や効果伝搬の実装差はF31で扱い、`Result`を部分パターンの任意の代替にはしません。

**型宣言とバリアント**

```ebnf
TypeDecl        ::= "type" TypeDeclBody NL
TypeDeclBody    ::= "alias" Ident [GenericParams] "=" Type
                  | Ident [GenericParams] "=" SumType
                  | Ident [GenericParams] "=" "new" Type
SumType         ::= ["|"] Variant { "|" Variant }
Variant         ::= Ident ["(" Types? ")" | RecordType]
Types           ::= Type { "," Type }
```

| 形 | 宣言するもの | 型の扱い |
| --- | --- | --- |
| `type alias Name = Type` | 既存の型の別名 | 元の型と同じ型です |
| `type Name = SumType` | バリアントを持つADT | 引数なし、タプルpayload、record payloadを区別します |
| `type Name = new Type` | 元の型を包むニュータイプ | 元の型とは別の型です。明示的なconstructorで包みます |

和型は、先頭の`|`を省略でき、1件以上のバリアントを並べます。たとえば `Empty` は引数なし、`Present(int)` はタプルpayload、`User { name: string, age: int }` はrecord payloadを持つ宣言形です。

record payloadの定義には[型式](#6-型式)の `RecordType` を参照します。値を作るconstructor呼出しと、型宣言でpayloadを記す構文を混同しないでください。

これらの形は、既存の[代数的データ型（ADT）の生成](../values/values-and-types.md#e2-代数的データ型adtの生成)と[合成型（データ構造の表現）](../values/values-and-types.md#a2-合成型データ構造の表現)へ同期したものです。aliasの展開、ニュータイプの型区別・ABI、constructor値の利用は各型契約に従います。F29・F62・F63に残る実装差や、基本形に展開していない型宣言の扱いは台帳へ引き継ぎます。現在受理される綴りだけで、aliasと名目的な型を同一視しません。

> **型分類の制限。** 単一バリアントは先頭に `|` を付けると和型であることが明確です。先頭の区切りを省いたときの分類差と、`alias` を伴わない構造レコードの扱いは F63・F114 を参照してください。 実行台帳

**C 互換構造体**

```ebnf
StructDecl      ::= "struct" Ident "{" StructField { "," StructField } [","] "}"
StructField     ::= Ident ":" Type
```

宣言は共通の属性と公開範囲の指定を使います。構造体は少なくとも一つのフィールドを持ちます。また、フィールド名が重複しないことと、対象 C ABI で配置できる型かどうかを検査します。 [構造体の宣言](../boundaries/native-interop.md#c-互換構造体の宣言struct)

**traitの要求とimpl**

```ebnf
TraitDecl       ::= "trait" Ident [GenericParams] [":" TraitRef { "," TraitRef }] [WhereClause] TraitBody
TraitBody       ::= "{" TraitItem* "}"
TraitItem       ::= Attrs? (TraitFnItem | TraitPropItem | AssociatedConstDecl | AssociatedTypeDecl)
TraitFnItem     ::= FnSignature ["=" Expr | Block] [";"]
TraitPropItem   ::= "prop" Ident ":" Type [PropBody] [";"]
PropBody        ::= "=" Expr | Block
AssociatedConstDecl ::= AssociatedValueHead Ident ":" Type ["=" Expr] [";"]
AssociatedValueHead ::= "const" | "comptime" "let"
AssociatedTypeDecl ::= "type" Ident [":" TraitRef { "," TraitRef }] ["=" Type] [";"]

ImplDecl        ::= "impl" [GenericParams] ImplHead [WhereClause] ImplBody
ImplHead        ::= TraitRef "for" Type | Type
TraitRef        ::= NamePath [GenericArgs]
ImplBody        ::= "{" ImplItem* "}"
ImplItem        ::= Attrs? (["pub"] FnDecl [";"] | ImplPropItem | ValDecl | AssociatedConstImpl | AssociatedTypeImpl)
ImplPropItem    ::= ["pub"] "prop" Ident ":" Type PropBody [";"]
AssociatedConstImpl ::= AssociatedValueHead Ident ":" Type "=" Expr [";"]
AssociatedTypeImpl ::= "type" Ident "=" Type [";"]
```

traitの項目は、要求する関数、関連定数、関連型です。関数に本体がなければ実装側への要求となり、`= Expr` または `Block` があれば既定実装です。関連定数・関連型にも既定値・既定型を記せます。

`comptime let` で宣言した関連値は、実装でも同じ評価段階を要求します。確定した実装の関連値は固定長配列の長さに指定できます。 [トレイトのコンパイル時関連値](../compile-time/comptime.md#3-トレイトのコンパイル時関連値)

文末は[記法](#0-記法)と[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)に従い、署名や既定実装の意味は[トレイト宣言の基本](../values/traits.md#b1-トレイト宣言の基本)で確認します。

`impl TraitRef for Type` はtrait要求を満たす実装、`impl Type` は型の固有実装です。固有implを置けるのは、所有条件を満たす同一moduleのnominal型です。

primitive型、構造型、型aliasに対して同じ形で固有implを許す規則ではありません。`pub fn`を置く場合の可視性は[可視性と `use` が導入するシンボル（名前制約）](../source/modules.md#b2-可視性と-use-が導入するシンボル名前制約)に従います。

**算出プロパティ。** `prop 名前: 型` は、引数のない読み取り専用の値を `trait` と `impl` で宣言します。`prop` はこの位置だけの語で、ほかの場所では通常の名前に使えます。`値.名前` で参照し、`()` は付けません。規則は[算出プロパティ](../values/traits.md#computed_property)を参照してください。

必要な項目の欠落・重複・余分な項目、signatureと型の不一致、implの重複、supertraitや関連型boundは意味検査の対象です。`TraitBody` / `ImplBody` が空を表せても、任意の要求を省略してよいわけではありません。既定項目やmarker traitの条件を含め、[関連項目と上位トレイト](../values/traits.md#関連項目と上位トレイト)の規則に従います。

関連型の取得は正準の `via(TraitRef for Type)::Item` を使い、名前の綴りだけでwitnessを選びません。

packageのlock・artifact条件と、MIR/AOT等の対応範囲も、文法による受理とは別に確認します。

**externとFFIの署名**

```ebnf
ExternDecl      ::= "extern" StringLiteral ExternBody
ExternBody      ::= ExternItem | "{" ExternItem* "}"
ExternItem      ::= Attrs? ExternSignature ";"
ExternSignature ::= FnSignature
                  | "fn" Ident [GenericParams] "(" Params "," "..." ")" [RetType] [WhereClause] [EffectAnnot]
```

ABI文字列の後に、単一の関数項目または同じABIの項目群を置きます。単一項目にも `@link_name` などの属性を付けられます。必要なライブラリを示す `@link` は、`extern` の前に置きます。上の可変長引数形では、固定引数の後に `, ...` を置きます。これは[宣言の種類](../source/modules.md#b4-宣言の種類)を示すもので、backendでの選定・結合・実行の保証ではありません。

外部symbol、ABI/callconv、target、pointerの所有権、戻り値などは[FFI](../boundaries/native-interop.md#45-ffi)の契約に従います。呼出しに必要な `unsafe` 境界と `ffi` 効果は[FFI と unsafe ブロック](../boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)を参照してください。

現行backendはvariadicを拒否します。空のextern群や修飾の全形、通常の `FnSignature` との差はF66・F113、unsafe検査等の実装差はF30で照合します。

署名を解析できたことだけで、外部関数を安全に呼び出せるとは扱いません。

**効果とhandlerの宣言**

次は操作集合とhandlerの基本形です。関数に効果を記録する `EffectAnnot` と、操作を発生させて継続を処理する構文は別です。操作の発生と再開は[式](#4-式)の `PerformExpr` と継続の呼出しを参照してください。

```ebnf
EffectDecl      ::= "effect" Ident ":" Ident EffectBody NL

EffectBody      ::= "{" OperationDecl+ "}"
OperationDecl   ::= Attrs? "operation" Ident ":" Type NL

HandlerDecl     ::= "handler" Ident HandlerBody NL
HandlerBody     ::= "{" HandlerEntry+ "}"
HandlerEntry    ::= "operation" Ident "(" HandlerParams? ")" HandlerBlock
                  | "return" Ident HandlerBlock
HandlerParams   ::= Param { "," Param }
HandlerBlock    ::= Block

```

**実験機能・metadata・権限。** この構文は[効果宣言とハンドラ構文（実験段階）](../control/effects.md#b5-効果宣言とハンドラ構文実験段階)と[効果宣言とハンドラ（`-Zalgebraic-effects`）](../control/effects.md#e2-効果宣言とハンドラ-zalgebraic-effects)の実験契約に従います。現行frontendでは `--experimental-effects` で確認します。flag、宣言metadata、実行権限は別の条件です。

| 条件 | 扱い |
| --- | --- |
| 実験構文の有効化 | flag省略または無効時は `effects.syntax.experimental_feature_required` のwarning対象です。2026-10-31の選定入力ではMIRも発行されませんでした |
| 正準の宣言metadata | `@effect_stage("experimental" \| "beta" \| "stable")` と、非空のrealm名を取る `@effect_realm(...)` を組にして指定します。inlineの `stage` 節へ置き換えません |
| 属性なしの旧宣言 | experimental互換laneの対象です。strict/release laneではmetadata欠落を意味検査エラーにします |
| realmと権限 | `local` は環境からの操作権限を要求しない計算効果です。他のrealmはRegistry・stage・同一IDのgrantに従います。効果タグだけで権限を与えません |

`operation`の型注釈は必須です。操作の戻り値型、`resume`へ渡す値の型、handler全体の結果型を分けます。

metadataのschemaと付与対象は[属性契約](../compile-time/attributes.md)、型・効果・Capability の条件は[効果と Capability](../control/effects.md)に従います。F34に残る実装差を、未知realmや不十分なgrantを許可する規則へ変えません。 実行台帳のF34

**handlerの各節。** 操作節の引数はpayloadと継続の束縛を表し、Unit payloadを省略する場合は `operation next(resume)` の形になります。`return value { ... }` は正常な完了値を処理する節で、省略時はその値を返します。

操作節が再開しない場合の扱い、再開した先の完了値、ワンショット制約、脱出と後始末は[効果宣言とハンドラ構文（実験段階）](../control/effects.md#b5-効果宣言とハンドラ構文実験段階)と[残余効果とハンドラ契約](../control/effects.md#残余効果とハンドラ契約)に従います。

`return`節からの `resume` は許可しません。

部分handlerの外側への伝播と、`@handles`が要求する完全性を区別します。2026-10-31の代表入力では、return節だけのhandlerも操作不足として拒否されました。

F32/F33/F35では、操作identity・節の網羅、再開結果、MIRの割当て情報と実行との対応を追跡します。構文の受理だけで、全engineのhandler対応を判断しません。

この節の `HandlerDecl` は `handle … with handler …` の内側にあるハンドラの形を示します。トップレベルの候補に含まれる独立宣言の利用条件は F33・F66 に記録しています。 実行台帳

**関連する構文。** Postfixの `?` は構文上は任意の式に付けられますが、型検査ではoperandを `Option` / `Result` に限定し、最内の関数またはlambdaの戻りcontainerと `Result` のerror型を一致させます。型付き実行グラフには専用文法を追加せず、通常の関数呼出しと型注釈を使います。詳細は[型付き実行グラフ](../../libraries/std/language-api-context.md#b8-型付き実行グラフ)と[効果と Capability](../control/effects.md)を参照してください。

### 第一級test宣言

宣言の形、名前と属性、検査文の制御、型検査と実行の境界を順に確認します。

`test`は、モジュール直下へ置く非公開のテスト宣言です。

通常関数の宣言や、`std.test`の値APIの呼出しとは分けます。

名前・可視性・終了型・実行時の制御は[第一級test宣言](../boundaries/tests.md#b01-第一級test宣言)、ID・profile・属性の契約は[第一級testのP0契約](../boundaries/decisions/first-class-testing.md)を参照してください。

<a name="テストブロック"></a>

```ebnf
TestDecl       ::= Attrs? "test" LowerIdent [StringLiteral] TestBlock NL*
TestBlock      ::= "{" { TestStatement StmtSep } [TestStatement] "}"
TestStatement  ::= Stmt | ExpectStmt | RequireStmt
ExpectStmt     ::= "expect" Expr
RequireStmt    ::= "require" Expr
```

`LowerIdent`の名前は必須、文字列の表示名は任意です。

表示名は安定したtest IDに含めません。

`Attrs`は宣言に先行する属性で、対象・引数・重複は属性ごとの契約で検査します。

`pub`、型parameter、引数list、return annotationをこの宣言形には付けません。

テスト本体からは、通常の関数と同様に、同じモジュール内の非公開項目を参照できます。`test` 宣言は通常プログラムの公開項目に含めません。

`Stmt`と`StmtSep`は[文とブロック](#3-文とブロック)の共通名です。

以前の未定義名`Statement` / `StatementEnd`を別の文法として要求するものではありません。

テスト本体では、各文を区切る `StmtSep` と、閉じ波括弧の直前に置ける最後の `TestStatement` を区別します。式を文として置く場合の終端とパーサーの対応は F23・F66 で追跡します。 実行台帳のF23・F66

`test` はモジュール直下の宣言位置で、`expect` と `require` はテスト本体の文頭で文脈キーワードとして認識します。三語は `LowerIdent` が許される位置でも使えます。検査文と同じ形になる呼び出しは `Checks.expect(value)` のように所属元を指定できます。

条件式の型は`bool`で、評価は各文につき一度です。

条件が偽なら、失敗を記録した後の制御が異なります。

| 文 | 条件が偽だった後の制御 |
| --- | --- |
| `expect` | 後続の文へ進む |
| `require` | 現在のtest本体を終了する |

どちらの場合も、登録済みの`defer`とfixtureの後始末を省略しません。

通常関数内でこれらの文を使うと`language.test.statement_outside_test`になります。

効果と後始末は[第一級テスト](../boundaries/tests.md#expect-と-require-の評価)、検査の API と fixture は[標準ライブラリ](../../libraries/std/test/reference.md)に従います。

**型検査と実行の境界。** 本体の終了型は`Unit`または`Result<(), TestFailure>`であり、`TestFailure`は`std.test.TestFailure`の正準identityへ解決します。

同名の利用者定義型で代用しません。

終了型を満たすことと、testが成功したことは別です。

型名の表示文字列だけで終了型を判定する差はF21、失敗の伝搬とharnessの対応はF127で追跡します。

`reml check`はtest本体も検査しますが、通常profileのproduction MIR/object/binaryからはtest本体とharnessを除きます。

test profileのharnessを生成できること、選んだengineで実行できること、runnerが結果・後始末・reportを正しく処理することは別に確認してください。

アサーションのない本体などに対する警告は[第一級テストの診断](../boundaries/tests.md#診断)を参照してください。

## 3. 文とブロック

`Block` と `TestBlock` は文の区切り `StmtSep` を共有します。テスト本体には [`TestBlock`](#テストブロック) を使い、`expect` と `require` の文を置けます。

`Block` は、複数の処理を一つの式としてまとめる波括弧です。ブロックの末尾まで評価した場合は末尾の `Expr` がブロックの値になり、末尾の式がなければ `()` になります。

内側の束縛のスコープ、shadowing、後始末は[ブロックと変数スコープ](../values/expressions.md#c6-ブロックと変数スコープ)に従います。

```ebnf
Block           ::= Attrs? "{" BlockElems? "}"
BlockElems      ::= { Stmt StmtSep } [Stmt]
StmtSep         ::= LineBreak | ";" { ";" }

Stmt            ::= ValBinding
                  | LetElseStmt
                  | ("try" | "keep") ("let" | "var") Pattern [":" Type] "=" Expr
                  | AssignStmt
                  | DeferStmt
                  | ReturnStmt
                  | Expr

LetElseStmt     ::= "let" Pattern [":" Type] "=" Expr "else" (Block | Expr)

ReturnStmt      ::= "return" Expr

LValue          ::= PostfixExpr | "*" Ident
```

`LineBreak` による文の区切りと式の継続は[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)に従います。閉じ波括弧直前の改行は、末尾式を閉じる空白として扱います。明示的な `;` で終えた式の値は捨てます。最後の `Stmt` が `;` のない式なら、その値がブロックの値になります。

`LetElseStmt` は、右辺を一度評価してパターンを照合します。一致した束縛は、同じブロックの後続の文で使います。不一致なら `else` の後ろを評価します。一つの式で抜ける場合はそのまま書き、複数の文を書く場合はブロックにします。`else` の後ろは `return`、`break`、`continue`、`panic` などで、すべての経路が処理を抜ける必要があります。通常の完了ができる場合は `language.let_else.must_diverge` です。ブロック内の文にだけ書けます。`var`、`try let`、`keep let` とモジュール直下の束縛には付けられません。右辺が `else` を持たない `if` で終わる場合、後ろの `else` はその `if` に属します。

```reml
fn first_or_zero(value: Option<int>) -> int {
  let Some(number) = value else return 0
  number
}
```

`ReturnStmt` は、現在の関数から `Expr` の値を返して早期脱出する形です。内側のブロックだけから抜ける操作ではありません。

[制御構文](../values/expressions.md#syntax-control-flow)の脱出と、C.6および1.3の後始末を読み合わせてください。

返却値の型は現在の関数またはラムダの結果型と整合させます。値を省略する形や式位置に現れる形のうち、この基本形に含まれないものは F116 に記録しています。 実行台帳

`break` と `continue` の配置と後始末は [制御構文](../values/expressions.md#syntax-control-flow) に従います。

`*name` は、直和型の書き込み借用が指す格納先を代入先に指定します。呼出しやフィールド参照のような `PostfixExpr` の代入可否は型検査で決まります。

`var` / `let`、代入先の型と効果の条件は[宣言の種類](../source/modules.md#b4-宣言の種類)/C.6と1.3に従い、代入を他の式の値として受理する実装との差はF58で扱います。

`expect` / `require` はtest本体の契約に分け、通常の `Stmt` には加えません。

**ブロックの属性。** `Attrs?` は波括弧の前の属性です。`@cfg`の採否・検査順は[属性（Attributes）](../compile-time/attributes.md#b6-属性attributes)、正準名・対象・引数は[属性契約](../compile-time/attributes.md)に従います。

任意の属性をblockへ付けられるという指定ではありません。

## 4. 式

優先順位の階層から、後置操作、値の構築、制御構文、native式、lambda、効果の構文へ進みます。

最初に、演算子の優先順位を表す階層を示します。`Expr` から右辺の非終端へ降りるほど強く結びつきます。括弧は `Primary` を通じてまとまりを変えます。

演算子の意味・型は[組み込み演算子の表](../values/expressions.md#d1-組み込み演算子の表)と[組み込み演算子トレイト（MVP対応）](../values/traits.md#b11-組み込み演算子トレイトmvp対応)、実行時の評価順は[評価の順序と短絡規則](../values/expressions.md#c9-評価の順序と短絡規則)を参照してください。

```ebnf
Expr            ::= PipeExpr
PipeExpr        ::= ReversePipeExpr { "|>" PipeStage }
ReversePipeExpr ::= OrExpr [ "<|" ReversePipeExpr ]
PipeStage       ::= CallExpr [ "<|" ReversePipeExpr ]
CallExpr        ::= [ "try" ] PostfixExpr [ "(" Args? ")" ]
Args            ::= Arg { "," Arg }
Arg             ::= [Ident ":"] Expr

OrExpr          ::= AndExpr { "||" AndExpr }
AndExpr         ::= EqExpr { "&&" EqExpr }
EqExpr          ::= RelExpr [("==" | "!=") RelExpr]
RelExpr         ::= RangeExpr [("<" | "<=" | ">" | ">=") RangeExpr]
RangeExpr       ::= BitOrExpr { (".." | "..=") BitOrExpr }
BitOrExpr       ::= BitXorExpr { "|" BitXorExpr }
BitXorExpr      ::= BitAndExpr { "^" BitAndExpr }
BitAndExpr      ::= ShiftExpr { "&" ShiftExpr }
ShiftExpr       ::= AddExpr { ("<<" | ">>") AddExpr }
AddExpr         ::= MulExpr { ("+" | "-") MulExpr }
MulExpr         ::= PowExpr { ("*" | "/" | "%") PowExpr }
PowExpr         ::= PowerOperand ["**" PowExpr]
PowerOperand    ::= { "-" } TightUnary { "as" CastType }
UnaryExpr       ::= "-" UnaryExpr | TightUnary
TightUnary      ::= PostfixExpr
                  | ("!" | "~" | "*" | "**") UnaryExpr
                  | ("yield" | "spawn" | "join" | "rec") UnaryExpr
                  | TryExpr
                  | "unsafe" UnaryExpr
TryExpr         ::= "try" Block | "try" UnaryExpr
ScopeExpr       ::= "scope" [ LowerIdent ] ( Block | "do" Expr )
RaceExpr        ::= "race" ( "with" RaceArm { RaceArm }
                           | "{" RaceArm { RaceArm } "}" )
RaceArm         ::= "|" [ "let" Pattern "=" ] Expr [ "->" Expr ]
```

| まとまり | 読み方 |
| --- | --- |
| `\|>`、論理、範囲、加減、乗除剰の反復 | 同じ段では左結合です。`a - b - c` は `(a - b) - c` になります |
| `ReversePipeExpr` の右側への再帰 | `f() <\| g() <\| x` は `f() <\| (g() <\| x)` です。`<\|` の左側は括弧付き呼び出し、その呼び出しを括弧で囲んだ式、またはそれらに `try` を付けた式です |
| 比較・同値の省略可能な1組 | 同じ段の連鎖を許しません。`a < b < c` と `a == b == c` は拒否し、複数条件なら比較ごとに分けて論理演算でつなぎます |
| `PowExpr` の右側への再帰 | `a ** b ** c` は `a ** (b ** c)` です。左辺の先頭の単項負号はべき乗全体に作用するため、`-2 ** 2` は `-(2 ** 2)` になります |

`CastType` は `as` に指定する型名または型適用です。型変換がある場合は、その直前の単項式に負号を適用してから変換します。`(-2) ** 2` では括弧内の単項式を底として使います。負の指数を表す `2 ** -3` は構文として受理します。 [優先順位表](../values/expressions.md#d1-組み込み演算子の表)

`CastType` は `i32`、`bool`、`char` などの小文字の基本型名も構文として受理します。同じ名前の型宣言がスコープにある場合はその宣言へ解決し、解決後の型に変換の規則を適用します。 [型の名前解決と変換](../values/values-and-types.md#a6-数値演算とキャスト型変換の挙動)

通常のオペランドは左から右に評価し、`&&` と `||` は短絡します。`|>` は最初の仮引数、`<|` は最後の仮引数に値を渡します。暗黙のレシーバーは数えません。

引数対応は[関数の呼び出しと引数](../values/expressions.md#c2-関数の呼び出しと引数)に従い、型の不一致・失敗伝播・効果はそれぞれの規則で検査します。

たとえば、範囲を構文上反復できることは、範囲の値を次のoperandにできるという型上の保証ではありません。

`..` と `..=` は同じ優先順位です。範囲式では両端を書き、`..=` は `..` と `=` の二つのトークンを一つの演算子として扱います。 [範囲の型](../values/values-and-types.md#a21-prelude-core型の公開分類)

キーワードの単項構文、`ScopeExpr`、`RaceExpr` は[並行処理](../control/suspended-computation.md#c61-非同期処理とタスク-async--await--spawn--join)の配置・型・効果に従います。`spawn (a + b)` と `spawn a + b` はまとまりが異なり、後者を「加算全体を起動する」とは読みません。

`scope` は、同じ行に `{` か `do`、または名前とそのどちらかが続くときだけキーワードです。`race` は、同じ行に `{` が続くか、同じ行の `with` に `|` が続くときだけキーワードです。`with` の後の `|` は次の行でも構いません。`if`、`while`、`for`、`match` の見出しでは、どちらも名前として読みます。見出しに書くときは丸括弧で囲みます。

`race` の枝の中で括弧の外にある `|` は、いつも次の枝の始まりです。枝の式に `|` 演算子や `match … with` を使うときは、丸括弧で囲みます。`race with` の枝は、文の終わり、`,`、`;`、外側の閉じ括弧、外側の `if` の `else` の前で終わります。`match` と `race` の枝に `race with` を書くときは、全体を丸括弧で囲むか、波括弧の形にします。

型名の選択など、ここで省略した句形と非規範的な構文一覧（1.1 の説明用スナップショット）の対応はF66で扱います。

比較・同値演算子は非結合で、べき乗は右結合です。優先順位は[組み込み演算子の表](../values/expressions.md#d1-組み込み演算子の表)に示します。

`<<` と `>>` の二文字は続けて書きます。型引数を閉じる `>>` は型の位置では二つの閉じ括弧です。中置位置の `**` はべき乗、前置位置の `**` は二重の逆参照です。`match` のアームを導く縦棒はアームの区切りです。

再代入には文の位置で `=` を使い、等値比較には `==` を使います。

次は、後置操作と基礎式の形です。`Primary` を起点に後置操作を順番に付け、`point().x` は呼出し結果のfield、`values()[0]` は呼出し結果の添字アクセスとして読みます。

後置操作のまとまりは[組み込み演算子の表](../values/expressions.md#d1-組み込み演算子の表)、受け手・引数・field式の評価順はC.9に従います。

```ebnf
PostfixExpr     ::= Primary { PostfixOp }
PostfixOp       ::= "." MemberIdent
                  | "." IntLiteral
                  | "." "{" UpdateField { "," UpdateField } [","] "}"
                  | "[" Expr "]"
                  | "(" Args? ")"
MemberIdent     ::= Ident | "match"

Primary         ::= Literal
                  | Ident
                  | ContextualConstructor
                  | TypeSelection
                  | ActivePatternApp
                  | ScopeExpr
                  | RaceExpr
                  | "(" Expr ")"
                  | TupleLiteral
                  | RecordLiteral
                  | TypedRecordLiteral
                  | ArrayLiteral
                  | Lambda
                  | IfExpr
                  | MatchExpr
                  | WhileExpr
                  | ForExpr
                  | LoopExpr
                  | LoopControlExpr
                  | UnsafeBlock
                  | EffectExpr
                  | AsmExpr
                  | LlvmIrExpr
                  | Block
                  | ComptimeExpr
                  | PerformExpr
                  | HandleExpr
                  | GroupedWithExpr

GroupedWithExpr ::= "with" WithBinding { "," WithBinding } [","] Block
WithBinding     ::= PostfixExpr "as" LowerIdent
ComptimeExpr    ::= "comptime" Block
TypeSelection   ::= "type" "(" Type ")" "." Ident
TupleLiteral    ::= "(" Expr "," Expr { "," Expr } [","] ")"
RecordLiteral   ::= "{" FieldInit { "," FieldInit } [","] "}"
TypedRecordLiteral ::= UpperIdent RecordLiteral
                     | Ident "." { MemberIdent "." } UpperIdent RecordLiteral
                     | ContextualConstructor RecordLiteral
FieldInit       ::= Ident [ ":" Expr ]
                  | StringLiteral ":" Expr
UpdateField     ::= Ident [":" Expr]
ArrayLiteral    ::= "[" [ListItem { "," ListItem } [","]] "]"
                  | "[" [Expr { "," Expr } ","] "*" "]"
                  | "[" Expr ";" ArrayLength "]"
ListItem        ::= "when" Expr "then" ListItem
                  | "for" Pattern "in" Expr "->" ListItem
                  | Expr
```

**呼出し・名前・添字。** `Args?` は引数0個以上、`Arg` の `Ident ":"` は名前付き引数です。仮引数の既定値は宣言側で `=` を使います。

`WithBinding` の後置式は括弧付き呼び出しで終わり、続く `as` はコールバックの仮引数名を導入します。複数の束縛は、最初の呼び出しが最も外側になるように、各呼び出しの追加の位置引数へ展開します。 [複数の呼び出しをまとめる with](../values/expressions.md#複数の呼び出しをまとめる-with)

`comptime { ... }` はブロックの結果をコンパイル時に確定する基礎式です。通常のブロックと同じ式位置に置けます。 [コンパイル時評価の契約](../compile-time/comptime.md#1-コンパイル時ブロック)

対応先・既定引数・重複/未知名/型の検査は[関数の呼び出しと引数](../values/expressions.md#c2-関数の呼び出しと引数)と[ガイドされる関数の型チェック](../values/type-inference.md#c42-ガイドされる関数の型チェック)に従います。

関数を表す式を評価した後、明示した引数を記述順に評価します。受け手や引数の並びを入れ替える実装差はF40/F43で継続します。

`.` でモジュール、型、値の項目を選択します。tupleの要素は `pair.0` のように0から始まる番号で取り出します。添字式 `xs[index]` には対象・要素型・範囲の検査を適用します。対象が `Map` か `Table` なら、`index` はキーとして扱います。 [キーを指定する `[]`](../values/values-and-types.md#キーを指定する-)

式の先頭に置く `.Variant` は、その式位置の期待型からバリアントを選びます。`Owner.Variant { field }` と `.Variant { field }` は、レコード引数を取るバリアントで使えます。行頭の `.Variant` は、前の行の式に続かない新しい式です。

`type(T).item` は `T` を型として解決して項目を選択します。同名の値がスコープにある場合も型を参照します。 [型に固有の実装](../values/traits.md#syntax-explicit-type-selection)

`MemberIdent` の `match` は非規範的な構文一覧（1.1 の説明用スナップショット）と同じ明示形です。

他の予約語をmember名として使う範囲と、tuple番号の字句と `IntLiteral` の対応はF66で照合します。

式・型名・パターンの旧項目区切り `::` は構文診断になります。明示witnessの `via` と効果操作の `perform` には専用の区切りを使います。 [ドットの名前解決](../source/modules.md#b1-モジュールとインポート)

修飾名の起点と項目選択の規則は[モジュールとインポート](../source/modules.md#b1-モジュールとインポート)に従います。`CallExpr` と `PostfixOp` の呼出しの重なりはF66、引数の末尾コンマ等はF113へ残します。

**失敗の伝播（`try`）。** 局所宣言の `try let` と `try var` は初期化式全体に作用します。`keep` は `let`・`var` の直前だけで文脈キーワードとなり、自動伝播の範囲内で使用できます。`keep(x)` は通常の呼び出しです。

`TryExpr` は括弧を取り除いたオペランドがブロックなら `try` ブロックとして解析します。`try ({ … })` も同じです。`try { … }` の直後にフィールド・添字・呼び出しを続ける場合は `(try { … })` と囲みます。波括弧で始まるレコード式はこの制限を受けません。`if`・`match` で始まるオペランドには `try (if …)`・`try (match …)` と括弧を付けます。`|> try f` については[パイプの評価順](../values/expressions.md#パイプの評価順と途中脱出)に従います。

他の `try` は単項構文です。成功時に `Option<T>` または `Result<T, E>` の中身を取り出し、失敗時に最内の関数またはラムダから戻ります。

`try get().value` は `get().value` を先に評価します。成功値にフィールド参照、添字、呼び出しを続けるときは `(try get()).value` のように括弧を使います。値の型、戻り先と後始末は [`try` による失敗の伝播](../control/failure-and-cleanup.md#c8-try-による失敗の伝播) と [`try` の型制約](../control/failure-and-cleanup.md#c61-try-の型制約) に従います。

**値をまとめる形。** 要素数と区切りは、次のように読み分けます。詳細は[タプル / レコード / 配列](../values/values-and-types.md#e1-タプル--レコード--配列)と[合成型（データ構造の表現）](../values/values-and-types.md#a2-合成型データ構造の表現)/A.4を参照してください。

| 形 | 要素数・境界 |
| --- | --- |
| `()` | 単位値です。[リテラル & 字句要素](#7-リテラル--字句要素)の `UnitLiteral` で定義します |
| `(expr)` / `TupleLiteral` | 前者は括弧付きの式、後者は2要素以上のtupleです。末尾コンマを付けても `(expr,)` は許可しません |
| `RecordLiteral` / `TypedRecordLiteral` | fieldの値を `name: expr`、既存の同名束縛を使う省略形を `name` と書きます。型名を前置する場合は、その定義とfieldの契約へ照合します。文字列のキー `"name": expr` は、期待する型が `Json` か `Map<string, T>` の位置だけで使えます。 [`Json` と `Map` のリテラル](../values/values-and-types.md#json-と-map-のリテラル) |
| `RecordUpdate` | 後置の `.{` の内側に一つ以上の `name: expr` または `name` を指定します。`name` は `name: name` と同じです。指定した既存フィールドを置き換えた新しい値を作ります。前置の `try` / `!` / `-` より強く結合するため、対象がそれらの式のときは `(try get()).{ a: 0 }` のように括弧を付けます |
| `ArrayLiteral` | 0要素以上です。要素型を揃えます。生成節を含むときは `List` になります。末尾の単独の `*` は `Buffer` を指定し、各要素には通常の式だけを許します。`[値; 長さ]` は同じ値を並べた固定長配列です。長さには型と同じ [`ArrayLength`](#6-型式) を使います。 [配列の繰り返し](../values/values-and-types.md#array-repeat) |

`ListItem` の最初の2形式を[生成節](../values/expressions.md#list-items)と呼びます。生成節は要素の位置だけに書けます。`for` の反復元に続く `->` は生成節を導き、`do` や本体ブロックは通常の `ForExpr` を導きます。内側の `match` のガードとアームはその式の一部です。

tuple・record・arrayの末尾コンマを許します。recordの省略形で使う名前は定義済みである必要があり、field式は記述順に評価します。

`match value with | { field: pattern } -> body` の波括弧は、`MatchArm` のレコードパターンです。`with` の直後の波括弧は、`|` で始まるアームをまとめる形です。`handle value with handler ...` では `HandlerLiteral` を読みます。

fieldの値の評価順とABIの格納順は別です。

`{}`のような空の波括弧は、期待する型が `Json` か `Map<string, T>` なら空の値になり、それ以外はブロックになります。この非空の `RecordLiteral` と区別し、[文とブロック](#3-文とブロック)のblockとの関係を確認してください。

**旧record表記。** 明示fieldを `:` へ同期しました。D003当初の `=` をreader-only互換候補とした記録は履歴として読み、現行[タプル / レコード / 配列](../values/values-and-types.md#e1-タプル--レコード--配列)/H・profile 5・parserの正準形へ混ぜません。

2026-10-31に選定したCLIでは `{ x = 42 }` は構文拒否でした。

通常の呼び出しや属性で名前付き引数を渡す場合も `:` を使います。仮引数の既定値は宣言側で `=` を使います。

未宣言の型名を前置したrecordの受理はF59、Slice/固定長Arrayと長さの差はF60、空配列の注釈とMVP推論の差はF61で継続します。構文・型検査の受理と、各engineでの値・所有権・失敗境界の検証は分けて読みます。

**条件分岐。** `if`には、`then`を使う形とブロックを使う形があります。どちらも[制御構文](../values/expressions.md#syntax-control-flow)の正式な構文です。

```ebnf
IfExpr          ::= IfThenExpr | IfBlockExpr | IfLetExpr | IfLetThenExpr
IfThenExpr      ::= "if" Expr "then" Expr ["else" Expr]
IfBlockExpr     ::= "if" Expr Block ["else" (Block | IfExpr)]
IfLetExpr       ::= "if" "let" Pattern "=" Expr Block ["else" (Block | IfExpr)]
IfLetThenExpr   ::= "if" "let" Pattern "=" Expr "then" Expr ["else" Expr]
```

値を一つの式で選ぶときは `then` の形式、枝に複数の文を書くときはブロックの形式を使います。条件が真偽値の場合も、パターンの照合の場合も、同じ2形式です。

条件は `bool` で、評価した条件が選ぶ枝だけを実行します。通常の値を返す枝同士は結果型を整合させます。

`else`を省略すると `else ()` を補います。省略した場合の型検査と実装との差はF44で扱い、異型の枝を許可する規則にはしません。

ブロック形式の `else` の後ろには、ブロックまたは別の `if` を置きます。単独の式を置く場合は `then` を使う形にします。結果の型、早期return、到達不能と後始末の条件は1.2、[制御構文](../values/expressions.md#c4-制御構文-if--match--ループ)/C.6に従います。

`if let` は右辺を一度評価してパターンを照合します。本体の束縛は一致した側でだけ有効です。不一致なら `else` 側を評価し、省略時は `()` を返します。

**パターンによる分岐。** `MatchExpr` は、対象を一度評価した後、1個以上のアームへ記述順に照合する形です。

```ebnf
MatchExpr       ::= "match" Expr ( "with" MatchArm { MatchArm }
                               | "{" MatchArm { MatchArm } "}" )
MatchArm        ::= "|" Pattern MatchArmTail "->" Expr
MatchArmTail    ::= MatchAlias? MatchGuard?
MatchGuard      ::= "when" Expr
MatchAlias      ::= "as" Ident
```

アームとビット OR の両方が同じ行にあるときの `|` の区切りは、構文仕様の規則に従います。 [ビット演算子](../values/expressions.md#d1-組み込み演算子の表)

パターンが一致し、guard がある場合は `bool` の guard が真になる最初のアームを選び、その本体だけを実行します。

各本体の結果型とパターンの網羅性は1.2の検査対象です。部分アクティブパターンが一致しない場合は次のアームへ進みます。形と適用条件は[パターンマッチの活用](../values/patterns.md#c3-パターンマッチの活用)と[パターン](#5-パターン)を読み合わせてください。

アームの別名は `when` の前に置きます。パターンで得た束縛はガードと本体から参照できます。選択肢全体に名前を付けるときは `(p | q) as name` と書きます。

波括弧形式は、対象式に続く `{` から対応する `}` までに、`|` で始まるアームを1個以上置きます。コンマやセミコロンをアーム間の区切りにすると構文エラーになります。アームのパターンや本体の内部では、それぞれの区切り規則に従います。入れ子のアームの所属は[制御構文](../values/expressions.md#syntax-control-flow)に従います。

`with` 形式でも、各アームは最初のアームを含めて `|` で始めます。

**旧guard表記。** 正準のキーワードは `when` です。D005当初は `if` をwarning付きの互換入力としましたが、現行profile 5とparserはその形を構文拒否します。旧案内は履歴として残し、現在もwarningだけで使えるとは読みません。条件分岐の `if` は別の構文です。

**反復。** `while`は各回の条件、`for`は反復する要素と束縛パターンを示します。`loop` は本体の式から実行を始めます。

```ebnf
WhileExpr       ::= "while" (Expr | "let" Pattern "=" Expr) ConditionalLoopBody
ForExpr         ::= "for" Pattern "in" Expr ConditionalLoopBody
ConditionalLoopBody ::= Block | "do" (AssignStmt | Expr)
LoopExpr        ::= "loop" Expr
LoopControlExpr ::= "break" BreakOperand? | "continue"
BreakOperand    ::= Expr
```

`while`の条件は `bool` で、最初から偽なら本体を実行しません。`while let` は照合した回の本体に名前を束縛し、不一致なら通常完了します。`for`は各要素へ `let` と同じ網羅的なパターンを適用し、束縛した名前をその回の本体で使います。整数範囲の `for` は始端から終端の手前まで昇順に走査します。`while` / `for`の通常完了値は `()` であり、本体の最後の値をループの値にはしません。型・効果と本体のスコープは[制御構文](../values/expressions.md#c4-制御構文-if--match--ループ)および1.2に従います。

`do` の直後の `AssignStmt` は再代入一文を含むループ本体ブロックに展開します。`Expr` に含まれるブロック式も本体に置けます。複数の文を並べる場合は通常の `{ ... }` を使います。現行パーサーは `for` とパターンを伴わない `while` で、ヘッダとの境界が取れる場合に `do` を省いた式本体も受理します。

`break` と `continue` は同じ実行境界にある最も内側のループの本体で使います。`BreakOperand` は `loop` を対象とするときに指定できます。オペランドの開始は `break` と同じ論理行に置きます。

**unsafeの範囲。** `unsafe` は、通常の安全性検査だけでは扱えない操作を置く範囲です。

```ebnf
UnsafeBlock     ::= Attrs? "unsafe" Block
```

本体で生じる `ffi` / `syscall` 等の効果は外側へ伝搬し、必要なCapabilityは各操作の契約で検査します。`unsafe`の表記そのものは権限の付与や安全性の証明ではありません。

[特権ブロック](../boundaries/native-interop.md#c7-特権ブロック-unsafe)と[FFI と unsafe ブロック](../boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)を参照してください。

属性の対象・引数は1.9に従います。`Attrs?`と内側の `Block` が属性の形を持つだけでは、任意の属性の重複やunsafeへの付与を許可しません。

`unsafe` の直後が `{` のときは `UnsafeBlock` を使います。前置形は単項式を囲みます。外側の `unsafe` はラムダ本体に引き継ぎません。通常の関数の本体に書いた `unsafe` は効果として推論します。 [呼び出し契約](../boundaries/native-interop.md#c7-特権ブロック-unsafe)

**効果の上限を指定する式。** `effect {タグ} 式` と `effect {タグ} { ... }` は、その範囲で起きる効果を列挙したタグに制限します。

```ebnf
EffectExpr      ::= "effect" "{" EffectTags? "}" (Block | Expr)
```

本体は `}` と同じ行で始めます。`{` で始まるブロックは対応する `}` で終わり、それ以外は右側の式全体が本体です。`unsafe` や `try` のような前置の式とは異なり、`effect {} a() + b()` は `a()` と `b()` の両方を対象にします。代入は文なので、波括弧なしには書けません。`effect` の次が名前の場合は、効果の宣言です。検査の規則は[効果の上限を指定する式](../control/effects.md#effect_limit_expression)を参照してください。

**native式の利用条件。** `asm` と `llvm_ir!` の正式対応範囲は言語仕様の対応表に従います。 [対応表](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)

| 条件 | 確認する内容 |
| --- | --- |
| `unsafe` | `unsafe` 式か `unsafe` ブロックで、危険な操作を置く範囲を示します |
| `!{native, unsafe}` | 包含関数でnative操作とunsafe操作の効果を宣言します |
| `@unstable` | 実験的な対象で `"asm"` または `"llvm_ir"` を、使う構文に合わせて指定します |
| targetを限定する `@cfg` | architecture / OS / familyなど、適用するtargetの条件を示します |
| Capabilityの許可 | 実際に使う `native.asm` / `native.llvm_ir` のCapabilityを、その対象に必要なStageで許可します |

属性の形は1.9、型・安全条件・Capability・targetの境界は[`effect {native}` の意味と境界](../boundaries/native-interop.md#effect_native_semantics_boundary)を正本とします。ソースの例は[ネイティブエスケープハッチ（Inline ASM / LLVM IR）](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)を参照してください。

`cfg`で除去された本体の型・register・機械語までは静的検査済みとみなしません。

**アセンブリの埋込み。** `asm` は、命令文を CPU のアセンブリとして埋め込む式です。オペランド、結果、補助の指定、命令文の順に書きます。

```ebnf
AsmExpr         ::= "asm" [ "(" [ AsmOperand { "," AsmOperand } [","] ] ")" ]
                    [ "->" "(" AsmResult { "," AsmResult } [","] ")" ]
                    { AsmClause } "{" StringLiteral "}"
AsmOperand      ::= [ LowerIdent ":" ] [ "var" [ "mem" ] | "mem" | "const" ] Expr [ "in" LowerIdent ]
AsmResult       ::= LowerIdent ":" Type [ "in" LowerIdent ]
AsmClause       ::= "scratch"  "(" AsmScratch { "," AsmScratch } [","] ")"
                  | "clobbers" "(" LowerIdent { "," LowerIdent } [","] ")"
                  | "options"  "(" LowerIdent { "," LowerIdent } [","] ")"
AsmScratch      ::= LowerIdent ":" ( Type | "simd" ) [ "in" LowerIdent ]
```

同じ種類の補助の指定（`scratch`、`clobbers`、`options`）は一度だけ書けます。命令文の `{` があるまで式は終わらないので、`->` や補助の指定の前で改行できます。

オペランドの名前は、式が1つの変数名なら省けます。`fd in x0` は `fd: fd in x0` と同じです。`in` でレジスタを指定したオペランドは、`4 in x16` のように名前なしでも書けます。`mem`、`var mem`、`const` に `in` は付けられません。`mem`、`scratch`、`clobbers`、`options`、`simd` は、この式の決まった位置だけで意味を持ち、ほかでは名前に使えます。

命令文は、通常、複数行、生文字列のどれでも書けます。`{` と `}` は書いたとおりの文字で、補間も `{{` の変換もしません。命令文の中の参照は次の形です。

```ebnf
AsmReference    ::= "$" LowerIdent
                  | "${" LowerIdent [ ":" LowerIdent ] "}"
                  | "$$"
```

名前の意味、型とレジスタの対応、`options` の一覧、診断は[`asm` 式の契約](../boundaries/native-interop.md#asm-式の契約)に従います。

**LLVM IRの埋込み。** 結果の型とtemplateを明示し、必要なら入力式を渡します。

```ebnf
LlvmIrExpr      ::= "llvm_ir!" "(" Type ")" LlvmIrBlock
LlvmIrBlock     ::= "{" StringLiteral LlvmIrTail? "}"
LlvmIrTail      ::= "," LlvmIrInputs
LlvmIrInputs    ::= "inputs" "(" LlvmIrInputList? ")"
LlvmIrInputList ::= Expr { "," Expr } [","]
```

templateのplaceholderと入力の型、LLVM側の結果型と指定した `Type` を対応させます。利用できるのは[`effect {native}` の意味と境界](../boundaries/native-interop.md#d2-effect-native-の意味と境界)が定める直線的な演算等のsubsetです。

LLVM IR全体を任意に注入する形ではありません。

frontendの受理、型付きABI情報の保持、LLVMのpre/post検証、object生成、link、実行を分けて確認します。

現行の初期 `mir` engineではnative埋込みを実行せず拒否します。提供境界は[実行モード](../../compiler/execution/reference/execution-modes.md)、nativeの検査・成功成果物の公開段階はF37/F90で照合を継続します。

**無名関数。** `Lambda` は関数の値を作る形です。作成と、本体の呼出しを区別してください。

```ebnf
Lambda          ::= ArrowParams "=>" Expr
                  | "fn" "(" LambdaParams? ")" [RetType] FnBody
ArrowParams     ::= Ident
                  | "_"
                  | "(" LambdaParams? ")" [RetType]
LambdaParams    ::= LambdaParam { "," LambdaParam } [","]
LambdaParam     ::= LambdaPattern [":" Type]
LambdaPattern   ::= Ident
                  | "_"
                  | "(" LambdaPattern "," LambdaPattern { "," LambdaPattern } [","] ")"
```

引数は0個以上です。`=>` 形式で引数が1個の名前か `_` だけなら括弧を省けます。0個の場合、2個以上の場合、タプルを分解する場合、型を書く場合は括弧で囲みます。

`(` で始まる式は、対応する `)` の直後が `=>` か、戻り値型を挟んだ `-> 型 =>` のときだけ引数の並びとして読みます。それ以外は、括弧で囲んだ式、タプル、`()` のいずれかです。

`match` のガードと、リストの生成節の反復元では、括弧の外にある最初の `->` を区切りとして読みます。戻り値型の始まりにはなりません。`| n when (ok) -> y => y` のガードは `(ok)`、アームの値は `y => y` です。戻り値型のあるラムダをこれらの式へ直接書くときは、ラムダを括弧で囲みます。`any((q) -> bool => ok(q))` のように呼出しの括弧の中なら、そのまま書けます。

`=>` は、引数の名前、`_`、引数を閉じる `)`、または戻り値型の末尾と同じ行に置きます。戻り値型の `->` も `)` と同じ行に置きます。丸括弧の中でも同じです。`=>` の後ろと、引数や戻り値型の括弧の中では改行できます。戻り値型が `>` で終わるときは、`Result<int, string> => 式` のように `=>` の前に空白を置きます。続けて書くと `>=` と読まれるためです。

本体は `=>` の右側の式全体です。`x => y => x + y` は `x => (y => x + y)` と同じです。

型は、どちらの形式でも仮引数ごとに省けます。どちらの形式の仮引数にも、外部ラベルと既定式はありません。

正準言語プロファイル7では、廃止した書き方を次のように診断します。

| 書き方 | 診断コード | 書き換え |
| --- | --- | --- |
| `\|x\| 式`、`\|\| 式` | `language.lambda.bar_retired` | `x => 式`、`() => 式` |
| `fn(...) => 式` | `language.lambda.arrow_retired` | `=` または直接のブロック |

通常完了する本体の値が返却値になり、明示した戻り値型には本体を整合させます。引数のパターン分解・外側の字句スコープにある束縛の捕捉は[無名関数（ラムダ）](../values/expressions.md#c5-無名関数ラムダ)と1.2に従います。

既定式の拒否、戻り値型、旧表記の受理期間の照合は実行記録を参照してください。型の括弧と縦棒の結合は[型式](#6-型式)を参照してください。

**効果の発生と再開。** 操作宣言・handlerの構造は[宣言](#2-宣言)、型・効果・継続の契約は[効果宣言とハンドラ構文（実験段階）](../control/effects.md#b5-効果宣言とハンドラ構文実験段階)と1.3を参照してください。

```ebnf
EffectPath      ::= Ident { "." Ident }
PerformExpr     ::= "perform" EffectPath "::" Ident "(" Args? ")"
/* 退役した履歴表記。現行profileでは受理しない:
   DoExpr ::= "do" EffectPath "(" Args? ")" */
HandleExpr      ::= "handle" Expr "with" HandlerLiteral
HandlerLiteral  ::= "handler" Ident HandlerBody
```

`perform EffectPath::operation(args)` は効果操作を発生させます。`handle ... with handler ...` は、捕捉する計算と処理する操作集合を結び付けます。

操作節で `resume(value)` と書くと、中断した計算へ値を渡して再開します。表記は後置の呼出しと同じ形です。`resume()` は単位値 `()` を渡します。操作の返値、再開先の完了値、操作節の結果、ワンショット制約は[効果と Capability](../control/effects.md#effect_line_ordering)で定めます。

## 5. パターン

基本形と束縛の組合せを確認し、値の形ごとの入れ子、アクティブパターンの適用へ進みます。

パターンは、値の形を照合し、必要な部分を名前へ束縛する記述です。ここでは句形と結合範囲を示します。

対象の型との整合性、束縛名の型、網羅性は[パターンマッチにおける型の検査](../values/patterns.md#d-パターンマッチにおける型の検査)に従い、`match`の対象式・arm・guardの評価順は[式](#4-式)の補足に従います。

`let` で使う条件は[値束縛とパターンの分解](../control/bindings-and-ownership.md#値束縛とパターンの分解let--var)、関数やラムダの引数で使う条件は[関数宣言](../values/expressions.md#関数宣言fn)と[無名関数（ラムダ）](../values/expressions.md#c5-無名関数ラムダ)を参照してください。

**選択と束縛。** `Pattern`は選択（or）へ、各選択肢は束縛または基本形へ展開します。

```ebnf
Pattern         ::= OrPattern
OrPattern       ::= BindingPattern { "|" BindingPattern }
BindingPattern  ::= BindingPrimary
                  | BindingPrimary "as" Ident
BindingPrimary  ::= WildcardPattern
                  | PatternLiteral
                  | NamePattern
                  | "(" Pattern ")"
                  | TuplePattern
                  | RecordPattern
                  | ConstructorPattern
                  | SlicePattern
                  | RangePattern
                  | RegexPattern
                  | ActivePatternApp
```

単独の名前は、先頭の大小文字にかかわらず対応する値を束縛します。`_`は値を無視します。

`pat as name`は、内側の分解による束縛に加え、照合した値全体へ名前を付ける形です。

ここで定める別名はパターン内の束縛です。アーム全体の別名、ガードからの可視性、照合対象との型の一致は[式](#4-式)の `match` と、実行台帳の F49・F118 を参照してください。 実行台帳のF49・F118

**値の形と入れ子。** tupleの要素、recordのfield、constructorのpayloadへ、さらにパターンを置きます。

```ebnf
WildcardPattern ::= "_"
NamePattern     ::= Ident
PatternLiteral  ::= Literal | "-" (IntLiteral | FloatLiteral)
TuplePattern    ::= "(" Pattern "," Pattern { "," Pattern } [","] ")"
RecordPattern   ::= "{" FieldPattern { "," FieldPattern } [","] "}"
FieldPattern    ::= Ident [":" Pattern] | ".."
ConstructorPattern ::= Ident "(" Pattern { "," Pattern } [","] ")"
                     | QualifiedConstructor [ "(" [ Pattern { "," Pattern } [","] ] ")" ]
                     | ContextualConstructor [ "(" [ Pattern { "," Pattern } [","] ] ")" ]
                     | (Ident | QualifiedConstructor | ContextualConstructor) RecordPattern
QualifiedConstructor ::= NamePath "." MemberIdent
ContextualConstructor ::= "." MemberIdent
SlicePattern    ::= "[" SlicePatternItem { "," SlicePatternItem } [","] "]"
SlicePatternItem::= Pattern | ".." [Ident]
RangePattern    ::= RangeBound? ".." ["="] RangeBound?
RegexPattern    ::= "r\"" RegexBody "\""
RangeBound      ::= PatternLiteral | Ident | ConstructorPattern
```

recordの`field: pat`ではlabelと内側の束縛名を分け、`field`だけの形は同名の束縛として読みます。

record内の`..`は残りのfieldを省略する形です。

sliceの`..name`は残りの要素を束縛するため、recordの省略指定と同じ生成規則にはしません。

`RegexBody` の文法は[正規表現パターン](../values/patterns.md#正規表現パターン)で定めます。

範囲の境界に現れる名前は、整数または文字の定数として解決します。名前がパーサー上でコンストラクタの形になっている場合も同じ規則を使います。 [範囲の型と照合](../values/patterns.md#c3-パターンマッチの活用)

空列・1要素tuple・末尾コンマ、constructor名の修飾など、略記とparserの差はF113・F66 で追跡します。 実行台帳のF113・F66

**アクティブパターンの適用。** 宣言する処理と、照合に使う形を区別します。

```ebnf
ActivePatternApp ::= "(|" Ident "|" ["_" "|"] ")" Pattern?
```

部分形は`(|Name|_|)`、完全形は`(|Name|)`です。

続く`Pattern`は処理結果を照合・分解するための形であり、宣言の仮引数列ではありません。

戻り値・効果の契約と例は[アクティブパターン宣言（`pattern`）](../values/patterns.md#アクティブパターン宣言pattern)を参照してください。

宣言側の`ActivePatternName`と同様、部分形に余分な`|`は置きません。

## 6. 型式

型の基本形から、関数・複合型・参照の書き方へ進み、結合範囲や未展開の形を読み分けます。

型式は、型注釈・関数署名・型宣言の右辺などで型を表す形です。

値を作る式や、型の実行時の配置とは区別します。

基本型・合成型・aliasの意味は[データ型の基本（型の表現）](../values/values-and-types.md#a-データ型の基本型の表現)、型推論と注釈の検査は同章Cを参照してください。

**型式の接続。** `Type`から、union、矢印型、基本形へ展開します。

下の生成規則だけで、すべての組合せの型付けや互換性まで定めるものではありません。

```ebnf
Type            ::= TypeMember { "|" TypeMember } ["|" FunctionType]
                  | FunctionType
TypeMember      ::= TypeAtom
FunctionType    ::= FnType | ArrowType | RefFnType
ArrowType       ::= TypeAtom "->" Type
TypeAtom        ::= PrimaryType { ArrayDimension } | RefType
PrimaryType     ::= SimpleType | ProjectionType | GroupedType | TupleType
                  | RecordType | ArrayType | SliceTarget | UnitType
GroupedType     ::= "(" Type ")"
RefType         ::= "&" [BorrowMode] TypeAtom
RefFnType       ::= "&" [BorrowMode] (FnType | RefFnType)
BorrowMode      ::= "write"
```

矢印型は右結合です。

`A -> B -> C`は、`A`を受け取り、`B`を受け取って`C`を返す関数を返す型です。

複数引数を一度に渡す型とは分けて読みます。

[合成型（データ構造の表現）](../values/values-and-types.md#a2-合成型データ構造の表現)に従います。

**結合と括弧（F125・F126）。** 矢印の右辺は型全体です。矢印より後ろの縦棒は、同じ括弧の範囲で戻り値型に含まれます。

| 入力 | 型の構造 |
| --- | --- |
| `A -> B \| C` | `A -> (B \| C)` |
| `A \| B -> C` | `A \| (B -> C)` |
| `(A -> B) \| C` | 関数型と `C` を列挙 |
| `(A \| B) -> C` | `A \| B` を引数型とする関数型 |

**名前・型引数・関連型。** `SimpleType`は型名と、必要なら型引数を表します。

名前の解決に加え、宣言が要求する型引数の個数も検査します。

```ebnf
NamePath        ::= Ident { "." Ident }
SimpleType      ::= NamePath [GenericArgs]
ProjectionType  ::= "via" "(" TraitRef "for" Type ")" "::" Ident
```

`ProjectionType`は、明示したtraitの実装から関連型`Item`を取り出す`via(TraitRef for Type)::Item`の形です。

trait・Self・型引数・itemのidentityを対応させ、候補の欠落・曖昧さ・循環を検査します。

正準表記と解決規則は[宣言の種類](../source/modules.md#b4-宣言の種類)・[関連itemとsupertrait](../values/traits.md#b21-関連itemとsupertrait)に従います。

旧`<Type as TraitRef>::Item`は、RCLP-D013で移行対象になった表記です。

実行台帳の F29 では、正準表記への同期、互換入力を警告またはエラーとするモード、解決済みの型の同一性の検証をそれぞれ追跡します。 実行台帳のF29

裸名と修飾名・packageの起点、空の型引数列や末尾コンマの略記はF19/F66/F113で照合します。

**関数・tuple・単位型。** 引数型の列、tuple一つの引数、引数なしの関数を区別します。

```ebnf
FnType          ::= ["unsafe"] "fn" [GenericParams] "(" [TypeList] ")" "->" Type
TypeList        ::= TypeEntry { "," TypeEntry } [","]
TypeEntry       ::= [Ident ":"] Type
TupleType       ::= "(" TypeEntry "," [TypeList] ")"
                  | "(" Ident ":" Type ")"
UnitType        ::= "(" ")"
```

`fn(A, B) -> R`は引数型を二つ並べる形です。

`fn((A, B)) -> R`では、tuple型一つを引数の型として置きます。

引数なしは`fn() -> R`であり、単位型一つを受け取る`fn(()) -> R`とは異なります。

`UnitType`の`()`は型の位置では単位型、値の位置では[リテラル & 字句要素](#7-リテラル--字句要素)の単位値です。

`(T)` は型 `T` のグループ化で、`(T,)` は1要素のタプル型です。ラベルだけで区別できる `(name: T)` もタプル型です。矢印の直前にある括弧は引数型の列を囲みます。`(A, B) -> R` は2引数、`((A, B)) -> R` はタプル型の1引数です。`() -> R` は引数なし、`(()) -> R` は単位型の1引数です。

旧ソースの `(T)` が表していた1要素タプルを維持するには `(T,)` に書き換えます。公開成果物は宣言ごとの `type_syntax` に従って読み取り、記録のない旧成果物では `(T)` を1要素タプルとして解釈します。

型の仮引数に付けたラベルは型の同一性に影響しません。

関数の呼出し順・捕捉・既定引数は[式](#4-式)と[式・項・パターン](../values/expressions.md#c-式項パターン)、効果との接続は[副作用（Effect）システムへの接続](../control/effects.md#c6-副作用effectシステムへの接続)を参照してください。

**record・配列・slice・参照。** 同じ要素型を使う表記でも、field構造・固定長・参照の可変性は異なる情報です。

```ebnf
RecordType      ::= "{" FieldType { "," FieldType } [","] "}"
FieldType       ::= Ident ":" Type
ArrayType       ::= "[" Type ";" ArrayLength "]"
ArrayDimension  ::= "[" [ArrayLength | "*"] "]"
ArrayLength     ::= IntLiteral | ModulePath | "<" Type "as" TraitRef ">" "::" Ident
SliceTarget     ::= "[" Type "]"
```

| 表記 | 型として確認する内容 |
| --- | --- |
| `{ field: T, ... }` | field名と型。labelの重複を検査し、型の同一性をfieldの記述順だけで変えない |
| `[T; N]`、`T[N]` | 同じ要素型と固定長。`N` には `ArrayLength` を使う |
| `List<T>` | 型 `T` の要素を持つ所有列 |
| `&T[]` / `&write T[]`、`&[T]` / `&write [T]` | 型 `T` の要素が並ぶ区間を借用する |
| `&T` / `&write T` | 所有権を移さずアクセスする参照。`&write T` は可変借用型 |

連続する後置寸法は左から外側、内側の順に読みます。`T[A][B]` は `[[T; B]; A]`、`(T[A])[B]` は `[[T; A]; B]` です。後置部は借用、矢印、型の `|` より強く結合します。`&T[N]` は `&[T; N]`、`(&T)[N]` は `[&T; N]` です。

空の後置寸法 `[]` は、借用の直接の対象になる外側の寸法に使えます。`&T[][N]` は `&[T[N]]` と同じです。`T[]` を単独で使う場合や `&T[N][]` のように内側に置く場合は型検査で拒否します。

借用モードとしての `write` と後続の型の間には空白またはコメントを置きます。`write` はこの位置以外では識別子として使えます。

recordの既定fieldと初期化は[レコードの初期化ルール](../values/values-and-types.md#c5-レコードの初期化ルール)、固定長・sliceの区別と受渡しはF60、sliceの参照モデルはF68で照合します。

`&T`を書けることだけで、借用寿命や全engineのABIまで検証できたとはしません。

空record・label・field既定式など主文法に未展開の形と、参照を重ねるときの字句境界はF66/F113へ残します。

型式で型の和を書く位置と、ADT 宣言で名前付きバリアントを列挙する位置は別です。 [ADT 宣言](#2-宣言)

匿名のunionに新たな部分型・暗黙変換・tag配置を与えたり、parserが受理する整数/文字列の型表記を、値を限定する型と決めたりしません。

型注釈では `int | int` のように同じ組込み型だけを列挙する注釈をその型として扱います。異なる型からなる無名 union は `type.union.unsupported` を報告します。 型注釈の検証と結合範囲の確認

---

## 7. リテラル & 字句要素

字句要素が表す綴りと値を確認し、名前の分類、改行と文末の略記へ進みます。

この節は、前の生成規則が参照するリテラルと識別子の字句要素をまとめます。

`Literal`などは、それらを束ねる非終端記号です。

すべてがlexerの単独のtokenに対応するという意味ではありません。

たとえば`UnitLiteral`は二つの区切り記号で書きます。

ソースの符号化・使える文字は[字句（Lexical）](../source/source-text.md#a-字句lexical)、リテラルの囲み・補間は[データリテラル](../source/source-text.md#a4-データリテラル)、Unicodeの単位・正規化・escapeは[テキストと Unicode](../values/text-and-unicode.md)を参照してください。

元の綴り、decodeした値、推論される型を分けて読みます。

**値を直接書く形。** 数値、文字・文字列、単位値、ブール値をまとめます。

```ebnf
Literal        ::= IntLiteral
                 | FloatLiteral
                 | StringLiteral
                 | CharLiteral
                 | UnitLiteral
                 | "true"
                 | "false"

UnitLiteral    ::= "(" ")"
```

`true`と`false`はブール値、`()`はUnit型の唯一の値です。

型の位置の`()`は[型式](#6-型式)の`UnitType`として区別します。

tuple・record・配列の組立ては[式](#4-式)で定め、ここに列挙されないという理由で使用不可とはしません。

**数値・文字・文字列。** 以下のコメントは字句規則の参照先を示す略記です。

完全な正規表現や、実装上の変換上限の定義ではありません。

```ebnf
StringLiteral  ::= /* UTF-8の通常/生/複数行文字列。囲み・escape・補間は1.1 A.4と1.4 §2 */
IntLiteral     ::= /* 10/16/8/2進の整数の綴り。桁区切り付きの形を含む */
FloatLiteral   ::= /* 小数点または指数を含む浮動小数の綴り */
CharLiteral    ::= /* decode後にUnicodeスカラ値がちょうど1つになる文字リテラル */
```

| 種類 | 読み取る内容 |
| --- | --- |
| 整数 | `42`、`0x2A`、`0o52`、`0b101010`のように基数を指定できる。負号は[式](#4-式)の単項演算と区別する |
| 浮動小数 | `42.0`や`4.2e1`のように小数点・指数を使う。元の綴りと数値への変換を分ける |
| 桁区切り | `4_2`などの下線を数値化時に除く。変換不能な綴りを別の値へ黙って置換しない |
| 通常文字列 | escapeを解釈し、`{expr}`による補間を扱う |
| 生文字列 | `r"..."` と `r#"..."#`（`#` は開きと閉じで同じ数）の内容を保持し、言語の補間を行わない |
| 複数行文字列 | 三重引用符で囲み、内容の改行を保持する。ソース上の改行を正規化する規則との境界は実行台帳の F102で照合する |
| 文字 | 1つのChar、すなわち1スカラ値。複数のスカラ値からなる見た目の1文字とは区別する |

リテラルの型・期待型による具体化・表現できる範囲は[リテラル（数値や配列など）のデフォルト型](../values/type-inference.md#c4-リテラル数値や配列などのデフォルト型)に従います。

`IntLiteral`を処理する実装の整数幅だけを理由に、言語全体の数値型や負の下限を制限しません。

範囲と具体化の差はF55、桁区切りや未展開の綴りはF66で照合します。 実行台帳のF55・F66

文字列中の値を変えるescape、式を評価する補間、format APIのplaceholderは別の規則です。

波括弧の扱いはF16、空・複数スカラ値のCharはF18、Unicode escapeの桁数・スカラ値・decodeと補間の切分けはF103で実装差を追跡します。 実行台帳のF16・F18・F103

受理された不正なCharやescapeを、新しい許可へ読み替えません。

**名前の字句分類。** 共通の識別子条件と、先頭文字による分類を示します。

```ebnf
Ident          ::= /* `_` または XID_Start で開始し、XID_Continue と文脈が許す ZWJ を続ける NFC 識別子。絵文字・bidi 制御文字は不可 */
UpperIdent     ::= /* 先頭がUnicodeの大文字である識別子（UPPER_IDENT） */
LowerIdent     ::= /* 大文字で始まらない識別子。1.1 A.3/B.0.1の名前条件に従う */
```

`LowerIdent`はASCIIの小文字だけを意味しません。

大文字・小文字の区別を持たない文字から始まる名前も、この分類の対象です。

第一級testの名前に使える分類は[第一級test宣言](../boundaries/tests.md#b01-第一級test宣言)、pattern内のconstructorと変数は[パターンマッチの活用](../values/patterns.md#c3-パターンマッチの活用)を参照してください。

分類名だけから、あらゆる位置でその名前を使えるとは判断しません。

単独の`_`はpatternではワイルドカードで、`_name`のような束縛名と区別します。

Unicode識別子プロファイルではNFC済みであることを要求します。非NFCの名前を自動変換して受理する規則ではありません。

絵文字を含む並びと孤立ZWJの境界はF17、bidi制御・混同しやすさの検査はF104で照合します。 実行台帳のF17・F104

ASCII互換プロファイルは使える文字の設定であり、言語のeditionを切り替える指定ではありません。

**改行と文末の略記。** 文の終端を判断する規則は[文の終端（セミコロンと改行）](../source/source-text.md#b3-文の終端セミコロンと改行)に従います。

```ebnf
NL             ::= /* 宣言の終端。改行またはセミコロン */
LineBreak      ::= /* 1.1 B.3の条件で文を区切る改行 */
```

[文とブロック](#3-文とブロック)の `StmtSep` は `LineBreak` と明示的な `;` を区別します。CR・CRLFと行コメントはF102、診断などの位置はF11・F12・F109で扱います。 実行台帳のF102・F11・F12・F109

## 8. 参考リンク

文法の句形から意味を確認するときは言語コア仕様へ、parserを利用するコードを書くときは標準API仕様へ進んでください。

公開APIの契約への参照は、Rust frontendがそのAPIで実装されているという説明ではありません。

### 言語コア仕様

言語コアの章は、確認したい規則に応じて選びます。

| 確認すること | 参照先 |
| --- | --- |
| 文字・文末・宣言・式・patternの意味 | [1.1 構文](../README.ja.md#ソースと名前)。句形と、値・scope・評価順の規則を読み合わせる |
| 型の同一性・注釈・推論・patternの検査 | [1.2 型と推論](../README.ja.md#値式型) |
| 効果・純粋性・Capability・安全性・後始末 | [効果と安全性](../control/effects.md) |
| Unicodeの単位・識別子・escape・位置の扱い | [文字モデル](../values/text-and-unicode.md) |
| 属性の対象・引数・複数付与・安定性 | [属性契約](../compile-time/attributes.md) |
| engine・targetと未対応時の提供境界 | [実行モード](../../compiler/execution/reference/execution-modes.md)。構文の受理と実行可能性を分ける |

### 標準パーサーAPI仕様

同じ章への参照でも、型・字句・演算子・実行では読む節が異なります。

関連する診断・testingのAPIも、言語構文と区別して参照します。

| 確認すること | 参照先 |
| --- | --- |
| parserの型・入力・Span・基本combinatorとrunner | [`std.parse` の主要型](../../libraries/std/parse/reference.md#5-主要型)、[入力モデルとスパン](../../libraries/std/parse/reference.md#6-入力モデルとスパン)、[基本 combinator と runner](../../libraries/std/parse/reference.md#8-基本-combinator-と-runner) |
| lexerと空白プロファイル、tokenとの接続 | [std.parse §9](../../libraries/std/parse/reference.md#9-lexer-境界と空白プロファイル共有) |
| 演算子parserの構築 | [std.parse §16 std.parse.op](../../libraries/std/parse/reference.md#16-stdparseop)。言語自身の演算子規則は本章[式](#4-式)と[演算子と優先順位](../values/expressions.md#d-演算子と優先順位) |
| stream・回復・実行設定 | [std.parse §7](../../libraries/std/parse/reference.md#7-実行設定)、[§12 std.parse.stream](../../libraries/std/parse/reference.md#12-stdparsestream)、[§15 std.parse.recovery](../../libraries/std/parse/reference.md#15-stdparserecovery) |
| 診断値の構造と失敗の表現 | [std.errors](../../libraries/std/errors/reference.md)。表示・CLI/LSPへの写像と監査相関は[診断・監査・権限](../../runtime/reference/diagnostics-audit-capabilities.md) |
| assertion・fixture・test runnerの値API | [std.test](../../libraries/std/test/reference.md)。第一級テストの構文は本章の[第一級test宣言](#第一級test宣言) |

APIのengine別対応は、参照先のavailabilityとその証拠を確認してください。

libraryの公開契約、互換名、official packageの機能を、言語構文や全targetの実行保証へまとめません。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
