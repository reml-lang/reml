//! Compares rejection order, scope, and plans with the six original whitespace entry points.
use super::*;
pub extern "C" fn before_reml_parse_lexeme(
    _space: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let space = match parser_from_ptr(_space) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    parser_into_ptr(combinator::lexeme(space, parser))
}

pub extern "C" fn before_reml_parse_lexeme_with(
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
    parser_into_ptr(combinator::lexeme(space, parser))
}

pub extern "C" fn before_reml_parse_padded(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser).zip(runtime_plan_from_ptr(_space));
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let space = match parser_from_ptr(_space) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::padded(parser, space);
    match shared {
        Some((body, whitespace)) => {
            let leading = binary_runtime_plan(whitespace.clone(), body, |left, right| {
                PlanNode::SkipLeft { left, right }
            });
            parser_into_ptr_with_plan(
                parser,
                binary_runtime_plan(leading, whitespace, |left, right| PlanNode::SkipRight {
                    left,
                    right,
                }),
            )
        }
        None => parser_into_ptr(parser),
    }
}

pub extern "C" fn before_reml_parse_sync_to(
    _sync: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_sync);
    let sync = match parser_from_ptr(_sync) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::sync_to(sync).map(|_| unit_value());
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |sync| PlanNode::SyncTo { sync }),
        ),
        None => parser_into_ptr(parser),
    }
}

pub extern "C" fn before_reml_parse_with_space(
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
    parser_into_ptr(parser.with_space(space))
}

pub extern "C" fn before_reml_parse_space_id(_parser: *mut reml_parse_parser_t) -> i64 {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return 0,
    };
    i64::from(parser.id().as_u32())
}
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_parse_char, reml_parse_ok, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run, reml_string_t, ParseValue,
};
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
type Factory = fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 5] {
    [
        (
            |p, s| before_reml_parse_lexeme(s, p),
            |p, s| reml_parse_lexeme(s, p),
        ),
        (
            |p, s| before_reml_parse_lexeme_with(p, s),
            |p, s| reml_parse_lexeme_with(p, s),
        ),
        (
            |p, s| before_reml_parse_padded(p, s),
            |p, s| reml_parse_padded(p, s),
        ),
        (
            |_, s| before_reml_parse_sync_to(s),
            |_, s| reml_parse_sync_to(s),
        ),
        (
            |p, s| before_reml_parse_with_space(p, s),
            |p, s| reml_parse_with_space(p, s),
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
            if value.ptr() != unit_value().ptr() && !value.ptr().is_null() {
                unsafe { dec_ref(value.ptr()) };
            }
            snapshot
        }
        failed @ Reply::Err { .. } => format!("{failed:?}"),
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
#[test]
fn space_combinations_preserve_scope_utf8_offsets_shared_plans_and_native_results() {
    let body = reml_parse_char('あ' as u32);
    let whitespace = reml_parse_char(' ' as u32);
    let children = [
        body,
        whitespace,
        reml_parse_ok(),
        parser_into_ptr(parser_from_ptr(body).unwrap()),
        std::ptr::null_mut(),
    ];
    for (before, current) in factories() {
        for &p in &children {
            for &s in &children {
                let a = before(p, s);
                let b = current(p, s);
                assert_eq!(a.is_null(), b.is_null());
                if a.is_null() {
                    continue;
                }
                assert_eq!(
                    runtime_plan_from_ptr(a).map(|h| serde_json::to_value(h.plan()).unwrap()),
                    runtime_plan_from_ptr(b).map(|h| serde_json::to_value(h.plan()).unwrap())
                );
                let parsers = [parser_from_ptr(a).unwrap(), parser_from_ptr(b).unwrap()];
                for input in ["", "あ", " あ", "あ ", "  あ  ", "xあ", "あx", "\r\nあ"] {
                    for mode in 0..8 {
                        let mut cfg = RunConfig {
                            require_eof: mode & 1 != 0,
                            packrat: mode & 2 != 0,
                            ..RunConfig::default()
                        };
                        if mode & 4 != 0 {
                            cfg.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
                        }
                        let saved = format!("{cfg:?}");
                        for offset in input
                            .char_indices()
                            .map(|(i, _)| i)
                            .chain(std::iter::once(input.len()))
                        {
                            let mut replies = Vec::new();
                            for parser in &parsers {
                                let mut state = ParseState::new(input, cfg.clone());
                                state.set_input(state.input().advance(offset));
                                let reply = parser.parse(&mut state);
                                replies.push((
                                    reply_snapshot(reply),
                                    state.input().position(),
                                    format!("{:?}", state.take_diagnostics()),
                                    state.recovered,
                                    state.memo.len(),
                                    state.space().map(|p| p.id()),
                                ));
                            }
                            assert_eq!(replies[0], replies[1]);
                        }
                        assert_eq!(
                            native_snapshot(reml_parse_run(
                                a,
                                &arg(input),
                                (&cfg as *const RunConfig).cast()
                            )),
                            native_snapshot(reml_parse_run(
                                b,
                                &arg(input),
                                (&cfg as *const RunConfig).cast()
                            ))
                        );
                        assert_eq!(saved, format!("{cfg:?}"));
                    }
                }
                drop(parsers);
                reml_parse_parser_release(a);
                reml_parse_parser_release(b);
            }
        }
    }
    for p in children {
        assert_eq!(before_reml_parse_space_id(p), reml_parse_space_id(p));
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn space_abi_rejects_first_null_without_reading_later_parsers() {
    let null = std::ptr::null_mut();
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    for constructor in [
        before_reml_parse_lexeme,
        reml_parse_lexeme,
        before_reml_parse_lexeme_with,
        reml_parse_lexeme_with,
        before_reml_parse_padded,
        reml_parse_padded,
        before_reml_parse_with_space,
        reml_parse_with_space,
    ] {
        assert!(constructor(null, unreadable).is_null());
    }
    assert!(before_reml_parse_sync_to(null).is_null());
    assert!(reml_parse_sync_to(null).is_null());
    assert_eq!(before_reml_parse_space_id(null), 0);
    assert_eq!(reml_parse_space_id(null), 0);
}
#[test]
fn space_outputs_remain_owned_after_caller_releases_children_input_and_parser() {
    let body = reml_parse_char('あ' as u32);
    let whitespace = reml_parse_char(' ' as u32);
    let parsers =
        factories().map(|(before, current)| (before(body, whitespace), current(body, whitespace)));
    reml_parse_parser_release(body);
    reml_parse_parser_release(whitespace);
    for (a, b) in parsers {
        let source = format!("あ{}", " ".repeat(65536));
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
