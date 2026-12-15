//! Inherit all stdio and retain the executable until the original process exit.
use super::path::resolve as internal_tool_path;
use reml_contracts::cli::CLI_SUBSYSTEM_PROTOCOL_SCHEMA;
use std::process::{Command, Stdio};

pub(super) fn run(environment_key: &str, binary: &str, args: &[String]) -> ! {
    let executable = internal_tool_path(environment_key, binary).unwrap_or_else(|| {
        eprintln!("cli.internal_tool.unavailable: {binary}");
        std::process::exit(2);
    });
    let status = Command::new(&executable)
        .args(args)
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", CLI_SUBSYSTEM_PROTOCOL_SCHEMA)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .unwrap_or_else(|error| {
            eprintln!(
                "cli.internal_tool.launch_failed: {}: {error}",
                executable.display()
            );
            std::process::exit(2);
        });
    std::process::exit(status.code().unwrap_or(2));
}
