//! Builds success, failure, and EOF parsers with native value and ParseError ownership.
use super::callback_carriers::OwnedValuePtr;
use super::error_ownership::parse_error_from_ptr;
use super::runtime_plans::{
    next_plan_identity, parser_into_ptr_with_plan, primitive_runtime_plan, RuntimePlanHandle,
};
use super::{
    parser_into_ptr, reml_parse_error_t, reml_parse_parser_t, reml_string_t, string_from_ptr,
    string_list_from_value, unit_value, ParseValue,
};
use crate::parse::combinator::{self, InputPosition, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::{PlanNode, PlanValue};
use serde_json::Value;
use std::{ffi::c_void, sync::Arc};
/// Creates a parser that always succeeds.
///
/// # Notes
///
/// - Returns the FFI representation of unit.
#[export_name = "reml_std_parse_ok"]
pub extern "C" fn reml_parse_ok() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::ok(unit_value()),
        primitive_runtime_plan(PlanNode::Value {
            value: PlanValue::Unit,
        }),
    )
}

/// Creates a parser that succeeds with the given value.
///
/// # Notes
///
/// - Retains `value` unchanged as the parser result.
#[export_name = "reml_std_parse_ok_value"]
pub extern "C" fn reml_parse_ok_value(value: *mut c_void) -> *mut reml_parse_parser_t {
    let Some(captured) = OwnedValuePtr::from_borrowed(value) else {
        return std::ptr::null_mut();
    };
    let plan = opaque_value_plan(&captured);
    let parser = Parser::new(move |state| captured_value_reply(&captured, state));
    parser_into_ptr_with_plan(parser, plan)
}

/// Creates a parser that fails with the given message.
///
/// # Notes
///
/// - Treats a null `_msg` as an empty string.
#[export_name = "reml_std_parse_fail"]
pub extern "C" fn reml_parse_fail(_msg: *const reml_string_t) -> *mut reml_parse_parser_t {
    let msg = string_from_ptr(_msg);
    parser_into_ptr(combinator::fail(msg))
}

/// Creates a parser that fails with an existing `ParseError`.
///
/// # Notes
///
/// - Returns null if `_error` is null.
#[export_name = "reml_std_parse_fail_error"]
pub extern "C" fn reml_parse_fail_error(
    _error: *mut reml_parse_error_t,
) -> *mut reml_parse_parser_t {
    let error = match parse_error_from_ptr(_error) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let shared = Arc::new(error);
    let parser = Parser::new(move |_| shared_error_reply(&shared));
    parser_into_ptr(parser)
}

/// Creates a parser that requires the end of input.
#[export_name = "reml_std_parse_eof"]
pub extern "C" fn reml_parse_eof() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::eof().map(|_| unit_value()),
        primitive_runtime_plan(PlanNode::Eof),
    )
}

fn opaque_value_plan(captured: &OwnedValuePtr) -> RuntimePlanHandle {
    let identity = next_plan_identity("runtime-value");
    let mut plan = primitive_runtime_plan(PlanNode::Value {
        value: PlanValue::Opaque {
            identity: identity.clone(),
            capability: "parse.value.opaque".into(),
        },
    });
    plan.insert_value(identity, captured.clone());
    plan
}
fn captured_value_reply(captured: &OwnedValuePtr, state: &ParseState) -> Reply<ParseValue> {
    let rest = state.input().clone();
    Reply::Ok {
        value: ParseValue(captured.clone_ptr()),
        span: rest.span_to(&rest),
        consumed: false,
        committed: false,
        rest,
    }
}
fn shared_error_reply(error: &ParseError) -> Reply<ParseValue> {
    Reply::Err {
        error: error.clone(),
        consumed: false,
        committed: false,
    }
}
struct ExpectedFailure {
    expected: Vec<String>,
    unexpected: String,
}
fn expected_failure_reply(
    message: String,
    position: InputPosition,
    content: &ExpectedFailure,
) -> Reply<ParseValue> {
    let mut error = ParseError::new(message, position)
        .with_code("parse.expected")
        .with_expected_tokens(content.expected.clone());
    error.extensions.insert(
        "parser.syntax.unexpected".into(),
        Value::String(content.unexpected.clone()),
    );
    Reply::Err {
        error,
        consumed: false,
        committed: false,
    }
}
/// Builds a failing parser that preserves the message and the expected and unexpected items.
#[export_name = "reml_std_parse_fail_with_expectations"]
pub extern "C" fn reml_parse_fail_with_expectations(
    message: *const reml_string_t,
    expected: *mut c_void,
    unexpected: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let message = string_from_ptr(message);
    let expected = match string_list_from_value(expected) {
        Ok(expected) => expected,
        Err(_) => return std::ptr::null_mut(),
    };
    let unexpected = string_from_ptr(unexpected);
    let content = ExpectedFailure {
        expected,
        unexpected,
    };
    let parser = Parser::new(move |state| {
        expected_failure_reply(message.clone(), state.input().position(), &content)
    });
    parser_into_ptr(parser)
}
#[cfg(test)]
#[path = "expected_failure_tests.rs"]
mod expected_failure_tests;

#[cfg(test)]
#[path = "terminal_parsers_tests.rs"]
mod tests;
