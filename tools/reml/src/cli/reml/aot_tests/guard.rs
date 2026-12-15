//! Checks the suite deadline before capabilities for each descriptor.
use super::super::{FirstClassTestOutcome, TestStatus};
use reml_contracts::testing::TestDescriptor;
use std::time::Instant;

pub(super) fn check(
    descriptor: &TestDescriptor,
    result_id: &str,
    capabilities: &[String],
    suite_deadline: Option<Instant>,
) -> Option<FirstClassTestOutcome> {
    if suite_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Some(FirstClassTestOutcome::suite_expired(descriptor, result_id));
    }
    let missing_capability = descriptor
        .capabilities
        .iter()
        .find(|required| !capabilities.iter().any(|granted| granted == &required.id));
    if missing_capability.is_some() {
        return Some(FirstClassTestOutcome {
            test_id: result_id.into(),
            status: TestStatus::Failed,
            reason: None,
            harness_symbol: descriptor.harness_symbol.clone(),
            assertions: Vec::new(),
            attachments: Vec::new(),
            child_cases: Vec::new(),
            stdout: String::new(),
            stderr: String::new(),
            diagnostic_code: Some("test.execution.capability_denied".into()),
        });
    }
    None
}
