//! CIとIDEで共有する、公開テスト結果の読み取りと集計。

mod stream;

use super::{
    TestCaseResultV2, TestReportCountsV2, TestReportV2, TestReproductionV2, TestSelectionCountsV2,
    TEST_EVENT_V2_SCHEMA, TEST_REPORT_V2_SCHEMA,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const TEST_REPORT_V1_SCHEMA: &str = "reml.test-report/1";
pub const TEST_RUN_ERROR_SCHEMA: &str = "reml.test-run-error/1";

#[derive(Debug, Serialize)]
pub struct TestRunSummary {
    pub source_schema: &'static str,
    pub process_exit_code: Option<i32>,
    pub counts: TestUnitCounts,
    #[serde(flatten)]
    pub run: TestRunData,
}

/// 取得できた件数。未観測の項目は null になり、観測済みの0件と区別する。
#[derive(Debug, Default, Eq, PartialEq, Serialize)]
pub struct TestUnitCounts {
    pub test_declarations: Option<usize>,
    pub selected_tests: Option<usize>,
    pub excluded_tests: Option<usize>,
    pub main_candidates: Option<usize>,
    pub main_executions: Option<usize>,
    pub assertions: Option<usize>,
    pub operations: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TestRunData {
    CompatMain { cases: Vec<CompatMainCase> },
    FirstClass(Box<FirstClassRun>),
    RunError(TestRunError),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestRunErrorStage {
    Discovery,
    Compile,
    Selection,
    Setup,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestRunDiagnostic {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TestRunError {
    pub execution_mode: TestExecutionMode,
    pub stage: TestRunErrorStage,
    pub inputs: Vec<String>,
    pub test_id: Option<String>,
    pub selection: Option<TestSelectionCountsV2>,
    pub diagnostic: TestRunDiagnostic,
    pub causes: Vec<TestRunDiagnostic>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestExecutionMode {
    FirstClass,
    CompatMain,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CompatMainCase {
    pub name: String,
    pub status: String,
    pub engine: String,
    pub exit_code: i32,
    pub phases: CompatMainPhases,
    pub diagnostics: Vec<Value>,
    pub execution: Value,
    pub counts: CompatMainCounts,
    #[serde(flatten)]
    pub details: serde_json::Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CompatMainPhases {
    pub source_checked: bool,
    pub harness_accepted: bool,
    pub main_executed: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CompatMainCounts {
    pub discovered_count: usize,
    pub executed_count: usize,
    pub assertion_count: usize,
    pub operation_count: usize,
}

#[derive(Debug, Deserialize)]
struct CompatMainReport {
    cases: Vec<CompatMainCase>,
    summary: CompatMainCounts,
}

#[derive(Debug, Serialize)]
pub struct FirstClassRun {
    pub run_id: String,
    pub engine: String,
    pub profile: String,
    pub target: String,
    pub outcomes: TestReportCountsV2,
    pub selection: Option<TestSelectionCountsV2>,
    pub reproduction: Option<TestReproductionV2>,
    pub seeds: Option<TestSeeds>,
    pub tests: Vec<TestCaseResultV2>,
    /// NDJSONでは最終結果に加えて、先行する試行で取得した添付や出力も保持する。
    pub previous_attempt_details: Option<Vec<TestCaseResultV2>>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestSeeds {
    pub seed: u64,
    pub schedule_seed: u64,
}

/// 一つの集約レポートまたは完了したNDJSONを読む。終了コードは呼び出し元で取得する。
pub fn read_test_run(
    input: &str,
    process_exit_code: Option<i32>,
) -> Result<TestRunSummary, String> {
    let mut documents = serde_json::Deserializer::from_str(input).into_iter::<Value>();
    let value = documents
        .next()
        .ok_or_else(|| "test.summary.empty_input".to_string())?
        .map_err(|error| format!("test.summary.invalid_input: {error}"))?;
    let schema = match value.get("schema").and_then(Value::as_str) {
        Some(TEST_EVENT_V2_SCHEMA) => {
            let run = stream::read(input)?;
            return Ok(first_class(TEST_EVENT_V2_SCHEMA, process_exit_code, run));
        }
        Some(schema) => schema,
        None => return Err("test.summary.missing_schema".into()),
    };
    if documents.next().is_some() {
        return Err("test.summary.trailing_input".into());
    }
    match schema {
        TEST_REPORT_V1_SCHEMA => {
            let report: CompatMainReport = decode(value)?;
            Ok(TestRunSummary {
                source_schema: TEST_REPORT_V1_SCHEMA,
                process_exit_code,
                counts: TestUnitCounts {
                    main_candidates: Some(report.summary.discovered_count),
                    main_executions: Some(report.summary.executed_count),
                    assertions: Some(report.summary.assertion_count),
                    operations: Some(report.summary.operation_count),
                    ..TestUnitCounts::default()
                },
                run: TestRunData::CompatMain {
                    cases: report.cases,
                },
            })
        }
        TEST_REPORT_V2_SCHEMA => {
            let report: TestReportV2 = decode(value)?;
            let run = FirstClassRun {
                run_id: report.run_id,
                engine: report.engine,
                profile: report.profile,
                target: report.target,
                outcomes: report.counts,
                selection: Some(report.selection),
                seeds: Some(TestSeeds {
                    seed: report.reproduction.seed,
                    schedule_seed: report.reproduction.schedule_seed,
                }),
                reproduction: Some(report.reproduction),
                tests: report.tests,
                previous_attempt_details: None,
            };
            Ok(first_class(TEST_REPORT_V2_SCHEMA, process_exit_code, run))
        }
        TEST_RUN_ERROR_SCHEMA => {
            let error: TestRunError = decode(value)?;
            let mut counts = TestUnitCounts::default();
            if let Some(selection) = &error.selection {
                counts.test_declarations = Some(selection.discovered);
                counts.selected_tests = Some(selection.after_shard);
                counts.excluded_tests = selection.discovered.checked_sub(selection.after_shard);
            }
            if error.execution_mode == TestExecutionMode::CompatMain {
                counts.main_executions = Some(0);
            }
            Ok(TestRunSummary {
                source_schema: TEST_RUN_ERROR_SCHEMA,
                process_exit_code,
                counts,
                run: TestRunData::RunError(error),
            })
        }
        schema => Err(format!("test.summary.unsupported_schema: {schema}")),
    }
}

pub fn test_run_error_document(error: &TestRunError) -> Value {
    let mut value = serde_json::to_value(error).expect("serializable test run error");
    value["schema"] = TEST_RUN_ERROR_SCHEMA.into();
    value
}

fn first_class(
    source_schema: &'static str,
    process_exit_code: Option<i32>,
    run: FirstClassRun,
) -> TestRunSummary {
    let counts = TestUnitCounts {
        test_declarations: run.selection.as_ref().map(|counts| counts.discovered),
        selected_tests: Some(
            run.selection
                .as_ref()
                .map_or(run.outcomes.selected, |counts| counts.after_shard),
        ),
        excluded_tests: run
            .selection
            .as_ref()
            .and_then(|counts| counts.discovered.checked_sub(counts.after_shard)),
        assertions: Some(run.tests.iter().map(|test| test.assertions.len()).sum()),
        ..TestUnitCounts::default()
    };
    TestRunSummary {
        source_schema,
        process_exit_code,
        counts,
        run: TestRunData::FirstClass(Box::new(run)),
    }
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("test.summary.invalid_input: {error}"))
}
