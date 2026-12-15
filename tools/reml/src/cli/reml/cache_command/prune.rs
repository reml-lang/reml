//! Prunes the borrowed cache by age before size and displays the existing entry counts and total size.
use super::super::fail;
use reml_execution::cache::CompileCache;
use std::time::Duration;

pub(super) fn run(cache: &CompileCache, max_age_hours: u64, max_bytes: u64) {
    let age_removed = cache
        .prune_older_than(Duration::from_secs(max_age_hours.saturating_mul(3_600)))
        .unwrap_or_else(|error| fail(error.to_string()));
    let size_removed = cache
        .prune_to_size(max_bytes)
        .unwrap_or_else(|error| fail(error.to_string()));
    println!(
        "{}",
        serde_json::json!({
            "age_removed": age_removed,
            "size_removed": size_removed,
            "total_size_bytes": cache.total_size_bytes().unwrap_or_else(|error| fail(error.to_string())),
        })
    );
}
