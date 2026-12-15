//! Case ownership remains with the coordinator; escaped name drops before the case.
use super::xml_escape;

pub(super) fn append(xml: &mut String, case: &serde_json::Value) {
    let name = xml_escape(case["name"].as_str().unwrap_or("unknown"));
    xml.push_str(&format!("  <testcase name=\"{name}\">"));
    match case["status"].as_str() {
        Some("failed") => xml.push_str("<failure message=\"test diagnostics\"/>"),
        Some("unsupported_operation") => {
            xml.push_str("<failure message=\"engine operation unsupported\"/>")
        }
        Some("infrastructure_error") => xml.push_str("<error message=\"test infrastructure\"/>"),
        Some("target_failure") => xml.push_str("<error message=\"target failure\"/>"),
        Some("registry_error") => xml.push_str("<error message=\"operation registry\"/>"),
        Some("artifact_invalid") => xml.push_str("<error message=\"invalid artifact\"/>"),
        Some("engine_error") => xml.push_str("<error message=\"engine contract\"/>"),
        Some("capability_denied") => xml.push_str("<failure message=\"capability denied\"/>"),
        Some("skipped") => xml.push_str("<skipped/>"),
        _ => {}
    }
    xml.push_str("</testcase>\n");
}
