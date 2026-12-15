//! Preserves tool lifetimes and case order for AOT test batches while accepting only relevant CLI options.
mod guard;
mod native;
mod oracle;
mod toolchain;
use super::{
    ExecutionProfileId, FirstClassTestOutcome, MirTestExecutionOptions, TestEffectOptions,
    TestSelector,
};
use reml_contracts::testing::TestDescriptor;
use reml_execution::compile_run::compile_and_run_with_file_provider;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub(super) struct Settings<'a> {
    pub(super) selector: &'a TestSelector,
    pub(super) capabilities: &'a [String],
    pub(super) environment: &'a BTreeMap<String, String>,
    pub(super) io_fixture: Option<&'a reml_interpreter::TestIoFixture>,
    pub(super) effects: &'a TestEffectOptions,
    pub(super) profile: &'a str,
    pub(super) infrastructure_timeout_ms: u64,
    pub(super) cleanup_timeout_ms: u64,
}

pub(super) fn execute(
    source: &Path,
    descriptors: &[TestDescriptor],
    settings: &Settings<'_>,
    suite_deadline: Option<Instant>,
    on_start: &mut dyn FnMut(&str),
) -> Vec<FirstClassTestOutcome> {
    let Settings {
        selector,
        capabilities,
        environment,
        io_fixture,
        effects,
        profile,
        infrastructure_timeout_ms,
        cleanup_timeout_ms,
    } = settings;
    let toolchain = match toolchain::prepare(io_fixture.is_some()) {
        Ok(toolchain) => toolchain,
        Err(error) => return toolchain::unavailable(descriptors, selector, &error),
    };
    let execution_profile = match *profile {
        "normal" => ExecutionProfileId::Normal,
        "debug" => ExecutionProfileId::Debug,
        "const" => ExecutionProfileId::Const,
        _ => ExecutionProfileId::Deterministic,
    };
    let native_settings = native::Settings {
        capabilities,
        environment,
        effects,
        profile: execution_profile,
        infrastructure_timeout_ms: *infrastructure_timeout_ms,
        selected_case: selector.selected_case_id(),
    };
    descriptors
        .iter()
        .map(|descriptor| {
            let result_id = selector.result_id(descriptor);
            if let Some(outcome) = guard::check(descriptor, result_id, capabilities, suite_deadline)
            {
                return outcome;
            }
            let oracle = oracle::execute(
                source,
                result_id,
                &MirTestExecutionOptions {
                    capabilities,
                    environment,
                    io_fixture: *io_fixture,
                    effects,
                    profile,
                    seed: 0,
                    suite_deadline,
                    cleanup_timeout: Duration::from_millis(*cleanup_timeout_ms),
                },
                on_start,
            );
            if oracle.status.permits_zero_attempts()
                || matches!(
                    oracle.diagnostic_code.as_deref(),
                    Some("test.execution.suite_timeout" | "test.selection.no_match")
                )
            {
                return oracle;
            }
            let mut options = native::options(source, descriptor, &native_settings);
            let fixture_run = match io_fixture
                .map(|fixture| native::FixtureRun::prepare(fixture))
                .transpose()
            {
                Ok(value) => value,
                Err(error) => return native::fixture_failure(oracle, error),
            };
            if let Some(fixture_run) = &fixture_run {
                if let Err(error) = fixture_run.apply(&mut options.environment) {
                    return native::fixture_failure(oracle, error);
                }
            }
            let outcome =
                compile_and_run_with_file_provider(&options, &toolchain, fixture_run.is_some());
            let fixture_audit = match fixture_run
                .map(|fixture_run| fixture_run.audit())
                .transpose()
            {
                Ok(value) => value,
                Err(error) => return native::fixture_failure(oracle, error),
            };
            native::classify(descriptor, oracle, outcome, fixture_audit)
        })
        .collect()
}
