//! Symbol and keyword string decoding, null rejection, whitespace handling, and shared plans.
use super::input_slices::invalid_text_parser;
use super::parser_boundaries::parser_as_unit;
use super::runtime_plans::{
    binary_runtime_plan, parser_into_ptr_with_plan, primitive_runtime_plan, runtime_plan_from_ptr,
    unitize_runtime_plan, RuntimePlanHandle,
};
use super::{
    parser_from_ptr, parser_into_ptr, reml_parse_parser_t, reml_string_t, string_from_ptr,
    unit_value, FfiParser,
};
use crate::parse::combinator;
use reml_parse_plan::PlanNode;
fn symbol_for_space(_space: *mut reml_parse_parser_t, text: String) -> *mut reml_parse_parser_t {
    let shared_space = runtime_plan_from_ptr(_space);
    let Some(space) = parser_from_ptr(_space) else {
        return invalid_text_parser("symbol: space parserが必要です");
    };
    let parser = combinator::symbol_with_required_space(parser_as_unit(space), text.clone())
        .map(|_| unit_value());
    let literal = unitize_runtime_plan(primitive_runtime_plan(PlanNode::Literal { text }));
    register_symbol(parser, literal, shared_space)
}
fn register_symbol(
    parser: FfiParser,
    literal: RuntimePlanHandle,
    shared_space: Option<RuntimePlanHandle>,
) -> *mut reml_parse_parser_t {
    if let Some(space) = shared_space {
        parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(literal, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            }),
        )
    } else {
        parser_into_ptr(parser)
    }
}
fn keyword_for_space(_space: *mut reml_parse_parser_t, text: String) -> *mut reml_parse_parser_t {
    let Some(space) = parser_from_ptr(_space) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(combinator::keyword(Some(parser_as_unit(space)), text).map(|_| unit_value()))
}
/// Parses the given string as a symbol.
#[export_name = "reml_std_parse_symbol"]
pub extern "C" fn reml_parse_symbol(
    _space: *mut reml_parse_parser_t,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    if _space.is_null() {
        return invalid_text_parser("symbol: space parserが必要です");
    }
    let text = string_from_ptr(_text);
    symbol_for_space(_space, text)
}

/// Parses the given string as a symbol using the alternate argument order.
#[export_name = "reml_std_parse_symbol_with"]
pub extern "C" fn reml_parse_symbol_with(
    _text: *const reml_string_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    if _space.is_null() {
        return invalid_text_parser("symbolWith: space parserが必要です");
    }
    let text = string_from_ptr(_text);
    symbol_for_space(_space, text)
}

/// Parses the given string as a keyword.
#[export_name = "reml_std_parse_keyword"]
pub extern "C" fn reml_parse_keyword(
    _space: *mut reml_parse_parser_t,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    keyword_for_space(_space, text)
}

/// Parses the given string as a keyword using the alternate argument order.
#[export_name = "reml_std_parse_keyword_with"]
pub extern "C" fn reml_parse_keyword_with(
    _text: *const reml_string_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    keyword_for_space(_space, text)
}

#[cfg(test)]
#[path = "space_tokens_tests.rs"]
mod tests;
