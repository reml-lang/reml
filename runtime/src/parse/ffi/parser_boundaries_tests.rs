//! Compares lookup, rejection, state, plans, ownership, and timing with the six original boundary operations.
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
fn before_parser_as_unit(parser: FfiParser) -> Parser<()> {
    parser.map(|_| ())
}

extern "C" fn before_reml_parse_between(
    _open: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
    _close: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared_open = runtime_plan_from_ptr(_open);
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_close = runtime_plan_from_ptr(_close);
    let open = match parser_from_ptr(_open) {
        Some(value) => before_parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let close = match parser_from_ptr(_close) {
        Some(value) => before_parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::between(open, parser, close);
    match (shared_open, shared_parser, shared_close) {
        (Some(open), Some(parser_plan), Some(close)) => {
            let middle = binary_runtime_plan(parser_plan, close, |left, right| {
                PlanNode::SkipRight { left, right }
            });
            parser_into_ptr_with_plan(
                parser,
                binary_runtime_plan(open, middle, |left, right| PlanNode::SkipLeft {
                    left,
                    right,
                }),
            )
        }
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_preceded(
    _pre: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared_pre = runtime_plan_from_ptr(_pre);
    let shared_parser = runtime_plan_from_ptr(_parser);
    let pre = match parser_from_ptr(_pre) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::preceded(pre, parser);
    match (shared_pre, shared_parser) {
        (Some(pre), Some(parser_plan)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(pre, parser_plan, |left, right| PlanNode::SkipLeft {
                left,
                right,
            }),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_terminated(
    _parser: *mut reml_parse_parser_t,
    _post: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_post = runtime_plan_from_ptr(_post);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let post = match parser_from_ptr(_post) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::terminated(parser, post);
    match (shared_parser, shared_post) {
        (Some(parser_plan), Some(post)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(parser_plan, post, |left, right| PlanNode::SkipRight {
                left,
                right,
            }),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_spanned(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    parser_into_ptr(combinator::spanned(parser).map(|(value, span)| {
        let span = before_make_span(
            span.start.byte as i64,
            span.start.line as i64,
            span.start.column as i64,
            span.end.byte as i64,
            span.end.line as i64,
            span.end.column as i64,
        );
        let value = canonical_parse_value_ptr(value);
        let mut values = [value, span];
        ParseValue(unsafe {
            let tuple = reml_tuple_from(values.len() as i64, values.as_mut_ptr());
            dec_ref(value);
            dec_ref(span);
            tuple
        })
    }))
}

extern "C" fn before_reml_parse_located(
    parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(parser) = parser_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(combinator::spanned(parser).map(|(value, span)| {
        let span = before_make_span(
            span.start.byte as i64,
            span.start.line as i64,
            span.start.column as i64,
            span.end.byte as i64,
            span.end.line as i64,
            span.end.column as i64,
        );
        // Canonical nominal-record layout: ["span", "synthetic", "value"].
        let synthetic = unsafe { reml_box_bool(0) };
        let value = canonical_parse_value_ptr(value);
        let mut values = [span, synthetic, value];
        ParseValue(unsafe {
            let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
            const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
            reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
            dec_ref(span);
            dec_ref(synthetic);
            dec_ref(value);
            record
        })
    }))
}

use std::ffi::c_void;
fn before_make_input_position(byte: i64, line: i64, column: i64) -> *mut c_void {
    unsafe {
        let byte_box = reml_box_i64(byte);
        let column_box = reml_box_i64(column);
        let line_box = reml_box_i64(line);
        // Record layout: ["byte", "column", "line"] (sorted by field name).
        let mut values = [byte_box, column_box, line_box];
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"byte\x1fcolumn\x1fline";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(byte_box);
        dec_ref(column_box);
        dec_ref(line_box);
        record
    }
}

fn before_make_span(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> *mut c_void {
    let start = before_make_input_position(start_byte, start_line, start_column);
    let end = before_make_input_position(end_byte, end_line, end_column);
    // Record layout: ["end", "start"] (sorted by field name).
    let mut values = [end, start];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"end\x1fstart";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(end);
        dec_ref(start);
        record
    }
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

type Unary = extern "C" fn(*mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
type Binary =
    extern "C" fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn unary_constructors() -> [(Unary, Unary); 2] {
    [
        (before_reml_parse_spanned, reml_parse_spanned),
        (before_reml_parse_located, reml_parse_located),
    ]
}
fn binary_constructors() -> [(Binary, Binary); 2] {
    [
        (before_reml_parse_preceded, reml_parse_preceded),
        (before_reml_parse_terminated, reml_parse_terminated),
    ]
}
#[test]
fn boundary_combinations_match_legacy_utf8_offsets_config_and_span_values() {
    let value = unsafe { reml_box_i64(73) };
    let fail = reml_parse_fail(&arg("failure"));
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_char('x' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        fail,
        reml_parse_cut(fail),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    for (before, current) in unary_constructors() {
        for &p in &children {
            compare(before(p), current(p));
        }
    }
    for (before, current) in binary_constructors() {
        for &left in &children {
            for &right in &children {
                compare(before(left, right), current(left, right));
            }
        }
        let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
        assert!(before(std::ptr::null_mut(), unreadable).is_null());
        assert!(current(std::ptr::null_mut(), unreadable).is_null());
    }
    for &open in &children {
        for &p in &children {
            for &close in &children {
                compare(
                    before_reml_parse_between(open, p, close),
                    reml_parse_between(open, p, close),
                );
            }
        }
    }
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    for ctor in [
        before_reml_parse_between
            as extern "C" fn(
                *mut reml_parse_parser_t,
                *mut reml_parse_parser_t,
                *mut reml_parse_parser_t,
            ) -> *mut reml_parse_parser_t,
        reml_parse_between,
    ] {
        assert!(ctor(std::ptr::null_mut(), unreadable, unreadable).is_null());
        assert!(ctor(children[2], std::ptr::null_mut(), unreadable).is_null());
    }
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn unit_projection_matches_legacy_success_consumption_commit_and_state() {
    let fail = reml_parse_fail(&arg("failure"));
    let children = [
        reml_parse_ok(),
        reml_parse_char('あ' as u32),
        reml_parse_cut(fail),
        fail,
    ];
    for raw in children {
        let parser = parser_from_ptr(raw).unwrap();
        let parsers = [
            before_parser_as_unit(parser.clone()),
            parser_as_unit(parser),
        ];
        for input in ["", "あ", "x"] {
            for mode in 0..8 {
                let mut shown = Vec::new();
                for p in &parsers {
                    let mut state = ParseState::new(input, cfg(mode));
                    let reply = p.parse(&mut state);
                    shown.push((
                        format!("{reply:?}"),
                        state.input().position(),
                        state.recovered,
                        format!("{:?}", state.take_diagnostics()),
                    ));
                }
                assert_eq!(shown[0], shown[1]);
            }
        }
        reml_parse_parser_release(raw);
    }
}
#[test]
fn boundary_results_survive_release_of_values_children_input_and_parser() {
    let value = unsafe { reml_box_i64(81) };
    let child = reml_parse_ok_value(value);
    unsafe { dec_ref(value) };
    let unit = reml_parse_ok();
    let pairs = [
        (
            before_reml_parse_between(unit, child, unit),
            reml_parse_between(unit, child, unit),
        ),
        (
            before_reml_parse_preceded(unit, child),
            reml_parse_preceded(unit, child),
        ),
        (
            before_reml_parse_terminated(child, unit),
            reml_parse_terminated(child, unit),
        ),
        (before_reml_parse_spanned(child), reml_parse_spanned(child)),
        (before_reml_parse_located(child), reml_parse_located(child)),
    ];
    reml_parse_parser_release(child);
    reml_parse_parser_release(unit);
    for (a, b) in pairs {
        let source = "x".repeat(8 * 1024 * 1024);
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
fn sixty_four_span_levels_match_legacy_graph_on_a_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for (before, current) in unary_constructors() {
                let mut a = reml_parse_char('あ' as u32);
                let mut b = reml_parse_char('あ' as u32);
                for _ in 0..64 {
                    let na = before(a);
                    let nb = current(b);
                    reml_parse_parser_release(a);
                    reml_parse_parser_release(b);
                    a = na;
                    b = nb;
                }
                compare(a, b);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
type Factory = fn(*mut reml_parse_parser_t, *mut reml_parse_parser_t) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 5] {
    [
        (
            |p, u| before_reml_parse_between(u, p, u),
            |p, u| reml_parse_between(u, p, u),
        ),
        (
            |p, u| before_reml_parse_preceded(u, p),
            |p, u| reml_parse_preceded(u, p),
        ),
        (
            |p, u| before_reml_parse_terminated(p, u),
            |p, u| reml_parse_terminated(p, u),
        ),
        (
            |p, _| before_reml_parse_spanned(p),
            |p, _| reml_parse_spanned(p),
        ),
        (
            |p, _| before_reml_parse_located(p),
            |p, _| reml_parse_located(p),
        ),
    ]
}
#[test]
fn boundary_parser_timing_comparison_preserves_shared_and_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let shared = reml_parse_char('あ' as u32);
    let unit = reml_parse_ok();
    let legacy = parser_into_ptr(parser_from_ptr(shared).unwrap());
    let legacy_unit = parser_into_ptr(parser_from_ptr(unit).unwrap());
    for (face, (before, current)) in factories().into_iter().enumerate() {
        for (kind, (child, other)) in [(shared, unit), (legacy, legacy_unit)]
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
                            before(black_box(child), other)
                        } else {
                            current(black_box(child), other)
                        };
                        let raw = reml_parse_run(p, &arg("あ"), std::ptr::null());
                        successes[i] += usize::from(!raw.value.is_null());
                        assert!(reml_parse_result_release(raw));
                        reml_parse_parser_release(p);
                    }
                    times[i] = start.elapsed().as_nanos();
                }
                assert_eq!(successes[0], successes[1]);
                println!("CMR_BOUNDARY_PERF face={face} kind={kind} round={round} before_ns={} current_ns={} success={}",times[0],times[1],successes[0]);
            }
        }
    }
    for p in [shared, unit, legacy, legacy_unit] {
        reml_parse_parser_release(p);
    }
}

extern "C" fn before_reml_parse_delimited(
    _a: *mut reml_parse_parser_t,
    _b: *mut reml_parse_parser_t,
    _c: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared_a = runtime_plan_from_ptr(_a);
    let shared_b = runtime_plan_from_ptr(_b);
    let shared_c = runtime_plan_from_ptr(_c);
    let a = match parser_from_ptr(_a) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let b = match parser_from_ptr(_b) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let c = match parser_from_ptr(_c) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::delimited(a, b, c);
    match (shared_a, shared_b, shared_c) {
        (Some(a), Some(b), Some(c)) => {
            let middle =
                binary_runtime_plan(b, c, |left, right| PlanNode::SkipRight { left, right });
            parser_into_ptr_with_plan(
                parser,
                binary_runtime_plan(a, middle, |left, right| PlanNode::SkipLeft { left, right }),
            )
        }
        _ => parser_into_ptr(parser),
    }
}

#[test]
fn delimited_child_combinations_match_legacy_rejection_plans_and_native_values() {
    let value = unsafe { reml_box_i64(19) };
    let fail = reml_parse_fail(&arg("delimited failure"));
    let children = [
        reml_parse_char('あ' as u32),
        reml_parse_char('x' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        fail,
        reml_parse_cut(fail),
        std::ptr::null_mut(),
    ];
    unsafe { dec_ref(value) };
    for &a in &children {
        for &b in &children {
            for &c in &children {
                compare(
                    before_reml_parse_delimited(a, b, c),
                    reml_parse_delimited(a, b, c),
                );
            }
        }
    }
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    for constructor in [before_reml_parse_delimited, reml_parse_delimited] {
        assert!(constructor(std::ptr::null_mut(), unreadable, unreadable).is_null());
        assert!(constructor(children[2], std::ptr::null_mut(), unreadable).is_null());
    }
    for child in children {
        if !child.is_null() {
            reml_parse_parser_release(child);
        }
    }
}
#[test]
fn delimited_owns_middle_value_after_inputs_children_and_parser_are_released() {
    let value = unsafe { reml_box_i64(91) };
    let child = reml_parse_ok_value(value);
    let boundary = reml_parse_ok();
    unsafe { dec_ref(value) };
    let parsers = [
        before_reml_parse_delimited(boundary, child, boundary),
        reml_parse_delimited(boundary, child, boundary),
    ];
    reml_parse_parser_release(child);
    reml_parse_parser_release(boundary);
    let source = "あ".repeat(32768);
    let results = parsers.map(|p| {
        super::super::partial_runner::run_partial_success(p, &arg(&source), std::ptr::null())
    });
    drop(source);
    for p in parsers {
        reml_parse_parser_release(p);
    }
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(results[0].value) },
        91
    );
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(results[1].value) },
        91
    );
    assert_eq!(native_snapshot(results[0]), native_snapshot(results[1]));
}
