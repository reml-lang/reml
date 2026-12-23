use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn eight_portable_testing_values_have_exact_signatures_and_std_api_ids() {
    let report = check(
        r#"
use std.testing as Testing
use std.testing.fixture as FixtureApi

fn assertion(condition: bool, message: string) -> Result<Unit, TestFailure> { Testing.assert(condition, message) }
fn equal<T: Eq + Debug>(actual: T, expected: T) -> Result<Unit, TestFailure> { Testing.assert_equal(actual, expected) }
fn error<T, E: Debug>(value: Result<T, E>) -> Result<E, TestFailure> { Testing.assert_error(value) }
fn matching<T: Debug>(value: T, pattern: Pattern<T>) -> Result<Unit, TestFailure> { Testing.assert_match(value, pattern) }
fn capture(context: TestContext, limits: CaptureLimits) -> Result<Fixture<CapturedStdio>, TestFailure> { FixtureApi.capture_stdio(context, limits) }
fn cleanup<T>(fixture: Fixture<T>) -> Result<Unit, TestFailure> { FixtureApi.cleanup(fixture) }
fn clock(context: TestContext, start: Instant) -> Fixture<FakeClock> { FixtureApi.fake_clock(context, start) }
fn network(context: TestContext) -> Fixture<FakeNetwork> { FixtureApi.fake_network(context) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.testing.assert",
        "std.testing.assert_equal",
        "std.testing.assert_error",
        "std.testing.assert_match",
        "std.testing.fixture.capture_stdio",
        "std.testing.fixture.cleanup",
        "std.testing.fixture.fake_clock",
        "std.testing.fixture.fake_network",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path} に StdApiId が必要"
        );
    }
}

#[test]
fn portable_testing_rejects_missing_arguments_and_mixed_type_comparisons() {
    let missing = check(
        r#"
use std.testing as Testing
use std.testing.fixture as FixtureApi
fn bad_assert(condition: bool) { let _ = Testing.assert(condition) }
fn bad_capture(context: TestContext) { let _ = FixtureApi.capture_stdio(context) }
"#,
    );
    assert!(!missing.is_success());

    let mismatch = check(
        r#"
use std.testing as Testing
fn bad_equal() { let _ = Testing.assert_equal(1, "1") }
"#,
    );
    assert!(!mismatch.is_success());
}

#[test]
fn eight_portable_testing_runner_values_have_exact_signatures_and_std_api_ids() {
    let report = check(
        r#"
use std.testing as Testing
use std.testing.fixture as FixtureApi

fn seeded(context: TestContext, seed: uint) -> Fixture<Rng> { FixtureApi.seeded_random(context, seed) }
fn temp(context: TestContext) -> Result<Fixture<TempDir>, TestFailure> { FixtureApi.temp_dir(context) }
fn with_fixture<T, U>(fixture: Fixture<T>, callback: (T) -> Result<U, TestFailure>) -> Result<U, TestFailure> { FixtureApi.use(fixture, callback) }
fn grouped(name: string, tests: List<TestCase>) -> TestGroup { Testing.group(name, tests) }
fn rendered(report: TestReport, format: ReportFormat) -> string { Testing.render(report, format) }
fn executed(tests: List<TestCase>, options: TestOptions) -> TestReport { Testing.run(tests, options) }
fn skipped(reason: string) -> Result<Unit, TestSkip> { Testing.skip(reason) }
fn declared(name: string, body: (TestContext) -> Result<Unit, TestFailure>) -> TestCase { Testing.test(name, body) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.testing.fixture.seeded_random",
        "std.testing.fixture.temp_dir",
        "std.testing.fixture.use",
        "std.testing.group",
        "std.testing.render",
        "std.testing.run",
        "std.testing.skip",
        "std.testing.test",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path} に StdApiId が必要"
        );
    }
}

#[test]
fn portable_testing_runner_rejects_missing_arguments_and_type_mismatches() {
    let missing = check(
        r#"
use std.testing as Testing
use std.testing.fixture as FixtureApi
fn bad_seeded(context: TestContext) { let _ = FixtureApi.seeded_random(context) }
fn bad_run(tests: List<TestCase>) { let _ = Testing.run(tests) }
"#,
    );
    assert!(!missing.is_success());

    let mismatch = check(
        r#"
use std.testing as Testing
fn bad_render(report: TestReport, options: TestOptions) { let _ = Testing.render(report, options) }
"#,
    );
    assert!(!mismatch.is_success());
}
