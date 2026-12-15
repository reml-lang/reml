//! Projects the shared manifest checks onto the open source and related TOML locations.
use super::build_publish_diagnostics_notification;
use super::project::{file_path, file_uri, ProjectContext};
use crate::diagnostic::json::{primary_map_from_span, LineIndex};
use crate::dsl_exports::{
    collect_dsl_export_targets, selected_export_names, validate_manifest_exports,
};
use crate::lsp::session::OpenDocument;
use crate::parser::ast::Module;
use crate::Span;
use reml_runtime_core::config::{decode_manifest, prepare_manifest};
use serde_json::{json, Value};
use std::{fs, ops::Range};
use toml_edit::{ImDocument, Item};

pub(super) fn publish_document_diagnostics(
    document: &OpenDocument,
    project: &ProjectContext,
    additional: Vec<Value>,
) -> Value {
    build_publish_diagnostics_notification(document, additional, |module| {
        collect(document, module, project)
    })
}

fn collect(document: &OpenDocument, module: &Module, project: &ProjectContext) -> Vec<Value> {
    let Some(source_path) = file_path(&document.uri) else {
        return Vec::new();
    };
    let Some(scope) = project.package_scope(&source_path) else {
        return Vec::new();
    };
    let manifest_path = scope.join("reml.toml");
    let Ok(text) = fs::read_to_string(&manifest_path) else {
        return Vec::new();
    };
    let Ok(manifest) = decode_manifest(&text, &manifest_path).and_then(prepare_manifest) else {
        return Vec::new();
    };
    let selected = selected_export_names(&manifest, &source_path);
    if selected.is_empty() {
        return Vec::new();
    }

    let source_index = LineIndex::new(&document.text);
    let manifest_index = LineIndex::new(&text);
    let parsed_toml = ImDocument::parse(text.as_str()).ok();
    let manifest_uri = file_uri(&manifest_path);
    let mut diagnostics = validate_manifest_exports(&manifest, &source_path, module);
    for diagnostic in &mut diagnostics {
        let source_span = &diagnostic["extensions"]["manifest.source_declaration"]["span"];
        let offset = |key| {
            source_span[key]
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
        };
        let span = Span::new(offset("start").unwrap_or(0), offset("end").unwrap_or(0));
        diagnostic["primary"] = Value::Object(primary_map_from_span(
            span,
            &source_index,
            &source_path,
            &document.text,
        ));
        let key_path = diagnostic["extensions"]["config"]["key_path"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        if let (Some(uri), Some(toml)) = (&manifest_uri, &parsed_toml) {
            let span = manifest_span(toml, &key_path).unwrap_or(0..0);
            diagnostic["extensions"]["lsp.related_information"] = json!([{
                "location": {
                    "uri": uri,
                    "range": {
                        "start": position(&manifest_index, &text, span.start),
                        "end": position(&manifest_index, &text, span.end),
                    },
                },
                "message": format!("マニフェストの `{}`", key_path.join(".")),
            }]);
        }
    }

    let span = collect_dsl_export_targets(module)
        .into_iter()
        .filter(|(name, target)| selected.contains(name.as_str()) && target.has_dsl_export)
        .map(|(_, target)| target.span)
        .min_by_key(|span| span.start);
    if let Some(span) = span {
        diagnostics.push(json!({
            "code": "dsl.execution.environment_unverified",
            "domain": "config",
            "severity": "info",
            "stage": "preflight",
            "message": "このDSLを実行する環境の権限、Stage、資源上限は未確認です。",
            "primary": primary_map_from_span(span, &source_index, &source_path, &document.text),
        }));
    }
    diagnostics
}

fn manifest_span(document: &ImDocument<&str>, key_path: &[&str]) -> Option<Range<usize>> {
    let [section, name, field, rest @ ..] = key_path else {
        return None;
    };
    let entry = document
        .get(section)?
        .as_table_like()?
        .get(name)?
        .as_table_like()?;
    let item = entry.get(field)?;
    if let [export, "signature", field] = rest {
        return export_signature_span(item, export, field).or_else(|| item.span());
    }
    item.span()
}

fn export_signature_span(item: &Item, export: &str, field: &str) -> Option<Range<usize>> {
    if let Some(exports) = item.as_array() {
        let entry = exports
            .iter()
            .filter_map(|value| value.as_inline_table())
            .find(|entry| entry.get("name").and_then(|name| name.as_str()) == Some(export))?;
        return entry
            .get("signature")?
            .as_inline_table()?
            .get(field)?
            .span();
    }
    let entry = item
        .as_array_of_tables()?
        .iter()
        .find(|entry| entry.get("name").and_then(Item::as_str) == Some(export))?;
    entry.get("signature")?.as_table_like()?.get(field)?.span()
}

fn position(index: &LineIndex, text: &str, offset: usize) -> Value {
    let (line, column) = index.line_col(offset);
    let character = index.utf16_column(text, line as usize - 1, column as usize - 1);
    json!({"line": line - 1, "character": character.unwrap_or(0)})
}
