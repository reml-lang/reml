# Reml 参照資料

[English](README.md)

使いたい機能の API、必要な権限、対応する実行環境を調べられます。構文や型の規則は[言語仕様書](../../spec/README.ja.md)、設定や実行の手順は[実務ガイド](../guides/README.ja.md)にあります。

## 導入資料・設計指針

初めて読む方は、概要と用語集から始めてください。

- [Reml の概要](project/overview.md)
- [Reml プロジェクトの目的と設計指針](project/project-purpose.md)
- [用語集](project/glossary.md)
- [Reml コードのスタイルガイド](project/code-style-guide.md)

## 実行環境

実行方式を選ぶときは、まず実行環境の概要を参照してください。個別の文書では、生成物の形式やホストに必要な機能を確認できます。

- [実行環境の概要](execution/README.ja.md)
- [Reml 実行モード契約](../../compiler/execution/reference/execution-modes.md)
- [言語機能と処理系の接続](../../compiler/execution/reference/language-implementation.md)
- [WebAssembly のターゲット・成果物・権限](../../compiler/backend/wasm/reference.md)
- [WASI 0.3 の非同期処理と公開条件](../../runtime/hosts/wasi/async-semantics.md)
- [音声プロファイル](../../runtime/profiles/audio/reference.md)
- [ホスト権限とイベントループのランタイムプロファイル](../../runtime/profiles/host/reference.md)
- [パッケージのランタイムプロファイル](../../runtime/profiles/package/reference.md)
- [HTTP サービスのランタイムプロファイル](../../runtime/profiles/service/reference.md)
- [OS シグナルのランタイムプロファイル](../../runtime/profiles/system/reference.md)
- [Web ランタイムプロファイル](../../runtime/profiles/web/reference.md)
- [GUI のランタイムプロファイル](../../runtime/profiles/gpu-gui/reference.md)

## 標準ライブラリ

各モジュールの文書で、型と操作、効果、所有権、失敗時の扱いを確認できます。

- [標準ライブラリの概要](../../libraries/std/stdlib-overview.md)
- [標準ライブラリの選定基準と層](../../libraries/std/stdlib-selection-and-layering.md)
- [言語機能から参照する標準 API と実行契約](../../libraries/std/language-api-context.md)
- [`base`](../../libraries/base/README.ja.md)
- [標準ライブラリの内部実装](../../libraries/std/internal.md)
- [`std.cli`](../../libraries/std/cli/reference.md)
- [`std.collections`](../../libraries/std/collections/reference.md)
- [`std.concurrency`](../../libraries/std/concurrency/reference.md)
- [`std.crypto` / `std.identity` / `std.random`](../../libraries/std/crypto-identity/reference.md)
- [`std.db`](../../libraries/std/db/reference.md)
- [`std.encode`](../../libraries/std/encode/reference.md)
- [`std.errors`](../../libraries/std/errors/reference.md)
- [`base.builtin`](../../libraries/base/builtin/reference.md)
- [`base.intrinsics`](../../libraries/base/intrinsics/reference.md)
- [`base.runtime`](../../libraries/base/runtime/reference.md)
- [`std.c`](../../libraries/std/c/reference.md)
- [`std.io`](../../libraries/std/io/reference.md)
- [`std.math`](../../libraries/std/math/reference.md)
- [`std.net`](../../libraries/std/net/reference.md)
- [`std.gpu`](../../libraries/std/gpu/reference.md)
- [`std.image`](../../libraries/std/image/reference.md)
- [`std.log` 仕様](../../libraries/std/log/reference.md)
- [`std.os`](../../libraries/std/os/reference.md)
- [`std.parse`](../../libraries/std/parse/reference.md)
- [`std.path`](../../libraries/std/path/reference.md)
- [`std.platform`](../../libraries/std/platform/reference.md)
- [`std.sys`](../../libraries/std/sys/reference.md)
- [`std.test` 仕様](../../libraries/std/test/reference.md)
- [`std.text`](../../libraries/std/text/reference.md)
- [`std.time`](../../libraries/std/time/reference.md)

## API の索引

型名や関数名から、定義元と公開範囲を探せます。標準ライブラリに加え、ランタイムプロファイルと公式パッケージも検索できます。

- [API 一覧](stdlib-api/README.md)
- [API の検索画面](stdlib-api/index.html)

<a name="エコシステムdraft"></a>
<a name="補助資料"></a>

## エコシステム

コマンドの利用条件、依存関係の管理、配布手順、コミュニティの運営を扱います。各文書で実装済みの機能と提案段階の機能を区別しています。

- [Reml のエコシステム](ecosystem/ecosystem-overview.md)
- [パッケージ管理と CLI](../../tools/reml/reference/package-manager-cli.md)
- [レジストリと配布](../../tools/reml/reference/registry-distribution.md)
- [コミュニティとコンテンツ](ecosystem/community-content.md)
- [Reml コミュニティ運営ハンドブック（Draft）](ecosystem/community-handbook.md)
- [開発ツールチェーン](../../tools/reference/developer-toolchain.md)
- [リスクとガバナンス](ecosystem/risk-governance.md)
- [ロードマップと評価指標](ecosystem/roadmap-metrics.md)
- [パッケージのランタイムプロファイル](ecosystem/runtime-profile-package.md)

<a name="公式プラグインと公式パッケージdraft--再検討中"></a>

## 公式プラグインと公式パッケージ

プラグインの導入と実行、必要な権限、個別に配布するパッケージの仕様を確認できます。

- [公式プラグインと公式パッケージ](../../libraries/plugins/official-plugins-overview.md)
- [拡張プラグインの共通ランタイム契約](../../libraries/plugins/extension-plugin-runtime.md)
- [Parse Plugin と DSL 拡張](../../libraries/plugins/core-parse/reference.md)
- [ハードウェア情報と CPU カウンターの Capability](../../libraries/plugins/hardware/reference.md)
- [仮想メモリと共有領域の Capability](../../libraries/plugins/memory/reference.md)
- [書庫・MIME・TOML の公式パッケージ](../../libraries/plugins/encoding/reference.md)
- [`official.locale` のロケール処理](../../libraries/plugins/locale/reference.md)
- [`official.math` の配列と統計](../../libraries/plugins/math/reference.md)
- [`official.net` の HTTP・TLS・WebSocket](../../libraries/plugins/net/reference.md)
- [`official.observe` の診断・ログ・メトリクス・トレース](../../libraries/plugins/observe/reference.md)
- [`official.testing` のテスト実行と結果](../../libraries/plugins/testing/reference.md)
- [`official.time` の暦上の日時と時刻変換](../../libraries/plugins/time/reference.md)
- [プロセスとスレッドの Capability](../../libraries/plugins/process/reference.md)
- [リアルタイム制御と精密タイマーの Capability](../../libraries/plugins/realtime/reference.md)
- [シグナルとハンドラーの Capability](../../libraries/plugins/signal/reference.md)
- [システムコールとプラットフォームの Capability](../../libraries/plugins/system/reference.md)

## 複数の領域にまたがる契約

| 確認したいこと | 読む順序 |
| --- | --- |
| `reml run` の入力、実行方式、終了値 | [現行 CLI の操作](../guides/tooling/reml-cli-current.ja.md)から[実行入力と結果の契約](../../compiler/execution/reference/execution-modes.md)へ進む。 |
| 依存の追加、配布物の検索、プラグインの導入 | [パッケージ管理と CLI](../../tools/reml/reference/package-manager-cli.md)から、[レジストリと配布](../../tools/reml/reference/registry-distribution.md)や[拡張プラグインの共通契約](../../libraries/plugins/extension-plugin-runtime.md)へ進む。Reml のコードから依存を操作する場合は [`profile.package`](../../runtime/profiles/package/reference.md) を参照する。 |
| ソースで使える API と実行条件 | [標準モジュール](../../libraries/std/stdlib-overview.md#2-章ガイド)、[明示的に導入するランタイムプロファイル](execution/README.ja.md#ランタイムプロファイル)、[独立配布の公式パッケージ](../../libraries/plugins/official-plugins-overview.md#独立配布の公式パッケージ)から用途に合う契約を選ぶ。 |
| DSL の公開、パーサーの API、拡張の登録 | [言語側の DSL 宣言](../../spec/boundaries/dsl.md)、[標準のパーサー API](../../libraries/std/parse/reference.md#13-stdparseplugin)、[プラグイン固有の登録条件](../../libraries/plugins/core-parse/reference.md)を参照する。 |
| 診断、構造化ログ、監査 | [診断と監査を結ぶ共通型](../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査)、[標準の構造化ログ](../../libraries/std/log/reference.md)、[公式の観測パッケージ](../../libraries/plugins/observe/reference.md)を用途に応じて参照する。 |

## 言語規則の適合例

- [字句と名前解決の適合例](../../spec/source/cases/README.md)
- [文法の適合例](../../spec/grammar/cases/README.md)
- [値・式・型の適合例](../../spec/values/cases/README.md)
- [制御・所有権・効果の適合例](../../spec/control/cases/README.ja.md)
- [属性とコンパイル時評価の適合例](../../spec/compile-time/cases/README.md)
- [外部との連携の適合例](../../spec/boundaries/cases/README.md)
