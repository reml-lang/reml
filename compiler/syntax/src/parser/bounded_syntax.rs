//! 上限付きの構文解析。確定した補完だけをトークン列に加え、元の入力を保持する。

use super::ast::Module;
use super::delimiter_recovery::missing_delimiter_token;
use super::syntax_recovery::{diagnostic_start, SyntaxCutoff};
use super::token_driver::delimiter_insertion_span;
use super::SyntaxRecoveryLimits;
use crate::diagnostic::FrontendDiagnostic;
use crate::token::{Token, TokenKind};
use crate::parser::parse_error::Simple;
use chumsky::{stream::Stream, Parser};
use std::ops::Range;

pub(super) struct GrammarResult {
    pub(super) ast: Option<Module>,
    pub(super) errors: Vec<Simple<TokenKind>>,
    pub(super) cutoff: Option<SyntaxCutoff>,
    pub(super) recovered: bool,
}

pub(super) fn parse(
    parser: impl Parser<TokenKind, Module, Error = Simple<TokenKind>>,
    mut input: Vec<(TokenKind, Range<usize>)>,
    tokens: &[Token],
    diagnostics: &[FrontendDiagnostic],
    limits: SyntaxRecoveryLimits,
    end: usize,
) -> GrammarResult {
    let mut diagnostics: Vec<_> = diagnostics.iter().collect();
    diagnostics.sort_by_key(|diagnostic| diagnostic_start(diagnostic));
    let mut repairs = Vec::new();
    loop {
        let diagnostic_cutoff = limits.max_diagnostics.and_then(|limit| {
            diagnostics
                .get(limit.saturating_sub(repairs.len()))
                .map(|diagnostic| {
                    (
                        diagnostic_start(diagnostic) as usize,
                        diagnostic.primary_span(),
                        limit,
                    )
                })
        });
        let end = diagnostic_cutoff.map_or(end, |(offset, _, _)| offset);
        let stop = diagnostic_cutoff.map(|(_, span, limit)| SyntaxCutoff::diagnostics(limit, span));
        let len = if stop.is_some() {
            input.partition_point(|(_, span)| span.start < end)
        } else {
            input.len()
        };
        let cutoff_eof = stop.map(|_| (TokenKind::EndOfFile, end..end));
        let (ast, errors) = parser.parse_recovery(Stream::from_iter(
            end..end,
            input[..len].iter().cloned().chain(cutoff_eof),
        ));

        let recovered = !repairs.is_empty();
        let Some(error) = errors
            .first()
            .filter(|error| stop.is_none() || error.span().start < end)
        else {
            return GrammarResult {
                ast: if stop.is_some() { None } else { ast },
                errors: repairs,
                cutoff: stop,
                recovered,
            };
        };

        let boundary = error.span().start;
        let missing = missing_delimiter_token(error);
        let position = if missing.is_some() {
            delimiter_insertion_span(tokens, boundary as u32)
        } else {
            super::convert_range(error.span())
        };
        if let Some(limit) = limits.max_diagnostics {
            let preceding = diagnostics
                .partition_point(|diagnostic| diagnostic_start(diagnostic) <= position.start);
            if preceding + repairs.len() >= limit {
                return GrammarResult {
                    ast: None,
                    errors: repairs,
                    cutoff: Some(SyntaxCutoff::diagnostics(limit, Some(position))),
                    recovered,
                };
            }
        }

        let repair = missing.and_then(|close| {
            let found = error.found()?;
            let index = input[..len]
                .iter()
                .position(|(kind, span)| kind == found && span.start == boundary)?;
            Some((index, close))
        });
        let Some((index, close)) = repair else {
            repairs.extend(
                errors
                    .into_iter()
                    .take_while(|error| stop.is_none() || error.span().start < end),
            );
            return GrammarResult {
                ast,
                errors: repairs,
                cutoff: stop,
                recovered,
            };
        };
        if let Some(limit) = limits
            .max_recoveries
            .filter(|limit| repairs.len() >= *limit)
        {
            return GrammarResult {
                ast: None,
                errors: repairs,
                cutoff: Some(SyntaxCutoff::recoveries(limit, position)),
                recovered,
            };
        }

        // 厳密な文法が報告した補完だけを適用する。分岐の試行は回復回数に含めない。
        let offset = position.start as usize;
        input.insert(index, (close, offset..offset));
        repairs.extend(errors.into_iter().take(1));
    }
}
