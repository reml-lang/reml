//! Existing recursion outputs, rejection cases, and ownership.
use super::*;

pub(super) fn both_rule_entries_store_context_in_shared_plans() {
    let literal_text = string_arg("value");
    let name = string_arg("primary");
    let literal = reml_std_parse_string_v1(&literal_text);
    let rule = reml_parse_rule(&name, literal);
    let rule_with = reml_parse_rule_with(literal, &name);

    for parser in [rule, rule_with] {
        let plan = runtime_plan_from_ptr(parser).expect("rule shared plan");
        assert!(plan.plan().nodes.iter().any(|node| matches!(
            node,
            PlanNode::Context { name, .. } if name == "primary"
        )));
        reml_parse_parser_release(parser);
    }
    reml_parse_parser_release(literal);
}

pub(super) fn recursive_builder_runs_once_and_installs_completed_plan_in_placeholder() {
    P50_RECURSIVE_BUILD_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let builder = unsafe {
        super::super::reml_closure_new(
            std::ptr::null_mut(),
            p50_recursive_builder as *mut std::ffi::c_void,
        )
    };
    let parser = reml_parse_recursive(string_arg("expr"), builder);
    unsafe { dec_ref(builder) };

    assert!(!parser.is_null());
    assert_eq!(
        P50_RECURSIVE_BUILD_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    let plan = runtime_plan_from_ptr(parser).expect("recursive placeholder plan");
    assert!(plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::Context { name, .. } if name == "expr"
    )));
    let result = run_registered_plan(parser, "leaf", &RunConfig::default())
        .expect("recursive registered plan");
    assert!(result.diagnostics.is_null());
    assert_eq!(string_from_value(result.value), Some("leaf".into()));
    unsafe { dec_ref(result.value) };
    reml_parse_parser_release(parser);
}

pub(super) fn recursive_self_reference_executes_rule_plan_with_depth_budget() {
    let builder = unsafe {
        super::super::reml_closure_new(
            std::ptr::null_mut(),
            recursive_nested_builder as *mut std::ffi::c_void,
        )
    };
    let parser = reml_parse_recursive(string_arg("nested"), builder);
    unsafe { dec_ref(builder) };
    let handle = runtime_plan_from_ptr(parser).expect("recursive shared plan");
    assert_eq!(handle.rules().len(), 1);
    assert!(handle
        .plan()
        .nodes
        .iter()
        .any(|node| matches!(node, PlanNode::RuleRef { .. })));

    let result = run_registered_plan(parser, "(((x)))", &RunConfig::default())
        .expect("run recursive rule plan");
    assert!(result.diagnostics.is_null());
    assert_eq!(string_from_value(result.value), Some("x".into()));
    unsafe { dec_ref(result.value) };
    reml_parse_parser_release(parser);
}
