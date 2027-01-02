# ライブラリ

[English](README.md)

Reml から使える機能を探すには、[標準 API の索引](../docs/reference/stdlib-api/README.md)を参照してください。実装と試験は提供元ごとに管理します。

| 提供元 | 内容 |
| --- | --- |
| [土台のライブラリ](base/README.ja.md) | 標準ライブラリを書くのに要る `base` の宣言と参照資料 |
| [標準ライブラリ](std/README.ja.md) | `std` の宣言、実装、作例と試験。変更前に[互換性と保守の条件](std/maintenance.md)を確認します。 |
| [公式パッケージ](packages/) | [立体描画](packages/reml-3d/README.md)、[glTF の読み込み](packages/reml-gltf/README.md)、[ゲーム](packages/reml-game/)、[音声](packages/reml-sound/README.md)の Reml コード |
| [公式プラグイン](plugins/official-plugins-overview.md) | 機能を拡張するプラグインと利用条件 |
| [外部ライブラリ](vendor/README.md) | 描画、支援技術、文字の配置に使う `vendor` のライブラリの取得元、版、構築手順 |
| [ネイティブライブラリ](native/README.md) | C で書いた部品、[取得元と版](native/sync/README.md)、ライセンスと試験 |

[パーサー](std/parse/README.md)では実行方式ごとの試験結果を確認できます。音声を扱う場合は、[標準 API の操作と権限](std/audio/README.md)と[機器の利用条件](../runtime/profiles/audio/README.md)を参照してください。
