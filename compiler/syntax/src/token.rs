//! Token definitions for Reml source code.
//!
//! Defines the tokens and metadata the lexer produces.
//! The parser and diagnostics use these categories for symbols, keywords, and literals.

use crate::span::Span;
use serde::Serialize;

/// Radix of an integer literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum IntBase {
    /// A binary integer literal starting with `0b`.
    Binary,
    /// An octal integer literal starting with `0o`.
    Octal,
    /// A decimal integer literal.
    Decimal,
    /// A hexadecimal integer literal starting with `0x`.
    Hexadecimal,
}

/// Kind of string literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum StringKind {
    /// A double-quoted string that interprets C-style escape sequences.
    Normal,
    /// A raw string written as `r"..."`.
    Raw,
    /// A multiline string enclosed in triple double quotes.
    Multiline,
}

/// Additional information about a literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum LiteralMetadata {
    /// The radix of an integer literal.
    Int { base: IntBase },
    /// A floating-point literal.
    Float,
    /// A character literal.
    Char,
    /// The kind of string literal.
    String { kind: StringKind },
}

/// Kind of token produced by the lexer.
///
/// Follows sections A.3 and A.4 of specification 1-1.
/// Includes auxiliary tokens such as comments and whitespace for use by the parser.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum TokenKind {
    /// A lowercase identifier.
    Identifier,
    /// An uppercase identifier.
    UpperIdentifier,
    /// An integer literal.
    IntLiteral,
    /// A floating-point literal.
    FloatLiteral,
    /// A character literal.
    CharLiteral,
    /// A string literal.
    StringLiteral,

    /// The `module` keyword.
    KeywordModule,
    /// The `use` keyword.
    KeywordUse,
    /// The `as` keyword.
    KeywordAs,
    /// The `pub` keyword.
    KeywordPub,
    /// The `self` keyword.
    KeywordSelf,
    /// The `super` keyword.
    KeywordSuper,
    /// The `let` keyword.
    KeywordLet,
    /// The `var` keyword.
    KeywordVar,
    /// The `const` keyword.
    KeywordConst,
    /// The `comptime` keyword.
    KeywordComptime,
    /// The `move` keyword.
    KeywordMove,
    /// The `fn` keyword.
    KeywordFn,
    /// The `test` keyword.
    KeywordTest,
    /// The `expect` keyword.
    KeywordExpect,
    /// The `require` keyword.
    KeywordRequire,
    /// The `type` keyword.
    KeywordType,
    /// The `struct` keyword.
    KeywordStruct,
    /// The `enum` keyword.
    KeywordEnum,
    /// The `alias` keyword.
    KeywordAlias,
    /// The `new` keyword.
    KeywordNew,
    /// The `trait` keyword.
    KeywordTrait,
    /// The `impl` keyword.
    KeywordImpl,
    /// The `extern` keyword.
    KeywordExtern,
    /// The `async` keyword.
    KeywordAsync,
    /// The `await` keyword.
    KeywordAwait,
    KeywordTry,
    /// The `yield` keyword.
    KeywordYield,
    /// The `spawn` keyword.
    KeywordSpawn,
    /// `scope` where it starts a scope expression. The lexer emits an identifier.
    KeywordScope,
    /// `race` where it starts a race expression. The lexer emits an identifier.
    KeywordRace,
    /// The `join` keyword.
    KeywordJoin,
    /// The `effect` keyword.
    KeywordEffect,
    /// The `operation` keyword.
    KeywordOperation,
    /// The `handler` keyword.
    KeywordHandler,
    /// The `pattern` keyword.
    KeywordPattern,
    /// The `if` keyword.
    KeywordIf,
    /// The `then` keyword.
    KeywordThen,
    /// The `else` keyword.
    KeywordElse,
    /// The `match` keyword.
    KeywordMatch,
    /// The `when` keyword.
    KeywordWhen,
    /// The `with` keyword.
    KeywordWith,
    /// The `for` keyword.
    KeywordFor,
    /// The `in` keyword.
    KeywordIn,
    /// The `while` keyword.
    KeywordWhile,
    /// The `loop` keyword.
    KeywordLoop,
    /// The `return` keyword.
    KeywordReturn,
    /// The `defer` keyword.
    KeywordDefer,
    /// The `unsafe` keyword.
    KeywordUnsafe,
    /// The `asm` keyword.
    KeywordAsm,
    /// The `perform` keyword.
    KeywordPerform,
    /// The `do` keyword.
    KeywordDo,
    /// The `handle` keyword.
    KeywordHandle,
    /// The `where` keyword.
    KeywordWhere,
    /// The `true` keyword.
    KeywordTrue,
    /// The `false` keyword.
    KeywordFalse,
    /// The `break` keyword.
    KeywordBreak,
    /// The `continue` keyword.
    KeywordContinue,
    /// The `rec` keyword.
    KeywordRec,
    /// The `:prefix` fixity specifier.
    FixityPrefix,
    /// The `:postfix` fixity specifier.
    FixityPostfix,
    /// The `:infix_left` fixity specifier.
    FixityInfixLeft,
    /// The `:infix_right` fixity specifier.
    FixityInfixRight,
    /// The `:infix_nonassoc` fixity specifier.
    FixityInfixNonassoc,
    /// The `:ternary` fixity specifier.
    FixityTernary,

    /// The forward pipe operator `|>`.
    PipeForward,
    /// The backward pipe operator.
    PipeBackward,
    /// The `.` symbol.
    Dot,
    /// The `,` symbol.
    Comma,
    /// The `;` symbol.
    Semicolon,
    /// The `:` symbol.
    Colon,
    /// The single `::` token. Its two colons must be adjacent.
    ColonColon,
    /// The `@` symbol.
    At,
    /// The `|` symbol.
    Bar,
    /// The `&` symbol.
    Ampersand,
    /// The `=` symbol.
    Assign,
    /// 演算子と `=` を続けて書いた複合代入記号。
    CompoundAssign(&'static str),
    /// The `:=` symbol.
    ColonAssign,
    /// The `->` symbol.
    Arrow,
    /// The `=>` symbol.
    DoubleArrow,
    /// The `(` symbol.
    LParen,
    /// The `)` symbol.
    RParen,
    /// The `[` symbol.
    LBracket,
    /// The `]` symbol.
    RBracket,
    /// The `{` symbol.
    LBrace,
    /// The `}` symbol.
    RBrace,
    /// The `+` symbol.
    Plus,
    /// The `-` symbol.
    Minus,
    /// The `*` symbol.
    Star,
    /// The `**` symbol.
    Power,
    /// The `~` symbol.
    Tilde,
    /// The `/` symbol.
    Slash,
    /// The `%` symbol.
    Percent,
    /// The `^` symbol.
    Caret,
    /// The `==` symbol.
    EqEq,
    /// The `!=` symbol.
    NotEqual,
    /// The `<` symbol.
    Lt,
    /// The `<=` symbol.
    Le,
    /// The `>` symbol.
    Gt,
    /// The `>=` symbol.
    Ge,
    /// The `&&` symbol.
    LogicalAnd,
    /// The `||` symbol.
    LogicalOr,
    /// The `!` symbol.
    Not,
    /// The `?` symbol.
    Question,
    /// The `...` symbol.
    Ellipsis,
    /// The `..` symbol.
    DotDot,
    /// The `_` symbol.
    Underscore,

    /// A comment token.
    Comment,
    /// A whitespace token.
    Whitespace,
    /// A sentinel token marking the end of the source.
    EndOfFile,
    /// An unrecognized token that allows diagnostic recovery.
    Unknown,
}

impl TokenKind {
    /// Returns the spelling of a keyword or fixity specifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::token::TokenKind;
    ///
    /// assert_eq!(TokenKind::KeywordLet.keyword_literal(), Some("let"));
    /// assert_eq!(TokenKind::Identifier.keyword_literal(), None);
    /// ```
    pub fn keyword_literal(&self) -> Option<&'static str> {
        use TokenKind::*;
        let keyword = match self {
            KeywordModule => "module",
            KeywordUse => "use",
            KeywordAs => "as",
            KeywordPub => "pub",
            KeywordSelf => "self",
            KeywordSuper => "super",
            KeywordLet => "let",
            KeywordVar => "var",
            KeywordConst => "const",
            KeywordComptime => "comptime",
            KeywordMove => "move",
            KeywordFn => "fn",
            KeywordTest => "test",
            KeywordExpect => "expect",
            KeywordRequire => "require",
            KeywordType => "type",
            KeywordStruct => "struct",
            KeywordEnum => "enum",
            KeywordAlias => "alias",
            KeywordNew => "new",
            KeywordTrait => "trait",
            KeywordImpl => "impl",
            KeywordExtern => "extern",
            KeywordAsync => "async",
            KeywordAwait => "await",
            KeywordTry => "try",
            KeywordYield => "yield",
            KeywordSpawn => "spawn",
            KeywordScope => "scope",
            KeywordRace => "race",
            KeywordJoin => "join",
            KeywordEffect => "effect",
            KeywordOperation => "operation",
            KeywordHandler => "handler",
            KeywordPattern => "pattern",
            KeywordIf => "if",
            KeywordThen => "then",
            KeywordElse => "else",
            KeywordMatch => "match",
            KeywordWhen => "when",
            KeywordWith => "with",
            KeywordFor => "for",
            KeywordIn => "in",
            KeywordWhile => "while",
            KeywordLoop => "loop",
            KeywordReturn => "return",
            KeywordDefer => "defer",
            KeywordUnsafe => "unsafe",
            KeywordAsm => "asm",
            KeywordPerform => "perform",
            KeywordDo => "do",
            KeywordHandle => "handle",
            KeywordWhere => "where",
            KeywordTrue => "true",
            KeywordFalse => "false",
            KeywordBreak => "break",
            KeywordContinue => "continue",
            KeywordRec => "rec",
            FixityPrefix => ":prefix",
            FixityPostfix => ":postfix",
            FixityInfixLeft => ":infix_left",
            FixityInfixRight => ":infix_right",
            FixityInfixNonassoc => ":infix_nonassoc",
            FixityTernary => ":ternary",
            _ => return None,
        };
        Some(keyword)
    }
}

/// A token kind, source span, and associated metadata.
///
/// The token records its position in the source and can retain the original lexeme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Token {
    /// The token kind.
    pub kind: TokenKind,
    /// Position in the source.
    pub span: Span,
    /// The original lexeme, if retained.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lexeme: Option<String>,
    /// Metadata about the literal, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub literal: Option<LiteralMetadata>,
}

impl Token {
    /// Creates a token with no lexeme or literal metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    /// use reml_syntax::token::{Token, TokenKind};
    ///
    /// let span = Span::new(0, 3);
    /// let token = Token::new(TokenKind::Identifier, span);
    /// assert_eq!(token.lexeme, None);
    /// ```
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self {
            kind,
            span,
            lexeme: None,
            literal: None,
        }
    }

    /// Creates a token that retains the given source lexeme.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    /// use reml_syntax::token::{Token, TokenKind};
    ///
    /// let span = Span::new(0, 3);
    /// let token = Token::with_lexeme(TokenKind::Identifier, span, "foo");
    /// assert_eq!(token.lexeme.as_deref(), Some("foo"));
    /// ```
    pub fn with_lexeme(kind: TokenKind, span: Span, lexeme: impl Into<String>) -> Self {
        Self {
            kind,
            span,
            lexeme: Some(lexeme.into()),
            literal: None,
        }
    }

    /// Creates a token with its lexeme and literal metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    /// use reml_syntax::token::{IntBase, LiteralMetadata, Token, TokenKind};
    ///
    /// let span = Span::new(0, 2);
    /// let token = Token::with_literal(
    ///     TokenKind::IntLiteral,
    ///     span,
    ///     "42",
    ///     LiteralMetadata::Int { base: IntBase::Decimal },
    /// );
    /// assert!(matches!(token.literal, Some(LiteralMetadata::Int { .. })));
    /// ```
    pub fn with_literal(
        kind: TokenKind,
        span: Span,
        lexeme: impl Into<String>,
        literal: LiteralMetadata,
    ) -> Self {
        Self {
            kind,
            span,
            lexeme: Some(lexeme.into()),
            literal: Some(literal),
        }
    }
}
