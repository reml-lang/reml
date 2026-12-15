//! Token parser construction and shared plan ownership of decode callbacks.
use super::callback_carriers::OwnedClosurePtr;
use super::runtime_plans::{
    next_plan_identity, parser_into_ptr_with_plan, primitive_runtime_plan, runtime_plan_from_ptr,
    unary_runtime_plan, RuntimePlanHandle,
};
use super::{parser_from_ptr, reml_parse_parser_t, reml_string_t, string_from_ptr_checked};
use crate::parse::combinator;
use reml_parse_plan::{CallbackRef, PlanNode, ValueKind};
use std::ffi::c_void;
fn token_only_parser(node: PlanNode) -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::fail("token parser requires std.parse.run_tokens"),
        primitive_runtime_plan(node),
    )
}

#[export_name = "reml_std_parse_token_any"]
pub extern "C" fn reml_parse_token_any() -> *mut reml_parse_parser_t {
    token_only_parser(PlanNode::TokenAny)
}

#[export_name = "reml_std_parse_token_kind"]
pub extern "C" fn reml_parse_token_kind(kind: i64) -> *mut reml_parse_parser_t {
    let Ok(kind) = u32::try_from(kind) else {
        return std::ptr::null_mut();
    };
    token_only_parser(PlanNode::TokenKind { kind })
}

#[export_name = "reml_std_parse_token_lexeme"]
pub extern "C" fn reml_parse_token_lexeme(text: reml_string_t) -> *mut reml_parse_parser_t {
    let Ok(text) = string_from_ptr_checked(&text) else {
        return std::ptr::null_mut();
    };
    token_only_parser(PlanNode::TokenLexeme { text })
}

#[export_name = "reml_std_parse_token_position"]
pub extern "C" fn reml_parse_token_position() -> *mut reml_parse_parser_t {
    token_only_parser(PlanNode::TokenPosition)
}

#[export_name = "reml_std_parse_token_view_any"]
pub extern "C" fn reml_parse_token_view_any() -> *mut reml_parse_parser_t {
    token_only_parser(PlanNode::TokenViewAny)
}

#[export_name = "reml_std_parse_token_view_kind"]
pub extern "C" fn reml_parse_token_view_kind(kind: i64) -> *mut reml_parse_parser_t {
    let Ok(kind) = u32::try_from(kind) else {
        return std::ptr::null_mut();
    };
    token_only_parser(PlanNode::TokenViewKind { kind })
}

#[export_name = "reml_std_parse_token_view_lexeme"]
pub extern "C" fn reml_parse_token_view_lexeme(text: reml_string_t) -> *mut reml_parse_parser_t {
    let Ok(text) = string_from_ptr_checked(&text) else {
        return std::ptr::null_mut();
    };
    token_only_parser(PlanNode::TokenViewLexeme { text })
}

#[export_name = "reml_std_parse_token_decode"]
pub extern "C" fn reml_parse_token_decode(
    parser: *mut reml_parse_parser_t,
    decoder: *mut c_void,
) -> *mut reml_parse_parser_t {
    if decoder.is_null() {
        return std::ptr::null_mut();
    }
    let Some(shared) = runtime_plan_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    let Some(legacy) = parser_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    let plan = token_decode_plan(shared, decoder);
    parser_into_ptr_with_plan(legacy, plan)
}

fn token_decode_plan(shared: RuntimePlanHandle, decoder: *mut c_void) -> RuntimePlanHandle {
    let identity = next_plan_identity("runtime-token-decode");
    let mut plan = unary_runtime_plan(shared, |child| PlanNode::TokenDecode {
        child,
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Record,
            output: ValueKind::Any,
        },
    });
    plan.insert_callback(identity, OwnedClosurePtr::from_borrowed(decoder));
    plan
}
#[cfg(test)]
#[path = "token_parsers_tests.rs"]
mod tests;
