//! Preserve the original command decision and owned forwarding Vec through process exit.
use super::subsystem::run as run_internal_tool;

pub(super) fn run(args: &[String]) -> ! {
    let mut forwarded = vec!["--format-document".into()];
    forwarded.extend_from_slice(args);
    run_internal_tool("REML_CLI_FRONTEND", "reml_frontend", &forwarded)
}
