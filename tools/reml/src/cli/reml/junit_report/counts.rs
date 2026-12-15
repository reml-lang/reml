//! Three original ordered scans only borrow the already cloned case slice.
pub(super) struct Counts {
    pub(super) failures: usize,
    pub(super) errors: usize,
    pub(super) skipped: usize,
}

pub(super) fn counts(cases: &[serde_json::Value]) -> Counts {
    let failures = cases
        .iter()
        .filter(|case| {
            matches!(
                case["status"].as_str(),
                Some("failed" | "unsupported_operation" | "capability_denied")
            )
        })
        .count();
    let errors = cases
        .iter()
        .filter(|case| {
            matches!(
                case["status"].as_str(),
                Some(
                    "infrastructure_error"
                        | "target_failure"
                        | "registry_error"
                        | "artifact_invalid"
                        | "engine_error"
                )
            )
        })
        .count();
    let skipped = cases
        .iter()
        .filter(|case| case["status"] == "skipped")
        .count();
    Counts {
        failures,
        errors,
        skipped,
    }
}
