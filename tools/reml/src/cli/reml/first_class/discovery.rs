//! Preserves discovery and source selection order and determines run identity after selection.
use super::super::{
    discover_source_with_effects, select_tests, selection_counts, stable_sha256, test_error,
    FirstClassRunRequest, FirstClassTestOutcome, TestSelector,
};
use reml_contracts::testing::summary::TestRunErrorStage;
use reml_contracts::testing::{TestDescriptor, TestSelectionCountsV2};
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct Selection {
    pub(super) selected: Vec<TestDescriptor>,
    pub(super) counts: TestSelectionCountsV2,
    pub(super) excluded: Vec<FirstClassTestOutcome>,
}

pub(super) fn select(inputs: &[String], request: &FirstClassRunRequest<'_>) -> Selection {
    let selector = request.selector;
    let errors = test_error::Context {
        report: request.report,
        inputs,
        test_id: selector.exact_id.as_deref(),
        compat_main: false,
    };
    if inputs.len() != 1 {
        errors.abort(
            TestRunErrorStage::Selection,
            "test.selection.ambiguous",
            "first-class execution currently requires one source",
        );
    }
    let artifact = discover_source_with_effects(
        std::path::Path::new(&inputs[0]),
        request.capabilities,
        request.effects,
    )
    .unwrap_or_else(|error| errors.discovery(error));
    let counts = selection_counts(std::slice::from_ref(&artifact), selector);
    let selected = match select_tests(std::slice::from_ref(&artifact), selector) {
        Ok(selected) => selected,
        Err(code) => errors.selection(code, counts),
    };
    let selected_ids = selected
        .iter()
        .map(|test| &test.id)
        .collect::<BTreeSet<_>>();
    let mut excluded = artifact
        .tests
        .iter()
        .filter(|test| !selected_ids.contains(&test.id))
        .map(|test| FirstClassTestOutcome::excluded(test, selector.exclusion_reason(test)))
        .collect::<Vec<_>>();
    excluded.sort_by(|left, right| left.test_id.cmp(&right.test_id));
    Selection {
        selected,
        counts,
        excluded,
    }
}

pub(super) fn run_id(inputs: &[String], selector: &TestSelector) -> String {
    format!(
        "run-{}",
        &stable_sha256(
            format!(
                "{}:{:?}:{:?}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
                inputs,
                selector.exact_id
            )
            .as_bytes()
        )[..24]
    )
}
