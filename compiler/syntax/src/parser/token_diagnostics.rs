//! Builds token diagnostics. The driver controls traversal, skips, state updates, and append order, passing builders only the values they need.
use super::scalar_literals::decode_unicode_escape;
use super::{CODE_CHAR_ESCAPE_INVALID, CODE_RESERVED_KEYWORD};
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
use crate::token::{LiteralMetadata, StringKind, Token, TokenKind};
use std::collections::HashSet;

/// Detects missing `with` keywords in the token sequence of a handle expression.
pub(super) fn detect_handle_missing_with_tokens(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    let mut diags = Vec::new();
    let mut emitted_spans: HashSet<Span> = HashSet::new();
    let mut pending_handle: Option<Span> = None;
    for token in tokens {
        match token.kind {
            TokenKind::KeywordHandle => pending_handle = Some(token.span),
            TokenKind::KeywordWith => pending_handle = None,
            TokenKind::KeywordHandler => {
                if pending_handle.take().is_some() && emitted_spans.insert(token.span) {
                    let diagnostic = build_handle_missing_with(token.span);
                    diags.push(diagnostic);
                }
            }
            TokenKind::Semicolon
            | TokenKind::RBrace
            | TokenKind::KeywordFn
            | TokenKind::KeywordLet
            | TokenKind::KeywordVar => pending_handle = None,
            _ => {}
        }
    }
    diags
}

/// 補間の `{…}` の中で `"` を書くと、文字列がそこで終わって次のトークンが密着する。
pub(super) fn detect_quotes_in_interpolation(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    tokens
        .windows(2)
        .filter_map(|window| {
            let [head, next] = window else { return None };
            if head.kind != TokenKind::StringLiteral
                || head.span.end != next.span.start
                || !matches!(
                    next.kind,
                    TokenKind::Identifier
                        | TokenKind::UpperIdentifier
                        | TokenKind::IntLiteral
                        | TokenKind::StringLiteral
                )
                || !has_open_interpolation(head.lexeme.as_deref()?)
            {
                return None;
            }
            let mut diagnostic = FrontendDiagnostic::new(
                "補間の `{…}` の中の `\"` で、文字列がそこで終わっています。`\\\"` と書くか、文字列全体を `\"\"\"` で囲んでください",
            )
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code("language.string.quote_in_interpolation")
            .with_recoverability(Recoverability::Recoverable)
            .with_span(Span::new(head.span.end - 1, next.span.end));
            diagnostic.add_note(DiagnosticNote::new(
                "language.string.quote_in_interpolation.hint",
                "例: `\"{m[\\\"key\\\"]}\"` または `\"\"\"{m[\"key\"]}\"\"\"`",
            ));
            Some(diagnostic)
        })
        .take(1)
        .collect()
}

/// 通常の文字列の中身に、閉じていない補間の `{` があるか。
fn has_open_interpolation(lexeme: &str) -> bool {
    let Some(body) = lexeme
        .strip_prefix('"')
        .filter(|body| !body.starts_with("\"\""))
        .and_then(|body| body.strip_suffix('"'))
    else {
        return false;
    };
    let mut depth = 0usize;
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                // `\u{…}` の波括弧は補間ではない。
                if chars.next() == Some('u') {
                    for ch in chars.by_ref() {
                        if ch == '}' {
                            break;
                        }
                    }
                }
            }
            '{' if depth == 0 && chars.peek() == Some(&'{') => {
                chars.next();
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth > 0
}

/// Detects reserved words used as identifiers.
pub(super) fn detect_reserved_identifier_diagnostics(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    let mut diags = Vec::new();
    for window in tokens.windows(2) {
        let Some([head, next]) = window.get(0..2) else {
            continue;
        };
        if !is_identifier_decl_head(head.kind) {
            continue;
        }
        if is_allowed_keyword_after_head(head.kind, next.kind) {
            continue;
        }
        let Some(keyword) = reserved_identifier_literal(next) else {
            continue;
        };
        let diagnostic = build_reserved_identifier(&keyword, next.span);
        diags.push(diagnostic);
    }
    diags
}

/// Reports tests nested in functions, tests, or blocks with a separate stable diagnostic code.
pub(super) fn detect_invalid_test_scope_diagnostics(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    let mut scopes = super::test_declarations::TestScopes::default();
    let mut diagnostics = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let following = || tokens[index + 1..].iter().map(|token| token.kind);
        if token.kind == TokenKind::KeywordTest
            && !scopes.module_items()
            && matches!(
                super::test_declarations::test_header_suffix(following()),
                Some((_, TokenKind::LBrace | TokenKind::Lt))
            )
        {
            diagnostics.push(build_invalid_test_scope(token.span));
        }
        scopes.advance(index, token.kind, following());
    }
    diagnostics
}

/// Rejects chained static selections such as `a::b::c` when they make the owner kind ambiguous.
pub(super) fn detect_chained_static_selection_diagnostics(
    tokens: &[Token],
) -> Vec<FrontendDiagnostic> {
    tokens
        .windows(3)
        .enumerate()
        .filter_map(|(index, window)| {
            let [first_separator, item, second_separator] = window else {
                return None;
            };
            (first_separator.kind == TokenKind::ColonColon
                && is_path_segment_kind(item.kind)
                && second_separator.kind == TokenKind::ColonColon
                && index
                    .checked_sub(1)
                    .and_then(|previous| tokens.get(previous))
                    .is_some_and(|token| can_end_static_owner(token.kind)))
            .then(|| build_static_chain(second_separator.span))
        })
        .collect()
}

fn can_end_static_owner(kind: TokenKind) -> bool {
    is_path_segment_kind(kind)
        || matches!(
            kind,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::Gt
        )
}

fn is_path_segment_kind(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::UpperIdentifier
            | TokenKind::KeywordThen
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire
            | TokenKind::KeywordMatch
            | TokenKind::KeywordJoin
            | TokenKind::KeywordAwait
            | TokenKind::KeywordSpawn
            | TokenKind::KeywordYield
    )
}

/// Reports generic test declarations, which v1 does not support, with a separate stable diagnostic code.
pub(super) fn detect_unsupported_test_generics_diagnostics(
    tokens: &[Token],
) -> Vec<FrontendDiagnostic> {
    tokens
        .windows(3)
        .filter_map(|window| {
            let [keyword, _, angle] = window else {
                return None;
            };
            let following = window[1..].iter().map(|token| token.kind);
            (keyword.kind == TokenKind::KeywordTest
                && super::test_declarations::test_header_suffix(following)
                    == Some((1, TokenKind::Lt)))
            .then(|| build_test_generics(angle.span))
        })
        .collect()
}

/// Checks whether the token starts an identifier declaration.
fn is_identifier_decl_head(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::KeywordLet
            | TokenKind::KeywordVar
            | TokenKind::KeywordConst
            | TokenKind::KeywordFn
            | TokenKind::KeywordType
            | TokenKind::KeywordTrait
            | TokenKind::KeywordImpl
            | TokenKind::KeywordExtern
            | TokenKind::KeywordEffect
            | TokenKind::KeywordHandler
            | TokenKind::KeywordPattern
    )
}

/// Checks whether the keyword is allowed immediately after `type`.
fn is_allowed_keyword_after_head(head: TokenKind, next: TokenKind) -> bool {
    match head {
        TokenKind::KeywordType => matches!(next, TokenKind::KeywordAlias),
        _ => false,
    }
}

/// Returns the source spelling of a token to treat as reserved.
fn reserved_identifier_literal(token: &Token) -> Option<String> {
    if let Some(literal) = token.kind.keyword_literal() {
        if is_contextual_keyword_literal(literal) {
            return None;
        }
        return Some(literal.to_string());
    }
    if matches!(
        token.kind,
        TokenKind::Identifier | TokenKind::UpperIdentifier
    ) {
        let literal = token.lexeme.as_deref()?;
        if is_contextual_keyword_literal(literal) {
            return None;
        }
        if is_reserved_keyword_literal(literal) {
            return Some(literal.to_string());
        }
    }
    None
}

/// Checks whether the keyword depends on context.
fn is_contextual_keyword_literal(literal: &str) -> bool {
    matches!(
        literal,
        "self" | "operation" | "pattern" | "test" | "expect" | "require" | "async" | "await"
    )
}

/// Checks whether the spelling is reserved.
fn is_reserved_keyword_literal(literal: &str) -> bool {
    matches!(
        literal,
        "module"
            | "use"
            | "as"
            | "pub"
            | "self"
            | "super"
            | "let"
            | "var"
            | "const"
            | "move"
            | "fn"
            | "type"
            | "struct"
            | "enum"
            | "alias"
            | "new"
            | "trait"
            | "impl"
            | "extern"
            | "async"
            | "await"
            | "yield"
            | "spawn"
            | "join"
            | "effect"
            | "operation"
            | "handler"
            | "pattern"
            | "if"
            | "then"
            | "else"
            | "match"
            | "when"
            | "with"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "return"
            | "defer"
            | "unsafe"
            | "asm"
            | "perform"
            | "do"
            | "handle"
            | "where"
            | "true"
            | "false"
            | "break"
            | "continue"
            | "rec"
    )
}

/// Detects invalid escapes in character literals.
pub(super) fn detect_invalid_char_literal_diagnostics(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    let mut diags = Vec::new();
    for token in tokens {
        if token.kind != TokenKind::CharLiteral {
            continue;
        }
        let Some(lexeme) = token.lexeme.as_deref() else {
            continue;
        };
        if let Some(issue) = validate_char_literal_lexeme(lexeme) {
            let diagnostic = build_invalid_char_escape(issue, token.span);
            diags.push(diagnostic);
        }
    }
    diags
}

/// Kind of problem in a character literal.
enum CharLiteralIssue {
    InvalidEscape,
    InvalidUnicodeEscape,
}

/// Validates escapes in a character literal.
fn validate_char_literal_lexeme(lexeme: &str) -> Option<CharLiteralIssue> {
    let mut inner = lexeme.strip_prefix('\'')?;
    inner = inner.strip_suffix('\'')?;
    let escaped = inner.strip_prefix('\\')?;
    if let Some(hex) = escaped
        .strip_prefix("u{")
        .and_then(|rest| rest.strip_suffix('}'))
    {
        return decode_unicode_escape(hex)
            .is_none()
            .then_some(CharLiteralIssue::InvalidUnicodeEscape);
    }
    if escaped.len() != 1 {
        return Some(CharLiteralIssue::InvalidEscape);
    }
    match escaped {
        "n" | "r" | "t" | "0" | "\\" | "'" | "\"" => None,
        _ => Some(CharLiteralIssue::InvalidEscape),
    }
}

pub(super) fn detect_invalid_string_unicode_escapes(tokens: &[Token]) -> Vec<FrontendDiagnostic> {
    let mut diagnostics = Vec::new();
    for token in tokens {
        if !matches!(
            token.literal,
            Some(LiteralMetadata::String {
                kind: StringKind::Normal
            })
        ) {
            continue;
        }
        let Some(body) = token
            .lexeme
            .as_deref()
            .and_then(|lexeme| lexeme.strip_prefix('"'))
            .and_then(|lexeme| lexeme.strip_suffix('"'))
        else {
            continue;
        };
        let mut chars = body.char_indices().peekable();
        while let Some((start, ch)) = chars.next() {
            if ch != '\\' || !matches!(chars.next(), Some((_, 'u'))) {
                continue;
            }
            let Some(&(opening, '{')) = chars.peek() else {
                continue;
            };
            chars.next();
            let closing = chars.find_map(|(index, ch)| (ch == '}').then_some(index));
            if closing
                .and_then(|end| decode_unicode_escape(&body[opening + 1..end]))
                .is_some()
            {
                continue;
            }
            let body_start = token.span.start + 1;
            let end = closing.map_or(body.len(), |index| index + 1);
            diagnostics.push(
                FrontendDiagnostic::new(
                    "文字列の Unicode エスケープは1〜6桁の16進数でスカラ値を指定してください。",
                )
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("parser.literal.string_unicode_escape_invalid")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(Span::new(
                    body_start + start as u32,
                    body_start + end as u32,
                )),
            );
        }
    }
    diagnostics
}

fn build_handle_missing_with(span: Span) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new(
        "`handle expr with handler` 構文で `with` キーワードが欠落しています。",
    )
    .with_severity(DiagnosticSeverity::Error)
    .with_domain(DiagnosticDomain::Parser)
    .with_code("effects.handler.missing_with")
    .with_recoverability(Recoverability::Recoverable)
    .with_span(span);
    diagnostic.add_note(DiagnosticNote::new(
        "effects.handler.fix",
        "`handle emit() with handler Console { ... }` の形式へ修正してください。",
    ));
    diagnostic
}
fn build_reserved_identifier(keyword: &str, span: Span) -> FrontendDiagnostic {
    let message = format!("予約語 `{keyword}` は識別子として使用できません。");
    let mut diagnostic = FrontendDiagnostic::new(message)
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code(CODE_RESERVED_KEYWORD)
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span);
    diagnostic.add_note(DiagnosticNote::new(
        "parser.ident.reserved_keyword.hint",
        "別の識別子名に変更してください。",
    ));
    diagnostic
}
fn build_invalid_char_escape(issue: CharLiteralIssue, span: Span) -> FrontendDiagnostic {
    let message = match issue {
        CharLiteralIssue::InvalidEscape => "文字リテラルのエスケープが不正です。",
        CharLiteralIssue::InvalidUnicodeEscape => "文字リテラルの Unicode エスケープが不正です。",
    };
    let mut diagnostic = FrontendDiagnostic::new(message)
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code(CODE_CHAR_ESCAPE_INVALID)
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span);
    diagnostic.add_note(DiagnosticNote::new(
        "parser.literal.char_escape_invalid.hint",
        "許可されたエスケープは \\n, \\r, \\t, \\\\, \\' , \\\" , \\0, \\u{...} です。",
    ));
    diagnostic
}
fn build_invalid_test_scope(span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new("test宣言はmodule top-levelでのみ使用できます")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("language.test.invalid_scope")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span)
}
fn build_static_chain(span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new(
                        "連続する `a::b::c` は使用できません。module pathは `.`、最後のstatic slotだけを `::` で選択してください。",
                    )
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_code("language.path.static_chain_requires_owner")
                    .with_recoverability(Recoverability::Fatal)
                    .with_span(span)
}
fn build_test_generics(span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new("generic test宣言はv1ではサポートされません")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("language.test.generics_unsupported")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span)
}

#[cfg(test)]
#[path = "token_diagnostics_tests.rs"]
mod tests;
