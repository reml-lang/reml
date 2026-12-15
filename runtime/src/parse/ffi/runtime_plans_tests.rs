//! Compares plan selection, rule relocation, and registry and native owner lifetimes with the original.
use super::super::*;
use super::*;
use reml_parse_plan::{compose_nary, NodeId};

fn before_compose_runtime_plans(
    plans: Vec<RuntimePlanHandle>,
    build: impl FnOnce(Vec<NodeId>) -> PlanNode,
) -> RuntimePlanHandle {
    let mut callbacks = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut rules = Vec::new();
    let mut entry_rule = None;
    let mut parser_plans = Vec::with_capacity(plans.len());
    for mut plan in plans {
        let offset = parser_plans
            .iter()
            .map(|plan: &ParserPlan| plan.nodes.len())
            .sum::<usize>();
        let offset = u32::try_from(offset).unwrap_or(u32::MAX);
        callbacks.extend(plan.callbacks);
        values.extend(plan.values);
        for rule in &mut plan.rules {
            if let Some(root) = &mut rule.root {
                root.0 = root.0.saturating_add(offset);
            }
        }
        rules.extend(plan.rules);
        entry_rule = plan.entry_rule.or(entry_rule);
        parser_plans.push(plan.plan);
    }
    RuntimePlanHandle {
        plan: compose_nary(parser_plans, build),
        callbacks,
        values,
        rules,
        entry_rule,
    }
}

fn plans(with_values: bool) -> Vec<RuntimePlanHandle> {
    (0..3)
        .map(|i| {
            let mut plan = primitive_runtime_plan(PlanNode::Value {
                value: PlanValue::Int(i),
            });
            plan.rules = vec![
                ParserRule {
                    id: RuleId(i as u32),
                    name: format!("r{i}"),
                    input_kind: InputKind::Text,
                    root: Some(NodeId(if i == 2 { u32::MAX } else { 0 })),
                    output: ValueKind::Int,
                    callback: None,
                },
                ParserRule {
                    id: RuleId(10 + i as u32),
                    name: "unresolved".into(),
                    input_kind: InputKind::Text,
                    root: None,
                    output: ValueKind::Unit,
                    callback: None,
                },
            ];
            plan.entry_rule = if i == 1 { None } else { Some(RuleId(i as u32)) };
            if with_values {
                plan.values.insert(
                    "collision".into(),
                    OwnedValuePtr::from_owned(unsafe { reml_box_i64(40 + i) }).unwrap(),
                );
            }
            plan
        })
        .collect()
}
fn build(roots: Vec<NodeId>) -> PlanNode {
    PlanNode::Choice {
        alternatives: roots,
    }
}

#[test]
fn plan_composition_matches_legacy_order_rule_relocation_and_same_name_replacement() {
    let before = before_compose_runtime_plans(plans(true), build);
    let current = compose_runtime_plans(plans(true), build);
    assert_eq!(
        serde_json::to_value(&before.plan).unwrap(),
        serde_json::to_value(&current.plan).unwrap()
    );
    assert_eq!(before.rules, current.rules);
    assert_eq!(current.entry_rule, Some(RuleId(2)));
    assert_eq!(current.rules[0].root, Some(NodeId(0)));
    assert_eq!(current.rules[2].root, Some(NodeId(1)));
    assert_eq!(current.rules[4].root, Some(NodeId(u32::MAX)));
    assert!(current.rules[1].root.is_none());
    let a = before.values["collision"].clone_ptr();
    let b = current.values["collision"].clone_ptr();
    drop(before);
    drop(current);
    unsafe {
        assert_eq!(reml_unbox_i64(a), 42);
        assert_eq!(reml_unbox_i64(b), 42);
        dec_ref(a);
        dec_ref(b);
    }
    let empty_before = before_compose_runtime_plans(Vec::new(), build);
    let empty_current = compose_runtime_plans(Vec::new(), build);
    assert_eq!(
        serde_json::to_value(empty_before.plan).unwrap(),
        serde_json::to_value(empty_current.plan).unwrap()
    );
}

#[test]
fn plan_registry_retains_intermediate_owners_and_removes_the_final_owner() {
    assert!(runtime_plan_from_ptr(std::ptr::null_mut()).is_none());
    let parser = reml_parse_ok();
    reml_parse_parser_retain(parser);
    let mut plan = primitive_runtime_plan(PlanNode::Eof);
    plan.values.insert(
        "kept".into(),
        OwnedValuePtr::from_owned(unsafe { reml_box_i64(99) }).unwrap(),
    );
    register_runtime_plan(parser, plan);
    let cloned = runtime_plan_from_ptr(parser).unwrap();
    reml_parse_parser_release(parser);
    assert!(runtime_plan_from_ptr(parser).is_some());
    reml_parse_parser_release(parser);
    assert!(runtime_plan_from_ptr(parser).is_none());
    let value = cloned.values["kept"].clone_ptr();
    drop(cloned);
    unsafe {
        assert_eq!(reml_unbox_i64(value), 99);
        dec_ref(value);
    }
    let identity = next_plan_identity("shared-test");
    let seq = identity
        .strip_prefix("shared-test-")
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert_eq!(next_rule_id().0, u32::try_from(seq + 1).unwrap_or(u32::MAX));
}

#[test]
fn plan_composition_timing_comparison_preserves_node_count() {
    use std::{hint::black_box, time::Instant};
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for _ in 0..2000 {
                let output = if index == 0 {
                    before_compose_runtime_plans(plans(false), build)
                } else {
                    compose_runtime_plans(plans(false), build)
                };
                sums[index] += black_box(output.plan.nodes.len() + output.rules.len());
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums[0], sums[1]);
        assert_eq!(sums[0], 20000);
        println!(
            "CMR_PLAN_COMPOSE_PERF round={round} before_ns={} current_ns={}",
            times[0], times[1]
        );
    }
}

#[test]
fn plan_eof_wiring_owner_replacement_and_execution_borrows_match_legacy_fields() {
    for use_methods in [false, true] {
        let mut handle = plans(true).remove(0);
        let old_value = handle.values["collision"].as_ptr();
        let replacement = OwnedValuePtr::from_owned(unsafe { reml_box_i64(77) }).unwrap();
        let replaced = if use_methods {
            handle.insert_value("collision".into(), replacement)
        } else {
            handle.values.insert("collision".into(), replacement)
        }
        .unwrap();
        assert_eq!(old_value, replaced.as_ptr());
        let value_ptr = handle.values["collision"].as_ptr();
        let callback = OwnedClosurePtr::from_borrowed(std::ptr::null_mut());
        let displaced = if use_methods {
            handle.insert_callback("callback".into(), callback)
        } else {
            handle.callbacks.insert("callback".into(), callback)
        };
        assert!(displaced.is_none());
        let old_rules = handle.rules.clone();
        let old_entry = handle.entry_rule;
        let expected = compose_binary(
            handle.plan.clone(),
            primitive_runtime_plan(PlanNode::Eof).plan,
            |left, right| PlanNode::SkipRight { left, right },
        );
        if use_methods {
            handle = handle.with_eof();
        } else {
            handle.plan = compose_binary(
                handle.plan,
                primitive_runtime_plan(PlanNode::Eof).plan,
                |left, right| PlanNode::SkipRight { left, right },
            );
        }
        assert_eq!(
            serde_json::to_value(&expected).unwrap(),
            serde_json::to_value(handle.plan()).unwrap()
        );
        assert_eq!(handle.rules(), &old_rules);
        assert_eq!(handle.entry_rule(), old_entry);
        assert_eq!(handle.values()["collision"].as_ptr(), value_ptr);
        let callbacks_ptr = &handle.callbacks as *const _;
        let values_ptr = &handle.values as *const _;
        let (callbacks, values) = handle.callback_tables();
        assert_eq!(callbacks as *const _, callbacks_ptr);
        assert_eq!(values as *const _, values_ptr);
        assert!(callbacks["callback"].as_ptr().is_null());
        values.insert(
            "executed".into(),
            OwnedValuePtr::from_owned(unsafe { reml_box_i64(88) }).unwrap(),
        );
        assert_eq!(
            unsafe { reml_unbox_i64(handle.values()["executed"].as_ptr()) },
            88
        );
        drop(handle);
        // The old owner returned by insert stays with the caller and survives handle destruction.
        assert_eq!(unsafe { reml_unbox_i64(replaced.as_ptr()) }, 40);
        drop(replaced);
    }
}

fn before_prepare_recursive_rule(
    plan: RuntimePlanHandle,
    name: &str,
    placeholder_rule: Option<RuleId>,
) -> Option<RuntimePlanHandle> {
    let mut plan = unary_runtime_plan(plan, |child| PlanNode::Context {
        child,
        name: name.to_owned(),
    });
    let root = plan.plan.root;
    let current_rule = placeholder_rule.and_then(|id| {
        plan.rules
            .iter()
            .position(|rule| rule.id == id && rule.root.is_none())
    });
    if current_rule.is_none() && plan.rules.is_empty() {
        Some(plan)
    } else if current_rule.is_none() {
        None
    } else {
        let rule = &mut plan.rules[current_rule.expect("checked")];
        let rule_id = rule.id;
        rule.name = name.to_owned();
        rule.root = Some(root);
        plan.entry_rule = Some(rule_id);
        Some(plan)
    }
}

#[test]
fn recursive_rule_declaration_definition_and_rejection_preserve_legacy_update_order() {
    for name in ["", "rule", "あ😀"] {
        for mode in 0..4 {
            let rule = RuleId(123);
            let build = || {
                if mode == 0 {
                    return primitive_runtime_plan(PlanNode::Eof);
                }
                let mut handle = primitive_runtime_plan(PlanNode::RuleRef { rule });
                handle.rules.push(ParserRule {
                    id: rule,
                    name: format!("recursive.{}", rule.0),
                    input_kind: InputKind::Text,
                    root: None,
                    output: ValueKind::Any,
                    callback: None,
                });
                handle.entry_rule = Some(rule);
                handle
            };
            let before = build();
            let current = if mode == 0 {
                build()
            } else {
                recursive_placeholder_plan(rule)
            };
            assert_eq!(before.rules, current.rules);
            assert_eq!(before.entry_rule, current.entry_rule);
            let placeholder = match mode {
                1 => Some(rule),
                2 => Some(RuleId(124)),
                _ => None,
            };
            let before = before_prepare_recursive_rule(before, name, placeholder);
            let current = prepare_recursive_rule(current, name, placeholder);
            assert_eq!(before.is_some(), current.is_some());
            if let (Some(before), Some(current)) = (before, current) {
                assert_eq!(
                    serde_json::to_value(before.plan).unwrap(),
                    serde_json::to_value(current.plan).unwrap()
                );
                assert_eq!(before.rules, current.rules);
                assert_eq!(before.entry_rule, current.entry_rule);
            }
        }
    }
}
