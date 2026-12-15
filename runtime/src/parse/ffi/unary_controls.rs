//! Shared child lookup, result projection, and plan wiring for unary controls.
use super::runtime_plans::{
    parser_into_ptr_with_plan, primitive_runtime_plan, runtime_plan_from_ptr, unary_runtime_plan,
    RuntimePlanHandle,
};
use super::{
    canonical_parse_value_ptr, parser_from_ptr, parser_into_ptr, reml_box_char,
    reml_parse_parser_t, unit_value, FfiParser, ParseValue, OPTION_NONE_CHAR_SENTINEL,
};
use crate::parse::combinator;
use reml_parse_plan::{NodeId, PlanNode};
struct UnaryInput {
    shared: Option<RuntimePlanHandle>,
    parser: FfiParser,
}
#[derive(Clone, Copy)]
enum UnaryOperation {
    Cut,
    Attempt,
    Optional,
    Lookahead,
    NotFollowedBy,
}
fn unary_input(raw: *mut reml_parse_parser_t) -> Option<UnaryInput> {
    let shared = runtime_plan_from_ptr(raw);
    let parser = parser_from_ptr(raw)?;
    Some(UnaryInput { shared, parser })
}
/// Creates a parser that inserts a cut.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_cut"]
pub extern "C" fn reml_parse_cut(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.cut();
    register_unary_control(parser, shared, UnaryOperation::Cut)
}

/// Creates a parser that inserts a cut at the current position.
#[export_name = "reml_std_parse_cut_here"]
pub extern "C" fn reml_parse_cut_here() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::cut_here().map(control_unit_value),
        primitive_runtime_plan(PlanNode::Commit),
    )
}

/// Creates an attempt parser that can backtrack.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_attempt"]
pub extern "C" fn reml_parse_attempt(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.attempt();
    register_unary_control(parser, shared, UnaryOperation::Attempt)
}

/// Creates a parser that enables parse tracing.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_trace"]
pub extern "C" fn reml_parse_trace(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.trace();
    match shared {
        Some(plan) => parser_into_ptr_with_plan(parser, plan),
        None => parser_into_ptr(parser),
    }
}

/// Builds an `opt` parser that returns `Some` on child success and `None` on a non-consuming failure.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_opt"]
pub extern "C" fn reml_parse_opt(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.opt().map(optional_control_value);
    register_unary_control(parser, shared, UnaryOperation::Optional)
}

/// Creates a lookahead-only parser.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_lookahead"]
pub extern "C" fn reml_parse_lookahead(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.lookahead();
    register_unary_control(parser, shared, UnaryOperation::Lookahead)
}

/// Rejects input if the given parser matches next.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_not_followed_by"]
pub extern "C" fn reml_parse_not_followed_by(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(UnaryInput { shared, parser }) = unary_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.not_followed_by().map(control_unit_value);
    register_unary_control(parser, shared, UnaryOperation::NotFollowedBy)
}

fn control_unit_value(_: ()) -> ParseValue {
    unit_value()
}
fn optional_control_value(value: Option<ParseValue>) -> ParseValue {
    match value {
        Some(value) => ParseValue(canonical_parse_value_ptr(value)),
        None => ParseValue(unsafe { reml_box_char(OPTION_NONE_CHAR_SENTINEL) }),
    }
}
fn register_unary_control(
    parser: FfiParser,
    shared: Option<RuntimePlanHandle>,
    operation: UnaryOperation,
) -> *mut reml_parse_parser_t {
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| unary_plan_node(operation, child)),
        ),
        None => parser_into_ptr(parser),
    }
}
fn unary_plan_node(operation: UnaryOperation, child: NodeId) -> PlanNode {
    match operation {
        UnaryOperation::Cut => PlanNode::Cut { child },
        UnaryOperation::Attempt => PlanNode::Attempt { child },
        UnaryOperation::Optional => PlanNode::Optional { child },
        UnaryOperation::Lookahead => PlanNode::Lookahead { child },
        UnaryOperation::NotFollowedBy => PlanNode::NotFollowedBy {
            child,
            expected: "not followed by parser".into(),
        },
    }
}
#[cfg(test)]
#[path = "unary_controls_tests.rs"]
mod tests;
