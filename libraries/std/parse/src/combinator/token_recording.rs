//! Builds tokens, registers metadata, chooses CST text, and borrows the required recording fields.
use super::{
    slice_input_text, CstBuilder, CstToken, Input, ObservedToken, ParseMetaRegistry, Parser,
    ParserId, ParserMetaKind, Reply, Span, TextString,
};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    kind: String,
    parser: Parser<T>,
) -> Parser<T> {
    let id = ParserId::fresh();
    Parser::with_id(id, move |state| {
        register(
            &mut state.meta_registry,
            id,
            kind.clone(),
            Some(kind.clone()),
        );
        let start_input = state.input().clone();
        match parser.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                restore(&mut state.input, &rest);
                if let Some(text) = cst_text(&state.cst_builder, &start_input, &rest) {
                    state.record_cst_token(TextString::from(kind.clone()), text, span.clone());
                }
                state.record_semantic_token(kind.clone(), span.clone());
                Reply::Ok {
                    value,
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => Reply::Err {
                error,
                consumed,
                committed,
            },
        }
    })
}

#[inline]
fn register(
    registry: &mut ParseMetaRegistry,
    id: ParserId,
    name: String,
    token_kind: Option<String>,
) {
    registry.register(id, ParserMetaKind::Token, name, token_kind);
}

#[inline]
fn restore(input: &mut Input, rest: &Input) {
    *input = rest.clone();
}

#[inline]
fn cst_text(builder: &Option<CstBuilder>, start: &Input, rest: &Input) -> Option<TextString> {
    if builder.is_some() && start.byte_offset() < rest.byte_offset() {
        slice_input_text(start, rest)
    } else {
        None
    }
}

#[inline]
pub(super) fn semantic(tokens: &mut Vec<ObservedToken>, kind: impl Into<String>, span: Span) {
    tokens.push(ObservedToken {
        kind: kind.into(),
        span,
    });
}

#[inline]
pub(super) fn cst(
    builder: &mut Option<CstBuilder>,
    kind: TextString,
    text: TextString,
    span: Span,
) {
    if let Some(builder) = builder.as_mut() {
        builder.push_token(CstToken { kind, text, span });
    }
}

#[cfg(test)]
mod tests;
