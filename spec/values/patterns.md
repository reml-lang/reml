# パターン

パターンによる値の照合と束縛、アームとガードの評価、型検査と網羅性を定めます。構文の生成規則は[形式文法](../grammar/grammar.md#5-パターン)を参照してください。

- `match` の成功・不一致とガードの順序は、[アームとガードの評価](#パターンマッチmatchexprの評価規則)にあります。
- `let` に使えるパターンの条件と、`match` のアーム全体に求める条件は[網羅性の規則](#d2-網羅性exhaustivenessの保証)にあります。宣言後の名前のスコープは[束縛と所有権](../control/bindings-and-ownership.md)で扱います。

<a name="c3-パターンマッチの活用"></a>
<a name="パターンマッチの活用"></a>

## 照合と束縛の基本

パターンは、値の形を照合し、必要な部分を名前へ束縛するための記述です。

`match`は照合結果に応じて処理を分岐し、`let`などは値を分解して束縛します。

配置と、不一致を防ぐ検査は用途ごとに区別します。

パターンの用途に応じた条件は、[値束縛](../control/bindings-and-ownership.md#値束縛とパターンの分解let--var)と[`match`式](#match-式パターンマッチ)で確認してください。ここでの形の一覧だけで、各位置での使用条件や網羅性まで決まるわけではありません。

| 種類 | パターン例 | 照合・束縛の意味 |
| --- | --- | --- |
| 名前・ワイルドカード | `x`、`Value`、`結果`、`_` | 単独の名前は値を束縛し、`_`は値を無視する |
| リテラル | `-7`、`0.1`、`true`、`'字'`、`"ok"`、`()` | 対象の型において、指定した値と一致するか調べる |
| タプル・レコード | `(x, y, _)`、`{ x, y: y0 }` | 対応する要素・フィールドを分解する。レコードのラベルと束縛名を区別する |
| コンストラクタ・入れ子 | `Some(x)`、`状態.失敗(理由)`、`Option.None`、`.None` | 引数付きのバリアントは括弧内にパターンを書く。所属型を照合対象から決められる場合は先頭のドットで型名を省略できる |
| スライス | `[head, ..tail]`、`[]` | 配列・スライスを分解する。前者は先頭と残りを束縛し、後者は空の場合に一致する。`..`は1パターンに高々1つ |
| 範囲 | `1..=MAX_INDEX`、`'a'..='z'` | 整数または文字を境界で照合する。`..=`は上限を含み、`..`は上限を含まない。境界の型と順序も検査する |
| 選択（or） | `0 \| 1` | いずれかのパターンに一致すれば、そのアームの候補になる |
| エイリアス | `pat as name` | `pat`で分解した束縛に加え、照合した値全体へ名前を付ける。同じパターン内の重複束縛は`pattern.binding.duplicate_name` |

`match` のアームで単独の束縛名が照合対象の型の引数なしバリアント名と一致すると、`pattern.binding.variant_name` で警告します。例えば `Fewer` は値を束縛し、`.Fewer` はバリアントを照合します。警告によって束縛の意味は変わりません。

例えば `match value with | None -> None` は、`None` という名前に値全体を束縛します。`Option.None` が一致したときだけ分岐するには `| Option.None -> ...` と書きます。引数付きの照合では `Some(x)` と `some(x)` のいずれも、同じ綴りの宣言済みコンストラクタを探します。 [実行例](../../tests/compatibility/documents/1-1-syntax/pattern_names.reml)

`match tree with | .Empty -> ...` の `.Empty` は、照合する値の型に属するバリアントを表します。式でも `let tree: Tree = .Empty` や `fn empty() -> Tree = .Empty` と書けます。引数やフィールドでは、その位置の期待型を使います。所属型が定まらない場合は `Tree.Empty` のように型を明示します。

レコード引数を取るバリアントは `Tree.Node { value, left, right }` で構築し、`Tree.Node { value, left, .. }` で分解できます。それぞれ `Tree.Node({ value, left, right })` と `Tree.Node({ value, left, .. })` と同じ意味です。所属型を文脈から選ぶときは `.Node { value, left, right }` と書けます。 [二分探索木の例](../../docs/examples/collections/binary_search_tree/main.reml)

名前付きバリアントの宣言では `left: Tree = .Empty` のようにフィールドの既定式を指定できます。構築時にフィールドを明示すると、その既定式は評価しません。明示したフィールドを記述順に評価し、続いて省略したフィールドの既定式を宣言順に評価します。既定式の名前は型を宣言したモジュールで解決し、フィールド型を期待型として型検査します。既定式の補完は、同じプロジェクト内のインポート先から構築するときにも働きます。

不変かつ共有可能な直和型への呼び出しでは、`&self` が `self: &Self` を表し、所有する値から読み取り借用できます。読み取り借用した直和型の照合では、整数・真偽値などのスカラーを値で取り出し、子の直和型やレコードを借用のまま受け取ります。得た借用は照合や借用引数として使えます。 [借用による二分探索木の検索と走査](../../docs/examples/collections/binary_search_tree/main.reml)

次の例では、`head_or_zero`は空配列に0、それ以外に先頭の値を返します。

`band`は0または1に10、2から4に20、それ以外に0を返します。

`main`の結果は22 + 20 = 42です。

```reml
fn head_or_zero(xs: List<int>) -> int =
  match xs with
  | [head, ..tail] -> head
  | [] -> 0

fn band(n: int) -> int =
  match n with
  | 0 | 1 -> 10
  | 2..=4 -> 20
  | _ -> 0

fn main() -> int = head_or_zero([22, 99]) + band(3)
```

[match_patterns.reml](../../tests/compatibility/documents/1-1-syntax/match_patterns.reml)はこの例に対応します。

複数のアームを照合する順序は[`match` の評価](#パターンマッチmatchexprの評価規則)で定めます。

整数パターンの値域は照合する要素の整数型で決まります。負号は整数と浮動小数点のリテラルに付けられます。浮動小数点パターンは対象の精度で丸め、数値の等値を調べます。正負のゼロは一致し、NaN は浮動小数点リテラルに一致しません。

範囲の整数リテラル境界にも照合する型の値域が適用されます。たとえば `u8` を照合する `0..=256` は上限の値域違反です。

境界には、スコープ内の `const` の名前も使えます。型検査時に値が確定する整数または `char` の定数で、照合する値と同じ型を持つものに限ります。型検査で確定した値を、境界の順序検査、網羅性検査、実行時の照合に使います。たとえば `const MAX_INDEX: int = 90 + 2` に対する `1..=MAX_INDEX` は、`1..=92` と同じ値に一致します。ソースプロジェクト内で公開された定数は `Limits.MAX_INDEX` のような修飾名でも指定できます。名前で書いた境界からは束縛を作りません。 [定数境界の回帰例](../../tools/reml/tests/fixtures/reliability/modules/constant_range_patterns.reml) · [別モジュールの定数を境界にする例](../../tools/reml/tests/fixtures/reliability/modules/imported_range_bound/main.reml)

レコードパターンは記述したフィールド名で値を取り出し、内側のパターンを照合します。`{ field }` は同名の束縛を作り、`..` で残りのフィールドを省略できます。

`Point { x, y }` のように、前に `struct` やレコードの型名を書けます。値の分解は `{ x, y }` と同じで、照合する値の型が `Point` でなければ `type.mismatch` になります。汎用型の名前には型引数を書きません。名前がバリアントを指す場合は、そのバリアントのパターンになります。 [適合例](cases/core/runtime/struct-pattern-ok.reml) · [型が違う例](cases/core/runtime/struct-pattern-type-error.reml)

各パターンに必要な型と、結果の束縛は[型の整合性](#d1-マッチパターンの整合性チェック)で確認できます。

文字の範囲は Unicode スカラ値の順序で照合します。`'0'..='9'` は `'0'` と `'9'` を含み、`'A'..'C'` は `'A'` と `'B'` に一致します。`..'A'` と `'A'..` のように片側の境界も省略できます。両方の境界がある場合、下限が上限を超えると `pattern.range.bound_inverted` を報告します。 [文字範囲の回帰例](../../tools/reml/tests/fixtures/reliability/parser/char_ranges.reml)

<a name="補足事項パターン"></a>

## 選択肢・別名と結合優先度

以下では、結合の読み方と、構文だけでは決まらない型・束縛・失敗の条件を説明します。

構文の受理、型検査、網羅性、実行はそれぞれ確認します。

### 結合優先度

パターンの生成規則は[形式文法の「パターン」](../grammar/grammar.md#5-パターン)を参照してください。

次の表は、生成規則が表す結合の層を、内側から外側の順に示します。

| 層 | 読み方 |
| --- | --- |
| `BindingPrimary` | 基本形。内側に置く`Pattern`は、その入れ子の範囲で読む |
| `BindingPattern` | 基本形に`as`の束縛名を付ける |
| `OrPattern` | `\|`で選択肢を並べる |

`pat1 | pat2 | pat3`を左結合でまとめる規則を保持します。

ASTが選択肢を平坦な列で持つことは、別の意味の結合規則を選んだということではありません。

`as` は選択肢の区切り `|` より強く結合します。`1 | 2 as whole` は後ろの選択肢だけに名前を付けます。選択肢はすべての枝で同じ名前を同じ型で束縛する必要があり、これらの例は型検査で拒否されます。選択肢全体に名前を付ける場合は `(1 | 2) as whole` と書きます。

### 各パターンの仕様とエラー条件

型の条件、不一致として次へ進む条件、診断を出す条件を表で確認し、実装との照合事項へ進みます。

| 対象 | 条件・不一致・診断 |
| --- | --- |
| 部分active | 戻り値は`Option<T>`。`Some`の値を取り出して照合し、`None`なら次のarmへ進む |
| 完全active | 変換後の値`T`を返し、常に成功する形として扱う。計算が終了するかどうかや、`panic` が起きるかどうかは、本体の計算による |
| regexの対象 | 文字列またはバイト列。それ以外の型は`pattern.regex.unsupported_target` |
| sliceの対象 | 配列・sliceの要素を照合する。対象型が合わなければ`pattern.slice.type_mismatch` |
| sliceの残り指定 | 1パターン内の`..`は高々1つ。重複は`pattern.slice.multiple_rest` |
| rangeの境界型 | 対象と境界の型を照合し、不一致は`pattern.range.type_mismatch` |
| rangeの名前付き境界 | 名前が型検査時に値の確定する定数を指さない場合は `pattern.range.bound_not_constant` |
| rangeの上下限 | 整数または文字の両端があり、下限が上限を超える場合は `pattern.range.bound_inverted` |
| 束縛名 | 同じパターン内の重複は`pattern.binding.duplicate_name`。入れ子の`as`を跨ぐ場合も検査する |

スライスパターンは、`..` を省略すると要素数が等しい配列に一致します。`..` がある場合は、前方と後方に書いた要素の合計以上の長さを要求します。長さが一致条件を満たしてから、対応する各要素を照合します。`..name` は両端の要素を除いた中央部分に名前を付けます。

rangeは下限・上限を省略でき、両方を省略した範囲は、その対象の値をすべて照合するワイルドカード相当です。

`..=`は上限を含み、`..`は上限を含みません。

字句上の`..=`は`..`と`=`の二つのtokenとして扱います。

文字範囲の型検査の調査は F41、名前付き境界を導入する前の調査は F123 を参照してください。 実行台帳

書かれた境界を処理できないことと、境界を省略したことは区別してください。

regexの文字列の囲みと正規化は[データリテラル](../source/source-text.md#a4-データリテラル)を参照してください。

A.4だけで正規表現の演算子・照合方法・不正な本体の診断までを定めるものではありません。

`RegexBody`の参照先・適用する文法と各engineの対応はF66/F122で継続します。タプル、レコード、コンストラクタ、スライス内の対象型は、その位置の要素・フィールド・ペイロードの型で検査します。

現行実装では、ネイティブAOTとLLVM JITはPCRE2、MIRはRustの`regex` crateを使って入力全体を照合します。
PCRE2 の照合は入力とパターンのバイト長を使い、埋め込み NUL も含めます。不正なパターンはネイティブでは不一致として扱います。
MIRでパターンをコンパイルできない場合は `execution.mir.regex_pattern_invalid` を返します。
エンジン共通の正規表現方言と異なる方言で受理されるパターンの扱いはF122で継続します。 実行台帳のF122

エイリアス`as`は、分解した一部に加えて**照合した値全体**を束縛します。

recordやsliceの「残り」の束縛とは区別してください。

次の例では`whole`が`Some(42)`全体、`inner`が42です。

`None`にもアームを設けています。

```reml
fn main() -> int =
  match Some(42) with
  | Some(inner) as whole -> inner
  | Option.None -> 0
```

[match_alias.reml](../../tests/conformance/documents/spec/1-1-syntax/match_alias.reml)はこの例に対応し、42を返します。

## パターンを使う位置

| 位置 | 一致条件と束縛の範囲 |
| --- | --- |
| `let` / `var` | 初期化式の型が取り得る値すべてに一致するパターンを使います。束縛は宣言のあるスコープに導入します |
| `let ... else` | 一致しない値があり得るパターンを使えます。束縛は後続の文で有効です。不一致なら `else` で処理を抜けます |
| `if let` | 一致したときの分岐で束縛を使います。不一致なら `else` を評価し、省略時は `()` を返します |
| `while let` | 一致する間、本体を評価します。束縛はその回の本体で有効です。不一致でループを終了します |
| `for` | 要素の型が取り得る値すべてに一致するパターンを各要素に適用します。束縛はその回の本体で有効です |
| `match` | 複数のアームで候補を試します。照合で得た束縛をガードやアームの本体で使います |

`if let パターン = 式 { 本体 } else { 代替 }` は右辺を一度評価します。一致した場合は本体でだけパターンの名前を使えます。不一致の場合は代替を評価します。`else` を省略した形は不一致時に `()` を返します。型と効果は対応する二分岐の `match` に従います。一つの式で値を選ぶ場合は `if let パターン = 式 then 値 else 代替` と書けます。

`let パターン = 式 else 脱出` は、一致した束縛を後続の文で使います。脱出する側は、一つの式かブロックで書きます。失敗の処理を先に書いて、成功の処理を字下げせずに続けられます。規則は[文の文法](../grammar/grammar.md)を参照してください。

各位置の規則は[束縛と所有権](../control/bindings-and-ownership.md)、[分岐と反復](expressions.md#c4-制御構文-if--match--ループ)も参照してください。

## `match` 式（パターンマッチ）

使えるパターンと型の検査は、[パターンマッチの活用](#c3-パターンマッチの活用)と[パターンマッチにおける型の検査](#d-パターンマッチにおける型の検査)を参照してください。以下の手順はアーム選択の説明であり、エイリアスとガードの残る照合は後掲のF49で扱います。

`match`は、一度評価した値をアームへ順に照合し、採用したアームの本体を実行する式です。対象式の後に `with` とアーム列を書く形式と、アーム列を波括弧で囲む形式があります。

次の例は、status codeからメッセージを選びます。

```reml
fn message(status_code: int) -> string =
  match status_code with
  | 0   -> "success"
  | 404 -> "not found"
  | 500 -> "server error"
  | _   -> "unknown"

fn main() -> int = if message(404) == "not found" then 42 else 0
```

[control_match.reml](../../tests/conformance/documents/spec/1-1-syntax/control_match.reml)はこの例に対応します。

`message(404)`は`"not found"`となり、`main`は42を返します。

波括弧形式では、`|` で始まるアームを1個以上置きます。各アームの先頭の `|` が区切りになり、最後のアームの後に `}` を置きます。同じ行に複数のアームを書けます。対象式に含まれるレコードやブロックは、その式の規則で読み取ります。

```reml
fn main() -> int =
  match Some(42) {
    | Some(n) when n > 0 -> n
    | _ -> 0
  }
```

[control_match_braced.reml](../../tests/conformance/documents/spec/1-1-syntax/control_match_braced.reml)はこの例に対応し、42を返します。

入れ子の波括弧付き `match` では、対応する `}` までがその式のアーム列です。字下げが外側のアームと同じでも、この境界でアームの所属が決まります。内側に `with` を書く場合は、そのアームを外側のアームより深く字下げします。`if c then 0 else match …`、`scope do match …`、`x => match …` のように、内側の `match` が本体の末尾にある場合も同じです。丸括弧や波括弧の中で始まるアームは、字下げが浅くても、括弧の外の `match` には属しません。

ガードからの名前の参照と評価手順について、説明と実装の対応は照合課題F49に残しています。

### パターンマッチ（`MatchExpr`）の評価規則

1. 対象式を一度だけ評価します。
2. 上から順にアームを照合します。選択肢は左から試し、最初に一致した選択肢の束縛を使います。部分アクティブパターンが `None` を返した場合、そのパターンは不一致です。
3. 一致したアームに `when` があれば、その `bool` の条件式を一度評価します。偽なら次のアームへ進みます。
4. 採用したアームの本体だけを評価し、その値を `match` の値とします。アームの結果型と網羅性は[静的検査](#d-パターンマッチにおける型の検査)の対象です。

不一致そのものを診断エラーにはしません。

たとえば `(x, _) | (_, x) when x == 40` が `(40, 41)` に一致した場合、ガードには最初の選択肢の `x = 40` が渡ります。

値全体に付けた別名の型は、照合対象の型です。`bool` を照合した場合、`_ as whole when true` と `_ when true as whole` の `whole` はどちらも `bool` です。ガードから別名を参照できる範囲は F49 を参照してください。 別名の型の検証 実行台帳

ガードとarm全体のエイリアスの記述順は[形式文法（EBNF）のMatchArm規則](../grammar/grammar.md)も参照してください。

<a name="d-パターンマッチにおける型の検査"></a>
<a name="パターンマッチにおける型の検査"></a>

## パターンと `match` の静的検査

型の整合性を調べる範囲を確認してから、各パターンの条件へ進む。構文と照合・束縛の意味は[パターンマッチの活用](#c3-パターンマッチの活用)、取り得る値を覆う条件は[網羅性（Exhaustiveness）の保証](#d2-網羅性exhaustivenessの保証)を参照する。

パターンは、対象の値を照合し、必要な部分を名前へ束縛する。

`match`の型検査では、パターンを対象の型へ適用できるか、束縛した名前がどの型を持つか、ガードとアームの結果型が整合するかを調べる。

これらの**型の整合性**と、取り得る値をすべてのアームが覆うかという**網羅性**は別の検査である。

使える構文と評価順は[パターンマッチの活用](#c3-パターンマッチの活用)と[制御構文](expressions.md#syntax-control-flow)に従う。

`let`などの分解束縛にも型の検査が必要だが、`match`のアームを選ぶ処理と、束縛時の不一致を防ぐ検査を同一視しない。

<a name="d1-マッチパターンの整合性チェック"></a>

### マッチパターンの整合性チェック

構造ごとの条件を表で読み、完全例と実装注記を読み分ける。型スキームを利用する条件は[型推論の基本ステップ（Hindley-Milnerベース）](type-inference.md#c1-型推論の基本ステップhindley-milnerベース)、ガードと網羅性の関係は[網羅性（Exhaustiveness）の保証](#d2-網羅性exhaustivenessの保証)で確認する。

コンパイラは対象の型とパターンの構造を照合し、要素・payload・fieldの型を内側のパターンへ再帰的に渡す。

名前への束縛は、その位置に対応する型を引き継ぐ。

`_`は値を無視し、新しい名前を作らない。

| パターン | 検査する条件と診断 |
| --- | --- |
| 名前、`_` | 対応する値の型を使う。名前は束縛し、`_`は束縛しない。同一パターン内の重複した束縛名は `pattern.binding.duplicate_name`。 |
| リテラル | 対象と照合できる型かを検査し、合わなければ `type.mismatch`。値が等しいかの判定と、型の整合性を分ける。 |
| タプル、レコード | 確定した`Tuple`型では要素数を一致させ、不一致は `pattern.tuple.arity_mismatch`。対応する要素型を内側へ渡す。未確定型に対して要素数を早期確定しない。recordではfield名とその型を照合し、既知のrecordの未知fieldは `type.record.pattern.unknown_field`。 |
| コンストラクタ（`Some(x)`など） | 対象のバリアント定義とpayloadを照合する。別の型のコンストラクタは `type.mismatch`（[適合例](cases/core/runtime/pattern-constructor-type-error.reml)）。引数数の不一致は `type.sum.constructor_arity_mismatch`。payloadの型が合うことと、payloadのすべての値に一致することは別である。 |
| スライス（`[head, ..tail]`など） | 配列・スライス・`List<T>` の要素型を使う。対象型の不一致は `pattern.slice.type_mismatch`、1パターン内の`..`の重複は `pattern.slice.multiple_rest`。長さや各要素の一致条件は網羅性にも関わる。 |
| 範囲（`1..10`など） | 対象と境界が同じ比較可能な型かを検査する。型の不一致は `pattern.range.type_mismatch`、上下限の逆転は `pattern.range.bound_inverted`。`..`と`..=`の上限の扱いは[パターンマッチの活用](#c3-パターンマッチの活用)に従う。 |
| `when`のガード | 条件式は`bool`型でなければならない。パターンで束縛した名前を参照でき、偽なら後続アームへ進む。 |

値を返すアームの結果型も、`match`全体の型として整合させる。

パターンから名前へ型を渡すことだけでは、各束縛を独立に一般化できるとは見なさない。

型スキーム・環境・値制限の条件は[型推論の基本ステップ（Hindley-Milnerベース）](type-inference.md#c1-型推論の基本ステップhindley-milnerベース)〜[値制限（Value Restriction）— 安全のための制限](type-inference.md#c3-値制限value-restriction-安全のための制限)に従う。

次は、tupleから取り出した`Reading`を照合する完全例である。

`Measured`のpayloadは`int`なので、ガードと本体の`amount`も`int`になる。

正の値は最初のアームで返し、それ以外の`Measured`と`Missing`を後続のアームで処理する。

`main`は42を返す。

```reml
type Reading = | Measured(int) | Missing

fn score(value: Reading) -> int =
  match value with
  | Measured(amount) when amount > 0 -> amount
  | Measured(_) -> 0
  | Reading.Missing -> 0

fn main() -> int {
  let (value, _) = (Measured(42), true)
  score(value)
}
```

[pattern_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/pattern_values.reml)はこの例と同一である。

ガード付きの最初のアームだけで、`Measured`の全域を処理したことにはしない。

たとえば整数を `true` や `(head, _)`、`Some(value)` と照合すると、対象型にパターンの型が合わないため `type.mismatch` を報告する。

初期化式の型を網羅する分解束縛の検査は[束縛と所有権](../control/bindings-and-ownership.md#値束縛とパターンの分解let--var)を参照する。

文字範囲の拒否は、[パターンマッチの活用](#c3-パターンマッチの活用)のF41注記を参照する。

<a name="d2-網羅性exhaustivenessの保証"></a>

### 網羅性（Exhaustiveness）の保証

被覆の判定と、コンパイラが後段へ渡す解析結果を定める。直前の完全例とパターンの型条件は[マッチパターンの整合性チェック](#d1-マッチパターンの整合性チェック)、診断を選ぶ方針は[エラー発生時の的確なレポート方針](type-inference.md#c7-エラー発生時の的確なレポート方針)で確認する。

網羅性の検査では、対象の型が取り得る値のうち、どのアームでも処理されない値が残るかを確認する。

`bool`では`true`と`false`、列挙型では各バリアントを確認する。

payloadを持つ場合は、コンストラクタ名を一度書くだけで、そのpayloadの全域を覆うとは限らない。

例えば `Some(1)` は `Some(2)` を処理しない。`Some(_)` は `Some` のすべての中身に一致する。

入れ子になったバリアントにも同じ規則を適用します。`Ok(_)` と `Err(.DivisionByZero)` を並べた場合、別のエラー値を持つ `Err` も覆う必要があります。後続の `Err(_)` でその部分を扱えます。`Some(true)` と `Some(false)` のように複数のアームを合わせて中身をすべて覆うこともできます。 [入れ子パターンの回帰例](../../tools/reml/tests/fixtures/reliability/modules/nested_match_payloads.reml)

`List<T>` を受け取るバリアントでは、`Variant([])` が空リストを、`Variant([head, ..tail])` が非空リストを覆う。ガードなしで両方のアームがあり、同じバリアントのほかの引数も網羅していれば、そのバリアントの全域を覆う。

配列の長さと要素の条件はそれぞれ被覆を制約する。`[]` と `[first, second, ..tail]` では1要素の配列が残る。`[]` と `[1, ..tail]` では、先頭が2の配列が残る。

| 判定 | 診断・扱い |
| --- | --- |
| 未処理の値がある | `pattern.exhaustiveness.missing`（Error）で拒否する。 |
| 先行アームがすべてを覆い、後続アームへ到達できない | `pattern.unreachable_arm`（Warning）を報告する。 |
| `when`ガード付きアーム | 網羅性へ寄与させない。パターン一致だけではガードが真になる保証がない。 |

上の完全例では、ガードのない`Measured(_)`と`Missing`が全域を覆う。

`bool` を照合する `true when condition` と `false` だけでは、条件が偽になる `true` が残る。ガードなしの `true` と `false` の組合せは全域を覆う。

網羅性の検査が確認するのはパターンが対象型の値を覆うかどうかである。初期化式、ガード、本体が終了するかどうかや、`panic` が起きるかどうかは別の問題である。

**解析結果を後段へ渡す。** コンパイラは解析結果を診断の有無だけで破棄せず、各Typed `match`の`reml.match-coverage/1` witnessとして保持する。

ここでwitnessは、後段が網羅性の判定根拠を照合するための構造化情報である。

| 情報 | 役割 |
| --- | --- |
| `match_id` | owner DefIdと構造順に基づくmatchのidentity。source spanをidentityに使わない。 |
| `domain`、nominal identity、正準constructor集合 | 何を対象に解析したかを表す。 |
| source順のarm情報 | pattern分類、constructor情報、guardの有無を保持する。guard付きarmのconstructor情報だけを全域被覆の根拠にしない。 |
| `exhaustive`、欠落constructor、到達不能arm | 解析の結論と不足・重複の情報を後段へ渡す。 |
| `coverage_sha256` | witness本体のcanonical digest。TypedとMIR `MatchLoweringPlan`へ同じ値を渡す。 |

空白・改行だけの変更ではmatch identityとcoverageのdigestを維持する。

pattern順・constructor coverage・guard・網羅性の変更は、対応するTyped / MIRのsemantic digestを無効化する。

coverageのdigestは上表の構造化情報に対する値であり、式全体のTyped / MIR digestとは区別する。

witnessのdomain分類にはBool・Option・Result・有限sum・record productがある。

> **網羅性と実行の検査。** コンストラクタのペイロードとスライスで調べる被覆、要素数の実行時照合は F54・F81 に再現と追補の範囲がある。 実行台帳

## アクティブパターン宣言（`pattern`）

パターン全体の照合と束縛は[パターンマッチの活用](#c3-パターンマッチの活用)、型の検査は[マッチパターンの整合性チェック](#d1-マッチパターンの整合性チェック)も参照してください。

`pattern` は値を調べたり変換したりする処理を宣言し、その結果を `match` のパターンとして利用できるようにします。

宣言の本体が返す値の形によって、部分パターンと完全パターンを使い分けます。

```reml
pattern (|Positive|_|)(value: i64) =
  if value > 0 then Some(value) else None

pattern (|Normalize|)(value: i64) = value
```

- **部分パターン `(|Name|_|)`** は `Option<T>` を返します。`Some(value)` は一致時に取り出す値を表し、`None` の場合は不一致として次のアームへ進みます。上の `Positive` は正の値だけに一致します。
- **完全パターン `(|Name|)`** は変換後の値 `T` を返し、パターンによる不一致を持ちません。上の `Normalize` は入力をそのまま返します。「常に一致する」はパターンの網羅性についての扱いであり、本体の計算が終了するかどうかや、`panic` が起きるかどうかは、パターンの網羅性とは別です。

適用時は、たとえば `match 42 with | (|Positive|_|) n -> n | _ -> 0` と書きます。正の場合は `n` を取り出し、0 以下の入力なら後続アームの0を返します。

完全パターンの適用は `(|Normalize|) n` です。

完全・部分のどちらでも、名前の後ろに書いたパターンを変換結果に照合します。その照合に失敗した場合は次のアームへ進みます。たとえば `(|Normalize|) 0` は、変換結果が `0` の場合だけ一致します。タプルなどに入れ子にした場合も、先に調べた要素が不一致なら、残りの要素の変換は呼び出しません。

対応する [active_patterns.reml](../../tests/conformance/documents/spec/1-1-syntax/active_patterns.reml) には両方の宣言と適用を含めています。

一致しなかったことを返すには `Option` を使います。

以前の「`Result` より `Option` を推奨」という補足は、部分パターンの戻り値を `Result` へ自由に置き換えることを許可するものではありません。

戻り値契約違反と効果違反は別の診断です。

`@pure` の文脈では効果付きパターンの利用を拒否する契約であり、効果の加算・Stage/Capabilityの条件は[アクティブパターンの効果扱い（ドラフト）](#c3-アクティブパターンの効果扱いドラフト)で扱います。

部分パターンの本体の型が確定したら、その型が `Option<T>` かを検査し、`T` の値を取り出して内側のパターンに渡します。本体が補助関数の返値や局所束縛を返す場合にも同じ規則を使います。 実行台帳

<a name="c3-アクティブパターンの効果扱いドラフト"></a>

### アクティブパターンの効果扱い（ドラフト）

戻り値と効果の区別、呼出しの評価順、診断、例と実装差の順に確認します。ドラフトの契約と、照合注記が記録する受理・実行の範囲を分けて読みます。

この節は、アクティブパターンを呼ぶときの効果と診断の契約を示すドラフトです。宣言と戻り値の基本形は [アクティブパターン宣言（`pattern`）](#アクティブパターン宣言pattern)を参照してください。

部分パターンは `Option<T>` を返し、`None` なら次のアームへ進みます。完全パターンは値 `T` を返します。

この戻り値の区別と、処理の効果は別の検査対象です。

`match` は、まず調べる値（スクラティニー）を評価し、その後にアクティブパターンを呼びます。

パターンの呼出しで生じ得る効果を、アームの効果へ加算します。呼出しをパターンとして書いたことを理由に、通常の関数呼出しが持つ効果やStage/Capabilityの条件を省略しません。

| 検査対象 | 契約と診断 |
| --- | --- |
| 戻り値 | 戻り値契約に違反する場合は `pattern.active.return_contract_invalid` を報告する |
| 純粋性 | `@pure` 文脈で効果付きアクティブパターンを使う場合は `pattern.active.effect_violation` を報告する |
| Stage / Capability | 要件を持つ効果タグは通常の関数呼出しと同様に検査し、その要件に不一致があれば `effects.contract.stage_mismatch` も報告する |
| 補助診断 | 戻り値違反と効果違反を区別し、必要に応じて `Diagnostic.secondaries` で関連箇所を補足する |

戻り値と効果の両方に違反する入力では、両方の原因を保持します。

診断の論理モデルとCLI JSONのfield名は同一と仮定せず、位置・補助情報の公開形は [std.systemのdiagnostics](../../runtime/reference/diagnostics-audit-capabilities.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)に従います。特定の一件の診断があることを、残る検査が不要である根拠にはしません。

[既存の完全例](../../tests/conformance/documents/spec/1-1-syntax/active_patterns.reml)は、部分パターンの一致/不一致と、完全パターンによる値の受渡しを示し、`main` は42を返します。

これは効果付きパターンをpureな文脈で使ってよいことを示す例ではありません。

アクティブパターン本体とその呼出し先の効果は、パターンを照合する式の効果に加えます。純粋性の違反は `pattern.active.effect_violation` で報告します。 直接呼出しと補助関数経由の検証

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
