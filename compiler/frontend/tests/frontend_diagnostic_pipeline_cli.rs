//! Tests the public CLI order for adding diagnostics, evaluating them before filtering, filtering them, and applying audit policy.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn run(root: &Path, input: &str, options: &[&str], force_test_failure: bool) -> (i32, Value) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml_frontend"));
    command
        .current_dir(root)
        .args(["--output", "json", "--emit-mir", "mir.json"])
        .args(options)
        .arg(input);
    if force_test_failure {
        command.env("REML_CORE_TEST_FORCE_FAIL", "1");
    }
    let output = command.output().unwrap();
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    (
        output.status.code().unwrap(),
        serde_json::from_slice(&output.stdout).unwrap(),
    )
}

#[test]
fn syntax_check_accepts_warnings_unless_promoted_to_errors() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("main.reml"),
        "// \u{2066}note\u{2069}\nfn main() -> Int = 42\n",
    )
    .unwrap();

    for (options, expected) in [
        (&["--emit-diagnostics"][..], 0),
        (&["--emit-diagnostics", "--fail-on-warning"][..], 1),
    ] {
        let (code, envelope) = run(root.path(), "main.reml", options, false);
        assert_eq!(code, expected);
        assert_eq!(
            envelope["summary"]["stats"]["parse_result"]["syntax_accepted"],
            true
        );
        let diagnostics = envelope["diagnostics"].as_array().unwrap();
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.iter().all(|diag| diag["severity"] == "warning"));
        assert!(!root.path().join("mir.json").exists());
    }
}

#[test]
fn recovered_delimiters_have_original_positions_and_block_mir_publication() {
    let root = tempdir().unwrap();
    let source = "fn draft() -> Str = (\"🙂\"\nfn next() -> Int = (2\nfn after() -> Int = 42\n";
    fs::write(root.path().join("main.reml"), source).unwrap();
    let (code, envelope) = run(root.path(), "main.reml", &["--emit-diagnostics"], false);
    assert_eq!(code, 1);
    let result = &envelope["summary"]["stats"]["parse_result"];
    assert_eq!(result["syntax_accepted"], false);
    assert_eq!(result["recovered"], true);
    let diagnostics = envelope["diagnostics"].as_array().unwrap();
    let insertions = result["inserted_delimiters"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(insertions.len(), 2);
    for ((insertion, diagnostic), offset) in insertions.iter().zip(diagnostics).zip([
        source.find('\n').unwrap(),
        source.find("\nfn after").unwrap(),
    ]) {
        assert_eq!(insertion["text"], ")");
        assert_eq!(insertion["span"]["start"], offset);
        assert_eq!(insertion["span"]["end"], offset);
        assert_eq!(*insertion, diagnostic["extensions"]["syntax_insertion"]);
        assert_eq!(diagnostic["fixits"][0]["text"], ")");
    }

    let (code, envelope) = run(
        root.path(),
        "main.reml",
        &["--diagnostic-filter", "exclude=*"],
        false,
    );
    assert_eq!(code, 1);
    assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(
        fs::read_to_string(root.path().join("main.reml")).unwrap(),
        source
    );
}

#[test]
fn syntax_fail_fast_reports_the_first_insertion_without_recovering() {
    let root = tempdir().unwrap();
    let source = "// \u{2066}note\u{2069}\nfn first() -> Int = (1\nfn second() -> Int = (2\n";
    fs::write(root.path().join("main.reml"), source).unwrap();
    let mut first_fix = None;
    for (mode, expected_errors, recovered) in [("collect", 2, true), ("fail-fast", 1, false)] {
        let mut options = vec!["--emit-diagnostics", "--syntax-recovery", mode];
        if mode == "fail-fast" {
            options.extend(["--source-module", "not-loaded.reml"]);
        }
        let (code, value) = run(root.path(), "main.reml", &options, false);
        assert_eq!(code, 1);
        let result = &value["summary"]["stats"]["parse_result"];
        assert_eq!(result["syntax_accepted"], false);
        assert_eq!(result["recovered"], recovered);
        assert_eq!(
            result["inserted_delimiters"].as_array().unwrap().len(),
            if recovered { expected_errors } else { 0 }
        );
        let diagnostics = value["diagnostics"].as_array().unwrap();
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|item| item["severity"] == "error")
            .collect();
        assert_eq!(errors.len(), expected_errors);
        assert!(diagnostics.iter().any(|item| item["severity"] == "warning"));
        let fix = &errors[0]["extensions"]["syntax_insertion"];
        assert_eq!(fix["text"], ")");
        assert_eq!(fix["span"]["start"], source.find("\nfn second").unwrap());
        if let Some(collect_fix) = &first_fix {
            assert_eq!(fix, collect_fix);
        } else {
            first_fix = Some(fix.clone());
        }
    }
}

#[test]
fn syntax_fail_fast_keeps_source_order_across_lexer_and_grammar_errors() {
    let root = tempdir().unwrap();
    for (first, expected_code) in [
        ("§", "parser.lexer.unknown_token"),
        ("(1", "parser.syntax.expected_tokens"),
    ] {
        let source =
            format!("fn first() -> Int = {first}\nfn second() -> Int = §\nfn after() = 3\n");
        fs::write(root.path().join("main.reml"), source).unwrap();
        let (code, value) = run(
            root.path(),
            "main.reml",
            &[
                "--emit-diagnostics",
                "--syntax-recovery",
                "fail-fast",
                "--emit-tokens",
                "tokens.json",
            ],
            false,
        );
        assert_eq!(code, 1);
        let diagnostics = value["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0]["code"], expected_code);
        assert_eq!(diagnostics[0]["location"]["line"], 1);
        let tokens: Value =
            serde_json::from_slice(&fs::read(root.path().join("tokens.json")).unwrap()).unwrap();
        let tokens = tokens.as_array().unwrap();
        assert_eq!(
            tokens
                .iter()
                .filter(|token| token["kind"] == "Unknown")
                .count(),
            1
        );
        assert!(tokens.iter().all(|token| token["lexeme"] != "after"));
    }
}

#[test]
fn syntax_limits_keep_prior_fixes_and_reject_even_with_hidden_diagnostics() {
    let root = tempdir().unwrap();
    let source = "fn first() -> Str = (\"🙂\"\nfn second() -> Int = (2\nfn after() -> Int = 42\n";
    fs::write(root.path().join("main.reml"), source).unwrap();
    for (flag, resource, reason) in [
        (
            "--syntax-max-recoveries",
            "max_recoveries",
            "parse.resource.recovery_limit",
        ),
        (
            "--syntax-max-diagnostics",
            "max_diagnostics",
            "parse.resource.diagnostic_limit",
        ),
    ] {
        let (code, value) = run(
            root.path(),
            "main.reml",
            &["--emit-diagnostics", flag, "1"],
            false,
        );
        assert_eq!(code, 1);
        let result = &value["summary"]["stats"]["parse_result"];
        assert_eq!(result["syntax_accepted"], false);
        assert_eq!(result["syntax_cutoff"]["resource"], resource);
        assert_eq!(result["syntax_cutoff"]["limit"], 1);
        assert_eq!(
            result["syntax_cutoff"]["span"]["start"],
            source.find("\nfn after").unwrap()
        );
        let diagnostics = value["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0]["fixits"][0]["text"], ")");
        let first = source.find('\n').unwrap();
        let insertion = &diagnostics[0]["extensions"]["syntax_insertion"]["span"];
        assert_eq!(insertion["start"], first);
        assert_eq!(insertion["end"], first);
        assert_eq!(diagnostics[1]["code"], reason);
        assert_eq!(diagnostics[1]["fixits"], serde_json::json!([]));

        let (code, value) = run(
            root.path(),
            "main.reml",
            &[flag, "1", "--diagnostic-filter", "exclude=*"],
            false,
        );
        assert_eq!(code, 1);
        assert_eq!(value["diagnostics"], serde_json::json!([]));
        assert_eq!(
            value["summary"]["stats"]["parse_result"]["syntax_cutoff"],
            result["syntax_cutoff"]
        );
        assert!(!root.path().join("mir.json").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("main.reml")).unwrap(),
            source
        );
    }
}

#[test]
fn hidden_warning_preserves_exit_and_fail_on_warning_blocks_publication() {
    for fail in [false, true] {
        let root = tempdir().unwrap();
        fs::write(
            root.path().join("main.reml"),
            "fn main() -> Int { Some(1)\n0 }",
        )
        .unwrap();
        let mut options = vec![
            "--no-runtime-phase",
            "--diagnostic-filter",
            "severity=error",
        ];
        if fail {
            options.push("--fail-on-warning");
        }
        let (code, envelope) = run(root.path(), "main.reml", &options, false);
        assert_eq!(code, if fail { 1 } else { 2 });
        assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
        assert_eq!(envelope["summary"]["stats"]["filtering"]["suppressed"], 1);
        assert_eq!(root.path().join("mir.json").exists(), !fail);
    }
}

#[test]
fn audit_policy_changes_audit_fields_after_filter_and_preserves_failure() {
    for hidden in [false, true] {
        let root = tempdir().unwrap();
        fs::write(
            root.path().join("main.reml"),
            "fn main() -> Int64 { missing_name }",
        )
        .unwrap();
        let mut options = vec![
            "--no-runtime-phase",
            "--audit-policy",
            "level=off",
            "--audit-policy",
            "anonymize_pii=true",
        ];
        if hidden {
            options.extend(["--diagnostic-filter", "exclude=*"]);
        }
        let (code, envelope) = run(root.path(), "main.reml", &options, false);
        assert_eq!(code, 1);
        assert!(!root.path().join("mir.json").exists());
        let diagnostics = envelope["diagnostics"].as_array().unwrap();
        let stats = &envelope["summary"]["stats"]["filtering"];
        if hidden {
            assert!(diagnostics.is_empty());
            assert!(stats["suppressed"].as_u64().unwrap() > 0);
            assert_eq!(stats["audit_policy_dropped"], 0);
            assert_eq!(stats["audit_policy_anonymized"], 0);
        } else {
            assert!(!diagnostics.is_empty());
            assert_eq!(
                stats["audit_policy_dropped"].as_u64().unwrap(),
                diagnostics.len() as u64
            );
            assert_eq!(
                stats["audit_policy_anonymized"].as_u64().unwrap(),
                diagnostics.len() as u64
            );
            for diagnostic in diagnostics {
                assert_eq!(diagnostic["audit"], Value::Null);
                assert_eq!(diagnostic["audit_metadata"]["audit.policy.dropped"], true);
                assert_eq!(diagnostic["audit_metadata"]["privacy.anonymized"], true);
            }
        }
    }
}

#[test]
fn manifest_export_errors_are_added_before_filter_and_block_publication() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("main.reml"), "fn main() -> Int64 { 42 }").unwrap();
    fs::write(root.path().join("reml.toml"), "[project]\nname=\"diagnostics\"\nversion=\"1.0.0\"\nkind=\"application\"\n[dsl.demo]\nentry=\"main.reml\"\nkind=\"config\"\nexports=[\"Missing\"]\n").unwrap();
    let (code, envelope) = run(
        root.path(),
        "main.reml",
        &[
            "--no-runtime-phase",
            "--manifest",
            "reml.toml",
            "--diagnostic-filter",
            "exclude=*",
        ],
        false,
    );
    assert_eq!(code, 1);
    assert!(!root.path().join("mir.json").exists());
    assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(envelope["summary"]["stats"]["filtering"]["suppressed"], 1);
}

#[test]
fn runtime_test_diagnostics_are_taken_before_filter_and_execution_respects_guards() {
    let root = tempdir().unwrap();
    let input = "tests/examples/practical/std_tools_test/snapshot/basic_ok.reml";
    let path = root.path().join(input);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    for (options, code, suppressed, published) in [
        (vec!["--diagnostic-filter", "exclude=*"], 1, 1, false),
        (
            vec!["--no-runtime-phase", "--diagnostic-filter", "exclude=*"],
            0,
            0,
            true,
        ),
        (
            vec!["--emit-diagnostics", "--diagnostic-filter", "exclude=*"],
            0,
            0,
            false,
        ),
    ] {
        fs::write(&path, "fn main() -> Int64 { 42 }").unwrap();
        let mir = root.path().join("mir.json");
        if mir.exists() {
            fs::remove_file(&mir).unwrap();
        }
        let (actual, envelope) = run(root.path(), input, &options, true);
        assert_eq!(actual, code);
        assert_eq!(mir.exists(), published);
        assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
        assert_eq!(
            envelope["summary"]["stats"]["filtering"]["suppressed"],
            suppressed
        );
    }
}

#[test]
fn runtime_scenarios_keep_rejections_success_and_disabled_guards() {
    let scenarios = [
        (
            "std_path/security_check/relative_denied",
            Some("path.security.invalid"),
        ),
        (
            "std_system_runtime/capability/stage_mismatch_regression",
            Some("runtime.bridge.stage_mismatch"),
        ),
        ("std_tools_test/snapshot/basic_ok", None),
        ("std_tools_test/table/basic_ok", None),
        ("std_tools_test/fuzz/basic_ok", None),
    ];
    for (label, expected) in scenarios {
        let root = tempdir().unwrap();
        let input = format!("tests/examples/practical/{label}.reml");
        let path = root.path().join(&input);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "fn main() -> Int64 { 42 }").unwrap();
        let (code, envelope) = run(root.path(), &input, &[], false);
        let diagnostics = envelope["diagnostics"].as_array().unwrap();
        assert_eq!(code, if expected.is_some() { 1 } else { 0 });
        assert_eq!(root.path().join("mir.json").exists(), expected.is_none());
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d["code"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected.into_iter().collect::<Vec<_>>()
        );
        for (options, published) in [
            (&["--no-runtime-phase"][..], true),
            (&["--emit-diagnostics"][..], false),
        ] {
            fs::remove_file(root.path().join("mir.json")).ok();
            let (code, envelope) = run(root.path(), &input, options, false);
            assert_eq!(code, 0);
            assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
            assert_eq!(root.path().join("mir.json").exists(), published);
        }
    }
}
