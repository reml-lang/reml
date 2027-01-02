//! Filesystem transactions for the public CLI's project lifecycle.

pub use reml_driver::target_resolver::discover_project_root;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use semver::Version;
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, Item};

use reml_analysis::project_sources::ProjectSources;
use reml_contracts::{
    cli::TargetSelector,
    execution::{ExecutionDiagnostic, ExecutionEntryModel},
};
use reml_runtime_core::config::{decode_manifest, prepare_manifest};

mod build_inputs;
mod dependencies;
pub mod distribution;
pub(crate) mod ffi;
pub mod locale;

pub use build_inputs::capture as capture_build_inputs;
pub(crate) use build_inputs::capture_for_revalidation;
pub use build_inputs::{
    add_external_files, changed as changed_build_inputs, recapture_external_files,
};
pub use dependencies::{apply_add_dependency, plan_add_dependency};
pub use dependencies::{
    apply_dependency_change, plan_dependency_change, DependencyAction, DependencyPlan,
};
pub use reml_runtime_core::package_resolution::{
    LanguageProfileSelection, LockFile, ResolvedDependency, LOCK_SCHEMA,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProjectRequest {
    pub destination: PathBuf,
    pub template: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddDependencyRequest {
    pub project_root: PathBuf,
    pub package: String,
    pub requirement: String,
    pub offline_index: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectBuildContext {
    pub root: PathBuf,
    pub source: PathBuf,
    /// Ordinary workspace sources, with the entry file first and the rest sorted by relative path.
    pub sources: Vec<PathBuf>,
    pub manifest_sha256: String,
    pub lock_sha256: Option<String>,
    pub package_artifacts: Vec<PathBuf>,
    pub execution_target: Option<TargetSelector>,
    pub execution_entry: Option<ExecutionEntryModel>,
    pub language: LanguageProfileSelection,
    pub dependency_languages: std::collections::BTreeMap<String, LanguageProfileSelection>,
    pub official_locale: Option<locale::LockedLocalePackage>,
}

/// The project manifest passed to the frontend, with the requested validation scope.
#[derive(Clone, Debug)]
pub struct FrontendManifest {
    pub path: PathBuf,
    pub sha256: String,
    pub check_effective_capabilities: bool,
}

impl FrontendManifest {
    pub(crate) fn append_args(&self, args: &mut Vec<String>) {
        args.extend([
            "--manifest".into(),
            self.path.to_string_lossy().into_owned(),
            "--manifest-sha256".into(),
            self.sha256.clone(),
        ]);
        if self.check_effective_capabilities {
            args.push("--validate-manifest-capabilities".into());
        }
    }
}

pub struct ProjectLoadError(pub ExecutionDiagnostic);

impl From<String> for ProjectLoadError {
    fn from(error: String) -> Self {
        let (code, message) = error.split_once(": ").unwrap_or((&error, ""));
        Self(ExecutionDiagnostic {
            code: code.into(),
            message: message.into(),
            stage: Some("manifest_project".into()),
            details: Default::default(),
        })
    }
}

impl From<&str> for ProjectLoadError {
    fn from(error: &str) -> Self {
        Self::from(error.to_owned())
    }
}

fn manifest_language_selection(manifest: &DocumentMut) -> Result<LanguageProfileSelection, String> {
    let Some(language) = manifest.get("language") else {
        return Ok(LanguageProfileSelection::default());
    };
    let selection = LanguageProfileSelection {
        profile_id: language
            .get("profile")
            .and_then(Item::as_str)
            .ok_or_else(|| "manifest.language.profile_missing".to_string())?
            .to_string(),
        profile_version: language
            .get("version")
            .and_then(Item::as_integer)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| "manifest.language.version_invalid".to_string())?,
        edition: language
            .get("edition")
            .and_then(Item::as_str)
            .ok_or_else(|| "manifest.language.edition_missing".to_string())?
            .to_string(),
        reader_mode: language
            .get("mode")
            .and_then(Item::as_str)
            .ok_or_else(|| "manifest.language.mode_missing".to_string())?
            .to_string(),
    };
    selection.validate_current()?;
    Ok(selection)
}

pub fn load_project_build_context(start: &Path) -> Result<ProjectBuildContext, String> {
    load_project_with_diagnostics(start).map_err(|error| {
        let diagnostic = error.0;
        if diagnostic.message.is_empty() {
            diagnostic.code
        } else {
            format!("{}: {}", diagnostic.code, diagnostic.message)
        }
    })
}

pub fn load_project_with_diagnostics(
    start: &Path,
) -> Result<ProjectBuildContext, ProjectLoadError> {
    let root = discover_project_root(start)?;
    let manifest_path = root.join("reml.toml");
    let manifest_bytes =
        fs::read(&manifest_path).map_err(|error| format!("manifest.read_failed: {error}"))?;
    let manifest_source = std::str::from_utf8(&manifest_bytes)
        .map_err(|error| format!("manifest.encoding.invalid: {error}"))?;
    let report = |diagnostic: Box<reml_runtime_core::ensure::GuardDiagnostic>, stage: &str| {
        let mut details = std::collections::BTreeMap::new();
        if let Some(config) = diagnostic.extensions.get("config") {
            details.insert("manifest".into(), config.clone());
        }
        ProjectLoadError(ExecutionDiagnostic {
            code: diagnostic.code.into(),
            message: diagnostic.message,
            stage: Some(stage.into()),
            details,
        })
    };
    let manifest_snapshot = decode_manifest(manifest_source, &manifest_path)
        .map_err(|diag| report(diag, "manifest_decode"))?;
    let validated =
        prepare_manifest(manifest_snapshot).map_err(|diag| report(diag, "manifest_validation"))?;
    let manifest = DocumentMut::from_str(manifest_source)
        .map_err(|error| format!("manifest.invalid: {error}"))?;
    let language = manifest_language_selection(&manifest)?;
    let execution = validated.as_manifest().execution.as_ref();
    let execution_target = execution
        .and_then(|section| section.target.as_deref())
        .map(|target| {
            TargetSelector::from_options(Some(target), None)
                .ok()
                .filter(|selector| match selector {
                    TargetSelector::NamedProfile(id) => {
                        reml_contracts::target_profile::valid_profile_id(id)
                    }
                    _ => true,
                })
                .ok_or_else(|| format!("manifest.execution.target_invalid: {target}"))
        })
        .transpose()?;
    let execution_entry = execution
        .and_then(|section| section.entry.as_deref())
        .map(|entry| {
            ExecutionEntryModel::parse_wasm(entry)
                .map_err(|_| format!("manifest.execution.entry_invalid: {entry}"))
        })
        .transpose()?;
    if let Some(native_ffi) = &validated.as_manifest().ffi {
        ffi::validate(&root, native_ffi)?;
        reml_analysis::project_sources::generate_native_bindings(&root, native_ffi)?;
    }
    let ProjectSources {
        root: canonical_root,
        entry: source,
        sources,
        ..
    } = ProjectSources::resolve(&root, &manifest)?;

    let declared = manifest
        .get("dependencies")
        .and_then(Item::as_table)
        .map(|table| {
            table
                .iter()
                .map(|(name, item)| {
                    item.as_str()
                        .map(|requirement| (name.to_string(), requirement.to_string()))
                        .ok_or_else(|| format!("manifest.dependency.invalid: {name}"))
                })
                .collect::<Result<std::collections::BTreeMap<_, _>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    let lock_path = root.join("reml.lock");
    let lock_bytes = lock_path
        .is_file()
        .then(|| fs::read(&lock_path))
        .transpose()
        .map_err(|error| format!("manifest.lock.read_failed: {error}"))?;
    let locked = lock_bytes
        .as_deref()
        .map(serde_json::from_slice::<LockFile>)
        .transpose()
        .map_err(|error| format!("manifest.lock.invalid: {error}"))?;
    if !declared.is_empty() && locked.is_none() {
        return Err("manifest.lock.outdated: lock file is missing".into());
    }
    if let Some(lock) = &locked {
        if lock.schema != LOCK_SCHEMA {
            return Err("manifest.lock.schema_unsupported".into());
        }
        if lock.requirements() != declared {
            return Err("manifest.lock.outdated: dependency declarations differ".into());
        }
        if lock.root_requirements.is_some()
            || lock
                .packages
                .iter()
                .any(|package| !package.dependencies.is_empty())
        {
            lock.validate().map_err(|error| error.to_string())?;
        }
        if lock.language != language {
            return Err("manifest.lock.language_profile_mismatch".into());
        }
        for package in &lock.packages {
            package.language.validate_current()?;
        }
    }
    let manifest_sha256 = hex_sha256(&manifest_bytes);
    let mut official_locale = None;
    let package_artifacts = locked
        .as_ref()
        .map(|lock| {
            lock.packages
                .iter()
                .filter(|package| package.name == locale::PACKAGE_ID || package.artifact.is_some())
                .map(|package| {
                    let path = package
                        .artifact
                        .as_deref()
                        .ok_or("manifest.lock.locale_artifact_required")?;
                    let relative = Path::new(path);
                    if relative.is_absolute()
                        || relative
                            .components()
                            .any(|component| matches!(component, std::path::Component::ParentDir))
                    {
                        return Err("manifest.lock.artifact_path_invalid".to_string());
                    }
                    let artifact = canonical_root.join(relative);
                    let bytes = read_verified_artifact(&artifact, &package.checksum)
                        .map_err(|error| format!("{error}: {}", path))?;
                    if package.name == locale::PACKAGE_ID {
                        if official_locale.is_some() {
                            return Err("manifest.lock.locale_duplicate".into());
                        }
                        official_locale = Some(locale::LockedLocalePackage::load(
                            package,
                            &artifact,
                            bytes,
                            &manifest,
                            &manifest_sha256,
                        )?);
                    }
                    Ok(artifact)
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    Ok(ProjectBuildContext {
        root: canonical_root,
        source,
        sources,
        manifest_sha256,
        lock_sha256: lock_bytes.as_deref().map(hex_sha256),
        package_artifacts,
        execution_target,
        execution_entry,
        language,
        dependency_languages: locked
            .map(|lock| {
                lock.packages
                    .into_iter()
                    .map(|package| (package.name, package.language))
                    .collect()
            })
            .unwrap_or_default(),
        official_locale,
    })
}

fn materialize_dependency_artifact(
    project_root: &Path,
    resolved: &ResolvedDependency,
) -> Result<(ResolvedDependency, Option<PathBuf>), String> {
    let Some(source) = resolved.artifact.as_deref().map(Path::new) else {
        return Ok((resolved.clone(), None));
    };
    let relative = package_cache_path(resolved)?;
    let bytes = read_verified_artifact(source, &resolved.checksum)?;
    let mut parent = project_root.to_path_buf();
    for part in relative
        .parent()
        .ok_or("resolver.artifact.destination_invalid")?
        .components()
    {
        parent.push(part.as_os_str());
        match fs::symlink_metadata(&parent) {
            Ok(existing) if existing.is_dir() => {}
            Ok(_) => return Err("resolver.artifact.destination_invalid".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&parent)
                    .map_err(|error| format!("resolver.artifact.materialize_failed: {error}"))?;
            }
            Err(error) => return Err(format!("resolver.artifact.materialize_failed: {error}")),
        }
    }
    let destination = project_root.join(&relative);
    if let Ok(file) = fs::symlink_metadata(&destination) {
        if !file.is_file() {
            return Err("resolver.artifact.destination_invalid".into());
        }
        verify_artifact_checksum(&destination, &resolved.checksum)?;
        let mut lock_entry = resolved.clone();
        lock_entry.artifact = Some(relative.to_string_lossy().into_owned());
        return Ok((lock_entry, None));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(&parent)
        .map_err(|error| format!("resolver.artifact.materialize_failed: {error}"))?;
    let permissions = fs::metadata(source)
        .map_err(|error| format!("resolver.artifact.unavailable: {error}"))?
        .permissions();
    temporary
        .write_all(&bytes)
        .and_then(|()| temporary.as_file().set_permissions(permissions))
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| format!("resolver.artifact.materialize_failed: {error}"))?;
    temporary
        .persist_noclobber(&destination)
        .map_err(|error| format!("resolver.artifact.materialize_failed: {error}"))?;
    let mut lock_entry = resolved.clone();
    lock_entry.artifact = Some(relative.to_string_lossy().into_owned());
    Ok((lock_entry, Some(destination)))
}

fn package_cache_path(package: &ResolvedDependency) -> Result<PathBuf, String> {
    crate::registry::names::distribution_namespace(&package.name)
        .map_err(|_| "resolver.package.invalid".to_string())?;
    let version = Version::parse(&package.version).map_err(|_| "resolver.version.invalid")?;
    Ok(PathBuf::from(
        reml_runtime_core::package_resolution::cache_artifact_path(
            &package.name,
            &version.to_string(),
        ),
    ))
}

pub fn restore_registry_dependencies(
    project: &Path,
    registry: &Path,
) -> Result<Vec<String>, String> {
    let project = discover_project_root(project)?;
    let _claim =
        ProjectPathClaim::acquire(project.join(".reml-project-transaction.lock"), "fetch-lock")?;
    let lock: LockFile = serde_json::from_slice(
        &fs::read(project.join("reml.lock"))
            .map_err(|error| format!("manifest.lock.read_failed: {error}"))?,
    )
    .map_err(|error| format!("manifest.lock.invalid: {error}"))?;
    if lock.schema != LOCK_SCHEMA {
        return Err("manifest.lock.schema_unsupported".into());
    }
    let index = crate::registry::ownership::RegistryIndex::read(registry)?;
    let mut selected = Vec::new();
    for mut package in lock.packages {
        let Some(locked_path) = package.artifact.as_deref() else {
            continue;
        };
        if Path::new(locked_path) != package_cache_path(&package)? {
            return Err("manifest.lock.artifact_path_invalid".into());
        }
        let source =
            index.locked_artifact(registry, &package.name, &package.version, &package.checksum)?;
        verify_artifact_checksum(&source, &package.checksum)?;
        package.artifact = Some(
            source
                .into_os_string()
                .into_string()
                .map_err(|_| "resolver.artifact.path_encoding")?,
        );
        selected.push(package);
    }
    for package in &selected {
        materialize_dependency_artifact(&project, package)?;
    }
    Ok(selected.into_iter().map(|package| package.name).collect())
}

fn verify_artifact_checksum(path: &Path, expected: &str) -> Result<(), String> {
    read_verified_artifact(path, expected).map(drop)
}

fn read_verified_artifact(path: &Path, expected: &str) -> Result<Vec<u8>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("resolver.artifact.unavailable: {error}"))?;
    let actual = format!("sha256:{}", hex_sha256(&bytes));
    if actual != expected.to_ascii_lowercase() {
        return Err("resolver.artifact.checksum_mismatch".into());
    }
    Ok(bytes)
}

fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn remove_if_present(path: &Path) {
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

pub fn create_project(request: &NewProjectRequest) -> Result<(), String> {
    validate_new_project(request)?;
    let parent = request
        .destination
        .parent()
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let destination_name = request
        .destination
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("project");
    let _claim = ProjectPathClaim::acquire(
        parent.join(format!(".{destination_name}.reml-create.lock")),
        "create-project",
    )?;
    let temporary = tempfile::Builder::new()
        .prefix(".reml-new-")
        .tempdir_in(parent)
        .map_err(|error| error.to_string())?;
    let result = (|| {
        copy_tree(&template_root()?.join(&request.template), temporary.path())?;
        let manifest = temporary.path().join("reml.toml");
        let name = request
            .destination
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("reml-project");
        let text = fs::read_to_string(&manifest).map_err(|error| error.to_string())?;
        fs::write(
            &manifest,
            text.replace("name = \"reml-lite-sample\"", &format!("name = \"{name}\""))
                .replace(
                    "name = \"reml-minimal-sample\"",
                    &format!("name = \"{name}\""),
                ),
        )
        .map_err(|error| error.to_string())?;
        fs::create_dir_all(temporary.path().join(".reml/targets"))
            .map_err(|error| error.to_string())?;
        fs::write(
            temporary.path().join(".reml/targets/native.json"),
            b"{\n  \"schema\": \"reml.target-profile/1\",\n  \"id\": \"native\",\n  \"canonical_target\": \"native\",\n  \"capabilities\": []\n}\n",
        )
        .map_err(|error| error.to_string())?;
        if request.destination.exists() {
            fs::remove_dir(&request.destination).map_err(|error| error.to_string())?;
        }
        fs::rename(temporary.path(), &request.destination).map_err(|error| error.to_string())
    })();
    result
}

struct ProjectPathClaim {
    path: PathBuf,
    _file: fs::File,
}

impl ProjectPathClaim {
    fn acquire(path: PathBuf, operation: &str) -> Result<Self, String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| format!("manifest.transaction.claim_failed: {error}"))?;
        writeln!(file, "pid={} operation={operation}", std::process::id())
            .and_then(|_| file.sync_all())
            .map_err(|error| format!("manifest.transaction.claim_failed: {error}"))?;
        Ok(Self { path, _file: file })
    }
}

impl Drop for ProjectPathClaim {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn validate_new_project(request: &NewProjectRequest) -> Result<(), String> {
    if !matches!(request.template.as_str(), "minimal" | "lite") {
        return Err(format!(
            "cli.new.template_unavailable: {}",
            request.template
        ));
    }
    if request.destination.exists()
        && (!request.destination.is_dir()
            || fs::read_dir(&request.destination)
                .map_err(|error| error.to_string())?
                .next()
                .is_some())
    {
        return Err("cli.new.workspace_conflict".into());
    }
    Ok(())
}

fn template_root() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("REML_TEMPLATE_ROOT").map(PathBuf::from) {
        return path
            .is_dir()
            .then_some(path)
            .ok_or_else(|| "cli.new.template_root_invalid".into());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/templates");
    root.is_dir()
        .then_some(root)
        .ok_or_else(|| "cli.new.template_root_invalid".into())
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), String> {
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let target = destination.join(entry.file_name());
        if entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            fs::create_dir(&target).map_err(|error| error.to_string())?;
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_sources_are_listed_deterministically_under_the_default_source_root() {
        let directory = tempfile::tempdir().expect("temp directory");
        let root = directory.path();
        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::create_dir_all(root.join("src/bin")).unwrap();
        fs::create_dir_all(root.join("src/target")).unwrap();
        fs::write(
            root.join("reml.toml"),
            "[package]\nname = \"source-set\"\nversion = \"0.1.0\"\n\n[build]\nentry = \"src/bin/main.reml\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src/bin/main.reml"),
            "module main\nfn main() -> int { 0 }",
        )
        .unwrap();
        fs::write(root.join("src/z.reml"), "module z").unwrap();
        fs::write(root.join("src/nested/a.reml"), "module nested.a").unwrap();
        fs::write(root.join("outside.reml"), "module outside").unwrap();
        fs::write(root.join("src/target/generated.reml"), "module generated").unwrap();

        let context = load_project_build_context(root).expect("project context");
        let relative = context
            .sources
            .iter()
            .map(|path| path.strip_prefix(&context.root).unwrap().to_path_buf())
            .collect::<Vec<_>>();
        assert_eq!(
            relative,
            vec![
                PathBuf::from("src/bin/main.reml"),
                PathBuf::from("src/nested/a.reml"),
                PathBuf::from("src/z.reml"),
            ]
        );
    }

    #[test]
    fn lite_project_is_generated_and_nonempty_workspace_is_unchanged() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("create project");
        assert!(project.join("src/main.reml").is_file());
        assert!(fs::read_to_string(project.join("reml.toml"))
            .expect("manifest")
            .contains("name = \"demo\""));
        let marker = project.join("keep.txt");
        fs::write(&marker, "keep").expect("marker");
        assert_eq!(
            create_project(&NewProjectRequest {
                destination: project,
                template: "lite".into()
            }),
            Err("cli.new.workspace_conflict".into())
        );
        assert_eq!(fs::read_to_string(marker).expect("marker retained"), "keep");
    }

    #[test]
    fn project_creation_claims_each_destination_exclusively_with_create_new() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("claimed");
        let claim = directory.path().join(".claimed.reml-create.lock");
        fs::write(&claim, "existing owner").unwrap();

        let error = create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect_err("preclaimed destination must fail closed");
        assert!(error.starts_with("manifest.transaction.claim_failed"));
        assert!(!project.exists());
        assert_eq!(fs::read_to_string(claim).unwrap(), "existing owner");
    }

    #[test]
    fn offline_add_selects_highest_match_and_is_idempotent() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("project");
        let index = directory.path().join("index.json");
        fs::write(&index, format!(r#"{{"packages":{{"demo.pkg":[{{"version":"1.2.0","checksum":"sha256:{}"}},{{"version":"1.3.0","checksum":"sha256:{}"}},{{"version":"2.0.0","checksum":"sha256:{}"}}]}}}}"#, "a".repeat(64), "b".repeat(64), "c".repeat(64))).expect("index");
        let request = AddDependencyRequest {
            project_root: project.clone(),
            package: "demo.pkg".into(),
            requirement: "^1.2".into(),
            offline_index: index,
        };
        let resolved = plan_add_dependency(&request).expect("resolution");
        assert_eq!(resolved.version, "1.3.0");
        apply_add_dependency(&request, &resolved).expect("apply");
        let manifest_once = fs::read_to_string(project.join("reml.toml")).expect("manifest");
        let lock_once = fs::read(project.join("reml.lock")).expect("lock");
        let lock: LockFile = serde_json::from_slice(&lock_once).expect("lock profile identity");
        assert_eq!(lock.language, LanguageProfileSelection::default());
        assert_eq!(
            lock.packages[0].language,
            LanguageProfileSelection::default()
        );
        apply_add_dependency(&request, &resolved).expect("reapply");
        assert_eq!(
            fs::read_to_string(project.join("reml.toml")).expect("manifest"),
            manifest_once
        );
        assert_eq!(
            fs::read(project.join("reml.lock")).expect("lock"),
            lock_once
        );
    }

    #[test]
    fn offline_artifact_is_checksum_verified_and_materialized_for_build() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("project");
        let artifact = directory.path().join("official-archive.package");
        let artifact_bytes =
            br#"{"schema":"reml.trait-environment/4","package":"reml-official-archive"}"#;
        fs::write(&artifact, artifact_bytes).expect("artifact");
        let checksum = format!("sha256:{}", hex_sha256(artifact_bytes));
        let index = directory.path().join("index.json");
        fs::write(
            &index,
            format!(
                r#"{{"packages":{{"reml-official-archive":[{{"version":"0.1.0","checksum":"{checksum}","artifact":"official-archive.package","language":{{"profile_id":"reml.canonical","profile_version":7,"edition":"profile-7","reader_mode":"default"}}}}]}}}}"#
            ),
        )
        .expect("index");
        let request = AddDependencyRequest {
            project_root: project.clone(),
            package: "reml-official-archive".into(),
            requirement: "^0.1".into(),
            offline_index: index,
        };
        let resolved = plan_add_dependency(&request).expect("resolved artifact");
        apply_add_dependency(&request, &resolved).expect("materialized artifact");
        let expected = project.join(".reml/packages/reml-official-archive/0.1.0/package.artifact");
        assert_eq!(
            fs::read(&expected).expect("materialized bytes"),
            artifact_bytes
        );
        let context = load_project_build_context(&project).expect("build context");
        assert_eq!(
            context.package_artifacts,
            vec![expected.canonicalize().expect("canonical artifact")]
        );
        assert_eq!(context.language, LanguageProfileSelection::default());
        assert_eq!(
            context
                .dependency_languages
                .get("reml-official-archive")
                .expect("dependency language")
                .edition,
            "profile-7"
        );
        assert_eq!(
            context.dependency_languages["reml-official-archive"].reader_mode,
            "default"
        );
    }

    #[test]
    fn dependency_old_edition_is_rejected() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "minimal".into(),
        })
        .expect("project");
        let index = directory.path().join("index.json");
        fs::write(
            &index,
            format!(
                r#"{{"packages":{{"old.pkg":[{{"version":"1.0.0","checksum":"sha256:{}","language":{{"profile_id":"reml.canonical","profile_version":7,"edition":"legacy-0","reader_mode":"default"}}}}]}}}}"#,
                "a".repeat(64)
            ),
        )
        .expect("index");
        let request = AddDependencyRequest {
            project_root: project,
            package: "old.pkg".into(),
            requirement: "^1".into(),
            offline_index: index,
        };
        assert_eq!(
            plan_add_dependency(&request),
            Err("language.profile.edition_unsupported".into())
        );
    }

    #[test]
    fn offline_artifact_checksum_mismatch_does_not_touch_workspace() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("project");
        let before = fs::read(project.join("reml.toml")).expect("manifest");
        fs::write(directory.path().join("bad.package"), b"tampered").expect("artifact");
        let index = directory.path().join("index.json");
        fs::write(
            &index,
            format!(
                r#"{{"packages":{{"reml-official-archive":[{{"version":"0.1.0","checksum":"sha256:{}","artifact":"bad.package"}}]}}}}"#,
                "0".repeat(64)
            ),
        )
        .expect("index");
        let request = AddDependencyRequest {
            project_root: project.clone(),
            package: "reml-official-archive".into(),
            requirement: "^0.1".into(),
            offline_index: index,
        };
        assert_eq!(
            plan_add_dependency(&request),
            Err("resolver.artifact.checksum_mismatch".into())
        );
        assert_eq!(
            fs::read(project.join("reml.toml")).expect("manifest"),
            before
        );
        assert!(!project.join("reml.lock").exists());
        assert!(!project
            .join(".reml/packages/reml-official-archive")
            .exists());
    }

    #[test]
    fn resolver_failure_does_not_touch_workspace() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("project");
        let before = fs::read(project.join("reml.toml")).expect("manifest");
        let index = directory.path().join("index.json");
        fs::write(&index, r#"{"packages":{}}"#).expect("index");
        let request = AddDependencyRequest {
            project_root: project.clone(),
            package: "missing".into(),
            requirement: "^1".into(),
            offline_index: index,
        };
        assert!(plan_add_dependency(&request)
            .expect_err("missing")
            .starts_with("resolver.package.not_found"));
        assert_eq!(
            fs::read(project.join("reml.toml")).expect("manifest"),
            before
        );
        assert!(!project.join("reml.lock").exists());
    }

    #[test]
    fn project_build_context_rejects_outdated_lock() {
        let directory = tempfile::tempdir().expect("temp directory");
        let project = directory.path().join("demo");
        create_project(&NewProjectRequest {
            destination: project.clone(),
            template: "lite".into(),
        })
        .expect("project");
        let context = load_project_build_context(&project).expect("context without dependencies");
        assert!(context.source.ends_with("src/main.reml"));
        assert_eq!(context.manifest_sha256.len(), 64);
        assert_eq!(context.lock_sha256, None);

        let manifest_path = project.join("reml.toml");
        let mut manifest = fs::read_to_string(&manifest_path).expect("manifest");
        manifest.push_str("\n[dependencies]\n\"demo.pkg\" = \"^1\"\n");
        fs::write(&manifest_path, manifest).expect("dependency declaration");
        assert!(load_project_build_context(&project)
            .expect_err("missing lock")
            .starts_with("manifest.lock.outdated"));
    }
}
