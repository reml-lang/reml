//! Compares profile lifetimes, type rejection, layout state, and UTF-8 position checks with the original entry points.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release, reml_unbox_i64};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_indent_eq_v1(_column: i64) -> *mut reml_parse_parser_t {
    if _column <= 0 {
        return parser_into_ptr(combinator::fail(format!(
            "indentEq: columnは1以上である必要があります (actual={_column})"
        )));
    }
    let target = _column as usize;
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        if start_input.column() == target {
            let span = start_input.span_to(&start_input);
            Reply::Ok {
                value: unit_value(),
                span,
                consumed: false,
                committed: false,
                rest: start_input,
            }
        } else {
            Reply::Err {
                error: ParseError::new("indentEq: 列が一致しません", start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_indent_gt_v1(_column: i64) -> *mut reml_parse_parser_t {
    if _column <= 0 {
        return parser_into_ptr(combinator::fail(format!(
            "indentGt: columnは1以上である必要があります (actual={_column})"
        )));
    }
    let target = _column as usize;
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        if start_input.column() > target {
            let span = start_input.span_to(&start_input);
            Reply::Ok {
                value: unit_value(),
                span,
                consumed: false,
                committed: false,
                rest: start_input,
            }
        } else {
            Reply::Err {
                error: ParseError::new("indentGt: 列が不足しています", start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_column_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let span = start_input.span_to(&start_input);
        Reply::Ok {
            value: ParseValue(unsafe { reml_box_i64(start_input.column() as i64) }),
            span,
            consumed: false,
            committed: false,
            rest: start_input,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_layout_v1(_profile: *mut c_void) -> *mut reml_parse_parser_t {
    let Some(profile) = layout_profile_from_record(_profile) else {
        return std::ptr::null_mut();
    };
    let parser = Parser::new(move |state| {
        state.set_layout_profile(Some(profile.clone()));
        let input = state.input().clone();
        let span = input.span_to(&input);
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: false,
            committed: false,
            rest: input,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_parse_layout_token(
    _profile: *mut c_void,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let Some(profile) = layout_profile_from_record(_profile) else {
        return std::ptr::null_mut();
    };
    if text.is_empty()
        || ![
            profile.indent_token.as_str(),
            profile.dedent_token.as_str(),
            profile.newline_token.as_str(),
        ]
        .contains(&text.as_str())
    {
        return parser_into_ptr(combinator::fail(format!(
            "layoutToken: profileに未登録のtokenです (actual={text:?})"
        )));
    }
    parser_into_ptr(combinator::layout_token(text).map(|_| unit_value()))
}

fn observe_reply(reply: Reply<ParseValue>, state: &mut ParseState) -> String {
    let shown = match reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let value = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                let number = unsafe { reml_unbox_i64(value.ptr()) };
                unsafe { dec_ref(value.ptr()) };
                format!("{number}")
            };
            format!(
                "ok:{value}:{span:?}:{consumed}:{committed}:{:?}",
                rest.position()
            )
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!("err:{error:?}:{consumed}:{committed}"),
    };
    let diagnostics = state.take_diagnostics();
    format!(
        "{shown}|{:?}|{:?}|{:?}|{:?}",
        state.input().position(),
        state.input().remaining(),
        state.layout_profile(),
        diagnostics
    )
}
fn observe(
    pointer: *mut reml_parse_parser_t,
    input: &str,
    config: RunConfig,
    offset: usize,
) -> String {
    if pointer.is_null() {
        return "null".into();
    }
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(input, config);
    state.set_input(state.input().advance(offset));
    let reply = parser.parse(&mut state);
    observe_reply(reply, &mut state)
}
fn config(mode: usize) -> RunConfig {
    let mut config = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 2 != 0 {
        config.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_depth":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    config
}

#[test]
fn columns_and_indent_checks_match_legacy_utf8_line_endings_and_nonconsumption() {
    let mut pairs = vec![(
        before_reml_std_parse_column_v1(),
        reml_std_parse_column_v1(),
    )];
    for target in [i64::MIN, -1, 0, 1, 2, 3, 5, i64::MAX] {
        pairs.push((
            before_reml_std_parse_indent_eq_v1(target),
            reml_std_parse_indent_eq_v1(target),
        ));
        pairs.push((
            before_reml_std_parse_indent_gt_v1(target),
            reml_std_parse_indent_gt_v1(target),
        ));
    }
    for (before, current) in pairs {
        for mode in 0..4 {
            for input in ["", "x", "あx", "a\r\nx", "a\n\tx", "あ😀x"] {
                for offset in input
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(input.len()))
                {
                    assert_eq!(
                        observe(before, input, config(mode), offset),
                        observe(current, input, config(mode), offset),
                        "mode={mode},input={input:?},offset={offset}"
                    );
                }
            }
        }
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
    }
}

fn owned_record(mut fields: Vec<*mut c_void>) -> *mut c_void {
    let record =
        unsafe { super::super::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) }
    }
    record
}
fn profile_fields(names: [&str; 3], mode: usize) -> Vec<*mut c_void> {
    vec![
        unsafe { super::super::reml_box_bool((mode & 1 != 0).into()) },
        super::super::box_string_from_str(names[1]).ptr(),
        super::super::box_string_from_str(names[0]).ptr(),
        super::super::box_string_from_str(names[2]).ptr(),
        unsafe { super::super::reml_box_bool((mode & 2 != 0).into()) },
    ]
}
fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn compare_layout_faces(profile: *mut c_void) {
    let before = before_reml_std_parse_layout_v1(profile);
    let current = reml_std_parse_layout_v1(profile);
    let texts = ["I", "D", "N", "", "other", "i", "あ"];
    let tokens = texts
        .into_iter()
        .map(|text| {
            (
                before_reml_parse_layout_token(profile, &string_arg(text)),
                reml_parse_layout_token(profile, &string_arg(text)),
            )
        })
        .collect::<Vec<_>>();
    // Release the borrowed record after snapshotting it. The parser and profile own their strings independently.
    unsafe { dec_ref(profile) };
    for input in ["", "x", "  x", " \tx", "x\ny", "\r\n  x", "\n\t x", "あ\nx"] {
        assert_eq!(
            observe(before, input, RunConfig::default(), 0),
            observe(current, input, RunConfig::default(), 0)
        );
        for (old, new) in &tokens {
            let run = |layout: *mut reml_parse_parser_t, token: *mut reml_parse_parser_t| {
                if layout.is_null() || token.is_null() {
                    return "null".into();
                }
                let layout = parser_from_ptr(layout).unwrap();
                let token = parser_from_ptr(token).unwrap();
                let mut state = ParseState::new(input, RunConfig::default());
                let first = layout.parse(&mut state);
                let mut output = observe_reply(first, &mut state);
                // Reapply the same profile after generating and consuming tokens to compare pending state and stack resets.
                for _ in 0..2 {
                    let next = token.parse(&mut state);
                    output.push_str(&observe_reply(next, &mut state));
                    let reset = layout.parse(&mut state);
                    output.push_str(&observe_reply(reset, &mut state));
                }
                output
            };
            assert_eq!(run(before, *old), run(current, *new), "input={input:?}");
        }
    }
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
    for (old, new) in tokens {
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}

#[test]
fn layout_profile_matches_legacy_record_rejection_tokens_snapshot_lifetime_and_reset() {
    for mode in 0..4 {
        compare_layout_faces(owned_record(profile_fields(["I", "D", "N"], mode)));
    }
    compare_layout_faces(std::ptr::null_mut());
    compare_layout_faces(unsafe { super::super::reml_box_i64(12) });
    for names in [
        ["", "D", "N"],
        ["I", "", "N"],
        ["I", "D", ""],
        ["I", "I", "N"],
        ["I", "D", "I"],
        ["I", "D", "D"],
        ["あ", "😀", "改行"],
    ] {
        compare_layout_faces(owned_record(profile_fields(names, 3)));
    }
    for index in 0..5 {
        let mut fields = profile_fields(["I", "D", "N"], 3);
        let old = std::mem::replace(&mut fields[index], unsafe { super::super::reml_box_i64(1) });
        unsafe { dec_ref(old) };
        compare_layout_faces(owned_record(fields));
    }
    for count in [0, 4, 6] {
        let mut fields = profile_fields(["I", "D", "N"], 3);
        while fields.len() > count {
            unsafe { dec_ref(fields.pop().unwrap()) };
        }
        while fields.len() < count {
            fields.push(unsafe { super::super::reml_box_bool(1) });
        }
        compare_layout_faces(owned_record(fields));
    }
}

#[test]
fn column_and_profile_timing_comparison_preserves_owned_state() {
    use std::{hint::black_box, time::Instant};
    let profile = owned_record(profile_fields(["I", "D", "N"], 3));
    let pairs = [
        (
            before_reml_std_parse_indent_eq_v1(1),
            reml_std_parse_indent_eq_v1(1),
        ),
        (
            before_reml_std_parse_column_v1(),
            reml_std_parse_column_v1(),
        ),
        (
            before_reml_std_parse_layout_v1(profile),
            reml_std_parse_layout_v1(profile),
        ),
    ];
    unsafe { dec_ref(profile) };
    for (face, (before, current)) in pairs.into_iter().enumerate() {
        let parsers = [
            parser_from_ptr(before).unwrap(),
            parser_from_ptr(current).unwrap(),
        ];
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut columns = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new("あx", RunConfig::default());
                    let Reply::Ok { value, .. } = parsers[index].parse(&mut state) else {
                        panic!("固定位置の成功値が必要です")
                    };
                    black_box(value);
                    columns[index] += state.input().column();
                    if value.ptr() != unit_value().ptr() {
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                times[index] = start.elapsed().as_nanos();
            }
            assert_eq!(columns[0], columns[1]);
            println!(
                "CMR_LAYOUT_PERF face={face} round={round} before_ns={} current_ns={} columns={}",
                times[0], times[1], columns[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
    }
}
