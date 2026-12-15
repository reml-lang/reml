//! Controls public help order and stdout output, with separate catalog selection and usage diagnostics.
mod catalog;
mod diagnostic;
mod execution;

pub(super) use catalog::stage_label;
use catalog::{matching_commands, top_level_commands};
pub(super) use diagnostic::fail;
pub(super) use execution::detailed_execution_usage;
use reml_contracts::cli_surface::{canonical_cli_surface, CliCommandStage};

fn usage() {
    eprintln!("{}", root_help());
}

pub(super) fn root_help() -> String {
    let surface = canonical_cli_surface();
    let mut output = String::from(
        "Reml compiler, runtime, package, and developer tooling CLI\n\nUSAGE:\n  reml <COMMAND> [OPTIONS]\n  reml --help\n  reml --version\n\nCOMMANDS:\n",
    );
    for stage in [
        CliCommandStage::Stable,
        CliCommandStage::Experimental,
        CliCommandStage::Planned,
        CliCommandStage::Deferred,
    ] {
        let commands = top_level_commands(&surface.commands, stage);
        if commands.is_empty() {
            continue;
        }
        output.push_str(&format!("\n  {}:\n", stage_label(stage)));
        for command in commands {
            output.push_str(&format!("    {:<12} {}\n", command.0, command.1));
        }
    }
    output.push_str(
        "\nRun `reml <COMMAND> --help` for command status and details.\nPlanned and deferred commands never succeed as stubs.\n",
    );
    output
}

pub(super) fn print_command_help(command: &str) -> bool {
    if matches!(command, "run" | "build") {
        println!("{}", detailed_execution_usage());
        return true;
    }
    let surface = canonical_cli_surface();
    let prefix = format!("reml {command}");
    let matches = matching_commands(&surface.commands, &prefix);
    if matches.is_empty() {
        return false;
    }
    println!("USAGE:\n  {prefix} [OPTIONS]\n\nSTATUS:");
    for descriptor in matches {
        println!(
            "  {:<28} {}",
            descriptor.invocation,
            stage_label(descriptor.stage)
        );
    }
    true
}
