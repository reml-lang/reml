use crate::*;

fn before_rule_ref<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    rule: &RuleId,
    start: usize,
    depth: usize,
) -> Reply {
    let Some(rule_plan) = evaluator.rule_plan else {
        return evaluator.resource("parse.plan.rule_context_required", start);
    };
    let Some(definition) = rule_plan
        .rules
        .iter()
        .find(|candidate| candidate.id == *rule)
    else {
        return evaluator.resource("parse.plan.rule_reference_missing", start);
    };
    let root = definition.root.expect("rule plan verified");
    let callback = definition.callback.clone();
    let name = definition.name.clone();
    let started = evaluator.observation_active.then(Instant::now);
    let mut reply = evaluator.eval(root, start, depth + 1);
    if let Some(started) = started {
        observe_rule_timing(&name, started.elapsed().as_nanos());
    }
    if let Some(callback) = callback {
        if let Some(value) = reply.value.take() {
            evaluator.metrics.callback_count = evaluator.metrics.callback_count.saturating_add(1);
            match evaluator.host.invoke(&callback, value) {
                Ok(value) => {
                    let expected = match callback {
                        CallbackRef::Named { output, .. }
                        | CallbackRef::OpaqueClosure { output, .. } => output,
                    };
                    if expected != ValueKind::Any && expected != value.kind() {
                        reply.callback_failed = true;
                        reply.diagnostics.push(PlanDiagnostic {
                            code: "parse.plan.callback_output_type_mismatch".into(),
                            message: None,
                            severity: DiagnosticSeverity::Error,
                            cause: DiagnosticCause::Callback,
                            unexpected: None,
                            expected: SmallVec::new(),
                            context: SmallVec::from_buf([format!("rule:{name}").into()]),
                            secondary_spans: Vec::new(),
                            primary_span: Some(ByteSpan {
                                start: evaluator.input.byte_offset(start),
                                end: evaluator.input.byte_offset(reply.offset),
                            }),
                            action: None,
                            stage: Some("callback".into()),
                            notes: Vec::new(),
                            extensions: BTreeMap::new(),
                            fix: None,
                        });
                    } else {
                        reply.value = Some(value);
                    }
                }
                Err(error) => {
                    reply.callback_failed = true;
                    reply.diagnostics.push(PlanDiagnostic {
                        code: Cow::Owned(error.code),
                        message: Some(error.message),
                        severity: DiagnosticSeverity::Error,
                        cause: DiagnosticCause::Callback,
                        unexpected: None,
                        expected: SmallVec::new(),
                        context: SmallVec::from_buf([format!("rule:{name}").into()]),
                        secondary_spans: Vec::new(),
                        primary_span: Some(ByteSpan {
                            start: evaluator.input.byte_offset(start),
                            end: evaluator.input.byte_offset(reply.offset),
                        }),
                        action: None,
                        stage: Some("callback".into()),
                        notes: Vec::new(),
                        extensions: BTreeMap::new(),
                        fix: None,
                    });
                }
            }
        }
    }
    reply
}

#[derive(Default)]
struct Host {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
}

impl CallbackHost for Host {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        self.calls.push((callback.clone(), value.clone()));
        match self.outcome {
            0 => Ok(PlanValue::Int(42)),
            1 => Ok(PlanValue::Bool(true)),
            _ => Err(CallbackError {
                code: "fixture.callback".into(),
                message: "拒否".into(),
            }),
        }
    }
}

fn projection(reply: Reply, evaluator: &Evaluator<'_, Host>) -> serde_json::Value {
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics,
        evaluator.metrics,
        evaluator.host.calls,
        evaluator.layout.stack,
        evaluator.layout.pending,
        evaluator.layout.cursor
    ])
}

#[test]
fn rule_resolution_callbacks_failures_and_budget_match_original() {
    for input in ["a", "b"] {
        for callback in [
            None,
            Some(CallbackRef::Named {
                symbol: "test.rule".into(),
                input: ValueKind::Text,
                output: ValueKind::Int,
            }),
            Some(CallbackRef::Named {
                symbol: "test.any".into(),
                input: ValueKind::Text,
                output: ValueKind::Any,
            }),
            Some(CallbackRef::OpaqueClosure {
                identity: "fixture.7".into(),
                capability: "fixture.callback".into(),
                input: ValueKind::Text,
                output: ValueKind::Int,
            }),
        ] {
            for outcome in 0..3 {
                for context in 0..3 {
                    for max_steps in [0, 1, 100] {
                        let plan = ParserPlan {
                            version: PLAN_FORMAT_VERSION,
                            root: NodeId(0),
                            nodes: vec![PlanNode::Literal { text: "a".into() }],
                            constants: vec![],
                            source_map: vec![],
                            declared_limits: None,
                            metadata: BTreeMap::new(),
                        };
                        let rules = RuleParserPlan {
                            version: RULE_PLAN_FORMAT_VERSION,
                            input_kind: InputKind::Text,
                            entry_rule: RuleId(0),
                            plan: plan.clone(),
                            rules: vec![ParserRule {
                                id: RuleId(0),
                                name: "雪-rule".into(),
                                root: Some(NodeId(0)),
                                input_kind: InputKind::Text,
                                output: ValueKind::Int,
                                callback: callback.clone(),
                            }],
                        };
                        let limits = ExecutionLimits {
                            max_steps,
                            max_call_depth: 4,
                            ..ExecutionLimits::default()
                        };
                        let mut old_host = Host {
                            outcome,
                            ..Host::default()
                        };
                        let mut current_host = Host {
                            outcome,
                            ..Host::default()
                        };
                        let mut old = Evaluator {
                            plan: &plan,
                            rule_plan: (context != 0).then_some(&rules),
                            input: ExecutionInput::Text(input),
                            limits: &limits,
                            host: &mut old_host,
                            metrics: ExecutionMetrics::default(),
                            cursor_limit: None,
                            layout: LayoutRuntimeState::default(),
                            layout_rollback_required: false,
                            observation_active: false,
                        };
                        let mut current = Evaluator {
                            plan: &plan,
                            rule_plan: (context != 0).then_some(&rules),
                            input: ExecutionInput::Text(input),
                            limits: &limits,
                            host: &mut current_host,
                            metrics: ExecutionMetrics::default(),
                            cursor_limit: None,
                            layout: LayoutRuntimeState::default(),
                            layout_rollback_required: false,
                            observation_active: false,
                        };
                        let rule = RuleId(if context == 2 { 9 } else { 0 });
                        let expected = before_rule_ref(&mut old, &rule, 0, 0);
                        let actual = current.eval_rule_ref(&rule, 0, 0);
                        assert_eq!(
                            projection(actual, &current),
                            projection(expected, &old),
                            "{input}/{callback:?}/{outcome}/{context}/{max_steps}"
                        );
                    }
                }
            }
        }
    }
}
