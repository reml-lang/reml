//! Whitespace parser lookup order by ABI, scoping, and shared plan registration.
use super::parser_boundaries::parser_as_unit;
use super::runtime_plans::{
    binary_runtime_plan, parser_into_ptr_with_plan, runtime_plan_from_ptr, unary_runtime_plan,
    RuntimePlanHandle,
};
use super::span_codec::make_span;
use super::{
    parser_from_ptr, parser_into_ptr, reml_parse_parser_t, reml_tuple_from, unit_value, FfiParser,
    ParseValue,
};
use crate::parse::combinator::{self, Parser, Span};
use reml_parse_plan::PlanNode;
struct SpaceInputs {
    parser: FfiParser,
    space: Parser<()>,
}
fn space_then_body(
    raw_space: *mut reml_parse_parser_t,
    raw: *mut reml_parse_parser_t,
) -> Option<SpaceInputs> {
    let space = parser_as_unit(parser_from_ptr(raw_space)?);
    let parser = parser_from_ptr(raw)?;
    Some(SpaceInputs { parser, space })
}
fn body_then_space(
    raw: *mut reml_parse_parser_t,
    raw_space: *mut reml_parse_parser_t,
) -> Option<SpaceInputs> {
    let parser = parser_from_ptr(raw)?;
    let space = parser_as_unit(parser_from_ptr(raw_space)?);
    Some(SpaceInputs { parser, space })
}
/// Creates a lexeme parser with lexical whitespace.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_lexeme"]
pub extern "C" fn reml_parse_lexeme(
    _space: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SpaceInputs { parser, space }) = space_then_body(_space, _parser) else {
        return std::ptr::null_mut();
    };

    parser_into_ptr(combinator::lexeme(space, parser))
}

/// Creates a lexeme parser with lexical whitespace using the alternate argument order.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_lexeme_with"]
pub extern "C" fn reml_parse_lexeme_with(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SpaceInputs { parser, space }) = body_then_space(_parser, _space) else {
        return std::ptr::null_mut();
    };

    parser_into_ptr(combinator::lexeme(space, parser))
}

fn register_padded(
    parser: FfiParser,
    shared: Option<(RuntimePlanHandle, RuntimePlanHandle)>,
) -> *mut reml_parse_parser_t {
    match shared {
        Some((body, whitespace)) => {
            let leading = binary_runtime_plan(whitespace.clone(), body, |left, right| {
                PlanNode::SkipLeft { left, right }
            });
            parser_into_ptr_with_plan(
                parser,
                binary_runtime_plan(leading, whitespace, |left, right| PlanNode::SkipRight {
                    left,
                    right,
                }),
            )
        }
        None => parser_into_ptr(parser),
    }
}
/// Creates a parser that also consumes leading and trailing whitespace.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_padded"]
pub extern "C" fn reml_parse_padded(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser).zip(runtime_plan_from_ptr(_space));
    let Some(SpaceInputs { parser, space }) = body_then_space(_parser, _space) else {
        return std::ptr::null_mut();
    };

    let parser = combinator::padded(parser, space);
    register_padded(parser, shared)
}

fn register_sync(parser: FfiParser, shared: Option<RuntimePlanHandle>) -> *mut reml_parse_parser_t {
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |sync| PlanNode::SyncTo { sync }),
        ),
        None => parser_into_ptr(parser),
    }
}
/// Creates a parser that advances input to a synchronization point.
///
/// # Notes
///
/// - Returns null if `_sync` is null.
#[export_name = "reml_std_parse_sync_to"]
pub extern "C" fn reml_parse_sync_to(_sync: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_sync);
    let sync = match parser_from_ptr(_sync) {
        Some(value) => parser_as_unit(value),
        None => return std::ptr::null_mut(),
    };
    let parser = combinator::sync_to(sync).map(|_| unit_value());
    register_sync(parser, shared)
}

/// Replaces the whitespace parser.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_with_space"]
pub extern "C" fn reml_parse_with_space(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SpaceInputs { parser, space }) = body_then_space(_parser, _space) else {
        return std::ptr::null_mut();
    };

    parser_into_ptr(parser.with_space(space))
}

/// Gets the parser's whitespace ID.
///
/// # Notes
///
/// - Returns zero if `_parser` is null.
#[export_name = "reml_std_parse_space_id"]
pub extern "C" fn reml_parse_space_id(_parser: *mut reml_parse_parser_t) -> i64 {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return 0,
    };
    i64::from(parser.id().as_u32())
}

fn register_trim(
    parser: FfiParser,
    space_plan: Option<RuntimePlanHandle>,
    parser_plan: Option<RuntimePlanHandle>,
) -> *mut reml_parse_parser_t {
    match (space_plan, parser_plan) {
        (Some(space), Some(body)) => parser_into_ptr_with_plan(parser, {
            let leading = binary_runtime_plan(space.clone(), body, |left, right| {
                PlanNode::SkipLeft { left, right }
            });
            binary_runtime_plan(leading, space, |left, right| PlanNode::SkipRight {
                left,
                right,
            })
        }),
        _ => parser_into_ptr(parser),
    }
}
/// Consumes leading whitespace and parses the lexeme.
#[no_mangle]
pub extern "C" fn reml_std_parse_trim_v1(
    _space: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let space_plan = runtime_plan_from_ptr(_space);
    let parser_plan = runtime_plan_from_ptr(_parser);
    let Some(SpaceInputs { parser, space }) = space_then_body(_space, _parser) else {
        return std::ptr::null_mut();
    };

    let parser = combinator::padded(parser, space);
    register_trim(parser, space_plan, parser_plan)
}

/// Consumes leading whitespace and parses the lexeme using the alternate argument order.
#[no_mangle]
pub extern "C" fn reml_std_parse_trim_with_v1(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser_plan = runtime_plan_from_ptr(_parser);
    let space_plan = runtime_plan_from_ptr(_space);
    let Some(SpaceInputs { parser, space }) = body_then_space(_parser, _space) else {
        return std::ptr::null_mut();
    };

    let parser = combinator::padded(parser, space);
    register_trim(parser, space_plan, parser_plan)
}

fn token_value(value: ParseValue, span: Span) -> ParseValue {
    let span_value = make_span(
        span.start.byte as i64,
        span.start.line as i64,
        span.start.column as i64,
        span.end.byte as i64,
        span.end.line as i64,
        span.end.column as i64,
    );
    let mut items = [value.ptr(), span_value];
    let tuple = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
    ParseValue(tuple)
}
/// Parses a spanned token as a lexeme.
#[no_mangle]
pub extern "C" fn reml_std_parse_token_v1(
    _parser: *mut reml_parse_parser_t,
    _space: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(SpaceInputs { parser, space }) = body_then_space(_parser, _space) else {
        return std::ptr::null_mut();
    };

    let lexeme = combinator::lexeme(Some(space), combinator::spanned(parser));
    parser_into_ptr(lexeme.map(|(value, span)| token_value(value, span)))
}

#[cfg(test)]
#[path = "space_connection_tests.rs"]
mod tests;
