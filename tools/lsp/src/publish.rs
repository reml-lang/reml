//! 診断データを LSP の UTF-16 範囲に変換する。
use crate::LocalizationKey;
use reml_runtime_core::{
    diagnostic_catalog::resolve_catalog, ensure::DiagnosticSeverity as Severity,
};
use reml_syntax::diagnostic::json::LineIndex;
use serde_json::{json, Map, Value};

/// Builds the payload for a `textDocument/publishDiagnostics` notification.
pub fn build_lsp_publish_diagnostics(uri: &str, diagnostics: &[Value], version: i64) -> Value {
    build_lsp_notification(uri, diagnostics, version, None)
}

/// Publishes diagnostics whose byte positions refer to the supplied document snapshot.
pub fn build_lsp_diagnostics_for_source(
    uri: &str,
    diagnostics: &[Value],
    version: i64,
    source: &str,
) -> Value {
    let line_index = LineIndex::new(source);
    build_lsp_notification(uri, diagnostics, version, Some((source, &line_index)))
}

fn build_lsp_notification(
    uri: &str,
    diagnostics: &[Value],
    version: i64,
    source: Option<(&str, &LineIndex)>,
) -> Value {
    let diagnostics = diagnostics
        .iter()
        .map(|diag| convert_to_lsp_diagnostic(diag, source))
        .collect::<Vec<_>>();
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics,
            "version": version,
        }
    })
}

pub fn project_catalog_metadata(mut diag: Value) -> Value {
    let Some(map) = diag.as_object_mut() else {
        return diag;
    };
    let Some(code) = map.get("code").and_then(Value::as_str).map(str::to_owned) else {
        return diag;
    };
    let Some(catalog_name) = map.get("domain").and_then(Value::as_str).map(str::to_owned) else {
        return diag;
    };
    let Some(template) = resolve_catalog(&catalog_name, &code) else {
        return diag;
    };

    if let Some(docs_url) = template.docs_url.clone() {
        map.entry("docs_url".to_string())
            .or_insert_with(|| Value::String(docs_url));
    }

    let mut catalog = Map::new();
    catalog.insert("name".to_string(), Value::String(catalog_name));
    catalog.insert(
        "default_message".to_string(),
        Value::String(template.default_message),
    );
    catalog.insert(
        "default_severity".to_string(),
        Value::String(severity_label(template.default_severity).to_string()),
    );
    catalog.insert(
        "default_domain".to_string(),
        Value::String(template.default_domain),
    );
    catalog.insert(
        "docs_url".to_string(),
        template.docs_url.map(Value::String).unwrap_or(Value::Null),
    );
    map.insert("catalog".to_string(), Value::Object(catalog));
    diag
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
        Severity::Hint => "hint",
    }
}

/// Converts a CLI diagnostic to the LSP representation.
pub fn convert_to_lsp_diagnostic(diag: &Value, source: Option<(&str, &LineIndex)>) -> Value {
    let diag = project_catalog_metadata(diag.clone());
    let severity = diag
        .get("severity")
        .and_then(|value| value.as_str())
        .unwrap_or("error");
    let severity_value = match severity {
        "warning" => 2,
        "info" => 3,
        "hint" => 4,
        _ => 1,
    };
    let message = diag
        .get("message")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let code = diag.get("code").cloned().unwrap_or(Value::Null);
    let range = lsp_range_from_primary(diag.get("primary"), source);
    let structured_hints = diag
        .get("structured_hints")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let localization = LocalizationKey::from_diagnostic(&diag).to_value();
    let mut data = Map::new();
    data.insert("diagnostic".to_string(), diag.clone());
    data.insert("structured_hints".to_string(), structured_hints);
    if let Some(docs_url) = diag.get("docs_url").cloned() {
        data.insert("docs_url".to_string(), docs_url);
    }
    if let Some(catalog) = diag.get("catalog").cloned() {
        data.insert("catalog".to_string(), catalog);
    }
    if !localization.is_null() {
        data.insert("localization".to_string(), localization);
    }
    let mut result = json!({
        "range": range,
        "severity": severity_value,
        "code": code,
        "source": "reml_frontend",
        "message": message,
        "data": Value::Object(data),
    });
    if let Some(related) = diag.pointer("/extensions/lsp.related_information") {
        result["relatedInformation"] = related.clone();
    }
    result
}

/// Builds an LSP range from the diagnostic's primary location.
fn lsp_range_from_primary(primary: Option<&Value>, source: Option<(&str, &LineIndex)>) -> Value {
    if let Some(Value::Object(map)) = primary {
        let start_line = map
            .get("start_line")
            .and_then(|value| value.as_i64())
            .unwrap_or(1)
            .saturating_sub(1);
        let start_col = map
            .get("start_col")
            .and_then(|value| value.as_i64())
            .unwrap_or(1)
            .saturating_sub(1);
        let end_line = map
            .get("end_line")
            .and_then(|value| value.as_i64())
            .unwrap_or(start_line + 1)
            .saturating_sub(1);
        let end_col = map
            .get("end_col")
            .and_then(|value| value.as_i64())
            .unwrap_or(start_col + 1)
            .saturating_sub(1);
        let (start_character, end_character) = match source {
            Some((text, index)) => (
                utf16_character(text, index, start_line, start_col).unwrap_or(0),
                utf16_character(text, index, end_line, end_col).unwrap_or(0),
            ),
            None => (start_col, end_col),
        };
        return json!({
            "start": { "line": start_line, "character": start_character },
            "end": { "line": end_line, "character": end_character },
        });
    }
    json!({
        "start": { "line": 0, "character": 0 },
        "end": { "line": 0, "character": 0 },
    })
}

/// Translates a zero-based UTF-8 byte column into UTF-16 code units.
fn utf16_character(source: &str, index: &LineIndex, line: i64, column: i64) -> Option<i64> {
    index
        .utf16_column(
            source,
            usize::try_from(line).ok()?,
            usize::try_from(column).ok()?,
        )
        .map(i64::from)
}
