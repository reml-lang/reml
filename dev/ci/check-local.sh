#!/usr/bin/env bash
# 複数の手順を組み合わせる検査だけを置く。単独の検査は README.md を参照。
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

usage() {
  cat <<'HELP'
使い方  bash dev/ci/check-local.sh <対象>
  review          共有前の端末固有情報、文書リンク、検査自体の試験
  frontend        フロントエンドの整形、試験、Clippy
  backend         LLVM バックエンドの整形、試験、Clippy
  runtime         ランタイムの整形、試験、Clippy
  features        ランタイムの機能別と全機能の試験
  config          設定ファイルの検証と std.parse の型検査
  examples        仕様と実用例の両スイート
  language        言語実装例の登録、実行器、方式間の差分
  mir             MIR の実行、追跡、インライン入力、実行予算
  jit             AOT・JIT・MIR の結果比較と能力の拒否
  reliability     複合プログラムと資源上限
  audio           音声の公開契約、合成、WAV、GUI との組合せ
  ide             デスクトップ IDE の型検査と起動試験
HELP
}

if (( $# > 1 )); then usage >&2; exit 2; fi
case "${1:---help}" in
  -h|--help) usage ;;
  review)
    cargo xtask check-local-info
    cargo test --locked --manifest-path dev/xtask/Cargo.toml local_info::tests
    node dev/scripts/repository_hygiene/check.mjs
    node dev/scripts/docs_link_integrity/check.mjs --check --output-dir reports/local-review/links
    node --test dev/scripts/tests/docs_link_integrity.test.mjs dev/scripts/tests/repository_hygiene.test.mjs
    ;;
  frontend|backend|runtime)
    case "$1" in
      frontend) package=compiler/frontend ;;
      backend) package=compiler/backend/llvm ;;
      runtime) package=runtime ;;
    esac
    manifest="$package/Cargo.toml"
    cargo fmt --manifest-path "$manifest" -- --check
    cargo test --locked --manifest-path "$manifest" --no-fail-fast
    cargo clippy --locked --manifest-path "$manifest" --all-targets -- -D warnings
    ;;
  features)
    for feature in metrics numeric time io prelude experimental_migration; do
      cargo test --locked --manifest-path runtime/Cargo.toml --features "$feature" --lib -- --test-threads=1
    done
    cargo test --locked --manifest-path runtime/Cargo.toml --all-features --lib -- --test-threads=1
    cargo clippy --locked --manifest-path runtime/Cargo.toml --all-targets --all-features -- -D warnings
    ;;
  config)
    bash dev/maintenance/verify-config-diff.sh
    cargo run --locked --manifest-path compiler/frontend/Cargo.toml --bin remlc -- config lint \
      --manifest libraries/std/config/tests/examples/cli/reml.toml \
      --schema libraries/std/config/tests/examples/cli/schema.json --format json
    cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_standard typeck_std_parse_bindings::
    ;;
  examples)
    status=0
    bash dev/examples/run_examples.sh --suite spec_core || status=1
    bash dev/examples/run_examples.sh --suite practical || status=1
    exit "$status"
    ;;
  language)
    node dev/scripts/language_impl_samples/baseline.mjs --check-manifest
    node --test dev/examples/tests/language_impl_runner.test.mjs
    node dev/examples/run_language_impl_samples.mjs --differential --output-dir reports/local-review/language
    node dev/scripts/language_impl_samples/hardening.mjs --output-dir reports/local-review/hardening
    ;;
  mir|jit)
    cli="${REML_CLI:-tools/reml/target/debug/reml}"
    if [[ ! -x "$cli" ]]; then echo "実行可能な REML_CLI が必要です" >&2; exit 2; fi
    mkdir -p reports/local-review
    work=$(mktemp -d "reports/local-review/$1.XXXXXXXX")
    echo "検査結果 $work"
    if [[ "$1" == mir ]]; then
      "$cli" run --engine mir --outcome "$work"/mir-scalar.json compiler/interpreter/tests/examples/scalar_calls.reml || test $? -eq 15
      jq -e '.engine == "mir" and .termination == "exited" and .exit_status == 15' "$work"/mir-scalar.json
      "$cli" run --engine mir --profile deterministic --mir-trace --mir-break-expr 0 --outcome "$work"/mir-debug.json tests/examples/execution/scalar_zero.reml
      jq -e '.termination == "exited" and any(.audit[];
        .event == "execution.mir.trace" and (.events | length) > 0 and
        any(.breakpoints[]; .expr_id == 0 and .function == "main"))' "$work/mir-debug.json"
      "$cli" run --engine mir --outcome-contract-version 2 --outcome "$work"/mir-inline.json -c 'fn main() -> Int { 0 }'
      jq -e '.termination == "exited" and .exit_status == 0 and .provenance.source.logical_id == "<command-line>"' "$work"/mir-inline.json
      "$cli" run --engine mir --mir-max-steps 0 --outcome "$work"/mir-budget.json tests/examples/execution/scalar_zero.reml || test $? -eq 124
      jq -e '.termination == "timed_out" and .diagnostics[0].code == "execution.mir.budget_exhausted"' "$work"/mir-budget.json
    else
      "$cli" run --engine aot --outcome "$work"/aot.json tests/examples/execution/std_math_runtime.reml
      "$cli" run --engine llvm_jit --capability jit --outcome "$work"/jit.json tests/examples/execution/std_math_runtime.reml
      "$cli" run --engine mir --outcome "$work"/mir.json tests/examples/execution/std_math_runtime.reml
      "$cli" run --engine llvm_jit --capability jit --outcome-contract-version 2 --outcome "$work"/jit-inline.json -c 'fn main() -> Int { 0 }'
      jq -e '.termination == "exited" and .exit_status == 0' "$work"/aot.json
      jq -e '.termination == "exited" and .exit_status == 0' "$work"/jit.json
      jq -e '.termination == "exited" and .exit_status == 0' "$work"/mir.json
      jq -e '.termination == "exited" and .exit_status == 0 and .provenance.source.logical_id == "<command-line>"' "$work"/jit-inline.json
      jq -e -n --slurpfile a "$work"/aot.json --slurpfile j "$work"/jit.json --slurpfile m "$work"/mir.json '($a[0] | {termination,exit_status,stdout}) == ($j[0] | {termination,exit_status,stdout}) and ($a[0] | {termination,exit_status,stdout}) == ($m[0] | {termination,exit_status,stdout})'
      "$cli" run --engine llvm_jit --profile deterministic --capability jit --outcome "$work"/deterministic.json tests/examples/execution/scalar_zero.reml
      jq -e '.termination == "exited" and .exit_status == 0' "$work"/deterministic.json
      if "$cli" run --engine llvm_jit --outcome "$work"/denied.json tests/examples/execution/scalar_zero.reml; then exit 1; fi
      jq -e '.termination == "rejected" and .diagnostics[0].code == "execution.capability.denied"' "$work"/denied.json
    fi
    ;;
  reliability)
    node --test dev/scripts/tests/rrcr_evidence.test.mjs
    cargo test --locked --manifest-path tools/reml/Cargo.toml --no-fail-fast --test reliability_map_pattern --test reliability_io --test reliability_recursive_parser --test reliability_modules
    node dev/scripts/rrcr_c14_resources.mjs
    target=$(rustc -vV | sed -n 's/^host: //p')
    node dev/scripts/rrcr_evidence.mjs capture \
      --output reports/build-artifacts/reml-rust-compiler-reliability/local-evidence.json \
      --profile debug --target "$target" \
      --fixture tools/reml/tests/fixtures/reliability \
      --fixture tests/integration/language/inputs/manifest.json \
      --contract compiler/contracts/data/stdlib/v3/families/io.json \
      --contract libraries/std/parse/plan/data/parse_rule_plan_contract_v1.json \
      --compiler compiler/frontend/target/debug/reml_frontend \
      --compiler compiler/backend/llvm/target/debug/reml_backend \
      --compiler tools/reml/target/debug/reml \
      --provider runtime/native/build/libreml_runtime.a \
      --provider runtime/target/debug/libreml_runtime.a \
      --dependency compiler/frontend/src \
      --dependency compiler/execution/src \
      --dependency compiler/interpreter/src
    node dev/scripts/rrcr_evidence.mjs check \
      --evidence reports/build-artifacts/reml-rust-compiler-reliability/local-evidence.json \
      --profile debug --target "$target"
    ;;
  audio)
    : "${REML_AUDIO_MINIAUDIO_DIR:?miniaudio 0.11.26 のディレクトリを指定してください}"
    cargo test --locked --manifest-path compiler/contracts/Cargo.toml --lib audio_catalog_covers_every_operation
    mkdir -p reports/local-review
    cargo test --locked --manifest-path runtime/Cargo.toml --lib -- \
      profile_audio::tests:: profile_audio::graph::tests:: profile_audio::processor::check::tests:: \
      | tee reports/local-review/audio.log
    grep -F 'wav_pair_round_trips_without_device_or_files ... ok' reports/local-review/audio.log
    cargo test --locked --manifest-path tools/reml/Cargo.toml --example gui_build -- --ignored --nocapture sound_gui_profile_matrix
    cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope
    ;;
  ide)
    npm run typecheck --prefix tools/ide/desktop
    npm run smoke:ide --prefix tools/ide/desktop
    ;;
  *) usage >&2; exit 2 ;;
esac
