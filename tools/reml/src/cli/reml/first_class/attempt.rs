//! Selects the engine for one attempt while keeping the request contract for AOT descriptors.
use super::super::{
    execute_aot_test_descriptors, execute_mir_source_with_start, fail, FirstClassRunRequest,
    FirstClassTestOutcome, MirTestExecutionOptions, TestStatus,
};
use reml_contracts::testing::TestDescriptor;
use std::path::Path;
use std::time::{Duration, Instant};

pub(super) fn execute(
    source: &Path,
    selected_descriptors: &[TestDescriptor],
    request: &FirstClassRunRequest<'_>,
    suite_deadline: Option<Instant>,
    on_start: &mut dyn FnMut(&str),
) -> Vec<FirstClassTestOutcome> {
    let selector = request.selector;
    let capabilities = request.capabilities;
    let environment = request.environment;
    let engine = request.engine;
    let profile = request.profile;
    let target = request.target;
    let cleanup_timeout_ms = request.cleanup_timeout_ms;
    if engine == "llvm_jit" || (engine == "aot" && target != "host" && target != "native") {
        selected_descriptors
            .iter()
            .map(|descriptor| FirstClassTestOutcome {
                test_id: selector.result_id(descriptor).into(),
                status: TestStatus::Unsupported,
                reason: None,
                harness_symbol: descriptor.harness_symbol.clone(),
                assertions: Vec::new(),
                attachments: Vec::new(),
                child_cases: Vec::new(),
                stdout: String::new(),
                stderr: String::new(),
                diagnostic_code: Some(if engine == "llvm_jit" {
                    "test.engine.llvm_jit_unavailable".into()
                } else {
                    "test.engine.target_unsupported".into()
                }),
            })
            .collect()
    } else if engine == "aot" {
        execute_aot_test_descriptors(
            source,
            selected_descriptors,
            request,
            suite_deadline,
            on_start,
        )
    } else {
        execute_mir_source_with_start(
            source,
            selector,
            &MirTestExecutionOptions {
                capabilities,
                environment,
                io_fixture: request.io_fixture,
                effects: request.effects,
                profile,
                seed: selector.shuffle_seed.unwrap_or(0),
                suite_deadline,
                cleanup_timeout: Duration::from_millis(cleanup_timeout_ms),
            },
            on_start,
        )
        .unwrap_or_else(|error| fail(format!("{}: {}", error.code, error.message)))
    }
}
