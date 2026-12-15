//! Thirteen reference functions for fix candidates and ranges, retained for comparison during the production refactor.
use super::implementation::impl_item_name_span;
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::symbol_lookup::scan_identifier_words;
use super::*;
use crate::lsp::session::Range;
use crate::parser::ast::{DeclKind, ImplDecl, Module, TraitItemKind, UseTree};
use crate::typeck::TypecheckReport;
use reml_syntax::diagnostic::{DiagnosticFixIt, FixItTarget};
use serde_json::Map;
pub(super) fn build_single_text_workspace_edit(
    uri: &str,
    range: Value,
    new_text: impl Into<String>,
) -> Value {
    let mut changes = Map::new();
    changes.insert(
        uri.to_string(),
        json!([{
            "range": range,
            "newText": new_text.into(),
        }]),
    );
    json!({ "changes": changes })
}

pub(super) fn diagnostic_intersects_lsp_range(diagnostic: &Value, range: Range) -> bool {
    let Some(diagnostic_range) = diagnostic_lsp_range(diagnostic) else {
        return false;
    };
    let diagnostic_start = lsp_range_position_tuple(&diagnostic_range, "start");
    let diagnostic_end = lsp_range_position_tuple(&diagnostic_range, "end");
    let request_start = (
        u64::from(range.start.line),
        u64::from(range.start.character),
    );
    let request_end = (u64::from(range.end.line), u64::from(range.end.character));
    if request_start == request_end {
        return request_start >= diagnostic_start && request_start <= diagnostic_end;
    }
    diagnostic_start <= request_end && request_start <= diagnostic_end
}

pub(super) fn diagnostic_lsp_range(diagnostic: &Value) -> Option<Value> {
    let primary = diagnostic.get("primary")?.as_object()?;
    let start_line = primary
        .get("start_line")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .saturating_sub(1);
    let start_col = primary
        .get("start_col")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .saturating_sub(1);
    let end_line = primary
        .get("end_line")
        .and_then(Value::as_u64)
        .unwrap_or(start_line + 1)
        .saturating_sub(1);
    let end_col = primary
        .get("end_col")
        .and_then(Value::as_u64)
        .unwrap_or(start_col + 1)
        .saturating_sub(1);
    Some(json!({
        "start": { "line": start_line, "character": start_col },
        "end": { "line": end_line, "character": end_col },
    }))
}

pub(super) fn lsp_range_position_tuple(range: &Value, endpoint: &str) -> (u64, u64) {
    let position = range.get(endpoint);
    let line = position
        .and_then(|position| position.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let character = position
        .and_then(|position| position.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (line, character)
}

pub(super) fn build_canonical_compatibility_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if diagnostic.get("code").and_then(Value::as_str)
        != Some("language.canonical.compatibility_spelling")
    {
        return Vec::new();
    }
    let Some(canonical) = diagnostic.pointer("/extensions/canonicalSyntax") else {
        return Vec::new();
    };
    if canonical.get("fixitSafe").and_then(Value::as_bool) != Some(true) {
        return Vec::new();
    }
    let Some(replacement) = canonical
        .get("canonicalReplacement")
        .and_then(Value::as_str)
    else {
        return Vec::new();
    };
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let position = |endpoint: &str| {
        let position = range.get(endpoint)?;
        let line = u32::try_from(position.get("line")?.as_u64()?).ok()?;
        let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
        lsp_position_to_byte_offset(&document.text, line, character)
    };
    let Some((start, end)) = position("start").zip(position("end")) else {
        return Vec::new();
    };
    let Ok(start) = u32::try_from(start) else {
        return Vec::new();
    };
    let Ok(end) = u32::try_from(end) else {
        return Vec::new();
    };
    let fixit = DiagnosticFixIt::replace(Span::new(start, end), replacement);
    let Some(edit) =
        validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)
    else {
        return Vec::new();
    };
    let profile = crate::lsp::canonical_profile().profile();
    let spelling = canonical
        .get("spelling")
        .and_then(Value::as_str)
        .unwrap_or("compatibility spelling");
    vec![json!({
        "title": format!("Replace `{spelling}` with canonical `{replacement}`"),
        "kind": "quickfix.reml.canonical",
        "isPreferred": true,
        "diagnostics": [convert_to_lsp_diagnostic_for_action(diagnostic)],
        "edit": edit,
        "data": {
            "profileId": profile.profile_id,
            "profileVersion": profile.version,
            "compatibilityEntryId": canonical.get("compatibilityEntryId"),
            "canonicalEntryId": canonical.get("canonicalEntryId"),
            "documentVersion": document.version,
        }
    })]
}

pub(super) fn build_use_conflict_alias_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if diagnostic.get("code").and_then(Value::as_str) != Some("language.use.name_conflict") {
        return Vec::new();
    }
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let offset = |endpoint: &str| {
        let position = range.get(endpoint)?;
        lsp_position_to_byte_offset(
            &document.text,
            u32::try_from(position.get("line")?.as_u64()?).ok()?,
            u32::try_from(position.get("character")?.as_u64()?).ok()?,
        )
    };
    let Some((start, end)) = offset("start").zip(offset("end")) else {
        return Vec::new();
    };
    let Some(module) = ParserDriver::parse(&document.text).value else {
        return Vec::new();
    };
    let Some((definition_name, owner, has_alias)) =
        module
            .uses
            .iter()
            .find_map(|declaration| match &declaration.tree {
                UseTree::Item {
                    path, item, alias, ..
                } => {
                    let binding = alias.as_ref().unwrap_or(item);
                    (binding.span.start as usize == start && binding.span.end as usize == end).then(
                        || {
                            (
                                item.name.clone(),
                                path.render().trim_start_matches("::").to_string(),
                                alias.is_some(),
                            )
                        },
                    )
                }
                UseTree::StaticItems { path, items } => items.iter().find_map(|item| {
                    let definition = item.name.as_ref()?;
                    let binding = item.alias.as_ref().unwrap_or(definition);
                    (binding.span.start as usize == start && binding.span.end as usize == end).then(
                        || {
                            (
                                definition.name.clone(),
                                path.render().trim_start_matches("::").to_string(),
                                item.alias.is_some(),
                            )
                        },
                    )
                }),
                _ => None,
            })
    else {
        return Vec::new();
    };
    let mut alias = format!("{definition_name}_item");
    let words = document
        .text
        .lines()
        .flat_map(scan_identifier_words)
        .map(|(_, word)| word)
        .collect::<std::collections::BTreeSet<_>>();
    let mut suffix = 2usize;
    while words.contains(alias.as_str()) {
        alias = format!("{definition_name}_item{suffix}");
        suffix += 1;
    }
    let replacement = if has_alias {
        alias.clone()
    } else {
        format!("{definition_name} as {alias}")
    };
    let Ok(start) = u32::try_from(start) else {
        return Vec::new();
    };
    let Ok(end) = u32::try_from(end) else {
        return Vec::new();
    };
    let fixit = DiagnosticFixIt::replace(Span::new(start, end), replacement);
    let Some(edit) =
        validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)
    else {
        return Vec::new();
    };
    let canonical_path = format!("{owner}.{definition_name}");
    let std_api_id = reml_contracts::stdlib_api::manifest()
        .entries
        .into_iter()
        .find(|entry| entry.source_path == canonical_path)
        .and_then(|entry| entry.id());
    let profile = crate::lsp::canonical_profile().profile();
    vec![json!({
        "title": format!("Import `{definition_name}` as `{alias}`"),
        "kind": "quickfix.reml.staticImportAlias",
        "isPreferred": true,
        "diagnostics": [convert_to_lsp_diagnostic_for_action(diagnostic)],
        "edit": edit,
        "data": {
            "definitionPath": canonical_path,
            "stdApiId": std_api_id,
            "documentVersion": document.version,
            "profileId": profile.profile_id,
            "profileVersion": profile.version
        }
    })]
}

pub(super) fn build_expected_token_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let Some(alternatives) = diagnostic
        .get("expected")
        .and_then(|expected| expected.get("alternatives"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let start = range.get("start");
    let line = start
        .and_then(|position| position.get("line"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let character = start
        .and_then(|position| position.get("character"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let Some(offset) = line
        .zip(character)
        .and_then(|(line, character)| lsp_position_to_byte_offset(&document.text, line, character))
        .and_then(|offset| u32::try_from(offset).ok())
    else {
        return Vec::new();
    };
    alternatives
        .iter()
        .filter_map(|alternative| {
            alternative
                .get("label")
                .and_then(Value::as_str)
                .and_then(code_action_insert_text_for_expected_label)
        })
        .take(5)
        .filter_map(|insert_text| {
            let fixit = DiagnosticFixIt::insert(Span::new(offset, offset), insert_text.clone());
            let edit =
                validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)?;
            Some(json!({
                "title": format!("Insert `{insert_text}`"),
                "kind": "quickfix",
                "edit": edit,
            }))
        })
        .collect()
}

pub(super) fn build_missing_trait_item_code_actions(
    document: &OpenDocument,
    module: &Module,
    report: &TypecheckReport,
    requested_range: Range,
) -> Vec<Value> {
    if !report.violations.iter().any(|violation| {
        matches!(
            violation.code,
            "typeclass.impl.method_missing"
                | "typeclass.impl.associated_const_missing"
                | "typeclass.impl.associated_type_missing"
        )
    }) {
        return Vec::new();
    }
    let Some(request_start) = lsp_position_to_byte_offset(
        &document.text,
        requested_range.start.line,
        requested_range.start.character,
    ) else {
        return Vec::new();
    };
    let request_end = lsp_position_to_byte_offset(
        &document.text,
        requested_range.end.line,
        requested_range.end.character,
    )
    .unwrap_or(request_start);
    let traits = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(trait_decl) => Some((trait_decl.name.name.as_str(), trait_decl)),
            _ => None,
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut actions = Vec::new();
    for decl in &module.decls {
        let DeclKind::Impl(impl_decl) = &decl.kind else {
            continue;
        };
        let impl_start = impl_decl.span.start.min(impl_decl.span.end) as usize;
        let impl_end = impl_decl.span.start.max(impl_decl.span.end) as usize;
        if request_end < impl_start || impl_end < request_start {
            continue;
        }
        let Some(trait_ref) = &impl_decl.trait_ref else {
            continue;
        };
        let Some(trait_decl) = traits.get(trait_ref.name.name.as_str()) else {
            continue;
        };
        let present = impl_decl
            .items
            .iter()
            .filter_map(impl_item_name_span)
            .map(|(name, _)| name)
            .collect::<std::collections::BTreeSet<_>>();
        let Some(insert_offset) = impl_closing_brace_offset(&document.text, impl_decl) else {
            continue;
        };
        let replacements = trait_decl
            .generics
            .iter()
            .zip(&trait_ref.args)
            .map(|(generic, argument)| (generic.name.as_str(), argument.render()))
            .chain(std::iter::once(("Self", impl_decl.target.render())))
            .collect::<std::collections::BTreeMap<_, _>>();
        for item in &trait_decl.items {
            let (item_name, diagnostic_code, rendered_item) = match &item.kind {
                TraitItemKind::Function {
                    signature,
                    default_body,
                } if default_body.is_none() => {
                    let method_name = signature.name.name.clone();
                    let rendered_signature =
                        replace_identifier_tokens(&signature.render(), &replacements);
                    (
                        method_name.clone(),
                        "typeclass.impl.method_missing",
                        format!(
                            "{rendered_signature} {{\n    panic(\"TODO: implement {}::{}\")\n  }}",
                            trait_decl.name.name, method_name
                        ),
                    )
                }
                TraitItemKind::AssociatedConst {
                    name,
                    type_annotation,
                    default,
                    ..
                } if default.is_none() => (
                    name.name.clone(),
                    "typeclass.impl.associated_const_missing",
                    format!(
                        "const {}: {} = panic(\"TODO: implement {}::{}\")",
                        name.name,
                        replace_identifier_tokens(&type_annotation.render(), &replacements),
                        trait_decl.name.name,
                        name.name
                    ),
                ),
                TraitItemKind::AssociatedType { name, default, .. } if default.is_none() => (
                    name.name.clone(),
                    "typeclass.impl.associated_type_missing",
                    format!("type {} = ()", name.name),
                ),
                _ => continue,
            };
            if present.contains(item_name.as_str()) {
                continue;
            }
            let new_text = format!("\n  {rendered_item}\n");
            actions.push(json!({
                "title": format!("Implement missing trait item `{}`", item_name),
                "kind": "quickfix.reml.trait.missingItem",
                "diagnostics": [{
                    "code": diagnostic_code,
                    "message": format!("missing {}::{}", trait_decl.name.name, item_name),
                    "range": span_to_lsp_range(impl_decl.span, &document.text)
                }],
                "edit": build_single_text_workspace_edit(
                    &document.uri,
                    span_to_lsp_range(Span::new(insert_offset, insert_offset), &document.text),
                    new_text,
                )
            }));
        }
    }
    actions
}

pub(super) fn validated_fixit_workspace_edit(
    document: &OpenDocument,
    producer_source_id: &str,
    producer_version: i64,
    fixit: &DiagnosticFixIt,
) -> Option<Value> {
    let validated = fixit
        .validate_for_target(
            producer_source_id,
            producer_version,
            FixItTarget {
                source_id: &document.uri,
                version: document.version,
                source: &document.text,
            },
        )
        .ok()?;
    let replacement = validated.fixit().text().unwrap_or_default();
    Some(json!({
        "documentChanges": [{
            "textDocument": {
                "uri": validated.source_id(),
                "version": validated.version(),
            },
            "edits": [{
                "range": span_to_lsp_range(validated.fixit().span(), &document.text),
                "newText": replacement,
            }]
        }]
    }))
}

pub(super) fn code_action_insert_text_for_expected_label(label: &str) -> Option<String> {
    let trimmed = label.trim().trim_matches('`').trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("identifier")
        || trimmed.eq_ignore_ascii_case("expression")
        || trimmed.len() > 24
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub(super) fn convert_to_lsp_diagnostic_for_action(diagnostic: &Value) -> Value {
    json!({
        "range": diagnostic_lsp_range(diagnostic).unwrap_or_else(|| json!({
            "start": {"line": 0, "character": 0},
            "end": {"line": 0, "character": 0}
        })),
        "severity": 2,
        "code": diagnostic.get("code").cloned().unwrap_or(Value::Null),
        "source": "reml",
        "message": diagnostic.get("message").cloned().unwrap_or_else(|| Value::String(
            "compatibility spelling".into()
        )),
    })
}

pub(super) fn impl_closing_brace_offset(source: &str, impl_decl: &ImplDecl) -> Option<u32> {
    let start = impl_decl.span.start.min(impl_decl.span.end) as usize;
    let end = (impl_decl.span.start.max(impl_decl.span.end) as usize).min(source.len());
    let relative = source.get(start..end)?.rfind('}')?;
    u32::try_from(start + relative).ok()
}

pub(super) fn replace_identifier_tokens(
    text: &str,
    replacements: &std::collections::BTreeMap<&str, String>,
) -> String {
    let mut output = String::with_capacity(text.len());
    let mut token = String::new();
    let flush = |token: &mut String, output: &mut String| {
        if token.is_empty() {
            return;
        }
        output.push_str(
            replacements
                .get(token.as_str())
                .map(String::as_str)
                .unwrap_or(token.as_str()),
        );
        token.clear();
    };
    for character in text.chars() {
        if character.is_alphanumeric() || character == '_' {
            token.push(character);
        } else {
            flush(&mut token, &mut output);
            output.push(character);
        }
    }
    flush(&mut token, &mut output);
    output
}
