# `std.math.array`

形を持つ配列を扱う。要素の変換、2つの配列の形をそろえる操作、平均、分散、相関、分位数がある。`Iter` を1回だけ走査して平均や分散を求めるときは、[`std.math.mean` と `std.math.variance`](reference.md#4-数値プリミティブと集計) を使う。

```reml
use std.math.array as Array

fn summary() -> Result<float, StatsError> = {
  let values: NdArray<float> = { shape: [2, 2], values: [1.0, 2.0, 3.0, 4.0] }
  let doubled = try Array.map(values, value => value * 2.0)
  Array.mean(doubled, { ignore_nan: false, min_count: 1 })
}
```

## 型

```reml
pub type NdArray<T> = {
  shape: List<uint>,
  values: List<T>,
}

pub type StatsOptions = {
  ignore_nan: bool,
  min_count: uint,
}

pub type VarianceOptions = {
  ignore_nan: bool,
  min_count: uint,
  delta_degrees: uint,
}

pub type Reducer<T, U> = {
  initial: U,
  step: (U, T) -> Result<U, StatsError>,
}

pub enum QuantileMethod = Lower | Higher | Nearest | Midpoint | Linear

pub enum ShapeError =
  RankMismatch | DimensionMismatch | ElementCountMismatch | LimitExceeded

pub enum StatsError =
  EmptyInput | InvalidProbability | NonFiniteInput | ZeroVariance
  | InsufficientData | CallbackFailure | LimitExceeded | InvalidShape
  | NumericalInstability | LengthMismatch
```

`NdArray`、設定、`Reducer` はレコードなので、利用者がそのまま組み立てる。内容は、操作を呼んだときに検査する。

## 操作

```reml
fn std.math.array.broadcast<T>(left: NdArray<T>, right: NdArray<T>) -> Result<(NdArray<T>, NdArray<T>), ShapeError>
fn std.math.array.correlation(left: NdArray<float>, right: NdArray<float>, options: StatsOptions) -> Result<float, StatsError>
fn std.math.array.map<T, U>(values: NdArray<T>, f: (T) -> U) -> Result<NdArray<U>, StatsError>
fn std.math.array.mean(values: NdArray<float>, options: StatsOptions) -> Result<float, StatsError>
fn std.math.array.quantile(values: NdArray<float>, probability: float, method: QuantileMethod) -> Result<float, StatsError>
fn std.math.array.reduce<T, U>(values: NdArray<T>, reducer: Reducer<T, U>) -> Result<U, StatsError>
fn std.math.array.variance(values: NdArray<float>, options: VarianceOptions) -> Result<float, StatsError>
```

どの操作も引数を借りるだけで、渡した値は呼び出しの後も使える。結果は入力とは別の値になる。設定に既定値はなく、必ず指定する。

## 配列の形

`values` には、最後の軸が先に進む順（行優先）で要素を並べる。`shape` の積は `values` の長さと一致させる。空の `shape` は要素が1つの値を、0を含む `shape` は要素がない配列を表す。

| 条件 | `broadcast` のエラー | そのほかの操作のエラー |
| --- | --- | --- |
| 軸が8本を超える | `RankMismatch` | `InvalidShape` |
| `shape` の積と要素の数が違う | `ElementCountMismatch` | `InvalidShape` |
| 1つの軸か全体の要素の数が1,048,576を超える | `LimitExceeded` | `LimitExceeded` |

`broadcast` は、2つの配列を同じ形に広げる。軸を後ろから比べ、長さが同じか、片方が1なら広げられる。足りない軸の長さは1とみなす。それ以外は `DimensionMismatch` を返す。

## 変換と畳み込み

`map` と `reduce` は、形を確かめてから、並び順に各要素へ関数を1回ずつ呼ぶ。`reduce` は `initial` から始め、`step` が `Err` を返すとそこで止めて、その `Err` を返す。

渡す関数は、効果を持たないものに限る。関数の中で panic が起きると、呼び出し側へそのまま伝わる。

## 集計

`mean`、`variance`、`correlation` は、計算の前に入力を調べる。

| 条件 | 結果 |
| --- | --- |
| 無限大がある | `NonFiniteInput` |
| NaN があり、`ignore_nan` が `false` | `NonFiniteInput` |
| NaN があり、`ignore_nan` が `true` | その要素を除く。`correlation` は組ごと除く |
| 残りが0個 | `EmptyInput` |
| 残りが `min_count` より少ない | `InsufficientData` |
| 計算の結果が有限にならない | `NumericalInstability` |

`variance` は、平均との差の2乗の和を `n - delta_degrees` で割る。母分散は `delta_degrees` を0、標本分散は1にする。`n` が `delta_degrees` 以下なら `InsufficientData` を返す。

`correlation` は、要素の数が違えば `LengthMismatch`、数が同じで形が違えば `InvalidShape` を返す。組が1つなら `InsufficientData`、どちらかの分散が0なら `ZeroVariance` を返す。

`quantile` は、値を小さい順に並べ、位置 `probability * (n - 1)` の値を返す。`probability` は0以上1以下にする。それ以外は `InvalidProbability` になる。NaN と無限大は `NonFiniteInput` になる。位置が2つの値の間にあるときは、`method` で選ぶ。

| `method` | 返す値 | `[10, 20]`、`probability` が0.25のとき |
| --- | --- | --- |
| `Lower` | 手前の値 | 10 |
| `Higher` | 次の値 | 20 |
| `Nearest` | 近いほうの値。同じ近さなら、位置が偶数のほう | 10 |
| `Midpoint` | 2つの値の平均 | 15 |
| `Linear` | 位置に応じて2つの値の間を補った値 | 12.5 |

## 対応する環境

macOS arm64 の LLVM AOT で使える。公開 MIR では `execution.mir.operation_unsupported`、Wasm では `target.wasm.runtime_symbol_unavailable` になる。ほかの環境では確かめていない。

<a id="std-math-array-migration"></a>

## 以前の名前からの書き換え

パッケージ `reml-official-math` の `official.math` を `std.math.array` に移した。パッケージの依存と、`--trait-lock`、`--trait-artifact` の指定は要らない。

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `use package(Math).official.math as Math` | `use std.math.array as Array` |
| `official.math.array.broadcast` | `std.math.array.broadcast` |
| `official.math.mean` など、ほかの6操作 | `std.math.array.mean` など |
| 型 `Array<T>`、`ArrayView<T>` | 型 `NdArray<T>` |

`Array` は組み込みの配列 `[T; N]` が処理系の中で使う名前と重なるため、`NdArray` に変えた。`ArrayView` は `Array` の別名だったので、1つにまとめた。集計の操作は、受け付ける要素が `float` だけなので、型引数をなくして `NdArray<float>` を受け取る。
