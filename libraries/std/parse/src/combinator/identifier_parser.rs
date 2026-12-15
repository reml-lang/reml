//! Scans identifiers using only the input and Copy profile, and handles result projection and CST recording separately.
use super::{
    is_ident_continue, is_ident_start, parser_id_from_name, CstBuilder, CstToken,
    IdentifierProfile, Input, InputPosition, ParseError, ParseState, Parser, Reply, Span,
    TextString,
};

pub(super) fn parser() -> Parser<String> {
    let id = parser_id_from_name("identifier");
    Parser::with_id(id, parse_identifier)
}

/// The caller retains ownership and the release order of the starting and advanced inputs.
#[inline(always)]
fn parse_identifier(state: &mut ParseState) -> Reply<String> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let end = match scan(remaining, state.identifier_profile()) {
        Ok(end) => end,
        Err(failure) => return rejected(failure, start_input.position()),
    };
    let rest = start_input.advance(end);
    let (span, value) = project_value(&start_input, &rest, remaining, end);
    state.set_input(rest.clone());
    record_token(&mut state.cst_builder, &value, &span);
    Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

/// The scan reports a static message and Copy consumption flag on rejection, without cloning input or state or producing diagnostics.
struct ScanFailure {
    message: &'static str,
    consumed: bool,
}

/// Validation precedes start and continuation checks at every position. For a rejected continuation, use the caller's start position.
#[inline(always)]
fn scan(remaining: &str, profile: IdentifierProfile) -> Result<usize, ScanFailure> {
    let mut chars = remaining.char_indices();
    let Some((_, first)) = chars.next() else {
        return Err(ScanFailure {
            message: "識別子がありません",
            consumed: false,
        });
    };
    if let Err(msg) = profile.validate_char(first) {
        return Err(ScanFailure {
            message: msg,
            consumed: false,
        });
    }
    if !is_ident_start(first, profile) {
        return Err(ScanFailure {
            message: "識別子の先頭が不正です",
            consumed: false,
        });
    }
    let mut end = first.len_utf8();
    for (idx, ch) in chars {
        if let Err(msg) = profile.validate_char(ch) {
            return Err(ScanFailure {
                message: msg,
                consumed: end > 0,
            });
        }
        if is_ident_continue(ch, profile) {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    Ok(end)
}

#[inline(always)]
fn rejected(failure: ScanFailure, position: InputPosition) -> Reply<String> {
    Reply::Err {
        error: ParseError::new(failure.message, position),
        consumed: failure.consumed,
        committed: false,
    }
}

/// Builds the span before copying the value string once, without using parse state.
#[inline(always)]
fn project_value(start: &Input, rest: &Input, remaining: &str, end: usize) -> (Span, String) {
    let span = start.span_to(rest);
    let value = remaining[..end].to_string();
    (span, value)
}

/// Borrows only the CST builder and value slice, preserving the single string copy when enabled.
#[inline(always)]
fn record_token(builder: &mut Option<CstBuilder>, value: &str, span: &Span) {
    if let Some(builder) = builder.as_mut() {
        builder.push_token(CstToken {
            kind: TextString::from("identifier"),
            text: TextString::from(value.to_owned()),
            span: span.clone(),
        });
    }
}

#[cfg(test)]
mod tests;
