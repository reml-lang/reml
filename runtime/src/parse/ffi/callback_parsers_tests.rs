//! Compares native ownership, rejection, plans, and state against the original callbacks.
use super::super::{
    canonical_parse_value_ptr, dec_ref, inc_ref, parse_error_ref_from_ptr, reml_box_i64,
    reml_closure_new, reml_parse_char, reml_parse_fail, reml_parse_ok, reml_parse_ok_value,
    reml_parse_parser_retain, reml_parse_result_release, reml_parse_run, reml_record_from,
    reml_string_t, reml_unbox_i64,
};
use super::*;
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
extern "C" fn before_reml_parse_and_then(
    _parser: *mut reml_parse_parser_t,
    _mapper: *mut c_void,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    if _mapper.is_null() {
        return parser_into_ptr(parser);
    }
    let mapper = MapperPtr::new(OwnedClosurePtr::from_borrowed(_mapper));
    let mapped = parser.and_then(move |value| unsafe {
        let mut argv = [value.ptr()];
        let next_ptr = reml_call(mapper.as_ptr(), 1, argv.as_mut_ptr());
        if next_ptr.is_null() {
            return combinator::fail("andThen mapper returned null");
        }
        match parser_from_ptr(next_ptr as *mut reml_parse_parser_t) {
            Some(next) => {
                // The Reml callback returns an owned temporary. After cloning into FfiParser,
                // release that temporary exactly once.
                reml_parse_parser_release(next_ptr as *mut reml_parse_parser_t);
                next
            }
            None => combinator::fail("andThen mapper returned null"),
        }
    });
    parser_into_ptr(mapped)
}

extern "C" fn before_reml_parse_map(
    _parser: *mut reml_parse_parser_t,
    _mapper: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    if _mapper.is_null() || unsafe { reml_get_type_tag(_mapper) } != REML_TAG_CLOSURE {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_mapper);
    let mapper = MapperPtr::new(callback.clone());
    let mapped = parser.map(move |value| unsafe {
        let mut argv = [value.ptr()];
        ParseValue(reml_call(mapper.as_ptr(), 1, argv.as_mut_ptr()))
    });
    match shared {
        Some(plan) => {
            let identity = next_plan_identity("runtime-callback");
            let mut mapped_plan = unary_runtime_plan(plan, |child| PlanNode::Map {
                child,
                callback: CallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.opaque".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                },
            });
            mapped_plan.insert_callback(identity, callback);
            parser_into_ptr_with_plan(mapped, mapped_plan)
        }
        None => parser_into_ptr(mapped),
    }
}

extern "C" fn before_reml_parse_map_unit(
    _parser: *mut reml_parse_parser_t,
    _mapper: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    if _mapper.is_null() {
        let parser = parser.map(|_| unit_value());
        return match shared {
            Some(plan) => parser_into_ptr_with_plan(parser, unitize_runtime_plan(plan)),
            None => parser_into_ptr(parser),
        };
    }
    let callback = OwnedClosurePtr::from_borrowed(_mapper);
    let mapper = MapperPtr::new(callback.clone());
    let mapped = parser.map(move |value| unsafe {
        let mut argv = [value.ptr()];
        let mapped = reml_call(mapper.as_ptr(), 1, argv.as_mut_ptr());
        if mapped.is_null() {
            unit_value()
        } else {
            ParseValue(mapped)
        }
    });
    match shared {
        Some(plan) => {
            let identity = next_plan_identity("runtime-map-unit");
            let mut mapped_plan = unary_runtime_plan(plan, |child| PlanNode::Map {
                child,
                callback: CallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.opaque".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                },
            });
            mapped_plan.insert_callback(identity, callback);
            parser_into_ptr_with_plan(mapped, mapped_plan)
        }
        None => parser_into_ptr(mapped),
    }
}

use std::sync::atomic::{AtomicUsize, Ordering};
static CALLS: AtomicUsize = AtomicUsize::new(0);
static TARGET: AtomicUsize = AtomicUsize::new(0);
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
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
    }
    c
}
fn reply_snapshot(reply: Reply<ParseValue>) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            rest,
            consumed,
            committed,
        } => {
            let rendered = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let shown = format!(
                "{rendered}:{span:?}:{:?}:{:?}:{consumed}:{committed}",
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
fn native_snapshot(raw: super::super::reml_parse_result_t) -> String {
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
    compare_plans(before, current);
    let parsers = [
        parser_from_ptr(before).unwrap(),
        parser_from_ptr(current).unwrap(),
    ];
    for input in ["", "あ", "あx", "x", "\r\nあ", "x\r\nあ"] {
        for mode in 0..8 {
            let c = cfg(mode);
            let saved = format!("{c:?}");
            for offset in input
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(input.len()))
            {
                let mut shown = Vec::new();
                for parser in &parsers {
                    let mut state = ParseState::new(input, c.clone());
                    state.set_input(state.input().advance(offset));
                    CALLS.store(0, Ordering::SeqCst);
                    let reply = parser.parse(&mut state);
                    shown.push((
                        reply_snapshot(reply),
                        CALLS.load(Ordering::SeqCst),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                    ));
                }
                assert_eq!(shown[0], shown[1]);
            }
            let mut values = Vec::new();
            for p in [before, current] {
                CALLS.store(0, Ordering::SeqCst);
                values.push((
                    native_snapshot(reml_parse_run(
                        p,
                        &arg(input),
                        (&c as *const RunConfig).cast(),
                    )),
                    CALLS.load(Ordering::SeqCst),
                ));
            }
            assert_eq!(values[0], values[1]);
            assert_eq!(saved, format!("{c:?}"));
        }
    }
    drop(parsers);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}

type Constructor = extern "C" fn(*mut reml_parse_parser_t, *mut c_void) -> *mut reml_parse_parser_t;
fn constructors() -> [(Constructor, Constructor); 3] {
    [
        (before_reml_parse_and_then, reml_parse_and_then),
        (before_reml_parse_map, reml_parse_map),
        (before_reml_parse_map_unit, reml_parse_map_unit),
    ]
}
fn compare_plans(before: *mut reml_parse_parser_t, current: *mut reml_parse_parser_t) {
    let mut plans = Vec::new();
    let mut all_ids = Vec::new();
    for p in [before, current] {
        let handle = runtime_plan_from_ptr(p);
        let mut ids = Vec::new();
        plans.push(handle.map(|h| {
            let mut plan = h.plan().clone();
            for (i, node) in plan.nodes.iter_mut().enumerate() {
                if let PlanNode::Map {
                    callback: CallbackRef::OpaqueClosure { identity, .. },
                    ..
                } = node
                {
                    assert!(h.callbacks().contains_key(identity));
                    ids.push(identity.clone());
                    *identity = format!("fixed-callback-{i}");
                }
            }
            serde_json::to_value(plan).unwrap()
        }));
        all_ids.push(ids);
    }
    assert_eq!(plans[0], plans[1]);
    assert_eq!(all_ids[0].len(), all_ids[1].len());
    for (old, new) in all_ids[0].iter().zip(&all_ids[1]) {
        let (op, on) = old.rsplit_once('-').unwrap();
        let (np, nn) = new.rsplit_once('-').unwrap();
        assert_eq!(op, np);
        assert_eq!(on.parse::<u64>().unwrap() + 1, nn.parse::<u64>().unwrap());
    }
}
unsafe extern "C" fn callback(env: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    CALLS.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { *argv };
    match unsafe { reml_unbox_i64(env) } {
        0 => std::ptr::null_mut(),
        1 => {
            if !value.is_null() && value != unit_value().ptr() {
                unsafe { inc_ref(value) }
            }
            value
        }
        2 => unsafe { reml_box_i64(73) },
        3 => {
            let p = TARGET.load(Ordering::SeqCst) as *mut reml_parse_parser_t;
            reml_parse_parser_retain(p);
            p.cast()
        }
        _ => {
            let n = unsafe { reml_box_i64(81) };
            let mut fields = [n, canonical_parse_value_ptr(ParseValue(value))];
            let out = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
            unsafe { dec_ref(n) };
            out
        }
    }
}
fn closure(mode: i64) -> *mut c_void {
    let env = unsafe { reml_box_i64(mode) };
    let c = unsafe { reml_closure_new(env, callback as *mut c_void) };
    unsafe { dec_ref(env) };
    c
}
fn owners(p: *mut reml_parse_parser_t) -> usize {
    unsafe {
        std::sync::Arc::increment_strong_count(p as *const FfiParser);
        let a = std::sync::Arc::from_raw(p as *const FfiParser);
        std::sync::Arc::strong_count(&a) - 1
    }
}
#[test]
fn callback_parsers_match_legacy_rejection_offsets_results_calls_config_and_plans() {
    let value = unsafe { reml_box_i64(19) };
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        reml_parse_fail(&arg("failure")),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    let target = reml_parse_char('x' as u32);
    TARGET.store(target as usize, Ordering::SeqCst);
    for (face, (before, current)) in constructors().into_iter().enumerate() {
        for &child in &children {
            compare(
                before(child, std::ptr::null_mut()),
                current(child, std::ptr::null_mut()),
            );
            for mode in if face == 0 {
                vec![0, 3]
            } else {
                vec![0, 1, 2, 4]
            } {
                let cb = closure(mode);
                let a = before(child, cb);
                let b = current(child, cb);
                unsafe { dec_ref(cb) };
                compare(a, b);
                assert_eq!(owners(target), 1);
            }
        }
        let unreadable = std::ptr::dangling_mut::<c_void>();
        assert!(before(std::ptr::null_mut(), unreadable).is_null());
        assert!(current(std::ptr::null_mut(), unreadable).is_null());
    }
    let wrong = unsafe { reml_box_i64(99) };
    assert!(before_reml_parse_map(children[0], wrong).is_null());
    assert!(reml_parse_map(children[0], wrong).is_null());
    unsafe { dec_ref(wrong) };
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
    TARGET.store(0, Ordering::SeqCst);
    reml_parse_parser_release(target);
}
#[test]
fn callbacks_and_owned_outputs_survive_release_of_caller_inputs() {
    let target = reml_parse_ok();
    TARGET.store(target as usize, Ordering::SeqCst);
    for (face, (before, current)) in constructors().into_iter().enumerate() {
        let value = unsafe { reml_box_i64(87) };
        let child = reml_parse_ok_value(value);
        unsafe { dec_ref(value) };
        let cb = closure(if face == 0 { 3 } else { 4 });
        let a = before(child, cb);
        let b = current(child, cb);
        unsafe { dec_ref(cb) };
        reml_parse_parser_release(child);
        let source = "x".repeat(8 * 1024 * 1024);
        let results = [
            reml_parse_run(a, &arg(&source), std::ptr::null()),
            reml_parse_run(b, &arg(&source), std::ptr::null()),
        ];
        drop(source);
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
        assert_eq!(native_snapshot(results[0]), native_snapshot(results[1]));
        assert_eq!(owners(target), 1);
    }
    TARGET.store(0, Ordering::SeqCst);
    reml_parse_parser_release(target);
}
#[test]
fn deep_callback_chains_match_legacy_results_and_call_counts_on_a_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for unit in [false, true] {
                let mut a = reml_parse_ok();
                let mut b = reml_parse_ok();
                let cb = closure(2);
                for _ in 0..32 {
                    let na = if unit {
                        before_reml_parse_map_unit(a, cb)
                    } else {
                        before_reml_parse_map(a, cb)
                    };
                    let nb = if unit {
                        reml_parse_map_unit(b, cb)
                    } else {
                        reml_parse_map(b, cb)
                    };
                    reml_parse_parser_release(a);
                    reml_parse_parser_release(b);
                    a = na;
                    b = nb;
                }
                unsafe { dec_ref(cb) };
                compare(a, b);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn callback_parser_timing_comparison_preserves_owned_results_and_call_counts() {
    use std::{hint::black_box, time::Instant};
    let target = reml_parse_ok();
    TARGET.store(target as usize, Ordering::SeqCst);
    let shared = reml_parse_char('あ' as u32);
    let legacy = reml_parse_fail(&arg("failure"));
    for (face, (before, current)) in constructors().into_iter().enumerate() {
        let cb = closure(if face == 0 { 3 } else { 2 });
        for (kind, child) in [shared, legacy].into_iter().enumerate() {
            for round in 0..5 {
                let mut times = [0u128; 2];
                let mut outcomes = [(0usize, 0usize); 2];
                for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                    CALLS.store(0, Ordering::SeqCst);
                    let start = Instant::now();
                    for _ in 0..2000 {
                        let p = if i == 0 {
                            before(black_box(child), cb)
                        } else {
                            current(black_box(child), cb)
                        };
                        let raw = reml_parse_run(p, &arg("あ"), std::ptr::null());
                        outcomes[i].0 += usize::from(!raw.value.is_null());
                        assert!(reml_parse_result_release(raw));
                        reml_parse_parser_release(p);
                    }
                    times[i] = start.elapsed().as_nanos();
                    outcomes[i].1 = CALLS.load(Ordering::SeqCst);
                }
                assert_eq!(outcomes[0], outcomes[1]);
                println!("CMR_CALLBACK_PERF face={face} kind={kind} round={round} before_ns={} current_ns={} outcome={:?}",times[0],times[1],outcomes[0]);
            }
        }
        unsafe { dec_ref(cb) };
    }
    assert_eq!(owners(target), 1);
    TARGET.store(0, Ordering::SeqCst);
    for p in [target, shared, legacy] {
        reml_parse_parser_release(p);
    }
}
