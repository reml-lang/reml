//! Compares synchronous bind entry points, failure priority, returned parser ownership, state, and timing with the original.
use super::super::{
    parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_cut, reml_parse_ok,
    reml_parse_parser_retain, reml_parse_result_release, reml_parse_run, reml_std_parse_string_v1,
    reml_string_t, reml_unbox_i64, unit_value,
};
use super::*;
use crate::parse::combinator::InputPosition;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};
struct BeforeRuntimeDoBindState {
    parse_state: *mut ParseState,
    failure: Option<Reply<ParseValue>>,
}

// Give the original behavior fixture a valid native header. The earlier unsafe call is excluded from the comparison.
#[repr(C)]
struct BeforeBindEnvironment {
    header: NativeBindHeader,
    state: BeforeRuntimeDoBindState,
}

extern "C" fn before_reml_parse_do_bind(
    env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    if env.is_null() || argc != 1 || argv.is_null() {
        return std::ptr::null_mut();
    }
    let bind = unsafe { &mut *(env as *mut BeforeRuntimeDoBindState) };
    if bind.failure.is_some() || bind.parse_state.is_null() {
        return std::ptr::null_mut();
    }
    let parser_ptr = unsafe { *argv } as *mut reml_parse_parser_t;
    let Some(parser) = parser_from_ptr(parser_ptr) else {
        bind.failure = Some(Reply::Err {
            error: ParseError::new("do-notation bind expects Parser", unsafe {
                (&*bind.parse_state).input().position()
            })
            .with_code("parse.do.bind_invalid"),
            consumed: false,
            committed: false,
        });
        return std::ptr::null_mut();
    };
    match parser.parse(unsafe { &mut *bind.parse_state }) {
        Reply::Ok { value, .. } => value.ptr(),
        failure @ Reply::Err { .. } => {
            bind.failure = Some(failure);
            std::ptr::null_mut()
        }
    }
}

extern "C" fn before_reml_parse_do_notation(build: *mut c_void) -> *mut reml_parse_parser_t {
    if build.is_null() {
        return std::ptr::null_mut();
    }
    let build = DoBuildPtr::new(OwnedClosurePtr::from_borrowed(build));
    let parser = Parser::new(move |state| {
        let start = state.input().clone();
        let mut bind_state = BeforeBindEnvironment {
            header: NativeBindHeader {
                refs: AtomicU32::new(1),
                type_tag: super::super::REML_TAG_INT,
            },
            state: BeforeRuntimeDoBindState {
                parse_state: state,
                failure: None,
            },
        };
        let bind = unsafe {
            reml_closure_new(
                (&mut bind_state as *mut BeforeBindEnvironment)
                    .cast::<u8>()
                    .add(8)
                    .cast(),
                before_reml_parse_do_bind as *mut c_void,
            )
        };
        let mut argv = [bind];
        let built_ptr = unsafe { reml_call(build.as_ptr(), 1, argv.as_mut_ptr()) };
        unsafe { dec_ref(bind) };
        if let Some(failure) = bind_state.state.failure {
            return failure;
        }
        let Some(built) = parser_from_ptr(built_ptr as *mut reml_parse_parser_t) else {
            return Reply::Err {
                error: ParseError::new(
                    "std.parse.do_notation builder must return Parser",
                    state.input().position(),
                )
                .with_code("parse.do.builder_invalid"),
                consumed: state.input().byte_offset() > start.byte_offset(),
                committed: false,
            };
        };
        // The builder returns an owned temporary. After cloning into FfiParser,
        // release that temporary exactly once.
        reml_parse_parser_release(built_ptr as *mut reml_parse_parser_t);
        match built.parse(state) {
            Reply::Ok {
                value,
                committed,
                rest,
                ..
            } => Reply::Ok {
                value,
                span: start.span_to(&rest),
                consumed: rest.byte_offset() > start.byte_offset(),
                committed,
                rest,
            },
            failure @ Reply::Err { .. } => failure,
        }
    });
    parser_into_ptr(parser)
}

fn arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}
fn cfg(mode: usize) -> crate::run_config::RunConfig {
    let mut c = crate::run_config::RunConfig {
        require_eof: mode & 1 != 0,
        packrat: mode & 2 != 0,
        ..crate::run_config::RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
    }
    c
}
fn observe(reply: Reply<ParseValue>) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let rendered = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let shown = format!(
                "{rendered}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                rest.position(),
                rest.remaining()
            );
            if !value.ptr().is_null() && value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            shown
        }
        failure @ Reply::Err { .. } => format!("{failure:?}"),
    }
}
static BUILD_CALLS: AtomicUsize = AtomicUsize::new(0);
static TRACE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static RETURN_PARSER: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn build(env: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    BUILD_CALLS.fetch_add(1, Ordering::SeqCst);
    let mode = unsafe { reml_unbox_i64(env) };
    let bind = unsafe { *argv };
    if mode == 0 {
        return reml_std_parse_string_v1(&arg("あb")).cast();
    }
    if mode == 1 {
        return std::ptr::null_mut();
    }
    if mode == 8 || mode == 9 {
        if mode == 9 {
            let mut missing = [std::ptr::null_mut()];
            assert!(unsafe { reml_call(bind, 1, missing.as_mut_ptr()) }.is_null());
        }
        let p = RETURN_PARSER.load(Ordering::SeqCst) as *mut reml_parse_parser_t;
        reml_parse_parser_retain(p);
        return p.cast();
    }
    let first = if mode == 5 {
        let child = reml_parse_char('x' as u32);
        let cut = reml_parse_cut(child);
        reml_parse_parser_release(child);
        cut
    } else {
        reml_parse_char('あ' as u32)
    };
    let mut args = [first.cast()];
    let value = unsafe { reml_call(bind, 1, args.as_mut_ptr()) };
    TRACE
        .lock()
        .unwrap()
        .push(format!("first:{}", !value.is_null()));
    reml_parse_parser_release(first);
    if !value.is_null() && value != unit_value().ptr() {
        unsafe { dec_ref(value) };
    }
    if mode == 2 {
        return if value.is_null() {
            std::ptr::null_mut()
        } else {
            reml_std_parse_string_v1(&arg("b")).cast()
        };
    }
    if mode == 3 {
        return std::ptr::null_mut();
    }
    if mode == 6 {
        let second = reml_parse_char('b' as u32);
        let mut args = [second.cast()];
        let value = unsafe { reml_call(bind, 1, args.as_mut_ptr()) };
        TRACE
            .lock()
            .unwrap()
            .push(format!("second:{}", !value.is_null()));
        reml_parse_parser_release(second);
        if !value.is_null() && value != unit_value().ptr() {
            unsafe { dec_ref(value) };
        }
        return if value.is_null() {
            std::ptr::null_mut()
        } else {
            reml_parse_ok().cast()
        };
    }
    let mut missing = [std::ptr::null_mut()];
    let value = unsafe { reml_call(bind, 1, missing.as_mut_ptr()) };
    assert!(value.is_null());
    TRACE.lock().unwrap().push("missing".into());
    let second = reml_parse_char('b' as u32);
    let mut args = [second.cast()];
    let value = unsafe { reml_call(bind, 1, args.as_mut_ptr()) };
    TRACE
        .lock()
        .unwrap()
        .push(format!("suppressed:{}", !value.is_null()));
    reml_parse_parser_release(second);
    assert!(value.is_null());
    std::ptr::null_mut()
}
fn builder(mode: i64) -> *mut c_void {
    let env = unsafe { reml_box_i64(mode) };
    let ptr = unsafe { reml_closure_new(env, build as *mut c_void) };
    unsafe { dec_ref(env) };
    ptr
}
#[test]
fn do_builder_and_bind_match_legacy_state_spans_commit_and_failure_priority() {
    assert!(reml_parse_do_notation(std::ptr::null_mut()).is_null());
    for mode in 0..7 {
        let closure = builder(mode);
        let before = before_reml_parse_do_notation(closure);
        let current = reml_parse_do_notation(closure);
        unsafe { dec_ref(closure) };
        let parsers = [
            parser_from_ptr(before).unwrap(),
            parser_from_ptr(current).unwrap(),
        ];
        for config in 0..8 {
            for input in ["", "あ", "あb", "あbx", "x", "\r\nあb"] {
                let mut shown = Vec::new();
                for parser in &parsers {
                    let mut state = ParseState::new(input, cfg(config));
                    TRACE.lock().unwrap().clear();
                    BUILD_CALLS.store(0, Ordering::SeqCst);
                    let reply = parser.parse(&mut state);
                    shown.push((
                        observe(reply),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                        TRACE.lock().unwrap().clone(),
                        BUILD_CALLS.load(Ordering::SeqCst),
                    ));
                }
                assert_eq!(
                    shown[0], shown[1],
                    "builder={mode} config={config} input={input:?}"
                );
            }
        }
        drop(parsers);
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
    }
}
#[test]
fn invalid_bind_operands_skip_parser_execution_and_preserve_failure_state() {
    let parser = reml_parse_char('あ' as u32);
    for malformed in 0..6 {
        let mut left = ParseState::new("あb", cfg(0));
        let mut right = ParseState::new("あb", cfg(0));
        let initial = || Reply::Err {
            error: ParseError::new(
                "saved",
                InputPosition {
                    byte: 7,
                    line: 3,
                    column: 5,
                },
            ),
            consumed: true,
            committed: true,
        };
        let mut before = BeforeRuntimeDoBindState {
            parse_state: if malformed == 4 {
                std::ptr::null_mut()
            } else {
                &mut left
            },
            failure: if malformed == 5 {
                Some(initial())
            } else {
                None
            },
        };
        let mut current = RuntimeDoBindState {
            parse_state: if malformed == 4 {
                std::ptr::null_mut()
            } else {
                &mut right
            },
            failure: if malformed == 5 {
                Some(initial())
            } else {
                None
            },
        };
        let mut argv = [if malformed == 3 {
            std::ptr::null_mut()
        } else {
            parser.cast()
        }];
        let (argc, argv) = if malformed == 1 {
            (0, argv.as_mut_ptr())
        } else if malformed == 2 {
            (1, std::ptr::null_mut())
        } else {
            (1, argv.as_mut_ptr())
        };
        let old_env = if malformed == 0 {
            std::ptr::null_mut()
        } else {
            (&mut before as *mut BeforeRuntimeDoBindState).cast()
        };
        let new_env = if malformed == 0 {
            std::ptr::null_mut()
        } else {
            (&mut current as *mut RuntimeDoBindState).cast()
        };
        assert!(before_reml_parse_do_bind(old_env, argc, argv).is_null());
        assert!(reml_parse_do_bind(new_env, argc, argv).is_null());
        assert_eq!(
            format!("{:?}", before.failure),
            format!("{:?}", current.failure)
        );
        assert_eq!(left.input().position(), right.input().position());
        assert_eq!(left.input().byte_offset(), 0);
    }
    reml_parse_parser_release(parser);
}
#[test]
fn builder_result_retains_transferred_parser_and_result_after_caller_release() {
    for new in [false, true] {
        let closure = builder(0);
        let p = if new {
            reml_parse_do_notation(closure)
        } else {
            before_reml_parse_do_notation(closure)
        };
        unsafe { dec_ref(closure) };
        let source = "あb".to_owned();
        let raw = reml_parse_run(p, &arg(&source), std::ptr::null());
        assert!(raw.diagnostics.is_null());
        assert!(!raw.value.is_null());
        let shown = format!("{:?}", ParseValue(raw.value));
        drop(source);
        reml_parse_parser_release(p);
        assert_eq!(shown, format!("{:?}", ParseValue(raw.value)));
        assert_eq!(shown, "\"あb\"");
        assert!(reml_parse_result_release(raw));
    }
    fn parser_owners(p: *mut reml_parse_parser_t) -> usize {
        let raw = p as *const Parser<ParseValue>;
        unsafe {
            std::sync::Arc::increment_strong_count(raw);
        }
        let observer = unsafe { std::sync::Arc::from_raw(raw) };
        let owners = std::sync::Arc::strong_count(&observer) - 1;
        drop(observer);
        owners
    }
    for mode in [8, 9] {
        for new in [false, true] {
            let returned = reml_parse_ok();
            RETURN_PARSER.store(returned as usize, Ordering::SeqCst);
            let callback = builder(mode);
            let p = if new {
                reml_parse_do_notation(callback)
            } else {
                before_reml_parse_do_notation(callback)
            };
            unsafe { dec_ref(callback) };
            assert_eq!(parser_owners(returned), 1);
            let raw = reml_parse_run(p, &arg(""), std::ptr::null());
            if mode == 8 {
                assert!(!raw.value.is_null());
                assert_eq!(parser_owners(returned), 1);
            } else {
                assert!(raw.value.is_null());
                assert_eq!(
                    parse_error_ref_from_ptr(raw.diagnostics.cast())
                        .unwrap()
                        .code,
                    Some("parse.do.bind_invalid")
                );
                assert_eq!(parser_owners(returned), if new { 1 } else { 2 });
            }
            assert!(reml_parse_result_release(raw));
            reml_parse_parser_release(p);
            // Release only the old path's leftover owner in the fixture to avoid a second release after the fix.
            if mode == 9 && !new {
                reml_parse_parser_release(returned);
            }
            assert_eq!(parser_owners(returned), 1);
            reml_parse_parser_release(returned);
            RETURN_PARSER.store(0, Ordering::SeqCst);
        }
    }
    // Preserve the private stack environment layout and its single mutable state pointer.
    assert_eq!(
        std::mem::size_of::<RuntimeDoBindState>(),
        std::mem::size_of::<BeforeRuntimeDoBindState>()
    );
    assert_eq!(
        std::mem::align_of::<RuntimeDoBindState>(),
        std::mem::align_of::<BeforeRuntimeDoBindState>()
    );
}
#[test]
fn synchronous_do_builder_timing_comparison_preserves_single_calls_and_results() {
    use std::{hint::black_box, time::Instant};
    for mode in [0, 2, 4] {
        let callback = builder(mode);
        let handles = [
            before_reml_parse_do_notation(callback),
            reml_parse_do_notation(callback),
        ];
        unsafe { dec_ref(callback) };
        let parsers = [
            parser_from_ptr(handles[0]).unwrap(),
            parser_from_ptr(handles[1]).unwrap(),
        ];
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut calls = [0usize; 2];
            let mut successes = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                BUILD_CALLS.store(0, Ordering::SeqCst);
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("あb"), cfg(0));
                    let reply = parsers[index].parse(&mut state);
                    successes[index] += usize::from(matches!(reply, Reply::Ok { .. }));
                    black_box(observe(reply));
                }
                times[index] = start.elapsed().as_nanos();
                calls[index] = BUILD_CALLS.load(Ordering::SeqCst);
            }
            assert_eq!(calls, [2000, 2000]);
            assert_eq!(successes[0], successes[1]);
            println!(
                "CMR_DO_PERF mode={mode} round={round} before_ns={} current_ns={} success={}",
                times[0], times[1], successes[0]
            );
        }
        TRACE.lock().unwrap().clear();
        drop(parsers);
        for p in handles {
            reml_parse_parser_release(p);
        }
    }
}
static NESTED_CALLS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn nested_builder(
    env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    NESTED_CALLS.fetch_add(1, Ordering::SeqCst);
    let encoded = unsafe { reml_unbox_i64(env) };
    let depth = encoded / 2;
    let new = encoded % 2 != 0;
    if depth == 0 {
        return reml_std_parse_string_v1(&arg("あ")).cast();
    }
    let env = unsafe { reml_box_i64((depth - 1) * 2 + i64::from(new)) };
    let callback = unsafe { reml_closure_new(env, nested_builder as *mut c_void) };
    unsafe { dec_ref(env) };
    let p = if new {
        reml_parse_do_notation(callback)
    } else {
        before_reml_parse_do_notation(callback)
    };
    unsafe { dec_ref(callback) };
    p.cast()
}
#[test]
fn deep_sequential_builder_preserves_input_budget_and_callback_count_on_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for depth in [0, 16, 128] {
                for mode in [0, 1, 4] {
                    let mut shown = Vec::new();
                    for new in [false, true] {
                        let env = unsafe { reml_box_i64(depth * 2 + i64::from(new)) };
                        let callback =
                            unsafe { reml_closure_new(env, nested_builder as *mut c_void) };
                        unsafe { dec_ref(env) };
                        let p = if new {
                            reml_parse_do_notation(callback)
                        } else {
                            before_reml_parse_do_notation(callback)
                        };
                        unsafe { dec_ref(callback) };
                        let parser = parser_from_ptr(p).unwrap();
                        let mut state = ParseState::new("あ", cfg(mode));
                        NESTED_CALLS.store(0, Ordering::SeqCst);
                        let reply = parser.parse(&mut state);
                        let calls = NESTED_CALLS.load(Ordering::SeqCst);
                        if mode < 4 {
                            assert!(matches!(reply, Reply::Ok { .. }));
                            assert_eq!(calls, depth as usize + 1);
                        }
                        shown.push((observe(reply), state.input().position(), calls));
                        drop(parser);
                        reml_parse_parser_release(p);
                    }
                    assert_eq!(shown[0], shown[1], "depth={depth} mode={mode}");
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn native_stack_header_layout_and_synchronous_rc_are_exact() {
    use std::sync::atomic::Ordering;
    assert_eq!(std::mem::size_of::<NativeBindHeader>(), 8);
    assert_eq!(std::mem::offset_of!(NativeBindEnvironment, state), 8);
    for _ in 0..10_000 {
        let mut state = ParseState::new("あ😀", Default::default());
        let mut env = NativeBindEnvironment::new(&mut state);
        let base = (&mut env as *mut NativeBindEnvironment).cast::<u8>();
        let payload = env.payload_ptr();
        assert_eq!(payload.cast::<u8>(), unsafe { base.add(8) });
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 1);
        assert_eq!(
            unsafe { super::super::reml_get_type_tag(payload) },
            super::super::REML_TAG_INT
        );
        let closure = unsafe { reml_closure_new(payload, reml_parse_do_bind as *mut c_void) };
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 2);
        let mut argv = [std::ptr::null_mut()];
        assert!(unsafe { reml_call(closure, 1, argv.as_mut_ptr()) }.is_null());
        let before = observe(env.state.failure.clone().unwrap());
        assert!(before.contains("parse.do.bind_invalid"));
        assert!(unsafe { reml_call(closure, 1, argv.as_mut_ptr()) }.is_null());
        assert_eq!(observe(env.state.failure.clone().unwrap()), before);
        unsafe { dec_ref(closure) };
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 1);
        assert_eq!(env.state.parse_state, &mut state as *mut ParseState);
        assert_eq!(state.input().remaining(), "あ😀");
    }
}

#[test]
fn failed_bind_releases_unused_return_owner_without_parsing_it() {
    use std::sync::Arc;
    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    for new in [false, true] {
        for _ in 0..1000 {
            let drops = Arc::new(AtomicUsize::new(0));
            let calls = Arc::new(AtomicUsize::new(0));
            let probe = DropProbe(drops.clone());
            let parse_calls = calls.clone();
            let returned = parser_into_ptr(Parser::new(move |_| {
                std::hint::black_box(&probe);
                parse_calls.fetch_add(1, Ordering::SeqCst);
                panic!("失敗後の返却Parserを実行してはならない");
            }));
            RETURN_PARSER.store(returned as usize, Ordering::SeqCst);
            let callback = builder(9);
            let parser = if new {
                reml_parse_do_notation(callback)
            } else {
                before_reml_parse_do_notation(callback)
            };
            unsafe { dec_ref(callback) };
            let before_calls = BUILD_CALLS.load(Ordering::SeqCst);
            let raw = reml_parse_run(parser, &arg("あb"), std::ptr::null());
            assert!(raw.value.is_null());
            assert_eq!(
                parse_error_ref_from_ptr(raw.diagnostics.cast())
                    .unwrap()
                    .code,
                Some("parse.do.bind_invalid")
            );
            assert_eq!(BUILD_CALLS.load(Ordering::SeqCst), before_calls + 1);
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            reml_parse_parser_release(returned);
            assert_eq!(drops.load(Ordering::SeqCst), usize::from(new));
            if !new {
                // The comparison fixture releases the owner that leaked in the original exactly once.
                reml_parse_parser_release(returned);
            }
            assert_eq!(drops.load(Ordering::SeqCst), 1);
            assert!(reml_parse_result_release(raw));
            reml_parse_parser_release(parser);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
            RETURN_PARSER.store(0, Ordering::SeqCst);
        }
    }
}
