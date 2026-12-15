# 調査ノート・計画書から Rust が読み込む入力

[再編計画](README.md)の開始時点の記録。2026年12月15日に Rust の `include_str!` で読み込む入力を集計した。行番号は調査当時のもので、リンクは移動後のファイルを指す。

移動前は Rust 13ファイルの23か所から異なる16ファイルを参照していた。試験時だけの入力も含む。すべて本体側に配置し、現行の検査で研究資料への直接参照がないことを確認した。

| 番号 | 入力 | 参照側と行番号 | 移管先 |
| ---: | --- | --- | --- |
| 1 | [block-current.reml](../../../spec/control/cases/try/block-current.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 5行、[frontend/propagation_scope.rs](../../../compiler/frontend/tests/propagation_scope.rs) 47行 | `spec/control/cases/try/` |
| 2 | [block-expanded.reml](../../../spec/control/cases/try/block-expanded.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 7行、[frontend/propagation_scope.rs](../../../compiler/frontend/tests/propagation_scope.rs) 35行 | `spec/control/cases/try/` |
| 3 | [loop-result.reml](../../../spec/control/cases/try/loop-result.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 14行、[frontend/propagation_scope.rs](../../../compiler/frontend/tests/propagation_scope.rs) 36行 | `spec/control/cases/try/` |
| 4 | [related-check.reml](../../../spec/control/cases/try/related-check.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 16行、[frontend/tests.rs](../../../tools/lsp/src/server/propagation/tests.rs) 70行、[frontend/propagation_scope.rs](../../../compiler/frontend/tests/propagation_scope.rs) 37行 | `spec/control/cases/try/` |
| 5 | [calls.reml](../../../spec/values/cases/calls/calls.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 41行 | `spec/values/cases/calls/` |
| 6 | [units.reml](../../../spec/values/cases/calls/units.reml) | [execution/propagation_scope.rs](../../../tools/reml/tests/propagation_scope.rs) 43行 | `spec/values/cases/calls/` |
| 7 | [buffer-generate-and-for.reml](../../../spec/control/cases/buffer/buffer-generate-and-for.reml) | [frontend/typeck_array_literal.rs](../../../compiler/frontend/tests/typeck_array_literal.rs) 700行 | `spec/control/cases/buffer/` |
| 8 | [buffer-iteration-conflict.reml](../../../spec/control/cases/buffer/buffer-iteration-conflict.reml) | [frontend/typeck_array_literal.rs](../../../compiler/frontend/tests/typeck_array_literal.rs) 720行 | `spec/control/cases/buffer/` |
| 9 | [layout_api.reml](../../../spec/boundaries/cases/layout/layout_api.reml) | [frontend/typeck_c_struct.rs](../../../compiler/frontend/tests/typeck_c_struct.rs) 332行 | `spec/boundaries/cases/layout/` |
| 10 | [p1-normal-api-prototype.reml](../../../compiler/frontend/tests/fixtures/inference/p1-normal-api-prototype.reml) | [frontend/typeck_inference_report.rs](../../../compiler/frontend/tests/typeck_inference_report.rs) 256行 | `compiler/frontend/tests/fixtures/inference/` |
| 11 | [ph5-analysis-warning-plan.json](../../../compiler/frontend/tests/fixtures/parse/ph5-analysis-warning-plan.json) | [frontend/parse_analysis_diagnostics.rs](../../../tools/lsp/src/server/tests/parse_analysis_diagnostics.rs) 7行、[frontend/parse_analysis_diagnostics.rs](../../../tools/lsp/src/server/tests/parse_analysis_diagnostics.rs) 37行、[frontend/comparisons.rs](../../../tools/lsp/tests/lsp_parse_analysis/comparisons.rs) 11行 | `compiler/frontend/tests/fixtures/parse/` |
| 12 | [RPME-canonical-profile-v5.md](../../../compiler/contracts/tests/fixtures/profiles/RPME-canonical-profile-v5.md) | [contracts/canonical_language_profile.rs](../../../compiler/contracts/src/canonical_language_profile.rs) 784行 | `compiler/contracts/tests/fixtures/profiles/` |
| 13 | [0-3-contract-and-schema.md](../../../libraries/std/parse/0-3-contract-and-schema.md) | [parse-plan/lib.rs](../../../libraries/std/parse/plan/src/lib.rs) 611行 | `libraries/std/parse/` |
| 14 | [非同期のengine-route-matrix.csv](../../../compiler/driver/routes/data/async/engine-route-matrix.csv) | [driver/routes/async_execution_routes.rs](../../../compiler/driver/routes/src/async_execution_routes.rs) 8行 | `compiler/contracts/data/execution/async/` |
| 15 | [解析のengine-route-matrix.csv](../../../compiler/driver/routes/data/parse/engine-route-matrix.csv) | [driver/routes/parse_execution_routes.rs](../../../compiler/driver/routes/src/parse_execution_routes.rs) 8行 | `compiler/contracts/data/execution/parse/` |
| 16 | [surface-fixture-matrix.csv](../../../libraries/std/parse/api/surface-fixture-matrix.csv) | [contracts/std_parse_availability.rs](../../../compiler/contracts/src/std_parse_availability.rs) 11行 | `libraries/std/parse/api/` |

## 比較するもの

- 1〜4 は一つの変更で扱う。入力は同じバイト列を保ち、[最初の試行](README.md#pilot)の手順で比べる。
- 5〜6 は言語機能を比較したサウンドの実例。外部ラベル、パイプ、単位変換を試す。実行試験の標準出力と終了値に加え、[音声のローカル検査](../../ci/README.md)の対象を確認する。
- 7〜11 は担当する型検査や LSP の試験と一緒に扱う。適合試験にするものと、特定の処理系の診断を再現する入力を区別する。11 は複数の試験から一つの JSON を読む。
- 12〜13 は Markdown の中身自体を試験が比較する。先に表のどの項目を検査するかを固定する。13 の場合は公開名、操作、入力種別、段階の対応を維持し、将来は同じ定義から表を生成して差を検出する。
- 14〜16 は名前が似ていても用途が違う。エンジンごとの経路、対応する操作、提供段階と出典を比較する。16 は [実装中の出典パス](../../../compiler/contracts/src/std_parse_availability.rs)も照合し、各 CSV の生成元、生成コマンド、読込先を一緒に確認する。

## この一覧に含まれない参照

分割した文字列から組み立てるパス、通常のファイル読み込み、生成データ内の参照、CI の起動条件、スクリプト、サイトや文書のリンクは別に確認する。例えば [Phase 4 の実行器](../../examples/run_phase4_suite.py) が参照する試験表や [標準ライブラリの検査](../../stdlib_api/run.mjs)で使うマニフェストがある。検索結果がゼロになった後も、本体だけの環境で実行して確認する。
