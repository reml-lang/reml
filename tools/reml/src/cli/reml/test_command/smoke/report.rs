//! Classifies outcomes, aggregates assertions and operations, and writes the report.
use super::{
    fs, junit_from_test_report, read_test_assertions, test_case_report, test_report_diagnostic,
    test_report_termination, CaseExecution, CaseIdentity, CasePhases, CaseResult, ExecutionOutcome,
    ExecutionTerminationKind,
};
pub(super) fn case(
    input: &str,
    engine: &str,
    reproduction: &serde_json::Value,
    run_output: std::process::Output,
    event_path: &std::path::Path,
    outcome_path: &std::path::Path,
) -> CaseResult {
    let mut final_exit = 0;
    let run_stderr = String::from_utf8_lossy(&run_output.stderr).into_owned();
    let outcome = fs::read(outcome_path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            serde_json::from_slice::<ExecutionOutcome>(&bytes).map_err(|error| error.to_string())
        });
    match outcome {
        Ok(outcome) => {
            let Classification {
                main_executed,
                case_status,
                case_exit,
            } = classify(&outcome);
            if case_exit == 1 {
                final_exit = final_exit.max(1);
            } else if case_exit == 2 {
                final_exit = 2;
            }
            let execution_diagnostics = outcome
                .diagnostics
                .iter()
                .map(|diagnostic| serde_json::to_value(diagnostic).expect("diagnostic"))
                .collect();
            let operation_count = outcome
                .audit
                .iter()
                .find(|event| {
                    event.get("event").and_then(serde_json::Value::as_str)
                        == Some("execution.mir.usage")
                })
                .and_then(|event| event.get("operation_count"))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let operations = outcome
                .audit
                .iter()
                .find(|event| {
                    event.get("event").and_then(serde_json::Value::as_str)
                        == Some("execution.mir.operations")
                })
                .and_then(|event| event.get("operations"))
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            let assertions = read_test_assertions(event_path, &outcome.audit);
            let mut case = test_case_report(
                CaseIdentity {
                    name: input,
                    engine,
                    status: case_status,
                    exit_code: case_exit,
                },
                execution_diagnostics,
                CasePhases {
                    source_checked: true,
                    harness_accepted: true,
                    main_executed,
                },
                CaseExecution {
                    termination: Some(test_report_termination(outcome.termination).into()),
                    program_exit_status: outcome.exit_status,
                    stdout: outcome.stdout,
                    stderr: outcome.stderr,
                },
                reproduction.clone(),
            );
            append_details(
                &mut case,
                assertions,
                operations,
                operation_count,
                &mut final_exit,
            );
            CaseResult {
                case,
                exit_code: final_exit,
            }
        }
        Err(error) => CaseResult {
            case: test_case_report(
                CaseIdentity {
                    name: input,
                    engine,
                    status: "infrastructure_error",
                    exit_code: 2,
                },
                vec![test_report_diagnostic("test.outcome.unavailable", error)],
                CasePhases {
                    source_checked: true,
                    harness_accepted: true,
                    main_executed: false,
                },
                CaseExecution {
                    termination: None,
                    program_exit_status: run_output.status.code(),
                    stdout: String::from_utf8_lossy(&run_output.stdout).into_owned(),
                    stderr: run_stderr,
                },
                reproduction.clone(),
            ),
            exit_code: 2,
        },
    }
}
pub(super) fn finish(cases: Vec<serde_json::Value>, final_exit: i32, report: &str) -> ! {
    let executed_count = cases
        .iter()
        .filter(|case| case["phases"]["main_executed"] == true)
        .count();
    let operation_count = cases
        .iter()
        .filter_map(|case| case["counts"]["operation_count"].as_u64())
        .sum::<u64>();
    let assertion_count = cases
        .iter()
        .filter_map(|case| case["counts"]["assertion_count"].as_u64())
        .sum::<u64>();
    let payload = serde_json::json!({
        "schema": "reml.test-report/1",
        "summary": {
            "discovered_count": cases.len(),
            "executed_count": executed_count,
            "assertion_count": assertion_count,
            "operation_count": operation_count
        },
        "cases": cases
    });
    match report {
        "json" => println!(
            "{}",
            serde_json::to_string_pretty(&payload).expect("test report")
        ),
        "junit" => println!("{}", junit_from_test_report(&payload)),
        _ => {
            for case in payload["cases"].as_array().into_iter().flatten() {
                println!(
                    "{} {}",
                    case["status"].as_str().unwrap_or("unknown"),
                    case["name"].as_str().unwrap_or("unknown")
                );
            }
        }
    }
    std::process::exit(final_exit);
}

struct Classification {
    main_executed: bool,
    case_status: &'static str,
    case_exit: i32,
}
fn classify(outcome: &ExecutionOutcome) -> Classification {
    let program_panicked = outcome
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "execution.program.panic");
    let main_executed = matches!(
        outcome.termination,
        ExecutionTerminationKind::Exited
            | ExecutionTerminationKind::Signaled
            | ExecutionTerminationKind::TimedOut
    ) || program_panicked;
    let has_diagnostic = |code: &str| {
        outcome
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == code)
    };
    let case_status = if main_executed && outcome.exit_status == Some(0) {
        "passed"
    } else if main_executed {
        "failed"
    } else if has_diagnostic("execution.mir.operation_unsupported") {
        "unsupported_operation"
    } else if has_diagnostic("execution.mir.operation_unresolved") {
        "registry_error"
    } else if has_diagnostic("execution.capability.denied") {
        "capability_denied"
    } else if has_diagnostic("execution.mir.type_contract_missing") {
        "engine_error"
    } else if outcome.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.starts_with("execution.mir.")
            && (diagnostic.code.ends_with("_invalid") || diagnostic.code.ends_with("_unresolved"))
    }) {
        "artifact_invalid"
    } else if outcome
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.starts_with("target."))
    {
        "target_failure"
    } else {
        "infrastructure_error"
    };
    let case_exit = match case_status {
        "passed" => 0,
        "failed" | "unsupported_operation" | "capability_denied" => 1,
        _ => 2,
    };
    Classification {
        main_executed,
        case_status,
        case_exit,
    }
}
fn append_details(
    case: &mut serde_json::Value,
    assertions: Vec<serde_json::Value>,
    operations: Vec<serde_json::Value>,
    operation_count: u64,
    final_exit: &mut i32,
) {
    case["assertions"] = serde_json::json!(assertions);
    case["operations"] = serde_json::json!(operations);
    case["counts"]["assertion_count"] =
        serde_json::json!(case["assertions"].as_array().map_or(0, Vec::len));
    case["counts"]["operation_count"] = serde_json::json!(operation_count);
    if case["assertions"].as_array().is_some_and(|assertions| {
        assertions
            .iter()
            .any(|assertion| assertion["status"] == "failed")
    }) {
        case["status"] = serde_json::json!("failed");
        case["exit_code"] = serde_json::json!(1);
        *final_exit = (*final_exit).max(1);
    }
}
