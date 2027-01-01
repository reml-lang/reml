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
