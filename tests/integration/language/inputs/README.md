# 言語実装サンプル（Reml）

このディレクトリは、**Reml で実用的な言語処理系を構築できるかを、実際の処理系サンプルを通して評価するためのサンプル群**です。現在は Reml 実装のみを収録しています。

単に構文の記述性や読みやすさを示すだけでなく、入力の字句・構文解析、型付きデータへの変換、評価・変換、診断、出力までを Reml で一貫して実装できることを目標とします。実行可能なサンプルは AOT を基準とし、LLVM JIT と MIR interpreter でも同じ観測結果になることを確認します。

全33件はdeterministic AOTでgoldenまで検証されています。LLVM JIT / MIR interpreterはmanifestで`required`のengineだけを同一結果まで検証し、未対応engineは`deferred`として再開条件を計画closeoutに残します。このディレクトリは言語仕様の正本や一般向けtutorialではなく、仕様への追従状況と実用性を測る research / assessment workload です。

## 収録対象

- Reml サンプル: `reml/`
- 実行・検証manifest: [`manifest.json`](manifest.json)
- L6 hardening matrix: [`hardening.json`](hardening.json)

## 実行

```bash
dev/examples/run_examples.sh --suite language_impl_samples
node dev/examples/run_language_impl_samples.mjs --sample mini_lisp --differential
node dev/scripts/language_impl_samples/hardening.mjs
```

通常のsuite入口は全33件のAOT goldenを検証します。`--differential`はmanifestでrequiredのengineだけを実行し、deferred / unsupportedを暗黙にfallbackしません。

## 主要な評価対象

1. **ミニ Lisp 評価機** (`mini_lisp.*`)
2. **JSON パーサー** (`json_parser.*`)
3. **PL/0 風トイ言語コンパイラ断片** (`pl0.*`)
4. **Markdown風軽量マークアップパーサー** (`markdown_parser.*`)
5. **SQL風クエリ言語パーサー** (`sql_parser.*`)
6. **代数的効果を使うミニ言語** (`algebraic_effects.*`)
7. **正規表現エンジン** (`regex_engine.*`)
8. **YAML風パーサー** (`yaml_parser.*`)
9. **TOML風設定ファイルパーサー** (`toml_parser.*`)
10. **テンプレート言語** (`template_engine.*`)
11. **JSON拡張版** (`json_extended.*`)
12. **Basic言語インタープリタ** (`basic_interpreter.*`)
13. **Pratt Parser実装** (`pratt_parser.*`)
14. **Hindley-Milner型推論器** (`hindley_milner.*`)
15. **Prelude Guard テンプレート DSL** (`prelude_guard_template.*`): `ensure` と `ensure_not_null` によるテンプレート検証と診断出力の例
16. **設定 manifest lifecycle** (`config_manifest_lifecycle.*`)
17. **外部 DSL bridge** (`external_dsl_bridge.*`)
18. **監査・ETL・stream pipeline** (`audit_pipeline_integration.*`, `conductor_data_pipeline.*`, `stream_processing_dsl.*`)
19. **Actor supervision** (`async_actor_supervision.*`)
20. **言語機能と実行経路の smoke / probe** (`pipeline_operator_demo.*`, `_expr_*`)

Reml 版は仕様記述に合わせて `reml` 言語タグのコードブロックを用いています。

Reml ディレクトリには手続き的な解析器に加え、`std.parse` コンビネーターを用いた実装も収録しており、Chapter 2 の標準 API を利用した記述スタイルを確認できます。

`_expr_*` は個々の処理系サンプルではなく、式評価、コンストラクター、match、effect lowering を切り分ける補助 probe です。処理系全体の実用性を単独で証明するものではありません。

各サンプルの想定動作、現在の到達点、改善候補と合格条件は 実用処理系評価サンプル調査 にまとめています。実動化の順序、検証Gate、成果物は 言語処理系サンプル実動化計画 に従います。検証対象と実行入口の正本は [catalog.json](../../../examples/catalog.json) / [suites.json](../../../examples/suites.json) です。2026-03 の compile-first follow-up 文書は当時の判断証跡として参照します。
