//! プロジェクトの依存解決とマニフェスト・ロックの更新。

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    str::FromStr,
    time::Instant,
};

use reml_runtime_core::package_resolution::{
    self, PackageIndex, Policy, Requirements, Resolution, UpdateTarget,
};
use serde::Deserialize;
use toml_edit::{value, DocumentMut, Item, Table};

use crate::registry::ownership::MigrationNotice;

use super::{
    manifest_language_selection, materialize_dependency_artifact, package_cache_path,
    remove_if_present, verify_artifact_checksum, AddDependencyRequest, LockFile, ProjectPathClaim,
    ResolvedDependency,
};

#[derive(Clone, Copy)]
pub enum DependencyAction<'a> {
    Add { replace: Option<&'a str> },
    Update,
}

#[derive(Deserialize)]
struct OfflineIndex {
    #[serde(flatten)]
    snapshot: PackageIndex,
    #[serde(default)]
    names: std::collections::BTreeMap<String, DistributionNotice>,
}

#[derive(Deserialize)]
struct DistributionNotice {
    migration: Option<MigrationNotice>,
}

pub struct DependencyPlan {
    pub resolution: Resolution,
    pub dependency: ResolvedDependency,
    pub notice: Option<MigrationNotice>,
    pub index_bytes: usize,
    pub index_load_micros: u128,
    pub resolve_micros: u128,
    original_manifest: String,
    original_lock: Option<Vec<u8>>,
    manifest: String,
    files_changed: bool,
    materialize: Vec<ResolvedDependency>,
}

impl DependencyPlan {
    pub fn require_lock_sha256(&self, expected: Option<&str>) -> Result<(), String> {
        verify_lock_sha256(self.original_lock.as_deref(), expected)
    }
}

pub fn plan_add_dependency(request: &AddDependencyRequest) -> Result<ResolvedDependency, String> {
    plan_dependency_change(
        request,
        DependencyAction::Add { replace: None },
        Policy::default(),
    )
    .map(|plan| plan.dependency)
}

pub fn apply_add_dependency(
    request: &AddDependencyRequest,
    resolved: &ResolvedDependency,
) -> Result<(), String> {
    let plan = plan_dependency_change(
        request,
        DependencyAction::Add { replace: None },
        Policy::default(),
    )?;
    if &plan.dependency != resolved {
        return Err("manifest.transaction.inputs_changed".into());
    }
    apply_dependency_change(request, &plan, None).map(|_| ())
}

fn read_lock(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("manifest.lock.read_failed: {error}")),
    }
}

pub fn plan_dependency_change(
    request: &AddDependencyRequest,
    action: DependencyAction<'_>,
    policy: Policy,
) -> Result<DependencyPlan, String> {
    crate::registry::names::distribution_namespace(&request.package)
        .map_err(|_| "resolver.package.invalid".to_string())?;
    let index_start = Instant::now();
    let index_bytes = fs::read(&request.offline_index)
        .map_err(|error| format!("resolver.offline_index.read_failed: {error}"))?;
    let index: OfflineIndex = serde_json::from_slice(&index_bytes)
        .map_err(|error| format!("resolver.offline_index.invalid: {error}"))?;
    let index_load_micros = index_start.elapsed().as_micros();
    let original_manifest = fs::read_to_string(request.project_root.join("reml.toml"))
        .map_err(|error| format!("manifest.read_failed: {error}"))?;
    let mut manifest = DocumentMut::from_str(&original_manifest)
        .map_err(|error| format!("manifest.invalid: {error}"))?;
    let language = manifest_language_selection(&manifest)?;
    let original_lock = read_lock(&request.project_root.join("reml.lock"))?;
    let existing: Option<LockFile> = original_lock
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|error| format!("manifest.lock.invalid: {error}"))?;

    if manifest.get("dependencies").is_none() {
        manifest["dependencies"] = Item::Table(Table::new());
    }
    let dependencies = manifest["dependencies"]
        .as_table_mut()
        .ok_or("manifest.dependencies.invalid")?;
    let mut manifest_changed = false;
    let update = match action {
        DependencyAction::Add { replace } => {
            if let Some(old) = replace {
                let migration = index
                    .names
                    .get(old)
                    .and_then(|name| name.migration.as_ref());
                if migration.is_none_or(|notice| notice.destination != request.package) {
                    return Err("resolver.migration.destination_mismatch".into());
                }
                if dependencies.contains_key(old) {
                    if old == request.package || dependencies.contains_key(&request.package) {
                        return Err("resolver.migration.dependency_conflict".into());
                    }
                    dependencies.remove(old);
                    manifest_changed = true;
                } else if dependencies.get(&request.package).and_then(Item::as_str)
                    != Some(&request.requirement)
                {
                    return Err("resolver.migration.dependency_missing".into());
                }
            }
            if dependencies.get(&request.package).and_then(Item::as_str)
                != Some(&request.requirement)
            {
                dependencies[&request.package] = value(&request.requirement);
                manifest_changed = true;
            }
            None
        }
        DependencyAction::Update => {
            let mut requirement =
                (!request.requirement.is_empty()).then_some(request.requirement.as_str());
            if dependencies.contains_key(&request.package) {
                if let Some(requirement) = requirement.take() {
                    if dependencies[&request.package].as_str() != Some(requirement) {
                        dependencies[&request.package] = value(requirement);
                        manifest_changed = true;
                    }
                }
            }
            Some(UpdateTarget {
                package: request.package.as_str(),
                requirement,
            })
        }
    };
    if manifest_changed {
        dependencies.sort_values();
    }
    let roots = dependencies
        .iter()
        .map(|(name, item)| {
            item.as_str()
                .map(|requirement| (name.to_owned(), requirement.to_owned()))
                .ok_or_else(|| format!("manifest.dependency.invalid: {name}"))
        })
        .collect::<Result<Requirements, _>>()?;
    let resolve_start = Instant::now();
    let resolution = package_resolution::resolve(
        &index.snapshot,
        &roots,
        &language,
        existing.as_ref(),
        update,
        policy,
        || false,
    )
    .map_err(|error| error.to_string())?;
    let resolve_micros = resolve_start.elapsed().as_micros();
    let files_changed = manifest_changed || existing.as_ref() != Some(&resolution.lock);
    let mut materialize = Vec::new();
    for package in &resolution.lock.packages {
        if let Some(artifact) = &package.artifact {
            let cached = request.project_root.join(artifact);
            let retained = existing.as_ref().is_some_and(|lock| {
                lock.packages.iter().any(|old| {
                    old.name == package.name
                        && old.version == package.version
                        && old.checksum == package.checksum
                        && old.artifact == package.artifact
                })
            });
            if retained && safe_relative(Path::new(artifact)) && cached.is_file() {
                verify_artifact_checksum(&cached, &package.checksum)?;
                continue;
            }
            if Path::new(artifact) != package_cache_path(package)? {
                return Err("resolver.artifact.path_invalid".into());
            }
            let relative = index
                .snapshot
                .packages
                .get(&package.name)
                .and_then(|releases| {
                    releases.iter().find(|release| {
                        release.version == package.version && release.checksum == package.checksum
                    })
                })
                .and_then(|release| release.artifact.as_deref())
                .ok_or("resolver.artifact.unavailable")?;
            let source = index_artifact(&request.offline_index, relative)?;
            verify_artifact_checksum(&source, &package.checksum)?;
            let mut download = package.clone();
            download.artifact = Some(
                source
                    .into_os_string()
                    .into_string()
                    .map_err(|_| "resolver.artifact.path_encoding")?,
            );
            materialize.push(download);
        }
    }
    let dependency = resolution
        .lock
        .packages
        .iter()
        .find(|package| package.name == request.package)
        .expect("解決した直接依存")
        .clone();
    let notice = index
        .names
        .get(&request.package)
        .and_then(|entry| entry.migration.clone());
    Ok(DependencyPlan {
        resolution,
        dependency,
        notice,
        index_bytes: index_bytes.len(),
        index_load_micros,
        resolve_micros,
        original_manifest,
        original_lock,
        manifest: manifest.to_string(),
        files_changed,
        materialize,
    })
}

fn safe_relative(path: &Path) -> bool {
    !path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
}

fn index_artifact(index: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if !safe_relative(path) {
        return Err("resolver.artifact.path_invalid".into());
    }
    let root = index
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .canonicalize()
        .map_err(|error| format!("resolver.offline_index.root_invalid: {error}"))?;
    let source = root
        .join(path)
        .canonicalize()
        .map_err(|error| format!("resolver.artifact.unavailable: {error}"))?;
    if !source.starts_with(root) {
        return Err("resolver.artifact.path_invalid".into());
    }
    Ok(source)
}

pub fn apply_dependency_change(
    request: &AddDependencyRequest,
    plan: &DependencyPlan,
    expected_lock_sha256: Option<&str>,
) -> Result<bool, String> {
    let root = &request.project_root;
    let _claim =
        ProjectPathClaim::acquire(root.join(".reml-project-transaction.lock"), "dependency")?;
    let manifest_path = root.join("reml.toml");
    let lock_path = root.join("reml.lock");
    let current_lock = read_lock(&lock_path)?;
    verify_lock_sha256(current_lock.as_deref(), expected_lock_sha256)?;
    if fs::read_to_string(&manifest_path)
        .map_err(|error| format!("manifest.read_failed: {error}"))?
        != plan.original_manifest
        || current_lock != plan.original_lock
    {
        return Err("manifest.transaction.inputs_changed".into());
    }
    let mut created = Vec::new();
    let result = (|| {
        for package in &plan.materialize {
            if let Some(path) = materialize_dependency_artifact(root, package)?.1 {
                created.push(path);
            }
        }
        if plan.files_changed {
            let lock = plan
                .resolution
                .lock
                .canonical()
                .map_err(|error| error.to_string())?;
            commit_project_files(
                root,
                &manifest_path,
                &lock_path,
                &plan.manifest,
                &lock,
                plan.original_lock.is_some(),
            )?;
        }
        Ok(plan.files_changed || !created.is_empty())
    })();
    if result.is_err() {
        for path in created {
            remove_if_present(&path);
        }
    }
    result
}

fn verify_lock_sha256(current: Option<&[u8]>, expected: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected {
        let actual = current.map(crate::cache::sha256_bytes);
        if actual.as_deref() != Some(expected) {
            return Err(format!(
                "manifest.lock.revision_mismatch: RevisionMismatch。期待したSHA-256 {expected}、現在の値 {}。ロックを読み直してください",
                actual.as_deref().unwrap_or("なし"),
            ));
        }
    }
    Ok(())
}

fn commit_project_files(
    root: &Path,
    manifest_path: &Path,
    lock_path: &Path,
    manifest: &str,
    lock_bytes: &str,
    lock_existed: bool,
) -> Result<(), String> {
    let transaction = std::process::id();
    let manifest_temp = root.join(format!(".reml.toml.next-{transaction}"));
    let lock_temp = root.join(format!(".reml.lock.next-{transaction}"));
    let manifest_backup = root.join(format!(".reml.toml.previous-{transaction}"));
    let lock_backup = root.join(format!(".reml.lock.previous-{transaction}"));
    for path in [&manifest_temp, &lock_temp, &manifest_backup, &lock_backup] {
        if path.exists() {
            return Err("manifest.transaction.conflict".into());
        }
    }
    if let Err(error) =
        fs::write(&manifest_temp, manifest).and_then(|_| fs::write(&lock_temp, lock_bytes))
    {
        remove_if_present(&manifest_temp);
        remove_if_present(&lock_temp);
        return Err(format!("manifest.transaction.prepare_failed: {error}"));
    }

    if let Err(error) = fs::rename(manifest_path, &manifest_backup) {
        remove_if_present(&manifest_temp);
        remove_if_present(&lock_temp);
        return Err(format!("manifest.transaction.backup_failed: {error}"));
    }
    if lock_existed {
        if let Err(error) = fs::rename(lock_path, &lock_backup) {
            let _ = fs::rename(&manifest_backup, manifest_path);
            remove_if_present(&manifest_temp);
            remove_if_present(&lock_temp);
            return Err(format!("manifest.transaction.backup_failed: {error}"));
        }
    }

    let commit =
        fs::rename(&manifest_temp, manifest_path).and_then(|_| fs::rename(&lock_temp, lock_path));
    if let Err(error) = commit {
        remove_if_present(manifest_path);
        remove_if_present(lock_path);
        let manifest_restore = fs::rename(&manifest_backup, manifest_path);
        let lock_restore = if lock_existed {
            fs::rename(&lock_backup, lock_path)
        } else {
            Ok(())
        };
        remove_if_present(&manifest_temp);
        remove_if_present(&lock_temp);
        if manifest_restore.is_err() || lock_restore.is_err() {
            return Err(format!("manifest.transaction.rollback_failed: {error}"));
        }
        return Err(format!("manifest.transaction.commit_failed: {error}"));
    }
    remove_if_present(&manifest_backup);
    remove_if_present(&lock_backup);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_lock_replacement_restores_manifest_and_allows_retry() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let manifest = root.join("reml.toml");
        let lock = root.join("locks/reml.lock");
        fs::write(&manifest, "original manifest").unwrap();
        let apply = || {
            commit_project_files(
                root,
                &manifest,
                &lock,
                "updated manifest",
                "resolved lock",
                false,
            )
        };
        let error = apply().unwrap_err();
        assert!(error.contains("manifest.transaction.commit_failed"));
        assert_eq!(fs::read_to_string(&manifest).unwrap(), "original manifest");
        assert!(!lock.exists());
        assert_eq!(root.read_dir().unwrap().count(), 1);

        fs::create_dir(root.join("locks")).unwrap();
        apply().unwrap();
        assert_eq!(fs::read_to_string(&manifest).unwrap(), "updated manifest");
        assert_eq!(fs::read_to_string(&lock).unwrap(), "resolved lock");
    }
}
