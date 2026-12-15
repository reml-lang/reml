//! Compares rejection priority, diagnostic counts, and ABI carrier ownership with the original v2 runner.
use super::super::{
    parse_error_ref_from_ptr, parser_into_ptr, parser_into_ptr_with_plan, primitive_runtime_plan,
    reml_get_type_tag, reml_parse_parser_release, reml_parse_result_release, unit_value,
};
use super::*;
use crate::{
    parse::combinator::{ParseError, Parser, Reply},
    run_config::RunConfig,
};
use reml_parse_plan::PlanNode;
extern "C" fn before_reml_parse_run_v2(
    parser: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_v2_t {
    if parser.is_null() {
        return reml_parse_result_v2_t {
            abi_version: 2,
            status: reml_parse_status_t::InvalidParser,
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
            diagnostic_count: 0,
        };
    }
    if string_from_ptr_checked(input).is_err() {
        return reml_parse_result_v2_t {
            abi_version: 2,
            status: reml_parse_status_t::InvalidInput,
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
            diagnostic_count: 0,
        };
    }
    let result = reml_parse_run(parser, input, config);
    let diagnostic_count = structured_diagnostic_count(result.diagnostics.cast());
    let status = if result.value.is_null() || diagnostic_count > 0 {
        reml_parse_status_t::ParseError
    } else {
        reml_parse_status_t::Ok
    };
    reml_parse_result_v2_t {
        abi_version: 2,
        status,
        value: result.value,
        diagnostics: result.diagnostics,
        diagnostic_count,
    }
}
fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn parser(face: usize) -> *mut reml_parse_parser_t {
    let p = Parser::new(move |state| {
        let start = state.input().clone();
        if face == 1 {
            return Reply::Err {
                error: ParseError::new("v2拒否", start.position()),
                consumed: false,
                committed: true,
            };
        }
        if face == 2 {
            state.push_diagnostic(ParseError::new("v2診断1", start.position()));
            state.push_diagnostic(ParseError::new("v2診断2", start.position()));
        }
        Reply::Ok {
            value: unit_value(),
            span: start.span_to(&start),
            consumed: false,
            committed: false,
            rest: start,
        }
    });
    if face == 3 {
        parser_into_ptr_with_plan(p, primitive_runtime_plan(PlanNode::Eof))
    } else {
        parser_into_ptr(p)
    }
}
fn observe(result: reml_parse_result_v2_t) -> String {
    assert_eq!(result.abi_version, 2);
    let shown = format!(
        "{}:{:?}:{:?}:{:?}",
        result.status as u32,
        result.diagnostic_count,
        (!result.value.is_null()).then(|| unsafe { reml_get_type_tag(result.value) }),
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(reml_parse_result_t {
        value: result.value,
        diagnostics: result.diagnostics
    }));
    shown
}
#[test]
fn versioned_runner_matches_legacy_rejection_priority_utf8_budgets_and_diagnostic_count() {
    let invalid_bytes = [0xffu8];
    let mut inputs = vec![
        string_arg(""),
        string_arg("x"),
        string_arg("あ😀"),
        string_arg("\r\n"),
    ];
    inputs.push(reml_string_t {
        data: invalid_bytes.as_ptr().cast(),
        length: 1,
    });
    inputs.push(reml_string_t {
        data: std::ptr::null(),
        length: 1,
    });
    inputs.push(reml_string_t {
        data: std::ptr::null(),
        length: -1,
    });
    for face in 0..4 {
        let p = parser(face);
        for mode in 0..8 {
            let mut cfg = RunConfig {
                packrat: mode & 1 != 0,
                require_eof: mode & 2 != 0,
                ..RunConfig::default()
            };
            if mode & 4 != 0 {
                cfg.extensions.insert(
                    "limits".into(),
                    serde_json::json!({"max_input_bytes":0,"max_depth":0})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
            }
            let before = format!("{cfg:?}");
            let ptr = (&cfg as *const RunConfig).cast();
            for input in &inputs {
                assert_eq!(
                    observe(before_reml_parse_run_v2(p, input, ptr)),
                    observe(reml_parse_run_v2(p, input, ptr)),
                    "face={face},mode={mode},length={}",
                    input.length
                );
            }
            assert_eq!(before, format!("{cfg:?}"));
        }
        assert_eq!(
            observe(before_reml_parse_run_v2(
                p,
                std::ptr::null(),
                std::ptr::null()
            )),
            observe(reml_parse_run_v2(p, std::ptr::null(), std::ptr::null()))
        );
        reml_parse_parser_release(p);
    }
    for input in &inputs {
        assert_eq!(
            observe(before_reml_parse_run_v2(
                std::ptr::null_mut(),
                input,
                std::ptr::null()
            )),
            observe(reml_parse_run_v2(
                std::ptr::null_mut(),
                input,
                std::ptr::null()
            ))
        );
    }
}
#[test]
fn versioned_runner_rejects_null_parser_first_and_projects_diagnostics_to_parse_error() {
    for run in [before_reml_parse_run_v2, reml_parse_run_v2] {
        let bad = reml_string_t {
            data: std::ptr::null(),
            length: -1,
        };
        let result = run(std::ptr::null_mut(), &bad, std::ptr::null());
        assert_eq!(result.status, reml_parse_status_t::InvalidParser);
        assert!(result.value.is_null());
        assert!(result.diagnostics.is_null());
        assert_eq!(result.diagnostic_count, 0);
        let p = parser(0);
        let result = run(p, &bad, std::ptr::null());
        assert_eq!(result.status, reml_parse_status_t::InvalidInput);
        assert_eq!(result.diagnostic_count, 0);
        reml_parse_parser_release(p);
        let p = parser(2);
        let result = run(p, &string_arg(""), std::ptr::null());
        reml_parse_parser_release(p);
        assert_eq!(result.status, reml_parse_status_t::ParseError);
        assert!(!result.value.is_null());
        assert_eq!(result.diagnostic_count, 1);
        assert_eq!(
            parse_error_ref_from_ptr(result.diagnostics.cast())
                .unwrap()
                .message,
            "v2診断1"
        );
        let shown = observe(result);
        assert!(shown.contains("v2診断1"));
    }
}
#[test]
fn versioned_runner_timing_comparison_preserves_status_and_owned_results() {
    use std::{hint::black_box, time::Instant};
    for face in 0..4 {
        let p = parser(face);
        let arg = string_arg("");
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut success = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let result = if i == 0 {
                        before_reml_parse_run_v2(black_box(p), &arg, std::ptr::null())
                    } else {
                        reml_parse_run_v2(black_box(p), &arg, std::ptr::null())
                    };
                    success[i] += usize::from(result.status == reml_parse_status_t::Ok);
                    assert!(reml_parse_result_release(reml_parse_result_t {
                        value: result.value,
                        diagnostics: result.diagnostics
                    }));
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_VERSIONED_PERF face={face} round={round} before_ns={} current_ns={} ok={}",
                elapsed[0], elapsed[1], success[0]
            );
        }
        reml_parse_parser_release(p);
    }
}
