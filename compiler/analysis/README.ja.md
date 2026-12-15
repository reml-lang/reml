# 意味解析

[English](README.md)

[構文木](../syntax/README.ja.md)から名前を解決し、型、効果、所有権を検査します。エディターでも同じ検査を使えるように、既定の構成ではインタプリタ、ランタイム本体、LLVM、ツールに依存しません。

| 調べたいこと | 入口 |
| --- | --- |
| モジュールと名前 | [解決](src/resolver/mod.rs)、[プロジェクトのソース](src/project_sources.rs) |
| 型、効果と所有権 | [型検査](src/typeck/driver.rs)、[効果](src/effects/mod.rs) |
| 編集中の問い合わせ | [問い合わせ](src/semantic_query.rs)、[参照とシンボル](src/typeck/driver/source_modules/editor.rs) |
| 値の評価と保存 | [コンパイル時評価](src/typeck/driver/comptime.rs)、[キャッシュ](src/typeck/driver/comptime/cache.rs) |
| 実行への受け渡し | [型付き構文木](src/semantics/typed.rs)、[MIR への変換](src/semantics/mir.rs)、[形式と検査](../mir/README.md) |

## コンパイル時評価

`TypecheckConfig::comptime_evaluator` に評価関数とその版を渡します。開発用フロントエンドで `comptime` を有効にすると、既定で [MIR 評価器](src/typeck/driver/comptime/interpreter.rs)を使います。評価器がない場合、評価が必要な式に対して診断を返します。

キャッシュのキーには評価器の版と実行制限が含まれます。評価規則を変えたときは版も更新してください。

## 試験

`cargo xtask test compiler/analysis` で単体試験を実行します。評価の試験に限り、開発用の依存関係からインタプリタを使います。既定の依存関係は `cargo xtask structure-check` で確認できます。
