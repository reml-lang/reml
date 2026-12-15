# 実行方式と対象の選択

[ドライバー](src/lib.rs) は実行方式、ターゲット、エントリ、ホストを選び、ビルドと実行で受け付けられる条件を検査します。[ターゲット解決](src/target_resolver.rs)ではプロジェクトのルートとプロファイルの出所を確認します。[MIR の事前検査](src/preflight.rs) では実行グラフや C 連携の操作を実行できるか照合します。実行条件を満たさない場合は診断を返し、呼び出し側で表示と終了状態を決めます。

[公開 CLI](../../tools/reml/src/cli/reml/run_build_command.rs) が引数を実行要求へ変換し、選択結果に従って [実行エンジン](../execution/README.md)を起動します。エンジンはコンパイル、リンク、子プロセスの管理と出力の収集を担当します。

[実行経路表](routes/data/)は標準 API ごとの対応状況と根拠となる試験を記録します。[経路表の検査](routes/src/lib.rs) は生成用の API 一覧と照合するため、通常の起動時には読み込みません。旧識別子と現行の担当は[契約の対応表](../contracts/ownership.md)にまとめています。

```sh
cargo test --locked -p reml_driver -p reml_execution_routes
```
