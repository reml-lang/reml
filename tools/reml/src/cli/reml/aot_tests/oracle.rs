//! Selects an exact descriptor ID for the MIR oracle and evaluates the input once under matching conditions.
use super::super::{
    execute_mir_source_with_start, fail, FirstClassTestOutcome, MirTestExecutionOptions,
    TestSelector,
};
use std::path::Path;

pub(super) fn execute(
    source: &Path,
    result_id: &str,
    options: &MirTestExecutionOptions<'_>,
    on_start: &mut dyn FnMut(&str),
) -> FirstClassTestOutcome {
    let oracle_selector = TestSelector {
        exact_id: Some(result_id.into()),
        include_ignored: true,
        ..TestSelector::default()
    };
    execute_mir_source_with_start(source, &oracle_selector, options, on_start)
        .unwrap_or_else(|error| fail(format!("{}: {}", error.code, error.message)))
        .into_iter()
        .next()
        .unwrap_or_else(|| fail("test.harness.missing: AOT oracle result missing".into()))
}
