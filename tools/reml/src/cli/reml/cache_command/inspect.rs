//! Inspects the borrowed cache, computes total size, and writes JSON while owning the entries and output.
use super::super::fail;
use reml_execution::cache::CompileCache;

pub(super) fn run(cache: &CompileCache) {
    let entries = cache
        .inspect()
        .unwrap_or_else(|error| fail(error.to_string()));
    let output = serde_json::json!({
        "entries": entries,
        "total_size_bytes": cache.total_size_bytes().unwrap_or_else(|error| fail(error.to_string())),
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
}
