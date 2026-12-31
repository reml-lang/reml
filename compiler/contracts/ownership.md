# 共有形式の正本と利用側

[公開モジュール一覧](src/lib.rs)と照合する表です。段階は処理系再編の担当区分を表します。生成物から元の定義を更新せず、定義側の変更と利用側の照合を一緒に行います。

## 提供元に移した定義

| 段階 | 正本 | 生成方向と利用側 | 維持する互換性 |
| --- | --- | --- | --- |
| 02 | [MIR](../mir/src/lib.rs)、`c_scalar`、`collection_key`、`native_io` | 解析結果 → MIR → インタプリタ、LLVM、デバッガ | `frontend-mir/0.8` の版、参照・型・値の検査 |
| 02 | [解析の共有型](../analysis/model/src/lib.rs)の `semantic_query`、`canonical_json`、`fixed_integer_semantics` | 解析結果 → 問い合わせ応答、識別子と整数演算の検査 → IDE・実行側 | 正規化とハッシュ、幅・符号・境界値 |
| 02 | 同じ共有型の `effect_row`、`effect_contract`、`effect_outcome`、`handler_completeness`、`handler_residual` | 推論 → 効果行・処理後の残余 → MIR と実行時検査 | 効果名、残余、検査結果と証拠 |
| 02・05 | [標準 API の識別子](../../compiler/contracts/ids/src/lib.rs) | 各分野の宣言と MIR の双方が参照 → 型検査、組込み操作の選択 | 公開パスと ID。生成済み一覧から ID を逆算しない |
| 03 | [ターゲット解決](../driver/src/target_resolver.rs)と[実行条件](../driver/src/lib.rs) | プロジェクト・CLI → 選択と拒否理由 → 各エンジン | 優先順位、診断コード、対象とホストの組合せ |
| 03 | [Wasm コンポーネント生成](../backend/wasm/src/lib.rs) | Core Wasm と WIT → ライブラリ・コマンド → Wasmtime | 公開名、インポート、WASI の版 |
| 04 | [CLI](../../tools/reml/src/cli/)と[デバッガ](../../tools/reml/src/mir_dap.rs) | 引数 → 実行要求 → 標準出力・標準エラー・DAP | コマンド名、終了状態、単独起動と CLI 経由の応答 |

[経路表](../driver/routes/data/)と[検査実装](../driver/routes/src/)は段階 02 でドライバーに移しました。各表の入力は操作・実行方式・試験の所在です。標準 API 一覧との照合結果を経路の試験が使用します。モジュールの旧名は再公開しません。

| 旧名 | 現行モジュール | 維持するもの |
| --- | --- | --- |
| `racpeh_async_route_matrix` | `async_execution_routes` | 非同期操作の対応境界 |
| `rfcpeh_public_execution_routes` | `public_execution_routes` | 公開操作の対応状況と保存形式 `reml.rfcpeh-public-execution-routes/1` |
| `rndpech_execution_availability` | `execution_availability` | 通信とデータ操作の可否と根拠 |
| `rppeth_parse_route_matrix` | `parse_execution_routes` | パーサー操作の実行経路と検証段階 |

## 共有クレートに残す定義

以下の正本は `compiler/contracts/src/` の同名モジュールです。表の担当が意味を決め、他の利用側も単独で読み書きできる共通形式と検査をここに残します。例えば ABI 変更に対して処理系がランタイムの実装をリンクせずに検査でき、ツールも CLI の実行ファイルを依存先にせずに公開面を確認できます。

| 段階・担当 | モジュール | 生成方向と利用側 | 共通形式として維持するもの |
| --- | --- | --- | --- |
| 03・解析 | `canonical_language_profile`、`dsl_export`、`embedding_map`、`trait_environment` | 言語設定・解析結果 → パッケージ、IDE、コード生成 | 言語版、埋込み位置、型環境の証拠とハッシュ |
| 03・ドライバー | `build`、`execution`、`target_profile`、`target_layout` | ビルド要求と対象 → エンジン、検証ツール | プロファイル、対象 ABI、結果と終了状態 |
| 03・実行基盤 | `channel_metrics`、`concurrency_model`、`concurrency_progress`、`concurrency_trace`、`execution_graph`、`execution_graph_abi` | 実行計画 → 実行側 → 計測・追跡 | 実行グラフの ABI と順序、観測値 |
| 03・実行基盤 | `float_math`、`native_embedding`、`runtime_link_contract`、`value_reads`、`resource_cost`、`resource_limits`、`worker_stack` | 値・呼出規約・制限 → コード生成、ホスト、ランタイム | 数値境界、シンボル、値の所有・解放条件、制限単位、コンパイラの各段階のスタック |
| 03・Wasm と WASI | `wasm_artifact`、`wasm_component`、`wasi_async`、`wasi_capability` | 生成物・インポート → ホストの事前検査、配布ツール | マニフェスト、WIT と権限の対応 |
| 04・CLI | `cache_root`、`cli`、`cli_decoder`、`cli_surface`、`testing` | 宣言 → CLI、検査器、補完、IDE、試験報告 | 既定の保存場所、引数、出力の版と診断、試験結果 |
| 04・計測と配布 | `measurement`、`promotion` | 実行記録 → 計測・リリース検証 | 証拠の版、単位と判定条件 |
| 05・プラグイン | `native_plugin`、`realtime_plugin`、`resource_plugin` | 登録情報 → ビルドと実行時の受入れ検査 | ABI、コールバック、登録版と資源条件 |
| 05・標準 API | `stdlib`、`stdlib_api`、`stdlib_typed_contract` | [各分野の宣言](../../libraries/std/README.ja.md#宣言と生成物) → 共通の型・生成データ → 解析と各エンジン | ID、署名、効果と型の指紋 |
| 05・標準 API の照合 | `stdlib_consolidation_control`、`stdlib_implementation_inventory`、`stdlib_route_coverage`、`stdlib_symbol_inventory` | 保守入力・生成データ → 実装、シンボル、経路の差分検査 | 証拠の所在、対応状況と集計基準 |
| 05・解析 API と通信 | `std_parse_availability`、`std_parse_evidence`、`net_http_audit` | 分野の試験と記録 → ツール・実行経路の照合 | 監査項目、判定と根拠 |

`cargo test --locked -p reml_contracts` で共有形式を検査します。新しい変換やコマンド処理は表の担当に実装し、独立して共有する必要が生じた型と検査だけを共通化します。
