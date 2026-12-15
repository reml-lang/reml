use crate::*;

fn before_observe_trace(node: NodeId, operation: &str, input_offset: usize, depth: usize) {
    ACTIVE_OBSERVATION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(observer) = active.as_mut().filter(|observer| observer.config.trace) else {
            return;
        };
        if observer.trace.len() >= observer.config.max_trace_events {
            observer.dropped_trace_events = observer.dropped_trace_events.saturating_add(1);
            return;
        }
        observer.trace.push(PlanTraceEvent {
            sequence: observer.trace.len() as u64,
            node,
            operation: operation.into(),
            input_offset,
            depth,
        });
    });
}

fn before_observe_rule_timing(name: &str, elapsed_nanos: u128) {
    ACTIVE_OBSERVATION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(observer) = active
            .as_mut()
            .filter(|observer| observer.config.rule_timing)
        else {
            return;
        };
        let timing = observer.rule_timings.entry(name.into()).or_default();
        timing.calls = timing.calls.saturating_add(1);
        timing.total_nanos = timing.total_nanos.saturating_add(elapsed_nanos);
        timing.max_nanos = timing.max_nanos.max(elapsed_nanos);
    });
}

fn collector(
    trace: bool,
    timing: bool,
    limit: usize,
    dropped: u64,
    prior_calls: u64,
    prior_total: u128,
    prior_max: u128,
) -> ObservationCollector {
    ObservationCollector {
        config: ObservationConfig {
            trace,
            rule_timing: timing,
            max_trace_events: limit,
        },
        trace: vec![PlanTraceEvent {
            sequence: 9,
            node: NodeId(3),
            operation: "prior".into(),
            input_offset: 2,
            depth: 1,
        }],
        dropped_trace_events: dropped,
        rule_timings: BTreeMap::from([(
            "既存".into(),
            RuleTiming {
                calls: prior_calls,
                total_nanos: prior_total,
                max_nanos: prior_max,
            },
        )]),
    }
}
type Snapshot = (
    ObservationConfig,
    Vec<PlanTraceEvent>,
    u64,
    BTreeMap<String, RuleTiming>,
);
fn run_trial(initial: Option<ObservationCollector>, legacy: bool) -> Option<Snapshot> {
    let previous = ACTIVE_OBSERVATION.with(|cell| cell.replace(initial));
    for (node, operation, offset, depth) in [
        (NodeId(0), "literal", 0, 0),
        (NodeId(u32::MAX), "owned🌸", usize::MAX, usize::MAX),
        (NodeId(1), "", 3, 2),
    ] {
        if legacy {
            before_observe_trace(node, operation, offset, depth)
        } else {
            observe_trace(node, operation, offset, depth)
        }
    }
    for (name, elapsed) in [("既存", 0), ("新規", 7), ("既存", u128::MAX), ("新規", 9)] {
        if legacy {
            before_observe_rule_timing(name, elapsed)
        } else {
            observe_rule_timing(name, elapsed)
        }
    }
    ACTIVE_OBSERVATION
        .with(|cell| cell.replace(previous))
        .map(|collector| {
            (
                collector.config,
                collector.trace,
                collector.dropped_trace_events,
                collector.rule_timings,
            )
        })
}
#[test]
fn observation_collector_local_updates_tls_flags_limits_and_saturation_match_original() {
    assert_eq!(run_trial(None, false), run_trial(None, true));
    for trace in [false, true] {
        for timing in [false, true] {
            for limit in [0, 1, 2, usize::MAX] {
                for dropped in [0, u64::MAX] {
                    for prior_calls in [0, u64::MAX] {
                        for prior_total in [0, u128::MAX] {
                            for prior_max in [0, u128::MAX] {
                                assert_eq!(
                                    run_trial(
                                        Some(collector(
                                            trace,
                                            timing,
                                            limit,
                                            dropped,
                                            prior_calls,
                                            prior_total,
                                            prior_max
                                        )),
                                        false
                                    ),
                                    run_trial(
                                        Some(collector(
                                            trace,
                                            timing,
                                            limit,
                                            dropped,
                                            prior_calls,
                                            prior_total,
                                            prior_max
                                        )),
                                        true
                                    )
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn observation_real_event_sequence_dropped_count_timing_saturation_and_tls_restore_are_reached() {
    let previous =
        ACTIVE_OBSERVATION.with(|cell| cell.replace(Some(collector(false, false, 0, 42, 0, 0, 0))));
    let current = run_trial(
        Some(collector(true, true, 2, 0, u64::MAX, u128::MAX, 0)),
        false,
    );
    assert_eq!(
        current,
        run_trial(
            Some(collector(true, true, 2, 0, u64::MAX, u128::MAX, 0)),
            true
        )
    );
    let (_, trace, dropped, timings) = current.unwrap();
    assert_eq!(trace.len(), 2);
    assert_eq!(trace[0].sequence, 9);
    assert_eq!(trace[1].sequence, 1);
    assert_eq!(trace[1].operation, "literal");
    assert_eq!(dropped, 2);
    assert_eq!(timings["既存"].calls, u64::MAX);
    assert_eq!(timings["既存"].total_nanos, u128::MAX);
    assert_eq!(timings["既存"].max_nanos, u128::MAX);
    assert_eq!(timings["新規"].calls, 2);
    assert_eq!(timings["新規"].total_nanos, 16);
    assert_eq!(timings["新規"].max_nanos, 9);
    let prior = ACTIVE_OBSERVATION
        .with(|cell| cell.replace(previous))
        .unwrap();
    assert_eq!(prior.dropped_trace_events, 42);
    assert!(!prior.config.trace);
    assert!(!prior.config.rule_timing);
    let old =
        ACTIVE_OBSERVATION.with(|cell| cell.replace(Some(collector(true, true, 5, 0, 0, 0, 0))));
    let child = std::thread::spawn(|| {
        assert!(ACTIVE_OBSERVATION.with(|cell| cell.borrow().is_none()));
        observe_trace(NodeId(0), "child", 0, 0);
        observe_rule_timing("child", 4);
        assert!(ACTIVE_OBSERVATION.with(|cell| cell.borrow().is_none()));
    });
    child.join().unwrap();
    let parent = ACTIVE_OBSERVATION.with(|cell| cell.replace(old)).unwrap();
    assert_eq!(parent.trace.len(), 1);
    assert_eq!(parent.rule_timings.len(), 1);
}
