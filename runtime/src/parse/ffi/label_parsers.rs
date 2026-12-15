//! Shared parser lookup, name ownership, and legacy and plan execution for both label ABIs.
use super::runtime_plans::{
    parser_into_ptr_with_plan, runtime_plan_from_ptr, unary_runtime_plan, RuntimePlanHandle,
};
use super::{
    parser_from_ptr, parser_into_ptr, reml_parse_parser_t, reml_string_t, string_from_ptr,
    FfiParser,
};
use crate::parse::combinator;
use reml_parse_plan::PlanNode;
/// Attaches a diagnostic label to the parser.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_label"]
pub extern "C" fn reml_parse_label(
    _name: *const reml_string_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    labeled_parser(_name, _parser)
}
/// Attaches a diagnostic label using the alternate argument order.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_label_with"]
pub extern "C" fn reml_parse_label_with(
    _parser: *mut reml_parse_parser_t,
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    labeled_parser(_name, _parser)
}
fn labeled_parser(
    _name: *const reml_string_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let name = string_from_ptr(_name);
    let legacy_name = name.clone();
    let parser = combinator::label(legacy_name, parser);
    register_labeled_parser(parser, shared, name)
}
fn register_labeled_parser(
    parser: FfiParser,
    shared: Option<RuntimePlanHandle>,
    name: String,
) -> *mut reml_parse_parser_t {
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Label {
                child,
                expected: name,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}
#[cfg(test)]
#[path = "label_parsers_tests.rs"]
mod tests;
