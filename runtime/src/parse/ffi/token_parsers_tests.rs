//! Compares token kinds, UTF-8 boundaries, callbacks, and native ownership with the original token constructors.
use super::super::{
    dec_ref, inc_ref, parse_error_ref_from_ptr, parser_into_ptr, reml_adt_t, reml_box_i64,
    reml_closure_new, reml_parse_lexer_output_release, reml_parse_lexer_spec_decode,
    reml_parse_parser_release, reml_parse_result_release, reml_parse_run, reml_parse_run_tokens,
    reml_parse_tokenize, reml_unbox_i64, unit_value, ParseValue,
};
use super::*;
use crate::{
    parse::combinator::{Parser, Reply},
    run_config::RunConfig,
};
use std::sync::atomic::{AtomicUsize, Ordering};
fn before_token_only_parser(node: PlanNode) -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::fail("token parser requires std.parse.run_tokens"),
        primitive_runtime_plan(node),
    )
}

extern "C" fn before_reml_parse_token_any() -> *mut reml_parse_parser_t {
    before_token_only_parser(PlanNode::TokenAny)
}

extern "C" fn before_reml_parse_token_kind(kind: i64) -> *mut reml_parse_parser_t {
    let Ok(kind) = u32::try_from(kind) else {
        return std::ptr::null_mut();
    };
    before_token_only_parser(PlanNode::TokenKind { kind })
}

extern "C" fn before_reml_parse_token_lexeme(text: reml_string_t) -> *mut reml_parse_parser_t {
    let Ok(text) = string_from_ptr_checked(&text) else {
        return std::ptr::null_mut();
    };
    before_token_only_parser(PlanNode::TokenLexeme { text })
}

extern "C" fn before_reml_parse_token_position() -> *mut reml_parse_parser_t {
    before_token_only_parser(PlanNode::TokenPosition)
}

extern "C" fn before_reml_parse_token_view_any() -> *mut reml_parse_parser_t {
    before_token_only_parser(PlanNode::TokenViewAny)
}

extern "C" fn before_reml_parse_token_view_kind(kind: i64) -> *mut reml_parse_parser_t {
    let Ok(kind) = u32::try_from(kind) else {
        return std::ptr::null_mut();
    };
    before_token_only_parser(PlanNode::TokenViewKind { kind })
}

extern "C" fn before_reml_parse_token_view_lexeme(text: reml_string_t) -> *mut reml_parse_parser_t {
    let Ok(text) = string_from_ptr_checked(&text) else {
        return std::ptr::null_mut();
    };
    before_token_only_parser(PlanNode::TokenViewLexeme { text })
}

extern "C" fn before_reml_parse_token_decode(
    parser: *mut reml_parse_parser_t,
    decoder: *mut c_void,
) -> *mut reml_parse_parser_t {
    if decoder.is_null() {
        return std::ptr::null_mut();
    }
    let Some(shared) = runtime_plan_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    let Some(legacy) = parser_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    let identity = next_plan_identity("runtime-token-decode");
    let mut plan = unary_runtime_plan(shared, |child| PlanNode::TokenDecode {
        child,
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Record,
            output: ValueKind::Any,
        },
    });
    plan.insert_callback(identity, OwnedClosurePtr::from_borrowed(decoder));
    parser_into_ptr_with_plan(legacy, plan)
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
fn lexer_output(text: &str) -> *mut c_void {
    let spec = r#"{"version":1,"initial_mode":"default","modes":["default"],"rules":[{"name":"x","token_kind":1,"pattern":{"kind":"literal","text":"x"},"priority":0,"channel":"main","active_modes":["default"],"mode_action":{"kind":"stay"}},{"name":"あ","token_kind":2,"pattern":{"kind":"literal","text":"あ"},"priority":0,"channel":"main","active_modes":["default"],"mode_action":{"kind":"stay"}}],"limits":{"max_mode_depth":8,"max_token_bytes":1024,"max_rules":8,"max_pattern_states":128}}"#;
    let decoded = reml_parse_lexer_spec_decode(arg(spec));
    let payload = unsafe { (*(decoded as *const reml_adt_t)).payload };
    let output = reml_parse_tokenize(payload, arg("tokens"), arg(text));
    unsafe { dec_ref(decoded) };
    assert!(!output.is_null());
    output
}
fn result(p: *mut reml_parse_parser_t, output: *mut c_void, config: &RunConfig) -> String {
    let raw = reml_parse_run_tokens(p, output, (config as *const RunConfig).cast());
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
    let mut plans = Vec::new();
    let mut identities = Vec::new();
    for p in [before, current] {
        let handle = runtime_plan_from_ptr(p).unwrap();
        let mut plan = handle.plan().clone();
        let mut found = Vec::new();
        for node in &mut plan.nodes {
            if let PlanNode::TokenDecode {
                callback: CallbackRef::OpaqueClosure { identity, .. },
                ..
            } = node
            {
                assert!(identity.starts_with("runtime-token-decode-"));
                assert!(handle.callbacks().contains_key(identity));
                found.push(identity.clone());
                *identity = "fixed-token-callback".into();
            }
        }
        assert_eq!(handle.callbacks().len(), found.len());
        identities.push(found);
        plans.push(serde_json::to_value(plan).unwrap());
    }
    assert_eq!(plans[0], plans[1]);
    if !identities[0].is_empty() {
        assert_ne!(identities[0], identities[1]);
        let number = |s: &String| {
            s.strip_prefix("runtime-token-decode-")
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        assert_eq!(number(&identities[0][0]) + 1, number(&identities[1][0]));
    }
    for text in ["", "x", "xx", "あ", "xあ", "?"] {
        let output = lexer_output(text);
        for mode in 0..8 {
            let c = cfg(mode);
            let saved = format!("{c:?}");
            CALLS.store(0, Ordering::SeqCst);
            let left = result(before, output, &c);
            let calls = CALLS.swap(0, Ordering::SeqCst);
            let right = result(current, output, &c);
            assert_eq!(left, right);
            assert_eq!(calls, CALLS.load(Ordering::SeqCst));
            assert_eq!(saved, format!("{c:?}"));
        }
        assert!(reml_parse_lexer_output_release(output));
    }
    for p in [before, current] {
        let r = reml_parse_run(p, &arg("x"), std::ptr::null());
        assert!(r.value.is_null());
        assert!(parse_error_ref_from_ptr(r.diagnostics.cast()).is_some());
        assert!(reml_parse_result_release(r));
        reml_parse_parser_release(p);
    }
}
static CALLS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn decode(env: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    CALLS.fetch_add(1, Ordering::SeqCst);
    match unsafe { reml_unbox_i64(env) } {
        0 => std::ptr::null_mut(),
        1 => unsafe { reml_box_i64(73) },
        _ => {
            let value = unsafe { *argv };
            unsafe { inc_ref(value) };
            value
        }
    }
}
fn closure(mode: i64) -> *mut c_void {
    let env = unsafe { reml_box_i64(mode) };
    let closure = unsafe { reml_closure_new(env, decode as *mut c_void) };
    unsafe { dec_ref(env) };
    closure
}
#[test]
fn token_creation_matches_legacy_kinds_utf8_boundaries_and_token_views() {
    for (before, current) in [
        (before_reml_parse_token_any(), reml_parse_token_any()),
        (
            before_reml_parse_token_position(),
            reml_parse_token_position(),
        ),
        (
            before_reml_parse_token_view_any(),
            reml_parse_token_view_any(),
        ),
    ] {
        compare(before, current);
    }
    for kind in [-1, 0, 1, 2, u32::MAX as i64, u32::MAX as i64 + 1, i64::MAX] {
        compare(
            before_reml_parse_token_kind(kind),
            reml_parse_token_kind(kind),
        );
        compare(
            before_reml_parse_token_view_kind(kind),
            reml_parse_token_view_kind(kind),
        );
    }
    for source in ["", "x", "あ", "xx", "\r\n"] {
        compare(
            before_reml_parse_token_lexeme(arg(source)),
            reml_parse_token_lexeme(arg(source)),
        );
        compare(
            before_reml_parse_token_view_lexeme(arg(source)),
            reml_parse_token_view_lexeme(arg(source)),
        );
    }
    let invalid = [0xffu8];
    for text in [
        reml_string_t {
            data: invalid.as_ptr(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: -1,
        },
    ] {
        compare(
            before_reml_parse_token_lexeme(text),
            reml_parse_token_lexeme(text),
        );
        compare(
            before_reml_parse_token_view_lexeme(text),
            reml_parse_token_view_lexeme(text),
        );
    }
    assert!(reml_parse_token_kind(-1).is_null());
    assert!(reml_parse_token_view_kind(u32::MAX as i64 + 1).is_null());
}
#[test]
fn token_decode_matches_legacy_rejection_single_identity_and_callback_lifetime() {
    let no_plan = parser_into_ptr(Parser::new(|state| {
        let input = state.input().clone();
        Reply::Ok {
            value: unit_value(),
            span: input.span_to(&input),
            consumed: false,
            committed: false,
            rest: input,
        }
    }));
    let callback = closure(1);
    for child in [no_plan, std::ptr::null_mut()] {
        compare(
            before_reml_parse_token_decode(child, callback),
            reml_parse_token_decode(child, callback),
        );
    }
    reml_parse_parser_release(no_plan);
    unsafe { dec_ref(callback) };
    for mode in 0..3 {
        let child = reml_parse_token_view_kind(1);
        let callback = closure(mode);
        compare(
            before_reml_parse_token_decode(child, std::ptr::null_mut()),
            reml_parse_token_decode(child, std::ptr::null_mut()),
        );
        let before = before_reml_parse_token_decode(child, callback);
        let current = reml_parse_token_decode(child, callback);
        reml_parse_parser_release(child);
        unsafe { dec_ref(callback) };
        compare(before, current);
    }
}
#[test]
fn token_result_owns_nested_values_after_lexer_and_parser_drop() {
    for new in [false, true] {
        let child = reml_parse_token_view_any();
        let callback = closure(2);
        let p = if new {
            reml_parse_token_decode(child, callback)
        } else {
            before_reml_parse_token_decode(child, callback)
        };
        reml_parse_parser_release(child);
        unsafe { dec_ref(callback) };
        let output = lexer_output("あ");
        let raw = reml_parse_run_tokens(p, output, std::ptr::null());
        assert!(!raw.value.is_null());
        assert!(raw.diagnostics.is_null());
        let shown = format!("{:?}", ParseValue(raw.value));
        assert!(reml_parse_lexer_output_release(output));
        reml_parse_parser_release(p);
        assert_eq!(shown, format!("{:?}", ParseValue(raw.value)));
        assert!(shown.contains("あ"));
        assert!(reml_parse_result_release(raw));
    }
    let source = "あ".repeat(32_768);
    let before = before_reml_parse_token_lexeme(arg(&source));
    let current = reml_parse_token_lexeme(arg(&source));
    drop(source);
    compare(before, current);
}
#[test]
fn token_creation_and_decode_timing_comparison_preserves_ownership_and_single_registration() {
    use std::{hint::black_box, time::Instant};
    let child = reml_parse_token_view_any();
    let callback = closure(1);
    for face in 0..2 {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut counts = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let p = match (face, i) {
                        (0, 0) => before_reml_parse_token_lexeme(arg(black_box("あ"))),
                        (0, _) => reml_parse_token_lexeme(arg(black_box("あ"))),
                        (_, 0) => before_reml_parse_token_decode(black_box(child), callback),
                        (_, _) => reml_parse_token_decode(black_box(child), callback),
                    };
                    counts[i] += usize::from(!p.is_null());
                    reml_parse_parser_release(p);
                }
                times[i] = start.elapsed().as_nanos();
            }
            assert_eq!(counts[0], counts[1]);
            println!("CMR_TOKEN_CTOR_PERF face={face} round={round} before_ns={} current_ns={} success={}",times[0],times[1],counts[0]);
        }
    }
    reml_parse_parser_release(child);
    unsafe { dec_ref(callback) };
}
