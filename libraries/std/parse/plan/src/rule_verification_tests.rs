use super::*;
use crate::{NodeId, PlanValue};
fn node_nullable(
    plan: &ParserPlan,
    node: NodeId,
    nullable_rules: &BTreeMap<RuleId, bool>,
    memo: &mut BTreeMap<NodeId, bool>,
) -> bool {
    crate::rule_analysis::node_nullable(&plan.nodes, node, nullable_rules, memo)
}
fn collect_leading_rule_refs(
    plan: &ParserPlan,
    node: NodeId,
    nullable_rules: &BTreeMap<RuleId, bool>,
    output: &mut BTreeSet<RuleId>,
) {
    crate::rule_analysis::collect_leading_rule_refs(&plan.nodes, node, nullable_rules, output)
}

mod before {
    use super::*;
    pub(super) fn verify_rule_plan(
        rule_plan: &RuleParserPlan,
        limits: &VerifyLimits,
    ) -> Result<(), PlanDiagnostic> {
        if rule_plan.version != RULE_PLAN_FORMAT_VERSION {
            return Err(PlanDiagnostic::verification(
                "parse.plan.rule_version_unsupported",
            ));
        }
        verify_impl(&rule_plan.plan, limits, true)?;
        if rule_plan.rules.is_empty() {
            return Err(PlanDiagnostic::verification("parse.plan.rule_table_empty"));
        }

        let mut rules = BTreeMap::new();
        let mut names = BTreeSet::new();
        for rule in &rule_plan.rules {
            if rules.insert(rule.id, rule).is_some() {
                return Err(PlanDiagnostic::verification("parse.plan.rule_id_duplicate"));
            }
            if rule.name.is_empty() || !names.insert(rule.name.as_str()) {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_name_duplicate",
                ));
            }
            if rule.input_kind != rule_plan.input_kind {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_input_kind_mismatch",
                ));
            }
            let Some(root) = rule.root else {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_uninitialized",
                ));
            };
            if root
                .index()
                .is_none_or(|index| index >= rule_plan.plan.nodes.len())
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_root_out_of_bounds",
                ));
            }
            if let Some(callback) = &rule.callback {
                let (capability, output) = match callback {
                    CallbackRef::Named { output, .. } => (None, output),
                    CallbackRef::OpaqueClosure {
                        capability, output, ..
                    } => (Some(capability), output),
                };
                if capability.is_some_and(|capability| !limits.capabilities.contains(capability)) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.callback_capability_required",
                    ));
                }
                if *output != ValueKind::Any
                    && rule.output != ValueKind::Any
                    && *output != rule.output
                {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
            }
        }
        if !rules.contains_key(&rule_plan.entry_rule) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.entry_rule_missing",
            ));
        }
        for node in &rule_plan.plan.nodes {
            if let PlanNode::RuleRef { rule } = node {
                if !rules.contains_key(rule) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.rule_reference_missing",
                    ));
                }
            }
        }

        let mut nullable_rules = BTreeMap::<RuleId, bool>::new();
        for rule in &rule_plan.rules {
            nullable_rules.insert(rule.id, false);
        }
        loop {
            let mut changed = false;
            for rule in &rule_plan.rules {
                let root = rule.root.expect("rule roots verified");
                let nullable =
                    node_nullable(&rule_plan.plan, root, &nullable_rules, &mut BTreeMap::new());
                if nullable && !nullable_rules[&rule.id] {
                    nullable_rules.insert(rule.id, true);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut leading = BTreeMap::<RuleId, BTreeSet<RuleId>>::new();
        for rule in &rule_plan.rules {
            let mut references = BTreeSet::new();
            collect_leading_rule_refs(
                &rule_plan.plan,
                rule.root.expect("rule roots verified"),
                &nullable_rules,
                &mut references,
            );
            leading.insert(rule.id, references);
        }
        fn visit_rule(
            rule: RuleId,
            leading: &BTreeMap<RuleId, BTreeSet<RuleId>>,
            visiting: &mut BTreeSet<RuleId>,
            visited: &mut BTreeSet<RuleId>,
        ) -> bool {
            if visited.contains(&rule) {
                return false;
            }
            if !visiting.insert(rule) {
                return true;
            }
            if leading[&rule]
                .iter()
                .any(|next| visit_rule(*next, leading, visiting, visited))
            {
                return true;
            }
            visiting.remove(&rule);
            visited.insert(rule);
            false
        }
        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        if rule_plan
            .rules
            .iter()
            .any(|rule| visit_rule(rule.id, &leading, &mut visiting, &mut visited))
        {
            return Err(PlanDiagnostic::verification(
                "parse.plan.zero_consumption_rule_cycle",
            ));
        }
        Ok(())
    }
}

fn rule(id: u32, name: &str, root: Option<u32>) -> ParserRule {
    ParserRule {
        id: RuleId(id),
        name: name.into(),
        input_kind: InputKind::Text,
        root: root.map(NodeId),
        output: ValueKind::Any,
        callback: None,
    }
}
fn plan(nodes: Vec<PlanNode>, rules: Vec<ParserRule>) -> RuleParserPlan {
    RuleParserPlan {
        version: RULE_PLAN_FORMAT_VERSION,
        entry_rule: RuleId(1),
        input_kind: InputKind::Text,
        plan: ParserPlan {
            version: crate::PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes,
            constants: vec![],
            source_map: vec![],
            declared_limits: None,
            metadata: Default::default(),
        },
        rules,
    }
}
#[test]
fn every_rule_rejection_and_multiple_failure_priority_match_original() {
    let base = plan(
        vec![PlanNode::Literal {
            text: "進行".into(),
        }],
        vec![rule(1, "entry", Some(0))],
    );
    for which in 0..15 {
        let mut p = base.clone();
        match which {
            0 => p.version = 0,
            1 => p.plan.version = 0,
            2 => p.rules.clear(),
            3 => p.rules.push(rule(1, "other", Some(0))),
            4 => p.rules[0].name.clear(),
            5 => p.rules.push(rule(2, "entry", Some(0))),
            6 => p.rules[0].input_kind = InputKind::Bytes,
            7 => p.rules[0].root = None,
            8 => p.rules[0].root = Some(NodeId(99)),
            9 => p.entry_rule = RuleId(99),
            10 => p.plan.nodes.push(PlanNode::RuleRef { rule: RuleId(99) }),
            11 => {
                p.rules[0].callback = Some(CallbackRef::OpaqueClosure {
                    identity: "id".into(),
                    capability: "missing".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                })
            }
            12 => {
                p.rules[0].output = ValueKind::Int;
                p.rules[0].callback = Some(CallbackRef::Named {
                    symbol: "cb".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Text,
                });
            }
            13 => {
                p.version = 0;
                p.rules.clear();
                p.plan.version = 0;
            }
            14 => {
                p.rules.push(rule(1, "entry", None));
                p.entry_rule = RuleId(99);
            }
            _ => unreachable!(),
        }
        let expected = before::verify_rule_plan(&p, &VerifyLimits::default());
        assert!(expected.is_err());
        assert_eq!(
            crate::verify_rule_plan(&p, &VerifyLimits::default()),
            expected
        );
    }
}
#[test]
fn nullable_leading_and_cycle_detection_preserve_recursion_order() {
    for literal in ["", "a", "字"] {
        for referenced in [1, 2] {
            let p = plan(
                vec![
                    PlanNode::Literal {
                        text: literal.into(),
                    },
                    PlanNode::RuleRef {
                        rule: RuleId(referenced),
                    },
                    PlanNode::Then {
                        left: NodeId(0),
                        right: NodeId(1),
                    },
                ],
                vec![rule(1, "one", Some(2)), rule(2, "two", Some(0))],
            );
            assert_eq!(
                verify_rule_plan(&p, &VerifyLimits::default()),
                before::verify_rule_plan(&p, &VerifyLimits::default())
            );
        }
    }
    let p = plan(
        vec![
            PlanNode::RuleRef { rule: RuleId(2) },
            PlanNode::RuleRef { rule: RuleId(1) },
        ],
        vec![rule(1, "one", Some(0)), rule(2, "two", Some(1))],
    );
    assert_eq!(
        verify_rule_plan(&p, &VerifyLimits::default())
            .unwrap_err()
            .code,
        "parse.plan.zero_consumption_rule_cycle"
    );
    assert_eq!(
        verify_rule_plan(&p, &VerifyLimits::default()),
        before::verify_rule_plan(&p, &VerifyLimits::default())
    );
}
#[test]
fn callback_capability_output_and_any_contract_match_original() {
    for declared in [ValueKind::Any, ValueKind::Int, ValueKind::Text] {
        for output in [ValueKind::Any, ValueKind::Int, ValueKind::Text] {
            for opaque in [false, true] {
                for allowed in [false, true] {
                    let mut p = plan(
                        vec![PlanNode::Value {
                            value: PlanValue::Unit,
                        }],
                        vec![rule(1, "entry", Some(0))],
                    );
                    p.rules[0].output = declared;
                    p.rules[0].callback = Some(if opaque {
                        CallbackRef::OpaqueClosure {
                            identity: "id".into(),
                            capability: "cap".into(),
                            input: ValueKind::Any,
                            output,
                        }
                    } else {
                        CallbackRef::Named {
                            symbol: "cb".into(),
                            input: ValueKind::Any,
                            output,
                        }
                    });
                    let mut l = VerifyLimits::default();
                    if allowed {
                        l.capabilities.insert("cap".into());
                    }
                    assert_eq!(verify_rule_plan(&p, &l), before::verify_rule_plan(&p, &l));
                }
            }
        }
    }
}
