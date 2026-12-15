//! Read-only resolver from a `TargetSelector` to a validated profile.

use reml_contracts::cli::{CanonicalTarget, TargetSelector};
use reml_contracts::execution::ExecutionDiagnostic;
pub use reml_contracts::target_profile::ResolvedTargetProfile as ResolvedTarget;
use reml_contracts::target_profile::{
    valid_profile_id, TargetProfileDocument, TargetProfileOrigin,
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct TargetResolutionError {
    code: &'static str,
    message: String,
    path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TargetProfileRecord {
    pub source: String,
    pub profile: TargetProfileDocument,
    pub selector: TargetSelector,
    pub canonical_target: CanonicalTarget,
    pub origin: TargetProfileOrigin,
}

impl TargetResolutionError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            path: None,
        }
    }

    fn at(code: &'static str, path: &Path, error: impl fmt::Display) -> Self {
        Self {
            code,
            message: format!("{}: {error}", path.display()),
            path: Some(path.to_owned()),
        }
    }

    pub fn diagnostic(self, phase: &str, selector: Option<&TargetSelector>) -> ExecutionDiagnostic {
        let mut details = std::collections::BTreeMap::new();
        if let Some(path) = self.path {
            details.insert("path".into(), serde_json::json!(path));
        }
        if let Some(selector) = selector {
            details.insert("selector".into(), serde_json::json!(selector));
        }
        ExecutionDiagnostic {
            code: self.code.into(),
            message: self.message,
            stage: Some(phase.into()),
            details,
        }
    }
}

pub fn parse_target_selector(
    target: Option<&str>,
    json: Option<&str>,
) -> Result<TargetSelector, TargetResolutionError> {
    let selector = TargetSelector::from_options(target, json).map_err(|code| {
        let message = match code {
            "cli.target.selector_conflict" => {
                "--target と --target-json はどちらか一方を指定してください"
            }
            "cli.target.json_path_empty" => "--target-json にはファイルのパスを指定してください",
            _ => "ターゲットまたはプロファイルの名前を指定してください",
        };
        TargetResolutionError::new(code, message)
    })?;
    if target == Some("wasm32-wasip3") {
        return Err(TargetResolutionError::new(
            reml_contracts::wasi_async::WASI_P3_NOT_READY_DIAGNOSTIC,
            "compatible production host count is below 2",
        ));
    }
    Ok(selector)
}

impl fmt::Display for TargetResolutionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

/// プロジェクト内から照会してもプロジェクトのルートを探索起点にする。
pub fn discover_project_root(start: &Path) -> Result<PathBuf, String> {
    let start = if start.is_file() {
        start.parent().unwrap_or(start)
    } else {
        start
    };
    for directory in start.ancestors() {
        if directory.join("reml.toml").is_file() {
            return Ok(directory.to_path_buf());
        }
    }
    Err("manifest.project.not_found".into())
}

pub fn profile_workspace(start: &Path) -> PathBuf {
    discover_project_root(start).unwrap_or_else(|_| start.to_owned())
}

pub fn resolve_target_selector(
    selector: &TargetSelector,
    workspace: &Path,
) -> Result<ResolvedTarget, TargetResolutionError> {
    let (origin, path, expected_id) = match selector {
        TargetSelector::Canonical(target) => {
            return Ok(ResolvedTarget {
                selector: selector.clone(),
                canonical_target: *target,
                profile: None,
                source: "canonical".into(),
                origin: TargetProfileOrigin::Builtin,
            })
        }
        TargetSelector::TargetJson(path) => {
            let path = std::path::absolute(path).map_err(|error| {
                TargetResolutionError::at("target.profile.read_failed", Path::new(path), error)
            })?;
            (TargetProfileOrigin::ExplicitJson, path, None)
        }
        TargetSelector::NamedProfile(id) => {
            if !valid_profile_id(id) {
                return Err(TargetResolutionError::new("target.profile.id_invalid", id));
            }
            let workspace = std::path::absolute(workspace).map_err(|error| {
                TargetResolutionError::at("target.profile.read_failed", workspace, error)
            })?;
            let mut selected = None;
            for (origin, root) in profile_roots(&workspace) {
                let path = root.join(format!("{id}.json"));
                match std::fs::symlink_metadata(&path) {
                    Ok(_) => {
                        selected = Some((origin, path));
                        break;
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(TargetResolutionError::at(
                            "target.profile.read_failed",
                            &path,
                            error,
                        ))
                    }
                }
            }
            let (origin, path) = selected
                .ok_or_else(|| TargetResolutionError::new("target.profile.not_found", id))?;
            (origin, path, Some(id.as_str()))
        }
    };
    let profile = load_profile(&path, expected_id)?;
    Ok(ResolvedTarget {
        selector: selector.clone(),
        canonical_target: profile.canonical_target,
        profile: Some(profile),
        source: path.display().to_string(),
        origin,
    })
}

fn profile_roots(workspace: &Path) -> Vec<(TargetProfileOrigin, PathBuf)> {
    use TargetProfileOrigin::{Compatibility, Environment, Project, Toolchain};
    let mut roots = vec![
        (Project, workspace.join(".reml/targets")),
        (Compatibility, workspace.join("profiles")),
    ];
    if let Some(paths) = std::env::var_os("REML_TARGET_PROFILE_PATH") {
        roots.extend(
            std::env::split_paths(&paths)
                .filter(|path| !path.as_os_str().is_empty())
                .map(|path| (Environment, std::path::absolute(&path).unwrap_or(path))),
        );
    }
    if let Some(home) = std::env::var_os("REML_TOOLCHAIN_HOME") {
        let home = PathBuf::from(home);
        roots.push((
            Toolchain,
            std::path::absolute(&home).unwrap_or(home).join("profiles"),
        ));
    }
    roots
}

pub fn list_target_profiles(
    workspace: &Path,
) -> Result<Vec<TargetProfileRecord>, TargetResolutionError> {
    let workspace = std::path::absolute(workspace).map_err(|error| {
        TargetResolutionError::at("target.profile.list_failed", workspace, error)
    })?;
    let mut names = BTreeSet::new();
    for (_, root) in profile_roots(&workspace) {
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(TargetResolutionError::at(
                    "target.profile.list_failed",
                    &root,
                    error,
                ))
            }
        };
        for entry in entries {
            let entry = entry.map_err(|error| {
                TargetResolutionError::at("target.profile.list_failed", &root, error)
            })?;
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                if let Some(id) = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .filter(|id| valid_profile_id(id))
                {
                    names.insert(id.to_owned());
                }
            }
        }
    }
    names
        .into_iter()
        .map(|id| {
            let resolved = resolve_target_selector(&TargetSelector::NamedProfile(id), &workspace)?;
            Ok(TargetProfileRecord {
                source: resolved.source,
                profile: resolved.profile.expect("named target has a profile"),
                selector: resolved.selector,
                canonical_target: resolved.canonical_target,
                origin: resolved.origin,
            })
        })
        .collect()
}

pub fn scaffold_target_profile(path: &Path, profile: &TargetProfileDocument) -> Result<(), String> {
    profile.validate().map_err(str::to_string)?;
    if path.exists() {
        return Err("target.profile.workspace_conflict".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("target.profile.write_failed: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(profile).map_err(|error| error.to_string())?;
    std::fs::write(path, bytes).map_err(|error| format!("target.profile.write_failed: {error}"))
}

pub fn sync_installed_target_profile(id: &str, workspace: &Path) -> Result<PathBuf, String> {
    if !valid_profile_id(id) {
        return Err("target.profile.id_invalid".into());
    }
    let home = std::env::var_os("REML_TOOLCHAIN_HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "toolchain.home.missing".to_string())?;
    let source = home.join("profiles").join(format!("{id}.json"));
    let profile = load_profile(&source, Some(id)).map_err(|error| error.to_string())?;
    let destination = workspace.join(".reml/targets").join(format!("{id}.json"));
    let parent = destination.parent().expect("target directory");
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("target.profile.sync_failed: {error}"))?;
    let temporary = parent.join(format!(".{id}.next-{}", std::process::id()));
    if temporary.exists() {
        return Err("target.profile.transaction_conflict".into());
    }
    let bytes = serde_json::to_vec_pretty(&profile).map_err(|error| error.to_string())?;
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("target.profile.sync_failed: {error}"))?;
    if let Err(error) = std::fs::rename(&temporary, &destination) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("target.profile.sync_failed: {error}"));
    }
    Ok(destination)
}

fn load_profile(
    path: &Path,
    expected_id: Option<&str>,
) -> Result<TargetProfileDocument, TargetResolutionError> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| TargetResolutionError::at("target.profile.read_failed", path, error))?;
    if !metadata.is_file() {
        return Err(TargetResolutionError::at(
            "target.profile.read_failed",
            path,
            "通常のファイルを指定してください",
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|error| TargetResolutionError::at("target.profile.read_failed", path, error))?;
    let profile: TargetProfileDocument = serde_json::from_slice(&bytes)
        .map_err(|error| TargetResolutionError::at("target.profile.json_invalid", path, error))?;
    profile.validate().map_err(|code| {
        TargetResolutionError::at(code, path, "ターゲットプロファイルの定義を検証できません")
    })?;
    if let Some(id) = expected_id.filter(|id| *id != profile.id) {
        return Err(TargetResolutionError::at(
            "target.profile.id_mismatch",
            path,
            format!("指定名は {id}、定義の id は {} です", profile.id),
        ));
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_json_and_workspace_named_profile_resolve_identically() {
        let directory = tempfile::tempdir().expect("temp directory");
        let profiles = directory.path().join("profiles");
        std::fs::create_dir(&profiles).expect("profile directory");
        let path = profiles.join("edge.json");
        std::fs::write(
            &path,
            r#"{"schema":"reml.target-profile/1","id":"edge","canonical_target":"wasm32-wasip2","capabilities":[]}"#,
        )
        .expect("profile fixture");

        let named = resolve_target_selector(
            &TargetSelector::NamedProfile("edge".into()),
            directory.path(),
        )
        .expect("named profile");
        let explicit = resolve_target_selector(
            &TargetSelector::TargetJson(path.display().to_string()),
            directory.path(),
        )
        .expect("explicit profile");
        assert_eq!(named.canonical_target, CanonicalTarget::Wasm32Wasip2);
        assert_eq!(named.profile, explicit.profile);
    }

    #[test]
    fn named_profile_rejects_path_escape_before_io() {
        let error = resolve_target_selector(
            &TargetSelector::NamedProfile("../secret".into()),
            Path::new("."),
        )
        .expect_err("path traversal must fail");
        assert_eq!(error.code, "target.profile.id_invalid");
    }

    #[test]
    fn project_local_reml_target_precedes_legacy_profiles_directory() {
        let directory = tempfile::tempdir().expect("temp directory");
        std::fs::create_dir_all(directory.path().join(".reml/targets")).expect("target directory");
        std::fs::create_dir(directory.path().join("profiles")).expect("profiles directory");
        std::fs::write(
            directory.path().join(".reml/targets/edge.json"),
            r#"{"schema":"reml.target-profile/1","id":"edge","canonical_target":"native","capabilities":[]}"#,
        )
        .expect("current profile");
        std::fs::write(
            directory.path().join("profiles/edge.json"),
            r#"{"schema":"reml.target-profile/1","id":"edge","canonical_target":"wasm32-wasip2","capabilities":[]}"#,
        )
        .expect("legacy profile");
        let resolved = resolve_target_selector(
            &TargetSelector::NamedProfile("edge".into()),
            directory.path(),
        )
        .expect("resolved profile");
        assert_eq!(resolved.canonical_target, CanonicalTarget::Native);
        assert!(resolved.source.contains(".reml/targets"));
    }

    #[test]
    fn an_unreadable_first_candidate_does_not_fall_through() {
        let project = tempfile::tempdir().expect("project directory");
        let first = project.path().join(".reml/targets/edge.json");
        std::fs::create_dir_all(&first).expect("directory using the profile name");
        let lower = project.path().join("profiles");
        std::fs::create_dir(&lower).expect("lower-priority directory");
        std::fs::write(
            lower.join("edge.json"),
            r#"{"schema":"reml.target-profile/1","id":"edge","canonical_target":"native","capabilities":[]}"#,
        )
        .expect("valid alternate profile");
        let selector = TargetSelector::NamedProfile("edge".into());
        let error = resolve_target_selector(&selector, project.path())
            .expect_err("first candidate must win");
        let diagnostic = error.diagnostic("target_resolution", Some(&selector));
        assert_eq!(diagnostic.code, "target.profile.read_failed");
        assert_eq!(diagnostic.details["path"], serde_json::json!(first));
    }
}
