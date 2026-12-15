//! Compares call order, argument ownership, minimum length, and results with the original native predicate callbacks.
use super::super::{
    parser_from_ptr, reml_box_bool, reml_box_i64, reml_closure_new, reml_parse_parser_release,
    reml_unbox_char, reml_unbox_i64, runtime_plan_from_ptr, string_from_value,
};
use super::*;
use crate::run_config::RunConfig;
fn before_call_predicate(predicate: *mut c_void, ch: char) -> bool {
    if predicate.is_null() {
        return false;
    }
    let arg = unsafe { reml_box_char(ch as u32) };
    let mut argv = [arg];
    let result = unsafe { reml_call(predicate, 1, argv.as_mut_ptr()) };
    let ok = if result.is_null() {
        false
    } else {
        unsafe { reml_unbox_bool(result) }
    };
    unsafe {
        dec_ref(arg);
        if !result.is_null() {
            dec_ref(result);
        }
    }
    ok
}

extern "C" fn before_reml_std_parse_satisfy_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut chars = start_input.remaining().char_indices();
        let Some((_, ch)) = chars.next() else {
            return Reply::Err {
                error: ParseError::new("satisfy: 入力がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        if before_call_predicate(pred.as_ptr(), ch) {
            let rest = start_input.advance(ch.len_utf8());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: ParseValue(unsafe { reml_box_char(ch as u32) }),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("satisfy: 条件に一致しません", start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::Satisfy {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        expected: "satisfy predicate".into(),
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

extern "C" fn before_reml_std_parse_take_while_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            if before_call_predicate(pred.as_ptr(), ch) {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        let token = &start_input.remaining()[..end];
        let boxed = box_string_from_str(token);
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: boxed,
            span,
            consumed: end > 0,
            committed: false,
            rest,
        }
    });
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::TakeWhile {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        min: 0,
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

extern "C" fn before_reml_std_parse_take_while1_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            if before_call_predicate(pred.as_ptr(), ch) {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if end == 0 {
            return Reply::Err {
                error: ParseError::new("takeWhile1: 1 文字以上が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        let token = &start_input.remaining()[..end];
        let boxed = box_string_from_str(token);
        state.set_input(rest.clone());
        Reply::Ok {
            value: boxed,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::TakeWhile {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        min: 1,
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
static TRACE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static RECORD: AtomicBool = AtomicBool::new(true);
unsafe extern "C" fn predicate(
    environment: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    let scalar = unsafe { reml_unbox_char(*argv) };
    if RECORD.load(Ordering::Relaxed) {
        TRACE.lock().unwrap().push(scalar);
    }
    let mode = unsafe { reml_unbox_i64(environment) };
    if mode == 2 {
        return std::ptr::null_mut();
    }
    let accepted = match mode {
        0 => scalar == 65 || (0x3040..=0x309f).contains(&scalar),
        1 => false,
        3 => true,
        _ => scalar % 2 == 0,
    };
    unsafe { reml_box_bool(u8::from(accepted)) }
}
fn callback(mode: i64) -> *mut c_void {
    let env = unsafe { reml_box_i64(mode) };
    let closure = unsafe { reml_closure_new(env, predicate as *const () as *mut c_void) };
    unsafe { dec_ref(env) };
    closure
}
fn pair(face: usize, mode: i64) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    let callback = callback(mode);
    let parsers = match face {
        0 => (
            before_reml_std_parse_satisfy_v1(callback),
            reml_std_parse_satisfy_v1(callback),
        ),
        1 => (
            before_reml_std_parse_take_while_v1(callback),
            reml_std_parse_take_while_v1(callback),
        ),
        _ => (
            before_reml_std_parse_take_while1_v1(callback),
            reml_std_parse_take_while1_v1(callback),
        ),
    };
    // Release the caller's native environment and closure owners, leaving only the parser captures and plan owner.
    unsafe { dec_ref(callback) };
    let normalize = |pointer| {
        let handle = runtime_plan_from_ptr(pointer).unwrap();
        let mut plan = handle.plan().clone();
        for node in &mut plan.nodes {
            match node {
                PlanNode::Satisfy {
                    callback: CallbackRef::OpaqueClosure { identity, .. },
                    ..
                }
                | PlanNode::TakeWhile {
                    callback: CallbackRef::OpaqueClosure { identity, .. },
                    ..
                } => {
                    assert!(identity.starts_with("runtime-predicate-"));
                    *identity = "比較時だけのfresh identity".into();
                }
                _ => {}
            }
        }
        format!("{plan:?}")
    };
    assert_eq!(normalize(parsers.0), normalize(parsers.1));
    parsers
}
fn config(mode: usize) -> RunConfig {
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
    cfg
}
fn observe(
    pointer: *mut reml_parse_parser_t,
    text: &str,
    offset: usize,
    cfg: RunConfig,
    scalar: bool,
) -> (String, Vec<u32>) {
    if pointer.is_null() {
        return ("null".into(), Vec::new());
    }
    TRACE.lock().unwrap().clear();
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, cfg);
    let initial = state.input().advance(offset);
    state.set_input(initial);
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            rest,
            span,
            consumed,
            committed,
        } => {
            let output = if scalar {
                format!("char:{}", unsafe { reml_unbox_char(value.ptr()) })
            } else {
                format!(
                    "str:{:?}",
                    string_from_value(value.ptr()).expect("述語走査の値がStrではない")
                )
            };
            unsafe { dec_ref(value.ptr()) };
            format!(
                "ok:{output}:{span:?}:{:?}:{consumed}:{committed}",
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
    (
        format!(
            "{shown}|{:?}|{:?}|{diagnostics:?}",
            state.input().position(),
            state.input().remaining()
        ),
        TRACE.lock().unwrap().clone(),
    )
}
#[test]
fn native_predicates_match_legacy_args_call_order_boolean_null_and_minimum_length() {
    RECORD.store(true, Ordering::Relaxed);
    for face in 0..3 {
        for callback_mode in 0..5 {
            let (old, new) = pair(face, callback_mode);
            for mode in 0..4 {
                for text in ["", "A", "x", "あいA😀", "Aあxい", "😀あ", "\r\nあ", "\0あ"]
                {
                    for offset in text
                        .char_indices()
                        .map(|(i, _)| i)
                        .chain(std::iter::once(text.len()))
                    {
                        assert_eq!(observe(old,text,offset,config(mode),face==0),observe(new,text,offset,config(mode),face==0),"face={face},callback={callback_mode},text={text:?},offset={offset},mode={mode}");
                    }
                }
            }
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
        }
    }
    for (old, new) in [
        (
            before_reml_std_parse_satisfy_v1(std::ptr::null_mut()),
            reml_std_parse_satisfy_v1(std::ptr::null_mut()),
        ),
        (
            before_reml_std_parse_take_while_v1(std::ptr::null_mut()),
            reml_std_parse_take_while_v1(std::ptr::null_mut()),
        ),
        (
            before_reml_std_parse_take_while1_v1(std::ptr::null_mut()),
            reml_std_parse_take_while1_v1(std::ptr::null_mut()),
        ),
    ] {
        assert!(old.is_null());
        assert!(new.is_null());
    }
    assert!(!before_call_predicate(std::ptr::null_mut(), 'あ'));
    assert!(!call_predicate(std::ptr::null_mut(), 'あ'));
}
#[test]
fn predicate_boundary_cases_preserve_callback_counts() {
    RECORD.store(true, Ordering::Relaxed);
    for face in 0..3 {
        let (old, new) = pair(face, 0);
        for pointer in [old, new] {
            let (shown, trace) = observe(pointer, "あいxう", 0, RunConfig::default(), face == 0);
            assert_eq!(
                trace,
                if face == 0 {
                    vec![0x3042]
                } else {
                    vec![0x3042, 0x3044, 120]
                }
            );
            assert!(shown.starts_with("ok:"));
            let (shown, trace) = observe(pointer, "x", 0, RunConfig::default(), face == 0);
            assert_eq!(trace, [120]);
            assert_eq!(shown.starts_with("ok:"), face == 1);
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new("x", RunConfig::default());
            match parser.parse(&mut state) {
                Reply::Ok {
                    value,
                    consumed,
                    committed,
                    ..
                } => {
                    assert_eq!(face, 1);
                    assert!(!consumed);
                    assert!(!committed);
                    assert_eq!(string_from_value(value.ptr()).as_deref(), Some(""));
                    unsafe { dec_ref(value.ptr()) };
                }
                Reply::Err {
                    consumed,
                    committed,
                    ..
                } => {
                    assert!(!consumed);
                    assert!(!committed);
                }
            }
            assert_eq!(state.input().position().byte, 0);
            reml_parse_parser_release(pointer);
        }
    }
}
#[test]
fn long_predicate_scan_and_owned_values_outlive_callback_parser_and_input_on_small_stack() {
    RECORD.store(false, Ordering::Relaxed);
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let input = "あ".repeat(65536);
            for face in 0..3 {
                let (old, new) = pair(face, 3);
                let mut values = Vec::new();
                for pointer in [old, new] {
                    let parser = parser_from_ptr(pointer).unwrap();
                    let mut state = ParseState::new(&input, RunConfig::default());
                    let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                        panic!("述語長入力が拒否された")
                    };
                    values.push(value.ptr());
                    drop(state);
                    drop(parser);
                    reml_parse_parser_release(pointer);
                }
                for value in values {
                    if face == 0 {
                        assert_eq!(unsafe { reml_unbox_char(value) }, 0x3042);
                    } else {
                        assert_eq!(string_from_value(value).as_deref(), Some(input.as_str()));
                    }
                    unsafe { dec_ref(value) };
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
    RECORD.store(true, Ordering::Relaxed);
}
#[test]
fn predicate_timing_comparison_preserves_callback_counts_and_owned_results() {
    use std::{hint::black_box, time::Instant};
    RECORD.store(false, Ordering::Relaxed);
    for face in 0..3 {
        let (old, new) = pair(face, 0);
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut widths = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("あいx"), RunConfig::default());
                    if let Reply::Ok { value, rest, .. } = parsers[index].parse(&mut state) {
                        widths[index] += rest.position().byte;
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(widths[0], widths[1]);
            println!(
                "CMR_PREDICATE_PERF face={face} round={round} before_ns={} current_ns={} widths={}",
                elapsed[0], elapsed[1], widths[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
    RECORD.store(true, Ordering::Relaxed);
}
