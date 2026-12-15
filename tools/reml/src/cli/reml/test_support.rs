//! Narrow pure projections and event/report ownership shared by the test command.
mod artifacts;
mod assertions;
mod classification;
mod diagnostic;
mod event;
mod report;
mod timeout;

pub(super) use artifacts::sha256_file_optional;
pub(super) use assertions::read_test_assertions;
pub(super) use classification::{test_failure_phase, test_report_termination};
pub(super) use diagnostic::test_report_diagnostic;
pub(super) use event::{emit_test_event, Identity as TestEventIdentity};
pub(super) use report::{
    test_case_report, Execution as CaseExecution, Identity as CaseIdentity, Phases as CasePhases,
};
pub(super) use timeout::test_timeout_millis;
