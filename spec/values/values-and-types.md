# 値と型

[規則ごとの適合例](../../tests/conformance/matrix.md)の S1-2 は、型と推論の入力と期待値に対応します。

基本型と合成型、型の同一性、数値の演算と変換、値の構築とアクセスを定めます。推論は[型推論](type-inference.md)を参照してください。

<a name="a-データ型の基本型の表現"></a>
<a name="データ型の基本型の表現"></a>

## 型の分類

まず[プリミティブ（基本型）](#a1-プリミティブ基本型)と[合成型（データ構造の表現）](#a2-合成型データ構造の表現)を確認し、その後に型変数・別名・種・数値演算へ進みます。

<a name="a1-プリミティブ基本型"></a>

### プリミティブ（基本型）

数値の別名とlayout型の区別は[数値型identityとlayout型](#a11-数値型identityとlayout型)、文字と文字列が表す単位は[文字モデル](text-and-unicode.md)で確認できます。以下では、基本型の種類と、表現・名前・借用の補足を示します。

Reml の基本型と、その意味を示します。

* **整数型**: `i8`, `i16`, `i32`, `i64` / `u8`, `u16`, `u32`, `u64`
* **浮動小数点型**: `f32`, `f64`
* **真偽値**: `bool`
* **文字**: `char`（Unicode スカラ値）
* **文字列**: `string`（不変の UTF-8 文字列）
* **バイト列**: `bytes`（不変の所有バイト列）
* **単位型（ユニット）**: `()`（唯一の値が `()` である型。意味のあるデータを返さない場合に使います）

**重要な補足**:

* **数値の表現**: 整数型は **2の補数表現**を使用します。

  一般数値型には、ターゲットによって幅が変わる `isize` / `usize` を置きません。

  ポインタ幅に依存する量は `MemorySize`、`MemoryOffset`、`MemoryAddress` で表し、C ABI のサイズとポインタ差分は `std.interop.c.types` の `size_t`、`ptrdiff_t` で表します。

  これらは、それぞれ独立した型として区別される nominal type です。
* **文字の範囲**: `char` は **Unicode スカラ値のみ**を保持します。

  サロゲート範囲のコードポイントは `char` の値として無効です。
* **文字列の長さ**: `string` は不変な UTF-8 のバイト列として管理されます。

  長さ（`length`）は、文字数ではなく **バイト数**を表します。

**文字列型の名前と借用**:

ソースに書く文字列型名は `string` です。借用は `&string` で表します。

`&string` の値は、比較、文字列の連結、補間、`format` の引数、`string` 型の引数で `string` として読めます。返り値や型注釈の位置で `string` が必要な場合は `to_string()` を使います。

引数の型が `&string` のとき、`string` の値はそのまま渡せます。呼び出し側で借用を書く構文はありません。呼び出し後も元の値を使えます。文字列は不変なので、借りた参照を関数が返したり値に格納したりしても、内容は変わりません。この読み替えは引数の型が `&string` そのものの場合に適用し、`Option<&string>` などの内側の型と `&write string` には適用しません。[実行例](cases/calls/string-methods.reml)

`String` と `Text` は、利用者が同名の型を宣言した場合にその宣言へ解決します。小文字の基本型名と同名の型エイリアスを局所で宣言した場合は、型注釈とキャストの双方で局所の宣言を優先します。内部の型識別子と既存の ABI 表現への対応は [基本型名の採用記録](decisions/primitive-type-names.md) を参照してください。

次の例では、引数に基本型を指定しています。

関数本体は単位型の値 `()` を返します。

```reml
// プリミティブ型を使用した関数シグネチャの例
fn primitives_example(
  a: i32,
  b: u64,
  c: f64,
  d: bool,
  e: char,
  f: string,
  g: ()
) -> () {
  ()
}
```

<a name="a2-合成型データ構造の表現"></a>
<a name="合成型データ構造の表現"></a>

### 合成型の表記

型ごとの生成、アクセス、同一性は後続の各節で定めます。Preludeが提供する型は[Prelude core型の公開分類](#a21-prelude-core型の公開分類)、処理系の出力に現れる表記は[コンパイラ内部（Typed/MIR）での型文字列表記](../../compiler/execution/reference/language-implementation.md#a22-コンパイラ内部typedmirでの型文字列表記)で区別します。

合成型は、要素や引数、fieldの型を組み合わせて、値の構造を表します。型の書き方、値を作る構文、実行時の配置は別に確認します。

リテラルとアクセスは[データリテラルとアクセス](#e-データリテラルとアクセス)、内部表記は[コンパイラ内部（Typed/MIR）での型文字列表記](../../compiler/execution/reference/language-implementation.md#a22-コンパイラ内部typedmirでの型文字列表記)を参照してください。

| 種類 | 型の書き方 | 意味と境界 |
| --- | --- | --- |
| タプル | `(T1, T2, …, Tn)` | 位置ごとに要素型を持つ。`(T,)` は1要素のタプル型、`()` は単位型。`(T)` は `T` のグループ化 |
| 固定長配列 | `[T; N]`、`T[N]` | 型 `T` の要素が `N` 個並ぶ。要素型とコンパイル時に確定した長さで型が決まる |
| リスト | `List<T>` | 所有する列。長さは値ごとに決まり、要素順と各位置の値は固定される |
| 借用スライス | `&T[]` / `&write T[]`、`&[T]` / `&write [T]` | 要素型 `T` の連続区間への読み取り借用と読み書き借用 |
| 参照（借用） | `&T` / `&write T` | 所有権を移さず値へアクセスする。`&write T` は可変借用型 |
| レコード | `{ x: T1, y: T2, ... }` | field名と各field型で構造を定める。型の同一性はfieldの記述順に依存しない |
| C 互換構造体 | `struct S { field: T, ... }` | 宣言固有の型。対象の C ABI が物理配置を定める |
| C オブジェクトポインタ | `CPtr<T>`、`CMutPtr<T>` | C の `const T *`、`T *` に対応する非 null の非所有アドレス。null 許容の位置には `Option<CPtr<T>>` または `Option<CMutPtr<T>>` を使う |
| 関数 | `(A1, A2, …, An) -> R` | 引数型と戻り値型を表す。呼出しの評価順や効果とは分けて扱う |
| ジェネレータ | `Generator<T>` | `yield`によって型`T`の値を逐次送出する計算を表す。生成器の値を得ることと、再開して送出値を受け取ることは別 |
| ADT（代数的データ型） | `type Name = ...`の宣言で定義する | `\| VariantA \| VariantB`などの右辺でバリアントを列挙し、利用時は定義した型名を使う |

<a name="a21-prelude-core型の公開分類"></a>

### Prelude core型の公開分類

表は公開分類と契約を確認するためのものです。続く説明でNeverの分岐、Range/Orderingの利用、ADTのtagの規則を確認します。型名の表記は[プリミティブ（基本型）](#a1-プリミティブ基本型)を参照してください。

Preludeは、通常のimportを書かずに利用できる型を提供します。

Prelude の型を、基本型、構造型、言語コアの代数的データ型などに分類します。`string` と `bytes` は、直接型注釈に書ける基本型です。

| 型 | 分類 | 公開契約 |
| --- | --- | --- |
| `Never` | bottom型 | 値を持たず、constructorやruntime allocationも持たない。到達しない計算経路を型として表す |
| `Option<T>` | 言語coreの閉じたADT | `Some(T)`と`None`を持つ。言語core constructorを、stdlibの名称移行用constructor面へ重複計上しない |
| `Result<T, E>` | 言語coreの閉じたADT | `Ok(T)`と`Err(E)`を持つ。これらも言語core constructorとして扱う |
| `Range<T>` | 言語coreの値型 | `start .. end`は、両端が同じ型`T`の半開区間値を構築する。内部の2要素carrierは公開ABIではない |
| `RangeInclusive<T>` | 言語coreの値型 | `start ..= end` は、両端が同じ型 `T` の閉区間値を構築する。内部の配置は公開 ABI の契約外 |
| `Ordering` | Preludeの閉じたADT | `Less` / `Equal` / `Greater`を持つCopy値。constructor tagはこの順で`0` / `1` / `2`。Rustの`std::cmp::Ordering`の内部表現を公開ABIにしない |
| タプル | 構造型 | 要素数に応じた各要素型で構造を定める。`Tuple<A, B>`という固定2引数のnominal型として定義しない |
| レコード | 構造型 | field labelと各field型からなるrow shapeで同一性を決める。`Record<T>`という固定1引数のnominal型として定義しない |
| `string` | 組み込み値型 | 不変の UTF-8 文字列。所有値と借用の書き方は [プリミティブ（基本型）](#a1-プリミティブ基本型) に従う |
| `bytes` | 組み込み値型 | 不変の所有バイト列 |

## 数値型・演算・変換

<a name="a11-数値型identityとlayout型"></a>
<a name="数値型identityとlayout型"></a>

### 数値型の同一性とレイアウト

型の名前と同一性を先に確認し、リテラルの具体化、既に型を持つ値の変換、layoutの問い合わせの順に読みます。利用者定義の別名は[型エイリアス（別名）とニュータイプ](#a4-型エイリアス別名とニュータイプ)、演算と変換の詳しい規則は[数値演算とキャスト（型変換）の挙動](#a6-数値演算とキャスト型変換の挙動)を参照してください。

数値型は、名前、型の同一性（identity）、実行時の表現を分けて扱います。

`int`、`uint`、`float` は、それぞれ `i64`、`u64`、`f64` と同じ型を指す透明な別名です。ターゲットによって幅は変わりません。

固定幅型の同一性には、幅、符号、浮動小数点の形式が含まれます。たとえば `i32` と `i64` は異なる型です。

| 分類 | 型名 | 型の同一性と用途 |
| --- | --- | --- |
| 日常用の別名 | `int`、`uint`、`float` | 順に `i64`、`u64`、`f64` と同一。通常の計算、件数、添字に使う |
| 固定幅型 | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`、`f32`、`f64` | 幅、値域、ABIを明示する |
| layoutの意味を持つ型 | `MemorySize`、`MemoryOffset`、`MemoryAddress` | raw memoryの量・差分・addressを用途ごとのnominal typeとして区別する |
| C ABI型 | `size_t`、`ptrdiff_t`、`c_int`、`c_long`、`c_char` など | `std.interop.c.types` から導入する独立した型。一般整数や上のレイアウト型との変換は値域を検査する |

**リテラルと変換。** 期待型のない整数リテラルは `int`、小数リテラルは `float` に解決します。

期待型が固定幅型なら、その値が範囲内の場合だけ期待型へ具体化（specialize）し、範囲外はコンパイルエラーにします。

期待型か、演算の相手の型が `float` か `f32` なら、整数リテラルをその型の値として読みます。`let x: float = 1` や `2 * x` と書けます。変数や、整数リテラルだけの演算の型は変わりません。 [小数の位置に書く整数リテラル](type-inference.md#integer-literal-as-float)

既に型を持つ値には、幅や符号の有無が異なる型どうし、または整数と浮動小数点の間での暗黙promotionを行いません。

明示変換の`as`は、変換に失敗すると診断で停止する契約です。失敗を値として扱う場合は`TryFrom`の検査付き変換を使います。

丸め、範囲外、wrap / saturateとの違いは[数値演算とキャスト（型変換）の挙動](#a6-数値演算とキャスト型変換の挙動)と[RCLP-D007の決定](../decisions/language-profile.md#rclp-d007-numeric型名)を参照してください。

**ソースと MIR の表記。** ソースの正準型名は `i8`、`u32`、`f64` などです。`Int`、`Str`、`Bool`、`Int8`、`UInt32`、`Float64` などの旧名は組み込み型を指さず、利用者の宣言がなければ未解決の型名（`type.unresolved_ident`）です。`I8`、`U32`、`F64` などの大文字の短縮名は、宣言がある場合にその利用者定義へ解決します。MIR のトークンは成果物の形式が定めます。たとえば `i8` 型の MIR トークンは `i8` で、`string` の MIR トークンは `Str` です。 旧ソースの移行履歴 · ソースと MIR の以前の対照

**layoutの問い合わせ。** `MemoryLayout<T>`のコンパイル時の関連値は、式の位置で次のように取得します。サイズ・アラインメント・間隔の結果型は `MemorySize` です。C 構造体のフィールド位置は `MemoryOffset` です。

| 問い合わせる値 | 正準の式 |
| --- | --- |
| size | `type(MemoryLayout<T>).size` |
| alignment | `type(MemoryLayout<T>).alignment` |
| stride | `type(MemoryLayout<T>).stride` |
| offset_of | `type(MemoryLayout<S>).offset_of("field")`。C 構造体 `S` の宣言にあるフィールド名を文字列リテラルで指定する |

`T` には、総称関数の型引数も書けます。値は呼び出しごとに決まった型のもので、同じ型を直接書いた場合と一致します。型引数と同じ名前の宣言があっても、型引数を優先します。

タプルのように、対象のメモリ上の配置が決まっていない型は調べられません。型がコンパイル時に分かればコンパイルを拒否し、返されたクロージャのように呼び出すまで分からなければ、実行時に停止します。`offset_of` には型引数を指定できません。

```reml
fn size_of<T>(value: T) -> MemorySize = type(MemoryLayout<T>).size
```

フィールド位置は構造体の先頭からのバイト数です。存在しないフィールド名や、文字列リテラル以外の引数はコンパイル時に診断します。

式で `type(T)` に続けて型の項目を選ぶときは `.` を使います。旧 `type(T)::item` は構文エラーになり、区切りを `.` に置き換える修正候補を出します。

一般整数とlayout型の間にも暗黙変換はありません。

nativeのindexやABI表現（carrier）へ変換する境界では、値域を検査し、切捨てやwrapを行いません。carrierが同じでも型identityは一致しません。

対応する型は生のメモリや C ABI の境界で使い、通常の件数や添字には `int` を使います。

固定幅整数の静的検査とターゲット別の物理レイアウトは[実装資料](../../compiler/execution/reference/language-implementation.md#a12-検証用固定幅整数意味論)にあります。 型の所有者とレイアウト問い合わせの検証

<a name="a6-数値演算とキャスト型変換の挙動"></a>
<a name="数値演算とキャスト型変換の挙動"></a>

### 数値演算と変換 `as`

通常演算の失敗条件とcastを読み、必要に応じて結果の扱いを選ぶAPIへ進みます。数値型のidentityは[数値型identityとlayout型](#a11-数値型identityとlayout型)、検証用profileは[検証用固定幅整数意味論](../../compiler/execution/reference/language-implementation.md#a12-検証用固定幅整数意味論)で確認してください。

この項では、通常の演算、明示的なcast、失敗や範囲外の結果の扱いを指定するAPIを分けて説明します。

型のidentityとリテラルの期待型は[数値型identityとlayout型](#a11-数値型identityとlayout型)、検証用checked profileと証明の範囲は[検証用固定幅整数意味論](../../compiler/execution/reference/language-implementation.md#a12-検証用固定幅整数意味論)を参照してください。

**整数演算と失敗する段階。** 型が確定した数値の間では暗黙promotionを行わず、異なる幅・符号・整数/浮動小数点形式の混在には明示変換を必要とします。

標準の `Complex` と `float` の組み合わせには、両順序の `+`、`-`、`*` が定義されています。結果は `Complex` です。成分の計算規則は標準ライブラリで定めます。 [複素数の演算](../../libraries/std/math/reference.md#43-複素数)

通常の整数演算`+`、`-`、`*`、`/`、`%`は、次の規則に従います。

| 条件 | 結果・失敗 |
| :--- | :--- |
| 結果が対象型の値域に収まる | その型の値を返す |
| 実行時にオーバーフローする | debug / releaseの両方で、同じ安定した実行時診断により停止する。releaseだけでwrapしない |
| 定数式がオーバーフローする | コンパイルエラーにする |
| `/`または`%`の右辺が0 | ビルドモードにかかわらず`panic`で停止する |

整数リテラルとこれらの二項演算だけから決まる定数式は、途中の演算もその式の型の値域で検査します。たとえば `const value: i8 = 127 + 1` や、`i8` の文脈に置いた `(127 + 1) - 1` では、範囲を超える加算に対して `language.constant.integer_overflow` を報告します。 C15の検証記録

符号付き除算は0方向へ丸め、剰余の符号は被除数に従います。

符号付き最小値を`-1`で割る場合もオーバーフローです。これは数学的整数や任意精度整数の計算ではありません。

> **旧説明からの同期。** 旧[数値演算とキャスト（型変換）の挙動](#a6-数値演算とキャスト型変換の挙動)はreleaseの加減乗算をwrapとし、設定による既定数値型の変更も案内していました。
>
> [RCLP-D007のN0決定](../decisions/language-profile.md#rclp-d007-numeric型名)は、通常の整数オーバーフローの停止をbuild modeに依存させず、正準profileの既定型を`int` / `float`へ固定しています。
>
> 本項はこの既決定へ同期したもので、新しいwrap規則や既定型の変更を導入するものではありません。

**論理とビット演算。** `&&`、`||`、`!` は `bool` に適用します。`&`、`|`、`^` は同じ型の固定幅整数に対してビット AND・OR・XOR を行い、`~` は固定幅整数の全ビットを反転します。結果型は整数のオペランドと同じです。符号付き整数の操作は、対象型の幅の二の補数表現で定義します。

`<<` と `>>` は左辺に固定幅整数、右辺に `int` を受け取り、左辺と同じ型を返します。シフト量の有効範囲は 0 以上かつ左辺のビット幅未満です。左シフトでは上位からはみ出るビットを捨て、下位を 0 で埋めます。右シフトでは、符号付き整数の場合は上位を符号ビットで、符号なし整数の場合は上位を 0 で埋めます。範囲外のシフト量は、実行時には `panic`、定数評価時にはコンパイルエラーになります。符号付き整数で上位を 0 で埋めるには `base.intrinsics.bits.logical_shift_right` を使います。

**べき乗。** `**` は固定幅整数の底と `int` の指数を受け取り、底の型で正確な値を返します。負の指数と値域を超える結果は、実行時に `panic`、定数評価時にコンパイルエラーになります。`f32` と `f64` の底に対しては `int` または底と同じ浮動小数点型の指数を受け取り、底の型を返します。浮動小数点の底に対して負の整数指数を使えます。たとえば `2.0 ** -3` は `0.125` です。指数が 0 の場合は底の型の 1 を返します。実行時の失敗規則は debug と release で共通です。

**結果の扱いを選ぶ標準API。** [`base.intrinsics`](../../libraries/base/intrinsics/reference.md#整数の演算) と [`std.math`](../../libraries/std/math/reference.md#42-数値の関数と三角関数) に、次の入口があります。

`checked`は失敗を値で返すAPIであり、飽和やwrapとは動作が異なります。

| 目的 | 正準入口の例 | 結果 |
| :--- | :--- | :--- |
| 算術の失敗を値で受け取る | `base.intrinsics.checked.add` / `sub` / `mul` / `div` / `pow` / `shl` / `shr` | `Result<T, ArithmeticError>` |
| 浮動小数点の平方根を求める | `std.math.sqrt` | `Result<float, DomainError>` |
| 上下限で飽和させる | `base.intrinsics.saturating.add` / `sub` | 対象整数型の上下限を使う |
| モジュロ加算を行う | `base.intrinsics.wrapping.add` | 現行の`int` / `uint` instanceでは2^64を法とする |
| 指定した法で積・累乗の余りを求める | `std.math.modular.mul` / `pow` | `u64` の余り。法が0なら `panic` |
| 下位から連続する0ビットを数える | `base.intrinsics.bits.trailing_zeros` | `int` のビット数。値が0なら入力の型幅 |
| 変換の失敗を値で受け取る | `base.intrinsics.convert.try_into`（`TryFrom`制約） | `Result<U, NumericConversionError>`。正確な値保持・範囲などを検査する |

ここに示した公開署名と、各固定幅型に対する組込みinstanceの有無は別です。対応する型・丸めAPI・失敗条件は[整数の演算](../../libraries/base/intrinsics/reference.md#整数の演算)と[数値型の変換](../../libraries/base/intrinsics/reference.md#数値型の変換)を確認してください。

明示的なwrap / saturateは通常演算とは別の意味profileであり、[検証用固定幅整数意味論](../../compiler/execution/reference/language-implementation.md#a12-検証用固定幅整数意味論)のchecked profileのcertificateを流用しません。

**浮動小数点演算。** `f32` / `f64`の演算はIEEE 754:2019に厳密に準拠し、丸めは「最近接・同距離は偶数方向」とします。

`NaN`は静かに伝播し、NaNの生成自体を理由に停止しません。符号付きゼロと正負の無限大も、IEEEの規則に従って扱います。

`f32` / `f64` の `%` は、0方向へ丸めた商に対する剰余を誤差なしで返します。結果の符号は被除数に従い、結果が0のときも被除数の符号を保ちます。たとえば `-7.5 % 2.0` は `-1.5`、`7.5 % -2.0` は `1.5` です。右辺が0のとき、または左辺が無限大のときは `NaN` になり、`panic` しません。左辺が有限で右辺が無限大のときは左辺を返します。 [適合例](cases/core/runtime/float-remainder-ok.reml)

この算術の規則と、以下に示す浮動小数点から整数への失敗し得るcastは区別してください。

**`as`による明示変換。** `value as Type`は、失敗時に停止するtrapping conversionです。wrapやsaturateを暗黙に行いません。

以下の表の変換を許可し、表にない型の組合せはコンパイルエラーとします。

表の`IntN` / `UIntN`や`IntM` / `UIntM`は、NとMを8 / 16 / 32 / 64とする正準固定幅型をまとめて表す説明用の表記です。ソースコードに`IntN`という型名を書くわけではありません。

| 変換前 | 変換後（`as`指定） | 丸め・値の拡張 | 失敗時の動作 |
| :--- | :--- | :--- | :--- |
| `IntN` / `UIntN` | 同符号で幅の**広い**整数 | 値を保持して拡張 | 失敗なし |
| `IntN` / `UIntN` | 同符号で幅の**狭い**整数 | 変換先の範囲内か検査 | **範囲外の場合は `panic(E7101)`** |
| 符号あり`IntN` | 符号なし`UIntM` | 元の値を変換先で保持できるか検査 | **負値や範囲外は `panic(E7101)`** |
| 符号なし`UIntN` | 符号あり`IntM` | 変換先の範囲内か検査 | **範囲外は `panic(E7101)`** |
| 整数 | `f32` / `f64` | IEEE 754 丸め。精度が失われる場合がある | 失敗なし |
| `f32` / `f64` | `f32` / `f64`（形式の変更） | IEEE 754 丸め | 失敗なし |
| `f32` / `f64` | 整数 | **0方向へ丸める** | **`NaN`や`±∞`、範囲外の場合は `panic(E7102)`** |
| `bool` | 整数 / 浮動小数 | `false`→`0`/`0.0`, `true`→`1`/`1.0` | 失敗なし |
| 整数 / 浮動小数 | `bool` | `0` や `0.0` の場合のみ `false`、他は `true` | 失敗なし |
| `char` | `u32` / `i32` | Unicodeスカラ値を数値化 | 失敗なし |
| 整数 | `char` | 値をコードポイントに変換 | **値が Unicode スカラ値の範囲（`0x0000..=0xD7FF` または `0xE000..=0x10FFFF`）に含まれない場合は `panic(E7103)`** |

整数への変換では、変換先の型で表せる範囲に入った値を返します。浮動小数点から変換する場合、0方向へ丸めた後の値で範囲を判定します。たとえば `-128.9 as i8` は `-128`、`-0.9 as u8` は `0` です。公開MIR、ネイティブLLVM、Wasm Coreで、範囲検査と失敗時の `E7101` / `E7102` を確認しました。 D07の検証

次は、整数の縮幅・拡幅と、浮動小数点から整数への0方向の丸めを示す完全例です。`restored`は42、`truncated`は3となり、`main`は42を返します。

```reml
fn main() -> int {
  let small: i8 = 42 as i8
  let restored: int = small as int
  let truncated: int = 3.75 as int
  restored + truncated - 3
}
```

[numeric_cast_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/numeric_cast_values.reml)は本文と同一で、構文・型検査と補助MIRで42を確認しました。

この成功は、表の全変換・全境界・全engineの適合を示しません。

失敗の診断モデルは[`std.errors`](../../libraries/std/errors/reference.md)、利用者向けの実行と出力は[公開CLIガイド](../../docs/guides/tooling/reml-cli-current.md)を参照してください。

`E7101` / `E7102` / `E7103`の対応は、型検査や実行経路の診断キーと分けて照合します。

検査付き算術や変換が `panic` で停止する場合、到達済みの `defer` は[後始末の規則](../control/failure-and-cleanup.md#d3-リソース安全defer)に従います。算術・変換・診断の実行方式ごとの確認範囲は、F71〜F73 と AOT の実行台帳にあります。 実行台帳 代替 AOT の実行台帳

<a name="e-データリテラルとアクセス"></a>
<a name="データリテラルとアクセス"></a>

## タプル・レコード・配列

複数の値をまとめるリテラルの形と要素へのアクセスは[リテラルとアクセスの例](#e1-タプル--レコード--配列)、コンストラクタによる代数的データ型の値の生成は[代数的データ型（ADT）の生成](#e2-代数的データ型adtの生成)で扱います。値の組み立て方と、既にある値から要素を取り出す方法を分けて読みます。

<a name="e1-タプル--レコード--配列"></a>
<a name="タプル--レコード--配列"></a>

### リテラルとアクセスの例

型の組み合わせと同一性は[合成型（データ構造の表現）](#a2-合成型データ構造の表現)、配列の推論・注釈と空配列の条件は[配列リテラルと添字の意味論](#e13-array-リテラルの意味論型付けの概要)を参照してください。以下では、値を作る形と要素へのアクセスを先に示します。

タプル・レコード・配列は、複数の値をまとめるリテラル構文です。

次の例では`Point`をレコード型のaliasとして定義し、省略形で使う`x`も先に束縛しています。

`main`は`1 + 10 + 30 + 1`を計算して42を返します。

```reml
type alias Point = { x: int, y: int }
fn main() -> int {
  let x = 10
  let t = (1, true, "s")
  let u = ()
  let p = { x: 10, y: 20, }
  let p2 = Point { x, y: 30 }
  let xs = [1, 2, 3,]
  t.0 + p.x + p2.y + xs[0]
}
```

[literal_values.reml](../../tests/conformance/documents/spec/1-1-syntax/literal_values.reml)はこの例に対応します。

| リテラル | 書き方と境界 | 要素へのアクセス |
| --- | --- | --- |
| タプル | 2要素以上をカンマで区切る。`(a)`は括弧付きの式、`(a,)`は許可しない | `t.0`のように0から始まる番号を使う |
| 単位値 | `()`。要素を持たない単位型の値 | 要素へのアクセスはない |
| レコード | `{ key: expr, ... }`。既存の束縛と同名のfieldは`{ x, ... }`と省略できる | `p.x`のようにfield名を使う |
| 配列 | `[expr, ...]`。空の`[]`も書ける。型と注釈は[配列リテラルと添字の意味論](#e13-array-リテラルの意味論型付けの概要)で扱う | `xs[2]`のように0から始まる添字式を使う |

### タプル型とタプル値

タプル・レコード・配列では末尾カンマを許します。1要素のタプル型は `(T,)` と書けます。タプル値は2要素以上を必要とし、`(expr,)` は受理しません。`(T)` と `(expr)` はそれぞれ型と式のグループ化です。

### レコードの同一性・初期化・更新

型 `{ x: int, y: int }` と `{ y: int, x: int }` は同じです。値を作る式 `{ x: first(), y: second() }` は `first()` から評価し、`{ y: second(), x: first() }` は `second()` から評価します。

**型の同一性と値の処理。** レコードは、同じfield名と型を持てば記述順が違っても同じ構造型です。これは、任意のレコード値について`==`が使えるという規則ではありません。

構造レコードの初期化式の評価と格納は [レコードの初期化ルール](#c5-レコードの初期化ルール) に従います。C 互換構造体では宣言元が型の同一性を決めます。型エイリアスは元の構造体の同一性を保ち、別の構造体や構造レコードとの暗黙変換は診断します。 [C ABI の配置](../../libraries/std/interop/reference.md#73-レイアウト契約)

レコードの旧`key = expr`形は受理しません。

`Point { ... }` のように型名を前置すると、その型の定義とフィールドの型を照合します。型名は、`std.observability.log.LogEvent { ... }` のように、ドットで修飾できます。モジュールの別名を導入した場合は、`Log.LogEvent { ... }` のようにその別名から型を選べます。

aliasと独立した型の区別は[型エイリアス（別名）とニュータイプ](#a4-型エイリアス別名とニュータイプ)を参照してください。

レコードのfield式は**ソースに書いた順**で評価します。

構造レコードの格納順は [リテラル実行時 ABI（Backend/Runtime）](../../compiler/execution/reference/language-implementation.md#e12-リテラル実行時-abibackendruntime) の正規化順に従います。C 互換構造体の物理配置はフィールドの宣言順に従います。

格納順に並べ替えるために、副作用のあるfield式の評価順を変えてはなりません。

**構造レコードのフィールド読み取り。** `Copy` を満たすフィールドは、レコードを移動せず値を読み取れます。`&` で読み取り借用したレコードでも同じように読み取れます。借用したレコードからは、`string`、`bytes`、`List` のように値を共有できる型のフィールドも読めます。読み取った値は、元のレコードと別に使い続けられます。借用レコードの子レコードと `Buffer`、`Slot`、`Queue`、`ReadView`、`Table` のフィールドは読み取り用に貸し直せます。例えば `image.sums[index]` は子の `Buffer` を読み取り、`image.width` は `int` の値を返します。`Option<Buffer<int>>` のように一意所有の値を含むフィールドは取り出せず、`ownership.storage.borrowed_field_requires_copy` になります。 [適合例](cases/core/runtime/borrowed-record-share-ok.reml) · [拒否する例](cases/core/runtime/borrowed-record-unique-error.reml) · [値の受渡しと借用](../control/bindings-and-ownership.md#値の受渡しと借用) · [積分画像の実行例](../../docs/examples/numerics/integral_image/main.reml)

**レコードの更新。** `元の式.{ x: 新しい式 }` は、指定フィールドを置き換えた新しいレコードを作ります。元のレコードは変更せず、指定しなかったフィールドの値はそのまま保持します。元の式は一度だけ評価し、その後で更新式を記述順に評価します。

```reml
fn main() -> int {
  let original = { x: 0, y: 2 }
  var current = original
  let x = 40
  current = current.{ x }
  if original.x == 0 then current.x + current.y else 0
}
```

更新するフィールドを一つ以上、`名前: 式` または `名前` で指定します。`current.{ x }` は `current.{ x: x }` と同じです。右辺の `x` は更新式の位置で見える名前を参照します。未束縛ならエラーです。`current.{ x, y: 2 }` のように両方の形を混在できます。先に書いたフィールドの更新によって新しい名前は導入されません。

同じフィールドを重複して指定した場合や、元の型にないフィールドを指定した場合はエラーです。省略形にも明示形と同じ型と更新可否の規則を適用します。末尾のカンマは省略できます。元の式には `let`、`var`、関数の戻り値などが使えます。`current.x = 40` のようなフィールドへの直接代入は禁止です。 [型検査の規則](#c5-レコードの初期化ルール) [実行例](../../tests/conformance/documents/spec/1-1-syntax/record_update.reml)

後置の `.{ ... }` で元の式に続けます。`current.{ x: 40 }.x` の `.x` は更新結果を参照します。`match value with | { x: pattern } -> body` の波括弧は照合パターンで、`handle value with handler ...` の `with` はハンドラーを導入します。

> **実装注記（2026-10-30）。** 上の実行例と、省略形や末尾カンマを使った比較用の入力は、いずれも型検査を通り、補助 MIR 実行で `main` の結果が42でした。一方、型の宣言がない`MissingPoint { ... }`の受理はF59で照合します。型名を前置できることを、未宣言の型を自由に生成できる保証とはしていません。 実行台帳のF59

<a name="c5-レコードの初期化ルール"></a>

#### レコードの初期化ルール

型・評価・格納の三つの規則を確認してから、完全例と原因別の診断を読む。レコード型は[合成型（データ構造の表現）](#a2-合成型データ構造の表現)、nativeの値表現は[リテラル実行時 ABI（Backend/Runtime）](../../compiler/execution/reference/language-implementation.md#e12-リテラル実行時-abibackendruntime)で確認する。

レコードでは、**field名と型による構造**、**field式の評価順**、**値の格納順**を分ける。

fieldを書く順番が型の同一性を変えないことと、式の順番を入れ替えても同じ動作になることは別である。

| 観点 | 規則 |
| --- | --- |
| 型推論・型の照合 | field名と対応する型で構造を照合する。`{ x: 1, y: 2 }` と `{ y: 2, x: 1 }` は同じ型になる。 |
| 初期化式の評価 | field式をsourceの記述順に評価する。評価結果を格納順へ並べ替えるために、式の評価順を変えてはならない。 |
| 内部の正準格納順 | field名のUnicodeスカラ値の昇順にする。source順や型定義に書いた順には依存しない。nativeの `values` 配列とfield indexの対応は[リテラル実行時 ABI（Backend/Runtime）](../../compiler/execution/reference/language-implementation.md#e12-リテラル実行時-abibackendruntime)を参照する。 |

例えば `{ b: second(), a: first() }` では `second()`、`first()` の順に評価し、得た値を `a`、`b` の順に格納する。

`base.{ field: value }` は、元のレコードの型を保つ。更新式は元のフィールドの型に適合させる。宣言レコードやレコードへの型エイリアスでも、対応する型引数とフィールド型を使って照合する。ニュータイプ、列挙型、非公開の表現を持つ値を対象に指定した場合は `type.record.update.not_record` を報告する。非公開の表現を経由する検査済みの値には、公開された構築・更新関数を使う。 [構文と例](#e1-タプル--レコード--配列) [検査済みの値](#a41-検査済みの値を公開する)

field式がI/Oや失敗を含む場合、source上の並び替えで観測結果が変わることがある。

型の同一性から、そのような並び替えまで許可されたとは判断しない。

評価順の共通規則は[評価の順序と短絡規則](expressions.md#c9-評価の順序と短絡規則)に従う。

次の完全例は、純粋な値を持つ二つのレコードを同じ引数型へ渡す。

fieldの記述順を変えても、それぞれの合計は42となる。

[record_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/record_values.reml)が同一の入力である。

```reml
fn total(point: { x: int, y: int }) -> int = point.x + point.y

fn main() -> int {
  let first = { x: 20, y: 22 }
  let second = { y: 22, x: 20 }
  if total(first) == total(second) then total(second) else 0
}
```

**現行フロントエンドの診断。** 原因に専用キーがあるものと、一般の型不一致で報告するものを分ける。

| 原因 | 確認した診断 |
| --- | --- |
| literalで同じfieldを重複指定 | `type.record.literal.duplicate_field` |
| 型注釈で同じfieldを重複指定 | `type.record.duplicate_field` |
| 既知recordのpatternで型にないfieldを指定 | `type.record.pattern.unknown_field` |
| 期待する構造に対するfieldの過不足など | 主に `type.mismatch` |
| `with` で元の型にないフィールドを指定 | `type.record.update.unknown_field` |
| `with` で同じフィールドを重複指定 | `type.record.update.duplicate_field` |
| `with` の更新式が元のフィールドの型と不一致 | `type.mismatch` |

`type.record.literal.missing_field` / `type.record.literal.unknown_field` / `type.record.access.unknown_field` は、従来の将来診断候補として保持する。

現在、未知fieldへのアクセスでは未解決名や型不一致になる入力もあり、候補キーを必ず発行するとはしない。

型名付きrecord literalの宣言解決はF59、patternの束縛・網羅性はF26/F54、内側の式をMIRへ渡す範囲はF38で別に追跡する。 実行台帳のF59・F26・F54・F38

**検証範囲。** ASCII名・非ASCII名のfield式が記述順に評価されることを補助MIRで確認した。

native側は、header、field式を先に評価するlowering、nominalを含むrecordのUnicode順への正規化を読み合わせた範囲であり、全targetのABIを実行した結果ではない。

### `Json` と `Map` のリテラル

期待する型が `Json` か `Map<string, T>` の位置では、レコードと同じ波括弧で値を作れます。期待する型は、型注釈、引数の型、戻り値の型などから決まります。

```reml
use std.encode.json as Json

fn body(name: string, tags: List<string>) -> Json = {
  name,
  tags,
  "content-type": "text/plain",
  size: { w: 3, h: 4 },
  items: [for id in [1, 2] -> { id: id }],
}

fn main() {
  let limits: Map<string, int> = { "max-age": 60, retry: 3 }
  println(Json.stringify(Some(body("a", ["x", "y"]))))
  println("{limits.len()}")
}
```

キーは、識別子か文字列で書きます。文字列のキーには省略形がなく、`{式}` を埋め込めません（`parser.record.interpolated_key`）。期待する型がほかの型の位置に文字列のキーを書くと、`type.record.literal.string_key` になります。同じキーを2回書くと `type.record.literal.duplicate_field` です。値は書いた順に評価し、できた値のキーは昇順に並びます。

`{}` は空の値です。ただし、関数の本体と `if` の分岐に直接書いた `{}` は、期待する型によらず空のブロックです。省略形の欄が1つだけの `{ name }` も、`name` を値とするブロックです。1つだけのときは `{ name: name }` か、末尾にカンマを付けた `{ name, }` と書きます。

`Json` か `Map` のリテラルの中の `{ name }` は、欄にしたつもりの書き間違いと区別できないので、`type.record.literal.lone_shorthand` で拒否します。`Json`、`Map`、`name` という欄だけを持つレコードが期待される位置でも、`name` が数値、文字列、`List`、`Option` のように型の合わない値なら、同じ診断になります。[拒否する例](cases/core/literals/json-literal-lone-shorthand-error.reml)

`Json` のリテラルでは、内側の波括弧と角括弧も `Json` になります。値の位置には、次のものを置けます。

| 値 | できる `Json` |
| --- | --- |
| `string`、`bool`、整数、浮動小数点数のリテラル | 対応する値 |
| `Json` | そのままの値 |
| 上の型か、この表の型だけでできた `List<T>` とレコード | 配列とオブジェクト |
| `Map<string, Json>` | オブジェクト |

ほかの型の値は `type.json.literal_value` で拒否します。変換が失敗しうるので、`try std.encode.data.to_json(value)` のように先に変換します。`float` の変数も、有限でない値を `Json` にできないので対象外です。有限だと分かっていれば `std.encode.json.number(value)` と書きます。

変換するのは波括弧か角括弧の内側だけです。`let value: Json = "text"` のような単独の値は変換せず、`std.encode.json.string("text")` と書きます。

[受理する例](cases/core/literals/json-literal-ok.reml) · [拒否する例](cases/core/literals/json-literal-float-error.reml)

<a name="e13-array-リテラルの意味論型付けの概要"></a>
<a name="array-リテラルの意味論型付けの概要"></a>

### 配列リテラルと添字の意味論

既定型と期待型の関係は[リテラル（数値や配列など）のデフォルト型](type-inference.md#c4-リテラル数値や配列などのデフォルト型)、配列の診断で現行のキーと将来候補を読み分けるときは[同C.4.1](type-inference.md#c41-コンパイルエラー診断キーの段階的フィードバック)を参照してください。以下では、配列リテラルと型注釈の形を示します。

列リテラル `[value, ...]` は、要素をソースに書いた順で一度ずつ評価します。

通常の式だけを並べ、末尾に `*` がない場合、期待型がなければ要素を同じ型 `T` へ単一化し、要素数 `N` の固定長配列 `T[N]` と推論します。リテラルの位置に `List<T>` の期待型があるときは、永続リストを直接構築します。

同じ角括弧の中に[生成節](expressions.md#list-items)が一つでもあれば、結果は `List<T>` です。期待型 `List<T>` の要素型は通常の要素と各生成節が出力する式に伝わります。出力が0個になる場合も型は同じです。固定長配列を要求する位置や末尾の `*` とは併用できません。入れ子の列リテラルはそれぞれ独立に判定します。

列リテラルの末尾が単独の `*` なら、伸縮できる `Buffer<T>` を構築します。`[3, 1, 2, *]` の初期長は3、`[*]` の初期長は0です。末尾の `*` は要素数に含まれません。型位置の `T[*]` は `Buffer<T>` と同じ型です。`[2 * 3]` の乗算と `[*ptr]` のようにオペランドを持つ単項演算は、要素式として解析します。

要素の型が整合しない`[1, "a"]`などは拒否します。

<a name="array-repeat"></a>

同じ値を並べるときは `[値; 長さ]` と書きます。`[0.0; 4]` は `float[4]`、`[[0.0; 4]; 4]` は `float[4][4]` です。

- 値は、長さにかかわらず一度だけ評価します。長さが0のときも評価します。
- 値の型は [`Copy`](#copy_values) を満たす必要があります。満たさなければ `language.collection.repeat_requires_copy` を報告します。
- 長さは型の `[T; N]` と同じ形で、整数、`comptime let` の名前、整数の関連値のどれかです。変数や `W * H` のような式は書けません。
- 結果は固定長配列です。`List<T>` や `Buffer<T>` にはなりません。生成節やほかの要素とは一緒に書けません。

```reml
comptime let SIZE = 3

fn main() -> int {
  var grid: float[SIZE][SIZE] = [[0; SIZE]; SIZE]
  grid[1][1] = 42
  grid[1][1] as int
}
```

固定長配列は値なので、別の束縛へ移したり、引数や戻り値で受け渡したりするたびに全体を写します。長い配列は `&` か `&write` で渡すと、写さずに読み書きできます。大きな表や、実行時に長さが決まる列には `Buffer` を使います。`==` と `!=` は要素を順に比べます。

AOT は固定長配列をスタックに置きます。一つの関数で合わせて7 MiBを超えると、ビルド時に `backend.stack.arrays_too_large` を報告します。

固定長配列の型は `[T; N]` または `T[N]` と書きます。両方とも型 `T` の要素を `N` 個持つ同じ型を表し、長さはコンパイル時に確定します。`T[A][B]` は C と同じ寸法順で、`B` 要素の行を `A` 個持つ `[[T; B]; A]` です。括弧内で確定した型に寸法を付けると、その型を要素とする配列になります。たとえば `(T[A])[B]` は `[[T; A]; B]` です。

`base.builtin.array.map` は固定長配列の各要素を変換し、入力と同じ長さの固定長配列を返します。要素型は変換関数の戻り値から推論します。 [固定長配列の変換](../../libraries/std/collections/reference.md#22-固定長配列の変換)

`&T[N]` は配列全体の借用 `&[T; N]` です。`&write T` は借用先の読み書きを許す排他的な借用です。借用スライスは `&T[]` または `&write T[]` と書けます。それぞれ `&[T]` と `&write [T]` と同じ型です。`T[]` と `[T]` は借用の直接の対象に使います。単独の型や固定長配列の要素型として使うと `type.sequence.dynamic_array_removed` を報告します。

`&int[][3]` は `&[int[3]]` と同じ型です。各行の長さは3で、`len` は借用した行の数を返します。`&int[3][]` では長さを含まない寸法が内側に来るため、型検査で拒否します。

一次元の `float[N]` も整数配列と同様に、局所の `var` または `&write float[N]` を通して添字代入できます。定数添字と実行時添字の範囲検査、配列を値として渡す場合の独立性は整数配列と共通です。LLVM AOT では要素を連続した `double` として保持し、書き込み対象の要素を直接更新します。 [隠れマルコフモデルの例](../../docs/examples/numerics/hidden_markov_model/main.reml)

`int[H][W]` の行 `table[y]` は、読み取り引数 `&int[]` や `&int[W]` にそのまま渡せます。行の添字は一度評価し、範囲を確認してから選んだ行を呼び出し中だけ借用します。LLVM AOT はボックス化された行を連続する整数の一時領域に展開して渡します。

固定幅整数と `float` の `T[H][W]` は、局所の `var` または `&write T[H][W]` を通して `table[y][x] = value` と書けます。行を `0 <= y < H`、列を `0 <= x < W` で個別に検査します。定数添字の範囲外は `language.collection.index_out_of_bounds` を報告します。実行時の範囲外は書き込み前に `panic` します。独立した配列値のコピーと、同じ配列の他の要素は元の値を保ちます。LLVM AOT では二次元配列を行の配列として格納し、書き込む行と外側の配列を作り直します。他の行は共有します。書き込み借用では両方の長さが型に含まれます。

```reml
fn set(table: &write int[2][3], y: int, x: int, value: int) {
  table[y][x] = value
}

fn main() -> int {
  var table = [[1, 2, 3], [4, 5, 6]]
  table[0][2] = 0
  set(table, 1, 2, 42)
  table[1][2]
}
```

`&write int[]` の引数には、`var` で束縛した任意の長さの `int[N]` を渡せます。たとえば `fn sort(a: &write int[]) -> Unit !{write}` を定義すると、`var a = [3, 1, 2]; sort(a)` で元の `a` の要素を並べ替えられます。関数内で `a[i] = value` と書けます。同じ呼び出し方を `i32` や `u8` など、他の固定幅整数にも使えます。 [固定長配列のソート例](../../docs/examples/sorting/fixed_slices/main.reml)

不変かつ共有可能な名前付き直和型を `var` から `&write Tree` で借用できます。`match tree` で名前付きバリアントを一段分解すると、直和型の子フィールドを `&write` で受け取れます。`*tree = .Node { value: key }` は借用先を置き換えます。同じ挿入関数へ `left` や `right` を渡すと、親のノードを作り直さず子の格納先を更新できます。 [その場で更新する二分探索木](../../docs/examples/collections/binary_search_tree_in_place/main.reml)

子の借用はアーム内で有効です。その間は、元の借用を使うことも、同じ子を重複して書き込み用に借用することもできません。左右のように別のフィールドは一緒に借用できます。借用は返却・捕捉できません。書き込み借用の照合では、ガードや別名を付けず、子をさらに分解するときは次の `match` を使います。LLVM AOT は単独所有のノードのフィールドを直接更新し、別の値と共有している場合は更新経路の共有ノードだけを分離します。

固定幅整数の `&[T]` 引数には、要素型が同じ固定長配列や借用スライスを渡せます。`&write [T]` を渡した場合は読み取り用として再借用します。借用スライスを `for` で走査する場合は要素型に `Copy` が必要です。走査開始時のスライスの長さを上限に、添字 0 から順に要素をコピーします。

<a name="copy_values"></a>

`Copy` を満たす値は、`Buffer` や借用スライスなどの格納場所から、元の値を残したまま取り出せます。次の型は、中身がすべて `Copy` を満たすときに `Copy` を満たします。宣言は要りません。

- タプルと固定長配列は、すべての要素。
- 構造レコードと `struct` は、すべてのフィールド。`type Body = { … }` のような別名や、型引数を持つレコードも同じです。

整数、浮動小数点数、`bool`、`char`、`Unit`、標準の `Complex` は `Copy` です。`string`、`List`、`Buffer` などの所有する値、クロージャ、直和型、`newtype` は `Copy` ではなく、これらを含む型も `Copy` になりません。取り出した値は独立しているので、元の場所を書き換えても変わりません。

```reml
use base.builtin.buffer as Buffer

struct Vec2 { x: float, y: float }

fn main() -> int {
  var points: Buffer<Vec2> = [Vec2 { x: 1.0, y: 2.0 }, *]
  let old = points[0]
  points[0] = Vec2 { x: old.x + 1.0, y: old.y }
  println("{old.x} {points[0].x}")
  0
}
```

[適合例](cases/core/runtime/aggregate-copy-ok.reml) · [`Copy` でない型の例](cases/core/runtime/aggregate-copy-error.reml)

入れ子にも同じ規則を適用し、`T: Copy` の型制約も要素の判定に使えます。例えば `Point` を `(float, float)` の別名とすると、`&Point[]` を `for (x, y) in points` で走査できます。 [ループ式](expressions.md#ループ式-while--for) · [タプルの走査例](../../tools/reml/tests/fixtures/reliability/modules/borrowed_tuple_slice.reml)

`unsafe` の生メモリ操作が受け付ける型は、この規則では広がりません。`struct` やレコードは、`Copy` でも生のポインターから読み書きできません。

組み込みの `len(a)` は、固定長配列、借用スライス、`Buffer<T>`、`Queue<T>`、`List<T>` の要素数を `int` で返します。引数は一度評価します。固定長配列では型の長さ、スライスでは借用した範囲の長さ、`Buffer<T>` と `Queue<T>` では呼び出し時点の要素数を返します。`List<T>` では `base.builtin.list.len` と同じ動作をします。`len` は呼び出しに使う組み込み名で、同名の束縛がスコープ内にあればその束縛が優先されます。 [List の長さ](../../libraries/std/collections/reference.md#12-basebuiltinlist) · [Buffer の長さ](../../libraries/std/collections/reference.md#20-slot-と-buffer-の試験提供) · [Queue の長さ](../../libraries/std/collections/reference.md#21-queue)

リテラルに固定長の期待型があれば、長さと要素の型に合う配列を生成します。`List<T>` と固定長配列は別の型で、型付け済みの値を暗黙には変換しません。

型の区別は[合成型（データ構造の表現）](#a2-合成型データ構造の表現)を参照してください。

次の例では、`xs` は `int[3]` と推論され、`ys` は型注釈で同じ固定長配列を指定しています。`zs` は要素型を指定した空のリストです。

添字で取り出す1と3に38を加え、42を返します。

```reml
fn main() -> int {
  let xs = [1, 2, 3]
  let ys: [i64; 3] = [1, 2, 3]
  let zs: List<string> = []
  xs[0] + ys[2] + 38
}
```

[array_values.reml](../../tests/conformance/documents/spec/1-1-syntax/array_values.reml)はこの例に対応します。

`xs[i]` は対象、添字の順に評価します。添字 `i` は0以上かつ要素数未満である必要があります。範囲外の添字は `panic` になります。一意所有の配列要素を取り出す場合は分解パターンを使います。リストから一意所有の要素を取り出す場合は、分解パターン、`List.pop_front`、または消費する `for` を使います。 [ネイティブ AOT の実行仕様](../../compiler/execution/reference/execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)

<a name="キーを指定する-"></a>

#### キーを指定する `[]`

`Map` と `Table` の `x[k]` は、キー `k` に対応する値を読みます。`Table` には `x[k] = v` と複合代入でも書き込めます。

| 書き方 | `Table<K, V>` | `Map<K, V>` |
| --- | --- | --- |
| `x[k]` | `V` を返します。キーがなければ `panic` です | 同じです |
| `x[k] = v` | キーがなければ末尾に加え、あれば位置を保って値を置き換えます | `language.collection.immutable_assignment` です。`x = x.insert(k, v)` と書きます |
| `x[k] += v` など | 読み取った値で計算して書き込みます。キーがなければ、右辺を評価する前に `panic` します | 同じ診断です |

```reml
use std.collections.table as Table

fn main() {
  let stock: Table<string, int> = Table.new_table()
  stock["apple"] = 3
  stock["apple"] += 1
  let ids: Table<int, string> = Table.new_table()
  ids[30] = "三十"
  println("{ids[30]}")
}
```

[keyed-access-ok.reml](cases/core/runtime/keyed-access-ok.reml) は、読み書きの順序と対象の例です。

- **キー:** `CollectionKey` を満たす型を使えます。整数のキーも位置とは解釈しません。上の `ids[30]` は、30番目の要素ではなくキー `30` の値を読みます。
- **キーがない場合:** 普通に起こるなら、`Option<V>` を返す `x.get(k)` を使います。`[]` は、キーがあると分かっている場合に使います。
- **値の型:** 読み取りは値を写して返します。`Table` の値には `Immutable` と `Shareable`、`Map` の値には `Shareable` が必要です。`Buffer` のような一意所有の値は `Table.update` と `remove` で扱います。
- **所有権と権限:** 読み取りは対象を消費せず、借用からも読めます。`Table` への書き込みは、`let` で束縛した所有ハンドルと `&write Table<K, V>` からできます。`&Table<K, V>` からはできません。
- **評価の順序:** 対象、キー、右辺の順に、それぞれ一度だけ評価します。
- **型の注釈:** 対象の型が決まらないまま整数以外で読むと、`type.index.annotation_required` です。
- **入れ子:** `x[a][b]` は、内側の値を写せる場合に読めます。`Map` や `List` を値に持つ `x[a][b] = v` は書けません。

[`Map` と `Table` の操作](../../libraries/std/collections/reference.md#16-stdcollectionstable)

`bytes` の `data[i]` は、位置 `i` のバイトを `0` から `255` の `int` で読みます。範囲外の位置は `panic` です。範囲外も扱うには、`Option<int>` を返す `data.get(i)` を使います。`bytes` は不変なので、`data[i] = v` は `language.collection.immutable_assignment` です。[bytes-access-ok.reml](cases/core/runtime/bytes-access-ok.reml) は、位置の指定と反復の例です。[`bytes` を読む操作](../../libraries/std/text/reference.md#bytes-を読む)

空の `[]` は、期待型がなければ長さ0の固定長配列を選びます。`[]` と `[*]` の要素型は期待型や利用箇所の制約から具体化します。固定長の不一致は `type.mismatch` を報告します。 [型検査の詳細](type-inference.md#c4-リテラル数値や配列などのデフォルト型)

`List<T>`、固定長配列、借用スライスをそれぞれ別の型として扱います。`T[]` と `[T]` は借用の直接の対象に使います。単独の型注釈では `type.sequence.dynamic_array_removed` を報告します。外部 C 宣言で渡す連続区間は、ポインタと長さなどの C 側の表現を明示します。 [リテラル](#e13-array-リテラルの意味論型付けの概要) · [C 相互運用](../../libraries/std/interop/reference.md)

<a name="型宣言type"></a>

## 型宣言とバリアント

型の構造と同一性を追うときは、[合成型（データ構造の表現）](#a2-合成型データ構造の表現)と[同A.4](#a4-型エイリアス別名とニュータイプ)を読み合わせてください。

`type` はデータの構造を宣言します。以下の例では、`Expr` は複数の形を持つ代数的データ型（ADT）、`UserId` は既存の構造を別の型として包むニュータイプです。

`type alias` は既存の型に別名を付けます。

| 宣言形 | 型の同一性と用途 |
| --- | --- |
| `type Expr = ...` | `Int` / `Add` / `Neg` の各コンストラクタで式の形を区別するADTを定義する |
| `type alias ByteBuffer = Buffer<u8>` | `ByteBuffer` と `Buffer<u8>` は同じ型を指す。別名だけでは新しい型の区別は生じない |
| `type UserId = new { value: i64 }` | 元のrecordとは異なる型を定義し、取り違えを型検査で防ぐ |

```reml
type Expr =
  | Int(i64)
  | Add(Expr, Expr)
  | Neg(Expr)

type alias ByteBuffer = Buffer<u8>
type UserId = new { value: i64 }
```

このコードは型の宣言例です。`ByteBuffer` は書き込み用のバッファを指す別名です。

別名・ニュータイプの型規則と、ニュータイプが元の型と同じABI表現を使い追加の実行コストを持たない契約は、[型エイリアス（別名）とニュータイプ](#a4-型エイリアス別名とニュータイプ)を参照してください。

これは型・表現についての契約であり、この例で全targetの性能を測定したという意味ではありません。

<a name="a4-型エイリアス別名とニュータイプ"></a>
<a name="型エイリアス別名とニュータイプ"></a>

### 型別名とニュータイプ

表で型の同一性と表現の契約を比較し、aliasの展開、newtypeの生成、実装との照合注記の順に読みます。組込み数値型の透明な別名は[数値型identityとlayout型](#a11-数値型identityとlayout型)、Prelude core型の分類は[Prelude core型の公開分類](#a21-prelude-core型の公開分類)を参照してください。

既存の型`T`に別名を付ける場合と、`T`とは区別される新しい型を作る場合では、宣言を使い分けます。

ここでいう同一性は、値の比較演算`==`ではなく、型検査で同じ型として扱うかどうかです。

| 種類 | 構文の例 | 型の同一性 | 表現・ABIの契約 | 用途 |
| :--- | :--- | :--- | :--- | :--- |
| エイリアス | `type alias Name = T` | `Name`と`T`は同じ型 | 元の型と同一 | 長い型に読みやすい名前を付ける |
| ニュータイプ | `type Name = new T` | `Name`と`T`は別の型 | 元の型と同一。追加の実行コストを持たない | 同じ表現の値を用途別の型で区別する |

**エイリアスの展開。** コンパイラは、条件分岐・matchのarm・関数の引数と戻り値の型を単一化する前に、型aliasを再帰的に展開して照合します。

レコード型に付けたaliasと、同じfield名・型を持つ構造レコードは同じ型です。alias名の違いだけを理由に`type.mismatch`を出してはなりません。

循環するaliasや展開上限を超えるaliasは明示的に診断し、型不明の`Unknown`へ黙って縮退させません。現行frontendには`type.alias.cycle`と`type.alias.expansion_limit`があります。

内部でalias名を表示・保持することと、型の同一性を判定することは区別します。

Preludeの`Never`と`std.errors`の定義記法の対応は、[Prelude core型の公開分類](#a21-prelude-core型の公開分類)の照合注記とF69を参照してください。 実行台帳のF69

**ニュータイプの生成。** 元の型とニュータイプの間では暗黙変換を行いません。値を作るには、型名と同じ名前のコンストラクタへ元の型の値を渡し、明示的に包みます。

公開されたニュータイプは、モジュールを導入して `Ids.UserId(1)` と書く方法と、`use package.app.ids.UserId as Id` で導入して `Id(1)` と書く方法で構築できます。構築子の引数型は宣言元で解決し、どちらの呼び出しも宣言元の `UserId` 型の値を作ります。型引数を持つニュータイプの実行時の配置には、型引数を適用した基底型の配置を使います。

以下では`Id`と`i64`は同じ型ですが、`UserId`は別の型です。

```reml
type alias Id = i64
type UserId = new i64

fn keep_user(value: UserId) -> UserId = value

fn main() -> int {
  let raw: Id = 42
  let wrapped: UserId = keep_user(UserId(raw))
  let _ = wrapped
  raw
}
```

[newtype_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/newtype_values.reml)はこの例と同一で、構文・型検査と補助MIR実行で42を確認しました。`keep_user`には`UserId`で包んだ値を渡し、`main`は元の`raw`を返します。

この例は、`UserId`の値を取り出す操作を示すものではなく、全targetのABI・性能を測定する例でもありません。表のABI契約が同じでも、型検査上の暗黙変換が許されることにはなりません。

ニュータイプの構築式の型は、基底型を期待する仮引数・戻り値・型付き束縛へ直接書いた場合も変わりません。型が一致しなければ `type.mismatch` を報告します。コンストラクター風の分解の実行範囲は F29 に記録しています。 型の検証 実行台帳

<a name="a41-検査済みの値を公開する"></a>

#### 検査済みの値を公開する

定義元のモジュールで列挙型を非公開にし、その型を公開エイリアスで公開できます。エイリアスを通じて引数や戻り値に型を使えます。バリアントの構築と照合は定義元で行います。モジュールやパッケージをまたいでも、型は定義元の列挙型の同一性を保ちます。

たとえば開始位置が終了位置以下であることを保証する区間では、公開関数 `make` が両端を検査し、逆順なら `Err(SpanError.Reversed)` を返します。`with_end` は元の開始位置と新しい終了位置を `make` に渡し、成功時に新しい区間を返します。複数項目を変更する場合も、変更後の組をまとめて検査します。更新が失敗した場合も元の区間はそのまま使えます。 [区間の定義と公開API](../../tests/conformance/documents/spec/1-2-types-Inference/checked_span/src/span.reml) [利用側の実行例](../../tests/conformance/documents/spec/1-2-types-Inference/checked_span/src/main.reml)

外部入力のデコードやCからの受け渡しでは、まず入力用の値を読み取り、同じ構築APIで検査済みの値に変換します。入力形式の不正と、区間のような値の条件違反は、呼び出し元で区別できる型付きエラーで表せます。Cの `extern` 宣言でこの列挙型を引数や戻り値に使うと `ffi.contract.private_representation` が報告されます。 [採用した設計](decisions/rationale.md#n29-検査済みの型の構築と更新)

<a name="e2-代数的データ型adtの生成"></a>

### 代数的データ型（ADT）の生成

型とコンストラクタを定義する形は[型宣言（`type`）](#型宣言type)、Preludeの型・コンストラクタの分類は[Prelude core型の公開分類](#a21-prelude-core型の公開分類)で確認してください。この節では、定義した型の値を生成する方法を扱います。

ADTの値は、その型のコンストラクタで作ります。

payloadを持つコンストラクタは関数呼出しの形で引数を渡し、payloadを持たないものは`None`のように名前だけで表します。

Preludeの `Option.Some`、`Option.None`、`Result.Ok`、`Result.Err` は型名を明示する書き方です。`Option.Some(42)` は `Some(42)` と同じ値を作り、`match` の `Option.Some(n)` は `Some(n)` と同じように中身を束縛します。別の型に同名のバリアントがあっても、型名を明示した場合はその型に属するバリアントを選びます。

型定義は[宣言の種類](../source/modules.md#b4-宣言の種類)、型の基本は[合成型（データ構造の表現）](#a2-合成型データ構造の表現)を参照してください。

次の例では標準の`Option`の`Some` / `None`を使うため、`Option`を再定義しません。

`User`はrecord payloadを1個取るバリアントです。

`User({ ... })`の引数は、nameとageをまとめたレコード1個になります。

```reml
type User = | User { name: string, age: i64 }
fn main() -> int {
  let v = Some(42)
  let u = User({ name: "Ada", age: 36 })
  match v with
  | Some(n) -> n
  | Option.None -> 0
}
```

[adt_values.reml](../../tests/conformance/documents/spec/1-1-syntax/adt_values.reml)はこの例に対応し、`Some(42)`の中身を取り出して42を返します。

レコードのfield区切りはここでも`:`であり、旧形式の`User({ name = "Ada", age = 36 })`は使いません。

引数を2個渡す`User("Ada", 36)`とは区別してください。

コンストラクタの引数数が定義と合わなければ`type.sum.constructor_arity_mismatch`で拒否します。

型付き MIR はモジュールの `sum_types` に、直和型の型変数とバリアントを宣言順で記録し、各バリアントの引数型ではその型変数を参照します。ネイティブ AOT では、型名で修飾したコンストラクタとモジュール内で名前が一意のコンストラクタに、宣言順で0からタグを割り当てます。ランタイムの `reml_adt_new` はペイロードを保持し、`reml_adt_payload` はそれを借用します。引数がなければペイロードは NULL、1個ならその値のポインタ、複数なら引数順に格納したタプルです。スカラーは値ポインタへ渡す境界で箱に包みます。

ネイティブ AOT の組み込み `Option` は `None` を NULL で表し、通常の `Some` にはペイロードのポインタを使います。ペイロードのポインタが NULL の場合や、すでに `Some` 用の内部ラッパーを指している場合は、そのポインタをラッパーでもう一段包みます。これにより `Some(())` や `Some(None)` と外側の `None` を区別します。`Result` は `Ok` をタグ0、`Err` をタグ1で表し、値にペイロードへの参照を保持します。

ニュータイプは`type UserId = new i64`のように定義し、同名のコンストラクタ`UserId(1)`で明示的に包みます。

元の型との暗黙変換は行いません（[型エイリアス（別名）とニュータイプ](#a4-型エイリアス別名とニュータイプ)）。

引数を取るコンストラクターは関数値として束縛できます。たとえば `let make = Option.Some` と書くと、`make(42)` は `Option.Some(42)` と同じ値を作ります。`Result.Ok` と `Result.Err` も関数値として使えます。`Option.None` は引数のない値です。 コンストラクターの検証

[コンストラクターを使う例](../../tests/compatibility/documents/1-1-syntax/constructor_values.reml)も参照してください。利用者定義の ADT とニュータイプを間接的に呼ぶ実行経路は F62 に記録しています。 実行台帳

### 範囲・順序・代数的データ型のタグ

**範囲と Ordering。** `..` は開始値を含む半開区間 `Range<T>` を、`..=` は両端を含む閉区間 `RangeInclusive<T>` を作ります。各型の利用条件は対応する API の契約に従います。 [整数範囲の走査](expressions.md#ループ式-while--for)

`Ordering`の値は、たとえば`Ordering::Less`のように所有型を明示して記述できます。型を利用できることと、constructorの短い名前がそのスコープへ導入されていることは別です。

**ADTの内部タグと外部表現。** 各バリアントの内部タグは、宣言順に0から割り当てます。Remlのソースではコンストラクター名で値を作り、パターンで分岐します。すでに生成したバイナリが内部タグを共有する場合、宣言順の変更はそのバイナリ間の互換性に影響します。

保存や通信ではスキーマや変換処理で外部識別子を定めます。たとえば `JobState.Done` を `"done"` に対応させれば、`Running` を宣言の途中に追加した後も、旧データを `Done` として読めます。一度公開した識別子は同じ意味に使い、廃止した番号は予約します。未知の識別子の扱いは形式ごとに定めます。

Core仕様では、利用者がソースでtagの数値を明示指定することを認めません。

タグを直接受け渡す公開ABIは、番号、整数幅、付随データの配置を個別に規定します。 [FfiErrorKindのタグとレイアウト](../../libraries/std/interop/reference.md#24-ffierror)

> **確認した範囲（2026-10-30）。** Preludeの分類とOrderingのtagはcatalogと、Neverの型合わせはsolverおよび既存テストと照合しました。
>
> Neverを含む分岐の通常に完了する側、tuple、recordの記述順、`Ordering::Less`の選定入力は、補助MIRで42を確認しました。
>
> Neverのpanic側は実行しておらず、全型・全tag・native ABIを網羅した検証ではありません。この注記は、ここに列挙した入力の実行結果を示します。

### 合成型の別名と ADT の宣言例

次は、利用者定義のADTと合成型のaliasを並べた**宣言例**です。`Choice` / `Outcome`はこの例で定義する型です。

この例は、Preludeの`Option` / `Result`そのものを定義し直す例とは区別します。言語core型の分類は[Prelude core型の公開分類](#a21-prelude-core型の公開分類)で確認します。`type alias`の型同一性は[型エイリアス（別名）とニュータイプ](#a4-型エイリアス別名とニュータイプ)を参照してください。

```reml
// 利用者定義のADT
type Choice<T> = | Chosen(T) | NoChoice
type Outcome<T, E> = | Success(T) | Failure(E)

// 合成型に別名を付ける
type alias Pair = (int, bool)
type alias Fixed4 = [int; 4]
type alias Slice = &[int]
type alias Point = { x: int, y: int }
type alias Mapper = (int, bool) -> string
type alias RefPair = (&int, &write int)
```

[composite_types.reml](../../tests/compatibility/documents/1-2-types-Inference/composite_types.reml)はこの宣言と同一です。起動用のmainは含みません。

2026-10-30のfrontendで構文・型検査とMIR生成を確認しましたが、これだけで参照の寿命、固定長の検査、全targetの表現を検証したことにはなりません。

## 関数型と参照型

**関数型と効果。** 関数型は右結合です。`A -> B -> C`は`A -> (B -> C)`と同じで、`A`を受け取って関数を返す型です。`(A, B) -> R` は2引数、`((A, B)) -> R` はタプル型の1引数です。

`A -> B | C` の戻り値型は `B | C` です。型注釈で同じ組み込み型を列挙した `int | int` は `int` と同じ型に解決します。異なる型の列挙や、同じ型でも関数・タプルなどの組み込み型以外の列挙は `type.union.unsupported` を報告します。 [型式の結合](../grammar/grammar.md#6-型式)

効果集合を示す説明用の`! Σ`は、戻り値型の後ろに置きます。この記号をそのままソースへ入力するという意味ではありません。

効果との接続は[副作用（Effect）システムへの接続](../control/effects.md#c6-副作用effectシステムへの接続)、関数宣言の具体的な注釈は[宣言の種類](../source/modules.md#b4-宣言の種類)を参照してください。

ジェネレータの型付けは[`yield` と `Generator` 型](../control/suspended-computation.md#c43-yield-と-generator-型)で扱います。

参照型の `&T` は読み取り、`&write T` は読み書きの借用を表します。借用の有効範囲と更新の規則は[値の受渡しと借用](../control/bindings-and-ownership.md#値の受渡しと借用)を参照してください。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
