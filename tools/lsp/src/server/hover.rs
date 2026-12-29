//! 導入名、トレイトの解決結果、型検査と診断をホバーに表示する。
use super::diagnostics::collect_parser_diagnostics_json;
use super::imports::{
    identifier_at, import_lsp_range, import_references, qualified_import_root, reference_tokens,
    source_imports, standard_references, standard_target,
};
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::project::ProjectContext;
use super::source_hover::build_resolved_canonical_profile_hover;
use super::standard_api::{
    build_execution_graph_api_hover, build_std_parse_availability_hover, build_storage_api_hover,
};
use super::symbol_lookup::extract_identifier_at_position;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{DocumentStore, HoverParams};
use crate::token::TokenKind;
use crate::typeck::TypecheckReport;
use serde_json::{json, Value};

/// Builds the `textDocument/hover` response.
pub(super) fn build_hover_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    project: &ProjectContext,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Ok(params) = serde_json::from_value::<HoverParams>(params) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let hover = source_hover(
        &document.text,
        params.position.line,
        params.position.character,
        Some((project, documents, &params.text_document.uri)),
    );
    let pointer = function_pointer_hover(
        &document.text,
        params.position.line,
        params.position.character,
        project,
        documents,
        &params.text_document.uri,
    );
    if let Some(mut pointer) = pointer {
        // 導入した関数では、導入元の説明も続ける。
        if let Some(origin) = hover
            .as_ref()
            .and_then(|hover| hover["contents"]["value"].as_str())
        {
            let text = pointer["contents"]["value"].as_str().unwrap_or_default();
            pointer["contents"]["value"] = format!("{text}\n\n{origin}").into();
        }
        return JsonRpcResponse::success(id, pointer);
    }
    if let Some(hover) = hover {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(module) = document.parse().value {
        let report = document.infer_module_cached(&module);
        if let Some(hover) = typecheck_hover(
            &report,
            &document.text,
            params.position.line,
            params.position.character,
        ) {
            return JsonRpcResponse::success(id, hover);
        }
    }
    let diagnostics = collect_parser_diagnostics_json(document);
    let hover = build_hover_result_from_diagnostics(
        &diagnostics,
        params.position.line,
        params.position.character,
    );
    JsonRpcResponse::success(id, hover.unwrap_or(Value::Null))
}

/// 関数の名前が C の関数ポインタに変わる位置で、変換後の型と、パニックの扱いを示す。
fn function_pointer_hover(
    source: &str,
    line: u32,
    character: u32,
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let parsed = documents.get(uri)?.parse();
    if !parsed.syntax_accepted() {
        return None;
    }
    let tokens = reference_tokens(&parsed);
    let token = identifier_at(&tokens, offset)?;
    // 呼び出しと宣言では、名前の直後に括弧が続く。変換することはないので、型検査を省く。
    let next = tokens.partition_point(|next| next.span.start < token.span.end);
    if tokens
        .get(next)
        .is_some_and(|next| next.kind == TokenKind::LParen)
    {
        return None;
    }
    let name = token.lexeme.as_deref()?;
    let symbols = project.inspect_local_symbols(documents, uri, &parsed, source, name)?;
    // `モジュール名.関数名` では、式の末尾が関数の名前になる。
    let ty = symbols
        .function_pointers
        .iter()
        .find(|(span, _)| span.start <= token.span.start && span.end == token.span.end)
        .map(|(_, ty)| ty)?;
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!(
                "`{name}` を C の関数ポインタに変換　`{ty}`\n\nC から呼ばれた関数がパニックすると、C に戻らずプロセスを終了します"
            )
        },
        "range": import_lsp_range(source, token.span)?
    }))
}

#[cfg(test)]
pub(super) fn build_standard_import_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    build_import_hover(source, line, character, None)
}

fn build_import_hover(
    source: &str,
    line: u32,
    character: u32,
    project: Option<(&ProjectContext, &DocumentStore, &str)>,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let parsed = project
        .and_then(|(_, documents, uri)| documents.get(uri))
        .map_or_else(
            || crate::analysis::analyze_source(source),
            |document| document.parse(),
        );
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let tokens = reference_tokens(&parsed);
    let token = identifier_at(&tokens, offset)?;
    let root = qualified_import_root(&tokens, token).unwrap_or(token);
    let name = root.lexeme.as_deref()?;
    let imports = source_imports(parsed.value.as_ref()?);
    let mut candidates = imports.iter().filter(|binding| {
        binding.local.name == name
            || binding.definition.span == token.span
            || binding.local.span == token.span
    });
    let binding = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let declaration = token.span == binding.local.span || token.span == binding.definition.span;
    let location = (token.span.start, token.span.end);
    let (mut definition, package, api_id, references) =
        if let Some(target) = standard_target(&parsed, binding) {
            let references = if declaration {
                None
            } else {
                Some(standard_references(&parsed, binding, &target).or_else(|| {
                    let (project, documents, uri) = project?;
                    let resolved =
                        project.inspect_import(documents, uri, &parsed, &binding.local.name)?;
                    Some(import_references(&parsed, binding, resolved))
                })?)
            };
            (
                binding.target.clone(),
                "builtin".into(),
                target.api_id(),
                references,
            )
        } else {
            let (project, documents, uri) = project?;
            let target = project.inspect_import(documents, uri, &parsed, &binding.local.name)?;
            (
                target.definition.clone(),
                target.package.clone(),
                target.api_id,
                (!declaration).then(|| import_references(&parsed, binding, target)),
            )
        };
    if let Some(references) = references {
        if let Some(constructor) = references.constructor_at(location) {
            definition = constructor.to_owned();
        } else if !references.spans.contains(&location) {
            return None;
        }
    }
    let mut value = format!(
        "**導入した名前**\n\n- ローカル名 `{}`\n- 定義 `{definition}`\n- パッケージ `{package}`",
        binding.local.name
    );
    if let Some(id) = api_id {
        value.push_str(&format!("\n- API ID `{}`", id.0));
    }
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": value
        },
        "range": import_lsp_range(source, token.span)?
    }))
}

pub(super) fn build_trait_proof_hover(
    report: &TypecheckReport,
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let dict_ref = report.typed_module.dict_refs.iter().find(|dict_ref| {
        let start = dict_ref.span.start.min(dict_ref.span.end) as usize;
        let end = dict_ref.span.start.max(dict_ref.span.end) as usize;
        start <= offset && offset <= end
    })?;
    let witness = dict_ref.witness.as_ref()?;
    let lines = trait_proof_lines(witness);
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": lines.join("\n")
        },
        "range": span_to_lsp_range(dict_ref.span, source)
    }))
}

pub(super) fn append_nested_trait_proofs(
    lines: &mut Vec<String>,
    witnesses: &[crate::semantics::typed::TraitWitness],
    depth: usize,
) {
    for witness in witnesses {
        lines.push(format!(
            "{}- requires `{}` via `{}`",
            "  ".repeat(depth),
            witness.trait_declaration_name,
            witness.impl_identity
        ));
        append_nested_trait_proofs(lines, &witness.nested_witnesses, depth + 1);
    }
}

pub(super) fn build_typecheck_violation_hover(
    report: &TypecheckReport,
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let violation = report.violations.iter().find(|violation| {
        violation.span.is_some_and(|span| {
            let start = span.start.min(span.end) as usize;
            let end = span.start.max(span.end) as usize;
            start <= offset && offset <= end
        })
    })?;
    let value = violation_markdown(violation);
    let span = violation.span?;
    Some(json!({
        "contents": { "kind": "markdown", "value": value },
        "range": span_to_lsp_range(span, source)
    }))
}

/// Builds a minimal hover response from a diagnostic.
pub(super) fn build_hover_result_from_diagnostics(
    diagnostics: &[Value],
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<Value> {
    let line = i64::from(line_zero_based) + 1;
    let character = i64::from(character_zero_based) + 1;
    for diagnostic in diagnostics {
        let Some(primary) = diagnostic.get("primary").and_then(Value::as_object) else {
            continue;
        };
        let (start_line, start_col, end_line, end_col) = diagnostic_coordinates(primary);

        let before_start = line < start_line || (line == start_line && character < start_col);
        let after_end = line > end_line || (line == end_line && character > end_col);
        if before_start || after_end {
            continue;
        }

        return Some(diagnostic_hover(
            diagnostic, start_line, start_col, end_line, end_col,
        ));
    }
    diagnostics
        .first()
        .map(build_hover_result_without_range_from_diagnostic)
}

/// Builds a hover response when a source range is unavailable.
pub(super) fn build_hover_result_without_range_from_diagnostic(diagnostic: &Value) -> Value {
    let message = diagnostic
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("診断情報は利用可能ですが詳細メッセージがありません。");
    let code_suffix = diagnostic
        .get("code")
        .and_then(Value::as_str)
        .map(|code| format!("\n\ncode: `{code}`"))
        .unwrap_or_default();
    json!({
        "contents": {
            "kind": "markdown",
            "value": format!("{message}{code_suffix}")
        }
    })
}

fn source_hover(
    source: &str,
    line: u32,
    character: u32,
    project: Option<(&ProjectContext, &DocumentStore, &str)>,
) -> Option<Value> {
    if let Some(name) = lsp_position_to_byte_offset(source, line, character)
        .and_then(|offset| crate::attribute_syntax::attribute_name(source, offset))
    {
        if !name.grouped {
            if let Some(hover) = super::attributes::build_attribute_hover(source, line, character) {
                return Some(hover);
            }
        } else if let Some(spec) = crate::attribute_registry::lookup_attribute(name.name) {
            return Some(json!({
                "contents": {"kind": "markdown", "value": super::attributes::attribute_documentation(spec)},
                "range": span_to_lsp_range(name.range, source)
            }));
        }
    }
    if let Some(hover) = build_bindgen_hover(source, line, character) {
        return Some(hover);
    }
    if let Some(hover) =
        build_resolved_canonical_profile_hover(source, line, character, |start, end, spelling| {
            let Some((project, documents, uri)) = project else {
                return false;
            };
            let Some(document) = documents.get(uri) else {
                return false;
            };
            let parsed = document.parse();
            if !parsed.syntax_accepted() {
                return false;
            }
            let Some(symbols) =
                project.inspect_local_symbols(documents, uri, &parsed, source, spelling)
            else {
                return false;
            };
            let mut references = symbols.primitive_references.iter().filter(|reference| {
                reference.span.start as usize == start && reference.span.end as usize == end
            });
            references.next().is_some() && references.next().is_none()
        })
    {
        return Some(hover);
    }
    if let Some(hover) = build_import_hover(source, line, character, project) {
        return Some(hover);
    }
    if let Some(hover) = build_std_parse_availability_hover(source, line, character) {
        return Some(hover);
    }
    if let Some(hover) = build_execution_graph_api_hover(source, line, character) {
        return Some(hover);
    }
    build_storage_api_hover(source, line, character)
}

fn build_bindgen_hover(source: &str, line: u32, character: u32) -> Option<Value> {
    if !source
        .lines()
        .any(|line| line == "// generated by reml-bindgen")
    {
        return None;
    }
    let name = extract_identifier_at_position(source, line, character)?;
    for entry in source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("// @reml-bindgen "))
    {
        let Ok(metadata) = serde_json::from_str::<Value>(entry) else {
            continue;
        };
        let Some(symbol) = metadata["symbol"].as_str() else {
            continue;
        };
        let internal = format!("ffi_c_{symbol}");
        if name != symbol
            && !name
                .strip_prefix(&internal)
                .is_some_and(|suffix| suffix.bytes().all(|ch| ch == b'_'))
        {
            continue;
        }
        let declaration = metadata["declaration"].as_str()?;
        let header = metadata["header"].as_str()?;
        let origin = metadata["line"]
            .as_u64()
            .map_or_else(|| header.to_owned(), |line| format!("{header}:{line}"));
        let mut contents =
            format!("C シンボル `{symbol}`\n\n```c\n{declaration}\n```\n\n宣言元 `{origin}`");
        if let Some(buffer) = metadata["buffer"].as_object() {
            let parameter = buffer.get("parameter")?.as_str()?;
            let length = buffer.get("length")?.as_str()?;
            let kind = buffer.get("kind")?.as_str()?;
            contents.push_str(&format!(
                "\n\n領域 `{parameter}` と長さ `{length}` （`{kind}`）"
            ));
        }
        if let Some(parameters) = metadata["borrowed_structs"].as_array() {
            let names = parameters
                .iter()
                .filter_map(Value::as_str)
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>();
            if !names.is_empty() {
                contents.push_str(&format!(
                    "\n\n呼び出し中だけ読み取り専用で借用する引数 {}",
                    names.join("、")
                ));
            }
        }
        return Some(json!({ "contents": { "kind": "markdown", "value": contents } }));
    }
    None
}

#[cfg(test)]
#[test]
fn bindgen_hover_preserves_declaration_and_buffer_contract() {
    let source = r#"// generated by reml-bindgen
// @reml-bindgen {"symbol":"sum_samples","declaration":"int (const uint16_t *, size_t)","header":"include/samples.h","line":22,"buffer":{"parameter":"samples","length":"count","kind":"read_only_slice"}}
fn ffi_c_sum_samples(samples: &[u16], count: size_t) -> i32;
"#;
    let hover = build_bindgen_hover(source, 2, 9).expect("生成した C 束縛のホバー");
    let markdown = hover["contents"]["value"].as_str().unwrap();
    assert!(markdown.contains("int (const uint16_t *, size_t)"));
    assert!(markdown.contains("include/samples.h:22"));
    assert!(markdown.contains("`samples` と長さ `count`"));
}

fn typecheck_hover(
    report: &TypecheckReport,
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    if let Some(hover) = super::propagation::hover(report, source, line, character) {
        return Some(hover);
    }
    if let Some(hover) = build_trait_proof_hover(report, source, line, character) {
        return Some(hover);
    }
    build_typecheck_violation_hover(report, source, line, character)
}

fn trait_proof_lines(witness: &crate::semantics::typed::TraitWitness) -> Vec<String> {
    let mut lines = vec![
        "**Trait proof**".to_string(),
        format!("- schema: `{}`", witness.schema),
        format!(
            "- goal: `{}` for `{}`",
            witness.trait_declaration_name, witness.self_type
        ),
        format!("- selected impl: `{}`", witness.impl_identity),
    ];
    if !witness.associated_type_slots.is_empty() {
        lines.push(format!(
            "- associated types: {}",
            witness
                .associated_type_slots
                .iter()
                .map(|slot| format!("`{} = {}`", slot.name, slot.implementation))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    append_nested_trait_proofs(&mut lines, &witness.nested_witnesses, 1);
    lines
}

fn violation_markdown(violation: &crate::typeck::TypecheckViolation) -> String {
    let mut value = format!("{}\n\ncode: `{}`", violation.message, violation.code);
    for note in &violation.notes {
        value.push_str("\n\n- ");
        value.push_str(&note.message);
        if let Some(requirement) = &note.trait_requirement {
            value.push_str(&format!(
                " (`{}` for `{}`)",
                requirement.trait_name, requirement.target
            ));
        }
        if let Some(cause) = &note.trait_cause {
            value.push_str(&format!("; cause: `{cause}`"));
        }
    }
    value
}

fn diagnostic_coordinates(primary: &serde_json::Map<String, Value>) -> (i64, i64, i64, i64) {
    let start_line = primary
        .get("start_line")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let start_col = primary
        .get("start_col")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let end_line = primary
        .get("end_line")
        .and_then(Value::as_i64)
        .unwrap_or(start_line);
    let end_col = primary
        .get("end_col")
        .and_then(Value::as_i64)
        .unwrap_or(start_col + 1);

    (start_line, start_col, end_line, end_col)
}

fn diagnostic_hover(
    diagnostic: &Value,
    start_line: i64,
    start_col: i64,
    end_line: i64,
    end_col: i64,
) -> Value {
    let message = diagnostic
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("診断情報は利用可能ですが詳細メッセージがありません。");
    let code_suffix = diagnostic
        .get("code")
        .and_then(Value::as_str)
        .map(|code| format!("\n\ncode: `{code}`"))
        .unwrap_or_default();
    let contents = format!("{message}{code_suffix}");
    let range = json!({
        "start": {
            "line": start_line.saturating_sub(1),
            "character": start_col.saturating_sub(1),
        },
        "end": {
            "line": end_line.saturating_sub(1),
            "character": end_col.saturating_sub(1),
        }
    });
    json!({
        "contents": {
            "kind": "markdown",
            "value": contents
        },
        "range": range
    })
}
