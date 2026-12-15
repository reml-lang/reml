# practical スイート

Phase 4 のシナリオマトリクスで「実務投入」「監査ログ付き」のケースを共通化するためのディレクトリです。Chapter 3 の仕様（IO/Diagnostics/Runtime/Env）から引用した `.reml` を `tests/examples/practical/<domain>/<scenario>/` 階層で整理し、`tests/expected/practical/` 内のゴールデンと 1:1 対応させます。

- `std_io/file_copy/`: `std.io.*` + `std.path.*` の Reader/Writer、Sandbox、監査ログの組み合わせ
- `std_path/security_check/`: SecurityPolicy による拒否と診断 (`path.security.*`) の固定化
- `std_system_config/audit_bridge/`: bridge 系 practical sample。`@dsl_export` で Runtime Bridge を登録し、Manifest ダンプと Stage 整合性を確認する
- `std_system_config/config_load/`: `std.system.config.parse_yaml_stream` を使う config load practical representative
- `std_system_config/runtime_api/`: `std.system.config.load / validate / compare / apply_diff` を使う runtime API representative
- `std_encode/schema/`: `std.encode.schema` の `schema` / `infer_schema` / quality / stats を使う最小 practical representative
- `std_db_migration/`: `std.db.migration` の planning / safety helper を束ねる最小 practical representative
- `std_text/base_text/`: `std.text` 基礎面 (`TextBuilder`, `find`, `replace`, `display_width`) と `std.text.unicode` 接点の最小 practical representative
- `std_text/unicode/`: `std.text.unicode.*` の正規化 / grapheme pattern / width façadeの current practical representative と edge fixture
- `std_text/pretty/`: `std.text.pretty.*` のレイアウト最小例（extension lane practical representative）
- `std_text/regex/`: `std.text.regex.*` の compile/run/is_match 最小例（extension lane practical representative）
- `std_text/template/`: `std.text.template.*` の compile/render_to_string 最小例（extension lane practical representative）
- `std_collections/first_gate/`: `std.collections` の `Iter` + `List` / `Map` / `Set` basics を束ねる first gate practical representative
- `std_collections/extension_lane/`: `std.collections.table` / `cell` / `ref` と `Box` helper を束ねる extension lane practical representative
- [C 互換の連結リスト](../../../docs/examples/interop/c_linked_list/README.md)では、直接フィールド操作と `Option` の null 表現を使い、C 側が確保したノードを Reml で連結します。
- `std_iter/traits/`: generic・conditional impl、default method、supertrait、associated typeを束ねる `std.iter.traits` practical representative
- `std_math/base_numeric/`: `std.math` の `round_to` / `truncate_to` / `clamp` / `mean` / `variance` / `percentile` を使う canonical practical representative
- [偏角の原理](../../../docs/examples/numerics/argument_principle/main.reml)では、複素数と実数の混合演算、`Math.abs`、`Math.TAU` を使って円内の多項式の零点を重複度込みで数えます。
- [複素数のニュートン法](../../../docs/examples/numerics/complex_newton/main.reml)では、`..=`、`C.is_finite`、検査付き除算を使って `z³ − 1 = 0` を解きます。
- `std_math/quantiles/`: `std.math.quantiles` を使う richer statistics lane の practical representative
- `std_math/histogram/`: `std.math.histogram` を使う next richer statistics lane の practical representative
- `std_math/correlation/`: `std.math.correlation` を使う richer statistics lane の practical representative
- `std_math/linear_regression/`: `std.math.linear_regression` を使う richer statistics lane の practical representative
- `std_tools_test/snapshot/`: `std.tools.test.assert_snapshot` のスナップショット最小例
- `std_tools_test/table/`: `std.tools.test.table_test` の table-based 最小例
- `std_tools_test/fuzz/`: `std.tools.test.fuzz_bytes` の fuzz 最小例
- `std_tools_test/dsl/`: `std.tools.test.test_parser` と `std.parse` を併用する parser test DSL の最小例。`error_expectation_basic` / `ast_matcher_basic` / `golden_case_basic` を current live representative として扱う
- `std_system_flags/parse_flags/` は `std.system.cli` でフラグと位置引数を一緒に解析する例です。
- `std_parse/`: JSON subset、expression、configuration、template lexer、lossless CSTのcanonical practical representatives
- `std_text_doc/`: `std.text.doc.*` のドキュメント生成最小例（extension lane practical representative）
- `std_tools_syntax/`: `std.tools.syntax` の derive / syntax helper 最小例
- `std_tools_lsp/`: `std.tools.lsp` の diagnostic / publish helper 最小例
- `embedded_dsl/`: Markdown + Reml の埋め込み DSL 合成例。`embedded_dsl(...)` / `with_embedded(...)` / `ContextBridge::inherit(...)` / `EmbeddedMode::*` / `std.tools.lsp.server` の current practical representative と振る舞い sample を含む
- `std_system_diagnostics/`: `std.system.diagnostics` の `attach_audit` bridge current representative
- `std_system_audit/`: `std.system.audit` の `AuditEnvelope.metadata` に `scenario.id` と Stage 情報を記録する current practical representative
- `std_system_runtime/capability/`: `std.system.runtime.verify_capability_stage` を使う current practical representative
- `std_platform_system_env/envcfg/`: `std.platform.system.env` の current practical representative
- `std_concurrency/task/`: `std.concurrency.task` の `sleep_async` / `future.map` / `timeout` を使った最小例
- `std_concurrency/stream/`: `std.concurrency.stream` の `from_iter` / `with_plan` / `with_resource_limits` を使った最小例
- [並列処理の例](../../../docs/examples/README.ja.md#並列処理)では、`Par.generate`・`Par.reduce_chunks`・`Par.reduce_range` を使います。
- `std_concurrency/actor/`: `std.concurrency.actor` の `create_channel` / `channel_metrics` / `send` / `receive` を使った最小例
- `std_net/`: `std.net.url.parse`、`std.net.http.client` / `request`、`std.net.socket.udp.bind` / `send_to` を使う network practical representative

live test/guide 導線は `tests/examples/practical/std_io/` / `tests/examples/practical/std_path/` / `tests/examples/practical/std_*` に集約します。旧top-level `examples/std_io/` / `examples/std_path/` は重複していたため廃止しました。

## 役割

`tests/examples/practical` は canonical sample スイートです。`canonical.reml` を持つ系列は、`docs/guides` から優先的に参照してよい実務代表例として扱います。

`std_system_config/audit_bridge/` は DSL export / capability registry の bridge 系 practical sample として扱います。`std_system_config/config_load/` は config load 実務面の practical representative、`std_system_config/runtime_api/` は runtime API representative であり、runtime fixture や manifest representative とは混在させません。

`std.system.cli` の例は、フラグと位置引数、二つの位置引数を持つサブコマンド、異なる引数を持つ複数のサブコマンドを扱います。 [フラグと位置引数](std_system_flags/parse_flags/basic_ok.reml) [formatコマンド](std_system_flags/format/basic_ok.reml) [複数サブコマンド](std_system_flags/validate/basic_ok.reml)

`std_system_diagnostics/` は `std.system.diagnostics` の current practical representative として扱います。[canonical.reml](std_system_diagnostics/canonical.reml) を `DiagnosticBuilder.attach_audit` / `std.system.diagnostics.emit` bridge の正本として読みます。

`std_system_audit/` は `std.system.audit` の current practical representative として扱います。[stage_tag_capture.reml](std_system_audit/stage_tag_capture.reml) を `AuditEnvelope.metadata` に `scenario.id` / `effect.stage.required` を入れる minimal representative として固定します。

`std_platform_system_env/envcfg/` は旧 `std.platform.system.env` practical bucket の current rename 先であり、現行 canonical owner である `std.platform.system.env` の practical representative として扱います。[env_merge_by_profile.reml](std_platform_system_env/envcfg/env_merge_by_profile.reml) を正本とし、`Env.platform_info()` と env-profile merge helper を組み合わせる成功例として固定します。

`std_parse/` は `std.parse` のcurrent practical representative群です。[json_subset.reml](std_parse/json_subset.reml)、[expression.reml](std_parse/expression.reml)、[config.reml](std_parse/config.reml)、[template_lexer.reml](std_parse/template_lexer.reml)をbatch/lexer/token実行の最小正本、[cst_lossless.reml](std_parse/cst_lossless.reml)をlossless tooling正本として扱います。streaming TLVはruntime smokeの`std-parse-binary-tlv-g10-smoke.reml`を実行証拠とします。

`testing/first_class_basic.reml` は`test`宣言、`expect` / `require`、tag、ignore、
static discoveryとstable ID再実行の第一級test最小例です。通常の`main` smokeではなく、
`reml test --list`または`reml test --id ...`で使用します。

`std_text/base_text/` と `std_text/unicode/` は、`std.text` close 判定済み mainline の execution-confirmed practical representative です。[canonical.reml](std_text/base_text/canonical.reml) を Base Text representative、[grapheme_nfc_mix.reml](std_text/unicode/grapheme_nfc_mix.reml) を Unicode representative として固定し、[grapheme_boundary_edge.reml](std_text/unicode/grapheme_boundary_edge.reml) は edge fixture として扱います。

`std_text/pretty/` は `std.text` mainline ではなく extension cluster の execution-confirmed practical representative です。[layout_width_basic.reml](std_text/pretty/layout_width_basic.reml) を `std.text.pretty` current lane の representative として扱い、mainline representative とは分けて読みます。2026-04-03 時点で `reports/build-artifacts/stdlib-rebuild-pipeline/std-text-pretty-smoke` により fixed pipeline 実証まで完了しています。

`std_text_doc/` は `std.text.doc` extension cluster の execution-confirmed practical representative です。[basic_generate_ok.reml](std_text_doc/basic_generate_ok.reml) を `extract` / `render_markdown` / `render_html` / `run_doctest` の最小 representative として扱い、`std.text.pretty` lane とは分けて読みます。fixed pipeline artifact は `reports/build-artifacts/stdlib-rebuild-pipeline/std-text-doc-smoke` を正本とします。

`std_tools_syntax/` は `std.tools.syntax` の current frontend practical representative です。[auto_derive_basic.reml](std_tools_syntax/auto_derive_basic.reml) を `collect_with_source` / `standard_capabilities` / `apply_standard_capabilities` の最小 representative として扱い、`std.tools.lsp` の transport helper や `embedded_dsl/` の `Lsp.server` representative とは分けて読みます。2026-04-09 時点では frontend owner を [typeck_std_tools_syntax_bindings.rs](../../../compiler/frontend/tests/typeck_std_tools_syntax_bindings.rs) と [std_tools_syntax_practical_samples.rs](../../../compiler/frontend/tests/std_tools_syntax_practical_samples.rs) に固定してよい段階です。

`std_tools_test/` は `std.tools.test` の current frontend practical representative 群です。[basic_ok.reml](std_tools_test/snapshot/basic_ok.reml) を snapshot representative、[basic_ok.reml](std_tools_test/table/basic_ok.reml) を table representative、[basic_ok.reml](std_tools_test/fuzz/basic_ok.reml) を fuzz representative、[error_expectation_basic.reml](std_tools_test/dsl/error_expectation_basic.reml)、[ast_matcher_basic.reml](std_tools_test/dsl/ast_matcher_basic.reml)、[golden_case_basic.reml](std_tools_test/dsl/golden_case_basic.reml) を parser test DSL representative として扱います。owner は [typeck_std_tools_test_bindings.rs](../../../compiler/frontend/tests/typeck_std_tools_test_bindings.rs) と [std_tools_test_practical_samples.rs](../../../compiler/frontend/tests/std_tools_test_practical_samples.rs) に置きます。

`std_tools_lsp/` は `std.tools.lsp` の current frontend practical representative です。[basic_diagnostics_ok.reml](std_tools_lsp/basic_diagnostics_ok.reml) を `range` / `diagnostic` / `encode_publish` / `DiagnosticSeverity::*` の最小 representative として扱い、`embedded_dsl/` の `Lsp.server` representative とは分けて読みます。

`std_text/regex/` は `std.text.regex` extension cluster の execution-confirmed practical representative です。[canonical.reml](std_text/regex/canonical.reml) を `compile` / `is_match` / `run` / `to_diagnostic` の最小 representative として扱い、`std.text.pretty` / `std.text.doc` lane とは分けて読みます。fixed pipeline artifact は `reports/build-artifacts/stdlib-rebuild-pipeline/std-text-regex-smoke` を正本とします。

`std_text/template/` は `std.text.template` extension cluster の execution-confirmed practical representative です。[canonical.reml](std_text/template/canonical.reml) を `TemplateFilterRegistry.empty` / `compile` / `render_to_string` / `to_diagnostic` の最小 representative として扱い、`std.text.pretty` / `std.text.doc` / `std.text.regex` lane とは分けて読みます。fixed pipeline artifact は `reports/build-artifacts/stdlib-rebuild-pipeline/std-text-template-smoke` を正本とします。

以上により、`std.text` extension cluster は 2026-04-04 時点で `pretty` / `doc` / `regex` / `template` の 4 lane すべてが execution-confirmed です。今後戻る場合は、既存 lane を reopen するのではなく richer extension surface を別 lane として切ります。

`std_collections/first_gate/` は `std.collections` first gate の execution-confirmed practical representative です。[canonical.reml](std_collections/first_gate/canonical.reml) を `Iter` の最小 pipeline と `List` / `Map` / `Set` basics を束ねる representative として扱い、fixed pipeline artifact は `reports/build-artifacts/stdlib-rebuild-pipeline/std-collections-first-gate-smoke` を正本とします。historical な `tests/examples/spec-gap-closure/core/collections/*.reml` や [usage.reml](../../../libraries/std/collections/tests/examples/usage.reml) とは分けて読みます。

`std_collections/extension_lane/` は `std.collections` の `Table / Cell / Ref / Box` extension lane practical representative です。[canonical.reml](std_collections/extension_lane/canonical.reml) を success representative として扱い、`Table` / `Cell` / `Ref` は extension lane owner、`Box` は plain `Box.of` / `Box.unbox` helper として読む current truth に揃えます。2026-04-03 時点で `reports/build-artifacts/stdlib-rebuild-pipeline/std-collections-extension-lane-smoke` により fixed pipeline 実証まで完了しており、`std.collections` extension cluster は close 判定済みです。

`std_math/base_numeric/` は `std.math` first gate の execution-confirmed practical representative です。[canonical.reml](std_math/base_numeric/canonical.reml) を Base Numeric representative として扱い、historical な `std.math` sample とは分けて読みます。

`std_math/quantiles/` は `std.math` richer statistics の execution-confirmed practical representative です。[canonical.reml](std_math/quantiles/canonical.reml) を `quantiles` lane の representative として扱います。

`std_math/histogram/` は `std.math` richer statistics の execution-confirmed practical representative です。[canonical.reml](std_math/histogram/canonical.reml) を `histogram` lane の success representative として扱い、invalid bucket 診断は runtime owner 側で固定します。

`std_math/correlation/` は `std.math` richer statistics の execution-confirmed practical representative です。[canonical.reml](std_math/correlation/canonical.reml) を `correlation` lane の success representative として扱い、length mismatch と insufficient data は runtime owner 側で固定します。

`std_math/linear_regression/` は `std.math` richer statistics の execution-confirmed practical representative です。[canonical.reml](std_math/linear_regression/canonical.reml) を `linear_regression` lane の success representative として扱い、insufficient data と vertical line invalid parameter は runtime owner 側で固定します。

`std_net/` は `std.net.url.parse`、`std.net.http.client` / `request`、`std.net.socket.udp.bind` / `send_to` の current practical representative として扱います。[canonical.reml](std_net/http_get/canonical.reml) を HTTP representative、[canonical.reml](std_net/udp_send/canonical.reml) を UDP representativeとして固定します。oracle は `tests/expected/practical/std_net/*` に集約します。

`embedded_dsl/` は current frontend practical cluster として扱います。[markdown_reml_basic.reml](embedded_dsl/markdown_reml_basic.reml) と [markdown_reml_parallel.reml](embedded_dsl/markdown_reml_parallel.reml) は direct representative、[markdown_reml_conductor.reml](embedded_dsl/markdown_reml_conductor.reml) は旧ファイル名を保った明示 `@dsl_export` representative、[markdown_reml_lsp.reml](embedded_dsl/markdown_reml_lsp.reml) は `std.tools.lsp as Lsp; Lsp.server` を使う明示 export + LSP representative、[markdown_reml_error.reml](embedded_dsl/markdown_reml_error.reml) は埋め込み境界欠落時の挙動を残す practical behavior sample です。旧 tail による暗黙 parent link は廃止し、embedding map と export contract を独立して検証します。
