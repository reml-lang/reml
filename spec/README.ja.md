# Reml 言語仕様書

[English](README.md)

Reml の構文、型、効果、評価の規則を定めます。規則の解釈は日本語版を基準にします。標準ライブラリや実行環境については[参照資料](../docs/reference/README.ja.md)を参照してください。

初めて読む方は、[字句](source/source-text.md)、[式](values/expressions.md)、[値と型](values/values-and-types.md)、[パターン](values/patterns.md)の順に進むと、短いプログラムを読み解くための規則をたどれます。

| 調べたいこと | よく参照する規則 |
| --- | --- |
| どう書くか | [名前の導入と再公開](source/modules.md#可視性インポート再公開)、[`match`](values/patterns.md#match-式パターンマッチ)、[`@cfg`](compile-time/attributes.md#cfg_attribute)、[演算子の優先順位](values/expressions.md#d-演算子と優先順位) |
| どう評価されるか | [呼び出しの評価順](values/expressions.md#c2-関数の呼び出しと引数)、[照合と網羅性](values/patterns.md#d2-網羅性exhaustivenessの保証)、[失敗と後始末](control/failure-and-cleanup.md)、[文字列の比較](values/text-and-unicode.md#既定の等値順序ハッシュ) |
| 構文・検査・実行の条件 | [形式文法](grammar/grammar.md)、[属性カタログ](compile-time/attributes.md#属性カタログ)、[Capability の要求と付与](control/effects.md#42-capability-identity)、[実行環境の参照資料](../docs/reference/README.ja.md#実行環境) |

## ソースと名前

- [ソーステキストと字句](source/source-text.md) — UTF-8、名前、リテラル、改行と文末、診断位置
- [モジュールと名前解決](source/modules.md) — ソース単位、import、可視性、名前の解決、初期化

## 値・式・型

- [値と型](values/values-and-types.md) — 基本型、合成型、値の生成・アクセス、数値演算と変換
- [テキストと Unicode](values/text-and-unicode.md) — バイト、スカラ値、書記素、比較と文字境界
- [式と評価](values/expressions.md) — 関数とラムダ、評価順、分岐、反復、演算子、パイプ
- [パターン](values/patterns.md) — マッチ、値の分解と束縛、ガード、網羅性
- [型推論](values/type-inference.md) — 注釈、型変数、単一化、一般化と値制限
- [トレイト](values/traits.md) — 宣言と実装、制約、関連項目、実装の解決

## 状態・制御・権限

- [束縛と所有権](control/bindings-and-ownership.md) — 局所名、再代入、値の移動と借用
- [失敗と後始末](control/failure-and-cleanup.md) — `try`、`panic`、`Never`、`defer`
- [効果と Capability](control/effects.md) — 効果行、純粋性、操作とハンドラ、権限
- [非同期処理とジェネレータ](control/suspended-computation.md) — `async`・`await`・`spawn`・`join`、`yield`

## コンパイル時の規則

- [属性契約](compile-time/attributes.md) — `@` の形式とカタログ、検査順、`@cfg`、警告と互換性
- [コンパイル時評価](compile-time/comptime.md) — `comptime` ブロックと名前付き値、コンパイル時関連値

## 言語と外部の境界

- [ネイティブ連携](boundaries/native-interop.md) — 外部関数、C 互換構造体、`unsafe`、ネイティブ効果
- [第一級テスト](boundaries/tests.md) — `test`、`expect`、`require`
- [DSL の公開と拡張](boundaries/dsl.md) — 公開宣言、型・効果・権限の条件、コア構文との境界

## 形式文法

- [形式文法（EBNF）](grammar/grammar.md) — ソース単位、宣言、式、パターン、型式、字句とテストの生成規則

## 言語規則の適合例

- [字句と名前解決の適合例](source/cases/README.md)
- [文法の適合例](grammar/cases/README.md)
- [値・式・型の適合例](values/cases/README.md)
- [制御・所有権・効果の適合例](control/cases/README.ja.md)
- [属性とコンパイル時評価の適合例](compile-time/cases/README.md)
- [外部との連携の適合例](boundaries/cases/README.md)

[適合例の実行手順](../tests/conformance/core.md)と[旧 ID の対応表](../tests/conformance/cases.json)から、規則の範囲、保存済みの出力と個別の試験方法を確認できます。
