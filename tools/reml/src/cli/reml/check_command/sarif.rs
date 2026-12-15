//! Pure full-envelope projection; retain the original code/type/severity fallbacks.
pub(super) fn from_envelope(envelope: &serde_json::Value) -> serde_json::Value {
    let results: Vec<_> = envelope
        .get("diagnostics")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .map(|diagnostic| {
            let rule_id = diagnostic
                .get("code")
                .and_then(serde_json::Value::as_str)
                .or_else(|| diagnostic.get("codes").and_then(serde_json::Value::as_array).and_then(|codes| codes.first()).and_then(serde_json::Value::as_str))
                .unwrap_or("reml.unknown");
            let message = diagnostic.get("message").and_then(serde_json::Value::as_str).unwrap_or("Reml diagnostic");
            let severity = diagnostic.get("severity").and_then(serde_json::Value::as_str).unwrap_or("error").to_ascii_lowercase();
            serde_json::json!({
                "ruleId": rule_id,
                "level": match severity.as_str() { "warning" => "warning", "info" | "note" => "note", _ => "error" },
                "message": {"text": message}
            })
        })
        .collect();
    serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {"driver": {"name": "Reml", "informationUri": "https://reml.dev"}},
            "results": results
        }]
    })
}
