# 再編に伴う照合と継続課題

2026年12月15日。本体 `c67e644c` の作業開始時点と照合する。同じ失敗を再現しても合格には数えない。修正時は下記の入力と判定を個別に確認し、仕様の意味を変える場合は規則と適合例を併せて見直す。[実行環境と手順](reproduce.md)を参照。

## 担当と再開条件

| 担当 | 検査と対象 | 次に判断すること |
| --- | --- | --- |
| [標準 API](../../../libraries/std/maintenance.md) | `node dev/stdlib_api/generate.mjs --check` で値 API 226件の完了証跡が不足 | 各 ID の実行経路と完了証跡を対応付ける。生成物、登録、実行証跡の判定を分け、保留17件と互換187件の扱いを維持する |
| [命名監査](../../scripts/api_naming_audit/) | `node dev/scripts/api_naming_audit/audit.mjs --check` の `formalFindings` 10件（[一覧](../../scripts/api_naming_audit/findings.jsonl)の `API-NAMING-0001` 〜 `API-NAMING-0010`）。終了値は0 | 公開名と互換名の根拠を確認し、変更時は移行先を定めてから監査を再実行する |
| [Wasm 実行](../../../compiler/execution/src/engines/component_wasm.rs) | [V14-B005](../../../docs/books/programming/examples/V14/check/component_surface.reml) でレコード分解の代わりに `echo_record({ x: 2, y: 3 }).x - 2` を返すと、WASI 0.2 reactor のリンク時に `reml_field_access` が未解決になる | 直接のフィールド参照と分解の生成コードを比較し、同じ入力で Wasmtime の往復試験を行う |
| [C 連携](../../../tools/bindgen/) | `python3 dev/ci/interop/verify-bindgen.py` の `sum_samples` | 推論した `!{panic, ffi}` と宣言 `!{unsafe, ffi}` の差による `effects.contract.mismatch` を検討する。データ配置の検査は独立して実行する |
| [構文](../../../compiler/syntax/)と[仕様試験](../../../compiler/frontend/tests/) | `--test spec_core` の `ch1_mod_003_accepts_module_and_use_prefix` | 文字列の波括弧を補間として解釈する規則と、モジュールを検査する入力の意図を照合する |
| [所有権解析](../../../compiler/analysis/)と [CLI](../../../tools/reml/) | `--test reml_cli_shell` の `llvm_aot_storage_preserves_frozen_snapshots_and_cleans_up_conflicting_loans`、`mir_cli_observes_updates_in_read_views_and_preserves_frozen_snapshots` | `type.shareable.requires_owned_transfer` の適否を確定してから、読み取りビューと凍結後の値を MIR と AOT で再検査する |
| [整形](../../../tools/fmt/)とフロントエンド | `--test formatter_cli_contract` の `canonical_check_rejects_manual_migration_as_fail_visible`、`formatter_preserves_at_sigil_and_rewrites_registry_safe_aliases`、`selected_slice_emits_versioned_semantic_report_and_is_idempotent` | プロファイルの版、`isize`、`@calling_convention` の正規化条件を確認し、終了値、出力と再適用結果を比較する |

Rust 試験は `cargo test --locked --manifest-path compiler/frontend/Cargo.toml` に表の対象を加える。`reml_cli_shell` は `tools/reml/Cargo.toml` を使う。適合例で保存済み標準出力がない場合は、規則上の根拠がそろうまで未判定とする。

## 独立したクレートの試験で再現した問題

`cargo xtask test compiler/analysis` では移管前にも失敗する15件を確認した。移管前の `parser::expr_assignment::tests` のうち型検査が必要な試験は `typeck::assignment_tests` にある。構文のみの試験と分けて実行する。

| 担当と試験 | 失敗した表明と再開条件 |
| --- | --- |
| [代入](../../../compiler/analysis/src/typeck/assignment_tests.rs)の `array_elements_do_not_become_assignable_through_mutable_bindings`、`snapshots_require_structurally_immutable_values` | 配列への代入を MIR として出力できる条件、スナップショットの `type.shareable.requires_owned_transfer` を、所有権の規則と照合する |
| [効果の上限](../../../compiler/analysis/src/typeck/driver/tests/safety.rs)の `explicit_effect_bounds_limit_direct_and_transitive_effects` | 診断の位置が `!{io}` と `panic("stop")` のどちらを指すべきか確定する |
| [標準型と構築子](../../../compiler/analysis/src/typeck/driver/stdlib_surface/types.rs)の5件 | 型の期待数と現行数は encode 43→50、system.config 10→14、system.flags 17→14、system.runtime 24→31。構築子は interop 12→23。system.runtime の構築子も45→64。現行宣言と個々の型・構築子を照合する |
| [標準の値と関数](../../../compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs)の7件 | 固定数と現行数は concurrency 87→106、encode 52→56、interop 50→62、io 41→60、path 23→27、system.runtime 27→28。数学関数の登録段階を一律に `base_value` とする検査は `complex.*` と `is_finite` の `dependent_value` に対応していない。各宣言の登録段階、別名と署名も検査する |

[標準解析の統合試験](../../../compiler/frontend/tests/typeck_std_parse_bindings.rs)は `cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_standard typeck_std_parse_bindings::` で実行する。`authoring_parse_cst_ownership_smoke_is_typechecked`、`precedence_builder_supports_persistent_copies_and_multiple_builds`、`std_parse_precedence_builder_closure_dsl_is_typechecked` は `effects.contract.must_use` が発生する。結果の扱いを用例ごとに確認する。`println_import_forms_share_the_canonical_contract` は `()` と `Result<(), IoError>` の差を確認する。

## 開発環境の分離時に追加で確認した問題

`cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test command_line plugin_cli_contract::` の `plugin_artifact_selection_reports_distribution_and_compatibility_per_artifact` は、分離前と独立した2つの配置で拒否理由の検査に失敗した。試験用の成果物ごとに期待した理由と出力された理由を照合する。導入キャッシュを作り直す操作とは別に判定する。

## 公開前に保守担当が確認すること

- [脆弱性の報告](../../../SECURITY.ja.md)には GitHub の非公開報告を使う。公開前に担当者と返信手順を確認し、公開直後に有効化、受信試験、日英の案内更新を行う。
- [本体の許諾](../../../LICENSE)は Reml の権利者が提供するコード、文書、書籍、作例、C ライブラリを含む。第三者の[コードの表示](../../../THIRD_PARTY_LICENSES.md)と[文書の表示](../../../docs/THIRD_PARTY_NOTICES.md)は個別に維持し、配布対象と同梱物を照合する。
- 過去の研究資料へのリンクは本文から外した。原稿・生成サイトの検査では、非公開の資料を参照しなくても導入と再現ができることを確認する。
- 過去の変更履歴には開発環境のパスが含まれる。配布用の実行ファイル、静的ライブラリ、デバッグ情報にもビルド時のパスが残り得る。公開対象の参照範囲を決め、生成サイトと最終配布物をそれぞれ検査する。開発用の試験配置をそのまま配布しない。

リポジトリの公開判断はこれらの確認後に行う。
