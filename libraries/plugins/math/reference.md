# `official.math` の配列と統計

<a name="official-math-package-specification"></a>

解決済みの公式パッケージが提供する多次元配列と、平均、分散、相関を扱う。配列を扱う場合は[形状とブロードキャスト](#4-array表現とbroadcast)、統計を求める場合は[入力の検査と計算規則](#6-統計意味論)を参照する。

<a name="1-適用範囲"></a>

## パッケージの有効化

`reml-official-math` は、多次元配列の broadcast と決定的な基本統計を提供する、版を持つ公式 package（versioned official package）である。

core `std.*` には含まれない。解決・検証済み package artifact がある consumer だけで、`official.math` namespace を公開する。

| 項目 | 値 |
| --- | --- |
| package | `reml-official-math@0.1.x` |
| namespace | `official.math` |
| ABI | `reml-official-math-0.1-v1` |

package が不在の場合は、import/package 解決時に拒否する。次の暗黙の登録・委譲を禁止する。

- core registry への登録。
- BLAS への委譲。
- SIMD への委譲。
- GPU への委譲。
- ambient provider への委譲。

標準面との境界・移行上の位置付けは[std.math §1.1](../../std/math/reference.md#11-official-math-packageへの境界投影)、対応環境と ABI は[対応環境と ABI](#対応環境と-abi)を参照する。package の登録条件と現行公開名の対応は実行台帳F799で照合する。

<a name="2-公開型"></a>

## 公開型

```reml
pub readonly record Array<T> {
  shape: List<uint>,
  values: List<T>,
}

pub type ArrayView<T> = Array<T>

pub enum ShapeError =
  RankMismatch | DimensionMismatch | ElementCountMismatch | LimitExceeded

pub readonly record StatsOptions {
  ignore_nan: bool,
  min_count: uint,
}

pub enum StatsError =
  EmptyInput | InvalidProbability | NonFiniteInput | ZeroVariance
  | InsufficientData | CallbackFailure | LimitExceeded | InvalidShape
  | NumericalInstability | LengthMismatch

pub enum QuantileMethod = Lower | Higher | Nearest | Midpoint | Linear

pub readonly record Reducer<T, U> {
  initial: U,
  step: (U, T) -> Result<U, StatsError>,
}

pub readonly record VarianceOptions {
  ignore_nan: bool,
  min_count: uint,
  delta_degrees: uint,
}
```

| 対象 | 構築・表現の条件 |
| --- | --- |
| `Array`、`StatsOptions`、`Reducer`、`VarianceOptions` | 利用者が readonly record literal で構築できる。各 operation が意味制約を検証する。 |
| `ArrayView<T>` | ABI v1 では `Array<T>` の readonly alias。別 owner や strided view を導入しない。 |
| closed sum | tag は宣言順に0から固定する。 |

配列の意味制約は[配列の形状とブロードキャスト](#配列の形状とブロードキャスト)、公開 API の所有権は[公開 API](#公開-api)、返却値の carrier は[対応環境と ABI](#対応環境と-abi)を参照する。型 identity・readonly・構築権限・固定 tag と各 consumer の対応は実行台帳F800で照合する。

<a name="3-api"></a>

## 公開 API

default 引数は package contract へ投影せず、options を明示する。

```reml
pub fn official.math.array.broadcast<T: Number>(
  left: ArrayView<T>,
  right: ArrayView<T>,
) -> Result<(ArrayView<T>, ArrayView<T>), ShapeError>

pub fn official.math.correlation<T: float>(
  left: ArrayView<T>,
  right: ArrayView<T>,
  options: StatsOptions,
) -> Result<T, StatsError>

pub fn official.math.map<T, U>(values: ArrayView<T>, f: (T) -> U) -> Result<Array<U>, StatsError>
pub fn official.math.mean<T: float>(values: ArrayView<T>, options: StatsOptions) -> Result<T, StatsError>
pub fn official.math.quantile<T: float>(values: ArrayView<T>, probability: T, method: QuantileMethod) -> Result<T, StatsError>
pub fn official.math.reduce<T, U>(values: ArrayView<T>, reducer: Reducer<T, U>) -> Result<U, StatsError>
pub fn official.math.variance<T: float>(values: ArrayView<T>, options: VarianceOptions) -> Result<T, StatsError>
```

| 対象 | 所有権と寿命 |
| --- | --- |
| 入力 array、options、reducer、callback | call 中だけ borrow する。 |
| 結果 | 入力から独立した owned graph。 |
| callback 引数 | borrowed。 |
| 戻り accumulator | driver へ ownership を移す。 |

公開型と構築条件は[公開型](#公開型)、carrier は[対応環境と ABI](#対応環境と-abi)を参照する。署名・callback の型と所有権、各 consumer の対応は実行台帳F801で照合する。

## 配列の形状と操作

<a name="4-array表現とbroadcast"></a>

### 配列の形状とブロードキャスト

配列は row-major である。

| 項目 | 制約・表現 |
| --- | --- |
| rank | 上限は8。 |
| 各 dimension | 上限は1,048,576。 |
| 総 element 数 | 上限は1,048,576。 |
| `shape` と `values` | `shape` の積は `values` 長と一致しなければならない。 |
| 空 shape | 1要素 scalar を表す。 |
| 0を含む shape | 0要素を表す。 |

| 条件 | エラー |
| --- | --- |
| 積の overflow | `LimitExceeded` |
| 長さ不一致 | `ElementCountMismatch` |

`broadcast` は末尾 axis から比較する。

| axis の条件 | 扱い |
| --- | --- |
| 同じ長さ | 適合する。 |
| 片方の長さが1 | 適合する。 |
| 先頭 axis が欠けている | その長さを1として扱う。 |

それ以外は `DimensionMismatch` である。

ABI v1 は、両入力を結果 shape へ展開した、独立した owned materialized array を返す。alias や stride は公開しない。

配列型は[公開型](#公開型)、統計操作における shape エラーの分類は[統計の計算と失敗条件](#統計の計算と失敗条件)を参照する。0寸法・上限・overflow と broadcast の境界は実行台帳F802で照合する。

<a name="5-mapとreduce"></a>

### `map` と `reduce`

| 対象・条件 | 実行と失敗の扱い |
| --- | --- |
| `map` と `reduce` の callback | row-major の各要素に対して exactly once、順番どおり呼ぶ。 |
| `map` の shape 検証 | callback 開始前に検証する。不正 shape は `InvalidShape` として返す。 |
| `reduce` | `initial` から開始する。最初の callback `Err` を terminal result として返し、部分 accumulator を公開しない。 |
| callback failure または panic 相当の provider failure | `CallbackFailure` へ閉じる。nested owner は success/error の双方で一度だけ解放する。 |

`map` のコールバックが null 相当の値を返した場合も `CallbackFailure` にする。

`Reducer` の型は[公開型](#公開型)、callback 引数と accumulator の所有権は[公開 API](#公開-api)を参照する。呼出し回数と途中失敗の対応、null 結果・panic 時の解放と検証範囲は実行台帳F803で照合する。

<a name="6-統計意味論"></a>

## 統計の計算と失敗条件

`mean`、`variance`、`correlation` は NaN policy を適用後、決定的な two-pass 計算を行う。

| 条件 | 扱い |
| --- | --- |
| `ignore_nan=false` で NaN を検出 | `NonFiniteInput`。 |
| `ignore_nan=true` | NaN を除外する。 |
| 残数が0 | `EmptyInput`。 |
| 残数が `min_count` 未満 | `InsufficientData`。 |
| 無限大 | `NonFiniteInput`。 |

| 操作・条件 | 計算・失敗の扱い |
| --- | --- |
| `variance` の分母 | `n - delta_degrees`。母分散は `delta_degrees = 0`、標本分散は `delta_degrees = 1` で指定する。 |
| `n <= delta_degrees` | `InsufficientData`。 |
| `correlation` の入力 | 左右の要素数が異なる場合は `LengthMismatch`。要素数が同じで shape が異なる場合は `InvalidShape`。NaN を除外する設定では同じ組の左右を除く。組に無限大があれば `NonFiniteInput`。 |
| `correlation` の組数 | 残数が0なら `EmptyInput`。1組、または `min_count` を下回る場合は `InsufficientData`。 |
| いずれかの分散が0 | `ZeroVariance`。 |
| 有限入力で数値計算が失敗 | `NumericalInstability`。 |

| shape・要素数の違反 | エラー |
| --- | --- |
| array の shape 積不一致、rank/dimension 上限違反、要素数が同じ `correlation` の左右 shape 不一致 | `InvalidShape` |
| element 総数の上限違反 | `LimitExceeded` |

`quantile` は有限な `[0, 1]` の確率を受理する。範囲外または非有限の確率は `InvalidProbability` を返す。確率 0 は最小値、確率 1 は最大値を返す。

昇順 stable sort 後、次の量を使う。

- `h = probability * (n - 1)`
- `lo = floor(h)`
- `hi = ceil(h)`

各 method の返値に関する現行の記述は、次のとおりである。

| method | 現行の記述 |
| --- | --- |
| `Lower` | `lo`。 |
| `Higher` | `hi`。 |
| `Nearest` | half-to-even。 |
| `Midpoint` | 両値の平均。 |
| `Linear` | `lo + (hi - lo) * (h - lo)` の値。 |

options の型は[公開型](#公開型)、NaN・分母・shape・計算方法と失敗の対応は実行台帳F804で照合する。**記述の確認事項:** 上の `lo`・`hi` の添字と配列の値、各 method の返値の対応には曖昧な箇所がある。現行の式を推測で置換せず、実行台帳F805で判断と同期先を追跡する。

**実装の観測（2026-12-02）。** 公開LLVM AOTで `[10, 20]` に `probability = 0.25` を渡すと、`Lower`、`Higher`、`Nearest`、`Midpoint`、`Linear` の順に `10`、`20`、`10`、`15`、`12.5` を返した。この入力で `lo = 0`、`hi = 1` であり、実装はその位置にある値を使って計算する。 Rustと公開AOTの対照

<a name="7-availabilityとabi"></a>

## 対応環境と ABI

7つの公開値は `reml_official_math_<operation>_v1` へ接続する。解決済み package artifact が定める対応は次のとおりである。

| 公開値 | ABI symbol |
| --- | --- |
| `official.math.array.broadcast` | `reml_official_math_array_broadcast_v1` |
| `official.math.correlation` | `reml_official_math_correlation_v1` |
| `official.math.map` | `reml_official_math_map_v1` |
| `official.math.mean` | `reml_official_math_mean_v1` |
| `official.math.quantile` | `reml_official_math_quantile_v1` |
| `official.math.reduce` | `reml_official_math_reduce_v1` |
| `official.math.variance` | `reml_official_math_variance_v1` |

package value は、kind、generation、provider identity を持つ versioned carrier で表す。
`official.math.quantile` の確率も、native ABI の呼び出しでは一時的にボックス化して渡す。

foreign/stale handle、double release、use-after-release は fail-close する。

Rust の enum/struct layout は公開 ABI ではない。

**実装・検証状況:** 初回の実証範囲は、次の構成に限定する。

- 明示 package artifact。
- in-process conformance provider。
- Darwin arm64 LLVM AOT。

Wasm/WASI は、package ABI を持たない間は fail-close する。次へ結果を外挿しない。

- JIT。
- interpreter。
- Linux。
- Windows。
- BLAS。
- SIMD。
- GPU。

公開型は[公開型](#公開型)、API の所有権は[公開 API](#公開-api)を参照する。carrier の検証・解放と各 engine/target の証拠は実行台帳F806で照合する。
