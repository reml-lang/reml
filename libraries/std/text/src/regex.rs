//! Minimal extension for `std.text.regex`.
//!
//! Implements the default constructor and `compile`, `is_match`, `run`,
//! and `to_diagnostic`. Unicode profiles, audit integration, timeouts, and JIT
//! are reserved for future work.

use regex::{Regex, RegexBuilder};
use regex_syntax::hir::Hir;

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexOptions {
    pub literal: bool,
    pub max_ast_nodes: usize,
}

impl Default for RegexOptions {
    fn default() -> Self {
        Self {
            literal: false,
            max_ast_nodes: 4096,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegexRunMode {
    pub start_at: Option<usize>,
    pub end_at: Option<usize>,
    pub find_all: bool,
}

#[derive(Debug, Clone)]
pub struct RegexHandle {
    pub(crate) regex: Regex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanBytes {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct RegexMatch {
    pub spans: Vec<Option<SpanBytes>>,
    pub captures: Vec<Option<String>>,
    pub remainder: Option<SpanBytes>,
    pub diagnostics: Vec<GuardDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexErrorKind {
    Syntax,
    InvalidRange,
    UnsupportedUnicodeClass,
    UnsupportedFlag,
    TooManyNodes,
    Timeout,
    CapabilityRequired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexError {
    pub kind: RegexErrorKind,
    pub message: String,
}

impl RegexError {
    fn new(kind: RegexErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

pub fn compile(pat: &str, options: &RegexOptions) -> Result<RegexHandle, RegexError> {
    let source = if options.literal {
        regex::escape(pat)
    } else {
        pat.to_string()
    };
    let syntax = regex_syntax::Parser::new()
        .parse(&source)
        .map_err(|err| RegexError::new(RegexErrorKind::Syntax, err.to_string()))?;
    let ast_nodes = syntax_node_count(&syntax);
    if ast_nodes > options.max_ast_nodes {
        return Err(RegexError::new(
            RegexErrorKind::TooManyNodes,
            format!(
                "regex syntax tree contains {ast_nodes} nodes, exceeding max_ast_nodes {}",
                options.max_ast_nodes
            ),
        ));
    }

    let regex = RegexBuilder::new(&source)
        .build()
        .map_err(|err| RegexError::new(RegexErrorKind::Syntax, err.to_string()))?;

    Ok(RegexHandle { regex })
}

pub fn is_match(rx: &RegexHandle, text: &str) -> bool {
    rx.regex.is_match(text)
}

pub fn run(rx: &RegexHandle, text: &str, mode: &RegexRunMode) -> RegexMatch {
    let start = mode.start_at.unwrap_or(0);
    let end = mode.end_at.unwrap_or(text.len());
    if start > end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return invalid_range_match(start, end, text.len());
    }
    let haystack = &text[start..end];

    if let Some(captures) = rx.regex.captures(haystack) {
        let mut spans = Vec::new();
        let mut capture_values = Vec::new();

        for capture in captures.iter() {
            if let Some(m) = capture {
                spans.push(Some(SpanBytes {
                    start: start + m.start(),
                    end: start + m.end(),
                }));
                capture_values.push(Some(m.as_str().to_string()));
            } else {
                spans.push(None);
                capture_values.push(None);
            }
        }

        let remainder = spans
            .first()
            .and_then(|value| value.as_ref())
            .map(|matched| SpanBytes {
                start: matched.end,
                end,
            });

        RegexMatch {
            spans,
            captures: capture_values,
            remainder,
            diagnostics: Vec::new(),
        }
    } else {
        RegexMatch {
            spans: Vec::new(),
            captures: Vec::new(),
            remainder: Some(SpanBytes { start, end }),
            diagnostics: Vec::new(),
        }
    }
}

pub fn to_diagnostic(error: RegexError) -> GuardDiagnostic {
    let code = match error.kind {
        RegexErrorKind::Syntax => "regex.syntax",
        RegexErrorKind::InvalidRange => "regex.range.invalid",
        RegexErrorKind::UnsupportedUnicodeClass => "regex.unicode.unsupported_class",
        RegexErrorKind::UnsupportedFlag => "regex.flag.unsupported",
        RegexErrorKind::TooManyNodes => "regex.too_many_nodes",
        RegexErrorKind::Timeout => "regex.timeout",
        RegexErrorKind::CapabilityRequired => "regex.capability.required",
    };

    GuardDiagnostic {
        code,
        domain: "regex",
        severity: DiagnosticSeverity::Error,
        message: error.message,
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    }
}

fn syntax_node_count(hir: &Hir) -> usize {
    1usize.saturating_add(
        hir.kind()
            .subs()
            .iter()
            .map(syntax_node_count)
            .fold(0usize, usize::saturating_add),
    )
}

fn invalid_range_match(start: usize, end: usize, byte_length: usize) -> RegexMatch {
    let mut diagnostic = to_diagnostic(RegexError::new(
        RegexErrorKind::InvalidRange,
        "regex byte range is outside the text or not on a UTF-8 character boundary",
    ));
    diagnostic
        .extensions
        .insert("start".into(), serde_json::json!(start));
    diagnostic
        .extensions
        .insert("end".into(), serde_json::json!(end));
    diagnostic
        .extensions
        .insert("byte_length".into(), serde_json::json!(byte_length));
    diagnostic
        .extensions
        .insert("boundary".into(), serde_json::json!("utf8_char_boundary"));
    RegexMatch {
        spans: Vec::new(),
        captures: Vec::new(),
        remainder: None,
        diagnostics: vec![diagnostic],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_text_regex_extension_lane_root() {
        let options = RegexOptions::default();
        let run_mode = RegexRunMode::default();
        let rx = compile("reml", &options).expect("regex should compile");
        assert!(is_match(&rx, "hello reml"));

        let result = run(&rx, "hello reml", &run_mode);
        assert_eq!(
            result.captures.first().and_then(|value| value.as_deref()),
            Some("reml")
        );
        assert_eq!(
            result.spans.first().and_then(|value| value.as_ref()),
            Some(&SpanBytes { start: 6, end: 10 })
        );
    }

    #[test]
    fn regex_lane_reports_syntax_error_as_diagnostic() {
        let error = compile("(", &RegexOptions::default()).expect_err("syntax error");
        let diagnostic = to_diagnostic(error);
        assert_eq!(diagnostic.code, "regex.syntax");
        assert_eq!(diagnostic.domain, "regex");
    }

    #[test]
    fn regex_run_rejects_non_boundary_and_out_of_range_offsets_without_panicking() {
        let rx = compile(".", &RegexOptions::default()).expect("regex should compile");
        let text = "éx";
        for start in 0..=text.len() + 1 {
            for end in 0..=text.len() + 1 {
                let mode = RegexRunMode {
                    start_at: Some(start),
                    end_at: Some(end),
                    find_all: false,
                };
                let result = run(&rx, text, &mode);
                let valid = start <= end
                    && end <= text.len()
                    && text.is_char_boundary(start)
                    && text.is_char_boundary(end);
                if valid {
                    assert!(result.diagnostics.is_empty(), "valid range {start}..{end}");
                } else {
                    assert_eq!(result.diagnostics.len(), 1, "invalid range {start}..{end}");
                    assert_eq!(result.diagnostics[0].code, "regex.range.invalid");
                    assert!(result.spans.is_empty());
                    assert!(result.remainder.is_none());
                }
            }
        }
    }

    #[test]
    fn max_ast_nodes_counts_syntax_nodes_instead_of_utf8_bytes() {
        let one_node = RegexOptions {
            literal: false,
            max_ast_nodes: 1,
        };
        compile("é", &one_node).expect("one literal syntax node should fit");

        let error = compile("a+", &one_node).expect_err("repetition adds a syntax node");
        assert_eq!(error.kind, RegexErrorKind::TooManyNodes);
    }
}
