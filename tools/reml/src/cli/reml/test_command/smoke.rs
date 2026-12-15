//! Manages the shared compat-main lifetime and exit code for each case.
mod report;
mod reproduction;
mod source_check;
mod source_run;
use super::super::{
    discover_project_root, fs, internal_tool_path, junit_from_test_report, read_test_assertions,
    sha256_file_optional, test_case_report, test_error, test_report_diagnostic,
    test_report_termination, BTreeMap, CaseExecution, CaseIdentity, CasePhases, Command,
    ExecutionOutcome, ExecutionTerminationKind, CLI_SUBSYSTEM_PROTOCOL_SCHEMA,
};
use super::arguments::{ExecutionArguments, ModeArguments};
use reml_contracts::testing::summary::TestRunErrorStage::Setup;
use reml_driver::target_resolver::ResolvedTarget;
pub(super) struct Settings<'a> {
    pub(super) engine: &'a str,
    pub(super) profile: &'a str,
    pub(super) capabilities: &'a [String],
    pub(super) environment: &'a BTreeMap<String, String>,
    pub(super) update_snapshots: bool,
    pub(super) resolved_target: &'a Option<ResolvedTarget>,
}
pub(super) struct Context {
    pub(super) exchange: tempfile::TempDir,
    pub(super) test_binary: std::path::PathBuf,
    pub(super) binary_sha256: Option<String>,
    pub(super) snapshot_root: std::path::PathBuf,
}
pub(super) struct CaseResult {
    pub(super) case: serde_json::Value,
    pub(super) exit_code: i32,
}
fn prepare(errors: &test_error::Context<'_>) -> Context {
    let exchange = tempfile::Builder::new()
        .prefix("reml-test-")
        .tempdir()
        .unwrap_or_else(|error| {
            errors.abort(Setup, "test.exchange.unavailable", error.to_string())
        });
    let test_binary = std::env::current_exe()
        .unwrap_or_else(|error| errors.abort(Setup, "test.runner.unavailable", error.to_string()));
    let binary_sha256 = sha256_file_optional(&test_binary);
    let working_directory = std::env::current_dir().unwrap_or_else(|error| {
        errors.abort(Setup, "test.workspace.unavailable", error.to_string())
    });
    let snapshot_root = std::env::var_os("REML_SNAPSHOT_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            discover_project_root(&working_directory)
                .unwrap_or(working_directory)
                .join("snapshots")
        });
    Context {
        exchange,
        test_binary,
        binary_sha256,
        snapshot_root,
    }
}
pub(super) fn run(
    mode: ModeArguments,
    execution: ExecutionArguments,
    resolved_target: Option<ResolvedTarget>,
) -> ! {
    let settings = Settings {
        engine: &execution.engine,
        profile: &execution.profile,
        capabilities: &execution.capabilities,
        environment: &execution.environment,
        update_snapshots: mode.update_snapshots,
        resolved_target: &resolved_target,
    };
    let context = prepare(&test_error::Context {
        report: &mode.report,
        inputs: &mode.inputs,
        test_id: None,
        compat_main: true,
    });
    let mut cases = Vec::new();
    let mut final_exit = 0;
    for (case_index, input) in mode.inputs.into_iter().enumerate() {
        let (reproduction_command, reproduction) = reproduction::build(&input, &settings, &context);
        let result = match source_check::check(&input, &settings, &reproduction) {
            Err(result) => result,
            Ok(()) => match source_run::run(
                &input,
                case_index,
                &settings,
                &context,
                &reproduction_command,
                &reproduction,
            ) {
                Err(result) => result,
                Ok((run_output, event_path, outcome_path)) => report::case(
                    &input,
                    &execution.engine,
                    &reproduction,
                    run_output,
                    &event_path,
                    &outcome_path,
                ),
            },
        };
        final_exit = final_exit.max(result.exit_code);
        cases.push(result.case);
    }
    report::finish(cases, final_exit, &mode.report)
}
