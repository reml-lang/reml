# 第一級テスト

`test` 宣言、`expect` と `require` の型・効果と評価を定めます。実行時の選出と assertion API は[テストの参照資料](../../libraries/std/testing/reference.md)を参照してください。

次のテストは二つの条件が真になるため成功します。本体の終了型は `Unit` で、検査文の `test` 効果を持ちます。

```reml
fn add(left: int, right: int) -> int = left + right
test sums { expect add(20, 22) == 42; require add(0, 0) == 0 }
```

<a name="b01-第一級test宣言"></a>
<a name="第一級test宣言"></a>

## 宣言の名前・配置・終了型

終了型で使う型の定義は[std.testingの公開型](../../libraries/std/testing/reference.md#2-公開型)、通常の関数から使う検査操作は[Assertion API](../../libraries/std/testing/reference.md#3-assertion-api)で確認してください。

`test` は、モジュールのトップレベルに置く非公開のテスト宣言です。構文は `test identifier "optional display name" { ... }` です。

この表記の `identifier` と本体は必須で、表示名の文字列は省略できます。

`identifier` には、形式文法の `LowerIdent`（大文字で始まらない識別子）を使います。属性を付ける場合は、宣言の前に置きます。

* **名前**: 必須の識別子は安定したテストidentityの一部です。任意の文字列は表示名であり、identityには含めません。
* **配置と可視性**: 同じモジュールの非公開itemを参照できます。`pub test`、型パラメータ付きのtest、入れ子のtest宣言は認めません。test自身を通常プログラムのexportへ加えません。
* **終了型**: 本体の終了型は `Unit` または `Result<(), std.testing.TestFailure>` です。後者の`TestFailure`は [std.testingの正準型](../../libraries/std/testing/reference.md)を指し、利用者が定義した同名型では代用できません。

別のモジュールに属するテストは、そのモジュールのヘッダを持つファイルの直下に置きます。旧 `module Name { ... }` の内側に `test` を書くと `language.test.invalid_scope` になります。

`test`、`expect`、`require` は文脈キーワードです。三語を、関数名、変数名、仮引数名、レコードのフィールド名、名前付き引数のラベル、モジュールパスの各部分に使えます。通常の関数内では `expect(value)` と書くと関数を呼び出します。テスト本体の文頭で同名の関数を呼ぶときは `Checks.expect(value)` のように所属元を指定できます。

安定したIDの構成、profileによる通常プログラムとテストの分離、移行契約、診断コードは [P0契約](decisions/first-class-testing.md)を参照してください。生成規則は [第一級test宣言](../grammar/grammar.md#第一級test宣言)にあります。

> **実装注記。** 終了型が利用者定義の `TestFailure` を含む場合、Frontendは `language.test.invalid_return_type` で拒否します。 終了型の検証

## `expect` と `require` の評価

テスト本体では、真偽値を調べる文 `expect BoolExpr` と `require BoolExpr` を使えます。条件式は[通常の評価順](../values/expressions.md#c9-評価の順序と短絡規則)に従って一度だけ評価します。診断に比較のオペランドを記録する場合も、評価済みの値を使います。条件が偽なら失敗を記録し、その後の制御が次のように分かれます。

| 文 | 失敗後の制御 |
| --- | --- |
| `expect` | 次の文へ進みます |
| `require` | 現在のテスト本体を終了します |

登録済みの [`defer`](../control/failure-and-cleanup.md#d3-リソース安全defer) は、登録したスコープを抜けるときに実行します。その後、テストの fixture を後始末します。たとえば `expect false` の直後に別の検査があれば、その検査へ進みます。`require false` は、後続の検査を実行せずにテスト本体を終了します。

通常の関数内で `expect true` のような検査文を書くと `language.test.statement_outside_test` になります。

通常の関数での検査には、[std.testingのassertion API](../../libraries/std/testing/reference.md)を使います。言語構文としての `expect` / `require` と、API呼出しは区別してください。

<a name="a0-第一級testの効果境界"></a>
<a name="第一級testの効果境界"></a>

## 本体の効果・テストの選出・実行時権限

`test` 本体の効果行は通常の関数と同じ規則で推論し、`reml check` で検査します。`expect` と `require` の効果は、検査文自身の `test` と条件式の効果を合わせた集合です。

静的な検査結果と、実行時の権限は次のように区別します。

| 対象 | 役割と規則 |
| --- | --- |
| 本体の効果行 | 本体から推論した効果を静的なテスト一覧情報（discovery descriptor）へ保存します |
| `@requires_capability` | 必要なCapabilityのIDとStageを宣言し、descriptorへ保存します。要求の宣言だけで実行権限を得るわけではありません |
| tag | テストの分類に使います。Capabilityへの実行許可（grant）として解釈しません |
| test profileの実行 | 既定は決定的な実行（deterministic）です。ファイル、ネットワーク、プロセス、FFI、実時刻（wall clock）、OS由来の乱数（OS entropy）に対応する効果は、明示grantなしで実行できません |

静的discovery、通常プログラムからの分離、test profileでのharness生成の契約は [P0契約](decisions/first-class-testing.md)を参照してください。

Frontend は条件式、`defer`、呼出し先の効果と、`expect` / `require` が加える `test` を集計します。型付きテストの効果行は公開一覧とテスト用 MIR で共有します。 効果行の検証

## 診断

> **フロントエンドの警告。** 登録された検査操作がないテスト本体などには `language.test.oracle.*` の診断が出ます。診断の重大度・適用条件は[テストプロファイルの契約](decisions/first-class-testing.md)を参照してください。
