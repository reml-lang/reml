//! 第一級テストの完了結果をケース別に集約する。
use super::super::{test_failure_phase, FirstClassTestOutcome, TestCaseResultV2, TestStatus};
use std::collections::BTreeMap;

pub(super) fn collect(attempt_runs: &[Vec<FirstClassTestOutcome>]) -> Vec<TestCaseResultV2> {
    let mut cases = BTreeMap::<&str, Vec<TestCaseResultV2>>::new();
    let mut order = Vec::new();
    for (index, run) in attempt_runs.iter().enumerate() {
        for outcome in run {
            let id = outcome.test_id.as_str();
            let completions = cases.entry(id).or_insert_with(|| {
                order.push(id);
                Vec::new()
            });
            completions.push(TestCaseResultV2 {
                test_id: id.to_owned(),
                case_id: id.contains('#').then(|| id.to_owned()),
                status: outcome.status,
                attempt: if outcome.status.permits_zero_attempts() {
                    0
                } else {
                    index as u32 + 1
                },
                reason: outcome.reason.clone(),
                failure_phase: test_failure_phase(outcome),
                diagnostic_code: outcome.diagnostic_code.clone(),
                assertions: outcome.assertions.clone(),
                stdout: outcome.stdout.clone(),
                stderr: outcome.stderr.clone(),
                attempts: Vec::new(),
                attachments: outcome.attachments.clone(),
            });
        }
    }
    order
        .into_iter()
        .map(|id| TestCaseResultV2::complete(cases.remove(id).expect("観測済みのケース")).0)
        .collect()
}

pub(super) fn failed(tests: &[TestCaseResultV2]) -> bool {
    tests.iter().any(|test| {
        matches!(
            test.status,
            TestStatus::Failed
                | TestStatus::NotRun
                | TestStatus::Infrastructure
                | TestStatus::Unsupported
        ) || (test.attempt > 0 && test.reason.as_deref() == Some("suite_timeout"))
    })
}
