# `std.errors`

`std.errors`は、失敗制御と基本分岐の入口を定める。`Option`、`Result`、`Never`、`ensure`系APIと`try`伝播の前提を揃え、共有エラー値と診断の基本モデルを本章へ集約する。

最小の型と操作は[§2](#2-失敗制御プリミティブ)、共有エラー値は[§3](#3-共有エラー値)、`try`の伝播条件は[§4](#4--伝播演算子)を参照する。診断の公開構造とbuilderは[§8](#8-stderrorsdiagnostic)、公開MIRの実行範囲は[§9](#9-公開mirの組込みadt操作)で読み分ける。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.errors` |
| 効果タグ | `@pure`, `effect {panic}` |
| 契約参照モジュール | なし |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.collections`](../collections/reference.md), [`std.system`](../system/reference.md), [効果システム](../../../spec/control/effects.md) |

個々の操作の効果は各宣言に従う。正式仕様という分類と、target・engineごとの実装状況は区別する。

## 1. モジュール構成と import 規則

失敗の表現と変換は[失敗制御プリミティブ](#2-失敗制御プリミティブ)と[共有エラー値](#3-共有エラー値)、それを診断情報として扱う場合は[`std.errors.diagnostic`](#8-stderrorsdiagnostic)を参照する。診断の表示・収集・転送を設定する場合は[`std.system.diagnostics`](../system/reference.md#2-stdsystemdiagnostics-diagnostic-ハイライト統合)へ進む。

`use std.errors` はモジュール名 `errors` を導入する。たとえば `errors.ensure(condition, make_error)` と呼び出せる。修飾なしで呼び出す場合は `use std.errors.{ensure}` で項目を導入する。`Option` と `Result` はPreludeで利用できる。 [モジュールとインポート](../../../spec/source/modules.md#b1-モジュールとインポート)

| 入口・名前空間 | 本章での役割 |
| --- | --- |
| `std.errors` | 失敗制御と基本分岐の最小公開面。`Option` / `Result` / `Never`と`ensure`系、`try`伝播の前提を確認する |
| `std.errors.option`、`std.errors.result` | Option/Result操作の正準namespace。[§2](#2-失敗制御プリミティブ)で基本操作とPrelude互換表記の対応を確認する |
| `std.errors.diagnostic` | 診断の公開構造、builder、変換の正準namespace。`from_error`や`with_domain`はこの深い名前空間から明示importする |

旧版の暗黙導入と、`ensure` のengineごとの実行範囲は検証台帳に残す。 C26 の検証記録 F215

**診断の責務:** `std.errors.diagnostic`は、`Diagnostic`などの基本モデルと公開構造を定める正本である。診断の表示・収集・transport・observabilityは[`std.system`](../system/reference.md#1-位置付け)に従う。診断値の意味と、CLIやIDEなどへ提示・転送する仕組みを分けて読む。

**旧名と互換観測面:** 利用者向けの公開面は`std.errors.*`を正本とする。旧`Core.Prelude`、`Core.Option`、`Core.Result`、`Core.Error`は、互換aliasまたは過去の観測名としてのみ扱う。これらの記載を、すべての旧名が現sourceで受理されるという保証にしない。移行上の位置付けは[§7](#7-互換注記)を参照する。

runtime・audit・golden oracleの`core.prelude.*`系code/metadataは、互換観測面として残りうる。診断コードやmetadataの履歴名と、利用者がimportする公開名を混同しない。

## 2. 失敗制御プリミティブ

`Option<T>`は値の有無、`Result<T, E>`は成功値と失敗値を表す。`Never`は値を持たない計算経路の型であり、失敗値を格納する別のvariantではない。以下で型の役割と未使用値の扱いを確認し、個々の操作は§2.2以降、`try`による伝播は§4へ進む。

### 2.1 型定義

**組込みのOption/Result:** 両型は言語coreの閉じたADTであり、Preludeから利用できる。次の宣言断片は公開shapeと`@must_use`契約を示す。stdlib側で同じ名前の別型を再宣言するためのコードではない。

```reml
@must_use
pub type Option<T> =
  | Some(value: T)
  | None

@must_use
pub type Result<T, E> =
  | Ok(value: T)
  | Err(error: E)
```

| 型 | 値の形と意味 |
| --- | --- |
| `Option<T>` | `Some(value: T)`は値がある場合、`None`は値がない場合。失敗理由を保持する型ではない |
| `Result<T, E>` | `Ok(value: T)`は成功、`Err(error: E)`は失敗。`E`の値として失敗情報を保持する |
| `Never` | 値もconstructorもruntime allocationも持たない組込みbottom型。発散や到達不能の経路を表す |

**未使用値の警告:** `Option`と`Result`は`@must_use`を持つ。非tail式文で値を使用せずに捨てた場合は、`effects.contract.must_use` warningとする。blockの末尾式は結果として返す値なので、この破棄とは区別する。

明示的な`let _ = expr`は意図的な破棄である。値をawaitしたことや、所有権・効果・解放の条件を免除したことは意味しない。同じ破棄が`@must_await`にも該当するときは、must-await診断だけをprimaryとする。対象callや型の検査範囲は[属性契約 §4.6](../../../spec/compile-time/attributes.md#46-discard契約)に従い、名前へ束縛した後の全使用経路の追跡や、動的な関数値への属性伝播を推定しない。

**Neverの型identityと網羅性:** `Never`は[A.2.1](../../../spec/values/values-and-types.md#a21-prelude-core型の公開分類)の組込みbottom型と同じidentityである。[採用済みのPrelude分類](../prelude/decisions/p13-001-prelude-reopen-judgment.md)に従い、通常のstdlib aliasとして再定義しない。

旧説明の`pub type Never = Result<Never, Never>`は、現行の型定義として用いない。F69に記法の同期根拠を残す。`Result<Never, Never>`という型式を、`Never`の正準宣言や新しい公開constructorへ読み替えない。

`Never`を含むため到達できない分岐は、網羅性判定で追加handlerを要求しない。たとえば`Result<int, Never>`では、`Err`のpayloadを構築できないことと、通常の失敗値を保持する`Result<int, E>`を区別する。

`Never`から他の期待型へcoerceできることは、整数などの値を`Never`として生成してよいという許可ではない。旧再帰aliasを使った入力の診断・展開保護はF214で追跡する。

> **実装追補（2026-12-01）。** frontend は `Never` と具体値の型を区別し、`panic` を発散する式として型付けする。`Option<Never>` の `None`、`Result<int, Never>` の `Ok`、および利用者定義の直和型で、構築可能なバリアントだけを照合する例を確認した。公開 MIR と LLVM AOT は到達しない `Never` 式を含む選定例で42を返し、`panic` を実行する対照ではプログラムの失敗を報告した。 型検査・網羅性・LLVM の検証記録

### 2.2 基本操作

操作を、variantの判定、変換と連鎖、値の取り出し、観測とガードに分けて示す。表の`Option.*`と`Result.*`はPrelude互換表記であり、正準namespaceとの対応は本節後半で確認する。

**variantを判定する:**

| 関数 | シグネチャ | 説明 | 効果 |
| --- | --- | --- | --- |
| `Option.is_some` | `fn is_some<T>(self: Option<T>) -> bool` | `Some`ならtrue、`None`ならfalse。 | `@pure` |
| `Option.is_none` | `fn is_none<T>(self: Option<T>) -> bool` | `None`ならtrue、`Some`ならfalse。 | `@pure` |
| `Result.is_ok` | `fn is_ok<T, E>(self: Result<T, E>) -> bool` | `Ok`ならtrue、`Err`ならfalse。 | `@pure` |
| `Result.is_err` | `fn is_err<T, E>(self: Result<T, E>) -> bool` | `Err`ならtrue、`Ok`ならfalse。 | `@pure` |

**値を変換・連鎖・分岐する:**

| 関数 | シグネチャ | 説明 | 効果 |
| --- | --- | --- | --- |
| `Option.map` | `fn map<T, U>(self: Option<T>, f: (T) -> U) -> Option<U>` | `Some(v)`でだけ`f(v)`を呼び、結果を`Some`へ包む。`None`は保持する。 | `@pure` |
| `Option.and_then` | `fn and_then<T, U>(self: Option<T>, f: (T) -> Option<U>) -> Option<U>` | `Some(v)`でだけ`f(v)`を呼び、その`Option`を返す。`None`は保持する。 | `@pure` |
| `Option.ok_or` | `fn ok_or<T, E>(self: Option<T>, err: () -> E) -> Result<T, E>` | `Some(v)`を`Ok(v)`へ写す。`None`でだけ遅延`err()`を呼び、`Err`を返す。 | `@pure` |
| `Option.match` | `fn match<T, R>(self: Option<T>, some: (T) -> R, none: () -> R) -> R` | variantに対応するsomeまたはnone callbackだけを呼び、その結果を返す。 | `@pure` |
| `Result.map` | `fn map<T, E, U>(self: Result<T, E>, f: (T) -> U) -> Result<U, E>` | `Ok(v)`でだけ`f(v)`を呼び、結果を`Ok`へ包む。`Err`は保持する。 | `@pure` |
| `Result.map_err` | `fn map_err<T, E, F>(self: Result<T, E>, f: (E) -> F) -> Result<T, F>` | `Err(e)`でだけ`f(e)`を呼び、結果を`Err`へ包む。`Ok`は保持する。 | `@pure` |
| `Result.and_then` | `fn and_then<T, E, U>(self: Result<T, E>, f: (T) -> Result<U, E>) -> Result<U, E>` | `Ok(v)`でだけ`f(v)`を呼び、その`Result`を返す。`Err`は保持する。 | `@pure` |
| `Result.or_else` | `fn or_else<T, E, F>(self: Result<T, E>, f: (E) -> Result<T, F>) -> Result<T, F>` | `Err(e)`でだけ`f(e)`を呼び、その`Result`を返す。`Ok`は保持する。 | `@pure` |
| `Result.to_option` | `fn to_option<T, E>(self: Result<T, E>) -> Option<T>` | `Ok(v)`を`Some(v)`へ、`Err`を`None`へ写し、失敗情報を捨てる。 | `@pure` |
| `Result.from_option` | `fn from_option<T, E>(opt: Option<T>, err: E) -> Result<T, E>` | `Some(v)`を`Ok(v)`へ、`None`を事前評価されたerr値の`Err`へ写す。 | `@pure` |
| `Result.match` | `fn match<T, E, R>(self: Result<T, E>, ok: (T) -> R, err: (E) -> R) -> R` | variantに対応するokまたはerr callbackだけを呼び、その結果を返す。 | `@pure` |

**値を取り出す・既定値を選ぶ:**

| 関数 | シグネチャ | 説明 | 効果 |
| --- | --- | --- | --- |
| `Option.unwrap_or` | `fn unwrap_or<T>(self: Option<T>, default: T) -> T` | `Some(v)`ならv、`None`なら事前評価されたdefaultを返す。 | `@pure` |
| `Option.unwrap_or_else` | `fn unwrap_or_else<T>(self: Option<T>, default: () -> T) -> T` | `Some(v)`ならv。`None`でだけdefault callbackを呼ぶ。 | `@pure` |
| `Option.expect` | `fn expect<T>(self: Option<T>, message: string) -> T` | `Some(v)`ならv、`None`ならmessageを伴う`panic`。 | `effect {panic}` |
| `Result.unwrap_or` | `fn unwrap_or<T, E>(self: Result<T, E>, default: T) -> T` | `Ok(v)`ならv、`Err`なら事前評価されたdefaultを返す。 | `@pure` |
| `Result.unwrap_or_else` | `fn unwrap_or_else<T, E>(self: Result<T, E>, default: (E) -> T) -> T` | `Ok(v)`ならv。`Err(e)`でだけ`default(e)`を呼ぶ。 | `@pure` |
| `Result.expect` | `fn expect<T, E: Display>(self: Result<T, E>, message: string) -> T` | `Ok(v)`ならv、`Err`ならmessageを伴う`panic`。Eの`Display`制約を持つ。 | `effect {panic}` |

**観測する・条件を検証する:**

| 関数 | シグネチャ | 説明 | 効果 |
| --- | --- | --- | --- |
| `Option.tap_some` | `fn tap_some<T>(self: Option<T>, f: (T) -> ()) -> Option<T>` | `Some`でだけ値を消費せず観測するcallbackを呼び、元のOptionを返す。 | クロージャに従う |
| `Result.tap_ok` | `fn tap_ok<T, E>(self: Result<T, E>, f: (T) -> ()) -> Result<T, E>` | `Ok`でだけ成功値を観測し、元のResultを返す。 | クロージャに従う |
| `Result.tap_err` | `fn tap_err<T, E>(self: Result<T, E>, f: (E) -> ()) -> Result<T, E>` | `Err`でだけ失敗値を観測し、元のResultを返す。 | クロージャに従う |
| `ensure` | `fn ensure<E>(cond: bool, err: () -> E) -> Result<(), E>` | trueなら`Ok(())`。falseでだけ`err()`を呼び、`Err`を返す。 | `@pure` |
| `ensure_not_null` | `fn ensure_not_null<T, E>(ptr: Option<T>, err: () -> E) -> Result<T, E>` | `Some(v)`なら`Ok(v)`。`None`でだけ`err()`を呼び、`Err`を返す。 | `@pure` |

**callbackと既定値の評価:** `map`はcallbackの結果を同じvariantへ包み、`and_then`や`or_else`はcallbackが返す`Option`/`Result`をそのまま次の結果とする。`match`は選んだ側だけを評価する。`tap_*`は値変換ではなく観測であり、selfのvariantと内包値を変更せずに返す。

`unwrap_or`のdefault/fallbackや`Result.from_option`のerr値は通常の引数であり、call前に評価される。`unwrap_or_else`、`ok_or`、`ensure`系のcallbackは必要な分岐でだけ呼ぶ。遅延callbackが渡されることと、通常の値引数が非選択時に評価されないことを混同しない。評価回数の契約は§2.3に従う。

効果欄は各宣言の契約を示す。callbackに伴う効果の収集と検査は[効果と Capability](../../../spec/control/effects.md)に従い、APIに`@pure`とあることを理由にcallbackのI/Oを消去したり、呼出し側の純粋性検査を免除したりしない。現高階call経由の差はF31、`Result.expect`の`Display`制約の接続はF216で照合する。

**正準namespaceと互換表記:** `std.errors.option`と`std.errors.result`が正準namespaceである。組込みADT表現を作り直すものではなく、Prelude互換表記と同じ型意味論・遅延評価規則を共有する。次の宣言は、その正準入口を示す。

```reml
pub fn std.errors.option.none<T>() -> Option<T>
pub fn std.errors.option.some<T>(value: T) -> Option<T>
pub fn std.errors.option.map<T, U>(option: Option<T>, f: (T) -> U) -> Option<U>
pub fn std.errors.option.and_then<T, U>(option: Option<T>, f: (T) -> Option<U>) -> Option<U>
pub fn std.errors.option.ok_or<T, E>(option: Option<T>, err: () -> E) -> Result<T, E>
pub fn std.errors.result.err<T, E>(error: E) -> Result<T, E>
pub fn std.errors.result.and_then<T, U, E>(result: Result<T, E>, f: (T) -> Result<U, E>) -> Result<U, E>
pub fn std.errors.result.is_err<T, E>(result: Result<T, E>) -> bool
pub fn std.errors.result.is_ok<T, E>(result: Result<T, E>) -> bool
pub fn std.errors.result.map<T, U, E>(result: Result<T, E>, f: (T) -> U) -> Result<U, E>
pub fn std.errors.result.map_error<T, E, F>(result: Result<T, E>, f: (E) -> F) -> Result<T, F>
pub fn std.errors.result.ok<T, E>(value: T) -> Result<T, E>
pub fn std.errors.result.unwrap_or<T, E>(result: Result<T, E>, fallback: T) -> T
```

`Option.and_then` と `Result.and_then` は、それぞれの正準 `and_then` へのPrelude表記です。`Result.map_err` は `std.errors.result.map_error` へ解決します。`is_ok` と `is_err` はpayloadを消費せずにtagを確認します。

公開MIRのPrelude操作は[§9](#9-公開mirの組込みadt操作)、ガードのengine別の実行範囲はF215で確認する。

**native ABIの表現と所有:** 現native ABIでは`none`はnull carrier、`some`はpayload carrier、`err`はtag 1の`Result`、`ok`はtag 0の`Result`を構築する。これらのcarrierの説明を、sourceで使う`Some`/`None`/`Ok`/`Err`の型意味論と混同しない。`unwrap_or`では、選択されなかった値のownerを実装が解放する。ABIが消費する引数を既存の共有束縛から渡すときは、呼び出し元が引数用の参照を確保し、元の束縛の参照を保持する。

`Option.ok_or`と`Result.from_option`は、`Map.get`などの`Option`を`Result`へ持ち上げるために使う。前者は欠損時にerror callbackを評価し、後者は既に評価したerror値を渡す。DSLパーサや名前解決での「キーがない」「宣言が見つからない」という失敗を、どちらの評価方式で作るかを区別する。

### 2.3 契約と遅延評価

**遅延callbackの評価条件と回数:** 次のcallbackは、表の条件が成立したときに一度だけ呼ぶ。反対側の分岐では呼ばない。成功値や有効値があるときに、高コストな既定値や失敗情報を作る処理を省略できる。

| API | callbackを呼ぶ場合 | 呼ばない場合 |
| --- | --- | --- |
| `Option.and_then` | `Some(v)` で `f(v)` を一度呼び、その `Option` を返す | `None` を返す |
| `Result.and_then` | `Ok(v)` で `f(v)` を一度呼び、その `Result` を返す | 元のエラーを含む `Err` を返す |
| `Option.ok_or` | `None`でerror callbackを一度呼ぶ | `Some` |
| `Option.unwrap_or_else` | `None`でdefault callbackを一度呼ぶ | `Some` |
| `Result.unwrap_or_else` | `Err(e)`で`default(e)`を一度呼ぶ | `Ok` |
| `ensure` | 条件がfalseのときerror callbackを一度呼ぶ | 条件がtrue |
| `ensure_not_null` | `None`でerror callbackを一度呼ぶ | `Some` |

`unwrap_or`に渡す既定値や`Result.from_option`に渡すerror値は、通常の引数として呼出し前に評価する。必要な分岐でだけcallbackを呼ぶことと、値引数の評価を省略することを混同しない。署名と返値は[§2.2](#22-基本操作)を参照する。

**未使用値とpanicの扱い:** `Option`または`Result`を返す変換系APIにも、型の`@must_use`契約を適用する。非tail式文での暗黙の破棄はwarningであり、返値を返すことや明示的な`let _ = expr`とは区別する。適用範囲と`@must_await`との優先関係は[§2.1](#21-型定義)と[属性契約 §4.6](../../../spec/compile-time/attributes.md#46-discard契約)に従う。

`expect`系は開発時の診断補助に限定する。release/production profileでは`effects.lint.expect_in_release` warningとし、`--fail-on-warning`でartifact publicationを停止できる。警告を出すことと、panic効果を禁止することは別の条件である。`@no_panic`違反はprofileに関係なくerrorとする。呼出し先を含むpanicの検査は[A.3](../../../spec/control/failure-and-cleanup.md#a3-例外エラー処理の全称性)を参照する。

**観測とガードの用途:** `tap_*`は値変換を行わず、`self`のvariantと内包値をそのまま返す。選択した側のcallbackで監査・計測・デバッグを行い、その後も同じ値をパイプラインへ渡す。これらの観測は、パイプライン中の呼出し順序に従う。

`ensure`はガード節や事前条件検査に使う共通ヘルパである。`ensure_not_null`はFFIやplugin境界で受け取るnullable値を検証する。両APIの返値・callback条件は§2.2と本節の表に従い、正準入口とengine別の実行範囲はF211・F215で照合する。

**検証の位置付け:** spec-matrixでは、`Option`/`Result`基本操作と`try`伝播を最小例の検証対象とする。参照先は[§2.5](#25-代表例)に示す。型検査の成功と、特定engineで期待した返値まで実行できることを分けて確認する。裸の`parse_int`を含む伝播例の公開MIRでの未解決はF65へ引き継ぐ。これは`try`伝播の規則を緩める理由にはしない。

### 2.4 API カテゴリ

目的から操作を選ぶための索引である。各操作の署名・返値・効果は§2.2、遅延callbackの条件と回数は§2.3に従う。

| 分類 | 対応関数 | 意図 |
| --- | --- | --- |
| 判定 | `is_some` / `is_none` / `is_ok` / `is_err` | variantを判定し、`bool`を返す。内包値を変換する操作ではない。 |
| 変換 | `map` / `map_err` | `map`は`Some`/`Ok`、`map_err`は`Err`の内包値を変換する。対象でないvariantは保持する。 |
| 連鎖 | `and_then` / `or_else` | 対象のvariantでだけ次の計算を呼び、その計算が返す`Option`/`Result`へ進む。対象でない側では短絡する。 |
| 代替 | `unwrap_or` / `unwrap_or_else` | 欠損時・失敗時の代替値を選ぶ。事前評価した値を渡すか、必要時だけ計算するcallbackを渡すかを区別する。 |
| 相互変換 | `ok_or` / `from_option` / `to_option` | `Option`と`Result`を変換する。前二者は欠損時の失敗情報を補い、`to_option`は`Err`の失敗情報を捨てる。 |
| 観測 | `tap_ok` / `tap_err` / `tap_some` | 同じvariantと内包値を返し、パイプライン中に監査・計測などを挿入する。 |
| 分岐 | `match` | variantに対応するcallbackだけを呼び、その結果を返す。`match`式に相当する分岐をパイプライン中で使う。 |
| 明示的失敗 | `expect` | 値があれば取り出し、欠損・`Err`の場合に開発用`panic`を明示する。利用制限は§2.3に従う。 |

共有エラー値が必要な場合は[§3](#3-共有エラー値)、返値による失敗の伝播は[§4](#4--伝播演算子)で確認する。エラー値を公開診断へ変換・提示する場合は[§8](#8-stderrorsdiagnostic)へ進む。

### 2.5 代表例

次の関数定義は、欠損を`Result`へ変換する処理と、事前条件に失敗したときだけ診断を作る処理を示す。`User`はこの例のデータ型であり、標準ライブラリの型ではない。

診断の生成方法とASCII判定は呼出し側から渡す。`make_not_found`は対象の種類と名前から「見つからない」診断を、`make_invalid_value`は入力から不正値の診断を作る。`is_ascii`は入力がASCIIだけならtrueを返す。これらは例の仮引数であり、同名の公開標準APIを宣言するものではない。公開`Diagnostic`の構造と構築は[§8](#8-stderrorsdiagnostic)で確認する。

```reml
use std.errors as Errors
use std.collections.map as MapOps

type User = { name: string }

fn lookup_user(
  users: Map<string, User>,
  name: string,
  make_not_found: fn(string, string) -> Diagnostic,
) -> Result<User, Diagnostic> =
  MapOps.get(users, name)
    |> Option.ok_or(() => make_not_found("user", name))

fn ensure_ascii(
  text: string,
  is_ascii: fn(string) -> bool,
  make_invalid_value: fn(string) -> Diagnostic,
) -> Result<string, Diagnostic> = {
  try Errors.ensure(is_ascii(text), () => make_invalid_value(text))
  Ok(text)
}
```

| 条件 | 結果と評価する処理 |
| --- | --- |
| `lookup_user`でユーザーが見つかる | `Ok(user)`を返し、`make_not_found`は呼ばない |
| ユーザーが見つからない | `make_not_found("user", name)`を一度呼び、その診断を`Err`へ包む |
| `ensure_ascii`で判定がtrue | 診断を作らず`Ok(text)`へ進む |
| 判定がfalse | `make_invalid_value(text)`を一度呼ぶ。`try`でその`Err`を返し、後続の`Ok(text)`へ進まない |

この例は補助処理の実装や`main`を含まない。型検査の結果と、各engineでの呼出しの提供範囲はF215で確認する。

基本操作の最小例は[option-result-basics.reml](../prelude/tests/matrix/S3-1-B1-E01-option-result-basics.reml)、伝播の最小例は[try-operator.reml](../prelude/tests/matrix/S3-1-B2-E01-try-operator.reml)を参照する。後者の裸`parse_int`に関する公開MIRの留保は[§2.3](#23-契約と遅延評価)とF65で確認する。

## 3. 共有エラー値

`std.errors`は、メモリ操作、unsafe操作、検証の失敗を複数のdomainで共有するためのエラー値を定める。本節が公開型の正本であり、各domain章は同じ型の利用条件や変換を説明する。

| 型 | 役割 | 保持する情報 |
| --- | --- | --- |
| `MemoryError` | memory providerが生成する失敗値 | 種類、説明、取得できた場合のOSコード、途中で失敗した場合の解放段階 |
| `UnsafeError` | raw pointer・span・明示unsafe操作の動的検査失敗 | 種類、説明、取得できた場合のRemlコード位置 |
| `CodeLocation` | unsafe操作を要求したコード位置 | モジュール名、行、列。それぞれ任意情報として保持する |
| `ValidationError` | データ・schema・migrationなどで共有する検証失敗 | 分類用の安定codeと表示用の説明 |

**宣言と実装の責務:** 次の宣言断片は公開fieldとkindを示す。frontend registryが型名と型引数数を登録することと、実行時の値の表現・所有を実装することは別の責務である。registryをこれらの値layoutのownerとせず、[P13の共有error型の判断](decisions/p13-002-errors-reopen-judgment.md)と各providerの契約へ対応付ける。

```reml
pub type MemoryError = {
  kind: MemoryErrorKind,
  message: string,
  os_code: Option<int>,
  stage: Option<MemoryReleaseStage>,
}

pub enum MemoryErrorKind =
  | PermissionDenied
  | InvalidArgument
  | OutOfMemory
  | AlignmentError
  | AlreadyExists
  | NotFound
  | Unsupported
  | PolicyViolation
  | SystemFailure

pub enum MemoryReleaseStage = CloseBacking | Unmap

pub type UnsafeError = {
  kind: UnsafeErrorKind,
  message: string,
  location: Option<CodeLocation>,
}

pub enum UnsafeErrorKind =
  | NullPointer
  | OutOfBounds
  | InvalidAlignment
  | UseAfterFree
  | DoubleFree
  | MemoryLeak

pub type CodeLocation = {
  module_name: Option<string>,
  line: Option<int>,
  column: Option<int>,
}

pub type ValidationError = {
  code: string,
  message: string,
}
```

**実装との照合:** kind constructorをrecord内へ直接書く形と、同じ値を先に束縛する形で、現公開MIRの評価結果に差がある。この入れ子の式の扱いはF38で追跡し、kindを先に束縛することを言語の新しい必須条件にはしない。型検査の成功を全engineの実行対応と同一視しない。

**OS補助情報:** `MemoryError.os_code`はOS error codeを取得できる場合だけ設定する。取得不能を表す`None`と、取得した値が`0`である`Some(0)`を区別する。

**動的失敗と静的診断:** `UnsafeError`は操作時の動的検査失敗を表す。frontendのeffect違反診断とは別契約である。raw操作の前提と検査済みの拒否は[std.interop §9.3](../interop/reference.md#93-raw-api)を参照する。kindの名前だけから、あらゆる誤用を検出できるという保証を導かない。

**位置情報:** `CodeLocation`が示すのはunsafe操作を要求したRemlコード位置である。native pointerのアドレスやホストRustのbacktraceを公開しない。`module_name`は予約語`module`との衝突を避けた公開field名であり、内部実装のfield名をそのまま公開契約へ置き換えない。

**検証失敗の分類:** `ValidationError`は特定のDB migration実装だけに属する型ではない。domain固有の検証失敗は安定した`code`で分類し、人向けの`message`を機械判定に使わない。

旧domain章にある同名型の記載は、この正準型の利用・変換規則として読む。同じ公開型identityを重複定義しない。

### 3.1 `IntoDiagnostic` trait

`IntoDiagnostic<T>`は、domain固有のエラー値を、情報を失わず公開`Diagnostic`へ変換する標準traitである。各domainのimplが、その型の情報を診断へ対応付ける責務を持つ。

```reml
pub trait IntoDiagnostic<T> {
  fn into_diagnostic(self: T) -> Diagnostic
}
```

**boundの読み方:** `E: IntoDiagnostic`は、target型引数を補った`E: IntoDiagnostic<E>`の短縮表記である。`from_error`を呼ぶには、入力型`E`に対応する実装を解決できなければならない。trait名が見えることだけを、その型の変換実装が存在する証拠にしない。trait宣言自体はruntime carrierを持たず、値の変換は選ばれたimplが担う。

**内部Rust traitとの区別:** runtime内部の同名Rust traitは、compactな`GuardDiagnostic`を返しうる。この戻り値と、公開`Diagnostic`を同じ型・構造として扱わない。公開時には既定の射影を介し、`schema_version`、code、domain、severity、message、notes、extensions、auditを保持する。公開側の23 fieldは[§8.1](#81-diagnostic-完全構造)で確認する。

公開 MIR は標準の `string`、`CollectError`、`StatisticsError` の射影を扱う。統計のエラー種別は診断コード、拡張メタデータ、監査メタデータに反映する。利用者 impl の辞書解決とエンジンごとの実行範囲は F215 で照合する。 [統計の失敗条件](../math/reference.md#5-統計データ品質サポート)

### 3.2 `from_error` と文字列互換入口

```reml
pub fn std.errors.diagnostic.from_error<E: IntoDiagnostic>(error: E) -> Diagnostic
pub fn std.errors.diagnostic.from_str(message: string) -> Diagnostic
```

**正準入口と所有:** `from_error`は`IntoDiagnostic<E>`の実装を辞書解決し、新しいowned `Diagnostic`を返す。入力値や、その内部storageを戻り値から借用し続ける契約ではない。

**文字列の互換入口:** `from_str`は物理surfaceを維持するcompatibility-forwarderであり、文字列を受け取る入口である。意味論と型は`from_error<string>`に従う。すべての`message: string`について、次の法則を満たさなければならない。

`from_str(message) = from_error<string>(message)`

この同値性は公開23 fieldすべてに及ぶ。`from_str`を、任意の`E: IntoDiagnostic`を受け取る汎用入口として拡張する説明ではない。現frontendが利用者定義型や汎用引数を受理する差はF217で追跡する。

**標準Str射影の既定値:** `Str: IntoDiagnostic<string>`は入力文字列を`Diagnostic.message`へ移し、23 fieldを次のように初期化する。各fieldの型と合成値の構造は§8.1に従う。

| field | 既定値 |
| --- | --- |
| `schema_version`、`message` | それぞれ`"4.0.0"`、入力文字列 |
| `severity`、`recoverability`、`domain`、`code` | それぞれ`Error`、`Fatal`、`None`、`Some("errors.message")` |
| `id`、`severity_hint`、`source_dsl`、`location`、`expected` | `None` |
| `codes`、`span_trace`、`secondary`、`notes`、`hints`、`structured_hints`、`fixits` | 空の列 |
| `extensions`、`audit_metadata` | 空のmap |
| `primary`、`audit`、`timestamp` | 各型の正準合成値 |

**構造化情報を保持する変換:** `from_str`を、任意domain errorの表示文字列化に流用してはならない。元のcode、domain、位置、notes、extensions、auditを保持する必要がある値は、その型固有の`IntoDiagnostic`実装を`from_error`から呼び出す。人向けのmessageだけへ縮退させない。

`from_error` の標準 `CollectError` 実装は、元の `message` を持つ `Diagnostic` を返す。`code` は `Some("collections.collect")`。`CollectError.audit` を `Diagnostic.audit` に保持し、その `metadata` を `Diagnostic.audit_metadata` でも参照できる。変換元の所有参照が解放された後も、変換結果から監査情報を読める。 [収集エラーの公開監査メタデータ](../collections/reference.md#514-collect_map-current-runtime-abi)

**importの範囲:** `from_error`と`from_str`は`std.errors.diagnostic`から明示importする。Preludeや浅い`std.errors`名前空間へは再exportしない。変換して診断値を作る責務と、表示・送出する操作の実行範囲は分けて確認する。

### 3.3 availability error

この節は、capabilityの拒否・利用不能・profileでの未対応を表すエラー値を定める。失敗値を作るconstructorと、registryを照会する`require`を分けて読む。

```reml
pub type ProfileId = string

pub enum DenialReason =
  | MissingGrant
  | PolicyDenied
  | StageMismatch

pub enum UnavailableReason =
  | ProviderMissing
  | FeatureDisabled
  | TemporarilyUnavailable
  | Indeterminate

pub type CapabilityInfo = {
  id: CapabilityId,
  profile: ProfileId,
  provider: string,
}

pub type AvailabilityError = {
  code: string,
  capability: CapabilityId,
  profile: Option<ProfileId>,
  message: string,
  denial_reason: Option<DenialReason>,
  unavailable_reason: Option<UnavailableReason>,
}

pub fn std.errors.availability.denied(
  capability: CapabilityId,
  reason: DenialReason,
) -> AvailabilityError

pub fn std.errors.availability.unavailable(
  capability: CapabilityId,
  reason: UnavailableReason,
) -> AvailabilityError

pub fn std.errors.availability.unsupported(
  capability: CapabilityId,
  profile: ProfileId,
) -> AvailabilityError

pub fn std.errors.availability.require(
  capability: CapabilityId,
) -> Result<CapabilityInfo, AvailabilityError> !{runtime}
```

**型identityと分類:** `CapabilityId`は`std.system.runtime.CapabilityId`と同じ型identityを共有する。errors固有の複製型を作らない。次の3 APIはpure constructorであり、権限拒否、利用不能、profileでの未対応を異なる安定codeで表す。

| constructor | 安定code | 理由・profileの対応 |
| --- | --- | --- |
| `denied(capability, reason)` | `availability.denied` | `DenialReason`を保持する権限拒否 |
| `unavailable(capability, reason)` | `availability.unavailable` | `UnavailableReason`を保持する利用不能 |
| `unsupported(capability, profile)` | `availability.unsupported` | 未対応の`ProfileId`を保持する |

provider欠落やgrant拒否を、同じ自由形式messageへ丸めて分類してはならない。拒否と利用不能の理由型を混同せず、機械判定には安定codeと理由fieldを使う。

`UnavailableReason.Indeterminate` は照会に必要な情報を確認できない場合を表す。対象や照会先を保持できるときは、詳細値に加える。

**registryの照会:** `require`は現在のruntime capability registryの不変descriptorだけを問い合わせる。返値は、登録済みなら`Ok(CapabilityInfo)`、未登録なら`ProviderMissing`を持つ`Err(AvailabilityError)`である。別profile、ambient authority、近い名前のcapabilityへfallbackしない。

この照会は`!{runtime}`を持つ。descriptorを取得できることを、grant・Stageなど各操作の実行条件を満たしたという証明へ読み替えない。capabilityの管理と各操作の利用条件は[`std.system`](../system/reference.md)を参照する。

**providerの表示:** `CapabilityInfo.provider`は`core`、`plugin:<package>[@<version>]`、`bridge:<name>[@<version>]`、`runtime:<name>`の安定分類を使う。secretやhost pointerをこの表示へ含めない。

**実装範囲:** pure constructor、runtime照会、型の登録は別々に検証する。現公開MIRの入口対応はF215で追跡し、型検査の成功や別targetの既存証拠から、全engineの実行対応を推定しない。

### 3.4 diagnostic transformとrender

診断値の情報を加工するAPIと、表示用の文字列を返すAPIを定める。完成した診断をsinkへ送出する操作とは責務を分ける。

```reml
pub enum RedactionPolicy =
  | None
  | Secrets
  | Strict

pub enum DiagnosticStyle =
  | Human
  | Compact
  | Json

pub fn std.errors.diagnostic.redact(
  diagnostic: Diagnostic,
  policy: RedactionPolicy,
) -> Diagnostic

pub fn std.errors.diagnostic.render(
  diagnostic: Diagnostic,
  style: DiagnosticStyle,
) -> string

pub fn std.errors.diagnostic.with_cause(
  diagnostic: Diagnostic,
  cause: Diagnostic,
) -> Diagnostic

pub fn std.errors.diagnostic.with_context(
  diagnostic: Diagnostic,
  key: string,
  value: Json,
) -> Diagnostic

pub fn std.errors.diagnostic.with_source(
  diagnostic: Diagnostic,
  span: Span,
) -> Diagnostic
```

**所有と変更する情報:** 診断値の加工と、表示用の文字列を作る操作を分けて読む。`borrow-use`は入力を借用して使う契約であり、呼出し側のownerを消費することとは区別する。

| 操作 | 入力・返値の所有 | 変更・保持する情報 |
| --- | --- | --- |
| `redact` | owned入力から新しいowned `Diagnostic`を返す | policyに従って情報を除去する。下表を参照する |
| `render` | 入力`Diagnostic`はborrow-use。返却`string`は入力ownerから独立する | 公開fieldに基づく表示を作る |
| `with_cause` | 2つのowned入力を消費し、owned `Diagnostic`を返す | causeの23 field表現を`extensions["cause"]`へ構造化保存する。表示文字列だけへ縮退させない |
| `with_context` | owned診断を消費し、keyと`Json`はborrow-use | `extensions[key]`へ値を所有化して追加する。他の22 fieldを保持する |
| `with_source` | owned診断を消費し、`Span`はborrow-use | `primary`を渡したspanで置き換える。他の22 fieldを保持する |

**redaction policy:**

| policy | 本節が定める処理 |
| --- | --- |
| `None` | 構造を保持する |
| `Secrets` | source/location/audit metadataを除去する |
| `Strict` | `Secrets`に加え、利用者由来message、notes、hints、structured hintsを除去する |

redactionを実施したときは、`extensions["privacy.redacted"] = true`を残す。

**policyの具体化が必要な範囲:** sourceという語と`primary`/`source_dsl`等の対応、利用者由来messageの判定、列挙していないfieldの扱いはF219で判断する。現Rust/native実装は`source_dsl`、`location`、`audit_metadata`を消去し、Strictでは既存の`extensions`も除去する。この実装範囲を、そのまま新しい正準policyとして採用したとは扱わない。

**表示形式:** `Human`と`Compact`はmessageを再解析せず、公開fieldだけを使って表示する。`Json`は公開23 fieldの正準JSON表現を返す。native ABIの文字列射影の既定値とJson描画の差はF218、現MIRでの実行範囲はF215へ引き継ぐ。表示できた一部のfieldを、完全な公開JSONと同一視しない。

これらはpure操作である。診断値を加工・表示することと、diagnostic sinkへのemit、audit送信、log出力を行うことは別であり、後者を暗黙に実行しない。構築と発行の責務は[§8.4](#84-ピュア構築と発行責務の分離)で確認する。

<a id="4--伝播演算子"></a>

## 4. `try` による失敗の伝播

`try expr` は、`Option`または`Result`の成功値を取り出す式である。失敗なら、その位置を含む最内の関数またはlambdaから`None`または`Err(error)`を返す。内側のblockを抜けるだけではない。

| operandの型 | 成功時の`try`の値 | 失敗時に返す値 | 最内の関数・lambdaの戻り値 |
| --- | --- | --- | --- |
| `Option<T>` | `Some(value)`の`value: T` | `None` | `Option<U>` |
| `Result<T, E>` | `Ok(value)`の`value: T` | `Err(error)` | `Result<U, E>` |

成功値の型`T`と、関数全体の成功結果の型`U`は異なってもよい。`Result`のerror型`E`は暗黙変換しない。変換が必要なら、`map_err`などでoperandの失敗型を先に揃える。成功時に取り出した値を返却用containerへ包む処理は本体で行い、末尾の`try expr` だけで`Some(...)`や`Ok(...)`を返したことにはならない。

型制約と診断は[1.2 C.6.1](../../../spec/control/failure-and-cleanup.md#c61-の型制約)、早期脱出と後始末は[1.1 C.8](../../../spec/control/failure-and-cleanup.md#c8-伝播演算子-)を参照する。module直下など伝播先のboundaryがない位置、operand・container・error型の不一致はerrorであり、不正な伝播を含むTyped/MIR artifactを公開しない。内側のlambdaの制約を外側の関数へ移さない。

**効果:** `try`自体は新しい効果を加えない。operandの計算に効果がなければ`@pure`を保ち、効果があれば呼出し側にも同じ効果タグを要求する。監査やI/Oを`try`で包んでも、その効果は消えない。現frontendが`Some`等のconstructorを含むpure関数を拒否する差はF79で追跡し、新しい禁止規則にしない。

**対象の型:** 標準ライブラリで`Try`相当の内部インターフェイスを実装するのは`Result`と`Option`に限る。`Never`との組合せも、上表のcontainer条件に従う。`Result<Never, E>`は成功値を持たないResultであり、`Err(error)`を返す経路はあり得る。これは、戻り値が`Never`そのものである関数とは異なる。`Never`の意味は[§2.1](#21-型定義)で確認する。

### 4.1 簡易展開

次の2断片は、operandが`Result`である場合の概念的な対応を示す。1つ目は束縛を含み、2つ目はその右辺に対応する分岐だけを示している。`expr`の定義と外側の関数は省略しており、単独実行する完全例ではない。

```reml
let v = try expr
```

成功時は`value`を`v`へ束縛して後続へ進む。失敗時は最内の関数またはlambdaから`Err(error)`を返し、後続を実行しない。operandの`expr`は一度だけ評価する。

```reml
match expr with
  | Ok(value) -> value
  | Err(error) -> return Err(error)
```

`Option`では、同じ対応を`Some(value)`と`None -> return None`で読む。失敗時に予約済みの`defer`を実行する規則は[D.3](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)に従う。この簡易展開だけで、型検査・最内boundary・後始末の規則を置き換えない。

## 5. パターン補助と診断連携

`Result.match`と`Option.match`は、`|>`パイプの途中でvariantごとの処理を選ぶ。`ensure`系は条件が失敗したときに`Result`を作る。`tap_err`はその失敗を観測し、`map_err`は失敗値を変換する。各操作の署名・callback条件・効果は[§2.2](#22-基本操作)と[§2.3](#23-契約と遅延評価)に従う。

`tap_err`と`ensure`を併用して監査や診断整形を挟む場合も、`tap_err`は元のvariantと失敗値を返す。一方、`map_err`で`E`を`Diagnostic`へ変換した後の失敗型は`Diagnostic`になる。「観測の前後で型を保つ」ことと「上位境界へ渡す型を変換する」ことを分けて読む。

次の例は、読み込みに失敗したときだけ監査を挟み、その後に失敗値を診断へ変換する。`read_text`、`record_failure`、`to_diagnostic`は呼出し側が渡す関数である。`read_text`はアプリケーション側の読み込み処理、`record_failure`はイベント名と失敗値の記録、`to_diagnostic`は診断の構築を担当する。仮引数の名前から同名の標準APIや暗黙の監査送信を仮定しない。

```reml
use std.errors.diagnostic as Diag

fn load<E>(
  path: string,
  read_text: fn(string) -> Result<string, E>,
  record_failure: fn(string, E) -> (),
  to_diagnostic: fn(E) -> Diagnostic,
) -> Result<string, Diagnostic> =
  read_text(path)
    |> Result.tap_err(e => record_failure("io.read.failed", e))
    |> Result.map_err(to_diagnostic)
```

以下は、渡した処理が通常に戻る場合の対応である。

| 読み込みの結果 | callbackと返値 |
| --- | --- |
| `Ok(text)` | 2つのcallbackを呼ばず、`Ok(text)`を返す |
| `Err(error)` | `record_failure("io.read.failed", error)`を呼び、元の失敗を`to_diagnostic(error)`へ渡して`Err(diagnostic)`を返す |

`read_text`のI/Oや`record_failure`の監査送信に伴う効果は、呼出し側へ伝播する。診断値を作ることと実際に送信することの区別は[§8.4](#84-ピュア構築と発行責務の分離)に従う。上の関数定義は依存処理の実装と`main`を省略しており、実ファイルの読取りや実監査sinkへの送信を検証した完全例ではない。

標準のテキスト読取りの引数は[`std.io`](../io/reference.md)、診断の構築は[§3.1](#31-intodiagnostic-trait)/[§8](#8-stderrorsdiagnostic)で確認する。旧例の`read_text(path)`、`audit.log`、`Diagnostic::io_error`を、そのまま現在の公開APIの組合せとして使わない。新規例のimportには正準名`std.errors.*`を使う。

`panic`に依存せず、`Result`で失敗情報を集約し、終端操作や上位境界でまとめて報告することを推奨する。観測を入れるだけで失敗を成功へ変えたことにはならない。

## 6. Rust runtime 補助との対応

`reml_runtime`には、Remlの失敗制御やランタイム管理に対応するRust補助関数群がある。この節は、コンパイラや開発ツールなどのRust実装から使う入口を案内する。Reml利用者向けの`TaskScope`とstructured concurrencyの契約は[`std.concurrency` §9](../concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)で定める。

Rust側の低レベルなタスクスコープ操作は`reml_runtime::runtime::task_scope`から利用する。各関数はruntimeのFFIを呼ぶ補助層であり、Rust側ではスコープを`u64`のIDで参照する。この数値IDをRemlの公開`TaskScope`型そのものとして扱わない。

| Rust補助関数 | 役割 |
| --- | --- |
| `begin(origin: Option<&str>) -> u64` | スコープを開始し、そのIDを返す。作成したスコープがcurrentになる |
| `enter(scope_id: u64)` | 指定スコープをcurrentとして設定する |
| `snapshot(scope_id: u64) -> Option<TaskScopeSnapshot>` | 取得時点のtotal/completed/pendingを集計する。取得できなければ`None`を返す |
| `leave(scope_id: u64)` | 指定スコープから離脱する。スコープを終了する操作とは分ける |
| `end(scope_id: u64)` | スコープを終了し、cleanupを行う |

次はRust関数内に置く使用例である。子taskの起動は含めず、スコープの開始、明示的なenter、集計値の取得、leave、終了の順を示す。

```rust
use reml_runtime::runtime::task_scope;

let scope_id = task_scope::begin(Some("cli.session"));
task_scope::enter(scope_id);
let snapshot = task_scope::snapshot(scope_id);
task_scope::leave(scope_id);
task_scope::end(scope_id);
```

`snapshot`は呼出し時点の集計値を保持し、その後のtaskの変化を追跡する値ではない。並行利用の制御や、taskのjoin/cancel・後始末の詳細はruntime実装と上記の公開契約に従う。この短いRust例だけで、Reml側のStage/効果/取消しの契約まで検証したとは扱わない。

旧記述の`core_prelude::task_scope`は現在のRust公開パスへ同期した。Rust moduleの名前と、次節のReml旧namespaceの互換aliasは別に確認する。

## 8. `std.errors.diagnostic`

`std.errors.diagnostic`は、`Diagnostic`、`Severity`、`DiagnosticDomain`、builder、正規化補助の正本である。本章では、診断が保持する情報と、それを構築・加工するAPIの契約を定める。

完成した診断の表示・transport・observabilityは[`std.system`](../system/reference.md)の`std.system.diagnostics`で扱う。診断の値を作ることと、CLI・LSP・auditへ出力することは別の責務である。

runtime bridgeやhistorical oracleに残る`core.diagnostics.*` / `core.prelude.*`のcode・metadataは互換観測面として読む。これらを公開構造やbuilder契約の別の正本にしない。

### 8.1 `Diagnostic` 完全構造

公開`Diagnostic`のrecordは、次の23 fieldを持つ。これは公開型と補助型の宣言断片であり、CLI出力全体のJSONをそのまま宣言したものではない。recordの型、構築APIの既定値、JSON出力時に補う情報を分けて確認する。

```reml
type Diagnostic = {
  schema_version: string,
  id: Option<Uuid>,
  message: string,
  severity: Severity,
  severity_hint: Option<SeverityHint>,
  domain: Option<DiagnosticDomain>,
  source_dsl: Option<string>,
  code: Option<string>,
  codes: List<string>,
  primary: Span,
  location: Option<Location>,
  span_trace: List<TraceFrame>,
  secondary: List<SpanLabel>,
  notes: List<DiagnosticNote>,
  hints: List<Hint>,
  structured_hints: List<StructuredHint>,
  fixits: List<FixIt>,
  expected: Option<ExpectationSummary>,
  recoverability: Recoverability,
  extensions: Map<string, Json>,
  audit_metadata: Map<string, Json>,
  audit: AuditEnvelope,
  timestamp: Timestamp,
}

enum Severity = Error | Warning | Info | Hint
enum SeverityHint = Rollback | Retry | Ignore | Escalate

type SpanLabel = { span: Span, message: Option<string> }
type DiagnosticNote = { label: string, message: string, span: Option<Span> }
type StructuredHint = {
  id: string,
  title: string,
  kind: string,
  span: Option<Location>,
  payload: Option<Json>,
  actions: List<FixIt>,
}

enum FixIt =
  | Insert { span: Span, text: string }
  | Replace { span: Span, text: string }
  | Delete { span: Span }

type Location = {
  file: Path,
  line: int,
  column: int,
  end_line: int,
  end_column: int,
}

type TraceFrame = { label: Option<string>, span: Span }

pub type Hint = string

pub type Uuid = string

pub type ExpectedToken = {
  kind: string,
  label: string,
  token: string,
  hint: Option<string>,
}

pub type ExpectationSummary = {
  message: Option<string>,
  expected_tokens: List<ExpectedToken>,
}

pub enum Recoverability = Recoverable | Fatal
```

**23 fieldの読み方:** 情報の役割を次のように分ける。以下の表はfieldを省略するための別shapeではない。

| 情報 | field | 読み方 |
| --- | --- | --- |
| 識別と要約 | `schema_version`, `id`, `message` | 互換version、診断ID、人間向け要約を保持する |
| 分類と検索 | `severity`, `severity_hint`, `domain`, `source_dsl`, `code`, `codes` | 重要度、運用判断、責務領域、DSL生成元、主識別子と補助識別子を分ける |
| 位置と経路 | `primary`, `location`, `span_trace`, `secondary` | 主位置、表示用位置、経路、補助位置を保持する |
| 補足と修正 | `notes`, `hints`, `structured_hints`, `fixits`, `expected` | 人間向け補足と、修正・期待候補などの構造化情報を保持する |
| 検査の継続 | `recoverability` | 同じ入力内で検査を続けられるかを示す |
| 拡張・監査・時刻 | `extensions`, `audit_metadata`, `audit`, `timestamp` | ドメイン別payload、監査情報とenvelope、診断の時刻を保持する |

`Option`の`None`、空の`List`、空の`Map`は異なる値である。これらを返すfieldもrecordには存在する。構築時の未指定値の解決方法は、[§3.2](#32-from_error-と文字列互換入口)や[§8.3](#83-診断生成ヘルパ)など、各構築APIの契約で確認する。本節の型一覧だけから、全producer共通の既定値を追加しない。

**recordとJSON出力の層:** field数とwire上の必須propertyを同一視しない。

| 層 | 定義・責務 |
| --- | --- |
| Remlの公開record | 上記23 fieldとその型を保持する |
| JSONの診断payload | Schemaの`definitions.Diagnostic`に従う。23 fieldに対応するpropertyのほか、位置規約・source identityの5 propertyを定義する。wireで必須か、欠落またはnullを許すかはSchemaを確認する |
| CLI出力全体のenvelope | `command`, `phase`, `run_id`, `diagnostics`, `summary`, `exit_code`を持ち、`diagnostics`に診断payloadを格納する |

JSON field、必須envelope、位置表現の機械可読な正本は[`diagnostic.schema.json`](../../../compiler/frontend/schemas/diagnostic.schema.json)である。JSONの`position_encoding`、`line_base`、`column_base`、`end_exclusive`、`source`はserialization envelopeが補う情報であり、24番目以降のReml record fieldとして二重計上しない。

**wire versionと移行:** `schema_version`はCLI / LSP / audit JSONの互換識別子である。source identityと位置規約を必須化した正準wire versionは`4.0.0`とする。

| 対象 | 要件 |
| --- | --- |
| `4.0.0` writer | snake_caseの`end_line` / `end_column`を使い、`position_encoding = "utf8-byte"`、`line_base = 1`、`column_base = 1`、`end_exclusive = true`と、`source.path` / `source.sha256` / `source.version`を生成する |
| 移行入力のreader | `4.0.0-alpha`を受理してよい。stable writerがalphaを生成することは許さない |
| 旧keyを受け取るreader | 旧keyの受理は`3.x`互換readerに限定する |
| 移行adapterに新旧keyが同時にある場合 | 値が一致すればsnake_caseを採用し、不一致なら`diagnostic.schema.location_key_conflict`を報告する |

`Span`を含む`primary`、`SpanLabel`、`TraceFrame`、`FixIt`は、source identityを用いて1-based UTF-8 byteの半開区間へ射影する。compiler内部のbyte offsetを持つ`Span`と、wireの`PrimarySpan`や`Location`を同じlayoutとして扱わない。Schemaへの適合だけで、adapterのkey競合処理や、全consumerの位置変換まで検証したことにはならない。

**分類・補足・拡張の契約:** `severity`は公開面で共通の4値を使う。`severity_hint`はretry / rollbackなどの運用判断を補助し、`domain`は責務領域を示す。domainが未設定のときは発行元既定値を使ってよい。`code`が主識別子、`codes`は検索・互換向けの補助エイリアス列である。

`extensions`はparser / target / asyncなどのドメイン固有payloadを、拡張キーごとに保持する共有fieldである。

- `extensions["type.propagate"]`は`schema_version`と、利用可能な`operand`、`required_container`、`actual_return`、`required_error`、`actual_error`、`boundary`を保持する。note文字列を機械判定の正本にしない。
- `extensions["effects"]`はstage、realm、tag、provenance、capabilityを保持する。`effect.*`などのflattened keyは互換projectionとして併存できるが、新consumerはversioned objectを優先する。

`span_trace`、`notes`、`structured_hints`、`fixits`、`audit_metadata`は、CLI / LSP / AI / CIが同じ情報粒度で診断を扱うための標準fieldである。`Hint`は短い補足文を区別する`string`意味aliasであり、実行時carrierを追加しない。構造化した`StructuredHint`とは別型である。

`Uuid`はlowercase canonical textual UUIDを保持する`Str`意味aliasである。正準表記の文字列の生成は`new_uuid`が担当し、任意文字列からの検証なし暗黙変換は提供しない。旧説明の「妥当でない文字列を生成する」という誤記を、この正準生成へ同期した。型aliasの通常展開と値の妥当性を検証する境界の関係はF220で判断する。現catalog/frontendが任意の`Str`を受理することを、本節の妥当性要件の撤去へ読み替えない。

`ExpectationSummary`は表示済みmessageだけでなく、機械可読な`ExpectedToken`列を保持する。parser内部の候補集合を単一文字列へ不可逆に潰してはならない。`Recoverability.Recoverable`は同じ入力内で解析・検査を継続できること、`Recoverability.Fatal`は診断対象のartifactを公開できないことを表す。process全体の再試行可能性とは別契約である。

runtimeの`GuardDiagnostic`などのcompact構造は内部projectionであり、公開`Diagnostic`と同じ型identityや完全layoutを名乗らない。公開境界へ出す前に、欠落fieldを既定値とprovenance付きで補完する。公開recordを構築することと、wireに必要な情報を補って出力することも分ける。23 fieldを持つ値のJSONだけで、完全なCLI envelopeや位置射影の適合を保証しない。実装との対応はF218、秘匿化のfield範囲はF219へ引き継ぐ。

### 8.2 `DiagnosticDomain` と拡張語彙

`DiagnosticDomain`は、診断の責務領域を表す公開分類である。個々の失敗理由や候補の一覧は`extensions`へ保持し、messageの文面だけに埋め込まない。公開variantは次の14値である。

```reml
enum DiagnosticDomain =
  | Parser
  | Effect
  | Runtime
  | Time
  | Text
  | Template
  | Io
  | Path
  | Net
  | Config
  | Data
  | Type
  | Target
  | Bridge
```

`Diagnostic.extensions["effects"]`は、stage、capability、contract mismatchなどの効果関連情報を保持する。trait契約の公開診断では、既存の自由形式`extensions`との互換性を保ちながら、次のversioned keyを正準projectionとして使う。

| key | 保持する情報 |
| --- | --- |
| `trait_requirement` | `schema_version`、`trait_module`、`trait_name`、`trait_arguments`、`target` |
| `trait_candidates` | 完全なimpl identityの配列。missingの場合も空配列を保持する |
| `trait_cause` | `missing_witness`、`ambiguous_witness`、`free_type_variables`、`requirement_cycle`などの安定cause key |

rendererやLSPはmessage・notesを再解析せず、これらのkeyから候補表示や修正行動を組み立てる。未知の`schema_version`や未知causeを、既知causeへ勝手に丸めてはならない。その場合は汎用diagnosticとして安全に表示する。

拡張キーは`domain`と矛盾してはならず、共通builderを通じて付与する。domainによる責務分類、versioned objectによる機械判定、人間向けの説明文を分けて読む。fieldの役割とwireへの射影は[§8.1](#81-diagnostic-完全構造)に従う。

### 8.3 診断生成ヘルパ

診断の構築、構築後の情報追加、確定、送出を別の段階として扱う。次は正準free functionとmember-call表記を示すAPI宣言断片であり、単独実行する使用例ではない。

```reml
@pure
fn builder(message: string) -> DiagnosticBuilder

@pure
fn with_code(builder: DiagnosticBuilder, code: string) -> DiagnosticBuilder

@pure
fn with_domain(builder: DiagnosticBuilder, domain: DiagnosticDomain) -> DiagnosticBuilder

@pure
fn with_severity(builder: DiagnosticBuilder, severity: Severity) -> DiagnosticBuilder

@pure
fn with_span(builder: DiagnosticBuilder, span: Span) -> DiagnosticBuilder

@pure
fn add_hint(builder: DiagnosticBuilder, hint: Hint) -> DiagnosticBuilder

@pure
fn attach_audit(builder: DiagnosticBuilder, audit: AuditEnvelope) -> DiagnosticBuilder

@pure
fn finish(builder: DiagnosticBuilder) -> Diagnostic

@pure
fn hint_text(text: string) -> Hint

@runtime
fn new_uuid() -> Uuid

@io
fn emit(diagnostic: Diagnostic) -> ()

type DiagnosticBuilder = {
  with_span: Fn(Span) -> DiagnosticBuilder,
  with_severity: Fn(Severity) -> DiagnosticBuilder,
  with_domain: Fn(DiagnosticDomain) -> DiagnosticBuilder,
  with_code: Fn(string) -> DiagnosticBuilder,
  add_hint: Fn(Hint) -> DiagnosticBuilder,
  attach_audit: Fn(AuditEnvelope) -> DiagnosticBuilder,
  finish: Fn() -> Diagnostic,
}
```

正準の入口は`std.errors.diagnostic.builder(message)`である。旧記法`diagnostic(message)`は説明上の互換名であり、独立した別APIとして増やさず、新規コードの正準pathにしない。[§1](#1-モジュール構成と-import-規則)のdeep namespaceの案内も確認する。

**操作の役割と効果:** 診断値を構築することと、sinkへ出すことを分ける。

| 操作 | 効果 | 所有・責務 |
| --- | --- | --- |
| `builder` | pure | 新しい一意所有のbuilderを作る。送出しない |
| `with_code`, `with_domain`, `with_severity`, `with_span`, `add_hint`, `attach_audit` | pure | 入力builder ownerを消費し、設定した状態を持つ唯一のbuilder ownerを返す |
| `finish` | pure | builder ownerを消費し、owned `Diagnostic`へ移す。診断を確定するが送出しない |
| `hint_text` | pure | `string`からString-backed `Hint`へのidentity constructor。入力の文字列を変えない |
| `new_uuid` | runtime | runtime providerからlowercase canonical UUIDを生成する |
| `emit` | io | 完成済みの公開`Diagnostic`を借用してsinkへ送る。builder状態を再解釈しない |

このhelper群で完成済み診断をsinkへ送るのは`emit`である。`attach_audit`はbuilderに監査envelopeを結び付ける操作であり、実際の監査送信はaudit facadeやruntime sinkが担う。純粋構築と発行の責務は[§8.4](#84-ピュア構築と発行責務の分離)に従う。

`attach_audit`は借用した監査envelopeの内容を保持し、`finish`で確定する公開診断の `audit` に引き継ぐ。`change_set`では `None`、`Some(Json.null())`、空のオブジェクトを区別し、入れ子のJSONと拡張メタデータを保持する。送出側は確定済みの `audit` を読み取る。 [監査envelopeの構造](../system/reference.md#6-stdsystemaudit-auditenvelope)

**builderの所有と確定:** `DiagnosticBuilder`はcopy不能な一意所有値である。上のrecord風の宣言はmember-call表記の操作面を示し、自由に複製できる通常のrecordを宣言するものではない。正準free functionと対応するmember-callは同じschemeへ接続する。`with_domain`の公開境界は[§8.3.1](#831-p30-advanced-public-with_domain-境界)で確認する。

setterの呼出し後に使えるのは、返されたbuilder ownerである。providerが同じraw handleを再利用しても、呼出し前のownerを別値として保持・再利用できることにはならない。引数のSpan・Hint・AuditEnvelopeなどの借用と、builder ownerの移譲も分ける。

未指定値は実装で定義した既定値へ解決する。`finish`は一度だけ診断値を確定し、builderをowned `Diagnostic`へ移す。未finishのbuilderも通常のscope退出で解放される。finish後のbuilder利用と二重finishは、型検査またはversioned runtime handle検査で拒否し、raw pointerのuse-after-freeへ進ませない。

**共通モデルへの射影:** builderは、`GuardDiagnostic`、parse由来診断、collections由来診断を同じ公開構造へ寄せる。`with_span`、`with_severity`、`with_domain`、`with_code`は、各サブシステムが下位診断を公開面へ射影する最小構成である。`finish`で得る公開23 fieldの値と、内部のcompact projectionを同一視しない。

**実装との照合:** 一意所有の検査がimport aliasの綴りで変わる差と、MIRでsetter前のownerを再利用できる差はF221、MIRのfinish結果と公開shapeの差はF222で追跡する。`hint_text`がMIRで空・空白の入力を拒否する差はF223に残し、新しい入力条件にしない。engineごとの利用可能範囲と、型受理・実行・checked pilot ABIの証拠はF215に従って分ける。

#### 8.3.1 P30 advanced public `with_domain` 境界

`std.errors.diagnostic.with_domain`は、深い名前空間から明示importして使う公開APIである。Preludeや浅い`std.errors`直下へ再exportしない。正準free functionの型は`fn(DiagnosticBuilder, DiagnosticDomain) -> DiagnosticBuilder`であり、`DiagnosticBuilder.with_domain(domain)`というmember-call表記も同じ型の操作へ解決する。

第一引数のbuilder ownerを消費し、domainを設定した唯一のbuilder ownerを返す。呼出し前のownerの再利用、finish後の利用、二重finishは許可しない。同じraw handleを返す実装でも、この所有権の規則は変わらない。操作自体はpureであり、診断の設定だけを行う。`emit`やaudit sinkへの送出は行わない。所有と効果の共通規則は[§8.3](#83-診断生成ヘルパ)に従う。

**P30の記録と後続の実装:** P30で確認したのは公開importの境界であり、当時のprovider未接続という注記を、現在も全経路がunsupportedであるという意味には読まない。[後続のP50判断](decisions/p50-errors-portable-std-test-only-002-first-judgment.md)では、完全署名・pure効果・owner移譲を同期し、Darwin arm64のAOT検証と未監査targetを区別している。現行のLLVM loweringとnative runtimeには正準versioned ABIへの接続がある。

**利用可否を確認する範囲:** 型検査の受理やRust内部methodの存在だけでは、公開Remlコードの実行対応を証明できない。MIRでの成功・失敗・lifecycleの証拠、native ABIの検証、過去のDarwin AOT検証は、それぞれの経路と時点に限って読む。他のengineやtargetへの保証に広げず、availabilityの同期はF215で追跡する。現在確認しているownerとMIR公開shapeの差は、§8.3末尾の実装注記を参照する。

### 8.4 ピュア構築と発行責務の分離

診断を作ることと、作った診断を外へ出すことを分ける。`builder`、setter、`finish`はpure操作であり、`@pure`の処理でも診断値を構築・確定できる。`finish`が返すのは完成済みの`Diagnostic`であり、この時点で出力・収集・LSP送信・監査送信は行わない。

発行は`emit`などの効果を持つ層が担う。`std.errors.diagnostic.emit`は完成済みの診断を借用し、io効果を伴ってsinkへ送る。`attach_audit`で監査情報を付けることも、その情報をaudit sinkへ送ることとは別である。CLI/LSPへの写像と監査sinkの契約は[std.system §4 `std.system.diagnostics`](../system/reference.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)と[同章§8 監査の送出・失敗方針](../system/reference.md#8-stdsystemaudit-auditerror-と-auditpolicy)を参照する。

`tap_diag`や`tap_err`でパイプライン中に診断の観測・収集を挟む場合も、診断値の構築と実際の送出を区別する。特に`tap_err`の効果はcallbackに従い、名前だけを理由に送出効果が付くわけではない。元の値を保持する契約は[§2.3](#23-契約と遅延評価)と[§8.5](#85-result--option-連携)に従う。

Parse / Async / IO / Netなどの章は、診断値の構築を本章の共通モデルに揃え、具体的な送出方法を各実行環境の章で定める。transportが異なっても、完成済み診断の構造化情報を欠落させてはならない。実装で情報が失われる場合は共通モデルを縮めず、仕様との同期課題として扱う。

versioned native ABIの`emit`で、設定済みのdomain・severityがsink側の固定値へ置き換わる差はF224で追跡する。この局所的な実測は、CLI/LSPや実監査sinkまでの送出を検証したものではない。

### 8.5 `Result` / `Option` 連携

失敗値を公開診断へ変換する操作と、値を保ちながら補助診断を観測する操作を分ける。次はhelperの宣言断片であり、単独実行する使用例ではない。

```reml
fn expect_ok<T, E>(
  value: Result<T, E>,
  build: Fn(E) -> Diagnostic
) -> Result<T, Diagnostic>

fn tap_diag<T>(
  value: T,
  build: Fn(T) -> Option<Diagnostic>
) -> T
```

| helper | 値と診断の関係 | 返値 |
| --- | --- | --- |
| `expect_ok` | 成功側の`T`を保ち、失敗側の`E`を`build`で`Diagnostic`へ変換する | `Result<T, Diagnostic>` |
| `tap_diag` | 元の`T`を保ち、`build`による補助診断の観測を挟む。警告や補足診断を差し込むために使う | 元の`T` |

`expect_ok`は、`Result.match`による分岐と診断変換をまとめる境界である。返値も`Result`なので、呼出し側は変換後の成功・失敗を扱う。`tap_diag`は値を変換せずに返すが、`build`が返す`Some(Diagnostic)`の送出先、`None`の扱い、callbackの評価回数と発行効果の詳細は、この宣言だけでは確定しない。F226で定義を追補し、暗黙のsinkやpure保証をここで追加しない。

`Option<T>`の欠損を診断へ昇格する場合は、`match`で`Some`と`None`を分ける。`None`側で`std.errors.diagnostic.builder`と`finish`を使って診断値を作り、その境界では欠損を異常として扱うことを明示する。構築と実際の送出の区別は[§8.4](#84-ピュア構築と発行責務の分離)、callbackに伴う効果の扱いは[§2.3](#23-契約と遅延評価)に従う。

**実装との照合:** 本節のhelperと次節のParse変換について、仕様の宣言と公開Remlの入口・正準catalogの差をF225で追跡する。明示的な`match`の実行確認を、宣言したhelperの実装確認へ広げない。

### 8.6 Parse 連携と diagnostics 正規化

`ParseError`を、本章の共通`Diagnostic`へ変換する境界を定める。解析と回復の意味論は[std.parse §15 `std.parse.recovery`](../parse/reference.md#15-stdparserecovery)、公開診断の構造と失敗の表現は`std.errors.diagnostic`を正本とする。次は変換オプションと関数のAPI宣言断片である。

```reml
type ParseDiagnosticOptions = {
  severity: Option<Severity>,
  domain: Option<DiagnosticDomain>,
  code: Option<string>,
  locale: Option<Locale>,
  audit: Option<AuditEnvelope>,
  input_name: Option<string>,
  attach_span_trace: bool,
}

fn parse_error_defaults() -> ParseDiagnosticOptions
fn from_parse_error(err: ParseError, opts: ParseDiagnosticOptions) -> Diagnostic
fn from_parse_errors(errs: List<ParseError>, opts: ParseDiagnosticOptions) -> List<Diagnostic>
```

`ParseDiagnosticOptions`は、parse由来の失敗を公開診断へ正規化するための共有設定である。各fieldの役割を次のように読む。

| field | 指定する情報・動作 |
| --- | --- |
| `severity`, `domain`, `code` | 診断の重大度、責務領域、識別コード |
| `locale`, `input_name` | 表示ロケールと解析対象の入力名 |
| `audit` | 診断に結び付ける監査情報 |
| `attach_span_trace` | `true`の場合、rule stackやcommitted境界を`span_trace`へ転写してよい。転写自体は必須ではない |

既定設定の入口は`parse_error_defaults()`であり、domainの既定は`Parser`である。recoverabilityの既定値と`extensions["recover"]`の最小転写規約も、このプリセットの対象とする。Parser固有の監査キーと拡張情報は[§8.11](#811-parser-プリセット)で確認する。

`from_parse_error`は`Parse.fail`由来の単一失敗を1件の`Diagnostic`へ、`from_parse_errors`は回復処理で収集した複数失敗を`List<Diagnostic>`へ変換する。`Parse.recover`が`FixIt`、notes、`extensions["recover"]`を生成した場合は、公開面の`Diagnostic.fixits`、`notes`、`structured_hints`へ情報を寄せる。回復actionやsource位置などの入力側の契約は[std.parse §15.4](../parse/reference.md#154-構造化診断契約)も参照する。

**定義を補う境界:** `Option` fieldが`None`の場合の扱い、元の`ParseError`との優先順位、`Locale`の正準identity、recoverabilityの具体的な既定値と回復情報のfield間対応は、F227で照合・判断する。宣言に専用fieldのない既定値や転写規約を、利用者がrecordへ追加するという意味にはしない。

**実装との照合:** 現在のRust内部変換は、オプション引数のない`from_parse_error(&ParseError)`とslice版である。公開Remlの2引数宣言との接続はF225に残す。内部変換が保持する情報と、typedな回復情報からの転写が不足する範囲はF228で追跡し、内部変換の既定値を公開契約の未決定部分へそのまま採用しない。

### 8.7 `std.system.diagnostics` への橋渡し: エラーコードカタログ

エラーコードカタログは、parser、runtime、async、platformなどのコード体系を、説明文やドキュメントへの導線とともに公開するregistryである。診断値の意味と、カタログの管理を次のように分担する。

| 担当 | 責務 |
| --- | --- |
| `std.errors.diagnostic` | `Diagnostic.code`と`domain`の意味、カタログなしでも構築できる共通診断モデル |
| `std.system.diagnostics` | 名前付きカタログの登録・解決と、コード説明・ドキュメントへの導線 |
| CLI / LSP / docs生成 | カタログを解決し、表示に必要な説明や参照先を得る |

次の宣言はregistry側の操作を示す。カタログ名で`DiagnosticCatalog`を選び、その中のコード文字列から`DiagnosticTemplate`を引く。

```reml
type DiagnosticCatalog = Map<string, DiagnosticTemplate>

type DiagnosticTemplate = {
  default_message: string,
  default_severity: Severity,
  default_domain: DiagnosticDomain,
  docs_url: Option<Url>,
}

fn register_catalog(name: string, catalog: DiagnosticCatalog) -> ()
fn resolve_catalog(name: string, code: string) -> Option<DiagnosticTemplate>
```

`register_catalog`は名前とカタログを登録する入口、`resolve_catalog`は名前とコードからテンプレートを解決する入口である。`Diagnostic.code`が設定され、対応するテンプレートが存在する場合は、`default_message`、`default_severity`、`docs_url`を補完してよい。補完は許可であり、すべての診断で自動適用するという義務ではない。

カタログやコードを解決できない場合も、`Diagnostic`自体は構築可能でなければならない。コード説明を得られることを、診断値の構築条件にしない。表示・transportの共通契約は[`std.system`](../system/reference.md)、構築と発行の区別は[§8.4](#84-ピュア構築と発行責務の分離)に従う。

**補完条件の追補:** 明示設定された値と既定値の優先順位、`default_domain`を適用する条件、`docs_url`の格納先、同名カタログの再登録と効果の扱いは、F229で照合・判断する。現在のRust側で`Error`や`Runtime`を上書きする挙動を、そのまま公開契約へ採用しない。

**実装との照合:** Rust側のregistry・builder補完と、公開Remlの登録・解決APIや型の接続は別に確認する。公開入口・型の差はF225で追跡する。

### 8.8 Prelude ガード診断

本節は、Prelude/runtimeがガード情報を付けて診断化する失敗を扱う。[§2.2](#22-基本操作)のgenericな`ensure<E>`と`ensure_not_null<T, E>`は、呼出し側が渡した失敗値`E`を返す。任意の`E`が自動的に`GuardDiagnostic`になるという規則ではない。

| 面 | 名前・型 | 役割 |
| --- | --- | --- |
| 公開入口 | `std.errors.ensure`, `std.errors.ensure_not_null` | ガード操作をimportする正本。失敗値と遅延評価は§2.2・§2.3に従う |
| 下位の診断 | `prelude::ensure::GuardDiagnostic` | runtime内部でガードの失敗情報を保持する |
| 公開診断 | 本章の`Diagnostic` | 診断として公開する際の共通モデル。下位診断をこの構造へ正規化する |
| 互換観測コード | `core.prelude.ensure_failed` | runtime oracleやhistorical reportとの整合のために保持するコード |

公開面での責務は`std.errors`のガード失敗として扱う。互換観測コードの綴りと、利用者がimportする名前を分けて読む。ガードに付ける拡張情報の操作面は次の宣言で示す。

```reml
type PreludeGuardExtension = {
  kind: PreludeGuardKind,
  trigger: string,
  pointer_class: Option<string>,
  stage: Option<string>,
  module_path: Option<string>,
}

enum PreludeGuardKind = Ensure | EnsureNotNull
```

| field | 保持する情報 |
| --- | --- |
| `kind` | `Ensure`と`EnsureNotNull`を区別する種別 |
| `trigger` | 失敗条件の短い識別子。UI / auditで安定表示できる`snake_case`を用いる |
| `pointer_class` | nullability境界やFFI pointer classの補足。非pointer系ガードでは`None`でよい |
| `stage`, `module_path` | capability stageや導入元モジュールを追跡する情報 |

監査metadataへの転写と未指定時のキー保持は[§8.9](#89-監査キー規約)に従う。公開型・入口の接続はF225で確認する。

**実装との照合:** 現在のRust変換で確認した観測コードは`prelude.ensure_failed`、拡張キーと監査キーの接頭辞は`prelude.guard`である。既存の`core.prelude.*`規約との同期・互換方針はF230で追跡する。内部の`GuardDiagnostic`から公開`Diagnostic`への局所変換を、全engine・CLI/LSP・監査sinkの検証へ広げない。

### 8.9 監査キー規約

[§8.8](#88-prelude-ガード診断)のPreludeガード診断は、`Diagnostic.audit_metadata`に次の5キーを必ず残す。キーを保持する義務と、その値に`null`を許す条件を分ける。

| 監査キー | 元のガード情報 | 値の扱い |
| --- | --- | --- |
| `core.prelude.guard.kind` | `kind` | ガードの種別を記録する |
| `core.prelude.guard.trigger` | `trigger` | 失敗条件の識別子を記録する |
| `core.prelude.guard.pointer_class` | `pointer_class` | 未設定なら、キーを残して値を`null`にする |
| `core.prelude.guard.stage` | `stage` | 未設定なら、キーを残して値を`null`にする |
| `core.prelude.guard.module` | `module_path` | 未設定なら、キーを残して値を`null`にする |

`pointer_class`、`stage`、`module`が未設定でも、キー自体を省略してはならない。値を`null`にして監査スキーマの列を安定させる。これは個々のキーの値に対する規則であり、`audit_metadata`全体を`null`にする規則ではない。

`ensure_not_null`による境界失敗も、`std.interop` / `std.platform`側のnullability監査キーと区別できるよう、互換観測キーの`core.prelude.*`名前空間を維持する。現行Rustの`prelude.guard.*`との差と、既存consumerとの同期はF230で追跡する。

### 8.10 ドメイン別診断プリセット

ドメイン別診断プリセットは、各章が本章のbuilderと共通metadata語彙を利用するための最小規約である。各章で別の`Diagnostic`構造を再定義せず、共通モデルの次の4面を一貫させる。

| 面 | 一貫させる情報 |
| --- | --- |
| `Diagnostic.domain` | 診断が属する責務領域 |
| `Diagnostic.code` | 設定した診断コードが表す失敗 |
| `audit_metadata` | 監査・検索・相関に使う情報 |
| `extensions[...]` | CLI / LSPなどが使う構造化情報 |

正準プリセットとして`Parser`、`Effect`、`Net`、`Type`を固定する。この4値を`DiagnosticDomain`の全種類と混同しない。domainの全variantは[§8.2](#82-diagnosticdomain-と拡張語彙)、`Bridge`との関係は[§8.13](#813-type--bridge-プリセット)、`Target` / `Runtime`の境界規則は[§8.15](#815-target--runtime-境界)を参照する。

UI向けの表示テンプレートや詳細サンプルはguides / toolingで扱い、仕様本体では共通構造と情報の整合を定める。構築した診断の発行は[§8.4](#84-ピュア構築と発行責務の分離)の責務分担に従う。

### 8.11 `Parser` プリセット

`Parser`プリセットの入口は`parse_error_defaults()`であり、[§8.6](#86-parse-連携と-diagnostics-正規化)のParse変換と組み合わせて使う。このプリセットで公開する診断には、次の7キーを最低限の監査情報として保証する。

| 情報のまとまり | 監査キー |
| --- | --- |
| 解析対象とcontext | `parse.input_name`, `parse.context_path` |
| 期待する入力の概要 | `parse.expected_overview` |
| commitと消費の情報 | `parse.committed`, `parse.far_consumed` |
| 補助診断の情報 | `parse.hint_count`, `parse.secondaries` |

同じ情報を`Diagnostic.extensions["parse"]`にも複写し、CLI / LSP / auditが同じ粒度で解析失敗を扱えるようにする。監査側と構造化拡張側のどちらかだけを更新して、情報を食い違わせてはならない。

7キーの値の型、情報を取得できない場合の表現、`extensions["parse"]`内のキー名と対応付けは、既定値・優先順位とともにF227で照合・判断する。§8.9のガード固有のnull規則を、Parserの7キーへ一律に広げない。

OpBuilder DSLやrecover系の補助情報は、このプリセットの派生形として扱う。解析・回復の詳細は[`std.parse`](../parse/reference.md)を正本とする。公開入口の接続はF225、Rust内部変換と回復情報の転写差はF228で追跡する。

### 8.12 `Effect` プリセット

Stage、capability、residual effectの差分を報告する診断は、`Effect`ドメインの正準プリセットを使う。差分の意味とhandlerの規則は[効果と CapabilityのStage/Capability契約](../../../spec/control/effects.md#stage_and_capability_consistency)と[効果行・合成順序の規則](../../../spec/control/effects.md#effect_line_ordering)に従い、本節では公開診断に残す情報を定める。

| 必須metadata | 保持する情報 |
| --- | --- |
| `effect.stage.required`, `effect.stage.actual` | 要求されたStageと実際のStage |
| `effect.capability` | 差分の対象となるcapability |
| `effect.residual.diff` | residual effectの差分 |

iterator辞書由来の違反では、これらに`effect.stage.iterator.*`を追加する。正準コードは`effects.contract.stage_mismatch`、`effects.contract.reordered`、`effects.type_row.integration_blocked`である。共通プリセットの4面の整合は[§8.10](#810-ドメイン別診断プリセット)に従う。

**実装との照合:** 選定したfrontendのStage診断ではStage/capabilityの3キーを確認したが、`effect.residual.diff`は出力されていない。既存の必須語彙、該当しない情報の表現、iterator情報との対応をF231で照合する。現在の出力に合わせて必須キーを省略する規則へ変更しない。

### 8.13 `Type` / `Bridge` プリセット

FFIや境界契約の違反は、`Type`または`Bridge`ドメインを使う。公開診断には、次の8キーを最低限の監査情報として保持する。

| 監査キー | 保持する情報 |
| --- | --- |
| `bridge.status` | 境界契約の状態 |
| `bridge.target`, `bridge.arch`, `bridge.platform` | 対象target・architecture・platform |
| `bridge.abi`, `bridge.expected_abi` | 実際のABIと期待されるABI |
| `bridge.ownership` | 境界で扱う所有権 |
| `bridge.extern_symbol` | 外部symbolの情報 |

正準コードは`ffi.contract.symbol_missing`、`ffi.contract.ownership_mismatch`、`ffi.contract.unsupported_abi`である。低レベルABIの詳細は[std.interop §2.7 `std.interop`](../interop/reference.md#27-abi-とデータレイアウト境界)に従う。実行時のbridge取得失敗などとの責務の違いは[§8.15](#815-target--runtime-境界)で確認する。

**実装との照合:** frontendの選定したsymbol欠落・ABI不一致の診断では、この8監査キーが出力されていない。runtime FFIの監査側に同じ語彙を付与する実装があることと、公開診断への転写が揃うことを分けてF232で追跡する。静的診断で取得できない情報の表現も、ここで新たにnullや仮の文字列へ固定しない。

### 8.14 `Net` プリセット

`std.net`由来の診断は、`Diagnostic.domain = Net`を既定とする。HTTP、送受信、接続・待受けなどの操作に応じた該当項目を、監査metadataと共有する。

| キー | 情報のまとまり |
| --- | --- |
| `net.url`, `net.method`, `net.status` | 対象URLとHTTPのmethod・status |
| `net.request_bytes`, `net.response_bytes` | 送受信のbyte数 |
| `net.elapsed_ms` | 経過時間 |
| `net.peer`, `net.listen_port` | 通信相手と待受けport |

正準コードは次のとおりである。

| 対象 | コード |
| --- | --- |
| HTTP | `net.http.timeout`, `net.http.connection_failed` |
| TCP | `net.tcp.connect_refused`, `net.tcp.timeout` |
| DNS | `net.dns.failure` |
| URL | `net.url.invalid_scheme` |

必須metadataが欠落した場合は、`net.audit.missing_metadata`をwarningとして追加し、ネットワーク実装ごとの差を診断に残す。どの項目が該当するかは[std.net §10の監査契約](../net/reference.md#10-監査ログと診断キー)に従う。nullを保持したキーとキー自体の欠落、検出・集計・CI判定の扱いは[監査metricsガイド](../../../docs/guides/tooling/audit-metrics.md#net-監査メタデータ欠落の運用)を参照する。

**検証範囲:** 監査metadataの構築と欠落warningの生成を確認することと、完成済み`Diagnostic`への射影、実際の通信、sinkへの送出を確認することは別である。これらの責務は[§8.4](#84-ピュア構築と発行責務の分離)に従って分ける。

### 8.15 `Target` / `Runtime` 境界

ターゲット整合性そのものの失敗と、runtime境界の取得・検証で起こる失敗を分ける。既定のdomainは、失敗の責務に応じて次のように読む。

| 責務 | 既定・位置付け |
| --- | --- |
| portability、build/profileなどターゲット整合性の失敗 | `DiagnosticDomain.Target`を既定とする |
| runtime境界の取得失敗、Stage不一致、checklist不足 | `DiagnosticDomain.Runtime`を既定とし、capability registryとruntime facadeが扱う |
| C / FFI / ABIのような静的bridge契約違反 | `DiagnosticDomain.Bridge`を補助domainとして予約する。runtime bridge失敗の既定には使わない |

Target側の正準コードは`target.profile.missing`、`target.abi.mismatch`、`target.config.mismatch`、`target.capability.unknown`、`target.config.unsupported_value`である。

Runtime側の正準コードは`bridge.contract.violation`、`bridge.stage.experimental`、`bridge.stage.backpressure`、`bridge.target.mismatch`、`bridge.audit.missing_event`、`bridge.diff.invalid`である。ここに挙げた`bridge.*`コードは、runtime境界の失敗を`Runtime`へ分類するためのコードである。

bridge固有のtarget profile照合と、その結果を診断へ渡す責務は[std.system §30.1](../system/reference.md#301-bridge-と-target-の責務境界)に従う。FFI契約の情報は[§8.13](#813-type--bridge-プリセット)、TargetとRuntime Bridgeの拡張情報は次の2節で確認する。

### 8.16 `Target` 拡張の最小フィールド

`Diagnostic.extensions["target"]`には、次のfieldを保持してよい。この一覧は、保持を許す情報の語彙を示す。

| field | 保持する情報 |
| --- | --- |
| `profile_id` | 対象のprofile識別子 |
| `requested`, `detected` | 要求されたtargetと検出したtargetの情報 |
| `capability` | 関連するcapability |
| `runtime_revision` | 関連するruntime revision |

`AuditEnvelope.metadata["target"]`も同一語彙を用い、CLI / LSP / CIがターゲット差分を再構成できるようにする。値の型、取得できない情報の表現、producerごとの構造からの対応付けはF233で照合する。ここで、すべての診断に5fieldを必須とする規則や、共通のnull表現を追加しない。

`target_failures`の集計とターゲット行列の運用はguides / CI戦略で扱い、本章では診断と監査が共有する情報を定める。

### 8.17 `Runtime Bridge` 拡張の最小フィールド

`Diagnostic.extensions["bridge"]`には、次のfieldを保持してよい。転写元のruntime側正規化データは、[std.system §30.2の`BridgeDiagnosticInfo`](../system/reference.md#302-bridge-診断へ供給する最小情報)で定める。

| field | 保持する情報 |
| --- | --- |
| `id` | bridge識別子 |
| `stage_required`, `stage_actual` | 要求されたStageと実際のStage |
| `target_requested`, `target_detected` | 要求されたtarget profileと検出したprofile |
| `manifest_path` | 関連するmanifestのpath |
| `checklist_missing` | 不足したchecklist項目 |

監査側では、次の`AuditEnvelope.metadata`のキーをruntime bridge系診断の正準語彙として使う。

| キー | 情報のまとまり |
| --- | --- |
| `bridge.id` | bridge識別子 |
| `bridge.capability` | 関連するcapability |
| `bridge.stage` | bridgeのStage情報 |
| `bridge.stream.signal` | streamに関するsignal情報 |

診断用の7field、正規化データ、監査キーへの対応と供給元はF233で追跡する。Rust側の正規化・metadata helperの動作確認を、完成済み`Diagnostic`や監査sinkへの転写の確認へ広げない。

bridgeの取得・検証・再読込フローは[std.system §30 `std.system.runtime`](../system/reference.md#30-stdsystemruntime-runtime-bridge)を正本とする。本章の責務は、そこで得た情報を診断へ射影することである。

### 8.18 `AsyncError` と診断統合の境界

`std.concurrency`が返す`AsyncError`は、非同期実行側で収集し、本章の共通`Diagnostic`へ正規化する。非同期処理の失敗を保持することと、CLI / LSPなどの公開面へ診断を出すことを分けて読む。

`AsyncError`の型と原因列は[std.concurrency §12](../concurrency/reference.md#12-stdconcurrencytask-asyncerror-契約)、task scope・supervisor・schedulerなどの実行モデルは同章を正本とする。本章は、診断の共通構造、拡張情報、正準コードと共有metadataへの射影を定める。[std.concurrency §16](../concurrency/reference.md#16-stdconcurrencytask-asyncerror-の診断統合)で定める`std.system`側の射影責務と併せて確認する。

診断値の構築と実際の発行の区別は[§8.4](#84-ピュア構築と発行責務の分離)、CLI / LSPへの写像は[std.system §4](../system/reference.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)に従う。本節で非同期処理の実行・取消し・再起動の規則を追加しない。

### 8.19 `AsyncDiagnosticExtension`

非同期固有の情報は、次の共有拡張へ保持する。これは型の宣言断片であり、単独実行する使用例ではない。`AsyncErrorKind`、`AsyncErrorOrigin`、`AsyncErrorLink`の定義は[std.concurrency §12](../concurrency/reference.md#12-stdconcurrencytask-asyncerror-契約)に従う。

```reml
type AsyncDiagnosticExtension = {
  kind: AsyncErrorKind,
  origin: AsyncErrorOrigin,
  metadata: Map<string, Json>,
  cause_chain: List<AsyncErrorLink>,
}
```

| field | 保持する情報 |
| --- | --- |
| `kind` | 非同期エラーの種別 |
| `origin` | task、scheduler、capabilityなどの発生源 |
| `metadata` | 非同期処理に固有の構造化情報 |
| `cause_chain` | `AsyncErrorLink`による原因連鎖 |

`Diagnostic.domain`が未設定の場合は`Runtime`を既定とする。`code`は原則として`async.error.<kind>`を使う。ただし、timeoutの正準コードは`async.timeout`であり、旧`async.error.timeout`は互換エイリアスとして扱う。supervisorの正準コードは次節で定める。

`Diagnostic.extensions["async"]`にはこの拡張を格納し、`AuditEnvelope.metadata["async.cause_chain"]`には同一の原因連鎖をJSON化して保持する。原因をmessageの文面だけへ潰さず、診断と監査の構造化情報として対応付ける。

**定義・実装を照合する境界:** `AsyncError`本体の`cause`から`cause_chain`への転写、拡張の`origin`の取得元、監査ポリシーによる原因列の省略と「同一」の適用範囲をF234で照合する。Rustの失敗値が情報を保持することと、公開`Diagnostic`・監査への射影が実装されていることは別に検証する。

### 8.20 timeout / supervisor の正準キー

timeout診断では、次の5キーを診断と監査の共有metadataとする。`waited`、`limit`、`origin`の必須情報と時計設定との関係は[std.concurrency §16.1](../concurrency/reference.md#161-timeout-metadata)に従う。

| key | 対応する情報 |
| --- | --- |
| `async.timeout.waited` | 待機に要した時間 |
| `async.timeout.limit` | timeoutの時間上限 |
| `time.clock.mode`, `time.clock.profile` | 使用する時計のmodeとprofile |
| `task.scope_id` | 関連するtask scopeの識別子 |

supervisor系診断では、次の5キーを共有metadataとする。supervisorの実行モデルと診断拡張は[std.concurrency §16.2](../concurrency/reference.md#162-supervisor-診断拡張)を参照する。

| key | 対応する情報 |
| --- | --- |
| `async.supervisor.id`, `async.supervisor.name` | supervisorの識別子と名前 |
| `async.supervisor.actor` | 関連するactor |
| `async.supervisor.restart_count`, `async.supervisor.strategy` | 再起動回数と再起動方針 |

supervisorの正準コードは`async.supervisor.capability_missing`、`async.supervisor.restart`、`async.supervisor.escalation`である。Stage差分がある場合は、`effect.stage.*`と矛盾しない形で併記する。Stageの共有語彙は[§8.12](#812-effect-プリセット)に従い、supervisor側の情報との対応は[`std.concurrency`](../concurrency/reference.md) §16.2で確認する。

**供給元と公開境界の照合:** 時計profileやscopeが未設定の場合の表現、timeoutの`origin`の格納先、supervisorの共有キーとStage情報の転写をF235へ引き継ぐ。局所的なruntime経路でキーが欠けることを、省略を許可する新しい規則にはしない。

### 8.21 `Option.match` / `Result.match` の診断運用

`Option.match`と`Result.match`は、variantに対応するcallbackの結果を返す分岐補助である。正準namespaceは`std.errors.option`と`std.errors.result`であり、署名と評価規則は[§2.2](#22-基本操作)に従う。本節では、その分岐を診断の生成・整形へつなぐ方法を定める。

両側のcallbackは同じ返値型`R`を返す。`R`に`Diagnostic`を選べば、CLI / LSP / batch処理で同じ分岐構造を使って診断値を構築できる。診断を返すことと、出力経路へ発行することは別であり、発行責務は[§8.4](#84-ピュア構築と発行責務の分離)に従う。

| 分岐補助 | 診断を組み立てるときの判断 |
| --- | --- |
| `Result.match` | `Err`側で失敗の診断を構築し、`Ok`側で成功時metadataを付与する構成を推奨する |
| `Option.match` | 欠損自体が異常かどうかを判断し、`None`を診断へ昇格するか、通常の分岐として扱うかを明示する |

成功時metadataと失敗時診断を返す構成でも、両側の返値型を揃える必要がある。この節は、そのための共通の返値型を新たに宣言するものではない。具体的な型と統合helperの対応はF236で照合する。

**正準名と実装の照合:** 明示importした正準namespaceの`match`呼出しが未解決になる差をF237で追跡する。Prelude互換表記の型受理・公開MIRでの対照検証を、正準名や全engineの対応確認へ広げない。

### 8.22 `AuditEvent` との接続

`Option.match` / `Result.match`の返値に`AuditEvent`や監査metadataを載せる場合、診断と監査で同じ分岐条件を共有する。欠損や失敗を診断にした条件と、対応する監査情報を記録する条件を揃える。

`change_set`、`audit_id`、関連metadataは、本章の診断builderと`std.system`の監査envelopeを通じて正規化する。監査情報を保持する`AuditEnvelope`の内容は[std.system §6](../system/reference.md#6-stdsystemaudit-auditenvelope)、イベントの種別を表す`AuditEvent`は[同章§7](../system/reference.md#7-stdsystemaudit-auditevent)を正本とする。イベント種別と、それに関連付けるenvelopeを区別する。

診断と監査を個別の規約で構築せず、共通helperを経由して同じキー体系へ揃えることを推奨する。この推奨だけで特定の統合APIや自動送信先が定まるわけではない。返値とhelperの対応はF236、監査情報の付与と発行の区別は[§8.3](#83-診断生成ヘルパ)・[§8.4](#84-ピュア構築と発行責務の分離)で確認する。

### 8.23 運用上の指針

失敗を公開診断へ渡す境界では、`Result.match`から`Diagnostic`を返し、構造化情報を維持する。表示文字列だけを返して、元の失敗理由や補足情報を失わないようにする。公開構造と各fieldの役割は[§8.1](#81-diagnostic-完全構造)、CLI / LSPへの写像は[std.system §4](../system/reference.md#4-stdsystemdiagnostics-cli--lsp-統合の最小契約)に従う。

`Option.match`で欠損を診断へ昇格する場合は、後段で再試行できるか、利用者による入力修正が必要かをseverityやhintへ反映する。欠損を通常の分岐として扱うかどうかの判断は前々節に従い、すべての`None`を一律にエラーへ変えない。

`std.errors.result.tap_err`や`std.errors.option.tap_some`で観測を挟む場合も、最終的な公開エラー面は共通`Diagnostic`へ正規化する。`tap_*`は元のvariantと内包値を保つ操作であり、診断への型変換や実際の送出は、それを担う処理で行う。callbackの条件・効果と観測後の値は[§2.2](#22-基本操作)・[§2.3](#23-契約と遅延評価)、観測から診断へ変換する構成は[§5](#5-パターン補助と診断連携)で確認する。正準名の`tap_*`呼出しとPrelude表記の実装差もF237に含める。

### 8.24 `CollectError` と diagnostics 統合境界

`std.collections.*`で発生した`CollectError`を公開診断へ渡すときは、本章の共通`Diagnostic`へ正規化する。収集結果と失敗の公開型、監査情報を保持する契約は[std.collections §5.1](../collections/reference.md#51-公開収集結果エラー型)を正本とする。

`Diagnostic`と`AuditEnvelope`を同時に組み立てる統合APIは、`std.system.diagnostics`側の責務である。診断の共通構造は本章、監査envelopeの内容は[std.system §6](../system/reference.md#6-stdsystemaudit-auditenvelope)で定める。

次は、仮称`Collections.audit_bridge`の宣言断片である。`DuplicateKey`、`OutOfMemory`、順序再配置の注記を、診断と監査で共通のキー体系へ移す互換helperを表す。仮称を、そのまま現在の正準import名や利用可能な公開APIとみなさない。

```reml
fn audit_bridge(
  err: CollectError,
  span: Option<Span>,
  metadata: Map<string, JsonValue>
) -> (Diagnostic, AuditEnvelope)
```

この統合で診断へ渡す情報は`severity`、`hint`、`related_keys`、`span`である。監査側では`audit_id`、`change_set`、`metadata["collections.ordering"]`などを共有する。これらは情報の対応を示す語彙であり、すべてが公開`Diagnostic`の同名fieldとして定義されているわけではない。共通構造への具体的な対応は[§8.1](#81-diagnostic-完全構造)とF238で照合する。

| 収集処理 | 診断・監査へ反映する情報 |
| --- | --- |
| `MapCollector` / `SetCollector`の`DuplicateKey` | 衝突したキー |
| `TableCollector` | 入力順を保った失敗位置 |
| `VecCollector` | 確保失敗や容量制限 |

Parse / Config / Data側がcollections由来のエラーを診断へ変換する場合も、このbridgeと同じ語彙を使う。下位の失敗を表示文字列だけへ潰さず、診断と監査の対応を保つ。

**定義・実装を照合する境界:** 仮称helperの正準入口、宣言中の`JsonValue`と共通JSON型、診断情報のfieldへの写像をF238へ引き継ぐ。Rust内部の`GuardDiagnostic`への変換やcollections差分の`ChangeSet`生成を、上の`(Diagnostic, AuditEnvelope)`を返す統合APIの実装確認にはしない。構築と実際の送出の区別は[§8.4](#84-ピュア構築と発行責務の分離)に従う。

## 9. 公開MIRの組込みADT操作

公開MIR engineは、`Option.*` / `Result.*`を組込みADTの操作として評価する。host capabilityを要求する`std.*`操作として扱わず、`Some` / `None` / `Ok` / `Err`のvariantとarityを検査する。大文字で始まる一般のconstructor呼出しとして解釈してはならない。正準namespaceへの名前解決と、この組込み操作への接続の差はF237で追跡する。

返値とcallbackの役割は[§2.2](#22-基本操作)の契約に従う。旧説明の「callbackの結果を返す」だけでは、`map`によるvariantへの包み直しが分からないため、次のように区別する。

| 操作 | 公開MIRでの返値 |
| --- | --- |
| `is_*` | 対象のvariantを判定した`bool` |
| `Option.map` / `Result.map` | 選択したcallbackの結果を、それぞれ`Some` / `Ok`へ包む。非選択側の`None` / `Err`は保持する |
| `and_then` | 選択したcallbackが返す`Option` / `Result`をそのまま使う。非選択側の`None` / `Err`は保持する |
| `match` | variantに対応するcallbackの結果を、共通返値型`R`の値として返す |

callbackは必要な分岐でだけ評価する。通常の値引数の評価と、callbackの遅延評価の違いは[§2.3](#23-契約と遅延評価)を参照する。

不正なcarrierやcallbackの戻り値に対する診断コードは`execution.mir.type_contract_missing`とする。`expect`の欠損・失敗分岐は`execution.program.panic`で報告する。型検査による不正sourceの拒否と、MIR実行時の不正値の診断を区別して検証する。

<a name="7-互換注記"></a>

## 互換と移行

本章では、新規仕様と新規例に`std.errors.*`の正準名を使う。旧名や旧ファイル名が出てきた場合は、次の役割で読む。

| 旧名・履歴 | 本章での位置付け |
| --- | --- |
| `2-1-core-prelude-iteration.md` | 旧章のPrelude部分を本章へ移したという移設履歴。旧章の全機能を`std.errors`へ集約したという意味ではない |
| `Core.Prelude` | `Core.Base`の互換aliasとして扱う旧namespace |
| `Core.Base` | 移行注記と互換確認で使う名前。本章の新規利用案内は`std.errors.*`へ接続する |

旧sourceで `use std.errors` から導入していた `ensure` などは、修飾付きの呼出しか項目の明示導入へ移行する。 [導入名の設計決定](../../../spec/source/decisions/rationale.md#d02-use-が導入する名前と衝突) engine別の実行範囲

利用者向けのnamespace、Rust実装内のmodule、診断・監査に残る旧codeは異なる面である。`core.prelude.*`などの互換観測codeを見つけても、同名のReml importへ読み替えない。[§1](#1-モジュール構成と-import-規則)の旧名の案内と[§8](#8-stderrorsdiagnostic)の診断モデルを参照する。
