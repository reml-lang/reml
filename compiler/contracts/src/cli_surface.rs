//! Versioned shared contract for the user-facing `reml` command-line interface.
//!
//! Subsystems own command semantics. This module records public names, stages,
//! output and exit policies, and implementation owners.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const CLI_SURFACE_SCHEMA: &str = "reml.cli-surface/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliCommandStage {
    Stable,
    Experimental,
    Planned,
    Deferred,
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliCommandOwner {
    PublicCli,
    Execution,
    Frontend,
    Runtime,
    Package,
    Toolchain,
    Registry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliOutputPolicy {
    ManagementEnvelope,
    ProgramStreamsAndOutcome,
    InternalProtocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliExitPolicy {
    Management012,
    ProgramExit,
    InternalTool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliCommandDescriptor {
    pub id: String,
    pub invocation: String,
    pub stage: CliCommandStage,
    pub owner: CliCommandOwner,
    pub public: bool,
    pub output_policy: CliOutputPolicy,
    pub exit_policy: CliExitPolicy,
    pub required_capabilities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliSurfaceManifest {
    pub schema: String,
    pub commands: Vec<CliCommandDescriptor>,
}

impl CliSurfaceManifest {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != CLI_SURFACE_SCHEMA {
            return Err("cli.surface.schema_unsupported");
        }
        if self.commands.is_empty() {
            return Err("cli.surface.empty");
        }
        let mut ids = BTreeSet::new();
        let mut invocations = BTreeSet::new();
        for command in &self.commands {
            if command.id.is_empty()
                || command.invocation.is_empty()
                || !ids.insert(command.id.as_str())
                || !invocations.insert(command.invocation.as_str())
            {
                return Err("cli.surface.command_invalid");
            }
            if command.public && command.stage == CliCommandStage::Internal {
                return Err("cli.surface.internal_command_public");
            }
            if !is_sorted_unique(&command.required_capabilities) {
                return Err("cli.surface.capability_set_invalid");
            }
        }
        Ok(())
    }
}

fn descriptor(
    id: &str,
    invocation: &str,
    stage: CliCommandStage,
    owner: CliCommandOwner,
    output_policy: CliOutputPolicy,
    exit_policy: CliExitPolicy,
    capabilities: &[&str],
) -> CliCommandDescriptor {
    CliCommandDescriptor {
        id: id.into(),
        invocation: invocation.into(),
        stage,
        owner,
        public: stage != CliCommandStage::Internal,
        output_policy,
        exit_policy,
        required_capabilities: capabilities.iter().map(|value| (*value).into()).collect(),
    }
}

/// Returns public commands approved by the spec and internal tools undergoing migration.
pub fn canonical_cli_surface() -> CliSurfaceManifest {
    use CliCommandOwner::*;
    use CliCommandStage::*;
    use CliExitPolicy::*;
    use CliOutputPolicy::*;

    let management = ManagementEnvelope;
    let management_exit = Management012;
    let mut commands = vec![
        descriptor(
            "root",
            "reml",
            Stable,
            PublicCli,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "new",
            "reml new",
            Experimental,
            Package,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "add",
            "reml add",
            Experimental,
            Package,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "build",
            "reml build",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "export-c",
            "reml export-c",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "update",
            "reml update",
            Experimental,
            Package,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "run",
            "reml run",
            Stable,
            Execution,
            ProgramStreamsAndOutcome,
            ProgramExit,
            &[],
        ),
        descriptor(
            "test",
            "reml test",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "fmt",
            "reml fmt",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "lsp",
            "reml lsp",
            Stable,
            Frontend,
            InternalProtocol,
            InternalTool,
            &[],
        ),
        descriptor(
            "check",
            "reml check",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "language.profile",
            "reml language profile",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "language.migrate",
            "reml language migrate",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "architecture.check",
            "reml architecture check",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "measure",
            "reml measure",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "schedule.check",
            "reml schedule check",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "release.kpi",
            "reml release kpi",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "release.performance",
            "reml release performance",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "release.verify",
            "reml release verify",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "publish",
            "reml publish",
            Experimental,
            Registry,
            management,
            management_exit,
            &["network"],
        ),
        descriptor(
            "engine.inspect",
            "reml engine inspect",
            Stable,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "cache.inspect",
            "reml cache inspect",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "cache.prune",
            "reml cache prune",
            Experimental,
            Execution,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "commands.inspect",
            "reml commands inspect",
            Stable,
            PublicCli,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "completion",
            "reml completion",
            Experimental,
            PublicCli,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "plugin.install",
            "reml plugin install",
            Experimental,
            Frontend,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "plugin.verify",
            "reml plugin verify",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "plugin.dry_run",
            "reml plugin dry-run",
            Experimental,
            Frontend,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "plugin.status",
            "reml plugin status",
            Planned,
            Runtime,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "plugin.revoke",
            "reml plugin revoke",
            Planned,
            Runtime,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "capability.list",
            "reml capability list",
            Experimental,
            Runtime,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "capability.describe",
            "reml capability describe",
            Experimental,
            Runtime,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "target.list",
            "reml target list",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "target.show",
            "reml target show",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "target.scaffold",
            "reml target scaffold",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "target.validate",
            "reml target validate",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "target.sync",
            "reml target sync",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "toolchain.list",
            "reml toolchain list",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "toolchain.install",
            "reml toolchain install",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &["filesystem.write", "network"],
        ),
        descriptor(
            "toolchain.update",
            "reml toolchain update",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &["filesystem.write", "network"],
        ),
        descriptor(
            "toolchain.verify",
            "reml toolchain verify",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "toolchain.prune",
            "reml toolchain prune",
            Experimental,
            Toolchain,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.list",
            "reml registry list",
            Experimental,
            Registry,
            management,
            management_exit,
            &["network"],
        ),
        descriptor(
            "registry.search",
            "reml registry search",
            Experimental,
            Registry,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "registry.login",
            "reml registry login",
            Experimental,
            Registry,
            management,
            management_exit,
            &["network"],
        ),
        descriptor(
            "registry.sync",
            "reml registry sync",
            Experimental,
            Registry,
            management,
            management_exit,
            &["network"],
        ),
        descriptor(
            "registry.sync-license-policy",
            "reml registry sync-license-policy",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write", "network"],
        ),
        descriptor(
            "registry.init",
            "reml registry init",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.inspect",
            "reml registry inspect",
            Experimental,
            Registry,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "registry.propose-transfer",
            "reml registry propose-transfer",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.accept-transfer",
            "reml registry accept-transfer",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.fetch",
            "reml registry fetch",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.update-release",
            "reml registry update-release",
            Experimental,
            Registry,
            management,
            management_exit,
            &["filesystem.write"],
        ),
        descriptor(
            "registry.mutation-result",
            "reml registry mutation-result",
            Experimental,
            Registry,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "version",
            "reml version",
            Stable,
            PublicCli,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "debug",
            "reml debug",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "profile",
            "reml profile",
            Experimental,
            Execution,
            management,
            management_exit,
            &[],
        ),
        descriptor(
            "ai",
            "reml ai-*",
            Deferred,
            Frontend,
            management,
            management_exit,
            &["network"],
        ),
        descriptor(
            "internal.frontend",
            "reml_frontend",
            Internal,
            Frontend,
            InternalProtocol,
            InternalTool,
            &[],
        ),
        descriptor(
            "internal.backend",
            "reml_backend",
            Internal,
            Execution,
            InternalProtocol,
            InternalTool,
            &[],
        ),
        descriptor(
            "internal.capability",
            "reml_capability",
            Internal,
            Runtime,
            InternalProtocol,
            InternalTool,
            &[],
        ),
    ];
    commands.sort_by(|left, right| left.id.cmp(&right.id));
    CliSurfaceManifest {
        schema: CLI_SURFACE_SCHEMA.into(),
        commands,
    }
}

fn is_sorted_unique(values: &[String]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_surface_is_valid_and_deterministic() {
        let surface = canonical_cli_surface();
        assert_eq!(surface.validate(), Ok(()));
        assert!(surface
            .commands
            .windows(2)
            .all(|pair| pair[0].id < pair[1].id));
    }

    #[test]
    fn run_preserves_program_stream_and_exit_contract() {
        let surface = canonical_cli_surface();
        let run = surface
            .commands
            .iter()
            .find(|command| command.id == "run")
            .expect("run command");
        assert_eq!(run.output_policy, CliOutputPolicy::ProgramStreamsAndOutcome);
        assert_eq!(run.exit_policy, CliExitPolicy::ProgramExit);
    }

    #[test]
    fn invalid_surface_fails_closed() {
        let mut surface = canonical_cli_surface();
        surface.schema = "unknown".into();
        assert_eq!(surface.validate(), Err("cli.surface.schema_unsupported"));
    }
}
