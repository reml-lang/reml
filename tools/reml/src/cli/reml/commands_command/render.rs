//! Borrow the same surface for the four original output contracts.
use super::super::{stage_label, CliOutputFormat};
use reml_contracts::cli_surface::CliSurfaceManifest;

pub(super) fn print(surface: &CliSurfaceManifest, output: CliOutputFormat) {
    match output {
        CliOutputFormat::Human => {
            println!("COMMAND\tSTAGE\tOWNER\tOUTPUT\tEXIT");
            for command in surface.commands.iter().filter(|command| command.public) {
                println!(
                    "{}\t{}\t{:?}\t{:?}\t{:?}",
                    command.invocation,
                    stage_label(command.stage),
                    command.owner,
                    command.output_policy,
                    command.exit_policy
                );
            }
        }
        CliOutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&surface).expect("CLI surface must serialize")
        ),
        CliOutputFormat::Ndjson => {
            for command in &surface.commands {
                println!(
                    "{}",
                    serde_json::to_string(command).expect("CLI command must serialize")
                );
            }
        }
        CliOutputFormat::Lsp => {
            println!(
                "{}",
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "reml/commandSurface",
                    "params": surface
                })
            );
        }
    }
}
