# Reml の検証用作例

[作例の一覧](catalog.json)では、仕様書、担当実装、横断試験に分けて置いた入力の目的と最低限の確認方法を定めます。[試験の一覧](suites.json)には、担当とルートから実行するコマンドを記録します。

## 利用者向けの入口

読んで実行するためのコード例は [docs/examples/](../../docs/examples/README.md) にあります。`node dev/scripts/examples_audit/site_examples.mjs --check` で実行結果を照合します。以下は検証用の入力を含む入口です。

| 確かめること | 試験や作例の説明 |
| --- | --- |
| 標準 API を使った実務例 | [複数の機能を組み合わせた例](practical/README.md) |
| 事前コンパイルと LLVM JIT、コマンド行からの実行 | [実行エンジンの比較](execution/README.md) |
| 構文・型・名前解決・効果 | [基本例](../conformance/core.md)、[規則ごとの例](../conformance/matrix.md) |
| 標準ライブラリ | [テキスト](../../libraries/std/text/tests/examples/README.md)、[設定](../../libraries/std/config/tests/examples/README.md)、[診断](../../libraries/std/diagnostics/tests/examples/README.md) |
| C との連携や埋め込み | [ネイティブ連携](../integration/native/inputs/README.md) |
| Core Wasm、WIT、WASI 0.2 | [実行と拒否の例](wasm/README.md) |

## role

| 一覧の値 | 用途 | 確認すること |
| --- | --- | --- |
| `canonical` | 現行仕様の代表例 | 標準 API の名前と型検査 |
| `practical` | 実務での組み合わせ | 実行結果または固定条件での検証 |
| `contract_fixture` | 構文・型・診断・スキーマの試験 | 正例と負例、期待する結果と担当 |
| `fixed_pipeline` | 解析からリンク、実行までの一連の試験 | 統合・削除の前に既存の記録と代替手段を確認 |
| `derived_docs` | 文書から引き継いだ入力 | [出典と用途の対応](../conformance/documents/README.md) |
| `research` | 実験的な機能の検証 | 保証範囲を各 README で確認 |

## 担当と入力の探し方

[移管したディレクトリ](locations.json)は旧パスをキーとして現在のパスを記録します。個別に担当が変わった適合例は[旧 ID の対応表](../conformance/cases.json)、本文の例は[文書からの作例](../conformance/documents/manifest.json)を参照します。

- [インタープリター](../../compiler/interpreter/tests/examples/README.md)と[フロントエンド CLI](../../compiler/frontend/tests/cli_examples/README.md)は、それぞれの処理系の試験で管理します。
- [組み込み DSL](../../libraries/std/parse/tests/dsl_paradigm/README.md)はパーサーと[期待値](../../libraries/std/parse/tests/expected/dsl_paradigm/README.md)を同じ担当に置きます。
- [言語処理系の実装例、ネイティブ連携と効果](../integration/README.md)は複数の部品を組み合わせて調べます。
- 実行方式による違いを調べる入力、プラットフォームごとの動作例、標準ライブラリの固定実行に使う入力は、同じファイルを複数の試験から参照します。

ルートから `node dev/scripts/examples_audit/audit.mjs --check --output-dir reports/examples-audit/current` を実行します。`routes.json` に旧 ID、現在の入力、期待値、担当、実行手順と試験からの参照を出力します。期待値を個別に結び付けられない場合は `expectationScope` が `suite` になり、その試験群に対応する出力を列挙します。`inventory.json` と `expected-inventory.json` にはファイル単位の一覧を、`references.json` には参照元を記録します。

## 追加・更新・削除

1. 入力パスの先頭が `catalog.json` で最初に一致する規則を調べ、`suites.json` で担当と実行手順を確認します。
2. 入力、期待値、一覧、試験、CI と案内を一緒に更新します。拒否する例は、期待する診断とその理由を試験で確認できるようにします。
3. ビルドで作るバイナリは追跡から外します。試験に必要な Wasm などを保存する場合は、許可するファイルと再生成手順を記録します。
4. 固定条件で検査する入力を削除・統合する場合は、過去の結果、判断の理由と代替の試験を先に移します。
5. 次の検査と、担当ごとの試験を実行します。

```bash
node dev/scripts/examples_audit/docs_examples.mjs --check
node dev/scripts/examples_audit/document_cases.mjs
node dev/scripts/examples_audit/audit.mjs --check
node dev/scripts/docs_link_integrity/check.mjs --check
```

期待値の更新に `--update-golden` を使う場合は、その試験がオプションを提供していることを確認し、差分を点検してください。
