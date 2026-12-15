//! Accepts frontend envelopes and preserves diagnostics for cases that were not run.
use super::{
    internal_tool_path, test_case_report, test_report_diagnostic, CaseExecution, CaseIdentity,
    CasePhases, CaseResult, Command, Settings, CLI_SUBSYSTEM_PROTOCOL_SCHEMA,
};
pub(super) fn check(
    input: &str,
    settings: &Settings<'_>,
    reproduction: &serde_json::Value,
) -> Result<(), CaseResult> {
    let Settings {
        engine,
        resolved_target,
        ..
    } = settings;
    let forwarded = vec!["--output".into(), "json".into(), input.to_owned()];
    let output = internal_tool_path("REML_CLI_FRONTEND", "reml_frontend")
        .ok_or_else(|| ("cli.internal_tool.unavailable", "reml_frontend".to_string()))
        .and_then(|executable| {
            let mut command = Command::new(executable);
            command
                .args(&forwarded)
                .env("REML_CLI_SUBSYSTEM_PROTOCOL", CLI_SUBSYSTEM_PROTOCOL_SCHEMA)
                .env("REML_EXECUTION_ENGINE", engine);
            if let Some(target) = &resolved_target {
                command.env("REML_TARGET_TRIPLE", target.canonical_target.as_str());
                if let Some(profile) = &target.profile {
                    command.env("REML_TARGET_PROFILE", &profile.id);
                }
            }
            command
                .output()
                .map_err(|error| ("cli.internal_tool.launch_failed", error.to_string()))
        });
    let output = match output {
        Ok(value) => value,
        Err((code, message)) => {
            return Err(CaseResult {
                case: test_case_report(
                    CaseIdentity {
                        name: input,
                        engine,
                        status: "infrastructure_error",
                        exit_code: 2,
                    },
                    vec![test_report_diagnostic(code, message)],
                    CasePhases {
                        source_checked: false,
                        harness_accepted: false,
                        main_executed: false,
                    },
                    CaseExecution {
                        termination: None,
                        program_exit_status: None,
                        stdout: String::new(),
                        stderr: String::new(),
                    },
                    reproduction.clone(),
                ),
                exit_code: 2,
            });
        }
    };
    let envelope: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(value) => value,
        Err(error) => {
            return Err(CaseResult {
                case: test_case_report(
                    CaseIdentity {
                        name: input,
                        engine,
                        status: "infrastructure_error",
                        exit_code: 2,
                    },
                    vec![test_report_diagnostic(
                        "test.report.source_invalid",
                        error.to_string(),
                    )],
                    CasePhases {
                        source_checked: false,
                        harness_accepted: false,
                        main_executed: false,
                    },
                    CaseExecution {
                        termination: None,
                        program_exit_status: None,
                        stdout: String::new(),
                        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                    },
                    reproduction.clone(),
                ),
                exit_code: 2,
            });
        }
    };
    let diagnostics = envelope
        .get("diagnostics")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let skipped = diagnostics
        .iter()
        .any(|item| item.get("code").and_then(serde_json::Value::as_str) == Some("test.skipped"));
    let target_failure = diagnostics.iter().any(|item| {
        item.get("code")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|code| code.starts_with("target."))
    });
    let code = output.status.code().unwrap_or(2);
    let check_status = if skipped {
        "skipped"
    } else if target_failure {
        "target_failure"
    } else if code == 1 {
        "failed"
    } else if code != 0 {
        "infrastructure_error"
    } else {
        "ready"
    };
    if check_status != "ready" {
        let case_exit = if matches!(check_status, "target_failure" | "infrastructure_error") {
            2
        } else if check_status == "failed" {
            1
        } else {
            0
        };
        return Err(CaseResult {
            exit_code: case_exit,
            case: test_case_report(
                CaseIdentity {
                    name: input,
                    engine,
                    status: check_status,
                    exit_code: case_exit,
                },
                diagnostics,
                CasePhases {
                    source_checked: true,
                    harness_accepted: false,
                    main_executed: false,
                },
                CaseExecution {
                    termination: None,
                    program_exit_status: None,
                    stdout: String::new(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                },
                reproduction.clone(),
            ),
        });
    }
    Ok(())
}
