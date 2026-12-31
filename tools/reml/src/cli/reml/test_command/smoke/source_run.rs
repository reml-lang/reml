//! Sends run requests to the current CLI and receives raw outcomes and events.
use super::{
    test_case_report, test_report_diagnostic, CaseExecution, CaseIdentity, CasePhases, CaseResult,
    Command, Context, Settings,
};
pub(super) fn run(
    input: &str,
    case_index: usize,
    settings: &Settings<'_>,
    context: &Context,
    reproduction: &serde_json::Value,
) -> Result<(std::process::Output, std::path::PathBuf), CaseResult> {
    let Settings {
        engine,
        profile,
        capabilities,
        environment,
        resolved_target,
    } = settings;
    let Context {
        exchange,
        test_binary,
        ..
    } = context;
    let outcome_path = exchange.path().join(format!("outcome-{case_index}.json"));
    let mut run_args = vec![
        "run".to_string(),
        "--engine".into(),
        (*engine).to_owned(),
        "--profile".into(),
        (*profile).to_owned(),
        "--outcome".into(),
        outcome_path.to_string_lossy().into_owned(),
    ];
    if let Some(target) = &resolved_target {
        run_args.extend([
            "--target".into(),
            target.canonical_target.as_str().to_string(),
        ]);
    }
    for capability in *capabilities {
        run_args.extend(["--capability".into(), capability.clone()]);
    }
    for (key, value) in *environment {
        run_args.extend(["--env".into(), format!("{key}={value}")]);
    }
    run_args.push(input.to_owned());
    let run_output = match Command::new(test_binary)
        .args(&run_args)
        .env("REML_EXECUTION_ENGINE", engine)
        .output()
    {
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
                        "test.runner.launch_failed",
                        error.to_string(),
                    )],
                    CasePhases {
                        source_checked: true,
                        harness_accepted: true,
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
    Ok((run_output, outcome_path))
}
