//! Compares boundaries, ownership, state, and plans with the eight original repetition operations.
use super::super::{
    parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_cut, reml_parse_fail,
    reml_parse_ok, reml_parse_ok_value, reml_parse_parser_release, reml_parse_result_release,
    reml_parse_run, reml_string_t, unit_value,
};
use super::*;
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
fn before_parse_value_vec_to_list(values: Vec<ParseValue>) -> ParseValue {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        let value = canonical_parse_value_ptr(value);
        list = unsafe { list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    ParseValue(list)
}

fn before_repeat_bounds(min: i64, max: i64) -> Option<(usize, Option<usize>)> {
    if min < 0 {
        return None;
    }
    let min_usize = usize::try_from(min).ok()?;
    let max_opt = if max == -1 {
        None
    } else if max < -1 {
        return None;
    } else {
        let max_usize = usize::try_from(max).ok()?;
        if max_usize < min_usize {
            return None;
        }
        Some(max_usize)
    };
    Some((min_usize, max_opt))
}

extern "C" fn before_reml_parse_many(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.many().map(before_parse_value_vec_to_list);
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min: 0,
                max: None,
                discard: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_many1(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.many1().map(before_parse_value_vec_to_list);
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min: 1,
                max: None,
                discard: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_repeat(
    _parser: *mut reml_parse_parser_t,
    _min: i64,
    _max: i64,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let (min, max) = match before_repeat_bounds(_min, _max) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let shared_bounds = u32::try_from(min).ok().and_then(|min| {
        max.map(u32::try_from)
            .transpose()
            .ok()
            .map(|max| (min, max))
    });
    let parser = parser.repeat(min, max).map(before_parse_value_vec_to_list);
    match shared.zip(shared_bounds) {
        Some((plan, (min, max))) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min,
                max,
                discard: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_sep_by(
    _parser: *mut reml_parse_parser_t,
    _sep: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser).zip(runtime_plan_from_ptr(_sep));
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let sep = match parser_from_ptr(_sep) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.sep_by(sep).map(before_parse_value_vec_to_list);
    match shared {
        Some((item, separator)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(item, separator, |item, separator| PlanNode::Separated {
                item,
                separator,
                min: 0,
                allow_trailing: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_sep_by1(
    _parser: *mut reml_parse_parser_t,
    _sep: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser).zip(runtime_plan_from_ptr(_sep));
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let sep = match parser_from_ptr(_sep) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = parser.sep_by1(sep).map(before_parse_value_vec_to_list);
    match shared {
        Some((item, separator)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(item, separator, |item, separator| PlanNode::Separated {
                item,
                separator,
                min: 1,
                allow_trailing: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_many_till(
    _parser: *mut reml_parse_parser_t,
    _end: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let end = match parser_from_ptr(_end) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    parser_into_ptr(parser.many_till(end).map(before_parse_value_vec_to_list))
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
                value_snapshot(value.ptr())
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
        value_snapshot(raw.value),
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
    assert_eq!(
        runtime_plan_from_ptr(before).map(|h| serde_json::to_value(h.plan()).unwrap()),
        runtime_plan_from_ptr(current).map(|h| serde_json::to_value(h.plan()).unwrap())
    );
    let parsers = [
        parser_from_ptr(before).unwrap(),
        parser_from_ptr(current).unwrap(),
    ];
    for input in [
        "", "あ", "ああ", "あx", "あxあ", "あxあx", "x", "\r\nあ", "x\r\nあ",
    ] {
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
                    let reply = parser.parse(&mut state);
                    shown.push((
                        reply_snapshot(reply),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                        format!("{:?}", state.run_config),
                        state.recovered,
                        state.memo.len(),
                    ));
                }
                assert_eq!(shown[0], shown[1]);
            }
            assert_eq!(
                native_snapshot(reml_parse_run(
                    before,
                    &arg(input),
                    (&c as *const RunConfig).cast()
                )),
                native_snapshot(reml_parse_run(
                    current,
                    &arg(input),
                    (&c as *const RunConfig).cast()
                ))
            );
            assert_eq!(saved, format!("{c:?}"));
        }
    }
    drop(parsers);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}

type Unary = extern "C" fn(*mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
type Binary =
    extern "C" fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn unary_constructors() -> [(Unary, Unary); 2] {
    [
        (before_reml_parse_many, reml_parse_many),
        (before_reml_parse_many1, reml_parse_many1),
    ]
}
fn binary_constructors() -> [(Binary, Binary); 3] {
    [
        (before_reml_parse_sep_by, reml_parse_sep_by),
        (before_reml_parse_sep_by1, reml_parse_sep_by1),
        (before_reml_parse_many_till, reml_parse_many_till),
    ]
}
#[test]
fn repetition_child_combinations_match_legacy_utf8_offsets_config_and_native_results() {
    let value = unsafe { reml_box_i64(73) };
    let failure = reml_parse_fail(&arg("failure"));
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_char('x' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        failure,
        reml_parse_cut(failure),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    for (before, current) in unary_constructors() {
        for &child in &children {
            compare(before(child), current(child));
        }
    }
    for (before, current) in binary_constructors() {
        for &child in &children {
            for &other in &children {
                compare(before(child, other), current(child, other));
            }
        }
        let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
        assert!(before(std::ptr::null_mut(), unreadable).is_null());
        assert!(current(std::ptr::null_mut(), unreadable).is_null());
    }
    for child in children {
        if !child.is_null() {
            reml_parse_parser_release(child);
        }
    }
}
#[test]
fn repetition_preserves_native_ranges_shared_u32_bounds_and_unlimited_sentinel() {
    let scalar = reml_parse_char('あ' as u32);
    let unit = reml_parse_ok();
    let wide = i64::from(u32::MAX) + 1;
    let cases = [
        (-1, -1),
        (0, -2),
        (2, 1),
        (0, -1),
        (0, 0),
        (0, 1),
        (1, 1),
        (1, 3),
        (2, 3),
        (i64::from(u32::MAX), i64::from(u32::MAX)),
        (wide, wide),
        (0, wide),
        (i64::MAX, i64::MAX),
    ];
    for (min, max) in cases {
        assert_eq!(before_repeat_bounds(min, max), repeat_bounds(min, max));
        for child in [scalar, unit, std::ptr::null_mut()] {
            let a = before_reml_parse_repeat(child, min, max);
            let b = reml_parse_repeat(child, min, max);
            if !b.is_null() && (min > i64::from(u32::MAX) || max > i64::from(u32::MAX)) {
                assert!(
                    runtime_plan_from_ptr(b).is_none(),
                    "u32を超える範囲は旧legacy経路を維持"
                );
            }
            compare(a, b);
        }
    }
    assert_eq!(repeat_bounds(0, -1), Some((0, None)));
    assert_eq!(repeat_bounds(0, 0), Some((0, Some(0))));
    assert_eq!(
        shared_repeat_bounds(u32::MAX as usize, Some(u32::MAX as usize)),
        Some((u32::MAX, Some(u32::MAX)))
    );
    if usize::BITS > 32 {
        assert_eq!(shared_repeat_bounds(wide as usize, None), None);
    }
    reml_parse_parser_release(scalar);
    reml_parse_parser_release(unit);
}
fn flags(raw: *mut reml_parse_parser_t, input: &str) -> (bool, bool, bool, usize) {
    let parser = parser_from_ptr(raw).unwrap();
    let mut state = ParseState::new(input, RunConfig::default());
    let reply = parser.parse(&mut state);
    let flags = match &reply {
        Reply::Ok {
            consumed,
            committed,
            ..
        } => (true, *consumed, *committed),
        Reply::Err {
            consumed,
            committed,
            ..
        } => (false, *consumed, *committed),
    };
    let offset = state.input().position().byte;
    let _ = reply_snapshot(reply);
    (flags.0, flags.1, flags.2, offset)
}
#[test]
fn repetition_rejects_empty_body_skips_zero_count_and_preserves_final_consumption() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let child = parser_into_ptr(FfiParser::new(move |state| {
        seen.fetch_add(1, Ordering::SeqCst);
        let input = state.input().clone();
        let at = input.position();
        Reply::Ok {
            value: unit_value(),
            span: combinator_span(at),
            rest: input,
            consumed: false,
            committed: false,
        }
    }));
    for ctor in [
        before_reml_parse_repeat
            as extern "C" fn(*mut reml_parse_parser_t, i64, i64) -> *mut reml_parse_parser_t,
        reml_parse_repeat,
    ] {
        let p = ctor(child, 0, 0);
        assert_eq!(flags(p, "あ"), (true, false, false, 0));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        reml_parse_parser_release(p);
        let p = ctor(child, 0, 1);
        let parser = parser_from_ptr(p).unwrap();
        let mut state = ParseState::new("あ", RunConfig::default());
        match parser.parse(&mut state) {
            Reply::Err { error, .. } => assert_eq!(error.code, Some("parse.repeat.empty_success")),
            Reply::Ok { .. } => panic!("空成功を拒否"),
        }
        reml_parse_parser_release(p);
        calls.store(0, Ordering::SeqCst);
    }
    reml_parse_parser_release(child);
    let item = reml_parse_char('あ' as u32);
    let sep = reml_parse_char('x' as u32);
    for (index, (before, current)) in binary_constructors().into_iter().enumerate() {
        let a = before(item, sep);
        let b = current(item, sep);
        for input in ["あx", "あxあ", "あ"] {
            assert_eq!(flags(a, input), flags(b, input));
        }
        if index == 2 {
            assert!(runtime_plan_from_ptr(b).is_none());
            assert_eq!(flags(b, "あx"), (true, true, false, 4));
        } else {
            assert!(!flags(b, "あx").0, "末尾separatorは拒否");
        }
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
    }
    reml_parse_parser_release(item);
    reml_parse_parser_release(sep);
}
fn combinator_span(at: crate::parse::combinator::InputPosition) -> crate::parse::combinator::Span {
    crate::parse::combinator::Span { start: at, end: at }
}
#[test]
fn native_list_preserves_unit_projection_child_ownership_and_order() {
    use super::super::{list_nodes_from_value, reml_unbox_i64};
    for create in [
        before_parse_value_vec_to_list as fn(Vec<ParseValue>) -> ParseValue,
        parse_value_vec_to_list,
    ] {
        let value = unsafe { reml_box_i64(81) };
        let list = create(vec![unit_value(), ParseValue(value)]);
        let nodes = list_nodes_from_value(list.ptr()).unwrap();
        assert_eq!(nodes.len(), 2);
        assert!(nodes[0].is_null());
        assert_eq!(unsafe { reml_unbox_i64(nodes[1]) }, 81);
        unsafe { dec_ref(list.ptr()) };
        let empty = create(vec![]);
        assert_eq!(list_nodes_from_value(empty.ptr()).unwrap().len(), 0);
        unsafe { dec_ref(empty.ptr()) };
    }
}
#[test]
fn repetition_owns_results_after_releasing_values_children_input_and_parser() {
    use super::super::reml_parse_skip_l;
    let value = unsafe { reml_box_i64(81) };
    let scalar = reml_parse_char('あ' as u32);
    let ok = reml_parse_ok_value(value);
    unsafe { dec_ref(value) };
    let item = reml_parse_skip_l(scalar, ok);
    reml_parse_parser_release(scalar);
    reml_parse_parser_release(ok);
    let sep = reml_parse_char('x' as u32);
    let pairs = [
        (before_reml_parse_many(item), reml_parse_many(item)),
        (before_reml_parse_many1(item), reml_parse_many1(item)),
        (
            before_reml_parse_repeat(item, 1, 2),
            reml_parse_repeat(item, 1, 2),
        ),
        (
            before_reml_parse_sep_by(item, sep),
            reml_parse_sep_by(item, sep),
        ),
        (
            before_reml_parse_sep_by1(item, sep),
            reml_parse_sep_by1(item, sep),
        ),
        (
            before_reml_parse_many_till(item, sep),
            reml_parse_many_till(item, sep),
        ),
    ];
    reml_parse_parser_release(item);
    reml_parse_parser_release(sep);
    for (a, b) in pairs {
        let source = format!("あxあ{}", "y".repeat(8 * 1024 * 1024));
        let results = [
            super::super::partial_runner::run_partial_success(a, &arg(&source), std::ptr::null()),
            super::super::partial_runner::run_partial_success(b, &arg(&source), std::ptr::null()),
        ];
        assert!(!results[0].value.is_null());
        assert!(!results[1].value.is_null());
        drop(source);
        reml_parse_parser_release(a);
        reml_parse_parser_release(b);
        assert_eq!(native_snapshot(results[0]), native_snapshot(results[1]));
    }
}
#[test]
fn sixty_four_bounded_repetitions_match_legacy_plan_state_and_ownership_on_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let mut a = reml_parse_char('あ' as u32);
            let mut b = reml_parse_char('あ' as u32);
            for _ in 0..64 {
                let na = before_reml_parse_repeat(a, 1, 1);
                let nb = reml_parse_repeat(b, 1, 1);
                reml_parse_parser_release(a);
                reml_parse_parser_release(b);
                a = na;
                b = nb;
            }
            compare(a, b);
        })
        .unwrap()
        .join()
        .unwrap();
}
type Factory = fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 6] {
    [
        (|p, _| before_reml_parse_many(p), |p, _| reml_parse_many(p)),
        (
            |p, _| before_reml_parse_many1(p),
            |p, _| reml_parse_many1(p),
        ),
        (
            |p, _| before_reml_parse_repeat(p, 0, 2),
            |p, _| reml_parse_repeat(p, 0, 2),
        ),
        (
            |p, s| before_reml_parse_sep_by(p, s),
            |p, s| reml_parse_sep_by(p, s),
        ),
        (
            |p, s| before_reml_parse_sep_by1(p, s),
            |p, s| reml_parse_sep_by1(p, s),
        ),
        (
            |p, s| before_reml_parse_many_till(p, s),
            |p, s| reml_parse_many_till(p, s),
        ),
    ]
}
#[test]
fn repetition_timing_comparison_preserves_shared_and_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let shared = reml_parse_char('あ' as u32);
    let sep = reml_parse_char('x' as u32);
    let legacy = parser_into_ptr(parser_from_ptr(shared).unwrap());
    let legacy_sep = parser_into_ptr(parser_from_ptr(sep).unwrap());
    for (face, (before, current)) in factories().into_iter().enumerate() {
        for (kind, (child, separator)) in [(shared, sep), (legacy, legacy_sep)]
            .into_iter()
            .enumerate()
        {
            for round in 0..5 {
                let mut times = [0u128; 2];
                let mut successes = [0usize; 2];
                for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                    let start = Instant::now();
                    for _ in 0..2000 {
                        let p = if i == 0 {
                            before(black_box(child), separator)
                        } else {
                            current(black_box(child), separator)
                        };
                        let raw = reml_parse_run(p, &arg("あxあ"), std::ptr::null());
                        successes[i] += usize::from(!raw.value.is_null());
                        assert!(reml_parse_result_release(raw));
                        reml_parse_parser_release(p);
                    }
                    times[i] = start.elapsed().as_nanos();
                }
                assert_eq!(successes[0], successes[1]);
                println!("CMR_REPEAT_PERF face={face} kind={kind} round={round} before_ns={} current_ns={} success={}",times[0],times[1],successes[0]);
            }
        }
    }
    for p in [shared, sep, legacy, legacy_sep] {
        reml_parse_parser_release(p);
    }
}

// ParseValue::Debug prints a pointer for the unsupported native List tag.
// Instead, compare every element of the returned owned list while the parent is alive.
fn value_snapshot(raw: *mut std::ffi::c_void) -> String {
    serde_json::to_string(&value_tree(raw)).unwrap()
}
fn value_tree(raw: *mut std::ffi::c_void) -> serde_json::Value {
    use super::super::value_display::source_metadata;
    use super::super::{
        list_nodes_from_value, reml_adt_t, reml_array_t, reml_get_type_tag, reml_record_t,
        reml_unbox_float, REML_TAG_ADT, REML_TAG_ARRAY, REML_TAG_FLOAT, REML_TAG_LIST,
        REML_TAG_RECORD, REML_TAG_TUPLE,
    };
    if raw.is_null() {
        return serde_json::Value::Null;
    }
    if raw == unit_value().ptr() {
        return serde_json::json!(["internal-unit"]);
    }
    let tag = unsafe { reml_get_type_tag(raw) };
    match tag {
        0 | REML_TAG_LIST => {
            let children = list_nodes_from_value(raw)
                .unwrap()
                .into_iter()
                .map(value_tree)
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"kind":"list","children":children})
        }
        REML_TAG_ARRAY | REML_TAG_TUPLE => {
            let value = unsafe { &*raw.cast::<reml_array_t>() };
            assert!(value.len >= 0);
            let children = (0..value.len as usize)
                .map(|i| value_tree(unsafe { *value.items.add(i) }))
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"children":children})
        }
        REML_TAG_RECORD => {
            let value = unsafe { &*raw.cast::<reml_record_t>() };
            assert!(value.field_count >= 0);
            let children = (0..value.field_count as usize)
                .map(|i| value_tree(unsafe { *value.values.add(i) }))
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"schema":source_metadata(raw,false),"children":children})
        }
        REML_TAG_ADT => {
            let value = unsafe { &*raw.cast::<reml_adt_t>() };
            serde_json::json!({"tag":tag,"constructor":value.tag,"schema":source_metadata(raw,true),"payload":value_tree(value.payload)})
        }
        REML_TAG_FLOAT => {
            serde_json::json!({"tag":tag,"bits":unsafe{reml_unbox_float(raw)}.to_bits()})
        }
        _ => {
            let value = format!("{:?}", ParseValue(raw));
            assert!(
                !value.starts_with("ParseValue("),
                "未知tagをaddress除去で隠さない: {tag}"
            );
            serde_json::json!({"tag":tag,"value":value})
        }
    }
}
