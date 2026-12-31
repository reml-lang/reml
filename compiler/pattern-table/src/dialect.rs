//! Parses the regular expression syntax of Reml.
//!
//! The syntax is that of the Rust `regex` crate, except that `\d`, `\s`, `\w`, and `\b` are ASCII-only.
//! The patterns of `match` and `std.text.regex` share it.

use regex_syntax::ast::{self, AssertionKind, Ast, ClassPerlKind, ClassSet, ClassSetItem};
use regex_syntax::hir::{translate::TranslatorBuilder, Hir};
use std::fmt;

/// The unit that a pattern consumes.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Unit {
    /// Unicode scalar values of a `string`.
    Scalar,
    /// Single bytes of a `bytes` value.
    Byte,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Syntax,
    /// Backreferences and look-around, which need more than linear time.
    Unsupported,
    TooLarge,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    /// Byte range within the pattern, when the parser knows it.
    pub range: Option<(usize, usize)>,
    pub detail: String,
}

impl Error {
    pub fn too_large(detail: impl fmt::Display) -> Self {
        Self {
            kind: ErrorKind::TooLarge,
            range: None,
            detail: detail.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for Error {}

/// Returns the syntax tree of a pattern that may match anywhere in the input.
pub fn parse(pattern: &str, unit: Unit) -> Result<Hir, Error> {
    let mut syntax = ast::parse::Parser::new()
        .parse(pattern)
        .map_err(syntax_error)?;
    let scalar = unit == Unit::Scalar;
    if scalar {
        limit_shorthands_to_ascii(&mut syntax);
    }
    TranslatorBuilder::new()
        .unicode(scalar)
        .utf8(scalar)
        .build()
        .translate(pattern, &syntax)
        .map_err(|error| Error {
            kind: ErrorKind::Syntax,
            range: Some(range(error.span())),
            detail: error.kind().to_string(),
        })
}

fn syntax_error(error: ast::Error) -> Error {
    let kind = match error.kind() {
        ast::ErrorKind::UnsupportedBackreference | ast::ErrorKind::UnsupportedLookAround => {
            ErrorKind::Unsupported
        }
        _ => ErrorKind::Syntax,
    };
    Error {
        kind,
        range: Some(range(error.span())),
        detail: error.kind().to_string(),
    }
}

fn range(span: &ast::Span) -> (usize, usize) {
    (span.start.offset, span.end.offset)
}

fn limit_shorthands_to_ascii(node: &mut Ast) {
    match node {
        Ast::ClassPerl(class) => *node = ascii_class(&class.kind, class.negated),
        Ast::Assertion(assertion) => {
            if let Some(ascii) = ascii_boundary(&assertion.kind) {
                *node = fragment(ascii);
            }
        }
        Ast::ClassBracketed(class) => limit_set(&mut class.kind),
        Ast::Repetition(repetition) => limit_shorthands_to_ascii(&mut repetition.ast),
        Ast::Group(group) => limit_shorthands_to_ascii(&mut group.ast),
        Ast::Alternation(alternation) => alternation
            .asts
            .iter_mut()
            .for_each(limit_shorthands_to_ascii),
        Ast::Concat(concat) => concat.asts.iter_mut().for_each(limit_shorthands_to_ascii),
        Ast::Empty(_) | Ast::Flags(_) | Ast::Literal(_) | Ast::Dot(_) | Ast::ClassUnicode(_) => {}
    }
}

fn limit_set(set: &mut ClassSet) {
    match set {
        ClassSet::Item(item) => limit_item(item),
        ClassSet::BinaryOp(operation) => {
            limit_set(&mut operation.lhs);
            limit_set(&mut operation.rhs);
        }
    }
}

fn limit_item(item: &mut ClassSetItem) {
    match item {
        ClassSetItem::Perl(class) => {
            let Ast::ClassBracketed(ref ascii) = ascii_class(&class.kind, class.negated) else {
                unreachable!("an ASCII class is a bracketed class")
            };
            *item = ClassSetItem::Bracketed(ascii.clone());
        }
        ClassSetItem::Bracketed(class) => limit_set(&mut class.kind),
        ClassSetItem::Union(union) => union.items.iter_mut().for_each(limit_item),
        ClassSetItem::Empty(_)
        | ClassSetItem::Literal(_)
        | ClassSetItem::Range(_)
        | ClassSetItem::Ascii(_)
        | ClassSetItem::Unicode(_) => {}
    }
}

fn ascii_class(kind: &ClassPerlKind, negated: bool) -> Ast {
    fragment(match (kind, negated) {
        (ClassPerlKind::Digit, false) => "[0-9]",
        (ClassPerlKind::Digit, true) => "[^0-9]",
        (ClassPerlKind::Space, false) => r"[\t\n\v\f\r ]",
        (ClassPerlKind::Space, true) => r"[^\t\n\v\f\r ]",
        (ClassPerlKind::Word, false) => "[0-9A-Za-z_]",
        (ClassPerlKind::Word, true) => "[^0-9A-Za-z_]",
    })
}

fn ascii_boundary(kind: &AssertionKind) -> Option<&'static str> {
    Some(match kind {
        AssertionKind::StartLine
        | AssertionKind::EndLine
        | AssertionKind::StartText
        | AssertionKind::EndText => return None,
        AssertionKind::WordBoundary => r"(?-u:\b)",
        AssertionKind::NotWordBoundary => r"(?-u:\B)",
        AssertionKind::WordBoundaryStart | AssertionKind::WordBoundaryStartAngle => {
            r"(?-u:\b{start})"
        }
        AssertionKind::WordBoundaryEnd | AssertionKind::WordBoundaryEndAngle => r"(?-u:\b{end})",
        AssertionKind::WordBoundaryStartHalf => r"(?-u:\b{start-half})",
        AssertionKind::WordBoundaryEndHalf => r"(?-u:\b{end-half})",
    })
}

fn fragment(pattern: &str) -> Ast {
    ast::parse::Parser::new()
        .parse(pattern)
        .expect("a fixed pattern is valid")
}
