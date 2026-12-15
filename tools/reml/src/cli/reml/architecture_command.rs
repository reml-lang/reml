//! Controls architecture command order and owns the policy, input bytes, and report.
mod arguments;
mod collection;
mod output;
use super::fail;
use reml_syntax::architecture::{ArchitectureDecisionStatus, ArchitecturePolicy};
use std::fs;

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        policy_path,
        root,
        output,
        now,
    } = arguments::parse(args);
    let policy_bytes = fs::read(&policy_path).unwrap_or_else(|error| {
        fail(format!(
            "architecture.policy.unavailable: {}: {error}",
            policy_path.display()
        ))
    });
    let policy: ArchitecturePolicy = serde_json::from_slice(&policy_bytes)
        .unwrap_or_else(|error| fail(format!("architecture.policy.invalid: {error}")));
    let report = collection::evaluate(&root, &policy, now);
    output::emit(&report, output);
    std::process::exit(if report.status == ArchitectureDecisionStatus::Pass {
        0
    } else {
        1
    });
}
