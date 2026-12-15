//! Scans string interpolation segments and tracks lexical state within embedded expressions.

use super::{build_string_interpolation_diagnostic, InterpolationSegmentDraft};
use crate::diagnostic::FrontendDiagnostic;
use std::collections::HashSet;

#[cfg(test)]
#[expect(
    clippy::result_large_err,
    reason = "parser diagnostics retain structured spans, notes, and recovery metadata at this boundary"
)]
pub(super) fn scan_interpolation_segments(
    value: &str,
) -> Result<Option<Vec<InterpolationSegmentDraft>>, FrontendDiagnostic> {
    scan_interpolation_with_literal_braces(value, &[])
}

#[expect(
    clippy::result_large_err,
    reason = "parser diagnostics retain structured spans, notes, and recovery metadata at this boundary"
)]
pub(super) fn scan_interpolation_with_literal_braces(
    value: &str,
    literal_offsets: &[usize],
) -> Result<Option<Vec<InterpolationSegmentDraft>>, FrontendDiagnostic> {
    let mut literal_braces = HashSet::new();
    let chars = value
        .char_indices()
        .enumerate()
        .map(|(index, (offset, ch))| {
            if literal_offsets.binary_search(&offset).is_ok() {
                literal_braces.insert(index);
            }
            ch
        })
        .collect::<Vec<_>>();
    let mut index = 0usize;
    let mut offset = 0;
    let mut current = String::new();
    let mut segments = Vec::new();
    let mut found = false;
    while index < chars.len() {
        let ch = chars[index];
        index += 1;
        offset += ch.len_utf8();
        if literal_braces.contains(&(index - 1)) {
            current.push(ch);
            continue;
        }
        match ch {
            '{' => {
                if chars.get(index) == Some(&'{') && !literal_braces.contains(&index) {
                    index += 1;
                    offset += 1;
                    current.push('{');
                    continue;
                }
                found = true;
                if !current.is_empty() {
                    segments.push(InterpolationSegmentDraft::Text(std::mem::take(
                        &mut current,
                    )));
                }
                let (expr, closed) = InterpolationExpressionState::scan(&chars, &mut index);
                if !closed {
                    return Err(build_string_interpolation_diagnostic(
                        "language.string.interpolation_unclosed",
                        "文字列補間の `{` が閉じられていません。",
                    ));
                }
                let trimmed = expr.trim();
                if trimmed.is_empty() {
                    return Err(build_string_interpolation_diagnostic(
                        "language.string.interpolation_invalid_escape",
                        "空の文字列補間 `{}` は使用できません。",
                    ));
                }
                segments.push(InterpolationSegmentDraft::Expr {
                    source: trimmed.to_string(),
                    offset: offset + expr.len() - expr.trim_start().len(),
                });
                offset += expr.len() + 1;
            }
            '}' => {
                if chars.get(index) == Some(&'}') && !literal_braces.contains(&index) {
                    index += 1;
                    offset += 1;
                    current.push('}');
                } else {
                    return Err(build_string_interpolation_diagnostic(
                        "language.string.interpolation_invalid_escape",
                        "対応する `{` を持たない `}` は文字列補間で使用できません。",
                    ));
                }
            }
            _ => current.push(ch),
        }
    }
    if !found && current == value {
        return Ok(None);
    }
    if !current.is_empty() {
        segments.push(InterpolationSegmentDraft::Text(current));
    }
    Ok(Some(segments))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InterpolationLexicalMode {
    Normal,
    DoubleQuoted,
    SingleQuoted,
    TripleQuoted,
    LineComment,
    BlockComment(usize),
}

struct InterpolationExpressionState {
    depth: usize,
    expr: String,
    closed: bool,
    lexical_mode: InterpolationLexicalMode,
}
impl InterpolationExpressionState {
    fn scan(chars: &[char], index: &mut usize) -> (String, bool) {
        let mut state = Self {
            depth: 1,
            expr: String::new(),
            closed: false,
            lexical_mode: InterpolationLexicalMode::Normal,
        };
        while *index < chars.len() {
            let next = chars[*index];
            *index += 1;
            if state.consume_lexical_mode(next, chars, index) {
                continue;
            }
            state.consume_normal(next, chars, index);
            if state.closed {
                break;
            }
        }
        (state.expr, state.closed)
    }
    fn consume_lexical_mode(&mut self, next: char, chars: &[char], index: &mut usize) -> bool {
        match self.lexical_mode {
            InterpolationLexicalMode::DoubleQuoted => self.consume_quoted(next, chars, index, '"'),
            InterpolationLexicalMode::SingleQuoted => self.consume_quoted(next, chars, index, '\''),
            InterpolationLexicalMode::TripleQuoted => {
                self.consume_triple_quoted(next, chars, index)
            }
            InterpolationLexicalMode::LineComment => self.consume_line_comment(next),
            InterpolationLexicalMode::BlockComment(comment_depth) => {
                self.consume_block_comment(next, chars, index, comment_depth)
            }
            InterpolationLexicalMode::Normal => return false,
        }
        true
    }

    fn consume_quoted(&mut self, next: char, chars: &[char], index: &mut usize, delimiter: char) {
        self.expr.push(next);
        if next == '\\' {
            if let Some(escaped) = chars.get(*index) {
                self.expr.push(*escaped);
                *index += 1;
            }
        } else if next == delimiter {
            self.lexical_mode = InterpolationLexicalMode::Normal;
        }
    }
    fn consume_triple_quoted(&mut self, next: char, chars: &[char], index: &mut usize) {
        self.expr.push(next);
        if next == '"' && chars.get(*index) == Some(&'"') && chars.get(*index + 1) == Some(&'"') {
            self.expr.push('"');
            self.expr.push('"');
            *index += 2;
            self.lexical_mode = InterpolationLexicalMode::Normal;
        }
    }
    fn consume_line_comment(&mut self, next: char) {
        self.expr.push(next);
        if matches!(next, '\r' | '\n') {
            self.lexical_mode = InterpolationLexicalMode::Normal;
        }
    }
    fn consume_block_comment(
        &mut self,
        next: char,
        chars: &[char],
        index: &mut usize,
        comment_depth: usize,
    ) {
        self.expr.push(next);
        if next == '/' && chars.get(*index) == Some(&'*') {
            self.expr.push('*');
            *index += 1;
            self.lexical_mode = InterpolationLexicalMode::BlockComment(comment_depth + 1);
        } else if next == '*' && chars.get(*index) == Some(&'/') {
            self.expr.push('/');
            *index += 1;
            self.lexical_mode = if comment_depth == 1 {
                InterpolationLexicalMode::Normal
            } else {
                InterpolationLexicalMode::BlockComment(comment_depth - 1)
            };
        }
    }

    fn consume_normal(&mut self, next: char, chars: &[char], index: &mut usize) {
        match next {
            '"' if chars.get(*index) == Some(&'"') && chars.get(*index + 1) == Some(&'"') => {
                self.expr.push('"');
                self.expr.push('"');
                self.expr.push('"');
                *index += 2;
                self.lexical_mode = InterpolationLexicalMode::TripleQuoted;
            }
            '"' => {
                self.expr.push(next);
                self.lexical_mode = InterpolationLexicalMode::DoubleQuoted;
            }
            '\'' => {
                self.expr.push(next);
                self.lexical_mode = InterpolationLexicalMode::SingleQuoted;
            }
            '/' if chars.get(*index) == Some(&'/') => {
                self.expr.push('/');
                self.expr.push('/');
                *index += 1;
                self.lexical_mode = InterpolationLexicalMode::LineComment;
            }
            '/' if chars.get(*index) == Some(&'*') => {
                self.expr.push('/');
                self.expr.push('*');
                *index += 1;
                self.lexical_mode = InterpolationLexicalMode::BlockComment(1);
            }
            '{' => {
                self.depth += 1;
                self.expr.push(next);
            }
            '}' => {
                self.depth -= 1;
                if self.depth == 0 {
                    self.closed = true;
                    return;
                }
                self.expr.push(next);
            }
            _ => self.expr.push(next),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(value: &str) -> Option<Vec<(bool, String)>> {
        scan_interpolation_segments(value).unwrap().map(|segments| {
            segments
                .into_iter()
                .map(|segment| match segment {
                    InterpolationSegmentDraft::Text(value) => (false, value),
                    InterpolationSegmentDraft::Expr { source, .. } => (true, source),
                })
                .collect()
        })
    }

    #[test]
    fn segments_keep_unicode_escapes_and_lexical_braces() {
        let cases = [
            ("1", "prefix{1}tail"),
            ("\"}\"", "prefix{\"}\"}tail"),
            ("'{'", "prefix{'{'}tail"),
            ("\"escaped\\\"}still\"", "prefix{\"escaped\\\"}still\"}tail"),
            ("\"\"\"} triple \"\"\"", "prefix{\"\"\"} triple \"\"\"}tail"),
            ("// }\n1", "prefix{// }\n1}tail"),
            ("/* } /* } */ } */1", "prefix{/* } /* } */ } */1}tail"),
            ("λ + \"日本語}\"", "prefix{ λ + \"日本語}\" }tail"),
            ("{x: 1}", "prefix{ {x: 1} }tail"),
        ];
        for (expr, input) in cases {
            assert_eq!(
                rendered(input),
                Some(vec![
                    (false, "prefix".into()),
                    (true, expr.into()),
                    (false, "tail".into())
                ]),
                "{input:?}"
            );
        }
        assert_eq!(rendered("日本語{{literal}}"), Some(vec![(false, "日本語{literal}".into())]));
        assert_eq!(
            rendered("{{前}}{1}{{後}}"),
            Some(vec![
                (false, "{前}".into()),
                (true, "1".into()),
                (false, "{後}".into())
            ])
        );
        assert_eq!(
            rendered("{1}{2}"),
            Some(vec![(true, "1".into()), (true, "2".into())])
        );
    }

    #[test]
    fn incomplete_empty_and_unpaired_braces_keep_rejection_codes() {
        for input in [
            "{",
            "{1",
            "{\"incomplete}",
            "{/* incomplete}",
            "{// incomplete}",
        ] {
            let diagnostic = scan_interpolation_segments(input)
                .err()
                .expect("閉鎖不足を拒否");
            assert_eq!(
                diagnostic.code.as_deref(),
                Some("language.string.interpolation_unclosed"),
                "{input:?}"
            );
        }
        for input in ["{}", "{ \n }", "}", "prefix}tail"] {
            let diagnostic = scan_interpolation_segments(input)
                .err()
                .expect("空式または未対応braceを拒否");
            assert_eq!(
                diagnostic.code.as_deref(),
                Some("language.string.interpolation_invalid_escape"),
                "{input:?}"
            );
        }
    }
}
