//! Compares plans and span tuples with the original discard-repeat, trim, and token parsers.
use super::runtime_plans::binary_runtime_plan;
use super::*;
pub extern "C" fn before_reml_std_parse_skip_many_v1(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.many().map(|_| unit_value());
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min: 0,
                max: None,
                discard: true,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

pub extern "C" fn before_reml_std_parse_trim_v1(
    _space: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let space_plan = runtime_plan_from_ptr(_space);
    let parser_plan = runtime_plan_from_ptr(_parser);
    let space = match parser_from_ptr(_space) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::padded(parser, space);
    match (space_plan, parser_plan) {
        (Some(space), Some(body)) => parser_into_ptr_with_plan(parser, {
            let leading = binary_runtime_plan(space.clone(), body, |left, right| {
                PlanNode::SkipLeft { left, right }
            });
            binary_runtime_plan(leading, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            })
        }),
        _ => parser_into_ptr(parser),
    }
}

pub extern "C" fn before_reml_std_parse_trim_with_v1(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser_plan = runtime_plan_from_ptr(_parser);
    let space_plan = runtime_plan_from_ptr(_space);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let space = match parser_from_ptr(_space) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::padded(parser, space);
    match (space_plan, parser_plan) {
        (Some(space), Some(body)) => parser_into_ptr_with_plan(parser, {
            let leading = binary_runtime_plan(space.clone(), body, |left, right| {
                PlanNode::SkipLeft { left, right }
            });
            binary_runtime_plan(leading, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            })
        }),
        _ => parser_into_ptr(parser),
    }
}

pub extern "C" fn before_reml_std_parse_token_v1(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let space = match parser_from_ptr(_space) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let lexeme = combinator::lexeme(Some(space), combinator::spanned(parser));
    parser_into_ptr(lexeme.map(|(value, span)| {
        let span_value = make_span(
            span.start.byte as i64,
            span.start.line as i64,
            span.start.column as i64,
            span.end.byte as i64,
            span.end.line as i64,
            span.end.column as i64,
        );
        let mut items = [value.ptr(), span_value];
        let tuple = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
        ParseValue(tuple)
    }))
}
use crate::parse::combinator::{ParseState, Reply};
use crate::run_config::RunConfig;
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
type Factory = fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 3] {
    [
        (
            |p, s| before_reml_std_parse_trim_v1(s, p),
            |p, s| reml_std_parse_trim_v1(s, p),
        ),
        (
            |p, s| before_reml_std_parse_trim_with_v1(p, s),
            |p, s| reml_std_parse_trim_with_v1(p, s),
        ),
        (
            |p, s| before_reml_std_parse_token_v1(p, s),
            |p, s| reml_std_parse_token_v1(p, s),
        ),
    ]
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
            let shown = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let snapshot = format!(
                "{shown}:{span:?}:{:?}:{consumed}:{committed}",
                rest.position()
            );
            if !value.ptr().is_null() && value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            snapshot
        }
        failed @ Reply::Err { .. } => format!("{failed:?}"),
    }
}
fn native_snapshot(raw: reml_parse_result_t) -> String {
    let shown = format!(
        "{:?}:{:?}",
        ParseValue(raw.value),
        parse_error_ref_from_ptr(raw.diagnostics.cast())
    );
    assert!(reml_parse_result_release(raw));
    shown
}
fn compare(a: *mut reml_parse_parser_t, b: *mut reml_parse_parser_t) {
    assert_eq!(a.is_null(), b.is_null());
    if a.is_null() {
        return;
    }
    assert_eq!(
        runtime_plan_from_ptr(a).map(|h| serde_json::to_value(h.plan()).unwrap()),
        runtime_plan_from_ptr(b).map(|h| serde_json::to_value(h.plan()).unwrap())
    );
    let parsers = [parser_from_ptr(a).unwrap(), parser_from_ptr(b).unwrap()];
    for input in ["", "あ", " あ", "あ ", "  あ  ", "ああ", "あx", "\r\nあ"] {
        for mode in 0..8 {
            let mut config = RunConfig {
                require_eof: mode & 1 != 0,
                packrat: mode & 2 != 0,
                ..RunConfig::default()
            };
            if mode & 4 != 0 {
                config.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
            }
            let saved = format!("{config:?}");
            for offset in input
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(input.len()))
            {
                let snapshots = parsers.each_ref().map(|p| {
                    let mut state = ParseState::new(input, config.clone());
                    state.set_input(state.input().advance(offset));
                    let reply = p.parse(&mut state);
                    (
                        reply_snapshot(reply),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                        state.recovered,
                        state.memo.len(),
                        state.space().map(|s| s.id()),
                    )
                });
                assert_eq!(snapshots[0], snapshots[1]);
            }
            assert_eq!(
                native_snapshot(reml_parse_run(
                    a,
                    &arg(input),
                    (&config as *const RunConfig).cast()
                )),
                native_snapshot(reml_parse_run(
                    b,
                    &arg(input),
                    (&config as *const RunConfig).cast()
                ))
            );
            assert_eq!(saved, format!("{config:?}"));
        }
    }
    drop(parsers);
    reml_parse_parser_release(a);
    reml_parse_parser_release(b);
}
#[test]
fn trim_and_token_preserve_child_lookup_order_whitespace_scope_and_span_tuple() {
    let body = reml_parse_char('あ' as u32);
    let space = reml_parse_char(' ' as u32);
    let children = [
        body,
        space,
        parser_into_ptr(parser_from_ptr(body).unwrap()),
        std::ptr::null_mut(),
    ];
    for (before, current) in factories() {
        for &p in &children {
            for &s in &children {
                compare(before(p, s), current(p, s));
            }
        }
    }
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn discard_repeat_preserves_shared_and_legacy_state_and_rejection() {
    let body = reml_parse_char('あ' as u32);
    let unit = reml_parse_ok();
    let children = [
        body,
        unit,
        parser_into_ptr(parser_from_ptr(body).unwrap()),
        std::ptr::null_mut(),
    ];
    for &p in &children {
        compare(
            before_reml_std_parse_skip_many_v1(p),
            reml_std_parse_skip_many_v1(p),
        );
    }
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn trim_and_token_reject_first_null_without_reading_later_parsers() {
    let null = std::ptr::null_mut();
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    for f in [
        before_reml_std_parse_trim_v1,
        reml_std_parse_trim_v1,
        before_reml_std_parse_trim_with_v1,
        reml_std_parse_trim_with_v1,
        before_reml_std_parse_token_v1,
        reml_std_parse_token_v1,
    ] {
        assert!(f(null, unreadable).is_null());
    }
}
#[test]
fn token_value_and_span_survive_release_of_caller_input_and_children() {
    let body = reml_parse_char('あ' as u32);
    let space = reml_parse_char(' ' as u32);
    let parsers = [
        before_reml_std_parse_token_v1(body, space),
        reml_std_parse_token_v1(body, space),
    ];
    reml_parse_parser_release(body);
    reml_parse_parser_release(space);
    let source = format!("あ{}", " ".repeat(65536));
    let results = parsers.map(|p| reml_parse_run(p, &arg(&source), std::ptr::null()));
    drop(source);
    for p in parsers {
        reml_parse_parser_release(p);
    }
    assert_eq!(native_snapshot(results[0]), native_snapshot(results[1]));
}
