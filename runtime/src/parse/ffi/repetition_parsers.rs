use super::{reml_get_type_tag, reml_unbox_i64, REML_TAG_INT};
use std::ffi::c_void;
// Repetition parser child lookup, range conversion, native Lists, and shared plan registration.
use super::runtime_plans::{
    binary_runtime_plan, parser_into_ptr_with_plan, runtime_plan_from_ptr, unary_runtime_plan,
    RuntimePlanHandle,
};
use super::{
    canonical_parse_value_ptr, dec_ref, list_push_back_owned_local, parser_from_ptr,
    parser_into_ptr, reml_parse_parser_t, unit_value, FfiParser, List_u002Eempty, ParseValue,
};
use reml_parse_plan::PlanNode;
struct RepetitionInput {
    shared: Option<RuntimePlanHandle>,
    parser: FfiParser,
}
struct SeparatedInputs {
    shared: Option<(RuntimePlanHandle, RuntimePlanHandle)>,
    parser: FfiParser,
    sep: FfiParser,
}
fn repetition_input(raw: *mut reml_parse_parser_t) -> Option<RepetitionInput> {
    let shared = runtime_plan_from_ptr(raw);
    let parser = parser_from_ptr(raw)?;
    Some(RepetitionInput { shared, parser })
}
fn separated_inputs(
    raw: *mut reml_parse_parser_t,
    separator: *mut reml_parse_parser_t,
) -> Option<SeparatedInputs> {
    let shared = runtime_plan_from_ptr(raw).zip(runtime_plan_from_ptr(separator));
    let parser = parser_from_ptr(raw)?;
    let sep = parser_from_ptr(separator)?;
    Some(SeparatedInputs {
        shared,
        parser,
        sep,
    })
}
fn ending_inputs(
    raw: *mut reml_parse_parser_t,
    end: *mut reml_parse_parser_t,
) -> Option<(FfiParser, FfiParser)> {
    let parser = parser_from_ptr(raw)?;
    let end = parser_from_ptr(end)?;
    Some((parser, end))
}
fn parse_value_vec_to_list(values: Vec<ParseValue>) -> ParseValue {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        let value = canonical_parse_value_ptr(value);
        list = unsafe { list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    ParseValue(list)
}

/// Converts the minimum and maximum for `repeat` to a Rust range.
pub(super) fn repeat_bounds(min: i64, max: i64) -> Option<(usize, Option<usize>)> {
    if min < 0 {
        return None;
    }
    let min_usize = usize::try_from(min).ok()?;
    let max_opt = if max == -1 {
        None
    } else if max < -1 {
        return None;
    } else {
        let max_usize = usize::try_from(max).ok()?;
        if max_usize < min_usize {
            return None;
        }
        Some(max_usize)
    };
    Some((min_usize, max_opt))
}

/// Creates a parser for zero or more repetitions.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_many"]
pub extern "C" fn reml_parse_many(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(RepetitionInput { shared, parser }) = repetition_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.many().map(parse_value_vec_to_list);
    register_repeat(parser, shared.map(|plan| (plan, (0, None))))
}

/// Creates a parser for one or more repetitions.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_many1"]
pub extern "C" fn reml_parse_many1(_parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(RepetitionInput { shared, parser }) = repetition_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.many1().map(parse_value_vec_to_list);
    register_repeat(parser, shared.map(|plan| (plan, (1, None))))
}

/// Creates a parser for repetitions within the given range.
///
/// # Notes
///
/// - Returns null if `_min` or `_max` is invalid.
#[export_name = "reml_std_parse_repeat"]
pub extern "C" fn reml_parse_repeat(
    _parser: *mut reml_parse_parser_t,
    _min: i64,
    _max: i64,
) -> *mut reml_parse_parser_t {
    let Some(RepetitionInput { shared, parser }) = repetition_input(_parser) else {
        return std::ptr::null_mut();
    };
    let (min, max) = match repeat_bounds(_min, _max) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let shared_bounds = shared_repeat_bounds(min, max);
    let parser = parser.repeat(min, max).map(parse_value_vec_to_list);
    register_repeat(parser, shared.zip(shared_bounds))
}

/// Creates a parser for zero or more separated items.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_sep_by"]
pub extern "C" fn reml_parse_sep_by(
    _parser: *mut reml_parse_parser_t,
    _sep: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SeparatedInputs {
        shared,
        parser,
        sep,
    }) = separated_inputs(_parser, _sep)
    else {
        return std::ptr::null_mut();
    };
    let parser = parser.sep_by(sep).map(parse_value_vec_to_list);
    register_separated(parser, shared, 0)
}

/// Creates a parser for one or more separated items.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_sep_by1"]
pub extern "C" fn reml_parse_sep_by1(
    _parser: *mut reml_parse_parser_t,
    _sep: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SeparatedInputs {
        shared,
        parser,
        sep,
    }) = separated_inputs(_parser, _sep)
    else {
        return std::ptr::null_mut();
    };
    let parser = parser.sep_by1(sep).map(parse_value_vec_to_list);
    register_separated(parser, shared, 1)
}

/// Creates a parser that repeats until a terminator matches.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_many_till"]
pub extern "C" fn reml_parse_many_till(
    _parser: *mut reml_parse_parser_t,
    _end: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some((parser, end)) = ending_inputs(_parser, _end) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(parser.many_till(end).map(parse_value_vec_to_list))
}

fn shared_repeat_bounds(min: usize, max: Option<usize>) -> Option<(u32, Option<u32>)> {
    u32::try_from(min).ok().and_then(|min| {
        max.map(u32::try_from)
            .transpose()
            .ok()
            .map(|max| (min, max))
    })
}
fn register_repeat(
    parser: FfiParser,
    shared: Option<(RuntimePlanHandle, (u32, Option<u32>))>,
) -> *mut reml_parse_parser_t {
    match shared {
        Some((plan, (min, max))) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min,
                max,
                discard: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}
fn register_separated(
    parser: FfiParser,
    shared: Option<(RuntimePlanHandle, RuntimePlanHandle)>,
    min: u32,
) -> *mut reml_parse_parser_t {
    match shared {
        Some((item, separator)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(item, separator, |item, separator| PlanNode::Separated {
                item,
                separator,
                min,
                allow_trailing: false,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}
/// Repeats the given parser zero or more times and discards its results.
#[no_mangle]
pub extern "C" fn reml_std_parse_skip_many_v1(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(RepetitionInput { shared, parser }) = repetition_input(_parser) else {
        return std::ptr::null_mut();
    };
    let parser = parser.many().map(|_| unit_value());
    register_discard_repeat(parser, shared)
}
fn register_discard_repeat(
    parser: FfiParser,
    shared: Option<RuntimePlanHandle>,
) -> *mut reml_parse_parser_t {
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Repeat {
                child,
                min: 0,
                max: None,
                discard: true,
            }),
        ),
        None => parser_into_ptr(parser),
    }
}

/// Converts the nullable `Option<Int>` carrier to the `repeat` ABI's `-1` sentinel.
///
/// Maps invalid carriers to `-2` so `repeat_bounds` rejects them.
#[export_name = "reml_std_parse_repeat_max_option_to_i64_v1"]
pub extern "C" fn reml_parse_repeat_max_option_to_i64(value: *mut c_void) -> i64 {
    if value.is_null() {
        -1
    } else if unsafe { reml_get_type_tag(value) } == REML_TAG_INT {
        unsafe { reml_unbox_i64(value) }
    } else {
        -2
    }
}

#[cfg(test)]
#[path = "repetition_parsers_tests.rs"]
mod tests;
