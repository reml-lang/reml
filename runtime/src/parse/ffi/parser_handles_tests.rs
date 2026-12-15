//! Compares outer Arc ownership, borrowed clones, and final plan release order with the original handles.
use super::*;
pub(crate) fn before_parser_from_ptr(ptr: *mut reml_parse_parser_t) -> Option<FfiParser> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        Arc::increment_strong_count(ptr as *const FfiParser);
        let handle = Arc::from_raw(ptr as *const FfiParser);
        Some(handle.as_ref().clone())
    }
}

fn before_parser_into_ptr(parser: FfiParser) -> *mut reml_parse_parser_t {
    Arc::into_raw(Arc::new(parser)) as *mut reml_parse_parser_t
}

pub extern "C" fn before_reml_parse_parser_retain(_parser: *mut reml_parse_parser_t) {
    if _parser.is_null() {
        return;
    }
    unsafe {
        Arc::increment_strong_count(_parser as *const FfiParser);
    }
}

pub extern "C" fn before_reml_parse_parser_release(_parser: *mut reml_parse_parser_t) {
    if _parser.is_null() {
        return;
    }
    unsafe {
        let handle = Arc::from_raw(_parser as *const FfiParser);
        if Arc::strong_count(&handle) == 1 {
            release_runtime_plan(_parser);
        }
        drop(handle);
    }
}
use super::super::{
    runtime_plans::{primitive_runtime_plan, register_runtime_plan, runtime_plan_from_ptr},
    unit_value,
};
use crate::{
    parse::combinator::{ParseState, Parser, Reply},
    run_config::RunConfig,
};
use reml_parse_plan::PlanNode;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};
struct DropProbe {
    raw: Arc<AtomicUsize>,
    observed: Arc<Mutex<Vec<bool>>>,
}
impl Drop for DropProbe {
    fn drop(&mut self) {
        let ptr = self.raw.load(Ordering::SeqCst) as *mut reml_parse_parser_t;
        self.observed
            .lock()
            .unwrap()
            .push(runtime_plan_from_ptr(ptr).is_some());
    }
}
fn outer_count(ptr: *mut reml_parse_parser_t) -> usize {
    unsafe {
        Arc::increment_strong_count(ptr.cast::<FfiParser>());
        let owner = Arc::from_raw(ptr.cast::<FfiParser>());
        Arc::strong_count(&owner) - 1
    }
}
#[test]
fn parser_handles_preserve_arc_borrows_retain_balance_and_last_plan_release_order() {
    for current in [false, true] {
        for retains in 0..4 {
            for borrows in 0..4 {
                let raw = Arc::new(AtomicUsize::new(0));
                let observed = Arc::new(Mutex::new(Vec::new()));
                let probe = DropProbe {
                    raw: raw.clone(),
                    observed: observed.clone(),
                };
                let parser = Parser::new(move |state| {
                    let _alive = &probe;
                    let rest = state.input().clone();
                    let span = rest.span_to(&rest);
                    Reply::Ok {
                        value: unit_value(),
                        span,
                        rest,
                        consumed: false,
                        committed: false,
                    }
                });
                let ptr = if current {
                    parser_into_ptr(parser)
                } else {
                    before_parser_into_ptr(parser)
                };
                raw.store(ptr as usize, Ordering::SeqCst);
                register_runtime_plan(ptr, primitive_runtime_plan(PlanNode::Eof));
                assert_eq!(outer_count(ptr), 1);
                for _ in 0..retains {
                    if current {
                        reml_parse_parser_retain(ptr)
                    } else {
                        before_reml_parse_parser_retain(ptr)
                    }
                }
                assert_eq!(outer_count(ptr), retains + 1);
                let owned = (0..borrows)
                    .map(|_| {
                        if current {
                            parser_from_ptr(ptr).unwrap()
                        } else {
                            before_parser_from_ptr(ptr).unwrap()
                        }
                    })
                    .collect::<Vec<_>>();
                assert_eq!(outer_count(ptr), retains + 1);
                for remaining in (1..=retains).rev() {
                    if current {
                        reml_parse_parser_release(ptr)
                    } else {
                        before_reml_parse_parser_release(ptr)
                    }
                    assert_eq!(outer_count(ptr), remaining);
                    assert!(runtime_plan_from_ptr(ptr).is_some());
                    assert!(observed.lock().unwrap().is_empty());
                }
                if current {
                    reml_parse_parser_release(ptr)
                } else {
                    before_reml_parse_parser_release(ptr)
                }
                assert!(runtime_plan_from_ptr(ptr).is_none());
                for parser in &owned {
                    let mut state = ParseState::new("あ", RunConfig::default());
                    assert!(matches!(
                        parser.parse(&mut state),
                        Reply::Ok {
                            consumed: false,
                            committed: false,
                            ..
                        }
                    ));
                }
                drop(owned);
                assert_eq!(*observed.lock().unwrap(), vec![false]);
            }
        }
    }
}
#[test]
fn null_parser_handle_access_and_ownership_operations_are_noops() {
    let null = std::ptr::null_mut();
    assert!(before_parser_from_ptr(null).is_none());
    assert!(parser_from_ptr(null).is_none());
    before_reml_parse_parser_retain(null);
    reml_parse_parser_retain(null);
    before_reml_parse_parser_release(null);
    reml_parse_parser_release(null);
}
