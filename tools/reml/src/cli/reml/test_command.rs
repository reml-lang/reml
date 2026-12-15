//! Handles test command entry, arguments, selection, and execution.
mod arguments;
mod selection;
mod smoke;
pub(super) mod snapshot;
use super::{first_class, run_test_list, test_error, FirstClassRunRequest};
use reml_contracts::testing::summary::TestRunErrorStage::Setup;
use reml_interpreter::TestIoFixture;

pub(super) fn run(args: &[String]) -> ! {
    if args.first().is_some_and(|arg| arg == "--apply-snapshot") {
        snapshot::apply(args);
    }
    let parsed = arguments::Arguments::parse(args);
    parsed.validate();
    let arguments::Arguments {
        mut mode,
        selection,
        mut execution,
        timing,
    } = parsed;
    let proposal = snapshot::prepare(&mode, &selection, &mut execution, timing.retry);
    let selected = selection::prepare(&mut mode, selection, &mut execution, timing.retry);
    if mode.list {
        run_test_list(
            &mode.inputs,
            &selected.selector,
            &mode.report,
            &execution.capabilities,
            &execution.effects,
        );
    }
    if selected.first_class_requested {
        for name in ["REML_SNAPSHOT_ROOT", "REML_TEST_FIXTURE_ROOT"] {
            if let Ok(root) = std::env::var(name) {
                execution.environment.entry(name.into()).or_insert(root);
            }
        }
        let errors = test_error::Context {
            report: &mode.report,
            inputs: &mode.inputs,
            test_id: selected.selector.exact_id.as_deref(),
            compat_main: false,
        };
        if execution.io_fixture.is_some()
            && selected.target.as_ref().is_some_and(|target| {
                target.canonical_target != reml_contracts::cli::CanonicalTarget::Native
            })
        {
            errors.abort(
                Setup,
                "test.io.fixture_unsupported",
                "--io-fixture にはネイティブターゲットが必要です",
            );
        }
        let io_fixture = execution
            .io_fixture
            .as_deref()
            .map(|path| load_io_fixture(path, &errors));
        let first_class_profile = if execution.profile_explicit {
            execution.profile.as_str()
        } else {
            "deterministic"
        };
        let first_class_target = selected
            .target
            .as_ref()
            .map(|target| target.canonical_target.as_str())
            .unwrap_or("host");
        let status = first_class::run(
            &mode.inputs,
            &FirstClassRunRequest {
                selector: &selected.selector,
                capabilities: &execution.capabilities,
                environment: &execution.environment,
                io_fixture: io_fixture.as_ref(),
                effects: &execution.effects,
                engine: &execution.engine,
                profile: first_class_profile,
                target: first_class_target,
                report: &mode.report,
                retry: timing.retry,
                suite_timeout_ms: timing.suite_timeout_ms,
                infrastructure_timeout_ms: timing.infrastructure_timeout_ms,
                cleanup_timeout_ms: timing.cleanup_timeout_ms,
            },
            proposal.as_ref(),
        );
        std::process::exit(status);
    }
    smoke::run(mode, execution, selected.target)
}

fn load_io_fixture(path: &str, errors: &test_error::Context<'_>) -> TestIoFixture {
    let bytes = std::fs::read(path).unwrap_or_else(|error| {
        errors.abort(
            Setup,
            "test.io.fixture_unavailable",
            format!("{path}: {error}"),
        )
    });
    let fixture: TestIoFixture = serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        errors.abort(Setup, "test.io.fixture_invalid", format!("{path}: {error}"))
    });
    if fixture
        .files
        .keys()
        .any(|name| name.is_empty() || name.contains('\0'))
    {
        errors.abort(
            Setup,
            "test.io.fixture_invalid",
            format!("{path}: ファイル名が空かNULを含んでいます"),
        );
    }
    fixture
}
