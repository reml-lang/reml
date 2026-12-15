//! Builds semantic tokens and inlay hints while preserving incremental cache update order.
use super::positions::byte_offset_to_lsp_position;
use super::source_keywords::is_reml_keyword;
use super::symbol_lookup::{byte_column_to_utf16_column, scan_identifier_words};
use super::{collection_hints::inferred_types, document_uri_from_params};
use crate::lsp::{
    incremental_probe::IncrementalLspStore, protocol::JsonRpcResponse, session::DocumentStore,
};
use crate::parser::path_syntax::PathSyntaxNode;
use serde_json::{json, Value};

/// Builds the `textDocument/semanticTokens/full` response.
pub(super) fn build_semantic_tokens_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    incremental: &mut IncrementalLspStore,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!({ "data": [] }));
    };
    if let Some(data) = incremental.semantic_tokens(uri) {
        return JsonRpcResponse::success(id, json!({ "data": data }));
    }
    let Some(document) = documents.get(uri) else {
        return JsonRpcResponse::success(id, json!({ "data": [] }));
    };
    let data = if document.syntax_limits.is_configured() {
        semantic_token_data(&document.text, || document.parse().path_syntax)
    } else {
        build_semantic_token_data(&document.text)
    };
    incremental.store_semantic_tokens(uri, data.clone());
    JsonRpcResponse::success(id, json!({ "data": data }))
}

/// Builds the `textDocument/inlayHint` response.
pub(super) fn build_inlay_hint_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let mut hints = build_inlay_hints(&document.text);
    if !hints.is_empty() && (document.text.contains('[') || document.text.contains("Buffer")) {
        if let Some(parsed) = document.parse().value {
            let types = inferred_types(&parsed, &document.text);
            for hint in &mut hints {
                let position = &hint["position"];
                let key = (
                    position["line"].as_u64().unwrap_or(0) as u32,
                    position["character"].as_u64().unwrap_or(0) as u32,
                );
                if let Some(ty) = types.get(&key) {
                    hint["label"] = json!(format!(": {ty}"));
                }
            }
        }
    }
    JsonRpcResponse::success(id, json!(hints))
}

/// Converts core Reml constructs to LSP semantic token data.
pub(super) fn build_semantic_token_data(text: &str) -> Vec<u32> {
    semantic_token_data(text, || crate::analysis::analyze_source(text).path_syntax)
}

fn semantic_token_data(text: &str, get_paths: impl FnOnce() -> Vec<PathSyntaxNode>) -> Vec<u32> {
    let mut raw_tokens = Vec::new();
    append_lexical_tokens(text, &mut raw_tokens);

    append_path_tokens(text, &get_paths(), &mut raw_tokens);
    raw_tokens.sort_unstable_by_key(|token| (token.0, token.1, token.3));

    let mut encoded = Vec::with_capacity(raw_tokens.len() * 5);
    let mut previous_line = 0_u32;
    let mut previous_start = 0_u32;
    for (line, start, length, token_type, modifiers) in raw_tokens {
        let delta_line = line.saturating_sub(previous_line);
        let delta_start = if delta_line == 0 {
            start.saturating_sub(previous_start)
        } else {
            start
        };
        encoded.extend([delta_line, delta_start, length, token_type, modifiers]);
        previous_line = line;
        previous_start = start;
    }
    encoded
}

/// Adds basic inlay hints to local bindings whose types are inferred.
fn build_inlay_hints(text: &str) -> Vec<Value> {
    let mut hints = Vec::new();
    for (line_index, line) in text.lines().enumerate() {
        let words = scan_identifier_words(line);
        for pair in words.windows(2) {
            let keyword = pair[0].1;
            if !matches!(keyword, "let" | "var" | "const") {
                continue;
            }
            let (name_start, name) = pair[1];
            let name_end = name_start + name.len();
            let suffix = &line[name_end..];
            let Some(equal_index) = suffix.find('=') else {
                continue;
            };
            let before_equal = &suffix[..equal_index];
            if before_equal.contains(':') {
                continue;
            }
            hints.push(json!({
                "position": {
                    "line": line_index,
                    "character": byte_column_to_utf16_column(line, name_end)
                },
                "label": ": inferred",
                "kind": 1
            }));
        }
    }
    hints
}

/// Checks whether a keyword marks the following identifier as a declaration token.
fn is_declaration_keyword(word: &str) -> bool {
    matches!(
        word,
        "const" | "enum" | "fn" | "let" | "struct" | "test" | "trait" | "type" | "var"
    )
}

fn append_lexical_tokens(text: &str, raw_tokens: &mut Vec<(u32, u32, u32, u32, u32)>) {
    for (line_index, line) in text.lines().enumerate() {
        let mut declaration_context: Option<&str> = None;
        for (start_byte, word) in scan_identifier_words(line) {
            let mut token_type = None;
            let mut token_modifiers = 0_u32;
            if is_reml_keyword(word) {
                token_type = Some(0);
                if is_declaration_keyword(word) {
                    declaration_context = Some(word);
                }
            } else if let Some(context) = declaration_context.take() {
                match context {
                    "fn" | "test" => token_type = Some(1),
                    "let" | "var" | "const" => token_type = Some(2),
                    "type" | "struct" | "enum" | "trait" => token_type = Some(3),
                    _ => {}
                }
                token_modifiers = 1;
            }

            if let Some(token_type) = token_type {
                raw_tokens.push((
                    line_index as u32,
                    byte_column_to_utf16_column(line, start_byte) as u32,
                    word.encode_utf16().count() as u32,
                    token_type,
                    token_modifiers,
                ));
            }
        }
    }
}

fn append_path_tokens(
    text: &str,
    nodes: &[PathSyntaxNode],
    raw_tokens: &mut Vec<(u32, u32, u32, u32, u32)>,
) {
    for node in nodes {
        let (span, token_type) = match node {
            PathSyntaxNode::StaticSelect(selection)
            | PathSyntaxNode::TypeOwner(selection)
            | PathSyntaxNode::EffectOperation(selection)
            | PathSyntaxNode::WitnessOwner(selection) => (selection.item.span, 5),
            PathSyntaxNode::ValueMember(selection) => (selection.item.span, 6),
            PathSyntaxNode::ModulePath(_) => continue,
        };
        let start = span.start as usize;
        let end = span.end as usize;
        let Some((line, character)) = byte_offset_to_lsp_position(text, start) else {
            continue;
        };
        let Some(item) = text.get(start..end) else {
            continue;
        };
        raw_tokens.push((
            line,
            character,
            item.encode_utf16().count() as u32,
            token_type,
            0,
        ));
    }
}
