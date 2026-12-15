# Remlコンパイラ・ソースコード完全解説 V16

## runtime stdlib numeric・statistics・finance

基準コミット: `1c7eaf54e1e0d957eaa04a1e3d22f9ebbead3c77`

## 0. 数字は同じに見えても契約が違う

`1`、`1.0`、`Decimal::ONE`は数学では同じ値を指せます。しかしprogramの中では、表現できる範囲、丸め、比較、overflow、NaN、memory costが違います。さらに「平均」という一語も、入力を一度ずつ読むのか全件保存するのか、母分散か標本分散か、空列を`None`にするかerrorにするかで契約が変わります。数値libraryのsourceを読むとは公式を確認するだけではありません。値の表現、algorithm state、入力検証、失敗後state、公開surfaceを一続きで追うことです。

V16は`runtime/src/numeric/`の九fileを一冊として読みます。入口の`mod.rs`はprimitive、Decimal、BigInt、BigUint、BigRationalを`Numeric`へ載せ、平均・分散・percentile・median・mode・rangeを提供します。`precision.rs`はbinary floatとDecimalを同じ`Precision` enumから分岐させます。`iter.rs`は移動窓、`statistics.rs`はquantile・相関・回帰、`histogram.rs`は区間集計、`finance.rs`は通貨・複利・現在価値を担います。`effects.rs`と`error.rs`は計算のmemory観測と失敗の診断投影を横断します。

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

「正しい答え」は一種類ではありません。`variance`はcountで割る母分散を返し、count-1で割る不偏標本分散ではありません。`median`は偶数個の平均ではなくlower medianを返します。`percentile`は範囲外pointを拒否せず0から1へclampします。これらはsource上の具体的なpolicyです。利用者が別の定義を期待しているならbugに見えるが、変更には互換性判断が要ります。本巻はまず現行policyを正確に取り出し、その上で代替設計を比較します。

### 0.1 walkthrough 1: `1,2,3,4`の分散
<!-- walkthrough -->

`variance`はWelfordの`m2`を4で割り、1.25を返します。標本分散なら3で割って約1.6667になります。test `mean_and_variance`は1.25をassertしており、現行契約が母分散であることを固定します。関数名だけでは分母を判断できません。

### 0.2 walkthrough 2: `1,2,3,4`のmedian
<!-- walkthrough -->

sort後`[1,2,3,4]`、midは2です。偶数branchは`mid - 1`を選び2を返します。2と3の平均2.5ではありません。整数型にも同じgeneric関数を使える代わりに、平均を作る除算契約を要求しない設計です。

### 0.3 walkthrough 3: 金額の`1.005`
<!-- walkthrough -->

USD scale 2へ`currency_add`で丸めるとDecimalの`MidpointNearestEven`を使います。binary `f64`の`round_to`は`round()`相当で、midpointは0から遠ざかります。値のbinary表現差も加わるため、同じ文字入力から同じ最終値になるとは限りません。通貨計算がDecimalに隔離される理由の一つです。

### 0.4 本巻の「完全解説」

3,671行を逐語訳するのではありません。九targetのowner、七anchor、主要式、全公開分岐、代表test、feature/ABI consumerを結びます。単純builderはまとまりとして扱う一方、Welford更新、sort、rounding、window、raw sums、bucket validation、discount loop、diagnostic projectionは中間stateを追います。sourceにない数値保証や金融domain規則は補いません。

## 1. 九つのownerと三つの公開面

最初にfile名を機能一覧として覚えるより、変化するstateのownerを探します。`mod.rs`はtraitとbasic statisticsのowner、`precision.rs`は表現変換、`iter.rs`は`VecDeque` window、`statistics.rs`はsample集約、`histogram.rs`はbucket state、`finance.rs`はcurrency tableとdiscount、`error.rs`は診断metadata、`effects.rs`はTLS effectです。`decimal.rs`は新しいDecimal型を実装するのでなく、外部crate型を再公開しReml traitへ接続するadapterです。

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

同じcodebaseに三つの公開面があります。第一はRustの`reml_runtime::numeric`で、generic traitやDecimal/financeまで含みます。第二はfrontend shared manifestの`std.math`で、Floatを中心にround、mean、rolling average、variance、percentile、z-score、quantiles、histogram、correlation、linear regressionを登録します。第三はruntime ABIで、legacy symbolとchecked v1 envelopeがあります。この三面を同一視しません。

`numeric` featureは単一algorithm flagではありません。Cargo manifestでは`decimal`、`bigint`、`ratio`、`metrics`を束ねます。`ratio`自身も`bigint`を要求します。したがって`--features numeric`の35 test成功は、default構成の保証でも、decimalだけを有効にした構成の全保証でもないです。

### 1.1 walkthrough 4: `CurrencyCode`をRemlから探す
<!-- walkthrough -->

Rust moduleは`CurrencyCode`と`currency_add`を再exportします。しかしfrontend `apply_std_math_manifest`には通貨memberがありません。Rustで呼べる事実から、Reml sourceで`std.math.currency_add`が型付け・link可能だとは結論できません。本巻はfinance実装を説明するが、canonical Reml routeは未確認として残します。

### 1.2 walkthrough 5: featureなしのround
<!-- walkthrough -->

legacy `std.math.round_to` symbolはnumeric featureなしで入力値をそのまま返すfallbackを持ちます。一方checked v1は`runtime.feature.unavailable`を返します。前者は結果だけを見ると「丸め済み」と誤認でき、後者は機能不足を構造化します。consumerがどちらのABIを使うかでfailure semanticsが変わります。

### 1.3 walkthrough 6: featureなしのhistogram
<!-- walkthrough -->

legacy histogramはnull pointerを返します。checked ABIはstatus 1とfeature unavailable codeを返します。nullがempty、error、feature不足のどれかをcall siteが別途知る必要があるlegacy契約に対し、checked envelopeは理由を保持します。

### 1.4 source mapの読み方

algorithmを変えるとき、ownerだけで終わりません。たとえばquantile policyを変えるなら`statistics.rs`、`mod.rs`の単一percentile、frontend surfaceの説明、ABI payload key、test、benchmark、diagnostic contextを見ます。丸めを変えるならprecision、finance、legacy/checked scalar ABI、通貨testへ波及します。owner mapは編集fileを一つに絞る表ではなく、契約の伝播方向を示す地図です。

## 2. Numericは演算traitではなく最小値契約である

`Numeric`という名前から、加減乗除をすべてsupertraitに持つ型を想像しやすいです。実際の定義は`PartialOrd + Clone`に、`zero`、`one`、`abs`、`clamp`だけを要求します。算術operatorは`Floating`側が追加します。したがってmedian、mode、rangeのように除算を必要としないalgorithmはNumericを基礎にでき、mean/variance/percentileはFloatingを要求します。

```rust
pub trait Numeric: PartialOrd + Clone {
    fn zero() -> Self;
    fn one() -> Self;
    fn abs(self) -> Self;
    fn clamp(self, min: Self, max: Self) -> Self;
}
```

「数値」はRustの標準markerではなく、このruntimeが選んだ最小契約です。`zero`/`one`はalgorithm初期値、`abs`は符号処理、`clamp`はpercentileやfacadeで使います。型ごとのoverflowやNaN policyはtrait自身に書かれていません。generic codeが同じmethodを呼べても、failure modeまで同じとは限りません。

### 2.1 signed primitive implementation

macroは0、1、標準`abs`、手書きclampを実装します。clampのboundsは`debug_assert!(min <= max)`だけです。debug buildでは逆boundがpanicし、release buildではassertが消え、valueと比較したbranchによりminまたはmaxが返り得ます。この契約を`Result`として表現しません。

### 2.2 walkthrough 7: 正常clamp
<!-- walkthrough -->

`Numeric::clamp(10_i32,0,5)`はself > max branchで5を返します。`-2,-1,3`はself < minで-1、範囲内2なら2です。値をconsumeするがprimitiveではCopyなのでcall site上の差は見えにくいです。

### 2.3 walkthrough 8: 逆bound
<!-- walkthrough -->

`clamp(5_i32,10,0)`はdebugでは`min <= max` assertionに失敗します。releaseでassertがなければ最初の`5 < 10`がtrueとなり10を返します。数学的な区間が存在しないのに値を返すため、build profileで観測が違います。checked ABIはpanicをcatchできるがreleaseの非panic結果をinvalidとは判定しません。

### 2.4 walkthrough 9: signed minimum
<!-- walkthrough -->

`i32::MIN.abs()`は正のi32へ表現できません。Numeric traitはchecked absを要求せず標準methodへ委譲します。debug/release overflow policyに依存し、`NumericError`へ変換されません。generic algorithmが全signed値でtotalだと仮定してはなりません。

### 2.5 unsignedとbig values

unsignedのabsはidentityです。BigUintも同じです。BigInt/BigRationalのabsは0と比較して負ならunary minusを適用し、固定幅minimum問題を持ちません。BigInt/BigUintは`bigint` feature、BigRationalは`ratio` featureでのみ実装されます。

### 2.6 walkthrough 10: BigRationalのclamp
<!-- walkthrough -->

1/2、2、4を作り、4を[1/2,2]へclampすると2になります。分数をf64へ変換せずexact comparisonします。一方BigRationalはFloatingを実装しないため、generic meanやvarianceには直接使えません。Numeric実装があることは全統計API対応を意味しません。

### 2.7 floatのclamp

f32/f64のNumeric clampは標準float `clamp`へ委譲します。NaNや逆boundに対する標準methodのpanic/NaN semanticsを継承します。整数macroの手書きbranchとは実装が違います。free関数`numeric::clamp`は単にtrait methodを呼び、追加validationをしません。

## 3. Floatingと全順序・変換

meanや補間には加減乗除とcount変換が要ります。`Floating`はNumericにClone/PartialOrdと四operatorを重ね、`from_usize`、`try_from_f64`、`to_f64`、NaN/Infinity判定、`total_cmp`を要求します。名前はfloatingだがDecimalも実装します。要点はIEEE形式かどうかではなく、統計algorithmが必要とする操作集合です。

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

`OrderedFloat`は別のwrapper型ではなく、`Floating`と同値のcompat traitです。blanket `impl<T: Floating> OrderedFloat for T`により自動付与されます。一方statistics.rsの`QuantilePoint`はexternal crateの`ordered_float::OrderedFloat<f64>` type aliasです。同じ綴りのtraitとwrapperを混同しません。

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

`from_usize`は`as` castです。巨大usizeをf32へ変換するとexact integerを失うがerrorになりません。`try_from_f64`は入力がfiniteならf32/f64へcastしてSomeを返します。f64としてfiniteでもf32範囲を超える値はcast後Infinityになり得るが、cast結果のfinite再検査はないです。名前の「try」は完全なrange checkを意味しません。

### 3.2 walkthrough 11: finite f64からf32
<!-- walkthrough -->

非常に大きい有限f64を`<f32 as Floating>::try_from_f64`へ渡します。入力の`is_finite`だけを見てSomeを作り、`as f32`がInfinityになり得ます。call siteがSomeならfiniteと仮定すると契約を越えます。境界testは入力と変換後の両方を見る必要があります。

### 3.3 total_cmp

f32/f64は標準`total_cmp`へ委譲し、NaN payloadやsigned zeroを含む全順序を得ます。これはPartialOrdの数学的順序とは異なります。percentileはこの全順序でsortするためNaNも並べられるが、入口でpercentile parameterのNaNしか拒否せずsample NaNを明示拒否しません。basic percentileとadvanced quantilesのvalidation差になります。

### 3.4 walkthrough 12: `-0.0`と`+0.0`
<!-- walkthrough -->

PartialEqでは等しいが`total_cmp`は順序を与えます。percentile sortの位置に影響し得る一方、補間結果では通常0になります。quantile Map keyのOrderedFloatがsigned zeroをどうhash/orderするかはexternal wrapper契約も読む必要があります。

### 3.5 DecimalのFloating adapter

DecimalはNaN/Infinityを表現しないため両判定は常にfalse、`total_cmp`はexact `cmp`です。`from_usize`はusizeをu64へcastしてDecimalへします。現行targetでは通常lossしないが、型としてはusize幅をu64へ固定します。`try_from_f64`はrust_decimalの変換結果をOptionで返します。

`to_f64`は変換失敗時、符号に応じてInfinityを返すfallbackを持ちます。Decimalの通常範囲はf64のfinite範囲内だが、source contractとしてfailureをerrorでなくsentinelへ写す点が重要です。後続percentileはこのf64をrank計算に使います。

### 3.6 walkthrough 13: DecimalはNaNを持たない
<!-- walkthrough -->

Decimal percentile parameterの`is_nan`は常にfalseです。範囲外Decimalはclampされ、`to_f64`へ進みます。binary floatのNaN early returnと同じbranchを型上は通るが、到達可能stateが違います。

## 4. primitive・Decimal・BigInt・BigUint・BigRational

numeric featureは複数表現を同時にcompileするが、同じfunction setをすべてへ提供しません。primitive整数はNumericとPrecisionValue、primitive floatはさらにFloating、DecimalはNumeric/Floating/PrecisionValue、BigInt/BigUint/BigRationalはNumericだけです。このmatrixを先に持つと、generic boundがなぜ違うか読めます。

| 型 | Numeric | Floating | PrecisionValue | NaN/Inf | 主なrisk |
| --- | --- | --- | --- | --- | --- |
| signed int | yes | no | yes | no | minimum abs、固定幅overflow |
| unsigned int | yes | no | yes | no | fixed-width overflow |
| f32/f64 | yes | yes | yes | yes | rounding、NaN、Infinity、cancellation |
| Decimal | yes | yes | yes | no | 28桁制約、変換loss、算術overflow |
| BigInt/BigUint | yes | no | no | no | allocation、巨大値 |
| BigRational | yes | no | no | no | allocation、denominator cost |

`decimal.rs`は`rust_decimal::Decimal`をtype wrapperにせず`pub use`します。利点は外部crateのoperator、constructor、normalize、roundingを直接使えることです。代わりにReml固有の不変条件をconstructorで強制できず、外部crate APIのsemver/behaviorがruntime契約へ入りやすいです。

### 4.1 walkthrough 14: Decimal 1.23
<!-- walkthrough -->

`Decimal::new(123,2)`はmantissa 123とscale 2から1.23を作ります。本runtime独自fieldへ変換せず外部typeそのものを返します。`normalize`により末尾zeroを落とす操作もrust_decimal semanticsです。

### 4.2 walkthrough 15: Decimal mean
<!-- walkthrough -->

1.0、3.0、5.0、7.0をDecimalとしてWelfordへ渡します。countをDecimalへ変え、delta/countをDecimal divisionし、最終4を返します。testはvariance 5もassertします。binary floatの誤差を避けられる一方、各除算のDecimal scale/rounding上限へ依存します。

### 4.3 arbitrary precisionという語

Precision enumに`Arbitrary`があるが、Decimalが任意桁になるわけではありません。このvariantは追加の精度制限を適用せず値をそのまま返す意味です。BigIntは値域が任意精度でもPrecisionValueを実装しません。同じ「任意精度」という言葉をAPI optionと表現型の性質で分けます。

### 4.4 source変更の入口

新しい数値型を追加するなら、Numericだけで足りるか、Floatingのf64往復を安全に定義できるか、PrecisionValueを実装するかを別々に判断します。すべてを実装してAPI数を増やすことが正解ではありません。exact rationalへ`to_f64`を要求すると、generic percentileのためにprecision lossを受け入れる設計になります。

<a id="numeric-trait-value-basic-statistics"></a>

## 5. lerpとclampの境界

`lerp(start,end,t)`は`start + (end - start) * t`をそのまま評価します。tを0から1へclampしません。外挿を許します。operator評価順と型のoverflow/roundingをそのまま受けます。整数はFloatingでないため利用できません。

```rust
pub fn lerp<T>(start: T, end: T, t: T) -> T
where T: Floating {
    let span = end - start.clone();
    start + span * t
}
```

### 5.1 walkthrough 16: midpoint
<!-- walkthrough -->

0、10、0.5ならspan 10、product 5、result 5です。test `lerp_midpoint`がこの正常系を固定します。cloneはstartをsubと最後のaddで二度使うため必要になります。

### 5.2 walkthrough 17: extrapolation
<!-- walkthrough -->

t=1.5なら15を返します。APIはinvalid parameterにしません。animationの補間だけを想定したcallerが範囲制限を望むなら事前clampが必要だが、NaN/inverted bound policyも同時に決めます。

### 5.3 walkthrough 18: 大きい値のspan
<!-- walkthrough -->

startが大きな負値、endが大きな正値なら`end - start`が先にoverflow/Infinityへ進む可能性があります。数学的に中点が表現可能でも式の評価順で失います。`start*(1-t)+end*t`にも別の誤差があります。現行sourceは安定化式やchecked arithmeticを選びません。

free `clamp`は`value.clamp(min,max)`だけで、範囲validationやNumericErrorを追加しません。checked ABIはunwindを捕捉するが、NaN resultやrelease-only inverted-bound結果をsemantic errorへ変えません。この「panic safety」と「数値妥当性」の差を保ちます。

### 5.4 walkthrough 19: NaN value
<!-- walkthrough -->

f64 valueがNaN、boundsが0と1なら標準float clampの結果はNaNとして伝播します。`Result`ではありません。後続がfiniteを必要とするならcallerが検査します。Numeric traitの存在だけで有限値型にはなりません。

## 6. meanのWelford更新

平均はすべての値を足して最後に割る実装ではありません。Welford型の逐次更新を使います。stateは`count`と`mean`だけで、各値xについて新count n、delta=x-mean、次mean=mean+delta/nとします。全量Vecを持たず一回のiterationで終わります。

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

初期(0,0)ということです。1でn=1、delta=1、mean=1ということです。2でn=2、delta=1、mean=1.5ということです。3でn=3、delta=1.5、mean=2ということです。EOFでcount>0なのでSome(2)を返します。

### 6.2 walkthrough 21: empty
<!-- walkthrough -->

foldは初期stateのまま成功しcount 0ということです。最後のbranchでNoneになります。StatisticsError::InsufficientDataではありません。basic statisticsはOption、advanced statisticsはResultというAPI層の差があります。

### 6.3 walkthrough 22: singleton
<!-- walkthrough -->

値7なら一回目でmean 7、Some(7)を返します。varianceとは異なりsingletonを有効とします。空とalgorithm失敗をどちらもNoneへ縮約するため、Iterの`try_fold(...).ok()?`がErrになった場合もemptyと同じ外形になります。

### 6.4 Iter failureの情報損失

closure自身は常に`Ok`を返すが、Iter::try_foldが内部errorを伝える可能性があります。`.ok()?`でerror detailを捨てNoneへします。call siteは「入力が空」と「iterationに失敗」を区別できません。V13のIter error contractと本関数のprojection点を結ぶ必要があります。

### 6.5 walkthrough 23: large offset data
<!-- walkthrough -->

1e12付近の小差を単純sum/countするとlow bitsを失いやすいです。逐次deltaを使うmeanは改善します。benchmarkもlarge drift sampleを生成します。ただしWelfordだからあらゆるoverflowを防ぐわけではなく、入力やdeltaがInfinityになれば結果も非有限になり得ます。meanはfinite validationをしません。

### 6.6 countの境界

`count + 1`はchecked/saturatingでないです。現実的memoryを持たないlazy iteratorならusize上限まで進む理論的可能性があります。`from_usize`も型ごとのlossを持ちます。長大stream保証を主張するならcount overflowとf32 count precisionを別途扱う必要があります。

## 7. varianceのM2とpopulation contract

varianceはstate `(count, mean, m2)`を持ちます。各値について更新前meanとの差delta、新meanとの差delta2を求め、`m2 += delta * delta2`とします。最後にm2/countを返します。この更新は単純な`E[x²]-E[x]²`より cancellationに強いです。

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

1の後mean=1,m2=0ということです。2の後mean=1.5,m2=0.5ということです。3の後mean=2,m2=2ということです。4の後mean=2.5,m2=5ということです。count 4で割り1.25を返します。各段のm2は平均との差平方和に対応します。

### 7.2 walkthrough 25: empty
<!-- walkthrough -->

count 0なので`count < 2` branchでNoneということです。divisionへ進みません。

### 7.3 walkthrough 26: singleton
<!-- walkthrough -->

count 1、m2 0でもNoneを返します。母分散の定義だけなら0を返せるが、現行policyは最低2 sampleを要求します。testはこの境界を直接固定していないため、変更時に追加すべきcaseです。

### 7.4 populationとsample

分母はcountであり、count-1ではありません。function名にpopulationがなく、doc exampleが1.25を示すことで初めて分かります。別APIとしてsample varianceを追加するなら、同じm2 stateを共有し分母と最低件数を分ける設計ができます。

### 7.5 walkthrough 27: Decimal variance
<!-- walkthrough -->

Decimal 1,3,5,7はmean 4、m2 20、count Decimal 4、variance 5となります。divisionはDecimal semanticsで行います。割り切れないdatasetでは中間meanのscale/roundingが最終m2へ影響し得るため、exact rational Welfordとは違います。

### 7.6 non-finite input

varianceは`is_nan`/`is_infinite`を呼びません。NaNはstateへ入り、その後のmean/m2を汚染し、最終Some(NaN)になり得ます。advanced correlationは入口でfiniteを拒否します。basic/advancedという名前だけでvalidationを統一的に期待しません。

## 8. percentile・medianのsortと補間

mean/varianceと違い、percentileは全値をVecへcollectしsortします。入力順を失い、O(n) memoryとO(n log n)時間を使います。collect後、`record_mem_copy(len * size_of::<T>)`でTLS mem effectを記録します。ただしこれは実allocation capacityやallocator callを測った値ではありません。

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

parameterがNaNならcollect前にNoneを返します。そうでなければvaluesをcollectし、emptyはNone、singletonはparameterに関係なくその値を返します。複数値ではsort後、pを0..1へclampしf64へ変換します。range外をerrorにしません。

### 8.2 walkthrough 28: `[10,30,20,40]`, p=0.5
<!-- walkthrough -->

sortで[10,20,30,40]ということです。steps=3、rank=1.5、lower=1、upper=2、weight=0.5ということです。20+(30-20)*0.5=25を返します。

### 8.3 walkthrough 29: p=-1
<!-- walkthrough -->

pはzeroへclampされ、rank 0、最小値を返します。InvalidParameterにはなりません。advanced quantilesも各pointをclampするため同じ基本policyを持つが、non-finite検査とresult型は異なります。

### 8.4 walkthrough 30: p=2
<!-- walkthrough -->

oneへclampし最大値を返します。callerがtypoで95を0.95の代わりに渡しても最大値として成功します。ergonomicな許容と入力error発見のtrade-offです。

### 8.5 walkthrough 31: p=NaN
<!-- walkthrough -->

parameterの`is_nan`で即Noneになり、iteratorをconsumeしません。所有されるIterがclone/shared cursorかにより、その後利用できるかはV13のIter semanticsへ依存します。少なくともVec allocationとnumeric mem effectは発生しません。

### 8.6 sample NaN

sample側はfinite validationしません。f64 total_cmpでsortでき、interpolationがNaNへ触れるとNaNを返し得ます。advanced quantilesはsample非有限をStatisticsErrorへします。似たAPI間でerror strictnessが違います。

### 8.7 median

medianもcollect、mem effect、sortを行うがboundは`Numeric + PartialOrd + Clone`です。sort comparatorは`partial_cmp(...).unwrap_or(Ordering::Equal)`ということです。比較不能な値、典型的にはNaNをEqualとして扱います。total orderではないため、NaNを含む位置は入力順とsort実装に影響され得ます。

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

[8,2,3,2,7,9]は6件なので実はeven branchとなりsort [2,2,3,7,8,9]からindex2の3を返します。testが「median」と呼ぶ値はlower medianです。

### 8.9 walkthrough 33: two values
<!-- walkthrough -->

[10,20]ならmid=1、index0の10を返します。percentile p=.5なら15になります。同じ「中央」を求める二APIが異なる定義を持ちます。

### 8.10 walkthrough 34: medianにNaN
<!-- walkthrough -->

[1,NaN,2]ではNaNとの比較をEqualとし、数学的sortを保証しません。中央がNaNかfiniteかは並びに依存し得ます。finite dataset前提を型が表さず、errorも返しません。

## 9. mode・range・IterNumericExt

modeはHashMapで値ごとに`(count, first_seen_index)`を持ちます。現在のbest countを超えたとき、または同countでより早く初出したときbestを更新します。複数modeでは最初に観測した値を選びます。sort順やhash iteration順には依存しないよう明示的なindexを保存します。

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

[3,1,3,2,2,3]では3のcountが1→2→3と増え、最終best 3になります。HashMapにはcloneしたkeyを所有し、bestにも値を保持します。

### 9.2 walkthrough 36: tie
<!-- walkthrough -->

[2,1,1,2]では最終countは両方2ということです。2のfirst_seen 0、1は1なので2を返します。後に同数へ追いついた順ではなく、列全体で最初に現れた値が優先されます。

### 9.3 modeの型境界

`Eq + Hash`を要求するためf64には直接使えません。NaNやsigned zeroを含むHash/Eq policyをtrait側で決めていないためです。DecimalはEq/Hashを実装していてもscaleの異なる等価値のhash semanticsはexternal crate契約を確認する必要があります。

### 9.4 range

rangeは最初の値をmin/maxへ置き、一回の走査で更新します。`Ord`を要求するためf64には使えません。NumericがPartialOrdだけなのにrangeでOrdを追加するのは、比較不能値を黙って無視しないための型境界と読めます。

### 9.5 walkthrough 37: empty range
<!-- walkthrough -->

最初の`next()?`でNoneを返します。min/maxのsentinelを使いません。empty mode/median/meanと同じOption外形だが内部resource costは異なります。

### 9.6 walkthrough 38: singleton range
<!-- walkthrough -->

[7]ならfirstをcloneしてmin、元値をmaxへ置き、(7,7)を返します。後続loopは空です。

### 9.7 walkthrough 39: ordered integers
<!-- walkthrough -->

[3,1,5,2]を走査し、1でmin更新、5でmax更新、2は両方維持、(1,5)となります。cloneは更新時だけ行われます。

`IterNumericExt`は新algorithmを持たず、各methodをfree関数へ転送するfacadeです。Iterをmethod syntaxでconsumeできるが、error/strictnessは変わりません。cloneしたIterが独立cursorか共有cursorかはprelude Iterの実装に従います。

### 9.8 walkthrough 40: extension mean
<!-- walkthrough -->

`iter.mean()`は`crate::numeric::mean(self)`へそのまま進みます。別のoptimized pathではありません。source reviewでfree関数とextension methodを二つの実装として重複修正しません。

### 9.9 basic statisticsの設計輪郭

mean/variance/rangeはstreaming、percentile/median/modeは全量または頻度stateを持ちます。emptyやiteration errorはOptionへ縮約し、NaN validationは不統一です。この軽量facadeは使いやすいが、data quality contextが必要な処理にはadvanced StatisticsError APIが向きます。次節以降は精度指定と構造化失敗へ進みます。

<a id="numeric-precision-rounding-decimal"></a>

## 10. Precision enumとPrecisionValue dispatch

数値の精度には少なくとも二つの意味があります。binary floatの表現幅をf32/f64へ揃えることと、十進数のscaleと総桁数を制限することです。`Precision`はこの二つを一enumへ収めます。

```rust
pub enum Precision {
    Float32,
    Float64,
    Decimal { scale: u8, precision: u8 },
    Arbitrary,
}
```

`Float32` / `Float64`は保存形式または演算幅への変換を表します。`Decimal { scale, precision }`のscaleは小数点以下桁数、precisionは許容する桁数です。`Arbitrary`は値を変えません。先に触れたとおり、任意精度型へ変換するvariantではありません。

`with_precision`はgeneric functionだが、仕事は`PrecisionValue::apply_precision`へdispatchするだけです。`round_to`と`truncate_to`も同traitの別methodへ進みます。Numericが値の最小契約、PrecisionValueが表現制約の契約であり、両traitは独立しています。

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

f64へFloat32を適用すると、一度f32へcastし、再びf64へcastします。返却型はf64のままだが、情報量をbinary32相当へ落とします。f32へFloat64を適用しても、selfをf64へcastしてf32へ戻すだけなので元のf32より精密にはなりません。variant名は出力型を変えるのではなく、同じTの値をその精度へ投影します。

### 10.2 walkthrough 41: f64→Float32→f64
<!-- walkthrough -->

1.234567890123をf64として渡します。`self as f32`で下位bitを失い、そのf32をf64へ広げます。型はf64なので表示桁を増やせても、失った情報は戻りません。`with_precision`の成功はlossless変換を意味しません。

### 10.3 walkthrough 42: f32へFloat64
<!-- walkthrough -->

もともとf32の1.234567をf64へ広げ、最後に`as f32`へ戻すため値は実質変わりません。Float64指定でf32 containerの精度が上がるとは説明できません。type parameter Tを変換しないAPI設計の帰結です。

### 10.4 integerへのprecision

整数のFloat32、Float64、Arbitraryはすべてidentityで成功します。Decimal variantだけUnsupportedPrecisionを返します。整数をFloat32 rangeへ検査したり、Decimal scale 0として桁数制限したりしません。

### 10.5 walkthrough 43: i64 + Float32
<!-- walkthrough -->

非常に大きなi64へFloat32を指定しても、そのままOk(value)です。f32へcastしてlossを検査するわけではありません。Precision variantの意味が型ごとに違う例です。

### 10.6 walkthrough 44: i64 + Decimal precision
<!-- walkthrough -->

scale 0、precision 8でもUnsupportedPrecisionとなります。技術的には十進8桁制限を検査できるが、現行trait implはintegral typeへDecimal precisionを提供しません。errorにはprecision_kind、scale、digitsを付けます。

### 10.7 feature gate

f32/f64へDecimal precisionを適用するbranchは`decimal` featureの有無でcompile内容が変わります。featureありではf64→Decimal→丸め→f64、なしではUnsupportedPrecisionです。ただしtest `decimal_precision_requires_decimal_feature`は期待kindを`InvalidPrecision`としており、constructorは`unsupported_precision`を使います。numeric feature有効testではこのcfg(not decimal) testがcompileされないため、不一致が露出しません。feature-off testで確認すべき境界です。

### 10.8 walkthrough 45: decimal featureなし
<!-- walkthrough -->

`with_precision(12.345_f64, Decimal{2,8})`はerror builder上UnsupportedPrecisionを作ります。docもUnsupportedPrecisionと書きます。一方cfg限定unit assertionがInvalidPrecisionを期待するなら、default suiteで実際の結果を確認する必要があります。本稿はtest名やcommentより実行branchを正本にします。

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

Rust f64 `round()`はhalfway caseを0から遠ざけます。2.5は3、-2.5は-3です。Decimal branchはMidpointNearestEvenを選びます。doc commentも両者の差を明記します。generic `round_to<T>`は呼出型により同じ名前で異なるtie ruleを持ちます。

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

12.34567、places 2ならfactor 100、積約1234.567、round 1235、除算12.35となります。実際のbinary値により境界付近は直観とずれる可能性があります。

### 11.3 walkthrough 47: negative truncate
<!-- walkthrough -->

-12.349、places 2なら積-1234.9、truncは0方向の-1234、結果-12.34です。「切り捨て」をfloorと解釈した-12.35ではありません。docは`trunc`相当/ToZeroと書きます。

### 11.4 walkthrough 48: NaN
<!-- walkthrough -->

value NaNは積、round、除算を通じてNaNのまま返ります。NumericErrorになりません。checked ABIもpanicしていないのでstatus successとNaN valueを返し得ます。

### 11.5 walkthrough 49: Infinity
<!-- walkthrough -->

Infinity * factorはInfinity、roundもInfinity、finite factorで割ってInfinityとなります。有限性を要求する上位APIは事前検査が必要です。

### 11.6 walkthrough 50: large places
<!-- walkthrough -->

places 255ではfactorは巨大だがf64範囲内であり得ます。通常の大きなvalueとの積がInfinityになると、Infinity/factorでInfinityとなり、元の有限値を壊します。小さいvalueでは精度が増えないだけの場合もあります。placesが大きいほど安全とは限りません。

### 11.7 ABIでのplaces

legacy/checked ABIはi64 placesを0から255へclampしてu8へします。negative placesを「十の位で丸める」意味にはせず0桁へします。256以上も255へ縮約します。Rust APIはu8なのでこの変換を持ちません。

### 11.8 walkthrough 51: ABI places=-2
<!-- walkthrough -->

checked roundは0へclampし整数桁へ丸めます。利用者が-2を百の位指定と考えても対応しません。statusはsuccessです。

## 12. Decimalのnearest-evenとscale/precision

Decimalのround/truncateはrust_decimalのstrategyを明示します。roundは`MidpointNearestEven`、truncateは`ToZero`で、結果を`normalize()`します。normalizeは不要な末尾zeroを落とし、数値等価性を保ちながら表示scaleを変えます。

`with_precision(... Decimal{scale,digits})`は三段です。まず設定を検証し、指定scaleへnearest-even roundingし、normalize後のdigit数を数えてdigits以下か確認します。overflowならNumericError::PrecisionOverflowを返します。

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

digits 0は拒否、scale > digitsは拒否、digits > 28は拒否します。scale自身が28以下かはscale<=digits<=28から導かれます。errorにはkind decimal、scaleまたはdigitsを付けるが、digits 0 branchではscaleを付けません。

### 12.2 walkthrough 52: valid `scale=3, precision=8`
<!-- walkthrough -->

1234.56789を小数3桁へnearest-evenで1234.568とします。normalize後文字列のdigitは7個なので8以下、成功します。unit testがこの値を固定します。

### 12.3 walkthrough 53: precision 0
<!-- walkthrough -->

最初のvalidationでInvalidPrecisionということです。precision_kind decimalとdigits 0を持つがscaleは付きません。値のroundingには進みません。

### 12.4 walkthrough 54: scale > precision
<!-- walkthrough -->

scale 5、digits 4はInvalidPrecisionということです。scaleとdigitsの両方がmetadataへ入ります。0.0001のような値を表現できそうでも設定policyが先に拒否します。

### 12.5 walkthrough 55: precision 29
<!-- walkthrough -->

Decimal maximumを28と固定して拒否します。rust_decimalの将来版が上限を変えてもこのconstは自動追従しません。dependency versionとruntime policyを同時に更新する必要があります。

### 12.6 walkthrough 56: digit overflow
<!-- walkthrough -->

999999999、scale2、precision4ではround/normalize後9桁なのでPrecisionOverflowということです。errorのvalue_reprに正規化文字列を付けます。算術overflowではなく、利用者指定precisionの超過です。

### 12.7 midpointの具体例

2.5をplaces0へDecimal roundするとnearest evenの2、3.5なら4となります。f64 branchの2.5→3との差が最小反例になります。currency_addも同strategyなので、generic roundと通貨roundはDecimal同士なら一致します。

### 12.8 walkthrough 57: negative nearest even
<!-- walkthrough -->

-2.5はeven側の-2へ進みます。0から遠い-3ではありません。負金額の返金・債務処理でtie policyを対称に理解します。

### 12.9 truncate Decimal

ToZeroなので-1.239を2桁へすると-1.23です。normalize後、末尾0は消えます。scaleを表示上固定したい通貨recordでは、値Decimalだけでなくcurrency scaleを別に保持する必要があります。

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

高精度Decimalをf32へ変換し、保持できるbitまで丸め、Decimalへ再構成します。出力はDecimal型だが元のdecimal digitsを保ちません。`with_precision`という名前はlossless formatting operationではありません。

### 13.2 floatへDecimal precision

逆方向ではf64をDecimalへ変換し、scale/digits policyを適用し、f64へ戻します。入力NaN/InfinityやDecimal範囲外は最初の変換でConversionFailedということです。errorに元valueの文字列を入れます。

### 13.3 walkthrough 59: NaN + Decimal precision
<!-- walkthrough -->

Decimal::from_f64(NaN)がNoneとなりConversionFailedということです。plain round_toのNaN successとは違い、with_precision Decimal branchだけが構造化errorを返します。どのAPIを通したかが診断の有無を決めます。

### 13.4 digit countingの実体

`count_significant_digits`という名前だが、実装はnormalize後の文字列表現からASCII digitをすべて数えます。minus signとdecimal pointは除くが、小数点前の0や小数点後のleading zeroも数えます。数学的なsignificant digitsの定義とは一致しない場合があります。

```rust
value.normalize().to_string().chars()
    .filter(|c| c.is_ascii_digit())
    .count() as u32
```

### 13.5 walkthrough 60: `1234.568`
<!-- walkthrough -->

文字列digitは1,2,3,4,5,6,8の7個ということです。期待される有効桁数とも一致します。この正常例だけでは命名と実装の差が見えません。

### 13.6 walkthrough 61: `0.0012`
<!-- walkthrough -->

normalize文字列が`0.0012`ならdigit filterは0,0,0,1,2の5個を数えます。一般的なsignificant digitは2と考えます。さらにscale4にはprecision>=4が必要で、precision4でもcount5によりoverflowし得ます。小さいfractionほど厳しくなります。

### 13.7 walkthrough 62: `0`
<!-- walkthrough -->

文字列`0`はdigit count 1ということです。precision 1で成功します。zeroのsignificant digitsを0と扱う定義もあるが、現行policyは文字列桁1です。

### 13.8 scientific notation

rust_decimalのDisplayが通常decimal表現を返す前提へ依存します。もしexponent notationが現れるならexponent digitsまで数える実装になります。外部typeの表示形式をvalidation oracleに使う設計は、Display変更の影響を受けます。mantissa/scaleから直接桁数を計算する代替があります。

### 13.9 precision変更時のtest

設定validation、round tie、negative、zero、leading fractional zeros、28桁境界、conversion lossを分けます。正常な1234.56789と大きい999999999だけでは、小さい値のdigit policyを固定できません。現行挙動を変えるならmigration noteが要ります。

<a id="numeric-rolling-iterator-zscore"></a>

## 14. rolling_averageのlazy window

rolling_averageは結果Vecを先に作らず、入力Iterへ`scan`を重ねた新しいIterを返します。stateはwindow幅、sum、`VecDeque<f64>`です。window件が揃うまではNoneを返し、scanは値をemitしません。揃った後は新値をpushし、長さ超過ならfrontをpopしてsumから引きます。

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

入力Iterは返されたscan Iterの内部へmoveされます。RollingWindowStateもclosureへmoveされます。callerは返却Iterを進めるまで入力を消費しないlazy semanticsを期待できるが、Iter実装のscanがどの時点でstepするかはV13のstate machineへ接続します。

### 14.2 walkthrough 63: window 3, `[1,2,3,4]`
<!-- walkthrough -->

1でdeque[1],sum1,emitなしということです。2で[1,2],sum3,emitなしということです。3で[1,2,3],sum6,2をemitということです。4をpushして長さ4、1をpop、sum9、3をemitということです。結果[2,3]です。

### 14.3 walkthrough 64: window 1
<!-- walkthrough -->

各値をpushした時点でlen==1、値自身を平均としてemitします。次の値で一時len2、前値をpopし新値をemitします。identity streamに近いがf64 arithmeticを通ります。

### 14.4 walkthrough 65: window 0
<!-- walkthrough -->

関数冒頭で`Iter::empty()`を返し、入力valuesをscanへ接続しません。入力Iterをconsumeしないままdropします。ABI checked wrapperはnegative windowをNumericInvalidInputにするが0は成功したempty outputです。

### 14.5 walkthrough 66: 入力がwindowより短い
<!-- walkthrough -->

window3、入力[1,2]では二回ともNone、EOFでempty resultとなります。InsufficientData errorではありません。入力empty、短い、window0が同じempty外形へ縮約されます。

### 14.6 memory effect

window>0ならscanを実際に進める前に`window * size_of<f64>`をrecord_mem_copyします。VecDeque::with_capacity(window)はstate constructor内で確保するが、allocatorのcapacity round-upやdeque metadataはcountしません。巨大windowで`window.saturating_mul(8)`はusize maxへ飽和する一方、実allocationはpanic/abortし得ます。

### 14.7 walkthrough 67: lazyだがeffectは即時
<!-- walkthrough -->

rolling_averageを作り返却Iterを一度もnextしなくても、window>0ならnumeric TLS mem effectが立ちます。effectはoutput生成件数でなくwindow state準備の観測です。

## 15. NaN後stateとz_score

RollingWindowState::pushは非有限値を特別扱いします。dequeをclearし、sumをNaNへし、Some(NaN)を即emitします。Infinityも同じbranchで出力はNaNであり、入力Infinityをそのまま返しません。

```rust
if !value.is_finite() {
    self.values.clear();
    self.sum = f64::NAN;
    return Some(f64::NAN);
}
```

その後の有限値ではdequeへpushし、`sum += value`するが、NaN + finiteはNaNです。dequeは再びwindow件へ達し、その後もNaN平均をemitします。sumを0へresetしないため、非有限値はabsorbing stateになります。module commentも「その後の平均値もNaN」と明記します。

### 15.1 walkthrough 68: window3, `[1,NaN,2,3,4]`
<!-- walkthrough -->

1はfillということです。NaNでdeque clear、sum NaN、NaNを即emitということです。2,3はfillしemitなしということです。4でlen3、sumはNaNなのでNaNをemitします。結果は[NaN,NaN]です。非有限値直後にwindow件待つ前のNaNが一件出る点も重要です。

### 15.2 walkthrough 69: Infinity
<!-- walkthrough -->

入力+InfinityでもoutputはNaNということです。source valueの符号やInfinity identityは失われます。data quality diagnosticはないです。利用者が欠損位置を必要とするならindex付きResult streamなど別APIが要ります。

### 15.3 reset policyの代替

非有限値でwindowだけをresetし、sum=0へ戻して次の完全windowからfinite平均を再開する設計もあり得ます。現行はNaNを後続全体へ伝播するfail-sticky policyです。どちらが正しいかはstream domainによるため、変更はtestとAPI名を伴います。

`z_score(value,mean,stddev)`はstateを持ちません。stddev<=0または非有限ならNone、delta=value-meanが非有限ならNone、scoreが非有限ならNone、そうでなければSomeを返します。入力value/mean自身を先にfinite checkせずdelta結果で判定します。

### 15.4 walkthrough 70: normal z-score
<!-- walkthrough -->

value50、mean40、stddev5ならdelta10、score2、Some(2)ということです。unit/ABI testが固定します。

### 15.5 walkthrough 71: stddev 0
<!-- walkthrough -->

最初のconditionでNoneということです。divisionしません。checked ABIではstatus success、has_value 0であり、computation errorではありません。

### 15.6 walkthrough 72: negative stddev
<!-- walkthrough -->

-5もNoneということです。absolute valueへ直しません。標準偏差のdomain violationをOption absenceへ写します。

### 15.7 walkthrough 73: infinite value and mean
<!-- walkthrough -->

valueとmeanがともに+Infinity、stddev1ならdeltaはNaN、Noneになります。Infinity同士が相殺して0とは扱いません。

### 15.8 walkthrough 74: tiny stddev
<!-- walkthrough -->

正でfiniteでも非常に小さいstddevに大きなdeltaを割るとInfinityになり、最終finite checkでNoneということです。入力validationと計算後validationを二段に持ちます。

## 16. numeric TLS effectの意味

numeric effect moduleはthread-local `Cell<EffectSet>`を一個持ちます。記録するのは現行ではmemory copy/allocation相当だけです。bytes 0なら何もしません。正ならmem bitとmem_bytesを更新します。takeは値を返してPUREへresetします。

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

f64 5件をcollectすると40 bytes相当を記録します。Vecのcapacityが8へround upして64 bytes確保してもmetricは40であり得ます。sortのstack/temporary allocationも反映しません。

### 16.2 walkthrough 76: quantiles二配列
<!-- walkthrough -->

sample5件で40、point3件で24を順に記録し、snapshotは少なくとも64を示します。同threadで直前の別numeric operationをtakeしていなければその値も合算されます。operation別metricではありません。

### 16.3 walkthrough 77: invalid point
<!-- walkthrough -->

quantilesはsampleをcollect/validate/sortしmem effectを記録した後、point emptyまたはnon-finiteでerrorになります。失敗でもsample memory effectは残ります。effectは成功outputの証拠ではありません。

### 16.4 walkthrough 78: destructive take
<!-- walkthrough -->

一回目takeがmem=true/bytes64なら、操作なしの二回目はPUREになります。loggerとtest assertionが別々にtakeすると後者が空を見ます。consumer ownershipを一つに決めます。

### 16.5 cross-thread

worker threadでpercentileを実行しmain threadでtakeしてもmainのslotしか見ないです。global allocator観測ではありません。parallel statisticsを導入するなら各thread snapshotのmerge protocolが要ります。

### 16.6 saturating byte count

record側EffectSetがsaturatingかはprelude implementationへ依存するが、callerは`len.saturating_mul(size)`を渡します。overflowしてwrapしない一方、飽和した事実をflagで示しません。巨大論理windowでは正確なbyte数でなく上限値になります。

<a id="numeric-advanced-statistics-model"></a>

## 17. quantilesの二つのsortとMap key

advanced `quantiles`はbasic percentileを単に複数回呼びません。sampleを一度collect/finite検査/sortし、query pointsもcollect/finite検査/sortします。その後各pointを0..1へclampし、sorted sample上で補間し、persistent Mapへinsertします。sample sortを共有するため複数pointでは効率的です。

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

emptyはInsufficientData、NaN/InfinityはNumericalInstabilityでsample valueとcontext codeを付けます。basic percentileのsample NaN許容とは違います。mem effectはfinite検査後に記録するため、非有限で早期errorならsample Vecを実際には作っていてもeffectを記録しません。観測位置とallocation時点に差があります。

### 17.2 walkthrough 79: sample empty
<!-- walkthrough -->

pointsが有効でもsample collect直後にInsufficientDataということです。pointsはまだcollectしません。error codeはcontext override `math.statistics.quantiles`になります。

### 17.3 walkthrough 80: sample NaN
<!-- walkthrough -->

NaNを見つけNumericalInstability、with_valueでNaNを保持します。Diagnostic変換時JSON numberにできないため文字列`NaN`へします。sample全体indexは保持しません。

### 17.4 point validation

sampleをsortした後にpointsをcollectします。empty pointsはInvalidParameter、non-finite pointもInvalidParameterであるが、with_valueを付けません。messageに値を埋めるだけでstructured sample_value metadataはないです。

### 17.5 walkthrough 81: empty points
<!-- walkthrough -->

sampleが有効ならsample sortとmem effectを終えた後、point emptyでerrorになります。計算結果はないが観測副作用は残ります。

### 17.6 walkthrough 82: point Infinity
<!-- walkthrough -->

finite checkでInvalidParameterということです。basic percentileならparameter InfinityはNaNでないためclampで1へ進み最大値を返し得ます。advanced APIはstrictです。

### 17.7 clampとkey縮約

finiteだが範囲外のpointは拒否せずclampします。Map keyには元pointでなくclamped valueを使います。複数の異なる入力が同じkeyへ写り、後のinsertが前を置き換えます。result lengthはpoints lengthと一致しない場合があります。

### 17.8 walkthrough 83: points `[-1,0]`
<!-- walkthrough -->

sort後[-1,0]、どちらもclamp 0ということです。最小値を二度計算し、同じOrderedFloat(0)へinsertするためMapには一件だけ残ります。元query -1の存在はoutputから失われます。

### 17.9 walkthrough 84: duplicate 0.5
<!-- walkthrough -->

[0.5,0.5]も一keyへ縮約します。List entries facadeもMapを展開するため一件になります。APIはmultiset query responseでなくpoint→value mapです。

### 17.10 walkthrough 85: sorted output
<!-- walkthrough -->

points [0.75,0.5]でもsortしてMapへ入れ、entriesはMap key昇順で[0.5,0.75]になります。入力順を保持しません。checked ABIのtuple iteratorもこの順序を引き継ぎます。

## 18. percentile algorithmの共有と差

`statistics.rs`のprivate `percentile_from_sorted`はbasic percentileと同じrank `(n-1)*p`、lower/upper、linear interpolationをf64専用で実装します。codeを直接共有せず、generic版とf64版が二箇所にあります。policy変更時のdrift riskになります。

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

sorted [10,20,30,40,50]、steps4、rank1、lower=upper=1なので20ということです。補間はしません。

### 18.2 walkthrough 87: four samples p=.75
<!-- walkthrough -->

[10,20,30,40]、steps3、rank2.25、30と40をweight .25で補間し32.5ということです。unit testが固定します。

### 18.3 walkthrough 88: singleton + multiple points
<!-- walkthrough -->

sample[7]、points[0,.5,1]ならprivate helperは毎回7を返しMap三entryとなります。basic percentileもparameter NaNでない限りsingletonをそのまま返します。

### 18.4 subtraction overflow

f64 lower=-max、upper=+maxなら`upper-lower`がInfinityになり、weightが0でないと結果Infinityになり得ます。入力はすべてfiniteなので入口validationを通ります。result finite検査はないです。advanced APIがfinite inputを要求してもfinite outputを保証するとは限りません。

### 18.5 walkthrough 89: symmetric extreme endpoints
<!-- walkthrough -->

[-1e308,1e308]のp=.5ではspanがInfinity、Infinity*.5、lowerを足してもInfinityまたはNaNとなり得ます。数学的median 0を得られません。安定な補間式やscale変換が必要なcaseです。

### 18.6 duplicationの変更ガイド

generic percentileとadvanced helperを統合するなら、sample finite validation、Option/Result、effect記録、type conversion、clamp policyを分離します。単にgeneric functionを呼ぶとpointごとに再collect/sortして性能が悪化します。sorted slice helperを共通化するのが候補だが、Tの補間weight変換失敗も表現する必要があります。

## 19. correlationのraw sums

Pearson相関係数は二系列が同じ方向へ変化する強さを-1から1で表します。現行`correlation`はxとyのiteratorをlockstepで進め、count、sum_x、sum_y、sum_xx、sum_yy、sum_xyの六stateを集めます。全量Vecを作らないが、平均中心化を逐次更新するalgorithmではなくraw sum formulaを使います。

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

一組ごとに両値がfiniteか確認します。片方が先にEOFならInvalidParameter、二件未満ならInsufficientDataです。集計後、`E[xy]-E[x]E[y]`でcovariance、`E[x²]-E[x]²`で各varianceを作ります。varianceが0以下ならInvalidParameter、分母が0または非有限ならNumericalInstability、最後のcorrを-1..1へclampします。

### 19.1 walkthrough 90: 完全な正相関
<!-- walkthrough -->

x=[1,2,3]、y=[2,4,6]ということです。sum x=6、y=12、xx=14、yy=56、xy=28ということです。mean x=2、y=4、cov=28/3-8=4/3、var x=14/3-4=2/3、var y=56/3-16=8/3ということです。分母sqrt(16/9)=4/3、corr=1となります。

### 19.2 walkthrough 91: 完全な負相関
<!-- walkthrough -->

x=[1,2,3]、y=[6,4,2]ならcovが負、varianceは正、corr=-1となります。clampはfloating errorで-1を少し下回る値を境界へ戻す役割も持ちます。

### 19.3 walkthrough 92: 長さ不一致
<!-- walkthrough -->

x=[1,2]、y=[3]では一組を集計した後、x Some(2)/y NoneでInvalidParameterということです。countやpartial sumsはerrorへ入らず破棄されます。どちらが長いかもmessageから区別しません。

### 19.4 walkthrough 93: empty pair
<!-- walkthrough -->

両方が最初からNoneならloop終了後count 0、InsufficientDataということです。長さは一致しているのでInvalidParameterではありません。

### 19.5 walkthrough 94: singleton pair
<!-- walkthrough -->

一組はfiniteでもcount 1でInsufficientDataということです。variance zeroの検査へは進みません。

### 19.6 walkthrough 95: constant x
<!-- walkthrough -->

x=[1,1,1]、y=[1,2,3]ではvar_x=0、InvalidParameter `correlation variance must be positive`ということです。NumericalInstabilityではありません。constant seriesには相関係数が定義できないというdomain validationです。

### 19.7 non-finite sample

NaN/Infinityを見つけるとNumericalInstability、最初に非有限だった方をwith_valueへ入れます。x/yのどちらか、index、相手値は保存しません。両方非有限ならxを選びます。

### 19.8 walkthrough 96: yだけInfinity
<!-- walkthrough -->

x finite、y +Infinityならsample_valueにInfinityを文字列化して診断へ出します。partial sumへ加える前に返るためstateは汚染しません。

### 19.9 cancellation

raw sum formulaは値が大きく分散が小さいと、二つの近い巨大値を引いて精度を失います。varが負の小値になればInvalidParameter、0になれば同じ、NaNなら`var <= 0`がfalseのまま分母計算へ進み、後段の非finite checkでNumericalInstabilityとなります。Welford mean/varianceとadvanced correlationで安定性戦略が違います。

### 19.10 walkthrough 97: large offset
<!-- walkthrough -->

x=1e16付近に1ずつ差がある列ではf64自身が隣接整数を区別できず、sum_xx/nとmean²が同値または逆転し得ます。数学的にvariationがあってもconstant/unstable errorになる可能性があります。入力finiteだけでは精度保証になりません。

### 19.11 result finiteの穴

denomはfiniteを検査するがcovariance自体のfinite検査はないです。covがInfinity、denomがfiniteならcorr Infinity、`clamp(-1,1)`が1へ写し得ます。NaNだけは最後に拒否します。overflow由来Infinityが「完全相関」へ縮約される可能性をproperty testで確認する価値があります。

## 20. linear regressionとLinearModel

単回帰はpoint iteratorから同じ六raw sumを集め、`y = slope*x + intercept`を作ります。返却`LinearModel`は三つのf64だけを持つCopy値で、predictは`mul_add`を使います。mul_addは可能なら乗算と加算を一回の丸めで行い、単純`a*b+c`より予測誤差を抑え得ます。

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

points (1,3),(2,5),(3,7)からslope2、intercept1、r_squared1を返します。`predict(4)`は2.mul_add(4,1)=9です。checked ABI testも同じ所有payloadを検査します。

### 20.2 walkthrough 99: two points
<!-- walkthrough -->

xが異なる二点なら直線を一意に引け、count>=2を満たします。noiseを評価する自由度はなくてもAPIは成功します。r_squaredは通常1になります。

### 20.3 walkthrough 100: one point
<!-- walkthrough -->

count1でInsufficientDataということです。slope計算へ進みません。point payloadが正しくdecodeできた事実と統計的十分性を分けます。

### 20.4 walkthrough 101: vertical points
<!-- walkthrough -->

(1,2),(1,4)ではdenominator=0、InvalidParameter `cannot fit a vertical line`ということです。一般的なleast squaresでx varianceが0のcaseです。

### 20.5 exact zero comparison

denominatorは`== 0.0`だけを検査します。非常に小さい正負値は通り、巨大slopeや非finite結果を後段で弾きます。condition numberやtoleranceは持ちません。near-vertical datasetでfiniteだが無意味なmodelを返す可能性があります。

### 20.6 walkthrough 102: near vertical
<!-- walkthrough -->

x差がmachine precisionぎりぎりならdenominatorが小さい非zeroとなります。slopeがfiniteなら成功し、errorにはなりません。r_squaredが高くてもparameter推定が安定とは限りません。

### 20.7 constant y

yが一定でもx varianceが正ならslope0、intercept定数を返せます。r用分母はy variance0でzeroになり、rを0としr_squared0にします。完全に予測できる定数modelをr²=0とするのは一般的定義の扱いが分かれる境界です。

### 20.8 walkthrough 103: constant y
<!-- walkthrough -->

(1,5),(2,5),(3,5)ならslope0、intercept5ということです。denom_r=0なのでr=0、r_squared0ということです。predictは常に5でresidual zeroでもr²0です。sourceが選んだzero-variance policyを明記します。

### 20.9 r_squaredのpostcondition

field commentは0..=1と書きます。rはdenom_r zeroなら0、それ以外はnumerator/denom_rをclampします。しかしdenom_rがNaNならzero comparisonがfalse、rもNaN、clamp後もNaN、r_squared NaNになり得ます。slope/interceptはfinite検査するがr_squaredはしません。commentのpostconditionは全overflow pathで強制されていません。

### 20.10 walkthrough 104: overflowed sums
<!-- walkthrough -->

各x/yがfiniteでもx*xやy*yがInfinityになり得ます。denominatorやslopeがNaNならslope finite checkでerrorになる場合が多いが、すべての組合せでr² finiteが保証されるかは別途property/oracleが必要です。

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

finite validationは必要条件であって十分条件ではありません。乗算・加算・減算がoverflowすれば中間は非有限になります。resultを検査するfunctionとしないfunctionがあります。API documentに「finite input required」と「finite result guaranteed」を分けます。

### 21.2 one-passの意味

streamingはmemoryを抑えるが、algorithmの再中心化や二回走査を使えません。correlationをstable online covarianceへ変える選択肢があります。反対に二回走査でmeanを先に求めるには再利用可能なcollectionかiterator clone semanticsが必要になります。

### 21.3 compensated summation

rolling sumやfinance totalへKahan/Neumaier補償を導入する案があります。ただしDecimalではbinary float向け補償と性質が違います。型ごとに誤差modelを理解せずgenericな「精度改善」を加えません。

### 21.4 error classification

constant varianceをInvalidParameter、NaN inputをNumericalInstability、sample不足をInsufficientDataへ分けます。overflow resultをどのkindにするか現行branchは一貫して明示しません。将来checked arithmeticを入れるならNumericErrorとの統合も検討します。

### 21.5 walkthrough 105: 同じNaN、違う外形
<!-- walkthrough -->

basic meanはSome(NaN)、basic percentileはsample位置次第でSome(NaN)、advanced quantilesはStatisticsError、rolling averageはNaN stream、z_scoreはNoneとなります。同じ非有限値が五つのerror channelへ分かれます。統一する変更は広い互換性影響を持ちます。

<a id="numeric-histogram-bucket-policy"></a>

## 22. HistogramBucketの区間規則

HistogramBucketはlabel、min、maxを所有します。constructorは値を保存するだけで検証しません。min/max finite、min<max、順序、重複は`histogram`呼出時の`validate_buckets`で初めて検査します。型を作れたことと有効bucket setであることを分けます。

区間は通常`[min,max)`、最後のbucketだけ`[min,max]`です。shared boundaryは後ろのbucketへ入ります。全範囲の最大値を取りこぼさないためlastだけinclusiveにします。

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

low[0,10)、high[10,20]でvalue10はlowの`value < max`がfalse、highの`value >= min`がtrueなのでhighへ入ります。unit testでも10はhigh countへ加わります。

### 22.2 walkthrough 107: final max 20
<!-- walkthrough -->

最後のbucketだけinclusive_max=trueなので20を含みます。bucketが一つならその一つが両端inclusive `[min,max]`になります。

### 22.3 walkthrough 108: global min
<!-- walkthrough -->

value0は最初のminを含みます。-0.0と0.0は比較上等しいので同じbucketへ入ります。range duplicate検査のto_bitsとは比較軸が違います。

### 22.4 state

HistogramBucketStateはbucketをownし、count u64、sum Option<f64>を持ちます。empty bucketはcount0/sumNoneで、sum0と区別できます。recordはcountをsaturating_addし、sumはNoneを0としてvalueを加えます。

### 22.5 walkthrough 109: emptyとzero sum
<!-- walkthrough -->

値がないbucketはNoneということです。1と-1が入ったbucketはSome(0)ということです。集計consumerは`unwrap_or(0)`だけで両者を同一視しません。

### 22.6 walkthrough 110: count saturation
<!-- walkthrough -->

countがu64::MAXなら次recordでもMAXを保つが、sumは加算を続けます。現実的には到達困難でも、countとsumが対応しないstateを型が許します。飽和flagはないです。

## 23. validate_bucketsとgap/overlap

validationは入力順を正準順とみなし、自動sortしません。`last_max`を負Infinityから始め、各bucketのfinite、min<max、前bucketとのoverlap、label duplicate、exact bit range duplicateを調べます。隣接またはgapは許します。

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

validateへ進む前にH-01、InvalidParameter、context code `data.stats.invalid_bucket`ということです。sample iteratorはconsumeしません。

### 23.2 walkthrough 112: non-finite bound
<!-- walkthrough -->

min NaNまたはmax InfinityならH-02ということです。bucket index/labelをmetadataへ入れます。NaN比較でmin<maxがfalseになる前にfinite専用messageを返します。

### 23.3 walkthrough 113: reversed bound
<!-- walkthrough -->

min10,max0はH-02ということです。constructorでは作れるがhistogramで拒否されます。zero-width min==maxも同じruleです。

### 23.4 walkthrough 114: overlap
<!-- walkthrough -->

[0,5]の次が[4,10]なら4<last_max5でH-03ということです。後bucketのindex/labelを示すが前bucket labelはmetadataに入れません。messageにはprevious maxを含みます。

### 23.5 walkthrough 115: unsorted
<!-- walkthrough -->

[10,20]の次に[0,5]を置くと0<20なのでoverlap messageになります。実際の区間同士は重ならないが入力順が昇順でないです。error kind/ruleはunsorted専用でなくH-03へ縮約されます。

### 23.6 walkthrough 116: gap
<!-- walkthrough -->

[0,5]、[10,20]は10<5がfalseでvalidation成功ということです。value7が来た時にH-06 out-of-rangeとなります。gap自体を設定errorとして早期拒否しません。

### 23.7 walkthrough 117: duplicate label
<!-- walkthrough -->

rangeが異なってもlabelが同じならH-04ということです。labelはtrim/case normalizeせずString exact HashSetなので`low`と`LOW`は別です。empty labelも禁止しません。

### 23.8 walkthrough 118: duplicate range
<!-- walkthrough -->

同じmin/max bit pairはH-04だが、通常は二つ目が`min < last_max`で先にH-03となるためrange duplicate branchへ届きにくいです。validation順序により表面ruleが決まります。隣接zero幅はH-02です。

### 23.9 bit identity

range_setは`to_bits` pairを使います。+0.0と-0.0は数値比較で等しいがbitは違います。しかし重なり/順序検査が先に走るため、bit identityの差が実際にduplicate許容へ繋がるかはbucket配置全体に依存します。Hash/Eqを避けてf64範囲を追跡する実装上の選択です。

## 24. histogram集計・partial failure・diagnostic

bucket validation後、各bucketをstateへ変換し、sampleを一件ずつ全stateへ線形探索します。B bucketなら各sample O(B)、全体O(NB)です。先にbucketが整列済みでもbinary searchを使いません。bucket数が少ない前提の単純で明瞭な実装です。

### 24.1 walkthrough 119: 正常集計
<!-- walkthrough -->

low[0,10)、high[10,20]へ1.5,2.5,15,19.5,10を入れます。low count2 sum4、high count3 sum44.5ということです。戻りListはbucket入力順を保ちます。

### 24.2 walkthrough 120: non-finite sample
<!-- walkthrough -->

途中でNaN/Infinityを見つけH-05 NumericalInstabilityということです。valueをmetadataへ入れます。前のsampleで更新済みstateは返さずdropします。外部stateを更新しないtransactional resultだが計算costは戻りません。

### 24.3 walkthrough 121: gapへ落ちる
<!-- walkthrough -->

gapの7は全bucket contains false、H-06 InvalidParameter、context code `math.statistics.out_of_range`ということです。どの二bucketのgapかはmetadataに入らずsample valueだけを持ちます。

### 24.4 walkthrough 122: sample empty
<!-- walkthrough -->

bucket statesをすべて作った後、loop count0でH-07 InsufficientDataということです。valid bucket configurationだけを検査するAPIとしてhistogramを呼ぶことはできず、最低一sampleが要ります。

### 24.5 sample_count

usize countは`+=1`でchecked/saturatingでないです。bucket countはu64 saturatingなので32/64-bitや極端なstreamで二つのcount policyが違います。sample_countはempty判定にしか使わないためbool `seen_any`で十分という代替もあります。

### 24.6 error外形

histogramだけは`Result<List<State>, GuardDiagnostic>`を直接返します。quantiles/correlation/regressionはStatisticsErrorを返しcallerがDiagnosticへ変換できます。histogram_error_to_diagnosticが変換を固定するため、programmatic error kindを後からmatchしにくいです。frontend manifestもhistogram errorをDiagnostic、他をStatisticsErrorとして登録します。

### 24.7 walkthrough 123: 同じInvalidParameterの二API
<!-- walkthrough -->

correlation length mismatchはStatisticsErrorKindを直接matchできます。histogram overlapは既にGuardDiagnosticでcode/rule metadataを読みます。API consumerのerror handling styleが異なります。

### 24.8 data quality tags

histogram自身はcolumn/aggregation/audit_idを付けないが、StatisticsErrorはそれらを保持できます。上位data pipelineがerrorを作り直すかbuilder tagsを渡す拡張が必要になります。現行helperはerrorをconsumeしてDiagnosticへするだけで追加context parameterを取りません。

<a id="numeric-finance-currency-discount"></a>

## 25. CurrencyCodeと四通貨table

金融計算は`decimal` featureでのみcompileされます。module先頭の`#![cfg(feature = "decimal")]`により、numeric featureが有効なら間接的に含まれるが、decimalなしの構成ではfile全体が消えます。金融APIが「数値featureの常設機能」ではないことを最初に固定します。

`CurrencyCode`はStringをownし、constructorでASCII uppercaseへ変換します。validation済みISO 4217型ではありません。長さ、文字種、存在、有効期間、minor unit改訂をconstructorでは検査しません。lookup時にstatic tableと照合して初めてsupported/unsupportedが分かります。

```mermaid
flowchart LR
    I["input code"] --> U["to_ascii_uppercase"]
    U --> C["CurrencyCode owns String"]
    C --> L["linear lookup in Lazy Vec"]
    L -->|USD/EUR/GBP| S2["scale 2"]
    L -->|JPY| S0["scale 0"]
    L -->|other| E["UnsupportedCurrency"]
```

tableはonce_cell `Lazy<Vec<CurrencySpec>>`で初回access時に四entryをheapへ作ります。USD、EUR、GBPはscale2、JPYはscale0です。static sliceでなくVecを選ぶ理由はsourceに明記されません。lookupは`eq_ignore_ascii_case`を使うがCurrencyCode自体がすでにASCII uppercaseなので二重にcase差を吸収します。

### 25.1 walkthrough 124: lowercase USD
<!-- walkthrough -->

`CurrencyCode::new("usd")`は`USD`をownします。lookupでscale2を得ます。元の大小文字は診断や表示へ残りません。正規化後identityが正準です。

### 25.2 walkthrough 125: mixed-case JPY
<!-- walkthrough -->

`jPy`もJPY、scale0となります。通貨amountのfractionはcurrency_add結果でnearest-even整数へ丸められます。

### 25.3 walkthrough 126: unknown `ZZZ`
<!-- walkthrough -->

CurrencyCode構築は成功します。currency_addのlookupでNoneとなりNumericError::UnsupportedCurrency、currency_code ZZZをmetadataへ入れます。error codeのdefaultは`math.precision.unsupported_currency`で、finance専用prefixではありません。

### 25.4 walkthrough 127: empty code
<!-- walkthrough -->

empty StringもCurrencyCodeになります。lookup失敗でunsupportedということです。invalid formatとunknown codeを分けません。三文字でない、数字を含む、空というcaseは同じerror kindへ縮約されます。

### 25.5 walkthrough 128: non-ASCII
<!-- walkthrough -->

`円`やaccent文字は`to_ascii_uppercase`で変わらず保持され、lookup失敗します。ASCII以外をconstructorで拒否しません。error metadataは入力文字列を保持するためlog sinkのencoding/privacy policyへ接続します。

### 25.6 currency tableの保証範囲

scaleはminor unitの桁数だけで、通貨記号、locale formatting、cash rounding、歴史的変更、暗号資産、各国税規則を持ちません。JPY scale0はすべての円取引を整数へするpolicyであり、計算中のfraction保持と決済時丸めを区別しません。domain libraryとして拡張するならeffective dateとrounding strategyもspecへ必要になります。

### 25.7 table変更ガイド

通貨追加はentry一行だけで動くが、それで十分とは限りません。scale、code validation、rounding rule、frontend surface、serialization、diagnostic testを確認します。Lazy Vecの重複codeを検査するstartup pathはないため、同codeを二件追加すると先頭がsilent winsになります。

## 26. currency_addとcompound_interest

`currency_add(a,b,currency)`は通貨をlookupし、Decimal加算を行った後、table scaleへMidpointNearestEvenで丸めます。入力a/bを先に各々丸めません。「各金額は既に通貨scaleへ正規化済み」という前提も検査しません。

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

a=12.345、b=50.05、合計62.395ということです。scale2へnearest-evenで62.40となり、normalizeしないままDecimal resultを返します。unit testは`Decimal::new(6240,2)`との数値等価を確認します。

### 26.2 walkthrough 130: 各operand丸めとの差
<!-- walkthrough -->

a=0.005、b=0.005をUSDで加えます。合計0.010を丸めれば0.01ということです。各operandをnearest-evenで0.00へしてから足せば0.00ということです。現行はsum-then-roundです。invoice lineごとに丸めるdomainとは結果が違います。

### 26.3 walkthrough 131: JPY fraction
<!-- walkthrough -->

a=100.5、b=0ならnearest-evenで100、101.5なら102となります。0.5を常に切り上げないです。business ruleがhalf-upなら現行APIは適合しません。

### 26.4 Decimal addition overflow

戻り型はResultだが、error branchはunsupported currencyだけです。`a+b`がrust_decimal範囲を超えたときoperatorがpanicする可能性をcatchしてNumericErrorへするcodeはないです。Resultという外形から全算術失敗がErrになるとは読みません。checked ABI consumerもfinance APIを現在公開していません。

### 26.5 walkthrough 132: maximum付近
<!-- walkthrough -->

Decimal最大付近二値の加算はtable lookup後operatorへ進みます。overflowがpanicならprocess/unwind境界へ出ります。currency scale metadataを付けたPrecisionOverflowにはなりません。必要ならchecked_addを使う設計変更が要ります。

`compound_interest`はprincipal*(1+rate)^periodsをDecimalで計算します。rateはf64からDecimalへ一度変換し、factorを作り、private `pow_decimal`でperiods回単純乗算します。period0だけprincipalをそのまま返します。

### 26.6 walkthrough 133: 5%, 2 periods
<!-- walkthrough -->

principal1000、rate0.05をDecimalへし、factor1.05ということです。pow loopは1→1.05→1.1025ということです。principalを掛け1102.5、normalizeして返します。unit testは2桁round後1102.5と比較します。

### 26.7 walkthrough 134: periods 0
<!-- walkthrough -->

rate変換とfactor作成は先に行われます。その後period0 branchでprincipalを返します。rateがNaNなら、期間0でもconversion errorになります。数学的にはrateを使わないcaseでも入力validationが先行します。

### 26.8 walkthrough 135: rate -1
<!-- walkthrough -->

factor0ということです。period0ならprincipal、period>0ならpowが0、結果0ということです。compound_interestはfactor zeroをerrorにしません。NPVはdivision denominatorになるため同じrate -1を拒否します。

### 26.9 walkthrough 136: rate < -1
<!-- walkthrough -->

factorが負になり、periodの偶奇でfuture valueの符号が変わります。domain上不適切かもしれないがvalidationしません。finiteでDecimalへ変換できれば成功経路へ進みます。

### 26.10 walkthrough 137: NaN rate
<!-- walkthrough -->

Decimal::from_f64がNone、ConversionFailedとvalue_repr `NaN`ということです。StatisticsErrorの非有限sampleとは異なり、JSON特殊値encoderを使わず文字列を初めから保持します。

### 26.11 time complexity

pow_decimalはexponentiation by squaringでなくO(periods)のloopです。periodsはu32なので極端な入力は長時間計算になります。resource limit、cancellation、effect記録を持ちません。乗算overflowもResultへ変換しません。

### 26.12 walkthrough 138: large periods
<!-- walkthrough -->

periodsが数十億なら同数のDecimal乗算を要求します。入力型として合法で、早期limitはないです。途中overflowが先に起きるか長時間走るかはfactorに依存します。金融APIのdenial-of-service面です。

## 27. NPV、discount state、overflow境界

net present valueはcashflow iteratorを消費し、index0を割引なし、その後はdiscountへfactorを一回ずつ掛け、amount/discountをtotalへ足します。rateをDecimalへ変換し、factor=1+rateがzeroならInvalidPrecisionで拒否します。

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

factor1、discountは常に1、すべてのcashflowをそのまま合計します。二つの1.00なら2.00相当をnormalizeして返します。

### 27.2 walkthrough 140: standard sequence
<!-- walkthrough -->

[-1000,400,400,400]、rate0.1ということです。index0は-1000ということです。index1 discount1.1で約363.636、index2 1.21で約330.579、index3 1.331で約300.526、totalはわずかに負になります。unit testは負であることだけをassertしexact roundingを固定しません。

### 27.3 walkthrough 141: empty cashflows
<!-- walkthrough -->

loopを一度も回らずtotal0をnormalizeして成功します。InsufficientDataではありません。rateは先に変換しfactor zeroを検査するため、emptyでもrate -1はerror、rate0はzero successとなります。

### 27.4 walkthrough 142: rate -1
<!-- walkthrough -->

factor0なのでInvalidPrecision `discount factor cannot be zero`ということです。kindはfinance専用でなくprecision errorで、value_reprに-1を付けます。cashflow iteratorはconsume前です。

### 27.5 walkthrough 143: rate below -1
<!-- walkthrough -->

factor負でnonzeroなら許容し、discount符号がperiodごとに反転します。NPVもdomain checkをしません。IRR探索などで数学的に使う余地はあるが、一般金融UIなら事前制約が必要です。

### 27.6 discount accumulation

毎期factorを掛けるのでcompound_interestのpowを各indexで再計算せずO(n)です。iterator indexはusize、discountはDecimalということです。cashflowが非常に長い場合index overflowはenumerateの実装に依存し、discount overflow/underflowはcheckedでないです。

### 27.7 walkthrough 144: factor 1.1の累積
<!-- walkthrough -->

index1で1.1、2で1.21、3で1.331ということです。各乗算がDecimal scale/precision制約を受け、数学的exact powerより途中roundingが蓄積し得ます。最終totalだけを丸めるAPIではありません。

### 27.8 division by tiny discount

rateが-1に近いがexact -1でなければfactorは小さい非zeroということです。高periodでdiscountが非常に小さくなりamount/discountが巨大化します。factor zeroだけの検査ではnear-zero instabilityを防がありません。

### 27.9 walkthrough 145: rate -0.9999
<!-- walkthrough -->

factor0.0001ということです。index2では1e-8相当、通常amountを割ると巨大現在価値になります。Decimal範囲を超えればpanic境界へ進み得ます。domain toleranceを持ちません。

### 27.10 transactionとpartial state

total/discountはlocal valueなのでerror Resultを返すbranchではpartial resultを公開しません。しかし算術panicはResult branchを通りません。外部stateは変更しないが、panic safetyとdomain error reportingは別です。

<a id="numeric-effect-error-diagnostic-surface"></a>

## 28. StatisticsErrorからDiagnosticへ

StatisticsErrorは三kind、message、bucket index/label、violated rule、sample value、context code、column、aggregation、audit idをownします。builder methodで必要fieldを足し、IntoDiagnosticでruntime domainのGuardDiagnosticへ変えます。

三kindはInsufficientData、InvalidParameter、NumericalInstabilityです。default codeは`math.statistics.*`ということです。context codeがあればそれを優先するため、histogramは`data.stats.invalid_bucket`やout-of-range、advanced statsは操作名をcodeにできます。

```mermaid
flowchart LR
    E["StatisticsError"] --> N["numeric.statistics extension"]
    E --> DS["data.stats extension if tags"]
    E --> A["flat audit metadata"]
    E --> C["context_code or kind default"]
    C --> G["GuardDiagnostic runtime/error"]
```

### 28.1 metadata二重化

column/aggregation/audit_idは`numeric.statistics` objectと`data.stats` objectの両方へ入り、auditにも`numeric.statistics.*`と`data.stats.*`で二重投影されます。runtime numeric consumerとdata pipeline consumerが同じerrorを検索できる互換設計です。値が二箇所でずれないよう一変換内でcloneします。

### 28.2 walkthrough 146: histogram rule
<!-- walkthrough -->

overlap bucketはkind InvalidParameter、rule H-03、bucket index/label、context code data.stats.invalid_bucketを持ちます。Diagnostic codeはkind defaultでなくcontext code、message prefixは常に`math.statistics:`です。code namespaceと表示prefixが一致しない場合があります。

### 28.3 walkthrough 147: tagged column
<!-- walkthrough -->

column latency_ms、aggregation histogram、audit_id audit-1234をStatisticsTagsで付けます。extensionsのnumeric/data.stats、audit metadataの両namespaceへ同値が入ります。unit testがこれを固定します。

### 28.4 non-finite JSON

serde_json NumberはNaN/Infinityを表せません。`encode_sample_value`はfiniteならNumber、NaNなら`"NaN"`、正負Infinityなら対応文字列へします。schema上sample_valueがnumberまたはstringになるunionです。

### 28.5 walkthrough 148: -Infinity
<!-- walkthrough -->

sample_valueは文字列`-Infinity`ということです。consumerが常にas_f64だけを見ると情報を失います。kind NumericalInstabilityと合わせてparseします。

### 28.6 error source

StatisticsErrorはstd Error source chainを持たず、発生indexも一般fieldとして持ちません。message、context、sampleだけです。algorithm内部のどのpair/indexかを精密に示す拡張にはsample_index/series labelが必要になります。

### 28.7 notesとseverity

Diagnostic severityは常にError、notesはemptyです。修正提案やacceptable rangeをnotesに出しません。UIがkind/context metadataから補足を生成するか、error builderを拡張する必要があります。

## 29. NumericError、precision/finance metadata

NumericErrorはInvalidPrecision、UnsupportedPrecision、ConversionFailed、PrecisionOverflow、UnsupportedCurrencyの五kindを持ちます。precision kind/scale/digits/value_repr、context code、currency code/scaleをownします。StatisticsErrorと別型なのは、data sample品質と表現・通貨policyを分けるためです。

default codeはすべて`math.precision.*`で、UnsupportedCurrencyも`math.precision.unsupported_currency`となります。Diagnostic message prefixも`math.precision:`です。extensionsは常に`numeric.precision`を作り、currency fieldがあれば`numeric.finance`も作ります。

### 29.1 walkthrough 149: invalid decimal config
<!-- walkthrough -->

scale12、precision8ならInvalidPrecisionということです。precision extensionへerror_kind、precision_kind decimal、scale12、precision8を入れます。codeはmath.precision.invalid_precisionということです。

### 29.2 walkthrough 150: conversion failed
<!-- walkthrough -->

f64 NaNをDecimal precisionへ変換できずConversionFailed、kind decimal、scale/digits、value `NaN`を持ちます。StatisticsErrorのsample encoderとは別にString value_reprとして入ります。

### 29.3 walkthrough 151: unsupported currency
<!-- walkthrough -->

currency_code ZZZはfinance extension/auditへ入ります。同時にprecision extensionにはerror_kindだけが入ります。currency scaleはlookup失敗なのでNoneということです。利用者へsupported一覧をnotesで示しません。

### 29.4 currency scale metadataの未使用

builder `with_currency_scale`は存在するがcurrency_addのunsupported branchではscaleを知らず付けません。成功時はerrorでないためmetadataを使いません。将来rounding failureやscale mismatch errorを追加するためのfieldと読めます。

### 29.5 kindの意味ずれ

NPV factor zeroがInvalidPrecisionなのは、discount domain errorを既存kindへ寄せたためです。UnsupportedCurrencyがprecision code namespaceなのも同様です。consumerがkind名だけでUI categoryを決めるとfinance errorを誤分類し得ます。FinanceErrorを独立させる代替には互換コストがあります。

### 29.6 context code override

NumericErrorもcontext_codeを持つが現行precision/finance functionでは積極的に使いません。将来operation-specific codeを付けられる一方、static str限定なのでruntime生成codeは不可です。安定codeを意図した型選択です。

## 30. Rust API・Reml surface・legacy/checked ABI

本巻で最も誤読しやすいのは、Rust moduleの公開範囲をReml言語の公開範囲と同一視することです。Rustはgeneric Numeric、Decimal、BigInt/ratio、median/mode/range、financeまで持ちます。frontend manifestはFloat中心12 memberです。ABIにはその一部のlegacyとchecked wrapperがあります。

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

numericなしでround/truncateはidentity、histogram/correlation等はnullを返します。呼出側がfeature availabilityを別gateで保証する前提のcompat symbolです。値だけでは機能不足を表せません。

### 30.2 checked scalar

checked v1はABI version、status、value/has_value、error codeを返し、`catch_abi_unwind`でpanicをsanitized errorへします。round placesは0..255へclampします。featureなしはstructured FeatureUnavailableです。

### 30.3 walkthrough 152: z-score None
<!-- walkthrough -->

stddev0はstatus0、has_value0ということです。feature不足はstatus1ということです。null pointer一個では区別しにくい二状態をenvelopeが分けます。

### 30.4 checked owner

iterator inputはAbiOwnedHandleだがwrapperは内容をclone/decodeして計算し、input ownerをconsume/releaseしません。testは同じvalues handleをmean、variance、percentileへ使い、最後にrelease成功を確認します。関数名のowned handleは「callがownershipを奪う」意味ではありません。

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

Rust rolling_averageはusizeなのでnegativeを受けません。checked ABIはi64をusize::try_fromし、-1をNumericInvalidInputということです。0はvalid empty iteratorということです。legacy wrapperは`window.max(0) as usize`でnegativeを0へ縮約します。二ABIでstrictnessが違います。

### 30.6 variable output ownership

rolling average、histogram、quantilesは新しいchecked iterator handleを返します。callerはreleaseが必要です。histogram stateはrecord payload、quantile entryはtuple payloadへboxします。testはresult handleをinspectしてreleaseします。

### 30.7 walkthrough 154: invalid histogram payload
<!-- walkthrough -->

bucket handleにFloat値列を渡すとchecked decoderがrecord tag不一致でNumericInvalidInputということです。numeric histogram algorithmへ到達しません。input handlesはerror後もrelease可能です。

### 30.8 error圧縮

checked correlation/regression/histogram/quantilesは内部StatisticsError/GuardDiagnosticの詳細を`NumericComputationFailed`へ圧縮する場合があります。Rust APIで見えるrule/sample/contextがABI error codeから失われます。legacy Reml payload routeはGuardDiagnostic recordを返す別経路もあり、consumerで証拠強度が違います。

### 30.9 walkthrough 155: empty quantile points
<!-- walkthrough -->

Rust quantilesはInvalidParameterとcontextを返します。checked ABIはstatus1、`runtime.numeric.computation_failed`ということです。入力values/points handleはrelease可能ということです。詳細messageをenvelopeに持つかはAbiError構造の別field確認が要ります。

### 30.10 surface変更の原則

Rustへ関数を追加しただけではReml機能は完成しません。shared stdlib contract、frontend type registry、LSP completion、runtime symbol route、checked ABI、native header/testを揃えます。逆にfrontendへ宣言だけ足すとfeature-off/undefined symbol failureになります。V12のbridge/ABI契約と本巻のalgorithm ownerをつなぎます。

## 31. 横断case: latency datasetを集計する

ここまでの関数を、serviceのrequest latencyを分析する処理へ組み立てます。入力はmillisecond単位のf64 stream、出力はmean、population variance、p50/p95/p99、bucket count、直近window average、時間経過とのcorrelation、linear trendです。正常時の値だけでなく、欠損・非有限・外れ値・iterator failureをどう扱うかが設計の中心になります。

最初に、同じ入力を複数algorithmへ渡す方法を決めます。Iterはconsumeされます。checked ABIはhandleから毎回Vecをdecode/cloneするため入力ownerを再利用できるが、Rust側で一個のlive streamをmean、quantiles、histogramへ順に渡すことはできません。全量を一度List/Vecへmaterializeして各Iterを作るか、online aggregatorを一つに統合する必要があります。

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

入力[10,20,30,40,50]ということです。mean30、population variance200ということです。quantiles p50=30、p95=48、p99=49.6ということです。bucket [0,25)、[25,50)、[50,100]ならcount2,2,1で、50は最後bucketへ入ります。window3のrollingは20,30,40となります。

### 31.3 p95の計算を確認する

steps4、rank3.8、lower index3の40、upper index4の50、weight0.8、結果48です。nearest rankの50ではありません。dashboard仕様が別quantile定義なら同じp95 labelを使いません。

### 31.4 walkthrough 157: single sample
<!-- walkthrough -->

入力[42]ということです。meanはSome42、varianceはNone、quantilesは各point42、histogramは一件成功、window3はempty、correlation/regressionはInsufficientDataということです。analysis recordをall-or-nothingにするか、fieldごとOption/Resultにするかを上位で決めます。

### 31.5 walkthrough 158: empty window
<!-- walkthrough -->

入力emptyということです。mean/varianceはNone、quantilesとhistogramはerror、rollingはempty、correlation/regressionはInsufficientDataということです。emptyを「trafficなしの正常状態」とする運用ならadvanced errorをanalysis-level NoDataへ変換するadapterが必要です。

### 31.6 non-finite policy

NaNを欠損としてdropするか、dataset全体をrejectするか、位置付きquality eventにするかを決めます。現行関数を無加工で組むと、mean Some(NaN)、variance Some(NaN)、quantiles error、histogram diagnostic、rolling NaN absorbing、correlation errorとなります。出力が矛盾したように見えるが各API契約どおりです。

### 31.7 walkthrough 159: 中央にNaN
<!-- walkthrough -->

[10,20,NaN,40,50]を共通validationなしで流します。mean/varianceはNaN、quantilesはNumericalInstability、histogramはH-05、rolling window3は20を出す前にNaNを即emitして以後NaN、trend系もerrorということです。最終reportにsuccess flag一個だけを置くと情報を失います。

### 31.8 walkthrough 160: Infinity外れ値
<!-- walkthrough -->

InfinityはNaNと同様にadvanced APIsが拒否し、rollingはNaNをemitします。meanはInfinity、varianceは更新中にNaNへなり得ます。値が「非常に遅い」のかinstrumentation overflowなのかnumeric moduleは判断しません。

### 31.9 negative latency

finiteなのでquantiles、correlation、regressionは受けます。histogramが0以上だけならout-of-range H-06となります。bucket policyが偶然domain validationを代行するが、quantile meanは負値を含んで既に計算されます。入口validationをbucket結果へ依存させません。

### 31.10 walkthrough 161: -1ms
<!-- walkthrough -->

[-1,10,20]でmean約9.67、p50=10ということです。histogram[0,100]は-1でout-of-rangeということです。analysis transactionが各計算を先に実行していればpartial CPU/effectは発生します。negativeを最初にrejectすれば統一できます。

### 31.11 materialize cost

一度Vecへ集めるとmemoryはN*8 bytes以上ということです。その後quantilesがもう一度Vecへcollect/sortし、histogram checked ABIもdecode cloneします。effect metricはnumeric内部の一部だけを数え、上位materializationは別effect ownerです。dashboardでmem_bytesをdataset総costと呼びません。

### 31.12 walkthrough 162: 100万sample
<!-- walkthrough -->

raw f64だけで約8MB、Vec capacity、Iter/List node、quantile copy、bucket state、ABI boxingを加えます。numeric effectが8MBまたはquery point分を示してもprocess RSS増加と一致しません。benchmarkとallocator profilingを併用します。

### 31.13 meanとvarianceを一passにする案

現行ではmeanとvarianceを別々に呼ぶと同じdataを二回走査します。variance stateはmeanを内部に持つので、`Moments {count,mean,m2}`を返すAPIなら一回で両方得られます。空/一件policyを結果methodで分けられます。source変更ではfrontend recordとABIも必要になります。

### 31.14 quantiles point contract

上位configに95と書くのか0.95と書くのかをvalidateします。現行quantilesは95を1へclampしp100にするため、typoがsuccessになります。config parserで0..1をstrictに拒否し、numeric APIのclampはprogrammatic convenienceとして残せます。

### 31.15 walkthrough 163: `[0.5,95]`
<!-- walkthrough -->

95は1へclamp、Map keyは0.5と1ということです。reportはp50とp100を持つがcallerがlabelを元inputから`p95`と付けると誤表示します。output keyを必ず読むか事前validationします。

### 31.16 duplicate points

config [0.95,0.95]や[-1,0]はMapでdedupされます。requested countとresult countを比較してerrorにするか、set semanticsとして受け入れます。result List entriesはinput orderを保たないため、zipで元labelと結びません。

### 31.17 bucket design

latency bucketは連続範囲にします。現行validateはgapを許すので、config loaderが`next.min == previous.max`を追加検査します。最後maxをどこまでにするか決め、超過値用bucketを設けます。Infinityはboundに使えないため、実数上限を置くかoverflowをseparate counterへします。

### 31.18 walkthrough 164: gap config
<!-- walkthrough -->

[0,100)、[200,500]はvalidation成功するが150msでH-06ということです。運用者がbucketなしを意図したのでなければconfig errorとして起動時に拒否すべきです。histogram呼出時まで待つとtraffic依存で遅れて発覚します。

### 31.19 walkthrough 165: final overflow
<!-- walkthrough -->

最後[500,1000]で1200msはout-of-rangeということです。`+Inf` boundはfinite validationで拒否されます。`overflow` bucketを別counterとして先に分類するか、十分大きいfinite maxを設定します。

### 31.20 time trendのx軸

linear regressionへ(index, latency)を渡すと、slopeは一requestあたりms増加であり、wall timeあたりではありません。arrival間隔が不均一ならtimestampを秒へ正規化してxにします。大きなepoch timestampはraw sum cancellationを悪化させるので、窓の先頭を0へcenterします。

### 31.21 walkthrough 166: epoch timestamp
<!-- walkthrough -->

xが1.8e9秒付近、差がmillisecondだとsum_xxとsum_x²の差が精度を失います。xから最初のtimestampを引き[0,.001,.002...]へすればconditionを改善します。numeric regression自身はcenterしません。

### 31.22 correlationのseries alignment

deployment flagやCPU usageとの相関を取るなら二Iter長とindex対応を保証します。欠損を片側だけdropするとlength mismatchか、同じ長さでも時点ずれになります。correlationはtimestampを照合せず位置だけでpairにします。

### 31.23 walkthrough 167: 欠損片側drop
<!-- walkthrough -->

latency[10,20,30]、CPU[0.1,0.3]ならlength mismatchということです。CPU欠損を0で埋めれば成功するが別の意味になります。Option pairを先にfilterし、どのsampleを除いたかauditします。

### 31.24 rolling averageとreport boundary

window3 resultは入力より2件短いです。output index0は入力index2に対応します。checked ABIはfloat valuesだけを返し元indexを付けません。chartへ描くcallerがoffsetを足します。NaN直後は即outputするため単純`window-1` offsetだけでは対応しないcaseもあります。

### 31.25 walkthrough 168: NaNでindex mappingが崩れる
<!-- walkthrough -->

window3でindex1がNaNなら、その時点でNaNをemitします。通常最初のoutputはindex2なので、result listを一律index+2へ置くとNaNをindex3へ誤配置します。rolling APIがtimestamp/indexを返さない制約です。

### 31.26 diagnostic aggregation

複数algorithm failureを一Diagnosticへ上書きせず、analysis correlation idの下に個別code/contextを並べます。StatisticsTagsのcolumnをlatency_ms、aggregationをquantiles/histogram等へ設定します。現行functionはtags引数を取らないため、errorを受け取ってbuilder fieldを追加できるか、wrapperを作ります。

### 31.27 atomic report

reportをall-or-nothingにすると一つのunsupported statisticで全結果を捨てます。partial reportならfieldごとstatusを持ち、古い値と今回値を混ぜないです。numeric functionsは外部stateを変更しないため、最終publishを一回のswapにできます。

### 31.28 walkthrough 169: histogramだけ失敗
<!-- walkthrough -->

gapへ落ちてhistogram error、quantiles/mean/trendは成功したとします。strict reportは全体failure、partial reportはhistogram fieldへH-06を入れます。どちらでも前回histogramを今回値として残しません。

### 31.29 test design

小さなhand-computed dataset、empty/singleton、NaN/Infinity/negative、large offset、bucket gap、duplicate pointをfixtureにします。algorithm単体testとreport composition testを分けます。floating assertionは許容誤差だけでなく期待policy（population、interpolation method）を名前にします。

### 31.30 latency caseの結論

数値関数を呼べることと、意味のある観測reportを作れることは違います。単位、domain、欠損、alignment、materialization、algorithm definition、publish transactionを上位で合成します。本巻のsource mapは、その各判断がどのsymbolの保証に依存するかを示します。

## 32. 横断case: 通貨付きreportを丸める

二つ目のcaseは、複数line itemからinvoice totalと将来価値、cashflow NPVを作るreportです。ここではDecimalを使えば自動的に会計正確性が得られるという誤解を崩します。金額表現、通貨identity、line/total rounding、rate period、overflow、公開surfaceを明示的に設計します。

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

裸のDecimalとCurrencyCodeを別引数で渡すと、USD amountとJPY amountを誤って足せます。`currency_add`は一個のcurrency codeを受けるだけでa/bがその通貨であることを型から検査できません。上位で`Money { amount, currency }`を作り、両currency一致後に呼びます。

### 32.2 walkthrough 170: mixed currency
<!-- walkthrough -->

a=10 USD、b=10 EUR、引数currency=USDならcurrency_addは20 USD相当を返してしまいます。a/bにcurrency fieldがないため検出不能です。API名にcurrencyがあってもcurrency-safe value typeではありません。

### 32.3 input parsing

JSONの10.10を一度f64へしてDecimal::from_f64すると、text decimalを直接parseする場合と表現が違い得ます。通貨入力はdecimal stringからDecimalへします。numeric moduleのfinance functionsはparseを担当しないため次巻parse contractへ接続します。

### 32.4 walkthrough 171: `0.1`の入口
<!-- walkthrough -->

text `0.1`をDecimal parseすればexact tenthということです。f64 0.1経由ではconverterが人間向けdecimalへ回復する場合もあるが、その保証を暗黙にしません。auditには元textとparse policyをsafeに残します。

### 32.5 line rounding policy

税・単価×数量を各lineでroundしてからsumするか、高精度でsum後roundするかを決めます。currency_addは二amountのsum後一回roundするので、line roundingを実装するなら各lineを`round_dp_with_strategy`またはcurrency_add(line,0)へ通します。

### 32.6 walkthrough 172: 二つのhalf-cent
<!-- walkthrough -->

0.005 USDが二lineということです。各line nearest-evenなら0.00+0.00=0.00ということです。sum後なら0.010→0.01ということです。reportにrounding levelを書かないと双方が「nearest-even USD」でありながら結果が違います。

### 32.7 negative amounts

refund/discountの負値もnearest-evenは符号対称です。ToZero truncateとは違います。会計規則がfloor、ceiling、away-from-zeroを要求する場合、現行currency_addはstrategy選択を受けません。

### 32.8 walkthrough 173: -0.005 USD
<!-- walkthrough -->

nearest-evenで-0.00相当、normalize/displayでは0として見える場合があります。signed zeroをDecimalがどう保持するかもexternal crate契約です。refundが消えたように見えるためpolicy説明が必要になります。

### 32.9 precision enforcement

通貨scale2だから`Precision::Decimal{scale:2,precision:p}`を併用する案があります。しかしcount_significant_digitsは0.01のleading zerosも数え、意図より厳しい可能性があります。currency_add自身は総precisionを検査せず、Decimal operator overflowを捕捉しません。

### 32.10 walkthrough 174: small amount precision
<!-- walkthrough -->

0.01をscale2/precision2へ通すと文字列digitが0,0,1の3個ならoverflowし得ます。SQL DECIMAL(2,2)感覚と一致しません。currency validationへそのまま使う前に現行digit policyをtestします。

### 32.11 total overflow

多くの大額lineを繰り返し`currency_add`すると、各stepでroundingしprecisionを失ううえ、Decimal addition overflowがpanicし得ます。checked accumulatorと最大line count/amountを設けます。Result返却だけを安全根拠にしません。

### 32.12 walkthrough 175: unsupported currency early failure
<!-- walkthrough -->

code ZZZならaddition前にlookup errorなのでoverflowing a+bへ進みません。valid currencyでは算術が先にpanicし得ます。入力の通貨codeにより同じamount pairのfailure形式が変わります。

### 32.13 compound rate semantics

rate 0.05がperiodごとの5%か年率か、periodsが年/月/日かをfunctionは知りません。day-count convention、compounding frequency、fractional periodを持ちません。reportはrate unitとperiod labelを別metadataへ保存します。

### 32.14 walkthrough 176: monthly vs annual
<!-- walkthrough -->

年率12%をmonthlyで1年なら通常rate0.01、periods12とします。rate0.12、periods12を渡すと12%を12回複利する別計算になります。typeは両方受理します。domain wrapperが変換します。

### 32.15 periods 0とinvalid rate

period0でもrate変換を先に行うためNaN rateはerrorということです。上位が「期間0ならrate不要」と定義するなら、call前にprincipalを返すかrateをvalidationするpolicyを合わせます。function内部の順序を理解して期待testを置きます。

### 32.16 NPV cashflow timing

最初のcashflowをt=0、次をt=1として固定します。日付や不規則間隔を受けません。XNPVではありません。cashflow Listの順序が時間順であることをcallerが保証します。空はzero successなのでreport必須性を上位で検査します。

### 32.17 walkthrough 177: reordered cashflow
<!-- walkthrough -->

[-1000,400,400,400]と[400,-1000,400,400]は同じ合計でも割引位置が違いNPVが変わります。functionはtimestampを見ずiterator順だけを使います。sort済みかを型で保証しません。

### 32.18 walkthrough 178: empty NPV report
<!-- walkthrough -->

cashflow empty、rate0ならOk(0)ということです。reportが「project価値0」と表示すると「dataなし」を誤認します。call前countまたはNonEmptyList型が必要です。

### 32.19 rate -1のclassification

NPVはInvalidPrecisionを返します。UIで「小数精度が不正」と訳すと原因が分かりません。message/value_reprを併読するか、report wrapperでInvalidDiscountRateへ再分類します。source kindの制約を本文で補う理由です。

### 32.20 walkthrough 179: rate -1 diagnostic
<!-- walkthrough -->

code math.precision.invalid_precision、message prefix math.precision、本文discount factor cannot be zero、value -1ということです。machine codeとdomain messageがずれます。operator向けdashboardはmessage parseでなくwrapper-specific codeを追加する方が堅いです。

### 32.21 rounding report metadata

reportにはcurrency code、scale、round strategy、line/total rounding point、Decimal precision、rate conversion source、period unit、cashflow timing conventionを入れます。結果値だけでは再計算できません。NumericErrorのfinance metadataはerror時だけなので、成功recordはapplicationが作ります。

### 32.22 audit privacy

金額、currency、cashflowは機密性が高いです。NumericError value_reprへamount/rateを入れるとcentral logへ流れる可能性があります。現行codeはredactionを持ちません。report wrapperはrange/categoryへ落とすかoperator-only sinkを選びます。

### 32.23 Rust-only surface

finance APIはfrontend std.math manifestに登録されません。Reml report機能として使うにはsurface contract、type Money/CurrencyCode、runtime symbol、diagnostic schema、feature gateを設計します。Rust内部で動くtestだけで言語機能完成とはしません。

### 32.24 walkthrough 180: Rust success、Reml unresolved
<!-- walkthrough -->

Rust unit testでcurrency_addが成功しても、Reml sourceの`std.math.currency_add`はtype registryにmemberがなく失敗し得ます。algorithm evidenceとcompiled route evidenceを別台帳に置きます。

### 32.25 finance caseのtest matrix

USD/JPY、unknown/invalid code、positive/negative midpoint、line-vs-total、period0/1/large、rate0/-1/<-1/NaN、cashflow empty/one/many/reordered、near-zero factor、maximum Decimalを置きます。期待値は高精度oracleと明示rounding policyから作ります。

### 32.26 application transaction

invoice total、future value、NPVをlocal immutable valuesとして全て成功させた後、一回でreportをpublishします。一つがpanicする可能性をcatchするだけでなく、checked Decimal operationsへ置換します。既存reportを途中fieldだけ新しくしません。

### 32.27 walkthrough 181: NPVだけ失敗
<!-- walkthrough -->

totalとfuture valueが成功、NPV rate -1でErrということです。strict transactionはreport更新なし、partial reportはNPV errorを同generationへ入れます。前回NPVを新totalと組み合わせません。

### 32.28 caseの結論

Decimalはbinary 0.1問題を避ける有力な表現だが、rounding level、currency identity、period semantics、overflow、privacy、公開surfaceを自動解決しません。source-level理解は、値型の利点を認めながら、その外側に残るdomain契約を正確に列挙することです。

## 33. 九target source atlasと変更影響

source atlasはfile一覧ではありません。bug reportや機能要求から最初のownerへ入り、隣接する型・診断・consumer・testへ辿るための索引です。この節では九targetを一つずつ、公開責務、内部不変条件、変更時の波及、見落としやすい境界で読みます。

### 33.1 T0508 `numeric/decimal.rs`

このfileはDecimal表現自体を所有しません。`rust_decimal::Decimal`を再exportし、Numeric/Floating adapterを実装します。したがってconstructor、operator、serialization、Display、rounding本体のsourceはdependency側にあります。本fileで決めるのはzero/one/abs/clamp、usize/f64変換、NaN/Infinityの扱い、total orderです。

Decimalをwrapper typeへ変える変更は大きいです。finance/precisionの直接method呼出、public reexport、ABI boxing、serde、test fixtureが影響します。wrapperならReml固有validationやMoney型区別を強制できる一方、operator forwardingとinterop costが増えます。

`to_f64` fallbackをInfinityからOption/Resultへ変えるならFloating trait signatureそのものへ波及します。percentileのrank計算、generic tests、新しい数値型実装を更新します。局所的にunwrapを変えるだけではありません。

### 33.2 walkthrough 182: Decimal adapterを調べる
<!-- walkthrough -->

「Decimal meanが誤差を出す」というreportでは、まずmod.rsのWelford式、次にdecimal.rsのcount変換、最後にrust_decimal division/scaleを見ます。decimal.rsだけを検索してmean implementationを見落としません。

### 33.3 T0509 `numeric/effects.rs`

ownerはthread-local EffectSet一個とrecord/take二関数です。algorithm costを測るprofilerではなく、選択されたmaterialization/window pathがmem effectを要求したというruntime観測です。bytes0を無視し、takeでresetします。

新しいsort、HashMap、bucket Vec、finance allocationをeffectへ追加するなら、何を「copy bytes」と数えるか規則を先に作ります。len*size_of、capacity、node overhead、dependency allocationを混在させると比較できません。operation/category fieldがないので複数処理を一snapshotに合算する現在の契約も考慮します。

TLSをglobal atomicへ変えるとcross-thread集約は容易になるが、contentionとtest isolationが変わります。thread終了時回収を設ける別案もあります。V15のIO/time TLS metricと共通collectorへ統合する場合、destructive takeのownershipを揃えます。

### 33.4 walkthrough 183: mem_bytesが少ない
<!-- walkthrough -->

quantilesのRSSが増えたのにnumeric mem_bytesがsample length*8程度なら、bugとは限りません。point Vec、persistent Map nodes、allocator capacity、ABI payloadは一部または全部counter外です。記録call sitesを先に列挙します。

### 33.5 T0510 `numeric/error.rs`

StatisticsErrorとNumericError、二つのkind enum、builder、IntoDiagnostic、non-finite JSON encoderを所有します。algorithm errorを追加する際、どちらのdomainか、programmatic kind、default code、context override、extension namespace、audit keyを同時に決めます。

field追加はstruct constructor、destructure pattern、extension、audit、snapshot testへ波及します。optional sample_indexを加えるならhistogram、quantiles、correlation、regressionの発生点も更新します。Diagnosticだけへ後付けしても発生点でindexを捨てた後では復元できません。

finance errorを独立させる変更では、UnsupportedCurrencyとNPV InvalidPrecisionのmigrationを設計します。既存consumerが`math.precision.*` codeや`numeric.precision.error_kind`を監視している可能性があります。新旧keyのdual emit期間を検討します。

### 33.6 walkthrough 184: operation-specific code追加
<!-- walkthrough -->

correlation overflow専用codeを加えるならStatisticsErrorKindを増やすかcontext codeだけ変えるかを選びます。kind追加はexhaustive match互換、contextだけはcategory粒度を維持します。message文字列だけで区別する案はmachine consumerに弱いです。

### 33.7 T0511 `numeric/finance.rs`

CurrencyCode/table、三public function、pow helperがownerです。小さいfileだがdomain仮定が多いです。対応通貨四件、scaleだけのspec、sum-then-round、nearest-even、periodic compound、t0 cashflow、rate=-1差、unchecked Decimal arithmeticを持ちます。

通貨を追加するだけならtableだが、cash roundingやeffective dateを扱うならCurrencySpec構造、function signature、success metadataを変えます。Money型導入ならa/b/currencyの三引数を置き換え、mixed currencyを型で拒否します。既存Rust APIをcompat wrapperとして残せます。

powをexponentiation by squaringへ変えるとperformanceはO(log n)になるが、Decimal rounding/overflowの演算順が変わり、同じperiodでもlast digitsが変わり得ます。高速化が数値結果互換を自動保証しません。golden oracleとpolicy判断が必要です。

### 33.8 walkthrough 185: NPV rate validation追加
<!-- walkthrough -->

rate<=-1をすべて拒否する変更は現在成功するrate<-1をbreakingにします。domain安全性を上げるが、数学的用途を狭めます。strict finance wrapperを追加するか既存semanticsを変えるかを決めます。

### 33.9 T0512 `numeric/histogram.rs`

bucket value/state、validation rule H-01〜H-07、classification loop、Diagnosticへの即時変換を所有します。interval convention、input order、gap許容、last inclusive、label exactnessはすべてこのfileのpolicyです。

binary searchへ最適化するならbucketsが昇順・non-overlapである不変条件をvalidateで保証します。gap時のnot found、last inclusive、duplicate boundaryを維持します。bucket countが少ないbenchmarkではlinearの方が速い可能性もあります。

gapを禁止する変更は既存の意図的sparse bucketを拒否します。overflow/underflow bucketを別stateへ足す案ならreturn typeとfrontend HistogramBucketState contract、ABI record fieldが変わります。count u64からusize/i64への変換もchecked ABIで確認します。

### 33.10 walkthrough 186: bucket sort自動化
<!-- walkthrough -->

入力bucketを自動sortすればunsorted configを受けられるがoutput順も変わります。label display orderをcallerが入力順と期待する場合breakingになります。validation errorを維持する現行設計は、設定ミスを早く示す利点があります。

### 33.11 T0513 `numeric/iter.rs`

public rolling_average/z_scoreとprivate RollingWindowStateを所有します。window、sum、VecDequeの不変条件、non-finite absorbing policy、lazy scan、Option error channelが中心です。

NaN後に回復させるならclear時sum=0へし、即NaN emit後のfill semanticsをtestします。index/timestampを返すならIter item型が変わるためfrontend/ABIへ波及します。running sumのdriftを抑えるため毎N回再sumする案はwindow contentsを既に持つため実装可能だが、performanceと再現性が変わります。

windowを巨大値から守るlimitはRust API、legacy ABI、checked ABIで一貫させます。現在legacy negative→0、checked negative→errorという差も整理します。

### 33.12 walkthrough 187: rollingの一件欠落
<!-- walkthrough -->

expected output数がN-window+1と違うbugでは、まずnon-finite branchが即emitするか、scanがNoneをfilterするか、window0/短列かを見ます。値だけでなく入力indexとstate遷移を再現します。

### 33.13 T0514 `numeric/mod.rs`

最大ownerでありmodule gate/reexport、Numeric/Floating/OrderedFloat、lerp/clamp、basic stats、Iter extension、primitive/big implementations、effect snapshot、主要testを持ちます。変更対象が見つかりやすい反面、異なる責務を一fileに集めます。

basic percentileとstatistics percentile helperの重複、mean/varianceのOption縮約、median NaN policy、range Ord bound、mode tieが主要契約です。新しいbasic statisticを追加するとき、advanced error型を使うべきかOptionで十分かを決めます。

primitive macro変更は多数型へ広がります。clamp validationをResultにするとNumeric trait全体とfree facade、checked ABIが変わります。互換methodを残し`checked_clamp`を追加する案が現実的です。

### 33.14 walkthrough 188: meanがNoneになった
<!-- walkthrough -->

入力emptyだけでなくIter failureも`.ok()?`によりNoneになります。mod.rsを直す前にIter generator errorを再現します。Result版meanを追加すれば原因を保持できるがfrontend Option contractとの違いを設計します。

### 33.15 T0515 `numeric/precision.rs`

Precision enum、PrecisionValue trait、primitive/Decimal implementations、float factor式、Decimal round-trip、設定validation、digit countingを所有します。型ごとの同名operationが最も違うfileです。

rounding strategyを引数化するならenum追加、float/Decimal mapping、financeとの共有、frontend type、ABI integer encodingを更新します。placesをsignedにして十/百の位へ対応する変更では、factorの指数とlegacy clampを変えます。

digit countingをmantissa基準へ直す場合、小fractionの既存error/successが変わります。SQL DECIMAL semantics、rust_decimal scale、表示文字列のどれを仕様正本にするか先に決めます。property testを追加し、`0`, `0.0012`, trailing zero, negative, maxを固定します。

### 33.16 walkthrough 189: rounding bugのowner
<!-- walkthrough -->

f64 2.5とDecimal 2.5が違うreportは、bugでなくstrategy差かもしれません。precision.rsのtype-specific implとfinance strategyを確認し、期待するdomain ruleを決めてから変更します。

### 33.17 T0516 `numeric/statistics.rs`

QuantilePoint、LinearModel、quantiles二facade、correlation、regression、private percentile helperを所有します。finite validation、raw sum式、Map dedup、result modelのpostconditionが中心です。

stable online correlation/regressionへ置換するならhand-computed正常値だけでなくlarge offset、near singular、constant series、overflowを比較します。resultが少し変わるのは改善でもbreaking snapshotになり得ます。algorithm versionをmetadataへ出す案があります。

quantilesをinput順Listで返す変更はfrontend Map contractとABI tuple orderを変えます。duplicate pointを保持したいならMapでなくListが必要です。strict points APIを別に作ればclamp compatibilityを保てます。

### 33.18 walkthrough 190: r²がNaN
<!-- walkthrough -->

reportではstatistics.rsのslope/intercept finite checkだけで安心せずr_squaredを検査します。再現入力のraw sumsを記録し、denom_r branchを追います。postcondition commentと実branchの差をissueへ残します。

### 33.19 consumer atlas

九file外の主consumerはruntime `lib.rs`のlegacy/checked ABI、frontend std.math manifest、shared stdlib surface、LSP completion、benchです。本巻のTier A targetではないが変更影響を閉じるため参照します。特にfeature-off fallbackとowned handle lifecycleはalgorithm unit testだけで見えません。

### 33.20 test atlas

mod testsはtrait/basic/Decimal/finance、precision testsはrounding/config、statistics testsはadvanced normal/error、histogram testsはrule/metadata、error testsはprojection、numeric_checked_abi_testsはfeature/ownershipを押さえます。iter.rs/finance.rs/decimal.rs/effects.rs自身には独立test moduleがなく、mod.rsやconsumer testから間接検証されます。source fileごとのtest有無と契約coverageは同じではありません。

### 33.21 walkthrough 191: iter.rsを変更する
<!-- walkthrough -->

rolling_averageを変えても`numeric::iter::tests`は存在しません。numeric modのtest一覧にもrollingの詳細caseが少ないです。checked ABI ownership testだけでNaN stateやwindow edgeを保証しないため、新しいunit moduleを追加する必要があります。

### 33.22 feature atlas

defaultではnumeric module/checked fallbackの一部だけ、`decimal`単独ではDecimal/financeとprecision branch、`bigint`単独ではBigInt/BigUint、`ratio`はbigint込み、`numeric`は全て+metricsです。全組合せを一suiteで代替しません。cfg(not decimal) testの期待kind不一致のように、umbrella featureではcompileされないbranchがあります。

### 33.23 walkthrough 192: umbrellaだけがgreen
<!-- walkthrough -->

`--features numeric`35件がgreenでもdecimalなしprecision branchは未実行です。default full suiteのcfg(not numeric/decimal) test結果を別に記録します。feature matrixは集合の包含だけでなく異なるcode branchです。

### 33.24 atlasの使い方

変更要求を受けたら、七anchorからownerを一つ選び、上のconsumer/test/featureへ矢印を引きます。最後に未保証を一文で書きます。たとえば「percentileをstrictにする」ならT0514/T0516、frontend Option/Result、ABI envelope、config callers、NaN/out-of-range/duplicate tests、algorithm versionが影響します。

## 34. representative test・property・benchmark

testがgreenであることと、説明した全契約が証明されたことは同じではありません。既存testは正常な代表値と一部error branchを固定します。数値codeでは入力空間が連続かつ巨大で、NaN、signed zero、極値、round tie、algorithm conditioningがあります。example、property、oracle、feature、ABI、benchmarkを役割別に組みます。

### 34.1 focused owner suite

`--features numeric --lib numeric::`は35件を実行します。error4、histogram5、precision3、statistics8、mod15という構成です。decimal、bigint、ratioをumbrella featureが有効にするため、それらのcfg testも入ります。0 failed/ignoredはcurrent branchの重要なbaselineです。

しかし35件にiter.rs独立testはなく、rolling_averageとz_scoreはchecked ABIやdoc example中心です。finance.rs独立testもなくmod.rsの二testがcurrency/interest/NPVをまとめます。test数をfile coverageへ一対一対応させません。

### 34.2 walkthrough 193: `mean_and_variance`
<!-- walkthrough -->

[1,2,3,4]のmean2.5、variance1.25をassertします。正常値だけでなくpopulation分母を固定する証拠です。一方empty、singleton、NaN、large offset、Iter errorを保証しません。

### 34.3 walkthrough 194: `percentile_linear_interpolation`
<!-- walkthrough -->

unsorted四値のp=.5が25になります。sortとlinear interpolationを証明します。p範囲外、sample NaN、Infinity、extreme subtraction、effect snapshotはこのtest外です。

### 34.4 walkthrough 195: `median_mode_and_range`
<!-- walkthrough -->

同じ整数列でlower median3、mode2、range(2,9)をまとめて確認します。mode tie、empty、singleton、NaN非対応型、Hash collisionは直接検査しません。一testに三APIがあるためfailure時の位置はassert lineへ依存します。

### 34.5 precision tests

f64 round/truncate、Decimal valid scale/digits、Decimal overflowを押さえます。positive normal value中心で、negative midpoint、Float/Decimal rule差、large places、NaN/Infinity、precision0/29、scale>digits、leading fractional zeroを欠きます。precision semanticsを変更するならこのmatrixを増やします。

### 34.6 walkthrough 196: cfgで消えるtest
<!-- walkthrough -->

`decimal_precision_requires_decimal_feature`はcfg(not decimal)なのでnumeric umbrella suiteには現れません。default suiteでのみcompileされます。test sourceが存在することと今回commandが実行したことを分けます。

### 34.7 statistics tests

quantilesはnormal p25/p50/p95、lane root、float entries、mem effectを確認します。correlationはperfect positiveとlength mismatch/insufficient、regressionはreasonable model、insufficient、verticalを確認します。NaN、Infinity、constant y、large offset、duplicate/out-of-range point、r² postconditionは未検証です。

### 34.8 walkthrough 197: quantile mem effect
<!-- walkthrough -->

sample5件ならmem=true、bytes>=40をassertします。「少なくとも」とすることで他operationの残存effectやpoint allocationを許すが、test isolationが破れるとfalse positiveになり得ます。冒頭snapshot resetの有無を確認します。

### 34.9 histogram tests

正常count/sum、overlap H-03 code/rule/label、empty sample、error helper codeを固定します。empty bucket、non-finite bounds/sample、reversed、gap out-of-range、duplicate label、last maxは直接testがありません。rule H-01〜H-07のtable-driven testが有効です。

### 34.10 walkthrough 198: overlapだけでvalidation全体を代表しない
<!-- walkthrough -->

H-03 testがgreenでもH-02 finite/min-maxやH-04 duplicateのmetadataが正しいとは証明しません。source branchごとに最低一fixtureを置きます。error precedenceも複合invalid bucketで固定します。

### 34.11 error projection tests

StatisticsTagsの二namespace、NaN文字列化、precision metadata、currency metadataを確認します。Infinity/-Infinity、context code overrideのdefaultとの比較、missing optional field、message prefix、severity/notesは一部間接です。JSON schema consumerがあるならsnapshotを追加します。

### 34.12 checked ABI suite

numeric feature有効の名前filterでは5件が走ります。scalar value/Option、input owner再利用、negative window error、record payload、result iterator release、invalid payload、computation failure後input releaseを確認します。algorithmの数値edgeよりABI ownershipが主目的です。

### 34.13 walkthrough 199: input ownerは消費されない
<!-- walkthrough -->

一つのchecked values handleをmean、variance、percentileへ渡し、最後にreleaseします。三callがownerを奪わない証拠になります。Rust Iter API自体はconsumeするため、ABI decoderがVecをcloneして新Iterを作るadapter semanticsです。

### 34.14 walkthrough 200: output ownerはrelease必須
<!-- walkthrough -->

histogram/quantiles/rollingは新handleを返し、testがrelease status0を確認します。scalar resultと違いresource lifetimeがあります。failure時にhandleがnull/invalidでrelease不要かもenvelope契約で確認します。

### 34.15 feature-off ABI tests

default buildではround/truncate/clamp/z-score、iterator/record checked APIsがFeatureUnavailableを返すtestが走ります。feature-on5件とfeature-off3件は異なるcompile branchです。両方を実行して初めてfeature policyを確認できます。

### 34.16 full feature suite

`--features numeric --lib`はnumeric module以外のruntime testsも同じfeature setで走らせます。numeric reexport、ABI、metrics、preludeとの干渉を観測します。focused35とchecked5はfull suiteの部分集合なので独立件数として足しません。

### 34.17 default full suite

defaultはnumeric algorithm本体のfeature branchを含まない部分があるが、feature-off fallbackと他runtime回帰を確認します。V15時点で338 passだったという履歴だけでV16編集後を代替せず、確定時に再実行します。

### 34.18 feature matrix

最低でもdefault、decimal、bigint、ratio、numericを考えます。ratioはbigintを引くが明示単独commandでdependency関係を確認します。metricsなしdecimal構成ではeffect typeはcompileできてもexportやtestが変わる可能性があります。

### 34.19 walkthrough 201: decimal単独
<!-- walkthrough -->

Decimal/finance/precision branchはcompileするがBigInt/ratio testはないです。numeric umbrella greenだけではdecimal単独dependency不足を検出できません。Cargo feature declarationを正本にcommandを作ります。

### 34.20 property: meanのtranslation

finiteでoverflowしないdatasetへ定数cを足すとmeanもcだけ増えます。varianceは変わりません。ただしf64丸めにより近似propertyです。Decimalではscale上限を考慮します。empty/NaNは前提から除外します。

### 34.21 property: Welford oracle

小さな整数datasetを高精度rationalで平均・population variance計算し、f64/Decimal resultと許容差比較します。permutationで同じ数学値に近いことも検査します。ただしfloating algorithmは順序依存誤差を持つためbit equalityを要求しません。

### 34.22 walkthrough 202: permutation
<!-- walkthrough -->

[1e16,1,-1e16]と[1e16,-1e16,1]は数学的mean1/3だがf64更新順で差が出ります。propertyはabsolute/relative toleranceとconditionを設定します。差が大きければ安定化候補を示します。

### 34.23 property: percentile bounds

finite nonempty datasetならresultがmin..max内であること、p=0はmin、p=1はmax、sorted affine transformに対応することを検査します。endpoint subtraction overflowがあるため極値generatorではresult finiteを別propertyにし、現在破れるcaseをexpected issueとして記録します。

### 34.24 property: median/range/mode

median resultが入力要素の一つ、range min/maxが全要素を包含、mode resultが最大frequencyかつtie earliestという性質を整数列で検査します。mode tie oracleはindexを含みます。emptyはNoneということです。

### 34.25 property: round/truncate

通常範囲でround_to結果のscale誤差が0.5 unit以下、truncateは絶対値を増やさず0方向、idempotentであることを検査します。large placesやproduct overflowを別generatorにします。Float/Decimalはtie strategyが違うため共通exact oracleを使いません。

### 34.26 walkthrough 203: round idempotence
<!-- walkthrough -->

`round_to(round_to(x,p),p)`が一回目と同じかを広いfinite xで検査します。binary factor誤差によりbit-levelで破れる場合は数値許容差を使います。Decimalは正規化scaleも比較します。

### 34.27 property: Decimal precision

成功resultが指定scale以下、設定0<digits<=28かつscale<=digits、digit policyに従うことを検査します。ただし「digit policy」自体が現在string countであることをoracleへ明記します。仕様へ直すtestと現行regression testを混ぜないです。

### 34.28 property: rolling average

finite dataset、window>0ではoutput length=max(0,N-window+1)、各outputが対応slice meanに近いです。window1はidentity、constant inputはconstantということです。非有限generatorでは現行の即NaN+absorbing stateを別propertyにします。

### 34.29 walkthrough 204: rolling slice oracle
<!-- walkthrough -->

random length20、window5で、各iのoutputをinput[i..i+5]の直接sum/5と比較します。running sum driftにより誤差が出るのでtoleranceを使います。index mappingも検査します。

### 34.30 property: quantile dedup

output keyは全て0..1、昇順、一意で、valueはsample min/max内です。result lengthはclamped unique point数です。元point数との一致を要求しないことで現行Map semanticsを固定します。strict APIなら別propertyを置きます。

### 34.31 property: correlation symmetry

corr(x,y)≈corr(y,x)、corr(x,x)≈1（finite nonconstant）、positive affine transformで不変、negative scaleで符号反転します。large offsetで破れやerrorになるcaseを数値安定性suiteへ送ります。

### 34.32 walkthrough 205: correlation symmetryだけでは足りない
<!-- walkthrough -->

raw sums formulaは両方向同じ誤差を出しsymmetryを満たしながら誤った±1になる可能性があります。高精度oracleまたはcentered algorithmとの比較を併用します。

### 34.33 property: regression

exact line y=ax+bではslope≈a、intercept≈b、r²≈1ということです。x translationでslope不変、intercept変化、y translationでslope不変ということです。constant xはerror、non-finiteはerrorということです。constant yのr²0は現行policy fixtureにします。

### 34.34 property: histogram conservation

valid contiguous bucketsが全sampleをcoverすればsum of counts=N、bucket sums total≈input sum、各値は一bucketだけに入ります。last maxとshared boundaryをgeneratorで多く出します。gapありはout-of-range errorを期待します。

### 34.35 walkthrough 206: boundary generator
<!-- walkthrough -->

各bucketのmin、max、隣接直前/直後を生成します。last maxだけsuccess、途中maxは次bucketへ入ることをassertします。floating next_after相当を使う場合platform libraryを固定します。

### 34.36 property: finance

rate0のcompoundはprincipal、period0もprincipal（ただしrate変換可能）、rate0のNPVはsum、currency additionはcommutativeでscale policyに従います。line-roundingとの非結合性を「破れるべき性質」として反例にします。overflow範囲をgeneratorから除くtestと、panicしないchecked APIを目標にするtestを分けます。

### 34.37 benchmark baseline

bench_numeric_statisticsはmean large drift、variance random walk、percentile heavy tailを1,000/50,000件で測ります。各iterationはsource VecをcloneしてIterを作るため、algorithmだけでなくclone costを含みます。percentileはp50とp95のため同じsampleを二回clone/sortします。

### 34.38 walkthrough 207: benchmarkが測るもの
<!-- walkthrough -->

percentile benchmarkの時間が半減しても、sort最適化かclone削減かを分離できません。setupを`iter_batched`等へ分けるか、end-to-end costとして明記します。現在の名称はnumeric_percentile全体です。

### 34.39 benchmarkで欠けるもの

quantiles一括、correlation/regression large offset、histogram bucket数、rolling window幅、Decimal precision、finance periods、error path、ABI boxingを測りません。performance claimは三benchへ限定します。長時間memory/retentionも別profilerが要ります。

### 34.40 numerical oracle

f64結果は高精度Decimalだけを万能oracleにしません。Decimalにも28桁/roundingがあります。rationalやrug等の高精度、Python/MPFR参照、hand-computed small setを用途別に使い、versionを固定します。外部oracleと実装が違うpercentile definitionなら先に式を合わせます。

### 34.41 fuzzing

NaN payload、signed zero、subnormal、max/min、random length、invalid bucket、feature ABI handle generationをfuzzします。panic、nontermination、postcondition破れを探します。数学的意味のoracleがなくても、Resultを返すAPIがunwindしない、r²がfinite/0..1、bucket successでconservation、といったinvariantを検査できます。

### 34.42 mutation test

variance分母をcount-1へ、last bucket inclusiveをfalseへ、nearest-evenをawayへ、quantile clampを削除へ変えたmutationがtestで落ちるかを見ます。落ちなければ重要policyが未固定です。test件数でなく変異検出力を評価します。

### 34.43 evidence reportの書き方

command、feature、test names、pass/fail/ignored、時間、baseline commitを残します。focused35、ABI5、feature fullは重複を明記します。default suiteは別compile branchとして件数を並べるが合計「検証件数」にしません。

### 34.44 negative evidence

未実行のproperty、benchmark、fuzz、feature組合せは未確認と書きます。本巻で設計を提案しただけのtestを実行済み証拠へ混ぜないです。特にsigned minimum、large places、Decimal overflow、NaN rolling、cancellation、r² postcondition、finance large periodsは現行focused suiteのpassから保証されません。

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

sample内のNaNにも注意します。sortの比較不能をEqualとして扱う箇所があるため、NaNの位置はtotal orderを採用した実装ほど明確ではありません。結果がNaNになる場合も、有限値になる場合も、入力を受理した事実は変わりません。`quantiles`側のfinite検査とbasic `percentile`の挙動を混同しません。同じ「百分位」でも入口の契約が異なります。

### 35.4 medianが偶数件で違う

現在のmedianは偶数件の中央二値を平均せず、下側を選びます。たとえば4件ならsort後のindex 1が答えになります。このpolicyは整数や非加算型でも定義しやすい一方、一般的な記述統計の中央値と異なります。障害票に「medianが間違う」とだけ書かれたら、期待する定義と入力型を聞きます。二値平均へ変更すると、Numeric traitに加算・除算がないこと、overflow、Decimal rounding、整数の端数という新しい問題が現れます。

比較不能値も調べます。`partial_cmp`が`None`ならEqual扱いになるので、NaNを含むsortは統計的な順序を保証しません。ここで必要なのはsort implementationの微調整ではなく、入力domainを有限実数へ狭めるか、`total_cmp`を要求するかという型契約の判断です。

### 35.5 modeが同率で変わる

modeは頻度だけでなく同率時規則を持ちます。現在は最初に観測した値が残ります。入力順を変えた最適化、hash map iterationへ依存するrewrite、parallel集計は同じfrequency tableでも答えを変え得ます。再現時には値とcountだけでなくfirst-seen indexを記録します。安定性を守りたいならaggregateに最初のindexを保持し、比較keyを「frequency降順、first index昇順」と明文化します。最小値を選ぶpolicyへ変えるなら`Ord`制約が必要となり、利用可能な型集合まで変わります。

### 35.6 rolling averageが途中から出ない、またはNaNが続く

outputが一件もない場合、windowが0か、入力長がwindow未満かを分けます。window 0はerrorでなく空iteratorです。設定typoが沈黙するので、callerがwindow>0を検査しているかを見ます。入力長不足は通常のwarm-upであり、streaming dashboardなら「未計算」と表示するのが自然です。

途中からNaNが続く場合は、非有限値を一度受け取った時点のstate transitionを追います。現在の実装はdequeをclearし、sumをNaNにして、その場でNaNをemitします。その後の有限値を足してもIEEE則によりsumはNaNのままなので、windowから異常値が抜けたら回復する設計ではありません。これは「直近window」の直感と異なる吸収状態です。processを再起動すると直るという報告は、stateが初期化された証拠になり得ます。

回復型へ変更するなら、単にdequeをclearするだけでは足りないです。sumも0へ戻し、新しいwindowが満ちるまでemitしないか、NaNを含むwindowだけNaNにして古い値が抜けたら回復するかを選びます。後者は非有限値の個数をstateに持てば実装できます。いずれもoutput数と時刻alignmentが変わるため、dashboard、alert、test fixtureを同時に見直します。

### 35.7 zscoreが`None`になる

zscoreは平均と標準偏差が計算できても、標準偏差が0以下または非有限なら`None`です。constant seriesでは全要素が平均と同じなので数学的には0除算となり、現在は値を返しません。callerが`None`を欠損dataとしてdropすると、constant segmentそのものが消えます。異常検知用途ではconstant seriesをz=0とする別policyもあり得るが、意味を変えるので明示的なoptionにすべきです。

小さすぎる分散が丸めで0になった場合も同じ症状になります。入力scale、variance algorithm、sqrt後の値を順に記録し、真にconstantか数値的に退化したかを分けます。標準化前に大きなoffsetを引く、より高精度型を使う、あるいはminimum variance thresholdをdomain policyとして持つ選択肢があります。

### 35.8 correlationがerror、NaN、または不自然な±1になる

長さ不一致、空入力、非有限入力、分散0はまず契約違反として切り分けます。次に有限で非constantなのに結果が不自然なら、raw sums式のconditioningを疑います。大きな共通offsetと小さな変動を持つdataでは、巨大な近接値を減算して小さな共分散を得るため、有効桁を失います。`x=10^15+small_delta`のような縮小fixtureで再現できます。

symmetryや範囲内というpropertyだけでは誤りを捕まえられません。両方向が同じ丸めを受ければsymmetryは成立するし、誤った値でも±1へ収まります。centered two-pass、高精度oracle、既知のlinearly independent datasetと比較します。結果を最後にclampしても、algorithmの情報損失は直りません。clampはごく小さな境界超過の正規化には使えるが、巨大なcancellationを隠す用途ではありません。

### 35.9 regressionの傾きが巨大、r²がNaNになる

まずxの分散を確認します。xが完全にconstantならerrorだが、ほぼconstantなら非常に小さな分母により傾きが巨大になります。これは実装bugの場合も、ill-conditionedな問題を忠実に表した場合もあります。「condition numberが悪い」とは、入力の小さな摂動が出力の大きな変化になる性質をいいます。algorithmの安定化だけで、問題そのものの悪条件を消すことはできません。

現在のraw sumsはさらに丸めを増幅し得ます。xとyを中心化してからcovariance/varianceを計算する参照版と比較します。r²についてはconstant yが0というpolicyを持つ一方、中間演算のoverflowや非有限化を最終postconditionが完全には遮断しません。成功値なら必ずfiniteかつ0..1という契約を期待するcallerは、現状のsourceと一致しているかをtestで確認すべきです。

interceptの異常だけが目立つ場合、大きなx平均に小さな傾き誤差を掛けるため、傾きのわずかな差が切片で増幅されます。傾き、x平均、y平均を別々に見ます。表示桁を減らして「直った」ように見せるのではなく、予測値の誤差とparameterの誤差を分けて評価します。

### 35.10 histogramの境界件数が一つずれる

各bucketは通常`min <= x < max`、最後だけ`min <= x <= max`です。共有境界の値は後ろのbucketへ入り、全体の最大値だけ最後へ入ります。この規則を知らず全bucketをclosed intervalとして数える参照実装とは、境界ごとに差が出ります。bucket定義、sort順、最後の判定をsourceで確認します。

gapは構築時に禁止されません。隣接bucketの間に値が落ちると、集計中にout-of-range errorとなります。errorまでに内部countが更新されていても、公開結果は捨てられるためpartial histogramは返りません。overlapや重複境界はvalidation対象だが、「連続して全domainをcoverする」は別の不変条件です。設定生成器側で保証するか、strict constructorを追加します。

labelが違うという問題では、表示labelと数値境界を分けます。labelは同一性やmembershipを決めるものではありません。翻訳、丸めた表示、単位変換により同じlabelでも異なる区間になり得ます。保存形式やAPI responseはmin/maxとinclusive policyを含め、labelだけを永続keyにしません。

### 35.11 f64とDecimalで丸め結果が違う

f64経路はhalf-away-from-zero、Decimal precision経路はnearest-evenを使います。ちょうど中間点で差が出るのは実装の不安定さではなくpolicy差です。ただしf64の`2.675`のような十進表示は二進表現で厳密な中間点でない場合があり、丸めmodeの説明だけでは結果を予測できません。入力がどの表現へ変換されたか、scale factorの乗算でoverflowしないかも見ます。

会計domainでDecimalを選んでも、外部からf64を経由してDecimalへ変換すれば、既に二進丸めが入っています。文字列から直接parseする経路と比較します。再現fixtureにはsource literal、parse path、内部scale、rounding strategyを残します。「小数点以下二桁」という要件は表示formatだけか、演算ごとのquantizationか、最終結果だけのroundかも区別します。

### 35.12 Decimal precisionが小さい値を拒む

significant digit検査は数学的な有効数字ではなく、正規化したDisplay文字列中のASCII数字を数えます。したがって`0.0012`では先行する0もcountへ含まれ、直感より多いです。`digits`と`scale`の検証自体は0<digits<=28、scale<=digitsだが、値の判定policyは名称から想像されるものと違います。errorが出たら文字列表現を再現し、何桁が数えられたかを確認します。

この挙動を修正する場合、先行0、末尾0、整数部0、負符号、scientific notation、Decimal内部scaleをどう扱うかを仕様化します。表示文字列への依存を残すとformat変更がvalidation変更になります。mantissaとscaleから数学的桁数を計算するか、precisionを「保存可能なtotal digits」と定義するかを選ぶ必要があります。

### 35.13 currency_addが未知通貨を通す、または合計が合わない

`CurrencyCode`はuppercase化するが、既知code集合へのvalidationを行いません。従って`ZZZ`も構築できます。換算tableの存在とcode型の妥当性を同一視しません。単純加算APIではcurrencyが同一かをどこで保証しているかを確認します。文字列比較だけなら、未知同士でも一致し得ます。

合計差はsum-then-roundとline-roundingの順序差を調べます。各明細を二桁に丸めてから足すledgerと、未丸め明細を合計して最後に丸める実装は一般に一致しません。加算は交換法則を満たしても、途中roundを含めれば結合法則が崩れます。どちらが正しいかは税務・会計policyに依存します。API名だけから決めず、transaction boundaryと監査要件を確認します。

Decimal演算は常にResultでoverflowを返すとは限りません。大きな値や多数明細の障害では、panicの有無、checked operationの使用、最大桁数を調べます。通貨code errorと算術範囲errorを同じInvalidPrecisionへ押し込むと運用判断を誤るため、error分類も一緒に見ます。

### 35.14 compoundとNPVが予想と違う

compoundはperiod回の反復乗算です。period 0でもprincipalを返すが、rateのDecimal変換は先に行うため、不正rateなら失敗します。rate<-1も拒否されず、負のfactorをperiod回掛けます。金融商品として許されるrate domainと純粋な算術関数のdomainを区別します。

計算量はperiodに比例します。極端なperiodで遅い場合、I/Oやallocatorでなくloop自体が原因になり得ます。指数二乗法へ変えると乗算回数は減るが、Decimalの有限precisionでは丸め順が変わり、結果がbit一致しない可能性があります。performance修正は互換性判断を伴います。

NPVは最初のcash flowをt=0として割り引かず、空入力は0です。callerが最初をt=1と考えると全項が一期間ずれます。rate=-1は分母0なので拒まれるが、error variantが金融domainを直接表すとは限りません。日付間隔が不規則なcash flowに通常NPVを使うと意味がずれるため、XNPV相当の日時付きAPIが必要です。

### 35.15 effectが見えない、別threadで欠ける

numeric effect collectorはthread-localです。作業threadで発生したeffectを別threadからdrainしても取得できません。async runtimeでtaskがthreadを移動する環境では、論理requestとcollectorの所有threadが一致する保証を確認します。collectorはdestructive readなので、debug toolが先にdrainすれば本来のconsumerには残りません。

記録byte数は完全なheap使用量やserialization sizeではなく、実装が定義した概算です。memory accountingへ流用しません。effectが0件という観測は「処理がなかった」だけでなく、feature-off、別thread、既drain、記録対象外の経路を意味し得ます。診断ではcollector install/clear/drainの順序とthread idを記録します。

### 35.16 feature unavailableなのにlegacy symbolが成功する

checked ABIは機能不在をstructured errorにする一方、legacy symbolの一部はidentityやnullを返します。programがcrashしないことと、数値処理が実行されたことを混同しません。build時feature、呼ばれたsymbol、checked/legacy lane、返却ownerを確認します。

feature matrixの障害はsource treeだけ読んでも再現できません。`cfg`で選ばれたbranchとCargo feature展開を記録します。numeric umbrellaはdecimal、bigint、ratio、metricsを含むため、`numeric`ありの成功を個別featureなしの保証へ一般化しません。frontend manifestが関数を公開していなければ、Rust APIが存在してもReml programから到達できません。

### 35.17 診断記録の最小単位

数値障害の再現資料には、入力値だけでなく型、構築経路、iteration順序、feature、rounding、algorithm version、error projectionを含めます。統計値はdatasetの並びを変えると丸めが変わり、Decimalは文字列parseとf64変換で値が変わり、ABIはlaneでerror情報量が変わるからです。

再現を小さくするときは、症状を残す最小件数まで削ります。percentileなら補間が残る2〜4件、histogramなら問題境界と両隣、correlationならoffsetと変動を表す数件、financeならrounding差を出す二明細でよいです。巨大なproduction dumpをそのままtestへ置くより、最初に契約が分岐する値を見つける方がsource理解を進めます。

## 36. 現行設計から導ける代替案

ここまでの注意点は、すべてを一度に作り直す理由ではありません。現行APIは小さく、Rustの標準型から使いやすく、正常系のcostも理解しやすいです。代替案を考える目的は、どの曖昧さを型へ移し、どの互換性を残し、どのcostを受け入れるかを明示することです。

### 36.1 `Finite<T>`で非有限値を入口から除く

`Finite<f64>`を検証済みnewtypeとして導入すれば、mean、variance、correlation、regressionの内部でNaN/Infinityを繰り返し検査する必要が減ります。`Ord`やhashを安全に実装できる範囲も広がります。失敗indexをconstructorで返せば、後段の`None`圧縮より診断しやすいです。

代償は変換境界の増加です。streamから一件ずつ入るdataでは、各値のvalidation costとerror handlingがcallerへ現れます。IEEE propagationを利用したい科学計算には制約が強すぎります。従って既存の自由なAPIを残し、strict statistics layerだけで使う段階的導入が現実的です。

### 36.2 `NonEmpty`と`Probability`でdomainを表す

空入力を許さない統計量は`NonEmptySlice`や`NonEmptyIter`を受け取れば、emptyとconversion failureを同じ`None`へしなくてよいです。percentile pointは`Probability` newtypeで0..1かつfiniteをconstructor時に保証できます。clampが必要なUIは`Probability::clamped`、設定fileは`try_new`というように意図を分けられます。

型の追加は公開surfaceを増やします。FFIやReml frontendへ出すときのrepresentationも必要になります。まずRust内部でconstructorとconversionを整え、ABIはplain value+checked constructorにする方法があります。重要なのは名前で安全そうに見せることではなく、不正状態をどこで拒否したかをerrorに残すことです。

### 36.3 `Moments` aggregateで統計計算を共有する

count、mean、M2、min、maxを持つ`Moments`を一passで構築し、meanとpopulation/sample varianceをそこから取得します。chunk同士を結合する公式を実装すればparallel/distributed処理にも使えます。複数統計を別々にiteratorへかける重複走査を避けられます。

しかしpercentileやmodeは有限個のmomentだけから復元できません。何でも一つのaggregateへ押し込むと、結局全sample保持や巨大なfrequency mapになります。streaming exact、streaming approximate、materialized exactを型またはmoduleで分離します。merge順による浮動小数点差もdocumentします。

### 36.4 percentileとquantilesのstrict/lenient分離

`percentile_strict`はp範囲外、非有限sample、空入力をtyped errorにし、`percentile_clamped`はUI向けの現在挙動を提供します。複数pointは一度sortして全て計算し、元のrequest順と重複を保つsequence版、clamped keyでdedupするmap版を分けます。これによりMapの自然な一意性がrequestの情報を消す問題をAPI名で表せます。

さらにalgorithm definitionをenumで選べるが、選択肢を増やすだけでは互換性が良くなりません。default方式とversionを固定し、serialized reportへmethod idを残します。過去reportの値を再生成するとき、library更新後も同じ定義を選べるようにします。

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

checked化は戻り値を変えるため、既存関数を置換せず`try_` APIから始めます。既存のpanic behaviorを互換性として永続化する必要はないが、migration期間には明確なdeprecationとrelease noteが要ります。error metadataへ元の金額を無制限に入れず、indexとoperationを中心にします。

### 36.9 `Rate`、`Periods`、日付付きcash flow

rateのdomainをconstructorで表します。discount factor用途ならrate>-1、純粋な成長率なら別domainを選べます。periodは単なるu32ではなく頻度と期間単位を伴うことがあります。年率を月数へ直接適用する誤りを型だけで完全に防げなくても、`PeriodicRate`と`PeriodCount`で入口を明確にできます。

不規則日付には`DatedCashFlow`とday-count conventionを受けるXNPVを別APIとして置きます。既存NPVは等間隔、先頭t=0という契約を短い名前の裏に隠さずdocumentします。金融関数は式が短くても、calendar、rounding、domain契約が実装量以上に重要です。

### 36.10 typed error hierarchy

現在のStatisticsErrorとNumericErrorは診断表示へ投影できるが、複数原因が同じvariantへ集まる箇所があります。`EmptyInput`、`NonFinite{index}`、`LengthMismatch`、`DegenerateVariance`、`OutOfRange{value}`、`ArithmeticOverflow{operation,index}`、`FeatureUnavailable`を区別すれば、callerがretry、設定修正、data quarantineを選べます。

細分化しすぎると公開ABIが硬直します。Rust内部の詳細errorと、安定した外部error codeを二層にします。diagnostic metadataは機械判定用の固定keyと、人間向けmessageを分けます。`data.stats`と`numeric`に同じ情報を重複させる場合は、互換期限とcanonical locationを決めます。

### 36.11 scoped effect collector

thread-local global queueの代わりに、scope objectを作って処理へ明示的に渡す、またはtask-local contextを使います。scope終了時にeffectsを回収すれば、別requestのdrainやthread移動による欠落を減らせます。nested scopeのmerge規則と上限も定義できます。

明示引数は関数signatureを汚すため、すべての低層数値関数へ渡す必要はありません。instrumented adapter層で記録し、pure algorithmはcontextを知らない設計もあります。計測と計算を分けるとtestが簡単になり、byte estimateの意味もadapterごとに明示できます。

### 36.12 capabilityを明示するfeature API

legacy identity fallbackはsilent degradationを招きます。起動時にcapability setを取得し、frontend/hostが必要機能を交渉します。checked symbolは常に同じ形で存在し、機能不在なら安定error codeを返します。manifest生成をCargo featureから自動検証すれば、Rust APIとReml surfaceのずれを検出できます。

互換性のためlegacy symbolを残す場合も、telemetry effectまたは一度だけのwarningでfallbackを観測可能にします。ただしlibraryが勝手にstderrへ出すのではなく、hostのdiagnostic channelへ渡します。静かな成功より、選択可能で監査可能な縮退を目指します。

### 36.13 algorithm provenance

統計reportへlibrary versionだけでなく、percentile method、variance denominator、rounding mode、feature/capabilityを記録します。数値結果を後日比較するとき、source変更による差とdata変更による差を分けられます。全てのscalarに巨大なmetadataを付ける必要はなく、job-level manifestで共有できます。

provenanceは再現性を高めるが、誤ったalgorithmを正当化するものではありません。version付き結果にもvalidationとquality metricが要ります。migration時は旧方式と新方式を同一datasetで併走し、差の分布を示してからdefaultを切り替えます。

## 37. sourceを変更するための実践演習

以下の演習は完成codeを写す課題ではありません。各変更がどの契約を動かし、どのtest、frontend、ABI、文書へ波及するかをsource treeで追う訓練です。実装前に現行挙動のcharacterization testを置き、変更後の期待を別testとして書きます。

### 37.1 標本分散を追加する

現行のpopulation varianceを置換せず、sample variantを追加します。aggregate更新は共通で、最後の分母だけcount-1となります。ただし必要件数とerror/None policyを決めます。一件ならundefinedとして`None`、二件なら計算可能です。名称、doc、frontend登録、ABI symbolが母分散と混同されないかを確認します。

testは手計算small set、translation invariance、constant data、large offsetを含めます。populationとの差が必ず見える二件または三件を置きます。既存testの期待値を書き換えるだけでは、互換性を壊して追加機能を得たことになります。

### 37.2 strict percentileを追加する

pが0..1外ならclampせずerrorにし、sampleの全値をfinite検査します。errorにはpointまたはsample indexを含めます。既存percentileの補間式を共有しつつ、validation層を分けます。NaN sampleをsortした後に発見するのではなく、materialize直後に拒むと原因indexを保てます。

property testでは全成功keyがdomain内、境界0/1がmin/max、範囲外が必ずerror、NaN位置が報告されることを見ます。既存lenient APIのclamp fixtureは残し、二つの契約が意図せず再統合されないようにします。

### 37.3 rounding modeを選択可能にする

FloatとDecimalで共通の`RoundingMode`を設計し、nearest-even、half-away、toward-zero、floor、ceilのうち必要な集合を実装します。型ごとにbackendが支援するmodeが違うため、名前だけ合わせて結果を近似しません。中間点、負値、signed zero、large places、subnormalをtestします。

既存関数のdefaultは互換性のため維持し、新関数またはoptionでmodeを受けます。finance APIはcurrency policyからmodeを選び、callごとの自由指定を許すか検討します。表示formatのroundingと保存値のquantizationを分けます。

### 37.4 rolling averageを回復可能にする

非有限値を含むwindowだけNaNにし、値がwindow外へ出たら有限結果へ戻る仕様を選びます。dequeには全値を保持し、finite sumとnon-finite countを別stateにします。push時とpop時にcountを更新します。InfinityとNaNを同じ扱いにするかも決めます。

testは異常値の直前、投入時、window内、排出直後のoutputを時系列で固定します。window1、window0、短い入力も再確認します。現在のabsorbing behaviorを期待するconsumerがいる可能性があるため、既存型の破壊変更より別policy constructorが安全です。

### 37.5 contiguous histogram constructorを作る

隣接bucketで前のmaxと次のminが一致することを検査します。f64の近似比較を使うと意図しないgap/overlapを許すため、境界は同じ値を共有する表現、あるいはordered finite wrapperを使います。最後だけmax inclusiveというmembership policyをlayoutへ持たせます。

configuration errorはdata投入前に返します。集計中のout-of-rangeは本当にdataがlayout外だった場合だけになります。underflow/overflow bucketをoptionで追加するなら、conservation propertyが常に成立する設計にできます。

### 37.6 checked currency sumを実装する

各amountのcurrency一致を検査し、checked_addで合計し、指定policyで一度roundします。errorには最初に不一致またはoverflowしたindexを入れます。空入力のcurrencyをどう決めるかが難しいため、期待currencyを引数で受けるか、NonEmpty inputにします。

line-rounding版も必要なら別名にします。二つの反例をdocumentationへ載せ、どのledger conventionに対応するかを説明します。unknown currencyのminor unitを暗黙に2へせずmetadataを要求します。

### 37.7 compoundを高速化する

period回loopを指数二乗法へ変え、乗算回数をO(log periods)にします。まず現行結果と新結果を広い範囲で比較し、Decimal丸め順による差を測ります。bit互換が必須なら、新algorithmを別versionとして提供するか、途中roundの規則を再現できるか検討します。

benchmarkはperiodを対数scaleで増やし、conversionやsetupを分離します。period0/1、factor0/1/-1、overflow直前をtestします。速さだけでなく、checked multiplicationがどのstepでerrorを返すかも契約となります。

### 37.8 XNPVを追加する

cash flowごとに日付を持たせ、基準日からの日数を年fractionへ変換します。day-count convention、timezoneを含まないcalendar date、同日複数flow、基準日前flow、rate domainを決めます。通常NPVの等間隔indexを流用しません。

既知の手計算例と外部参照を使うが、参照softwareのday-countとroundingを明記します。date sortをAPIが行うか、入力順を尊重するかも結果に影響します。empty、duplicate date、leap yearをtestします。

### 37.9 errorへ失敗indexを加える

quantiles、correlation、regression、financeで、変換または非有限値が最初に出たindexを保持します。iteratorのenumerate位置と元collection indexが同じとは限らないため、APIが何のindexを返すかをdocumentします。filter後のordinalならそのように名付けます。

ABI diagnosticへ数値indexをmetadataとして出し、message parsingを不要にします。privacy上、値そのものは既定で含めません。checked ABIの`computation_failed`へ全詳細を潰さず、stable external codeとoptional detailを設計します。

### 37.10 DecimalとfinanceをReml surfaceへ公開する

Rust moduleが完成していることだけで公開を決めません。Reml側の型表現、literal/parse、ownership、error、feature negotiationを先に設計します。Decimalをf64として渡せば目的を失うため、文字列または専用handleのABIが必要になります。handleならclone/drop、panic containment、invalid handle testを追加します。

frontend manifest、型検査、runtime symbol、standard library document、exampleを一つのvertical sliceとして追加します。feature-off時はcompile-time unavailableにするかruntime checked errorにするかを統一します。finance APIはMoney/Rate設計が固まる前に薄いstring+number関数を正準surfaceとして固定しません。

### 37.11 演習の完了判定

各演習はcodeがcompileしただけでは終わりません。現行契約の説明、変更後contract、negative test、property、benchmarkが必要な場合のbaseline、frontend/ABI影響、migration noteを揃えます。source mapのどのanchorが変わったかを記録し、本書の該当節も更新します。

## 38. 本文で使った専門語をsourceへ結び直す

用語集は検索には便利だが、用語の意味は使われた判断の中で理解する方が強いです。本節は単独の辞書ではなく、本巻のsource読解で何を見分けるための言葉だったかを再接続します。

### 38.1 数値安定性とconditioning

数値安定性は、有限精度の丸めがalgorithmによってどれほど増幅されるかという実装側の性質です。varianceのWelford更新はraw squared sumsより安定であり、correlation/regressionのraw sumsはlarge offsetでcancellationを起こしやすいです。一方conditioningは問題そのものの性質で、ほぼconstantなxから傾きを推定する問題はどの良いalgorithmでも入力摂動に敏感です。安定algorithmへ変えることと、悪条件入力をwarning/errorにすることは別の対策です。

### 38.2 cancellation、overflow、underflow

cancellationは近い二数の減算で有効桁を失う現象です。raw covarianceの巨大項同士の差が例になります。overflowは表現範囲を超えることで、f64ならInfinity、Decimalやintegerではpanic/error/wrapなど型とoperationにより違います。underflowは極小値がsubnormalや0へ近づくことをいいます。どれも「精度が悪い」で一括りにせず、最初に発生する演算をsourceで特定します。

### 38.3 母集団、標本、推定量

母分散は手元の全体を母集団とみなしcountで割ります。標本分散はより大きな母集団から抽出したsampleとしてcount-1で割ります。不偏推定量という語は、繰り返し標本抽出したとき期待値が母parameterに一致する性質を指します。現在のvarianceがcountを使うことはalgorithm detailではなく、関数がどの量を返すかという意味論です。

### 38.4 quantile、percentile、補間

quantileは分布を指定割合で区切る値、percentileは割合を百分率で表す文脈が多いです。本巻のAPIはpointを0..1で受けます。有限sampleでは区切り位置が要素間に来るため、補間方式が必要になります。同じ名前でも位置公式と補間が違えば結果が違います。sourceではsort、rank計算、lower/upper index、weightの四点を読みます。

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

effectは数値計算そのものの返り値とは別に記録される観測可能な出来事です。thread-local collector、destructive drain、概算byte数という実装特性を持ちます。diagnostic projectionは内部errorをcode、message、metadataへ写す処理です。投影で詳細を落とすとcallerの判断能力が下がるが、内部型をそのままABIへ露出すると互換性が硬直します。二層設計が必要になる理由です。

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

変更するときは、正常例だけでなく最初に分岐する境界例をtestにします。source targetとtestを相互参照し、Rust API、frontend manifest、ABI、documentのどこが公開surfaceかを記録します。最後にbenchmarkやpropertyの証拠範囲を限定し、未確認のfeature組合せを成功件数へ混ぜないです。

### 39.2 実践lab: 一つのlarge-offset datasetを全経路で読む

章末の実践labでは、`x = [1_000_000_000_000, 1_000_000_000_001, 1_000_000_000_002]`と`y = [10, 12, 14]`を同じ入力としてbasic statistics、correlation、regression、diagnostic surfaceへ順に流します。値の絶対量は大きいですが、xの変動幅は2しかありません。この組合せは、数式上は単純なのにraw sumを使う実装でcancellationが起きやすいです。各関数を別々の例で説明するより、一つの値列が変換と公開境界を通るたびに何を保持し何を失うかを比較できます。

まず`mean`と`variance`を読みます。meanのWelford更新ではcountを一増やし、現在値と旧meanの差をcountで割って新meanへ加えます。最初から巨大な総和を作って最後に3で割る方式より、途中sum overflowや桁落ちを抑えられます。varianceもM2を逐次更新するため、`sum(x*x) - sum(x)^2/n`という差の大きい二数を最後に引きません。手計算ではmeanが`1_000_000_000_001`、母分散が`2/3`となります。test oracleではdecimal literalの完全一致を無理に要求せず、実装がf64へ変換する位置と許容誤差を明記します。

同じxを`percentile`へ渡すと事情が変わります。iteratorはmaterializeされ、f64へ変換された値がsortされます。p=0.5なら中央要素を選ぶが、p=0.25ならrank、lower/upper index、weightを通じて補間します。Welford stateは再利用されません。値が2^53を越えるfixtureへ拡張すると隣接整数が同じf64へ丸められ、sort後にdistinctnessを失い得ます。large-offsetという同じ言葉でも、varianceではcancellation、percentileではrepresentation collapseが主なriskになります。

`quantiles`ではrequested pointをMap keyへ入れる前後を追います。0.25を二回要求しても結果containerが一意keyなら一件へ畳まれます。入力値列のduplicateとquantile requestのduplicateは別問題です。前者はdistributionの重みとして残す必要があり、後者はAPIがsequenceかmapかで保持方針が変わります。labでは結果値だけでなくrequest件数とresult key件数を記録し、dedupが計算前か後かをsourceで確認します。

次に`correlation(x, y)`を実行します。数学上は完全な正の線形関係で相関1です。しかしraw sums方式が`n*sum_xy - sum_x*sum_y`と`n*sum_x2 - sum_x^2`を使うなら、非常に大きく近い値の差を取ります。丸めによってdenominatorが0、負、非有限になる可能性があります。return型がOptionまたはResultでも、成功値のpostconditionとしてfiniteかつ[-1,1]を必ず検査するかを読みます。clampだけで1へ押し戻す実装は、小さな丸め越境には有効でも、計算自体が意味を失った場合を隠します。

`linear_regression`も同じraw sumsを使う場合、傾き2、切片`10 - 2*1_000_000_000_000`という大きな負値を求めます。傾きが正しくても切片計算で誤差が増幅されます。r²をcorrelationの二乗から作るか、residual sumから作るかでもfailureが異なります。labではslope、intercept、prediction at mean x、r²を別々にassertします。predictionが元y meanへ戻るかを見ると、slopeとinterceptの誤差が相殺されているだけのcaseも発見できます。

安定化patchの比較対象として、xとyの平均を先に求め、中心化した`dx`と`dy`の積を加算する二pass版を用意します。元版と新版をsmall centered data、large-offset data、constant x、non-finite、length mismatchへ適用します。large-offsetだけ改善し通常dataを壊していないかを確認します。iteratorを二度走査できないsurfaceなら、一度Vecへmaterializeするcostかonline covariance stateを選びます。algorithm変更を「精度向上」の一語で済ませず、allocation、pass数、mergeability、error policyを同時に記録します。

このdatasetをDecimalへ渡す経路も分けます。整数をDecimalへ直接構築する場合と、いったんf64にしてからDecimalへ変換する場合では、入力precisionが異なります。Decimalを使ったという事実だけで前段のbinary roundingは回復しません。`PrecisionValue`やroundingを適用するなら、変換前、各中間演算、最終表示のどこでquantizeするかを記録します。金融関数のsum-then-roundとline-roundingの差と同じく、丸め位置が結果の契約です。

failureを公開surfaceまで追うときは、RustのStatisticsError、GuardDiagnostic、checked ABI error、legacy fallbackを同じ表へ潰しません。large-offsetでnon-finiteになった場合、内部errorがindexやoperationを持つか、diagnostic codeがstability failureを区別するか、checked ABIがstructured metadataを残すか、legacy laneがnullやidentityへ縮退するかを一段ずつ見ます。feature-offのUnavailableと計算中のNonFiniteを同じ外部codeにすると、callerはbuild設定変更とdata quarantineを選べません。

effect collectorもlabに含めます。計算threadでeffectをdrainし、algorithm名、概算byte、成功/失敗が何件記録されたかを見ます。別threadでdrainした0件を「pure calculationだった」と解釈しません。二pass安定版がtemporary Vecを持つならbyte estimateが増えるべきか、pure algorithm層はeffectを知らずadapterだけが記録するかを設計します。性能改善の比較ではexecution timeだけでなくallocationとobserver costを分離します。

最後にcharacterization testの順序を固定します。第一に現行small dataの期待を保存します。第二にlarge-offsetで現れる誤差またはfailureを再現します。第三に新algorithmのpostconditionを赤testとして置きます。第四にfeature-on checked ABIとdefault feature-off fallbackを別binaryで確認します。第五にfrontend manifestから新APIへ到達できるかを確認します。Rust unit test一件がgreenでも、Remlから呼べずABI ownerが壊れていればsource変更は完了していません。

このlabの狙いは特定の数値を暗記することではありません。一つのdatasetを保ったまま、streamingとmaterialization、stable updateとraw sum、binary/Decimal表現、typed errorとprojection、featureとcapabilityを切り替えることで、結果差のownerを特定します。読者が別のnumeric関数を追加するときも、値のdomain、変換位置、state、postcondition、公開laneを同じ順で問えます。

### 39.3 本巻が提供する到達点

読者はNumeric/Floating traitからprimitiveとDecimal実装へ降り、basic/advanced statistics、rolling state、histogram、finance、error/effect、feature ABIまでsource上の経路を辿れます。平均やNPVの式を知るだけでなく、なぜ`None`になり、どこでNaNが残り、どの境界がinclusiveで、どのroundingが選ばれ、なぜRustで存在する関数がRemlから呼べないかを説明できます。

完全解説とは、全行を同じ密度で言い換えることではありません。設計判断が集中する行、境界値で意味が変わる分岐、型とfeatureが到達可能性を変える接合部を、読者が自力で再発見できる形にすることです。本巻の9 targetと7 anchorは、そのための地図です。地図を使って未掲載のnumeric関数を開いたときにも、入力契約、状態、数値誤差、failure、公開surfaceという同じ問いを適用できれば、本巻は一冊の技術書として役割を果たしています。

次巻ではruntimeのparse/format境界へ進みます。そこでは文字列が型付き値へ変わる地点、localeや文法、failure位置、allocation、ABI ownershipが主題になります。本巻で扱ったDecimalの文字列変換、CurrencyCodeの正規化、diagnostic projectionはその接続点です。数値の意味がparse前後で変わらないことを確かめるためにも、本巻のrepresentationとdomain contractを次巻へ持ち越します。
