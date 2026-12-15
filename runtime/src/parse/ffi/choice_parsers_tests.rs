//! Compares array rejection, child order, shared plan coverage, and ownership against the original choice parser.
use super::*;

#[test]
fn reml_array_choice_keeps_parsers_alive_after_releasing_the_elements() {
    extern "C" {
        fn reml_foreign_owner_new(payload: *mut c_void, release: *mut c_void) -> *mut c_void;
    }

    let mut owners = ['a', 'b'].map(|ch| unsafe {
        reml_foreign_owner_new(
            reml_parse_char(ch as u32).cast(),
            reml_parse_parser_release as *mut c_void,
        )
    });
    let mut array = reml_array_t {
        len: owners.len() as i64,
        items: owners.as_mut_ptr(),
    };
    let choice = unsafe { reml_parse_choice_from_array(&mut array) };
    assert!(!choice.is_null());
    for owner in owners {
        unsafe { dec_ref(owner) };
    }
    let mut state = ParseState::new("b", RunConfig::default());
    let Reply::Ok { value, .. } = parser_from_ptr(choice).unwrap().parse(&mut state) else {
        panic!("配列を解放した後も2番目の文字パーサーが成功するはずです");
    };
    unsafe { dec_ref(value.ptr()) };
    reml_parse_parser_release(choice);
}
pub unsafe extern "C" fn before_reml_parse_choice(
    _parsers: *mut reml_array_t,
) -> *mut reml_parse_parser_t {
    if _parsers.is_null() {
        return std::ptr::null_mut();
    }
    let array = unsafe { &*_parsers };
    if array.len <= 0 {
        return parser_into_ptr_with_plan(
            combinator::choice(Vec::new()),
            primitive_runtime_plan(PlanNode::Choice {
                alternatives: Vec::new(),
            }),
        );
    }
    if array.items.is_null() {
        return std::ptr::null_mut();
    }
    let slice = unsafe { std::slice::from_raw_parts(array.items, array.len as usize) };
    let mut parsers = Vec::with_capacity(slice.len());
    let mut shared = Vec::with_capacity(slice.len());
    let mut all_shared = true;
    for item in slice {
        let ptr = *item as *mut reml_parse_parser_t;
        match runtime_plan_from_ptr(ptr) {
            Some(plan) => shared.push(plan),
            None => all_shared = false,
        }
        let parser = match parser_from_ptr(ptr) {
            Some(value) => value,
            None => return std::ptr::null_mut(),
        };
        parsers.push(parser);
    }
    let parser = combinator::choice(parsers);
    if all_shared {
        parser_into_ptr_with_plan(
            parser,
            compose_runtime_plans(shared, |alternatives| PlanNode::Choice { alternatives }),
        )
    } else {
        parser_into_ptr(parser)
    }
}
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_parse_char, reml_parse_cut, reml_parse_fail,
    reml_parse_ok, reml_parse_parser_release, reml_parse_result_release, reml_parse_result_t,
    reml_parse_run, reml_string_t,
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
fn snapshot(result: reml_parse_result_t) -> String {
    let shown = format!(
        "{:?}:{:?}",
        ParseValue(result.value),
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    shown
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
            let shown = if value.ptr() == super::super::unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let s = format!(
                "{shown}:{span:?}:{:?}:{consumed}:{committed}",
                rest.position()
            );
            if !value.ptr().is_null() && value.ptr() != super::super::unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            s
        }
        err @ Reply::Err { .. } => format!("{err:?}"),
    }
}
fn compare(array: *mut reml_array_t) {
    let a = unsafe { before_reml_parse_choice(array) };
    let b = unsafe { reml_parse_choice(array) };
    assert_eq!(a.is_null(), b.is_null());
    if a.is_null() {
        return;
    }
    assert_eq!(
        runtime_plan_from_ptr(a).map(|h| serde_json::to_value(h.plan()).unwrap()),
        runtime_plan_from_ptr(b).map(|h| serde_json::to_value(h.plan()).unwrap())
    );
    let parsers = [parser_from_ptr(a).unwrap(), parser_from_ptr(b).unwrap()];
    for input in ["", "あ", "x", "xあ", "あx", "\nあ"] {
        for mode in 0..8 {
            let mut config = RunConfig {
                require_eof: mode & 1 != 0,
                packrat: mode & 2 != 0,
                ..RunConfig::default()
            };
            if mode & 4 != 0 {
                config.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0}).as_object().unwrap().clone());
            }
            for offset in input
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(input.len()))
            {
                let replies = parsers.each_ref().map(|p| {
                    let mut state = ParseState::new(input, config.clone());
                    state.set_input(state.input().advance(offset));
                    let reply = p.parse(&mut state);
                    (
                        reply_snapshot(reply),
                        state.input().position(),
                        format!("{:?}", state.take_diagnostics()),
                        state.recovered,
                        state.memo.len(),
                    )
                });
                assert_eq!(replies[0], replies[1]);
            }
            assert_eq!(
                snapshot(reml_parse_run(
                    a,
                    &arg(input),
                    (&config as *const RunConfig).cast()
                )),
                snapshot(reml_parse_run(
                    b,
                    &arg(input),
                    (&config as *const RunConfig).cast()
                ))
            );
        }
    }
    drop(parsers);
    reml_parse_parser_release(a);
    reml_parse_parser_release(b);
}
#[test]
fn choice_preserves_priority_shared_plans_and_backtracking_in_all_child_orders() {
    let utf8 = reml_parse_char('あ' as u32);
    let latin = reml_parse_char('x' as u32);
    let failure = reml_parse_fail(&arg("choice failure"));
    let children = [
        utf8,
        latin,
        failure,
        reml_parse_ok(),
        reml_parse_cut(failure),
        parser_into_ptr(parser_from_ptr(utf8).unwrap()),
        std::ptr::null_mut(),
    ];
    for &left in &children {
        for &middle in &children {
            for &right in &children {
                let mut items = [left.cast(), middle.cast(), right.cast()];
                let mut array = reml_array_t {
                    len: 3,
                    items: items.as_mut_ptr(),
                };
                compare(&mut array);
            }
        }
    }
    for p in children {
        if !p.is_null() {
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn choice_array_rejects_invalid_entries_without_reading_past_null() {
    compare(std::ptr::null_mut());
    for len in [i64::MIN, -1, 0] {
        let mut a = reml_array_t {
            len,
            items: std::ptr::dangling_mut(),
        };
        compare(&mut a);
    }
    let mut missing = reml_array_t {
        len: 1,
        items: std::ptr::null_mut(),
    };
    compare(&mut missing);
    let mut items = [std::ptr::null_mut(), std::ptr::dangling_mut()];
    let mut a = reml_array_t {
        len: 2,
        items: items.as_mut_ptr(),
    };
    compare(&mut a);
}
#[test]
fn owned_choice_keeps_shared_values_after_array_and_children_are_released() {
    let children = [reml_parse_char('x' as u32), reml_parse_char('あ' as u32)];
    let parsers = {
        let mut items = children.map(|p| p.cast());
        let mut a = reml_array_t {
            len: 2,
            items: items.as_mut_ptr(),
        };
        unsafe { [before_reml_parse_choice(&mut a), reml_parse_choice(&mut a)] }
    };
    for p in children {
        reml_parse_parser_release(p);
    }
    let input = "あ".to_owned();
    let results = parsers.map(|p| reml_parse_run(p, &arg(&input), std::ptr::null()));
    drop(input);
    for p in parsers {
        reml_parse_parser_release(p);
    }
    assert_eq!(snapshot(results[0]), snapshot(results[1]));
}
