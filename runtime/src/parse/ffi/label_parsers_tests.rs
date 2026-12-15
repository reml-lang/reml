//! Compares argument order, names, input boundaries, child ownership, plans, diagnostics, and timing with the original.
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_fail,
    reml_parse_ok, reml_parse_ok_value, reml_parse_parser_release, reml_parse_result_release,
    reml_parse_run, unit_value, ParseValue,
};
use super::*;
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
extern "C" fn before_reml_parse_label(
    _name: *const reml_string_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let name = string_from_ptr(_name);
    let legacy_name = name.clone();
    let parser = combinator::label(legacy_name, parser);
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Label {
                child,
                expected: name,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_label_with(
    _parser: *mut reml_parse_parser_t,
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let name = string_from_ptr(_name);
    let legacy_name = name.clone();
    let parser = combinator::label(legacy_name, parser);
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Label {
                child,
                expected: name,
            }),
        ),
        None => parser_into_ptr(parser),
    }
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
fn reply_snapshot(reply: Reply<ParseValue>) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            rest,
            consumed,
            committed,
        } => {
            let rendered = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let shown = format!(
                "{rendered}:{span:?}:{:?}:{:?}:{consumed}:{committed}",
                rest.position(),
                rest.remaining()
            );
            if !value.ptr().is_null() && value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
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
    assert_eq!(
        runtime_plan_from_ptr(before).map(|h| serde_json::to_value(h.plan()).unwrap()),
        runtime_plan_from_ptr(current).map(|h| serde_json::to_value(h.plan()).unwrap())
    );
    let parsers = [
        parser_from_ptr(before).unwrap(),
        parser_from_ptr(current).unwrap(),
    ];
    for input in ["", "あ", "あx", "x", "\r\nあ", "x\r\nあ"] {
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
fn label_argument_orders_match_legacy_names_utf8_offsets_and_diagnostics() {
    let value = unsafe { reml_box_i64(73) };
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_ok(),
        reml_parse_fail(&arg("source")),
        reml_parse_ok_value(value),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    let invalid = [0xffu8];
    for child in children {
        for name in [
            arg(""),
            arg("item"),
            arg("あ\0name"),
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
            compare(
                before_reml_parse_label(&name, child),
                reml_parse_label(&name, child),
            );
            compare(
                before_reml_parse_label_with(child, &name),
                reml_parse_label_with(child, &name),
            );
        }
        compare(
            before_reml_parse_label(std::ptr::null(), child),
            reml_parse_label(std::ptr::null(), child),
        );
        compare(
            before_reml_parse_label_with(child, std::ptr::null()),
            reml_parse_label_with(child, std::ptr::null()),
        );
        if !child.is_null() {
            reml_parse_parser_release(child);
        }
    }
    // Reject a null parser before reading the name.
    let unreadable = std::ptr::dangling::<reml_string_t>();
    assert!(reml_parse_label(unreadable, std::ptr::null_mut()).is_null());
    assert!(reml_parse_label_with(std::ptr::null_mut(), unreadable).is_null());
}
#[test]
fn label_plan_and_nested_values_outlive_names_children_and_caller() {
    for face in 0..2 {
        let value = unsafe { reml_box_i64(81) };
        let child = reml_parse_ok_value(value);
        unsafe { dec_ref(value) };
        let name = "名前\0owned".to_owned();
        let pair = if face == 0 {
            (
                before_reml_parse_label(&arg(&name), child),
                reml_parse_label(&arg(&name), child),
            )
        } else {
            (
                before_reml_parse_label_with(child, &arg(&name)),
                reml_parse_label_with(child, &arg(&name)),
            )
        };
        drop(name);
        reml_parse_parser_release(child);
        compare(pair.0, pair.1);
    }
    let source = "label".repeat(13_107);
    let child = reml_parse_char('あ' as u32);
    let pair = (
        before_reml_parse_label(&arg(&source), child),
        reml_parse_label(&arg(&source), child),
    );
    drop(source);
    reml_parse_parser_release(child);
    compare(pair.0, pair.1);
    for new in [false, true] {
        let child = reml_parse_char('あ' as u32);
        let p = if new {
            reml_parse_label(&arg("期待"), child)
        } else {
            before_reml_parse_label(&arg("期待"), child)
        };
        reml_parse_parser_release(child);
        let raw = reml_parse_run(p, &arg("x"), std::ptr::null());
        reml_parse_parser_release(p);
        let error = parse_error_ref_from_ptr(raw.diagnostics.cast()).unwrap();
        assert!(format!("{error:?}").contains("期待"));
        assert!(reml_parse_result_release(raw));
    }
}
#[test]
fn label_timing_comparison_preserves_owned_shared_and_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_fail(&arg("failure")),
    ];
    for (face, child) in children.into_iter().enumerate() {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut success = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let p = if i == 0 {
                        before_reml_parse_label(&arg("item"), black_box(child))
                    } else {
                        reml_parse_label(&arg("item"), black_box(child))
                    };
                    let raw = reml_parse_run(p, &arg("あ"), std::ptr::null());
                    success[i] += usize::from(!raw.value.is_null());
                    assert!(reml_parse_result_release(raw));
                    reml_parse_parser_release(p);
                }
                times[i] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_LABEL_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                times[0], times[1], success[0]
            );
        }
        reml_parse_parser_release(child);
    }
}
