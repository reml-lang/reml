//! Pure diagnostic envelope retains code, severity and owned message.
pub(in super::super) fn test_report_diagnostic(code: &str, message: String) -> serde_json::Value {
    serde_json::json!({"code": code, "severity": "Error", "message": message})
}
