//! Reference implementation for import, trait, and diagnostic hover.
use super::diagnostics::collect_parser_diagnostics_json;
use super::LspServerState;
use super::{
    build_attribute_hover, build_canonical_profile_hover, build_execution_graph_api_hover,
    build_std_parse_availability_hover, byte_offset_to_lsp_character, identifier_byte_range_at,
    lsp_position_to_byte_offset, parse_lsp_module, span_to_lsp_range,
};
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::HoverParams;
use crate::parser::ast::UseTree;
use crate::parser::ParserDriver;
use crate::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use serde_json::{json, Value};

pub(super) fn build_hover_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Ok(params) = serde_json::from_value::<HoverParams>(params) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    if let Some(hover) = build_attribute_hover(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(hover) = build_canonical_profile_hover(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(hover) = build_static_item_import_hover(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(hover) = build_std_parse_availability_hover(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(hover) = build_execution_graph_api_hover(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        return JsonRpcResponse::success(id, hover);
    }
    if let Some(module) = parse_lsp_module(&document.text) {
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        if let Some(hover) = build_trait_proof_hover(
            &report,
            &document.text,
            params.position.line,
            params.position.character,
        ) {
            return JsonRpcResponse::success(id, hover);
        }
        if let Some(hover) = build_typecheck_violation_hover(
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

pub(super) fn build_static_item_import_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let (start, end) = identifier_byte_range_at(source, offset)?;
    let local_name = source.get(start..end)?;
    let module = ParserDriver::parse(source).value?;
    let canonical_path = module
        .uses
        .iter()
        .find_map(|declaration| match &declaration.tree {
            UseTree::Item {
                path, item, alias, ..
            } if alias.as_ref().unwrap_or(item).name == local_name => Some(format!(
                "{}.{}",
                path.render().trim_start_matches("::"),
                item.name
            )),
            UseTree::StaticItems { path, items } => items.iter().find_map(|item| {
                let name = item.name.as_ref()?;
                (item.alias.as_ref().unwrap_or(name).name == local_name)
                    .then(|| format!("{}.{}", path.render().trim_start_matches("::"), name.name))
            }),
            _ => None,
        })?;
    let entry = reml_contracts::stdlib_api::manifest()
        .entries
        .into_iter()
        .find(|entry| entry.source_path == canonical_path)?;
    let id = entry.id()?;
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!(
                "**Imported static callable**\n\n- local: `{local_name}`\n- definition: `{canonical_path}`\n- package: `builtin`\n- stable API ID: `{}`",
                id.0
            )
        },
        "range": {
            "start": { "line": line, "character": byte_offset_to_lsp_character(source, line, start)? },
            "end": { "line": line, "character": byte_offset_to_lsp_character(source, line, end)? }
        }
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
    let span = violation.span?;
    Some(json!({
        "contents": { "kind": "markdown", "value": value },
        "range": span_to_lsp_range(span, source)
    }))
}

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

        let before_start = line < start_line || (line == start_line && character < start_col);
        let after_end = line > end_line || (line == end_line && character > end_col);
        if before_start || after_end {
            continue;
        }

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
        return Some(json!({
            "contents": {
                "kind": "markdown",
                "value": contents
            },
            "range": range
        }));
    }
    diagnostics
        .first()
        .map(build_hover_result_without_range_from_diagnostic)
}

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
