# Reml の概要

## Reml の位置付け

Reml（Readable & Expressive Meta Language）は、型と効果を静的に検査する、式指向の汎用プログラミング言語です。標準ライブラリの `std.parse` では、小さなパーサーを組み合わせて設定形式やドメイン特化言語（DSL）を扱う処理を書けます。プロジェクトでは、構文の読みやすさ、型と効果の静的検査、原因を追える診断、Unicode を前提としたテキスト処理を重視します。

主な用途は、コマンドラインツール、GUI アプリ、2D ゲーム、数値計算、通信を行うプログラムの開発と、コンパイラやコード解析ツール、DSL の構築です。用途ごとの優先順位と、性能・安全性・習得しやすさの判断基準は[プロジェクトの目的と設計指針](project-purpose.md)を参照してください。

<a name="概要の読み方"></a>
<a name="次の読み進め方"></a>

## 最初に読む資料

| 目的 | 参照先 |
| --- | --- |
| Reml のコードを書いて動かす | [公開 CLI ガイド](../../guides/tooling/reml-cli-current.md)と[サンプル](../../../tests/examples/README.md) |
| 構文、型、効果、文字の規則を調べる | [言語仕様書](../../../spec/README.md) |
| 標準 API を選ぶ、関数名や型名から探す | [標準ライブラリの概要](../../../libraries/std/stdlib-overview.md)と[API の索引](../stdlib-api/README.md) |
| 実行方式、成果物、提供元を選ぶ | [実行環境の概要](../execution/README.md) |
| 設計案を検討する | [プロジェクトの目的と設計指針](project-purpose.md) |
| 用語を調べる | [用語集](glossary.md) |
| コードやサンプルの書き方を揃える | [コードスタイルガイド](code-style-guide.md) |

<a name="文書ガイド"></a>
<a name="導入資料と設計指針"></a>
<a name="付随ドキュメント"></a>
<a name="言語仕様書"></a>
<a name="実行環境の契約"></a>
<a name="標準ライブラリ"></a>
<a name="エコシステムドラフト"></a>
<a name="公式プラグインと公式パッケージドラフト"></a>

## 文書の役割

- [言語仕様書](../../../spec/README.md)は、ソース上の構文、型、効果、評価を定めます。処理系を実装する場合は、個別の章と[形式文法](../../../spec/grammar/grammar.md)を照合してください。
- [参照資料](../README.md)は、実行環境、API、配布・運用の契約の入口です。複数の領域を調べるときは[領域をまたぐ読み方](../README.ja.md#複数の領域にまたがる契約)から進めます。
- [実務ガイド](../../guides/README.md)には実装・運用の手順、ノートには調査や設計判断の背景、計画書には進行中・完了済みの作業があります。

<a name="監査リソースと実装ベース"></a>

## 処理系の開発と資料の履歴

処理系の確認やテストには[Rust コンパイラの開発手順](../../../compiler/README.md)を使います。実装の契約は[実行入力の共有境界](../../../compiler/execution/reference/execution-modes.md#1-共有境界)と[言語機能と処理系の接続](../../../compiler/execution/reference/language-implementation.md)を参照してください。宣言例を検査する手順は[コードスタイルガイド](code-style-guide.md#81-現在の確認手順)にあります。

設計理由と実装上の補足は設計ゴールと実装補遺、文書の改定と照合の記録は仕様書の編集計画と仕様整合性監査にあります。`poc_frontend`、`*_rustcap.reml`、`rust-gap`、`reports/spec-audit/` を含む過去の検証記録を読むには、[移行期の用語](glossary.md#監査移行関連)と監査チェックリストを参照してください。

<a name="最近の統合ハイライト"></a>
<a name="参考-再編前の-parser-統合章"></a>

### 再編前の資料から調べる

| 以前の資料で扱っていた内容 | 現在の参照先 |
| --- | --- |
| パーサー統合章とストリーミング運用 | [標準パーサー API](../../../libraries/std/parse/reference.md)と標準ライブラリ再編の記録 |
| データモデルガイドの QualityReport と監査 | [エンコードとスキーマ](../../../libraries/std/encode/reference.md)と[データベースと移行](../../../libraries/std/db/reference.md) |
| ランタイムブリッジの Stage と Capability | [ブリッジの契約](../../../runtime/reference/diagnostics-audit-capabilities.md#30-stdsystemruntime-runtime-bridge) |
| FFI と unsafe ポインタ | [標準ライブラリの相互運用 API](../../../libraries/std/interop/reference.md) |
| DSL プラグインの Stage と署名検証 | [Parse と DSL に固有の契約](../../../libraries/plugins/core-parse/reference.md)と[拡張プラグイン共通契約](../../../libraries/plugins/extension-plugin-runtime.md) |
| CLI 診断の JSON と検証 | [診断フォーマットガイド](../../guides/tooling/diagnostic-format.md) |
