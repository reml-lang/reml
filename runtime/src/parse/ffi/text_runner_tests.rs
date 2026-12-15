//! Compares budgets, plans, legacy execution, unit results, and diagnostic ownership with the original runner.
use super::super::{
    parse_error_ref_from_ptr, parser_into_ptr, parser_into_ptr_with_plan, primitive_runtime_plan,
    reml_parse_parser_release, reml_parse_result_release, run_registered_plan, unit_value,
};
use super::*;
use crate::parse::combinator::{ParseError, Parser, Reply};
use reml_parse_plan::PlanNode;
extern "C" fn before_reml_parse_run(
    _parser: *mut reml_parse_parser_t,
    _input: *const reml_string_t,
    _config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => {
            return reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics: std::ptr::null_mut(),
            }
        }
    };
    let input = string_from_ptr(_input);
    let config = if _config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(_config as *const RunConfig) }
    };
    if let Some(result) = run_registered_plan(_parser, &input, config) {
        return result;
    }
    if let Some(failure) = input_budget_failure(&input, config) {
        return failure;
    }
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[reml_parse_run] before combinator");
    }
    let config = super::super::runtime_plan_execution::legacy_execution_config(config);
    let result = combinator::run(&parser, &input, &config);
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[reml_parse_run] after combinator value={} diagnostics={}",
            result.value.is_some(),
            result.diagnostics.len()
        );
    }
    let diagnostics = result
        .diagnostics
        .first()
        .cloned()
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void;
    if result.value.is_none() && std::env::var("REML_PARSE_DEBUG").is_ok() {
        if let Some(error) = result.diagnostics.first() {
            eprintln!(
                "[reml_parse_run] error at {}:{}:{}: {} (expected: {:?})",
                error.position.byte,
                error.position.line,
                error.position.column,
                error.message,
                error.expected_tokens
            );
        } else {
            eprintln!("[reml_parse_run] error: diagnostics empty");
        }
    }
    let value = match result.value {
        Some(value) => materialize_parse_result_value(value),
        None => std::ptr::null_mut(),
    };
    if std::env::var("REML_PARSE_DEBUG_TAG").is_ok() && !value.is_null() {
        let tag = unsafe { reml_get_type_tag(value) };
        eprintln!("[reml_parse_run] value ptr={:?} tag={}", value, tag);
    }
    reml_parse_result_t { value, diagnostics }
}
fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn parser(mode: usize) -> *mut reml_parse_parser_t {
    let p = Parser::new(move |state| {
        let start = state.input().clone();
        if mode == 1 {
            return Reply::Err {
                error: ParseError::new("固定拒否", start.position()).with_expected_tokens(["終端"]),
                consumed: false,
                committed: true,
            };
        }
        let rest = if mode == 2 {
            start.advance(start.remaining().chars().next().map_or(0, char::len_utf8))
        } else {
            start.clone()
        };
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span: start.span_to(&rest),
            consumed: mode == 2,
            committed: false,
            rest,
        }
    });
    if mode == 3 {
        parser_into_ptr_with_plan(p, primitive_runtime_plan(PlanNode::Eof))
    } else {
        parser_into_ptr(p)
    }
}
fn config(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        packrat: mode & 1 != 0,
        require_eof: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":1,"max_depth":0,"max_backtracks":0,"max_ast_nodes":0,"max_memo_entries":0}).as_object().unwrap().clone());
    }
    c
}
fn observe(result: reml_parse_result_t) -> String {
    let value = if result.value.is_null() {
        "null".to_owned()
    } else {
        assert_ne!(result.value, unit_value().ptr());
        format!("tag:{}", unsafe { reml_get_type_tag(result.value) })
    };
    let diagnostic = parse_error_ref_from_ptr(result.diagnostics.cast()).map(|e| format!("{e:?}"));
    let shown = format!("{value}|{diagnostic:?}");
    assert!(reml_parse_result_release(result));
    shown
}
#[test]
fn text_runner_matches_legacy_strict_execution_and_preserves_borrowed_config() {
    for face in 0..4 {
        let p = parser(face);
        for mode in 0..8 {
            let cfg = config(mode);
            let before = format!("{cfg:?}");
            let strict = RunConfig {
                require_eof: true,
                ..cfg.clone()
            };
            for input in ["", "a", "あ", "😀", "a\nx", "\0", "\r\n"] {
                let text = string_arg(input);
                let ptr = (&cfg as *const RunConfig).cast();
                assert_eq!(
                    observe(before_reml_parse_run(
                        p,
                        &text,
                        (&strict as *const RunConfig).cast()
                    )),
                    observe(reml_parse_run(p, &text, ptr)),
                    "face={face},mode={mode},input={input:?}"
                );
            }
            assert_eq!(before, format!("{cfg:?}"));
        }
        let strict = RunConfig {
            require_eof: true,
            ..RunConfig::default()
        };
        let strict = (&strict as *const RunConfig).cast();
        for text in ["", "x"] {
            let arg = string_arg(text);
            assert_eq!(
                observe(before_reml_parse_run(p, &arg, strict)),
                observe(reml_parse_run(p, &arg, std::ptr::null()))
            );
        }
        assert_eq!(
            observe(before_reml_parse_run(p, std::ptr::null(), strict)),
            observe(reml_parse_run(p, std::ptr::null(), std::ptr::null()))
        );
        reml_parse_parser_release(p);
    }
    let text = string_arg("a");
    assert_eq!(
        observe(before_reml_parse_run(
            std::ptr::null_mut(),
            &text,
            std::ptr::null()
        )),
        observe(reml_parse_run(
            std::ptr::null_mut(),
            &text,
            std::ptr::null()
        ))
    );
}
#[test]
fn text_runner_owns_unit_marker_and_first_diagnostic_after_input_and_parser_drop() {
    for run in [before_reml_parse_run, reml_parse_run] {
        let p = parser(0);
        let text = String::new();
        let arg = string_arg(&text);
        let result = run(p, &arg, std::ptr::null());
        drop(text);
        reml_parse_parser_release(p);
        assert!(!result.value.is_null());
        assert_ne!(result.value, unit_value().ptr());
        assert!(result.diagnostics.is_null());
        assert!(reml_parse_result_release(result));
        let p = parser(1);
        let text = "あ".to_owned();
        let arg = string_arg(&text);
        let result = run(p, &arg, std::ptr::null());
        drop(text);
        reml_parse_parser_release(p);
        assert!(result.value.is_null());
        assert_eq!(
            parse_error_ref_from_ptr(result.diagnostics.cast())
                .unwrap()
                .message,
            "固定拒否"
        );
        assert!(reml_parse_result_release(result));
    }
}
#[test]
fn text_runner_timing_comparison_preserves_unit_and_rejection_results() {
    use std::{hint::black_box, time::Instant};
    for face in [0, 1, 3] {
        let p = parser(face);
        let arg = string_arg("");
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut success = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let result = if i == 0 {
                        before_reml_parse_run(black_box(p), &arg, std::ptr::null())
                    } else {
                        reml_parse_run(black_box(p), &arg, std::ptr::null())
                    };
                    success[i] += usize::from(!result.value.is_null());
                    assert!(reml_parse_result_release(result));
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_RUN_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                elapsed[0], elapsed[1], success[0]
            );
        }
        reml_parse_parser_release(p);
    }
}
