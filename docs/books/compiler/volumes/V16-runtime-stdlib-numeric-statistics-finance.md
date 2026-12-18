# Remlコンパイラ・ソースコード完全解説 V16

## runtime stdlib numeric・statistics・finance

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

## 0. 数字は同じに見えても契約が違う

`1`、`1.0`、`Decimal::ONE`は数学では同じ値を指せます。しかしプログラムの中では、表現できる範囲、丸め、比較、オーバーフロー、NaN、メモリコストが異なります。さらに「平均」という一語も、入力を一度ずつ読むのか全件保存するのか、母分散か標本分散か、空列を`None`にするかエラーにするかで契約が変わります。数値ライブラリのソースを読むとは、公式を確認するだけではありません。値の表現、アルゴリズムの状態、入力検証、失敗後の状態、公開面を一続きで追うことです。

V16は`runtime/src/numeric/`の九つのファイルを一冊として読みます。入口の`mod.rs`はプリミティブ型、Decimal、BigInt、BigUint、BigRationalを`Numeric`へ載せ、平均・分散・percentile・median・mode・rangeを提供します。`precision.rs`は2進浮動小数点数とDecimalを同じ`Precision` enumから分岐させます。`iter.rs`は移動窓、`statistics.rs`はquantile・相関・回帰、`histogram.rs`は区間集計、`finance.rs`は通貨・複利・現在価値を担います。`effects.rs`と`error.rs`は、計算のメモリ観測と失敗の診断投影を横断的に担います。

```mermaid
flowchart LR
    A["数値表現"] --> B["trait / precision"]
    B --> C{"streaming?"}
    C -->|yes| D["Welford / window / raw sums"]
    C -->|no| E["Vec / Map / bucket state"]
    D --> F["Option / Result / model"]
    E --> F
    F --> G["Diagnostic / effect / ABI"]
```

「正しい答え」は一種類ではありません。`variance`はcountで割る母分散を返しており、count-1で割る不偏標本分散ではありません。`median`は偶数個の平均ではなくlower medianを返します。`percentile`は範囲外のpointを拒否せず0から1へclampします。これらはソースコード上の具体的なポリシーです。利用者が別の定義を期待しているならバグに見えますが、変更には互換性の判断が要ります。本巻ではまず現行ポリシーを正確に取り出し、その上で代替設計を比較します。

### 0.1 walkthrough 1: `1,2,3,4`の分散
<!-- walkthrough -->

`variance`はWelfordの`m2`を4で割り、1.25を返します。標本分散なら3で割って約1.6667になります。テスト`mean_and_variance`は1.25をアサートしており、現行契約が母分散であることを固定しています。関数名だけでは分母を判断できません。

### 0.2 walkthrough 2: `1,2,3,4`のmedian
<!-- walkthrough -->

ソート後は`[1,2,3,4]`となり、midは2です。偶数の分岐では`mid - 1`を選び、2を返します。2と3の平均である2.5ではありません。整数型にも同じジェネリック関数を使えるよう、平均を求める除算契約を要求しない設計です。

### 0.3 walkthrough 3: 金額の`1.005`
<!-- walkthrough -->

`currency_add`でUSDのscale 2へ丸めると、Decimalの`MidpointNearestEven`が使われます。一方、2進の`f64`に対する`round_to`は`round()`相当で、midpointは0から遠ざかります。値の2進表現の差も加わるため、同じ文字入力から同じ最終値になるとは限りません。通貨計算がDecimalに隔離される理由の一つです。

### 0.4 本巻の「完全解説」

3,671行を逐語訳するのではありません。九つのターゲットのowner、七つのanchor、主要式、全公開分岐、代表テスト、feature/ABI consumerを結び付けます。単純なbuilderはまとまりとして扱う一方、Welford更新、sort、rounding、window、raw sums、bucket validation、discount loop、diagnostic projectionは中間状態を追います。ソースコードにない数値保証や金融ドメインの規則は補いません。

## 1. 九つのownerと三つの公開面

最初にファイル名を機能一覧として覚えるよりも、変化する状態のownerを探します。`mod.rs`はトレイトと基本統計のowner、`precision.rs`は表現変換、`iter.rs`は`VecDeque` window、`statistics.rs`はサンプル集約、`histogram.rs`はbucket状態、`finance.rs`は通貨テーブルとdiscount、`error.rs`は診断メタデータ、`effects.rs`はTLS effectを担います。`decimal.rs`は新しいDecimal型を実装するのではなく、外部クレートの型を再公開してRemlトレイトへ接続するアダプタです。

```mermaid
flowchart TD
    M["numeric/mod.rs"] --> D["decimal.rs"]
    M --> P["precision.rs"]
    M --> I["iter.rs"]
    M --> S["statistics.rs"]
    M --> H["histogram.rs"]
    M --> F["finance.rs"]
    P --> ER["error.rs"]
    S --> ER
    H --> ER
    M --> EF["effects.rs"]
    I --> EF
    S --> EF
```

同じコードベースに三つの公開面があります。第一はRustの`reml_runtime::numeric`で、ジェネリックトレイトやDecimal/financeまで含みます。第二はfrontend shared manifestの`std.math`で、Floatを中心にround、mean、rolling average、variance、percentile、z-score、quantiles、histogram、correlation、linear regressionを登録します。第三はruntime ABIで、legacy symbolとchecked v1 envelopeがあります。この三面を同一視しません。

`numeric` featureは単一のアルゴリズムフラグではありません。Cargoマニフェストでは`decimal`、`bigint`、`ratio`、`metrics`を束ねます。`ratio`自身も`bigint`を要求します。したがって`--features numeric`での35テスト成功は、default構成の保証でも、decimalだけを有効にした構成の全保証でもありません。

### 1.1 walkthrough 4: `CurrencyCode`をRemlから探す
<!-- walkthrough -->

Rustモジュールは`CurrencyCode`と`currency_add`を再エクスポートします。しかしフロントエンドの`apply_std_math_manifest`には通貨メンバがありません。Rustで呼べる事実から、Remlソースで`std.math.currency_add`が型付け・リンク可能だとは結論できません。本巻ではfinance実装を説明しますが、canonical Reml routeは未確認として残します。

### 1.2 walkthrough 5: featureなしのround
<!-- walkthrough -->

legacyの`std.math.round_to`シンボルは、numeric featureがない場合に入力値をそのまま返すフォールバックを持ちます。一方、checked v1は`runtime.feature.unavailable`を返します。前者は結果だけを見ると「丸め済み」と誤認し得るのに対し、後者は機能不足を構造化します。consumerがどちらのABIを使うかで失敗時のセマンティクスが変わります。

### 1.3 walkthrough 6: featureなしのhistogram
<!-- walkthrough -->

legacy histogramはnullポインタを返します。checked ABIはstatus 1とfeature unavailableコードを返します。nullがempty、エラー、feature不足のどれを意味するかを呼び出し元が別途知る必要があるlegacy契約に対し、checked envelopeは理由を保持します。

### 1.4 source mapの読み方

アルゴリズムを変えるとき、変更はownerだけで終わりません。たとえばquantileポリシーを変えるなら、`statistics.rs`、`mod.rs`の単一percentile、frontend surfaceの説明、ABI payload key、テスト、ベンチマーク、診断コンテキストを確認します。丸めを変えるなら、precision、finance、legacy/checked scalar ABI、通貨テストへ波及します。owner mapは編集ファイルを一つに絞る表ではなく、契約の伝播方向を示す地図です。

## 2. Numericは演算traitではなく最小値契約である

`Numeric`という名前から、加減乗除をすべてsupertraitに持つトレイトを想像しやすいです。実際の定義は`PartialOrd + Clone`に、`zero`、`one`、`abs`、`clamp`だけを要求します。算術演算子は`Floating`側が追加します。したがって、median、mode、rangeのように除算を必要としないアルゴリズムはNumericを基礎にでき、mean/variance/percentileはFloatingを要求します。

```rust
pub trait Numeric: PartialOrd + Clone {
    fn zero() -> Self;
    fn one() -> Self;
    fn abs(self) -> Self;
    fn clamp(self, min: Self, max: Self) -> Self;
}
```

ここでの「数値」はRustの標準マーカーではなく、このランタイムが選んだ最小契約です。`zero`/`one`はアルゴリズムの初期値、`abs`は符号処理、`clamp`はpercentileやfacadeで使います。型ごとのオーバーフローやNaNポリシーはトレイト自身には書かれていません。ジェネリックコードが同じメソッドを呼べても、失敗モードまで同じとは限りません。

### 2.1 signed primitive implementation

マクロは0、1、標準の`abs`、手書きのclampを実装します。clampの境界チェックは`debug_assert!(min <= max)`だけです。デバッグビルドでは逆boundでパニックし、リリースビルドではアサートが消えて、値と比較した分岐によりminまたはmaxが返り得ます。この契約を`Result`として表現しません。

### 2.2 walkthrough 7: 正常clamp
<!-- walkthrough -->

`Numeric::clamp(10_i32,0,5)`はself > maxの分岐で5を返します。`-2,-1,3`はself < minで-1となり、範囲内の2なら2です。値を消費しますが、プリミティブ型はCopyであるため、呼び出し元での差は見えにくいです。

### 2.3 walkthrough 8: 逆bound
<!-- walkthrough -->

`clamp(5_i32,10,0)`はデバッグビルドでは`min <= max`アサーションに失敗します。リリースビルドでアサートがなければ、最初の`5 < 10`がtrueとなり10を返します。数学的な区間が存在しないのに値を返すため、ビルドプロファイルによって観測結果が異なります。checked ABIはパニックを捕捉できますが、リリースビルドの非パニック結果を不正とは判定しません。

### 2.4 walkthrough 9: signed minimum
<!-- walkthrough -->

`i32::MIN.abs()`は正のi32として表現できません。Numericトレイトはchecked absを要求せず、標準メソッドへ委譲します。デバッグ／リリースビルドのオーバーフローポリシーに依存し、`NumericError`へは変換されません。ジェネリックアルゴリズムがすべてのsigned値でtotalだと仮定してはなりません。

### 2.5 unsignedとbig values

unsignedのabsはidentityです。BigUintも同じです。BigInt/BigRationalのabsは0と比較して負なら単項マイナスを適用するため、固定幅の最小値問題を持ちません。BigInt/BigUintは`bigint` feature、BigRationalは`ratio` featureでのみ実装されます。

### 2.6 walkthrough 10: BigRationalのclamp
<!-- walkthrough -->

1/2、2、4を作り、4を[1/2,2]へclampすると2になります。分数をf64へ変換せず厳密比較します。一方、BigRationalはFloatingを実装しないため、ジェネリックなmeanやvarianceには直接使えません。Numeric実装があることは、すべての統計APIに対応することを意味しません。

### 2.7 floatのclamp

f32/f64のNumeric clampは、標準のfloat `clamp`へ委譲します。NaNや逆boundに対する標準メソッドのパニック／NaNセマンティクスを継承します。整数マクロの手書き分岐とは実装が異なります。自由関数`numeric::clamp`は単にトレイトメソッドを呼ぶだけで、追加の検証はしません。

## 3. Floatingと全順序・変換

meanや補間には、加減乗除と件数（count）の変換が必要です。`Floating`はNumericにClone/PartialOrdと四則演算子を重ね、`from_usize`、`try_from_f64`、`to_f64`、NaN/Infinity判定、`total_cmp`を要求します。名前はfloatingですが、Decimalもこれを実装します。要点はIEEE形式かどうかではなく、統計アルゴリズムが必要とする操作集合である点です。

```rust
pub trait Floating:
    Numeric + Add<Output = Self> + Sub<Output = Self>
    + Mul<Output = Self> + Div<Output = Self>
{
    fn from_usize(value: usize) -> Self;
    fn try_from_f64(value: f64) -> Option<Self>;
    fn to_f64(&self) -> f64;
    fn is_nan(&self) -> bool;
    fn is_infinite(&self) -> bool;
    fn total_cmp(&self, other: &Self) -> Ordering;
}
```

`OrderedFloat`は別のラッパー型ではなく、`Floating`と同値の互換トレイトです。ブランケット実装 `impl<T: Floating> OrderedFloat for T` により自動で付与されます。一方、statistics.rsの`QuantilePoint`は外部クレートの`ordered_float::OrderedFloat<f64>`に対する型エイリアスです。同じ綴りのトレイトとラッパーを混同しません。

```mermaid
classDiagram
    class Numeric {
      zero()
      one()
      abs()
      clamp()
    }
    class Floating {
      from_usize()
      try_from_f64()
      to_f64()
      total_cmp()
    }
    class OrderedFloatTrait
    Numeric <|-- Floating
    Floating <|-- OrderedFloatTrait
```

### 3.1 primitive float変換

`from_usize`は`as`によるキャストです。巨大なusizeをf32へ変換すると厳密な整数精度を失いますが、エラーにはなりません。`try_from_f64`は入力が有限値であればf32/f64へキャストしてSomeを返します。f64として有限値でもf32の範囲を超える値はキャスト後にInfinityになり得ますが、キャスト結果が有限かどうかの再検査はありません。名前に「try」とあっても、完全な範囲チェックを意味しません。

### 3.2 walkthrough 11: finite f64からf32
<!-- walkthrough -->

非常に大きい有限のf64を`<f32 as Floating>::try_from_f64`へ渡します。実装は入力の`is_finite`だけを見てSomeを返すため、`as f32`の結果がInfinityになり得ます。呼び出し側が「Someなら有限値」と仮定すると、この契約を超えることになります。境界テストでは、入力と変換後の値の両方を確認する必要があります。

### 3.3 total_cmp

f32/f64は標準の`total_cmp`へ委譲し、NaN payloadやsigned zeroを含む全順序を得ます。これはPartialOrdの数学的順序とは異なります。percentileはこの全順序でソートするためNaNも並べられますが、入口ではpercentileパラメータのNaNしか拒否せず、サンプル中のNaNを明示的には拒否しません。この点が、basic percentileとadvanced quantilesの検証の差になります。

### 3.4 walkthrough 12: `-0.0`と`+0.0`
<!-- walkthrough -->

PartialEqでは等しいものの、`total_cmp`は両者に順序を与えます。percentileのソート位置には影響し得る一方、補間結果では通常0になります。quantileのMapキーに使うOrderedFloatがsigned zeroをどのようにハッシュ・順序付けするかは、外部ラッパーの契約も確認する必要があります。

### 3.5 DecimalのFloating adapter

DecimalはNaN/Infinityを表現しないため両判定は常にfalseとなり、`total_cmp`は厳密な`cmp`になります。`from_usize`はusizeをu64へキャストしてからDecimalへ変換します。現行ターゲットでは通常欠損しませんが、型としてはusize幅をu64へ固定しています。`try_from_f64`はrust_decimalの変換結果をOptionで返します。

`to_f64`は変換失敗時、符号に応じてInfinityを返すフォールバックを持ちます。Decimalの通常範囲はf64の有限範囲内に収まりますが、ソース契約として失敗をエラーではなくセンチネル値へ写す点が重要です。後続のpercentileはこのf64をrank計算に使います。

### 3.6 walkthrough 13: DecimalはNaNを持たない
<!-- walkthrough -->

Decimalのpercentileパラメータでは`is_nan`が常にfalseです。範囲外のDecimalはclampされ、`to_f64`へ進みます。binary floatにおけるNaNの早期リターンと同じ分岐を型上は通りますが、到達可能な状態が異なります。

## 4. primitive・Decimal・BigInt・BigUint・BigRational

numeric featureは複数の数値表現を同時にコンパイルしますが、すべての型に同じ関数セットを提供するわけではありません。primitive整数はNumericとPrecisionValue、primitive floatはさらにFloating、DecimalはNumeric/Floating/PrecisionValue、BigInt/BigUint/BigRationalはNumericだけを実装します。この対応関係を先に把握しておくと、ジェネリック境界がなぜ異なるのかを読み取れます。

| 型 | Numeric | Floating | PrecisionValue | NaN/Inf | 主なリスク |
| --- | --- | --- | --- | --- | --- |
| signed int | yes | no | yes | no | 最小値のabs、固定幅オーバーフロー |
| unsigned int | yes | no | yes | no | 固定幅オーバーフロー |
| f32/f64 | yes | yes | yes | yes | 丸め、NaN、Infinity、桁落ち |
| Decimal | yes | yes | yes | no | 28桁制約、変換ロス、算術オーバーフロー |
| BigInt/BigUint | yes | no | no | no | アロケーション、巨大値 |
| BigRational | yes | no | no | no | アロケーション、分母コスト |

`decimal.rs`は`rust_decimal::Decimal`をラッパー型にせず`pub use`で再公開します。利点は外部クレートの演算子、コンストラクタ、normalize、丸め処理を直接使えることです。その代わり、Reml固有の不変条件をコンストラクタで強制できず、外部クレートAPIのsemverや挙動がランタイム契約へ入り込みやすくなります。

### 4.1 walkthrough 14: Decimal 1.23
<!-- walkthrough -->

`Decimal::new(123,2)`はmantissa 123とscale 2から1.23を作ります。本ランタイム独自のフィールドへ変換せず、外部型そのものを返します。`normalize`で末尾の0を落とす操作も、rust_decimalのセマンティクスそのままです。

### 4.2 walkthrough 15: Decimal mean
<!-- walkthrough -->

1.0、3.0、5.0、7.0をDecimalとしてWelford法へ渡します。countをDecimalへ変換し、delta/countをDecimalで除算して、最終的に4を返します。テストではvarianceが5になることもアサートします。binary floatの誤差を避けられる一方、各除算におけるDecimalのscaleや丸めの上限に依存します。

### 4.3 arbitrary precisionという語

Precision列挙型には`Arbitrary`がありますが、Decimalが任意桁になるわけではありません。このバリアントは、追加の精度制限を適用せず値をそのまま返すことを意味します。BigIntは値域が任意精度でもPrecisionValueを実装しません。同じ「任意精度」という言葉を、APIオプションと表現型の性質とで区別します。

### 4.4 source変更の入口

新しい数値型を追加する場合は、Numericだけで足りるか、Floatingのf64往復を安全に定義できるか、PrecisionValueを実装するかを別々に判断します。すべてを実装してAPI数を増やすことが正解ではありません。厳密な有理数型へ`to_f64`を要求すると、ジェネリックなpercentileのために精度低下を受け入れる設計になります。

<a id="numeric-trait-value-basic-statistics"></a>

## 5. lerpとclampの境界

`lerp(start,end,t)`は`start + (end - start) * t`をそのまま評価します。tを0から1の範囲へclampしないため、外挿を許します。演算子の評価順や、型固有のオーバーフロー・丸めの挙動をそのまま受けます。整数型はFloatingではないため利用できません。

```rust
pub fn lerp<T>(start: T, end: T, t: T) -> T
where T: Floating {
    let span = end - start.clone();
    start + span * t
}
```

### 5.1 walkthrough 16: midpoint
<!-- walkthrough -->

0、10、0.5を与えると、spanは10、積は5、結果は5になります。テスト`lerp_midpoint`がこの正常系を固定しています。cloneは、startを減算と最後の加算で二度使うために必要です。

### 5.2 walkthrough 17: extrapolation
<!-- walkthrough -->

t=1.5なら15を返します。APIはこれを不正なパラメータとはみなしません。アニメーションの補間だけを想定した呼び出し側が範囲制限を望むなら事前のclampが必要ですが、NaNや逆転境界（inverted bound）の扱いも同時に決めます。

### 5.3 walkthrough 18: 大きい値のspan
<!-- walkthrough -->

startが大きな負値、endが大きな正値であれば、`end - start`が先にオーバーフローやInfinityになる可能性があります。数学的には中点が表現可能であっても、式の評価順によって失われます。`start*(1-t)+end*t`にも別の誤差があります。現行のソースコードは、安定化式やchecked arithmeticを採用していません。

free関数`clamp`は`value.clamp(min,max)`を呼ぶだけで、範囲検証やNumericErrorを追加しません。checked ABIはunwindを捕捉しますが、NaNの結果やリリースビルド限定の逆転境界による結果を、意味的なエラーへは変換しません。この「panic safety」と「数値妥当性」の差を保ちます。

### 5.4 walkthrough 19: NaN value
<!-- walkthrough -->

f64の値がNaNで、境界が0と1なら、標準floatのclamp結果はNaNとして伝播します。`Result`ではありません。後続の処理が有限値を必要とするなら、呼び出し側で検査します。Numericトレイトの存在だけで有限値型になるわけではありません。

## 6. meanのWelford更新

平均はすべての値を足して最後に割る実装ではありません。Welford型の逐次更新を使います。状態は`count`と`mean`だけで、各値xに対して新しいcountをnとし、delta = x - mean、次のmean = mean + delta / nと更新します。全要素をVecに保持せず、1回の走査で完了します。

```mermaid
stateDiagram-v2
    [*] --> S0: count=0 mean=0
    S0 --> S1: x1 / mean=x1
    S1 --> SN: x / mean += (x-mean)/n
    SN --> Done: iterator EOF
    S0 --> Empty: EOF / None
```

```rust
let new_count = count + 1;
let count_t = T::from_usize(new_count);
let delta = value - mean.clone();
let next_mean = mean + delta / count_t;
```

### 6.1 walkthrough 20: `[1,2,3]`
<!-- walkthrough -->

初期状態は(0, 0)です。1でn=1、delta=1、mean=1となります。2でn=2、delta=1、mean=1.5、3でn=3、delta=1.5、mean=2と進みます。EOFでcount > 0なのでSome(2)を返します。

### 6.2 walkthrough 21: empty
<!-- walkthrough -->

foldは初期状態のまま成功し、countは0になります。最後の分岐でNoneになります。StatisticsError::InsufficientDataではありません。basic statisticsはOption、advanced statisticsはResultを返すというAPI層の差があります。

### 6.3 walkthrough 22: singleton
<!-- walkthrough -->

値が7であれば1回目の更新でmeanは7となり、Some(7)を返します。varianceとは異なり、singletonを有効とします。空とalgorithm失敗をどちらもNoneへ縮約するため、Iterの`try_fold(...).ok()?`がErrになった場合もemptyと同じ結果になります。

### 6.4 Iter failureの情報損失

closure自身は常に`Ok`を返しますが、Iter::try_foldが内部errorを伝える可能性があります。`.ok()?`はerror detailを捨ててNoneへ変換します。そのため、call siteは「入力が空」と「iterationに失敗」を区別できません。V13のIter error contractと本関数のprojection点を結び付ける必要があります。

### 6.5 walkthrough 23: large offset data
<!-- walkthrough -->

1e12付近の小さな差を持つ値を単純にsum/countで計算すると、low bitsを失いやすいです。逐次deltaを使うmeanではこの点が改善されます。benchmarkもlarge drift sampleを生成します。ただしWelford法であってもあらゆるoverflowを防げるわけではなく、入力やdeltaがInfinityになれば結果も非有限になり得ます。meanはfinite validationを行いません。

### 6.6 countの境界

`count + 1`はchecked/saturatingではありません。実メモリを保持しないlazy iteratorであれば、理論上usize上限まで進む可能性があります。`from_usize`にも型ごとのlossがあります。長大streamに対する保証を主張するなら、count overflowとf32のcount precisionを別途扱う必要があります。

## 7. varianceのM2とpopulation contract

varianceはstate `(count, mean, m2)`を持ちます。各値について更新前のmeanとの差deltaと新しいmeanとの差delta2を求め、`m2 += delta * delta2`と更新します。最後にm2/countを返します。この更新方法は、単純な`E[x²]-E[x]²`よりもcancellationに強いです。

```mermaid
flowchart LR
    X["value x"] --> D1["delta = x - mean"]
    D1 --> M["mean' = mean + delta/n"]
    M --> D2["delta2 = x - mean'"]
    D2 --> Q["m2' = m2 + delta*delta2"]
    Q --> O["m2 / count"]
```

### 7.1 walkthrough 24: `[1,2,3,4]`
<!-- walkthrough -->

1の処理後はmean=1、m2=0、2の処理後はmean=1.5、m2=0.5、3の処理後はmean=2、m2=2、4の処理後はmean=2.5、m2=5となります。最後にcount 4で割り、1.25を返します。各段階のm2は平均との差の平方和に対応します。

### 7.2 walkthrough 25: empty
<!-- walkthrough -->

countが0なので`count < 2`のbranchに入り、Noneを返します。divisionへは進みません。

### 7.3 walkthrough 26: singleton
<!-- walkthrough -->

countが1、m2が0であってもNoneを返します。母分散の定義だけなら0を返せますが、現行policyは最低2 sampleを要求します。testはこの境界を直接固定していないため、変更時に追加すべきcaseです。

### 7.4 populationとsample

分母はcountであり、count-1ではありません。function名にpopulationが含まれておらず、doc exampleが1.25を示していることから初めて分かります。別APIとしてsample varianceを追加するなら、同じm2 stateを共有しつつ分母と最低件数を分ける設計ができます。

### 7.5 walkthrough 27: Decimal variance
<!-- walkthrough -->

Decimalの1, 3, 5, 7ではmeanが4、m2が20、countがDecimal 4となり、varianceは5です。divisionはDecimal semanticsで行われます。割り切れないdatasetでは中間のmeanにおけるscale/roundingが最終的なm2へ影響し得るため、exact rational Welfordとは異なります。

### 7.6 non-finite input

varianceは`is_nan`/`is_infinite`を呼びません。NaNはstateへ入り、その後のmean/m2を汚染し、最終Some(NaN)になり得ます。advanced correlationは入口でfiniteを拒否します。basic/advancedという名前だけでvalidationを統一的に期待しません。

## 8. percentile・medianのsortと補間

mean/varianceとは異なり、percentileは全値をVecへcollectしてからsortします。入力順は失われ、O(n)のmemoryとO(n log n)の時間を要します。collect後、`record_mem_copy(len * size_of::<T>)`でTLS mem effectを記録します。ただし、これは実際のallocation capacityやallocator callを計測した値ではありません。

```mermaid
flowchart LR
    I["Iter<T>"] --> V["collect Vec<T>"]
    V --> E["record len * size_of"]
    E --> S["total_cmp sort"]
    S --> R["rank = p*(n-1)"]
    R --> L["lower/upper"]
    L --> P["linear interpolation"]
```

### 8.1 percentile parameter

parameterがNaNならcollect前にNoneを返します。そうでなければvaluesをcollectし、emptyならNoneを、singletonならparameterに関係なくその値を返します。複数値の場合はsort後にpを0..1へclampしてf64へ変換します。range外の値であってもerrorにはしません。

### 8.2 walkthrough 28: `[10,30,20,40]`, p=0.5
<!-- walkthrough -->

sortすると[10,20,30,40]になります。steps=3、rank=1.5、lower=1、upper=2、weight=0.5となり、20+(30-20)*0.5=25を返します。

### 8.3 walkthrough 29: p=-1
<!-- walkthrough -->

pはzeroへclampされてrank 0となり、最小値を返します。InvalidParameterにはなりません。advanced quantilesも各pointをclampするため同じ基本policyを持ちますが、non-finite検査とresult型は異なります。

### 8.4 walkthrough 30: p=2
<!-- walkthrough -->

oneへclampされ、最大値を返します。callerがtypoで0.95の代わりに95を渡しても、最大値として成功します。ergonomicな許容と入力error発見のtrade-offです。

### 8.5 walkthrough 31: p=NaN
<!-- walkthrough -->

parameterの`is_nan`検査で即座にNoneを返し、iteratorをconsumeしません。所有されるIterがclone/shared cursorかによってその後利用できるかどうかは、V13のIter semanticsに依存します。少なくともVec allocationとnumeric mem effectは発生しません。

### 8.6 sample NaN

sample側のfinite validationは行いません。f64のtotal_cmpでsortでき、interpolationがNaNに触れるとNaNを返し得ます。advanced quantilesはsampleの非有限値をStatisticsErrorにします。似たAPI間でerror strictnessが異なります。

### 8.7 median

medianもcollect、mem effect、sortを行いますが、boundは`Numeric + PartialOrd + Clone`です。sort comparatorは`partial_cmp(...).unwrap_or(Ordering::Equal)`です。比較不能な値（典型的にはNaN）をEqualとして扱います。total orderではないため、NaNを含む要素の位置は入力順とsort実装に影響され得ます。

```rust
values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
let mid = values.len() / 2;
if values.len().is_multiple_of(2) {
    values.get(mid - 1).cloned()
} else {
    values.get(mid).cloned()
}
```

### 8.8 walkthrough 32: odd median
<!-- walkthrough -->

[8,2,3,2,7,9]は6件なので実際にはeven branchに入り、sort後の[2,2,3,7,8,9]からindex 2の3を返します。testが「median」と呼ぶ値はlower medianです。

### 8.9 walkthrough 33: two values
<!-- walkthrough -->

[10,20]ならmid=1となり、index 0の10を返します。percentileでp=0.5とした場合は15になります。同じ「中央」を求める2つのAPIが異なる定義を持っています。

### 8.10 walkthrough 34: medianにNaN
<!-- walkthrough -->

[1,NaN,2]ではNaNとの比較をEqualとみなすため、数学的なsortは保証されません。中央の値がNaNになるかfiniteになるかは元の並びに依存し得ます。finite dataset前提であることが型に表されておらず、errorも返しません。

## 9. mode・range・IterNumericExt

modeはHashMapで値ごとに`(count, first_seen_index)`を持ちます。現在のbest countを超えたとき、または同じcountでより早く初出していたときにbestを更新します。modeが複数ある場合は、最初に観測した値を選びます。sort順やhash iteration順に依存しないよう、明示的なindexを保存します。

```mermaid
flowchart TD
    X["next value + index"] --> H["counts.entry"]
    H --> C["count += 1"]
    C --> Q{"higher count?"}
    Q -->|yes| B["replace best"]
    Q -->|tie| F{"earlier first_seen?"}
    F -->|yes| B
    F -->|no| N["keep best"]
```

### 9.1 walkthrough 35: unique winner
<!-- walkthrough -->

[3,1,3,2,2,3]では3のcountが1→2→3と増え、最終的なbestは3になります。HashMapはcloneしたkeyを所有し、bestにも値を保持します。

### 9.2 walkthrough 36: tie
<!-- walkthrough -->

[2,1,1,2]では最終countがどちらも2になります。2のfirst_seenは0、1のfirst_seenは1なので、2を返します。後に同数へ追いついた順ではなく、列全体で最初に現れた値が優先されます。

### 9.3 modeの型境界

`Eq + Hash`を要求するためf64には直接使えません。NaNやsigned zeroを含むHash/Eq policyをtrait側で決めていないためです。DecimalはEq/Hashを実装していますが、scaleの異なる等価値のhash semanticsについてはexternal crateの契約を確認する必要があります。

### 9.4 range

rangeは最初の値をmin/maxに置き、一回の走査で更新します。`Ord`を要求するためf64には使えません。NumericはPartialOrdだけを要求するのに対し、rangeでOrdを追加しているのは、比較不能値を黙って無視しないための型境界と読めます。

### 9.5 walkthrough 37: empty range
<!-- walkthrough -->

最初の`next()?`でNoneを返します。min/maxのsentinelは使いません。emptyのmode/median/meanと同じOptionの外形ですが、内部のresource costは異なります。

### 9.6 walkthrough 38: singleton range
<!-- walkthrough -->

[7]ならfirstをcloneしてminに、元の値をmaxに置き、(7,7)を返します。後続のloopは空です。

### 9.7 walkthrough 39: ordered integers
<!-- walkthrough -->

[3,1,5,2]を走査すると、1でminを更新し、5でmaxを更新し、2では両方を維持して、(1,5)となります。cloneは更新時だけ行われます。

`IterNumericExt`は新しいalgorithmを持たず、各methodをfree関数へ転送するfacadeです。Iterをmethod syntaxでconsumeできますが、errorやstrictnessは変わりません。cloneしたIterが独立したcursorか共有cursorかは、prelude Iterの実装に従います。

### 9.8 walkthrough 40: extension mean
<!-- walkthrough -->

`iter.mean()`は`crate::numeric::mean(self)`へそのまま進みます。別のoptimized pathではありません。source reviewでも、free関数とextension methodを二つの実装として重複修正することはありません。

### 9.9 basic statisticsの設計輪郭

mean/variance/rangeはstreamingで処理し、percentile/median/modeは全量または頻度のstateを持ちます。emptyやiteration errorはOptionへ縮約し、NaN validationは不統一です。この軽量facadeは使いやすいですが、data quality contextが必要な処理にはadvanced StatisticsError APIが向きます。次節以降は精度指定と構造化失敗へ進みます。

<a id="numeric-precision-rounding-decimal"></a>

## 10. Precision enumとPrecisionValue dispatch

数値の精度には少なくとも二つの意味があります。binary floatの表現幅をf32/f64へ揃えることと、十進数のscaleと総桁数を制限することです。`Precision`はこの二つを一つのenumへ収めます。

```rust
pub enum Precision {
    Float32,
    Float64,
    Decimal { scale: u8, precision: u8 },
    Arbitrary,
}
```

`Float32` / `Float64`は保存形式または演算幅への変換を表します。`Decimal { scale, precision }`のscaleは小数点以下桁数、precisionは許容する桁数です。`Arbitrary`は値を変えません。先に触れたとおり、任意精度型へ変換するvariantではありません。

`with_precision`はgeneric functionですが、役割は`PrecisionValue::apply_precision`へdispatchするだけです。`round_to`と`truncate_to`も同じtraitの別methodへ進みます。Numericが値の最小契約、PrecisionValueが表現制約の契約であり、両traitは独立しています。

```mermaid
flowchart TD
    W["with_precision(value, p)"] --> T{"value type"}
    T -->|f32/f64| F{"Precision"}
    T -->|integer| I{"Precision"}
    T -->|Decimal| D{"Precision"}
    F --> FF["binary cast or Decimal round-trip"]
    I --> II["identity or UnsupportedPrecision"]
    D --> DD["float round-trip / decimal validation / identity"]
```

### 10.1 floatへのFloat32指定

f64へFloat32を適用すると、一度f32へcastし、再びf64へcastします。返却型はf64のままですが、情報量をbinary32相当へ落とします。f32へFloat64を適用しても、selfをf64へcastしてf32へ戻すだけなので、元のf32より精密にはなりません。各variantは出力型を変えるのではなく、同じTの値をその精度へ投影します。

### 10.2 walkthrough 41: f64→Float32→f64
<!-- walkthrough -->

1.234567890123をf64として渡します。`self as f32`で下位bitを失い、そのf32をf64へ広げます。型はf64なので表示桁を増やせても、失った情報は戻りません。`with_precision`の成功はlossless変換を意味しません。

### 10.3 walkthrough 42: f32へFloat64
<!-- walkthrough -->

もともとf32の1.234567をf64へ広げ、最後に`as f32`で戻すため、値は実質変わりません。Float64を指定してもf32 containerの精度が上がるとは説明できません。type parameter Tを変換しないAPI設計の帰結です。

### 10.4 integerへのprecision

整数に対するFloat32、Float64、Arbitraryはすべてidentityで成功します。Decimal variantだけUnsupportedPrecisionを返します。整数に対してFloat32 rangeを検査したり、Decimal scale 0として桁数を制限したりしません。

### 10.5 walkthrough 43: i64 + Float32
<!-- walkthrough -->

非常に大きなi64へFloat32を指定しても、そのままOk(value)です。f32へcastしてlossを検査するわけではありません。Precision variantの意味が型ごとに違う例です。

### 10.6 walkthrough 44: i64 + Decimal precision
<!-- walkthrough -->

scale 0、precision 8でもUnsupportedPrecisionとなります。技術的には十進8桁制限を検査できますが、現行のtrait implはintegral typeに対してDecimal precisionを提供しません。errorにはprecision_kind、scale、digitsを付けます。

### 10.7 feature gate

f32/f64へDecimal precisionを適用するbranchは、`decimal` featureの有無でcompile内容が変わります。featureありではf64→Decimal→丸め→f64、なしではUnsupportedPrecisionです。ただしtest `decimal_precision_requires_decimal_feature`は期待するkindを`InvalidPrecision`としているのに対し、constructorは`unsupported_precision`を使います。numeric featureを有効にしたtestではこのcfg(not decimal) testがcompileされないため、不一致が露出しません。feature-off testで確認すべき境界です。

### 10.8 walkthrough 45: decimal featureなし
<!-- walkthrough -->

`with_precision(12.345_f64, Decimal{2,8})`はerror builder上UnsupportedPrecisionを作ります。docにもUnsupportedPrecisionと書かれています。一方、cfg限定のunit assertionがInvalidPrecisionを期待しているなら、default suiteで実際の結果を確認する必要があります。本稿はtest名やcommentより実行branchを正本にします。

## 11. binary floatのround/truncate

`round_to`はfactor=`10^places`を作り、`(value * factor).round() / factor`を返します。`truncate_to`はroundをtruncへ置き換えます。placesはu8なので0から255です。APIはResultを返さず、非有限値や中間overflowをそのままf64へ反映します。

```rust
fn round_float(value: f64, places: u8) -> f64 {
    let factor = 10f64.powi(i32::from(places));
    (value * factor).round() / factor
}

fn truncate_float(value: f64, places: u8) -> f64 {
    let factor = 10f64.powi(i32::from(places));
    (value * factor).trunc() / factor
}
```

binary floatでは「小数第2位」が内部bit境界と一致しません。12.345というsource literalもexact 12.345ではない可能性があります。testは誤差を許容して12.35を確認します。会計規則を論じる前に入力表現を理解します。

### 11.1 midpoint rule

Rustのf64の`round()`は、halfway caseを0から遠ざかる方向へ丸めます。2.5は3、-2.5は-3になります。一方、Decimal branchはMidpointNearestEvenを選びます。doc commentでも両者の差を明記しています。genericな`round_to<T>`は、同じ名前でありながら呼び出し時の型によって異なるtie ruleを持ちます。

```mermaid
flowchart LR
    X["midpoint"] --> K{"type"}
    K -->|f64| A["away from zero"]
    K -->|Decimal| E["nearest even"]
    A --> R1["2.5→3, -2.5→-3"]
    E --> R2["2.5→2, 3.5→4"]
```

### 11.2 walkthrough 46: positive round
<!-- walkthrough -->

12.34567でplacesが2の場合、factorは100となり、積は約1234.567、round後は1235、除算結果は12.35となります。実際のbinary値によっては、境界付近で直観とずれる可能性があります。

### 11.3 walkthrough 47: negative truncate
<!-- walkthrough -->

-12.349でplacesが2の場合、積は-1234.9となり、truncは0方向の-1234、結果は-12.34です。「切り捨て」をfloorと解釈した場合の-12.35ではありません。docでは`trunc`相当/ToZeroと記述しています。

### 11.4 walkthrough 48: NaN
<!-- walkthrough -->

valueがNaNの場合、積・round・除算を通じてNaNのまま返り、NumericErrorにはなりません。checked ABIもpanicしていないため、status successとNaNのvalueを返し得ます。

### 11.5 walkthrough 49: Infinity
<!-- walkthrough -->

Infinity * factorはInfinityとなり、roundの結果もInfinity、さらにfiniteなfactorで割ってもInfinityのままです。有限性を要求する上位APIでは事前検査が必要です。

### 11.6 walkthrough 50: large places
<!-- walkthrough -->

placesが255のとき、factorは巨大ですがf64の範囲内に収まり得ます。通常の大きなvalueとの積がInfinityになると、Infinity/factorもInfinityとなり、元の有限値を壊します。小さいvalueでは精度が増えないだけの場合もあります。placesが大きいほど安全とは限りません。

### 11.7 ABIでのplaces

legacy/checked ABIは、i64のplacesを0から255の範囲へclampしてu8へ変換します。negative placesを「十の位で丸める」意味にはせず0桁にします。256以上の値も255へ縮約します。Rust APIはu8なので、この変換を持ちません。

### 11.8 walkthrough 51: ABI places=-2
<!-- walkthrough -->

checked roundは0へclampして整数桁へ丸めます。利用者が-2を百の位の指定と考えても対応しません。statusはsuccessです。

## 12. Decimalのnearest-evenとscale/precision

Decimalのround/truncateはrust_decimalのstrategyを明示します。roundは`MidpointNearestEven`、truncateは`ToZero`で、結果を`normalize()`します。normalizeは不要な末尾zeroを落とし、数値等価性を保ちながら表示scaleを変えます。

`with_precision(... Decimal{scale,digits})`は三段階の処理を行います。まず設定を検証し、次に指定scaleへnearest-even roundingを行い、最後にnormalize後のdigit数を数えてdigits以下か確認します。overflowならNumericError::PrecisionOverflowを返します。

```mermaid
flowchart TD
    V["Decimal value"] --> C{"digits/scale config valid?"}
    C -->|no| IE["InvalidPrecision"]
    C -->|yes| R["round_dp nearest-even"]
    R --> N["normalize"]
    N --> D["count digit characters"]
    D --> Q{"count <= precision?"}
    Q -->|yes| O["Ok Decimal"]
    Q -->|no| PE["PrecisionOverflow"]
```

### 12.1 設定validation

digitsが0の場合、scale > digitsの場合、およびdigits > 28の場合はいずれも拒否します。scale自身が28以下であることはscale<=digits<=28から導かれます。errorにはkind decimalと、scaleまたはdigitsを付けますが、digits 0のbranchではscaleを付けません。

### 12.2 walkthrough 52: valid `scale=3, precision=8`
<!-- walkthrough -->

1234.56789を小数3桁へnearest-evenで丸めると1234.568になります。normalize後の文字列のdigit数は7個で8以下に収まるため、成功します。unit testがこの値を固定しています。

### 12.3 walkthrough 53: precision 0
<!-- walkthrough -->

最初のvalidationでInvalidPrecisionとなります。precision_kind decimalとdigits 0を持ちますが、scaleは付きません。値のroundingには進みません。

### 12.4 walkthrough 54: scale > precision
<!-- walkthrough -->

scaleが5、digitsが4の場合はInvalidPrecisionとなります。scaleとdigitsの両方がmetadataへ入ります。0.0001のような値を表現できそうでも、設定policyが先に拒否します。

### 12.5 walkthrough 55: precision 29
<!-- walkthrough -->

Decimal maximumを28に固定しているため、29は拒否します。rust_decimalの将来版が上限を変えても、このconstは自動追従しません。dependency versionとruntime policyを同時に更新する必要があります。

### 12.6 walkthrough 56: digit overflow
<!-- walkthrough -->

値が999999999でscaleが2、precisionが4の場合、round/normalize後は9桁になるためPrecisionOverflowとなります。errorのvalue_reprには正規化文字列を付けます。これは算術overflowではなく、利用者指定のprecisionの超過です。

### 12.7 midpointの具体例

2.5をplaces 0へDecimal roundするとnearest evenにより2、3.5なら4となります。f64 branchの2.5→3との差が最小反例になります。currency_addも同じstrategyを使うため、generic roundと通貨roundはDecimal同士なら一致します。

### 12.8 walkthrough 57: negative nearest even
<!-- walkthrough -->

-2.5はeven側の-2へ丸められます。0から遠い-3ではありません。負金額の返金・債務処理でも、tie policyを対称に理解します。

### 12.9 truncate Decimal

ToZeroなので、-1.239を2桁へtruncateすると-1.23になります。normalize後、末尾の0は消えます。scaleを表示上固定したい通貨recordでは、値のDecimalだけでなくcurrency scaleを別に保持する必要があります。

## 13. Decimal↔float変換とdigit counting

DecimalへFloat32/Float64 precisionを適用すると、Decimalをfloatへ落とし、再びDecimalへ戻してnormalizeします。これは「Decimal値へbinary精度の誤差を注入する」操作です。変換不能ならConversionFailedとprecision kindを返します。

```mermaid
flowchart LR
    D1["Decimal"] --> F["to_f32 / to_f64"]
    F --> B["binary rounded value"]
    B --> D2["Decimal::from_f32/f64"]
    D2 --> N["normalize"]
```

### 13.1 walkthrough 58: Decimal→Float32 precision
<!-- walkthrough -->

高精度Decimalをf32へ変換して保持できるbitまで丸め、Decimalへ再構成します。出力はDecimal型ですが、元のdecimal digitsを保ちません。名前は`with_precision`ですが、lossless formatting operationではありません。

### 13.2 floatへDecimal precision

逆方向ではf64をDecimalへ変換し、scale/digits policyを適用したうえでf64へ戻します。入力がNaNやInfinity、あるいはDecimalの範囲外の場合は、最初の変換でConversionFailedとなります。errorには元のvalueの文字列を入れます。

### 13.3 walkthrough 59: NaN + Decimal precision
<!-- walkthrough -->

Decimal::from_f64(NaN)がNoneとなり、ConversionFailedとなります。plain round_toがNaNをsuccessとして返すのとは違い、with_precisionのDecimal branchだけが構造化errorを返します。どのAPIを通したかが診断の有無を決めます。

### 13.4 digit countingの実体

`count_significant_digits`という名前ですが、実装はnormalize後の文字列表現からASCII digitをすべて数えます。minus signとdecimal pointは除きますが、小数点前の0や小数点後のleading zeroも数えます。数学的なsignificant digitsの定義とは一致しない場合があります。

```rust
value.normalize().to_string().chars()
    .filter(|c| c.is_ascii_digit())
    .count() as u32
```

### 13.5 walkthrough 60: `1234.568`
<!-- walkthrough -->

文字列中のdigitは1, 2, 3, 4, 5, 6, 8の7個です。期待される有効桁数とも一致します。この正常例だけでは命名と実装の差が見えません。

### 13.6 walkthrough 61: `0.0012`
<!-- walkthrough -->

normalize後の文字列が`0.0012`なら、digit filterは0, 0, 0, 1, 2の5個を数えます。一般的なsignificant digitは2とみなされます。さらに、scale 4にはprecision>=4が必要ですが、precision 4でもcount 5によりoverflowし得ます。小さいfractionほど厳しくなります。

### 13.7 walkthrough 62: `0`
<!-- walkthrough -->

文字列`0`のdigit countは1です。precision 1で成功します。zeroのsignificant digitsを0と扱う定義もありますが、現行policyでは文字列表現の桁数として1を数えます。

### 13.8 scientific notation

rust_decimalのDisplayが通常のdecimal表現を返す前提に依存します。もしexponent notationが現れれば、exponent digitsまで数える実装になります。外部typeの表示形式をvalidation oracleに使う設計は、Display変更の影響を受けます。mantissaとscaleから直接桁数を計算する代替手法があります。

### 13.9 precision変更時のtest

設定validation、round tie、negative、zero、leading fractional zeros、28桁境界、conversion lossの各ケースを分けます。正常な1234.56789と大きい999999999だけでは、小さい値のdigit policyを固定できません。現行挙動を変えるならmigration noteが必要です。

<a id="numeric-rolling-iterator-zscore"></a>

## 14. rolling_averageのlazy window

rolling_averageは結果Vecを先に作らず、入力Iterに`scan`を重ねた新しいIterを返します。stateはwindow幅、sum、`VecDeque<f64>`です。window件が揃うまではNoneを返し、scanは値をemitしません。揃った後は新値をpushし、長さを超過したらfrontをpopしてsumから引きます。

```mermaid
stateDiagram-v2
    [*] --> Filling: empty deque
    Filling --> Filling: push / len < window
    Filling --> Full: len == window / emit sum/window
    Full --> Full: push, pop front / emit
    Full --> Poisoned: non-finite / clear, sum=NaN
    Poisoned --> Poisoned: finite pushes / sum remains NaN
```

### 14.1 ownership

入力Iterは返されたscan Iterの内部へmoveされます。RollingWindowStateもclosureへmoveされます。callerは返却Iterを進めるまで入力を消費しないlazy semanticsを期待できますが、Iter実装のscanがどの時点でstepするかはV13のstate machineに接続します。

### 14.2 walkthrough 63: window 3, `[1,2,3,4]`
<!-- walkthrough -->

1でdequeは[1]、sumは1でemitなしです。2で[1, 2]、sumは3でemitなしです。3で[1, 2, 3]、sumは6となり、2をemitします。4をpushすると長さ4になるため1をpopし、sumは9となり、3をemitします。結果は[2, 3]です。

### 14.3 walkthrough 64: window 1
<!-- walkthrough -->

各値をpushした時点でlen==1となり、値自身を平均としてemitします。次の値では一時的にlenが2になり、前値をpopして新値をemitします。identity streamに近いですが、f64 arithmeticを通ります。

### 14.4 walkthrough 65: window 0
<!-- walkthrough -->

関数冒頭で`Iter::empty()`を返し、入力valuesをscanへ接続しません。入力Iterをconsumeしないままdropします。ABI checked wrapperはnegative windowをNumericInvalidInputとしますが、0は成功扱いのempty outputとなります。

### 14.5 walkthrough 66: 入力がwindowより短い
<!-- walkthrough -->

window 3、入力[1, 2]では2回ともNoneとなり、EOFでempty resultになります。InsufficientData errorではありません。入力がemptyの場合、windowより短い場合、windowが0の場合のいずれも、同じemptyという外形に縮約されます。

### 14.6 memory effect

window>0なら、scanを実際に進める前に`window * size_of<f64>`をrecord_mem_copyします。VecDeque::with_capacity(window)はstate constructor内で確保しますが、allocatorのcapacity round-upやdeque metadataはcountしません。巨大なwindowでは`window.saturating_mul(8)`がusize maxへ飽和する一方、実際のallocationはpanic/abortし得ます。

### 14.7 walkthrough 67: lazyだがeffectは即時
<!-- walkthrough -->

rolling_averageを作り、返却Iterを一度もnextしなくても、window>0ならnumeric TLS mem effectが立ちます。effectはoutput生成件数ではなく、window state準備の観測です。

## 15. NaN後stateとz_score

RollingWindowState::pushは非有限値を特別扱いします。dequeをclearし、sumをNaNにし、Some(NaN)を即emitします。Infinityも同じbranchに入るため出力はNaNとなり、入力のInfinityをそのまま返しません。

```rust
if !value.is_finite() {
    self.values.clear();
    self.sum = f64::NAN;
    return Some(f64::NAN);
}
```

その後の有限値ではdequeへpushして`sum += value`を行いますが、NaN + finiteはNaNです。dequeは再びwindow件に達し、その後もNaN平均をemitします。sumを0にresetしないため、非有限値はabsorbing stateになります。module commentでも「その後の平均値もNaN」と明記しています。

### 15.1 walkthrough 68: window3, `[1,NaN,2,3,4]`
<!-- walkthrough -->

1はfillです。NaNでdequeをclearし、sumをNaNにしてNaNを即emitします。2と3はfillされ、emitなしです。4でlenが3になりますが、sumはNaNなのでNaNをemitします。結果は[NaN, NaN]です。非有限値の直後に、window件を待つ前のNaNが1件出る点も重要です。

### 15.2 walkthrough 69: Infinity
<!-- walkthrough -->

入力が+InfinityでもoutputはNaNになります。source valueの符号やInfinity identityは失われます。data quality diagnosticはありません。利用者が欠損位置を必要とするなら、index付きResult streamなど別APIが必要です。

### 15.3 reset policyの代替

非有限値でwindowだけをresetし、sum=0へ戻して次の完全windowからfinite平均を再開する設計もあり得ます。現行はNaNを後続全体へ伝播するfail-sticky policyです。どちらが正しいかはstream domainによるため、変更はtestとAPI名を伴います。

`z_score(value,mean,stddev)`はstateを持ちません。stddev<=0または非有限ならNone、delta=value-meanが非有限ならNone、scoreが非有限ならNone、そうでなければSomeを返します。入力value/mean自身を先にfinite checkせずdelta結果で判定します。

### 15.4 walkthrough 70: normal z-score
<!-- walkthrough -->

value 50、mean 40、stddev 5なら、deltaは10、scoreは2となり、Some(2)を返します。unit/ABI testでこの挙動を固定しています。

### 15.5 walkthrough 71: stddev 0
<!-- walkthrough -->

最初のconditionでNoneになります。divisionは行いません。checked ABIではstatus success、has_value 0であり、computation errorではありません。

### 15.6 walkthrough 72: negative stddev
<!-- walkthrough -->

-5もNoneになります。absolute valueには直しません。標準偏差のdomain violationをOption absenceへ写します。

### 15.7 walkthrough 73: infinite value and mean
<!-- walkthrough -->

value と mean がともに +Infinity、stddev が 1 なら、delta は NaN となり、結果は None になります。Infinity 同士が相殺して 0 になるとは扱いません。

### 15.8 walkthrough 74: tiny stddev
<!-- walkthrough -->

正かつ finite であっても、大きな delta を非常に小さい stddev で割ると Infinity になり、最終の finite check で None になります。入力 validation と計算後 validation を二段で持ちます。

## 16. numeric TLS effectの意味

numeric effect module は thread-local な `Cell<EffectSet>` を 1 つ持ちます。現行で記録するのは memory copy/allocation 相当だけです。bytes が 0 なら何もしません。正なら mem bit と mem_bytes を更新します。take は値を返したうえで PURE へ reset します。

```mermaid
sequenceDiagram
    participant N as numeric operation
    participant T as thread-local EffectSet
    participant C as collector
    N->>T: record_mem_copy(bytes)
    N->>T: record_mem_copy(bytes2)
    C->>T: take_recorded_effects()
    T-->>C: accumulated snapshot
    T->>T: reset PURE
```

### 16.1 walkthrough 75: percentile allocation
<!-- walkthrough -->

f64 を 5 件 collect すると、40 bytes 相当を記録します。Vec の capacity が 8 へ round up されて 64 bytes 確保しても、metric は 40 になり得ます。sort の stack/temporary allocation も反映しません。

### 16.2 walkthrough 76: quantiles二配列
<!-- walkthrough -->

sample 5 件で 40、point 3 件で 24 を順に記録し、snapshot は少なくとも 64 を示します。同じ thread で直前の別 numeric operation の記録を take していなければ、その値も合算されます。operation 別の metric ではありません。

### 16.3 walkthrough 77: invalid point
<!-- walkthrough -->

quantiles は sample を collect/validate/sort して mem effect を記録した後、point が empty または non-finite であれば error になります。失敗しても sample の memory effect は残ります。effect は成功 output の証拠ではありません。

### 16.4 walkthrough 78: destructive take
<!-- walkthrough -->

1 回目の take が mem=true / bytes 64 なら、操作を挟まない 2 回目は PURE になります。logger と test assertion が別々に take すると、後者は空を見ることになります。consumer ownership は 1 つに決めます。

### 16.5 cross-thread

worker thread で percentile を実行して main thread で take しても、main の slot しか見ません。global allocator の観測ではありません。parallel statistics を導入するなら、各 thread snapshot の merge protocol が必要です。

### 16.6 saturating byte count

record 側の EffectSet が saturating かどうかは prelude implementation に依存しますが、caller は `len.saturating_mul(size)` を渡します。overflow して wrap しない一方、飽和した事実は flag で示しません。巨大な論理 window では、正確な byte 数ではなく上限値になります。

<a id="numeric-advanced-statistics-model"></a>

## 17. quantilesの二つのsortとMap key

advanced `quantiles` は、basic percentile を単に複数回呼ぶわけではありません。sample を一度 collect / finite 検査 / sort し、query points も collect / finite 検査 / sort します。その後、各 point を 0..1 へ clamp し、sorted sample 上で補間して persistent Map へ insert します。sample の sort を共有するため、複数 point では効率的です。

```mermaid
flowchart TD
    VS["values Iter"] --> SV["sample Vec"]
    SV --> VF{"nonempty + finite?"}
    VF --> SS["total_cmp sort"]
    PS["points List"] --> PV["point Vec"]
    PV --> PF{"nonempty + finite?"}
    PF --> PSO["total_cmp sort"]
    SS --> LOOP["for point"]
    PSO --> LOOP
    LOOP --> CL["clamp 0..1"]
    CL --> PI["percentile_from_sorted"]
    PI --> MAP["Map<OrderedFloat,f64>"]
```

### 17.1 sample validation

empty は InsufficientData、NaN/Infinity は NumericalInstability で、sample value と context code を付けます。basic percentile が sample の NaN を許容する点とは異なります。mem effect は finite 検査の後に記録するため、非有限値による早期 error の場合は sample Vec を実際には作っていても effect を記録しません。観測位置と allocation 時点に差があります。

### 17.2 walkthrough 79: sample empty
<!-- walkthrough -->

points が有効でも、sample collect の直後に InsufficientData になります。points はまだ collect しません。error code は context override の `math.statistics.quantiles` になります。

### 17.3 walkthrough 80: sample NaN
<!-- walkthrough -->

NaN を見つけると NumericalInstability となり、with_value で NaN を保持します。Diagnostic 変換時は JSON number にできないため、文字列 `NaN` にします。sample 全体の index は保持しません。

### 17.4 point validation

sample を sort した後に points を collect します。empty points は InvalidParameter、non-finite point も InvalidParameter ですが、with_value を付けません。message に値を埋めるだけで、structured な sample_value metadata はありません。

### 17.5 walkthrough 81: empty points
<!-- walkthrough -->

sample が有効なら、sample の sort と mem effect の記録を終えた後、point が empty のため error になります。計算結果はありませんが、観測副作用は残ります。

### 17.6 walkthrough 82: point Infinity
<!-- walkthrough -->

finite check で InvalidParameter になります。basic percentile なら parameter の Infinity は NaN でないため clamp で 1 となり、最大値を返し得ます。advanced API は strict です。

### 17.7 clampとkey縮約

finite だが範囲外の point は拒否せず clamp します。Map key には元の point ではなく clamped value を使います。複数の異なる入力が同じ key へ写り、後の insert が前の値を置き換えます。result length は points length と一致しない場合があります。

### 17.8 walkthrough 83: points `[-1,0]`
<!-- walkthrough -->

sort 後は [-1,0] となり、どちらも 0 へ clamp されます。最小値を 2 度計算し、同じ OrderedFloat(0) へ insert するため、Map には 1 件だけ残ります。元の query -1 の存在は output から失われます。

### 17.9 walkthrough 84: duplicate 0.5
<!-- walkthrough -->

[0.5,0.5] も 1 つの key へ縮約されます。List entries facade も Map を展開するため 1 件になります。この API は multiset query response ではなく、point→value の map です。

### 17.10 walkthrough 85: sorted output
<!-- walkthrough -->

points が [0.75,0.5] でも sort して Map へ入れ、entries は Map key の昇順で [0.5,0.75] になります。入力順は保持しません。checked ABI の tuple iterator もこの順序を引き継ぎます。

## 18. percentile algorithmの共有と差

`statistics.rs` の private `percentile_from_sorted` は、basic percentile と同じ rank `(n-1)*p`、lower/upper、linear interpolation を f64 専用で実装しています。code を直接共有せず、generic 版と f64 版が 2 箇所にあります。これは policy 変更時の drift risk になります。

```rust
let steps = (samples.len() - 1) as f64;
let rank = percentile * steps;
let lower = rank.floor();
let upper = rank.ceil();
let weight = rank - lower;
lower_value + (upper_value - lower_value) * weight
```

### 18.1 walkthrough 86: five samples p=.25
<!-- walkthrough -->

sorted の [10,20,30,40,50] では steps が 4、rank が 1、lower=upper=1 となるため、結果は 20 になります。補間はしません。

### 18.2 walkthrough 87: four samples p=.75
<!-- walkthrough -->

[10,20,30,40]では、stepsが3、rankが2.25となり、30と40をweight .25で補間して32.5になります。この結果はunit testで固定されています。

### 18.3 walkthrough 88: singleton + multiple points
<!-- walkthrough -->

sampleが[7]、pointsが[0,.5,1]なら、private helperは毎回7を返し、Mapは3つのentryとなります。basic percentileもparameterがNaNでない限り、singletonをそのまま返します。

### 18.4 subtraction overflow

f64でlower=-max、upper=+maxなら、`upper-lower`がInfinityになり、weightが0でないと結果もInfinityになり得ます。入力はすべてfiniteなので入口のvalidationを通ります。resultのfinite検査はありません。advanced APIがfinite inputを要求しても、finite outputを保証するとは限りません。

### 18.5 walkthrough 89: symmetric extreme endpoints
<!-- walkthrough -->

[-1e308,1e308]に対するp=.5では、spanがInfinityとなり、Infinity*.5にlowerを足してもInfinityまたはNaNになり得ます。数学的なmedianである0を得られません。安定な補間式やscale変換が必要なcaseです。

### 18.6 duplicationの変更ガイド

generic percentileとadvanced helperを統合するなら、sampleのfinite validation、Option/Result、effect記録、type conversion、clamp policyを分離します。単にgeneric functionを呼ぶとpointごとに再collect/sortして性能が悪化します。sorted slice helperを共通化するのが候補ですが、Tの補間weight変換の失敗も表現する必要があります。

## 19. correlationのraw sums

Pearson相関係数は二系列が同じ方向へ変化する強さを-1から1で表します。現行の`correlation`はxとyのiteratorをlockstepで進め、count、sum_x、sum_y、sum_xx、sum_yy、sum_xyの6つのstateを集めます。全量Vecは作りませんが、平均中心化を逐次更新するalgorithmではなくraw sum formulaを使います。

```mermaid
flowchart LR
    X["x.next"] --> Z{"y.next"}
    Z -->|both Some| V["finite check"]
    Z -->|both None| E["finish"]
    Z -->|one None| L["length mismatch"]
    V --> S["Σx, Σy, Σx², Σy², Σxy"]
    S --> X
    E --> C["cov / sqrt(varx*vary)"]
```

一組ごとに両値がfiniteか確認します。片方が先にEOFならInvalidParameter、2件未満ならInsufficientDataです。集計後、`E[xy]-E[x]E[y]`でcovariance、`E[x²]-E[x]²`で各varianceを計算します。varianceが0以下ならInvalidParameter、分母が0または非有限ならNumericalInstabilityとなり、最後にcorrを-1..1へclampします。

### 19.1 walkthrough 90: 完全な正相関
<!-- walkthrough -->

x=[1,2,3]、y=[2,4,6]の場合、各合計はsum x=6、y=12、xx=14、yy=56、xy=28です。さらにmean x=2、y=4、cov=28/3-8=4/3、var x=14/3-4=2/3、var y=56/3-16=8/3となります。分母はsqrt(16/9)=4/3なので、corr=1です。

### 19.2 walkthrough 91: 完全な負相関
<!-- walkthrough -->

x=[1,2,3]、y=[6,4,2]ならcovが負、varianceは正、corr=-1となります。clampはfloating errorで-1を少し下回る値を境界へ戻す役割も持ちます。

### 19.3 walkthrough 92: 長さ不一致
<!-- walkthrough -->

x=[1,2]、y=[3]では1組を集計した後、xがSome(2)、yがNoneとなってInvalidParameterになります。countやpartial sumsはerrorへ入らず破棄されます。どちらが長いかもmessageでは区別しません。

### 19.4 walkthrough 93: empty pair
<!-- walkthrough -->

両方が最初からNoneなら、loop終了後にcountが0となり、InsufficientDataになります。長さは一致しているのでInvalidParameterではありません。

### 19.5 walkthrough 94: singleton pair
<!-- walkthrough -->

その1組がfiniteでも、countが1のためInsufficientDataになります。variance zeroの検査へは進みません。

### 19.6 walkthrough 95: constant x
<!-- walkthrough -->

x=[1,1,1]、y=[1,2,3]ではvar_x=0となり、InvalidParameter `correlation variance must be positive`になります。NumericalInstabilityではありません。constant seriesには相関係数が定義できないというdomain validationです。

### 19.7 non-finite sample

NaN/Infinityを見つけるとNumericalInstabilityとなり、最初に非有限だった方をwith_valueへ入れます。x/yのどちらか、index、相手値は保存しません。両方非有限ならxを選びます。

### 19.8 walkthrough 96: yだけInfinity
<!-- walkthrough -->

xがfiniteでyが+Infinityなら、Infinityを文字列化してsample_valueに設定し、診断へ出します。partial sumへ加える前に返るためstateは汚染しません。

### 19.9 cancellation

raw sum formulaは値が大きく分散が小さいと、2つの近い巨大値を引いて精度を失います。varが負の小値や0になればInvalidParameterになり、NaNなら`var <= 0`がfalseのまま分母計算へ進んで、後段の非finite checkでNumericalInstabilityとなります。Welford mean/varianceとadvanced correlationでは安定性戦略が違います。

### 19.10 walkthrough 97: large offset
<!-- walkthrough -->

x=1e16付近に1ずつ差がある列ではf64自身が隣接整数を区別できず、sum_xx/nとmean²が同値または逆転し得ます。数学的にvariationがあってもconstant/unstable errorになる可能性があります。入力がfiniteであるだけでは精度保証になりません。

### 19.11 result finiteの穴

denomはfiniteを検査しますが、covariance自体のfinite検査はありません。covがInfinityでdenomがfiniteならcorrはInfinityとなり、`clamp(-1,1)`が1へ写し得ます。NaNだけは最後に拒否します。overflow由来のInfinityが「完全相関」へ縮約される可能性をproperty testで確認する価値があります。

## 20. linear regressionとLinearModel

単回帰はpoint iteratorから同じ6つのraw sumを集め、`y = slope*x + intercept`を作ります。返却される`LinearModel`は3つのf64だけを持つCopy値で、predictは`mul_add`を使います。mul_addは可能なら乗算と加算を1回の丸めで行い、単純な`a*b+c`より予測誤差を抑え得ます。

```mermaid
flowchart TD
    P["(x,y) stream"] --> S["raw sums + count"]
    S --> D["denominator = nΣx²-(Σx)²"]
    D --> Q{"== 0?"}
    Q -->|yes| VE["vertical / InvalidParameter"]
    Q -->|no| SL["slope = numerator/denominator"]
    SL --> IN["intercept = (Σy-slopeΣx)/n"]
    IN --> R["r² from normalized numerator"]
    R --> M["LinearModel"]
```

### 20.1 walkthrough 98: y=2x+1
<!-- walkthrough -->

points (1,3), (2,5), (3,7)からslope=2、intercept=1、r_squared=1を返します。`predict(4)`は2.mul_add(4,1)=9です。checked ABI testも同じ所有payloadを検査します。

### 20.2 walkthrough 99: two points
<!-- walkthrough -->

xが異なる二点なら直線を一意に引け、count>=2を満たします。noiseを評価する自由度はなくてもAPIは成功します。r_squaredは通常1になります。

### 20.3 walkthrough 100: one point
<!-- walkthrough -->

countが1のためInsufficientDataになります。slope計算へは進みません。point payloadが正しくdecodeできた事実と統計的十分性を分けます。

### 20.4 walkthrough 101: vertical points
<!-- walkthrough -->

(1,2), (1,4)ではdenominator=0となり、InvalidParameter `cannot fit a vertical line`になります。一般的なleast squaresでx varianceが0のcaseです。

### 20.5 exact zero comparison

denominatorは`== 0.0`だけを検査します。非常に小さい正負の値は通過し、巨大なslopeや非finiteな結果を後段で弾きます。condition numberやtoleranceは持ちません。near-verticalなdatasetでは、finiteであっても無意味なmodelを返す可能性があります。

### 20.6 walkthrough 102: near vertical
<!-- walkthrough -->

xの差がmachine precisionぎりぎりであれば、denominatorは小さい非zeroになります。slopeがfiniteなら成功し、errorにはなりません。r_squaredが高くても、parameter推定が安定しているとは限りません。

### 20.7 constant y

yが一定でもx varianceが正なら、slopeを0、interceptを定数として返せます。r用の分母はy varianceが0のためzeroになり、rを0としてr_squaredも0にします。完全に予測できる定数modelをr²=0とするのは、一般的な定義でも扱いが分かれる境界です。

### 20.8 walkthrough 103: constant y
<!-- walkthrough -->

(1,5),(2,5),(3,5)ではslopeは0、interceptは5になります。denom_r=0のためr=0となり、r_squaredも0になります。predictは常に5でresidualがzeroでも、r²は0です。sourceが選んだzero-variance policyを明記します。

### 20.9 r_squaredのpostcondition

field commentには0..=1と記載されています。rはdenom_rがzeroなら0とし、それ以外はnumerator/denom_rをclampします。しかしdenom_rがNaNの場合、zero comparisonがfalseになり、rもNaN、clamp後もNaNとなるため、r_squaredがNaNになり得ます。slopeとinterceptはfinite検査をしますが、r_squaredは検査しません。commentのpostconditionは、すべてのoverflow pathで強制されているわけではありません。

### 20.10 walkthrough 104: overflowed sums
<!-- walkthrough -->

各xやyがfiniteでも、x*xやy*yがInfinityになり得ます。denominatorやslopeがNaNならslope finite checkでerrorになる場合が多いものの、すべての組合せでr²がfiniteであると保証されるかを確認するには、別途property/oracleが必要です。

## 21. numerical stabilityの保証境界

数値安定性とは、入力の小さな表現誤差や丸めが出力を不必要に大きく変えないようalgorithmを組む性質です。本moduleは一様な戦略を持ちません。mean/varianceは逐次差分、correlation/regressionはraw sums、percentileはsort後の差分補間、rolling averageはrunning sum、financeはDecimalを使います。

| algorithm | 安定化 | 残るrisk |
| --- | --- | --- |
| mean | Welford型更新 | non-finite、count変換、extreme delta |
| variance | Welford M2 | Decimal division、NaN、count overflow |
| percentile | sort | endpoint subtraction overflow |
| rolling average | add/remove running sum | long-run drift、NaN absorbing |
| correlation | なし（raw sums） | catastrophic cancellation、product overflow |
| regression | なし（raw sums） | near-singular、r² NaN |
| Decimal finance | base-10 representation | fixed 28 digits、operator overflow、domain不足 |

### 21.1 finite inputとfinite output

finite validationは必要条件であって十分条件ではありません。乗算・加算・減算がoverflowすれば中間値は非有限になります。resultを検査するfunctionと検査しないfunctionがあります。API documentでは「finite input required」と「finite result guaranteed」を区別します。

### 21.2 one-passの意味

streamingはmemoryを抑えますが、algorithmの再中心化や二回走査を使えません。correlationをstable online covarianceへ変える選択肢があります。反対に、二回走査でmeanを先に求めるには、再利用可能なcollectionかiterator clone semanticsが必要になります。

### 21.3 compensated summation

rolling sumやfinance totalへKahan/Neumaier補償を導入する案があります。ただしDecimalは、binary float向けの補償とは性質が異なります。型ごとの誤差modelを理解せずに、genericな「精度改善」を加えません。

### 21.4 error classification

constant varianceはInvalidParameter、NaN inputはNumericalInstability、sample不足はInsufficientDataに分類します。overflow resultをどのkindにするかは、現行branchでは一貫して明示していません。将来checked arithmeticを入れるなら、NumericErrorとの統合も検討します。

### 21.5 walkthrough 105: 同じNaN、違う外形
<!-- walkthrough -->

basic meanはSome(NaN)、basic percentileはsample位置次第でSome(NaN)、advanced quantilesはStatisticsError、rolling averageはNaN stream、z_scoreはNoneとなります。同じ非有限値が五つのerror channelへ分かれます。統一する変更は広い互換性影響を持ちます。

<a id="numeric-histogram-bucket-policy"></a>

## 22. HistogramBucketの区間規則

HistogramBucketはlabel、min、maxを所有します。constructorは値を保存するだけで検証しません。min/maxがfiniteであること、min<maxであること、順序、重複は、`histogram`呼出時の`validate_buckets`で初めて検査します。型を作れたことと、有効なbucket setであることは区別します。

区間は通常`[min,max)`、最後のbucketだけ`[min,max]`です。shared boundaryは後ろのbucketへ入ります。全範囲の最大値を取りこぼさないよう、最後のbucketだけinclusiveにします。

```mermaid
flowchart LR
    B1["low [0,10)"] --> B2["mid [10,20)"]
    B2 --> B3["high [20,30]"]
    X10["10"] --> B2
    X20["20"] --> B3
    X30["30"] --> B3
```

### 22.1 walkthrough 106: shared boundary 10
<!-- walkthrough -->

low[0,10)、high[10,20]の構成でvalueが10のとき、lowでは`value < max`がfalse、highでは`value >= min`がtrueになるためhighへ入ります。unit testでも10はhigh countへ加わります。

### 22.2 walkthrough 107: final max 20
<!-- walkthrough -->

最後のbucketだけinclusive_max=trueなので20を含みます。bucketが一つならその一つが両端inclusive `[min,max]`になります。

### 22.3 walkthrough 108: global min
<!-- walkthrough -->

value0は最初のminを含みます。-0.0と0.0は比較上等しいので同じbucketへ入ります。range duplicate検査のto_bitsとは比較軸が違います。

### 22.4 state

HistogramBucketStateはbucketをownし、u64のcountとOption<f64>のsumを持ちます。empty bucketはcountが0、sumがNoneとなり、sumが0の状態と区別できます。recordはcountをsaturating_addし、sumはNoneを0としてvalueを加えます。

### 22.5 walkthrough 109: emptyとzero sum
<!-- walkthrough -->

値がないbucketはNoneになります。1と-1が入ったbucketはSome(0)になります。集計consumerは`unwrap_or(0)`だけで両者を同一視しません。

### 22.6 walkthrough 110: count saturation
<!-- walkthrough -->

countがu64::MAXに達していると、次のrecordでもMAXを保ちますが、sumは加算を続けます。現実的には到達困難でも、countとsumが対応しないstateを型が許します。飽和flagはありません。

## 23. validate_bucketsとgap/overlap

validationは入力順を正準順とみなし、自動sortしません。`last_max`を負のInfinityから始め、各bucketについてfiniteであること、min<max、前bucketとのoverlap、label duplicate、exact bit range duplicateを調べます。隣接やgapは許容します。

```mermaid
flowchart TD
    B["next bucket"] --> F{"finite bounds?"}
    F -->|no| E2["H-02"]
    F -->|yes| O{"min < max?"}
    O -->|no| E2
    O -->|yes| P{"min < last_max?"}
    P -->|yes| E3["H-03 overlap"]
    P -->|no| L{"label new?"}
    L -->|no| E4["H-04 duplicate"]
    L -->|yes| R{"range bits new?"}
    R -->|no| E4
    R -->|yes| N["last_max=max"]
```

### 23.1 walkthrough 111: empty bucket list
<!-- walkthrough -->

validateへ進む前にH-01（InvalidParameter、context code `data.stats.invalid_bucket`）になります。sample iteratorはconsumeしません。

### 23.2 walkthrough 112: non-finite bound
<!-- walkthrough -->

min が NaN または max が Infinity の場合は H-02 となります。bucket の index と label を metadata へ入れ、NaN との比較で min < max が false になる前に finite 専用の message を返します。

### 23.3 walkthrough 113: reversed bound
<!-- walkthrough -->

min が 10、max が 0 の場合は H-02 となります。constructor では作成できますが、histogram で拒否されます。zero-width（min == max）も同じ rule です。

### 23.4 walkthrough 114: overlap
<!-- walkthrough -->

[0, 5] の次が [4, 10] の場合、4 < last_max（5）となるため H-03 です。後続 bucket の index と label は示しますが、前の bucket の label は metadata に入れません。message には previous max を含みます。

### 23.5 walkthrough 115: unsorted
<!-- walkthrough -->

[10, 20] の次に [0, 5] を置くと 0 < 20 となるため、overlap の message になります。実際の区間同士は重なりませんが、入力順が昇順ではありません。error kind と rule は unsorted 専用ではなく、H-03 へ縮約されます。

### 23.6 walkthrough 116: gap
<!-- walkthrough -->

[0, 5] と [10, 20] の場合は 10 < 5 が false となるため、validation は成功します。値 7 が来たときに H-06（out-of-range）となります。gap 自体を設定 error として早期に拒否しません。

### 23.7 walkthrough 117: duplicate label
<!-- walkthrough -->

range が異なっていても label が同じであれば H-04 となります。label は trim や case normalize を行わず、String 完全一致の HashSet で管理するため、`low` と `LOW` は別物として扱われます。empty label も禁止しません。

### 23.8 walkthrough 118: duplicate range
<!-- walkthrough -->

同じ min/max の bit pair は H-04 ですが、通常は 2 つ目が `min < last_max` により先に H-03 となるため、range duplicate の branch には到達しにくいです。validation の順序によって表面化する rule が決まります。隣接する zero 幅は H-02 です。

### 23.9 bit identity

range_set は `to_bits` の pair を使います。+0.0 と -0.0 は数値比較では等しいものの、bit 表現は異なります。しかし、重なりと順序の検査が先に走るため、bit identity の差が実際に duplicate の許容へつながるかどうかは bucket 配置全体に依存します。これは、Hash/Eq を避けて f64 の範囲を追跡するための実装上の選択です。

## 24. histogram集計・partial failure・diagnostic

bucket validation の後、各 bucket を state へ変換し、sample を 1 件ずつ全 state に対して線形探索します。bucket 数が B であれば、各 sample は O(B)、全体で O(NB) です。あらかじめ bucket が整列済みであっても binary search は使いません。bucket 数が少ないことを前提とした、単純で明瞭な実装です。

### 24.1 walkthrough 119: 正常集計
<!-- walkthrough -->

low [0, 10)、high [10, 20] へ 1.5, 2.5, 15, 19.5, 10 を入れます。結果は low が count 2・sum 4、high が count 3・sum 44.5 となります。返される List は bucket の入力順を保ちます。

### 24.2 walkthrough 120: non-finite sample
<!-- walkthrough -->

途中で NaN または Infinity を検出すると、H-05（NumericalInstability）となります。該当の value を metadata へ入れ、それ以前の sample で更新済みの state は返さずに drop します。外部 state を更新しない transactional な result ですが、それまでの計算 cost は戻りません。

### 24.3 walkthrough 121: gapへ落ちる
<!-- walkthrough -->

gap にあたる 7 は全 bucket で contains が false となり、H-06（InvalidParameter）、context code `math.statistics.out_of_range` となります。どの 2 つの bucket 間の gap かは metadata に入らず、sample value だけを持ちます。

### 24.4 walkthrough 122: sample empty
<!-- walkthrough -->

bucket states をすべて作成した後、loop count が 0 のため H-07（InsufficientData）となります。valid な bucket configuration だけを検査する API として histogram を呼ぶことはできず、最低 1 つの sample が必要です。

### 24.5 sample_count

usize の count は `+=1` で更新され、checked でも saturating でもありません。bucket count は u64 の saturating であるため、32/64-bit 環境や極端な stream では 2 つの count policy に差異が生じます。sample_count は empty 判定にしか使わないため、bool の `seen_any` で十分という代替案もあります。

### 24.6 error外形

histogram だけは `Result<List<State>, GuardDiagnostic>` を直接返します。quantiles/correlation/regression は StatisticsError を返し、caller が Diagnostic へ変換できます。histogram_error_to_diagnostic が変換を固定してしまうため、programmatic な error kind を後から match しにくいです。frontend manifest も histogram の error を Diagnostic、他を StatisticsError として登録します。

### 24.7 walkthrough 123: 同じInvalidParameterの二API
<!-- walkthrough -->

correlation の length mismatch は StatisticsErrorKind を直接 match できます。一方、histogram の overlap はすでに GuardDiagnostic になっているため、code や rule の metadata を読み取ります。このように、API consumer の error handling style が異なります。

### 24.8 data quality tags

histogram 自身は column/aggregation/audit_id を付与しませんが、StatisticsError はそれらを保持できます。上位の data pipeline が error を作り直すか、builder tags を渡す拡張が必要になります。現行の helper は error を consume して Diagnostic へ変換するだけで、追加の context parameter を取りません。

<a id="numeric-finance-currency-discount"></a>

## 25. CurrencyCodeと四通貨table

金融計算は `decimal` feature が有効な場合にのみ compile されます。module 先頭の `#![cfg(feature = "decimal")]` により、numeric feature が有効であれば間接的に含まれますが、decimal なしの構成では file 全体が除外されます。金融 API が「数値 feature の常設機能」ではないことを最初に明確にしておきます。

`CurrencyCode` は String を own し、constructor で ASCII uppercase へ変換します。validation 済みの ISO 4217 型ではありません。長さ、文字種、存在、有効期間、minor unit 改訂は constructor で検査しません。lookup 時に static table と照合して初めて supported/unsupported が分かります。

```mermaid
flowchart LR
    I["input code"] --> U["to_ascii_uppercase"]
    U --> C["CurrencyCode owns String"]
    C --> L["linear lookup in Lazy Vec"]
    L -->|USD/EUR/GBP| S2["scale 2"]
    L -->|JPY| S0["scale 0"]
    L -->|other| E["UnsupportedCurrency"]
```

table は once_cell の `Lazy<Vec<CurrencySpec>>` で定義され、初回 access 時に 4 つの entry を heap 上に作成します。USD、EUR、GBP は scale 2、JPY は scale 0 です。static slice ではなく Vec を選ぶ理由は source に明記されていません。lookup では `eq_ignore_ascii_case` を使いますが、CurrencyCode 自体がすでに ASCII uppercase であるため、二重に case 差を吸収しています。

### 25.1 walkthrough 124: lowercase USD
<!-- walkthrough -->

`CurrencyCode::new("usd")` は `USD` を own し、lookup で scale 2 を得ます。元の大文字・小文字の区別は診断や表示には残りません。正規化後の identity が正準となります。

### 25.2 walkthrough 125: mixed-case JPY
<!-- walkthrough -->

`jPy` も同様に JPY、scale 0 となります。通貨 amount の fraction は、currency_add の結果で nearest-even の整数へ丸められます。

### 25.3 walkthrough 126: unknown `ZZZ`
<!-- walkthrough -->

CurrencyCode の構築は成功します。currency_add の lookup で None となり、NumericError::UnsupportedCurrency として currency_code ZZZ を metadata へ入れます。error code の default は `math.precision.unsupported_currency` であり、finance 専用の prefix ではありません。

### 25.4 walkthrough 127: empty code
<!-- walkthrough -->

empty StringもCurrencyCodeになり、lookupの失敗でunsupportedとなります。invalid formatとunknown codeは区別しません。三文字でない、数字を含む、空といったケースは、同じerror kindへ縮約されます。

### 25.5 walkthrough 128: non-ASCII
<!-- walkthrough -->

`円`やaccent文字は`to_ascii_uppercase`でも変わらず保持され、lookupに失敗します。ASCII以外をconstructorで拒否しません。error metadataは入力文字列をそのまま保持するため、log sinkのencoding/privacy policyに関係します。

### 25.6 currency tableの保証範囲

scaleはminor unitの桁数のみであり、通貨記号、locale formatting、cash rounding、歴史的変更、暗号資産、各国税規則は持ちません。JPYのscale 0はすべての円取引を整数にするpolicyであり、計算中のfraction保持と決済時の丸めを区別しません。domain libraryとして拡張するなら、effective dateとrounding strategyもspecに必要になります。

### 25.7 table変更ガイド

通貨の追加はentryを1行足すだけで動きますが、それで十分とは限りません。scale、code validation、rounding rule、frontend surface、serialization、diagnostic testを確認します。Lazy Vecの重複codeを検査するstartup pathはないため、同じcodeを2件追加すると先頭が暗黙に優先されます。

## 26. currency_addとcompound_interest

`currency_add(a,b,currency)`は通貨をlookupし、Decimal加算を行った後、tableのscaleへMidpointNearestEvenで丸めます。入力a/bを先にそれぞれ丸めることはせず、「各金額は既に通貨scaleへ正規化済み」という前提も検査しません。

```mermaid
flowchart LR
    A["Decimal a"] --> PLUS["a + b"]
    B["Decimal b"] --> PLUS
    C["CurrencyCode"] --> LOOK["lookup scale"]
    LOOK --> ROUND["MidpointNearestEven"]
    PLUS --> ROUND
    ROUND --> O["Result<Decimal>"]
```

### 26.1 walkthrough 129: testのUSD加算
<!-- walkthrough -->

a=12.345、b=50.05の合計は62.395になります。scale 2へnearest-evenで丸めると62.40となり、normalizeしないままDecimal resultを返します。unit testは`Decimal::new(6240,2)`との数値等価を確認します。

### 26.2 walkthrough 130: 各operand丸めとの差
<!-- walkthrough -->

a=0.005、b=0.005をUSDで加算します。合計の0.010を丸めれば0.01になりますが、各operandをnearest-evenで0.00に丸めてから足せば0.00になります。現行実装はsum-then-roundであるため、invoice lineごとに丸めるdomainとは結果が異なります。

### 26.3 walkthrough 131: JPY fraction
<!-- walkthrough -->

a=100.5、b=0ならnearest-evenで100、a=101.5なら102となります。0.5を常に切り上げるわけではありません。business ruleがhalf-upであれば、現行APIは適合しません。

### 26.4 Decimal addition overflow

戻り型はResultですが、error branchはunsupported currencyだけです。`a+b`がrust_decimalの範囲を超えた際にoperatorがpanicする可能性をcatchし、NumericErrorへ変換するcodeはありません。Resultという外形から、すべての算術失敗がErrになると見なすことはできません。checked ABI consumerも現在finance APIを公開していません。

### 26.5 walkthrough 132: maximum付近
<!-- walkthrough -->

Decimal最大値付近の2値の加算は、table lookupの後にoperatorへ進みます。overflowでpanicが発生すればprocess/unwind境界へ出ます。currency scale metadataを付けたPrecisionOverflowにはなりません。必要ならchecked_addを使う設計変更が必要です。

`compound_interest`はprincipal*(1+rate)^periodsをDecimalで計算します。rateをf64からDecimalへ一度変換してfactorを作り、privateな`pow_decimal`でperiods回単純乗算します。periodsが0のときだけprincipalをそのまま返します。

### 26.6 walkthrough 133: 5%, 2 periods
<!-- walkthrough -->

principalが1000、rateの0.05をDecimalへ変換するとfactorは1.05になります。pow loopは1→1.05→1.1025と進み、principalを掛けて1102.5を得た後、normalizeして返します。unit testは2桁にroundした後、1102.5と比較します。

### 26.7 walkthrough 134: periods 0
<!-- walkthrough -->

rate変換とfactor作成は先に行われます。その後period0 branchでprincipalを返します。rateがNaNなら、期間0でもconversion errorになります。数学的にはrateを使わないcaseでも入力validationが先行します。

### 26.8 walkthrough 135: rate -1
<!-- walkthrough -->

factorは0になります。periodが0ならprincipal、period>0ならpowが0となり結果も0になります。compound_interestはfactor zeroをerrorにしませんが、NPVではdivision denominatorになるため同じrate -1を拒否します。

### 26.9 walkthrough 136: rate < -1
<!-- walkthrough -->

factorが負になり、periodの偶奇でfuture valueの符号が変わります。domain上は不適切かもしれませんが、validationは行いません。finiteでDecimalへ変換できれば成功経路へ進みます。

### 26.10 walkthrough 137: NaN rate
<!-- walkthrough -->

Decimal::from_f64がNoneを返し、value_reprに`NaN`を持つConversionFailedになります。StatisticsErrorの非有限sampleとは異なり、JSON特殊値encoderを使わず初めから文字列を保持します。

### 26.11 time complexity

pow_decimalはexponentiation by squaringではなくO(periods)のloopです。periodsはu32なので、極端な入力では長時間の計算になります。resource limit、cancellation、effect記録を持たず、乗算overflowもResultへ変換しません。

### 26.12 walkthrough 138: large periods
<!-- walkthrough -->

periodsが数十億であれば、同数のDecimal乗算を要求します。入力型としては合法であり、早期のlimitはありません。途中でoverflowが先に起きるか長時間走り続けるかはfactorに依存します。金融APIのdenial-of-service面です。

## 27. NPV、discount state、overflow境界

net present valueはcashflow iteratorを消費し、index 0は割引なしで加算し、その後はdiscountへfactorを1回ずつ掛けてamount/discountをtotalへ足します。rateをDecimalへ変換し、factor=1+rateがzeroであればInvalidPrecisionで拒否します。

```mermaid
stateDiagram-v2
    [*] --> Start: total=0 discount=1
    Start --> T0: cashflow index 0 / total += amount
    T0 --> TN: index > 0 / discount *= factor
    TN --> TN: total += amount/discount
    T0 --> Done: EOF
    TN --> Done: EOF
```

### 27.1 walkthrough 139: rate 0
<!-- walkthrough -->

factorは1、discountは常に1となり、すべてのcashflowをそのまま合計します。2つの1.00であれば2.00相当をnormalizeして返します。

### 27.2 walkthrough 140: standard sequence
<!-- walkthrough -->

[-1000,400,400,400]、rate 0.1の例です。index 0は-1000となります。index 1はdiscount 1.1で約363.636、index 2は1.21で約330.579、index 3は1.331で約300.526となり、totalはわずかに負になります。unit testは負であることだけをassertし、exact roundingは固定しません。

### 27.3 walkthrough 141: empty cashflows
<!-- walkthrough -->

loopを一度も回らず、total 0をnormalizeして成功します。InsufficientDataにはなりません。rateは先に変換してfactor zeroを検査するため、emptyでもrate -1はerror、rate 0はzero successとなります。

### 27.4 walkthrough 142: rate -1
<!-- walkthrough -->

factorが0になるため、InvalidPrecision `discount factor cannot be zero`を返します。kindはfinance専用ではなくprecision errorであり、value_reprに-1を付けます。この時点ではcashflow iteratorはconsume前です。

### 27.5 walkthrough 143: rate below -1
<!-- walkthrough -->

factorが負でnonzeroなら許容し、discountの符号がperiodごとに反転します。NPVもdomain checkをしません。IRR探索などで数学的に使う余地はありますが、一般的な金融UIなら事前制約が必要です。

### 27.6 discount accumulation

毎期factorを掛けるため、compound_interestのpowを各indexで再計算せずO(n)になります。iterator indexはusize、discountはDecimalです。cashflowが非常に長い場合、index overflowはenumerateの実装に依存し、discountのoverflow/underflowはcheckedではありません。

### 27.7 walkthrough 144: factor 1.1の累積
<!-- walkthrough -->

index 1で1.1、2で1.21、3で1.331となります。各乗算がDecimalのscale/precision制約を受けるため、数学的なexact powerと比べて途中のroundingが蓄積し得ます。最終totalだけを丸めるAPIではありません。

### 27.8 division by tiny discount

rateが-1に近くてもexact -1でなければ、factorは小さい非zeroの値になります。periodが大きくなるとdiscountが非常に小さくなり、amount/discountが巨大化します。factorがzeroかどうかの検査だけではnear-zero instabilityを防ぎません。

### 27.9 walkthrough 145: rate -0.9999
<!-- walkthrough -->

factorは0.0001です。index 2では1e-8相当となり、通常のamountを割ると巨大な現在価値になります。Decimalの範囲を超えればpanic境界へ進み得ます。domain toleranceを持ちません。

### 27.10 transactionとpartial state

total/discountはlocal valueなので、error Resultを返すbranchではpartial resultを公開しません。しかし、算術panicはResult branchを通りません。外部stateは変更しませんが、panic safetyとdomain error reportingは別です。

<a id="numeric-effect-error-diagnostic-surface"></a>

## 28. StatisticsErrorからDiagnosticへ

StatisticsErrorは3つのkind、message、bucket index/label、violated rule、sample value、context code、column、aggregation、audit idをownします。builder methodで必要なfieldを追加し、IntoDiagnosticでruntime domainのGuardDiagnosticへ変換します。

3つのkindはInsufficientData、InvalidParameter、NumericalInstabilityです。default codeは`math.statistics.*`です。context codeがあればそれを優先するため、histogramでは`data.stats.invalid_bucket`やout-of-rangeを、advanced statsでは操作名をcodeにできます。

```mermaid
flowchart LR
    E["StatisticsError"] --> N["numeric.statistics extension"]
    E --> DS["data.stats extension if tags"]
    E --> A["flat audit metadata"]
    E --> C["context_code or kind default"]
    C --> G["GuardDiagnostic runtime/error"]
```

### 28.1 metadata二重化

column/aggregation/audit_idは`numeric.statistics` objectと`data.stats` objectの両方へ入り、auditにも`numeric.statistics.*`と`data.stats.*`で二重投影されます。runtime numeric consumerとdata pipeline consumerが同じerrorを検索できる互換設計です。値が二箇所でずれないよう、1回の変換内でcloneします。

### 28.2 walkthrough 146: histogram rule
<!-- walkthrough -->

overlap bucketでは、kind InvalidParameter、rule H-03、bucket index/label、context code data.stats.invalid_bucketを持ちます。Diagnostic codeにはkindのdefaultではなくcontext codeが使われ、message prefixは常に`math.statistics:`です。そのため、code namespaceと表示prefixが一致しない場合があります。

### 28.3 walkthrough 147: tagged column
<!-- walkthrough -->

columnにlatency_ms、aggregationにhistogram、audit_idにaudit-1234をStatisticsTagsで付けます。extensionsのnumeric/data.statsとaudit metadataの両namespaceへ同じ値が入ります。unit testがこれを固定します。

### 28.4 non-finite JSON

serde_json NumberはNaN/Infinityを表せません。`encode_sample_value`はfiniteならNumber、NaNなら`"NaN"`、正負のInfinityなら対応する文字列へ変換します。schema上、sample_valueはnumberまたはstringのunionになります。

### 28.5 walkthrough 148: -Infinity
<!-- walkthrough -->

sample_valueは文字列`-Infinity`になります。consumerが常にas_f64だけを見ると情報を失います。kind NumericalInstabilityと合わせてparseします。

### 28.6 error source

StatisticsErrorはstd Error source chainを持たず、発生indexも一般fieldとして持ちません。message、context、sampleだけです。algorithm内部のどのpair/indexかを精密に示す拡張にはsample_index/series labelが必要になります。

### 28.7 notesとseverity

Diagnostic severityは常にError、notesはemptyです。修正提案やacceptable rangeをnotesに出しません。UIがkind/context metadataから補足を生成するか、error builderを拡張する必要があります。

## 29. NumericError、precision/finance metadata

NumericErrorはInvalidPrecision、UnsupportedPrecision、ConversionFailed、PrecisionOverflow、UnsupportedCurrencyの5つのkindを持ちます。precision kind/scale/digits/value_repr、context code、currency code/scaleをownします。StatisticsErrorと別型なのは、data sampleの品質と表現・通貨policyを分けるためです。

default codeはすべて`math.precision.*`で、UnsupportedCurrencyも`math.precision.unsupported_currency`となります。Diagnostic message prefixも`math.precision:`です。extensionsは常に`numeric.precision`を作り、currency fieldがあれば`numeric.finance`も作ります。

### 29.1 walkthrough 149: invalid decimal config
<!-- walkthrough -->

scale 12、precision 8ならInvalidPrecisionになります。precision extensionへerror_kind、precision_kind decimal、scale 12、precision 8を入れます。codeはmath.precision.invalid_precisionです。

### 29.2 walkthrough 150: conversion failed
<!-- walkthrough -->

f64のNaNはDecimal precisionへ変換できないためConversionFailedとなり、kind decimal、scale/digits、value `NaN`を持ちます。StatisticsErrorのsample encoderとは別に、Stringのvalue_reprとして入ります。

### 29.3 walkthrough 151: unsupported currency
<!-- walkthrough -->

currency_code ZZZはfinance extension/auditへ入ります。同時に、precision extensionにはerror_kindだけが入ります。currency scaleはlookupに失敗するためNoneです。利用者へsupported一覧をnotesで示しません。

### 29.4 currency scale metadataの未使用

builder `with_currency_scale`は存在しますが、currency_addのunsupported branchではscaleがわからないため付けません。成功時はerrorではないためmetadataを使いません。将来rounding failureやscale mismatch errorを追加するためのfieldと読めます。

### 29.5 kindの意味ずれ

NPVのfactor zeroがInvalidPrecisionなのは、discount domain errorを既存kindへ寄せたためです。UnsupportedCurrencyがprecisionのcode namespaceに属するのも同様です。consumerがkind名だけでUI categoryを決めるとfinance errorを誤分類し得ます。FinanceErrorを独立させる代替には互換コストがあります。

### 29.6 context code override

NumericErrorもcontext_codeを持ちますが、現行のprecision/finance functionでは積極的に使いません。将来operation-specific codeを付けられる一方、static str限定なのでruntime生成codeは不可です。安定codeを意図した型選択です。

## 30. Rust API・Reml surface・legacy/checked ABI

本巻で最も誤読しやすいのは、Rust moduleの公開範囲をReml言語の公開範囲と同一視することです。Rustはgeneric Numeric、Decimal、BigInt/ratio、median/mode/range、financeまで持ちます。frontend manifestはFloat中心の12 memberです。ABIには、その一部に対するlegacyおよびcheckedのwrapperがあります。

| 機能 | Rust numeric | frontend std.math | checked ABI |
| --- | --- | --- | --- |
| round/truncate/clamp | generic/型別 | Float | f64 envelope |
| mean/variance/percentile | generic Floating | Float Iter | checked float handle |
| rolling/z-score | f64 | Float | checked result/handle |
| quantiles/hist/corr/regression | f64 structured | 登録あり | checked variable/record result |
| median/mode/range | generic | manifest未登録 | checked wrapperなし |
| Decimal precision | Rust feature API | manifest未登録 | wrapperなし |
| finance | Rust feature API | manifest未登録 | wrapperなし |

### 30.1 legacy feature fallback

numericなしでは、round/truncateはidentityを、histogram/correlation等はnullを返します。呼び出し側がfeature availabilityを別のgateで保証する前提のcompat symbolです。値だけでは機能不足を表せません。

### 30.2 checked scalar

checked v1はABI version、status、value/has_value、error codeを返し、`catch_abi_unwind`でpanicをsanitized errorに変換します。round placesは0..255にclampします。featureがない場合はstructured FeatureUnavailableになります。

### 30.3 walkthrough 152: z-score None
<!-- walkthrough -->

stddevが0の場合はstatusが0、has_valueが0になります。feature不足の場合はstatusが1になります。null pointer 1個では区別しにくい2つの状態を、envelopeが切り分けます。

### 30.4 checked owner

iterator inputはAbiOwnedHandleですが、wrapperは内容をclone/decodeして計算し、input ownerをconsume/releaseしません。testでは同じvalues handleをmean、variance、percentileに使い、最後にreleaseが成功することを確認します。関数名のowned handleは、「callがownershipを奪う」という意味ではありません。

```mermaid
sequenceDiagram
    participant H as input checked handle
    participant A as checked ABI function
    participant N as numeric algorithm
    H->>A: handle value
    A->>A: validate generation/type, clone values
    A->>N: Iter from cloned Vec
    N-->>A: result
    A-->>H: input remains releasable
```

### 30.5 walkthrough 153: negative rolling window
<!-- walkthrough -->

Rustのrolling_averageはusizeであるため、negativeを受け付けません。checked ABIはi64をusize::try_fromで変換し、-1をNumericInvalidInputとします。0はvalidなempty iteratorになります。一方、legacy wrapperは`window.max(0) as usize`でnegativeを0に縮約します。このように、2つのABIでstrictnessが異なります。

### 30.6 variable output ownership

rolling average、histogram、quantilesは新しいchecked iterator handleを返します。callerによるreleaseが必要です。histogram stateはrecord payloadに、quantile entryはtuple payloadにboxします。testではresult handleをinspectしてからreleaseします。

### 30.7 walkthrough 154: invalid histogram payload
<!-- walkthrough -->

bucket handleにFloat値列を渡すと、checked decoderがrecord tagの不一致によりNumericInvalidInputを返します。numeric histogram algorithmには到達しません。input handlesはerror後もrelease可能です。

### 30.8 error圧縮

checked correlation/regression/histogram/quantilesは、内部のStatisticsError/GuardDiagnosticの詳細を`NumericComputationFailed`に圧縮する場合があります。その結果、Rust APIで見えるrule/sample/contextがABI error codeから失われます。legacy Reml payload routeにはGuardDiagnostic recordを返す別経路もあり、consumerによって証拠強度が異なります。

### 30.9 walkthrough 155: empty quantile points
<!-- walkthrough -->

RustのquantilesはInvalidParameterとcontextを返します。checked ABIはstatusが1、`runtime.numeric.computation_failed`を返します。入力のvalues/points handleはrelease可能です。詳細messageをenvelopeに持つかどうかは、AbiError構造の別fieldを確認する必要があります。

### 30.10 surface変更の原則

Rustに関数を追加しただけではRemlの機能は完成しません。shared stdlib contract、frontend type registry、LSP completion、runtime symbol route、checked ABI、native header/testを揃えます。逆にfrontendに宣言だけ追加すると、feature-off/undefined symbol failureになります。V12のbridge/ABI契約と本巻のalgorithm ownerをつなぎます。

## 31. 横断case: latency datasetを集計する

ここまでの関数を組み合わせて、serviceのrequest latencyを分析する処理を構成します。入力はmillisecond単位のf64 stream、出力はmean、population variance、p50/p95/p99、bucket count、直近window average、時間経過とのcorrelation、linear trendです。正常時の値だけでなく、欠損・非有限・外れ値・iterator failureをどう扱うかが設計の中心になります。

最初に、同じ入力を複数のalgorithmに渡す方法を決めます。Iterはconsumeされます。checked ABIはhandleから毎回Vecをdecode/cloneするため入力ownerを再利用できますが、Rust側で1個のlive streamをmean、quantiles、histogramに順に渡すことはできません。全量を一度List/Vecにmaterializeして各Iterを作るか、online aggregatorを1つに統合する必要があります。

```mermaid
flowchart TD
    R["request latency stream"] --> V["validate + materialize once"]
    V --> M["mean / variance"]
    V --> Q["quantiles p50/p95/p99"]
    V --> H["histogram"]
    V --> W["rolling average"]
    V --> C["time index correlation"]
    V --> L["linear regression"]
    M --> A["analysis record"]
    Q --> A
    H --> A
    W --> A
    C --> A
    L --> A
```

### 31.1 dataset contract

latencyは0以上finite、単位ms、同一観測窓、event順序付きと定義します。numeric moduleはnegative latencyを自動拒否しません。quantiles/histogramはfiniteを検査するがmean/variance/rollingはNaNを伝播し、correlationはfiniteを拒否します。上位入口で共通validationを行わないと、同じrecord内で一部成功・一部失敗が混ざります。

### 31.2 walkthrough 156: 正常な五sample
<!-- walkthrough -->

入力は[10,20,30,40,50]です。meanは30、population varianceは200です。quantilesはp50=30、p95=48、p99=49.6になります。bucketが[0,25)、[25,50)、[50,100]ならcountは2,2,1で、50は最後のbucketに入ります。window 3のrollingは20,30,40となります。

### 31.3 p95の計算を確認する

stepsは4、rankは3.8、lower index 3の値が40、upper index 4の値が50、weightが0.8となり、結果は48です。nearest rankの50ではありません。dashboard仕様が別のquantile定義であれば、同じp95 labelは使いません。

### 31.4 walkthrough 157: single sample
<!-- walkthrough -->

入力は[42]です。meanはSome(42)、varianceはNone、quantilesは各pointとも42、histogramは1件成功、window 3はempty、correlation/regressionはInsufficientDataになります。analysis recordをall-or-nothingにするか、fieldごとにOption/Resultにするかを上位で決めます。

### 31.5 walkthrough 158: empty window
<!-- walkthrough -->

入力はemptyです。mean/varianceはNone、quantilesとhistogramはerror、rollingはempty、correlation/regressionはInsufficientDataになります。emptyを「trafficなしの正常状態」とする運用なら、advanced errorをanalysis-levelのNoDataに変換するadapterが必要です。

### 31.6 non-finite policy

NaNを欠損としてdropするか、dataset全体をrejectするか、位置付きのquality eventにするかを決めます。現行関数を無加工で組むと、meanはSome(NaN)、varianceはSome(NaN)、quantilesはerror、histogramはdiagnostic、rollingはNaN absorbing、correlationはerrorとなります。出力が矛盾したように見えますが、各API契約どおりです。

### 31.7 walkthrough 159: 中央にNaN
<!-- walkthrough -->

[10,20,NaN,40,50]を共通validationなしで流します。mean/varianceはNaN、quantilesはNumericalInstability、histogramはH-05、window 3のrollingは20を出す前にNaNを即emitして以後もNaNとなり、trend系もerrorになります。最終reportにsuccess flagを1個だけ置くと情報を失います。

### 31.8 walkthrough 160: Infinity外れ値
<!-- walkthrough -->

InfinityはNaNと同様にadvanced APIsが拒否し、rollingはNaNをemitします。meanはInfinity、varianceは更新中にNaNになり得ます。値が「非常に遅い」のかinstrumentation overflowなのかは、numeric moduleは判断しません。

### 31.9 negative latency

finiteなのでquantiles、correlation、regressionは受け付けます。histogramが0以上のみを対象としていれば、out-of-rangeのH-06となります。bucket policyが偶然domain validationを代行する形になりますが、quantileやmeanは負値を含んだまま既に計算されています。入口のvalidationをbucket結果に依存させません。

### 31.10 walkthrough 161: -1ms
<!-- walkthrough -->

[-1,10,20]ではmeanが約9.67、p50=10になります。histogram[0,100]は-1でout-of-rangeとなります。analysis transactionが各計算を先に実行していれば、partial CPU/effectは発生します。負値を最初にrejectすれば挙動を統一できます。

### 31.11 materialize cost

一度Vecへ集めると、memory使用量はN*8 bytes以上になります。その後、quantilesがもう一度Vecへcollect/sortし、histogram checked ABIでもdecodeとcloneを行います。effect metricはnumeric内部の一部だけを数えており、上位のmaterializationは別のeffect ownerに属します。dashboardでmem_bytesをdataset総costとは呼びません。

### 31.12 walkthrough 162: 100万sample
<!-- walkthrough -->

raw f64だけで約8MBあり、さらにVec capacity、Iter/List node、quantile copy、bucket state、ABI boxingの分が加わります。numeric effectが8MBまたはquery point分を示しても、processのRSS増加とは一致しません。benchmarkとallocator profilingを併用します。

### 31.13 meanとvarianceを一passにする案

現行ではmeanとvarianceを別々に呼ぶと同じdataを二回走査します。variance stateはmeanを内部に持つため、`Moments {count,mean,m2}`を返すAPIなら一回の走査で両方を得られます。空や1件のときのpolicyも結果のmethodで分けられます。source変更ではfrontend recordとABIへの対応も必要になります。

### 31.14 quantiles point contract

上位configに95と書くのか0.95と書くのかをvalidateします。現行quantilesは95を1へclampしp100にするため、typoがsuccessになります。config parserで0..1をstrictに拒否し、numeric APIのclampはprogrammatic convenienceとして残せます。

### 31.15 walkthrough 163: `[0.5,95]`
<!-- walkthrough -->

95は1へclampされ、Map keyは0.5と1になります。reportはp50とp100を持ちますが、callerが元のinputからlabelを`p95`と付けると誤表示になります。output keyを必ず読むか、事前にvalidationします。

### 31.16 duplicate points

configの[0.95,0.95]や[-1,0]はMapでdedupされます。requested countとresult countを比較してerrorにするか、set semanticsとして受け入れます。resultのList entriesはinput orderを保たないため、zipで元のlabelとは結び付けません。

### 31.17 bucket design

latency bucketは連続範囲にします。現行のvalidateはgapを許すため、config loaderで`next.min == previous.max`を追加検査します。最後のmaxをどこまでにするかを決め、超過値用のbucketを設けます。Infinityはboundに使えないため、実数上限を置くか、overflowをseparate counterへ分けます。

### 31.18 walkthrough 164: gap config
<!-- walkthrough -->

[0,100)、[200,500]はvalidationに成功しますが、150msでH-06になります。運用者がbucketなしを意図したのでなければ、config errorとして起動時に拒否すべきです。histogramの呼出時まで待つと、trafficに依存して発覚が遅れます。

### 31.19 walkthrough 165: final overflow
<!-- walkthrough -->

最後のbucketが[500,1000]の場合、1200msはout-of-rangeになります。`+Inf` boundはfinite validationで拒否されます。`overflow` bucketを別counterとして先に分類するか、十分に大きいfinite maxを設定します。

### 31.20 time trendのx軸

linear regressionへ(index, latency)を渡すと、slopeは1 requestあたりのms増加になり、wall timeあたりの増加ではありません。arrival間隔が不均一なら、timestampを秒へ正規化してxにします。大きなepoch timestampはraw sum cancellationを悪化させるため、窓の先頭を0へcenterします。

### 31.21 walkthrough 166: epoch timestamp
<!-- walkthrough -->

xが1.8e9秒付近で差がmillisecond単位だと、sum_xxとsum_x²の差が精度を失います。xから最初のtimestampを引いて[0,.001,.002...]とすれば、conditionが改善します。numeric regression自身はcenterしません。

### 31.22 correlationのseries alignment

deployment flagやCPU usageとの相関を取るなら、二つのIterの長さとindex対応を保証します。欠損を片側だけdropすると、length mismatchになるか、同じ長さでも時点ずれが生じます。correlationはtimestampを照合せず、位置だけでpairにします。

### 31.23 walkthrough 167: 欠損片側drop
<!-- walkthrough -->

latency[10,20,30]、CPU[0.1,0.3]ならlength mismatchになります。CPUの欠損を0で埋めれば成功しますが、別の意味になります。Option pairを先にfilterし、どのsampleを除いたかをauditします。

### 31.24 rolling averageとreport boundary

window 3のresultは入力より2件短くなります。outputのindex 0は入力のindex 2に対応します。checked ABIはfloat valuesだけを返し、元のindexを付けません。chartへ描くcallerがoffsetを足します。NaNの直後は即座にoutputするため、単純な`window-1`のoffsetだけでは対応しないcaseもあります。

### 31.25 walkthrough 168: NaNでindex mappingが崩れる
<!-- walkthrough -->

window3でindex1がNaNなら、その時点でNaNをemitします。通常最初のoutputはindex2なので、result listを一律index+2へ置くとNaNをindex3へ誤配置します。rolling APIがtimestamp/indexを返さない制約です。

### 31.26 diagnostic aggregation

複数algorithm failureを一Diagnosticへ上書きせず、analysis correlation idの下に個別code/contextを並べます。StatisticsTagsのcolumnをlatency_ms、aggregationをquantiles/histogram等へ設定します。現行functionはtags引数を取らないため、errorを受け取ってbuilder fieldを追加できるか、wrapperを作ります。

### 31.27 atomic report

reportをall-or-nothingにすると、1つのunsupported statisticで全結果を捨てます。partial reportならfieldごとにstatusを持ち、古い値と今回の値を混ぜません。numeric functionsは外部stateを変更しないため、最終publishを一回のswapにできます。

### 31.28 walkthrough 169: histogramだけ失敗
<!-- walkthrough -->

gapへ落ちてhistogramがerrorになり、quantiles/mean/trendは成功したとします。strict reportでは全体がfailureになり、partial reportではhistogram fieldへH-06を入れます。どちらの場合でも、前回のhistogramを今回の値として残しません。

### 31.29 test design

小さなhand-computed dataset、empty/singleton、NaN/Infinity/negative、large offset、bucket gap、duplicate pointをfixtureにします。algorithm単体testとreport composition testを分けます。floating assertionでは、許容誤差だけでなく期待するpolicy（population、interpolation method）も名前に含めます。

### 31.30 latency caseの結論

数値関数を呼べることと、意味のある観測reportを作れることは違います。単位、domain、欠損、alignment、materialization、algorithm definition、publish transactionを上位で合成します。本巻のsource mapは、その各判断がどのsymbolの保証に依存するかを示します。

## 32. 横断case: 通貨付きreportを丸める

二つ目のcaseは、複数のline itemからinvoice totalと将来価値、cashflow NPVを作るreportです。ここでは、Decimalを使えば自動的に会計上の正確性が得られるという誤解を崩します。金額表現、通貨identity、line/total rounding、rate period、overflow、公開surfaceを明示的に設計します。

```mermaid
flowchart TD
    L["line items"] --> C["currency validation"]
    C --> R{"round each line?"}
    R -->|yes| LR["line rounding"]
    R -->|no| SUM["exact Decimal sum"]
    LR --> SUM
    SUM --> TR["total currency rounding"]
    TR --> FV["compound interest"]
    TR --> CF["cashflow sequence"]
    CF --> NPV["net present value"]
    FV --> REP["report + policy metadata"]
    NPV --> REP
```

### 32.1 amount type

裸のDecimalとCurrencyCodeを別々の引数で渡すと、USDのamountとJPYのamountを誤って足せてしまいます。`currency_add`は1つのcurrency codeを受け取るだけなので、aとbがその通貨であることを型から検査できません。上位で`Money { amount, currency }`を作り、両者のcurrencyが一致することを確認してから呼び出します。

### 32.2 walkthrough 170: mixed currency
<!-- walkthrough -->

a=10 USD、b=10 EUR、引数currency=USDのとき、currency_addは20 USD相当の値を返してしまいます。aとbにcurrency fieldがないため検出できません。API名にcurrencyが含まれていても、currency-safeなvalue typeではありません。

### 32.3 input parsing

JSONの10.10を一度f64に変換してからDecimal::from_f64へ渡すと、text decimalを直接parseする場合と表現が異なる場合があります。通貨入力はdecimal stringからDecimalへ変換します。numeric moduleのfinance functionsはparseを担当しないため、次巻のparse contractへ接続します。

### 32.4 walkthrough 171: `0.1`の入口
<!-- walkthrough -->

textの`0.1`をDecimalとしてparseすればexact tenthになります。f64の0.1を経由するとconverterが人間向けのdecimalへ回復する場合もありますが、その保証を暗黙の前提にはしません。auditには元のtextとparse policyを安全に残します。

### 32.5 line rounding policy

税や「単価×数量」を各lineでroundしてからsumするか、高精度でsumした後にroundするかを決めます。currency_addは2つのamountをsumした後に1回だけroundするため、line roundingを実装するなら各lineを`round_dp_with_strategy`またはcurrency_add(line,0)へ通します。

### 32.6 walkthrough 172: 二つのhalf-cent
<!-- walkthrough -->

0.005 USDが2つのlineにあるとします。各lineでnearest-evenを適用すれば0.00+0.00=0.00になります。一方、sum後に適用すれば0.010→0.01になります。reportにrounding levelを明記しないと、双方が「nearest-even USD」でありながら結果が異なります。

### 32.7 negative amounts

refund/discountの負値に対しても、nearest-evenは符号対称に働きます。ToZeroによるtruncateとは異なります。会計規則がfloor、ceiling、away-from-zeroを要求する場合、現行のcurrency_addはstrategyの選択を受け付けません。

### 32.8 walkthrough 173: -0.005 USD
<!-- walkthrough -->

nearest-evenでは-0.00相当となり、normalizeやdisplayでは0として見える場合があります。Decimalがsigned zeroをどう保持するかもexternal crateの契約です。refundが消えたように見えるため、policyの説明が必要になります。

### 32.9 precision enforcement

通貨のscaleが2なので、`Precision::Decimal{scale:2,precision:p}`を併用する案があります。しかしcount_significant_digitsは0.01のleading zerosも数えるため、意図より厳しい制約になる可能性があります。currency_add自身は総precisionを検査せず、Decimal operatorのoverflowも捕捉しません。

### 32.10 walkthrough 174: small amount precision
<!-- walkthrough -->

0.01をscale 2・precision 2へ通すと、文字列のdigitが0,0,1の3個として扱われる場合、overflowすることがあります。SQLのDECIMAL(2,2)の感覚とは一致しません。currency validationへそのまま使う前に、現行のdigit policyをtestします。

### 32.11 total overflow

多くの高額なlineに対して`currency_add`を繰り返すと、各stepでroundingが起きてprecisionを失ううえ、Decimal additionのoverflowでpanicする可能性があります。checked accumulatorと、line countおよびamountの上限を設けます。Resultを返すことだけを安全の根拠にはしません。

### 32.12 walkthrough 175: unsupported currency early failure
<!-- walkthrough -->

通貨codeがZZZならadditionの前にlookup errorとなるため、overflowするa+bへは進みません。一方、valid currencyでは算術が先にpanicする場合があります。このように、入力の通貨codeによって同じamount pairでもfailureの形式が変わります。

### 32.13 compound rate semantics

rate 0.05がperiodごとの5%なのか年率なのか、periodsが年・月・日のいずれなのかをfunctionは知りません。また、day-count convention、compounding frequency、fractional periodも持ちません。そのため、reportではrate unitとperiod labelを別のmetadataへ保存します。

### 32.14 walkthrough 176: monthly vs annual
<!-- walkthrough -->

年率12%をmonthlyで1年計算するなら、通常はrateを0.01、periodsを12とします。rateを0.12、periodsを12として渡すと、12%を12回複利する別の計算になります。typeは両方を受理するため、domain wrapper側で変換します。

### 32.15 periods 0とinvalid rate

periodが0でもrate変換を先に行うため、NaNのrateはerrorになります。上位が「期間0ならrate不要」と定義するなら、call前にprincipalを返すか、rateをvalidationする側へpolicyを合わせます。function内部の順序を理解したうえで期待testを置きます。

### 32.16 NPV cashflow timing

最初のcashflowをt=0、次をt=1として固定します。日付や不規則な間隔は受け付けず、XNPVではありません。cashflowのListが時間順であることはcallerが保証します。空の場合は0で成功するため、reportとしての必須性は上位で検査します。

### 32.17 walkthrough 177: reordered cashflow
<!-- walkthrough -->

[-1000,400,400,400]と[400,-1000,400,400]は合計が同じでも割引位置が異なるため、NPVが変わります。functionはtimestampを見ずiterator順だけを使い、sort済みであるかを型で保証しません。

### 32.18 walkthrough 178: empty NPV report
<!-- walkthrough -->

cashflowが空でrateが0ならOk(0)になります。reportが「project価値0」と表示すると、「dataなし」の状態を見誤ります。call前のcount確認またはNonEmptyList型が必要です。

### 32.19 rate -1のclassification

NPVはInvalidPrecisionを返します。これをUIで「小数精度が不正」と訳すと原因が分かりません。messageやvalue_reprを併せて読むか、report wrapperでInvalidDiscountRateへ再分類します。これがsource kindの制約を本文で補う理由です。

### 32.20 walkthrough 179: rate -1 diagnostic
<!-- walkthrough -->

codeはmath.precision.invalid_precision、message prefixはmath.precision、本文はdiscount factor cannot be zero、valueは-1となります。このようにmachine codeとdomain messageがずれるため、operator向けdashboardではmessageのparseではなくwrapper-specific codeを追加する方が堅実です。

### 32.21 rounding report metadata

reportにはcurrency code、scale、round strategy、line/total rounding point、Decimal precision、rate conversion source、period unit、cashflow timing conventionを入れます。結果値だけでは再計算できません。NumericErrorのfinance metadataはerror時のみなので、成功時のrecordはapplication側で作ります。

### 32.22 audit privacy

金額、currency、cashflowは機密性が高い情報です。NumericErrorのvalue_reprへamountやrateを入れると、central logへ流れる可能性があります。現行のcodeはredactionを持たないため、report wrapper側でrangeやcategoryへ落とすか、operator-only sinkを選びます。

### 32.23 Rust-only surface

finance APIはfrontendのstd.math manifestに登録されません。Remlのreport機能として使うには、surface contract、type Money/CurrencyCode、runtime symbol、diagnostic schema、feature gateを設計します。Rust内部で動くtestだけで言語機能の完成とはしません。

### 32.24 walkthrough 180: Rust success、Reml unresolved
<!-- walkthrough -->

Rust unit testでcurrency_addが成功しても、Reml sourceの`std.math.currency_add`はtype registryにmemberがないため失敗し得ます。algorithm evidenceとcompiled route evidenceは別の台帳に置きます。

### 32.25 finance caseのtest matrix

USD/JPY、unknown/invalid code、positive/negative midpoint、line-vs-total、period 0/1/large、rate 0/-1/<-1/NaN、cashflow empty/one/many/reordered、near-zero factor、maximum Decimalを置きます。期待値は高精度oracleと明示的なrounding policyから作ります。

### 32.26 application transaction

invoice total、future value、NPVをlocal immutable valuesとしてすべて成功させた後、一度にreportをpublishします。いずれかがpanicしたときにcatchするだけでなく、checked Decimal operationsへ置換します。既存reportの一部のfieldだけを途中で新しくしません。

### 32.27 walkthrough 181: NPVだけ失敗
<!-- walkthrough -->

totalとfuture valueが成功し、NPVがrate -1でErrとなるケースです。strict transactionではreportを更新せず、partial reportではNPV errorを同じgenerationへ入れます。前回のNPVを新しいtotalと組み合わせません。

### 32.28 caseの結論

Decimalはbinary 0.1問題を避ける有力な表現ですが、rounding level、currency identity、period semantics、overflow、privacy、公開surfaceを自動では解決しません。source-levelの理解とは、値型の利点を認めながら、その外側に残るdomain契約を正確に列挙することです。

## 33. 九target source atlasと変更影響

source atlasはfile一覧ではありません。bug reportや機能要求から最初のownerへ入り、隣接する型・診断・consumer・testへ辿るための索引です。この節では9つのtargetを一つずつ、公開責務、内部不変条件、変更時の波及、見落としやすい境界の観点で読みます。

### 33.1 T0508 `numeric/decimal.rs`

このfileはDecimal表現自体を所有しません。`rust_decimal::Decimal`を再exportし、Numeric/Floating adapterを実装します。したがってconstructor、operator、serialization、Display、rounding本体のsourceはdependency側にあります。本fileで決めるのはzero/one/abs/clamp、usize/f64変換、NaN/Infinityの扱い、total orderです。

Decimalをwrapper typeへ変える変更は影響が大きいです。finance/precisionの直接method呼出、public reexport、ABI boxing、serde、test fixtureが影響を受けます。wrapperにすればReml固有のvalidationやMoney型の区別を強制できる一方、operator forwardingとinterop costが増えます。

`to_f64` fallbackをInfinityからOption/Resultへ変えるなら、Floating traitのsignatureそのものへ波及します。percentileのrank計算、generic tests、新しい数値型実装を更新します。局所的にunwrapを変えるだけでは済みません。

### 33.2 walkthrough 182: Decimal adapterを調べる
<!-- walkthrough -->

「Decimal meanが誤差を出す」というreportでは、まずmod.rsのWelford式、次にdecimal.rsのcount変換、最後にrust_decimalのdivision/scaleを見ます。decimal.rsだけを検索してmean implementationを見落とさないようにします。

### 33.3 T0509 `numeric/effects.rs`

ownerはthread-localのEffectSet 1個とrecord/takeの2関数です。algorithm costを測るprofilerではなく、選択されたmaterialization/window pathがmem effectを要求したことを示すruntime観測です。bytesが0のときは無視し、takeでresetします。

新しいsort、HashMap、bucket Vec、finance allocationをeffectへ追加するなら、何を「copy bytes」として数えるかの規則を先に作ります。len*size_of、capacity、node overhead、dependency allocationを混在させると比較できません。operation/category fieldがないため、複数処理を1つのsnapshotに合算する現在の契約も考慮します。

TLSをglobal atomicへ変えるとcross-thread集約は容易になりますが、contentionとtest isolationが変わります。thread終了時の回収を設ける別案もあります。V15のIO/time TLS metricとともに共通collectorへ統合する場合、destructive takeのownershipを揃えます。

### 33.4 walkthrough 183: mem_bytesが少ない
<!-- walkthrough -->

quantilesのRSSが増えたのにnumeric mem_bytesがsample length*8程度であっても、bugとは限りません。point Vec、persistent Map nodes、allocator capacity、ABI payloadは、一部または全部がcounter外です。記録のcall sitesを先に列挙します。

### 33.5 T0510 `numeric/error.rs`

StatisticsErrorとNumericError、二つのkind enum、builder、IntoDiagnostic、non-finite JSON encoderを所有します。algorithm errorを追加する際、どちらのdomainか、programmatic kind、default code、context override、extension namespace、audit keyを同時に決めます。

field追加はstruct constructor、destructure pattern、extension、audit、snapshot testへ波及します。optionalのsample_indexを加えるなら、histogram、quantiles、correlation、regressionの発生点も更新します。Diagnosticだけへ後付けしても、発生点でindexを捨てた後では復元できません。

finance errorを独立させる変更では、UnsupportedCurrencyとNPV InvalidPrecisionのmigrationを設計します。既存consumerが`math.precision.*` codeや`numeric.precision.error_kind`を監視している可能性があります。新旧keyのdual emit期間を検討します。

### 33.6 walkthrough 184: operation-specific code追加
<!-- walkthrough -->

correlation overflow専用codeを加えるなら、StatisticsErrorKindを増やすかcontext codeだけを変えるかを選びます。kind追加はexhaustive matchの互換性に影響し、context codeだけの変更はcategory粒度を維持します。message文字列だけで区別する案はmachine consumerに弱いです。

### 33.7 T0511 `numeric/finance.rs`

CurrencyCode/table、3つのpublic function、pow helperがownerです。小さいfileですが、domain仮定が多いです。対応通貨4件、scaleだけのspec、sum-then-round、nearest-even、periodic compound、t0 cashflow、rate=-1差、unchecked Decimal arithmeticを持ちます。

通貨を追加するだけならtableの変更で済みますが、cash roundingやeffective dateを扱うならCurrencySpec構造、function signature、success metadataを変えます。Money型を導入するならa/b/currencyの3引数を置き換え、mixed currencyを型で拒否します。既存Rust APIはcompat wrapperとして残せます。

powをexponentiation by squaringへ変えるとperformanceはO(log n)になりますが、Decimalのrounding/overflowの演算順が変わり、同じperiodでもlast digitsが変わり得ます。高速化は数値結果の互換性を自動では保証しません。golden oracleとpolicy判断が必要です。

### 33.8 walkthrough 185: NPV rate validation追加
<!-- walkthrough -->

rate<=-1をすべて拒否する変更は、現在成功するrate<-1に対してbreakingになります。domain安全性を上げますが、数学的用途を狭めます。strict finance wrapperを追加するか、既存semanticsを変えるかを決めます。

### 33.9 T0512 `numeric/histogram.rs`

bucket value/state、validation rule H-01〜H-07、classification loop、Diagnosticへの即時変換を所有します。interval convention、input order、gap許容、last inclusive、label exactnessはすべてこのfileのpolicyです。

binary searchへ最適化するならbucketsが昇順・non-overlapである不変条件をvalidateで保証します。gap時のnot found、last inclusive、duplicate boundaryを維持します。bucket countが少ないbenchmarkではlinearの方が速い可能性もあります。

gapを禁止する変更は既存の意図的sparse bucketを拒否します。overflow/underflow bucketを別stateへ足す案ならreturn typeとfrontend HistogramBucketState contract、ABI record fieldが変わります。count u64からusize/i64への変換もchecked ABIで確認します。

### 33.10 walkthrough 186: bucket sort自動化
<!-- walkthrough -->

入力bucketを自動sortすればunsorted configを受けられますが、output順も変わります。label display orderをcallerが入力順と期待する場合、breakingになります。validation errorを維持する現行設計は、設定ミスを早く示す利点があります。

### 33.11 T0513 `numeric/iter.rs`

public な rolling_average / z_score と private な RollingWindowState を所有します。中心となるのは、window・sum・VecDeque の不変条件、non-finite absorbing policy、lazy scan、および Option error channel です。

NaN の後に回復させるなら、clear 時に sum=0 とし、即座に NaN を emit した後の fill semantics をテストします。index や timestamp を返す場合は Iter の item 型が変わるため、frontend や ABI へ波及します。running sum の drift を抑えるため N 回ごとに再 sum する案は、すでに window contents を保持しているため実装可能ですが、performance と再現性が変わります。

window を巨大値から守る limit は、Rust API、legacy ABI、checked ABI で一貫させます。現在、legacy では negative→0、checked では negative→error となっている差も整理します。

### 33.12 walkthrough 187: rollingの一件欠落
<!-- walkthrough -->

expected output 数が N-window+1 と異なる bug では、まず non-finite branch が即座に emit するか、scan が None を filter するか、window が 0 または短列でないかを確認します。値だけでなく、入力 index と state 遷移も再現します。

### 33.13 T0514 `numeric/mod.rs`

最大の owner であり、module gate / reexport、Numeric / Floating / OrderedFloat、lerp / clamp、basic stats、Iter extension、primitive / big implementations、effect snapshot、および主要テストを持ちます。変更対象を見つけやすい反面、異なる責務が 1 ファイルに集まっています。

basic percentile と statistics percentile helper の重複、mean / variance の Option 縮約、median の NaN policy、range の Ord bound、mode の tie が主要な契約です。新しい basic statistic を追加するときは、advanced error 型を使うべきか Option で十分かを決めます。

primitive macro の変更は多数の型へ波及します。clamp validation を Result に変更すると、Numeric trait 全体と free facade、checked ABI が変わります。互換 method を残しつつ `checked_clamp` を追加する案が現実的です。

### 33.14 walkthrough 188: meanがNoneになった
<!-- walkthrough -->

入力が empty の場合だけでなく、Iter failure も `.ok()?` により None になります。mod.rs を修正する前に、Iter generator error を再現します。Result 版の mean を追加すれば原因を保持できますが、frontend の Option contract との違いを設計します。

### 33.15 T0515 `numeric/precision.rs`

Precision enum、PrecisionValue trait、primitive / Decimal implementations、float factor 式、Decimal round-trip、設定 validation、および digit counting を所有します。同じ名前の operation でも、型ごとの振る舞いが最も大きく異なるファイルです。

rounding strategy を引数化するなら、enum の追加、float / Decimal mapping、finance との共有、frontend type、および ABI integer encoding を更新します。places を signed にして十・百の位へ対応する変更では、factor の指数と legacy clamp を変えます。

digit counting を mantissa 基準へ直す場合、小さい fraction に対する既存の error / success の判定が変わります。SQL DECIMAL semantics、rust_decimal scale、表示文字列のどれを仕様の正本にするかを先に決めます。property test を追加し、`0`、`0.0012`、trailing zero、negative、max の挙動を固定します。

### 33.16 walkthrough 189: rounding bugのowner
<!-- walkthrough -->

f64 の 2.5 と Decimal の 2.5 で結果が異なるという report は、bug ではなく strategy の差かもしれません。precision.rs の type-specific impl と finance strategy を確認し、期待する domain rule を決めてから変更します。

### 33.17 T0516 `numeric/statistics.rs`

QuantilePoint、LinearModel、quantiles の 2 つの facade、correlation、regression、および private な percentile helper を所有します。中心となるのは、finite validation、raw sum 式、Map dedup、および result model の postcondition です。

stable online correlation / regression へ置換するなら、hand-computed な正常値だけでなく、large offset、near singular、constant series、overflow のケースも比較します。result が少し変わるだけでも、改善であっても breaking snapshot になり得ます。algorithm version を metadata へ出力する案があります。

quantiles を input 順の List で返す変更は、frontend の Map contract と ABI の tuple order を変えます。duplicate point を保持したいなら、Map ではなく List が必要です。strict points API を別に作れば、clamp compatibility を保てます。

### 33.18 walkthrough 190: r²がNaN
<!-- walkthrough -->

report の調査では、statistics.rs の slope / intercept の finite check だけで安心せず、r_squared も検査します。再現入力の raw sums を記録し、denom_r branch を追います。postcondition comment と実際の branch の差を issue へ残します。

### 33.19 consumer atlas

9 ファイル外の主な consumer は、runtime `lib.rs` の legacy / checked ABI、frontend std.math manifest、shared stdlib surface、LSP completion、および bench です。本巻の Tier A target ではありませんが、変更の影響範囲を閉じるために参照します。特に feature-off fallback と owned handle lifecycle は、algorithm の unit test だけでは見えません。

### 33.20 test atlas

mod tests は trait / basic / Decimal / finance、precision tests は rounding / config、statistics tests は advanced normal / error、histogram tests は rule / metadata、error tests は projection、numeric_checked_abi_tests は feature / ownership を押さえます。一方、iter.rs、finance.rs、decimal.rs、effects.rs 自体には独立した test module がなく、mod.rs や consumer test から間接的に検証されます。source file ごとのテスト有無と契約 coverage は同じではありません。

### 33.21 walkthrough 191: iter.rsを変更する
<!-- walkthrough -->

rolling_average を変更しても、`numeric::iter::tests` は存在しません。numeric mod のテスト一覧にも rolling の詳細な case は少ないです。checked ABI ownership test だけでは NaN state や window edge を保証しないため、新しい unit module を追加する必要があります。

### 33.22 feature atlas

default では numeric module と checked fallback の一部のみ、`decimal` 単独では Decimal / finance と precision branch、`bigint` 単独では BigInt / BigUint、`ratio` では bigint 込み、`numeric` ではすべてに加えて metrics が有効になります。すべての組み合わせを 1 つの suite で代替しません。cfg(not decimal) テストの期待 kind 不一致のように、umbrella feature では compile されない branch があります。

### 33.23 walkthrough 192: umbrellaだけがgreen
<!-- walkthrough -->

`--features numeric` の 35 件が green でも、decimal なしの precision branch は未実行です。default full suite の cfg(not numeric/decimal) テスト結果を別に記録します。feature matrix は単なる集合の包含関係ではなく、異なる code branch を表します。

### 33.24 atlasの使い方

変更要求を受けたら、七anchorからownerを一つ選び、上のconsumer/test/featureへ矢印を引きます。最後に未保証を一文で書きます。たとえば「percentileをstrictにする」ならT0514/T0516、frontend Option/Result、ABI envelope、config callers、NaN/out-of-range/duplicate tests、algorithm versionが影響します。

## 34. representative test・property・benchmark

テストが green であることと、説明した全契約が証明されたことは同じではありません。既存テストは、正常な代表値と一部の error branch を固定します。数値コードでは入力空間が連続かつ巨大であり、NaN、signed zero、極値、round tie、algorithm conditioning が存在します。example、property、oracle、feature、ABI、benchmark を役割別に組み合わせます。

### 34.1 focused owner suite

`--features numeric --lib numeric::` は 35 件を実行します。内訳は error 4 件、histogram 5 件、precision 3 件、statistics 8 件、mod 15 件という構成です。umbrella feature が decimal、bigint、ratio を有効にするため、それらの cfg テストも含まれます。0 failed / ignored は current branch の重要な baseline です。

しかし、この 35 件に iter.rs の独立したテストはなく、rolling_average と z_score は checked ABI や doc example が中心です。finance.rs にも独立したテストはなく、mod.rs の 2 つのテストが currency / interest / NPV をまとめて検証します。テスト数を file coverage へ一対一に対応させません。

### 34.2 walkthrough 193: `mean_and_variance`
<!-- walkthrough -->

[1, 2, 3, 4] に対して mean が 2.5、variance が 1.25 であることを assert します。正常値だけでなく、population 分母を固定する証拠です。一方、empty、singleton、NaN、large offset、Iter error は保証しません。

### 34.3 walkthrough 194: `percentile_linear_interpolation`
<!-- walkthrough -->

unsorted な 4 値に対して p=.5 が 25 になります。sort と linear interpolation の動作を証明します。p の範囲外、sample の NaN、Infinity、extreme subtraction、effect snapshot は、このテストの対象外です。

### 34.4 walkthrough 195: `median_mode_and_range`
<!-- walkthrough -->

同じ整数列に対して、lower median が 3、mode が 2、range が (2,9) になることをまとめて確認します。mode の tie、empty、singleton、NaN 非対応型、Hash collision は直接検査しません。1 つの test に 3 つの API が含まれるため、failure 時の位置特定は assert line に依存します。

### 34.5 precision tests

f64 の round/truncate、Decimal の valid scale/digits、Decimal の overflow を押さえます。positive normal value が中心で、negative midpoint、Float/Decimal 間の rule 差、large places、NaN/Infinity、precision 0/29、scale > digits、leading fractional zero の検証が欠けています。precision semantics を変更する場合は、この matrix を拡充します。

### 34.6 walkthrough 196: cfgで消えるtest
<!-- walkthrough -->

`decimal_precision_requires_decimal_feature` は cfg(not decimal) のため、numeric umbrella suite には現れず、default suite でのみ compile されます。test source が存在することと、今回の command で実行されたことは区別します。

### 34.7 statistics tests

quantiles では normal な p25/p50/p95、lane root、float entries、mem effect を確認します。correlation では perfect positive と length mismatch/insufficient を、regression では reasonable model、insufficient、vertical を確認します。一方、NaN、Infinity、constant y、large offset、duplicate/out-of-range point、r² postcondition は未検証です。

### 34.8 walkthrough 197: quantile mem effect
<!-- walkthrough -->

sample が 5 件であれば、mem=true と bytes>=40 を assert します。「少なくとも」という条件にすることで他 operation の残存 effect や point allocation を許容しますが、test isolation が破れると false positive になり得ます。冒頭での snapshot reset の有無を確認します。

### 34.9 histogram tests

正常系の count/sum、overlap（H-03）の code/rule/label、empty sample、error helper code を固定します。一方、empty bucket、non-finite bounds/sample、reversed、gap out-of-range、duplicate label、last max には直接の test がありません。rule H-01〜H-07 の table-driven test が有効です。

### 34.10 walkthrough 198: overlapだけでvalidation全体を代表しない
<!-- walkthrough -->

H-03 の test が green であっても、H-02 の finite/min-max や H-04 の duplicate の metadata が正しいことの証明にはなりません。source branch ごとに最低 1 つの fixture を置きます。error precedence も複合的な invalid bucket で固定します。

### 34.11 error projection tests

StatisticsTags の 2 つの namespace、NaN の文字列化、precision metadata、currency metadata を確認します。Infinity/-Infinity、context code override と default の比較、missing optional field、message prefix、severity/notes の確認は一部間接的です。JSON schema consumer がある場合は snapshot を追加します。

### 34.12 checked ABI suite

numeric feature を有効にした名前 filter では 5 件が実行されます。scalar value/Option、input owner の再利用、negative window error、record payload、result iterator release、invalid payload、computation failure 後の input release を確認します。algorithm の数値 edge よりも ABI ownership が主目的です。

### 34.13 walkthrough 199: input ownerは消費されない
<!-- walkthrough -->

1 つの checked values handle を mean、variance、percentile へ渡し、最後に release します。これは、3 つの call が owner を奪わない証拠になります。Rust の Iter API 自体は consume するため、ABI decoder が Vec を clone して新しい Iter を作る adapter semantics になっています。

### 34.14 walkthrough 200: output ownerはrelease必須
<!-- walkthrough -->

histogram/quantiles/rolling は新しい handle を返し、test では release status が 0 であることを確認します。scalar result と異なり resource lifetime が存在します。failure 時に handle が null/invalid となり release 不要であるかも、envelope 契約で確認します。

### 34.15 feature-off ABI tests

default build では、round/truncate/clamp/z-score および iterator/record checked APIs が FeatureUnavailable を返すことを検証する test が実行されます。feature-on の 5 件と feature-off の 3 件は異なる compile branch です。両方を実行して初めて feature policy を確認できます。

### 34.16 full feature suite

`--features numeric --lib` では、numeric module 以外の runtime tests も同じ feature set で実行します。これにより、numeric reexport、ABI、metrics、prelude との干渉を観測します。focused の 35 件と checked の 5 件は full suite の部分集合であるため、独立した件数として加算しません。

### 34.17 default full suite

default では numeric algorithm 本体の feature branch を含まない部分がありますが、feature-off fallback と他の runtime 回帰を確認します。V15 時点で 338 pass だったという履歴だけで V16 編集後の検証を代替せず、確定時に再実行します。

### 34.18 feature matrix

最低でも default、decimal、bigint、ratio、numeric の構成を考えます。ratio は bigint を引きますが、明示的な単独 command で dependency 関係を確認します。metrics なしの decimal 構成では、effect type は compile できても export や test が変わる可能性があります。

### 34.19 walkthrough 201: decimal単独
<!-- walkthrough -->

Decimal/finance/precision の branch は compile されますが、BigInt/ratio の test はありません。numeric umbrella が green であるだけでは、decimal 単独での dependency 不足を検出できません。Cargo の feature declaration を正本として command を作ります。

### 34.20 property: meanのtranslation

finite で overflow しない dataset へ定数 c を足すと、mean も c だけ増え、variance は変わりません。ただし、f64 の丸めにより近似 property になります。Decimal では scale 上限を考慮し、empty/NaN は前提から除外します。

### 34.21 property: Welford oracle

小さな整数 dataset に対して高精度 rational で平均と population variance を計算し、f64/Decimal の result と許容差で比較します。permutation でも同じ数学値に近いことを検査します。ただし、floating algorithm は順序依存の誤差を持つため bit equality は要求しません。

### 34.22 walkthrough 202: permutation
<!-- walkthrough -->

[1e16,1,-1e16] と [1e16,-1e16,1] は数学的な mean が 1/3 ですが、f64 の更新順によって差が出ます。property には absolute/relative tolerance と condition を設定します。差が大きければ安定化候補を示します。

### 34.23 property: percentile bounds

finite な nonempty dataset であれば、result が min..max の範囲内であること、p=0 で min、p=1 で max になること、および sorted affine transform に対応することを検査します。endpoint subtraction の overflow があるため、極値 generator では result が finite であることを別 property とし、現在破れる case を expected issue として記録します。

### 34.24 property: median/range/mode

median result が入力要素の 1 つであること、range の min/max が全要素を包含すること、mode result が最大 frequency かつ tie では earliest であること、という性質を整数列で検査します。mode の tie oracle は index を含みます。empty の場合は None になります。

### 34.25 property: round/truncate

通常範囲において、round_to の結果の scale 誤差が 0.5 unit 以下であること、truncate が絶対値を増やさず 0 方向へ丸められること、および idempotent であることを検査します。large places や product overflow は別 generator にします。Float と Decimal は tie strategy が異なるため、共通の exact oracle は使いません。

### 34.26 walkthrough 203: round idempotence
<!-- walkthrough -->

`round_to(round_to(x,p),p)`が1回目の結果と一致するかを、広い範囲のfiniteなxに対して検査します。binary factorの誤差によりbit-levelで破れる場合は、数値許容差を使います。Decimalでは正規化scaleも比較します。

### 34.27 property: Decimal precision

成功したresultが指定scale以下であること、設定が0<digits<=28かつscale<=digitsであること、そしてdigit policyに従うことを検査します。ただし「digit policy」自体が現在string countであることをoracleへ明記します。仕様へ直すtestと現行のregression testは混ぜません。

### 34.28 property: rolling average

finite datasetかつwindow>0のとき、output length=max(0,N-window+1)となり、各outputは対応するslice meanに近い値になります。また、windowが1のときはidentityとなり、constant inputに対してはconstantになります。非有限generatorでは、現行の即NaN+absorbing stateとなる挙動を別propertyにします。

### 34.29 walkthrough 204: rolling slice oracle
<!-- walkthrough -->

random length20、window5で、各iのoutputをinput[i..i+5]の直接sum/5と比較します。running sum driftにより誤差が出るのでtoleranceを使います。index mappingも検査します。

### 34.30 property: quantile dedup

output keyは全て0..1の範囲にあり、昇順かつ一意で、valueはsample min/maxの範囲内です。result lengthはclamped unique point数になります。元のpoint数との一致を要求しないことで、現行のMap semanticsを固定します。strict APIであれば別propertyを置きます。

### 34.31 property: correlation symmetry

corr(x,y)≈corr(y,x)およびcorr(x,x)≈1（finite nonconstant）が成り立ち、positive affine transformで不変、negative scaleで符号が反転します。large offsetで性質が破れたりerrorになったりするcaseは、数値安定性suiteへ送ります。

### 34.32 walkthrough 205: correlation symmetryだけでは足りない
<!-- walkthrough -->

raw sums formulaは両方向で同じ誤差を出すため、symmetryを満たしながら誤った±1になる可能性があります。高精度oracleまたはcentered algorithmとの比較を併用します。

### 34.33 property: regression

exact line y=ax+bでは、slope≈a、intercept≈b、r²≈1になります。x translationではslopeが不変でinterceptが変化し、y translationでもslopeは不変です。constant xやnon-finiteの入力はerrorになります。constant yでr²が0になる挙動は、現行のpolicy fixtureにします。

### 34.34 property: histogram conservation

valid contiguous bucketsが全sampleをcoverしていれば、sum of counts=N、bucket sums total≈input sumとなり、各値は1つのbucketだけに入ります。last maxとshared boundaryはgeneratorで多く生成します。gapがある場合はout-of-range errorを期待します。

### 34.35 walkthrough 206: boundary generator
<!-- walkthrough -->

各bucketのmin、max、およびその隣接直前/直後の値を生成します。last maxだけsuccessとなり、途中のmaxは次のbucketへ入ることをassertします。floatingのnext_after相当を使う場合は、platform libraryを固定します。

### 34.36 property: finance

rateが0のcompoundはprincipal、periodが0の場合もprincipal（ただしrateが変換可能な場合）、rateが0のNPVはsumとなり、currency additionはcommutativeでscale policyに従います。line-roundingとの非結合性は「破れるべき性質」として反例にします。overflow範囲をgeneratorから除くtestと、panicしないchecked APIを目標にするtestは分けます。

### 34.37 benchmark baseline

bench_numeric_statisticsはmean large drift、variance random walk、percentile heavy tailを1,000/50,000件で測ります。各iterationはsource VecをcloneしてIterを作るため、algorithmだけでなくclone costを含みます。percentileはp50とp95のため同じsampleを二回clone/sortします。

### 34.38 walkthrough 207: benchmarkが測るもの
<!-- walkthrough -->

percentile benchmarkの時間が半減しても、sort最適化かclone削減かを分離できません。setupを`iter_batched`等へ分けるか、end-to-end costとして明記します。現在の名称はnumeric_percentile全体です。

### 34.39 benchmarkで欠けるもの

quantiles一括、correlation/regressionのlarge offset、histogramのbucket数、rollingのwindow幅、Decimal precision、finance periods、error path、ABI boxingは測りません。performance claimは3つのbenchに限定します。長時間のmemory/retentionも別のprofilerが必要です。

### 34.40 numerical oracle

f64結果の検証では、高精度Decimalだけを万能oracleにはしません。Decimalにも28桁の制約やroundingがあります。rationalやrug等の高精度演算、Python/MPFR参照、hand-computed small setを用途別に使い分け、versionを固定します。外部oracleと実装でpercentile definitionが異なる場合は、先に式を合わせます。

### 34.41 fuzzing

NaN payload、signed zero、subnormal、max/min、random length、invalid bucket、feature ABI handle generationをfuzzします。これによりpanic、nontermination、postcondition破れを探します。数学的意味のoracleがなくても、Resultを返すAPIがunwindしないこと、r²がfiniteかつ0..1の範囲内であること、bucketがsuccessのときにconservationを満たすこと、といったinvariantを検査できます。

### 34.42 mutation test

varianceの分母をcount-1へ、last bucket inclusiveをfalseへ、nearest-evenをawayへ変更したり、quantile clampを削除したりしたmutationがtestで落ちるかを確認します。落ちなければ重要なpolicyが未固定です。test件数ではなく変異検出力を評価します。

### 34.43 evidence reportの書き方

command、feature、test names、pass/fail/ignored、時間、baseline commitを残します。focused35、ABI5、feature fullについては重複を明記します。default suiteは別のcompile branchとして件数を並べますが、合計「検証件数」にはしません。

### 34.44 negative evidence

未実行のproperty、benchmark、fuzz、featureの組合せは未確認と書きます。本巻で設計を提案しただけのtestを実行済み証拠へ混ぜません。特にsigned minimum、large places、Decimal overflow、NaN rolling、cancellation、r² postcondition、finance large periodsは、現行のfocused suiteのpassからは保証されません。

### 34.45 test章の結論

既存testは基準点として有効であり、正常な公開laneとABI ownershipを守ります。しかし数値libraryの品質は、連続入力空間を代表するproperty、精度oracle、feature matrix、performance baselineを重ねて初めて評価できます。本文の反例は実装を否定するためでなく、次に必要な証拠を具体化するためにあります。

## 35. 症状から実装へ戻る診断術

数値処理の障害調査では、最後に表示された値だけを見ても原因へ届きません。`NaN`、`None`、ゼロ、極端に大きな係数は、それぞれ一つの原因を表すerror codeではなく、多数の経路が合流した症状です。本節では、公開API、algorithm、representation、effect、feature境界のどこまで戻るべきかを症状別に整理します。目的は早見表を作ることではありません。保守者が「この入力なら、どの分岐を通り、どの不変条件が最初に崩れたか」をsource上で再構成できるようにすることです。

### 35.1 meanが`None`になる

最初に空入力と変換失敗を分けます。`mean`は`Iter`から値を受け取り、各要素を`f64`へ変換してWelford更新を行います。空入力ならcountが0のままなので`None`です。一方、反復途中の変換が一度でも失敗しても、`Iter`の公開結果は同じ`None`へ圧縮されます。この二つは利用者から同じに見えるが、修正場所は違います。空入力はcallerのpreconditionまたはNonEmpty型の問題であり、変換失敗はNumeric実装、元型の範囲、あるいはfallible iterator設計の問題です。

診断では、元collectionの長さだけで「空でないから変換失敗」と断定しません。filterやmapを挟んだiteratorは実際には0件かもしれません。反対に、最初の数件を正常に処理した後で失敗しても部分平均は返りません。sourceを読むと、failureを示す状態とemptyを示す状態が同じreturnへ入る地点が分かります。そこで一時的なtraceを置くなら、値そのものではなくindex、変換成否、countを記録します。秘密情報や巨大な入力をeffect logへ流さずに経路を区別できます。

meanが`Some(NaN)`になる場合は別です。変換は成功しており、非有限値がWelford状態へ入った可能性が高いです。現在のbasic meanはfiniteだけを受け付ける型で保護されていません。`Some`を成功と同義に扱うcallerは、返却後の`is_finite`を独自に検査する必要があります。APIを直すなら、非有限入力をindex付きerrorにするか、IEEE propagationを仕様として認めるかを決めます。単に`None`へ変えると、また空入力との区別を失います。

### 35.2 varianceが期待値と少しずれる

まず母分散と標本分散を区別します。現在の分母はcountであり、母分散です。統計packageや表計算softwareの既定がcount-1なら、同じdatasetでも値が違います。これは浮動小数点誤差ではなく定義差であり、epsilonを広げてtestを通してはいけません。入力が二件以上必要という実装条件も確認します。母分散は一件なら数学的に0と定義できるが、現在のAPIは一件を`None`にします。このpolicyも結果差の一部です。

定義が一致しているのに大きなoffsetを持つdataでずれるなら、Welford更新と参照実装の差を見ます。現在のvarianceは素朴な`sum(x²)-sum(x)²/n`より安定だが、無誤差ではありません。iteration順序も結果を変えます。distributed処理でchunkごとのaggregateを結合した値と単一passの値を比較するときは、同じalgorithm familyでも丸め順が異なります。bit一致を要求するのか、相対誤差を要求するのか、許容基準を先に決めます。

varianceが負の微小値になる障害を見つけた場合、すぐ`max(0)`で隠しません。現在のM2更新なら通常は非負が期待されるが、入力にNaNやInfinityがあれば比較自体が役に立ちません。finite precondition、M2、count、最終除算を順に観察し、最初に非有限になった演算を特定します。丸めだけで生じた負値を0へclipする設計はあり得るが、それはpostconditionとしてtestされるべき新しいpolicyです。

### 35.3 percentileが他製品と一致しない

percentileは名前ではなく式を比較します。現在の位置計算、下側index、上側index、補間係数をsourceから書き出し、比較先が採用するHyndman–Fan typeやnearest-rankと照合します。中央値だけ一致しても方式が同じとは限りません。小さなsample、p=0.25や0.95、重複値を使うと差が見えやすいです。

次にpのdomainを確認します。現在はNaNを拒むが、0未満は0へ、1超は1へclampします。設定値`95`を百分率のつもりで渡すと最大値が返り、errorにはなりません。この症状を「データが上方へ偏っている」と誤診しやすいです。境界外を許すclampは対話的UIには便利でも、設定fileやrisk計算ではtypoを隠します。callerがstrict validationを持つか、APIがstrict variantを提供するかを確認します。

sample内のNaNにも注意します。sortで比較不能な値をEqualとして扱う箇所があるため、NaNの位置はtotal orderを採用した実装ほど明確ではありません。結果がNaNになる場合も、有限値になる場合も、入力を受理した事実は変わりません。`quantiles`側のfinite検査とbasic `percentile`の挙動を混同しません。同じ「百分位」でも入口の契約が異なります。

### 35.4 medianが偶数件で違う

現在のmedianは偶数件の中央二値を平均せず、下側を選びます。たとえば4件ならsort後のindex 1が答えになります。このpolicyは整数や非加算型でも定義しやすい一方、一般的な記述統計の中央値と異なります。障害票に「medianが間違う」とだけ書かれたら、期待する定義と入力型を聞きます。二値平均へ変更すると、Numeric traitに加算・除算がないこと、overflow、Decimal rounding、整数の端数という新しい問題が現れます。

比較不能値も調べます。`partial_cmp`が`None`ならEqual扱いになるので、NaNを含むsortは統計的な順序を保証しません。ここで必要なのはsort implementationの微調整ではなく、入力domainを有限実数へ狭めるか、`total_cmp`を要求するかという型契約の判断です。

### 35.5 modeが同率で変わる

modeは頻度だけでなく同率時の規則を持ちます。現在は最初に観測した値が残ります。入力順を変えた最適化、hash map iterationへ依存するrewrite、parallel集計は同じfrequency tableでも答えを変え得ます。再現時には値とcountだけでなくfirst-seen indexを記録します。安定性を守りたいならaggregateに最初のindexを保持し、比較keyを「frequency降順、first index昇順」と明文化します。最小値を選ぶpolicyへ変えるなら`Ord`制約が必要となり、利用可能な型集合まで変わります。

### 35.6 rolling averageが途中から出ない、またはNaNが続く

outputが一件もない場合、windowが0か、入力長がwindow未満かを分けます。window 0はerrorではなく空iteratorを返します。設定typoが表面化しないため、callerがwindow>0を検査しているかを確認します。入力長不足は通常のwarm-upであり、streaming dashboardなら「未計算」と表示するのが自然です。

途中からNaNが続く場合は、非有限値を一度受け取った時点のstate transitionを追います。現在の実装はdequeをclearし、sumをNaNにして、その場でNaNをemitします。その後の有限値を足してもIEEE則によりsumはNaNのままなので、windowから異常値が抜けたら回復する設計ではありません。これは「直近window」の直感と異なる吸収状態です。processを再起動すると直るという報告は、stateが初期化された証拠になり得ます。

回復型へ変更するなら、単にdequeをclearするだけでは足りません。sumも0へ戻し、新しいwindowが満ちるまでemitしないか、NaNを含むwindowだけNaNにして古い値が抜けたら回復するかを選びます。後者は非有限値の個数をstateに持てば実装できます。いずれもoutput数と時刻alignmentが変わるため、dashboard、alert、test fixtureを同時に見直します。

### 35.7 zscoreが`None`になる

zscoreは平均と標準偏差が計算できても、標準偏差が0以下または非有限なら`None`です。constant seriesでは全要素が平均と同じなので数学的には0除算となり、現在は値を返しません。callerが`None`を欠損dataとしてdropすると、constant segmentそのものが消えます。異常検知用途ではconstant seriesをz=0とする別policyもあり得るが、意味を変えるので明示的なoptionにすべきです。

小さすぎる分散が丸めで0になった場合も同じ症状になります。入力scale、variance algorithm、sqrt後の値を順に記録し、真にconstantか数値的に退化したかを分けます。標準化前に大きなoffsetを引く、より高精度な型を使う、あるいはminimum variance thresholdをdomain policyとして持つといった選択肢があります。

### 35.8 correlationがerror、NaN、または不自然な±1になる

長さ不一致、空入力、非有限入力、分散0はまず契約違反として切り分けます。次に有限で非constantなのに結果が不自然なら、raw sums式のconditioningを疑います。大きな共通offsetと小さな変動を持つdataでは、巨大な近接値を減算して小さな共分散を得るため、有効桁を失います。`x=10^15+small_delta`のような縮小fixtureで再現できます。

symmetryや範囲内というpropertyだけでは誤りを捕まえられません。両方向が同じ丸めを受ければsymmetryは成立するし、誤った値でも±1へ収まります。centered two-pass、高精度oracle、既知のlinearly independent datasetと比較します。結果を最後にclampしても、algorithmの情報損失は直りません。clampはごく小さな境界超過の正規化には使えるが、巨大なcancellationを隠す用途ではありません。

### 35.9 regressionの傾きが巨大、r²がNaNになる

まずxの分散を確認します。xが完全にconstantならerrorだが、ほぼconstantなら非常に小さな分母により傾きが巨大になります。これは実装bugの場合も、ill-conditionedな問題を忠実に表した場合もあります。「condition numberが悪い」とは、入力の小さな摂動が出力の大きな変化になる性質をいいます。algorithmの安定化だけで、問題そのものの悪条件を消すことはできません。

現在のraw sumsはさらに丸めを増幅し得ます。xとyを中心化してからcovariance/varianceを計算する参照版と比較します。r²については、constantなyに対して0を返すというpolicyを持つ一方、中間演算のoverflowや非有限化を最終postconditionが完全には遮断しません。成功値なら必ずfiniteかつ0..1という契約を期待するcallerは、その契約が現状のsourceと一致しているかをtestで確認すべきです。

interceptの異常だけが目立つ場合、大きなx平均に小さな傾き誤差を掛けるため、傾きのわずかな差が切片で増幅されます。傾き、x平均、y平均を別々に見ます。表示桁を減らして「直った」ように見せるのではなく、予測値の誤差とparameterの誤差を分けて評価します。

### 35.10 histogramの境界件数が一つずれる

各bucketは通常`min <= x < max`、最後だけ`min <= x <= max`です。共有境界の値は後ろのbucketへ入り、全体の最大値だけ最後へ入ります。この規則を知らず全bucketをclosed intervalとして数える参照実装とは、境界ごとに差が出ます。bucket定義、sort順、最後の判定をsourceで確認します。

gapは構築時に禁止されません。隣接bucketの間に値が落ちると、集計中にout-of-range errorとなります。error発生までに内部countが更新されていても、公開結果は捨てられるためpartial histogramは返りません。overlapや重複境界はvalidation対象だが、「連続して全domainをcoverすること」は別の不変条件です。設定生成器側で保証するか、strict constructorを追加します。

labelが違うという問題では、表示labelと数値境界を分けます。labelは同一性やmembershipを決めるものではありません。翻訳、丸めた表示、単位変換により同じlabelでも異なる区間になり得ます。保存形式やAPI responseはmin/maxとinclusive policyを含め、labelだけを永続keyにしません。

### 35.11 f64とDecimalで丸め結果が違う

f64経路はhalf-away-from-zero、Decimal precision経路はnearest-evenを使います。ちょうど中間点で差が出るのは実装の不安定さではなくpolicy差です。ただしf64の`2.675`のような十進表示は二進表現で厳密な中間点でない場合があり、丸めmodeの説明だけでは結果を予測できません。入力がどの表現へ変換されたか、scale factorの乗算でoverflowしないかも見ます。

会計domainでDecimalを選んでも、外部からf64を経由してDecimalへ変換すれば、既に二進丸めが入っています。文字列から直接parseする経路と比較します。再現fixtureにはsource literal、parse path、内部scale、rounding strategyを残します。「小数点以下二桁」という要件は表示formatだけか、演算ごとのquantizationか、最終結果だけのroundかも区別します。

### 35.12 Decimal precisionが小さい値を拒む

significant digit検査は数学的な有効数字ではなく、正規化したDisplay文字列中のASCII数字を数えます。したがって`0.0012`では先行する0もcountへ含まれ、直感より多くなります。`digits`と`scale`の検証自体は0<digits<=28、scale<=digitsだが、値の判定policyは名称から想像されるものと違います。errorが出たら文字列表現を再現し、何桁が数えられたかを確認します。

この挙動を修正する場合、先行0、末尾0、整数部0、負符号、scientific notation、Decimal内部scaleをどう扱うかを仕様化します。表示文字列への依存を残すとformat変更がvalidation変更になります。mantissaとscaleから数学的桁数を計算するか、precisionを「保存可能なtotal digits」と定義するかを選ぶ必要があります。

### 35.13 currency_addが未知通貨を通す、または合計が合わない

`CurrencyCode`はuppercase化しますが、既知code集合に対するvalidationを行いません。したがって`ZZZ`も構築できます。換算tableの存在とcode型の妥当性を同一視しません。単純加算APIではcurrencyが同一かをどこで保証しているかを確認します。文字列比較だけなら、未知の通貨同士でも一致し得ます。

合計が合わない場合は、sum-then-roundとline-roundingの順序差を調べます。各明細を二桁に丸めてから足すledgerと、未丸め明細を合計して最後に丸める実装は一般に一致しません。加算は交換法則を満たしても、途中でroundを含めれば結合法則が崩れます。どちらが正しいかは税務・会計policyに依存します。API名だけから決めず、transaction boundaryと監査要件を確認します。

Decimal演算は常にResultでoverflowを返すとは限りません。大きな値や多数明細の障害では、panicの有無、checked operationの使用、最大桁数を調べます。通貨code errorと算術範囲errorを同じInvalidPrecisionへ押し込むと運用判断を誤るため、error分類も一緒に見ます。

### 35.14 compoundとNPVが予想と違う

compoundはperiod回の反復乗算です。period 0でもprincipalを返しますが、rateのDecimal変換は先に行うため、不正なrateなら失敗します。rate<-1も拒否されず、負のfactorをperiod回掛けます。金融商品として許されるrate domainと純粋な算術関数のdomainを区別します。

計算量はperiodに比例します。極端なperiodで遅い場合、I/Oやallocatorではなくloop自体が原因になり得ます。指数二乗法へ変えると乗算回数は減りますが、Decimalの有限precisionでは丸め順が変わり、結果がbit一致しない可能性があります。performance修正は互換性判断を伴います。

NPVは最初のcash flowをt=0として割り引かず、空入力は0です。callerが最初をt=1と考えると全項が一期間ずれます。rate=-1は分母が0になるため拒まれますが、error variantが金融domainを直接表すとは限りません。日付間隔が不規則なcash flowに通常のNPVを使うと意味がずれるため、XNPV相当の日時付きAPIが必要です。

### 35.15 effectが見えない、別threadで欠ける

numeric effect collectorはthread-localです。作業threadで発生したeffectを別threadからdrainしても取得できません。async runtimeでtaskがthreadを移動する環境では、論理requestとcollectorの所有threadが一致する保証を確認します。collectorはdestructive readなので、debug toolが先にdrainすれば本来のconsumerには残りません。

記録byte数は完全なheap使用量やserialization sizeではなく、実装が定義した概算です。memory accountingへ流用しません。effectが0件という観測は「処理がなかった」だけでなく、feature-off、別thread、既drain、記録対象外の経路を意味し得ます。診断ではcollector install/clear/drainの順序とthread idを記録します。

### 35.16 feature unavailableなのにlegacy symbolが成功する

checked ABIは機能不在をstructured errorにする一方、legacy symbolの一部はidentityやnullを返します。programがcrashしないことと、数値処理が実行されたことを混同しません。build時feature、呼ばれたsymbol、checked/legacy lane、返却ownerを確認します。

feature matrixの障害はsource treeだけ読んでも再現できません。`cfg`で選ばれたbranchとCargo feature展開を記録します。numeric umbrellaはdecimal、bigint、ratio、metricsを含むため、`numeric`ありの成功を個別featureなしの保証へ一般化しません。frontend manifestが関数を公開していなければ、Rust APIが存在してもReml programから到達できません。

### 35.17 診断記録の最小単位

数値障害の再現資料には、入力値だけでなく型、構築経路、iteration順序、feature、rounding、algorithm version、error projectionを含めます。統計値はdatasetの並びを変えると丸めが変わり、Decimalは文字列parseとf64変換で値が変わり、ABIはlaneでerror情報量が変わるからです。

再現を小さくするときは、症状を残す最小件数まで削ります。percentileなら補間が残る2〜4件、histogramなら問題境界と両隣、correlationならoffsetと変動を表す数件、financeならrounding差を出す二明細で十分です。巨大なproduction dumpをそのままtestへ置くより、最初に契約が分岐する値を見つける方がsourceの理解を深めます。

## 36. 現行設計から導ける代替案

ここまでの注意点は、すべてを一度に作り直す理由ではありません。現行APIは小さく、Rustの標準型から使いやすく、正常系のcostも理解しやすいです。代替案を考える目的は、どの曖昧さを型へ移し、どの互換性を残し、どのcostを受け入れるかを明示することです。

### 36.1 `Finite<T>`で非有限値を入口から除く

`Finite<f64>`を検証済みnewtypeとして導入すれば、mean、variance、correlation、regressionの内部でNaN/Infinityを繰り返し検査する必要が減ります。`Ord`やhashを安全に実装できる範囲も広がります。失敗indexをconstructorで返せば、後段の`None`圧縮より診断しやすいです。

代償は変換境界の増加です。streamから一件ずつ入るdataでは、各値のvalidation costとerror handlingがcallerへ現れます。IEEE propagationを利用したい科学計算には制約が強すぎます。したがって既存の自由なAPIを残し、strict statistics layerだけで使う段階的導入が現実的です。

### 36.2 `NonEmpty`と`Probability`でdomainを表す

空入力を許さない統計量では`NonEmptySlice`や`NonEmptyIter`を受け取れば、emptyとconversion failureを同じ`None`にまとめずに済みます。percentile pointは`Probability` newtypeによって、0..1の範囲かつfiniteであることをconstructor時に保証できます。clampが必要なUIは`Probability::clamped`、設定fileは`try_new`というように意図を分けられます。

型の追加は公開surfaceを増やします。FFIやReml frontendへ出すときのrepresentationも必要になります。まずRust内部でconstructorとconversionを整え、ABIはplain value+checked constructorにする方法があります。重要なのは名前で安全そうに見せることではなく、不正状態をどこで拒否したかをerrorに残すことです。

### 36.3 `Moments` aggregateで統計計算を共有する

count、mean、M2、min、maxを持つ`Moments`を一passで構築し、meanとpopulation/sample varianceをそこから取得します。chunk同士を結合する公式を実装すればparallel/distributed処理にも使えます。複数統計を別々にiteratorへかける重複走査を避けられます。

しかしpercentileやmodeは有限個のmomentだけから復元できません。何でも一つのaggregateへ押し込むと、結局は全sampleの保持や巨大なfrequency mapが必要になります。streaming exact、streaming approximate、materialized exactを型またはmoduleで分離します。merge順による浮動小数点差もdocumentします。

### 36.4 percentileとquantilesのstrict/lenient分離

`percentile_strict`はpの範囲外、非有限sample、空入力をtyped errorにし、`percentile_clamped`はUI向けの現在の挙動を提供します。複数pointは一度sortして全て計算し、元のrequest順と重複を保つsequence版と、clamped keyでdedupするmap版を分けます。これによりMapの自然な一意性がrequestの情報を消す問題をAPI名で表せます。

さらにalgorithm definitionをenumで選べますが、選択肢を増やすだけでは互換性が良くなりません。default方式とversionを固定し、serialized reportへmethod idを残します。過去reportの値を再生成するとき、library更新後も同じ定義を選べるようにします。

### 36.5 centered covarianceと回帰

相関と回帰は、まず平均を求め、二pass目で中心化積を加算する方式にするとraw sumsのcancellationを大幅に減らせます。iteratorを二度読めない場合はsampleを保持するか、online covariance更新を使います。pairwise/compensated summationを組み合わせればさらに誤差を抑えられます。

二passはmemoryまたは再走査costを増やし、online方式はmerge formulaと実装複雑性を増やします。新旧algorithmをlarge-offset fixtureとbenchmarkで比較し、通常範囲の互換誤差、極端範囲の改善、throughputを同時に示します。`stable`という名前だけで保証せず、finite postconditionと誤差boundをtestします。

### 36.6 typed histogram layout

bucket列を生のVecで受ける代わりに、検証済み`HistogramLayout`をconstructorで作ります。ordered、non-overlap、必要ならcontiguous、finite boundary、最終inclusiveという不変条件を一度検査します。集計はlayoutが正しいと仮定でき、data errorとconfiguration errorを分離できます。

gapを用途として許す場合は`SparseLayout`、全範囲を要求する場合は`ContiguousLayout`のように分けられます。underflow/overflow bucketを明示すれば、範囲外で全結果を捨てる代わりに監視できます。labelはpresentation metadataに留め、layout同一性はboundaryとpolicyで決めます。

### 36.7 `Money<C>`と通貨domain

amountとcurrency codeを別引数にせず、検証済みcodeを型parameterまたはruntime tagとして持つMoney型にまとめます。同一通貨だけ加算可能にし、rounding policyとminor unitをcurrency metadataへ置きます。JPYの0桁、USDの2桁という違いをcall siteのmagic numberから除けます。

為替換算は単純加算と別operationにし、rate source、timestamp、rounding、provenanceを結果へ残します。未知codeを許す拡張性が必要なら、known/otherをenumで表し、otherにはminor unitを明示させます。uppercase文字列だけより不正状態が少ないです。

### 36.8 checked Decimal演算

finance関数内部の加算、乗算、除算をchecked operationで包み、overflow、division by zero、conversion failureを別errorへ投影します。panicしないことをABI契約にできます。どのcash-flow indexまたはperiodで失敗したかをcontextに加えると、巨大な入力でも原因を絞れます。

checked化は戻り値を変えるため、既存関数を置換せず`try_` APIから始めます。既存のpanic behaviorを互換性として永続化する必要はありませんが、migration期間には明確なdeprecationとrelease noteが要ります。error metadataへ元の金額を無制限に入れず、indexとoperationを中心にします。

### 36.9 `Rate`、`Periods`、日付付きcash flow

rateのdomainをconstructorで表します。discount factor用途ならrate>-1、純粋な成長率なら別domainを選べます。periodは単なるu32ではなく頻度と期間単位を伴うことがあります。年率を月数へ直接適用する誤りを型だけで完全に防げなくても、`PeriodicRate`と`PeriodCount`で入口を明確にできます。

不規則な日付には`DatedCashFlow`とday-count conventionを受けるXNPVを別APIとして置きます。既存のNPVは、等間隔かつ先頭t=0という契約を短い名前の裏に隠さず文書化します。金融関数は式が短くても、calendar、rounding、domain契約が実装量以上に重要です。

### 36.10 typed error hierarchy

現在のStatisticsErrorとNumericErrorは診断表示へ投影できますが、複数の原因が同じvariantへ集まる箇所があります。`EmptyInput`、`NonFinite{index}`、`LengthMismatch`、`DegenerateVariance`、`OutOfRange{value}`、`ArithmeticOverflow{operation,index}`、`FeatureUnavailable`を区別すれば、callerがretry、設定修正、data quarantineを選べます。

細分化しすぎると公開ABIが硬直します。Rust内部の詳細errorと、安定した外部error codeを二層にします。diagnostic metadataは機械判定用の固定keyと、人間向けmessageを分けます。`data.stats`と`numeric`に同じ情報を重複させる場合は、互換期限とcanonical locationを決めます。

### 36.11 scoped effect collector

thread-local global queueの代わりに、scope objectを作って処理へ明示的に渡す、またはtask-local contextを使います。scope終了時にeffectsを回収すれば、別requestのdrainやthread移動による欠落を減らせます。nested scopeのmerge規則と上限も定義できます。

明示引数は関数signatureを汚すため、すべての低層数値関数へ渡す必要はありません。instrumented adapter層で記録し、pure algorithmはcontextを知らない設計もあります。計測と計算を分けるとtestが簡単になり、byte estimateの意味もadapterごとに明示できます。

### 36.12 capabilityを明示するfeature API

legacy identity fallbackはsilent degradationを招きます。起動時にcapability setを取得し、frontend/hostが必要機能を交渉します。checked symbolは常に同じ形で存在し、機能不在なら安定error codeを返します。manifest生成をCargo featureから自動検証すれば、Rust APIとReml surfaceのずれを検出できます。

互換性のためlegacy symbolを残す場合も、telemetry effectまたは一度だけのwarningでfallbackを観測可能にします。ただしlibraryが勝手にstderrへ出すのではなく、hostのdiagnostic channelへ渡します。静かな成功より、選択可能で監査可能な縮退を目指します。

### 36.13 algorithm provenance

統計reportへlibrary versionだけでなく、percentile method、variance denominator、rounding mode、feature/capabilityを記録します。数値結果を後日比較するとき、source変更による差とdata変更による差を分けられます。全てのscalarに巨大なmetadataを付ける必要はなく、job-level manifestで共有できます。

provenanceは再現性を高めますが、誤ったalgorithmを正当化するものではありません。version付き結果にもvalidationとquality metricが要ります。migration時は旧方式と新方式を同一datasetで併走させ、差の分布を示してからdefaultを切り替えます。

## 37. sourceを変更するための実践演習

以下の演習は完成codeを写す課題ではありません。各変更がどの契約を動かし、どのtest、frontend、ABI、文書へ波及するかをsource treeで追う訓練です。実装前に現行挙動のcharacterization testを置き、変更後の期待挙動を別testとして書きます。

### 37.1 標本分散を追加する

現行のpopulation varianceを置換せず、sample variantを追加します。aggregate更新は共通で、最後の分母だけcount-1となります。ただし必要件数とerror/None policyを決めます。一件ならundefinedとして`None`、二件なら計算可能です。名称、doc、frontend登録、ABI symbolが母分散と混同されないかを確認します。

testには手計算できるsmall set、translation invariance、constant data、large offsetを含めます。populationとの差が必ず見える二件または三件の入力を置きます。既存testの期待値を書き換えるだけでは、互換性を壊して追加機能を得たことになります。

### 37.2 strict percentileを追加する

pが0..1の範囲外ならclampせずerrorにし、sampleの全値がfiniteかどうかを検査します。errorにはpointまたはsample indexを含めます。既存percentileの補間式を共有しつつ、validation層を分けます。NaN sampleをsortした後に発見するのではなく、materialize直後に拒むと原因indexを保てます。

property testでは、成功したすべてのkeyがdomain内であること、境界0と1がmin/maxに対応すること、範囲外が必ずerrorになること、NaNの位置が報告されることを確認します。既存lenient APIのclamp fixtureは残し、二つの契約が意図せず再統合されないようにします。

### 37.3 rounding modeを選択可能にする

FloatとDecimalで共通の`RoundingMode`を設計し、nearest-even、half-away、toward-zero、floor、ceilのうち必要な集合を実装します。型ごとにbackendがサポートするmodeが異なるため、名前だけ合わせて結果を近似しません。中間点、負値、signed zero、large places、subnormalをtestします。

既存関数のdefaultは互換性のため維持し、新関数またはoptionでmodeを受けます。finance APIはcurrency policyからmodeを選び、callごとの自由指定を許すか検討します。表示formatのroundingと保存値のquantizationを分けます。

### 37.4 rolling averageを回復可能にする

非有限値を含むwindowだけNaNにし、その値がwindow外へ出たら有限結果へ戻る仕様を選びます。dequeには全値を保持し、finite sumとnon-finite countを別stateにします。push時とpop時にcountを更新します。InfinityとNaNを同じ扱いにするかも決めます。

testでは、異常値の投入直前、投入時、window内、排出直後のoutputを時系列で固定します。windowが1や0の場合や、短い入力も再確認します。現在のabsorbing behaviorを期待するconsumerがいる可能性があるため、既存型の破壊的変更より別policy constructorのほうが安全です。

### 37.5 contiguous histogram constructorを作る

隣接するbucket間で、前のmaxと次のminが一致することを検査します。f64の近似比較を使うと意図しないgap/overlapを許すため、境界は同じ値を共有する表現、あるいはordered finite wrapperを使います。最後のbucketだけmax inclusiveとするmembership policyをlayoutへ持たせます。

configuration errorはdata投入前に返します。集計中のout-of-rangeは本当にdataがlayout外だった場合だけになります。underflow/overflow bucketをoptionで追加するなら、conservation propertyが常に成立する設計にできます。

### 37.6 checked currency sumを実装する

各amountのcurrencyが一致することを検査し、checked_addで合計し、指定policyで一度roundします。errorには最初に不一致またはoverflowが発生したindexを入れます。空入力のcurrencyをどう決めるかが難しいため、期待するcurrencyを引数で受けるか、NonEmpty inputにします。

line-rounding版も必要なら別名にします。二つの反例をdocumentationへ載せ、どのledger conventionに対応するかを説明します。unknown currencyのminor unitを暗黙に2へせずmetadataを要求します。

### 37.7 compoundを高速化する

period回のloopを指数二乗法へ変え、乗算回数をO(log periods)にします。まず現行結果と新結果を広い範囲で比較し、Decimalの丸め順による差を測ります。bit互換が必須なら、新algorithmを別versionとして提供するか、途中roundの規則を再現できるか検討します。

benchmarkではperiodを対数scaleで増やし、conversionやsetupを分離します。periodが0や1の場合、factorが0・1・-1の場合、overflow直前の境界をtestします。速さだけでなく、checked multiplicationがどのstepでerrorを返すかも契約となります。

### 37.8 XNPVを追加する

cash flowごとに日付を持たせ、基準日からの日数を年fractionへ変換します。day-count convention、timezoneを含まないcalendar date、同日の複数flow、基準日前のflow、rate domainを決めます。通常のNPVの等間隔indexを流用しません。

既知の手計算例と外部参照を使いますが、参照softwareのday-countとroundingを明記します。date sortをAPIが行うか、入力順を尊重するかも結果に影響します。empty、duplicate date、leap yearをtestします。

### 37.9 errorへ失敗indexを加える

quantiles、correlation、regression、financeで、変換または非有限値が最初に出たindexを保持します。iteratorのenumerate位置と元collection indexが同じとは限らないため、APIが何のindexを返すかをdocumentします。filter後のordinalならそのように名付けます。

ABI diagnosticへ数値indexをmetadataとして出し、message parsingを不要にします。privacy上、値そのものは既定で含めません。checked ABIの`computation_failed`へ全詳細を潰さず、stable external codeとoptional detailを設計します。

### 37.10 DecimalとfinanceをReml surfaceへ公開する

Rust moduleが完成していることだけで公開を決めません。Reml側の型表現、literal/parse、ownership、error、feature negotiationを先に設計します。Decimalをf64として渡せば目的を失うため、文字列または専用handleのABIが必要になります。handleならclone/drop、panic containment、invalid handle testを追加します。

frontend manifest、型検査、runtime symbol、standard library document、exampleを一つのvertical sliceとして追加します。feature-off時はcompile-time unavailableにするかruntime checked errorにするかを統一します。finance APIはMoney/Rate設計が固まる前に薄いstring+number関数を正準surfaceとして固定しません。

### 37.11 演習の完了判定

各演習はcodeがcompileしただけでは終わりません。現行契約の説明、変更後の契約、negative test、property、benchmarkが必要な場合のbaseline、frontend/ABIへの影響、migration noteを揃えます。source mapのどのanchorが変わったかを記録し、本書の該当節も更新します。

## 38. 本文で使った専門語をsourceへ結び直す

用語集は検索には便利ですが、用語の意味は使われた判断の中で理解する方が確実です。本節は単独の辞書を目指すのではなく、本巻のsource読解で何を見分けるための言葉だったかを再接続します。

### 38.1 数値安定性とconditioning

数値安定性は、有限精度の丸めがalgorithmによってどれほど増幅されるかという実装側の性質です。varianceのWelford更新はraw squared sumsより安定であり、correlation/regressionのraw sumsはlarge offsetでcancellationを起こしやすいです。一方、conditioningは問題そのものの性質で、ほぼconstantなxから傾きを推定する問題はどれほど良いalgorithmでも入力摂動に敏感です。安定したalgorithmへ変えることと、悪条件の入力をwarning/errorにすることは別の対策です。

### 38.2 cancellation、overflow、underflow

cancellationは近い二数の減算で有効桁を失う現象です。raw covarianceの巨大項同士の差が例になります。overflowは表現範囲を超える現象で、f64ならInfinityになり、Decimalやintegerではpanic/error/wrapなど型とoperationによって挙動が異なります。underflowは極小値がsubnormalや0へ近づくことをいいます。どれも「精度が悪い」で一括りにせず、最初に発生する演算をsourceで特定します。

### 38.3 母集団、標本、推定量

母分散は手元の全体を母集団とみなしcountで割ります。標本分散はより大きな母集団から抽出したsampleとしてcount-1で割ります。不偏推定量という語は、繰り返し標本抽出したときに期待値が母parameterに一致する推定量を指します。現在のvarianceがcountを使うことはalgorithm detailではなく、関数がどの量を返すかという意味論です。

### 38.4 quantile、percentile、補間

quantileは分布を指定割合で区切る値を指し、percentileはその割合を百分率で表す文脈でよく使われます。本巻のAPIはpointを0..1で受けます。有限sampleでは区切り位置が要素間に来るため、補間方式が必要になります。同じ名前でも位置公式と補間が異なれば結果が変わります。sourceではsort、rank計算、lower/upper index、weightの四点を読みます。

### 38.5 medianとmode

medianは順序統計量で、sort後の中央を選びます。偶数件で中央二値をどう扱うかはpolicyです。modeは最頻値で、同率規則が必要となります。前者はordering、後者はequality/hashと入力順に依存します。型制約を読むと、なぜ一般的な教科書定義をそのまま実装できない場合があるかが分かります。

### 38.6 precision、scale、significant digits

precisionは一般には表現する有効桁の総数、scaleは小数点以下桁数を指します。しかし本実装の`digits`検査はDisplay中の数字数という固有policyを含みます。名称の一般的定義よりsourceが現在のtruthです。仕様を一般定義へ近づけるなら、値の内部mantissa/scaleと文字列表現のどちらを基準にするかを変更します。

### 38.7 rounding modeとmidpoint

midpointは丸める二候補から等距離の値です。nearest-evenは同距離なら最後の保持桁を偶数へ、half-awayは0から遠い方へ進めます。正負での挙動、二進f64が十進のmidpointを正確に表せるか、scale乗算が有限かを合わせて考えます。丸めは末尾のformat処理ではなく、finance結果の意味を変えるdomain policyになり得ます。

### 38.8 streamingとmaterialization

streaming algorithmは入力を逐次処理し、全件保持を避けられます。mean、variance、rollingはこの性質を持ちます。materializationはiteratorをVec等へ集め、sortや複数passを可能にすることで、percentileが該当します。memory O(1)という説明でもrollingはwindow分を保持し、modeはdistinct値数に比例します。何に対して定数かを明記します。

### 38.9 invariantとpostcondition

invariantは処理途中でも保つべき条件、postconditionは成功return時に保証する条件です。rollingのdeque長<=window、histogram bucketの順序はinvariant、correlation成功値がfiniteかつ範囲内という期待はpostconditionです。testは具体例だけでなく、これらを多様な入力で検査します。error return時にpartial stateを公開しないこともcontractの一部です。

### 38.10 ownershipとABI

ownershipは値を誰が解放し、呼び出し後に誰が使えるかという規則です。checked ABIが入力ownerを成功/失敗のどちらでconsumeするか、出力handleを誰がdropするかは、数式とは無関係でもruntime安全性を決めます。feature unavailable pathでもconsume規則が同じでなければleakやdouble freeが起こります。本巻のABI testは計算値だけでなくこの境界を検証します。

### 38.11 effectとdiagnostic projection

effectは数値計算そのものの返り値とは別に記録される観測可能な出来事です。thread-local collector、destructive drain、概算byte数という実装特性を持ちます。diagnostic projectionは内部errorをcode、message、metadataへ写す処理です。投影で詳細を落とすとcallerの判断能力が下がりますが、内部型をそのままABIへ露出すると互換性が硬直します。これが二層設計が必要になる理由です。

### 38.12 capabilityとfeature

Cargo featureはcompileされるcodeを選ぶbuild-time mechanism、capabilityは実行環境が利用者へ提示する機能集合です。前者が有効でもfrontend未登録ならRemlから使えず、symbolが存在してもlegacy fallbackなら実計算しない場合があります。利用可能性はCargo.toml、`cfg`、manifest、ABI behaviorの積として読みます。

## 39. 9つのanchorを横断する最終読解

本巻を読み終えた時点で、関数名の一覧ではなく、変更の因果を説明できることを目標にします。最後に各anchorを一つの保守判断へ圧縮します。

`numeric-trait-value-basic-statistics`では、抽象traitが便利な演算集合ではなく、実装可能型とerror表現を決める境界だと理解します。Numericが加算を要求しないためmedianの二値平均は自然に書けず、Floatingへの変換がmeanのfailureを圧縮します。trait変更は全implとgeneric callerへ波及します。

`numeric-precision-rounding-decimal`では、精度が単なる表示桁でなく、型変換、rounding mode、Decimalの28桁制約、独自digit policyの組合せだと理解します。同じ入力文字列でもf64経由かDecimal parseかで値が変わり、同じplacesでもmodeが違えばmidpointが変わります。

`numeric-rolling-iterator-zscore`では、iteratorの遅延実行とstate machineを読みます。window warm-up、window0、deque eviction、非有限値の吸収状態、zscoreの退化条件がoutput時系列を決めます。単一の最終値だけでは状態遷移を検証できません。

`numeric-advanced-statistics-model`では、式の数学的正しさと有限精度実装の安定性を分けます。quantileのvalidation/dedup、correlationとregressionのraw sums、r² policyを追い、成功Resultが意味のある有限値を必ず保証するかを確認します。

`numeric-histogram-bucket-policy`では、境界の開閉、last bucket特例、gap、overlap、入力順、partial failureを読みます。図で直感するだけでなく、各比較演算がどの値を次bucketへ送るかを具体例で再生します。

`numeric-finance-currency-discount`では、短い式の外側にあるdomain契約を読みます。currency validation、minor unit、rounding順、Decimal overflow、rate domain、period convention、t=0を確認し、会計上の正しさを算術の成功だけで判断しません。

`numeric-effect-error-diagnostic-surface`では、同じfailureがRust error、diagnostic metadata、checked ABI、legacy fallbackでどの程度保持されるかを追います。thread-local effectとownershipを含め、観測可能性も公開contractの一部として扱います。

### 39.1 保守者の読解checklist

新しい数値関数を読むときは、まず入力domainを列挙します。empty、NaN、Infinity、signed zero、最小/最大、重複、順序、単位、feature不在です。次にalgorithm stateと計算量を追います。全件保持か、一passか、sortするか、windowやdistinct数に比例するかを見ます。その後でrounding、overflow、cancellation、error圧縮、effect、ownershipを確認します。

変更するときは、正常例だけでなく最初に分岐する境界例をtestにします。source targetとtestを相互参照し、Rust API、frontend manifest、ABI、documentのどこが公開surfaceかを記録します。最後にbenchmarkやpropertyの証拠範囲を限定し、未確認のfeature組合せを成功件数へ混ぜません。

### 39.2 実践lab: 一つのlarge-offset datasetを全経路で読む

章末の実践labでは、`x = [1_000_000_000_000, 1_000_000_000_001, 1_000_000_000_002]`と`y = [10, 12, 14]`を共通の入力として、basic statistics、correlation、regression、diagnostic surfaceへ順に流します。値の絶対値は大きい一方で、xの変動幅は2しかありません。この組合せは数式上は単純ですが、raw sumを使う実装ではcancellationが起きやすくなります。各関数を別々の例で説明するよりも、一つの値列が変換と公開境界を通るたびに何を保持し何を失うかを比較しやすくなります。

まず`mean`と`variance`を読みます。meanのWelford更新ではcountを一増やし、現在値と旧meanの差をcountで割って新meanへ加えます。最初から巨大な総和を作って最後に3で割る方式より、途中sum overflowや桁落ちを抑えられます。varianceもM2を逐次更新するため、`sum(x*x) - sum(x)^2/n`という差の大きい二数を最後に引きません。手計算ではmeanが`1_000_000_000_001`、母分散が`2/3`となります。test oracleではdecimal literalの完全一致を無理に要求せず、実装がf64へ変換する位置と許容誤差を明記します。

同じxを`percentile`へ渡すと事情が変わります。iteratorはmaterializeされ、f64へ変換された値がsortされます。p=0.5なら中央要素を選びますが、p=0.25ならrank、lower/upper index、weightを通じて補間します。Welford stateは再利用されません。値が2^53を超えるfixtureへ拡張すると隣接整数が同じf64へ丸められ、sort後にdistinctnessを失い得ます。large-offsetという同じ言葉でも、varianceではcancellation、percentileではrepresentation collapseが主なriskになります。

`quantiles`ではrequested pointをMap keyへ入れる前後を追います。0.25を二回要求しても結果containerが一意keyなら一件へ畳まれます。入力値列のduplicateとquantile requestのduplicateは別問題です。前者はdistributionの重みとして残す必要があり、後者はAPIがsequenceかmapかで保持方針が変わります。labでは結果値だけでなくrequest件数とresult key件数を記録し、dedupが計算前か後かをsourceで確認します。

次に`correlation(x, y)`を実行します。数学上は完全な正の線形関係で相関は1です。しかし、`n*sum_xy - sum_x*sum_y`と`n*sum_x2 - sum_x^2`を使うraw sums方式では、非常に大きく互いに近い値の差を取ることになります。丸めによってdenominatorが0、負、非有限になる可能性があります。return型がOptionまたはResultであっても、成功値のpostconditionとしてfiniteかつ[-1,1]の範囲内であることを必ず検査しているかを読みます。clampだけで1へ押し戻す実装は、丸めによるわずかな範囲超過には有効でも、計算自体が意味を失った場合を隠してしまいます。

`linear_regression`も同じraw sumsを使う場合、傾き2、切片`10 - 2*1_000_000_000_000`という大きな負値を求めます。傾きが正しくても切片計算で誤差が増幅されます。r²をcorrelationの二乗から作るか、residual sumから作るかでもfailureが異なります。labではslope、intercept、prediction at mean x、r²を別々にassertします。predictionが元のy meanへ戻るかを見ると、slopeとinterceptの誤差が相殺されているだけのcaseも発見できます。

安定化patchの比較対象として、xとyの平均を先に求め、中心化した`dx`と`dy`の積を加算する二pass版を用意します。元版と新版をsmall centered data、large-offset data、constant x、non-finite、length mismatchへ適用し、large-offsetだけを改善して通常dataを壊していないかを確認します。iteratorを二度走査できないsurfaceなら、一度Vecへmaterializeするcostを受け入れるか、online covariance stateを使うかを選びます。algorithm変更を「精度向上」の一語で済ませず、allocation、pass数、mergeability、error policyを同時に記録します。

このdatasetをDecimalへ渡す経路も分けます。整数からDecimalを直接構築する場合と、いったんf64にしてからDecimalへ変換する場合では、入力precisionが異なります。Decimalを使ったという事実だけでは、前段のbinary roundingで生じた誤差は回復しません。`PrecisionValue`やroundingを適用するなら、変換前、各中間演算、最終表示のどこでquantizeするかを記録します。金融関数のsum-then-roundとline-roundingの差と同じく、丸め位置が結果の契約です。

failureを公開surfaceまで追うときは、RustのStatisticsError、GuardDiagnostic、checked ABI error、legacy fallbackを同じ表へ潰しません。large-offsetでnon-finiteになった場合、内部errorがindexやoperationを持つか、diagnostic codeがstability failureを区別するか、checked ABIがstructured metadataを残すか、legacy laneがnullやidentityへ縮退するかを一段ずつ見ます。feature-offのUnavailableと計算中のNonFiniteを同じ外部codeにすると、callerはbuild設定変更とdata quarantineを選べません。

effect collectorもlabに含めます。計算threadでeffectをdrainし、algorithm名、概算byte、成功/失敗が何件記録されたかを見ます。別threadでdrainして得た0件を「pure calculationだった」とは解釈しません。二pass安定版がtemporary Vecを持つならbyte estimateが増えるべきか、pure algorithm層はeffectを知らずadapterだけが記録するかを設計します。性能改善の比較では、execution timeだけでなくallocationとobserver costも分離して確認します。

最後にcharacterization testの順序を固定します。第一に現行small dataの期待を保存します。第二にlarge-offsetで現れる誤差またはfailureを再現します。第三に新algorithmのpostconditionを赤testとして置きます。第四にfeature-on checked ABIとdefault feature-off fallbackを別binaryで確認します。第五にfrontend manifestから新APIへ到達できるかを確認します。Rust unit test一件がgreenでも、Remlから呼べずABI ownerが壊れていればsource変更は完了していません。

このlabの狙いは特定の数値を暗記することではありません。一つのdatasetを保ったまま、streamingとmaterialization、stable updateとraw sum、binary/Decimal表現、typed errorとprojection、featureとcapabilityを切り替えることで、結果差のownerを特定します。読者が別のnumeric関数を追加するときも、値のdomain、変換位置、state、postcondition、公開laneを同じ順で問えます。

### 39.3 本巻が提供する到達点

読者はNumeric/Floating traitからprimitiveとDecimal実装へ降り、basic/advanced statistics、rolling state、histogram、finance、error/effect、feature ABIまでsource上の経路を辿れます。平均やNPVの式を知るだけでなく、なぜ`None`になり、どこでNaNが残り、どの境界がinclusiveで、どのroundingが選ばれ、なぜRustに存在する関数がRemlから呼べないのかを説明できます。

完全解説とは、全行を同じ密度で言い換えることではありません。設計判断が集中する行、境界値で意味が変わる分岐、型とfeatureが到達可能性を変える接合部を、読者が自力で再発見できる形にすることです。本巻の9 targetと7 anchorは、そのための地図です。地図を使って未掲載のnumeric関数を開いたときにも、入力契約、状態、数値誤差、failure、公開surfaceという同じ問いを適用できれば、本巻は一冊の技術書として役割を果たしています。

次巻ではruntimeのparse/format境界へ進みます。そこでは文字列が型付き値へ変わる地点、localeや文法、failure位置、allocation、ABI ownershipが主題になります。本巻で扱ったDecimalの文字列変換、CurrencyCodeの正規化、diagnostic projectionはその接続点です。数値の意味がparse前後で変わらないことを確かめるためにも、本巻のrepresentationとdomain contractを次巻へ持ち越します。
