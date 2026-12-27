# Reml コードのスタイルガイド

<a name="remlコードスタイルガイド"></a>

Reml のソースや文書中のコード例を読みやすくするための書式を示す。ソースが満たす規則は[言語仕様書](../../../spec/README.md)、整形や型検査の確認手順は[サンプルの検証](#81-現在の確認手順)を参照する。

<a name="1-適用範囲と原則"></a>

## 適用範囲

仕様書のコード片、サンプル、DSL の断片では、空白、改行、命名、説明の付け方を揃える。整形時には式の評価順と文字列の値を保つ。識別子と API 名は、それぞれの定義元が示す綴りを使う。

本書の4例は書式を示す宣言の断片である。[検査用のソース](../../../tests/conformance/documents/spec/0-3-code-style-guide/README.md)には、モジュール宣言を加えた対応例がある。

<a name="2-ファイル構造とモジュール記述"></a>

## ファイルとモジュール

- 1ファイルに1モジュールを置き、冒頭の `module` ヘッダーで名前を示す。たとえば `sample/syntax.reml` に `module sample.syntax` を置く。ヘッダーを省略できる条件は、単一ファイルとプロジェクトそれぞれの契約に従う。 [モジュールとインポート](../../../spec/source/modules.md#b1-モジュールとインポート)
- `use` はmoduleの後、他の宣言より前の領域にまとめる。標準ライブラリ、自パッケージ、依存パッケージ、相対参照の順を基本とし、群の間を1行空ける。
  - 標準ライブラリは `use std.parse`、自パッケージは `use package.app.config`、依存パッケージは `use package(Common).helpers`、相対参照は `use self.syntax` のように起点を明示する。取り込む名前には、その起点から参照できるモジュールや公開項目を指定する。
  - `as` によるローカル別名は、それぞれの群で必要な場合に付ける。
  - モジュールも公開項目も、`use owner.{entry, other as local_name, nested.{leaf}}` の形で列挙できる。長い一覧は複数行に分け、各階層を字下げで示す。
- 公開APIを定義するファイルは、公開する入口の宣言、型、関数・実装、内部補助の順に並べる。DSLの入口となる宣言には `pub` と `@dsl_export` を付け、公開宣言群の先頭へ置く。
- サンプルでも関連する定義を近くに置き、説明上の依存順序を明示する。ここでの並べ方を、言語が前方参照を一律に禁止する規則とはみなさない。

公開する項目には `pub` を付ける。再公開には `pub use` を使う。DSL の公開入口の条件は[DSL 公開宣言](../../../spec/boundaries/dsl.md#dsl-entry-declaration)で確認する。

<a name="4-命名規約"></a>

## 命名規約

次の表は、コード例で使う名前の表記を揃えるための規約である。識別子として使える文字は[A.3](../../../spec/source/source-text.md#a3-識別子とキーワード)に従い、表記上の推奨と字句上の受理条件を区別する。

| 区分 | 規約 | 例 |
| --- | --- | --- |
| package / module | `lowercase.with.dot`。参照のdomainは明示する。 | `module sample.syntax`、`use std.parse` |
| 基本型と数値エイリアス | 言語仕様の小文字表記を使う。 | `i32`、`u64`、`f64`、`int`、`bool`、`char`、`string`、`bytes` |
| 公開型・trait・constructor | `PascalCase`。略語も通常の語と同じ大文字規則にする。 | `type ExprTree`、`trait Show`、`Some(value)` |
| 効果宣言・operation | 宣言名は `PascalCase`、operation名は動詞を基本とする。 | `effect Console`、`operation log` |
| 効果タグ | [効果と Capability](../../../spec/control/effects.md)で定義された綴りを使い、宣言名と区別する。 | `io`、`panic`、`io.async` |
| 関数・method | `snake_case`を基本とし、既存APIとの互換性が必要な場合だけ `camelCase`を許容する。 | `fn parse_module`、`fn and_then` |
| 変数・field | `snake_case`。パターンで束縛する名前も同じ規則を使う。 | `let total_bytes`、`{ x, y: start_y }` |
| 定数 | `UPPER_SNAKE_CASE`。 | `comptime let MAX_RETRIES: i64 = 3` |
| generic型変数 | `T`、`U`、`E`を基本とし、意味を明示する場合はPascalCaseを使う。 | `fn map<T, U>` |
| 属性 | [属性契約](../../../spec/compile-time/attributes.md)の正準名を使う。 | `@must_use`、`@dsl_export` |

- `PascalCase` の略語は、先頭の1文字だけを大文字にする。型名は `IoHandle` と書き、`IOHandle` とは書かない。外部ABIで完全一致が必要なシンボル名は、その境界内の例外として扱う。既存の効果タグ `io` を `Io` に変える規則ではない。
- 既存のCamelCase APIをコード例で使うときは、互換性を保つ理由と現在の正準名を示す。存在しない別の綴りへ機械的に置き換えない。
<a name="3-フォーマット規約"></a>

## 式とブロックの書式

この節は、文字コード、行の折り返し、インデント、空白の置き方を扱う。整形する際は、文の区切りと文字列の値を保つ。

<a name="31-文字コードと行長"></a>

### 文字コードと行長

- ソースコードの文字コードはUTF-8とする。行長は**100文字を目安**に折り返す。識別子や演算子の途中では分割しない。
- 長い文字列は、値を変えない方法で分割する。複数行文字列は改行を、raw文字列はバックスラッシュをそのまま扱う。このため、見た目の折り返しだけを目的に文字列の種類を置き換えない。[文字列の規則（1.1 A.4）](../../../spec/source/source-text.md#a4-データリテラル)を参照する。

ソースの符号化と改行の扱いは[文字集合とエンコーディング](../../../spec/source/source-text.md#a1-文字集合とエンコーディング)に従う。

<a name="32-インデントと空白"></a>

### インデントと空白

- インデントは**半角スペース2個**とし、タブは使わない。
- ブロックの開き波括弧は、そのブロックを導入する行の末尾に置く。閉じ波括弧は、対応する宣言・式と同じ深さへ戻す。関数では、ブロック本体の `fn name(...) {` と、式本体の `fn name(...) = expr` を区別する。
- 基本は1行1文とする。同じ行に複数の文を書く場合は `;` で区切る。改行が文末になる条件と次の行へ続く条件は[文の終端（1.1 B.3）](../../../spec/source/source-text.md#b3-文の終端セミコロンと改行)に従う。
- 宣言群や処理のまとまりの間は1行空ける。

空白・改行の役割は[A.2](../../../spec/source/source-text.md#a2-空白改行コメント)、関数本体の構文は[B.4](../../../spec/source/modules.md#b4-宣言の種類)で確認する。

<a name="33-配列タプルレコード"></a>

### 配列・タプル・レコード

- 短いリテラルは `let point = { x: 1, y: 2 }` のように1行に書く。複数行に分ける場合は、各要素の位置を揃えて末尾カンマを付ける。

次の宣言断片は、配列の各要素を同じ深さに揃え、最後の要素にもカンマを付ける例である。

[構文・型検査用fixture](../../../tests/conformance/documents/spec/0-3-code-style-guide/array_literal.reml)

```reml
let matrix = [
  [1, 0, 0],
  [0, 1, 0],
  [0, 0, 1],
]
```

- レコードでは、フィールド名と値を `:` で区切る。フィールドへのアクセスは `value.field`、タプル要素へのアクセスは `tuple.0` と書く。どちらも `.` の前後に空白を入れない。[1.1 E.1](../../../spec/values/values-and-types.md#e1-タプル--レコード--配列)を参照する。

<a name="34-パイプとチェーン"></a>

### パイプとメソッドチェーン

長いパイプやメソッドチェーンは1段ずつ改行し、継続行の `|>` や `.` を揃える。長い算術式で演算子を行頭へ揃える場合は、式全体を括弧で囲む。 [行頭の継続と文の終端](../../../spec/source/source-text.md#b3-文の終端セミコロンと改行)

次の例では、`source` を `add_one` の第一引数へ渡し、その結果を `double` の第一引数へ渡す。引数の位置を変える書き方は[無名関数（ラムダ）](../../../spec/values/expressions.md#c5-無名関数ラムダ)を参照する。

[構文・型検査用fixture](../../../tests/conformance/documents/spec/0-3-code-style-guide/pipe_chain.reml)

```reml
fn add_one(value: i64) -> i64 = value + 1
fn double(value: i64) -> i64 = value * 2

fn pipeline_example(source: i64) -> i64 {
  source
    |> add_one()
    |> double()
}
```

- `|>` の入力は最初の仮引数に入り、`<|` の入力は最後の仮引数に入る。呼び出しの後ろにラムダを置くときは `apply(20) <| fn(x) { x * 2 }` と書く。式を折り返すときは `<|` を行末にも行頭にも置ける。 [D.2](../../../spec/values/expressions.md#d2-パイプ演算子--の規則)

<a name="35-制御構文"></a>

### 条件分岐とパターンマッチ

- 短い条件分岐には `if ... then ... else ...` を使える。1つの分岐で複数の式が必要なら、ブロックへまとめる。値の形に応じた分岐や、深く入れ子になった条件は、`match` を使って整理する。

次の宣言例では、`base` は `cond` で選んだ値である。`Some(v)` のアームは `v + base`、`None` のアームは `base` を返す。分岐を評価する規則は[制御構文](../../../spec/values/expressions.md#syntax-control-flow)に従う。

[構文・型検査用fixture](../../../tests/conformance/documents/spec/0-3-code-style-guide/match_layout.reml)

```reml
fn choose_value(cond: bool, value: Option < i64 >) -> i64 {
  let base = if cond then 1 else 0

  match value with
  | Some(v) -> v + base
  | Option.None -> base
}
```

- 現行の canonical formatter は、この例の型引数の山括弧の前後に空白を入れ、各アームの矢印の前は1スペースにする。構文解析・型検査では `Option<i64>` も受理する。
- `match` の各アームは、先頭の `|` を同じ深さに揃える。`->` の右側が1行に収まらなければ改行し、継続行を2スペース下げる。パターンの構文は[C.3](../../../spec/values/patterns.md#c3-パターンマッチの活用)、網羅性は[1.2 D.2](../../../spec/values/patterns.md#d2-網羅性exhaustivenessの保証)を参照する。

<a name="5-宣言のスタイル"></a>

## 宣言の書式

以下では、束縛、関数、型と実装、効果とハンドラの順に、宣言の書き方を示す。宣言を置ける場所や構文は[宣言の種類](../../../spec/source/modules.md#b4-宣言の種類)、効果の契約は[効果と Capability](../../../spec/control/effects.md)で確認する。

<a name="51-let--var"></a>

### 束縛と再代入

`let` と `var` は、束縛へ再代入するかどうかで使い分ける。値そのものの更新と束縛先の置換の違いは[可変性と不変性](../../../spec/control/bindings-and-ownership.md#a2-可変性writeとデータの不変性)を参照する。

- 再代入しない束縛は `let` を既定とし、再代入が必要な場合だけ `var` を使う。
- 再代入は `=` の前後に空白を入れて書き、1行に複数の再代入を置かない。言語が受理する代入の詳細は[B.4](../../../spec/source/modules.md#b4-宣言の種類)に従う。
- パターン束縛で値を分解し、使わない値は `_` で明示する。ここでの `_` はパターンのワイルドカードであり、未対応のパイプ占位とは区別する。
- 蓄積処理は `List.fold` / `Iter.try_fold` 等を優先し、蓄積目的の `var` を避ける。解析器サンプルの逐次更新もfoldで表し、処理の流れと効果スコープを読み取りやすくする。[std.collectionsの反復子](../../../libraries/std/collections/reference.md#6-パイプラインと短絡)を参照する。

<a name="36-関数シグネチャ"></a>

### 関数のシグネチャ

行全体は[100文字を目安](#31-文字コードと行長)にし、引数の並びは次の基準で早めに折り返す。

- 引数の並びが80文字を超えたら、引数ごとに改行する。開き括弧の後と閉じ括弧の前で改行し、各引数を同じ深さに揃える。
- 宣言側の既定値付き仮引数は `name: Type = default`、呼出し側の名前付き引数は `call(arg: value)` と書く。`=` の前後と `:` の後に空白を入れる。引数名や既定式を使う例は、宣言へ直接解決される呼び出しで示す。 [関数の呼び出しと引数](../../../spec/values/expressions.md#c2-関数の呼び出しと引数)

<a name="52-関数無名関数"></a>

### 関数本体とラムダ

- 短い関数の本体は、`=` に続く式で書く。複数行の処理はブロックにまとめる。

次の宣言断片は、`add` の式本体と、再帰関数 `fact` のブロック本体を対比する。処理の内容に合わせて本体の書き方を選び、[関数宣言の構文](../../../spec/source/modules.md#b4-宣言の種類)に従う。

[構文・型検査用fixture](../../../tests/conformance/documents/spec/0-3-code-style-guide/function_bodies.reml)

```reml
fn add(lhs: i64, rhs: i64) -> i64 = lhs + rhs

fn fact(n: i64) -> i64 {
  if n <= 1 then 1 else n * fact(n - 1)
}
```

- 短いラムダは `args => expr` を基本とする。型を書くときも `(x: int) -> int => expr` とし、推論できる型は省く。本体の全体が `<=` か `>=` の比較のときは、矢印と見分けやすいように `x => (x <= 0)` と括弧で囲む。`reml fmt` はこの括弧を付け外ししない。引数を1個取る関数へその場で渡すラムダは、`(a, b) => expr` でタプルを分解する。変数に入れるラムダのように期待される型がない場所では `((a, b)) => expr` と書く。`fn` でラムダを書く場合は `fn(args) { ... }` または `fn(args) = expr` を使う。 [C.5](../../../spec/values/expressions.md#c5-無名関数ラムダ)
- 属性は宣言の直前に置く。単独なら `@pure`、関連する短い指定なら `@[pure, inline]` を目安にする。採否を決める `@cfg(…)` は独立した行に置く。長い囲みは `@[` で改行し、2文字下げて一行一項目とし、最後にもコンマを付ける。単独形の列記も使える。整形では囲みを自動的に結合・分割しない。
- 関数の効果注釈は、戻り値型の後に `!{io}` などで書く。属性、効果集合の注釈、`effect` 宣言の役割は区別し、[B.4](../../../spec/source/modules.md#b4-宣言の種類)と[属性契約](../../../spec/compile-time/attributes.md)で確認する。

<a name="53-型トレイト実装"></a>

### 型・トレイト・実装

宣言やメソッドを並べる推奨順は、実装を許す条件を追加する規則ではない。実装の所有者と競合条件は[コヒーレンス](../../../spec/values/traits.md#b2-実装の競合を防ぐルールコヒーレンス)で確認する。

- ADTの各バリアントは縦に並べる。コンストラクタの引数が1行に収まらない場合は、括弧の内側で改行し、同じ深さに揃える。
- トレイトでは、本体を持たないメソッドの宣言と、既定の本体を持つメソッドを区別する。本ガイドでは、宣言だけのメソッドは改行で終え、末尾に `;` を付けない。これは本ガイドの書式であり、言語が受理する終端の選択肢とは分けて読む。本体は、関数と同じ式形式またはブロック形式で書く。[B](../../../spec/values/traits.md#b-トレイトtrait-型の振る舞いと制約)を参照する。
- `impl` の項目は、関連定数、コンストラクタ、公開メソッド、内部メソッドの順を基本とする。APIを理解する順序を揃えるための配置であり、型やトレイトの所有関係、実装の可否は型仕様に従う。

<a name="54-効果宣言とハンドラ"></a>

### 効果宣言とハンドラ

効果の宣言、操作の発生、ハンドラによる捕捉は、それぞれ別の段階である。属性・効果タグ・権限の関係は[E.2.1](../../../spec/control/effects.md#e21-効果宣言と-capability-連携)で確認する。

- `effect` 宣言には、効果の名前・タグ・目的を添える。操作の名前は動詞を基本とする。必要なstage・realmの属性は省略せず、使用するlaneの条件を示す。[1.1 B.5](../../../spec/control/effects.md#b5-効果宣言とハンドラ構文実験段階)を参照する。
- 操作を実装する `handler` 宣言と、ハンドラを計算へ適用する `handle ... with ...` を分けて説明する。操作の引数、再開、`return` 節は対応する構文に従う。複雑なハンドラは、役割ごとにモジュールへ分ける。

<a name="6-失敗制御と安全性"></a>

## 失敗制御と安全性

失敗を値として返す場合と、`try` や `panic` によって途中で脱出する場合を分けて説明する。途中脱出と後始末の関係は[失敗と後始末](../../../spec/control/failure-and-cleanup.md)で確認する。

- 通常の失敗は `Result` / `Option` で表す。`try` は、対象の式と、失敗を返す先の最内の関数またはラムダについて、型の条件が合う場合に使う。エラーの変換が必要なら先に明示する。[std.errors §4](../../../libraries/std/errors/reference.md#4--伝播演算子)を参照する。
- コード例で `panic` を使うのは、開発・検証のために例外的な中断を説明する場面に限る。発生条件と `panic` 効果を明示し、debug APIの効果と混同しない。[A](../../../spec/control/effects.md#a-原則と設計方針)と[B](../../../spec/control/effects.md#b-効果effectsの分類とタグ)を参照する。
- `defer` を説明するときは、資源を獲得する処理と解放する処理を近くに置く。複数の後始末を予約する場合は、後に予約した処理から実行する順序（LIFO）が意図と合うことを示す。[C.6](../../../spec/values/expressions.md#c6-ブロックと変数スコープ)を参照する。
- `unsafe` には、必要な理由、対象、境界条件を日本語コメントで記載する。個別APIの前提と検査は[std.interop](../../../libraries/std/interop/reference.md)に従う。

<a name="7-コメントとドキュメンテーション"></a>

## コメントとドキュメンテーション

- Remlコード例では、項目の説明に `///`、ファイル冒頭の概要に `//!`、実装上の補足やTODOに `//` を使う。 [コメントの字句上の扱い](../../../spec/source/source-text.md#a2-空白改行コメント) [抽出と文書生成](../../../libraries/std/text/reference.md#13-stdtextdoc)
- コメントには、意図と前提を日本語で書く。参照が必要なら、`[構文](../../../spec/README.ja.md#ソースと名前)` のように通常のMarkdownリンクを使う。変わりやすい行番号だけに依存せず、関連する見出しへリンクする。
- 出力例はコードの直後へ `// => ...` の形で示し、何を実行した結果かを添える。検証していない値を実測結果として書かない。
- DSL 属性や複雑な型推論の前提は、対象の宣言の直前で説明する。

処理系の Rust/C 実装では、項目の公開範囲にかかわらず、コメントの要否と記述量は実装者が判断する。 実装コメントの旧案

<a name="8-サンプルの品質基準"></a>

## サンプルの作成と検証

サンプルは、実行例、宣言の断片、仮定を置く説明のどれに当たるかを示す。必要な文脈と期待結果を揃えたうえで、[現在の確認手順](#81-現在の確認手順)に従って確認範囲を記録する。

- 実行例には、必要なモジュール、import、宣言、設定、コマンド、期待結果を揃える。宣言の断片では、省略した文脈と検査用fixtureを示す。未定義APIを使って仕組みを説明する場合は、そのAPIについて仮定していることを明示する。
- 例を再現するために必要な効果、型引数、Capability、targetの条件を記載する。正式仕様として記載されていることと、すべての実行engineで実装されていることを分けて確認する。
- スタイルを比較するときは「推奨」「非推奨」と理由を示す。非推奨の書式と、言語として拒否される構文を区別する。
- 仕様と競合する記述を見つけた場合は、根拠と意味の変更有無を確認し、関連する章・実装・検証の同期先を記録する。

<a name="81-現在の確認手順"></a>

### 整形・型検査・実行の手順

| 確認すること | 手順 |
| --- | --- |
| 整形後の書式 | `reml fmt --check --profile canonical <fixture>` で正準の書式と照合する。 |
| 構文・型 | `reml check --output json <fixture>` で診断を確認する。開発中のフロントエンドを直接調べる手順は[検査用のソース](../../../tests/conformance/documents/spec/0-3-code-style-guide/README.md)を参照する。 |
| 実行結果 | 必要なターゲットと Capability を指定して `reml run` を実行し、期待する出力・終了値を確認する。 [公開 CLI ガイド](../../guides/tooling/reml-cli-current.md) |
| 第一級テストと DSL 向けの検査 | [第一級 `test` 宣言](../../../spec/boundaries/tests.md#b01-第一級test宣言)と[テスト API](../../../libraries/std/testing/reference.md)を参照する。 |
| JSON 診断 | [診断の wire 形式](../../guides/tooling/diagnostic-format.md#stable-diagnostic-wire-400)と[診断 Schema](../../../compiler/frontend/schemas/diagnostic.schema.json)で照合する。 |

`<fixture>` は検査するファイルのパスに置き換える。例を更新した場合は、対応するソース、使ったコマンド、実際に確認した結果を記録する。

<a name="付録フォーマットチェックリスト"></a>

## 提出前のチェックリスト

1. `module` と `use` の順序、参照の起点となるdomain、入力形態の条件は正しいか。[ファイル構造とモジュール記述](#2-ファイル構造とモジュール記述)で確認する。
2. 2スペースのインデントを使い、式とブロックの境界を揃えているか。[フォーマット規約](#3-フォーマット規約)で確認する。
3. 名前の種類に合う `snake_case` / `PascalCase` と、正準の型名・効果タグを使っているか。[命名規約](#4-命名規約)で確認する。
4. パイプによる第一引数への挿入と、継続行の整列を読み取れるか。[パイプとチェーン](#34-パイプとチェーン)で確認する。
5. 失敗する処理について、`Result` / `Option` と前置 `try` の適用条件を確認したか。[失敗制御と安全性](#6-失敗制御と安全性)で確認する。
6. コメントで意図・前提・例の分類を説明し、検査や実行の範囲を記録したか。[コメントとドキュメンテーション](#7-コメントとドキュメンテーション)と[サンプルの品質基準](#8-サンプルの品質基準)で確認する。

<a name="82-履歴2025年11月のrust-frontend監査"></a>

## 2025 年 11 月の Rust フロントエンド監査

以下には、2025年11月の移行期に用いた監査手順、保存先、達成記録を残す。当時の「基本手順」「正規手順」、Schema値、テスト名、KPIは、その時点の条件である。現在の手順や、全経路への対応を保証する根拠としては扱わない。Rust移行資産は履歴入口から辿る。

- **言語仕様書のコード片と型検査の旧運用。** コード片は `tests/conformance/documents/spec/1-1-syntax/*.reml` へ配置する。当時の基本手順は `cargo run --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend -- --emit-diagnostics <sample> --emit-typeck-debug reports/spec-audit/ch1/<sample>-YYYYMMDD-typeck.json --emit-impl-registry tmp/<sample>-impls.json` である。

  出力された `typeck` JSONに `schema_version = "3.0.0-alpha"`、`stage_trace`、`used_impls` が含まれることを確認する。Streaming経路の検証では `cargo test --manifest-path compiler/frontend/Cargo.toml streaming_metrics -- --nocapture` を併用し、`reports/spec-audit/ch1/streaming_metrics-YYYYMMDD-log.md`／`reports/spec-audit/summary.md` にコマンドと結果を記録する。
- **正準サンプルとフォールバック。** Rust Frontendが受理できなかった期間のフォールバック（`*_rustcap.reml`）は履歴として `examples/` に残す。監査ベースラインとCLI/Streamingチェックリストには、正準サンプルだけを使う。

  2025年11月21日の記録では、`use_nested.reml` と `effect_handler.reml` は Streaming Runner を含む当時の全経路で診断0件だった。検査では `FrontendDiagnostic.extensions.trace_ids` とトレースを突き合わせ、handle / perform / resume / block の4系統を確認した。

当時の監査記録と手順は履歴資料として保管している。現行の検査には[適合例の確認手順](../../../dev/examples/README.md)を使う。
