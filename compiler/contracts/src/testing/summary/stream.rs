//! 第一級テストのNDJSONから完了結果と試行を復元する。

use super::{decode, FirstClassRun, TestSeeds};
use crate::testing::{
    TestCaseResultV2, TestEventKind, TestEventV2, TestReportCountsV2, TestSelectionCountsV2,
    TestStatus, TEST_EVENT_V2_SCHEMA,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Discovery {
    selection: Option<TestSelectionCountsV2>,
}

#[derive(Deserialize)]
struct Finished {
    #[serde(flatten)]
    counts: TestReportCountsV2,
    seeds: Option<TestSeeds>,
}

pub(super) fn read(input: &str) -> Result<FirstClassRun, String> {
    let mut events = input
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str::<TestEventV2>(line)
                .map_err(|error| format!("test.summary.invalid_event: {}: {error}", index + 1))
        });
    let first = events
        .next()
        .ok_or_else(|| "test.summary.empty_input".to_string())??;
    if first.event != TestEventKind::RunDiscovered || first.sequence != 1 {
        return Err("test.summary.missing_run_discovered".into());
    }
    let discovery: Discovery = decode(first.payload.clone())?;
    let mut cases = BTreeMap::<String, Vec<TestCaseResultV2>>::new();
    let mut case_order = Vec::new();
    let mut finished = None;
    let mut sequence = first.sequence;
    for event in events {
        let event = event?;
        sequence += 1;
        if event.schema != TEST_EVENT_V2_SCHEMA
            || event.sequence != sequence
            || event.run_id != first.run_id
            || event.engine != first.engine
            || event.profile != first.profile
            || event.target != first.target
        {
            return Err(format!("test.summary.event_identity: {sequence}"));
        }
        if finished.is_some() {
            return Err("test.summary.event_after_run_finished".into());
        }
        match event.event {
            TestEventKind::RunDiscovered => {
                return Err("test.summary.duplicate_run_discovered".into())
            }
            TestEventKind::RunFinished => finished = Some(decode::<Finished>(event.payload)?),
            TestEventKind::TestFinished => {
                let test = test_finished(event)?;
                let attempts = cases.entry(test.test_id.clone()).or_insert_with(|| {
                    case_order.push(test.test_id.clone());
                    Vec::new()
                });
                if test.attempt > 0
                    && attempts
                        .iter()
                        .rev()
                        .find(|last| last.attempt > 0)
                        .is_some_and(|last| test.attempt <= last.attempt)
                {
                    return Err(format!("test.summary.attempt_order: {}", test.test_id));
                }
                attempts.push(test);
            }
            // 検査は test_finished にも含まれる。ここでは完了結果を正本とする。
            TestEventKind::TestQueued
            | TestEventKind::TestStarted
            | TestEventKind::AssertionRecorded => {}
        }
    }
    let finished = finished.ok_or_else(|| "test.summary.missing_run_finished".to_string())?;
    let mut previous_attempt_details = Vec::new();
    let tests = case_order
        .into_iter()
        .map(|id| {
            let (test, previous) =
                TestCaseResultV2::complete(cases.remove(&id).expect("観測済みのケース"));
            previous_attempt_details.extend(previous);
            test
        })
        .collect::<Vec<_>>();
    if TestReportCountsV2::from_cases(&tests) != finished.counts {
        return Err("test.summary.event_counts_mismatch".into());
    }
    Ok(FirstClassRun {
        run_id: first.run_id,
        engine: first.engine,
        profile: first.profile,
        target: first.target,
        outcomes: finished.counts,
        selection: discovery.selection,
        reproduction: None,
        seeds: finished.seeds,
        tests,
        previous_attempt_details: Some(previous_attempt_details),
    })
}

fn test_finished(event: TestEventV2) -> Result<TestCaseResultV2, String> {
    let mut payload = event.payload;
    let fields = payload
        .as_object_mut()
        .ok_or_else(|| "test.summary.invalid_test_finished".to_string())?;
    fields.insert("attempt".into(), event.attempt.into());
    let mut test: TestCaseResultV2 = decode(payload)?;
    if event.test_id.as_deref() != Some(test.test_id.as_str())
        || (event.attempt == 0 && !test.status.permits_zero_attempts())
        || (event.attempt > 0 && matches!(test.status, TestStatus::NotRun | TestStatus::Excluded))
    {
        return Err("test.summary.invalid_test_finished".into());
    }
    // 古いv2 writerでは子ケースのIDが test_id だけに入る。
    if test.case_id.is_none() && test.test_id.contains('#') {
        test.case_id = Some(test.test_id.clone());
    }
    Ok(test)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        summary::{read_test_run, TestRunData},
        TestFailurePhase, TestStatus,
    };
    use serde_json::{json, Value};

    #[test]
    fn stream_preserves_the_earlier_failure_on_a_flaky_case() {
        let id = "workspace::sample.reml::retry_case";
        let mut sequence = 0;
        let mut event =
            |kind: TestEventKind, test_id: Option<&str>, attempt: u32, payload: Value| {
                sequence += 1;
                json!({
                "schema": TEST_EVENT_V2_SCHEMA, "run_id": "retry", "sequence": sequence,
                "event": kind, "test_id": test_id, "attempt": attempt,
                "engine": "mir", "profile": "deterministic", "target": "host", "payload": payload
            })
            .to_string()
            };
        let events = [
            event(
                TestEventKind::RunDiscovered,
                None,
                0,
                json!({"selected": 1}),
            ),
            event(
                TestEventKind::TestFinished,
                Some(id),
                1,
                json!({
                    "test_id": id, "status": "failed", "failure_phase": "assertion",
                    "diagnostic_code": "testing.assertion_failed", "stdout": "", "stderr": "",
                    "attachments": [{
                        "name": "seed", "kind": "property", "media_type": "text/plain",
                        "sha256": crate::testing::stable_sha256("73"), "content": "73",
                        "metadata": {}
                    }]
                }),
            ),
            event(
                TestEventKind::TestFinished,
                Some(id),
                2,
                json!({
                    "test_id": id, "status": "passed", "stdout": "", "stderr": "",
                }),
            ),
            event(
                TestEventKind::RunFinished,
                None,
                0,
                json!({
                    "selected": 1, "passed": 0, "failed": 0, "skipped": 0, "flaky": 1,
                    "unsupported": 0, "infrastructure": 0
                }),
            ),
        ];
        let summary = read_test_run(&events.join("\n"), Some(0)).unwrap();
        assert_eq!(summary.counts.test_declarations, None);
        assert_eq!(summary.counts.selected_tests, Some(1));
        let TestRunData::FirstClass(run) = summary.run else {
            panic!("第一級テストの結果が必要");
        };
        assert_eq!(run.tests[0].status, TestStatus::Flaky);
        assert_eq!(run.tests[0].attempts.len(), 2);
        assert_eq!(
            run.tests[0].attempts[0].failure_phase,
            Some(TestFailurePhase::Assertion)
        );
        assert_eq!(
            run.tests[0].attempts[0].attachments[0].content.as_deref(),
            Some("73")
        );
        assert!(run.tests[0].attempts[1].attachments.is_empty());
        let previous = run.previous_attempt_details.unwrap();
        assert_eq!(
            previous[0].diagnostic_code.as_deref(),
            Some("testing.assertion_failed")
        );
        assert_eq!(previous[0].attachments[0].content.as_deref(), Some("73"));
        assert_eq!(
            read_test_run(&events[..3].join("\n"), Some(2)).unwrap_err(),
            "test.summary.missing_run_finished"
        );

        let mut interrupted = events;
        let mut completion: Value = serde_json::from_str(&interrupted[2]).unwrap();
        completion["attempt"] = json!(0);
        completion["payload"]["status"] = json!("not_run");
        completion["payload"]["reason"] = json!("suite_timeout");
        interrupted[2] = completion.to_string();
        let mut finished: Value = serde_json::from_str(&interrupted[3]).unwrap();
        finished["payload"]["flaky"] = json!(0);
        finished["payload"]["failed"] = json!(1);
        interrupted[3] = finished.to_string();
        let summary = read_test_run(&interrupted.join("\n"), Some(1)).unwrap();
        let TestRunData::FirstClass(run) = summary.run else {
            panic!("第一級テストの結果が必要");
        };
        let test = &run.tests[0];
        assert_eq!(test.status, TestStatus::Failed);
        assert_eq!(test.reason.as_deref(), Some("suite_timeout"));
        assert_eq!(test.attempt, 1);
        assert_eq!(test.attempts.len(), 1);
        assert_eq!(
            test.attempts[0].diagnostic_code.as_deref(),
            Some("testing.assertion_failed")
        );
        assert_eq!(
            test.attempts[0].attachments[0].content.as_deref(),
            Some("73")
        );
    }
}
