//! Resolve target profiles, check target/host policy, and project engine input.
use super::super::run_build_arguments::TargetArguments;
use super::super::{resolve_target_selector, PathBuf, TargetSelector};
use super::source::ProjectResolution;
use reml_contracts::target_profile::ResolvedTargetProfile;
use reml_contracts::{
    cli::CanonicalTarget,
    execution::{ExecutionDiagnostic, ExecutionEntryModel, ExecutionSelectionSource},
};
use reml_driver::target_resolver::{
    parse_target_selector, profile_workspace, TargetResolutionError,
};

pub(super) struct ResolvedTarget {
    pub(super) workspace: PathBuf,
    pub(super) resolution: ResolvedTargetProfile,
    pub(super) canonical_target: CanonicalTarget,
    pub(super) requested_target: String,
    pub(super) stdlib_revision: String,
    pub(super) source: ExecutionSelectionSource,
}

pub(super) struct EngineTarget {
    pub(super) target: String,
    pub(super) requested_target: String,
    pub(super) entry_model: ExecutionEntryModel,
    pub(super) wasi_preopen: Option<(PathBuf, String)>,
    pub(super) wasi_stdin: Vec<u8>,
}

impl EngineTarget {
    pub(super) fn new(
        arguments: TargetArguments,
        requested_target: String,
        target: String,
        entry_model: ExecutionEntryModel,
    ) -> Self {
        Self {
            target,
            requested_target,
            entry_model,
            wasi_preopen: arguments.wasi_preopen,
            wasi_stdin: arguments.wasi_stdin,
        }
    }
}

pub(super) fn cli_selector(
    arguments: &TargetArguments,
) -> Result<Option<TargetSelector>, TargetResolutionError> {
    if arguments.target_option.is_none() && arguments.target_json_option.is_none() {
        return Ok(None);
    }
    parse_target_selector(
        arguments.target_option.as_deref(),
        arguments.target_json_option.as_deref(),
    )
    .map(Some)
}

pub(super) fn resolve(
    cli: Option<TargetSelector>,
    project: &ProjectResolution,
    capabilities: &mut Vec<String>,
) -> Result<ResolvedTarget, ExecutionDiagnostic> {
    let (selector, source) = match (
        cli,
        project
            .context
            .as_ref()
            .and_then(|context| context.execution_target.as_ref()),
    ) {
        (Some(selector), _) => (selector, ExecutionSelectionSource::Cli),
        (None, Some(selector)) => (selector.clone(), ExecutionSelectionSource::Project),
        (None, None) => (
            TargetSelector::Canonical(CanonicalTarget::Native),
            ExecutionSelectionSource::Default,
        ),
    };
    let workspace = project
        .context
        .as_ref()
        .map(|context| context.root.clone())
        .unwrap_or_else(|| project.invocation_workspace.clone());
    let resolution = resolve_target_selector(&selector, &profile_workspace(&workspace))
        .map_err(|error| error.diagnostic("preflight", Some(&selector)))?;
    let canonical_target = resolution.canonical_target;
    let requested_target = canonical_target.as_str().to_string();
    let stdlib_revision = resolution
        .profile
        .as_ref()
        .and_then(|profile| profile.stdlib_version.clone())
        .unwrap_or_else(|| "current".into());
    if let Some(profile) = &resolution.profile {
        capabilities.extend(profile.capabilities.iter().cloned());
        capabilities.sort();
        capabilities.dedup();
    }
    Ok(ResolvedTarget {
        workspace,
        resolution,
        canonical_target,
        requested_target,
        stdlib_revision,
        source,
    })
}
