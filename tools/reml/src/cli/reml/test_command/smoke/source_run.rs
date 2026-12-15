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
    reproduction_command: &[String],
    reproduction: &serde_json::Value,
) -> Result<(std::process::Output, std::path::PathBuf, std::path::PathBuf), CaseResult> {
    let Settings {
        engine,
        profile,
        capabilities,
        environment,
        update_snapshots,
        resolved_target,
    } = settings;
    let Context {
        exchange,
        test_binary,
        snapshot_root,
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
    let event_path = exchange.path().join(format!("events-{case_index}.ndjson"));
    let run_output = match Command::new(test_binary)
        .args(&run_args)
        .env("REML_TEST_EVENTS_PATH", &event_path)
        .env("REML_EXECUTION_ENGINE", engine)
        .env(
            "REML_TEST_REPRO_COMMAND",
            serde_json::to_string(reproduction_command).expect("reproduction command JSON"),
        )
        .env("REML_SNAPSHOT_ROOT", snapshot_root)
        .env(
            "REML_UPDATE_SNAPSHOTS",
            if *update_snapshots { "1" } else { "0" },
        )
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
    Ok((run_output, event_path, outcome_path))
}
