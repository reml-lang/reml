//! Lower build policy and deterministic execution settings after source preparation.
use super::super::run_build_arguments::{ArtifactArguments, ExecutionArguments};
use super::super::{BTreeMap, BuildProfileId, ExecutionFeatureRequirement, ExecutionProfileId};
use reml_contracts::execution::ExecutionSelectionSource;

pub(super) struct ExecutionSettings {
    pub(super) profile: ExecutionProfileId,
    pub(super) timeout_ms: Option<u64>,
    pub(super) stage_timeout_ms: Option<u64>,
    pub(super) environment: BTreeMap<String, String>,
    pub(super) inherit_environment: bool,
    pub(super) capabilities: Vec<String>,
    pub(super) required_features: Vec<ExecutionFeatureRequirement>,
    pub(super) experimental_effects: bool,
    pub(super) production_lints: bool,
}

pub(super) struct PreparedSettings {
    pub(super) build_profile: BuildProfileId,
    pub(super) settings: ExecutionSettings,
    pub(super) profile_source: ExecutionSelectionSource,
}

pub(super) fn prepare(
    arguments: ExecutionArguments,
    artifact: &mut ArtifactArguments,
    build_only: bool,
) -> PreparedSettings {
    let ExecutionArguments {
        engine: _,
        execution_profile,
        build_profile,
        timeout_ms,
        stage_timeout_ms,
        mut environment,
        inherit_environment,
        experimental_effects,
        capabilities,
        required_features,
    } = arguments;
    // The build profile sets artifact policy. While the existing Wasm compiler adapter
    // requires an execution profile, explicitly pass Normal.
    let profile = if build_only {
        if !artifact.optimization_explicit {
            artifact.optimization = match &build_profile {
                BuildProfileId::Dev => "0".into(),
                BuildProfileId::Release => "3".into(),
                BuildProfileId::Custom(_) => "0".into(),
            };
        }
        ExecutionProfileId::Normal
    } else {
        execution_profile.unwrap_or(ExecutionProfileId::Normal)
    };
    if profile == ExecutionProfileId::Deterministic {
        // Native engines and MIR must observe the same zero-based virtual clock.
        // Explicit user values remain available for focused clock tests.
        environment
            .entry("REML_E2E_TIME_MODE".into())
            .or_insert_with(|| "virtual".into());
        environment
            .entry("REML_E2E_TIME_START_EPOCH".into())
            .or_insert_with(|| "1700000000".into());
        environment
            .entry("REML_E2E_TIME_MONOTONIC_EPOCH".into())
            .or_insert_with(|| "0".into());
        environment
            .entry("REML_ASYNC_SCHEDULER".into())
            .or_insert_with(|| "0".into());
    }
    let production_lints = build_only && matches!(&build_profile, BuildProfileId::Release);
    PreparedSettings {
        build_profile,
        profile_source: if execution_profile.is_some() {
            ExecutionSelectionSource::Cli
        } else {
            ExecutionSelectionSource::Default
        },
        settings: ExecutionSettings {
            profile,
            timeout_ms,
            stage_timeout_ms,
            environment,
            inherit_environment,
            capabilities,
            required_features,
            experimental_effects,
            production_lints,
        },
    }
}
