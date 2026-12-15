//! Existing recovery outputs, rejection cases, and ownership.
use super::*;

pub(super) fn recovery_helpers_store_canonical_strategies_in_shared_plans() {
    let expected = string_arg("value");
    let token = string_arg(";");
    let fallback = box_string_from_str("fallback").0;

    let failed = reml_std_parse_string_v1(&expected);
    let sync = reml_std_parse_string_v1(&token);
    let inserted = reml_parse_recover_with_insert(failed, sync, &token, fallback);
    let inserted_plan = runtime_plan_from_ptr(inserted).expect("insert recovery plan");
    assert!(inserted_plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::RecoverDefault {
            strategy: RecoveryStrategy::Insert { token },
            ..
        } if token == ";"
    )));

    let missing = reml_parse_recover_missing(failed, sync, &token, fallback);
    let missing_plan = runtime_plan_from_ptr(missing).expect("missing recovery plan");
    assert!(missing_plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::RecoverDefault {
            strategy: RecoveryStrategy::Insert { token },
            ..
        } if token == ";"
    )));

    let panic_until = reml_parse_panic_until(failed, sync, fallback);
    let panic_until_plan = runtime_plan_from_ptr(panic_until).expect("panic until plan");
    assert!(panic_until_plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::RecoverDefault { context, .. }
            if context.iter().any(|item| item.as_ref() == "panic")
    )));

    let open_text = string_arg("{");
    let close_text = string_arg("}");
    let open = reml_std_parse_string_v1(&open_text);
    let close = reml_std_parse_string_v1(&close_text);
    let panic_block = reml_parse_panic_block(failed, open, close, fallback);
    let panic_block_plan = runtime_plan_from_ptr(panic_block).expect("panic block plan");
    assert!(panic_block_plan
        .plan()
        .nodes
        .iter()
        .any(|node| matches!(node, PlanNode::RecoverBlock { .. })));

    let sync_to = reml_parse_sync_to(sync);
    let sync_plan = runtime_plan_from_ptr(sync_to).expect("sync_to plan");
    assert!(sync_plan
        .plan()
        .nodes
        .iter()
        .any(|node| matches!(node, PlanNode::SyncTo { .. })));

    for parser in [
        failed,
        sync,
        inserted,
        missing,
        panic_until,
        open,
        close,
        panic_block,
        sync_to,
    ] {
        reml_parse_parser_release(parser);
    }
    unsafe { dec_ref(fallback) };
}

pub(super) fn structured_recovery_preserves_default_value_and_full_native_diagnostic() {
    let digits = reml_std_parse_int10_v1();
    let semicolon_text = string_arg(";");
    let semicolon = reml_std_parse_string_v1(&semicolon_text);
    let fallback = box_string_from_str("fallback");
    let parser = reml_parse_recover_until(digits, semicolon, fallback.ptr());
    let result = run_registered_plan(parser, "x;", &recovery_config("collect"))
        .expect("registered recovery plan");
    assert_eq!(string_from_value(result.value), Some("fallback".into()));
    let error = parse_error_ref_from_ptr(result.diagnostics.cast())
        .expect("structured recovery diagnostic");
    assert_eq!(error.code, Some("parse.recovered.skip"));
    let detail = error
        .extensions
        .get("parse.plan.diagnostic")
        .expect("full plan diagnostic projection");
    assert_eq!(detail["severity"], "warning");
    assert_eq!(detail["cause"], "syntactic");
    assert_eq!(detail["action"]["kind"], "skip");
    unsafe { dec_ref(result.value) };
    reml_parse_error_release(result.diagnostics.cast());

    let fail_fast = run_registered_plan(parser, "x;", &recovery_config("fail_fast"))
        .expect("registered fail-fast plan");
    assert!(fail_fast.value.is_null());
    let error = parse_error_ref_from_ptr(fail_fast.diagnostics.cast())
        .expect("original diagnostic remains an error");
    assert_ne!(error.code, Some("parse.recovered.skip"));
    reml_parse_error_release(fail_fast.diagnostics.cast());
    for parser in [digits, semicolon, parser] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn native_result_sidecar_preserves_all_recovery_diagnostics() {
    let semicolon_text = string_arg(";");
    let first_digits = reml_std_parse_int10_v1();
    let first_sync = reml_std_parse_string_v1(&semicolon_text);
    let first_fallback = box_string_from_str("first");
    let first = reml_parse_recover_until(first_digits, first_sync, first_fallback.ptr());
    let second_digits = reml_std_parse_int10_v1();
    let second_sync = reml_std_parse_string_v1(&semicolon_text);
    let second_fallback = box_string_from_str("second");
    let second = reml_parse_recover_until(second_digits, second_sync, second_fallback.ptr());
    let parser = reml_parse_then(first, second);
    let result = run_registered_plan(parser, "x;y;", &recovery_config("collect"))
        .expect("registered multi-recovery plan");
    assert_eq!(structured_diagnostic_count(result.diagnostics.cast()), 2);
    let diagnostics: serde_json::Value =
        serde_json::from_str(&structured_diagnostics_json(result.diagnostics.cast()))
            .expect("structured diagnostics JSON");
    assert_eq!(diagnostics.as_array().map(Vec::len), Some(2));
    assert_eq!(diagnostics[0]["action"]["kind"], "skip");
    assert_eq!(diagnostics[1]["action"]["kind"], "skip");

    unsafe { dec_ref(result.value) };
    reml_parse_error_release(result.diagnostics.cast());
    for parser in [
        first_digits,
        first_sync,
        first,
        second_digits,
        second_sync,
        second,
        parser,
    ] {
        reml_parse_parser_release(parser);
    }
}
