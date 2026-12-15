//! Checks parse-driver settings, partial state after failure, and that other options remain unconsumed.
use reml_runtime::run_config::LeftRecursionStrategy;
use std::path::PathBuf;
#[path = "../src/bin/reml_frontend/configuration_values.rs"]
mod configuration_values;
#[path = "../src/bin/reml_frontend/configuration_values_tests.rs"]
mod configuration_values_tests;
#[path = "../src/bin/reml_frontend/parse_driver_arguments.rs"]
mod current;

#[test]
fn options_project_values_and_last_override_without_consuming_next_flag() {
    let mut state = current::ParseDriverOptions::default();
    assert!(!state.enabled && !state.left_recursion_parser);
    assert!(state.label.is_none() && state.profile_output.is_none());
    assert!(state.left_recursion.is_none() && state.packrat.is_none());
    for (flag, values) in [
        ("--parse-driver", vec!["untouched"]),
        ("--parse-driver-left-recursion-parser", vec!["untouched"]),
        ("--parse-driver-label", vec!["old", "untouched"]),
        ("--parse-driver-label", vec!["日本😀", "untouched"]),
        (
            "--parse-driver-profile-output",
            vec!["日本/profile.json", "untouched"],
        ),
        ("--parse-driver-left-recursion", vec![" AUTO ", "untouched"]),
        ("--parse-driver-packrat", vec!["off", "untouched"]),
        ("--parse-driver-packrat", vec![" TRUE ", "untouched"]),
    ] {
        let mut args = values.into_iter().map(str::to_string);
        assert!(current::parse_argument(flag, &mut args, &mut state).unwrap());
        assert_eq!(args.collect::<Vec<_>>(), vec!["untouched"]);
    }
    assert!(state.enabled && state.left_recursion_parser);
    assert_eq!(state.label.as_deref(), Some("日本😀"));
    assert_eq!(
        state.profile_output,
        Some(PathBuf::from("日本/profile.json"))
    );
    assert!(matches!(
        state.left_recursion,
        Some(LeftRecursionStrategy::Auto)
    ));
    assert_eq!(state.packrat, Some(true));
}

#[test]
fn failures_preserve_saved_values_and_unconsumed_arguments() {
    let mut state = current::ParseDriverOptions {
        packrat: Some(true),
        ..Default::default()
    };
    for (flag, expected) in [
        (
            "--parse-driver-label",
            "--parse-driver-label は値を伴う必要があります",
        ),
        (
            "--parse-driver-profile-output",
            "--parse-driver-profile-output は出力パスを伴う必要があります",
        ),
        (
            "--parse-driver-left-recursion",
            "--parse-driver-left-recursion は値を伴う必要があります",
        ),
        (
            "--parse-driver-packrat",
            "--parse-driver-packrat は on/off の値を伴う必要があります",
        ),
    ] {
        let mut args = std::iter::empty();
        assert_eq!(
            current::parse_argument(flag, &mut args, &mut state)
                .unwrap_err()
                .to_string(),
            expected
        );
        assert_eq!(state.packrat, Some(true));
    }
    let mut args = ["bad", "untouched"].into_iter().map(str::to_string);
    assert_eq!(
        current::parse_argument("--parse-driver-packrat", &mut args, &mut state)
            .unwrap_err()
            .to_string(),
        "値 `bad` は on/off ではありません"
    );
    assert_eq!(state.packrat, Some(true));
    assert_eq!(args.collect::<Vec<_>>(), vec!["untouched"]);
}

#[test]
fn unrelated_flags_leave_iterator_and_state_for_original_dispatch() {
    let mut state = current::ParseDriverOptions::default();
    for flag in [
        "--output",
        "--function",
        "--unknown",
        "source.reml",
        "--help",
    ] {
        let mut args = ["next"].into_iter().map(str::to_string);
        assert!(!current::parse_argument(flag, &mut args, &mut state).unwrap());
        assert_eq!(args.collect::<Vec<_>>(), vec!["next"]);
        assert!(!state.enabled && !state.left_recursion_parser);
        assert!(state.packrat.is_none() && state.label.is_none());
    }
}
