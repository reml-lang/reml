//! Coordinates token preparation, recovery error conversion, AST normalization, and trace projection.

use super::ast::{Module, ModuleHeader, UseDecl};
use super::{
    append_module_trace_events, build_parse_error, convert_range, format_simple_error,
    normalize_nested_match_arms, normalize_string_interpolations, record_streaming_error,
    FormattedSimpleError, ParseError, ParserTraceEvent, SyntaxRecoveryMode,
};
use crate::diagnostic::FrontendDiagnostic;
use crate::error::Recoverability;
use crate::span::Span;
use crate::streaming::StreamingState;
use crate::token::{Token, TokenKind};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::just, Parser as ChumskyParser};
use std::ops::Range;

type MappedParseErrors = (
    Vec<(Option<Span>, FormattedSimpleError)>,
    Option<ParseError>,
);

pub(super) fn input_token_pairs(
    tokens: &[Token],
    consumed: usize,
    source: &str,
) -> Vec<(TokenKind, Range<usize>)> {
    let mut input: Vec<_> = tokens
        .iter()
        .enumerate()
        .filter(|(index, token)| *index >= consumed && token.kind != TokenKind::Whitespace)
        .map(|(_, token)| {
            let span = token.span;
            (token.kind, (span.start as usize)..(span.end as usize))
        })
        .collect();
    classify_test_statements(&mut input, source);
    input
}

fn classify_test_statements(input: &mut [(TokenKind, Range<usize>)], source: &str) {
    let mut scopes = super::test_declarations::TestScopes::default();
    for index in 0..input.len() {
        let (token, span) = &input[index];
        scopes.advance(
            index,
            *token,
            input[index + 1..].iter().map(|(kind, _)| *kind),
        );
        if !matches!(token, TokenKind::KeywordExpect | TokenKind::KeywordRequire) {
            continue;
        }
        // テスト外では、検査文と同じ書き出しになる呼び出しや演算を通常の式として読む。
        let ordinary_identifier = input.get(index + 1).is_none_or(|(next, next_span)| {
            has_line_break(source, span.end, next_span.start)
                || (!scopes.in_test()
                    && matches!(
                        next,
                        TokenKind::LParen
                            | TokenKind::LBracket
                            | TokenKind::Minus
                            | TokenKind::Star
                    ))
        });
        if ordinary_identifier {
            input[index].0 = TokenKind::Identifier;
        }
    }
}

/// 丸括弧・角括弧による継続の外にある、改行直後のトークン位置を集める。
pub(super) fn statement_line_starts(tokens: &[Token], source: &str) -> Vec<usize> {
    let mut closing_delimiters = Vec::new();
    let mut previous_end = 0;
    let mut starts = Vec::new();
    for token in tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Whitespace)
    {
        let start = token.span.start as usize;
        if !matches!(
            closing_delimiters.last(),
            Some(TokenKind::RParen | TokenKind::RBracket)
        ) && has_line_break(source, previous_end, start)
        {
            starts.push(start);
        }
        match token.kind {
            TokenKind::LParen => closing_delimiters.push(TokenKind::RParen),
            TokenKind::LBracket => closing_delimiters.push(TokenKind::RBracket),
            TokenKind::LBrace => closing_delimiters.push(TokenKind::RBrace),
            kind if closing_delimiters.last() == Some(&kind) => {
                closing_delimiters.pop();
            }
            _ => {}
        }
        previous_end = token.span.end as usize;
    }
    starts
}

pub(super) fn has_line_break(source: &str, start: usize, end: usize) -> bool {
    source
        .as_bytes()
        .get(start..end)
        .is_some_and(|gap| gap.iter().any(|byte| matches!(byte, b'\r' | b'\n')))
}

/// 完結した式の直後に限って読めるトークンを解析する。
pub(super) fn continuation_token(
    token: TokenKind,
    line_starts: &[usize],
) -> impl ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Copy + '_ {
    continued(just(token), line_starts)
}

/// 名前の区切りの `.` を読む。行頭の `.Variant` は区切りではなく、新しい式の始まりとして残す。
pub(super) fn name_dot<'src>(
    source: &'src str,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::Dot).try_map(move |token, span: Range<usize>| {
        let starts_variant = line_starts.binary_search(&span.start).is_ok()
            && source[span.end..]
                .trim_start()
                .starts_with(char::is_uppercase);
        if starts_variant {
            Err(Simple::custom(
                span,
                "行頭の `.` に大文字で始まる名前が続く場合は、新しい式として読みます。前の行の式を続けるときは括弧で囲んでください",
            ))
        } else {
            Ok(token)
        }
    })
}

pub(super) fn continued<'src, P, T>(
    parser: P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, T, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, T, Error = Simple<TokenKind>> + Copy + 'src,
    T: 'src,
{
    parser.try_map(move |value, span: Range<usize>| {
        if line_starts.binary_search(&span.start).is_ok() {
            Err(Simple::custom(
                span,
                "行をまたいで式を続ける場合は、演算子を行末に置くか式を括弧で囲んでください",
            ))
        } else {
            Ok(value)
        }
    })
}

pub(super) fn map_parse_errors(
    errors: Vec<Simple<TokenKind>>,
    streaming_state: &StreamingState,
    tokens: &[Token],
) -> MappedParseErrors {
    let mut legacy_error = None;
    let mapped_errors = errors
        .into_iter()
        .map(|err| {
            let mut span = convert_range(err.span());
            let mut formatted = format_simple_error(&err);
            if formatted.inserted_delimiter == Some("]") {
                formatted.message = "属性の囲みを閉じる `]` が必要です。".into();
            } else if matches!(err.reason(), chumsky::error::SimpleReason::Unexpected) {
                if let Some(message) = crate::attribute_syntax::group_error(tokens, span.start) {
                    formatted.message = message.into();
                }
            }
            if formatted.inserted_delimiter.is_some() {
                span = delimiter_insertion_span(tokens, span.start);
            }
            record_streaming_error(streaming_state, &err, tokens, &formatted);
            if legacy_error.is_none() {
                legacy_error = Some(build_parse_error(span, &formatted.summary));
            }
            (Some(span), formatted)
        })
        .collect();
    (mapped_errors, legacy_error)
}

pub(super) fn delimiter_insertion_span(tokens: &[Token], boundary: u32) -> Span {
    let before_boundary = tokens.partition_point(|token| token.span.start < boundary);
    let offset = tokens[..before_boundary]
        .iter()
        .rev()
        .find(|token| token.kind != TokenKind::Whitespace && token.span.end <= boundary)
        .map_or(boundary, |token| token.span.end);
    Span::new(offset, offset)
}

pub(super) fn normalize_module(
    ast: &mut Option<Module>,
    header: &Option<ModuleHeader>,
    uses: &[UseDecl],
    source: &str,
    tokens: &[Token],
    interpolation_tokens: &mut Vec<Token>,
    syntax_recovery: SyntaxRecoveryMode,
) -> Vec<FrontendDiagnostic> {
    let mut parser_diagnostics = Vec::new();
    if let Some(module) = ast.as_mut() {
        module.header = header.clone();
        module.uses = uses.to_vec();
        parser_diagnostics.extend(normalize_nested_match_arms(module, source, tokens));
        normalize_string_interpolations(
            module,
            source,
            &mut parser_diagnostics,
            interpolation_tokens,
            syntax_recovery,
        );
    }
    if parser_diagnostics
        .iter()
        .any(|diagnostic| diagnostic.recoverability == Recoverability::Fatal)
    {
        *ast = None;
    }
    parser_diagnostics
}

pub(super) fn module_trace_events(
    prefix_events: Vec<ParserTraceEvent>,
    module: Option<&Module>,
) -> Vec<ParserTraceEvent> {
    let mut trace_events = prefix_events;
    if let Some(module) = module {
        append_module_trace_events(module, &mut trace_events);
    }
    trace_events
}
