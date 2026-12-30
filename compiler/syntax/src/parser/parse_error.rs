//! Parser errors whose expected tokens are a bit set.
//!
//! The grammar merges the errors of its alternatives at almost every token. `chumsky`'s own `Simple`
//! keeps the expected inputs in a `HashSet`, and those merges took most of the parsing time.

use crate::token::TokenKind;
use chumsky::error::{Error, SimpleReason};
use std::ops::Range;

/// Numbers every token kind except `CompoundAssign`, whose spelling is not part of the kind.
macro_rules! token_bits {
    ($($kind:ident),* $(,)?) => {
        enum Bit { $($kind),* }

        const KINDS: &[TokenKind] = &[$(TokenKind::$kind),*];

        /// Returns the bit of a token kind, or the spelling of a compound assignment.
        fn bit(kind: TokenKind) -> Result<u32, &'static str> {
            match kind {
                TokenKind::CompoundAssign(spelling) => Err(spelling),
                $(TokenKind::$kind => Ok(Bit::$kind as u32)),*
            }
        }
    };
}

token_bits! {
    Identifier, UpperIdentifier, IntLiteral, FloatLiteral, CharLiteral, StringLiteral,
    KeywordModule, KeywordUse, KeywordAs, KeywordPub, KeywordSelf, KeywordSuper, KeywordLet,
    KeywordVar, KeywordConst, KeywordComptime, KeywordMove, KeywordFn, KeywordTest,
    KeywordExpect, KeywordRequire, KeywordType, KeywordStruct, KeywordEnum, KeywordAlias,
    KeywordNew, KeywordTrait, KeywordImpl, KeywordExtern, KeywordAsync, KeywordAwait,
    KeywordTry, KeywordYield, KeywordSpawn, KeywordScope, KeywordRace, KeywordJoin, KeywordEffect, KeywordOperation,
    KeywordHandler, KeywordPattern, KeywordIf,
    KeywordThen, KeywordElse, KeywordMatch, KeywordWhen, KeywordWith, KeywordFor, KeywordIn,
    KeywordWhile, KeywordLoop, KeywordReturn, KeywordDefer, KeywordUnsafe, KeywordAsm,
    KeywordPerform, KeywordDo, KeywordHandle, KeywordWhere, KeywordTrue, KeywordFalse, KeywordBreak,
    KeywordContinue, KeywordRec, FixityPrefix, FixityPostfix, FixityInfixLeft,
    FixityInfixRight, FixityInfixNonassoc, FixityTernary, PipeForward, PipeBackward, Dot,
    Comma, Semicolon, Colon, ColonColon, At, Bar, Ampersand, Assign, ColonAssign, Arrow,
    DoubleArrow, LParen, RParen, LBracket, RBracket, LBrace, RBrace, Plus, Minus, Star,
    Power, Tilde, Slash, Percent, Caret, EqEq, NotEqual, Lt, Le, Gt, Ge, LogicalAnd,
    LogicalOr, Not, Question, Ellipsis, DotDot, Underscore, Comment, Whitespace, EndOfFile,
    Unknown,
}

/// The bit that stands for the end of the input.
const END: u32 = KINDS.len() as u32;
const _: () = assert!(END < u128::BITS);

/// The set of inputs that would have been accepted. `None` is the end of the input.
#[derive(Clone, Debug, Default)]
struct ExpectedInputs {
    bits: u128,
    compound_assignments: Vec<&'static str>,
}

impl ExpectedInputs {
    fn insert(&mut self, input: Option<TokenKind>) {
        match input.map_or(Ok(END), bit) {
            Ok(bit) => self.bits |= 1 << bit,
            Err(spelling) => self.insert_compound_assignment(spelling),
        }
    }

    fn insert_compound_assignment(&mut self, spelling: &'static str) {
        if !self.compound_assignments.contains(&spelling) {
            self.compound_assignments.push(spelling);
        }
    }

    fn merge(&mut self, other: Self) {
        self.bits |= other.bits;
        for spelling in other.compound_assignments {
            self.insert_compound_assignment(spelling);
        }
    }

    fn iter(&self) -> impl Iterator<Item = Option<TokenKind>> + '_ {
        (0..=END)
            .filter(|bit| self.bits & (1 << bit) != 0)
            .map(|bit| KINDS.get(bit as usize).copied())
            .chain(
                self.compound_assignments
                    .iter()
                    .map(|spelling| Some(TokenKind::CompoundAssign(spelling))),
            )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Label {
    None,
    One(&'static str),
    Many,
}

/// A parser error with the same meaning as `chumsky::error::Simple`.
#[derive(Clone, Debug)]
pub(crate) struct Simple<I> {
    span: Range<usize>,
    reason: SimpleReason<I, Range<usize>>,
    expected: ExpectedInputs,
    found: Option<I>,
    label: Label,
}

impl Simple<TokenKind> {
    /// Creates an error with a message of its own.
    pub(crate) fn custom(span: Range<usize>, message: impl ToString) -> Self {
        Self {
            span,
            reason: SimpleReason::Custom(message.to_string()),
            expected: ExpectedInputs::default(),
            found: None,
            label: Label::None,
        }
    }

    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// Returns the expected inputs in a fixed order.
    pub(crate) fn expected(&self) -> impl Iterator<Item = Option<TokenKind>> + '_ {
        self.expected.iter()
    }

    pub(crate) fn found(&self) -> Option<&TokenKind> {
        self.found.as_ref()
    }

    pub(crate) fn reason(&self) -> &SimpleReason<TokenKind, Range<usize>> {
        &self.reason
    }

    /// Returns the label unless merged errors had different ones.
    pub(crate) fn label(&self) -> Option<&'static str> {
        match self.label {
            Label::One(label) => Some(label),
            Label::None | Label::Many => None,
        }
    }
}

impl Error<TokenKind> for Simple<TokenKind> {
    type Span = Range<usize>;
    type Label = &'static str;

    fn expected_input_found<Iter: IntoIterator<Item = Option<TokenKind>>>(
        span: Self::Span,
        inputs: Iter,
        found: Option<TokenKind>,
    ) -> Self {
        let mut expected = ExpectedInputs::default();
        inputs.into_iter().for_each(|input| expected.insert(input));
        Self {
            span,
            reason: SimpleReason::Unexpected,
            expected,
            found,
            label: Label::None,
        }
    }

    fn unclosed_delimiter(
        unclosed_span: Self::Span,
        delimiter: TokenKind,
        span: Self::Span,
        expected: TokenKind,
        found: Option<TokenKind>,
    ) -> Self {
        Self {
            reason: SimpleReason::Unclosed {
                span: unclosed_span,
                delimiter,
            },
            ..Self::expected_input_found(span, [Some(expected)], found)
        }
    }

    fn with_label(mut self, label: Self::Label) -> Self {
        if !matches!(self.label, Label::One(_)) {
            self.label = Label::One(label);
        }
        self
    }

    fn merge(mut self, other: Self) -> Self {
        if !matches!(self.reason, SimpleReason::Unclosed { .. })
            && matches!(other.reason, SimpleReason::Unclosed { .. })
        {
            self.reason = other.reason;
        }
        self.label = match (self.label, other.label) {
            (Label::None, label) | (label, Label::None) => label,
            (left, right) if left == right => left,
            _ => Label::Many,
        };
        self.expected.merge(other.expected);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_survives_the_set_and_merges_without_duplicates() {
        let all = KINDS
            .iter()
            .copied()
            .map(Some)
            .chain([None, Some(TokenKind::CompoundAssign("+="))]);
        let error = Simple::expected_input_found(0..1, all.clone(), None);
        assert_eq!(error.expected().collect::<Vec<_>>(), all.collect::<Vec<_>>());
        let merged = error.clone().merge(error.clone());
        assert!(merged.expected().eq(error.expected()));
    }

    #[test]
    fn merging_keeps_unclosed_delimiters_and_only_shared_labels() {
        let error = |kind| Simple::expected_input_found(0..1, [Some(kind)], None);
        let unclosed =
            Simple::unclosed_delimiter(0..1, TokenKind::LParen, 2..3, TokenKind::RParen, None);
        let merged = error(TokenKind::Comma).with_label("a").merge(unclosed);
        assert!(matches!(merged.reason(), SimpleReason::Unclosed { .. }));
        assert_eq!(merged.label(), Some("a"));
        let merged = merged.merge(error(TokenKind::Dot).with_label("b"));
        assert_eq!(merged.label(), None);
        assert_eq!(merged.expected().count(), 3);
    }
}
