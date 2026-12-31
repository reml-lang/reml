//! Shared-plan and legacy CST execution, native outputs, and lossless source scanning.
use super::{parser_from_ptr, reml_parse_parser_t, run_registered_plan};
use crate::{
    parse::{
        combinator::{self, InputPosition},
        CstChild, CstToken, Span,
    },
    run_config::RunConfig,
};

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
