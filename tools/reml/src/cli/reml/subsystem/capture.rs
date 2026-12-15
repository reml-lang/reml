//! Capture stdout/stderr with the original null stdin and Root-help launch failures.
use super::super::fail;
use super::path::resolve as internal_tool_path;
use reml_contracts::cli::CLI_SUBSYSTEM_PROTOCOL_SCHEMA;
use std::process::Command;

pub(super) fn run(environment_key: &str, binary: &str, args: &[String]) -> std::process::Output {
    let executable = internal_tool_path(environment_key, binary)
        .unwrap_or_else(|| fail(format!("cli.internal_tool.unavailable: {binary}")));
    Command::new(&executable)
        .args(args)
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", CLI_SUBSYSTEM_PROTOCOL_SCHEMA)
        .output()
        .unwrap_or_else(|error| fail(format!("cli.internal_tool.launch_failed: {error}")))
}
