# 効果と Capability

効果行の型付け、効果操作とハンドラ、残余効果、Capability の要求と付与を定めます。

| 調べたいこと | 参照先 |
| --- | --- |
| 関数の型が持つ効果と純粋性 | [効果行と純粋性](#効果行と純粋性) |
| 操作が選ぶハンドラと `resume` の実行 | [効果の宣言・発生・捕捉](#b5-効果宣言とハンドラ構文実験段階) |
| 捕捉後の効果行と完全性の検査 | [残余効果とハンドラ契約](#43-handlerと残余効果) |
| 必要な Capability と Stage、実行前の付与 | [Capability の要求と付与](#42-capability-identity) |

<a name="a-原則と設計方針"></a>
<a name="原則と設計方針"></a>

## 効果行と純粋性

まず[第一級testの効果境界](../boundaries/tests.md#a0-第一級testの効果境界)でtestの記録と権限を区別します。タグの分類は[B](#b-効果effectsの分類とタグ)、属性による条件は[C](#c-属性アトリビュートによる効果契約宣言)、言語外・低レベル操作の境界は[D](../boundaries/native-interop.md#d-特殊な境界ffiunsafenative-の管理)で確認してください。

この節は、効果を記録する仕組みと、その効果の利用を制限する契約の出発点を説明します。

効果が推論・記録されることと、実行を許可されることは別です。

<a name="a1-純粋性のデフォルト-pure-by-default-と値制限"></a>
<a name="純粋性のデフォルト-pure-by-default-と値制限"></a>

### 純粋性の既定と値制限

一般化を許す条件は[値制限（Value Restriction）— 安全のための制限](../values/type-inference.md#c3-値制限value-restriction-安全のための制限)、効果の追跡と利用条件は[副作用（Effect）システムへの接続](#c6-副作用effectシステムへの接続)を参照してください。右辺の評価時の効果、関数の潜在効果、現行Rustの判定範囲を読み分けます。

Remlは関数を既定で純粋とみなし、式や関数が生む作用を効果タグの集合で追跡します。

呼び出しの外に漏れない局所束縛の再代入は純粋な操作です。観測可能な状態の更新は `write` 効果に含まれます。

関数の潜在効果とは、その関数を呼び出したときに生じ得る効果です。

* **純粋性の判定**: 効果が検出されない関数を純粋として扱います。本体に `write` / `io` などがあれば、関数の潜在効果へ記録します。
* **利用の制限**: 効果を記録する仕組みに加え、Cの `@pure` / `@no_panic` 等の属性や、[第一級testの効果境界](../boundaries/tests.md#a0-第一級testの効果境界)のtest profileによる許可条件を検査します。効果注釈・推論・許可集合の対応は [副作用（Effect）システムへの接続](#c6-副作用effectシステムへの接続)も参照してください。
* **値制限（Value Restriction）**: `let` の一般化は「効果を持たない確定値」にだけ許可し、効果を持つ右辺は単相として扱います。一般化とは、束縛した値を、利用箇所ごとに異なる型へ具体化できるようにすることです。外側の環境に依存する型変数の条件も満たす必要があります（[型推論の基本ステップ（Hindley-Milnerベース）](../values/type-inference.md#c1-型推論の基本ステップhindley-milnerベース)）。

次の完全例では、恒等関数 `id` を `int` と `bool` の両方へ具体化します。

`main` の結果は `42` です。

```reml
fn main() -> int {
  let id = value => value
  let number = id(40)
  let flag = id(true)
  if flag then number + 2 else 0
}
```

一般化の判定では、右辺を評価する時点の効果を調べます。右辺が作った関数を後で呼ぶときは、その関数の潜在効果を呼び出し側の上限に対して検査します。 [生成と呼び出しの例](#c6-副作用effectシステムへの接続)

また、純粋な関数呼出しであることだけで、その結果を「確定値」と判定できるとは限りません。

可変な値を共有する条件と `var` の単相性は [値制限（Value Restriction）— 安全のための制限](../values/type-inference.md#c3-値制限value-restriction-安全のための制限)で説明します。

> **実装注記（2026-12-06）。** 一般化の条件を満たす生成関数の結果は、型注釈を省いた `let` に束縛して異なる型で使えます。公開署名が戻り値の関数型を示していれば、同じプロジェクトの別ソースやロックした依存パッケージから一般化の根拠と潜在効果を引き継ぎます。呼び出す関数値の定義までたどれる場合は、その潜在効果を上限検査に反映します。 D11の対照と対応範囲

> **履歴・未同期の計画（Phase 2-5）。** 旧実装メモは、型注釈なしの効果付き `var` に `language.inference.value_restriction` を報告し、効果集計の統合後に `let` も同じ規則へ揃えるとしていました。
>
> 処理名は `Value_restriction.evaluate` / `Effect_analysis.collect_expr` / `Type_inference_effect.resolve_function_profile`、設定は `RunConfig.extensions["effects"].value_restriction_mode` です。
>
> Strictモード違反には `effects.contract.value_restriction` を用い、`effect.stage.required` / `effect.stage.actual` / `value_restriction.mode` / `value_restriction.evidence[]` を `Diagnostic.extensions` と `AuditEnvelope.metadata` へ同時出力する計画でした。
>
> これらの処理名・設定・出力契約が現在のRustで実装済みであることは確認できていません。
>
> 現在の利用手順と混同せず、F77で診断・設定・実装との対応を追跡します。

<a name="c6-副作用effectシステムへの接続"></a>
<a name="副作用effectシステムへの接続"></a>

### 効果行の型付けと呼び出し

効果の記録、許可・禁止の判定、未照合の範囲を分けて読む。一般化との関係は[値制限（Value Restriction）— 安全のための制限](../values/type-inference.md#c3-値制限value-restriction-安全のための制限)、純粋既定は[純粋性のデフォルト (Pure by Default) と値制限](#a1-純粋性のデフォルト-pure-by-default-と値制限)、DSL公開時の許可集合は[DSL エクスポートの効果境界](../boundaries/dsl.md#dsl_export_effects)を参照する。

型推論と効果の追跡は、値の型に加えて、その計算が行い得るI/Oやpanicなどを調べる。

効果集合を型・関数の推論情報に保持し、呼出し先の効果を呼出し側へ伝える。

属性や監査メタデータだけを、効果型の代わりに用いる規則ではない。

ここでは効果行の型付けと呼び出しを扱います。操作の構文は[効果の宣言・発生・捕捉](#効果の宣言発生捕捉)、ハンドラ適用後の効果は[残余効果とハンドラ契約](#残余効果とハンドラ契約)を参照してください。

説明上の `A -> B ! {io, panic}` は、引数型・戻り値型と効果集合を組み合わせた表記である。

実際の宣言では `fn ... -> B !{io, panic}` のように、戻り値型の後ろへ効果注釈を書く（[宣言の種類](../source/modules.md#b4-宣言の種類)）。

すべての説明用の型式を、そのままsourceの型注釈として入力できるという意味ではない。

**効果注釈の上限。** 注釈を省略した関数では、本体の効果と呼び出し先が公開する効果を推論する。注釈を明示した関数では、その集合を上限として定義を検査し、呼び出し元に公開する。`!{}` は空の上限を明示する。

| 注釈 | 本体と呼び出し先が要求する効果 | 判定 |
| --- | --- | --- |
| 省略 | `io`、`panic` | 受理し、両方を推論する |
| `!{io, panic}` | `io`、`panic` | 受理する |
| `!{io}` | `io`、`panic` | `panic` が上限を超えるため拒否する |
| `!{io, panic}` | `io` | 受理する。呼び出し元には注釈に列挙した両方を公開する |

上限を超えた場合は、関数の定義で注釈を指し、余分な効果を `effects.contract.mismatch` で報告する。ラムダを作る時点では、その本体を実行する効果は発生しない。呼び出す関数値が分かる場合は、その呼び出しの効果を検査する。効果を確定できない呼び出しを上限検査で検出した場合は `effects.contract.unproven` を報告する。 [効果注釈の設計決定](decisions/rationale.md#d04-効果注釈の上限)

生成関数が返す関数値にも同じ規則を適用する。次の `make_report` は `!{}` の上限で関数値を作る。後で `report(42)` を呼ぶと `io` が発生するので、`main` の効果上限には `io` が必要になる。`main` を `!{}` に変更すると、`io` が上限を超える。

```reml
fn make_report() -> fn(i64) -> i64 !{} =
  value => { println("called"); value }

fn main() -> i64 !{io} {
  let report = make_report()
  report(42)
}
```

戻り値の候補が分岐で変わる場合は、呼ばれ得る各候補の効果を合わせる。不変束縛や別の生成関数を経由する場合も、定義までたどれる範囲で追跡する。別ソースやロックした依存パッケージから公開署名で関数型を返す生成関数を導入した場合も、戻り値を呼ぶ時点で潜在効果を検査する。

依存パッケージをリンクするときは、公開成果物に記録した実行コードのハッシュを照合する。戻り値の情報がない成果物では、潜在効果は未確定として扱う。呼び出し結果の一般化には検査した定義の根拠が必要になる。

**追跡と禁止の違い。** ある関数の効果集合に `panic` が記録されることと、その関数を特定の文脈で許可することは別の判定である。

- `panic` は `debug` と別の効果である。`Option.expect`、`Result.expect`、明示 `panic`、失敗し得る `assert` の `panic` を保存し、呼出し側へ推移的に伝播する。
- `@no_panic` はpanic不在を要求する。未知の呼出し先を安全と仮定せず、不在を証明できない場合も拒否する。現行の主な診断は `effects.contract.no_panic` である。
- 純粋性の契約 `@pure` や、Capability/Stageの条件は、それぞれの境界で検査する。禁止条件をすべて一つの診断へまとめない。

<a name="effect_limit_expression"></a>

**効果の上限を指定する式。** 関数の中の一部だけに上限を付ける場合は、`effect {タグ} 式` または `effect {タグ} { ... }` と書きます。署名と型の注釈は `!{...}`、式とブロックは `effect {...}` です。

```reml
fn main() -> int !{io} {
  let total = effect {} 20 + 22
  effect {io} {
    println("合計を確かめました")
  }
  total
}
```

- 範囲で起きる効果と呼び出し先が公開する効果が、タグの集合に含まれない場合は `effects.contract.mismatch` です。呼び先の効果を確定できない場合は `effects.contract.unproven` です。
- 外側の関数の上限は変わりません。範囲に書いたタグが関数の注釈より広くても、実際に起きた効果は関数の上限で検査します。
- `var` の更新は範囲を基準にします。範囲の中で宣言した `var` は自由に更新でき、外側の `var` の更新には `write` が必要です。
- 範囲の中の `handle` が捕捉した操作は数えません。外側の `handle` が捕捉する操作は数えます。
- クロージャは、作るだけでは数えません。範囲の中で呼ぶ場合に数えます。`spawn` と `race` の枝の中の処理は、起動した時点で数えます。
- 値はそのまま式の値になり、`return`、`break`、`try` は範囲を通り抜けます。

配列の添字や除算は `panic` に数えず、文字列の連結も制限しません。`effect {}` は、panic しないことやメモリを確保しないことの保証ではありません。

**DSLの効果境界。** [DSL エクスポートの効果境界](../boundaries/dsl.md#dsl_export_effects)は、`@dsl_export` の潜在効果が `allows_effects` の部分集合であることを要求し、省略時の許可集合を空とする。

そこで定める違反は `E1303`、ExecutionGraphのnode callableの潜在効果との不一致は `E1304` である。

旧[副作用（Effect）システムへの接続](#c6-副作用effectシステムへの接続)で将来の `dsl.export.effect_violation` としていた案内だけを、現在の規則の代用にしない。

許可集合と通常callの効果集計、現行producerの診断への対応はF79へ残す。

操作を発生させる `perform` と、操作を捕捉する `handle` の生成規則は[形式文法（EBNF）](../grammar/grammar.md)、処理後に残る効果は[残余効果とハンドラ契約](#残余効果とハンドラ契約)を参照してください。

これらのsource構文の受理、型・効果検査、artifactの発行、各engineの実行は別々に確認する。

<a name="e22-効果発生と潜在効果集合"></a>
<a name="effect_emission_and_latent_set"></a>
<a name="効果発生と潜在効果集合"></a>

### 操作が発生させる効果と潜在集合

操作の発生、呼出し時の潜在効果、ハンドラ適用前後の集合を順に読みます。捕捉対象と追加効果、診断・監査への記録を分けて確認してください。

正準の呼出しは `perform EffectPath::operation(args)` です。操作が発生すると、その効果宣言のタグを `effects(expr)` へ加えます。引数も通常の評価順で評価し、引数の計算が生む効果を追跡します。

効果操作を呼び出す旧 `do` 糖衣は、正準profile version 6以降で構文エラーです。ループの `do` は本体の区切りです。 [ループ式](../values/expressions.md#ループ式-while--for)

構文と旧記法の扱いは [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)を参照してください。

関数を値として作る時点の効果と、その関数を呼ぶときの潜在効果を区別します。

操作を呼び出す関数の効果は呼出し側へ伝えます（[副作用（Effect）システムへの接続](#c6-副作用effectシステムへの接続)）。

ハンドラ適用前後の集合を、次の記号で表します。

| 記号 | 意味 |
| --- | --- |
| `Σ_before` | ハンドラが処理する対象計算の、適用前の効果 |
| `Σ_handler` | そのハンドラが対象計算内で実際に捕捉する効果 |
| `Σ_residual` | ハンドラの操作節と `return` 節が発生させる追加の効果 |
| `Σ_after` | 捕捉されなかった効果と、ハンドラ側の追加効果を合わせた、適用後の効果 |

`Σ_handler` は捕捉する側の集合であり、ハンドラ本体の追加効果は `Σ_residual` に入れます。

```text
Σ_after = (Σ_before - Σ_handler) ∪ Σ_residual
```

捕捉は、どの効果宣言に属するどの操作か（operation identity）と、ソース上の対象計算の範囲を保って判定します。

タグの表示名だけで差集合を取り、同じタグを持つ別の効果まで除去してはいけません。

対象計算の外にある操作、異なる効果の操作、操作節・`return` 節からの操作は残します。

同じ操作を操作節から再度 `perform` する場合も、外側へ委ねる作用（forwarding）として `Σ_residual` に残ります。

[正しさ契約と証明専用関数](../compile-time/attributes.md#47-正しさ契約と証明専用関数)の `reml.handler-residual/1` は、この区別をoperation identity単位で保持します。

入れ子のハンドラについては、字句的範囲を確認する仕組み（scope-aware authority）が完成するまで捕捉効果を除去しない、という同節の制限も適用します。

たとえば、対象の効果をすべて捕捉し、ハンドラ側が何も効果を発生させなければ `Σ_after = ∅` です。

対象を完全に捕捉しても操作節でI/Oを行えば、その `io` は残ります。

`Σ_after = ∅` のとき、ハンドラ式を純粋な値として扱えます。

操作の戻り値が関数の場合、その関数を作る評価と後で呼び出す評価に適用する純粋性の範囲は F97 に記録しています。操作節と `return` 節が追加する効果は、[残余効果とハンドラ契約](#残余効果とハンドラ契約)の規則に従います。 実行台帳

追加効果のタグも潜在効果集合へ加え、上の残余計算へ含めます。

**診断・監査への記録。** `Σ_before` / `Σ_after` は `extensions.effects.sigma.*` と `audit.metadata["effect.syntax.constructs.*"]` に記録し、CI指標 `syntax.effect_construct_acceptance` / `effects.syntax_poison_rate` と連動させます。本項を算出基準の正本とします。

これらの記録キーと、型・効果の行や正しさartifactは役割が異なります。

現行producerでの記録範囲はF28で照合し、artifactがあるだけで診断・監査の出力まで実装済みとは扱いません。 実行台帳のF28

<a name="b-効果effectsの分類とタグ"></a>
<a name="効果effectsの分類とタグ"></a>

## 効果タグの分類

まず効果集合の記号とタグの分類を確認し、続いて表の「既定」の読み方を確認します。集合に含まれることと、その操作を利用できる条件を分けて読みます。

この節は、効果タグの分類と、一般の文脈での利用条件を示します。

処理系が追跡するタグ全体を `Σ`、ある式で生じ得るタグの集合を `effects(expr)` と書き、`effects(expr) ⊆ Σ` を算出します。

`Σ_core` は[コア効果集合](#b1-コア効果集合-σ_core)のコア効果、`Σ_system` は[システム拡張タグ](#b2-システム拡張タグ-σ_system)のシステム拡張タグです。

両者は全体 `Σ` に含まれます。

[標準ライブラリによる補助タグ](#b3-標準ライブラリによる補助タグ)の補助タグや、標準ライブラリ外の拡張タグも追跡・契約検査の対象であり、全体を[コア効果集合](#b1-コア効果集合-σ_core)/[システム拡張タグ](#b2-システム拡張タグ-σ_system)の列挙だけに限定しません。

従来の `Σ = Σ_core ∪ Σ_system` という説明は、[標準ライブラリによる補助タグ](#b3-標準ライブラリによる補助タグ)のタグも `Σ` の一部とする規則に合わせて整理しています。

本章でいう**補助タグ**は、標準ライブラリが操作を細かく区別するために付けるタグです。

**拡張タグ**は、標準ライブラリ外の拡張が導入するタグです。

「システム拡張タグ」は[システム拡張タグ](#b2-システム拡張タグ-σ_system)の分類名であり、この標準ライブラリ外の拡張タグと同じ意味ではありません。

表の「既定」は、そのタグがあるだけで一般の文脈から一律に禁止されるか、追加の境界を要するかを示します。

「許可」とある操作にも、`@pure` / `@no_panic`、test profile、Capability・Stage、個別APIの条件を適用します。

効果注釈に名前を書くこと、危険操作を `unsafe` 境界内に置くこと、実行権限を得ることを同一視しません。

タグは複数を併記でき、表の分類から許可条件の省略やタグ間の暗黙変換を導くことはできません。

<a name="b1-コア効果集合-σ_core"></a>

### コア効果集合 (`Σ_core`)

下表では、作用の種類を「意味」、利用条件を「既定」で確認します。効果タグを表示する順序の詳細は[効果行と Capability の表示順](#効果行と-capability-の表示順)にあります。

基本となるコア効果を次の順で列挙します。

「例」は作用を説明する断片であり、必要な束縛・型・APIを補わずに単独実行できる入力ではありません。

| 効果 | 意味 | 例 | 既定 |
| --- | --- | --- | --- |
| `write` | 共有状態と、呼び出しの外に漏れ得る束縛への書き込み、可変コンテナの更新 | モジュール直下の `var` への代入、`buffer[i] = x` | 許可 |
| `io` | I/O・時刻・乱数など観測可能な外部作用 | `print`, `readFile`, `now()` | 許可 |
| `panic` | 正常な値を返さず計算を中断 | `panic("...")`, `assert(x > 0)` | 許可（制限可） |
| `unsafe` | 型/メモリ安全を破り得る操作 | 原始ポインタ操作、未定義レイアウト cast | `unsafe` 内のみ |
| `ffi` | 言語外境界呼び出し | `extern "C" puts` | `unsafe` 内のみ |

効果名は、ソース、MIR、診断のいずれでも `write` です。`!{write}` は構文エラーになります。本節の列挙順は [効果行と Capability の表示順](#効果行と-capability-の表示順)（`write -> io -> panic -> unsafe -> ffi`）に一致させます。

タグの表示順であり、処理や式を実行する順序ではありません。

実行順は [評価の順序と短絡規則](../values/expressions.md#c9-評価の順序と短絡規則)に従います。

`unsafe` / `ffi` の具体的な境界は[FFI と unsafe ブロック](../boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)以降で確認してください。

<a name="b2-システム拡張タグ-σ_system"></a>

### システム拡張タグ (`Σ_system`)

下表では、作用の種類と一般の文脈での利用条件を確認します。直アクセスAPIの効果・監査情報との対応は[std.platform §2.4](../../libraries/std/platform/reference.md#24-効果タグと監査キー)、参照名と実装状況の読み分けは表の後の説明を参照してください。

OSや実行基盤に関わる作用を、次のタグで区別します。

API欄には操作群や参照名を示します。

`perform Thread.spawn/yield/join` の `/` は候補操作を並べる略記であり、一つのReml式ではありません。

個別の署名・target・実行可用性は参照先の契約で確認します。

| 効果 | 意味 | 主な API 例 | 既定 |
| --- | --- | --- | --- |
| `syscall` | OS システムコール直呼び出し | `std.platform.<os>.raw.*` | `unsafe` 内のみ |
| `process` | プロセス生成・制御・情報取得 | `std.system.process.spawn` | 許可（契約で制限可） |
| `thread` | OS スレッド生成・同期・制御 | `std.platform.system.process.create_thread` | 許可（契約で制限可） |
| `fiber` | 協調スケジューラ上の軽量スレッド | `perform Thread.spawn/yield/join` | 許可（契約で制限可） |
| `generator` | ジェネレータ逐次送出 | `perform Generator.yield` | 許可（契約で制限可） |
| `memory` | mmap/munmap/共有メモリ等 | `std.platform.system.memory.mmap` | `unsafe` 内のみ |
| `signal` | OS シグナル登録・送信・待機 | `std.platform.system.signal.send` | 許可（契約で制限可） |
| `hardware` | ハードウェア固有命令・性能カウンタ | `std.platform.system.hardware.rdtsc` | `unsafe` 内のみ |
| `native` | ABI/メモリ境界跨ぎのネイティブ操作 | `@intrinsic`, `std.interop.c.raw.*` | 許可（監査必須） |
| `realtime` | リアルタイム制御 | `std.platform.system.realtime.set_scheduler_priority` | 許可（契約で制限可） |
| `audit` | 監査ログ記録・参照義務 | `Diagnostics.audit_ctx.log`, `audited_syscall` | 許可（current contract では `@no_audit` による抑制不可） |
| `security` | セキュリティポリシー適用・検証 | `Capability.enforce_security_policy` | 許可（契約で制限可） |

`thread` はOSスレッド、`fiber` は協調スケジューラ上の軽量スレッドで、別の効果です。

`generator` は逐次送出を表します。

`mem` による一般の確保と `memory` によるmmap等の領域操作の区別は[標準ライブラリによる補助タグ](#b3-標準ライブラリによる補助タグ)で扱います。

複数の作用を持つAPIは、対応する複数のタグを保持します。

processの例は [std.system](../../libraries/std/system/reference.md)の `Command -> Result<Child, ProcessError>` へ同期しています。

旧参照名 `std.platform.system.process.spawn` は、引数・戻り値の異なる面として残っており、名前だけを置換して互換とみなしません。

ほかの既存参照名を含めたAPI階層と、[std.platform](../../libraries/std/platform/reference.md)のP30時点の移行候補記述との対応は実行台帳のF86で追跡します。

タグ分類表は、それらの参照名の全公開契約・全target対応が確認済みであることを示しません。

> **実装注記（2026-10-30）。** systemタグ、補助タグ、列挙外の選定ラベルについては、効果注釈として保持される入力があります。
>
> その受理を、未知Capabilityの登録やAPIの実装完了と解釈しません。
>
> 階層タグのsource表記や `unsafe` / `test` の検査経路にはF20/F27の差があり、タグを一律に同じ字句で書けるかは未確認です。
>
> `@no_audit` は[属性契約で撤回した未対応属性](../compile-time/attributes.md#6-未対応安全契約)であり、現行frontendも `language.attribute.unsupported` で拒否します。
>
> [可変性（write）とデータの不変性](bindings-and-ownership.md#a2-可変性writeとデータの不変性)のwrite収集不足F84、FFI境界F30、注釈/推論/許可集合F79等の差は保持し、ここで新しい許可規則へ合わせません。

<a name="b3-標準ライブラリによる補助タグ"></a>
<a name="stdlib_effect_tags"></a>

### 標準ライブラリによる補助タグ

下表は、補助タグの目的とAPI契約への入口を示します。個々の効果署名を確認し、属性による禁止条件と利用条件は[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)と読み合わせます。

補助タグは、標準ライブラリの操作を細かく区別するために使います。

コア・システム効果と同じく、効果集合に含めて契約を検査します。

たとえば `mem` は一般のヒープ確保・再配置、`memory` は[システム拡張タグ](#b2-システム拡張タグ-σ_system)のmmap等の領域操作であり、同じ作用を表す名前とはしません。

型検査がタグをラベルとして扱うことと、そのタグを公開契約に導入することは別です。

`@no_alloc` 等の禁止条件、Capabilityの効果scope、監査の条件は、それぞれの規則で照合します。

API名やlog levelが `debug` だから `debug` 効果を持つ、といった推測はしません。

以下は、タグの目的と現在の主な参照先です。

個々のAPIが持つ全効果は、参照先の署名・契約で確認してください。

| タグ | 目的 | 現在の主な参照先 |
| --- | --- | --- |
| `mem` | 一般ヒープ確保・再配置と `@no_alloc` の検査 | [std.collections](../../libraries/std/collections/reference.md)、[std.text](../../libraries/std/text/reference.md)、[std.math](../../libraries/std/math/reference.md)、[std.io](../../libraries/std/io/reference.md) |
| `debug` | デバッグ専用APIの副作用 | [std.collections](../../libraries/std/collections/reference.md)、[std.system](../../libraries/std/system/reference.md) |
| `trace` | 実行トレース・詳細ログ | [std.parse](../../libraries/std/parse/reference.md)、[std.system](../../libraries/std/system/reference.md) |
| `unicode` | Unicode正規化等の高コスト処理 | [std.text](../../libraries/std/text/reference.md)、[std.time](../../libraries/std/time/reference.md) |
| `time` | 高精度タイマ・時間計測 | [std.time](../../libraries/std/time/reference.md) |
| `runtime` | ランタイム状態・Capability Registryの参照 | [std.system](../../libraries/std/system/reference.md)、[std.concurrency](../../libraries/std/concurrency/reference.md) |
| `config` | 設定・スキーマの変更と検証 | [std.system](../../libraries/std/system/reference.md)、[std.encode](../../libraries/std/encode/reference.md) |
| `migration` | データ移行計画の適用 | [std.db / official.db.migration](../../libraries/std/db/reference.md) |
| `regex` | 正規表現エンジンの実行 | [std.text](../../libraries/std/text/reference.md) |
| `privacy` | 匿名化・マスキングの適用 | [std.system](../../libraries/std/system/reference.md) |
| `read` | 可変な格納位置にある現在値の読み取り | [`Slot` と `Buffer` の試験提供](../../libraries/std/collections/reference.md#20-slot-と-buffer-の試験提供) |
| `rc` | 参照カウントの増減 | [std.collections](../../libraries/std/collections/reference.md) |
| `jit` | JIT・動的コード生成 | [実行モード](../../compiler/execution/reference/execution-modes.md) |
| `test` | テストハーネス固有の副作用 | [std.testing](../../libraries/std/testing/reference.md)、[第一級test宣言](../boundaries/tests.md#b01-第一級test宣言) |
| `diagnostic` | 構造化診断の生成・収集・送出 | [std.errors](../../libraries/std/errors/reference.md)、[std.parse](../../libraries/std/parse/reference.md)、[std.system](../../libraries/std/system/reference.md) |
| `io.async` | 非同期I/O・I/Oイベントループとの協調 | [std.io](../../libraries/std/io/reference.md)、[std.net](../../libraries/std/net/reference.md) |
| `scheduler` | 言語構文からのタスク登録・待機 | [並行処理](suspended-computation.md#c61-非同期処理とタスク-async--await--spawn--join) |
| `io.blocking` | 呼出しスレッドを待機させ得るI/O | [std.io](../../libraries/std/io/reference.md)、[std.platform](../../libraries/std/platform/reference.md) |
| `io.timer` | timeout・deadline・timerの登録 | [std.concurrency](../../libraries/std/concurrency/reference.md) |
| `net` | DNS・接続・ネットワーク送受信 | [std.net](../../libraries/std/net/reference.md) |
| `plugin` | pluginの解決・検証・登録・activation | [std.parse](../../libraries/std/parse/reference.md)、[公式プラグイン](../../libraries/plugins/official-plugins-overview.md) |
| `observe` | 構造化loggingの送出・flush | [std.observability](../../libraries/std/observability/reference.md) |

旧版の「3.1」「3.7」等は、標準ライブラリ再編前の章番号でした。

表は現在の正準章への導線に置き換えています。

`observe` は[`std.observability`](../../libraries/std/observability/reference.md)の公開契約にあるタグを、この一覧に追記したものです。

表のタグはそれぞれの定義に従って区別します。表にないタグの同義関係や利用条件は、個別の契約で確認します。

これらは `EffectTag` として効果集合に保持し、`allows_effects` / `effect_scope` の検査でも対象にします。

標準ライブラリ外で新タグを導入する場合は本節へ追記し、関連章との整合を必須とします。

ただし、言語の効果行とCapability ID、descriptorの効果scopeは区別して読みます。

[`std.system` の効果スコープの正準化](../../libraries/std/system/reference.md#2121-effect_scope--declared_effects-の正準運用)には `io.async` / `runtime.async`、`memory` / `mem` の置換があり、本章の区別や現在のregistryのscopeとの対応を実行台帳のF87で照合します。

この差を解消するために、タグを黙って同一視しません。

> **実装範囲と履歴（Phase 3-7）。** 旧メモでは、内部 `MigrationPlan` の利用時だけ `migration` 効果を発生させ、`--features experimental_migration` を明示してBetaでopt-inする方針でした。
>
> 現在もCargo featureと、`runtime/core/src/config/migration.rs` のfeature付き公開は存在します。
>
> 公開migration APIの配置・package依存・APIごとのfeature要件は [std.db](../../libraries/std/db/reference.md)を参照してください。
>
> 内部モジュールと公開APIを同じ面とはせず、効果注釈に `migration` と書くことを、Cargo featureやpackage依存の有効化と解釈しません。
>
> 今回feature付きビルドや移行処理は実行していません。

<a name="f3-拡張効果タグの扱い"></a>

### 拡張効果タグの扱い

コアの基本タグ、拡張タグの提供元、利用可能性の確認を順に読みます。

コアで直接追跡する基本集合は、`write` / `io` / `ffi` / `panic` / `unsafe` の5種類です。[標準ライブラリによる補助タグ](#b3-標準ライブラリによる補助タグ)やサブ効果、、標準APIごとの分類は、それぞれの定義と併せて読みます。

この5種類の列挙だけを、処理系で扱う全タグや、全APIの実装・実行可否の一覧とはしません。

プロジェクト固有のタグは標準ライブラリまたはプラグインが提供します。処理系は、effect rowと、具体的なCapability IDを持つ `@requires_capability(...)` の拡張検査を通じて利用を統制します。

タグの綴り、Capability ID、descriptorのscopeは同じ識別子とは限らず、名前だけで相互の別名関係やgrantを推測しません。

たとえば、解決済みの [音声プロファイル](../../runtime/profiles/audio/reference.md)の操作は `audio` 効果を持ちます。機器なしの波形処理もこの効果を持ちますが、機器への出力には `audio.output`、入力には `audio.input` の許可を別々に検査します。ファイルから曲を開くときと録音を保存するときには `io` と `io.blocking`、窓の待機を解除する予約には `gui` も加わります。

構文と語彙の対応はF27・F87、登録・Stage・grantはF34で照合します。

**提供範囲の読み方。** 利用者が効果行にタグを書いて静的に受理されることと、そのタグを提供する標準ライブラリ/プラグイン・runtimeが利用可能であることは別です。

同名IDへのgrantの受理だけで、Registryへの登録や全engineの実行対応を確認したことにもなりません。

<a name="c-属性アトリビュートによる効果契約宣言"></a>
<a name="属性アトリビュートによる効果契約宣言"></a>

## 属性が要求する効果契約

属性の構造と対象は[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)で確認します。以下では、効果の禁止、値の破棄への警告、最適化要求を表で読み分け、例と確保・Stageの契約へ進みます。

関数の効果集合と、属性による契約は区別します。効果集合は、その関数で生じ得る作用を型・推論と結び付けて扱います。

属性は、禁止する効果、戻り値の利用、Capabilityの条件、最適化への要求などを指定します。属性を付けるだけで、関数の効果を消したり、実行権限を得たりすることはありません。

属性の正準名・引数・適用対象・検査phase・stabilityの正本は [属性契約](../compile-time/attributes.md)です。

次の表は、本章で使う属性の役割をまとめたものです。すべてを一つの関数へ重ねて付けることを勧める一覧ではありません。

| 属性 | 契約の役割 | 違反または利用時の扱い |
| --- | --- | --- |
| `@pure` | `Σ` の全効果を禁止する | 純粋性違反を `effects.purity.violated` として診断する |
| `@no_panic` | `panic` / `assert` による非全称な中断を禁止する | 推移的な効果行の `panic` を検査する |
| `@no_alloc` | 動的ヒープ確保がないことを保守的に検査する | ExperimentalのMIR契約。後述の要約で `NoAlloc` だけを成功させる |
| `@async_free` | `io.async` と `scheduler` を禁止する | 共通の効果検査器で両方のタグを検査する |
| `@no_blocking` | `io.blocking` を禁止する | 共通の効果検査器で該当タグを検査する |
| `@no_timer` | `io.timer` を禁止する | 共通の効果検査器で該当タグを検査する |
| `@must_use` | 戻り値の使い忘れを警告する | 選定対象の関数または型から得た値を、末尾以外の式文で破棄した場合に診断する |
| `@inline` | backendへ最適化を要求する | inlineの実施や観測可能な挙動の変更を言語保証にしない |

禁止する効果の違反は型エラーに相当する診断とし、効果名・発生位置・修正の手がかりを含めます。未使用値の警告や最適化要求とは別の契約です。

`@must_use` では、明示的な `let _ = expr` を意図的な破棄として扱います。dynamic alias・高階値・未解決method dispatchへの伝播を推測しません。対象と範囲は [discard契約](../compile-time/attributes.md#46-discard契約)を参照してください。

次は `@pure` を付けた完全例です。値をそのまま返す関数を呼び、`main` は42を返します。`@pure` は本体の効果を検査する指定であり、返す値を変更する指定ではありません。

```reml
@pure
fn effect_contract_sample(value: i64) -> i64 = value

fn main() -> i64 = effect_contract_sample(42)
```

次は拒否される入力です。`println` が `io` 効果を持つため、`effects.purity.violated` を期待します。`print` / `fold` の前提を要する旧例から、純粋性違反だけを確認できる入力へ整理しています。

```reml
@pure
fn announce() -> () { println("x") }
```

[成功例](../../tests/conformance/documents/spec/1-3-effects-safety/pure_contract.reml)と[拒否例](../../tests/conformance/documents/spec/1-3-effects-safety/pure_contract_rejected.reml)は、それぞれ本文と同一です。現行frontendで成功例の静的検査と補助MIRの42、拒否例の上記診断とMIR未発行を確認しています。

未使用値の選定対照では、`effects.contract.must_use` はwarningであり、MIRが発行されました。警告による終了状態を、契約エラーで成果物を拒否した状態と同一視しません。

全engine・全呼出し形での適合を示すものではなく、効果の収集・境界の差はF31/F79/F84等で追跡します。 実行台帳のF31・F79・F84

**確保と最適化の契約。** `@no_alloc` は、最適化の結果として偶然確保が消えることを意味しません。規定済みMIR入力を `NoAlloc / MayAlloc / Unknown` に保守的に要約し、`NoAlloc` だけを成功させます。

collection/text growth、`mem` 効果、未知extern・indirect call、未知artifact summaryは `effects.contract.no_alloc` で停止します。`reml.allocation-summary/1` / `reml.allocation-source/1` とbody digestを介して、要約と根拠をconsumerへ伝えます。

推移的な要約とconsumerの検査は [`@no_alloc`](../compile-time/attributes.md#44-no_alloc)を参照してください。属性のExperimentalというstabilityと、APIのCapability Stageは別の軸です。

`@inline` / `@inline("always")` / `@inline("never")` は、それぞれLLVMの `inlinehint` / `alwaysinline` / `noinline` への要求です。直接再帰への要求は `backend.inline.unsupported_recursive` で拒否します。

frontendが属性をTyped/MIRに保持することと、backendが要求を処理し、その結果を実行できることは別に確認します。

**純粋性とStageの診断。** Capability RegistryのStage契約が有効な環境では、一つの呼出しについて、効果の禁止条件とStage条件を別々に検査します。両方に違反する場合、`effects.purity.violated` に加え `effects.contract.stage_mismatch` が併発し得ます。

たとえば `AtLeast(Stable)` を要求するAPIをbetaの制約下で使うStage違反は、`@pure` の有無だけで解消しません。条件と監査は [std.system §22](../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)を参照してください。

> **履歴と確認範囲。** 旧Phase 4の方針は、上記2コードを `diagnostic_keys` へ登録し、監査の `effect.stage.required/actual` で追跡するものでした。今回の選定入力で両診断・全監査経路の実装完了を確認したという意味ではありません。
>
> stableと宣言したlocal効果をbeta設定下で使う `@pure` の対照では、純粋性の診断だけを観測しています。
>
> Registryのidentity・grant・Stageと効果行の対応は実行台帳の F34・F79 で追跡します。 実行台帳のF34・F79

### 注釈による効果の検査

**注釈と検査。** 双方向型付けでは、注釈から得られる期待情報と、式から推論した情報を照合します。注釈がある箇所では、この情報を使って効果検査を厳密化します。

宣言した集合・推論した集合・許可集合の適用先と、省略や不一致をどう扱うかは[純粋性のデフォルト (Pure by Default) と値制限](#a1-純粋性のデフォルト-pure-by-default-と値制限)、[属性が要求する効果契約](#c-属性アトリビュートによる効果契約宣言)、[DSL エクスポートの効果境界](../boundaries/dsl.md#f2-dsl-エクスポートの効果境界)を併せて確認します。

<a name="b5-効果宣言とハンドラ構文実験段階"></a>
<a name="効果宣言とハンドラ構文実験段階"></a>

## 効果の宣言・発生・捕捉

受理と実行時の防御の区分は[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)も参照してください。

操作の宣言と捕捉には代数的効果の実験構文を使います。有効化条件は[実験構文の有効化条件](#e2-効果宣言とハンドラ-zalgebraic-effects)を参照してください。

関数の効果を記録する注釈と、実行を中断・再開する操作を区別してください。

| 対象 | この章での位置付け |
| --- | --- |
| `fn ... -> Type !{effects}` | [宣言の種類](../source/modules.md#b4-宣言の種類)で説明した現行の効果注釈。効果集合を記録する |
| `effect` / `perform` / `handle` / `resume` | 本節の実験構文。操作の宣言・発生・処理・継続の再開を表す |
| 未処理操作・不正な再開の実行時防御 | 構文の安定性とは別に守る契約。[A′・E.2](effects.md)を正本とする |

機能の安定化時期を、過去の「Phase 3」という呼称だけから判断しないでください。[^effects-syntax-poc-phase25]

構文・型検査の受理、MIR生成、各engineでの実行、検証artifactの受理は別の段階です。

本節の実験構文が受理されても、公開実行pipelineの全engineで同じ結果になるという保証にはなりません。

合法なワンショット再開の失敗などは実装差として追跡し、実験機能だから任意に失敗してよいという規則にはしません。

### 効果の宣言（`effect`）

属性の対象と引数は[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)、Stageと権限の対応は[Stage と Capability の整合](#stage_and_capability_consistency)で確認してください。

`effect Name : tag` は、名前を持つ操作集合を宣言し、発生時に記録する効果タグへ結び付けます。

以下は、`log` と `ask` を持ち、`io` タグを記録する `Console` の宣言例です。

```reml
@effect_stage("experimental")
@effect_realm("io.console")
effect Console : io {
  operation log : string -> ()
  operation ask : string -> string
}
```

`operation` には型注釈が必須です。

`ask : string -> string` は文字列を引数に取り、継続が再開されると、呼び出し側の `perform` 式が文字列を受け取ります。

この戻り値型と `resume` へ渡す値の型は一致しなければなりません。

操作の戻り値型と、ハンドラ全体の結果型は別に扱います。

**宣言metadataと権限。** 正準sourceでは `@effect_stage` と `@effect_realm` を組にして指定します。

stageは `experimental` / `beta` / `stable`、realmは非空の名前です。

`local` はハンドラ内で閉じる計算効果を表し、環境から与える操作権限（ambient capability）を要求しません。

それ以外のrealmはCapability Registryで正準capability IDへ解決し、stage不一致・grant不足・未知realmを拒否する契約です。

`io` のような効果タグを書くだけで権限が与えられるわけではありません。

上の `io.console` の例には、利用するAPIの `@requires_capability(id: "io.console", stage: "experimental")` と、compile/runtimeにおける同じIDへのgrantが必要です。

metadata、要求、実際のgrantは別の情報であり、stage・realm・tag・provenance・capability IDをAST→Typed→MIRを通じて保持します。

属性の型と対象は[属性契約](../compile-time/attributes.md)、効果と権限の関係は[効果宣言と Capability 連携](#e21-効果宣言と-capability-連携)を参照してください。

inlineの `stage Experimental` 形式は正準構文ではありません。

**互換入力。** 属性なしの宣言はexperimental互換laneでのみ扱います。

互換入力では由来に `legacy-inferred` を記録します。解決できたタグの realm は `runtime`、解決できないタグの realm は `legacy-unresolved` です。未解決のタグから実行権限を推測しません。

strict/release laneではmetadata欠落を `effects.declaration.metadata_invalid` で拒否します。

現行frontendの `--build-profile release` / `production` と、この規則の照合範囲はF34に記録します。 実行台帳のF34

### 効果の実行（`perform` / `do`）

効果の加算は[効果発生と潜在効果集合](#effect_emission_and_latent_set)、通常の評価順は[評価の順序と短絡規則](../values/expressions.md#c9-評価の順序と短絡規則)も参照してください。

正準の呼出しは `perform EffectPath::operation(args)` です。

次の `greet` は上のConsole宣言と必要なgrantを前提とし、`ask`の結果を次の処理に使います。

```reml
@requires_capability(id: "io.console", stage: "experimental")
fn greet() -> string {
  let name = perform Console::ask("name?")
  perform Console::log("hi " + name)
  name
}
```

操作を発生させる式は対応するタグを効果集合へ加え、`@pure` などの検査対象になります。

ハンドラで完全に捕捉しても、ハンドラ側が発生させる効果は残ります。

引数は通常の関数呼出しと同じく左から右へ評価し、すべての引数の評価が成功した後に操作を発生させます。[^effects-sigma-poc-phase25]

**旧 `do` の扱い。** [RCLP-D004 の初期決定](../decisions/language-profile.md#rclp-d004-effect-invocation)では読み込み専用の互換候補でした。正準profile version 6以降の効果操作には `perform` を使います。ループ本体を区切る `do` は [ループ式](../values/expressions.md#ループ式-while--for) に従います。

「どちらも意味は同じなので使える」という案内にはしません。

[形式文法（EBNF）](../grammar/grammar.md)は `PerformExpr` と正準の `::` 選択へ同期し、`DoExpr`は退役した履歴として残します。

制御構文と実装の照合は F15 に、パスと項目選択の設計は [RCLP-D013](../decisions/language-profile.md#rclp-d013-root--static-selection--runtime-member--witness) に記録しています。 実行台帳のF15

静的検査と実行時防御を分けます。

未知のeffect/operation、必要なhandlerやoperationの不足、`return`節の`resume`、閉じていない残余効果はfrontendの診断対象です。

未処理操作と不正な再開にはruntimeでも防御を置きます。

静的検査が通ったことだけで、これらの規則への適合を確認したことにはなりません。

実装との差はF32〜F34に分けて記録します。 実行台帳のF32・F33・F34

旧本文には「nested handlerのresume/non-resumeをAOTとMIRで検証」とする記録があります。

これは過去の確認範囲として残し、現在の全入力・全engineの互換や構文のstable昇格へ広げません。

今回のfrontend・補助MIR比較は後述の範囲であり、AOT/JITの再検証はしていません。

### 効果の捕捉と処理（`handle ... with`）

静的検査と実行時の防御は[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)、未対応の再入属性は[未対応安全契約](../compile-time/attributes.md#6-未対応安全契約)で確認してください。

`handle target with handler Effect { ... }` は、`target`の計算中に発生する操作を捕捉します。

次は `greet` を処理する**式の断片**であり、実際には関数本体などの式を置ける位置に書きます。

この断片を実行するには、`Console` と `greet` の定義、および必要な grant を用意します。

```reml
handle greet() with
  handler Console {
    operation log(msg, resume) {
      println("LOG: " + msg)
      resume(())
    }
    operation ask(prompt, resume) {
      resume("Reml")
    }
    return value {
      value
    }
  }
```

- **操作の捕捉。** `operation log(msg, resume)` のpayloadは `string`、末尾の `resume` は捕捉した継続を再開する束縛です。`Unit -> R` の操作ではUnitのpayload引数を省き、`operation next(resume)` とします。宣言にない操作の節は未知operationとして拒否します。ハンドラが覆わない宣言済み操作の外側への伝播と、`@handles`で完全性を要求する場合の検査を区別します。
- **正常な完了。** `return value { ... }` は、捕捉対象の計算が通常の値を返したときにその値を処理します。省略時は値をそのまま返します。この節からの `resume` は `effects.handler.resume_in_return` となります。
- **対象の計算からの脱出。** `target` の中の `return` と `try` の失敗は、`handle` を書いた関数から戻ります。`break` と `continue` は、`handle` を囲むループに働きます。`handle` の値にはならず、ハンドラの `return` 節も通りません。操作の後で再開した計算から抜けるときは、`resume` を待つ節の残りを実行せず、節の `defer` を内側から実行してから抜けます。
- **節の中の早期脱出。** 操作節と `return` 節の値は、本体の末尾の式で決まります。節の中の `return` は `effects.handler.return_in_clause`、`try` は `type.propagate.outside_boundary` で拒否します。節の中に書いたラムダの本体では使えます。
- **再開。** `resume(v)` は中断したperform地点へ `v` を渡して計算を再開します。`resume(v)`式自身の結果は、その再開先が完了した値です。操作へ返す `v` と、ハンドラの操作節が最終的に返す値を混同しないでください。
- **継続の放棄。** 操作節が `resume` を呼ばず値を返すと、中断した計算はその地点で終了します。抜けるスコープで登録済みの `defer` を内側から逆順に一度ずつ実行します。再開した計算が同じハンドラの後続操作で放棄された場合は、後続の操作節の値が待機中の `resume` の結果になります。その放棄ではハンドラの `return` 節を呼びません。
- **回数と失敗。** 捕捉した継続は一回だけ再開できます。操作節が互いに排他的な枝を持つ場合は、選んだ枝で実行した呼び出しだけを数えます。同じ継続を既に再開したと静的に分かる場合は、二回目の呼び出し位置を `effects.handler.invalid_resume` で指します。実行時に分かる二回目の再開、許可のない並列再開、null resumeにも同じ診断を使います。未処理操作は `effects.handler.unhandled_operation` を報告します。`@reentrant` は現在 `language.attribute.unsupported` です。

次は、環境のI/O権限を使わず、再開時に渡す値と再開後の結果を区別する**実験契約の確認例**です。

```reml
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state {
  operation next : () -> i64
}

fn computation() -> i64 {
  let value = perform Counter::next(())
  value + 1
}

fn main() -> i64 =
  handle computation() with
    handler Counter {
      operation next(resume) {
        let completed = resume(40)
        completed + 1
      }
      return value { value }
    }
```

仕様上は、perform地点が40を受け取り、`computation`が41を返し、その41を `completed` が受け取ります。

操作節でさらに1を加えるため、mainの期待値は42です。

操作節を単に `42` とする再開なしの対照例では、中断した `computation` の残りを実行せず42を返します。

> **実行例の提供範囲。** `--experimental-effects` を指定した公開 MIR と Darwin arm64 の LLVM AOT で、上の例の戻り値が42になることを確認しました。 [実行例](../../tests/conformance/documents/spec/1-1-syntax/effect_resume_contract.reml) 再開と後始末の検証

<a name="e26-効果行の整列とハンドラ合成順序"></a>
<a name="effect_line_ordering"></a>
<a name="効果行の整列とハンドラ合成順序"></a>

### 操作の評価順・ハンドラ探索・継続の再開

効果行の表示は[表示順の規則](#効果行と-capability-の表示順)に従います。

**評価とハンドラの探索。** 正準の呼出しは `perform EffectPath::operation(arg1, arg2, ...)` です。`Effect` の解決後、引数を左から評価し、すべてが成功したら対応する効果タグの追加とハンドラ探索へ進みます。

引数評価が途中で失敗した場合は、後続引数の評価やその操作のハンドラ処理へ進みません。

評価の基礎は [評価の順序と短絡規則](../values/expressions.md#c9-評価の順序と短絡規則)、操作の構文は [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)に従います。

ハンドラは内側から探索します。構造だけを示す疑似表記では、`handle (handle expr with handler E { ... }) with handler E { ... }` の内側が先です。

従来の `handle h1 do handle h2 do expr` は、この探索順を説明していた旧表記であり、現在の入力例としては使いません。

**再開とハンドラ側の結果。** `resume(v)` は捕捉した継続を `v` で再開します。再開先の計算が完了した値が、`resume(v)` 式の値として操作節（operation clause）へ返ります。

操作節が最終的に返す値は、ハンドラ側で合成する結果です。

同じ値を元のperform地点へ二重に通常returnしてはいけません。

次の二つは、宣言・対象計算を省いた操作節の断片です。`operation get(resume) { let result = resume(1); result }` はperform地点へ `1` を渡して再開し、再開先全体の完了値を `result` として受け取ります。

`operation get(resume) { resume(1) }` は、その完了値をそのままハンドラの結果として返します。

**外側の変数の共有。** 対象計算と各節は、`handle` の外側で宣言した `var` と、`&write` で受け取った借用先を外側のコードと共有します。どこで代入しても、以後の節、再開した計算、`handle` を終えた後の外側から新しい値が見えます。

継続を再開しても、再開せずに放棄しても、代入は巻き戻りません。

再開はワンショットが既定です。同じ継続の複数回再開は `effects.handler.invalid_resume` となります。

`@reentrant` は現在unsupportedであり、付けても複数回再開できません。

`return` 節での再開は `effects.handler.resume_in_return` として禁止します。

静的検査と実行時防御の分担は[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)に従います。

補助MIRの選定入力では内側探索と引数の左からの評価を確認しましたが、[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)に記録した継続の再開後に制御が戻る挙動と実装の差は F32 で追跡します。 実行台帳のF32

<a name="43-handlerと残余効果"></a>
<a name="handlerと残余効果"></a>

## 残余効果とハンドラ契約

属性の宣言、完全な捕捉の成立条件、捕捉後に残る効果を区別して読む。

`@handles(E, ...)` は、列挙した効果を完全な字句的handlerで捕捉するという契約である。

属性自体が操作を捕捉するわけではない。

引数は、同一moduleで解決できる効果のidentityである。

対象関数内の `handle ... with handler E` または `handler E` 宣言が、Eの全operationを実装していなければならない。

選定対象は通常関数・impl内の関数・handlerである（[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)）。

捕捉と、その後に残る効果の検査を分ける。

残余効果は、handlerの外側へ伝わる効果を指す。

1. handlerが処理する式（target）について、完全なhandlerで捕捉できた操作の効果を取り除く。
2. 操作節と `return` 節が追加する効果を残余へ加える。操作節からの再perform（forwarding）は、このhandlerで捕捉済みとは数えない。入れ子のhandlerは内側から計算する。
3. 宣言した効果を実際には捕捉できない場合や、宣言した効果がhandler外・forwardingにより残る場合は、`@handles` の契約を満たさない。

全operationの実装を確認しても、他の効果まで消えたことにはならない。たとえば、Eを捕捉する操作節で別の効果を使えば、その効果は残る。

`@dsl_export(allows_effects: [...])` による公開境界では、**残余集合が許可集合の部分集合**でなければならない。

許可集合と省略時の扱いは[DSL エクスポートの効果境界](../boundaries/dsl.md#dsl_export_effects)、捕捉・許可・`@pure` の違いは[`@handles` と契約検査](#e23-handles-と契約検査)を参照する。

最初の選定範囲は、閉じた効果行（closed effect row）、同一moduleの名前付き効果、全operationを覆う字句的handlerである。

open effect row、多相的な効果、動的なhandlerの注入、operation単位の属性指定へ保証を広げない。

部分的なforwardingなど、選定済みの意味を証明できない形を成功artifactへ流してはならない（[RACM-D004](../compile-time/decisions/RACM-D004-handles-residual-effects.md)）。

同じ操作の再発生は、再開へ渡す値を評価する間に起きた場合も残余効果に含む。

<a name="e23-handles-と契約検査"></a>

### `@handles` と契約検査

まず捕捉を約束する属性の条件を確認し、残余効果の許可と純粋性の検査へ進みます。

`@handles(Console, ...)` は、列挙した効果を完全な字句的ハンドラで捕捉するという契約です。列挙する効果の集合を `Σ_handles` と書きます。

属性を付けるだけで操作を捕捉するわけではなく、関数内の `handle ... with handler` またはhandler宣言が、対象効果の全operationを実装する必要があります。

対象・選定済みの意味は [handlerと残余効果](#43-handlerと残余効果)を参照してください。

捕捉・許可・純粋性の検査を分けます。

| 契約 | 検査する条件 |
| --- | --- |
| `@handles(E, ...)` | 列挙した効果の全operationを覆う字句的ハンドラを確認する。不完全なハンドラは契約を満たさない |
| 残余効果の許可 | `Σ_after ⊆ allows_effects` を要求する。`@dsl_export(allows_effects: [...])` による境界が該当する |
| `@pure` | 原則は関数本体の効果 `Σ_body = ∅` を要求する。完全捕捉後の `Σ_after = ∅` を証明できる場合も許容する |

操作節からの再performや `return` 節の効果は `Σ_after` に残ります。捕捉対象をすべて実装したことと、残余効果が空であることを同一視しません。

許可集合を超える残余には `effects.handles.contract_mismatch` を報告します。

DSL公開の許可集合と省略時の扱いは [DSL エクスポートの効果境界](../boundaries/dsl.md#dsl_export_effects)で定めます。

open effect rowとoperation単位の `@handles` 指定は未選定です。

> **検査の範囲。** 通常関数経由の捕捉と、効果タグと操作名をつなぐ検査は F33・F79 の記録を参照してください。 実行台帳

<a name="属性の拡張"></a>

### 実験構文に付ける属性

捕捉と残余効果の区分は[handlerと残余効果](#43-handlerと残余効果)も参照してください。

実験構文に関係する属性の責務は次のとおりです。

属性を付けるだけで、操作の実装や権限が生成されるものではありません。

- `@handles(Console, ...)` は関数またはhandlerに付け、対象effectの全operationを覆う字句的handlerによる捕捉を要求します。操作節やreturn節が発生させる効果、同じ操作の再perform（forwarding）は残余効果に含まれます。`@pure`で許す完全捕捉と残余集合の計算は[`@handles` と契約検査](#e23-handles-と契約検査)を参照してください。
- `@requires_capability(id: "io.console", stage: "experimental")` は必要な具体的capability IDと最低stageを利用APIへ要求します。同じstageの別IDや、共通の `runtime.experimental` という名前だけで個々の権限を満たすとはみなしません。
- `@effect_stage` / `@effect_realm` は効果宣言自身に付けるmetadataです。関数に付ける `@requires_capability` とは対象が異なります。

handlerの完全性と残余集合の検証artifactは[属性契約の効果契約](../compile-time/attributes.md)へ委ねます。

nested handlerについては、runtimeの実行範囲と、lexicalな継続ownerを封印できるartifactの選定範囲を区別してください。

### ハンドラの再配置

**再配置と修正候補。** ハンドラの再配置には `Σ_after` が変わらないことを要求し、捕捉順序の差異は `effects.contract.reordered` として通知します。

効果集合が同じことだけでは、戻り値や作用の実行順まで同じとはいえません。上の探索・再開規則と評価順も保つ必要があります。

この通知は [std.errors §8.12のEffectプリセット](../../libraries/std/errors/reference.md#812-effect-プリセット)に従います。

この検証で確認したのは、上に挙げた入力の挙動です。ハンドラの再配置、各表示経路、複数回再開の防御はそれぞれ確認します。

<a name="42-capability-identity"></a>
<a name="capability-identity"></a>

## Capability の要求と付与

IDの形式、要求するstage、同一IDのgrant、成果物に保持する情報を順に確認する。

`@requires_capability` は、正準のcapability IDと必要なstageの組を要求する。

正準形は `@requires_capability(id: "net.connect", stage: "stable")` であり、`id` と `stage` は必須の名前付き引数である。

付与対象は[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)の `Function, Test` に従う。

IDはASCIIのsegmentを `.` で接続した値とする。

各segmentは英小文字で始まり、続く文字には英小文字・数字・`_`・`-`を使える。空のsegment、大文字、非ASCII文字、wildcardを含めない。

たとえば `net.connect_2-v1` はこの形式に従い、`Net.connect` や `net..connect` は従わない。

ドットを含むからといって、親IDのgrantが子IDにも通用するという階層規則を推測しない。

`stage` は `experimental` / `beta` / `stable` のいずれかである。

要求を満たすには、次の両方が必要となる。StageとCapability全体の整合は[Stage と Capability の整合](#stage_and_capability_consistency)も参照する。

| 照合する条件 | 必要なこと |
| --- | --- |
| compile stage context | コンパイル時のstage条件が、要求したstageを満たす |
| runtime capability grant | **同一ID**のgrantがあり、そのgrantのstageが要求を満たす |

同じstageでも、別IDのgrantは代用できない。

両方の比較に、[std.system §22](../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)の成熟度の順序 `Experimental < Beta < Stable` を用いる。権限属性用のコンパイル Stage を明示した場合はその値を使い、省略時は実行プロファイルの Stage を参照する。公開 `reml run --capability ID` は、指定した正準 ID を既定の `Stable` grant としてフロントエンドへ渡す。

複数の `@requires_capability` はANDであり、すべての要求を満たさなければならない。同一IDの重複指定は拒否する。

別IDの要求をORへ読み替えたり、effect名やrealmからこの属性の要求IDを暗黙に導出したりしない。

source、Typed、MIR、`reml.capability-requirement/2`、backend/runtimeのgrant検査は、同じIDとstageの組を用いる。

MIR/wireでは要求先の `target`、`id`、要求した `stage`、`compile_grant_stage`、`runtime_effective_grants` を区別して保持する。

コンパイル時のStage不足は `capability.attribute.compile_stage_insufficient` とし、要求Stage、適用Stage、および設定元を示す。実行時の付与については、同一IDが利用できないときの `capability.attribute.grant_missing` と、同一IDの付与Stageが低いときの `capability.attribute.grant_stage_insufficient` を区別する。後者では要求Stageと付与Stageを表示する。診断の `extensions["capability.requirement"]` は `id`、`phase`、`required_stage`、`actual_stage` と、コンパイル時の設定元 `source` を保持する。

MIR/wireの `compile_grant_source` はコンパイルStageの設定元を保持する任意の項目である。MIRとLLVMが成果物を検査する際にもコンパイルStage不足、同一IDの欠落、付与Stage不足を区別する。MIRの関数呼び出しは実行要求の同一IDとStageを照合する。MIR実行器の `--capability ID@STAGE` でStageを指定でき、IDのみの付与はStableを使う。

ネイティブAOT（LLVM、QBE、Cranelift）とLLVM JITでも、関数の入口で起動元の付与を照合する。`reml run` は実行要求の `--capability` から付与を渡す。ネイティブAOT実行ファイルを直接動かすときは、起動元が `REML_LAUNCH_CAPABILITIES=test.read@beta,test.write@stable` の形で付与を指定する。実行ファイルはモジュール初期化より前に付与を取り込む。複数のIDはコンマで区切り、同一IDが重複した場合は最も高いStageを使う。設定が空、または形式が不正なら付与は空になる。`reml run` は `--capability` から得た付与を使い、同じ環境変数に対する `--env` 指定や継承値より優先する。

必要な同一IDがない場合は `execution.capability.denied`、同一IDのStageが低い場合は `execution.capability.stage_insufficient` を返す。後者は必要なStageと実際の付与Stageを示す。いずれの場合も関数本体に入る前に失敗し、呼び出し元で登録済みの後始末を実行する。

Core WasmとWASI commandでも、ホストから受け取った付与をモジュール初期化より前に確定し、関数入口で同じ照合を行う。Core Wasmにはホストの付与を取り込む内部の起動境界があり、WASI commandはホストが設定した `REML_LAUNCH_CAPABILITIES` を取り込む。 [Coreの起動境界](../../compiler/backend/wasm/reference.md#3-core-module-contract) [WASI commandの起動境界](../../compiler/backend/wasm/reference.md#5-wasi-02-command-contract)

記録されたgrant情報があることだけを理由に、受理側で必要な照合を省略してはならない。

MIRに権限属性が残っている場合、対応するIDとStageの要求が欠落しているか一致しなければ成果物を拒否する。

IDを持たないv1 artifactは意味を推測してv2へ昇格せず、legacy schema診断で拒否する。IDやstageが欠けた情報を、同じstageに見える別の要求で補完しない。

`@cfg(capability: "net.connect")` はコードの採否、`@requires_capability(...)` は採用したコードが要求する条件を表す。

cfg条件の集合にIDがあることは、同一IDのruntime grantがあることを意味しない。逆に、grantを渡してもcfgの集合へIDを自動追加したことにはならない。

> **実行経路。** 同一 ID と Stage の条件は、公開 MIR・LLVM AOT・ORC の選定した入力で確認しています。プロバイダーの提供は個別の Capability 契約に従います。 C22・C41 の検証

<a name="e21-効果宣言と-capability-連携"></a>

### 効果宣言と Capability 連携

宣言の読み方、属性・タグ・権限の役割、metadataの保存と互換入力を順に確認します。

効果宣言では、Stageとrealmを属性で明示します。次は、ローカルな計算効果の**宣言断片**です。

実行して値を得るには、操作を発生させる式と、その操作を扱うハンドラが別に必要です。

```reml
@effect_stage("experimental")
@effect_realm("local")
effect State : state {
  operation get : () -> int
}
```

`State` は効果の名前、`state` は効果集合へ記録するタグ、`get` は操作の名前です。`operation get : () -> int` は、操作へ `Unit` を渡し、再開時に `int` を受け取る型を示します。各operationには型注釈が必要です。

操作の入力・再開値の型と、ハンドラ全体の結果型を区別してください。

ハンドラの書き方と再開規則は [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)および本節の後続項で扱います。

属性・タグ・権限の役割は次のとおりです。

Stageの宣言自体が権限の付与になるわけではありません。

| 項目 | 意味と条件 |
| --- | --- |
| `@effect_stage("experimental")` | 効果のStage。`experimental` / `beta` / `stable` のいずれかを指定する |
| `@effect_realm("local")` | 効果を扱う領域。空でない名前を指定し、`effect_stage` と組にする |
| 効果タグ | 効果集合の分類。タグ名だけからruntimeの権限を推測しない |
| Capability ID | `local` 以外のrealmについてRegistryで解決する正準の権限識別子。要求とgrantは同じIDで照合する |

**realmと明示grant。** `local` は、ソース中のハンドラ内に閉じる計算効果であり、実行環境から与えられる権限（ambient capability）を要求しません。これは操作の処理を省略できるという意味ではありません。

`local` 以外では、Capability Registryでrealm / tagから正準のCapability IDを解決し、要求Stageと明示grantを検査します。

利用者が定義した効果であっても、未知realmやmetadataの不整合を理由なく検査から除外しません。

効果宣言のmetadata、APIが要求する `@requires_capability(id: ..., stage: ...)`、compile時・runtimeのgrantを分けて扱います。要求属性を付けただけでは権限は付与されません。

複数の要求は配列として保持し、すべてを満たす必要があります。同じStageでも異なるIDは一致しません。

要求IDと実際のCapabilityは `required_capabilities` / `actual_capabilities` として診断・監査へ記録します。

ID・Stageの組と境界間の照合は [capability identity](#42-capability-identity)を参照してください。

**metadataの保存と互換扱い。** ASTの `EffectDecl` は属性を保持します。正規化したStage、realm、タグ、由来（provenance）、Capability IDはTyped・MIRへ引き継ぎます。

属性形式を正準とし、inlineの `stage Experimental` 形式をもう一つの正本として扱いません。

属性なし宣言を受け入れるのは、実験用の互換モードに限ります。由来と realm の記録は[効果の宣言](#効果の宣言effect)の互換入力に従います。

strict / release laneではmetadata欠落をエラーにします。

> **互換メタデータ。** 選定した互換入力では、未知タグの由来に `legacy-inferred`、realm に `legacy-unresolved` が記録されます。未解決 realm と登録済み Capability の照合は F34 の対象です。 実行台帳

<a name="e24-stage-と-capability-の整合"></a>
<a name="stage_and_capability_consistency"></a>

### Stage と Capability の整合

捕捉と権限の違いを起点に、要求を保持する情報、未対応の再入契約、Stage昇格時の条件を確認します。

効果をハンドラで捕捉することと、その操作に必要な権限を得ることは別です。

[効果宣言と Capability 連携](#e21-効果宣言と-capability-連携)のmetadata・要求・grantを、次の境界で照合します。

| 境界 | 必要な条件 |
| --- | --- |
| 非 `local` のExperimental効果を発生・捕捉するAPI | 効果に対応する具体的IDを指定した `@requires_capability(id: "...", stage: "experimental")` と、compile時・runtimeのgrantを必須とする |
| 明示した `local` 効果 | 環境から与えられる権限（ambient capability）を要求しない。操作を処理するハンドラの条件は別に満たす |
| Typed / MIR | 要求するID・Stageと対象のidentityを保持する。効果タグだけで権限IDを代用しない |
| backend | artifactを受け取る境界で、同じIDとStageの条件を再検査する。不整合は `backend.mir.capability.*` の診断対象とする |

要求を保持するartifactは `reml.capability-requirement/2` です。`id`（Capability ID）、`target`（要求対象）、`stage`（宣言したStage）、`compile_grant_stage`、`runtime_effective_grants` を保持します。

要求の宣言だけではgrantにならず、同じStageの別IDも一致とはみなしません。

IDを欠く旧v1を推測で昇格しない規則は [capability identity](#42-capability-identity)に従います。

**未対応の再入契約。** `@reentrant` が想定する継続の複数回再開（multi-shot）と、runtimeの後始末の契約は未完成です。保証が実装されるまでは `language.attribute.unsupported` で拒否します。属性を付けただけでは複数resumeを許可しません。

再開条件は [未対応安全契約](../compile-time/attributes.md#6-未対応安全契約)と前提RFCの `RDAA-REENTRANT-R1`で定めます。

並列再開用の内部APIが存在することだけでは、この条件を満たしません。

**Stageの昇格。** Beta / Stableへ昇格するときは、残余効果を計算し、その結果が `@dsl_export` とマニフェストの期待集合に一致するか検査します。

Stage名の変更だけでは、効果集合や権限の条件を省略しません。

> **要求属性の検査。** grant を与えたときに要求属性の省略も受理する経路と、未知 realm の登録検査は F34 の記録にあります。 実行台帳

### 注釈と権限の関係

注釈を付けたことだけで権限を得たり、効果を消したりすることはありません。

宣言した効果集合、推論した効果集合、許可集合の適用先に関する照合事項は実行台帳F79で追跡します。

<a name="c2-監査セキュリティ効果の扱い"></a>

### 監査・セキュリティ効果の扱い

二つの効果の役割、必須監査と抑止、診断への接続、照合中の提供方針を順に読みます。撤回済み属性の扱いは[未対応安全契約](../compile-time/attributes.md#6-未対応安全契約)を参照してください。

`audit` と `security` は、役割の異なる効果です。`audit` は監査ログを出力する義務、`security` はポリシーを検査・適用する作用を表します。

両方の作用を持つAPIは、両方のタグを保持します。片方を付けることが、もう片方の義務を代替するわけではありません。

監査テンプレートを通る `audited_syscall` などは、内部で `audit` を発生させます。[std.system §25.1](../../libraries/std/system/reference.md#251-システムプログラミング-capability-概要)の `audited_syscall` は内部providerのfunction-table契約であり、その名前の公開関数を任意に呼べることを示す例ではありません。

公開する監査の型・APIと、セキュリティイベントの送出は [std.system §8](../../libraries/std/system/reference.md#8-stdsystemaudit-auditerror-と-auditpolicy)・[§13](../../libraries/std/system/reference.md#13-stdsystemaudit-プライバシー保護とセキュリティ)を参照してください。

**必須監査と抑止。** 全面抑止の `@no_audit` は撤回済みのUnsupported属性であり、`language.attribute.unsupported` で拒否します。必須監査を弱める安全な意味は定めていません。[未対応安全契約](../compile-time/attributes.md#6-未対応安全契約)と、[`std.system.audit` のイベント分類](../../libraries/std/system/reference.md#8-stdsystemaudit-auditerror-と-auditpolicy)に従います。

`Mandatory` eventは、`AuditLevel::Off`・include/exclude・source属性で抑止できません。sourceの属性を拒否する規則と、実行時のevent分類・policy適用は別々に確認します。

**診断と監査への接続。** `security + audit` の情報を、[std.systemの監査統合](../../libraries/std/system/reference.md#9-stdsystemaudit-diagnostics-との監査ログ統合)とCapability Registryへ対応付けます。

従来の「複合診断文言を2-10で規定する」という案内については、具体的なcode・field・文言の定義先を実行台帳のF28で照合します。二つのタグを持つことだけから、新しい診断コードや、常に二件の診断が出るという規則を導きません。

利用者ソースの採否は [`@cfg` の規則](../compile-time/attributes.md#cfg_attribute)を参照してください。提供元がないときに標準 API が保持する名前、効果、失敗の条件と、監査を必須とする API への適用範囲は F88 に記録しています。 Wasm での監査の検証

<a name="有効化診断実装との照合"></a>

## 実験構文の有効化・診断・表示

<a name="e2-効果宣言とハンドラ-zalgebraic-effects"></a>
<a name="効果宣言とハンドラ-zalgebraic-effects"></a>

### 実験構文の有効化条件

効果宣言・perform・ハンドラの実験仕様への入口です。CLIで構文を有効化する条件と、型・効果・実行の確認を分けて読みます。

本節は、効果宣言・`perform`・ハンドラを組み合わせる実験仕様と、Stage / Capability の整合条件を定めます。

構文の読み方は [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)を参照してください。

現行 frontend CLI では `--experimental-effects` を指定します。

旧案内では `-Zalgebraic-effects` と呼んでいました。フラグを省略するか `--no-experimental-effects` を指定すると、`effects.syntax.experimental_feature_required` の警告が報告されます。

ASTを取得できても、有効化されたという意味ではありません。

flagによる構文の有効化と、型・効果の検査、選択したengineでの実行対応は、それぞれ確認します。

<a name="a-source-level-効果構文と-runtime-契約の読み分け"></a>

### source-level 効果構文と runtime 契約の読み分け

構文の位置付けは[効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)、静的検査と実行時の防御の分担は[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)を参照してください。下の3層の表、効果注釈の例、実装注記、runtimeの適用範囲の順に読み進めます。

本章では、ソースに書く構文、コンパイラの静的検査、実行時の防御を対応付けます。

どの段階で何を確かめるかを、次の3層に分けて読みます。

| 層 | 対象と読み方 |
| --- | --- |
| ソースの効果注釈 | `fn ... -> Type !{effects}` のように、関数シグネチャへ効果の上限を書きます。省略すると本体と呼び出し先から推論します。明示した `!{}` は、効果を許さない上限です |
| 代数的効果の構文・静的意味論 | `effect`、`perform`、`handle ... with`、`operation`、handlerの `return` 節、`resume` を扱います。実験的機能の有効化、操作の解決、handlerや再開値の型などを静的に検査します |
| 実行時の防御契約 | 未処理操作や不正な再開を検出し、決定的に停止する契約です。`effects.handler.unhandled_operation` / `effects.handler.invalid_resume` の規定は[静的制約と実行制約の分離](#e25-静的制約と実行制約の分離)にあります。構文の安定性や静的検査の通過とは別の条件です |

次は `io` の効果注釈を持つ完全例です。

`notify` のI/O効果は呼び出し側へ伝わります。

`notify` に `panic` を生じる処理を加えると、`!{io}` の上限を超えるため定義時に拒否されます。`!{io, panic}` にすると両方が上限になり、本体が `io` だけを使う場合も受理されます。 [効果注釈と推論](#c6-副作用effectシステムへの接続)

`effects.contract.mismatch` は、上限を超えた処理の位置を主位置とし、宣言した効果注釈の位置を関連情報に示します。呼び出しに必要な効果、宣言した上限、超過した効果を表示します。同じ関数内で上限を超える箇所が複数あれば、ソース上で最初の箇所を主位置にし、残りの箇所も関連情報で示します。CLIのJSON診断では `extensions["effects.contract.limit"]` から `declared_upper_bound`、`annotation`、各 `sites` の `required`、`excess`、`span` を取得できます。 `annotation` と `span` は元のソースに対するUTF-8バイト位置です。

`main` は `ready` を1行出力し、42を返します。

この例に代数的効果の宣言やhandlerはありません。

```reml
fn notify() -> () !{io} { println("ready") }
fn main() -> int { notify(); 42 }
```

frontendがソースを受理しても、型・効果・Capabilityの条件をすべて満たすとは限りません。

MIRが生成されても、選んだengineでの実行を一括して保証しません。

AOT・LLVM JIT・MIRの共有契約と利用不能時の扱いは [実行モード](../../compiler/execution/reference/execution-modes.md)に従います。

実験flagの有効化だけで、Capability grantを得たり、実行engineを変更したりすることはありません。

> **実装注記（2026-10-30）。** 現行frontendでは、上例は実験flagの省略・明示無効・明示有効のいずれでも静的検査を通り、補助MIRで `ready` / 42を確認しています。
>
> 代数的効果の既存例は `--experimental-effects` が必要で、`--no-experimental-effects` または省略時には警告 `effects.syntax.experimental_feature_required` とASTを出し、MIRは発行しません。
>
> 旧 `-Zalgebraic-effects` は現在のCLI引数ではありません。
>
> 属性・flagの詳細は [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)と [属性契約](../compile-time/attributes.md)を参照してください。
>
> 旧案内の2026-04-21時点の区分を、この確認で全実装の対応完了へ変更したものではありません。

> **runtimeの検証経緯。** 2026-10-30の実行台帳のF32〜F34には、当時の補助MIRでの未処理操作の診断と再開例の結果差を記録しています。2026-12-02の公開MIRでは、宣言済みの未処理操作を `effects.handler.unhandled_operation` とし、再開の公式例は規範どおり42になります。

<a name="e25-静的制約と実行制約の分離"></a>

### 静的制約と実行制約の分離

実行前の型・契約検査と、実行時の未処理操作・不正な再開への防御を分けて読みます。

`perform` / `handle` / `resume` では、実行前に確認する制約と、実行時にも守る防御を分けます。

型検査の受理やMIRの生成だけでは、実行時の再開・未処理操作への適合を保証しません。

**静的制約の正本はfrontendです。** 少なくとも次の違反を区別します。

| 診断コード | 確認する違反 |
| --- | --- |
| `effects.handler.undefined` | ハンドラが参照する効果が定義されていない |
| `effects.handler.operation_missing` | ハンドラが実装すべきoperationが不足している |
| `effects.handler.operation_unknown` | ハンドラに、その効果宣言にないoperationを定義している |
| `effects.handler.resume_type_mismatch` | `resume(v)` へ渡す値の型が、operation宣言の再開値型と一致しない |
| `effects.handler.resume_in_return` | `return` 節から `resume` を呼び出している |
| `effects.handler.return_in_clause` | 操作節か `return` 節の中で `return` を使っている |
| `effects.contract.residual_leak` | 残余効果が必要な境界で閉じていない |

`resume` に渡す値の型と、再開先が完了して `resume` 式へ返す型は別です。

操作・ハンドラの型は [効果宣言とハンドラ構文（実験段階）](#b5-効果宣言とハンドラ構文実験段階)、残余集合は[効果発生と潜在効果集合](#e22-効果発生と潜在効果集合)〜[`@handles` と契約検査](#e23-handles-と契約検査)に従います。

**実行制約の正本はruntimeです。** 少なくとも次の不正を検出し、決定的に停止する防御を維持します。

| 診断コード | 防御する不正 |
| --- | --- |
| `effects.handler.unhandled_operation` | 発生した操作を処理するハンドラがない |
| `effects.handler.invalid_resume` | null resume、同じ継続の複数回再開など、不正な再開を行う |

`effects.handler.invalid_resume` は、合法なワンショット再開が失敗してよいという意味ではありません。不正と誤判定する場合や、再開後の結果が規則と異なる場合は実装差として扱います。

機能を提供しないengineが実行前に明示する `unsupported` と、対応する経路での不正な失敗は区別します。

engineと公開実行診断の境界は [実行モード](../../compiler/execution/reference/execution-modes.md)を参照してください。

> **静的診断の範囲。** ハンドラ外の再開と未知操作に対する静的拒否は F33 を参照してください。公開 MIR の未処理操作と不正な再開の実行診断は C21 に検証があります。 実行台帳 実行時の診断

### 効果行と Capability の表示順

**表示の整列。** 次の表示規則を用います。

| 対象 | 表示規則 |
| --- | --- |
| コア効果 | `write -> io -> panic -> unsafe -> ffi` を先頭に固定する |
| 続く補助タグ・拡張タグ | 辞書順に並べる。`runtime` 等が該当する |
| サブタグ | 括弧内をアルファベット順にする |
| Capability一覧 | 要求Stageを `Experimental -> Beta -> Stable` の順に並べる。同じStageでは正準のCapability IDを辞書順に並べる |

効果行は効果の順序、権限の一覧はCapabilityの順序で表示します。権限の要求と付与は個別に記録します。効果の検査では集合として比較します。 [N11の採用決定](decisions/rationale.md#n11-効果行capability-id監査情報の対応)

整列規約に反する宣言を検出した場合、ドキュメント生成系とLSPは整列済みリストを提示し、差分をレビューできる形で修正候補を返します。

表示の修正候補と、プログラム中のハンドラの再配置を同一視しません。

> **出力ごとの整列。** 型付き出力、要求配列、フォーマッタの順序を揃える作業は F98、診断や LSP に提示する情報は F28 に記録しています。 実行台帳

<a name="f-実装規約効果と型推論の接続"></a>

### 実装規約：効果と型推論の接続

内部の型表現、DSLの公開境界、拡張タグの順に、コンパイラ側の規約を確認します。

本節は、コンパイラが効果を型推論・宣言境界・診断へ接続する際の規約を定めます。[コンパイラ内部での効果管理](#f1-コンパイラ内部での効果管理)は内部の関数型と移行モード、[DSL エクスポートの効果境界](../boundaries/dsl.md#f2-dsl-エクスポートの効果境界)はDSLの公開境界、[拡張効果タグの扱い](#f3-拡張効果タグの扱い)は拡張タグを扱います。

以下の実装規約と、特定の処理系で確認した対応状況は区別して読んでください。

<a name="f1-コンパイラ内部での効果管理"></a>

#### コンパイラ内部での効果管理

関数型に保持する潜在効果を起点に、移行モード、注釈による検査、実装との照合へ進みます。

**関数型への統合。** コンパイラは、関数の効果集合を関数型 `TArrow` の一部として保持します。ここでの効果集合は、その関数を呼び出す際の潜在効果です。

関数値を作る際の効果とは区別し、[純粋性のデフォルト (Pure by Default) と値制限](#a1-純粋性のデフォルト-pure-by-default-と値制限)と [副作用（Effect）システムへの接続](#c6-副作用effectシステムへの接続)に従って扱います。

監査メタデータにタグを記録するだけでは、型への統合を満たしたとはしません。

### 効果行多相の将来案

**将来拡張。** 行多相に基づく効果型は、将来オプトイン拡張として導入可能にする方針です。

本項は、その構文や量化・制約解決を現在の言語機能として定義するものではありません。

<a name="f4-具体例"></a>

## 具体例

前提、補助定義、期待する規則の順に、各例を読みます。

次の4例は、効果の境界を読み取るための説明断片です。補助関数・型・import・外部結合などの定義を省略しています。

各例の前提と期待する規則を併せて読み、コードブロックだけを完全なプログラムとして使わないでください。

<a name="f41-パーサは純粋"></a>

### パーサは純粋

純粋なパーサーの構築と、解析時の値変換・観測の条件を分けて確認します。

この例は、外界へ作用しないパーサーを組み立てる関数を `@pure` とする意図を示します。

`digits` は数字列のパーサー、`parseInt` は副作用のない数値変換の補助名として使っています。

両者の定義と変換失敗・overflowの扱いは、ここでは省略しています。

```reml
@pure
fn int_lit() -> Parser<i64> =
  digits().map(parseInt)
```

パーサー値の構築と、入力を渡して解析することは別です。

[std.parse](../../libraries/std/parse/reference.md)の正準APIでは、`int10()` は数値ではなく字句の `Parser<string>` を返し、`map(parser, callback)` が値変換を組み込みます。

上の補助名は、同じ署名の標準APIが存在することを示すものではありません。

callbackを含む効果の条件、外部sinkを使う観測との境界も同章に従います。

<a name="f42-効果境界を薄くする"></a>

### 効果境界を薄くする

拒否対象と比較対象を読み分け、I/Oを行う関数と純粋な解析処理の境界を確認します。

上段は、I/Oを含む関数へ `@pure` を付けた拒否対象の例です。下段は、I/Oを境界関数へ集め、解析処理を純粋な関数として保つ比較例です。

2つの `parse_file` は別々に読むもので、同じモジュールに重複定義する意図ではありません。

`AST` / `Error`、`readFile` / `parseModule` の定義が別途必要です。

```reml
@pure
fn parse_file(path: string) -> Result<AST, Error> = {
  // error: io 効果の readFile は @pure で禁止
  let s = try readFile(path)
  parseModule(s)
}

fn parse_file(path: string) -> Result<AST, Error> = {
  let s = try readFile(path)    // io を境界関数へ集約
  parseModule(s)             // pure
}
```

ここでの前提は `readFile` が `io` を持ち、`parseModule` が外界へ作用しないことです。`try` は失敗を返却側へ伝播しますが、I/Oの効果を消しません。

下段の `parse_file` 自身もI/O境界であり、`parseModule` の純粋性だけを理由に `@pure` とはしません。

`try` と返却型の整合は [`try` の型制約](failure-and-cleanup.md#c61-の型制約)を参照してください。

<a name="g-まとめ"></a>

## まとめ

4つの基本方針を確認し、未解決の照合事項から関連章へ進みます。

本章の基本方針は、次の4点です。

詳しい条件・例外・実装との照合事項は、対応する節で確認してください。

* **効果の追跡と制限。** 純粋デフォルト、型へ統合した効果行、属性による境界契約を組み合わせます。効果を記録することと、特定の文脈で許可・禁止することを分けます。詳しくは[効果行と純粋性](#効果行と純粋性)、[属性](#c-属性アトリビュートによる効果契約宣言)、[型推論への接続](#f-実装規約効果と型推論の接続)を参照してください。
* **失敗の伝播。** 通常の失敗は `Result` / `Option` と `try` で明示的に伝播し、言語機能として暗黙例外を導入しません。`panic` による中断と、通常の失敗値・早期返却・後始末は[例外・エラー処理の全称性](failure-and-cleanup.md#a3-例外エラー処理の全称性)と[リソース安全（`defer`）](failure-and-cleanup.md#d3-リソース安全defer)で区別します。
* **危険操作の境界。** `unsafe` / FFI / nativeの境界を明示し、Stage・Capability・監査メタデータへ連携させます。安全条件・根拠の分類と、実行に必要な型・ABI・所有権の条件は[ネイティブ連携](../boundaries/native-interop.md)に従います。
* **互換性と拡張。** 現行コードとの後方互換を維持しつつ、効果型の拡張や代数的効果（Algebraic Effects）へ備えます。将来案、実験機能の構文、標準API、engineでの実行条件は[有効化・診断・実装との照合](#有効化診断実装との照合)と[コンパイラ内部での効果管理](#f1-コンパイラ内部での効果管理)で分けて読みます。

純粋既定・注釈集合のF79、タグと権限のF87、操作の戻り値・表示順・Fiber・型統合のF97〜F100など、照合を続ける事項は各節の注記と実行台帳に記録しています。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
