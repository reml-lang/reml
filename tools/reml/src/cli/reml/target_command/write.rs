//! Owns the profile for scaffold and sync and delegates to the existing write transaction.
use super::super::{command_failed, fail};
use reml_contracts::target_profile::{TargetProfileDocument, TARGET_PROFILE_SCHEMA};
use reml_driver::target_resolver::{scaffold_target_profile, sync_installed_target_profile};
use std::path::{Path, PathBuf};

pub(super) fn scaffold(
    value: Option<String>,
    workspace: &Path,
    canonical_target: &str,
    output_path: Option<PathBuf>,
) {
    let id = value.unwrap_or_else(|| fail("target.id.missing".into()));
    let target = reml_contracts::cli::CanonicalTarget::parse(canonical_target)
        .unwrap_or_else(|code| fail(code.into()));
    let path =
        output_path.unwrap_or_else(|| workspace.join(".reml/targets").join(format!("{id}.json")));
    let profile = TargetProfileDocument {
        schema: TARGET_PROFILE_SCHEMA.into(),
        id,
        canonical_target: target,
        stdlib_version: Some("current".into()),
        runtime_revision: Some("current".into()),
        capabilities: Vec::new(),
    };
    scaffold_target_profile(&path, &profile).unwrap_or_else(|error| command_failed(error));
    println!("{}", path.display());
}

pub(super) fn sync(value: Option<String>, workspace: &Path) {
    let id = value.unwrap_or_else(|| fail("target.id.missing".into()));
    let path =
        sync_installed_target_profile(&id, workspace).unwrap_or_else(|error| command_failed(error));
    println!("{}", path.display());
}
