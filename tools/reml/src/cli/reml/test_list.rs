//! Validates, discovers, and selects tests statically without running their bodies.
mod output;
use super::{
    discover_source_with_effects, fail, select_tests, selection_counts, test_error,
    TestEffectOptions, TestSelector,
};

pub(super) fn run(
    inputs: &[String],
    selector: &TestSelector,
    report: &str,
    capabilities: &[String],
    effects: &TestEffectOptions,
) -> ! {
    if report == "junit" {
        fail("test.report.unsupported: junit is not a discovery format".into());
    }
    let errors = test_error::Context {
        report,
        inputs,
        test_id: selector.exact_id.as_deref(),
        compat_main: false,
    };
    let mut artifacts = Vec::new();
    for input in inputs {
        let artifact =
            discover_source_with_effects(std::path::Path::new(input), capabilities, effects)
                .unwrap_or_else(|error| errors.discovery(error));
        artifacts.push(artifact);
    }
    let selected = select_tests(&artifacts, selector)
        .unwrap_or_else(|code| errors.selection(code, selection_counts(&artifacts, selector)));
    let selected_ids = selected
        .iter()
        .map(|test| test.id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for artifact in &mut artifacts {
        artifact
            .tests
            .retain(|test| selected_ids.contains(test.id.as_str()));
    }
    output::emit(&artifacts, report);
    std::process::exit(0)
}
