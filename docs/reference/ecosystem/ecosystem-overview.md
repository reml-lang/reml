# Reml のエコシステム

<a name="エコシステム仕様-概要"></a>
<a name="概要"></a>

Reml のプロジェクトを作るところから、依存の解決、開発・検査、成果物の配布、コミュニティでの運用までを案内する。

## 現在使える操作を調べる

提供中の操作は[公開 CLI ガイド](../../guides/tooling/reml-cli-current.md)から試せる。各コマンドの段階は `reml commands inspect --output json` の `stage` で確認する。`stable` と `experimental` は提供段階を、`planned` と `deferred` は計画上の区分を表す。実行エンジンやターゲットごとの対応は[実行環境の概要](../execution/README.md)で確認する。

ここに置く文書はドラフトで、実装済みの契約、未提供の設計、コミュニティの運営案を含む。文書ごとに、実行できる入口と整備予定を確認できる。

<a name="セクションガイド"></a>
<a name="読み進め方"></a>

## プロジェクトの開発と配布

| 調べたいこと | 参照先 |
| --- | --- |
| プロジェクトを作る、依存を解決する、ビルド・テストを行う | [パッケージ管理と CLI](../../../tools/reml/reference/package-manager-cli.md) |
| エディターで編集する、整形する、診断や実行履歴を調べる | [開発ツールチェーン](../../../tools/reference/developer-toolchain.md) |
| 成果物を検索・取得する、公開する、公開後の版を管理する | [レジストリと配布](../../../tools/reml/reference/registry-distribution.md) |
| Reml プログラムから依存解決、成果物の検証、ロック更新を行う | [パッケージのランタイムプロファイル](../../../runtime/profiles/package/reference.md) |

拡張プラグイン固有の登録・権限・実行契約は[拡張プラグインの共通ランタイム契約](../../../libraries/plugins/extension-plugin-runtime.md)、公式パッケージの一覧は[独立配布の公式パッケージ](../../../libraries/plugins/official-plugins-overview.md#独立配布の公式パッケージ)を参照する。

## 学習支援と運営

| 調べたいこと | 参照先 |
| --- | --- |
| 公式サイト、チュートリアル、貢献の窓口、イベントの計画 | [コミュニティとコンテンツ](community-content.md) |
| 整備の段階、評価指標の計算、進捗の報告 | [ロードマップと評価指標](roadmap-metrics.md) |
| 意思決定、リスクへの対応、監査と公開前の判定 | [リスクとガバナンス](risk-governance.md) |

## 調査資料

今後の分析項目と調査メモはエコシステム分析メモ（暫定）を参照する。
