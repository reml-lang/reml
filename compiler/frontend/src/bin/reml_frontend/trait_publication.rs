//! Generates trait environment and code files and preserves publication order and rollback scope in the two-file transaction.
use super::frontend_inference::{package_module_path, source_fingerprints};
use super::frontend_phases::CompilationSource;
use reml_contracts::trait_environment::{PackageIdentity, TraitEnvironmentArtifact};
use reml_frontend::typeck::{
    export_checked_source_trait_environment, export_checked_trait_environment,
    export_trait_code_from_report, TypecheckReport,
};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

type CodePublication<'a> = Option<(&'a Path, Vec<u8>)>;

pub(super) fn publish_generated_artifacts(
    source: &CompilationSource<'_>,
    report: &TypecheckReport,
    environment_path: &Path,
    identity_path: &Path,
    code_path: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let artifact = build_environment(source, report, identity_path)?;
    let environment_bytes = artifact
        .to_canonical_json()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    let code_publication = build_code_publication(&artifact, report, code_path)?;
    publish_trait_artifact_transaction(
        environment_path,
        &environment_bytes,
        code_publication
            .as_ref()
            .map(|(path, bytes)| (*path, bytes.as_slice())),
    )?;
    Ok(())
}

fn build_environment(
    source: &CompilationSource<'_>,
    report: &TypecheckReport,
    identity_path: &Path,
) -> Result<TraitEnvironmentArtifact, Box<dyn std::error::Error>> {
    let module = source.module.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "package module AST is unavailable",
        )
    })?;
    let mut identity: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&fs::read(identity_path)?)?;
    let runtime_profile = identity
        .remove("runtime_profile")
        .map(serde_json::from_value)
        .transpose()?;
    let package: PackageIdentity = serde_json::from_value(serde_json::Value::Object(identity))?;
    let dependency_context = report.resolved_package();
    if dependency_context.is_some_and(|context| context.identity != package) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "language.package.publication_identity_mismatch: 配布するパッケージのIDが依存ロックのルートと一致しません。",
        ).into());
    }
    let module_path = package_module_path(Some(module), source.input);
    let fingerprints = if source.additional.is_empty() {
        source_fingerprints(source.text)
    } else {
        let sources = source
            .additional
            .iter()
            .zip(source.additional_texts)
            .map(|((path, _), text)| (path.as_str(), text.as_str()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let manifest = serde_json::to_string(&((&module_path, source.text), sources))?;
        source_fingerprints(&manifest)
    };
    let dependencies = dependency_context.map(|context| &context.dependencies);
    let mut artifact = if report.source_set_exports().is_some() {
        export_checked_source_trait_environment(report, package, fingerprints, dependencies)
    } else {
        export_checked_trait_environment(
            module,
            report,
            package,
            &module_path,
            fingerprints,
            Some(source.text),
            dependencies,
        )
    }
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    artifact.runtime_profile = runtime_profile;
    Ok(artifact)
}

fn build_code_publication<'a>(
    artifact: &TraitEnvironmentArtifact,
    report: &TypecheckReport,
    code_path: Option<&'a Path>,
) -> Result<CodePublication<'a>, Box<dyn std::error::Error>> {
    Ok(if let Some(code_output_path) = code_path {
        let code = export_trait_code_from_report(artifact, report)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        Some((
            code_output_path,
            code.to_canonical_json()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?,
        ))
    } else {
        None
    })
}

pub(super) fn publish_trait_artifact_transaction(
    environment_path: &Path,
    environment_bytes: &[u8],
    code: Option<(&Path, &[u8])>,
) -> io::Result<()> {
    validate_publication_paths(environment_path, code)?;
    let environment_temp = stage_artifact_file(environment_path, environment_bytes)?;
    let code_temp = code
        .map(|(path, bytes)| stage_artifact_file(path, bytes).map(|temp| (path, temp)))
        .transpose()?;
    environment_temp
        .persist_noclobber(environment_path)
        .map_err(|error| error.error)?;
    if let Some((code_path, code_temp)) = code_temp {
        publish_code_or_rollback(environment_path, code_path, code_temp)?;
    }
    Ok(())
}

fn validate_publication_paths(
    environment_path: &Path,
    code: Option<(&Path, &[u8])>,
) -> io::Result<()> {
    if environment_path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "trait artifact output already exists: {}",
                environment_path.display()
            ),
        ));
    }
    if let Some((code_path, _)) = code {
        if code_path == environment_path {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "trait environment and code output paths must differ",
            ));
        }
        if code_path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("trait code output already exists: {}", code_path.display()),
            ));
        }
    }
    Ok(())
}

fn publish_code_or_rollback(
    environment_path: &Path,
    code_path: &Path,
    code_temp: tempfile::NamedTempFile,
) -> io::Result<()> {
    if let Err(error) = code_temp.persist_noclobber(code_path) {
        let rollback = fs::remove_file(environment_path);
        return Err(io::Error::new(
                error.error.kind(),
                format!(
                    "trait artifact transaction rolled back after code publish failure: {}; rollback={:?}",
                    error.error, rollback
                ),
            ));
    }
    Ok(())
}

fn stage_artifact_file(destination: &Path, bytes: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let mut staged = tempfile::Builder::new()
        .prefix(".reml-trait-artifact-")
        .tempfile_in(parent)?;
    staged.write_all(bytes)?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    Ok(staged)
}

#[cfg(test)]
#[path = "trait_publication_tests.rs"]
mod tests;
