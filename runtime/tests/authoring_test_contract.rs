use reml_runtime::parse::{fail, ok, run};
use reml_runtime::run_config::RunConfig;
use reml_runtime::test::dsl::{test_parser, AstMatcher, DslCase, DslExpectation, GoldenCase};
use reml_runtime::test::{fuzz_bytes, take_test_events, FuzzConfig, TestError, TestErrorKind};

#[test]
fn typed_parser_expectation_checks_rest_span_recovery_and_metrics() {
    let _ = take_test_events();
    let parser = ok(42_i64);
    let cases = vec![
        DslCase {
            name: Some("rest".into()),
            source: "tail".into(),
            expect: DslExpectation::AstRest(AstMatcher::Exact(42), "tail".into()),
        },
        DslCase {
            name: Some("span".into()),
            source: "tail".into(),
            expect: DslExpectation::AstSpan(AstMatcher::Exact(42), 0, 0),
        },
        DslCase {
            name: Some("recovered".into()),
            source: "tail".into(),
            expect: DslExpectation::Recovered(AstMatcher::Exact(42), false),
        },
        DslCase {
            name: Some("metrics".into()),
            source: "tail".into(),
            expect: DslExpectation::Metrics(AstMatcher::Exact(42), 0),
        },
    ];
    test_parser(parser, &cases).expect("typed expectations should pass");
    let events = take_test_events();
    assert_eq!(events.len(), 4);
    assert!(events.iter().all(|event| event.status == "passed"));
}

#[test]
fn fuzz_failure_retains_the_seed_and_minimized_fixture() {
    let config = FuzzConfig {
        seed: vec![1, 2, 3],
        max_cases: 1,
        max_bytes: 8,
    };
    let error = fuzz_bytes(&config, |bytes| {
        if bytes.is_empty() {
            Ok(())
        } else {
            Err(TestError::new(TestErrorKind::AssertionFailed, "non-empty"))
        }
    })
    .expect_err("generated non-empty input should fail");
    assert_eq!(
        error.context.get("fuzz.seed").map(String::as_str),
        Some("010203")
    );
    assert_eq!(error.context["fuzz.shrunk_hex"].len(), 2);
}

#[test]
fn golden_verify_reads_only_beneath_the_explicit_fixture_root() {
    let root = tempfile::tempdir().expect("fixture root");
    let input = root.path().join("case.input");
    let ast = root.path().join("case.ast");
    let errors = root.path().join("case.error.json");
    std::fs::write(&input, "ignored").unwrap();
    std::fs::write(&ast, "42").unwrap();
    let error_json = serde_json::to_string_pretty(&serde_json::json!({
        "schema_version": "3.0.0-alpha",
        "scenario": input.display().to_string(),
        "diagnostics": [],
    }))
    .unwrap();
    std::fs::write(&errors, error_json).unwrap();
    std::env::set_var("REML_TEST_FIXTURE_ROOT", root.path());
    let result = test_parser(
        ok(42_i64),
        &[DslCase {
            name: Some("golden".into()),
            source: String::new(),
            expect: DslExpectation::Golden(GoldenCase::new("golden", &input, &ast, &errors)),
        }],
    );
    result.expect("verify-only golden should pass");
    let outside = tempfile::tempdir().expect("outside root");
    let rejected = test_parser(
        ok(42_i64),
        &[DslCase {
            name: Some("escape".into()),
            source: String::new(),
            expect: DslExpectation::Golden(GoldenCase::new(
                "escape",
                outside.path().join("case.input"),
                &ast,
                &errors,
            )),
        }],
    );
    std::env::remove_var("REML_TEST_FIXTURE_ROOT");
    assert!(rejected.is_err(), "fixture root escape must fail closed");
}

fn limits(entries: &[(&str, u64)]) -> RunConfig {
    RunConfig::default().with_extension("limits", |mut payload| {
        for (key, value) in entries {
            payload.insert((*key).into(), serde_json::Value::from(*value));
        }
        payload
    })
}

#[test]
fn typed_parse_limits_fail_closed_with_a_stable_budget_code() {
    let input = run(&ok(()), "too-long", &limits(&[("max_input_bytes", 2)]));
    assert_eq!(input.diagnostics[0].code, Some("parser.budget.input_bytes"));

    let nodes = run(&ok(()), "", &limits(&[("max_ast_nodes", 0)]));
    assert_eq!(nodes.diagnostics[0].code, Some("parser.budget.ast_nodes"));

    let parser = fail::<()>("left").attempt().or(ok(()));
    let backtracks = run(&parser, "", &limits(&[("max_backtracks", 0)]));
    assert_eq!(
        backtracks.diagnostics[0].code,
        Some("parser.budget.backtracks")
    );
}
