//! Compares the four original entry points for kind rejection, configuration borrowing, ownership, and observation.
use super::super::{
    dec_ref, parse_error_ref_from_ptr, parser_into_ptr, parser_into_ptr_with_plan,
    primitive_runtime_plan, reml_box_i64, reml_get_type_tag, reml_parse_lexer_output_release,
    reml_parse_lexer_spec_decode, reml_parse_parser_release, reml_parse_result_release,
    reml_parse_string_release, reml_parse_token_kind, reml_parse_tokenize, string_from_value,
    unit_value,
};
use super::*;
use crate::parse::combinator::{Parser, Reply};
use reml_parse_plan::PlanNode;
extern "C" fn before_reml_parse_run_tokens(
    parser: *mut reml_parse_parser_t,
    output: *const c_void,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    if parser.is_null() || output.is_null() {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    }
    let Some(output) = lexer_output_from_ptr(output) else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    };
    let config = if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(config as *const RunConfig) }
    };
    run_registered_token_plan(parser, output.output(), config, false).unwrap_or(
        reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        },
    )
}

extern "C" fn before_reml_parse_run_bytes(
    parser: *mut reml_parse_parser_t,
    input: *mut c_void,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    if parser.is_null() || input.is_null() {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    }
    let Ok(input) = (unsafe { crate::net_bytes_from_value(input) }) else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: parse_error_into_ptr(ParseError::new(
                "parse.binary.input_invalid",
                InputPosition {
                    byte: 0,
                    line: 1,
                    column: 1,
                },
            ))
            .cast(),
        };
    };
    let config = if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(config as *const RunConfig) }
    };
    run_registered_byte_plan(parser, &input, config).unwrap_or(reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: std::ptr::null_mut(),
    })
}

extern "C" fn before_reml_parse_observe(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_string_t {
    let (Some(mut handle), Ok(input)) = (
        runtime_plan_from_ptr(parser),
        string_from_ptr_checked(&input),
    ) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.argument_invalid"}"#,
        );
    };
    let config = if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(config as *const RunConfig) }
    };
    if config.require_eof {
        handle = handle.with_eof();
    }
    let (verify_limits, execution_limits) = runtime_observation_limits(&handle, config);
    let plan = handle.plan().clone();
    let observed = execute_shared_observed(
        &plan,
        &input,
        &verify_limits,
        &execution_limits,
        ObservationConfig {
            trace: true,
            rule_timing: true,
            max_trace_events: 10_000,
        },
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    string_value_from_str(&observed.and_then(|value| serde_json::to_string(&value)).unwrap_or_else(|_| {
        r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.serialization_failed"}"#.into()
    }))
}

extern "C" fn before_reml_parse_observe_bytes(
    parser: *mut reml_parse_parser_t,
    input: *mut c_void,
    config: *const reml_parse_run_config_t,
) -> reml_string_t {
    let Some(mut handle) = runtime_plan_from_ptr(parser) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.argument_invalid"}"#,
        );
    };
    let Ok(input) = (unsafe { crate::net_bytes_from_value(input) }) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.binary.input_invalid"}"#,
        );
    };
    let config = if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(config as *const RunConfig) }
    };
    if config.require_eof {
        handle = handle.with_eof();
    }
    let (verify_limits, execution_limits) = runtime_observation_limits(&handle, config);
    let plan = handle.plan().clone();
    let observed = execute_bytes_observed(
        &plan,
        &input,
        &verify_limits,
        &execution_limits,
        ObservationConfig {
            trace: true,
            rule_timing: true,
            max_trace_events: 10_000,
        },
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    string_value_from_str(&observed.and_then(|value| serde_json::to_string(&value)).unwrap_or_else(|_| {
        r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.serialization_failed"}"#.into()
    }))
}

fn arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn parser(node: Option<PlanNode>) -> *mut reml_parse_parser_t {
    let parser = Parser::new(|state| {
        let input = state.input().clone();
        Reply::Ok {
            value: unit_value(),
            span: input.span_to(&input),
            consumed: false,
            committed: false,
            rest: input,
        }
    });
    match node {
        Some(node) => parser_into_ptr_with_plan(parser, primitive_runtime_plan(node)),
        None => parser_into_ptr(parser),
    }
}
fn cfg(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        require_eof: mode & 1 != 0,
        packrat: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_steps":0,"max_ast_nodes":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    c
}
fn result(result: reml_parse_result_t) -> String {
    let shown = format!(
        "{:?}:{:?}:{:?}",
        (!result.value.is_null()).then(|| unsafe { reml_get_type_tag(result.value) }),
        string_from_value(result.value),
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    shown
}
fn report(raw: reml_string_t) -> serde_json::Value {
    let text = string_from_ptr_checked(&raw).unwrap();
    assert!(reml_parse_string_release(raw));
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    if let Some(map) = json.as_object_mut() {
        map.remove("elapsed_nanos");
        if let Some(timings) = map.get_mut("rule_timings").and_then(|v| v.as_object_mut()) {
            for timing in timings.values_mut() {
                let timing = timing.as_object_mut().unwrap();
                timing.remove("total_nanos");
                timing.remove("max_nanos");
            }
        }
    }
    json
}
fn lexer_output(text: &str) -> *mut c_void {
    let spec = r#"{"version":1,"initial_mode":"default","modes":["default"],"rules":[{"name":"x","token_kind":1,"pattern":{"kind":"literal","text":"x"},"priority":0,"channel":"main","active_modes":["default"],"mode_action":{"kind":"stay"}}],"limits":{"max_mode_depth":8,"max_token_bytes":1024,"max_rules":8,"max_pattern_states":128}}"#;
    let decoded = reml_parse_lexer_spec_decode(arg(spec));
    let payload = unsafe { (*(decoded as *const super::super::reml_adt_t)).payload };
    let output = reml_parse_tokenize(payload, arg("kind-fixture"), arg(text));
    unsafe { dec_ref(decoded) };
    assert!(!output.is_null());
    output
}
#[test]
fn kind_runners_match_legacy_handles_decoding_config_and_owned_results() {
    let outputs = [lexer_output(""), lexer_output("x"), lexer_output("xx")];
    let token = reml_parse_token_kind(1);
    let no_plan = parser(None);
    let text = parser(Some(PlanNode::Literal { text: "x".into() }));
    let byte = parser(Some(PlanNode::ByteAny));
    let eof = parser(Some(PlanNode::Eof));
    let wrong = unsafe { reml_box_i64(9) };
    let bytes = [
        unsafe { crate::net_box_bytes(b"") },
        unsafe { crate::net_box_bytes(b"x") },
        unsafe { crate::net_box_bytes(&[0xff, 0, 0x80]) },
        wrong,
        std::ptr::null_mut(),
    ];
    for p in [token, no_plan, text, byte, eof, std::ptr::null_mut()] {
        for mode in 0..8 {
            let c = cfg(mode);
            let before = format!("{c:?}");
            let cp = (&c as *const RunConfig).cast();
            for output in outputs.into_iter().chain([wrong, std::ptr::null_mut()]) {
                assert_eq!(
                    result(before_reml_parse_run_tokens(p, output, cp)),
                    result(reml_parse_run_tokens(p, output, cp))
                );
            }
            for input in bytes {
                assert_eq!(
                    result(before_reml_parse_run_bytes(p, input, cp)),
                    result(reml_parse_run_bytes(p, input, cp))
                );
            }
            assert_eq!(before, format!("{c:?}"));
        }
    }
    for p in [token, no_plan, text, byte, eof] {
        reml_parse_parser_release(p);
    }
    for output in outputs {
        assert!(reml_parse_lexer_output_release(output));
    }
    for input in bytes {
        if !input.is_null() {
            unsafe { dec_ref(input) }
        }
    }
}
#[test]
fn observed_json_matches_legacy_plans_traces_results_rejections_and_retention() {
    let no_plan = parser(None);
    let text = parser(Some(PlanNode::Literal { text: "あ".into() }));
    let byte = parser(Some(PlanNode::ByteAny));
    let eof = parser(Some(PlanNode::Eof));
    let wrong = unsafe { reml_box_i64(9) };
    let binary = [
        unsafe { crate::net_box_bytes(b"") },
        unsafe { crate::net_box_bytes(&[0xff, 0]) },
        wrong,
        std::ptr::null_mut(),
    ];
    let invalid = [0xffu8];
    for p in [no_plan, text, byte, eof, std::ptr::null_mut()] {
        for mode in 0..8 {
            let c = cfg(mode);
            let cp = (&c as *const RunConfig).cast();
            for input in [
                arg(""),
                arg("あ"),
                arg("あx"),
                reml_string_t {
                    data: invalid.as_ptr().cast(),
                    length: 1,
                },
                reml_string_t {
                    data: std::ptr::null(),
                    length: -1,
                },
            ] {
                assert_eq!(
                    report(before_reml_parse_observe(p, input, cp)),
                    report(reml_parse_observe(p, input, cp)),
                    "text mode={mode}"
                );
            }
            for input in binary {
                assert_eq!(
                    report(before_reml_parse_observe_bytes(p, input, cp)),
                    report(reml_parse_observe_bytes(p, input, cp)),
                    "bytes mode={mode}"
                );
            }
        }
    }
    for p in [no_plan, text, byte, eof] {
        reml_parse_parser_release(p);
    }
    for input in binary {
        if !input.is_null() {
            unsafe { dec_ref(input) }
        }
    }
}
#[test]
fn kind_validation_and_owned_observation_survive_parser_and_input_drop() {
    let wrong = unsafe { reml_box_i64(9) };
    let byte = parser(Some(PlanNode::ByteAny));
    for observe in [before_reml_parse_observe_bytes, reml_parse_observe_bytes] {
        let shown = report(observe(std::ptr::null_mut(), wrong, std::ptr::null()));
        assert_eq!(shown["error"], "parse.observe.argument_invalid");
        let shown = report(observe(byte, wrong, std::ptr::null()));
        assert_eq!(shown["error"], "parse.binary.input_invalid");
    }
    for run in [before_reml_parse_run_bytes, reml_parse_run_bytes] {
        let bad = run(byte, wrong, std::ptr::null());
        assert_eq!(
            parse_error_ref_from_ptr(bad.diagnostics.cast())
                .unwrap()
                .message,
            "parse.binary.input_invalid"
        );
        assert!(reml_parse_result_release(bad));
    }
    reml_parse_parser_release(byte);
    unsafe { dec_ref(wrong) };
    for observe in [before_reml_parse_observe, reml_parse_observe] {
        let p = parser(Some(PlanNode::Literal { text: "あ".into() }));
        let source = "あ".to_owned();
        let raw = observe(p, arg(&source), std::ptr::null());
        drop(source);
        reml_parse_parser_release(p);
        let shown = report(raw);
        assert_eq!(shown["schema"], "reml.std-parse-observation/1");
        assert_eq!(shown["execution"]["status"], "success");
    }
    for length in [65_536, 8 * 1024 * 1024] {
        let source = "x".repeat(length);
        let p = parser(Some(PlanNode::Literal {
            text: source.clone(),
        }));
        let c = cfg(3);
        let cp = (&c as *const RunConfig).cast();
        let before = before_reml_parse_observe(p, arg(&source), cp);
        let current = reml_parse_observe(p, arg(&source), cp);
        drop(c);
        drop(source);
        reml_parse_parser_release(p);
        assert_eq!(
            report(before),
            report(current),
            "owned text length={length}"
        );
        let p = parser(Some(PlanNode::ByteAny));
        let source = unsafe { crate::net_box_bytes(&vec![0xff; length]) };
        let before = before_reml_parse_observe_bytes(p, source, std::ptr::null());
        let current = reml_parse_observe_bytes(p, source, std::ptr::null());
        unsafe { dec_ref(source) };
        reml_parse_parser_release(p);
        assert_eq!(
            report(before),
            report(current),
            "owned bytes length={length}"
        );
    }
}
#[test]
fn kind_runner_timing_comparison_preserves_owned_execution_and_observation_results() {
    use std::{hint::black_box, time::Instant};
    let byte = parser(Some(PlanNode::ByteAny));
    let input = unsafe { crate::net_box_bytes(b"x") };
    let text = parser(Some(PlanNode::Literal { text: "あ".into() }));
    let output = lexer_output("x");
    let token = reml_parse_token_kind(1);
    for face in 0..4 {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut successes = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..1000 {
                    if face == 0 {
                        let r = if i == 0 {
                            before_reml_parse_run_bytes(black_box(byte), input, std::ptr::null())
                        } else {
                            reml_parse_run_bytes(black_box(byte), input, std::ptr::null())
                        };
                        successes[i] += usize::from(!r.value.is_null());
                        assert!(reml_parse_result_release(r));
                    } else if face == 1 {
                        let r = if i == 0 {
                            before_reml_parse_run_tokens(token, output, std::ptr::null())
                        } else {
                            reml_parse_run_tokens(token, output, std::ptr::null())
                        };
                        successes[i] += usize::from(!r.value.is_null());
                        assert!(reml_parse_result_release(r));
                    } else {
                        let raw = if face == 2 {
                            if i == 0 {
                                before_reml_parse_observe(text, arg("あ"), std::ptr::null())
                            } else {
                                reml_parse_observe(text, arg("あ"), std::ptr::null())
                            }
                        } else if i == 0 {
                            before_reml_parse_observe_bytes(byte, input, std::ptr::null())
                        } else {
                            reml_parse_observe_bytes(byte, input, std::ptr::null())
                        };
                        successes[i] += usize::from(raw.length > 0);
                        assert!(reml_parse_string_release(raw));
                    }
                }
                times[i] = start.elapsed().as_nanos();
            }
            assert_eq!(successes[0], successes[1]);
            println!(
                "CMR_KIND_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                times[0], times[1], successes[0]
            );
        }
    }
    for p in [byte, text, token] {
        reml_parse_parser_release(p);
    }
    assert!(reml_parse_lexer_output_release(output));
    unsafe { dec_ref(input) };
}
