//! Preserves the order of first-class tests and the lifetimes of attempts and reports.
mod attempt;
mod discovery;
mod events;
mod report;
mod results;
use super::test_command::snapshot::Proposal;
use super::{persist_last_test_report, FirstClassRunRequest, FirstClassTestOutcome};
use reml_contracts::testing::TestStatus;
use std::time::{Duration, Instant};

pub(super) fn run(
    inputs: &[String],
    request: &FirstClassRunRequest<'_>,
    snapshot: Option<&Proposal>,
) -> i32 {
    let discovery::Selection {
        selected,
        counts,
        excluded,
    } = discovery::select(inputs, request);
    let mut snapshot_environment = None;
    let capture = match snapshot {
        Some(proposal) => {
            let environment = snapshot_environment.insert(request.environment.clone());
            match proposal.start(environment) {
                Ok(capture) => Some(capture),
                Err(error) => {
                    eprintln!("{error}");
                    return 2;
                }
            }
        }
        None => None,
    };
    let execution = FirstClassRunRequest {
        environment: snapshot_environment.as_ref().unwrap_or(request.environment),
        ..*request
    };
    let run_id = discovery::run_id(inputs, request.selector);
    let mut stream = events::Stream::new(
        request.report,
        &run_id,
        request.engine,
        request.profile,
        request.target,
    );
    stream.discovered(&selected, &counts, request.selector);
    let skipped = match selected.as_slice() {
        [test] => request.selector.skip_reason(test).map(|reason| {
            let mut outcome = FirstClassTestOutcome::skipped(test, reason);
            outcome.test_id = request.selector.result_id(test).into();
            outcome
        }),
        _ => None,
    };
    let mut attempt_runs = if let Some(skipped) = skipped {
        let run = vec![skipped];
        stream.completed(&run, 1);
        vec![run]
    } else {
        execute_attempts(inputs, &selected, &execution, &mut stream)
    };
    stream.completed(&excluded, 0);
    attempt_runs.push(excluded);
    let tests = results::collect(&attempt_runs);
    let failed = results::failed(&tests);
    let report_v2 = report::build(&run_id, tests, counts, selected.first(), request);
    persist_last_test_report(std::path::Path::new(&inputs[0]), &report_v2);
    report::output::emit(request.report, &report_v2, &mut stream);
    if let (Some(proposal), Some(capture)) = (snapshot, capture) {
        if let Err(error) = proposal.finish(capture.path(), request.engine, &report_v2) {
            eprintln!("{error}");
            return 2;
        }
    }
    i32::from(failed)
}

fn execute_attempts(
    inputs: &[String],
    selected: &[reml_contracts::testing::TestDescriptor],
    request: &FirstClassRunRequest<'_>,
    stream: &mut events::Stream<'_>,
) -> Vec<Vec<FirstClassTestOutcome>> {
    let mut attempt_runs = Vec::new();
    let suite_deadline = request
        .suite_timeout_ms
        .and_then(|timeout| Instant::now().checked_add(Duration::from_millis(timeout)));
    for attempt_index in 0..=request.retry {
        let attempt = attempt_index + 1;
        let run = attempt::execute(
            std::path::Path::new(&inputs[0]),
            selected,
            request,
            suite_deadline,
            &mut |id| stream.started(id, attempt),
        );
        let suite_expired = run.iter().any(|outcome| {
            outcome.status == TestStatus::NotRun
                && outcome.reason.as_deref() == Some("suite_timeout")
        });
        let run = run
            .into_iter()
            .flat_map(|mut outcome| {
                let cases = std::mem::take(&mut outcome.child_cases);
                std::iter::once(outcome).chain(cases)
            })
            .collect::<Vec<_>>();
        stream.completed(&run, attempt);
        attempt_runs.push(run);
        if suite_expired {
            break;
        }
    }
    attempt_runs
}
