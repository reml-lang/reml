# std.parse

[利用者向けの契約](reference.md)から、使いたい操作と制約を確認する。実装や試験を変更するときは、変更内容に応じて次の資料を照合する。

| 確認したい内容 | 参照先と担当 |
| --- | --- |
| 型、構築子、値、署名、効果、所有権 | [公開宣言](api/declarations.json)は [型・構築子](api/declarations.rs)と [値の契約](api/values/mod.rs)から生成する。独自の型スキームは [型検査の登録](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/parse.rs)で確認する |
| 実行計画の保存と検証 | [契約とスキーマ](0-3-contract-and-schema.md)、[実行計画と評価器](plan/README.md)。各実行方式が共有する |
| ライブラリの処理 | [合成](src/combinator/mod.rs)、[回復](src/combinator/recovery.rs)、[ストリーム処理](plan/src/stream.rs)、[構文木](src/cst.rs)、[演算子](src/op_builder.rs) |
| 実行時の状態と所有権 | [パーサーのハンドル](../../../runtime/src/parse/ffi/parser_handles.rs)、[ストリーム継続の取得と解放](../../../runtime/src/parse/ffi/stream_runtime.rs)、[ABI 変換](../../../runtime/src/parse/ffi.rs) |
| 実行環境との接続 | [インタプリタ](../../../compiler/interpreter/src/eval/named_operations/parse_run.rs)、[実行時の計画評価](../../../runtime/src/parse/ffi/runtime_plan_execution.rs)、[ネイティブ ABI](../../../runtime/src/stdlib/parse/abi.rs) |
| 実行方式別の対応判定 | [実行試験の入力と結果](api/README.md)、[対応判定の実装](../../../compiler/contracts/src/std_parse_availability.rs)、[経路の検査](../../../compiler/driver/routes/src/parse_execution_routes.rs) |
| 適合例と判定の根拠 | [基本例](tests/core/)、[適合例](tests/matrix/)、[期待値](tests/expected/)、[実行例](tests/fixtures/)、[判定時の資料](tests/evidence/) |
| 設計と再検証 | [設計判断](decisions/rationale.md)、[再検証条件](maintenance.md) |

## std.parse.run の署名を確認する

[値の宣言](api/values/mod.rs)の `explicit_signature` を [共通契約](../../../compiler/contracts/src/stdlib/v3/mod.rs) が `parse_value_signature` として公開する。[型検査](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/parse.rs)の `apply_std_parse_execution` が型スキームへ変換し、[補完](../../../tools/lsp/src/server/standard_api.rs)も同じ宣言を使う。[補完の試験](../../../tools/lsp/src/server/tests/completion_hover.rs)は生成した JSON と[公開原稿](reference.md)の署名も照合する。[型検査の試験](../../../compiler/frontend/tests/typeck_p50_parse_portable_boundaries.rs)で正しい型の推論と誤った引数の拒否を確かめる。

## 変更時の確認

リポジトリのルートで `cargo xtask test libraries/std/parse` を実行すると、宣言・適合例、実行計画、実行可否、補完と型検査をまとめて確認できる。合成・回復や解放順を変更したときは `REML_PARSE_RUNTIME=1 cargo xtask test libraries/std/parse` で実行時間の長いランタイム試験も含める。

個別に確認する場合は次のコマンドを使う。実行計画の単体試験には LLVM や音声機器を必要としない。

```sh
cargo test --locked --manifest-path libraries/std/parse/plan/Cargo.toml
cargo xtask parse-evidence check
cargo test --locked --manifest-path compiler/contracts/Cargo.toml --lib -- std_parse_availability
cargo test --locked --manifest-path tools/lsp/Cargo.toml --lib -- std_parse_completion_and_hover_expose_generated_availability
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_p50_parse_portable_boundaries -- parse_test_only_slice_16
cargo xtask structure-check
```

[標準 API 全体の生成と照合](../README.md)に加え、公開宣言や試験入力を変更したら `cargo xtask parse-evidence generate` で再生成する。[宣言と試験の照合手順](api/README.md)に従って差分を確認する。実行方式が増えた場合は、対応する実機や対象環境での実行記録も更新する。

## パーサーの合成と回復

[公開型と Rust API](src/combinator/mod.rs)から下表の各実装を呼び出す。ファイル名は [合成処理のディレクトリ](src/combinator/) を基準に読む。計測結果を保存するホストの処理は、解析中の可変状態を借用しない。

| 担当 | 実装 | 変更時に確認する点 |
| --- | --- | --- |
| メモ化・左再帰・資源管理 | `memo_execution.rs`、`memo_storage.rs`、`left_recursion_state.rs`、`resource_budget.rs` | 可変状態は `ParseState` が保持する。局所的な判定値と復元対象を区別する |
| 初期化・復元・設定 | `state_initialization.rs`、`state_snapshot.rs`、`configuration_codec.rs`、`recover_configuration.rs` | 入力を共有する条件、設定の複製、状態の復元範囲 |
| 連結・式・回復 | `sequence_pair.rs`、`sequence_bind.rs`、`alternation.rs`、`repetition_*`、`expression_*`、`recovery.rs`、`insert_recovery.rs` | 子の呼び出し順、確定・消費フラグ、巻き戻しと値の所有権 |
| 字句・空白・入力 | `input_model.rs`、`input_progress.rs`、`identifier_*`、`lex_configuration.rs`、`lexical_space.rs`、`space_scope.rs`、`layout_*` | 必要な入力、位置、設定だけを借用し、空白規則と字下げ状態を保存・復元する |
| 計測・診断・DSL | `profile_observation.rs`、`diagnostic_model.rs`、`guard_projection.rs`、`dsl_context.rs`、`dsl_metadata.rs`、`token_recording.rs` | 読み出しと更新を分け、トークンや診断の順序を維持する |
| 実行結果 | `batch_result.rs`、`reply_model.rs`、`runner_protocol.rs` | 解析結果、CST、計測結果の確定はライブラリ、親ディレクトリの作成、直列化と保存は [ホスト](../../../runtime/hosts/io/src/parse_profile.rs) が担う |

[公開契約の試験](../../../runtime/tests/parse_combinator.rs)と各モジュールの単体試験で、成功時の結果、拒否時の診断、値の複製・解放、復元範囲を確認する。空入力で成功する試験用パーサーは `repetition_contract_tests` が管理し、回復の試験にも共有する。過去の判定は [CMR実行台帳（移行元の記録）](../../../docs/migration/README.md#過去の記録を調べる) を参照してください。
