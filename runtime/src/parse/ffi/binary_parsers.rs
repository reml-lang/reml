//! Binary sequencing and control, including child extraction, value projection, and shared plan registration.
use super::runtime_plans::{
    binary_runtime_plan, compose_runtime_plans, parser_into_ptr_with_plan, primitive_runtime_plan,
    runtime_plan_from_ptr, RuntimePlanHandle,
};
use super::{
    canonical_parse_value_ptr, parser_from_ptr, parser_into_ptr, reml_array_t,
    reml_parse_parser_release, reml_parse_parser_t, reml_tuple_from, FfiParser, ParseValue,
};
use crate::parse::combinator;
use reml_parse_plan::{NodeId, PlanNode};
use std::ffi::c_void;

extern "C" {
    fn reml_foreign_owner_payload_for(owner: *mut c_void, release_fn: *mut c_void) -> *mut c_void;
}
struct BinaryInputs {
    shared: Option<(RuntimePlanHandle, RuntimePlanHandle)>,
    lhs: FfiParser,
    rhs: FfiParser,
}
#[derive(Clone, Copy)]
enum BinaryOperation {
    Then,
    SkipLeft,
    SkipRight,
    Choice,
}
fn binary_inputs(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> Option<BinaryInputs> {
    let shared = runtime_plan_from_ptr(_lhs).zip(runtime_plan_from_ptr(_rhs));
    let lhs = parser_from_ptr(_lhs)?;
    let rhs = parser_from_ptr(_rhs)?;
    Some(BinaryInputs { shared, lhs, rhs })
}
/// Sequences two parsers and returns their outputs as a tuple.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_then"]
pub extern "C" fn reml_parse_then(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(BinaryInputs { shared, lhs, rhs }) = binary_inputs(_lhs, _rhs) else {
        return std::ptr::null_mut();
    };
    let parser = lhs.then(rhs).map(binary_tuple_value);
    register_binary_parser(parser, shared, BinaryOperation::Then)
}

/// Discards the left result and returns the right result.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_skip_l"]
pub extern "C" fn reml_parse_skip_l(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(BinaryInputs { shared, lhs, rhs }) = binary_inputs(_lhs, _rhs) else {
        return std::ptr::null_mut();
    };
    let parser = lhs.skip_l(rhs);
    register_binary_parser(parser, shared, BinaryOperation::SkipLeft)
}

/// Discards the right result and returns the left result.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_skip_r"]
pub extern "C" fn reml_parse_skip_r(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(BinaryInputs { shared, lhs, rhs }) = binary_inputs(_lhs, _rhs) else {
        return std::ptr::null_mut();
    };
    let parser = lhs.skip_r(rhs);
    register_binary_parser(parser, shared, BinaryOperation::SkipRight)
}

/// Creates a choice between two parsers.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_or"]
pub extern "C" fn reml_parse_or(
    _lhs: *mut reml_parse_parser_t,
    _rhs: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(BinaryInputs { shared, lhs, rhs }) = binary_inputs(_lhs, _rhs) else {
        return std::ptr::null_mut();
    };
    let parser = lhs.or(rhs);
    register_binary_parser(parser, shared, BinaryOperation::Choice)
}

fn binary_tuple_value((lhs_value, rhs_value): (ParseValue, ParseValue)) -> ParseValue {
    let mut items = [
        canonical_parse_value_ptr(lhs_value),
        canonical_parse_value_ptr(rhs_value),
    ];
    let tuple = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
    ParseValue(tuple)
}
fn register_binary_parser(
    parser: FfiParser,
    shared: Option<(RuntimePlanHandle, RuntimePlanHandle)>,
    operation: BinaryOperation,
) -> *mut reml_parse_parser_t {
    match shared {
        Some((left, right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| {
                binary_plan_node(operation, left, right)
            }),
        ),
        None => parser_into_ptr(parser),
    }
}
fn binary_plan_node(operation: BinaryOperation, left: NodeId, right: NodeId) -> PlanNode {
    match operation {
        BinaryOperation::Then => PlanNode::Then { left, right },
        BinaryOperation::SkipLeft => PlanNode::SkipLeft { left, right },
        BinaryOperation::SkipRight => PlanNode::SkipRight { left, right },
        BinaryOperation::Choice => PlanNode::Choice {
            alternatives: vec![left, right],
        },
    }
}
fn empty_choice() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::choice(Vec::new()),
        primitive_runtime_plan(PlanNode::Choice {
            alternatives: Vec::new(),
        }),
    )
}
struct ChoiceInputs {
    parsers: Vec<FfiParser>,
    shared: Vec<RuntimePlanHandle>,
    all_shared: bool,
}
fn choice_inputs(
    slice: &[*mut c_void],
    parser_handle: impl Fn(*mut c_void) -> *mut reml_parse_parser_t,
) -> Option<ChoiceInputs> {
    let mut parsers = Vec::with_capacity(slice.len());
    let mut shared = Vec::with_capacity(slice.len());
    let mut all_shared = true;
    for item in slice {
        let ptr = parser_handle(*item);
        match runtime_plan_from_ptr(ptr) {
            Some(plan) => shared.push(plan),
            None => all_shared = false,
        }
        let parser = parser_from_ptr(ptr)?;
        parsers.push(parser);
    }
    Some(ChoiceInputs {
        parsers,
        shared,
        all_shared,
    })
}
fn register_choice(
    parser: FfiParser,
    shared: Vec<RuntimePlanHandle>,
    all_shared: bool,
) -> *mut reml_parse_parser_t {
    if all_shared {
        parser_into_ptr_with_plan(
            parser,
            compose_runtime_plans(shared, |alternatives| PlanNode::Choice { alternatives }),
        )
    } else {
        parser_into_ptr(parser)
    }
}
/// Builds a `choice` from an array of parsers.
///
/// # Notes
///
/// - Returns null if `_parsers` is null.
///
/// # Safety
///
/// - `_parsers` must point to a valid [`reml_array_t`], with `len` readable elements in `items`.
/// - Each element in `items` must be a valid parser handle or null.
#[export_name = "reml_std_parse_choice"]
pub unsafe extern "C" fn reml_parse_choice(
    _parsers: *mut reml_array_t,
) -> *mut reml_parse_parser_t {
    unsafe { choice_from_array(_parsers, |item| item.cast()) }
}

/// Borrows parser handles from managed boxes in a Reml array.
///
/// # Safety
///
/// `parsers` must be a valid Reml array or null. Each element must be a valid Reml value.
#[export_name = "reml_std_parse_choice_from_array_v1"]
pub unsafe extern "C" fn reml_parse_choice_from_array(
    parsers: *mut reml_array_t,
) -> *mut reml_parse_parser_t {
    unsafe {
        choice_from_array(parsers, |item| {
            reml_foreign_owner_payload_for(item, reml_parse_parser_release as *mut c_void).cast()
        })
    }
}

/// Borrows the parser handles stored in a canonical Reml list.
#[no_mangle]
pub unsafe extern "C" fn reml_std_parse_choice_from_list_v2(
    values: *mut c_void,
) -> *mut reml_parse_parser_t {
    let values = unsafe { crate::collections_list_abi::runtime_collect_ptr_list(values) };
    if values.is_empty() {
        return empty_choice();
    }
    let Some(ChoiceInputs {
        parsers,
        shared,
        all_shared,
    }) = choice_inputs(&values, |item| unsafe {
        reml_foreign_owner_payload_for(item, reml_parse_parser_release as *mut c_void).cast()
    })
    else {
        return std::ptr::null_mut();
    };
    register_choice(combinator::choice(parsers), shared, all_shared)
}

unsafe fn choice_from_array(
    parsers: *mut reml_array_t,
    parser_handle: impl Fn(*mut c_void) -> *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    if parsers.is_null() {
        return std::ptr::null_mut();
    }
    let array = unsafe { &*parsers };
    if array.len <= 0 {
        return empty_choice();
    }
    if array.items.is_null() {
        return std::ptr::null_mut();
    }
    let slice = unsafe { std::slice::from_raw_parts(array.items, array.len as usize) };
    let Some(ChoiceInputs {
        parsers,
        shared,
        all_shared,
    }) = choice_inputs(slice, parser_handle)
    else {
        return std::ptr::null_mut();
    };
    let parser = combinator::choice(parsers);
    register_choice(parser, shared, all_shared)
}
#[cfg(test)]
#[path = "choice_parsers_tests.rs"]
mod choice_tests;

#[cfg(test)]
#[path = "binary_parsers_tests.rs"]
mod tests;
