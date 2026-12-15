//! Borrow active public invocations and retain the original sort/dedup order.
use reml_contracts::cli_surface::{CliCommandStage, CliSurfaceManifest};

pub(super) fn active_commands(surface: &CliSurfaceManifest) -> Vec<&str> {
    let mut commands: Vec<_> = surface
        .commands
        .iter()
        .filter(|command| {
            command.public
                && matches!(
                    command.stage,
                    CliCommandStage::Stable | CliCommandStage::Experimental
                )
        })
        .filter_map(|command| command.invocation.split_whitespace().nth(1))
        .collect();
    commands.sort_unstable();
    commands.dedup();
    commands
}
