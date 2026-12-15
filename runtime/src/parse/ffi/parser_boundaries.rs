//! Boundary parser lookup and shared plan registration, with projection of spanned values.
use super::runtime_plans::{
    binary_runtime_plan, parser_into_ptr_with_plan, runtime_plan_from_ptr, RuntimePlanHandle,
};
use super::span_codec::make_span;
use super::{
    canonical_parse_value_ptr, dec_ref, parser_from_ptr, parser_into_ptr, reml_box_bool,
    reml_parse_parser_t, reml_record_from, reml_source_metadata_register_record, reml_tuple_from,
    FfiParser, ParseValue,
};
use crate::parse::combinator::{self, Parser, Span};
use reml_parse_plan::PlanNode;
struct BetweenInputs {
    shared_open: Option<RuntimePlanHandle>,
    shared_parser: Option<RuntimePlanHandle>,
    shared_close: Option<RuntimePlanHandle>,
    open: Parser<()>,
    parser: FfiParser,
    close: Parser<()>,
}
struct PairInputs {
    shared_left: Option<RuntimePlanHandle>,
    shared_right: Option<RuntimePlanHandle>,
    left: FfiParser,
    right: FfiParser,
}
fn between_inputs(
    raw_open: *mut reml_parse_parser_t,
    raw: *mut reml_parse_parser_t,
    raw_close: *mut reml_parse_parser_t,
) -> Option<BetweenInputs> {
    let shared_open = runtime_plan_from_ptr(raw_open);
    let shared_parser = runtime_plan_from_ptr(raw);
    let shared_close = runtime_plan_from_ptr(raw_close);
    let open = parser_as_unit(parser_from_ptr(raw_open)?);
    let parser = parser_from_ptr(raw)?;
    let close = parser_as_unit(parser_from_ptr(raw_close)?);
    Some(BetweenInputs {
        shared_open,
        shared_parser,
        shared_close,
        open,
        parser,
        close,
    })
}
fn pair_inputs(
    raw_left: *mut reml_parse_parser_t,
    raw_right: *mut reml_parse_parser_t,
) -> Option<PairInputs> {
    let shared_left = runtime_plan_from_ptr(raw_left);
    let shared_right = runtime_plan_from_ptr(raw_right);
    let left = parser_from_ptr(raw_left)?;
    let right = parser_from_ptr(raw_right)?;
    Some(PairInputs {
        shared_left,
        shared_right,
        left,
        right,
    })
}
/// Converts the parser's result to unit.
pub(super) fn parser_as_unit(parser: FfiParser) -> Parser<()> {
    parser.map(|_| ())
}

/// Parses input between an opening and a closing parser.
///
/// # Notes
///
/// - Returns null if any pointer is null.
#[export_name = "reml_std_parse_between"]
pub extern "C" fn reml_parse_between(
    _open: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
    _close: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(BetweenInputs {
        shared_open,
        shared_parser,
        shared_close,
        open,
        parser,
        close,
    }) = between_inputs(_open, _parser, _close)
    else {
        return std::ptr::null_mut();
    };
    let parser = combinator::between(open, parser, close);
    register_between(parser, shared_open, shared_parser, shared_close)
}

/// Runs the target parser after a preceding parser.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_preceded"]
pub extern "C" fn reml_parse_preceded(
    _pre: *mut reml_parse_parser_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(PairInputs {
        shared_left: shared_pre,
        shared_right: shared_parser,
        left: pre,
        right: parser,
    }) = pair_inputs(_pre, _parser)
    else {
        return std::ptr::null_mut();
    };
    let parser = combinator::preceded(pre, parser);
    register_pair(parser, shared_pre, shared_parser, true)
}

/// Requires a terminator after the target parser.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_terminated"]
pub extern "C" fn reml_parse_terminated(
    _parser: *mut reml_parse_parser_t,
    _post: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(PairInputs {
        shared_left: shared_parser,
        shared_right: shared_post,
        left: parser,
        right: post,
    }) = pair_inputs(_parser, _post)
    else {
        return std::ptr::null_mut();
    };
    let parser = combinator::terminated(parser, post);
    register_pair(parser, shared_parser, shared_post, false)
}

fn spanned_value((value, span): (ParseValue, Span)) -> ParseValue {
    let span = span_value(&span);
    let value = canonical_parse_value_ptr(value);
    let mut values = [value, span];
    ParseValue(unsafe {
        let tuple = reml_tuple_from(values.len() as i64, values.as_mut_ptr());
        dec_ref(value);
        dec_ref(span);
        tuple
    })
}
/// Creates a parser that attaches span information to its result.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_spanned"]
pub extern "C" fn reml_parse_spanned(
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    parser_into_ptr(combinator::spanned(parser).map(spanned_value))
}

fn located_value((value, span): (ParseValue, Span)) -> ParseValue {
    let span = span_value(&span);
    // Canonical nominal-record layout: ["span", "synthetic", "value"].
    let synthetic = unsafe { reml_box_bool(0) };
    let value = canonical_parse_value_ptr(value);
    let mut values = [span, synthetic, value];
    ParseValue(unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(span);
        dec_ref(synthetic);
        dec_ref(value);
        record
    })
}
/// Creates a parser that returns a named record with the value, span, and synthetic marker.
#[export_name = "reml_std_parse_located"]
pub extern "C" fn reml_parse_located(parser: *mut reml_parse_parser_t) -> *mut reml_parse_parser_t {
    let Some(parser) = parser_from_ptr(parser) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(combinator::spanned(parser).map(located_value))
}

fn span_value(span: &Span) -> *mut std::ffi::c_void {
    make_span(
        span.start.byte as i64,
        span.start.line as i64,
        span.start.column as i64,
        span.end.byte as i64,
        span.end.line as i64,
        span.end.column as i64,
    )
}
fn register_between(
    parser: FfiParser,
    shared_open: Option<RuntimePlanHandle>,
    shared_parser: Option<RuntimePlanHandle>,
    shared_close: Option<RuntimePlanHandle>,
) -> *mut reml_parse_parser_t {
    match (shared_open, shared_parser, shared_close) {
        (Some(open), Some(parser_plan), Some(close)) => {
            let middle = binary_runtime_plan(parser_plan, close, |left, right| {
                PlanNode::SkipRight { left, right }
            });
            parser_into_ptr_with_plan(
                parser,
                binary_runtime_plan(open, middle, |left, right| PlanNode::SkipLeft {
                    left,
                    right,
                }),
            )
        }
        _ => parser_into_ptr(parser),
    }
}
fn register_pair(
    parser: FfiParser,
    shared_left: Option<RuntimePlanHandle>,
    shared_right: Option<RuntimePlanHandle>,
    preceded: bool,
) -> *mut reml_parse_parser_t {
    match (shared_left, shared_right) {
        (Some(left), Some(right)) => parser_into_ptr_with_plan(
            parser,
            binary_runtime_plan(left, right, |left, right| {
                if preceded {
                    PlanNode::SkipLeft { left, right }
                } else {
                    PlanNode::SkipRight { left, right }
                }
            }),
        ),
        _ => parser_into_ptr(parser),
    }
}

struct DelimitedInputs {
    shared_a: Option<RuntimePlanHandle>,
    shared_b: Option<RuntimePlanHandle>,
    shared_c: Option<RuntimePlanHandle>,
    a: FfiParser,
    b: FfiParser,
    c: FfiParser,
}
fn delimited_inputs(
    raw_a: *mut reml_parse_parser_t,
    raw_b: *mut reml_parse_parser_t,
    raw_c: *mut reml_parse_parser_t,
) -> Option<DelimitedInputs> {
    let shared_a = runtime_plan_from_ptr(raw_a);
    let shared_b = runtime_plan_from_ptr(raw_b);
    let shared_c = runtime_plan_from_ptr(raw_c);
    let a = parser_from_ptr(raw_a)?;
    let b = parser_from_ptr(raw_b)?;
    let c = parser_from_ptr(raw_c)?;
    Some(DelimitedInputs {
        shared_a,
        shared_b,
        shared_c,
        a,
        b,
        c,
    })
}
/// Runs three parsers in sequence and returns the middle parser's output.
///
/// # Notes
///
/// - Returns null if any pointer is null.
#[export_name = "reml_std_parse_delimited"]
pub extern "C" fn reml_parse_delimited(
    _a: *mut reml_parse_parser_t,
    _b: *mut reml_parse_parser_t,
    _c: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(DelimitedInputs {
        shared_a,
        shared_b,
        shared_c,
        a,
        b,
        c,
    }) = delimited_inputs(_a, _b, _c)
    else {
        return std::ptr::null_mut();
    };
    let parser = combinator::delimited(a, b, c);
    register_between(parser, shared_a, shared_b, shared_c)
}

#[cfg(test)]
#[path = "parser_boundaries_tests.rs"]
mod tests;
