//! Source formatter shared by the CLI and LSP that verifies semantic preservation.

use reml_analysis::{semantics, typeck};
use reml_syntax::{analysis, attribute_syntax, canonical_profile, lexer, parser, token};

use crate::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};
use crate::lexer::lex_source;
use crate::parser::path_syntax::PathSyntaxNode;
use crate::token::TokenKind;
use crate::typeck::{TypecheckConfig, TypecheckDriver};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// CLI からの整形依頼と出力を扱う。
pub mod cli;
mod generated_names;

/// Formatter wire contract version.
pub const FORMATTER_VERSION: &str = "reml.formatter/1";

/// Versioned canonical profile used by the formatter writer.
pub fn canonical_profile() -> CanonicalProfileAdapter {
    CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Formatter)
}

/// Mode selected by the formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatMode {
    /// Full parsing, canonical rewriting, and semantic fingerprint verification succeeded, and the output changed.
    Canonical,
    /// Parsing failed, so only lossless normalization of newlines and trailing whitespace was applied.
    NormalizationOnly,
    /// Full parsing and semantic fingerprint verification succeeded, and the input was already canonical.
    Unchanged,
    /// Parsing or semantic verification failed, and no changes could be applied safely.
    Failed,
}

/// A half-open text edit against the original source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RewriteEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// Nonoverlapping rewrite plan with the identity of the source before editing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RewritePlan {
    pub version: &'static str,
    pub source_sha256: String,
    pub mode: FormatMode,
    pub edits: Vec<RewriteEdit>,
}

impl RewritePlan {
    /// Verifies the source hash before applying the plan.
    pub fn apply(&self, source: &str) -> Result<String, &'static str> {
        if source_sha256(source) != self.source_sha256 {
            return Err("fmt.source.stale");
        }
        let mut output = source.to_string();
        for edit in self.edits.iter().rev() {
            if edit.start > edit.end
                || edit.end > output.len()
                || !output.is_char_boundary(edit.start)
                || !output.is_char_boundary(edit.end)
            {
                return Err("fmt.rewrite.invalid");
            }
            output.replace_range(edit.start..edit.end, &edit.replacement);
        }
        Ok(output)
    }
}

/// Formatter result and verified rewrite plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormatOutcome {
    pub formatted: String,
    pub plan: RewritePlan,
    pub semantic_preserved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticImportMigrationCandidate {
    pub original_owner: String,
    pub item: String,
    pub canonical_path: String,
    pub std_api_id: u64,
    pub occurrences: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_import: Option<String>,
    pub changed_calls: usize,
    pub status: &'static str,
    pub unapplied_reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticImportMigrationReport {
    pub schema_version: &'static str,
    pub source_sha256: String,
    pub profile_id: String,
    pub profile_version: u32,
    pub status: &'static str,
    pub candidates: Vec<StaticImportMigrationCandidate>,
}

/// Counts owner-qualified standard library calls by identity. Since the formatter CLI takes no
/// package lock, it reports why a semantic edit is required and leaves the source unchanged.
pub fn static_import_migration_report(source: &str) -> StaticImportMigrationReport {
    use crate::semantics::typed::{QualifiedCallKind, TypedExprKind};
    use crate::typeck::visit_typed_expr;
    use std::collections::BTreeMap;

    let profile = canonical_profile();
    let mut observed: BTreeMap<(String, String, String, u64), usize> = BTreeMap::new();
    let parsed = crate::analysis::analyze_source(source);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    if report.can_publish_mir() {
        for function in &report.typed_module.functions {
            visit_typed_expr(&function.body, &mut |expression| {
                let TypedExprKind::Call {
                    callee, qualified, ..
                } = &expression.kind
                else {
                    return;
                };
                let Some(id) = expression.std_api_id else {
                    return;
                };
                let Some(canonical_path) = reml_contracts::stdlib_api::canonical_value_path(id)
                else {
                    return;
                };
                let resolved = qualified.as_ref().and_then(|qualified| {
                    matches!(
                        qualified.kind,
                        QualifiedCallKind::TypeMethod | QualifiedCallKind::TypeAssoc
                    )
                    .then(|| qualified.owner.clone().zip(qualified.name.clone()))
                    .flatten()
                });
                let authored = source
                    .get(callee.span.start as usize..callee.span.end as usize)
                    .and_then(|text| text.split_once("::"))
                    .map(|(owner, item)| (owner.trim().to_string(), item.trim().to_string()));
                let Some((owner, item)) = authored.or(resolved) else {
                    return;
                };
                let source_path =
                    reml_contracts::stdlib::v3::source_spelling(&canonical_path).into_owned();
                *observed
                    .entry((owner, item, source_path, id.0))
                    .or_default() += 1;
            });
        }
    }
    let candidates = observed
        .into_iter()
        .filter(|(_, occurrences)| *occurrences >= 2)
        .map(
            |((original_owner, item, canonical_path, std_api_id), occurrences)| {
                StaticImportMigrationCandidate {
                    original_owner,
                    item,
                    canonical_path,
                    std_api_id,
                    occurrences,
                    added_import: None,
                    changed_calls: 0,
                    status: "unchanged",
                    unapplied_reason: "semantic_edit_requires_package_lock",
                }
            },
        )
        .collect::<Vec<_>>();
    StaticImportMigrationReport {
        schema_version: "reml.static-import-migration/1",
        source_sha256: source_sha256(source),
        profile_id: profile.profile().profile_id.clone(),
        profile_version: profile.profile().version,
        status: if candidates.is_empty() {
            "unchanged"
        } else {
            "semantic_edit_required"
        },
        candidates,
    }
}

/// Formats source and returns a plan verified to preserve its semantics.
pub fn format_document(text: &str) -> FormatOutcome {
    let normalized = normalize_document(text);
    let parsed = crate::analysis::analyze_source(&normalized);
    let lexed = lex_source(&normalized);
    let selected =
        parsed.diagnostics.is_empty() && parsed.value.is_some() && lexed.errors.is_empty();

    let candidate = if selected {
        format_selected_token_gaps(
            &normalized,
            &lexed.tokens,
            &parsed.path_syntax,
            &operator_indices(&parsed, &lexed.tokens),
        )
    } else {
        normalized.clone()
    };
    let candidate_parsed = crate::analysis::analyze_source(&candidate);
    let semantic_preserved = selected
        && candidate_parsed.diagnostics.is_empty()
        && semantic_equivalent(&parsed, &candidate_parsed);
    let (formatted, mode) = if semantic_preserved {
        let mode = if candidate == text {
            FormatMode::Unchanged
        } else {
            FormatMode::Canonical
        };
        (candidate, mode)
    } else if normalized != text {
        (normalized, FormatMode::NormalizationOnly)
    } else {
        (normalized, FormatMode::Failed)
    };
    let edits = (formatted != text)
        .then(|| RewriteEdit {
            start: 0,
            end: text.len(),
            replacement: formatted.clone(),
        })
        .into_iter()
        .collect();
    FormatOutcome {
        formatted,
        plan: RewritePlan {
            version: FORMATTER_VERSION,
            source_sha256: source_sha256(text),
            mode,
            edits,
        },
        semantic_preserved,
    }
}

/// Text-only output for existing CLI and LSP callers.
pub fn format_document_text(text: &str) -> String {
    format_document(text).formatted
}

/// Formats the LSP range selection while preserving whether it ends in a newline.
pub fn format_range_text(text: &str) -> String {
    let ended_with_newline = text.ends_with('\n') || text.ends_with('\r');
    let mut formatted = format_document_text(text);
    if !ended_with_newline && formatted.ends_with('\n') {
        formatted.pop();
    }
    formatted
}

fn normalize_document(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized
        .split('\n')
        .map(|line| line.trim_end_matches([' ', '\t']))
        .collect::<Vec<_>>();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        "\n".to_string()
    } else {
        let mut formatted = lines.join("\n");
        formatted.push('\n');
        formatted
    }
}

fn format_selected_token_gaps(
    source: &str,
    tokens: &[crate::token::Token],
    paths: &[PathSyntaxNode],
    operators: &OperatorIndices,
) -> String {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0usize;
    let mut previous = None;
    let mut follows_write_modifier = false;
    let mut follows_inclusive_range = false;
    let mut follows_prefix = false;
    let mut in_effect_row = false;
    let mut in_use_stmt = false;
    let mut import_brace_depth = 0usize;
    let mut type_owners = paths
        .iter()
        .filter_map(|path| match path {
            PathSyntaxNode::TypeOwner(selection) => Some(selection.span),
            _ => None,
        })
        .peekable();
    let mut type_owner_end = 0;
    let mut outer_items = None;
    let mut after_group = false;
    let mut group_indent = String::new();
    for (index, token) in tokens
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfFile)
        .enumerate()
    {
        let start = token.span.start as usize;
        let end = token.span.end as usize;
        if start < cursor || end > source.len() {
            return source.to_string();
        }
        let gap = &source[cursor..start];
        // Type brackets are spaced like square brackets, not like comparison operators.
        let kind = match token.kind {
            TokenKind::Lt if !operators.angles.contains(&index) => TokenKind::LBracket,
            TokenKind::Gt if !operators.angles.contains(&index) => TokenKind::RBracket,
            kind => kind,
        };
        if token.kind == TokenKind::At
            && tokens
                .get(index + 1)
                .is_some_and(|t| t.kind == TokenKind::LBracket)
        {
            // 引数リストや配列に含まれる改行は、外側の属性列の字下げに合わせない。
            outer_items = Some(
                crate::attribute_syntax::group_tokens(tokens, index + 1)
                    .filter(|&i| {
                        matches!(tokens[i].kind, TokenKind::Identifier | TokenKind::RBracket)
                    })
                    .peekable(),
            );
            group_indent = source[..start]
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .chars()
                .take_while(|c| c.is_whitespace())
                .collect();
        }
        let outer_item = outer_items
            .as_mut()
            .is_some_and(|iter| iter.next_if_eq(&index).is_some());
        // The type-owner AST identifier retains the source spelling of its type.
        while let Some(span) = type_owners.next_if(|span| (span.start as usize) < cursor) {
            type_owner_end = type_owner_end.max(span.end as usize);
        }
        if import_brace_depth == 0 && (gap.contains('\n') || previous == Some(TokenKind::Semicolon))
        {
            in_use_stmt = false;
        }
        if token.kind == TokenKind::KeywordUse {
            in_use_stmt = true;
        }
        let compact_brace_gap = (import_brace_depth > 0 || in_effect_row)
            && (previous == Some(TokenKind::LBrace) || token.kind == TokenKind::RBrace)
            && gap.bytes().all(|byte| matches!(byte, b' ' | b'\t'));
        if start < type_owner_end {
            output.push_str(gap);
        } else if after_group && gap.bytes().all(|b| matches!(b, b' ' | b'\t')) {
            output.push(' ');
        } else if outer_item && gap.contains('\n') && gap.chars().all(char::is_whitespace) {
            output.push_str(gap.trim_end_matches([' ', '\t']));
            output.push_str(&group_indent);
            if token.kind != TokenKind::RBracket {
                output.push_str("  ");
            }
        } else if follows_write_modifier
            && !gap.is_empty()
            && gap.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
        {
            // 区切りを詰めると、可変借用が `write` 型への読み取り借用に変わり得る。
            output.push(' ');
        } else if follows_prefix && gap.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
            // A prefix operator is attached to its operand.
        } else if !compact_brace_gap {
            let previous_operator = if follows_inclusive_range {
                Some(TokenKind::DotDot)
            } else {
                previous
            };
            if previous_operator == Some(TokenKind::DotDot) && operators.prefixes.contains(&index) {
                // A signed bound keeps its gap like an unsigned one.
                output.push_str(gap);
            } else {
                output.push_str(&canonical_gap(previous_operator, kind, gap));
            }
        }
        after_group = outer_item && token.kind == TokenKind::RBracket;
        output.push_str(&source[start..end]);
        cursor = end;
        if token.kind == TokenKind::LBrace && previous == Some(TokenKind::Dot) && in_use_stmt {
            import_brace_depth += 1;
        } else if token.kind == TokenKind::RBrace && import_brace_depth > 0 {
            import_brace_depth -= 1;
        }
        follows_write_modifier = previous == Some(TokenKind::Ampersand)
            && token.kind == TokenKind::Identifier
            && &source[start..end] == "write";
        follows_inclusive_range =
            previous == Some(TokenKind::DotDot) && token.kind == TokenKind::Assign;
        // `!{io}` lists effects, while `!{ value }` negates a block.
        if token.kind == TokenKind::LBrace && previous == Some(TokenKind::Not) {
            in_effect_row = !operators.prefixes.contains(&(index - 1));
        } else if token.kind == TokenKind::RBrace {
            in_effect_row = false;
        }
        follows_prefix = matches!(token.kind, TokenKind::Not | TokenKind::Tilde)
            || operators.prefixes.contains(&index);
        previous = Some(kind);
    }
    output.push_str(&source[cursor..]);
    output
}

/// Indices of tokens whose role cannot be read from the token kind.
#[derive(Default)]
struct OperatorIndices {
    /// `<` and `>` used as comparison or shift operators, not as type brackets.
    angles: HashSet<usize>,
    /// `-`, `*`, `**`, `!`, and `~` used as prefix operators, or `-` as the sign of a literal pattern.
    prefixes: HashSet<usize>,
}

/// Locates operators from the syntax tree.
///
/// An angle operator lies between the operands of its binary expression. A prefix operator
/// is the first token of its unary expression or literal pattern.
fn operator_indices(
    parsed: &crate::parser::ParseResult<crate::parser::ast::Module>,
    tokens: &[crate::token::Token],
) -> OperatorIndices {
    let mut indices = OperatorIndices::default();
    let mut pending = parsed
        .value
        .as_ref()
        .and_then(|module| serde_json::to_value(module).ok())
        .into_iter()
        .collect::<Vec<_>>();
    while let Some(value) = pending.pop() {
        if value["kind"] == "binary" {
            if let (Some(start), Some(end)) = (
                value["left"]["span"]["end"].as_u64(),
                value["right"]["span"]["start"].as_u64(),
            ) {
                let first = tokens.partition_point(|token| u64::from(token.span.start) < start);
                indices.angles.extend(
                    tokens
                        .iter()
                        .enumerate()
                        .skip(first)
                        .take_while(|(_, token)| u64::from(token.span.start) < end)
                        .filter(|(_, token)| matches!(token.kind, TokenKind::Lt | TokenKind::Gt))
                        .map(|(index, _)| index),
                );
            }
        }
        if value["kind"]["kind"] == "unary" || value["kind"]["kind"] == "literal" {
            if let Some(index) = value["span"]["start"].as_u64().and_then(|start| {
                tokens
                    .binary_search_by_key(&start, |token| u64::from(token.span.start))
                    .ok()
            }) {
                if matches!(
                    tokens[index].kind,
                    TokenKind::Minus
                        | TokenKind::Star
                        | TokenKind::Power
                        | TokenKind::Not
                        | TokenKind::Tilde
                ) {
                    indices.prefixes.insert(index);
                }
            }
        }
        match value {
            Value::Object(object) => pending.extend(object.into_iter().map(|(_, value)| value)),
            Value::Array(values) => pending.extend(values),
            _ => {}
        }
    }
    indices
}

fn canonical_gap(previous: Option<TokenKind>, current: TokenKind, gap: &str) -> String {
    if gap.contains(['\r', '\n']) || gap.chars().any(|ch| !ch.is_whitespace()) {
        return gap.to_string();
    }
    let Some(previous) = previous else {
        return gap.to_string();
    };
    if previous == TokenKind::DotDot && current == TokenKind::Assign {
        return String::new();
    }
    if gap.is_empty() && previous == current && matches!(current, TokenKind::Lt | TokenKind::Gt) {
        return String::new();
    }
    if current == TokenKind::Dot
        && (is_binary_operator(previous)
            || matches!(
                previous,
                TokenKind::Arrow
                    | TokenKind::DoubleArrow
                    | TokenKind::Bar
                    | TokenKind::Colon
                    | TokenKind::Comma
                    | TokenKind::LBrace
                    | TokenKind::KeywordDo
                    | TokenKind::KeywordElse
                    | TokenKind::KeywordLet
                    | TokenKind::KeywordMatch
                    | TokenKind::KeywordReturn
                    | TokenKind::KeywordThen
                    | TokenKind::KeywordWith
            ))
    {
        return " ".to_string();
    }
    if closes_delimiter(current)
        || matches!(
            current,
            TokenKind::Comma | TokenKind::Semicolon | TokenKind::Dot | TokenKind::ColonColon
        )
        || opens_delimiter(previous)
        || matches!(
            previous,
            TokenKind::Dot | TokenKind::ColonColon | TokenKind::At
        )
    {
        return String::new();
    }
    if matches!(
        previous,
        TokenKind::Comma | TokenKind::Semicolon | TokenKind::KeywordDo
    ) || current == TokenKind::KeywordDo
        || is_binary_operator(previous)
        || is_binary_operator(current)
        || matches!(
            previous,
            TokenKind::Colon | TokenKind::Arrow | TokenKind::DoubleArrow
        )
        || matches!(current, TokenKind::Arrow | TokenKind::DoubleArrow)
    {
        return " ".to_string();
    }
    if current == TokenKind::Colon {
        return String::new();
    }
    if current == TokenKind::LParen
        && matches!(
            previous,
            TokenKind::Identifier
                | TokenKind::UpperIdentifier
                | TokenKind::KeywordAsm
                | TokenKind::RParen
                | TokenKind::RBracket
        )
    {
        return String::new();
    }
    if current == TokenKind::LBracket
        && matches!(
            previous,
            TokenKind::Identifier
                | TokenKind::UpperIdentifier
                | TokenKind::RParen
                | TokenKind::RBracket
        )
    {
        return String::new();
    }
    if previous == TokenKind::LBrace && current == TokenKind::RBrace {
        return String::new();
    }
    if current == TokenKind::LBrace || previous == TokenKind::LBrace || current == TokenKind::RBrace
    {
        return " ".to_string();
    }
    if previous == TokenKind::RParen && current == TokenKind::Identifier {
        return " ".to_string();
    }
    if gap.is_empty() && !needs_word_separator(previous, current) {
        String::new()
    } else {
        " ".to_string()
    }
}

fn opens_delimiter(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::LParen | TokenKind::LBracket)
}

fn closes_delimiter(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::RParen | TokenKind::RBracket)
}

fn is_binary_operator(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Assign
            | TokenKind::CompoundAssign(_)
            | TokenKind::ColonAssign
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Power
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::Caret
            | TokenKind::EqEq
            | TokenKind::NotEqual
            | TokenKind::Lt
            | TokenKind::Le
            | TokenKind::Gt
            | TokenKind::Ge
            | TokenKind::LogicalAnd
            | TokenKind::LogicalOr
            | TokenKind::PipeForward
            | TokenKind::PipeBackward
    )
}

fn needs_word_separator(left: TokenKind, right: TokenKind) -> bool {
    is_word(left) && is_word(right)
}

fn is_word(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::UpperIdentifier
            | TokenKind::IntLiteral
            | TokenKind::FloatLiteral
            | TokenKind::CharLiteral
            | TokenKind::StringLiteral
            | TokenKind::KeywordModule
            | TokenKind::KeywordUse
            | TokenKind::KeywordAs
            | TokenKind::KeywordLet
            | TokenKind::KeywordVar
            | TokenKind::KeywordFn
            | TokenKind::KeywordIf
            | TokenKind::KeywordThen
            | TokenKind::KeywordElse
            | TokenKind::KeywordMatch
            | TokenKind::KeywordWith
            | TokenKind::KeywordTrue
            | TokenKind::KeywordFalse
    )
}

fn semantic_fingerprint(
    parsed: &crate::parser::ParseResult<crate::parser::ast::Module>,
) -> Option<Value> {
    let module = parsed.value.as_ref()?;
    let mut value = serde_json::to_value(module).ok()?;
    strip_spans(&mut value);
    Some(value)
}

fn semantic_equivalent(
    original: &crate::parser::ParseResult<crate::parser::ast::Module>,
    candidate: &crate::parser::ParseResult<crate::parser::ast::Module>,
) -> bool {
    if semantic_fingerprint(original) != semantic_fingerprint(candidate) {
        return false;
    }
    match (
        typed_mir_fingerprint(original),
        typed_mir_fingerprint(candidate),
    ) {
        (Some(original), Some(candidate)) => original == candidate,
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

fn typed_mir_fingerprint(
    parsed: &crate::parser::ParseResult<crate::parser::ast::Module>,
) -> Option<Value> {
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    if !report.can_publish_mir() {
        return None;
    }
    let mut value = serde_json::json!({
        "typed": report.typed_module,
        "mir": report.mir,
    });
    strip_source_identity(&mut value);
    generated_names::canonicalize(&mut value);
    Some(value)
}

fn strip_spans(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.remove("span");
            // These fields hold spans under other names, so keep only their presence.
            for key in ["backward_operator", "body_span"] {
                if let Some(position) = object.get_mut(key) {
                    *position = Value::Bool(true);
                }
            }
            for value in object.values_mut() {
                strip_spans(value);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(strip_spans),
        _ => {}
    }
}

fn strip_source_identity(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.remove("span");
            object.remove("allocation_body_sha256");
            if object.get("schema_version").and_then(Value::as_str)
                == Some("reml.allocation-source/1")
            {
                object.remove("stable_id");
            }
            object.values_mut().for_each(strip_source_identity);
        }
        Value::Array(values) => values.iter_mut().for_each(strip_source_identity),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn source_sha256(source: &str) -> String {
    format!("{:x}", Sha256::digest(source.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_attribute_groups() {
        for (source, expected) in [
            (
                "@ [ pure,inline, ]@[no_panic]fn f()=1",
                "@[pure, inline,] @[no_panic] fn f() = 1\n",
            ),
            (
                "@[\npure,\ninline,\n ]\nfn f() = 1",
                "@[\n  pure,\n  inline,\n]\nfn f() = 1\n",
            ),
            (
                "@[pure, // 注釈\n  inline]\nfn f()=1",
                "@[pure, // 注釈\n  inline]\nfn f() = 1\n",
            ),
            ("@pure @inline\nfn f() = 1", "@pure @inline\nfn f() = 1\n"),
        ] {
            let result = format_document(source);
            assert!(result.semantic_preserved, "{source}");
            assert_eq!(result.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn normalization_is_idempotent_and_preserves_comments() {
        let source = "module Demo  \r\n// keep this comment\t\r\n\r\n";
        let once = format_document_text(source);
        assert_eq!(once, "module Demo\n// keep this comment\n");
        assert_eq!(format_document_text(&once), once);
    }

    #[test]
    fn formats_asm_expressions() {
        for (source, expected) in [
            (
                "fn f(a:u64)->u64=unsafe asm (k:const 2,var a,c:var mem b [0],4 in x16,x in x0)->(y:u64 in x1)scratch (v:simd) options(pure,nomem){\"add $y, $a, #$k\"}\n",
                "fn f(a: u64) -> u64 = unsafe asm(k: const 2, var a, c: var mem b[0], 4 in x16, x in x0) -> (y: u64 in x1) scratch(v: simd) options(pure, nomem) { \"add $y, $a, #$k\" }\n",
            ),
            (
                "fn f() -> () = unsafe asm{ \"dmb ish\" }\n",
                "fn f() -> () = unsafe asm { \"dmb ish\" }\n",
            ),
            (
                "fn f(a: u64) -> u64 =\n  unsafe asm(a in x0) // 入力\n    -> (y: u64) {\n    \"\"\"\n    ld1  {v0.16b},  [$a]\n    \"\"\"\n  }\n",
                "fn f(a: u64) -> u64 =\n  unsafe asm(a in x0) // 入力\n    -> (y: u64) {\n    \"\"\"\n    ld1  {v0.16b},  [$a]\n    \"\"\"\n  }\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn formats_around_a_dotted_type_owner_without_editing_its_type() {
        let source = "fn bytes()->MemorySize {type(MemoryLayout<int>).size}\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        assert_eq!(
            outcome.formatted,
            "fn bytes() -> MemorySize { type(MemoryLayout<int>).size }\n"
        );
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn type_brackets_are_compact_and_comparisons_keep_their_spacing() {
        for (source, expected) in [
            (
                "module M\nfn d(a: string) -> View<Msg> = B(a)\n",
                "module M\nfn d(a: string) -> View<Msg> = B(a)\n",
            ),
            (
                "fn d < T > (a:Foo < Bar < T >>,b:List<int>)->List < T > =a\n",
                "fn d<T>(a: Foo<Bar<T>>, b: List<int>) -> List<T> = a\n",
            ),
            (
                "trait Echo < T > { fn echo(value:T)->T; }\nimpl Echo < int > for int { fn echo(value:int)->int=value }\n",
                "trait Echo<T> { fn echo(value: T) -> T; }\nimpl Echo<int> for int { fn echo(value: int) -> int = value }\n",
            ),
            (
                "fn f(a:int,b:int)->bool = a<b && (b)>(a) && a<<1>b>>1\n",
                "fn f(a: int, b: int) -> bool = a < b && (b) > (a) && a << 1 > b >> 1\n",
            ),
            (
                "fn f(a:int,b:int)->Option<bool> = if a<b then Some(a>b) else g(a<b,b>(a))\n",
                "fn f(a: int, b: int) -> Option<bool> = if a < b then Some(a > b) else g(a < b, b > (a))\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn repeated_arrays_and_leading_variants_keep_their_meaning() {
        for (source, expected) in [
            (
                "fn f()->float[2][2] = [ [0.0;2] ;  2 ]\n",
                "fn f() -> float[2][2] = [[0.0; 2]; 2]\n",
            ),
            // 行頭の `.Union` は新しい式、`.map` は前の行の続き。改行はどちらも残す。
            (
                "fn f(a:Shape)->Shape {\n  let b = a\n  .Union(a,b)\n}\n",
                "fn f(a: Shape) -> Shape {\n  let b = a\n  .Union(a, b)\n}\n",
            ),
            (
                "fn f(a:List<int>)->List<int> {\n  a\n    .map(g)\n}\n",
                "fn f(a: List<int>) -> List<int> {\n  a\n    .map(g)\n}\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
        }
    }

    #[test]
    fn prefix_operators_are_attached_to_their_operands() {
        for (source, expected) in [
            (
                "fn f(a:int)->int=if a < -1 then -a else - 1\n",
                "fn f(a: int) -> int = if a < -1 then -a else -1\n",
            ),
            (
                "fn f(a:int,b:int)->int = a-1- -b+(- a)*-a**- 2 - (b)-(-1)\n",
                "fn f(a: int, b: int) -> int = a - 1 - -b + (-a) * -a ** -2 - (b) - (-1)\n",
            ),
            (
                "fn f(a:int)->int = g(-a,b:-1,[- 1,-a][0])\n",
                "fn f(a: int) -> int = g(-a, b: -1, [-1, -a][0])\n",
            ),
            (
                "fn f(a:int)->int { var b=-a; b=- 1; b-=-1; return -b }\n",
                "fn f(a: int) -> int { var b = -a; b = -1; b -= -1; return -b }\n",
            ),
            (
                "fn f(a:int)->int = match a with | -1 -> - 2 | -5..=-2 -> -3 | _ -> a-4\n",
                "fn f(a: int) -> int = match a with | -1 -> -2 | -5..=-2 -> -3 | _ -> a - 4\n",
            ),
            (
                "fn f(a:bool,b:int)->bool = ! a&&!(! a)&&~ b==~b\n",
                "fn f(a: bool, b: int) -> bool = !a && !(!a) && ~b == ~b\n",
            ),
            (
                "fn f(a:&int,b:int)->int = * a*b*(*a)\n",
                "fn f(a: &int, b: int) -> int = *a * b * (*a)\n",
            ),
            (
                "fn f(a:& &int,b:int)->int = b** ** a\n",
                "fn f(a: & &int, b: int) -> int = b ** **a\n",
            ),
            (
                "fn f(a:int)->int = -\n  a\n",
                "fn f(a: int) -> int = -\n  a\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn effect_rows_are_compact() {
        for (source, expected) in [
            (
                "fn f()->int ! { io,write } {1}\n",
                "fn f() -> int !{io, write} { 1 }\n",
            ),
            (
                "fn f()->int !{ io.blocking }=1\n",
                "fn f() -> int !{io.blocking} = 1\n",
            ),
            (
                "fn f()->int !{\n  io,\n  write\n} {1}\n",
                "fn f() -> int !{\n  io,\n  write\n} { 1 }\n",
            ),
            (
                "fn f(a:bool)->bool = ! {a}\n",
                "fn f(a: bool) -> bool = !{ a }\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn empty_braces_stay_closed() {
        for (source, expected) in [
            ("struct S {}\n", "struct S {}\n"),
            ("struct S{ }\n", "struct S {}\n"),
            ("struct S {\n}\n", "struct S {\n}\n"),
            ("fn f()->() !{} {}\n", "fn f() -> () !{} {}\n"),
            ("fn f()->int=effect {} 1\n", "fn f() -> int = effect {} 1\n"),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn type_declaration_bodies_do_not_block_formatting() {
        for (source, expected) in [
            (
                "type A=B\nfn f(a:int)->int=a\n",
                "type A = B\nfn f(a: int) -> int = a\n",
            ),
            (
                "type A = {a:int}\nfn f(a:int)->int=a\n",
                "type A = { a: int }\nfn f(a: int) -> int = a\n",
            ),
            (
                "fn f(a:int)->int=a\ntype A = B\n",
                "fn f(a: int) -> int = a\ntype A = B\n",
            ),
        ] {
            let outcome = format_document(source);
            assert!(outcome.semantic_preserved, "{source}");
            assert_eq!(outcome.formatted, expected);
            assert_eq!(format_document_text(expected), expected);
        }
    }

    #[test]
    fn changed_type_declaration_bodies_are_not_equivalent() {
        let original = crate::analysis::analyze_source("type A = { a: int }\n");
        for changed in [
            "type A = { a: string }\n",
            "type A = { b: int }\n",
            "type A = int\n",
            "type A\n",
        ] {
            let candidate = crate::analysis::analyze_source(changed);
            assert!(!semantic_equivalent(&original, &candidate), "{changed}");
        }
    }

    #[test]
    fn calculator_example_keeps_its_type_annotations() {
        let source = include_str!("../../../docs/examples/gui/calculator/main.reml");
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        for signature in [
            "fn digit(label: string) -> View<Msg> =\n",
            "fn operator(label: string) -> View<Msg> =\n",
            "fn view(m: Model) -> View<Msg> = Column([\n",
        ] {
            assert!(outcome.formatted.contains(signature), "{signature}");
        }
    }

    #[test]
    fn selected_slice_preserves_semantics_tokens_and_is_idempotent() {
        let source = r###"module 整形
// line comment:  spacing stays
/* block comment:  spacing stays */
fn main() -> int {
  let 値=[1,2,3]
  let record={name: r#"raw  text"#, value: 値[0]+2}
  if true { record.value } else { 0 }
}
"###;
        let outcome = format_document(source);
        assert_eq!(outcome.plan.mode, FormatMode::Canonical);
        assert!(outcome.semantic_preserved);
        assert!(outcome
            .formatted
            .contains("// line comment:  spacing stays"));
        assert!(outcome
            .formatted
            .contains("/* block comment:  spacing stays */"));
        assert!(outcome.formatted.contains("r#\"raw  text\"#"));
        assert!(outcome.formatted.contains("整形"));
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
        assert_eq!(outcome.plan.apply(source).unwrap(), outcome.formatted);
    }

    #[test]
    fn backward_pipe_lambda_keeps_its_spelling_next_to_match_arms() {
        let source = r#"
fn apply(value: int, action: (int) -> int) -> int { action(value) }
fn main() -> int {
  match apply(1) <| x => { x+1 } with
  | 2 -> apply(40, x => { x+2 })
  | _ -> 0
}
"#;
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved, "{outcome:?}");
        assert!(outcome.formatted.contains("apply(1) <| x =>"));
        assert!(outcome.formatted.contains("apply(40, x =>"));
    }

    #[test]
    fn arrow_keeps_a_space_before_a_leading_dot_variant() {
        let source = "fn f() -> Option<int> = g(e =>.Some(e))\n";
        let formatted = format_document_text(source);
        assert!(formatted.contains("g(e => .Some(e))"), "{formatted}");
        assert_eq!(format_document_text(&formatted), formatted);
    }

    #[test]
    fn record_update_formats_dot_brace_without_compacting_fields() {
        let source =
            "use base.builtin.{list.{empty}}\nfn f(p: Point) -> Point = p . { x:1, y:2 }\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved, "{outcome:?}");
        assert!(
            outcome
                .formatted
                .contains("use base.builtin.{list.{empty}}"),
            "{}",
            outcome.formatted
        );
        assert!(
            outcome.formatted.contains("p.{ x: 1, y: 2 }"),
            "{}",
            outcome.formatted
        );
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn grouped_with_formats_and_expands_like_nested_callbacks() {
        let functions = "fn apply(value: int, action: (int) -> int) -> int { action(value) }\n";
        let grouped = format!(
            "{functions}fn main() -> int {{\n  match with apply(20) as x,\n    apply(x as int+1) as y {{ x+y }} with\n  | 41 -> 42\n  | _ -> 0\n}}\n"
        );
        let nested = format!(
            "{functions}fn main() -> int {{\n  match apply(20, x => {{\n    apply(x as int+1, y => {{ x+y }})\n  }}) with\n  | 41 -> 42\n  | _ -> 0\n}}\n"
        );
        let parsed_grouped = crate::analysis::analyze_source(&grouped);
        let parsed_nested = crate::analysis::analyze_source(&nested);
        assert!(
            parsed_grouped.diagnostics.is_empty(),
            "{:?}",
            parsed_grouped.diagnostics
        );
        assert!(
            parsed_nested.diagnostics.is_empty(),
            "{:?}",
            parsed_nested.diagnostics
        );
        assert!(semantic_equivalent(&parsed_grouped, &parsed_nested));

        let outcome = format_document(&grouped);
        assert!(outcome.semantic_preserved, "{outcome:?}");
        assert!(outcome.formatted.contains("with apply(20) as x,"));
        assert!(outcome.formatted.contains("apply(x as int + 1) as y"));
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn named_call_uses_colon_and_default_parameter_uses_equals() {
        let source =
            "fn render(indent:int=2) -> int = indent\nfn main() -> int = render(indent :4)\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        assert_eq!(
            outcome.formatted,
            "fn render(indent: int = 2) -> int = indent\nfn main() -> int = render(indent: 4)\n"
        );
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn compound_assignment_keeps_its_operator_next_to_nested_generic_types() {
        let header = "fn update(buffer: Buffer<Buffer<u8>>, count: int) -> int {\n";
        let baseline = format_document_text(&format!("{header}  0\n}}\n"));
        let source = format!("{header}  var value=8\n  value>>=count\n  value**=2\n  value\n}}\n");
        let outcome = format_document(&source);
        assert!(outcome.semantic_preserved, "{outcome:?}");
        assert_eq!(outcome.formatted.lines().next(), baseline.lines().next());
        assert!(outcome.formatted.contains("value >>= count"));
        assert!(outcome.formatted.contains("value **= 2"));
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn inclusive_range_keeps_the_operator_together() {
        let source = "fn run(n: int) -> () { for i in 0..=n do println(i) }\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved, "{outcome:?}");
        assert!(outcome.formatted.contains("0..=n"), "{outcome:?}");
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn attributes_use_canonical_colon_spacing() {
        let source = "@cfg(not(feature :\"off\"))\n@ignore(reason :\"保留\")\ntest sample {\n  let actual = 40 + 2\n  expect actual==42\n}\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        assert_eq!(
            outcome.formatted,
            "@cfg(not(feature: \"off\"))\n@ignore(reason: \"保留\")\ntest sample {\n  let actual = 40 + 2\n  expect actual == 42\n}\n"
        );
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn parse_failure_falls_back_without_partial_syntax_rewrite() {
        let source = "module Demo\nfn main( {\n  let x=1  \n";
        let outcome = format_document(source);
        assert_eq!(outcome.plan.mode, FormatMode::NormalizationOnly);
        assert!(!outcome.semantic_preserved);
        assert!(outcome.formatted.contains("let x=1"));
    }

    #[test]
    fn canonical_unchanged_and_failed_are_distinct() {
        let canonical = "fn identity(value: i8) -> i8 = value\n";
        let unchanged = format_document(canonical);
        assert_eq!(unchanged.plan.mode, FormatMode::Unchanged);
        assert!(unchanged.semantic_preserved);

        let invalid = "fn broken( {\n";
        let failed = format_document(invalid);
        assert_eq!(failed.plan.mode, FormatMode::Failed);
        assert!(!failed.semantic_preserved);
        assert!(failed.plan.edits.is_empty());
    }

    #[test]
    fn every_complete_parser_input_uses_the_same_canonical_writer() {
        let corpus = [
            "module Demo\n",
            "fn identity(value: int) -> int = value\n",
            "fn choose(value: int) -> int = if value > 0 then value else 0\n",
            "fn guarded(value: int) -> int = match value with | n when n > 0 -> n | _ -> 0\n",
            "fn record() = { name: \"demo\", values: [1, 2, 3] }\n",
            "trait Echo<T> { fn echo(value: T) -> T; }\nimpl Echo<int> for int { fn echo(value: int) -> int = value }\n",
            "fn emit() !{audit} = perform Audit(\"event\")\n",
        ];
        for source in corpus {
            let outcome = format_document(source);
            assert!(
                outcome.semantic_preserved,
                "complete source must use canonical writer: {source}"
            );
            assert!(matches!(
                outcome.plan.mode,
                FormatMode::Canonical | FormatMode::Unchanged
            ));
            assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
        }
    }

    #[test]
    fn canonical_writer_does_not_rewrite_retired_type_aliases() {
        let source = r#"fn identity(value:i8)->String=value
"#;
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        assert_eq!(outcome.plan.mode, FormatMode::Canonical);
        assert_eq!(
            outcome.formatted,
            "fn identity(value: i8) -> String = value\n"
        );
    }

    #[test]
    fn formats_backward_pipe_with_both_line_breaks_and_preserves_labels() {
        let source = concat!(
            "fn add(total x:int,y:int)->int=x+y\n",
            "fn double(x:int)->int=x*2\n",
            "fn main()->int {\n",
            "  let f=fn(x:int)=x\n",
            "  let a=add(total:2)<|\n",
            "    double()<|20\n",
            "  f(a)\n",
            "}\n",
            "fn entry()->int {\n",
            "  add(total:2)\n",
            "    <| (20|>double())\n",
            "}\n",
        );
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved, "{:?}", outcome.plan);
        assert!(outcome.formatted.contains("add(total x: int, y: int)"));
        assert!(outcome.formatted.contains("add(total: 2) <|\n"));
        assert!(outcome
            .formatted
            .contains("add(total: 2)\n    <| (20 |> double())"));
        assert!(outcome.formatted.contains("fn(x: int) = x"));
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
    }

    #[test]
    fn formatter_preserves_unknown_type_names_without_migration() {
        let source = "fn identity(value:i8, offset:isize)->i8=value  \n";
        let outcome = format_document(source);
        assert_eq!(outcome.plan.mode, FormatMode::Canonical);
        assert!(outcome.semantic_preserved);
        assert_eq!(
            outcome.formatted,
            "fn identity(value: i8, offset: isize) -> i8 = value\n"
        );

        let normalized = format_document(&outcome.formatted);
        assert_eq!(normalized.plan.mode, FormatMode::Unchanged);
        assert!(normalized.semantic_preserved);
        assert!(normalized.plan.edits.is_empty());
    }

    #[test]
    fn rewrite_plan_rejects_stale_source() {
        let outcome = format_document("module Demo\n");
        assert_eq!(
            outcome.plan.apply("module Changed\n"),
            Err("fmt.source.stale")
        );
    }

    #[test]
    fn grouped_import_is_compact_idempotent_and_semantic() {
        let source =
            "use base.builtin . { list . { empty as empty_list , push_back } }\nfn main()=0\n";
        let outcome = format_document(source);
        assert!(outcome.semantic_preserved);
        assert_eq!(outcome.plan.mode, FormatMode::Canonical);
        assert_eq!(
            outcome.formatted,
            "use base.builtin.{list.{empty as empty_list, push_back}}\nfn main() = 0\n"
        );
        assert_eq!(format_document_text(&outcome.formatted), outcome.formatted);
        let with_comments = "use std.collections.{\n  // keep list\n  list.{empty /* keep alias */, push_back}\n}\nfn main() = 0\n";
        let outcome = format_document(with_comments);
        assert!(outcome.semantic_preserved);
        assert_eq!(outcome.formatted, with_comments);
    }

    #[test]
    fn migration_report_keeps_owner_and_api_identity_without_unsafe_edit() {
        let source = r#"use builtin.std.collections.list as List
fn f(xs: List<int>) -> List<int> {
  let ys = List::sort_by(xs, (left, right) => left - right)
  List::sort_by(ys, (left, right) => right - left)
}
"#;
        let report = static_import_migration_report(source);
        assert_eq!(report.status, "semantic_edit_required");
        let candidate = report
            .candidates
            .iter()
            .find(|candidate| candidate.item == "sort_by")
            .expect("sort_by candidate");
        assert_eq!(candidate.original_owner, "List");
        assert_eq!(candidate.canonical_path, "std.collections.list.sort_by");
        assert_eq!(candidate.occurrences, 2);
        assert_eq!(candidate.changed_calls, 0);
        assert!(candidate.added_import.is_none());
        assert_eq!(
            candidate.unapplied_reason,
            "semantic_edit_requires_package_lock"
        );
    }
}
