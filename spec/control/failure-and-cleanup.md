# 失敗と後始末

失敗値の伝播、到達不能、パニック、スコープを離れるときの後始末を定めます。

[`try` の評価](#c8-try-による失敗の伝播)と[型制約](#c61-try-の型制約)、[`defer` の登録と実行順](#d3-リソース安全defer)、[後始末中の失敗](#後始末中の失敗と最終結果)を参照してください。

[失敗伝播の適合例](cases/try/README.md)では、中間の失敗を返すかどうかによって後始末の順序と終了値がどう変わるかを確認できます。

<a name="a3-例外エラー処理の全称性"></a>
<a name="例外エラー処理の全称性"></a>

## 失敗値と計算の中断

伝播の型条件は[`try` の型制約](#c61-の型制約)、脱出時の後始末は[リソース安全（`defer`）](#d3-リソース安全defer)を参照してください。通常の失敗値、成功値を包んで返す処理、panicを禁止する条件を区別します。

Remlは言語機能としての例外（throw/catch）を持ちません。

失敗を通常の返値にする経路と、`panic` で計算を中断する経路を区別します。

| 手段 | 成功・失敗の扱い |
| --- | --- |
| `Option<T>` | 値がある場合を `Some(value)`、ない場合を `None` で表します |
| `Result<T, E>` | 成功を `Ok(value)`、失敗を `Err(error)` で表し、失敗の情報を型 `E` に持たせます |
| `panic` | 開発・検証用途の中断です。通常の失敗値を返しません。この節で扱う言語レベルの停止手段は `panic` に限定します |

`try expr` は、`Option` / `Result` の成功値を取り出し、失敗時には最内の関数またはlambdaから `None` / `Err(error)` を返す糖衣構文です。

MIRでは早期returnへ降格します。

成功値を取り出すことと、その関数の成功結果を返すことは別です。

関数が `Result` を返すなら、通常完了時には `Ok(...)` などで返却する値を構築します。

containerとerror型の整合は [`try` の型制約](#c61-の型制約)、途中脱出と後始末は [`try` による失敗の伝播](#c8-伝播演算子-)と[リソース安全（`defer`）](#d3-リソース安全defer)に従います。

次の完全例は、入力と解析を通常関数で模したものです。

実際のファイルI/Oは行いません。

`"ok"` では42を返し、入力取得に失敗する `"missing"` では1、解析に失敗する `"invalid"` では2を返します。

二つ目の `try` が取り出す `Config` は、`Ok` で包んで `read_config` の結果にします。

```reml
type Config = { port: int }
type alias Error = string
fn read_file(path: string) -> Result<string, Error> =
  if path == "ok" then Ok("ready") else
  if path == "invalid" then Ok("bad") else Err("missing")
fn parse_config(text: string) -> Result<Config, Error> =
  if text == "ready" then Ok({ port: 42 }) else Err("invalid")
fn read_config(path: string) -> Result<Config, Error> = {
  let text = try read_file(path)
  Ok(try parse_config(text))
}

fn main() -> int =
  match read_config("ok") with
  | Ok(config) -> config.port
  | Err(message) -> if message == "missing" then 1 else 2
```

**panicを禁止する契約。** `@no_panic` 関数内では `panic` / `assert` を禁止します。

呼出し先のpanicも推移的に追跡し、動的・未解決の呼出し先についてpanic不在を証明できない場合も拒否します。

`Option.expect` / `Result.expect` のpanic効果も対象です。

返値で失敗を表すことと、panic不在を検査することは別の条件です（[副作用（Effect）システムへの接続](effects.md#c6-副作用effectシステムへの接続)）。

> **実装注記（2026-10-30）。** 上例と、mainの入力だけを変えた対照について、静的検査と補助MIRで42/1/2を確認しています。
>
> 旧例の末尾 `parse_config(text)?` は、定義を補った対照でも型不一致でした。
>
> 選定した `try` の失敗時には後続の呼出しが省略されて `defer` が実行され、明示panic・assert・推移呼出し等は `@no_panic` で拒否されました。
>
> **実装追試（2026-12-01）。** `Ok`、`Err`、`Some`、利用者定義の ADT コンストラクタは型検査で解決し、構築自体には `panic` 効果を付けません。実引数の `panic` と、効果が不明な動的呼出しは引き続き拒否します。 C34 の公開実行結果

### 到達不能と分岐の型

**Neverと分岐の型。** `Never`はすべての期待型へcoerceできるbottom型です。`if` / `match`の一方の枝が`Never`なら、分岐全体の型を合わせるときは、到達可能な他方の型を使います。

同じ `loop` が結果として受け取る `break` の値は型を揃えます。値なしの `break` は `()` を渡します。オペランドの評価中に制御が移って値が届かない経路は、結果型の決定に加えません。`break` で後続へ進む経路がないと判定できる `loop` の型は `Never` です。 [制御構文](../values/expressions.md#syntax-control-flow)

未確定の型変数を、`Never`との単一化だけで`Never`へ束縛してはなりません。この規則を、任意の型どうしのサブタイピングや暗黙変換へ広げません。

> **std.errorsとの対応。** `Option` / `Result` / `Never`を使う失敗制御APIは[std.errors](../../libraries/std/errors/reference.md)を参照してください。同章§2.1も、このPreludeのcore分類・型identityを説明するものです。
>
> 旧説明の`pub type Never = Result<Never, Never>`は現行の再宣言として用いず、組込みbottom型へ記法を同期しました。
>
> 根拠と、網羅性・型検査・再帰alias診断の実装追補はF69の処理記録に接続します。

<a name="c8-try-による失敗の伝播"></a>
<a name="c8-伝播演算子-"></a>

## `try` による失敗の伝播

前置式としてのまとまりは[式](../grammar/grammar.md#4-式)で確認してください。戻り値に`Result`を使うことと、呼出し先を含めてpanicがないことを検査する`@no_panic`の条件は、[`@no_panic` と `try`](#f44-no_panic-と-)で区別します。

`try expr` は、`Option`または`Result`の成功値を取り出し、失敗なら**最内の関数またはlambdaから早期脱出**する式です。

通常のブロックを囲む関数またはラムダが戻り先です。旧後置記法は構文エラーになり、前置 `try` への移行方法を報告します。

operandと戻り値のcontainerを次のように対応させます。

| operand | 成功時の `try` の値 | 失敗時 | 最内の戻り値 |
| --- | --- | --- | --- |
| `Option<T>` | `Some(value)`の`value: T` | `None`をそのまま返す | `Option<U>` |
| `Result<T, E>` | `Ok(value)`の`value: T` | `Err(error)`をそのまま返す | `Result<U, E>` |

成功値の型`T`と、関数全体が成功時に返す型`U`は同じでなくてもかまいません。

`Result`のerror型`E`は暗黙変換しないため、変換が必要なら先に`map_err`等を使います。

型検査と診断は[`try` の型制約](#c61-の型制約)を参照してください。

次は、`read_file`が`Result<string, Error>`、`parse_config`が`Result<Config, Error>`を返す文脈での宣言例です。

`Config` / `Error`と両関数の提供定義は省略しています。

```reml
fn read_config(path: string) -> Result<Config, Error> = {
  let text = try read_file(path)
  Ok(try parse_config(text))
}
```

[propagate_config.reml](../../tests/compatibility/documents/1-1-syntax/propagate_config.reml)は、入力と解析を模した定義とmainを補った確認用の例です。

`try parse_config(text)` の成功値は`Config`であり、`read_config`の成功結果を返すために`Ok`で包みます。

`try` のoperandが`Option` / `Result`以外、戻り値のcontainerやerror型が不一致、module直下など伝播できる境界外、といった入力は拒否します。

不正な伝播を含むTyped/MIR artifactは公開しません。

失敗で途中脱出する場合も、そのスコープで登録した`defer`の後始末は[ブロックと変数スコープ](../values/expressions.md#c6-ブロックと変数スコープ)と[リソース安全（`defer`）](#d3-リソース安全defer)に従います。

<a name="try-block"></a>
### `try` ブロックの自動伝播

`try { … }` は各文の結果を一度調べます。標準の `Result`・`Option` なら外側を一層だけ開き、通常値ならそのまま使います。失敗時には残りを実行せず、登録済みの `defer` を内側から逆順に実行して最内の関数・ラムダから戻ります。新しい関数や例外処理の境界は作りません。成功時は末尾の成功値を返し、`Ok`・`Some` で自動的には包みません。

```reml
fn both(k: int) -> Result<int, int> =
  Ok(try {
    let inner = fetch(k)
    inner |> try convert
  })
```

[二層の結果の実行例](../../tests/conformance/documents/spec/1-1-syntax/propagate_block.reml)で `fetch` の成功値は `Result<int, string>` です。`convert` はこの内側の結果を受け取り、エラーを変換します。

| 位置 | 評価と伝播 |
| --- | --- |
| 宣言・再代入・複合代入 | 右辺全体を一度評価し、成功時だけ束縛・更新。左辺の評価順、短絡評価、書き込み権限を維持 |
| `keep let`・`keep var` | 初期化式の結果を保持。明記した `try` は実行。別の文でこの変数を使うときは通常の規則に戻る |
| 単独の操作文 | 失敗を伝播。成功値が `()` 以外なら変数または `let _ =` で受ける。末尾の `;` は成功値を明示的に破棄し、空ブロックと同じ `()` を返す |
| `try let`・`try var`・明示的な `try`・末尾の伝播付きパイプ段・内側の `try` ブロック | 同じ位置に自動伝播を加えない。`try try f()` のように明記した回数は維持 |
| `if`・`match`・通常ブロック・`unsafe` | 実行する途中の文を対象とし、末尾の値は合流後に一度判定。経路によって明示した伝播の有無が異なり、もう一層開くか決められないときは診断する |
| ループ、`return`、`break` | 本体の操作を反復ごとに判定。出口に渡す値は自動で開かない |
| 引数、フィールド、条件、照合対象、反復元、パイプの途中 | 個々の部分式を自動で開かない。必要な段にだけ `try` を明記 |
| 関数、ラムダ、複数の呼び出しをまとめる `with` の本体、`spawn` と `race` の枝の式、`defer` | 外側の自動伝播を引き継がない。コールバックを受け取る呼び出し自体の結果は対象。後始末からの脱出は禁止 |

[型推論](../values/type-inference.md#式の型と期待型)で外側の型が未確定のまま伝播回数を選ぶことはできません。伝播できる関数・ラムダ内でだけ使用し、伝播点がない場合には不要な指定を報告します。

`if let`・`while let` は照合です。標準の `Result` をその場で呼び出しから受け、`Ok` だけに一致し、失敗を後から処理できない `while let` と `else` のない `if let` には警告します。自動的に早期脱出へ変換しません。`Result<Option<T>, E>` では `while let Some(item) = try next()` が欠如で終了し、失敗で関数から戻る形です。

`try (match …)` と `try (if …)` は分岐の結果だけを調べます。`try ({ … })` は `try { … }` と同じです。旧ブロックの途中の失敗を保持する場合はその文に `keep let` を使い、回復には `match` を使います。末尾だけを調べるには通常のブロックを `let result = { … }` で受けてから `try result` と書きます。[代入・ループ・コールバックと後始末の例](../../tests/conformance/documents/spec/1-1-syntax/propagate_control.reml)も参照してください。

<a name="c61-try-の型制約"></a>
<a name="c61-の型制約"></a>

### `try` の型制約

operandの成功値、戻り値のcontainer、制約を集める境界の順に確認する。脱出と後始末は[`try` による失敗の伝播](#c8-伝播演算子-)、効果との関係は[副作用（Effect）システムへの接続](effects.md#c6-副作用effectシステムへの接続)、原因診断の選択は[エラー発生時の的確なレポート方針](../values/type-inference.md#c7-エラー発生時の的確なレポート方針)を参照する。

`try expr` は、成功値を取り出し、失敗なら最内の関数またはlambdaから戻る式である。

この節では、その型の条件を定める。

早期脱出と後始末は[`try` による失敗の伝播](#c8-伝播演算子-)を参照する。

| operandの型 | `try`の成功時の型 | 最内の戻り値の型 |
| --- | --- | --- |
| `Option<T>` | `T` | `Option<U>` |
| `Result<T, E>` | `T` | `Result<U, E>` |

成功値の型 `T` と、関数全体の成功結果の型 `U` は異なってもよい。

`Result` のerror型 `E` は、operandと戻り値で整合させ、暗黙変換しない。

失敗時は `None` または `Err(error)` を返す。

成功時に取り出した `T` を返却用のcontainerで包む処理は、関数の本体で行う。

次の完全例では、operandの成功値は `int`、戻り値の成功結果は `bool` である。

`Some(...)` は通常の成功結果を作り、`try input` だけで `Option<bool>` が得られるわけではない。

`main` は42を返す。

[propagate_values.reml](../../tests/conformance/documents/spec/1-2-types-Inference/propagate_values.reml)が同一の入力である。

```reml
fn is_answer(input: Option<int>) -> Option<bool> {
  let value = try input
  Some(value == 42)
}

fn main() -> int =
  match is_answer(Some(42)) with
  | Some(flag) -> if flag then 42 else 0
  | Option.None -> 0
```

**制約を所属させる境界。** `try` の要件は、その位置を含む最内の関数またはlambdaに集める。

単なる内側のblockは戻り先を変えず、内側のlambdaの要件は外側の関数へ混ぜない。

戻り値注釈を省略した場合も、本体の推論後まで要件を保持して照合する。

`try` を使うという理由だけで、戻り値注釈を必須にはしない。

| 拒否する原因 | 診断 |
| --- | --- |
| operandが `Option` / `Result` 以外 | `type.propagate.operand_invalid` |
| module直下、既定引数、ハンドラの節など、伝播先の境界がない | `type.propagate.outside_boundary` |
| 戻り値のcontainerがoperandと整合しない | `type.propagate.return_container_incompatible` |
| `Result`のerror型が整合しない | `type.propagate.error_type_incompatible` |

これらの診断はMIRの公開を止めるエラーである。

型検査の状態と診断一覧の両方を検査して公開判定を行い、backendは不明な伝播種別を `Result` と仮定して補完しない。

末尾の `try` による成功値と必要な返却containerとの型不一致は、一般の型不一致として拒否される場合もある。

<a name="d3-リソース安全defer"></a>
<a name="リソース安全defer"></a>

## `defer` の登録と実行順

予約する時点、実行する順序、後始末の効果、失敗時の扱いを順に確認します。明示的に予約する後始末と、RCによる破棄順序は分けて読みます。

`defer expr` は、現在のブロックを抜けるときに `expr` を実行する予約です。

実行がその文へ到達したときに予約します。正常終了、早期 `return`、`try` による伝播、`panic`、`break`、`continue` でブロックを抜けるとき、予約済みの処理を実行します。

複数の予約は最後のものから逆順に実行します（LIFO）。構文とブロックの値は [ブロックと変数スコープ](../values/expressions.md#c6-ブロックと変数スコープ)を参照してください。

`defer` の後始末から外側の関数やラムダへ `return` や `try` で脱出することはできません。後始末を囲む分岐にかかわらず、型検査で `language.control_flow.defer_escape` を報告します。後始末の中で結果を照合するか、独自の退出先を持つ関数やラムダに処理を任せることができます。

`defer` の後始末から外側のループを `break` や `continue` で操作することもできません。後始末の中に定義したループには使用できます。

次の完全例は、後始末の順序を標準出力で示します。出力は `body`、`second`、`first` の順で、`main` は42を返します。

```reml
fn main() -> int {
  defer println("first")
  defer println("second")
  println("body")
  42
}
```

[defer_lifo.reml](../../tests/conformance/documents/spec/1-3-effects-safety/defer_lifo.reml)はこの例に対応します。

`defer` は後始末の効果を消しません。この例の `println` は `io` 効果を持つため、関数を `@pure` にすると拒否されます。

ブロック末尾で得た値は後始末の前に決まり、後始末の実行後に末尾式を再評価するわけではありません。

リソースの取得に成功してから解放を予約する配置は、次のように表せます。これは元の `File.open` / `writeAll` / `close` というAPI名を残した**構造説明の断片**です。`File` / `Error` の定義やimportを省いており、現行の標準APIを単独で実行できる例ではありません。

```reml
fn write(path: string, bytes: &[u8]) -> Result<(), Error> = {
  let f = try File.open(path, "wb")
  defer f.close()
  try f.writeAll(bytes)
  Ok(())
}
```

取得を行う `try` で失敗した場合は解放の予約前に戻り、書き込みを行う `try` で失敗した場合は解放してから戻ります。解放も失敗した場合は[後始末中の失敗](#後始末中の失敗と最終結果)に従います。

RCの破棄順序自体は未規定です。`defer` が定めるのは、明示的に予約した局所的な後始末の実行であり、RC管理値すべての破棄順序ではありません。

MIRの実行予算・取消し後の専用cleanup laneは [MIR インタープリタの評価と資源制限](../../compiler/execution/reference/execution-modes.md#評価と資源制限)を参照してください。

### 再代入を予約したブロックの例

`defer target = value` と書くと、スコープを抜ける際の再代入を予約します。登録順と脱出時の規則は[`defer` の規則](#d3-リソース安全defer)に従います。

```reml
fn main() -> int {
  let value = {
    var acc = 0
    defer acc = acc + 1
    acc = acc + 2
    acc
  }
  value
}
```

[block_defer.reml](../../tests/conformance/documents/spec/1-1-syntax/block_defer.reml)はこの例に対応します。

末尾で得た整数値2が`value`になり、その後の後始末で局所的な`acc`を増やしても、この例の戻り値を3へ計算し直しません。

補助MIRでも2を確認しました。

実行予算や取消し後のcleanup laneは[MIR インタープリタの評価と資源制限](../../compiler/execution/reference/execution-modes.md#評価と資源制限)の実行器契約で扱います。

## 後始末中の失敗と最終結果

後始末の実行中に `panic` が起きると、その後始末の残りを中断し、到達済みのほかの `defer` を引き続き逆順に実行します。後始末の失敗は発生順に同じ診断へ記録します。

| 後始末に入る時点の本体の結果 | 後始末で `panic` が起きた場合の主診断 |
| --- | --- |
| 正常値 | 最初の後始末の `panic` |
| `None` の伝播 | 最初の後始末の `panic` |
| 関数またはラムダから返す `Err` が確定 | 本体の `Err`。呼び出し元への `Result` の返却は中断します |
| 本体の `panic` | 本体の `panic` |

公開実行の診断で `Err` が主原因の場合、`details.failure_origin` は `body`、`details.body_error` は失敗値の表示、`details.cleanup_failures` は発生順の後始末の失敗を示します。表示が上限に達した場合は `details.body_error_truncated` を付けます。これらは `execution.program.panic` の診断に含まれ、呼び出し元への `Result` の返却は中断されます。通常の `Err` は、後始末が完了すれば呼び出し元へ返ります。 D19の検証

早期退出やパニック時に到達済みの `defer` を実行する経路と、各エンジンで検証した失敗の範囲は実行資料にあります。 早期退出 畳み込み中のパニック

<a name="f44-no_panic-と-try"></a>
<a name="f44-no_panic-と-"></a>

## `@no_panic` と `try`

失敗値の伝播、panic 不在の検査、属性を付けた関数の範囲を確認します。

この例の `Error.Invalid` はアプリケーション側で定義するエラーです。

`strictly_positive` は、正でない入力を `Err`、正の入力を `Ok` で返す意図を示します。

`map` / `sequence` / `sumOk` も、ここでは署名・定義を省略した補助名です。

```reml
@no_panic
fn strictly_positive(n: i64) -> Result<i64, Error> =
  if n <= 0 then Err(Error.Invalid) else Ok(n)

fn total(xs: List<i64>) -> Result<i64, Error> = {
  let ys = try (xs |> map(strictly_positive) |> sequence)
  sumOk(ys)
}
```

`sequence` が返した `Result` に対する `try` は、失敗ならその `Err` を `total` から返し、成功時だけ `sumOk` へ進みます。

`Result` を返すこと自体は panic 不在の証明ではなく、`@no_panic` は呼び出し先を含めて別に検査します。

また、この属性が付いているのは `strictly_positive` であり、この断片から `total` 全体の panic 不在を推定しません。

**検証範囲。** [効果の境界を示した旧版の4例](effects.md#f4-具体例)は、未定義の名前・型や外部シンボルの契約により、フロントエンドで拒否されました。 実行台帳の検証記録

同じ検証では、パーサーの構築、最小限の入出力、`Result` と属性の組み合わせを、個別の入力で確認しました。

`Ok` / `Err` の構築を含む `@no_panic` の追試は C34、FFI 境界は F13・F30 を参照してください。 C34 の公開実行結果 実行台帳のF13・F30

実行を確認した既存の完全例は [result_propagation.reml](../../tests/compatibility/documents/1-1-syntax/propagate_config.reml)を参照してください。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
