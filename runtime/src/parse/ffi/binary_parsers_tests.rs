//! Compares four original entry points for child extraction, native tuple results, commit and fallback, shared plans, ownership, and timing.
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_box_i64, reml_parse_attempt, reml_parse_char,
    reml_parse_cut, reml_parse_fail, reml_parse_ok, reml_parse_ok_value, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run, reml_string_t, unit_value,
};
use super::*;
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
extern "C" fn before_reml_parse_then(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_lhs).zip(runtime_plan_from_ptr(_rhs));
    let lhs = match parser_from_ptr(_lhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let rhs = match parser_from_ptr(_rhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = lhs.then(rhs).map(|(lhs_value, rhs_value)| {
        let mut items = [
            canonical_parse_value_ptr(lhs_value),
            canonical_parse_value_ptr(rhs_value),
        ];
        let tuple = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
        ParseValue(tuple)
    });
    match shared {
        Some((left, right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| PlanNode::Then { left, right }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_skip_l(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_lhs).zip(runtime_plan_from_ptr(_rhs));
    let lhs = match parser_from_ptr(_lhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let rhs = match parser_from_ptr(_rhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = lhs.skip_l(rhs);
    match shared {
        Some((left, right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| PlanNode::SkipLeft {
                left,
                right,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_skip_r(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_lhs).zip(runtime_plan_from_ptr(_rhs));
    let lhs = match parser_from_ptr(_lhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let rhs = match parser_from_ptr(_rhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = lhs.skip_r(rhs);
    match shared {
        Some((left, right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| PlanNode::SkipRight {
                left,
                right,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_or(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_lhs).zip(runtime_plan_from_ptr(_rhs));
    let lhs = match parser_from_ptr(_lhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let rhs = match parser_from_ptr(_rhs) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = lhs.or(rhs);
    match shared {
        Some((left, right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| PlanNode::Choice {
                alternatives: vec![left, right],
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

type Constructor =
    extern "C" fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn constructors() -> [(Constructor, Constructor); 4] {
    [
        (before_reml_parse_then, reml_parse_then),
        (before_reml_parse_skip_l, reml_parse_skip_l),
        (before_reml_parse_skip_r, reml_parse_skip_r),
        (before_reml_parse_or, reml_parse_or),
    ]
}
#[test]
fn binary_combinations_match_legacy_utf8_offsets_config_plans_and_native_results() {
    let value = unsafe { reml_box_i64(73) };
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_char('x' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        reml_parse_fail(&arg("failure")),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    for (before, current) in constructors() {
        for &left in &children {
            for &right in &children {
                compare(before(left, right), current(left, right));
            }
        }
        let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
        assert!(before(std::ptr::null_mut(), unreadable).is_null());
        assert!(current(std::ptr::null_mut(), unreadable).is_null());
    }
    for child in children {
        if !child.is_null() {
            reml_parse_parser_release(child);
        }
    }
}
#[test]
fn binary_commit_and_attempt_preserve_choices_and_owned_children_after_caller_release() {
    for attempted in [false, true] {
        let failure = reml_parse_fail(&arg("committed"));
        let cut = reml_parse_cut(failure);
        reml_parse_parser_release(failure);
        let left = if attempted {
            let p = reml_parse_attempt(cut);
            reml_parse_parser_release(cut);
            p
        } else {
            cut
        };
        let right = reml_parse_ok();
        let a = before_reml_parse_or(left, right);
        let b = reml_parse_or(left, right);
        reml_parse_parser_release(left);
        reml_parse_parser_release(right);
        for p in [a, b] {
            let raw = reml_parse_run(p, &arg(""), std::ptr::null());
            assert!(raw.value.is_null(), "cutのcommitはattemptでも消えない");
            assert!(reml_parse_result_release(raw));
        }
        compare(a, b);
    }
    for (before, current) in constructors() {
        let value = unsafe { reml_box_i64(81) };
        let left = reml_parse_ok_value(value);
        unsafe { dec_ref(value) };
        let right = reml_parse_ok();
        let a = before(left, right);
        let b = current(left, right);
        reml_parse_parser_release(left);
        reml_parse_parser_release(right);
        let source = "x".repeat(8 * 1024 * 1024);
        let results = [
            reml_parse_run(a, &arg(&source), std::ptr::null()),
            reml_parse_run(b, &arg(&source), std::ptr::null()),
        ];
        drop(source);
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
        assert_eq!(native_snapshot(results[0]), native_snapshot(results[1]));
    }
}
#[test]
fn sixty_four_levels_match_legacy_state_and_results_on_a_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for (before, current) in constructors() {
                let mut a = reml_parse_ok();
                let mut b = reml_parse_ok();
                let unit = reml_parse_ok();
                for _ in 0..64 {
                    let na = before(a, unit);
                    let nb = current(b, unit);
                    reml_parse_parser_release(a);
                    reml_parse_parser_release(b);
                    a = na;
                    b = nb;
                }
                reml_parse_parser_release(unit);
                compare(a, b);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn binary_constructor_and_run_comparison_preserves_shared_and_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let left = reml_parse_char('あ' as u32);
    let right = reml_parse_ok();
    let legacy = reml_parse_fail(&arg("failure"));
    for (face, (before, current)) in constructors().into_iter().enumerate() {
        for (kind, rhs) in [right, legacy].into_iter().enumerate() {
            for round in 0..5 {
                let mut times = [0u128; 2];
                let mut success = [0usize; 2];
                for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                    let start = Instant::now();
                    for _ in 0..2000 {
                        let p = if i == 0 {
                            before(black_box(left), rhs)
                        } else {
                            current(black_box(left), rhs)
                        };
                        let raw = reml_parse_run(p, &arg("あ"), std::ptr::null());
                        success[i] += usize::from(!raw.value.is_null());
                        assert!(reml_parse_result_release(raw));
                        reml_parse_parser_release(p);
                    }
                    times[i] = start.elapsed().as_nanos();
                }
                assert_eq!(success[0], success[1]);
                println!("CMR_BINARY_PERF face={face} kind={kind} round={round} before_ns={} current_ns={} success={}",times[0],times[1],success[0]);
            }
        }
    }
    for p in [left, right, legacy] {
        reml_parse_parser_release(p);
    }
}
