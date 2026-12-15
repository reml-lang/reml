//! Matches embedded DSL boundaries, executes the child state, and projects the result.
//! parse_embedded owns the child ParseState throughout execution so memoized values stay alive.
//! Borrows the DSL context immutably. Diagnostic projection uses fields independent of `ParseState` and `Parser<T>`.
use super::{
    acquire_embedded_execution, shift_position, EmbeddedDiagnosticMetadata, EmbeddedDslGraph,
    EmbeddedDslSpec, EmbeddedMode, EmbeddedNode, Input, InputPosition, ParseError, ParseState,
    Parser, Reply, Span,
};
use crate::lsp::LspServer;
use crate::parse::embedded::EmbeddedBoundary;
use std::sync::Arc;

struct EmbeddingContext<'a> {
    dsl_id: &'a String,
    parent_id: &'a Option<String>,
    graph: &'a EmbeddedDslGraph,
    mode_label: &'static str,
    boundary: &'a EmbeddedBoundary,
    mode: EmbeddedMode,
    lsp: &'a Option<LspServer>,
}

impl<'a> EmbeddingContext<'a> {
    fn new<T>(
        spec: &'a EmbeddedDslSpec<T>,
        parent_id: &'a Option<String>,
        graph: &'a EmbeddedDslGraph,
    ) -> Self {
        Self {
            dsl_id: &spec.dsl_id,
            parent_id,
            graph,
            mode_label: match spec.mode {
                EmbeddedMode::ParallelSafe => "ParallelSafe",
                EmbeddedMode::SequentialOnly => "SequentialOnly",
                EmbeddedMode::Exclusive => "Exclusive",
            },
            boundary: &spec.boundary,
            mode: spec.mode,
            lsp: &spec.lsp,
        }
    }
}

pub(super) fn parser<T>(spec: EmbeddedDslSpec<T>) -> Parser<EmbeddedNode<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let spec = Arc::new(spec);
    Parser::new(move |state| parse_embedded(&spec, state))
}

// Avoid moving large Reply values through extra generic frames, even in ordinary debug builds.
#[inline(always)]
fn parse_embedded<T>(spec: &EmbeddedDslSpec<T>, state: &mut ParseState) -> Reply<EmbeddedNode<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let parent_path = state.current_embedded_parent_dsl_path();
    let graph = EmbeddedDslGraph::from_parent_path(&parent_path, &spec.dsl_id);
    let parent_id = graph.edges.last().map(|edge| edge.parent_id.clone());
    let context = EmbeddingContext::new(spec, &parent_id, &graph);
    let input = state.input().clone();
    let Some(after_start) = spec.boundary.match_start(&input) else {
        return Reply::Err {
            error: ParseError::new("埋め込み DSL の開始境界が見つかりません", input.position()),
            consumed: false,
            committed: false,
        };
    };
    let content_start = after_start.clone();
    let remaining = after_start.remaining();
    let end_index = match locate_content_end(&context, &input, &after_start) {
        Ok(index) => index,
        Err(error) => {
            return Reply::Err {
                error,
                consumed: true,
                committed: false,
            }
        }
    };
    let content = &remaining[..end_index];
    let after_content = after_start.advance(end_index);
    let after_end = after_content.advance(spec.boundary.end.len());
    let span = input.span_to(&after_end);
    let mut embedded_state = ParseState::new(content, state.run_config.clone());
    let embedded_reply = run_child(spec, &parent_path, &mut embedded_state);
    let mut diagnostics = embedded_state.take_diagnostics();
    let base_pos = content_start.position();
    shift_diagnostics(&mut diagnostics, &context, &span, base_pos);
    for diag in diagnostics.iter().cloned() {
        state.push_diagnostic(diag);
    }
    finish_reply(
        embedded_reply,
        state,
        &context,
        span,
        after_end,
        diagnostics,
        base_pos,
    )
}

fn locate_content_end(
    context: &EmbeddingContext<'_>,
    input: &Input,
    after_start: &Input,
) -> Result<usize, ParseError> {
    match after_start.remaining().find(context.boundary.end.as_str()) {
        Some(index) => Ok(index),
        None => {
            let end_of_input = after_start.advance(after_start.remaining().len());
            Err(ParseError::new(
                "埋め込み DSL の終了境界が見つかりません",
                after_start.position(),
            )
            .with_source_dsl(context.dsl_id.clone())
            .with_embedded_metadata(
                input.span_to(&end_of_input),
                context.parent_id.clone(),
                context.graph.clone(),
                context.mode_label,
                context.boundary.start.clone(),
                context.boundary.end.clone(),
            ))
        }
    }
}

#[inline(always)]
fn run_child<T>(
    spec: &EmbeddedDslSpec<T>,
    parent_path: &[String],
    embedded_state: &mut ParseState,
) -> Reply<T>
where
    T: Clone + Send + Sync + 'static,
{
    embedded_state.enter_dsl(&spec.dsl_id);
    embedded_state.set_embedded_parent_dsl_path(parent_path.to_vec());
    embedded_state.set_context_bridge(Some(spec.context.clone()));
    let execution_guard = acquire_embedded_execution(&spec.dsl_id, spec.mode);
    let embedded_reply = spec.parser.parse(embedded_state);
    drop(execution_guard);
    embedded_state.exit_dsl();
    embedded_reply
}

fn complete_metadata(error: &mut ParseError, context: &EmbeddingContext<'_>, span: &Span) {
    if error.source_dsl.is_none() {
        error.source_dsl = Some(context.dsl_id.clone());
    }
    if error.embedded_metadata.is_none() {
        error.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
            span: span.clone(),
            parent_id: context.parent_id.clone(),
            graph: context.graph.clone(),
            mode: context.mode_label.to_string(),
            start: context.boundary.start.clone(),
            end: context.boundary.end.clone(),
        });
    } else if let Some(metadata) = error.embedded_metadata.as_mut() {
        if metadata.parent_id.is_none() {
            metadata.parent_id = context.parent_id.clone();
        }
        metadata.graph = context.graph.clone();
    }
}

fn shift_diagnostics(
    diagnostics: &mut [ParseError],
    context: &EmbeddingContext<'_>,
    span: &Span,
    base_pos: InputPosition,
) {
    for diag in diagnostics.iter_mut() {
        diag.position = shift_position(base_pos, diag.position);
        complete_metadata(diag, context, span);
    }
}

fn child_eof_error(
    require_eof: bool,
    rest: &Input,
    dsl_id: &str,
    base_pos: InputPosition,
) -> Option<ParseError> {
    if require_eof && !rest.is_empty() {
        let mut error = ParseError::new("未消費の入力が残っています", rest.position())
            .with_source_dsl(dsl_id.to_owned());
        error.position = shift_position(base_pos, error.position);
        return Some(error);
    }
    None
}

fn register_lsp(
    state: &mut ParseState,
    lsp: &Option<LspServer>,
    span: &Span,
    dsl_id: &str,
    graph: &EmbeddedDslGraph,
) {
    if let Some(server) = lsp.clone() {
        state.register_embedded_lsp_route(
            span.clone(),
            dsl_id.to_owned(),
            graph.root_id.clone(),
            graph.path.clone(),
            server,
        );
    }
}

#[inline(always)]
fn successful_reply<T>(
    value: T,
    committed: bool,
    context: &EmbeddingContext<'_>,
    span: Span,
    after_end: Input,
    diagnostics: Vec<ParseError>,
) -> Reply<EmbeddedNode<T>> {
    Reply::Ok {
        value: EmbeddedNode {
            dsl_id: context.dsl_id.clone(),
            parent_id: context.parent_id.clone(),
            graph: context.graph.clone(),
            span: span.clone(),
            mode: context.mode,
            boundary: context.boundary.clone(),
            ast: value,
            cst: None,
            diagnostics,
            has_lsp: context.lsp.is_some(),
        },
        span,
        consumed: true,
        committed,
        rest: after_end,
    }
}

#[inline(always)]
fn finish_reply<T>(
    embedded_reply: Reply<T>,
    state: &mut ParseState,
    context: &EmbeddingContext<'_>,
    span: Span,
    after_end: Input,
    diagnostics: Vec<ParseError>,
    base_pos: InputPosition,
) -> Reply<EmbeddedNode<T>> {
    match embedded_reply {
        Reply::Ok {
            value,
            span: _embedded_span,
            rest,
            committed: embedded_committed,
            ..
        } => {
            if let Some(error) = child_eof_error(
                state.run_config.require_eof,
                &rest,
                context.dsl_id,
                base_pos,
            ) {
                return Reply::Err {
                    error,
                    consumed: true,
                    committed: embedded_committed,
                };
            }
            register_lsp(state, context.lsp, &span, context.dsl_id, context.graph);
            successful_reply(
                value,
                embedded_committed,
                context,
                span,
                after_end,
                diagnostics,
            )
        }
        Reply::Err {
            mut error,
            committed,
            ..
        } => {
            complete_metadata(&mut error, context, &span);
            error.position = shift_position(base_pos, error.position);
            Reply::Err {
                error,
                consumed: true,
                committed,
            }
        }
    }
}

/// Pushes parent metadata, calls the parser, and pops on normal return, preserving panic behavior.
/// Runs the parser with parent DSL metadata.
pub(super) fn parent_wrapper<T>(parent_id: impl Into<String>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let parent_id = parent_id.into();
    Parser::new(move |state| {
        state.enter_embedded_parent_dsl(&parent_id);
        let reply = parser.parse(state);
        state.exit_embedded_parent_dsl();
        reply
    })
}

#[cfg(test)]
#[path = "embedded_execution_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "parent_wrapper_tests.rs"]
mod parent_wrapper_tests;
