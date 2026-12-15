//! Preserve the single failure-phase precedence and complete termination projection.
use super::super::{ExecutionTerminationKind, FirstClassTestOutcome, TestStatus};
use reml_contracts::testing::TestFailurePhase;

pub(in super::super) fn test_failure_phase(
    outcome: &FirstClassTestOutcome,
) -> Option<TestFailurePhase> {
    if outcome.status == TestStatus::Infrastructure {
        return Some(TestFailurePhase::Infrastructure);
    }
    if outcome.status != TestStatus::Failed {
        return None;
    }
    if outcome.assertions.iter().any(|assertion| !assertion.passed) {
        return Some(TestFailurePhase::Assertion);
    }
    if outcome
        .attachments
        .iter()
        .any(|attachment| attachment.kind == "snapshot")
    {
        return Some(TestFailurePhase::Artifact);
    }
    match outcome.diagnostic_code.as_deref() {
        Some(code)
            if code.contains("frontend_failed")
                || code.contains("backend_failed")
                || code.contains("llvm_object_failed") =>
        {
            Some(TestFailurePhase::Compile)
        }
        Some(code) if code.contains("link_failed") => Some(TestFailurePhase::Artifact),
        Some("testing.assertion_failed") => Some(TestFailurePhase::Assertion),
        Some("test.execution.capability_denied") => Some(TestFailurePhase::Setup),
        Some("test.execution.resource_leak") | Some("test.execution.cleanup_timeout") => {
            Some(TestFailurePhase::Teardown)
        }
        _ => Some(TestFailurePhase::Execute),
    }
}

pub(in super::super) fn test_report_termination(
    termination: ExecutionTerminationKind,
) -> &'static str {
    match termination {
        ExecutionTerminationKind::Exited => "exited",
        ExecutionTerminationKind::Signaled => "signaled",
        ExecutionTerminationKind::TimedOut => "timed_out",
        ExecutionTerminationKind::Rejected => "rejected",
        ExecutionTerminationKind::InternalFailure => "internal_failure",
    }
}
