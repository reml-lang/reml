//! Removes cached entries, appends audit data, then writes output while owning root, removals, and file.
use super::super::{command_failed, fail};
use reml_execution::toolchain::prune_toolchain_cache;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

pub(super) fn run(
    cache_root: Option<PathBuf>,
    keep_latest: usize,
    audit_log: Option<PathBuf>,
    output: &str,
) {
    let root = cache_root.unwrap_or_else(|| fail("toolchain.cache_root.missing".into()));
    let removed =
        prune_toolchain_cache(&root, keep_latest).unwrap_or_else(|error| command_failed(error));
    if let Some(path) = audit_log {
        let event = serde_json::json!({
            "schema":"reml.cli-audit/1",
            "command":"toolchain.prune",
            "cache_root":root,
            "removed":removed
        });
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap_or_else(|error| command_failed(error.to_string()));
        writeln!(file, "{event}").unwrap_or_else(|error| command_failed(error.to_string()));
    }
    if output == "json" {
        println!("{}", serde_json::json!({"removed":removed}));
    } else {
        println!("removed {} cache entries", removed.len());
    }
}
