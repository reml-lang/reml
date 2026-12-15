//! Tests the CLI argument handler in Rust and compares its result, state, and remaining arguments with the original loop.
use std::path::PathBuf;
#[path = "../src/bin/reml_frontend/semantic_query_arguments.rs"]
mod current;
type Observation = (
    Result<(), String>,
    Option<String>,
    Option<PathBuf>,
    Option<PathBuf>,
    Vec<PathBuf>,
    Vec<String>,
);
fn original(values: Vec<String>) -> Observation {
    let mut args = values.into_iter();
    let mut function = None;
    let mut input = None;
    let mut trait_lock = None;
    let mut trait_artifacts = Vec::new();
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--function" => {
                    function = Some(args.next().ok_or("--function には値が必要です")?);
                }
                "--trait-lock" => {
                    trait_lock = Some(PathBuf::from(
                        args.next().ok_or("--trait-lock には値が必要です")?,
                    ));
                }
                "--trait-artifact" => {
                    trait_artifacts.push(PathBuf::from(
                        args.next().ok_or("--trait-artifact には値が必要です")?,
                    ));
                }
                value if value.starts_with('-') => {
                    return Err(format!("semantic-query の未対応オプションです: {value}").into());
                }
                value if input.is_none() => input = Some(PathBuf::from(value)),
                value => return Err(format!("入力ファイルが複数あります: {value}").into()),
            }
        }

        Ok(())
    })();
    (
        result.map_err(|e| e.to_string()),
        function,
        input,
        trait_lock,
        trait_artifacts,
        args.collect(),
    )
}
fn actual(values: Vec<String>) -> Observation {
    let mut args = values.into_iter();
    let mut function = None;
    let mut input = None;
    let mut trait_lock = None;
    let mut trait_artifacts = Vec::new();
    let mut capabilities = Vec::new();
    let result = current::parse_arguments(
        &mut args,
        &mut function,
        &mut input,
        &mut trait_lock,
        &mut trait_artifacts,
        &mut capabilities,
    );
    // The original loop had no `--capability`; none of the compared inputs use it.
    assert!(capabilities.is_empty());
    (
        result.map_err(|e| e.to_string()),
        function,
        input,
        trait_lock,
        trait_artifacts,
        args.collect(),
    )
}
fn compare(values: &[&str]) -> Observation {
    let values: Vec<String> = values.iter().map(|s| s.to_string()).collect();
    let old = original(values.clone());
    let new = actual(values);
    assert_eq!(old, new);
    new
}
#[test]
fn flags_paths_unicode_overwrite_and_artifact_order_match_original() {
    let cases: [&[&str]; 8] = [
        &[],
        &["日本😀.reml"],
        &["--function", "answer", "file.reml"],
        &["--function", "old", "--function", "last", "file.reml"],
        &["--trait-lock", "old", "--trait-lock", "last", "file.reml"],
        &[
            "--trait-artifact",
            "first",
            "--trait-artifact",
            "second",
            "file.reml",
        ],
        &["--function", "-value", ""],
        &[
            "--function",
            "",
            "--trait-lock",
            "日本",
            "--trait-artifact",
            "😀",
        ],
    ];
    for values in cases {
        for _ in 0..5 {
            let _ = compare(values);
        }
    }
    let row = compare(&[
        "--function",
        "old",
        "--function",
        "last",
        "--trait-artifact",
        "first",
        "--trait-artifact",
        "second",
        "日本.reml",
    ]);
    assert_eq!(row.0, Ok(()));
    assert_eq!(row.1.as_deref(), Some("last"));
    assert_eq!(row.2, Some(PathBuf::from("日本.reml")));
    assert_eq!(row.4, vec![PathBuf::from("first"), PathBuf::from("second")]);
    assert!(row.5.is_empty());
}
#[test]
fn malformed_options_keep_messages_partial_state_and_remaining_iterator() {
    let cases: [&[&str]; 8] = [
        &["--function"],
        &["--trait-lock"],
        &["--trait-artifact"],
        &["--unknown", "untouched"],
        &["--", "untouched"],
        &["first", "second", "untouched"],
        &["--function", "answer", "--bad", "input"],
        &["--trait-artifact", "saved", "--trait-lock"],
    ];
    for values in cases {
        for _ in 0..5 {
            let _ = compare(values);
        }
    }
    assert_eq!(
        compare(&["--function"]).0,
        Err("--function には値が必要です".into())
    );
    let row = compare(&["first", "second", "untouched"]);
    assert_eq!(row.0, Err("入力ファイルが複数あります: second".into()));
    assert_eq!(row.2, Some(PathBuf::from("first")));
    assert_eq!(row.5, vec!["untouched"]);
}
#[test]
fn mixed_flag_failure_order_matches_original_for_all_pairs() {
    let fragments: [&[&str]; 8] = [
        &[],
        &["file"],
        &["--function", "f"],
        &["--trait-lock", "lock"],
        &["--trait-artifact", "a"],
        &["--unknown"],
        &["--function"],
        &["other"],
    ];
    for left in fragments {
        for right in fragments {
            let values: Vec<&str> = left.iter().chain(right.iter()).copied().collect();
            let _ = compare(&values);
        }
    }
}
