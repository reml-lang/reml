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

[実行プロファイル](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)は、`normal` や `deterministic` など、エンジンの動作条件を指定します。ランタイムプロファイルは、HTTP サービスの機能をパッケージとして提供します。利用する前に、対応環境と必要な権限を確認してください。

| 名前空間 | 提供する機能 |
| --- | --- |
| [`profile.service.*`](../../../runtime/profiles/service/reference.md) | HTTP サーバー、停止管理、子処理の管理 |

ブラウザー配布の Core Wasm はホストの Web API を取り込みません。 [ブラウザー配布](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile)

## 処理系を調べる

[言語機能と処理系の接続](../../../compiler/execution/reference/language-implementation.md)で、ターゲット解決と型検査の設定、型付き AST・MIR の値と効果行、ネイティブの値表現、実行グラフを確認できます。処理系の出力を検査するときは、出力形式ごとの版と、検証した実行経路を確認してください。
