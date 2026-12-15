//! Invokes parser callbacks and transfers ownership of results to shared plans.
use super::callback_carriers::{MapperPtr, OwnedClosurePtr};
use super::runtime_plans::{
    next_plan_identity, parser_into_ptr_with_plan, runtime_plan_from_ptr, unary_runtime_plan,
    unitize_runtime_plan, RuntimePlanHandle,
};
use super::{
    parser_from_ptr, parser_into_ptr, reml_call, reml_get_type_tag, reml_parse_parser_release,
    reml_parse_parser_t, unit_value, FfiParser, ParseValue, REML_TAG_CLOSURE,
};
use crate::parse::combinator;
use reml_parse_plan::{CallbackRef, PlanNode, ValueKind};
use std::ffi::c_void;
/// Builds and chains the next parser from the current result.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
/// - Returns the original parser if `_mapper` is null.
#[export_name = "reml_std_parse_and_then"]
pub extern "C" fn reml_parse_and_then(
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
    let mapped = parser.and_then(move |value| invoke_and_then_mapper(&mapper, value));
    parser_into_ptr(mapped)
}

/// Creates a parser that maps its output through a callback.
///
/// # Notes
///
/// - Returns null if `_mapper` is null or is not a closure.
#[export_name = "reml_std_parse_map"]
pub extern "C" fn reml_parse_map(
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
    let mapped = parser.map(move |value| ParseValue(invoke_mapper(&mapper, value)));
    register_mapped_parser(mapped, shared, callback, "runtime-callback")
}

/// Creates a parser that returns unit when the mapping callback is null.
///
/// # Notes
///
/// - Returns unit if `_mapper` is null.
#[export_name = "reml_std_parse_map_unit"]
pub extern "C" fn reml_parse_map_unit(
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
    let mapped = parser.map(move |value| invoke_map_unit_mapper(&mapper, value));
    register_mapped_parser(mapped, shared, callback, "runtime-map-unit")
}

fn invoke_and_then_mapper(mapper: &MapperPtr, value: ParseValue) -> FfiParser {
    let next_ptr = invoke_mapper(mapper, value);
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
}
fn invoke_mapper(mapper: &MapperPtr, value: ParseValue) -> *mut c_void {
    let mut argv = [value.ptr()];
    unsafe { reml_call(mapper.as_ptr(), 1, argv.as_mut_ptr()) }
}
fn invoke_map_unit_mapper(mapper: &MapperPtr, value: ParseValue) -> ParseValue {
    let mapped = invoke_mapper(mapper, value);
    if mapped.is_null() {
        unit_value()
    } else {
        ParseValue(mapped)
    }
}
fn register_mapped_parser(
    mapped: FfiParser,
    shared: Option<RuntimePlanHandle>,
    callback: OwnedClosurePtr,
    identity_prefix: &str,
) -> *mut reml_parse_parser_t {
    match shared {
        Some(plan) => {
            let identity = next_plan_identity(identity_prefix);
            let mapped_plan = callback_runtime_plan(plan, identity, callback);
            parser_into_ptr_with_plan(mapped, mapped_plan)
        }
        None => parser_into_ptr(mapped),
    }
}
fn callback_runtime_plan(
    plan: RuntimePlanHandle,
    identity: String,
    callback: OwnedClosurePtr,
) -> RuntimePlanHandle {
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
    mapped_plan
}
#[cfg(test)]
#[path = "callback_parsers_tests.rs"]
mod tests;
