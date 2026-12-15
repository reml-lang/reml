//! Compares offsets, state diagnostic priority, and native result ownership with the original partial runner.
use super::super::{
    dec_ref, field_ptr, list_nodes_from_value, parser_into_ptr, parser_into_ptr_with_plan,
    primitive_runtime_plan, record_field_count, reml_get_type_tag, reml_parse_parser_release,
    reml_unbox_bool, reml_unbox_i64, source_metadata, string_from_value, unit_value,
};
use super::*;
use crate::parse::combinator::Parser;
use reml_parse_plan::PlanNode;
extern "C" fn before_reml_parse_run_partial(
    parser: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    config: *const reml_parse_run_config_t,
) -> *mut c_void {
    let Some(parser_value) = parser_from_ptr(parser) else {
        return make_partial_result_record(
            reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics: std::ptr::null_mut(),
            },
            "",
            None,
        );
    };
    let input = string_from_ptr(input);
    let config = if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(config as *const RunConfig) }
    };
    if let Some((result, offset)) = run_registered_plan_with_offset(parser, &input, config, true) {
        let consumed_offset = (!result.value.is_null()).then_some(offset);
        return make_partial_result_record(result, &input, consumed_offset);
    }

    if let Some(failure) = input_budget_failure(&input, config) {
        return make_partial_result_record(failure, &input, None);
    }
    let mut partial_config = super::super::runtime_plan_execution::legacy_execution_config(config);
    partial_config.require_eof = false;
    let mut state = ParseState::new(&input, partial_config);
    let reply = parser_value.parse(&mut state);
    let (value, offset, mut diagnostic) = match (state.take_budget_error(), reply) {
        (Some(error), _) => (std::ptr::null_mut(), 0, Some(error)),
        (None, Reply::Ok { value, rest, .. }) => (
            materialize_parse_result_value(value),
            rest.position().byte,
            None,
        ),
        (None, Reply::Err { error, .. }) => (std::ptr::null_mut(), 0, Some(error)),
    };
    if diagnostic.is_none() {
        diagnostic = state.take_diagnostics().into_iter().next();
    }
    let diagnostics = diagnostic
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void;
    let result = reml_parse_result_t { value, diagnostics };
    let consumed_offset = (!value.is_null()).then_some(offset);
    make_partial_result_record(result, &input, consumed_offset)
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
    let observed = calls.clone();
    let p = Parser::new(move |state| {
        observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let start = state.input().clone();
        if face == 2 || face == 3 {
            state.push_diagnostic(ParseError::new("state-first", start.position()));
            state.push_diagnostic(ParseError::new("state-second", start.position()));
        }
        if face == 2 {
            return Reply::Err {
                error: ParseError::new("reply-error", start.position()),
                consumed: true,
                committed: true,
            };
        }
        let width = if face == 1 {
            start.remaining().chars().next().map_or(0, char::len_utf8)
        } else if face == 5 {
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
    let pointer = if face == 4 {
        parser_into_ptr_with_plan(p, primitive_runtime_plan(PlanNode::Eof))
    } else {
        parser_into_ptr(p)
    };
    (pointer, calls)
}
fn config(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        packrat: mode & 1 != 0,
        require_eof: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":2,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
    }
    c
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
fn observe(
    run: extern "C" fn(
        *mut reml_parse_parser_t,
        *const reml_string_t,
        *const reml_parse_run_config_t,
    ) -> *mut c_void,
    p: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    cfg: *const reml_parse_run_config_t,
) -> serde_json::Value {
    let result = run(p, input, cfg);
    let shown = snapshot(result);
    unsafe { dec_ref(result) };
    shown
}
#[test]
fn partial_run_matches_legacy_budgets_plans_offsets_borrowed_config_and_result_fields() {
    for face in 0..6 {
        let (p, calls) = parser(face);
        for mode in 0..8 {
            let cfg = config(mode);
            let before = format!("{cfg:?}");
            let ptr = (&cfg as *const RunConfig).cast();
            for input in ["", "x", "あ", "😀", "a\nx", "\r\n", "あ\r\n😀", "\0x"] {
                let arg = string_arg(input);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                let old = observe(before_reml_parse_run_partial, p, &arg, ptr);
                let old_calls = calls.load(std::sync::atomic::Ordering::Relaxed);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                let new = observe(reml_parse_run_partial, p, &arg, ptr);
                assert_eq!(old, new, "face={face},mode={mode},input={input:?}");
                assert_eq!(old_calls, calls.load(std::sync::atomic::Ordering::Relaxed));
            }
            assert_eq!(before, format!("{cfg:?}"));
        }
        assert_eq!(
            observe(
                before_reml_parse_run_partial,
                p,
                std::ptr::null(),
                std::ptr::null()
            ),
            observe(
                reml_parse_run_partial,
                p,
                std::ptr::null(),
                std::ptr::null()
            )
        );
        reml_parse_parser_release(p);
    }
    let arg = string_arg("invalid-unused");
    assert_eq!(
        observe(
            before_reml_parse_run_partial,
            std::ptr::null_mut(),
            &arg,
            std::ptr::null()
        ),
        observe(
            reml_parse_run_partial,
            std::ptr::null_mut(),
            &arg,
            std::ptr::null()
        )
    );
}
#[test]
fn partial_run_suppresses_eof_and_prefers_reply_diagnostics() {
    for run in [before_reml_parse_run_partial, reml_parse_run_partial] {
        let (p, _) = parser(1);
        let arg = string_arg("あx");
        let cfg = config(2);
        let shown = observe(run, p, &arg, (&cfg as *const RunConfig).cast());
        assert_eq!(shown["rest"]["byte"], 3);
        assert_eq!(shown["rest"]["source"], "あx");
        assert!(!shown["value"].is_null());
        reml_parse_parser_release(p);
        for (face, expected, has_rest) in [(2, "reply-error", false), (3, "state-first", true)] {
            let (p, _) = parser(face);
            let arg = string_arg("x");
            let shown = observe(run, p, &arg, std::ptr::null());
            assert_eq!(shown["legacy"]["message"], expected);
            assert_eq!(shown["diagnostics"][0]["message"], expected);
            assert_eq!(shown["diagnostics"].as_array().unwrap().len(), 1);
            assert_eq!(!shown["rest"].is_null(), has_rest);
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn long_partial_remainder_and_marker_outlive_input_and_parser_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for run in [before_reml_parse_run_partial, reml_parse_run_partial] {
                let input = "あ\n".repeat(16384);
                let (p, _) = parser(5);
                let arg = string_arg(&input);
                let result = run(p, &arg, std::ptr::null());
                drop(input);
                reml_parse_parser_release(p);
                let shown = snapshot(result);
                assert_eq!(shown["rest"]["byte"], 65536);
                assert_eq!(shown["rest"]["line"], 16385);
                assert_eq!(shown["rest"]["column"], 1);
                assert_eq!(shown["rest"]["source"], "あ\n".repeat(16384));
                assert!(!shown["value"].is_null());
                unsafe { dec_ref(result) };
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn partial_runner_timing_comparison_preserves_owned_results() {
    use std::{hint::black_box, time::Instant};
    for face in [1, 2, 4] {
        let (p, _) = parser(face);
        let arg = string_arg(if face == 4 { "" } else { "あx" });
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut success = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let result = if i == 0 {
                        before_reml_parse_run_partial(black_box(p), &arg, std::ptr::null())
                    } else {
                        reml_parse_run_partial(black_box(p), &arg, std::ptr::null())
                    };
                    success[i] += usize::from(!field_ptr(result, 0).is_null());
                    unsafe { dec_ref(result) };
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_PARTIAL_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                elapsed[0], elapsed[1], success[0]
            );
        }
        reml_parse_parser_release(p);
    }
}
