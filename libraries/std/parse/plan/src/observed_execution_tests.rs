use crate::*;
use std::time::Instant;

fn before_observe_execution(
    plan: &ParserPlan,
    verify_limits: &VerifyLimits,
    config: ObservationConfig,
    run: impl FnOnce() -> PlanEnvelope,
) -> Result<ObservedExecution, serde_json::Error> {
    let plan_bytes = canonical_plan_bytes(plan)?;
    let plan_dump = String::from_utf8(plan_bytes.clone()).expect("canonical JSON is UTF-8");
    let plan_identity = plan_cache_identity(plan)?;
    let validation = verify(plan, verify_limits).err();
    let previous = ACTIVE_OBSERVATION.with(|active| {
        active.replace(Some(ObservationCollector {
            config,
            trace: Vec::new(),
            dropped_trace_events: 0,
            rule_timings: BTreeMap::new(),
        }))
    });
    let started = Instant::now();
    let execution = run();
    let elapsed_nanos = started.elapsed().as_nanos();
    observe_rule_timing("<root>", elapsed_nanos);
    let collector = ACTIVE_OBSERVATION.with(|active| {
        let collector = active.replace(previous);
        collector.expect("observation collector remains installed during execution")
    });
    let retained_allocations = retained_allocation_estimate(&execution);
    Ok(ObservedExecution {
        schema: OBSERVATION_SCHEMA.into(),
        plan_valid: validation.is_none(),
        validation_code: validation.map(|diagnostic| diagnostic.code.into_owned()),
        plan_identity,
        plan_serialized_bytes: plan_bytes.len(),
        plan_dump,
        elapsed_nanos,
        execution,
        trace: collector.trace,
        dropped_trace_events: collector.dropped_trace_events,
        rule_timings: collector.rule_timings,
        retained_allocations,
        limits: BTreeMap::new(),
    })
}

fn before_execute_observed<H: CallbackHost>(
    plan: &ParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    config: ObservationConfig,
    host: &mut H,
) -> Result<ObservedExecution, serde_json::Error> {
    before_observe_execution(plan, verify_limits, config, || {
        execute(plan, input, verify_limits, execution_limits, host)
    })
}

fn before_execute_bytes_observed<H: CallbackHost>(
    plan: &ParserPlan,
    input: &[u8],
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    config: ObservationConfig,
    host: &mut H,
) -> Result<ObservedExecution, serde_json::Error> {
    before_observe_execution(plan, verify_limits, config, || {
        execute_bytes(plan, input, verify_limits, execution_limits, host)
    })
}

#[derive(Default)]
struct Host {
    calls: Vec<(CallbackRef, PlanValue)>,
    fail: bool,
}
impl CallbackHost for Host {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        self.calls.push((callback.clone(), value));
        if self.fail {
            Err(CallbackError {
                code: "fixture.reject".into(),
                message: "callback拒否".into(),
            })
        } else {
            Ok(PlanValue::Bool(true))
        }
    }
}
fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes,
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: BTreeMap::from([("fixture".into(), "観測".into())]),
    }
}
fn normalized(mut value: ObservedExecution) -> ObservedExecution {
    value.elapsed_nanos = 0;
    for timing in value.rule_timings.values_mut() {
        timing.total_nanos = 0;
        timing.max_nanos = 0;
    }
    value
}
fn prior() -> ObservationCollector {
    ObservationCollector {
        config: ObservationConfig {
            trace: true,
            rule_timing: true,
            max_trace_events: 3,
        },
        trace: vec![],
        dropped_trace_events: 42,
        rule_timings: BTreeMap::from([(
            "prior".into(),
            RuleTiming {
                calls: 7,
                total_nanos: 9,
                max_nanos: 9,
            },
        )]),
    }
}
fn run(
    plan: &ParserPlan,
    input: &str,
    bytes: bool,
    fail: bool,
    config: ObservationConfig,
    limits_kind: u8,
    legacy: bool,
) -> (ObservedExecution, Vec<(CallbackRef, PlanValue)>, u64) {
    let previous = ACTIVE_OBSERVATION.with(|cell| cell.replace(Some(prior())));
    let mut verify_limits = VerifyLimits::default();
    if limits_kind == 1 {
        verify_limits.max_nodes = 0;
    }
    let mut execution_limits = ExecutionLimits::default();
    if limits_kind == 2 {
        execution_limits.max_steps = 0;
    }
    let mut host = Host {
        fail,
        ..Host::default()
    };
    let value = match (bytes, legacy) {
        (false, true) => before_execute_observed(
            plan,
            input,
            &verify_limits,
            &execution_limits,
            config,
            &mut host,
        ),
        (false, false) => execute_observed(
            plan,
            input,
            &verify_limits,
            &execution_limits,
            config,
            &mut host,
        ),
        (true, true) => before_execute_bytes_observed(
            plan,
            input.as_bytes(),
            &verify_limits,
            &execution_limits,
            config,
            &mut host,
        ),
        (true, false) => execute_bytes_observed(
            plan,
            input.as_bytes(),
            &verify_limits,
            &execution_limits,
            config,
            &mut host,
        ),
    }
    .unwrap();
    let restored = ACTIVE_OBSERVATION
        .with(|cell| cell.replace(previous))
        .unwrap();
    assert_eq!(restored.dropped_trace_events, 42);
    assert_eq!(restored.rule_timings["prior"].calls, 7);
    assert!(restored.trace.is_empty());
    (normalized(value), host.calls, restored.dropped_trace_events)
}
#[test]
fn observed_metadata_execution_tls_trace_timing_values_and_limits_match_original() {
    let callback = CallbackRef::Named {
        symbol: "fixture".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let mut invalid_version = plan(vec![PlanNode::Value {
        value: PlanValue::Unit,
    }]);
    invalid_version.version = 99;
    let mut invalid_root = plan(vec![PlanNode::Value {
        value: PlanValue::Unit,
    }]);
    invalid_root.root = NodeId(u32::MAX);
    let plans = [
        plan(vec![PlanNode::Literal { text: "雪".into() }]),
        plan(vec![PlanNode::Value {
            value: PlanValue::Text("共有".into()),
        }]),
        plan(vec![
            PlanNode::Map {
                child: NodeId(1),
                callback,
            },
            PlanNode::Item,
        ]),
        plan(vec![
            PlanNode::RecoverDefault {
                child: NodeId(1),
                until: NodeId(2),
                value: PlanValue::Unit,
                context: vec!["recovery".into()],
                strategy: RecoveryStrategy::Delete,
            },
            PlanNode::Literal { text: "x".into() },
            PlanNode::Eof,
        ]),
        plan(vec![
            PlanNode::Repeat {
                child: NodeId(1),
                min: 0,
                max: Some(2),
                discard: false,
            },
            PlanNode::Literal { text: "雪".into() },
        ]),
        plan(vec![PlanNode::ByteLiteral { byte: b'a' }]),
        plan(vec![PlanNode::Unknown]),
        invalid_version,
        invalid_root,
    ];
    for plan in plans {
        for input in ["", "a", "雪", "雪a", "\n", "雪雪"] {
            for bytes in [false, true] {
                for fail in [false, true] {
                    for trace in [false, true] {
                        for timing in [false, true] {
                            for limit in [0, 2] {
                                for limits_kind in 0..3 {
                                    let config = ObservationConfig {
                                        trace,
                                        rule_timing: timing,
                                        max_trace_events: limit,
                                    };
                                    assert_eq!(
                                        run(
                                            &plan,
                                            input,
                                            bytes,
                                            fail,
                                            config.clone(),
                                            limits_kind,
                                            false
                                        ),
                                        run(&plan, input, bytes, fail, config, limits_kind, true)
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn observed_real_dump_identity_validation_callback_and_reentrant_collectors_are_reached() {
    let plan = plan(vec![
        PlanNode::Map {
            child: NodeId(1),
            callback: CallbackRef::Named {
                symbol: "fixture".into(),
                input: ValueKind::Char,
                output: ValueKind::Bool,
            },
        },
        PlanNode::Item,
    ]);
    let config = ObservationConfig {
        trace: true,
        rule_timing: true,
        max_trace_events: 1,
    };
    let (current, calls, _) = run(&plan, "雪", false, false, config.clone(), 0, false);
    assert_eq!(current.plan_identity, plan_cache_identity(&plan).unwrap());
    assert_eq!(
        current.plan_dump,
        String::from_utf8(canonical_plan_bytes(&plan).unwrap()).unwrap()
    );
    assert_eq!(current.plan_serialized_bytes, current.plan_dump.len());
    assert!(current.plan_valid);
    assert_eq!(current.execution.status, PlanStatus::Success);
    assert_eq!(calls.len(), 1);
    assert_eq!(current.execution.offset, 3);
    assert_eq!(current.trace.len(), 1);
    assert_eq!(current.dropped_trace_events, 1);
    assert_eq!(current.rule_timings["<root>"].calls, 1);
    let (failed, _, _) = run(&plan, "雪", false, true, config.clone(), 0, false);
    assert_eq!(failed.execution.status, PlanStatus::CallbackFailure);
    let (invalid, _, _) = run(&plan, "雪", false, false, config.clone(), 1, false);
    assert!(!invalid.plan_valid);
    assert!(invalid.validation_code.is_some());
    assert_eq!(invalid.execution.status, PlanStatus::VerificationFailure);
    let mut results = Vec::new();
    for legacy in [false, true] {
        let old = ACTIVE_OBSERVATION.with(|cell| cell.replace(Some(prior())));
        let invoke = || {
            observe_trace(NodeId(0), "outer-before", 0, 0);
            let child_run = || {
                observe_trace(NodeId(1), "child", 1, 1);
                PlanEnvelope::verification_failure("fixture")
            };
            let nested = if legacy {
                before_observe_execution(
                    &plan,
                    &VerifyLimits::default(),
                    ObservationConfig {
                        trace: true,
                        rule_timing: true,
                        max_trace_events: 5,
                    },
                    child_run,
                )
            } else {
                super::observe_execution(
                    &plan,
                    &VerifyLimits::default(),
                    ObservationConfig {
                        trace: true,
                        rule_timing: true,
                        max_trace_events: 5,
                    },
                    child_run,
                )
            }
            .unwrap();
            assert_eq!(nested.trace.len(), 1);
            assert_eq!(nested.trace[0].operation, "child");
            observe_trace(NodeId(0), "outer-after", 2, 0);
            PlanEnvelope::verification_failure("outer")
        };
        let result = if legacy {
            before_observe_execution(
                &plan,
                &VerifyLimits::default(),
                ObservationConfig {
                    trace: true,
                    rule_timing: true,
                    max_trace_events: 5,
                },
                invoke,
            )
        } else {
            super::observe_execution(
                &plan,
                &VerifyLimits::default(),
                ObservationConfig {
                    trace: true,
                    rule_timing: true,
                    max_trace_events: 5,
                },
                invoke,
            )
        }
        .unwrap();
        assert_eq!(result.trace.len(), 2);
        assert_eq!(result.trace[0].operation, "outer-before");
        assert_eq!(result.trace[1].operation, "outer-after");
        assert_eq!(result.rule_timings["<root>"].calls, 1);
        results.push(normalized(result));
        let restored = ACTIVE_OBSERVATION.with(|cell| cell.replace(old)).unwrap();
        assert_eq!(restored.dropped_trace_events, 42);
    }
    assert_eq!(results[0], results[1]);
}
#[test]
fn observed_panic_keeps_installed_collector_without_adding_raii_restore_as_original() {
    let plan = plan(vec![PlanNode::Value {
        value: PlanValue::Unit,
    }]);
    let mut results = Vec::new();
    for legacy in [false, true] {
        let old = ACTIVE_OBSERVATION.with(|cell| cell.replace(Some(prior())));
        let outcome = std::panic::catch_unwind(|| {
            let run = || -> PlanEnvelope {
                observe_trace(NodeId(1), "before-panic", 2, 1);
                panic!("fixture.observed.panic")
            };
            let config = ObservationConfig {
                trace: true,
                rule_timing: true,
                max_trace_events: 5,
            };
            if legacy {
                before_observe_execution(&plan, &VerifyLimits::default(), config, run)
            } else {
                super::observe_execution(&plan, &VerifyLimits::default(), config, run)
            }
        });
        let payload = outcome.expect_err("panic復元の新保証を追加しない");
        assert_eq!(
            payload.downcast_ref::<&str>(),
            Some(&"fixture.observed.panic")
        );
        let installed = ACTIVE_OBSERVATION.with(|cell| cell.replace(old)).unwrap();
        assert_eq!(installed.dropped_trace_events, 0);
        assert_eq!(installed.trace.len(), 1);
        assert!(installed.rule_timings.is_empty());
        results.push(installed.trace);
    }
    assert_eq!(results[0], results[1]);
}
