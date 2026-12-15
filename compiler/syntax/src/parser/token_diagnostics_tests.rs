use super::*;
use crate::parser::api::ParseError;
use crate::unicode::UnicodeDetail;
use reml_text_core::UnicodeError;
mod original {
    use super::*;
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
                        let mut diagnostic = FrontendDiagnostic::new(
                            "`handle expr with handler` 構文で `with` キーワードが欠落しています。",
                        )
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_code("effects.handler.missing_with")
                        .with_recoverability(Recoverability::Recoverable)
                        .with_span(token.span);
                        diagnostic.add_note(DiagnosticNote::new(
                        "effects.handler.fix",
                        "`handle emit() with handler Console { ... }` の形式へ修正してください。",
                    ));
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

    /// Detects reserved words used as identifiers.
    pub(super) fn detect_reserved_identifier_diagnostics(
        tokens: &[Token],
    ) -> Vec<FrontendDiagnostic> {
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
            let message = format!("予約語 `{keyword}` は識別子として使用できません。");
            let code = match keyword.as_str() {
                "test" => "language.keyword.reserved_test",
                "expect" => "language.keyword.reserved_expect",
                "require" => "language.keyword.reserved_require",
                _ => CODE_RESERVED_KEYWORD,
            };
            let mut diagnostic = FrontendDiagnostic::new(message)
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code(code)
                .with_recoverability(Recoverability::Recoverable)
                .with_span(next.span);
            diagnostic.add_note(DiagnosticNote::new(
                "parser.ident.reserved_keyword.hint",
                "別の識別子名に変更してください。",
            ));
            diags.push(diagnostic);
        }
        diags
    }

    /// Reports tests nested in functions, tests, or blocks with a separate stable diagnostic code.
    pub(super) fn detect_invalid_test_scope_diagnostics(
        tokens: &[Token],
    ) -> Vec<FrontendDiagnostic> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum BraceOwner {
            Module,
            Function,
            Test,
            Other,
        }

        let mut owners = Vec::new();
        let mut pending = None;
        let mut diagnostics = Vec::new();
        let mut previous_kind = None;
        for token in tokens {
            match token.kind {
                TokenKind::KeywordModule => pending = Some(BraceOwner::Module),
                TokenKind::KeywordFn => pending = Some(BraceOwner::Function),
                TokenKind::KeywordTest => {
                    // `test` is reserved in declaration position. Existing public API names such as
                    // `Testing.test(...)` can still use it as a qualified segment.
                    if matches!(
                        previous_kind,
                        Some(TokenKind::Dot | TokenKind::Colon | TokenKind::ColonColon)
                    ) {
                        previous_kind = Some(token.kind);
                        continue;
                    }
                    if matches!(
                        owners.last(),
                        Some(BraceOwner::Function | BraceOwner::Test | BraceOwner::Other)
                    ) {
                        diagnostics.push(
                            FrontendDiagnostic::new("test宣言はmodule top-levelでのみ使用できます")
                                .with_severity(DiagnosticSeverity::Error)
                                .with_domain(DiagnosticDomain::Parser)
                                .with_code("language.test.invalid_scope")
                                .with_recoverability(Recoverability::Recoverable)
                                .with_span(token.span),
                        );
                    }
                    pending = Some(BraceOwner::Test);
                }
                TokenKind::LBrace => owners.push(pending.take().unwrap_or(BraceOwner::Other)),
                TokenKind::RBrace => {
                    owners.pop();
                    pending = None;
                }
                TokenKind::Semicolon => pending = None,
                _ => {}
            }
            previous_kind = Some(token.kind);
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
                .then(|| {
                    FrontendDiagnostic::new(
                        "連続する `a::b::c` は使用できません。module pathは `.`、最後のstatic slotだけを `::` で選択してください。",
                    )
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_code("language.path.static_chain_requires_owner")
                    .with_recoverability(Recoverability::Fatal)
                    .with_span(second_separator.span)
                })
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
                | TokenKind::KeywordActor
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
                let [keyword, identifier, angle] = window else {
                    return None;
                };
                (keyword.kind == TokenKind::KeywordTest
                    && identifier.kind == TokenKind::Identifier
                    && angle.kind == TokenKind::Lt)
                    .then(|| {
                        FrontendDiagnostic::new("generic test宣言はv1ではサポートされません")
                            .with_severity(DiagnosticSeverity::Error)
                            .with_domain(DiagnosticDomain::Parser)
                            .with_code("language.test.generics_unsupported")
                            .with_recoverability(Recoverability::Recoverable)
                            .with_span(angle.span)
                    })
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
        matches!(literal, "mut" | "self" | "operation" | "pattern")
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
                | "mut"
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
                | "actor"
                | "spec"
                | "macro"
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
    pub(super) fn detect_invalid_char_literal_diagnostics(
        tokens: &[Token],
    ) -> Vec<FrontendDiagnostic> {
        let mut diags = Vec::new();
        for token in tokens {
            if token.kind != TokenKind::CharLiteral {
                continue;
            }
            let Some(lexeme) = token.lexeme.as_deref() else {
                continue;
            };
            if let Some(issue) = validate_char_literal_lexeme(lexeme) {
                let message = match issue {
                    CharLiteralIssue::InvalidEscape => "文字リテラルのエスケープが不正です。",
                    CharLiteralIssue::InvalidUnicodeEscape => {
                        "文字リテラルの Unicode エスケープが不正です。"
                    }
                };
                let mut diagnostic = FrontendDiagnostic::new(message)
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_code(CODE_CHAR_ESCAPE_INVALID)
                    .with_recoverability(Recoverability::Recoverable)
                    .with_span(token.span);
                diagnostic.add_note(DiagnosticNote::new(
                    "parser.literal.char_escape_invalid.hint",
                    "許可されたエスケープは \\n, \\r, \\t, \\\\, \\' , \\\" , \\0, \\u{...} です。",
                ));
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
            if hex.is_empty() || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
                return Some(CharLiteralIssue::InvalidUnicodeEscape);
            }
            let value = u32::from_str_radix(hex, 16).ok()?;
            if char::from_u32(value).is_none() {
                return Some(CharLiteralIssue::InvalidUnicodeEscape);
            }
            return None;
        }
        if escaped.len() != 1 {
            return Some(CharLiteralIssue::InvalidEscape);
        }
        match escaped {
            "n" | "r" | "t" | "0" | "\\" | "'" | "\"" => None,
            _ => Some(CharLiteralIssue::InvalidEscape),
        }
    }
    pub(super) fn unicode_error_to_parse_error(
        span: Span,
        unicode_error: &UnicodeError,
        phase: &str,
    ) -> ParseError {
        let mut error = ParseError::new(span, Vec::new());
        error.notes.push(unicode_error.message().to_string());
        error
            .context
            .push(format!("unicode.{:?}", unicode_error.kind()).to_lowercase());
        error.unicode =
            Some(UnicodeDetail::from_error(unicode_error).with_phase(phase.to_string()));
        error
    }
}

type Detector = fn(&[Token]) -> Vec<FrontendDiagnostic>;
fn compare_all(tokens: &[Token]) {
    let before_ast = serde_json::to_value(tokens).unwrap();
    let old: [Detector; 3] = [
        original::detect_handle_missing_with_tokens,
        original::detect_chained_static_selection_diagnostics,
        original::detect_invalid_char_literal_diagnostics,
    ];
    let new: [Detector; 3] = [
        detect_handle_missing_with_tokens,
        detect_chained_static_selection_diagnostics,
        detect_invalid_char_literal_diagnostics,
    ];
    for (before, after) in old.into_iter().zip(new) {
        let before = before(tokens);
        let after = after(tokens);
        assert_eq!(format!("{before:?}"), format!("{after:?}"), "{tokens:?}");
    }
    assert_eq!(before_ast, serde_json::to_value(tokens).unwrap());
}
fn tokens(kinds: &[TokenKind]) -> Vec<Token> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| Token::new(*kind, Span::new((i * 3) as u32, (i * 3 + 2) as u32)))
        .collect()
}
#[test]
fn scope_and_handle_state_keep_short_circuit_previous_kind_and_reset_order() {
    for owner in [
        TokenKind::KeywordModule,
        TokenKind::KeywordFn,
        TokenKind::KeywordTest,
        TokenKind::Identifier,
    ] {
        for prior in [
            TokenKind::Dot,
            TokenKind::Colon,
            TokenKind::ColonColon,
            TokenKind::Identifier,
        ] {
            for reset in [
                TokenKind::Semicolon,
                TokenKind::RBrace,
                TokenKind::KeywordWith,
                TokenKind::Identifier,
            ] {
                let input = tokens(&[
                    TokenKind::RBrace,
                    owner,
                    TokenKind::LBrace,
                    prior,
                    TokenKind::KeywordTest,
                    TokenKind::LBrace,
                    TokenKind::KeywordTest,
                    reset,
                    TokenKind::KeywordTest,
                    TokenKind::RBrace,
                    TokenKind::KeywordHandle,
                    reset,
                    TokenKind::KeywordHandler,
                ]);
                compare_all(&input);
            }
        }
    }
    let input = tokens(&[
        TokenKind::KeywordFn,
        TokenKind::LBrace,
        TokenKind::KeywordTest,
        TokenKind::KeywordRequire,
        TokenKind::LBrace,
    ]);
    assert_eq!(detect_invalid_test_scope_diagnostics(&input).len(), 1);
    let input = tokens(&[
        TokenKind::KeywordFn,
        TokenKind::LBrace,
        TokenKind::KeywordTest,
        TokenKind::Colon,
        TokenKind::IntLiteral,
    ]);
    assert!(detect_invalid_test_scope_diagnostics(&input).is_empty());
    let mut input = tokens(&[
        TokenKind::KeywordHandle,
        TokenKind::KeywordHandler,
        TokenKind::KeywordHandle,
        TokenKind::KeywordHandler,
        TokenKind::KeywordHandler,
    ]);
    input[3].span = input[1].span;
    compare_all(&input);
    assert_eq!(detect_handle_missing_with_tokens(&input).len(), 1);
    compare_all(&[]);
}
#[test]
fn reserved_keyword_matrix_keeps_contextual_exceptions_decl_heads_and_lexeme_fallback() {
    let kinds = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::CharLiteral,
        TokenKind::StringLiteral,
        TokenKind::KeywordModule,
        TokenKind::KeywordUse,
        TokenKind::KeywordAs,
        TokenKind::KeywordPub,
        TokenKind::KeywordSelf,
        TokenKind::KeywordSuper,
        TokenKind::KeywordLet,
        TokenKind::KeywordVar,
        TokenKind::KeywordConst,
        TokenKind::KeywordMut,
        TokenKind::KeywordMove,
        TokenKind::KeywordFn,
        TokenKind::KeywordTest,
        TokenKind::KeywordExpect,
        TokenKind::KeywordRequire,
        TokenKind::KeywordType,
        TokenKind::KeywordStruct,
        TokenKind::KeywordEnum,
        TokenKind::KeywordAlias,
        TokenKind::KeywordNew,
        TokenKind::KeywordTrait,
        TokenKind::KeywordImpl,
        TokenKind::KeywordExtern,
        TokenKind::KeywordAsync,
        TokenKind::KeywordAwait,
        TokenKind::KeywordYield,
        TokenKind::KeywordSpawn,
        TokenKind::KeywordJoin,
        TokenKind::KeywordEffect,
        TokenKind::KeywordOperation,
        TokenKind::KeywordHandler,
        TokenKind::KeywordPattern,
        TokenKind::KeywordActor,
        TokenKind::KeywordSpec,
        TokenKind::KeywordMacro,
        TokenKind::KeywordIf,
        TokenKind::KeywordThen,
        TokenKind::KeywordElse,
        TokenKind::KeywordMatch,
        TokenKind::KeywordWhen,
        TokenKind::KeywordWith,
        TokenKind::KeywordFor,
        TokenKind::KeywordIn,
        TokenKind::KeywordWhile,
        TokenKind::KeywordLoop,
        TokenKind::KeywordReturn,
        TokenKind::KeywordDefer,
        TokenKind::KeywordUnsafe,
        TokenKind::KeywordPerform,
        TokenKind::KeywordDo,
        TokenKind::KeywordHandle,
        TokenKind::KeywordWhere,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::KeywordBreak,
        TokenKind::KeywordContinue,
        TokenKind::KeywordRec,
        TokenKind::FixityPrefix,
        TokenKind::FixityPostfix,
        TokenKind::FixityInfixLeft,
        TokenKind::FixityInfixRight,
        TokenKind::FixityInfixNonassoc,
        TokenKind::FixityTernary,
        TokenKind::PipeForward,
        TokenKind::PipeBackward,
        TokenKind::Dot,
        TokenKind::Comma,
        TokenKind::Semicolon,
        TokenKind::Colon,
        TokenKind::ColonColon,
        TokenKind::At,
        TokenKind::Bar,
        TokenKind::Ampersand,
        TokenKind::Assign,
        TokenKind::ColonAssign,
        TokenKind::Arrow,
        TokenKind::DoubleArrow,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::LBracket,
        TokenKind::RBracket,
        TokenKind::LBrace,
        TokenKind::RBrace,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Percent,
        TokenKind::Caret,
        TokenKind::EqEq,
        TokenKind::NotEqual,
        TokenKind::Lt,
        TokenKind::Le,
        TokenKind::Gt,
        TokenKind::Ge,
        TokenKind::LogicalAnd,
        TokenKind::LogicalOr,
        TokenKind::Not,
        TokenKind::Question,
        TokenKind::Ellipsis,
        TokenKind::DotDot,
        TokenKind::Underscore,
        TokenKind::Comment,
        TokenKind::Whitespace,
        TokenKind::EndOfFile,
        TokenKind::Unknown,
    ];
    for head in [
        TokenKind::KeywordLet,
        TokenKind::KeywordVar,
        TokenKind::KeywordConst,
        TokenKind::KeywordFn,
        TokenKind::KeywordType,
        TokenKind::KeywordTrait,
        TokenKind::KeywordImpl,
        TokenKind::KeywordExtern,
        TokenKind::KeywordEffect,
        TokenKind::KeywordHandler,
        TokenKind::KeywordPattern,
        TokenKind::Identifier,
    ] {
        for kind in kinds {
            for lexeme in [
                None,
                Some("test"),
                Some("expect"),
                Some("require"),
                Some("mut"),
                Some("operation"),
                Some("pattern"),
                Some("self"),
                Some("fn"),
                Some("名🦀"),
            ] {
                let mut input = tokens(&[head, kind]);
                input[1].lexeme = lexeme.map(str::to_string);
                let before = original::detect_reserved_identifier_diagnostics(&input);
                let after = detect_reserved_identifier_diagnostics(&input);
                if matches!(
                    kind.keyword_literal().or(lexeme),
                    Some("test" | "expect" | "require")
                ) {
                    assert!(after.is_empty());
                } else {
                    assert_eq!(format!("{before:?}"), format!("{after:?}"));
                }
            }
        }
    }
}
#[test]
fn static_and_generic_windows_keep_owner_boundary_angle_priority_and_full_diagnostics() {
    let kinds = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::CharLiteral,
        TokenKind::StringLiteral,
        TokenKind::KeywordModule,
        TokenKind::KeywordUse,
        TokenKind::KeywordAs,
        TokenKind::KeywordPub,
        TokenKind::KeywordSelf,
        TokenKind::KeywordSuper,
        TokenKind::KeywordLet,
        TokenKind::KeywordVar,
        TokenKind::KeywordConst,
        TokenKind::KeywordMut,
        TokenKind::KeywordMove,
        TokenKind::KeywordFn,
        TokenKind::KeywordTest,
        TokenKind::KeywordExpect,
        TokenKind::KeywordRequire,
        TokenKind::KeywordType,
        TokenKind::KeywordStruct,
        TokenKind::KeywordEnum,
        TokenKind::KeywordAlias,
        TokenKind::KeywordNew,
        TokenKind::KeywordTrait,
        TokenKind::KeywordImpl,
        TokenKind::KeywordExtern,
        TokenKind::KeywordAsync,
        TokenKind::KeywordAwait,
        TokenKind::KeywordYield,
        TokenKind::KeywordSpawn,
        TokenKind::KeywordJoin,
        TokenKind::KeywordEffect,
        TokenKind::KeywordOperation,
        TokenKind::KeywordHandler,
        TokenKind::KeywordPattern,
        TokenKind::KeywordActor,
        TokenKind::KeywordSpec,
        TokenKind::KeywordMacro,
        TokenKind::KeywordIf,
        TokenKind::KeywordThen,
        TokenKind::KeywordElse,
        TokenKind::KeywordMatch,
        TokenKind::KeywordWhen,
        TokenKind::KeywordWith,
        TokenKind::KeywordFor,
        TokenKind::KeywordIn,
        TokenKind::KeywordWhile,
        TokenKind::KeywordLoop,
        TokenKind::KeywordReturn,
        TokenKind::KeywordDefer,
        TokenKind::KeywordUnsafe,
        TokenKind::KeywordPerform,
        TokenKind::KeywordDo,
        TokenKind::KeywordHandle,
        TokenKind::KeywordWhere,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::KeywordBreak,
        TokenKind::KeywordContinue,
        TokenKind::KeywordRec,
        TokenKind::FixityPrefix,
        TokenKind::FixityPostfix,
        TokenKind::FixityInfixLeft,
        TokenKind::FixityInfixRight,
        TokenKind::FixityInfixNonassoc,
        TokenKind::FixityTernary,
        TokenKind::PipeForward,
        TokenKind::PipeBackward,
        TokenKind::Dot,
        TokenKind::Comma,
        TokenKind::Semicolon,
        TokenKind::Colon,
        TokenKind::ColonColon,
        TokenKind::At,
        TokenKind::Bar,
        TokenKind::Ampersand,
        TokenKind::Assign,
        TokenKind::ColonAssign,
        TokenKind::Arrow,
        TokenKind::DoubleArrow,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::LBracket,
        TokenKind::RBracket,
        TokenKind::LBrace,
        TokenKind::RBrace,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Percent,
        TokenKind::Caret,
        TokenKind::EqEq,
        TokenKind::NotEqual,
        TokenKind::Lt,
        TokenKind::Le,
        TokenKind::Gt,
        TokenKind::Ge,
        TokenKind::LogicalAnd,
        TokenKind::LogicalOr,
        TokenKind::Not,
        TokenKind::Question,
        TokenKind::Ellipsis,
        TokenKind::DotDot,
        TokenKind::Underscore,
        TokenKind::Comment,
        TokenKind::Whitespace,
        TokenKind::EndOfFile,
        TokenKind::Unknown,
    ];
    for owner in [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::RParen,
        TokenKind::RBracket,
        TokenKind::Gt,
        TokenKind::LParen,
        TokenKind::KeywordLet,
    ] {
        for item in kinds {
            for separator in [TokenKind::ColonColon, TokenKind::Dot, TokenKind::Colon] {
                compare_all(&tokens(&[
                    owner,
                    TokenKind::ColonColon,
                    item,
                    separator,
                    TokenKind::Identifier,
                ]));
            }
        }
    }
    for keyword in kinds {
        for identifier in [
            TokenKind::Identifier,
            TokenKind::UpperIdentifier,
            TokenKind::KeywordTest,
        ] {
            for angle in [TokenKind::Lt, TokenKind::Gt, TokenKind::LParen] {
                compare_all(&tokens(&[keyword, identifier, angle]));
            }
        }
    }
}
#[test]
fn char_lexemes_keep_unicode_escape_priority_skips_notes_and_input_metadata() {
    use crate::token::{IntBase, LiteralMetadata};
    for kind in [
        TokenKind::CharLiteral,
        TokenKind::StringLiteral,
        TokenKind::Identifier,
    ] {
        for lexeme in [
            None,
            Some(""),
            Some("a"),
            Some("'a'"),
            Some("'🦀'"),
            Some("'\\n'"),
            Some("'\\q'"),
            Some("'\\u{}'"),
            Some("'\\u{xyz}'"),
            Some("'\\u{D800}'"),
            Some("'\\u{110000}'"),
            Some("'\\u{10ffff}'"),
            Some("'\\'"),
            Some("'\\nn'"),
            Some("'\\u{61}'"),
            Some("'\\0'"),
        ] {
            let mut input = tokens(&[kind]);
            input[0].lexeme = lexeme.map(str::to_string);
            input[0].literal = Some(LiteralMetadata::Int {
                base: IntBase::Hexadecimal,
            });
            compare_all(&input);
        }
    }
}

#[test]
fn unicode_escapes_reject_excess_digits_before_numeric_decoding() {
    use crate::token::{LiteralMetadata, StringKind};
    for digits in ["0000041", "FFFFFFFFFFFFFFFF", "110000", "D800"] {
        let character = format!("'\\u{{{digits}}}'");
        let mut input = tokens(&[TokenKind::CharLiteral]);
        input[0].lexeme = Some(character);
        assert_eq!(detect_invalid_char_literal_diagnostics(&input).len(), 1);

        input[0].kind = TokenKind::StringLiteral;
        input[0].lexeme = Some(format!("\"x\\u{{{digits}}}\""));
        input[0].literal = Some(LiteralMetadata::String {
            kind: StringKind::Normal,
        });
        assert_eq!(detect_invalid_string_unicode_escapes(&input).len(), 1);

        input[0].literal = Some(LiteralMetadata::String {
            kind: StringKind::Raw,
        });
        assert!(detect_invalid_string_unicode_escapes(&input).is_empty());
    }
}

#[test]
fn public_unicode_bridge_keeps_every_parse_error_field_and_phase_projection() {
    use crate::parser::unicode_error_to_parse_error;
    for offset in [0, 1, usize::MAX] {
        let unicode = UnicodeError::invalid_utf8(offset).with_phase("元phase");
        let before_unicode = format!("{unicode:?}");
        for phase in ["", "lex", "解析🦀"] {
            for span in [
                Span::new(0, 0),
                Span::new(3, 9),
                Span::new(u32::MAX, u32::MAX),
            ] {
                let before = original::unicode_error_to_parse_error(span, &unicode, phase);
                let after = unicode_error_to_parse_error(span, &unicode, phase);
                assert_eq!(format!("{before:?}"), format!("{after:?}"));
                assert_eq!(after.at, span);
                assert_eq!(after.notes, vec![unicode.message().to_string()]);
                assert!(
                    after.expected.is_empty() && after.span_trace.is_empty() && !after.committed
                );
                assert_eq!(after.context.len(), 1);
                assert!(after.unicode.is_some());
                assert_eq!(before_unicode, format!("{unicode:?}"));
            }
        }
    }
}
