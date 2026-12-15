//! Compares typed limits, EOF behavior, native results, and ownership with the original portable runner.
use super::super::{
    dec_ref, field_ptr, list_nodes_from_value, parse_error_ref_from_ptr, parser_into_ptr,
    parser_into_ptr_with_plan, primitive_runtime_plan, record_field_count, reml_box_i64,
    reml_get_type_tag, reml_parse_parse_limits_new, reml_parse_parse_limits_release,
    reml_parse_parse_limits_retain, reml_parse_parser_release, reml_parse_result_release,
    reml_unbox_bool, reml_unbox_i64, source_metadata, string_from_value, unit_value,
};
use super::*;
use crate::parse::combinator::{Parser, Reply};
use reml_parse_plan::PlanNode;
fn before_invalid_runner_limits() -> reml_parse_result_t {
    let error = ParseError::new(
        "parse limits carrier is required",
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    )
    .with_code("parse.plan.resource_limit_invalid");
    reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: parse_error_into_ptr(error) as *mut c_void,
    }
}

extern "C" fn before_reml_parse_parse_all_v1(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    limits: *const c_void,
) -> reml_parse_result_t {
    let config = reml_parse_run_config_with_limits(reml_parse_run_config_default(), limits);
    if config.is_null() {
        return before_invalid_runner_limits();
    }
    let mut strict = clone_run_config(config);
    strict.require_eof = true;
    let result = reml_parse_run(
        parser,
        &input,
        std::ptr::addr_of!(strict).cast::<reml_parse_run_config_t>(),
    );
    unsafe { reml_parse_run_config_release(config) };
    result
}

extern "C" fn before_reml_parse_parse_prefix_v1(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    limits: *const c_void,
) -> *mut c_void {
    let input_text = string_from_ptr(&input);
    let config = reml_parse_run_config_with_limits(reml_parse_run_config_default(), limits);
    if config.is_null() {
        return make_partial_result_record(before_invalid_runner_limits(), &input_text, None);
    }
    let result = reml_parse_run_partial(parser, &input, config);
    unsafe { reml_parse_run_config_release(config) };
    result
}

fn snapshot(record: *mut c_void) -> serde_json::Value {
    assert_eq!(record_field_count(record), 2);
    let rest = field_ptr(record, 0);
    let result = field_ptr(record, 1);
    assert_eq!(record_field_count(result), 5);
    let rest = if rest.is_null() {
        serde_json::Value::Null
    } else {
        assert_eq!(record_field_count(rest), 4);
        serde_json::json!({"schema":source_metadata(rest,false),"byte":unsafe{reml_unbox_i64(field_ptr(rest,0))},"column":unsafe{reml_unbox_i64(field_ptr(rest,1))},"line":unsafe{reml_unbox_i64(field_ptr(rest,2))},"source":string_from_value(field_ptr(rest,3))})
    };
    let diagnostics = list_nodes_from_value(field_ptr(result, 0))
        .unwrap()
        .into_iter()
        .map(|ptr| unsafe { crate::time::carrier::error_diagnostic_snapshot(ptr) })
        .collect::<Vec<_>>();
    let legacy = unsafe { crate::time::carrier::error_diagnostic_snapshot(field_ptr(result, 1)) };
    let span = field_ptr(result, 3);
    let span = if span.is_null() {
        serde_json::Value::Null
    } else {
        serde_json::json!({"schema":source_metadata(span,false),"fields":(0..record_field_count(span) as usize).map(|i| { let position=field_ptr(span,i); serde_json::json!({"schema":source_metadata(position,false),"fields":(0..record_field_count(position) as usize).map(|j|unsafe{reml_unbox_i64(field_ptr(position,j))}).collect::<Vec<_>>()}) }).collect::<Vec<_>>()})
    };
    let value = field_ptr(result, 4);
    let value = if value.is_null() {
        serde_json::Value::Null
    } else {
        assert_ne!(value, unit_value().ptr());
        serde_json::json!({"tag":unsafe{reml_get_type_tag(value)},"count":record_field_count(value)})
    };
    serde_json::json!({"schema":source_metadata(record,false),"result_schema":source_metadata(result,false),"rest":rest,"diagnostics":diagnostics,"legacy":legacy,"recovered":unsafe{reml_unbox_bool(field_ptr(result,2))},"span":span,"value":value})
}
fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn parser(
    face: usize,
) -> (
    *mut reml_parse_parser_t,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = calls.clone();
    let p = Parser::new(move |state| {
        seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let start = state.input().clone();
        if face == 2 {
            return Reply::Err {
                error: ParseError::new("固定拒否", start.position()),
                consumed: false,
                committed: true,
            };
        }
        let width = if face == 1 {
            start.remaining().chars().next().map_or(0, char::len_utf8)
        } else if face == 4 {
            start.remaining().len()
        } else {
            0
        };
        let rest = start.advance(width);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span: start.span_to(&rest),
            consumed: width != 0,
            committed: false,
            rest,
        }
    });
    let p = if face == 3 {
        parser_into_ptr_with_plan(p, primitive_runtime_plan(PlanNode::Eof))
    } else {
        parser_into_ptr(p)
    };
    (p, calls)
}
fn all_observe(
    run: extern "C" fn(
        *mut reml_parse_parser_t,
        reml_string_t,
        *const c_void,
    ) -> reml_parse_result_t,
    p: *mut reml_parse_parser_t,
    text: &str,
    limits: *const c_void,
) -> String {
    let result = run(p, string_arg(text), limits);
    let shown = format!(
        "{:?}|{:?}",
        (!result.value.is_null()).then(|| unsafe { reml_get_type_tag(result.value) }),
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    shown
}
fn prefix_observe(
    run: extern "C" fn(*mut reml_parse_parser_t, reml_string_t, *const c_void) -> *mut c_void,
    p: *mut reml_parse_parser_t,
    text: &str,
    limits: *const c_void,
) -> serde_json::Value {
    let result = run(p, string_arg(text), limits);
    let shown = snapshot(result);
    unsafe { dec_ref(result) };
    shown
}
#[test]
fn portable_run_matches_legacy_limits_invalid_handles_eof_and_prefix_fields() {
    let mut limits = vec![std::ptr::null_mut()];
    for values in [
        [i64::MAX; 5],
        [0, i64::MAX, i64::MAX, i64::MAX, i64::MAX],
        [1, i64::MAX, i64::MAX, i64::MAX, i64::MAX],
        [i64::MAX, 0, i64::MAX, i64::MAX, i64::MAX],
        [i64::MAX, i64::MAX, 0, i64::MAX, i64::MAX],
        [i64::MAX, i64::MAX, i64::MAX, 0, i64::MAX],
        [i64::MAX, i64::MAX, i64::MAX, i64::MAX, 0],
    ] {
        limits.push(reml_parse_parse_limits_new(
            values[0], values[1], values[2], values[3], values[4],
        ));
    }
    let invalid = unsafe { reml_box_i64(1) };
    limits.push(invalid);
    let stale = reml_parse_parse_limits_new(9, 9, 9, 9, 9);
    unsafe { reml_parse_parse_limits_release(stale) };
    limits.push(stale);
    for face in 0..5 {
        let (p, calls) = parser(face);
        for &limit in &limits {
            for text in ["", "x", "あ", "😀", "あx", "a\nx", "\r\n", "\0x"] {
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                let old = all_observe(before_reml_parse_parse_all_v1, p, text, limit);
                let before_calls = calls.load(std::sync::atomic::Ordering::Relaxed);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                assert_eq!(
                    old,
                    all_observe(reml_parse_parse_all_v1, p, text, limit),
                    "all face={face},text={text:?}"
                );
                assert_eq!(
                    before_calls,
                    calls.load(std::sync::atomic::Ordering::Relaxed)
                );
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                let old = prefix_observe(before_reml_parse_parse_prefix_v1, p, text, limit);
                let before_calls = calls.load(std::sync::atomic::Ordering::Relaxed);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                assert_eq!(
                    old,
                    prefix_observe(reml_parse_parse_prefix_v1, p, text, limit),
                    "prefix face={face},text={text:?}"
                );
                assert_eq!(
                    before_calls,
                    calls.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
        }
        reml_parse_parser_release(p);
    }
    for &limit in &limits {
        assert_eq!(
            all_observe(
                before_reml_parse_parse_all_v1,
                std::ptr::null_mut(),
                "x",
                limit
            ),
            all_observe(reml_parse_parse_all_v1, std::ptr::null_mut(), "x", limit)
        );
        assert_eq!(
            prefix_observe(
                before_reml_parse_parse_prefix_v1,
                std::ptr::null_mut(),
                "x",
                limit
            ),
            prefix_observe(reml_parse_parse_prefix_v1, std::ptr::null_mut(), "x", limit)
        );
    }
    for limit in limits.into_iter().skip(1).take(7) {
        unsafe {
            reml_parse_parse_limits_release(limit);
        }
    }
    unsafe { dec_ref(invalid) };
}
#[test]
fn portable_borrows_limits_and_preserves_consumption_boundaries_and_missing_limit_diagnostic() {
    let limits = reml_parse_parse_limits_new(i64::MAX, i64::MAX, i64::MAX, i64::MAX, i64::MAX);
    unsafe {
        reml_parse_parse_limits_retain(limits);
        reml_parse_parse_limits_release(limits)
    };
    let (p, _) = parser(1);
    for (all, prefix) in runners() {
        let result = all(p, string_arg("あx"), limits);
        assert!(result.value.is_null());
        assert!(!result.diagnostics.is_null());
        assert!(reml_parse_result_release(result));
        let shown = prefix_observe(prefix, p, "あx", limits);
        assert_eq!(shown["rest"]["byte"], 3);
        assert_eq!(shown["rest"]["source"], "あx");
        assert!(!shown["value"].is_null());
        let result = all(p, string_arg("あ"), limits);
        assert!(!result.value.is_null());
        assert!(result.diagnostics.is_null());
        assert!(reml_parse_result_release(result));
        let result = all(std::ptr::null_mut(), string_arg("x"), std::ptr::null());
        let error = parse_error_ref_from_ptr(result.diagnostics.cast()).unwrap();
        assert_eq!(error.code, Some("parse.plan.resource_limit_invalid"));
        assert_eq!(
            error.position,
            InputPosition {
                byte: 0,
                line: 1,
                column: 1
            }
        );
        assert!(reml_parse_result_release(result));
    }
    reml_parse_parser_release(p);
    unsafe { reml_parse_parse_limits_release(limits) };
}
#[test]
fn long_portable_results_outlive_input_parser_and_limits_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for (all, prefix) in runners() {
                let limits =
                    reml_parse_parse_limits_new(i64::MAX, i64::MAX, i64::MAX, i64::MAX, i64::MAX);
                let (p, _) = parser(4);
                let input = "あ\n".repeat(16384);
                let whole = all(p, string_arg(&input), limits);
                let partial = prefix(p, string_arg(&input), limits);
                drop(input);
                reml_parse_parser_release(p);
                unsafe { reml_parse_parse_limits_release(limits) };
                assert!(!whole.value.is_null());
                assert!(whole.diagnostics.is_null());
                assert!(reml_parse_result_release(whole));
                let shown = snapshot(partial);
                assert_eq!(shown["rest"]["byte"], 65536);
                assert_eq!(shown["rest"]["source"], "あ\n".repeat(16384));
                unsafe { dec_ref(partial) };
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn portable_run_timing_comparison_preserves_limit_lifetimes_and_results() {
    use std::{hint::black_box, time::Instant};
    let limits = reml_parse_parse_limits_new(i64::MAX, i64::MAX, i64::MAX, i64::MAX, i64::MAX);
    let (p, _) = parser(1);
    for face in 0..2 {
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut successes = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    if face == 0 {
                        let result = if i == 0 {
                            before_reml_parse_parse_all_v1(black_box(p), string_arg("あ"), limits)
                        } else {
                            reml_parse_parse_all_v1(black_box(p), string_arg("あ"), limits)
                        };
                        successes[i] += usize::from(!result.value.is_null());
                        assert!(reml_parse_result_release(result));
                    } else {
                        let result = if i == 0 {
                            before_reml_parse_parse_prefix_v1(
                                black_box(p),
                                string_arg("あx"),
                                limits,
                            )
                        } else {
                            reml_parse_parse_prefix_v1(black_box(p), string_arg("あx"), limits)
                        };
                        successes[i] += usize::from(!field_ptr(result, 0).is_null());
                        unsafe { dec_ref(result) };
                    }
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(successes[0], successes[1]);
            println!(
                "CMR_PORTABLE_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                elapsed[0], elapsed[1], successes[0]
            );
        }
    }
    reml_parse_parser_release(p);
    unsafe { reml_parse_parse_limits_release(limits) };
}

type AllRunner =
    extern "C" fn(*mut reml_parse_parser_t, reml_string_t, *const c_void) -> reml_parse_result_t;
type PrefixRunner =
    extern "C" fn(*mut reml_parse_parser_t, reml_string_t, *const c_void) -> *mut c_void;
fn runners() -> [(AllRunner, PrefixRunner); 2] {
    [
        (
            before_reml_parse_parse_all_v1,
            before_reml_parse_parse_prefix_v1,
        ),
        (reml_parse_parse_all_v1, reml_parse_parse_prefix_v1),
    ]
}
