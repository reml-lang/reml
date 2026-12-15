# Reml の実行環境

[English](README.md)

プログラムをどの方式で実行するか、どの環境で何を使えるかを調べるための目次です。コマンドの例は [CLI ガイド](../../guides/tooling/reml-cli-current.ja.md)にあります。

## 実行方式と成果物

[実行モード](../../../compiler/execution/reference/execution-modes.md)で、MIR による解釈実行、ネイティブコードへの事前コンパイル（AOT）、LLVM による実行時コンパイル（JIT）の条件を比較できます。

| 調べたいこと | 参照先 |
| --- | --- |
| 実行方式と実行条件の選択 | [エンジンと実行プロファイル](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile) |
| 終了値、監査、実行結果の読み方 | [実行要求と結果](../../../compiler/execution/reference/execution-modes.md#3-実行要求と結果)、[結果と利用可否のデータ形式](../../../compiler/execution/reference/execution-modes.md#10-descriptor--outcome-v2) |
| Core Wasm、WIT ライブラリ、WASI 0.2 コマンドの選択 | [WebAssembly ターゲットと成果物](../../../compiler/backend/wasm/reference.md#2-target-model) |
| Core Wasm のブラウザー配布 | [ブラウザー配布](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile) |
| 未公開の WASI 0.3 ターゲット | [非同期処理の契約と公開条件](../../../runtime/hosts/wasi/async-semantics.md) |

## ランタイムプロファイル

[実行プロファイル](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)は、`normal` や `deterministic` など、エンジンの動作条件を指定します。ランタイムプロファイルは、音声やネットワークなどの機能をパッケージとして提供します。利用する前に、対応環境と必要な権限を確認してください。

| 名前空間 | 提供する機能 |
| --- | --- |
| [`profile.host`](../../../runtime/profiles/host/reference.md) | ホスト権限の要求・付与・照会、イベントループ |
| [`profile.web`](../../../runtime/profiles/web/reference.md) | テスト用の fetch とストレージ、構造値の複製、URL の解決 |
| [`profile.package`](../../../runtime/profiles/package/reference.md) | 依存解決、ロック、成果物の取得と検証 |
| [`profile.net`](../../../libraries/std/net/reference.md#72-profilenetlocal--profilenettcp-正準契約) | ローカルソケットと TCP。UDP は[個別の移行と操作条件](../../../libraries/std/net/reference.md#81-profilenetudp-への製品境界)を参照 |
| [`reml-profile-platform` の `std.platform` ルート API](../../../libraries/std/platform/reference.md#28-runtime-profile-root-api) | ポータブルアダプターと Capability の照会 |
| [`profile.gpu`・`profile.gui`・`profile.media`](../../../runtime/profiles/gpu-gui/reference.md) | GPU デバイス、ウィンドウとイベント、メディアのデコード |
| [`profile.audio`](../../../runtime/profiles/audio/reference.md) | 音声セッション、発音の予約、録音、WAV、音色と波形処理、機器の権限 |
| [`profile.service.*`](../../../runtime/profiles/service/reference.md) | HTTP サーバー、停止管理、子処理の管理 |
| [`profile.system`](../../../runtime/profiles/system/reference.md) | OS シグナルの購読、取消し、マスクの復元 |

ブラウザー配布の Core Wasm はホストの Web API を取り込みません。`profile.web` のネイティブ検証用 API とブラウザー用ローダーは、それぞれの契約に従います。 [ブラウザー配布と `profile.web`](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile)

## 処理系を調べる

[言語機能と処理系の接続](../../../compiler/execution/reference/language-implementation.md)で、ターゲット解決と型検査の設定、型付き AST・MIR の値と効果行、ネイティブの値表現、実行グラフを確認できます。処理系の出力を検査するときは、出力形式ごとの版と、検証した実行経路を確認してください。
