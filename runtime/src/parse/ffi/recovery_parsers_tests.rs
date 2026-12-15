//! Compares evaluation order, native defaults, and diagnostics with the ten original recovery operations.
use super::*;
fn before_recovery_abi_value(
    value: *mut c_void,
) -> (ParseValue, PlanValue, Option<(String, usize)>) {
    if value.is_null() {
        return (unit_value(), PlanValue::Unit, None);
    }
    let identity = next_plan_identity("runtime-recovery-value");
    (
        ParseValue(value),
        PlanValue::Opaque {
            identity: identity.clone(),
            capability: "parse.value.opaque".into(),
        },
        Some((identity, value as usize)),
    )
}

fn before_attach_recovery_value(
    mut handle: RuntimePlanHandle,
    opaque: Option<(String, usize)>,
) -> RuntimePlanHandle {
    if let Some((identity, value)) = opaque {
        if let Some(value) = OwnedValuePtr::from_borrowed(value as *mut c_void) {
            handle.insert_value(identity, value);
        }
    }
    handle
}

extern "C" fn before_reml_parse_recover(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover(parser, until, with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: Vec::new(),
                        strategy: RecoveryStrategy::SkipUntil,
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_recover_with_default(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover_with_default(parser, until, with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: Vec::new(),
                        strategy: RecoveryStrategy::SkipUntil,
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_recover_until(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover_until(parser, until, with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: Vec::new(),
                        strategy: RecoveryStrategy::SkipUntil,
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_recover_with_insert(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _token: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let token = string_from_ptr(_token);
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover_with_insert(parser, until, token.clone(), with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: Vec::new(),
                        strategy: RecoveryStrategy::Insert { token },
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_recover_with_context(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _message: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let message = string_from_ptr(_message);
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover_with_context(parser, until, message.clone(), with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: vec![message.into()],
                        strategy: RecoveryStrategy::SkipUntil,
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_recover_missing(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _token: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let token = string_from_ptr(_token);
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::recover_missing(parser, until, token.clone(), with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: Vec::new(),
                        strategy: RecoveryStrategy::Insert { token },
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_panic_until(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_until = runtime_plan_from_ptr(_until);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let until = match parser_from_ptr(_until) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::panic_until(parser, until, with);
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                binary_runtime_plan(parser_plan, until_plan, |child, until| {
                    PlanNode::RecoverDefault {
                        child,
                        until,
                        value: plan_value,
                        context: vec!["panic".into()],
                        strategy: RecoveryStrategy::SkipUntil,
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

extern "C" fn before_reml_parse_panic_block(
    _parser: *mut reml_parse_parser_t,
    _open: *mut reml_parse_parser_t,
    _close: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let shared_parser = runtime_plan_from_ptr(_parser);
    let shared_open = runtime_plan_from_ptr(_open);
    let shared_close = runtime_plan_from_ptr(_close);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let open = match parser_from_ptr(_open) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let close = match parser_from_ptr(_close) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let (with, plan_value, opaque) = before_recovery_abi_value(_with);
    let parser = combinator::panic_block(parser, open, close, with);
    match (shared_parser, shared_open, shared_close) {
        (Some(parser_plan), Some(open_plan), Some(close_plan)) => parser_into_ptr_with_plan(
            parser,
            before_attach_recovery_value(
                compose_runtime_plans(vec![parser_plan, open_plan, close_plan], |nodes| {
                    PlanNode::RecoverBlock {
                        child: nodes[0],
                        open: nodes[1],
                        close: nodes[2],
                        value: plan_value,
                        context: vec!["panic_block".into()],
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_cut,
    reml_parse_fail, reml_parse_ok, reml_parse_ok_value, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run,
};
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
type Factory = fn(
    *mut reml_parse_parser_t,
    *mut reml_parse_parser_t,
    *mut c_void,
    *const reml_string_t,
) -> *mut reml_parse_parser_t;
fn factories() -> [(Factory, Factory); 8] {
    [
        (
            |p, u, v, _| before_reml_parse_recover(p, u, v),
            |p, u, v, _| reml_parse_recover(p, u, v),
        ),
        (
            |p, u, v, _| before_reml_parse_recover_with_default(p, u, v),
            |p, u, v, _| reml_parse_recover_with_default(p, u, v),
        ),
        (
            |p, u, v, _| before_reml_parse_recover_until(p, u, v),
            |p, u, v, _| reml_parse_recover_until(p, u, v),
        ),
        (
            |p, u, v, t| before_reml_parse_recover_with_insert(p, u, t, v),
            |p, u, v, t| reml_parse_recover_with_insert(p, u, t, v),
        ),
        (
            |p, u, v, t| before_reml_parse_recover_with_context(p, u, t, v),
            |p, u, v, t| reml_parse_recover_with_context(p, u, t, v),
        ),
        (
            |p, u, v, t| before_reml_parse_recover_missing(p, u, t, v),
            |p, u, v, t| reml_parse_recover_missing(p, u, t, v),
        ),
        (
            |p, u, v, _| before_reml_parse_panic_until(p, u, v),
            |p, u, v, _| reml_parse_panic_until(p, u, v),
        ),
        (
            |p, u, v, _| before_reml_parse_panic_block(p, u, u, v),
            |p, u, v, _| reml_parse_panic_block(p, u, u, v),
        ),
    ]
}
fn value_snapshot(value: ParseValue) -> String {
    if value.ptr() == unit_value().ptr() {
        "unit".into()
    } else {
        format!("{value:?}")
    }
}
fn native_snapshot(
    raw: super::super::reml_parse_result_t,
    borrowed_default: *mut c_void,
    legacy: bool,
) -> String {
    // A legacy default may be a borrowed alias. Keep the fixture's input owner alive.
    // This extra retain belongs to the test and does not count toward ownership balance in the implementation.
    if legacy && !borrowed_default.is_null() && raw.value == borrowed_default {
        unsafe { super::super::inc_ref(borrowed_default) };
    }
    let s = format!(
        "{}:{:?}",
        value_snapshot(ParseValue(raw.value)),
        parse_error_ref_from_ptr(raw.diagnostics.cast())
    );
    assert!(reml_parse_result_release(raw));
    s
}
fn reply_snapshot(reply: Reply<ParseValue>, borrowed_default: *mut c_void) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            rest,
            consumed,
            committed,
        } => {
            let shown = format!(
                "{}:{span:?}:{:?}:{consumed}:{committed}",
                value_snapshot(value),
                rest.position()
            );
            if !value.ptr().is_null()
                && value.ptr() != unit_value().ptr()
                && value.ptr() != borrowed_default
            {
                unsafe { dec_ref(value.ptr()) };
            }
            shown
        }
        failed @ Reply::Err { .. } => format!("{failed:?}"),
    }
}
fn config(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        require_eof: mode & 1 != 0,
        packrat: mode & 2 != 0,
        ..RunConfig::default()
    };
    c.extensions.insert(
        "recover".into(),
        serde_json::json!({"mode":if mode&4==0{"collect"}else{"fail_fast"}})
            .as_object()
            .unwrap()
            .clone(),
    );
    c
}
fn normalized_plan(raw: *mut reml_parse_parser_t) -> Option<serde_json::Value> {
    let handle = runtime_plan_from_ptr(raw)?;
    let mut plan = serde_json::to_value(handle.plan()).unwrap();
    fn visit(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::String(s) if s.starts_with("runtime-recovery-value-") => {
                *s = "runtime-recovery-value-normalized".into();
            }
            serde_json::Value::Array(a) => {
                for v in a {
                    visit(v)
                }
            }
            serde_json::Value::Object(o) => {
                for v in o.values_mut() {
                    visit(v)
                }
            }
            _ => {}
        }
    }
    visit(&mut plan);
    Some(plan)
}
fn compare(
    before: *mut reml_parse_parser_t,
    current: *mut reml_parse_parser_t,
    borrowed_default: *mut c_void,
) {
    assert_eq!(before.is_null(), current.is_null());
    if before.is_null() {
        return;
    }
    assert_eq!(normalized_plan(before), normalized_plan(current));
    let legacy = runtime_plan_from_ptr(before).is_none();
    let parsers = [
        parser_from_ptr(before).unwrap(),
        parser_from_ptr(current).unwrap(),
    ];
    for input in [
        "", "あ", "x", "x;", "あ;", "x{}", "x{{}}", "あx;", "\r\nあ;",
    ] {
        for mode in 0..8 {
            let c = config(mode);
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
                        reply_snapshot(reply, borrowed_default),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                        state.recovered,
                        state.memo.len(),
                        format!("{:?}", state.run_config),
                    ));
                }
                assert_eq!(shown[0], shown[1]);
            }
            assert_eq!(
                native_snapshot(
                    reml_parse_run(before, &arg(input), (&c as *const RunConfig).cast()),
                    borrowed_default,
                    legacy
                ),
                native_snapshot(
                    reml_parse_run(current, &arg(input), (&c as *const RunConfig).cast()),
                    borrowed_default,
                    legacy
                )
            );
            assert_eq!(saved, format!("{c:?}"));
        }
    }
    drop(parsers);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
#[test]
fn recovery_entry_points_match_shared_and_legacy_children_strategies_defaults_and_diagnostics() {
    let value = unsafe { reml_box_i64(37) };
    let fail = reml_parse_fail(&arg("failure"));
    let character = reml_parse_char('あ' as u32);
    let children = [
        character,
        reml_parse_char(';' as u32),
        reml_parse_ok(),
        reml_parse_ok_value(value),
        fail,
        reml_parse_cut(fail),
        parser_into_ptr(parser_from_ptr(character).unwrap()),
        std::ptr::null_mut(),
    ];
    for (before, current) in factories() {
        for &p in &children {
            for &u in &children {
                for v in [std::ptr::null_mut(), value] {
                    compare(
                        before(p, u, v, &arg("inserted/文脈")),
                        current(p, u, v, &arg("inserted/文脈")),
                        v,
                    );
                }
            }
        }
    }
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
    unsafe { dec_ref(value) };
}
#[test]
fn null_recovery_inputs_leave_later_parsers_tokens_and_defaults_unread() {
    let null = std::ptr::null_mut();
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    let value = std::ptr::dangling_mut::<c_void>();
    let text = std::ptr::dangling::<reml_string_t>();
    let unit = reml_parse_ok();
    for (before, current) in factories() {
        assert!(before(null, unreadable, value, text).is_null());
        assert!(current(null, unreadable, value, text).is_null());
        assert!(before(unit, null, value, text).is_null());
        assert!(current(unit, null, value, text).is_null());
    }
    assert!(before_reml_parse_panic_block(unit, unit, null, value).is_null());
    assert!(reml_parse_panic_block(unit, unit, null, value).is_null());
    reml_parse_parser_release(unit);
}
#[test]
fn shared_recovery_plan_owns_default_and_diagnostics_after_caller_releases_inputs() {
    for (before, current) in factories() {
        let value = unsafe { reml_box_i64(51) };
        let child = reml_parse_char('あ' as u32);
        let sync = reml_parse_char(';' as u32);
        let text = "文脈".repeat(16384);
        let parsers = [
            before(child, sync, value, &arg(&text)),
            current(child, sync, value, &arg(&text)),
        ];
        unsafe { dec_ref(value) };
        reml_parse_parser_release(child);
        reml_parse_parser_release(sync);
        drop(text);
        let source = "x;".to_owned();
        let c = config(0);
        let results =
            parsers.map(|p| reml_parse_run(p, &arg(&source), (&c as *const RunConfig).cast()));
        drop(c);
        drop(source);
        for p in parsers {
            reml_parse_parser_release(p);
        }
        assert_eq!(
            native_snapshot(results[0], std::ptr::null_mut(), false),
            native_snapshot(results[1], std::ptr::null_mut(), false)
        );
    }
}

#[test]
fn recovery_identity_increments_once_for_non_null_values_and_never_for_unit() {
    fn suffix(s: &str) -> u64 {
        s.rsplit('-').next().unwrap().parse().unwrap()
    }
    let value = unsafe { reml_box_i64(71) };
    let a = before_recovery_abi_value(value);
    let b = recovery_abi_value(value);
    assert_eq!(a.0.ptr(), b.0.ptr());
    assert_eq!(
        suffix(&b.2.as_ref().unwrap().0),
        suffix(&a.2.as_ref().unwrap().0) + 1
    );
    let probe = next_plan_identity("cmr-probe");
    assert_eq!(suffix(&probe), suffix(&b.2.as_ref().unwrap().0) + 1);
    assert!(before_recovery_abi_value(std::ptr::null_mut()).2.is_none());
    assert!(recovery_abi_value(std::ptr::null_mut()).2.is_none());
    assert_eq!(suffix(&next_plan_identity("cmr-probe")), suffix(&probe) + 1);
    let old = before_attach_recovery_value(
        super::super::runtime_plans::primitive_runtime_plan(PlanNode::Value { value: a.1 }),
        a.2,
    );
    let new = attach_recovery_value(
        super::super::runtime_plans::primitive_runtime_plan(PlanNode::Value { value: b.1 }),
        b.2,
    );
    unsafe { dec_ref(value) };
    drop(old);
    drop(new);
}
