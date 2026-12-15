//! Compares nullable results, commit, state, plans, ownership, and timing with the seven original entry points.
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_fail,
    reml_parse_ok, reml_parse_ok_value, reml_parse_or, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run, reml_parse_then, reml_string_t,
};
use super::*;
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
extern "C" fn before_reml_parse_cut(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.cut();
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Cut { child }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_cut_here() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::cut_here().map(|_| unit_value()),
        primitive_runtime_plan(PlanNode::Commit),
    )
}

extern "C" fn before_reml_parse_attempt(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.attempt();
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Attempt { child }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_trace(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.trace();
    match shared {
        Some(plan) => parser_into_ptr_with_plan(parser, plan),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_opt(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.opt().map(|value| match value {
        Some(value) => ParseValue(canonical_parse_value_ptr(value)),
        None => ParseValue(unsafe { reml_box_char(OPTION_NONE_CHAR_SENTINEL) }),
    });
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Optional { child }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_lookahead(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.lookahead();
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Lookahead { child }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_not_followed_by(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.not_followed_by().map(|_| unit_value());
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::NotFollowedBy {
                child,
                expected: "not followed by parser".into(),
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
                        format!("{:?}", state.run_config),
                        state.recovered,
                        state.memo.len(),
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

type Constructor = extern "C" fn(*mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn constructors() -> [(Constructor, Constructor); 6] {
    [
        (before_reml_parse_cut, reml_parse_cut),
        (before_reml_parse_attempt, reml_parse_attempt),
        (before_reml_parse_trace, reml_parse_trace),
        (before_reml_parse_opt, reml_parse_opt),
        (before_reml_parse_lookahead, reml_parse_lookahead),
        (
            before_reml_parse_not_followed_by,
            reml_parse_not_followed_by,
        ),
    ]
}
#[test]
fn unary_controls_match_legacy_children_unit_none_and_null_across_utf8_and_config() {
    let value = unsafe { reml_box_i64(73) };
    let fail = reml_parse_fail(&arg("failure"));
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        fail,
        before_reml_parse_cut(fail),
        reml_parse_char(OPTION_NONE_CHAR_SENTINEL),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    for (before, current) in constructors() {
        for &child in &children {
            compare(before(child), current(child));
        }
    }
    compare(before_reml_parse_cut_here(), reml_parse_cut_here());
    for child in children {
        if !child.is_null() {
            reml_parse_parser_release(child);
        }
    }
}
fn flags(raw: *mut reml_parse_parser_t, input: &str) -> (bool, bool, bool, usize) {
    let parser = parser_from_ptr(raw).unwrap();
    let mut state = ParseState::new(input, RunConfig::default());
    let reply = parser.parse(&mut state);
    let flags = match &reply {
        Reply::Ok {
            consumed,
            committed,
            ..
        } => (true, *consumed, *committed),
        Reply::Err {
            consumed,
            committed,
            ..
        } => (false, *consumed, *committed),
    };
    let offset = state.input().position().byte;
    let _ = reply_snapshot(reply);
    (flags.0, flags.1, flags.2, offset)
}
#[test]
fn cut_attempt_and_lookahead_preserve_consumption_and_commit_and_optional_stays_nullable() {
    let scalar = reml_parse_char('あ' as u32);
    let fail = reml_parse_fail(&arg("failure"));
    let consumed_fail = reml_parse_then(scalar, fail);
    let committed = before_reml_parse_cut(consumed_fail);
    for (before, current) in constructors() {
        for child in [consumed_fail, committed] {
            compare(before(child), current(child));
        }
    }
    for ctor in [before_reml_parse_cut as Constructor, reml_parse_cut] {
        let p = ctor(scalar);
        assert_eq!(flags(p, "あ"), (true, true, false, 3));
        reml_parse_parser_release(p);
        let p = ctor(fail);
        assert_eq!(flags(p, ""), (false, false, true, 0));
        reml_parse_parser_release(p);
    }
    for ctor in [before_reml_parse_attempt as Constructor, reml_parse_attempt] {
        let p = ctor(consumed_fail);
        assert_eq!(flags(p, "あ"), (false, false, false, 0));
        let alternative = reml_parse_or(p, scalar);
        assert_eq!(flags(alternative, "あ"), (true, true, false, 3));
        reml_parse_parser_release(alternative);
        reml_parse_parser_release(p);
        let p = ctor(committed);
        // Reply consumption and commit are separate from the state's offset. The original then restores the offset if the right parser fails.
        assert_eq!(flags(p, "あ"), (false, true, true, 0));
        reml_parse_parser_release(p);
    }
    for ctor in [
        before_reml_parse_lookahead as Constructor,
        reml_parse_lookahead,
    ] {
        let p = ctor(scalar);
        assert_eq!(flags(p, "あ"), (true, false, false, 0));
        reml_parse_parser_release(p);
        let p = ctor(committed);
        assert_eq!(flags(p, "あ"), (false, false, true, 0));
        reml_parse_parser_release(p);
    }
    for ctor in [
        before_reml_parse_not_followed_by as Constructor,
        reml_parse_not_followed_by,
    ] {
        for (child, input, expected) in [
            (scalar, "あ", (false, false, false, 0)),
            (fail, "", (true, false, false, 0)),
            (consumed_fail, "あ", (false, true, false, 0)),
            (committed, "あ", (false, true, true, 0)),
        ] {
            let p = ctor(child);
            assert_eq!(flags(p, input), expected);
            reml_parse_parser_release(p);
        }
    }
    for ctor in [
        before_reml_parse_cut_here as extern "C" fn() -> *mut reml_parse_parser_t,
        reml_parse_cut_here,
    ] {
        let p = ctor();
        assert_eq!(flags(p, "あ"), (true, false, true, 0));
        reml_parse_parser_release(p);
    }
    let unit = reml_parse_ok();
    for ctor in [before_reml_parse_opt as Constructor, reml_parse_opt] {
        for (child, none) in [(unit, false), (fail, true)] {
            let p = ctor(child);
            let parser = parser_from_ptr(p).unwrap();
            let mut state = ParseState::new("", RunConfig::default());
            match parser.parse(&mut state) {
                Reply::Ok { value, .. } => {
                    assert_eq!(
                        value.ptr().is_null(),
                        !none,
                        "Some Unitは旧NULL射影、Noneは旧Char marker"
                    );
                    if none {
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                Reply::Err { .. } => panic!("optionalの非消費failureは成功"),
            }
            reml_parse_parser_release(p);
        }
    }
    for p in [scalar, fail, consumed_fail, committed, unit] {
        reml_parse_parser_release(p);
    }
}
#[test]
fn unary_results_survive_release_of_values_children_input_and_parser() {
    for (before, current) in constructors() {
        let value = unsafe { reml_box_i64(81) };
        let child = reml_parse_ok_value(value);
        unsafe { dec_ref(value) };
        let a = before(child);
        let b = current(child);
        reml_parse_parser_release(child);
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
fn sixty_four_unary_controls_match_legacy_state_and_results_on_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for (before, current) in constructors() {
                let mut a = reml_parse_ok();
                let mut b = reml_parse_ok();
                for _ in 0..64 {
                    let na = before(a);
                    let nb = current(b);
                    reml_parse_parser_release(a);
                    reml_parse_parser_release(b);
                    a = na;
                    b = nb;
                }
                compare(a, b);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn unary_control_timing_comparison_preserves_shared_and_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let shared = reml_parse_char('あ' as u32);
    let legacy = reml_parse_fail(&arg("failure"));
    for (face, (before, current)) in constructors().into_iter().enumerate() {
        for (kind, child) in [shared, legacy].into_iter().enumerate() {
            for round in 0..5 {
                let mut times = [0u128; 2];
                let mut successes = [0usize; 2];
                for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                    let start = Instant::now();
                    for _ in 0..2000 {
                        let p = if i == 0 {
                            before(black_box(child))
                        } else {
                            current(black_box(child))
                        };
                        let raw = reml_parse_run(p, &arg("あ"), std::ptr::null());
                        successes[i] += usize::from(!raw.value.is_null());
                        assert!(reml_parse_result_release(raw));
                        reml_parse_parser_release(p);
                    }
                    times[i] = start.elapsed().as_nanos();
                }
                assert_eq!(successes[0], successes[1]);
                println!("CMR_UNARY_PERF face={face} kind={kind} round={round} before_ns={} current_ns={} success={}",times[0],times[1],successes[0]);
            }
        }
    }
    reml_parse_parser_release(shared);
    reml_parse_parser_release(legacy);
}
