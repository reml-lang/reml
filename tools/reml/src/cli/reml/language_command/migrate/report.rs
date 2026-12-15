//! Borrows or copies the seven report inputs, leaving their ownership at the migrate entry point.
use serde_json::Value;
use std::path::Path;

pub(super) fn build(
    source_path: &Path,
    source_sha256: &str,
    profile_id: &str,
    profile_version: u32,
    parse_complete: bool,
    occurrences: &[Value],
    fixit_safe: usize,
) -> Value {
    serde_json::json!({
        "schema": "reml.canonical-migration-report/1",
        "profileId": profile_id,
        "profileVersion": profile_version,
        "source": {
            "path": source_path.to_string_lossy(),
            "sha256": source_sha256,
        },
        "parseComplete": parse_complete,
        "status": if occurrences.is_empty() { "canonical" } else { "migration_required" },
        "summary": {
            "occurrences": occurrences.len(),
            "fixitSafe": fixit_safe,
            "manualOrSemantic": occurrences.len().saturating_sub(fixit_safe),
        },
        "occurrences": occurrences,
    })
}
