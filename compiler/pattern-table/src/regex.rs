//! Regular expressions compiled while the program runs, for `std.text.regex`.
//!
//! The native runtime and the MIR interpreter share this implementation. The patterns of `match`
//! become tables instead and use the same syntax.

use crate::dialect::{self, Unit};
use regex_syntax::hir::Hir;
use std::ops::Range;

/// Default for [`Options::max_ast_nodes`].
pub const DEFAULT_MAX_AST_NODES: i64 = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Syntax,
    Unsupported,
    TooLarge,
    /// The replacement names a group that the pattern does not have.
    UnknownGroup,
}

impl ErrorKind {
    /// The constructor of `RegexErrorKind` and its tag.
    pub fn parts(self) -> (&'static str, i32) {
        match self {
            Self::Syntax => ("Syntax", 0),
            Self::Unsupported => ("Unsupported", 1),
            Self::TooLarge => ("TooLarge", 2),
            Self::UnknownGroup => ("UnknownGroup", 3),
        }
    }

    /// Returns the kind of a `RegexErrorKind` constructor.
    pub fn from_tag(tag: i32) -> Option<Self> {
        [
            Self::Syntax,
            Self::Unsupported,
            Self::TooLarge,
            Self::UnknownGroup,
        ]
        .into_iter()
        .find(|kind| kind.parts().1 == tag)
    }

    pub fn diagnostic_code(self) -> &'static str {
        match self {
            Self::Syntax => "regex.syntax",
            Self::Unsupported => "regex.unsupported_feature",
            Self::TooLarge => "regex.too_large",
            Self::UnknownGroup => "regex.replacement.unknown_group",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl From<dialect::Error> for Error {
    fn from(error: dialect::Error) -> Self {
        let kind = match error.kind {
            dialect::ErrorKind::Syntax => ErrorKind::Syntax,
            dialect::ErrorKind::Unsupported => ErrorKind::Unsupported,
            dialect::ErrorKind::TooLarge => ErrorKind::TooLarge,
        };
        let message = match error.range {
            Some((start, end)) => {
                format!("{} (pattern bytes {start}..{end})", error.detail)
            }
            None => error.detail,
        };
        Self { kind, message }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Matches the pattern as plain text.
    pub literal: bool,
    /// Largest number of nodes in the syntax tree.
    pub max_ast_nodes: i64,
}

#[derive(Clone, Copy, Debug)]
pub enum Replacement<'a> {
    Literal(&'a str),
    /// Replaces `$1`, `$name`, and `${name}` with the text of the group, and `$$` with `$`.
    Expand(&'a str),
}

/// A compiled pattern. Clones share it.
#[derive(Clone, Debug)]
pub struct Regex(::regex::Regex);

impl PartialEq for Regex {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Regex {
    pub fn compile(pattern: &str, options: Options) -> Result<Self, Error> {
        let escaped;
        let pattern = if options.literal {
            escaped = regex_syntax::escape(pattern);
            &escaped
        } else {
            pattern
        };
        let tree = dialect::parse(pattern, Unit::Scalar)?;
        let nodes = count_nodes(&tree);
        if i64::try_from(nodes).map_or(true, |nodes| nodes > options.max_ast_nodes) {
            return Err(dialect::Error::too_large(format_args!(
                "the syntax tree has {nodes} nodes, more than max_ast_nodes {}",
                options.max_ast_nodes
            ))
            .into());
        }
        // The printed tree spells out the ASCII classes, so the engine needs no option for them.
        ::regex::Regex::new(&tree.to_string())
            .map(Self)
            .map_err(|error| dialect::Error::too_large(error).into())
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text)
    }

    /// Returns the byte range of the leftmost match.
    pub fn find(&self, text: &str) -> Option<Range<usize>> {
        self.0.find(text).map(|found| found.range())
    }

    /// Returns the byte ranges of the leftmost match and its groups.
    pub fn captures(&self, text: &str) -> Option<Vec<Option<Range<usize>>>> {
        let captures = self.0.captures(text)?;
        Some(
            captures
                .iter()
                .map(|group| group.map(|found| found.range()))
                .collect(),
        )
    }

    /// Replaces matches from the left, up to `limit` if it is given.
    pub fn replace(
        &self,
        text: &str,
        replacement: Replacement<'_>,
        limit: Option<u64>,
    ) -> Result<String, Error> {
        if let Replacement::Expand(template) = replacement {
            self.check_groups(template)?;
        }
        // The engine reads 0 as "no limit".
        let limit = match limit {
            Some(0) => return Ok(text.to_owned()),
            Some(limit) => usize::try_from(limit).unwrap_or(usize::MAX),
            None => 0,
        };
        Ok(match replacement {
            Replacement::Literal(value) => self.0.replacen(text, limit, ::regex::NoExpand(value)),
            Replacement::Expand(template) => self.0.replacen(text, limit, template),
        }
        .into_owned())
    }

    /// The engine replaces an unknown group with an empty string, so report it here.
    fn check_groups(&self, template: &str) -> Result<(), Error> {
        let mut rest = template;
        while let Some(dollar) = rest.find('$') {
            rest = &rest[dollar + 1..];
            if let Some(after) = rest.strip_prefix('$') {
                rest = after;
                continue;
            }
            let name = if let Some(braced) = rest.strip_prefix('{') {
                let Some(end) = braced.find('}') else {
                    continue;
                };
                &braced[..end]
            } else {
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(rest.len());
                &rest[..end]
            };
            if name.is_empty() {
                continue;
            }
            let known = match name.parse::<usize>() {
                Ok(index) => index < self.0.captures_len(),
                Err(_) => self.0.capture_names().flatten().any(|group| group == name),
            };
            if !known {
                return Err(Error {
                    kind: ErrorKind::UnknownGroup,
                    message: format!("the pattern has no group named `{name}`"),
                });
            }
        }
        Ok(())
    }
}

fn count_nodes(tree: &Hir) -> usize {
    1 + tree.kind().subs().iter().map(count_nodes).sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: Options = Options {
        literal: false,
        max_ast_nodes: DEFAULT_MAX_AST_NODES,
    };

    fn regex(pattern: &str) -> Regex {
        Regex::compile(pattern, DEFAULTS).unwrap()
    }

    fn error_kind(pattern: &str) -> ErrorKind {
        Regex::compile(pattern, DEFAULTS).unwrap_err().kind
    }

    #[test]
    fn matches_any_part_of_the_text() {
        assert!(regex("em").is_match("reml"));
        assert!(!regex("^em").is_match("reml"));
        assert_eq!(regex("か+").find("あかか"), Some(3..9));
        assert_eq!(regex("x").find("reml"), None);
    }

    #[test]
    fn shorthands_are_ascii_and_properties_are_unicode() {
        for (pattern, ascii, other) in [
            (r"^\d$", "1", "１"),
            (r"^\w$", "a", "か"),
            (r"^\s$", " ", "\u{3000}"),
            (r"^[\w-]$", "-", "か"),
        ] {
            assert!(regex(pattern).is_match(ascii), "{pattern}");
            assert!(!regex(pattern).is_match(other), "{pattern}");
        }
        assert!(regex(r"\bか").is_match("aか"));
        assert!(regex(r"^\p{Hiragana}$").is_match("か"));
        assert!(regex(r"(?i)^é$").is_match("É"));
    }

    #[test]
    fn groups_keep_their_numbers_and_names() {
        let date = regex(r"(?P<year>\d+)-(\d+)(z)?");
        assert_eq!(
            date.captures("on 2026-12"),
            Some(vec![Some(3..10), Some(3..7), Some(8..10), None])
        );
        let expand = |template| date.replace("2026-12", Replacement::Expand(template), None);
        assert_eq!(expand("$2/${year}$$").unwrap(), "12/2026$");
        assert_eq!(expand("$").unwrap(), "$");
        for template in ["$9", "$month", "$2x"] {
            assert_eq!(
                expand(template).unwrap_err().kind,
                ErrorKind::UnknownGroup,
                "{template}"
            );
        }
    }

    #[test]
    fn replacement_stops_at_the_limit() {
        let a = regex("a");
        let replace = |limit| a.replace("aaa", Replacement::Literal("$0"), limit).unwrap();
        assert_eq!(replace(Some(0)), "aaa");
        assert_eq!(replace(Some(2)), "$0$0a");
        assert_eq!(replace(None), "$0$0$0");
    }

    #[test]
    fn errors_name_the_rule_that_failed() {
        assert_eq!(error_kind("("), ErrorKind::Syntax);
        assert_eq!(error_kind(r"(a)\1"), ErrorKind::Unsupported);
        assert_eq!(error_kind("a(?=b)"), ErrorKind::Unsupported);
        assert_eq!(error_kind(r"\p{L}{1000}{1000}"), ErrorKind::TooLarge);
        let small = |pattern, max_ast_nodes| {
            Regex::compile(
                pattern,
                Options {
                    literal: false,
                    max_ast_nodes,
                },
            )
        };
        assert!(small("é", 1).is_ok());
        assert_eq!(small("a+", 1).unwrap_err().kind, ErrorKind::TooLarge);
        assert_eq!(small("a", -1).unwrap_err().kind, ErrorKind::TooLarge);
    }

    #[test]
    fn literal_patterns_ignore_the_syntax() {
        let literal = Regex::compile(
            "a.(b",
            Options {
                literal: true,
                ..DEFAULTS
            },
        )
        .unwrap();
        assert!(literal.is_match("xa.(by"));
        assert!(!literal.is_match("xaz(by"));
    }

    #[test]
    fn long_inputs_do_not_backtrack() {
        assert!(regex("^((a+)+b|a+)$").is_match(&"a".repeat(100_000)));
    }
}
