//! Records incomplete project collection in the graph before evaluation.
use super::super::fail;
use reml_execution::architecture::collect_project_architecture;
use reml_syntax::architecture::{ArchitecturePolicy, ArchitectureReport};
use std::path::Path;

pub(super) fn evaluate(root: &Path, policy: &ArchitecturePolicy, now: u64) -> ArchitectureReport {
    collect_project_architecture(root)
        .unwrap_or_else(|error| fail(error))
        .evaluate(policy, now)
}
