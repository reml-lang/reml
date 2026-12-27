# `std.math`

`std.math`は、数値演算・集計・統計の標準面である。本章は、その公開契約と、データ品質・診断に対応するメトリクスの契約を定める。

基本数値ユーティリティと集計は[§4](#4-数値プリミティブと集計)、統計・データ品質は[§5](#5-統計データ品質サポート)、メトリクス・精度・Decimalは[§6](#6-メトリクス精度-decimal)を参照する。時刻や時間を扱うAPIは[`std.time`](../time/reference.md)で確認する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {mem}`, `effect {audit}` |
| 正準名 | `std.math` |
| 契約参照モジュール | `std.errors`, `std.collections`, `std.errors.diagnostic`, `std.system.diagnostics` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.time`](../time/reference.md), [`std.encode`](../encode/reference.md), [`std.db`](../db/reference.md) |

効果タグの一覧は、本章で扱う操作の分類を示す。個々のAPIの効果は、各宣言と説明に従う。すべての操作に`mem`や`audit`が付くという意味にはしない。正式仕様という分類と、target・engineごとの実装・検証状況も区別する。

## 1. 位置付け

本章は、`std.math`の基本数値ユーティリティ、集計、統計APIの正本である。[標準ライブラリの概要の章ガイド](../stdlib-overview.md#2-章ガイド)では、日常的な数値処理を担う主系列の入口として位置付ける。

| 確認する契約 | 正本・参照先 |
| --- | --- |
| 数値型のidentityと組込み演算・cast | [A.1.1](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)・[A.6](../../../spec/values/values-and-types.md#a6-数値演算とキャスト型変換の挙動) |
| 基本数値ユーティリティ、集計、統計API | 本章。公開する型・関数と条件を各節で確認する |
| 時刻・時間のAPI | [`std.time`](../time/reference.md)。数値処理と章を分けて定める |
| versioned official packageの配列・統計契約 | [Official Math Package](../../plugins/math/reference.md)。`official.math`はcore `std.*`とは別のpackage namespaceである |

標準面とofficial packageの境界・移行上の位置付けは[§1.1](#11-official-math-packageへの境界投影)で扱う。移行先名・実装時点の注記の文書同期はF239、論理名と現行公開名の残る対応付けはF240で追跡する。packageの型・APIが定義されていることを、すべてのtargetやengineで利用できる証拠にしない。

### 1.1 official math packageへの境界投影

`std.math.mean` と `std.math.variance` は、標準ライブラリで `Iter<float>` を集計する。配列を集計する場合は、解決済みの公式パッケージ `reml-official-math` の `official.math.mean` と `official.math.variance` を、設定とともに呼び出す。 [標準の集計契約](#4-数値プリミティブと集計) [公式Mathの公開契約](../../plugins/math/reference.md#3-api)

| 標準の公開名とAPI ID | 公式パッケージの公開名とAPI ID | P30の移行台帳に記録された公式論理名 |
| --- | --- | --- |
| `std.math.mean`（`IAPI-44C7D4401A0F`） | `official.math.mean`（`IAPI-24DE2F811A7D`） | `official.math.array.mean` |
| `std.math.variance`（`IAPI-06781E31155B`） | `official.math.variance`（`IAPI-7A462A5661A2`） | `official.math.array.variance` |

P30の台帳は当時の移行案と論理API IDを記録している。各APIの現在の公開名は、同じIDで[公開リファレンス](../../../docs/reference/stdlib-api/README.md)を参照できる。公式パッケージの解決・配布とネイティブの検証範囲は[公式Mathの対応環境](../../plugins/math/reference.md#7-availabilityとabi)に記録する。 [P30の判断](decisions/p30-004-official-package-math-reopen-judgment.md) F239・F240の実行台帳

## 2. 初期 API 範囲

主要な操作を目的ごとに示す。単一の数値の演算・型変換は[数値プリミティブ](#4-数値プリミティブと集計)、複数の観測値の処理は[統計とデータ品質](#5-統計データ品質サポート)、精度と Decimal の境界は[精度の契約](#6-メトリクス精度-decimal)を参照する。

| まとまり | 名前 |
| --- | --- |
| 数値の基本trait | `Numeric`, `Floating` |
| 数学定数 | `PI`, `TAU` |
| 基本演算・集計 | `lerp`, `floor`, `ceil`, `round`, `fract`, `mean`, `variance`, `percentile`, `median`, `mode`, `range` |
| 三角関数・角度 | `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sin_cos`, `radians`, `degrees` |
| 複素数 | [`std.math.complex`](#43-複素数) |
| 統計・系列処理 | `histogram`, `rolling_average`, `z_score`, `quantiles`, `correlation`, `linear_regression` |

**実装追従の履歴としてのsubset:** 次は、当時のfirst gateやlane選定を説明する区分である。現在の作業指示や、本章全APIの実装・検証済み一覧としては扱わない。

| 当時の区分 | 対象・検証上の役割 |
| --- | --- |
| `Base Numeric + Statistics`の最小mainline | `round_to`, `truncate_to`, `clamp`, `mean`, `variance`, `percentile` |
| richer statisticsのexecution-confirmed lane | `quantiles`, `histogram`, `correlation`, `linear_regression`。主要laneが揃った後、cluster close判定と次cluster選定へ進んだ |
| iter / effect観測の補助面 | `rolling_average`, `z_score`。first gateのclose判定そのものには含めなかった |

その後の標準ライブラリ再構築はP80を完了し、現在は[maintenance](../maintenance.md)である。新しい追補はP80最終handoffの再開条件へ接続し、上の履歴を現行backlogへ戻さない。

## 4. 数値プリミティブと集計

組み込みの `compare(left, right)` は、同じ `CollectionKey` 型の二つの値を記述順に一度ずつ評価し、`Ordering.Less`、`Ordering.Equal`、`Ordering.Greater` を返す。整数、文字列、タプルなどの順序はコレクションのキー比較と揃える。`T: CollectionKey` を宣言した関数でも使える。LLVM AOT は通常のジェネリック呼び出しを具体化してキーの配置を得る。同じ名前の関数や束縛がある場合は、その名前解決を優先する。 [二分探索木での比較](../../../docs/examples/collections/binary_search_tree/main.reml)

数値型に共通の操作、浮動小数点の分類・比較、`Iter`を入力とする集計を定める。次は公開契約の宣言断片であり、単独実行する使用例ではない。

```reml
trait Numeric<T> {
  fn zero() -> T
  fn one() -> T
  fn abs(self: T) -> T
  fn clamp(self: T, min: T, max: T) -> T
}

trait Floating<T> {
  fn is_nan(self: T) -> bool
  fn is_infinite(self: T) -> bool
  fn total_cmp(self: T, other: T) -> Ordering
}

type OrderedFloat<T> = Floating<T>

fn mean(iter: Iter<float>) -> Result<float, StatisticsError>
fn variance(iter: Iter<float>) -> Result<float, StatisticsError>
fn percentile(iter: Iter<float>, p: float) -> Option<float>
fn median<T: Numeric + PartialOrd + Clone>(iter: Iter<T>) -> Option<T>
fn mode<T: Numeric + Eq + Hash + Clone>(iter: Iter<T>) -> Option<T>
fn range<T: Numeric + Ord + Clone>(iter: Iter<T>) -> Option<(T, T)>
fn clamp(value: float, lower: float, upper: float) -> float !{panic}
```

| 契約 | 役割 |
| --- | --- |
| `Numeric` | 共通数値trait。型推論の制約としても使う |
| `Floating` | `NaN`を含む全順序比較と、NaN・無限大の判定を提供する |
| `OrderedFloat` | `Floating`の互換参照名。同じ契約を参照する |
| 集計関数 | `Iter`を入力とし、順に累積状態を更新する |

**top-level `clamp`:** `Numeric`のmember操作とは別に、上のfree functionは現行portable ABIのFloat specializationを示す。分岐は次の順に適用する。

| 条件 | 返値 |
| --- | --- |
| `value < lower` | `lower` |
| 上の条件を満たさず、`value > upper` | `upper` |
| どちらも満たさない | `value` |

比較の前に境界を検査する。下限と上限のいずれかがNaNなら `NaNBound`、下限が上限を超えるなら `ReversedBounds` に相当する診断で `panic` する。上下限が等しい範囲は有効とする。有効な範囲にNaNの `value` を渡した場合は、そのNaNを保持する。境界エラーから回復するには `std.math.checked.clamp` を使う。 [N52の採用仕様](decisions/rationale.md#n52-検査付き整数演算と-clamp-の境界)

generic宣言と現在の公開入口・組込みinstanceの接続はF242で照合する。Rustの同名traitや関数が存在することと、公開Remlから受理・実行できることは分けて確認する。

`Option`を返す集計について、空入力・非有限値・iterator失敗をどの返値へ写すか、分散をどう正規化するかもF242で照合する。戻り値の型だけから、すべての失敗を同じ`None`へ丸める規則を導かない。

`mean` と `variance` は入力の順に要素を一度ずつ取り出し、集計に必要な値を更新する。`variance` は分母を入力件数 `n` とする母分散を返す。`[4.0]` の母分散は `Ok(0.0)`、`[1.0, 3.0]` の母分散は `Ok(1.0)`。

空の入力は `InsufficientData`、NaN または正負の無限大を最初に見つけた時点で `NonFiniteInput` を返す。有限入力から有限な結果を計算できない場合は `NumericalInstability` を返す。反復元から読めない場合は `InvalidParameter` を返す。 [StatisticsErrorの種類](#5-統計データ品質サポート)

公式Mathの母分散は `delta_degrees = 0` で指定する。標本分散やNaNの除外、最低件数を指定する場合は公式Mathの設定を使う。丸めは各実装の走査順と演算に従う。 [N51の採用仕様](decisions/rationale.md#n51-標準の逐次集計と公式の配列集計) [公式Mathの計算規則](../../plugins/math/reference.md#6-統計意味論)

### 4.1 最小パースと補助 API

最小整数パーサについて、次の契約を置く。

| 項目 | 契約 |
| --- | --- |
| 返値 | `Result<int, string>` |
| 受理する入力 | 10進表記のみ。前後に空白を含まない |
| 失敗 | overflowや不正文字列を`Err`で返す |

この記述だけでは、パーサの正準名・import元を特定できない。公開入口と失敗型の対応はF241で定義を追補する。ここから`std.math.parse_int`などの名前を新たに導入したり、`std.text`側のパーサと同じAPIだと仮定したりしない。

**Rust実装から使う補助:** `reml_runtime::numeric::IterNumericExt`は、`Iter<T>`のmember-callで`mean` / `variance` / `percentile` / `median` / `mode` / `range`を呼ぶためのRust拡張traitである。Reml利用者向けの公開namespaceとは分けて読む。

`reml_runtime::numeric::take_numeric_effects_snapshot()`は、数値APIが記録した効果ラベルを取得するRust側の観測入口である。現Rust実装ではthread-localの記録を取得後にリセットする。静的な効果検査やAPIの宣言上の効果を、この観測値だけで置き換えない。Reml公開面への接続もF241で確認する。

### 4.2 検査付き演算・変換と三角関数

通常演算、失敗を値で返す演算、飽和・wrapを明示する演算を区別する。以下はAPI宣言断片である。言語組込み演算とcastの規則は[A.6](../../../spec/values/values-and-types.md#a6-数値演算とキャスト型変換の挙動)を正本とする。

`std.math.PI` と `std.math.TAU` は、それぞれ円周率 π と一周の角度 2π（ラジアン）を表す `float`（binary64）の定数です。値はそれぞれ `3.141592653589793` と `6.283185307179586` に対応し、`comptime` からも参照できます。`use std.math as Math` で取り込んだ場合は `Math.PI` と `Math.TAU` と書きます。 [偏角の原理の実行例](../../../docs/examples/numerics/argument_principle/main.reml)

```reml
pub enum ArithmeticError = DivisionByZero | Overflow | NegativeExponent | InvalidShiftCount
pub enum ClampError = ReversedBounds | NaNBound
pub enum NumericConversionError = NonFinite | OutOfRange | Inexact
pub enum RoundingMode = NearestEven | HalfAwayFromZero | TowardZero | Floor | Ceiling
pub enum DomainError = NonPositiveValue | InvalidBase | NonFinite

fn abs<T: Signed>(value: T) -> T
fn acos(value: float) -> float
fn asin(value: float) -> float
fn atan(value: float) -> float
fn atan2(y: float, x: float) -> float
fn ceil(value: float) -> float
fn checked.add<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.clamp(value: float, lower: float, upper: float) -> Result<float, ClampError>
fn checked.div<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.mul<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn checked.pow<T: Integer>(base: T, exponent: int) -> Result<T, ArithmeticError>
fn checked.shl<T: Integer>(value: T, count: int) -> Result<T, ArithmeticError>
fn checked.shr<T: Integer>(value: T, count: int) -> Result<T, ArithmeticError>
fn checked.sub<T: Integer>(left: T, right: T) -> Result<T, ArithmeticError>
fn bits.count_ones<T: Integer>(value: T) -> int
fn bits.is_set<T: Integer>(value: T, index: int) -> bool !{panic}
fn bits.logical_shift_right<T: Integer>(value: T, count: int) -> T !{panic}
fn bits.lowest_one_mask<T: Integer>(mask: T) -> T
fn bits.trailing_zeros<T: Integer>(value: T) -> int
fn convert.round_into<T: float, U: Integer>(value: T, mode: RoundingMode) -> Result<U, NumericConversionError>
fn convert.try_into<T, U: TryFrom<T>>(value: T) -> Result<U, NumericConversionError>
fn cos<T: float>(value: T) -> T
fn degrees(value: float) -> float
fn div_ceil(left: int, right: int) -> int !{panic}
fn exp<T: float>(value: T) -> T
fn floor(value: float) -> float
fn fract(value: float) -> float
fn is_finite(value: float) -> bool
fn lerp(start: float, end: float, t: float) -> float
fn log<T: float>(value: T, base: T) -> Result<T, DomainError>
fn max<T: Ord>(left: T, right: T) -> T
fn min<T: Ord>(left: T, right: T) -> T
fn modular.mul(left: u64, right: u64, modulus: u64) -> u64 !{panic}
fn modular.pow(base: u64, exponent: u64, modulus: u64) -> u64 !{panic}
fn pow<T: Number>(base: T, exponent: T) -> T
fn radians(value: float) -> float
fn round(value: float) -> float
fn saturating.add<T: Integer>(left: T, right: T) -> T
fn saturating.sub<T: Integer>(left: T, right: T) -> T
fn sign<T: Signed>(value: T) -> Ordering
fn sin<T: float>(value: T) -> T
fn sin_cos(angle: float) -> (float, float)
fn sqrt<T: float>(value: T) -> Result<T, DomainError>
fn tan<T: float>(value: T) -> T
fn wrapping.add<T: Integer>(left: T, right: T) -> T
```

`std.math.is_finite` は `float` が有限のとき `true` を返します。正負のゼロと非正規数も有限です。NaN と正負の無限大は `false` です。

**型・instance・MIRの前提:** 公開署名はgenericのままとする。ここで定める組込みinstanceは次のとおりであり、任意の固定幅型や利用者型への対応を推定しない。

| 制約・操作 | 組込みinstance |
| --- | --- |
| `Signed` | `int` / `float` |
| 検査付き加減乗除・べき乗・シフト、`bits` の `Integer` | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`。既定の `int` / `uint` は64ビット型の別名 |
| 飽和・ラップ演算の `Integer` | `int` / `uint` |
| 署名の`float`制約 | `float` |
| `min` / `max` / `pow` | `int` / `uint` / `float` |

frontendはtrait obligationを一意に証明し、型付きMIRは具体的なsource型とresult型を保持する。missingまたはambiguousなobligationから、実行可能MIRへ回復してはならない。

**整数演算と絶対値:**

| 操作 | 結果・失敗条件 |
| --- | --- |
| `checked.add` / `sub` / `mul` | 有効な結果を `Ok(value)`、範囲外を `Err(Overflow)` で返す |
| `checked.div` | 0除算は `Err(DivisionByZero)`、符号付き最小値を `-1` で割る場合は `Err(Overflow)`。正常商は0方向へ丸めて `Ok` で返す |
| `div_ceil` | `int` の商を正の無限大方向へ丸める。たとえば `div_ceil(7, 3)` は `3`、`div_ceil(-7, 3)` は `-2`。0除算と符号付き最小値を `-1` で割る場合は `panic` |
| `checked.pow` | `**` と同じ整数のべき乗。有効な結果は `Ok`、負の指数は `Err(NegativeExponent)`、結果が値域外なら `Err(Overflow)` |
| `checked.shl` / `shr` | `<<` / `>>` と同じシフト。有効な結果は `Ok`、負または型幅以上のシフト量は `Err(InvalidShiftCount)` |
| `bits.count_ones` | 入力の型幅のビット列で `1` の個数を返す。`0` の結果は `0`。符号付き整数は同じ幅の二の補数表現を使うため、`i8` の `-1` の結果は `8` |
| `bits.is_set` | 最下位を位置 `0` とし、指定位置のビットが `1` なら `true`。負または型幅以上の位置はシフトと同じ `panic` |
| `bits.logical_shift_right` | 上位を 0 で埋め、入力と同じ整数型を返す。負または型幅以上のシフト量は `panic` |
| `bits.lowest_one_mask` | 入力のビット列の最下位の `1` 一つだけを保持し、同じ整数型で返す。`0` の結果は `0`。符号付き最小値の結果は元の値 |
| `bits.trailing_zeros` | 入力の型幅のビット列で、最下位から連続する `0` の個数を `int` で返す。入力が `0` なら型幅を返す。符号付き入力には同じ幅の二の補数表現を使う |
| `modular.mul` | 数学的な積の余りを `u64` で返す。積が `u64` の値域を超える場合も、余りを求めてから `u64` に収める |
| `modular.pow` | `base` の `exponent` 乗の余りを `u64` で返す。指数が0の場合は `1 % modulus` を返す |
| `abs(Int::MIN)` | wrapせず、stable arithmetic overflow diagnosticで停止する |
| 整数`pow` | 指数は0以上かつ`u32`範囲。負指数は `negative integer exponent`、範囲を超える指数と演算overflowは `integer overflow` で `panic` する |
| `saturating.add` / `sub` | 具体整数型の上下限で飽和する |
| `wrapping.add` | `int` / `uint`の加算を2^64を法として行う。`int`の結果は同じ64-bit二の補数bit列として解釈する |

検査付き整数演算は同じエラー型を返すため、複数の演算の失敗を前置の `try` で伝播できる。`checked.pow`、`checked.shl`、`checked.shr` と表にある `bits` の5関数は公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [組み合わせの実行例](../../../docs/examples/collections/combinations/main.reml)

`modular.mul` と `modular.pow` は法が0なら `panic` し、法が1なら0を返す。その他の法では、結果は0以上かつ法未満になる。公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [ミラー・ラビン素数判定の実行例](../../../docs/examples/numerics/miller_rabin/main.reml)

`div_ceil`、`min`、`max` は公開 MIR とネイティブ LLVM AOT で利用できる。整数の比較は符号に従い、浮動小数点の比較は全順序に従う。 [区間篩の実行例](../../../docs/examples/parallel/segmented_sieve/main.reml)

`checked.clamp` は `clamp` と同じ境界検査を行い、逆順を `Err(ClampError.ReversedBounds)`、いずれかの境界がNaNなら `Err(ClampError.NaNBound)` で返す。有効な範囲の結果は `Ok` で返す。

`std.math.abs` は `int` と `float` で公開 MIR と LLVM AOT に対応します。`float` の `abs` は `-0.0` を `+0.0` にし、負の無限大を正の無限大にします。NaN の結果は NaN です。Floatの`pow`はIEEE `powf`意味論を用いる。

**検査付き変換。** `TryFrom<T>` は `int`、`uint`、`float` 間に加え、`MemorySize`、`MemoryOffset`、`MemoryAddress`、`size_t`、`ptrdiff_t` との明示的な検査付き変換を提供する。レイアウト型や C ABI 型へ変換するときは対象の値域に収まることを確認する。

`convert.try_into`は、同型のidentity、符号・範囲検査、整数とFloat間の正確な値保持を要求する。

| 失敗する値・結果 | エラー |
| --- | --- |
| NaN / Inf | `NonFinite` |
| destinationの範囲外 | `OutOfRange` |
| 小数部または精度損失がある | `Inexact` |

`convert.round_into`は非有限値を拒否し、指定したmodeで丸めた後にdestination整数範囲を検査する。`NearestEven`は厳密なhalf tieを偶数側へ、`HalfAwayFromZero`は0から離れる側へ丸める。

`sin`、`cos`、`tan` の引数はラジアンで指定します。いずれも `float` について公開 MIR と LLVM AOT で使えます。`exp`、`log`、`pow`、`sign`、`saturating.add`、`saturating.sub`、`wrapping.add` も、対応する型について両方で同じ結果を返します。

`floor`、`ceil`、`round`、`fract`、`asin`、`acos`、`atan`、`atan2`、`sin_cos`、`radians`、`degrees`、`lerp` は `float` だけを受け取り、公開 MIR と LLVM AOT で同じ計算を使います。整数の変数や `f32` の値を渡すときは `as float` で変換します。

| 操作 | 結果 |
| --- | --- |
| `floor` / `ceil` | 値を超えない最大の整数 / 値を下回らない最小の整数 |
| `round` | 最も近い整数。ちょうど中間の値は0から離れる側へ丸める。`round(2.5)` は `3`、`round(-2.5)` は `-3` |
| `fract` | `value - floor(value)`。結果は0以上1未満。`fract(-2.75)` は `0.25` |
| `asin` / `acos` / `atan` | 角度をラジアンで返す。範囲は順に -π/2 から π/2、0 から π、-π/2 から π/2 |
| `atan2(y, x)` | 点 `(x, y)` の偏角。引数は `y`、`x` の順。範囲は -π から π |
| `sin_cos(angle)` | `sin(angle)` と `cos(angle)` の組。`let (s, c) = Math.sin_cos(angle)` と受け取る |
| `radians` / `degrees` | 度からラジアンへ / ラジアンから度への変換 |
| `lerp(start, end, t)` | `start * (1 - t) + end * t`。`start` と `end` が有限なら、`t` が0のとき `start`、1のとき `end` に等しい。`t` を0から1の範囲に制限しない |

`sqrt` は `float` の平方根を検査付きで求めます。公開 MIR と LLVM AOT は同じ規則で `Result<float, DomainError>` を返します。 [球面の法線を求める例](../../../docs/examples/numerics/sphere_shading/main.reml)

**Float関数の特殊値**

| 操作 | 特殊値・境界での結果 |
| --- | --- |
| `cos` | NaN / InfはNaN。符号付き0は`1.0` |
| `exp` | NaNはNaN、正の無限大は正の無限大、負の無限大は正の0。有限値のoverflowは正の無限大、underflowは正の0 |
| `sin` / `tan` | 有限な符号付き0を保持する。NaNと正負の無限大はNaN |
| `floor` / `ceil` / `round` | 符号付き0、正負の無限大、NaNを保持する。`ceil(-0.25)` と `round(-0.25)` は `-0.0` |
| `fract` | 整数と符号付き0は `+0.0`。NaNと正負の無限大はNaN |
| `asin` / `acos` | 値が-1から1の範囲外ならNaN。`asin` は符号付き0を保持する |
| `atan` | 正負の無限大は π/2 と -π/2。符号付き0を保持し、NaNはNaN |
| `atan2` | `atan2(0.0, 0.0)` は `0.0`、`atan2(0.0, -1.0)` は π、`atan2(-0.0, -1.0)` は -π。引数のどちらかがNaNならNaN |
| `sin_cos` | 各要素は `sin` と `cos` の結果と同じ |
| `radians` / `degrees` | 符号付き0、正負の無限大、NaNを保持する |
| `lerp` | 上の式の `float` 演算に従う。`start`、`end`、`t` に無限大があると、`t` が0や1でもNaNになりうる |
| `sqrt` | NaNは`NonFinite`。0未満は負の無限大も含め`NonPositiveValue`。正負の0は成功して符号を保持し、正の無限大も成功する |

`exp`の旧説明「NaNと無限大を保持」は、負の無限大に対する結果を読み違えないよう、既存providerと回帰試験の定義へ同期した。これは、今回すべてのengineで実行確認したという意味ではない。

`log`は次の順で失敗条件を検査する。正の無限大の値は有効である。

| 条件 | エラー |
| --- | --- |
| 値がNaN、または底が非有限 | `NonFinite` |
| 上に該当せず、値が0以下 | `NonPositiveValue` |
| 上に該当せず、底が0以下または1 | `InvalidBase` |

default引数は現行の固定arity contractへ含めず、自然対数も底`e`を明示する。portableな`cos`実装は、Darwinと`wasm32-wasip2`で同じ規範helperまたは仕様化した同値許容差を使う。helper・許容差と検証範囲の対応はF244で追補する。

**全順序による選択:** Floatの`min` / `max`は`Floating.total_cmp`と同じIEEE total orderを使い、NaN payloadと符号付き0を含めて順序を決定する。`sign`は同型の正の0とtotal compareし、`Less` / `Equal` / `Greater`を返す。`-0.0`とnegative NaNは`Less`、`+0.0`は`Equal`、positive NaNは`Greater`となる。

**所有と実行対応:** 入出力はprimitive copyまたはowned `Option` / `Result`であり、pointer ownerや解放責任を追加しない。宣言・型検査・MIR発行と、選定engineでの実行対応はF242で分けて確認する。

### 4.3 複素数

`std.math.complex.Complex` は、読み取り可能な `re: float` と `im: float` を持つ名目的な値型です。成分を指定するときは `new`、極形式から作るときは `from_polar` を使います。成分の型が同じレコードとの間や、実数との間に暗黙変換はありません。LLVM AOT と標準ライブラリのネイティブ ABI はともに実部 `re`、虚部 `im` の順で成分を配置します。

```reml
fn new(re: float, im: float) -> Complex
fn from_polar(radius: float, angle: float) -> Complex
fn add(left: Complex, right: Complex) -> Complex
fn sub(left: Complex, right: Complex) -> Complex
fn mul(left: Complex, right: Complex) -> Complex
fn conj(value: Complex) -> Complex
fn abs(value: Complex) -> float
fn abs_squared(value: Complex) -> float
fn is_finite(value: Complex) -> bool
fn checked_div(left: Complex, right: Complex) -> Result<Complex, ArithmeticError>
fn to_string(value: Complex) -> string
```

すべて純粋な演算です。`add` と `sub` は各成分の和と差を求めます。`mul` は `(a + bi)(c + di) = (ac - bd) + (ad + bc)i` を計算します。`conj` は虚部の符号を反転します。`abs` は成分のスケールを考慮して絶対値を求め、`abs_squared` は各成分の二乗を足します。`abs_squared` では、絶対値が有限でもその二乗は無限大になり得ます。

`from_polar(radius, angle)` は `radius * cos(angle)` を実部、`radius * sin(angle)` を虚部とします。`angle` はラジアンです。負の `radius` も指定でき、符号付きゼロや非有限値も成分ごとの浮動小数点演算に従います。 [離散フーリエ変換の実行例](../../../docs/examples/numerics/discrete_fourier_transform/main.reml)

`std.math.complex.is_finite` は実部と虚部がともに有限のとき `true` を返します。絶対値が `float` の値域を超える場合でも、二つの成分が有限なら `true` です。`use std.math.complex as C` で取り込んだ場合は `C.is_finite(value)` と書きます。 [ニュートン法の実行例](../../../docs/examples/numerics/complex_newton/main.reml)

`checked_div` は次の規則を適用します。

- 除数の両成分がゼロなら、ゼロの符号にかかわらず `Err(.DivisionByZero)` を返します。
- ゼロ除算以外で入力に `NaN` や無限大が含まれる場合は、両成分が `NaN` の `Ok` を返します。
- 有限入力の除算では、中間の積の仮数と指数を分けてスケーリングします。最終結果の成分が無限大になる場合は `Err(.Overflow)` を返します。値域の下端では成分が非正規数や符号付きゼロに丸められます。

`to_string` は `3 + 4i` や `3 - 4i` の形で整形します。負のゼロの虚部は `- 0i`、`NaN` の虚部は `+ NaNi` と表記します。無限大の成分は `inf` と `-inf` を使い、結果は一行の文字列です。

同じ `Complex` 型の値どうしの `+`、`-`、`*` は、それぞれ `add`、`sub`、`mul` を呼び出します。片方が `float` の場合も両順序で使えます。オペランドは左から一度ずつ評価し、結果は `Complex` です。

| 式（`z: Complex`、`x: float`） | 実部 | 虚部 |
| --- | --- | --- |
| `z + x` | `z.re + x` | `z.im` |
| `x + z` | `x + z.re` | `z.im` |
| `z - x` | `z.re - x` | `z.im` |
| `x - z` | `x - z.re` | `-z.im` |
| `z * x` | `z.re * x` | `z.im * x` |
| `x * z` | `x * z.re` | `x * z.im` |

成分をそのまま返す場合はゼロの符号も保持します。乗算の各成分は `float` の演算規則に従います。`int` や `f32` を混ぜるときは `float` への `as` が必要です。除算は `checked_div` に二つの `Complex` を渡して成否を扱います。以下は公開 MIR と LLVM AOT で実行できます。 [複素数の実行例](../../../docs/examples/numerics/complex_numbers/main.reml)

```reml
use std.math.complex as C

fn main() -> int {
  let z = C.new(re: 3.0, im: 4.0)
  let w = C.new(1.0, -2.0)
  let _ = printf("z * w = {}\n", C.to_string(z * w))
  let _ = printf("z * 2.0 + 1.0 = {}\n", C.to_string(z * 2.0 + 1.0))
  0
}
```

### 4.4 ベクトル・行列・四元数

`std.math.linear` は、3次元のグラフィックスで使う `Vec2`、`Vec3`、`Vec4`、`Mat4`、`Quat` を定めます。宣言と本体は [Reml のソース](linear.reml)にあり、使うソースと一緒に型検査します。

```reml
use std.math.linear.{Mat4, Vec3, vec3}

fn on_screen(point: Vec3, angle: float) -> Vec3 {
  let model = Mat4.translate(vec3(0, 0, -4)) * Mat4.rotate_y(angle)
  let lens = Mat4.perspective(fov_y: 0.8, aspect: 1.5, near: 0.1, far: 100)
  (lens * model).transform_point(point)
}
```

| 規約 | 内容 |
| --- | --- |
| 成分 | `float` |
| 座標 | 右手系。カメラは `-z` を向く |
| 角度 | ラジアン。軸の先から見て反時計回りが正 |
| 積の順序 | 列ベクトルに左から掛ける。`a * b` は `b` を先に適用する |
| 行列の並び | `rows[行][列]`。平行移動の量は4列目に入る |
| 投影後の深度 | 手前が -1、奥が 1 |

ベクトルは `vec2(x, y)`、`vec3(x, y, z)`、`vec4(x, y, z, w)` で作ります。`Vec2`、`Vec3`、`Vec4` で使える操作は次のとおりです。

| 書き方 | 結果 |
| --- | --- |
| `a + b`、`a - b`、`-a` | 成分ごとの和、差、符号の反転 |
| `a * 2.0`、`2.0 * a`、`a / 2.0` | 各成分と数値の積、商 |
| `a.times(b)`、`a.min(b)`、`a.max(b)`、`a.abs` | 成分ごとの積、小さいほう、大きいほう、絶対値 |
| `a.dot(b)`、`a.distance(b)` | 内積、2点の距離 |
| `a.length`、`a.length_squared` | 長さ、長さの2乗 |
| `a.normalized` | 長さを1にしたベクトル。長さが0なら0ベクトル |
| `a.try_normalized` | 長さを1にした `Some`。長さが0なら `None` |
| `a.lerp(end, t)` | `a` と `end` の間の点。`t` の範囲は制限しない |
| `Vec3.zero()`、`Vec3.unit_x()` | 0ベクトル、軸の向きの単位ベクトル。`Vec4` は `zero()` だけを持つ |

`a.cross(b)` は `Vec3` だけにある右手系の外積です。`a.reflect(normal)` は `Vec2` と `Vec3` で使え、`normal` には単位ベクトルを渡します。成分を選ぶときは `Vec3` の `xy`、`Vec4` の `xy` と `xyz`、成分を足すときは `with_z` と `with_w` を使います。ベクトルどうしの `*` は、内積と成分ごとの積を取り違えないように定義していません。

`Mat4` は `identity()`、`translate(by)`、`scale(by)`、`rotate_x(angle)`、`rotate_y(angle)`、`rotate_z(angle)`、`rotate(axis, angle)`、`look_at(eye, target, up = vec3(0, 1, 0))`、`perspective(fov_y, aspect, near, far)`、`orthographic(left, right, bottom, top, near, far)` で作ります。`fov_y` は縦の画角です。

- `m * n` は行列の積、`m * v` は `Vec4` の変換です。
- `m.transform_point(p)` は点を変換して `w` で割ります。`m.transform_direction(d)` は平行移動を無視します。
- `m.transposed` は転置行列、`m.determinant` は行列式です。
- `m.inverse` は `Option<Mat4>` です。行列式が0か、逆行列を有限の値で求められないときは `None` です。
- `look_at` の `eye` と `target` が同じ場合や、`up` が視線と平行な場合は、向きが決まらず、逆行列のない行列になります。

`Quat` は回転を表します。`identity()` と `rotate(axis, angle)` で作ります。

- `a * b` は、`b` の後に `a` を行う回転です。`q * v` は `Vec3` を回します。
- `a.slerp(end, t)` は短い側を通り、一定の速さで向きを補間します。
- `q.mat4` は同じ回転の行列、`q.conjugate` は逆の回転、`q.normalized` は長さを1にした四元数です。
- 回転として使う四元数の長さは1にします。計算を重ねて長さがずれたら `normalized` を使います。

`rotate` の `axis` の長さは問いません。長さが0なら回転しません。

これらは標準の型なので、どのパッケージでも同じ型です。パッケージの公開関数の引数や戻り値、公開する型のフィールドに `Vec3` を使えば、利用側で作った `Vec3` をそのまま渡せます。`pub use std.math.linear.Vec3` で再公開しても、別の型にはなりません。依存パッケージから受け取った `Vec3` には、`std.math.linear` を `use` しなくても演算とメソッドを使えます。型の名前を書くときは `use` が必要です。

三角関数と数値の比較を使うため、対応する実行エンジンは `sin`、`cos`、`acos`、`min`、`max` と同じです。使わない関数も型検査の対象になるので、`use` を書いたソースの検査は、書かない場合より時間がかかります。

## 5. 統計・データ品質サポート

系列の統計処理と、その結果・失敗を表す型を定める。次は公開契約の宣言断片である。入力値として構築できる型と、演算結果としてだけ取得できる型の違いは、宣言後の表で確認する。

```reml
pub type HistogramBucket = {
  label: string,
  min: float,
  max: float,
}
pub type HistogramBucketState = {
  bucket: HistogramBucket,
  count: uint,
  sum: Option<float>,
}

pub type LinearModel = {
  slope: float,
  intercept: float,
  r_squared: float,
}
type QuantilePoint = float

pub type StatisticsError = {
  kind: StatisticsErrorKind,
  message: string,
}

pub enum StatisticsErrorKind =
  InsufficientData | InvalidParameter | NumericalInstability
  | NonFiniteInput | LengthMismatch | ZeroVariance

fn histogram(iter: Iter<float>, buckets: List<HistogramBucket>) -> Result<List<HistogramBucketState>, Diagnostic>
fn rolling_average(window: int, values: Iter<float>) -> Iter<float>
fn z_score(value: float, mean: float, stddev: float) -> Option<float>
fn quantiles(iter: Iter<float>, points: List<float>) -> Result<Map<float, float>, StatisticsError>
fn correlation(x: Iter<float>, y: Iter<float>) -> Result<float, StatisticsError>
fn linear_regression(points: Iter<(float, float)>) -> Result<LinearModel, StatisticsError>
```

**入力型と出力型:** readonlyはfieldを書き換えないこと、nominalは型固有のidentityを持つことを表す。

| 型 | 構築・参照の規則 |
| --- | --- |
| `HistogramBucket` | 利用者がrecord literalで構築できるreadonly入力値 |
| `HistogramBucketState` / `LinearModel` | 対応する演算だけが生成するnominal readonly出力値。fieldは読めるが、record literalから直接構築できない |
| `Histogram` | fieldを公開しないopaque nominal型。現行`histogram`の返却型ではなく、producer接続まではruntimeで`unsupported` |
| `QuantilePoint` | runtime内部の順序付きFloat alias。公開結果のキー型は`float`と表し、`quantiles`は`Map<float, float>`を返す |

**返値と失敗:**

| 操作 | 契約 |
| --- | --- |
| `histogram` | 不正バケットを`Diagnostic`へ変換し、`Err`で返す。正常結果は`List<HistogramBucketState>` |
| `rolling_average` | 遅延`Iter<float>`として振る舞う |
| `z_score` | `stddev`が正の有限値で、`value - mean`と商も有限の場合だけ`Some`を返す。それ以外は`None` |
| `quantiles` / `correlation` / `linear_regression` | 失敗を`StatisticsError`で返す。正常結果は、それぞれ`Map<float, float>` / `float` / `LinearModel` |

`z_score`が`None`を返す標準偏差には、0、負数、負の0、NaN、無限大を含む。入力差や結果が非有限の場合も`None`である。この操作の失敗を、ほかの統計APIの失敗規則へ一般化しない。

`quantiles` はデータが空なら `InsufficientData`、サンプルに NaN または無限大があれば `NonFiniteInput` を返す。これらを確認してから確率を検査する。確率のリストが空か、有限な `[0, 1]` の範囲外の値を含む場合は `InvalidParameter` を返す。確率 0 は最小値、確率 1 は最大値を返す。間の確率には昇順のサンプルを線形補間し、同じ確率の重複は `Map` の一件にまとめる。

`correlation` は左右を順に組み合わせ、両方に値がある組に非有限値を見つけると `NonFiniteInput` を返す。片方だけに値が残れば `LengthMismatch`、同じ長さで2組に満たなければ `InsufficientData`、片方の値がすべて等しければ `ZeroVariance` を返す。有限な入力でも数値計算で有効な結果を得られない場合は `NumericalInstability` を返す。 `linear_regression` も非有限入力と計算中の失敗を区別する。

`std.errors.diagnostic.from_error` は `StatisticsError` のメッセージと種類を公開診断へ変換する。例えば `LengthMismatch` はコード `math.statistics.length_mismatch`、拡張 `numeric.statistics` の `kind` と監査メタデータ `numeric.statistics.kind` の値 `"length_mismatch"` に対応する。診断を作成する時点で、種類とメッセージを診断値が所有する。

### 5.1 値グラフと所有権

ここで扱う9個の統計APIは、`mean` / `variance` / `percentile` / `z_score` / `rolling_average` / `histogram` / `quantiles` / `correlation` / `linear_regression`である。次の規則はRemlの公開呼出しと結果の所有権を定める。

| 対象 | 呼出し側の所有・解放責任 |
| --- | --- |
| 引数の`Iter` / `List`とその要素 | APIへ貸し出す。呼出し後も入力の所有者（owner）は呼出し側であり、呼出し側が解放する |
| `Some(float)`、返却する`Iter<float>`、`Result`とそのpayload | 入力から独立したowned値として受け取る。結果値グラフを一度だけ解放する |
| `None` | null表現であり、ownerを持たない |
| `Err` | 正常系と同じくownedな`Result`として解放する |

`Result`のpayloadには、`List<HistogramBucketState>` / `Map<float, float>` / `LinearModel`を含む。内部名`QuantilePoint`で表すキーも、公開結果では§5のとおり`float`として読む。

**結果を構築する側の責務:** `HistogramBucket`、`HistogramBucketState`、`LinearModel`のレコードは、格納する文字列・数値・入れ子レコードを保持する。構築側は、レコードが保持した後に構築時の一時ownerを解放する。レコードの最終解放では、子の値を再帰的に解放する。

`quantiles`のmap key/valueと`histogram`のlist要素も、コンテナが保持した後に構築側の一時ownerを解放する。入力iteratorと出力コンテナの寿命は独立する。Rust内部の補助関数が入力値を消費することを、そのままReml公開呼出しの入力ownerを消費する規則へ読み替えない。

## 6. メトリクス・精度・ Decimal

数値の結果をほかの機能へ渡すときは、その機能の正本も参照する。

| 利用・接続先 | 本章との境界 |
| --- | --- |
| `MetricPoint` | 型定義と送出契約の正本は[`std.system`](../system/reference.md)の`std.system.diagnostics`。本章は数値APIがこれを利用する前提を扱う |
| latency / qualityメトリクス | `quantiles`や`mean`の結果を`MetricPoint`へ集約する使い方を、本章の正規利用例として許容する |
| schema品質・migration計画 | [`std.encode`](../encode/reference.md)の`std.encode.schema.*`と[`std.db`](../db/reference.md)の`std.db.migration.*`で定める |

以下は精度指定・丸め・金融APIの契約断片である。`decimal` featureの条件と、現在の公開入口・実装との対応は宣言後で分けて説明する。

```reml
pub enum Precision =
  | Float32
  | Float64
  | Decimal { scale: u8, precision: u8 }
  | Arbitrary

fn with_precision<T>(value: T, precision: Precision) -> Result<T, NumericError>
fn round_to(value: float, places: int) -> float
fn truncate_to(value: float, places: int) -> float

fn currency_add(a: Decimal, b: Decimal, currency: CurrencyCode) -> Result<Decimal, NumericError>
fn compound_interest(principal: Decimal, rate: float, periods: u32) -> Result<Decimal, NumericError>
fn net_present_value(cashflows: Iter<Decimal>, rate: float) -> Result<Decimal, NumericError>
```

**Floatの桁指定:** top-levelの`round_to`と`truncate_to`は、portable ABIのFloat specializationを示す。

| 操作 | `places`の扱い・結果 |
| --- | --- |
| `round_to` | 負値は0、18を超える値は18として扱う。NaNと無限大はIEEE規則で伝播する |
| `truncate_to` | 負値は0、255を超える値は255として扱い、小数桁を0方向へ切り捨てる。NaN、無限大、signed zeroは現行f64演算を維持する |

通常の桁数、負の桁数、19桁と上限を超える桁数について、公開 MIR と既定および `numeric` 有効の LLVM AOT で結果を確認した。 C62 の検証記録

**精度指定と金融API:**

| 型・条件 | 契約 |
| --- | --- |
| `Precision::Decimal`と金融API | `decimal` featureが有効な場合にのみ利用できる条件付きAPI |
| `NumericError` | 精度不足や不正パラメータを表す |
| `CurrencyCode` | ISO 4217互換の3文字コード。`Decimal`の丸め規約と整合させる |

`Precision` / `Decimal` / `NumericError` / `CurrencyCode`と、`with_precision`および金融3関数の公開型・入口・feature選択の対応はF247で照合する。Rustの`numeric::precision` / `numeric::finance`に補助実装があることだけでは、Remlの公開登録やすべてのengineでの利用を保証しない。featureを有効にしただけで利用可能になるという十分条件も、ここでは追加しない。

<a name="3-互換注記"></a>

## 互換と移行

旧`2-4-core-numeric-time.md`のNumeric部分を本章へ移した。時刻・時間は[`std.time`](../time/reference.md)で扱う。

旧`Core.Numeric` / `Core.Math`は、移行期の互換aliasを説明するために保持する。新規の公開契約と利用案内は`std.math.*`の正準名で読む。旧名の記載だけを、すべての旧import形式が現在の処理系で受理・実行できる証拠にはしない。

本章の前半は`Numeric` / `Floating`と基本集計、後半は統計・品質・精度管理・Decimalの契約へ進む。詳細への導線は冒頭、official packageへの移行は§1.1で確認する。
