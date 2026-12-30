//! Shared-plan and legacy CST execution, native outputs, and lossless source scanning.
use super::{
    canonical_parse_value_ptr, dec_ref, default_run_config, input_budget_failure,
    parse_error_into_ptr, parser_from_ptr, reml_parse_parser_t, reml_parse_result_t,
    reml_parse_run_config_t, reml_record_from, reml_source_metadata_register_record, reml_string_t,
    run_registered_plan, runtime_plan_from_ptr, string_from_ptr, FfiParser, ParseValue,
};
use crate::{
    parse::{
        combinator::{self, InputPosition, ParseResult},
        CstChild, CstOutput, CstToken, Span,
    },
    run_config::RunConfig,
};
use std::ffi::c_void;

pub(crate) fn run_tooling_cst(
    parser: *mut reml_parse_parser_t,
    input: &str,
    config: &RunConfig,
) -> (Option<crate::parse::CstNode>, Vec<super::ParseError>) {
    if let Some(result) = run_registered_plan(parser, input, config) {
        let error = result.diagnostics.cast();
        let mut diagnostics = super::error_ownership::clone_structured_diagnostics(error)
            .iter()
            .map(|diagnostic| {
                super::plan_result_projection::project_diagnostic(diagnostic, 0, input)
            })
            .collect::<Vec<_>>();
        if diagnostics.is_empty() {
            diagnostics.extend(super::error_ownership::parse_error_from_ptr(error));
        }
        let accepted = !result.value.is_null();
        super::reml_parse_result_release(result);
        return (
            accepted.then(|| lossless_cst_from_source(input)),
            diagnostics,
        );
    }
    let Some(parser) = parser_from_ptr(parser) else {
        return (None, Vec::new());
    };
    let config = super::runtime_plan_execution::legacy_execution_config(config);
    let result = combinator::run_with_cst(&parser, input, &config);
    (result.value.map(|output| output.cst), result.diagnostics)
}

/// Runs the parser through the FFI with CST output.
#[export_name = "reml_std_parse_run_with_cst"]
pub extern "C" fn reml_parse_run_with_cst(
    _parser: *mut reml_parse_parser_t,
    _input: *const reml_string_t,
    _config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| {
        let parser = match parser_from_ptr(_parser) {
            Some(value) => value,
            None => {
                return reml_parse_result_t {
                    value: std::ptr::null_mut(),
                    diagnostics: std::ptr::null_mut(),
                }
            }
        };
        let input = string_from_ptr(_input);
        let config = if _config.is_null() {
            default_run_config()
        } else {
            unsafe { &*(_config as *const RunConfig) }
        };
        if runtime_plan_from_ptr(_parser).is_some() {
            return run_plan_with_cst(_parser, &input, config);
        }
        if let Some(failure) = input_budget_failure(&input, config) {
            return failure;
        }
        run_legacy_with_cst(&parser, &input, config)
    })
}
fn run_plan_with_cst(
    _parser: *mut reml_parse_parser_t,
    input: &str,
    config: &RunConfig,
) -> reml_parse_result_t {
    let mut result = run_registered_plan(_parser, input, config)
        .expect("registered plan checked immediately before execution");
    if !result.value.is_null() {
        let ast = canonical_parse_value_ptr(ParseValue(result.value));
        let cst_field = crate::store_cst_node_handle(lossless_cst_from_source(input));
        result.value = unsafe { make_cst_output_record(ast, cst_field) };
    }
    result
}
fn run_legacy_with_cst(parser: &FfiParser, input: &str, config: &RunConfig) -> reml_parse_result_t {
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[reml_parse_run_with_cst] before combinator");
    }
    let config = super::runtime_plan_execution::legacy_execution_config(config);
    let result = combinator::run_with_cst(parser, input, &config);
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[reml_parse_run_with_cst] after combinator value={} diagnostics={}",
            result.value.is_some(),
            result.diagnostics.len()
        );
    }
    project_legacy_cst_result(result)
}
fn project_legacy_cst_result(result: ParseResult<CstOutput<ParseValue>>) -> reml_parse_result_t {
    let diagnostics = first_cst_diagnostic(&result);
    let value = match result.value {
        Some(value) => unsafe { project_cst_output(value) },
        None => std::ptr::null_mut(),
    };
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[reml_parse_run_with_cst] returning value={:?}", value);
    }
    reml_parse_result_t { value, diagnostics }
}
fn first_cst_diagnostic(result: &ParseResult<CstOutput<ParseValue>>) -> *mut c_void {
    result
        .diagnostics
        .first()
        .cloned()
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void
}
unsafe fn project_cst_output(value: CstOutput<ParseValue>) -> *mut c_void {
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[reml_parse_run_with_cst] ast ptr={:?} building record",
            value.ast.ptr()
        );
    }
    let ast = canonical_parse_value_ptr(value.ast);
    let cst_field = crate::store_cst_node_handle(value.cst);
    unsafe { make_cst_output_record(ast, cst_field) }
}
/// Preserves the public `CstOutput<T>` field order (`ast`, `cst`) and transfers the
/// incoming owners to the record. Since `reml_record_from` retains both fields,
/// release each local owner immediately after constructing the record.
unsafe fn make_cst_output_record(ast: *mut c_void, cst: *mut c_void) -> *mut c_void {
    let mut fields = [ast, cst];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"ast\x1fcst";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(ast);
        dec_ref(cst);
    }
    record
}

pub(super) fn lossless_cst_from_source(source: &str) -> crate::parse::CstNode {
    let root_start = InputPosition {
        byte: 0,
        line: 1,
        column: 1,
    };
    let mut position = root_start;
    let mut children = Vec::new();
    for segment in source.split_inclusive('\n') {
        let start = position;
        advance_source_position(&mut position, segment);
        let span = Span::new(start, position);
        let token = crate::parse::CstToken {
            kind: crate::text::String::from("source"),
            text: crate::text::String::from_slice(segment),
            span: span.clone(),
        };
        children.push(source_child(token, span, segment.ends_with('\n')));
    }
    let span = Span::new(root_start, position);
    crate::parse::CstNode {
        kind: crate::text::String::from("root"),
        children,
        trivia_leading: Vec::new(),
        trivia_trailing: Vec::new(),
        span,
    }
}
fn advance_source_position(position: &mut InputPosition, segment: &str) {
    let start = reml_parse_plan::lexer::SourcePosition {
        byte: position.byte,
        line: position.line,
        column: position.column,
    };
    // 各断片は入力先頭かLFの直後から始まる。
    *position = start.advance(segment, false).into();
}
fn source_child(token: CstToken, span: Span, complete_line: bool) -> CstChild {
    if complete_line {
        crate::parse::CstChild::Node(Box::new(crate::parse::CstNode {
            kind: crate::text::String::from("line"),
            children: vec![crate::parse::CstChild::Token(token)],
            trivia_leading: Vec::new(),
            trivia_trailing: Vec::new(),
            span,
        }))
    } else {
        crate::parse::CstChild::Token(token)
    }
}
