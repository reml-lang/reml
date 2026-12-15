//! Owns streaming output identity and its monotonically increasing sequence.
use super::super::{
    emit_test_event, test_failure_phase, FirstClassTestOutcome, TestEventIdentity, TestEventKind,
    TestReportCountsV2, TestReportV2, TestSelector,
};
use reml_contracts::testing::{summary::TestSeeds, TestDescriptor, TestSelectionCountsV2};

pub(super) struct Stream<'a> {
    enabled: bool,
    identity: TestEventIdentity<'a>,
    sequence: u64,
}

impl<'a> Stream<'a> {
    pub(super) fn new(
        report: &str,
        run_id: &'a str,
        engine: &'a str,
        profile: &'a str,
        target: &'a str,
    ) -> Self {
        Self {
            enabled: report == "ndjson",
            identity: TestEventIdentity {
                run_id,
                engine,
                profile,
                target,
            },
            sequence: 0u64,
        }
    }

    pub(super) fn discovered(
        &mut self,
        selected_descriptors: &[TestDescriptor],
        selection: &TestSelectionCountsV2,
        selector: &TestSelector,
    ) {
        if !self.enabled {
            return;
        }
        self.emit(
            TestEventKind::RunDiscovered,
            None,
            0,
            serde_json::json!({"selected": selected_descriptors.len(), "selection": selection}),
        );
        for descriptor in selected_descriptors {
            self.emit(
                TestEventKind::TestQueued,
                Some(selector.result_id(descriptor).into()),
                1,
                serde_json::json!({}),
            );
        }
    }

    pub(super) fn started(&mut self, id: &str, attempt: u32) {
        if self.enabled {
            self.emit(
                TestEventKind::TestStarted,
                Some(id.to_owned()),
                attempt,
                serde_json::json!({}),
            );
        }
    }

    pub(super) fn completed(&mut self, run: &[FirstClassTestOutcome], attempt: u32) {
        if !self.enabled {
            return;
        }
        for outcome in run {
            let attempt = if outcome.status.permits_zero_attempts() {
                0
            } else {
                attempt
            };
            for assertion in &outcome.assertions {
                self.emit(
                    TestEventKind::AssertionRecorded,
                    Some(outcome.test_id.clone()),
                    attempt,
                    serde_json::to_value(assertion).expect("serialize streaming assertion event"),
                );
            }
            let mut payload =
                serde_json::to_value(outcome).expect("serialize streaming test outcome");
            if let Some(phase) = test_failure_phase(outcome) {
                payload["failure_phase"] = serde_json::json!(phase);
            }
            self.emit(
                TestEventKind::TestFinished,
                Some(outcome.test_id.clone()),
                attempt,
                payload,
            );
        }
    }

    pub(in super::super) fn finished(&mut self, report: &TestReportV2) {
        #[derive(serde::Serialize)]
        struct Finished<'a> {
            #[serde(flatten)]
            counts: &'a TestReportCountsV2,
            seeds: TestSeeds,
        }

        self.emit(
            TestEventKind::RunFinished,
            None,
            0,
            serde_json::to_value(Finished {
                counts: &report.counts,
                seeds: TestSeeds {
                    seed: report.reproduction.seed,
                    schedule_seed: report.reproduction.schedule_seed,
                },
            })
            .expect("serialize test counts and seeds"),
        );
    }

    fn emit(
        &mut self,
        event: TestEventKind,
        test_id: Option<String>,
        attempt: u32,
        payload: serde_json::Value,
    ) {
        emit_test_event(
            &self.identity,
            &mut self.sequence,
            event,
            test_id,
            attempt,
            payload,
        );
    }
}
