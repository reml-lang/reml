# 公式プラグインと公式パッケージ

<a name="公式プラグイン仕様-概要"></a>
<a name="概要"></a>
<a name="セクションガイド"></a>

| 調べたいこと | 参照先 |
| --- | --- |
| 拡張プラグインを配布・導入し、Reml から呼び出す | [拡張プラグイン](#拡張プラグイン) |
| OS やハードウェアへの低レベル操作を実装する | [低レベル Capability](#低レベル-capability) |
| Reml から公式パッケージの名前空間と API を使う | [独立配布の公式パッケージ](#独立配布の公式パッケージ) |

共通契約と低レベル Capability の文書にはドラフトが含まれます。各文書で、規則の適用範囲、提供元が対応する環境、検証した操作、将来の設計案を確認してください。CLI の公開段階は `reml commands inspect --output json` で確認できます。 [現行 CLI ガイド](../../docs/guides/tooling/reml-cli-current.md)

## 拡張プラグイン

拡張プラグインは、マニフェストに成果物と要求する Capability を宣言し、ランタイムの導入判定を経て有効になります。公開 CLI では `reml plugin install`、`verify`、`dry-run` が実験段階です。状態確認の `status` と失効操作の `revoke` は計画中です。

| 作業 | 契約 |
| --- | --- |
| レジストリや開発用バンドルから導入する | [拡張プラグインの共通ランタイム契約](extension-plugin-runtime.md)で成果物の選択、署名と権限の判定、導入結果、起動時の検証を確認する。 |
| DSL のパーサーや診断を追加する | [Parse Plugin と DSL 拡張](core-parse/reference.md)で DSL 固有の登録・互換性を確認し、[標準の登録モデル](../std/parse/reference.md#13-stdparseplugin)を参照する。 |
| ローカルの開発用バンドルを用意する | [マニフェスト](extension-plugin-runtime.md#22-plugin-manifest)と[バンドル JSON](extension-plugin-runtime.md#24-bundle-json)で宣言する項目を確認する。 |

## 低レベル Capability

`ADR-PLAT-0001` で定める依存方向は、公開 API から Capability 実装へ向かいます。利用者向けの型と操作、各操作で要求する権限は [std.platform](../std/platform/reference.md) や [std.system](../std/system/reference.md) の公開契約を参照してください。個別文書の低レベル宣言は、提供元やランタイムが実装する操作を示します。

| 領域 | 低レベルの契約 | 関連する公開 API |
| --- | --- | --- |
| OS 呼び出し | [システムコールと OS ラッパー](system/reference.md) | [プラットフォーム API](../std/platform/reference.md) |
| プロセスとスレッド | [プロセスの生成、待機、スレッド制御](process/reference.md) | [プロセス操作](../std/platform/reference.md#34-process) |
| シグナル | [低レベルのハンドラーとマスク](signal/reference.md) | [シグナル操作](../std/platform/reference.md#35-signal) |
| メモリ | [仮想メモリと共有領域](memory/reference.md) | [メモリ操作](../std/platform/reference.md#311-memory) |
| CPU とプラットフォーム | [CPU 情報とカウンター](hardware/reference.md) | [プラグインの公開呼び出し](extension-plugin-runtime.md#232-公開-plugininvoke) |
| タイマーとスケジューリング | [精密タイマーとスケジューラー](realtime/reference.md) | [型付きタイマー](../std/system/reference.md#262-型付きrealtimeタイマー)、[標準の待機とタイマー](../std/time/reference.md#513-clocksleeptimer-と-test-clock) |

## 独立配布の公式パッケージ

公式パッケージは独立した版を持ち、依存として解決・検証した成果物を使うときに、各契約が定める名前空間と型を公開します。成果物の選び方、名前空間、対応する提供元と実行先は個別の契約で確認できます。 [依存の追加と更新](../../tools/reml/reference/package-manager-cli.md#32-reml-add)

| 用途 | 名前空間 | API と利用条件 |
| --- | --- | --- |
| 書庫と圧縮 | `official.archive` | [書庫・MIME・TOML](encoding/reference.md#2-officialarchive-公開api) |
| MIME と型付き TOML | `official.encode` | [書庫・MIME・TOML](encoding/reference.md#41-mime-media-typeとmultipart) |
| ロケール、照合、複数形 | `official.locale` | [ロケール](locale/reference.md) |
| 暦とタイムゾーン | `official.time.civil` | [暦上の日時と時刻変換](time/reference.md) |
| テキストの変換とテンプレート | `official.text` | [公式テキストパッケージの契約](../std/text/reference.md#119-reml-official-text-v01-contract) |
| 多次元配列と統計 | `official.math` | [配列と統計](math/reference.md) |
| HTTP・TLS・WebSocket | `official.net` | [ネットワーク](net/reference.md) |
| DB 接続とマイグレーション | `official.db` | [接続・クエリ・トランザクション](../std/db/reference.md#13-reml-official-db-package-基盤)、[マイグレーションと互換 API](../std/db/reference.md#11-product--package-投影) |
| 診断・ログ・メトリクス・トレース | `official.observe` | [観測](observe/reference.md) |
| プロパティテスト、ファズ、スナップショット | `official.testing` | [高度なテスト](testing/reference.md) |
| パーサーの診断と開発ツール | `official.parse.tooling` | [公式パーサー開発支援パッケージの契約](../std/parse/reference.md#18-reml-official-parse-tooling-package) |

<a name="ドラフト運用と移行メモ"></a>

## 公開 API の移行記録

プロセスとシグナルの利用者向け API は `std.platform.system` へ移行しました。生のシステムコールと OS 依存の操作は低レベル実装で扱います。メモリ、ハードウェア、リアルタイム制御で公開する操作と提供元の範囲は、上の個別文書を参照してください。 標準ライブラリ拡張の調査 改善実装計画 改善計画の一覧
