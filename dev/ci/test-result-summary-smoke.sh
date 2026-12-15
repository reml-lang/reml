#!/usr/bin/env bash
set -euo pipefail

reml=$(realpath "$1")
summarize=$(realpath "$2")
export REML_CLI_FRONTEND
REML_CLI_FRONTEND=$(realpath "$3")
ide_backend=
if [[ -n ${REML_TEST_SUMMARY_IDE_BACKEND:-} ]]; then
  ide_backend=$(realpath "$REML_TEST_SUMMARY_IDE_BACKEND")
fi
if [[ $# -ge 4 ]]; then
  work=$(realpath "$4")
  mkdir "$work/outputs"
else
  work=$(mktemp -d "${TMPDIR:-/tmp}/reml-test-summary.XXXXXXXX")
  trap 'rm -rf -- "$work"' EXIT
  mkdir "$work/outputs"
fi
cd "$work"
work=$(pwd -P)

cat > same.reml <<'REML'
use std.tools.test as Test
fn render(value: Str) -> Str = value
test accepted { expect true }
test rejected { expect false }
test attached {
    let _ = Test.table_test([{ input: "a", expected: "a" }], render)
    expect true
}
@ignore(reason: "未対応の入力")
test ignored_case { expect false }
fn main() -> Int {
    let _ = Test.check(true, case: "accepted")
    let _ = Test.check(false, case: "rejected")
    let _ = Test.table_test([{ input: "a", expected: "a" }], render)
    0
}
REML
printf '%s\n' 'fn main() -> Int { 0 }' > plain.reml
printf '%s\n' 'test invalid { expect unknown }' > invalid.reml

capture() {
  local name=$1 expected=$2
  shift 2
  local status=0
  "$reml" test --engine mir "$@" > "outputs/$name.report" 2> "outputs/$name.stderr" || status=$?
  test "$status" -eq "$expected"
  "$summarize" "outputs/$name.report" "$status" > "outputs/$name.summary"
}

capture compat 1 --compat-main --report json "$work/same.reml"
capture plain 0 --compat-main --report json "$work/plain.reml"
capture first-class 1 --report json --shuffle --seed 73 --retry 1 "$work/same.reml"
capture stream 1 --report ndjson --shuffle --seed 73 --retry 1 "$work/same.reml"
capture skip 0 --report json --id workspace::same.reml::ignored_case "$work/same.reml"
capture no-match 2 --report ndjson --id workspace::same.reml::absent "$work/same.reml"
capture allow-empty 0 --report json --allow-empty --id workspace::same.reml::absent "$work/same.reml"
capture compile 2 --report json "$work/invalid.reml"

jq -e --arg source "$work/same.reml" '
  .mode == "compat_main" and .process_exit_code == 1 and
  .counts == {test_declarations: null, selected_tests: null, excluded_tests: null,
              main_candidates: 1, main_executions: 1, assertions: 3, operations: 3} and
  (.cases | length == 1) and
  (.cases[0] | .name == $source and .execution.exit_status == 0 and
    .status == "failed" and .phases.main_executed and
    ([.assertions[] | select(.id == "accepted" or .id == "rejected") | [.id, .status]] ==
      [["accepted", "passed"], ["rejected", "failed"]]) and
    (any(.assertions[]; .details.row_id == "row-0")))
' outputs/compat.summary > /dev/null
jq -e '.counts.main_executions == 1 and .counts.assertions == 0 and .counts.operations == 0' outputs/plain.summary > /dev/null

for name in first-class stream; do
  jq -e '
    .mode == "first_class" and .process_exit_code == 1 and
    .counts == {test_declarations: 4, selected_tests: 3, excluded_tests: 1,
                main_candidates: null, main_executions: null, assertions: 3, operations: null} and
    (.outcomes | .selected == 4 and .passed == 3 and .failed == 1 and .skipped == 0 and .excluded == 1) and
    .seeds == {seed: 73, schedule_seed: 73} and
    (any(.tests[]; .test_id == "workspace::same.reml::accepted" and .status == "passed")) and
    (any(.tests[]; .test_id == "workspace::same.reml::rejected" and .status == "failed" and .failure_phase == "assertion")) and
    (all(.tests[] | select(.status != "excluded"); [.attempts[].attempt] == [1, 2])) and
    (any(.tests[]; .test_id == "workspace::same.reml::ignored_case" and .status == "excluded" and .attempts == [])) and
    (any(.tests[]; .test_id == "workspace::same.reml::attached#row-0" and .status == "passed" and
      any(.attachments[]?; .kind == "property" and .metadata.row_id == "row-0")))
  ' "outputs/$name.summary" > /dev/null
done
jq -e '
  any(.previous_attempt_details[]; .attempt == 1 and any(.attachments[]?; .metadata.row_id == "row-0"))
' outputs/stream.summary > /dev/null

jq -e '
  .process_exit_code == 0 and .outcomes.skipped == 1 and
  (any(.tests[]; .test_id == "workspace::same.reml::ignored_case" and
    .status == "skipped" and .attachments[0].content == "未対応の入力"))
' outputs/skip.summary > /dev/null
jq -e '
  .mode == "run_error" and .stage == "selection" and .process_exit_code == 2 and
  .test_id == "workspace::same.reml::absent" and .diagnostic.code == "test.selection.no_match" and
  .counts.test_declarations == 4 and .counts.selected_tests == 0 and .counts.assertions == null
' outputs/no-match.summary > /dev/null
jq -e '
  .mode == "first_class" and .process_exit_code == 0 and
  .counts.test_declarations == 4 and .counts.selected_tests == 0 and .counts.assertions == 0
' outputs/allow-empty.summary > /dev/null
jq -e --arg source "$work/invalid.reml" '
  .mode == "run_error" and .stage == "compile" and .process_exit_code == 2 and
  .inputs == [$source] and .diagnostic.code == "test.discovery.compile_failed" and
  (any(.causes[]; .code == "language.scope.unresolved_ident"))
' outputs/compile.summary > /dev/null

if [[ -n $ide_backend ]]; then
  jq -nc --arg cwd "$work" '
    {id: "first", method: "task.runTests", params: {workingDirectory: $cwd, targetPath: ($cwd + "/same.reml")}},
    {id: "compat", method: "task.runTests", params: {workingDirectory: $cwd, targetPath: ($cwd + "/same.reml"), compatMain: true}},
    {id: "invalid", method: "task.runTests", params: {workingDirectory: $cwd, targetPath: ($cwd + "/invalid.reml")}},
    {id: "skip", method: "task.runTests", params: {workingDirectory: $cwd, targetPath: ($cwd + "/same.reml"), testId: "workspace::same.reml::ignored_case"}}
  ' | REML_IDE_REML_BIN="$reml" "$ide_backend" > outputs/ide.responses
  jq -es \
    --slurpfile first outputs/first-class.summary \
    --slurpfile compat outputs/compat.summary \
    --slurpfile invalid outputs/compile.summary \
    --slurpfile skip outputs/skip.summary '
    (map(select(.ok and .id != "boot")) | length) == 4 and
    (any(.[]; .id == "first" and .result.counts == $first[0].counts and
      ([.result.tests[] | [.test_id, .status, .failure_phase]] | sort) ==
      ([$first[0].tests[] | [.test_id, .status, .failure_phase]] | sort))) and
    (any(.[]; .id == "compat" and .result.counts == $compat[0].counts and
      .result.cases[0].assertions == $compat[0].cases[0].assertions)) and
    (any(.[]; .id == "invalid" and .result.stage == $invalid[0].stage and
      .result.causes == $invalid[0].causes)) and
    (any(.[]; .id == "skip" and .result.tests == $skip[0].tests))
  ' outputs/ide.responses > /dev/null
fi

printf '%s\n' '互換main、第一級テストのJSON・NDJSON、スキップ、選択・コンパイル失敗の集計を確認した。'
