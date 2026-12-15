//! Keep artifact defaults and trait guards in their original order.
use super::super::run_build_arguments::ArtifactArguments;
use super::super::{fail, BuildArtifactKind, BuildProfileId};
use super::target::ResolvedTarget;
use reml_contracts::cli::CanonicalTarget;
use reml_contracts::execution::ExecutionEntryModel;

pub(super) struct BuildPolicy {
    pub(super) only: bool,
    pub(super) profile: BuildProfileId,
    pub(super) canonical_target: CanonicalTarget,
    pub(super) artifact_kind: Option<BuildArtifactKind>,
}

pub(super) fn check_traits(artifact: &ArtifactArguments) {
    if artifact.trait_lock.is_none() && !artifact.trait_artifacts.is_empty() {
        fail("--trait-artifact requires --trait-lock".into());
    }
    if artifact.trait_lock.is_none() && !artifact.trait_code_artifacts.is_empty() {
        fail("--trait-code-artifact requires --trait-lock".into());
    }
}

pub(super) fn build_policy(
    artifact: &mut ArtifactArguments,
    source: &std::path::Path,
    resolved: &ResolvedTarget,
    profile: BuildProfileId,
    build_only: bool,
    entry_model: ExecutionEntryModel,
) -> BuildPolicy {
    let workspace = &resolved.workspace;
    let canonical_target = resolved.canonical_target;
    if build_only && artifact.keep_artifacts.is_none() {
        let stem = source
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("artifact");
        artifact.keep_artifacts = Some(
            workspace
                .join("build/reml")
                .join(stem)
                .join(canonical_target.as_str()),
        );
    }
    let build_artifact_kind =
        build_only.then(|| match (resolved.requested_target.as_str(), entry_model) {
            ("native", _) => BuildArtifactKind::NativeExecutable,
            ("wasm32-unknown-unknown", _) => BuildArtifactKind::CoreWasmModule,
            ("wasm32-wasip2", ExecutionEntryModel::Command) => {
                BuildArtifactKind::WasiCommandComponent
            }
            ("wasm32-wasip2", _) => BuildArtifactKind::WitLibraryComponent,
            _ => unreachable!("target selector is closed"),
        });
    BuildPolicy {
        only: build_only,
        profile,
        canonical_target,
        artifact_kind: build_artifact_kind,
    }
}
