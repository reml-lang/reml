//! Compares native values and error ownership, plans, and state with the original success, failure, and EOF parsers.
use super::super::{
    box_string_from_str, dec_ref, parse_error_into_ptr, parse_error_ref_from_ptr, parser_from_ptr,
    reml_box_bool, reml_box_i64, reml_parse_error_release, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run, runtime_plan_from_ptr, string_from_value,
};
use super::*;
use crate::parse::combinator::{InputPosition, RecoverAction, RecoverMeta};
use crate::run_config::RunConfig;
extern "C" fn before_reml_parse_ok() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::ok(unit_value()),
        primitive_runtime_plan(PlanNode::Value {
            value: PlanValue::Unit,
        }),
    )
}

extern "C" fn before_reml_parse_ok_value(value: *mut c_void) -> *mut reml_parse_parser_t {
    let Some(captured) = OwnedValuePtr::from_borrowed(value) else {
        return std::ptr::null_mut();
    };
    let identity = next_plan_identity("runtime-value");
    let mut plan = primitive_runtime_plan(PlanNode::Value {
        value: PlanValue::Opaque {
            identity: identity.clone(),
            capability: "parse.value.opaque".into(),
        },
    });
    plan.insert_value(identity, captured.clone());
    let parser = Parser::new(move |state| {
        let rest = state.input().clone();
        Reply::Ok {
            value: ParseValue(captured.clone_ptr()),
            span: rest.span_to(&rest),
            consumed: false,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(parser, plan)
}

extern "C" fn before_reml_parse_fail(_msg: *const reml_string_t) -> *mut reml_parse_parser_t {
    let msg = string_from_ptr(_msg);
    parser_into_ptr(combinator::fail(msg))
}

extern "C" fn before_reml_parse_fail_error(
    _error: *mut reml_parse_error_t,
) -> *mut reml_parse_parser_t {
    let error = match parse_error_from_ptr(_error) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let shared = Arc::new(error);
    let parser = Parser::new(move |_| Reply::Err {
        error: (*shared).clone(),
        consumed: false,
        committed: false,
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_parse_eof() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::eof().map(|_| unit_value()),
        primitive_runtime_plan(PlanNode::Eof),
    )
}

fn arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}
fn cfg(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        require_eof: mode & 1 != 0,
        packrat: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
    }
    c
}
fn release_value(value: ParseValue) {
    if !value.ptr().is_null() && value.ptr() != unit_value().ptr() {
        unsafe { dec_ref(value.ptr()) };
    }
}
fn reply_snapshot(reply: Reply<ParseValue>) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let rendered = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let shown = format!(
                "{rendered}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                rest.position(),
                rest.remaining()
            );
            release_value(value);
            shown
        }
        failure @ Reply::Err { .. } => format!("{failure:?}"),
    }
}
fn native_snapshot(raw: super::super::reml_parse_result_t) -> String {
    let shown = format!(
        "{:?}:{:?}",
        ParseValue(raw.value),
        parse_error_ref_from_ptr(raw.diagnostics.cast())
    );
    assert!(reml_parse_result_release(raw));
    shown
}
fn compare(before: *mut reml_parse_parser_t, current: *mut reml_parse_parser_t) {
    assert_eq!(before.is_null(), current.is_null());
    if before.is_null() {
        return;
    }
    let mut plans = Vec::new();
    let mut identities = Vec::new();
    for p in [before, current] {
        let handle = runtime_plan_from_ptr(p);
        let mut found = Vec::new();
        let normalized = handle.as_ref().map(|h| {
            let mut plan = h.plan().clone();
            for node in &mut plan.nodes {
                if let PlanNode::Value {
                    value: PlanValue::Opaque { identity, .. },
                } = node
                {
                    assert!(identity.starts_with("runtime-value-"));
                    assert!(h.values().contains_key(identity));
                    found.push(identity.clone());
                    *identity = "fixed-value".into();
                }
            }
            assert_eq!(h.values().len(), found.len());
            serde_json::to_value(plan).unwrap()
        });
        plans.push(normalized);
        identities.push(found);
    }
    assert_eq!(plans[0], plans[1]);
    if !identities[0].is_empty() {
        let number = |s: &String| {
            s.strip_prefix("runtime-value-")
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        assert_eq!(number(&identities[0][0]) + 1, number(&identities[1][0]));
    }
    let parsers = [
        parser_from_ptr(before).unwrap(),
        parser_from_ptr(current).unwrap(),
    ];
    for input in ["", "x", "あ", "あx", "\r\n", "x\r\nあ"] {
        for mode in 0..8 {
            let c = cfg(mode);
            let saved = format!("{c:?}");
            for offset in input
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(input.len()))
            {
                let mut shown = Vec::new();
                for parser in &parsers {
                    let mut state = ParseState::new(input, c.clone());
                    state.set_input(state.input().advance(offset));
                    let reply = parser.parse(&mut state);
                    shown.push((
                        reply_snapshot(reply),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                    ));
                }
                assert_eq!(shown[0], shown[1]);
            }
            assert_eq!(
                native_snapshot(reml_parse_run(
                    before,
                    &arg(input),
                    (&c as *const RunConfig).cast()
                )),
                native_snapshot(reml_parse_run(
                    current,
                    &arg(input),
                    (&c as *const RunConfig).cast()
                ))
            );
            assert_eq!(saved, format!("{c:?}"));
        }
    }
    drop(parsers);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
#[test]
fn terminal_success_eof_and_opaque_values_match_legacy_state_and_native_results() {
    compare(before_reml_parse_ok(), reml_parse_ok());
    compare(before_reml_parse_eof(), reml_parse_eof());
    compare(
        before_reml_parse_ok_value(std::ptr::null_mut()),
        reml_parse_ok_value(std::ptr::null_mut()),
    );
    for value in [
        unsafe { reml_box_i64(73) },
        unsafe { reml_box_bool(1) },
        box_string_from_str("あ\0x").ptr(),
        unit_value().ptr(),
    ] {
        let before = before_reml_parse_ok_value(value);
        let current = reml_parse_ok_value(value);
        if value != unit_value().ptr() {
            unsafe { dec_ref(value) };
        }
        compare(before, current);
    }
}
#[test]
fn terminal_failure_preserves_lossy_null_unaligned_and_cloned_errors() {
    for text in ["", "失敗\0あ", "\r\n"] {
        compare(
            before_reml_parse_fail(&arg(text)),
            reml_parse_fail(&arg(text)),
        );
    }
    let invalid = [0xffu8];
    for value in [
        reml_string_t {
            data: invalid.as_ptr(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: -1,
        },
    ] {
        compare(before_reml_parse_fail(&value), reml_parse_fail(&value));
    }
    compare(
        before_reml_parse_fail(std::ptr::null()),
        reml_parse_fail(std::ptr::null()),
    );
    let mut unaligned = vec![0u8; std::mem::size_of::<reml_string_t>() + 1];
    let pointer = unsafe { unaligned.as_mut_ptr().add(1).cast::<reml_string_t>() };
    unsafe {
        std::ptr::write_unaligned(pointer, arg("あ\0"));
    }
    compare(before_reml_parse_fail(pointer), reml_parse_fail(pointer));
    let error = ParseError::new(
        "保存済み\0error",
        InputPosition {
            byte: 19,
            line: 7,
            column: 3,
        },
    )
    .with_code("parse.fixture.saved")
    .with_source_dsl("fixture")
    .with_recover(
        RecoverMeta::collect(RecoverAction::Insert)
            .with_sync(Some(";".into()))
            .with_inserted("あ")
            .with_context("ctx"),
    )
    .with_expected_tokens(["あ", "x"])
    .with_note("note")
    .with_extension("nested", serde_json::json!({"x":[1,null,"あ"]}));
    let raw = parse_error_into_ptr(error.clone());
    let before = before_reml_parse_fail_error(raw);
    let current = reml_parse_fail_error(raw);
    reml_parse_error_release(raw);
    compare(before, current);
    let stale = parse_error_into_ptr(error);
    reml_parse_error_release(stale);
    compare(
        before_reml_parse_fail_error(stale),
        reml_parse_fail_error(stale),
    );
    compare(
        before_reml_parse_fail_error(std::ptr::null_mut()),
        reml_parse_fail_error(std::ptr::null_mut()),
    );
    let wrong = unsafe { reml_box_i64(2) };
    compare(
        before_reml_parse_fail_error(wrong.cast()),
        reml_parse_fail_error(wrong.cast()),
    );
    unsafe { dec_ref(wrong) };
}
#[test]
fn terminal_results_own_captures_and_errors_after_caller_and_parser_drop() {
    for size in [65_536, 8 * 1024 * 1024] {
        let source = "x".repeat(size);
        let value = box_string_from_str(&source).ptr();
        drop(source);
        let handles = [
            before_reml_parse_ok_value(value),
            reml_parse_ok_value(value),
        ];
        unsafe { dec_ref(value) };
        let mut held = Vec::new();
        for p in handles {
            let raw = reml_parse_run(p, &arg(""), std::ptr::null());
            assert!(!raw.value.is_null());
            assert!(raw.diagnostics.is_null());
            reml_parse_parser_release(p);
            held.push(raw);
        }
        for raw in held {
            let value = string_from_value(raw.value).unwrap();
            assert_eq!(value.len(), size);
            assert!(value.bytes().all(|b| b == b'x'));
            assert!(reml_parse_result_release(raw));
        }
    }
    for new in [false, true] {
        let raw = parse_error_into_ptr(
            ParseError::new(
                "ownedあ",
                InputPosition {
                    byte: 31,
                    line: 5,
                    column: 7,
                },
            )
            .with_code("parse.fixture.owner"),
        );
        let p = if new {
            reml_parse_fail_error(raw)
        } else {
            before_reml_parse_fail_error(raw)
        };
        reml_parse_error_release(raw);
        let result = reml_parse_run(p, &arg("input"), std::ptr::null());
        reml_parse_parser_release(p);
        let error = parse_error_ref_from_ptr(result.diagnostics.cast()).unwrap();
        assert_eq!(error.message, "ownedあ");
        assert_eq!(error.position.byte, 31);
        assert_eq!(error.code, Some("parse.fixture.owner"));
        assert!(reml_parse_result_release(result));
    }
}
#[test]
fn terminal_constructor_timing_comparison_preserves_ownership_and_clone_counts() {
    use std::{hint::black_box, time::Instant};
    let value = box_string_from_str("あ").ptr();
    let error = parse_error_into_ptr(ParseError::new(
        "failed",
        InputPosition {
            byte: 1,
            line: 1,
            column: 2,
        },
    ));
    for face in 0..4 {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut success = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let p = match (face, index) {
                        (0, 0) => before_reml_parse_ok(),
                        (0, _) => reml_parse_ok(),
                        (1, 0) => before_reml_parse_ok_value(black_box(value)),
                        (1, _) => reml_parse_ok_value(black_box(value)),
                        (2, 0) => before_reml_parse_fail_error(black_box(error)),
                        (2, _) => reml_parse_fail_error(black_box(error)),
                        (_, 0) => before_reml_parse_eof(),
                        (_, _) => reml_parse_eof(),
                    };
                    let raw = reml_parse_run(p, &arg(""), std::ptr::null());
                    success[index] += usize::from(!raw.value.is_null());
                    assert!(reml_parse_result_release(raw));
                    reml_parse_parser_release(p);
                }
                times[index] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_TERMINAL_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                times[0], times[1], success[0]
            );
        }
    }
    unsafe { dec_ref(value) };
    reml_parse_error_release(error);
}
