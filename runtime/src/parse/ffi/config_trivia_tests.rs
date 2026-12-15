//! Compares the configuration profile, trivia scanning, and public constructors with the original implementations.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release};
use super::*;
use crate::run_config::RunConfig;
fn before_build_config_trivia_parser(profile: ConfigTriviaProfile) -> Parser<()> {
    let mut line_prefixes = profile.line.clone();
    if profile.hash_inline && !line_prefixes.iter().any(|prefix| prefix == "#") {
        line_prefixes.push("#".to_string());
    }
    if let Some(prefix) = profile.doc_comment.clone() {
        if !line_prefixes.iter().any(|value| value == &prefix) {
            line_prefixes.push(prefix);
        }
    }
    let block_pairs = profile.block.clone();
    let shebang = profile.shebang;
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut consumed_any = false;
        loop {
            let current = state.input().clone();
            let mut consumed = false;
            if let Some(rest) = consume_shebang(&current, shebang) {
                state.set_input(rest);
                consumed = true;
            } else {
                let space = combinator::space();
                match space.parse(state) {
                    Reply::Ok {
                        rest,
                        consumed: true,
                        ..
                    } => {
                        state.set_input(rest);
                        consumed = true;
                    }
                    Reply::Ok { .. } => {}
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } if consumed || committed => {
                        return Reply::Err {
                            error,
                            consumed: consumed_any || consumed,
                            committed,
                        };
                    }
                    Reply::Err { .. } => {}
                }
                if !consumed {
                    let current = state.input().clone();
                    if let Some(rest) = consume_line_comment(&current, &line_prefixes) {
                        state.set_input(rest);
                        consumed = true;
                    }
                }
                if !consumed {
                    let current = state.input().clone();
                    for pair in &block_pairs {
                        match consume_block_comment(&current, pair) {
                            Ok(Some(rest)) => {
                                state.set_input(rest);
                                consumed = true;
                                break;
                            }
                            Ok(None) => {}
                            Err(error) => {
                                return Reply::Err {
                                    error: *error,
                                    consumed: true,
                                    committed: false,
                                };
                            }
                        }
                    }
                }
            }
            if consumed {
                consumed_any = true;
                continue;
            }
            break;
        }
        let rest = state.input().clone();
        Reply::Ok {
            value: (),
            span: if consumed_any {
                start_input.span_to(&rest)
            } else {
                Span::new(start_input.position(), start_input.position())
            },
            consumed: consumed_any,
            committed: false,
            rest,
        }
    })
}

extern "C" fn before_reml_std_parse_config_trivia_v1(
    _profile: *mut c_void,
) -> *mut reml_parse_parser_t {
    if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        return parser_into_ptr(profile.whitespace().map(|_| unit_value()));
    }
    let profile = match config_trivia_profile_or_default(_profile) {
        Ok(profile) => profile,
        Err(_) => return std::ptr::null_mut(),
    };
    parser_into_ptr(before_build_config_trivia_parser(profile).map(|_| unit_value()))
}

extern "C" fn before_reml_std_parse_config_lexeme_v1(
    _profile: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        return parser_into_ptr(combinator::lexeme(
            Some(parser_as_unit(profile.whitespace())),
            parser,
        ));
    }
    let profile = match config_trivia_profile_or_default(_profile) {
        Ok(profile) => profile,
        Err(_) => return std::ptr::null_mut(),
    };
    let space = before_build_config_trivia_parser(profile);
    parser_into_ptr(combinator::lexeme(Some(space), parser))
}

extern "C" fn before_reml_std_parse_config_symbol_v1(
    _profile: *mut c_void,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let space = if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        parser_as_unit(profile.whitespace())
    } else {
        let profile = match config_trivia_profile_or_default(_profile) {
            Ok(profile) => profile,
            Err(_) => return std::ptr::null_mut(),
        };
        before_build_config_trivia_parser(profile)
    };
    let symbol = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if remaining.starts_with(&text) {
            let rest = start_input.advance(text.len());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: unit_value(),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new(
                    format!("config_symbol: 期待した文字列: {}", text),
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(combinator::lexeme(Some(space), symbol).map(|_| unit_value()))
}

fn observe_unit(parser: &Parser<()>, input: &str, config: RunConfig, offset: usize) -> String {
    let mut state = ParseState::new(input, config);
    state.set_input(state.input().advance(offset));
    let reply = parser.parse(&mut state);
    format!(
        "{reply:?}|{:?}|{:?}",
        state.input().position(),
        state.input().remaining()
    )
}

fn test_profile(mode: usize) -> ConfigTriviaProfile {
    ConfigTriviaProfile {
        line: vec!["//".into()],
        block: vec![CommentPair::new("/*", "*/", mode & 1 != 0)],
        shebang: mode & 2 != 0,
        hash_inline: mode & 4 != 0,
        doc_comment: (mode & 8 != 0).then(|| "--".into()),
    }
}
fn test_config(ascii: bool) -> RunConfig {
    let mut config = RunConfig::default();
    let lex = serde_json::json!({"profile":if ascii {"ascii-compat"} else {"unicode"}});
    config
        .extensions
        .insert("lex".into(), lex.as_object().unwrap().clone());
    config
}

#[test]
fn trivia_profile_matches_legacy_scan_order_unicode_unterminated_comments_and_offsets() {
    let inputs = [
        "",
        "x",
        " \t\n\r\nx",
        "\u{00a0}\u{2003}x",
        "//あ😀\nx",
        "//a\rx",
        "//a\r\nx",
        "#!あ😀\nx",
        " \n#!later\nx",
        "#value\nx",
        "--doc\nx",
        "/*あ😀*/x",
        "/*a/*b*/c*/x",
        "/*open",
        " //a\n/*open",
        "//eof",
        "/*x*/ //y\n\u{2003}x",
    ];
    for mode in 0..16 {
        for ascii in [false, true] {
            let before = before_build_config_trivia_parser(test_profile(mode));
            let current = build_config_trivia_parser(test_profile(mode));
            for input in inputs {
                assert_eq!(
                    observe_unit(&before, input, test_config(ascii), 0),
                    observe_unit(&current, input, test_config(ascii), 0),
                    "mode={mode},ascii={ascii},input={input:?}"
                );
                let shifted = format!("xx{input}");
                assert_eq!(
                    observe_unit(&before, &shifted, test_config(ascii), 2),
                    observe_unit(&current, &shifted, test_config(ascii), 2)
                );
            }
        }
    }
}

fn owned_record(mut values: Vec<*mut c_void>) -> *mut c_void {
    let record =
        unsafe { super::super::reml_record_from(values.len() as i64, values.as_mut_ptr()) };
    for value in values {
        unsafe { dec_ref(value) };
    }
    record
}
fn owned_list(values: Vec<*mut c_void>) -> *mut c_void {
    let mut list = unsafe { super::super::List_u002Eempty() };
    for value in values {
        list = unsafe { super::super::list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    list
}
fn text_value(text: &str) -> *mut c_void {
    super::super::box_string_from_str(text).ptr()
}
fn profile_record(mode: usize, doc_kind: usize) -> *mut c_void {
    let pair = owned_record(vec![
        text_value("*/"),
        unsafe { super::super::reml_box_bool((mode & 1 != 0).into()) },
        text_value("/*"),
    ]);
    let block = owned_list(vec![pair]);
    let doc = match doc_kind {
        0 => unsafe { super::super::reml_adt_new(0, std::ptr::null_mut()) },
        1 => {
            let text = text_value("--");
            let option = unsafe { super::super::reml_adt_new(1, text) };
            unsafe { dec_ref(text) };
            option
        }
        _ => text_value("--"),
    };
    owned_record(vec![
        block,
        doc,
        unsafe { super::super::reml_box_bool((mode & 4 != 0).into()) },
        owned_list(vec![text_value("//")]),
        unsafe { super::super::reml_box_bool((mode & 2 != 0).into()) },
    ])
}
fn observe_ffi(parser: *mut reml_parse_parser_t, input: &str) -> String {
    if parser.is_null() {
        return "null".into();
    }
    let parser = parser_from_ptr(parser).unwrap();
    let mut state = ParseState::new(input, RunConfig::default());
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let shown = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                string_from_value(value.ptr()).unwrap_or_default()
            };
            let shown = format!(
                "ok:{shown}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                rest.position(),
                state.input().position()
            );
            if value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            shown
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!(
            "err:{error:?}:{consumed}:{committed}:{:?}",
            state.input().position()
        ),
    }
}
fn assert_public_faces(profile: *mut c_void) {
    use super::super::{reml_parse_lex_profile_release, reml_std_parse_string_v1};
    let text = "x";
    let arg = reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    };
    let leaf = reml_std_parse_string_v1(&arg);
    let before = [
        before_reml_std_parse_config_trivia_v1(profile),
        before_reml_std_parse_config_lexeme_v1(profile, leaf),
        before_reml_std_parse_config_symbol_v1(profile, &arg),
    ];
    let current = [
        reml_std_parse_config_trivia_v1(profile),
        reml_std_parse_config_lexeme_v1(profile, leaf),
        reml_std_parse_config_symbol_v1(profile, &arg),
    ];
    reml_parse_parser_release(leaf);
    // Releasing the profile first leaves the cloned Rust configuration and whitespace parser alive.
    if unsafe { lex_profile_arc_from_ptr(profile) }.is_some() {
        unsafe { reml_parse_lex_profile_release(profile) };
    } else {
        unsafe { dec_ref(profile) };
    }
    for input in [
        "",
        "x",
        "x  ",
        "x//a\nx",
        "x/*open",
        "/*open",
        "#!a\nx",
        "\u{2003}x",
        "z",
    ] {
        for i in 0..3 {
            assert_eq!(
                observe_ffi(before[i], input),
                observe_ffi(current[i], input),
                "face={i},input={input:?}"
            );
        }
    }
    for parser in before.into_iter().chain(current) {
        reml_parse_parser_release(parser);
    }
    assert!(reml_std_parse_config_lexeme_v1(std::ptr::null_mut(), std::ptr::null_mut()).is_null());
}

#[test]
fn trivia_config_records_options_and_lex_profiles_match_legacy_lifetimes_across_entry_points() {
    use super::super::{
        reml_parse_identifier_profile_unicode, reml_parse_lex_profile_new, reml_parse_space,
    };
    assert_public_faces(std::ptr::null_mut());
    for mode in 0..8 {
        for doc in 0..3 {
            assert_public_faces(profile_record(mode, doc));
        }
    }
    // Preserve rejection of readable scalars, short records, empty prefixes, and ambiguous prefixes.
    assert_public_faces(unsafe { super::super::reml_box_i64(12) });
    assert_public_faces(owned_record(vec![]));
    for lines in [vec![""], vec!["/", "//"]] {
        let line = owned_list(lines.into_iter().map(text_value).collect());
        assert_public_faces(owned_record(vec![
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            line,
            std::ptr::null_mut(),
        ]));
    }
    let whitespace = reml_parse_space();
    let profile = reml_parse_lex_profile_new(whitespace, reml_parse_identifier_profile_unicode());
    reml_parse_parser_release(whitespace);
    assert_public_faces(profile);
}

#[test]
fn deep_nested_comments_and_alternating_runs_match_legacy_results() {
    use std::{hint::black_box, time::Instant};
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let input = format!("{}{}x", "/*".repeat(4096), "*/".repeat(4096));
            assert_eq!(
                observe_unit(
                    &before_build_config_trivia_parser(test_profile(1)),
                    &input,
                    RunConfig::default(),
                    0
                ),
                observe_unit(
                    &build_config_trivia_parser(test_profile(1)),
                    &input,
                    RunConfig::default(),
                    0
                )
            );
        })
        .unwrap()
        .join()
        .unwrap();
    let before = before_build_config_trivia_parser(test_profile(15));
    let current = build_config_trivia_parser(test_profile(15));
    let input = "#!a\r\n /*a/*b*/c*/ //あ\n--doc\r#hash\n\u{2003}x";
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut bytes = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for _ in 0..2000 {
                let mut state = ParseState::new(input, RunConfig::default());
                let reply = if index == 0 {
                    before.parse(&mut state)
                } else {
                    current.parse(&mut state)
                };
                assert!(matches!(black_box(reply), Reply::Ok { .. }));
                bytes[index] += state.input().byte_offset();
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(bytes[0], bytes[1]);
        println!(
            "CMR_TRIVIA_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], bytes[0]
        );
    }
}

#[test]
fn whitespace_budget_rejection_matches_legacy_consumption_commit_and_offsets() {
    let before = before_build_config_trivia_parser(test_profile(15));
    let current = build_config_trivia_parser(test_profile(15));
    for key in ["max_depth", "max_ast_nodes", "max_input_bytes"] {
        for limit in [0, 1, 2, 8] {
            for input in ["x", " x", "#!x\nx", "//x\n x", "/*x*/ x"] {
                let config = || {
                    let mut config = RunConfig::default();
                    let limits = serde_json::json!({key: limit});
                    config
                        .extensions
                        .insert("limits".into(), limits.as_object().unwrap().clone());
                    config
                };
                assert_eq!(
                    observe_unit(&before, input, config(), 0),
                    observe_unit(&current, input, config(), 0),
                    "key={key},limit={limit},input={input:?}"
                );
            }
        }
    }
    let mut config = RunConfig::default();
    config.extensions.insert(
        "limits".into(),
        serde_json::json!({"max_depth":1})
            .as_object()
            .unwrap()
            .clone(),
    );
    let outcome = observe_unit(&current, "#!x\nx", config, 0);
    assert!(outcome.contains("parser.budget.depth"));
    assert!(outcome.contains("consumed: true"));
    assert!(outcome.contains("committed: true"));
}
