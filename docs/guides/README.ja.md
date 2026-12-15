# 実務ガイド

[English](README.md)

初めて Reml を使う方は[はじめる](../site/getting-started.ja.md)から進んでください。言語規則は[仕様書](../../spec/README.ja.md)、個々の API や実行条件は[参照資料](../reference/README.ja.md)で確認できます。

<a name="開発ワークフロー--ツールチェーン"></a>

## 開発環境と日常の操作

- [macOS の開発環境を整える](tooling/macos-development-setup.md)
- [コマンドラインでプログラムを実行する](tooling/reml-cli-current.ja.md)
- [プロジェクトに依存パッケージを追加する](../../tools/reml/reference/package-manager-cli.md#32-reml-add)
- [エディターから言語サーバーを使う](lsp/lsp-integration.md)
- [診断の出力形式を選ぶ](tooling/diagnostic-format.md)
- [テストを実行してスナップショットを更新する](tooling/testing.md)

<a name="lsp-連携"></a>
<a name="コンパイラ--解析"></a>
<a name="dsl--プラグイン"></a>

## パーサーと拡張

- [パーサーの実行方式と資源制限を選ぶ](compiler/std-parse-practical-guide.md)
- [失敗の伝播と回復を扱う](tooling/try.md)
- [DSL の性能を測る](dsl/dsl-performance-playbook.md)
- [プラグインの開発用バンドルを検証する](dsl/plugin-authoring.md)
- [旧 `conductor` 構文から型付き実行グラフに移行する](dsl/conductor-pattern.md)

<a name="エコシステム--コミュニティ"></a>
<a name="ランタイム--システム連携"></a>
<a name="ffi--低レベル"></a>

## 対象環境と外部連携

- [音声の再生・録音と GUI 連携を試す](sound.md)
- [macOS で GUI と 2D ゲームを動かす](runtime/gui.md)
- [HTTP・UDP・TCP をローカルで試す](runtime/std-net-basics.md)
- [Core Wasm、WIT ライブラリ、WASI をビルドする](compiler/webassembly.md)
- [クロスコンパイルの対象とツールを選ぶ](runtime/cross-compilation.md)
- [C ヘッダーから宣言を生成する](../../tools/bindgen/README.md) · [C コードとビルドする](ffi/ffi-build-integration-guide.md) · [ABI と所有権を確認する](ffi/reml-ffi-handbook.md)

## 計測と検証

- [ベンチマーク](tooling/benchmarks.md) · [監査ログとメトリクス](tooling/audit-metrics.md)
- [依存関係の検査、計測、公開前の確認](tooling/program-design-evidence.md)
- [ローカル検査](../../dev/ci/README.ja.md) · [開発コマンドとビルド成果物の整理](../../dev/xtask/README.ja.md)
