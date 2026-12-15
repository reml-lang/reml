//! Projects the public commands' stages, names, and descriptions in table order without duplicates.
use reml_contracts::cli_surface::{CliCommandDescriptor, CliCommandStage};
use std::collections::BTreeMap;

pub(in super::super) fn stage_label(stage: CliCommandStage) -> &'static str {
    match stage {
        CliCommandStage::Stable => "stable",
        CliCommandStage::Experimental => "experimental",
        CliCommandStage::Planned => "planned",
        CliCommandStage::Deferred => "deferred",
        CliCommandStage::Internal => "internal",
    }
}

pub(super) fn top_level_commands(
    commands: &[CliCommandDescriptor],
    stage: CliCommandStage,
) -> Vec<(String, String)> {
    let mut result = BTreeMap::<String, String>::new();
    for command in commands
        .iter()
        .filter(|command| command.public && command.stage == stage)
    {
        let Some(top) = command.invocation.split_whitespace().nth(1) else {
            continue;
        };
        let description = description(top);
        result
            .entry(top.into())
            .or_insert_with(|| description.into());
    }
    result.into_iter().collect()
}

fn description(top: &str) -> &'static str {
    match top {
        "run" => "execute a Reml program",
        "build" => "build a Reml artifact",
        "engine" => "inspect execution engines",
        "cache" => "inspect or prune compiler cache",
        "commands" => "inspect the versioned command surface",
        "completion" => "generate shell completion",
        "plugin" => "manage extension plugins",
        "capability" => "inspect runtime capabilities",
        "target" => "manage target profiles",
        "toolchain" => "manage target toolchains",
        "registry" => "manage package registries",
        "new" => "create a project",
        "add" => "add a dependency",
        "update" => "update a locked dependency",
        "test" => "run tests",
        "fmt" => "format source",
        "lsp" => "start the language server",
        "check" => "check source",
        "schedule" => "check a finite concurrency model",
        "language" => "inspect the canonical language profile and migration report",
        "architecture" => "check project dependency architecture",
        "measure" => "measure bounded program executions",
        "release" => "verify local release evidence",
        "publish" => "publish a package",
        "debug" => "debug a program",
        "profile" => "profile a program",
        value if value.starts_with("ai-") => "AI-assisted tooling",
        _ => "inspect command status",
    }
}

pub(super) fn matching_commands<'a>(
    commands: &'a [CliCommandDescriptor],
    prefix: &str,
) -> Vec<&'a CliCommandDescriptor> {
    commands
        .iter()
        .filter(|descriptor| {
            descriptor.public
                && (descriptor.invocation == prefix
                    || descriptor.invocation.starts_with(&format!("{prefix} ")))
        })
        .collect()
}
