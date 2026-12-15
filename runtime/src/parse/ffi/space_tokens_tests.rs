//! Compares null diagnostics, read order, and shared plans with the original symbol and keyword parsers.
use super::*;
pub extern "C" fn before_reml_parse_symbol(
    _space: *mut reml_parse_parser_t,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    if _space.is_null() {
        return invalid_text_parser("symbol: space parserが必要です");
    }
    let text = string_from_ptr(_text);
    let shared_space = runtime_plan_from_ptr(_space);
    let space = parser_from_ptr(_space).map(parser_as_unit);
    let parser = combinator::symbol(space, text.clone()).map(|_| unit_value());
    let literal = unitize_runtime_plan(primitive_runtime_plan(PlanNode::Literal { text }));
    if let Some(space) = shared_space {
        parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(literal, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            }),
        )
    } else {
        parser_into_ptr(parser)
    }
}

pub extern "C" fn before_reml_parse_symbol_with(
    _text: *const reml_string_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    if _space.is_null() {
        return invalid_text_parser("symbolWith: space parserが必要です");
    }
    let text = string_from_ptr(_text);
    let shared_space = runtime_plan_from_ptr(_space);
    let space = parser_from_ptr(_space).map(parser_as_unit);
    let parser = combinator::symbol(space, text.clone()).map(|_| unit_value());
    let literal = unitize_runtime_plan(primitive_runtime_plan(PlanNode::Literal { text }));
    if let Some(space) = shared_space {
        parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(literal, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            }),
        )
    } else {
        parser_into_ptr(parser)
    }
}

pub extern "C" fn before_reml_parse_keyword(
    _space: *mut reml_parse_parser_t,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let Some(space) = parser_from_ptr(_space) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(combinator::keyword(Some(parser_as_unit(space)), text).map(|_| unit_value()))
}

pub extern "C" fn before_reml_parse_keyword_with(
    _text: *const reml_string_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let Some(space) = parser_from_ptr(_space) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(combinator::keyword(Some(parser_as_unit(space)), text).map(|_| unit_value()))
}
use super::super::{
    parse_error_ref_from_ptr, reml_parse_char, reml_parse_ok, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_result_t, reml_parse_run, ParseValue,
};
use crate::run_config::RunConfig;
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
type Factory = fn(*mut reml_parse_parser_t, *const reml_string_t) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 4] {
    [
        (
            |s, t| before_reml_parse_symbol(s, t),
            |s, t| reml_parse_symbol(s, t),
        ),
        (
            |s, t| before_reml_parse_symbol_with(t, s),
            |s, t| reml_parse_symbol_with(t, s),
        ),
        (
            |s, t| before_reml_parse_keyword(s, t),
            |s, t| reml_parse_keyword(s, t),
        ),
        (
            |s, t| before_reml_parse_keyword_with(t, s),
            |s, t| reml_parse_keyword_with(t, s),
        ),
    ]
}
fn snapshot(result: reml_parse_result_t) -> String {
    let shown = format!(
        "{:?}:{:?}",
        ParseValue(result.value),
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    shown
}
#[test]
fn symbol_and_keyword_preserve_carrier_boundaries_trailing_space_and_shared_plans() {
    let space = reml_parse_char(' ' as u32);
    let children = [space, reml_parse_ok(), std::ptr::null_mut()];
    let bad = [0xff, 0xfe];
    let invalid_utf8 = reml_string_t {
        data: bad.as_ptr(),
        length: 2,
    };
    let negative = reml_string_t {
        data: std::ptr::dangling(),
        length: -1,
    };
    let absent = reml_string_t {
        data: std::ptr::null(),
        length: 1,
    };
    let valid = arg("あ");
    let mut buffer = vec![0u8; std::mem::size_of::<reml_string_t>() + 1];
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&valid as *const reml_string_t).cast::<u8>(),
            buffer.as_mut_ptr().add(1),
            std::mem::size_of::<reml_string_t>(),
        );
    }
    let unaligned = unsafe { buffer.as_ptr().add(1).cast::<reml_string_t>() };
    for (before, current) in factories() {
        for &child in &children {
            for text in [
                std::ptr::null(),
                &arg(""),
                &arg("if"),
                &valid,
                &invalid_utf8,
                &negative,
                &absent,
                unaligned,
            ] {
                let a = before(child, text);
                let b = current(child, text);
                assert_eq!(a.is_null(), b.is_null());
                if a.is_null() {
                    continue;
                }
                assert_eq!(
                    runtime_plan_from_ptr(a).map(|h| serde_json::to_value(h.plan()).unwrap()),
                    runtime_plan_from_ptr(b).map(|h| serde_json::to_value(h.plan()).unwrap())
                );
                for input in [
                    "", "if", "if ", "ifx", "if_", "ifあ", "あ", "あ ", "あx", " iff", "�",
                ] {
                    for mode in 0..4 {
                        let config = RunConfig {
                            require_eof: mode & 1 != 0,
                            packrat: mode & 2 != 0,
                            ..RunConfig::default()
                        };
                        assert_eq!(
                            snapshot(reml_parse_run(
                                a,
                                &arg(input),
                                (&config as *const RunConfig).cast()
                            )),
                            snapshot(reml_parse_run(
                                b,
                                &arg(input),
                                (&config as *const RunConfig).cast()
                            ))
                        );
                    }
                }
                reml_parse_parser_release(a);
                reml_parse_parser_release(b);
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
fn symbol_requires_the_space_parser_to_succeed_without_a_shared_plan() {
    let registered_space = reml_parse_char(' ' as u32);
    let legacy_space = parser_into_ptr(parser_from_ptr(registered_space).unwrap());
    for (_, make_symbol) in factories().into_iter().take(2) {
        for space in [registered_space, legacy_space] {
            let parser = make_symbol(space, &arg("x"));
            for (input, success) in [("x", false), ("x ", true), ("y ", false)] {
                let result = reml_parse_run(parser, &arg(input), std::ptr::null());
                assert_eq!(!result.value.is_null(), success, "{input:?}");
                assert_eq!(result.diagnostics.is_null(), success, "{input:?}");
                assert!(reml_parse_result_release(result));
            }
            reml_parse_parser_release(parser);
        }
    }
    reml_parse_parser_release(registered_space);
    reml_parse_parser_release(legacy_space);
}
#[test]
fn symbol_rejects_null_space_with_diagnostic_before_reading_text() {
    let unreadable = std::ptr::dangling::<reml_string_t>();
    let null = std::ptr::null_mut();
    for (before, current) in factories().into_iter().take(2) {
        let a = before(null, unreadable);
        let b = current(null, unreadable);
        assert!(!a.is_null());
        assert!(!b.is_null());
        assert_eq!(
            snapshot(reml_parse_run(a, &arg(""), std::ptr::null())),
            snapshot(reml_parse_run(b, &arg(""), std::ptr::null()))
        );
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
    }
}
#[test]
fn symbol_and_space_snapshots_outlive_caller_inputs() {
    let space = reml_parse_char(' ' as u32);
    let text = "あ".to_owned();
    let parsers = factories()
        .map(|(before, current)| (before(space, &arg(&text)), current(space, &arg(&text))));
    drop(text);
    reml_parse_parser_release(space);
    for (a, b) in parsers {
        let input = format!("あ{}", " ".repeat(65536));
        let results = [
            reml_parse_run(a, &arg(&input), std::ptr::null()),
            reml_parse_run(b, &arg(&input), std::ptr::null()),
        ];
        drop(input);
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
        assert_eq!(snapshot(results[0]), snapshot(results[1]));
    }
}
