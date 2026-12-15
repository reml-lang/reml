//! Isolates runtime extensions in child processes and compares setting selection, rejection, and clock changes.
use super::runtime_settings::{apply_runtime_io_extension, apply_runtime_time_extension};
use reml_frontend::parser::RunConfig;
use serde_json::{json, Value};
use std::{env, process::Command};
#[test]
fn runtime_extensions_keep_selection_failures_and_clock_mode() {
    let cases = [
        (None, None, "system", None),
        (Some(json!([])), Some(json!([])), "system", None),
        (Some(json!({})), Some(json!({})), "system", None),
        (
            Some(json!({"profile": "memory"})),
            Some(json!({"mode": "manual", "profile": "case manual"})),
            "manual",
            Some("case manual"),
        ),
        (
            Some(json!({"profile": []})),
            Some(json!({"mode": "invalid"})),
            "system",
            None,
        ),
        (
            Some(json!({"profile": "invalid"})),
            Some(json!({"mode": "virtual", "profile": "case virtual"})),
            "virtual",
            Some("case virtual"),
        ),
    ];
    if let Ok(index) = env::var("CMR_RUNTIME_SETTINGS_CASE") {
        let index: usize = index.parse().unwrap();
        let (io, time, expected_mode, expected_profile) = &cases[index];
        let mut config = RunConfig::default();
        if let Some(value) = io {
            config = config.insert_extension("io", value.clone());
        }
        if let Some(value) = time {
            config = config.insert_extension("time", value.clone());
        }
        let before = json!({"io": config.extension("io"), "time": config.extension("time")});
        apply_runtime_io_extension(&config);
        apply_runtime_time_extension(&config);
        assert_eq!(
            before,
            json!({"io": config.extension("io"), "time": config.extension("time")})
        );
        let mode = serde_json::to_value(reml_runtime::time::clock_mode().unwrap()).unwrap();
        let profile = reml_runtime::time::clock_profile().unwrap();
        let enabled = cfg!(any(feature = "time", feature = "metrics"));
        assert_eq!(
            mode,
            if enabled {
                json!(expected_mode)
            } else {
                json!("system")
            }
        );
        assert_eq!(
            profile.as_deref(),
            if enabled { *expected_profile } else { None }
        );
        println!(
            "[CMR_RUNTIME_SETTINGS_STATE]{}",
            json!({"case": index, "time_enabled": enabled, "mode": mode, "profile": profile, "input": before})
        );
        return;
    }
    for index in 0..cases.len() {
        let mut command = Command::new(env::current_exe().unwrap());
        command.args([
            "--exact",
            "runtime_settings_tests::runtime_extensions_keep_selection_failures_and_clock_mode",
            "--nocapture",
            "--test-threads=1",
        ]);
        command.env("CMR_RUNTIME_SETTINGS_CASE", index.to_string());
        for key in [
            "REML_E2E_TIME_MODE",
            "REML_E2E_TIME_PROFILE",
            "REML_E2E_TIME_AUTO_ADVANCE",
            "REML_E2E_TIME_TICK_MS",
            "REML_E2E_TIME_START_EPOCH",
            "REML_E2E_TIME_MONOTONIC_EPOCH",
        ] {
            command.env_remove(key);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "case {index}: {:?}", output);
        let stdout = String::from_utf8(output.stdout).unwrap();
        let state: Value = serde_json::from_str(
            stdout
                .lines()
                .find(|line| line.contains("[CMR_RUNTIME_SETTINGS_STATE]"))
                .unwrap()
                .split_once("[CMR_RUNTIME_SETTINGS_STATE]")
                .unwrap()
                .1,
        )
        .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let io_error = [1, 4, 5].contains(&index);
        let time_error =
            cfg!(any(feature = "time", feature = "metrics")) && [1, 4].contains(&index);
        assert_eq!(
            stderr.lines().count(),
            usize::from(io_error) + usize::from(time_error)
        );
        if io_error {
            assert!(stderr.starts_with("[RUNTIME]"));
        }
        if time_error {
            assert!(stderr.contains("time"));
        }
        println!(
            "[CMR_RUNTIME_SETTINGS_CASE]{}",
            json!({"case": index, "state": state, "stderr": stderr})
        );
    }
}
