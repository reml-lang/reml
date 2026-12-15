//! Compares line boundary offsets, rejection, and nonconsumption with the original callbacks.
use super::super::{parser_from_ptr, reml_parse_parser_release, runtime_plan_from_ptr};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_bol_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        if start_input.column() == 1 {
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
                error: ParseError::new("bol: 行頭ではありません", start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_eol_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if remaining.is_empty() || remaining.starts_with('\n') || remaining.starts_with('\r') {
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
                error: ParseError::new("eol: 行末ではありません", start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(parser)
}

fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, mode: usize) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut cfg = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 2 != 0 {
        cfg.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_depth":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    let mut state = ParseState::new(text, cfg);
    state.set_input(state.input().advance(offset));
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            rest,
            span,
            consumed,
            committed,
        } => {
            assert_eq!(value.ptr(), unit_value().ptr());
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(span.start, span.end);
            assert_eq!(rest.byte_offset(), offset);
            format!("ok:{span:?}:{:?}:{consumed}:{committed}", rest.position())
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => {
            assert!(!consumed);
            if mode & 2 == 0 {
                assert!(!committed);
            }
            format!("err:{error:?}:{consumed}:{committed}")
        }
    };
    assert_eq!(state.input().byte_offset(), offset);
    let diagnostics = state.take_diagnostics();
    format!(
        "{shown}|{:?}|{:?}|{diagnostics:?}",
        state.input().position(),
        state.input().remaining()
    )
}
#[test]
fn line_boundaries_match_legacy_utf8_offsets_crlf_eof_and_rejection() {
    for (old, new) in [
        (before_reml_std_parse_bol_v1(), reml_std_parse_bol_v1()),
        (before_reml_std_parse_eol_v1(), reml_std_parse_eol_v1()),
    ] {
        assert!(runtime_plan_from_ptr(old).is_none());
        assert!(runtime_plan_from_ptr(new).is_none());
        for mode in 0..4 {
            for text in [
                "",
                "a",
                "あ",
                "😀",
                "\n",
                "\r",
                "\r\n",
                "あ\r\n😀\n",
                "\rあ\rx",
                "\0\n",
                "e\u{301}\n\u{10ffff}",
            ] {
                for offset in text
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(text.len()))
                {
                    assert_eq!(
                        observe(old, text, offset, mode),
                        observe(new, text, offset, mode),
                        "text={text:?},offset={offset},mode={mode}"
                    );
                }
            }
        }
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn line_start_column_standalone_cr_and_empty_input_preserve_legacy_distinctions() {
    for (bol, text, offset, accepted) in [
        (true, "", 0, true),
        (true, "あ", 0, true),
        (true, "あ", 3, false),
        (true, "a\nx", 2, true),
        (false, "", 0, true),
        (false, "\r", 0, true),
        (false, "\n", 0, true),
        (false, "x", 0, false),
        (false, "x", 1, true),
    ] {
        let pointers = if bol {
            [before_reml_std_parse_bol_v1(), reml_std_parse_bol_v1()]
        } else {
            [before_reml_std_parse_eol_v1(), reml_std_parse_eol_v1()]
        };
        for p in pointers {
            assert_eq!(observe(p, text, offset, 0).starts_with("ok:"), accepted);
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn line_boundary_timing_comparison_preserves_nonconsuming_results() {
    use std::{hint::black_box, time::Instant};
    for (face, pointers) in [
        [before_reml_std_parse_bol_v1(), reml_std_parse_bol_v1()],
        [before_reml_std_parse_eol_v1(), reml_std_parse_eol_v1()],
    ]
    .into_iter()
    .enumerate()
    {
        let parsers = pointers.map(|p| parser_from_ptr(p).unwrap());
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut accepted = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("\r\n"), RunConfig::default());
                    if let Reply::Ok {
                        value, consumed, ..
                    } = parsers[i].parse(&mut state)
                    {
                        assert_eq!(value.ptr(), unit_value().ptr());
                        assert!(!consumed);
                        accepted[i] += 1;
                    }
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(accepted[0], accepted[1]);
            println!("CMR_BOUNDARY_PERF face={face} round={round} before_ns={} current_ns={} accepted={}",elapsed[0],elapsed[1],accepted[0]);
        }
        drop(parsers);
        for p in pointers {
            reml_parse_parser_release(p);
        }
    }
}
