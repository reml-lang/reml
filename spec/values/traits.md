# トレイト

トレイトの宣言、実装の選択と一意性、関連項目と制約を定めます。コンパイル時関連値の評価は[コンパイル時評価](../compile-time/comptime.md)を参照してください。

<a name="トレイトと実装trait--impl"></a>

## トレイトの宣言と実装

traitの要求と明示呼び出しは[トレイト宣言の基本](#b1-トレイト宣言の基本)、実装の所有・重複・解決は[実装の競合を防ぐルール（コヒーレンス）](#b2-実装の競合を防ぐルールコヒーレンス)で確認してください。

`trait` は型に要求する操作や関連する型・定数をまとめます。`impl TraitRef for Type` はその要求を満たす実装を与えます。

以下では、文字列を返す操作を要求する `Show<T>`、関連型・関連定数を持つ `Iterator<T>`、supertraitを持つ `ExactIterator<T>` の宣言の形を示します。

```reml
// トレイトの定義（メソッドの要件）
trait Show<T> {
  fn show(value: T) -> string
}

trait Iterator<T> {
  type Item;
  comptime let EMPTY: i64 = 0;
  fn next(value: T) -> Item;
}

trait ExactIterator<T>: Iterator<T> {
  fn exact_size(value: T) -> i64;
}

// 型へのインターフェース実装
impl Show<i64> for i64 {
  fn show(value: i64) -> string = "Int64"
}

fn render<T>(value: T) -> string where T: Show {
  Show.show(value)
}

```

この `show` は実装の選択を説明するため、引数の数値にかかわらず型を示す文字列 `"Int64"` を返します。数値の書式化APIの実装例ではありません。

`Iterator` と `ExactIterator` は要求の宣言だけであり、この例には対応する実装を含めていません。

**トレイト実装の検査。** 現行の意味規則では、具体型に対する実装・型引数を持つ実装・条件付き実装について、参照するtraitの存在と型引数の個数を検査します。必要なmethodと既定実装の集合、余分・重複したmethod、型置換後の引数・戻り値・効果・method自身の型引数も検査対象です。

借用した値 `&T` からも、`T` に実装したトレイトのメソッドを呼べます。`&self` のメソッドの中や、`prop` の既定の本体の中でも同じです。`self` を値で受け取るメソッドを `&T` から呼べるのは、`T` が変更できない共有可能な型の場合です。 [適合例](cases/core/runtime/trait-borrowed-receiver-ok.reml)

関数型に実装したトレイトでは、`&self` のメソッドも関数の値から `h.total()` と呼べます。呼び出しの間だけ関数を借用し、本体では `self(1)` のように呼べます。 [適合例](cases/core/runtime/trait-function-receiver-ok.reml)

制約に使うトレイトの実装は、関数を定義する時点ではなくてもかまいません。呼び出しで実装が見つからなければ `typeclass.obligation.missing` になります。 [適合例](cases/core/runtime/trait-without-impl-ok.reml) · [呼び出す例](cases/core/runtime/trait-without-impl-error.reml)

trait宣言の `where` は各implの暗黙の要件となります。既定methodはimplの対象型・型引数で置換して合成します。

既定の本体と引数の既定式の名前は、トレイトを宣言した場所で決まります。呼び出す側や実装する側に同じ名前があっても、混ざりません。 [適合例](cases/core/runtime/trait-default-names-ok.reml)

**`Self` の項目。** トレイトの既定の本体と `impl` の本体では、実装する型の関数を `Self.unit()`、関連定数を `Self.SIDES` と書けます。関連定数は `SIDES` とも書けます。どちらも、その実装の値です。本体の中の型注釈にも `Self` を使えます。 [適合例](cases/core/runtime/trait-self-item-ok.reml)

- `self` を受け取るメソッドでは、引数の既定式にも `Self.unit()` を書けます。`self` を受け取らない関数の既定式では、実装する型が決まらないので `typeclass.default.self_unavailable` になります。 [拒否する例](cases/core/runtime/trait-self-default-error.reml)
- 引数の既定式では、関連定数を使えません。`typeclass.default.const_unavailable` になります。 [拒否する例](cases/core/runtime/trait-const-default-error.reml)
- 関連定数を型パラメータから `via(Shape for T)::SIDES` と読むことはできません。

空のmarker implと、具体的な期待戻り値型によって一意に選べるreceiverなしのtrait関数も、この契約に含みます。

**型に固有の実装。** `impl Type` はtraitを介さず、型自身に操作を定義します。

固有メソッドは、同じモジュールで宣言した名前付きの型またはニュータイプに定義できます。レシーバーを取るジェネリックな固有メソッドでは、レシーバーの型から `impl` の型引数を推論し、`impl` とメソッドの `where` 制約を検査します。同じ型の固有 `impl` は分けて書けますが、固有メソッドの名前は全体で一度だけ定義できます（`language.impl.method_duplicate`）。次は具体型の例です。

```reml
type Counter = | Counter(i64)

impl Counter {
  pub fn current(self) -> i64 =
    match self with
    | Counter(value) -> value
}
```

`Counter(42).current()` と `Counter.current(Counter(42))` は、それぞれ値から呼び出す形式と、型を明示して呼び出す形式です。primitive型、別名を付けただけの型、構造で決まる型への固有implは `typeclass.inherent.owner_not_local` で拒否します。

<a id="syntax-explicit-type-selection"></a>

`type(Counter).current(Counter(42))` と書くと、選択の起点を型として指定できます。たとえば同じスコープに `Counter` という値があるときも、`type(Counter).current` は型の固有項目を探します。receiverを取るメソッドでは、呼び出しの第1引数にreceiverを渡します。

以前ここにあった `impl Vec<T>` はこの所有条件の例にならないため、同一moduleのnominal型へ置き換えました。

固有implを書けるのは、型を定義したpackageの中だけです。依存packageの型に公開された固有メソッドは、[利用側から呼べます](#inherent-members-across-packages)。

関連関数・関連定数・関連型と上位トレイトは[関連項目と上位トレイト](#b21-関連itemとsupertrait)で定めます。

**実行とpackageの境界。** 同一moduleの静的trait dispatchと上記の固有implは、MIR interpreterとLLVM AOTまでを現行契約の範囲とします。

package利用では、解決済みlockと `reml.trait-environment/4`、`reml.trait-code/2` を検証して依存impl本体を公開CLIのMIR/AOTへ結合します。

依存aliasは正準package identityへ解決するため、異なるpackageの同名traitを区別できます。パスは `package(Left).Trait` のように所有packageを表し、明示的な実装の選択には `via(TraitRef for Type)::method(...)` を使います。

旧 `Left::Trait::method` の連続static選択は正準例として使いません。詳しい型規則は[実装の競合を防ぐルール（コヒーレンス）](#b2-実装の競合を防ぐルールコヒーレンス)を参照してください。

GAT、trait object、動的dispatch、JIT実行は上記の保証に含めません。

この節に対応する [trait_and_inherent.reml](../../tests/conformance/documents/spec/1-1-syntax/trait_and_inherent.reml) は宣言にmainを加えた確認用の例です。

今回の確認範囲は同一moduleのfrontendと補助MIR runnerであり、package結合やAOTの契約全体を再検証した結果ではありません。

<a name="b-トレイトtrait-型の振る舞いと制約"></a>
<a name="トレイトtrait-型の振る舞いと制約"></a>

### トレイトと型の要求

まず宣言と実装の役割を確認したうえで、[トレイト宣言の基本](#b1-トレイト宣言の基本)で呼出し、[実装の競合を防ぐルール（コヒーレンス）](#b2-実装の競合を防ぐルールコヒーレンス)で実装の重複と所有、[トレイトを用いた型の制約（`where` 句）](#b3-トレイトを用いた型の制約where-句)でtraitの要求へと進みます。保証範囲と実装注記は分けて読んでください。

トレイトは、型に求める操作や制約をまとめる仕組みです。`trait`が要求を宣言し、`impl`が対象の型に対する実装を与えます。

コンパイラは、必要な実装を一意に選べることを検査して呼出しを解決します。

[トレイト宣言の基本](#b1-トレイト宣言の基本)では宣言・呼出しと演算子の対応、[実装の競合を防ぐルール（コヒーレンス）](#b2-実装の競合を防ぐルールコヒーレンス)では実装の重複と所有、[関連itemとsupertrait](#b21-関連itemとsupertrait)では関連itemとsupertrait、[トレイトを用いた型の制約（`where` 句）](#b3-トレイトを用いた型の制約where-句)では`where`による要求の書き方を扱います。

**現行契約の範囲。** Static Traits v1の契約は次のとおりです。

これは各機能の保証範囲の説明であり、今回のサンプルがすべてを再検証したという意味ではありません。

| 対象 | 契約 |
| :--- | :--- |
| 宣言と実装の選択 | 利用者定義trait、具体・generic・conditional implの適合検査、空のmarker impl、`where`の要求を扱う |
| 呼出しと辞書 | 明示呼出し、receiver呼出し、receiverなしtrait関数、制約付き関数値を扱う。選択した実装を示すwitnessと、必要な操作を渡す辞書を保持する |
| 関連itemとsupertrait | 関連const、非GAT関連型、supertraitを扱う。関連型のdefault・bound・入れ子のprojection・generic implを構造的に正規化する |
| 失敗する解決 | 実装やprojectionのmissing・ambiguity・cycle・資源上限超過、supertrait/bound不充足を成功MIRへ回復させない |
| 同一moduleの実行 | 上記の静的trait dispatchをMIR interpreterとLLVM AOTまで保証する。local nominal型/newtypeに対する具体的な固有implのreceiver/associated呼出しも対象とする |
| package境界 | resolved lock、版付きの`reml.trait-environment/4`とhashで結合した`reml.trait-code/2`を公開CLIへ渡す。global orphan/overlap、依存closure、proof binding、関連item contractを検証し、依存implの本体をMIR/AOTへ結合する |

traitのidentityは宣言元package・module・宣言に基づき、import aliasや表示名とは区別します。同名のtraitがあっても、最後に登録したものを優先して選ぶことはしません。

foreign primitive等への固有implは所有規則で拒否します。

未承認のrecord identity、GAT、trait object/dynamic dispatch、JIT実行は上の保証に含めません。

**関連型の正準表記。** D013に従い、関連型は`via(TraitRef for Type)::Item`、関連constは`via(TraitRef for Type)::CONST`で選択します。

旧`<Type as TraitRef>::Item`は互換入力の側へ分けます。

[D009/D013の決定](../decisions/language-profile.md#rclp-d009-trait-call-surface)は後から正準表記を改訂したものであり、Static Traits v1の旧projection表記を根拠に正準表記を元へ戻しません。

互換warningの開始や削除時期は、この改稿では変更しません（F29）。 実行台帳のF29

## メソッド呼び出しと実装選択

<a name="b1-トレイト宣言の基本"></a>

<a name="トレイト宣言の基本"></a>

**型パラメータの値。** `value: T` から使えるのは、`where` の制約が与えるメソッドと `prop` だけです。呼び出し側の型に同じ名前の欄やメソッドがあっても使えず、`language.scope.unresolved_ident` になります。 [拒否する例](cases/core/runtime/member-type-parameter-error.reml)

**型が後から決まる値。** 注釈のないラムダの引数では、`value.x` の欄があるかを、使う場所で型が決まった後に確かめます。このラムダは多相にならず、引数の型は1つに決まります。メソッドの呼び出しには `(value: Point) => value.twice()` のような注釈が必要です。関数の終わりまで型が決まらない場合も含め、確かめられない名前は `language.scope.unresolved_ident` です。 [適合例](cases/core/runtime/member-undecided-ok.reml) · [注釈のない例](cases/core/runtime/member-undecided-error.reml)

### `Measure` の呼び出し例

`Measure`の要求、`impl`の署名、二つの呼出しを順に読み比べます。演算子との対応は[組み込み演算子トレイト（MVP対応）](#b11-組み込み演算子トレイトmvp対応)、関連itemとsupertraitは[関連itemとsupertrait](#b21-関連itemとsupertrait)で確認してください。

トレイトの関数シグネチャは、実装に必要な引数と戻り値を定めます。次の`Measure<T>`は、`T`の値から`int`を得る`measure`を要求します。

`impl Measure<int> for int`では、traitの型引数と実装対象をともに`int`としています。traitの型引数と`for`の対象（`Self`）は、意味上は別の情報です。

```reml
trait Measure<T> {
  fn measure(value: T) -> int
}

impl Measure<int> for int {
  fn measure(value: int) -> int = value
}

fn main() -> int {
  let first = Measure.measure(20)
  let second = via(Measure<int> for int)::measure(22)
  first + second
}
```

[trait_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/trait_values.reml)は本文と同一で、構文・型検査と補助MIR実行で結果42を確認しました。

一つ目の呼出しはtrait slotと`Self`の推論を使う省略形、二つ目はtrait引数と対象型を明示する完全形です。同じ一意な実装へ解決される場合に、同じ操作を表します。

**明示呼出しとreceiver。** `Trait::method(value, ...)`の省略形は維持します。

`Self`とtrait引数を固定する場合は`via(TraitRef for Type)::method(...)`を使います。receiverなしの関数も、witnessを一意に証明できなければ曖昧性として拒否します。

`value.method(...)`は、宣言のreceiver metadataと解決済みwitnessが揃う場合に、第一引数をreceiverとして渡す糖衣構文です。traitのreceiver糖衣は受理を維持しますが、公式generatorは明示呼出しを生成します。

<a id="型を指定した呼び出し"></a>

**型を指定した呼び出し。** レシーバーを取らない関数は、型の名前に続けて `Type.method(...)` と呼べます。複合型は `type(List<int>).method(...)` と書きます。汎用関数の中では、制約のある型パラメータも `T.method(...)` と指定できます。呼び出し側が渡した実装を使います。

- 型に同じ名前の固有項目があれば、そちらを選びます。
- 同じ名前の関数を持つトレイトが複数ある場合は `typeclass.method.ambiguous` で拒否します。`via(TraitRef for Type)::method(...)` でトレイトを指定します。
- 戻り値にだけ現れる型引数は、結果を受け取る側の型から決まります。`let user: User = try make(1)` では、`try` が取り出す値の型を使います。どちらからも決まらなければ、曖昧性として拒否します。

[適合例](cases/core/runtime/trait-static-call-ok.reml) · [拒否する例](cases/core/runtime/trait-static-call-ambiguous-error.reml)

返り値の型にも次のメソッドがあり、各呼出しを一意に解決できれば`value.method_a().method_b()`と連鎖できます。

候補が複数ある場合に、source順の先頭へfallbackしてはなりません。

旧sourceの書換えは、文字列置換ではなく、解決したidentity・witness・評価順を検証するsemantic editです。

この例では、要求と実装の署名を見比べられるように引数と戻り値の型を記します。要求署名から省略注釈を推論できる範囲は F75 に記録しています。 実行台帳

<a name="b3-トレイトを用いた型の制約where-句"></a>
<a name="トレイトを用いた型の制約where-句"></a>

## `where` によるジェネリックな要求

まず完全例で宣言・実装・呼出しを対応付け、その後に一般化、解決、辞書の受渡しを読みます。型パラメータは[型変数とスコープ（ジェネリクス）](type-inference.md#a3-型変数とスコープジェネリクス)、一般化と具体化は[型推論の基本ステップ（Hindley-Milnerベース）](type-inference.md#c1-型推論の基本ステップhindley-milnerベース)、一般化を許す条件は[値制限（Value Restriction）— 安全のための制限](type-inference.md#c3-値制限value-restriction-安全のための制限)で確認してください。

`where`は、関数の型パラメータに必要なtraitの要求を付ける句です。

次の`read_score`は、`Score<T>`を証明できる型だけを受け取り、その実装の`score`を呼びます。`int`用と`bool`用の実装を使う`main`は42を返します。

```reml
trait Score<T> {
  fn score(value: T) -> int
}

impl Score<int> for int {
  fn score(value: int) -> int = value
}

impl Score<bool> for bool {
  fn score(value: bool) -> int = if value then 2 else 0
}

fn read_score<T>(value: T) -> int where T: Score = Score.score(value)

fn main() -> int = read_score(40) + read_score(true)
```

[where_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/where_values.reml)は本文と同一で、構文・型検査と補助MIR実行で結果42を確認しました。



組み込み制約 `T: Immutable` は、型検査器が値の表現を調べて判定します。関数の要求やトレイト実装の前提条件に使えます。パッケージ成果物では組み込みの識別子を持つ前提条件として保存し、利用側が型引数を具体化して判定します。この制約は実行時の辞書を持ちません。ソースとパッケージ成果物では、`Immutable` 自体の宣言・実装を拒否します。 [不変性と凍結の契約](../../libraries/std/collections/reference.md#20-slot-と-buffer-の試験提供)

組み込み制約 `K: CollectionKey` は、集合要素や連想配列のキーとして、型全体に安定した値比較が定義されていることを保証します。利用者は `where K: CollectionKey` で要求を伝えられます。関数や実装の前提条件はパッケージにも保存し、利用側で証明します。利用者による制約の宣言・実装は拒否し、実行時の辞書は生成しません。 [受理するキー型と比較](../../libraries/std/collections/reference.md#6-順序保証)

組み込み制約 `T: CValue` は、C ポインタの先に置いて直接読み書きできる値を表します。数値、`bool`、C 互換構造体、C ポインタとその `Option` が満たします。型引数を持つ要求とパッケージでの扱いは `CollectionKey` と同じで、宣言・実装は `type.c_value.sealed` で拒否します。 [C ポインタの先の値](../boundaries/native-interop.md#c-ポインタの先の値cvalue)

組み込み制約 `T: AtomicValue` と `T: AtomicInteger` は、C ポインタの先と `Atomic<T>` でアトミックに扱える値を表します。`AtomicValue` は整数、`bool`、C ポインタ、`FnPtr`、ポインタの `Option` が満たし、`AtomicInteger` は整数だけが満たします。`AtomicInteger` を満たす型は `AtomicValue` を、`AtomicValue` を満たす型は `CValue` を満たします。パッケージでの扱いは `CValue` と同じで、宣言・実装は `type.atomic_value.sealed` と `type.atomic_integer.sealed` で拒否します。 [C の領域のアトミック操作](../boundaries/native-interop.md#c-の領域のアトミック操作)

組み込み制約 `T: HeldValue` は、C に預けたまま何度も読み出せる値を表します。`Shareable` を満たす型、関数、C ポインタ、`FnPtr` が満たします。`T: Shareable` か `T: CValue` を付けた型引数も満たします。パッケージでの扱いは `CValue` と同じで、宣言・実装は `type.held_value.sealed` で拒否します。 [値を C に預ける操作](../boundaries/native-interop.md#値を-c-に預ける操作)

**要求を受け渡す手順。** 関数のSchemeは、型と構造化したobligationを同時に一般化します。

利用時には、同じ量化変数の代入を両方へ適用します。

本体でtrait methodを呼ばない場合も、宣言した要求は呼出し側へ残ります。

呼出し側の型が具体化された後、必要なimplを厳密に一件へ解決します。

そのimpl自身にも`where`があれば、impl headの型変数scopeと単一化から得た代入を使い、要件を再帰的に証明します。

未証明の自由型変数を残した要求、missing、ambiguous、同じgoalのcycle、型構造が成長し続ける要求、資源上限超過を成功へ昇格させてはなりません。安定した診断を出し、実行artifactを公開しません。

`impl<T> Named for Pair<T> where T: Named` のような条件付きの実装も、具体的な型の値なら `where T: Named` の関数へ渡せます。汎用関数の中では、型が決まらないままの `Pair<T>` も別の制約付きの関数へ渡せます。受け取った `T` の実装から `Pair<T>` の実装を組み立てます。 [適合例](cases/core/runtime/conditional-impl-ok.reml) · [汎用関数の中で渡す例](cases/core/runtime/conditional-impl-forward-ok.reml)

自分を呼ぶたびに `T` を `Pair<T>` に変える関数のように、必要な実装が限りなく増えるプログラムは、実行コードを作るときに `language.trait.dictionary_recursion` で拒否します。

`where` に書いたトレイトは、宣言した時点で名前を解決します。関数を呼び出していなくても、存在しないトレイトは `typeclass.trait.unknown` で拒否します。関数、トレイトのメソッド、`impl` のどの `where` でも同じです。 [適合例](cases/core/runtime/where-unknown-trait-error.reml)

トレイトのメソッドには、メソッド自身の型パラメータや `Self` への制約を `where` で付けられます。実装は同じ制約を書き、本体でその操作を使えます。呼び出しごとに制約を証明し、満たさなければ `typeclass.obligation.missing` で拒否します。制約に書いた名前はトレイトを宣言したモジュールで解決するので、呼び出す側と実装する側は、同じトレイトを別の名前で取り込めます。 [適合例](cases/core/runtime/method-bound-ok.reml) · [満たさない場合](cases/core/runtime/method-bound-error.reml)

**辞書と関数値。** 選んだ操作を渡す辞書は、Typed/MIRの関数parameterと呼出しargumentへ対応します。

canonical proofとobligation slotの対応を保持します。可視implが一件だけでも、generic関数をそのimplへ固定してhidden dictionary ABIを取り除いてはなりません。

制約付き関数を値、alias、高階parameter、戻り値、closure captureとして渡すときは、source上の引数数を保つeta expansionが辞書を捕捉します。再帰・相互呼出しではcallerの辞書を転送します。

今回の比較では、関数alias経由の利用でも結果は42でした。実装がない要求は、本体でその操作を使わなくても`typeclass.obligation.missing`で拒否されました。

高階・再帰・packageの全経路を今回実行したとはしません。

旧`sum<T>`の例はAdd/Zeroと本体を省略した説明断片でした。今回の完全例とは分け、既存の`sec_b_3.reml`を履歴資産として保持します。

演算子traitのidentityと適用範囲はF74、impl側の注釈推論はF75で照合を継続します。明示型パラメータの全称性は[型変数とスコープ（ジェネリクス）](type-inference.md#a3-型変数とスコープジェネリクス)を参照してください。

<a name="b2-実装の競合を防ぐルールコヒーレンス"></a>
<a name="実装の競合を防ぐルールコヒーレンス"></a>

## 実装の一意性と所有パッケージ

要求の同一性、重複、所有、解決結果、package artifactの順に読みます。trait宣言と呼出しは[トレイト宣言の基本](#b1-トレイト宣言の基本)、要求の受渡しは[トレイトを用いた型の制約（`where` 句）](#b3-トレイトを用いた型の制約where-句)、関連itemは[関連itemとsupertrait](#b21-関連itemとsupertrait)で確認してください。固有implの所有条件は[Static Traits D002](decisions/trait-implementation.md#d002-inherent-impl-ownership)にも定められています。

コヒーレンスは、必要なtrait実装を一意に選べるようにする規則です。

「どのpackageがimplを追加できるか」と「複数のimplが同じ要求を満たさないか」を分けて検査します。

**型と要求の同一性。** 解決する要求（obligation）は、少なくとも「traitのidentity、正規化した対象型、明示trait型引数」の組で区別します。

schema version、定義package/module、宣言identityを保持し、表示用のimpl名や旧ABI aliasを解決keyへ逆利用しません。

- 型aliasは展開して比較します。別名だけで同じ型への重複implを作ることはできません。レコード型に付けた別名は例外で、同じ形でもそれぞれに実装を付けられます。注釈のないレコードは、同じ形の別名が1つなら、その実装を使います。複数あるときは、注釈で選びます。
- newtypeは、宣言元を含む別の型identityを持つため、基底型とは別のimplを持てます。
- 同じtrait名と`Self`でも、明示trait型引数が異なれば別の要求です。単に「一つの型に同名traitは一つ」としては判定しません。

`via(Trait<Args> for Self)::method` では、`Self` と明示したトレイト型引数で候補を絞り、選んだ実装のシグネチャで実引数を検査します。 公開3経路での検証

**実装の重複とoverlap。** 同じ要求に一致する実装を重複して定義してはなりません。

generic implも、型変数を具体化した結果が他のimplと同じ要求を満たす場合はoverlapになります。

specialization、優先度、source順による決着は採用しません。

二つの`where`条件を同時には満たせないと証明できない場合に、「おそらく別の型で使う」として受理することもしません。

[Static TraitsのD003](decisions/trait-implementation.md#d003-generic-overlap-and-specialization)を参照してください。

**孤児規則とpackageの所有。** 所有packageはresolved name/version/source/checksumと宣言identity・constructorの来歴から判定します。import aliasやmodule名だけでlocalとはみなしません。

D004は、traitが現在のpackageで定義される場合と、foreign traitにlocalな型を適用する場合を分けます。

同じpackage内では、トレイトの宣言とその実装を別のソースモジュールに置けます。トレイト名の可視性には通常の `use` と公開規則を適用し、別名で導入しても同じ宣言として扱います。同じ宣言に対する実装の競合はソースモジュールをまたいで検査します。

別packageのトレイトを実装するときは`[Self, 明示trait型引数...]`の順に型を見て、alias展開後にlocal nominal/newtypeを最外constructorとして持つ最初の入力と、それ以前の未被覆型変数を検査します。

foreign constructorの内側にlocal型が入っているだけでは、その入力をlocalとはみなしません。v1にfundamental typeの例外はありません。

`Foreign` と `ForeignBox` が外部定義で `Local` が自パッケージの型なら、`impl Foreign<Local> for ForeignBox<Local>` を許可します。最初のローカルな入力は明示型引数の `Local` で、先行入力 `ForeignBox<Local>` に実装の型変数がないためです。`impl<T> Foreign<Local> for ForeignBox<T>` は、先行入力に未被覆の `T` があるため拒否します。ソースの型検査と配布成果物の検証は同じ入力順と所有条件を使います。 [D004の判定手順](decisions/trait-implementation.md#d004-package-orphan-and-covered-parameters)

**固有implの所有。** traitに対するimplと、`impl Type`で操作を追加する固有implは区別します。

D002の所有条件は、対象が現在のpackageで定義したnominal型/newtypeであることです。

aliasをtargetに書く形、primitive、structural型、foreign targetは`typeclass.inherent.owner_not_local`で拒否し、実行artifactを公開しません。

現行の実行保証は、型を宣言したモジュール内で定義した固有 `impl` です。対象は具体型と、`impl<T> Tray<T>` のような汎用型です。汎用型の関数は、`Tray.wrap(3)` のように型引数を書かずに呼べます。型引数は、引数と、結果の使われ方から決まります。`type(Tray<int>).get(tray)` のように書いて選ぶこともできます。`impl Tray<int>` と `impl Tray<string>` のように、同じ名前の関数を持つ実装が複数あるときは、書かなければ `typeclass.inherent.method_ambiguous` になります。 [適合例](cases/core/runtime/generic-static-call-ok.reml)

同じパッケージ内の別モジュールからは、公開した固有メソッドと `prop` を `value.item`、レシーバーを取らない関数を `Type.item(...)` または `Alias.Type.item(...)` で参照できます。既定値も省略でき、既定式は定義したモジュールで評価するので、非公開の関数や定数を使っていてもかまいません。効果は定義したモジュールで求めたものを使います。[`std.math.linear`](../../libraries/std/math/reference.md#44-ベクトル行列四元数) の型も同じ規則に従い、依存パッケージの公開面を通して受け取った値にも使えます。

<a id="inherent-members-across-packages"></a>

依存パッケージで定義した公開型の、公開した固有メソッド、`prop`、レシーバーを取らない関数も、同じ書き方で使えます。

- 受け取った値の `value.item` は、型の名前を `use` しなくても解決します。`Type.item(...)` と書くには、型の名前が見えている必要があります。
- 引数名の指定と既定値の省略もできます。既定式は定義したパッケージで評価するので、非公開の関数や定数を使っていてもかまいません。
- 所有権、効果、`where` の制約は、定義したパッケージで求めたものを利用側で検査します。
- 非公開の項目は利用側から使えません。非公開型の項目は公開面に含めません。
- トレイトの `impl` が書かずに受け継いだ既定メソッドも、その実装を持つ依存パッケージの型から呼べます。

**依存パッケージのトレイトの実装。** 依存パッケージの公開トレイトを自分の型に実装し、その値を依存パッケージの制約付きの関数へ渡せます。

- 依存パッケージの関数がさらに別の制約付きの関数を呼ぶ場合や、複数のパッケージが同じトレイトを使う場合も、同じ実装が選ばれます。演算子のトレイトの実装も渡せます。
- 既定の本体を持つメソッドは、実装に書かなければ宣言したパッケージの本体を使います。本体が非公開の関数を使っていてもかまいません。
- 条件付きの実装でも、既定の本体を持つメソッドを省略できます。
- 既定の本体が使う関連定数は、宣言したパッケージの値ではなく、それぞれの実装の値です。

実装の所有検査の対応は F76 で照合します。依存パッケージで定義された型は、上記の所有条件を満たしません。 実行台帳のF76

**解決の結果と辞書。** 型変数が残る`where`要求は、定義側で無理に確定せず呼出し側へ持ち上げます。

対象型が異なる要求は、同じtrait名でも別の辞書parameterを持ちます。

| 解決結果 | 診断・処理 |
| :--- | :--- |
| 候補が0件 | `typeclass.impl.missing`を報告する |
| 候補が2件以上 | `typeclass.impl.ambiguous`を報告する |
| 一意な候補があり、必要な要求も証明できる | そのimpl identityとwitnessを使う |
| missing / ambiguousなどの失敗後 | 先頭候補・tag 0・最後のimplへ回復して実行可能MIRを発行してはならない |

宣言レコードと構造レコードの完全なsource identity規則は別ADRの承認待ちです。

レコード境界では型注釈を明示し、注釈だけで未承認のidentity規則が確定したとはみなしません。

**package artifactの検査と実行。** dependencyをglobal environmentへ統合するときも、packageをまたぐ重複・generic overlap・曖昧性を公開前に拒否します。

| artifactまたは境界 | 保持・検査する情報 |
| :--- | :--- |
| `reml.trait-environment/4` | 実装ヘッドと条件の構造、固定長配列の確定済みの長さ、関連型と関連値、公開名・再公開、`comptime let` の確定値と既定値 |
| environment reader | 解決済みのパッケージと実装の集合、環境ハッシュ、成果物本体を照合する。旧版、未知フィールド、ハッシュ不一致、出所を特定できない型構築子、資源上限超過を拒否する |
| `reml.trait-code/2` | 依存impl、通常関数、モジュール束縛と初期化のMIR、package、`trait_environment_sha256`、MIR schema、code hash。実行コードが参照する依存先の関数や値の名前を、MIRとともにハッシュで保護する |
| 発行とcache | 両artifactをserialize・validate・stageしてから、既存出力を上書きしないrenameで発行する。AOT cache keyにlock/environment/codeを含め、これらが変われば結果値が同じでもmissする |

traitのimpl headと関連項目の意味判定は、構造化された情報に従います。同じenvironmentに含まれる通常の公開関数のインターフェースは、定義モジュール、名前、Remlの宣言形式のシグネチャ、型検査で求めた効果と、その効果を確定できたかどうかを保持します。公開の `const` と単一名を束縛する公開の `let` については、型検査で確定した型と量化された型引数、定義モジュール、名前を保持します。関数値を公開する場合は、呼び出すときの効果も同様に記録します。

トレイトの関連型やimpl headに書いた `fn<T>(T) -> T` の型引数は、束縛した関数型の位置と宣言順で記録します。型引数の名前を変更しても同じ型として照合し、内側で同じ名前を宣言した場合は内側の束縛を使います。関連型の既定値を使う実装は、その実装で決まった型引数を適用した関連型を発行します。利用側では、復元した関数型を呼び出すたびに型引数を具体化します。

定義元の名前を使う既定式は、実行コードとして配布します。公開情報には仮引数の位置、既定式が参照する仮引数、その式の効果と確定状況を記録します。トレイトの既定式は、環境成果物中の宣言メソッドに記録します。利用側がその引数を省略した場合は、宣言パッケージの環境に対応する実行コードから既定式を呼び出し、その効果を上限検査に含めます。

版4の成果物で効果の確定状況が省略されている項目は、効果が未確定であるものとして扱います。明示した効果注釈の上限内に収まると確認できない呼び出しには `effects.contract.unproven` を報告します。 [効果注釈の上限](../control/effects.md#c6-副作用effectシステムへの接続)

依存コードをリンクする際は、外側の `mir_schema_version` と内包 MIR の `schema_version` に `frontend-mir/0.8` を要求し、内包するターゲット契約も照合します。旧版や新旧の版を含む依存コードは `typeclass.artifact.schema_mismatch` で拒否します。依存元を現行版で再発行した後は、その環境成果物のハッシュを依存ロックに記録します。

型制約を持つ公開関数とその既定式については、実行コードが受け取るトレイト辞書の順序と、定義元が収録した実装に対応する判別値も記録します。呼出し側は型検査で選んだ実装に対応する値を渡します。実行コードへ渡せる辞書がない場合は `typeclass.dictionary.unavailable` を報告します。

複数ファイルのパッケージでは、各トレイトの宣言元と各実装の定義モジュールを記録します。関数・値・型・公開トレイトを `pub use` で再公開した場合は、再公開名を元の定義パッケージとモジュールに結び付けます。公開関数の署名にあるトレイト名は、その関数の定義元で解決した宣言を指します。依存先にある同名のトレイトやニュータイプ、ADTは、定義が異なれば別のものとして扱います。型別名は定義元の文脈で解決します。

`std.math.linear` の型は標準の型です。公開関数や公開型に使っても、配布する型宣言と実装には含めず、標準の定義への参照として記録します。利用側は同じ標準の型へ解決するため、異なるパッケージの間でも型は一致します。

標準APIを再公開した場合は、単一・複数ファイルのいずれでも、公開名に対応する `definition_package_id` に予約済みの起点 `builtin` を記録します。成果物の検証では `std` の起点を確認し、公開カタログにある項目は種類も照合します。利用側は依存ロックで再公開元のパッケージを解決し、参照先と種類をコンパイラの公開登録表で確認します。標準APIのAPI ID、型、効果は元の定義から引き継ぎます。

値は定義元の束縛として初期化されます。リンク時はロックから到達できる実行コードと必要な定義を照合し、依存先の初期化を先に行います。ADTの実行時の配置は、定義元のパッケージ・モジュール・型に対応付けます。

公開CLIの `--trait-lock` に対応する `--trait-artifact` と `--trait-code-artifact` は、複数指定できます。依存があるパッケージを発行する際は、`--emit-trait-artifact` と `--package-identity` に加え、`--trait-lock` と対応する依存環境を指定します。発行するパッケージIDはロックのルートと一致させます。発行されるenvironmentは、型検査に使った依存環境のハッシュを記録します。

二ファイルを一つのsyscallでrenameする保証はないため、readerは相互hashを検証し、不完全なpairを成功artifactとして扱ってはなりません。

LSP clientは`initializationOptions.reml.traitArtifacts`へ`alias`とenvironment artifactの`path`を渡せます。

たとえば `use package(Dep).api.{Show as Display}` から `Display.show(value)` を参照する場合、implementation要求は `Dep` の `api.Show` を調べます。モジュール別名を使う場合も、導入先と項目パスを照合します。依存トレイトの定義元を開けない場合は、`typeclass.lsp.source_unavailable` とpackage・trait・implの識別子を含む構造化エラーを返します。

> **今回の比較範囲（2026-10-30）。** aliasを介した重複、generic overlap、primitive/aliasへの固有implは拒否されました。
>
> 基底型とnewtypeの別impl、同じSelfでtrait引数を変えた別impl、同一moduleのnominal固有implは静的検査を通り、補助 MIR 実行で `main` が42を返しました。
>
> これらをpackage graph、artifact発行/cache、LSPの今回の実行証拠とはしていません。

<a name="b21-関連itemとsupertrait"></a>
<a name="関連itemとsupertrait"></a>

## 関連項目と上位トレイト

静的なtraitの関連関数・関連定数・supertraitと、型引数を持たない関連型（非GAT）は現行機能です。関連型の宣言形は `type Item [: TraitRef ...] [= Type];` であり、角括弧は省略できる部分を表します。

implでは `type Item = Type;` と定義します。既定型はimplに明示定義がない場合だけ使います。

関連型を取り出すprojectionの正準表記は `via(TraitRef for Type)::Item` です。旧 `<Type as TraitRef>::Item` からの移行では、[RCLP-D013](../decisions/language-profile.md#rclp-d013-root--static-selection--runtime-member--witness)に従って、解決済みの型・trait・項目のidentityを照合します。

boundとsupertraitの成立は、impl公開前と利用時に正準の制約solverで証明します。次のいずれかに該当する場合は致命的な診断とし、MIRを公開しません。

- 必要な項目の欠落、余分・重複した項目、signatureまたは型の不一致。
- projection先の欠落、候補の曖昧さ、循環。
- 未知のsupertrait、supertraitの循環、要求するsupertraitを満たさない実装。

関連型の候補選択・失敗条件、supertraitの要求、完全例の順に読みます。実装の同一性と競合は[実装の競合を防ぐルール（コヒーレンス）](#b2-実装の競合を防ぐルールコヒーレンス)、要求の受渡しは[トレイトを用いた型の制約（`where` 句）](#b3-トレイトを用いた型の制約where-句)で確認してください。

関連型は、選択したimplが型を与えるitemです。

`via(TraitRef for Type)::Item`のprojectionを正規化するときは、alias展開後のtrait identity・Self・明示trait引数・item名で候補を構造照合します。

候補が厳密に一つの場合だけ、generic implの型変数に対する代入を関連型valueへ適用します。型変数名を文字列化して比較する処理ではありません。

ジェネリック関数の型注釈では、`where` 句の trait identity・Self・明示 trait 引数が一致する関連型を参照できます。関数本体では関連型を抽象型として扱い、具体的な呼び出し時に選ばれた impl の値を引数型と戻り値型へ反映します。関数本体が特定の関連型を仮定できるのは、その型が制約から確定する場合です。

入れ子のprojectionは内側まで再帰的に正規化します。

同じprojectionの再訪は`typeclass.associated_type.cycle`、0候補は`projection_missing`、複数候補は`ambiguous`として区別します。

1 stepのfuel costは8で、canonical solverのroot/moduleの上限を共有します。

supertraitは、子traitを実装するために必要な親traitです。

colon構文とtrait-level `where`は、implの要求へlowerします。宣言graphの未知の親とcycleを先に拒否します。

具体implでは利用箇所がなくても、親witnessと関連型boundを公開前に証明します。

generic implは条件付きの契約を保持し、具体化して適用するときに同じnested goal solverで証明します。

次の `Child` は `Parent` を要求し、関連型 `Item` と、既定値を指定したコンパイル時関連値 `OFFSET` を持ちます。`main` は選択した実装の型・関数・関連値を使い、42を返します。

```reml
trait Parent<T> {
  fn base(value: T) -> int
}

trait Child<T>: Parent<T> {
  type Item
  comptime let OFFSET: int = 2
  fn get(value: T) -> Item
}

impl Parent<int> for int {
  fn base(value: int) -> int = value
}

impl Child<int> for int {
  type Item = int
  fn get(value: int) -> int = value
}

fn main() -> int {
  let value: via(Child<int> for int)::Item = via(Child<int> for int)::get(40)
  value + via(Child<int> for int)::OFFSET
}
```

[associated_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/associated_values.reml)は本文と同一で、構文・型検査と補助MIR42を確認しました。

親implを除いた入力、必須関連型を欠く入力、supertrait cycleの入力は静的に拒否されました。

nested projectionやfuel上限、package境界をすべて今回再検証した例ではありません。

<a name="b11-組み込み演算子トレイトmvp対応"></a>
<a name="組み込み演算子トレイトmvp対応"></a>

## 組込み演算子への接続

表で演算子・trait・methodの対応を読み、数値演算の型制約は[数値演算とキャスト（型変換）の挙動](values-and-types.md#a6-数値演算とキャスト型変換の挙動)、評価順と短絡は[評価の順序と短絡規則](expressions.md#c9-評価の順序と短絡規則)で確認してください。演算子の対応表と実装注記は分けて読んでください。

演算子は、次の対応トレイトとメソッドに結び付けて扱います。たとえば`+`は`Add`の`add`に対応します。

型に合う実装を選ぶ規則と、利用者が`Trait::method(...)`を明示して呼ぶ構文は分けて確認します。

| 演算子 | 対応トレイト | 呼び出されるメソッド |
| :---: | :--- | :--- |
| `+` | `Add<Rhs>` | `add(self, other: Rhs) -> Output` |
| `-` | `Sub<Rhs>` | `sub(self, other: Rhs) -> Output` |
| `*` | `Mul<Rhs>` | `mul(self, other: Rhs) -> Output` |
| `/` | `Div<Rhs>` | `div(self, other: Rhs) -> Output` |
| `%` | `Rem<Rhs>` | `rem(self, other: Rhs) -> Output` |
| `**` | `Pow<A, B, R>` | 現行の処理系は組み込みのべき乗として型を検査する。対応型は [数値演算とキャスト（型変換）の挙動](values-and-types.md#a6-数値演算とキャスト型変換の挙動) に従う |
| `&`、`\|`、`^`、`~` | 組み込み | 固定幅整数のビット AND・OR・XOR・反転 |
| `<<`、`>>` | 組み込み | 左シフト・右シフト |
| `-` (単項) | `Neg` | `neg(self) -> Output` (正負反転) |
| `!` | `Not<A, R>` | `not(a) -> R` (`bool` の論理否定) |
| `==` | `Eq<A, B>` | `eq(a, b) -> bool` (`!=` はこの結果の否定) |
| `<` | `Lt<A, B>` | `lt(a, b) -> bool` |
| `<=` | `Le<A, B>` | `le(a, b) -> bool` |
| `>` | `Gt<A, B>` | `gt(a, b) -> bool` |
| `>=` | `Ge<A, B>` | `ge(a, b) -> bool` |

算術のトレイトでは、実装する型が左辺、`Rhs` が右辺、関連型 `Output` が結果の型です。ほかの行の `A` / `B` / `R` は、順に被演算子と結果の型を表します。比較の結果は `bool` です。

<a name="user_operators"></a>

### 利用者の型の算術演算子

`+`、`-`、`*`、`/`、`%` と単項の `-` は、利用者の型にも使えます。対応するトレイトを実装してください。

```reml
struct Vec2 { x: float, y: float }

impl Add<Vec2> for Vec2 {
  type Output = Vec2
  fn add(self, other: Vec2) -> Vec2 = Vec2 { x: self.x + other.x, y: self.y + other.y }
}

impl Mul<float> for Vec2 {
  type Output = Vec2
  fn mul(self, other: float) -> Vec2 = Vec2 { x: self.x * other, y: self.y * other }
}

impl Mul<Vec2> for float {
  type Output = Vec2
  fn mul(self, other: Vec2) -> Vec2 = other * self
}

fn main() -> int {
  var at = Vec2 { x: 1.0, y: 2.0 }
  at += 0.5 * Vec2 { x: 4.0, y: 6.0 }
  println("{at.x} {at.y}")
  0
}
```

- 標準のトレイトの宣言は `trait Add<Rhs> { type Output; fn add(self, other: Rhs) -> Output }` です。`Neg` は `trait Neg { type Output; fn neg(self) -> Output }` です。`use` は要りません。
- 実装は両辺の型の組で選びます。左辺が同じ型でも、右辺の型が違えば別の実装を書けます。`a * b` の実装から `b * a` は作りません。
- 両辺を記述順に一度ずつ評価してから、選んだメソッドを呼び出します。複合代入 `a += b` は `a = a + b` と同じ実装を使います。
- 数値リテラルは、実装が受け取る数値型に合わせます。書いたままの型に合う実装があれば、それを優先します。なければ、`v * 2` の `2` のような整数リテラルを `float` として渡せます。
- `Immutable` と `Shareable` を満たす値を借用した被演算子は、参照先の値として渡します。
- ラムダの引数などで片方の型が決まっていない場合、合う実装が一つならそれを使います。複数なら `typeclass.impl.ambiguous` になるので、`fn(引数: 型) = 式` の形で引数の型を書いてください。両方の型が決まっていない場合は、関数の本体を調べ終えた時点の型で実装を選びます。
- 合う実装がなければ `type.mismatch` になります。診断には、使える組み合わせと、書くべき `impl` の見出しを示します。
- 組み込みの型どうしの演算は変わりません。実装を書ける範囲は[所有の規則](decisions/trait-implementation.md)に従うため、`impl Add<int> for int` は `typeclass.impl.orphan` になります。
- 自分で `Add` という名前のトレイトを宣言したモジュールでは、標準のトレイトを `std.prelude.Add` と書きます。

[適合例](cases/core/runtime/operator-impl-ok.reml)

標準の `std.math.complex.Complex` どうしの `+`、`-`、`*` は、それぞれ `std.math.complex.add`、`sub`、`mul` を呼び出します。両辺を記述順に一度ずつ評価します。除算の失敗は `std.math.complex.checked_div` の `Result` で扱います。 [複素数の契約](../../libraries/std/math/reference.md#43-複素数)

同じ型の値を比較する `std.testing.assert_equal` は、`==` に選ばれる `Eq.eq` を使います。比較の回数、型制約、不一致時の表示は[標準アサーションの仕様](../../libraries/std/testing/reference.md#3-assertion-api)を参照してください。

組み込みの対応も実装もない型に `+`、`-`、`*`、`/`、`%` を使うと `type.mismatch` になります。`<`、`<=`、`>`、`>=` を、組み込みの対応がない型に使った場合も同じです。たとえば `bool` どうしの `<` が該当します。順序の演算子は、利用者が実装したトレイトを呼び出しません。 [適合例](cases/core/runtime/operator-operand-error.reml)

<a name="generic_operators"></a>

### 型パラメータの演算

型パラメータの値に算術演算子を使うには、`where` に演算子のトレイトを書きます。

```reml
fn sum<T>(a: T, b: T) -> T where T: Add = a + b

fn lerp<T>(from: T, to: T, at: float) -> T where T: Add, T: Mul<float> =
  from * (1.0 - at) + to * at

fn main() -> int {
  println("{sum(1, 2)} {lerp(1.0, 3.0, 0.25)}")
  0
}
```

- `T: Add` は `T + T` を、`T: Mul<float>` は `T * float` を使えることを表します。`T: Neg` は単項の `-` です。型引数を省いたときの右辺は `T` です。
- 演算子の制約は、対象が型パラメータなら、結果が左辺と同じ型になることも求めます。`T: Add` があれば、`a + b` の型は `T` です。結果が別の型になる実装は制約を満たしません。たとえば、内積として `float` を返す `impl Mul<Vec2> for Vec2` は、`Vec2: Mul` の制約を満たさず、`type.mismatch` になります。 [適合例](cases/core/runtime/operator-bound-output-error.reml)
- 組み込みの整数型、`float`、`f32` は、`Add`、`Sub`、`Mul`、`Div`、`Rem` の制約を満たします。`Neg` は、符号付きの整数型と小数型が満たします。`string` は `Add` だけを満たします。計算の結果は、その型の値に演算子を直接使った場合と同じです。
- 標準の `Complex` は、`Add`、`Sub`、`Mul` の制約を満たします。割り算と剰余の演算子はなく、`Complex: Mul<float>` のような `float` との演算の制約も満たしません。
- 制約のない型パラメータの演算は `type.mismatch` です。診断に、書くべき制約を示します。 [適合例](cases/core/runtime/operator-bound-missing-error.reml)
- 左辺の型が決まっていて、型パラメータが右辺だけに現れる演算には、`where float: Mul<T>` と書きます。`2.0 * value` の型は `T` です。このように対象が具体的な型で、引数が型パラメータの制約では、結果が引数と同じ型になることを求めます。 [適合例](cases/core/runtime/operator-bound-right-ok.reml) · [実装がない場合](cases/core/runtime/operator-bound-right-error.reml)
- トレイトの実装のメソッドの中では、実装の `where` に書いた演算子の制約も使えます。 [適合例](cases/core/runtime/conditional-impl-ok.reml)

[適合例](cases/core/runtime/operator-bound-ok.reml)

通常の整数演算の型制約・overflow・castは[数値型identityとlayout型](values-and-types.md#a11-数値型identityとlayout型)/[数値演算とキャスト（型変換）の挙動](values-and-types.md#a6-数値演算とキャスト型変換の挙動)、評価順と短絡は[演算子と優先順位](expressions.md#d-演算子と優先順位)を参照してください。

`&&` と `||` の短絡評価、`|>` と `<|` による呼び出しは、コンパイラが特別に処理する構文です。それぞれの評価順と評価回数は構文の規則に従います。

演算子は表にある正準のトレイト項目に対応します。たとえば `+` が使う項目は、利用者のスコープに同じ名前の `Add` を定義しても変わりません。

<a name="b12-mvpでトレイトが提供される主な型"></a>

### MVPでトレイトが提供される主な型

この表は主な型の対応を調べる入口です。正準の数値型identityは[数値型identityとlayout型](values-and-types.md#a11-数値型identityとlayout型)、個々の演算子との対応は[組み込み演算子トレイト（MVP対応）](#b11-組み込み演算子トレイトmvp対応)を参照し、表の網羅性と検証範囲は後続の説明・注記で確認してください。

MVPで列挙する主な型と対応は次のとおりです。これは全型・全instanceの網羅表ではありません。

`int` と `float` は、それぞれ `i64` と `f64` の別名です。MIR における型の表記は [数値型identityとlayout型](values-and-types.md#a11-数値型identityとlayout型) を参照してください。

| 対象の型 | 利用可能な主なトレイト |
| :--- | :--- |
| `int`、`float` | `Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`、比較系（`Eq`, `Lt`など） |
| `bool` | `Eq` |
| `string` | `Add` (文字列の連結), `Eq` |

> **型検査と実行の範囲。** 選定した整数/Floatの四則、Boolの比較/論理否定、Strの連結/等価比較、UIntの加算は静的0・補助MIR42でした。
>
> ただし、これは表の全トレイトの辞書dispatchを検証した結果ではありません。`!1`は型不一致でした。
>
> 浮動小数点の剰余は[数値演算とキャスト（型変換）の挙動](values-and-types.md#a6-数値演算とキャスト型変換の挙動)、単項負号は F73 を参照してください。
>
> MVPの表、正準型identity、現行の実行保証を同じ意味で使いません。

---

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。

<a name="computed_property"></a>

## 算出プロパティ

`prop` は、値から計算して得る読み取り専用の項目です。本体は `&self` を受け取り、`self` でフィールドやほかの項目を読みます。

```reml
struct Rect { width: int, height: int }

trait HasArea {
  prop area: int
  prop double: int = self.area * 2
}

impl HasArea for Rect {
  prop area: int = self.width * self.height
}

impl Rect {
  prop half: int { self.width / 2 }
}

fn main() -> int {
  let rect = Rect { width: 4, height: 3 }
  rect.area + rect.double + rect.half
}
```

- `rect.area` のように `()` を付けずに参照します。`rect.area()` は `language.prop.called` です。
- 本体の効果の上限は `!{}` です。入出力、`unsafe`、外への書き込み、効果が分からない呼び出しは拒否します。`panic` しないことや、計算が軽いことは保証しません。
- 固有の `impl` は、そのモジュールで定義した名前付きの型に書きます。`type alias` のレコードには定義できません。
- 同じ型で、フィールドやメソッドと同じ名前は使えません（`language.prop.name_conflict`）。
- `trait` が `prop` で要求した項目は `prop` で、`fn` で要求した項目は `fn` で実装します（`language.prop.kind_mismatch`）。
- フィールドではないため、値の構築、パターンでの分解、`value.{ ... }` での更新には書けません。
- 所有権の規則は `fn name(&self) -> T` と同じです。

