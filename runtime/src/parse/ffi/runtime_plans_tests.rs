//! Compares plan selection, rule relocation, and registry and native owner lifetimes with the original.
use super::super::*;
use super::*;
use reml_parse_plan::{compose_nary, NodeId};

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
