//! C interface to the Reml lexer for the native IDE. See `include/reml_shim.h`.

use reml_syntax::lexer::lex_source;
use reml_syntax::token::TokenKind;

const KEYWORD: u32 = 1;
const STRING: u32 = 2;
const NUMBER: u32 = 3;
const TYPE: u32 = 4;
const COMMENT: u32 = 5;
const UNCLOSED: u32 = 6;

#[repr(C)]
pub struct RemlToken {
    start: u32,
    end: u32,
    kind: u32,
}

fn classify(kind: &TokenKind) -> Option<u32> {
    match kind {
        TokenKind::StringLiteral | TokenKind::CharLiteral => Some(STRING),
        TokenKind::IntLiteral | TokenKind::FloatLiteral => Some(NUMBER),
        TokenKind::UpperIdentifier => Some(TYPE),
        other => other.keyword_literal().map(|_| KEYWORD),
    }
}

/// The length of the comment starting `text`. Block comments nest, and an open
/// one reaches the end, which tells the caller that more text could belong to it.
fn comment_length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.starts_with(b"//") {
        return Some(text.find(['\r', '\n']).unwrap_or(text.len()));
    }
    if !bytes.starts_with(b"/*") {
        return None;
    }
    let (mut depth, mut i) = (1, 2);
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"/*" => (depth, i) = (depth + 1, i + 2),
            b"*/" => (depth, i) = (depth - 1, i + 2),
            _ => i += 1,
        }
        if depth == 0 {
            return Some(i);
        }
    }
    Some(text.len())
}

/// The lexer skips comments, so they are found in the gaps between tokens.
fn comments_in(text: &str, start: usize, end: usize, out: &mut Vec<RemlToken>) {
    let mut at = start;
    while let Some(gap) = text.get(at..end) {
        let trimmed = gap.trim_start();
        let Some(length) = comment_length(trimmed) else {
            return;
        };
        let first = at + (gap.len() - trimmed.len());
        at = first + length;
        out.push(RemlToken { start: first as u32, end: at as u32, kind: COMMENT });
    }
}

fn highlight(text: &str) -> Vec<RemlToken> {
    let mut out = Vec::new();
    let mut covered = 0usize;
    for token in lex_source(text).tokens {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        if start >= end || start < covered {
            continue;
        }
        comments_in(text, covered, start, &mut out);
        let opens = |rest: &str| {
            rest.starts_with("\"\"\"") || rest.starts_with("r\"") || rest.starts_with("r#")
        };
        let unclosed = token.kind == TokenKind::Unknown && text.get(start..).is_some_and(opens);
        if let Some(kind) = classify(&token.kind).or(unclosed.then_some(UNCLOSED)) {
            out.push(RemlToken { start: start as u32, end: end as u32, kind });
        }
        covered = end;
    }
    comments_in(text, covered, text.len(), &mut out);
    out
}

/// # Safety
/// `text` must point to `length` readable bytes and `count` must be writable.
#[no_mangle]
pub unsafe extern "C" fn reml_tokens(
    text: *const u8,
    length: usize,
    count: *mut usize,
) -> *mut RemlToken {
    *count = 0;
    if text.is_null() || length > u32::MAX as usize {
        return std::ptr::null_mut();
    }
    let bytes = std::slice::from_raw_parts(text, length);
    let tokens = std::panic::catch_unwind(|| std::str::from_utf8(bytes).map(highlight));
    match tokens {
        Ok(Ok(tokens)) if !tokens.is_empty() => {
            *count = tokens.len();
            Box::into_raw(tokens.into_boxed_slice()) as *mut RemlToken
        }
        _ => std::ptr::null_mut(),
    }
}

/// # Safety
/// `tokens` and `count` must come from one `reml_tokens` call.
#[no_mangle]
pub unsafe extern "C" fn reml_tokens_free(tokens: *mut RemlToken, count: usize) {
    if !tokens.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(tokens, count)));
    }
}
