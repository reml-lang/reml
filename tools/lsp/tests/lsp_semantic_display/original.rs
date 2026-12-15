use super::*;

pub(super) fn build_semantic_tokens_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &mut LspServerState,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!({ "data": [] }));
    };
    if let Some(data) = state.incremental.semantic_tokens(uri) {
        return JsonRpcResponse::success(id, json!({ "data": data }));
    }
    let Some(document) = state.documents.get(uri) else {
        return JsonRpcResponse::success(id, json!({ "data": [] }));
    };
    let data = build_semantic_token_data(&document.text);
    state.incremental.store_semantic_tokens(uri, data.clone());
    JsonRpcResponse::success(id, json!({ "data": data }))
}

pub(super) fn build_inlay_hint_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    JsonRpcResponse::success(id, json!(build_inlay_hints(&document.text)))
}

pub(super) fn build_semantic_token_data(text: &str) -> Vec<u32> {
    use crate::parser::path_syntax::PathSyntaxNode;

    let mut raw_tokens = Vec::new();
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
                    word.len() as u32,
                    token_type,
                    token_modifiers,
                ));
            }
        }
    }

    let parsed = ParserDriver::parse(text);
    for node in &parsed.path_syntax {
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

pub(super) fn build_inlay_hints(text: &str) -> Vec<Value> {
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

fn is_reml_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "const"
            | "else"
            | "enum"
            | "false"
            | "fn"
            | "test"
            | "expect"
            | "require"
            | "if"
            | "import"
            | "let"
            | "match"
            | "module"
            | "mut"
            | "pub"
            | "return"
            | "struct"
            | "trait"
            | "true"
            | "type"
            | "use"
            | "var"
            | "where"
    )
}

fn is_declaration_keyword(word: &str) -> bool {
    matches!(
        word,
        "const" | "enum" | "fn" | "let" | "struct" | "test" | "trait" | "type" | "var"
    )
}
