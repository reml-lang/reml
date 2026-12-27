//! Package and source-set inference paths. Borrows only the configuration, module, path, and source.
use super::{frontend_phases::CompilationSource, source_module_input::declared_module_path};
use reml_contracts::trait_environment::{
    PackageResolutionLock, TraitEnvironmentArtifact, TraitEnvironmentError,
};
use reml_frontend::{
    parser::{ast::Module, path_syntax::dependency_use_declarations},
    typeck::{
        artifacts_use_embedded_modules, uses_embedded_module, SourceModuleInput,
        TraitArtifactExportError, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
        TypecheckReport, TypecheckStatus, TypecheckViolation,
    },
};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(super) fn require_package_lock(
    source: &CompilationSource<'_>,
) -> io::Result<Option<TypecheckReport>> {
    let mut dependencies = source
        .module
        .into_iter()
        .map(|module| (module, source.entry_path_syntax))
        .chain(
            source
                .additional
                .iter()
                .zip(source.additional_path_syntax)
                .map(|((_, module), paths)| (module, paths.as_slice())),
        )
        .flat_map(|(module, paths)| dependency_use_declarations(module, paths));
    if let Some(first) = dependencies.next() {
        let mut report = TypecheckReport::default();
        for (declaration, path) in std::iter::once(first).chain(dependencies) {
            if let Some(package) = path.runtime_profile_package() {
                report
                    .violations
                    .push(TypecheckViolation::profile_artifact_required(
                        path.span,
                        &declaration.tree.render(),
                        package,
                    ));
            }
        }
        if !report.violations.is_empty() {
            report.status = TypecheckStatus::Failed;
            return Ok(Some(report));
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "language.package.lock_required: package(Alias) の導入には依存ロックが必要です。",
        ));
    }
    Ok(None)
}

pub(super) fn infer_from_package_lock(
    source: &CompilationSource<'_>,
    config: &TypecheckConfig,
    lock_path: &Path,
    artifact_paths: &[PathBuf],
) -> Result<TypecheckReport, Box<dyn std::error::Error>> {
    let lock = read_resolution_lock(lock_path)?;
    let available_artifacts = read_trait_artifacts(artifact_paths)?;
    // Reml で書いた標準モジュールの型は、依存の公開面に現れるだけでも定義が要る。
    let embedded = source.module.is_some_and(|module| {
        uses_embedded_module(module) || artifacts_use_embedded_modules(&available_artifacts)
    });
    let report = if !source.additional.is_empty() || embedded {
        infer_from_source_set(source, config, Some((&lock, &available_artifacts)))
    } else {
        let module_path = package_module_path(source.module, source.input);
        TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            source.module,
            config,
            &lock,
            &module_path,
            source_fingerprints(source.text),
            &available_artifacts,
            source.entry_path_syntax,
        )
        .map(|output| output.report)
        .map_err(Into::into)
    };
    report.or_else(|error| {
        let contract_error = error.downcast_ref::<TraitEnvironmentError>().or_else(|| {
            match error.downcast_ref::<TraitArtifactExportError>()? {
                TraitArtifactExportError::Contract(error) => Some(error),
                _ => None,
            }
        });
        match contract_error {
            Some(
                error @ (TraitEnvironmentError::ProfileArtifactMismatch { .. }
                | TraitEnvironmentError::ProfileArtifactRequired(_)),
            ) => {
                let mut report = TypecheckReport::default();
                report.status = TypecheckStatus::Failed;
                report
                    .violations
                    .push(TypecheckViolation::profile_artifact_rejected(error));
                Ok(report)
            }
            Some(error) => {
                Err(io::Error::new(io::ErrorKind::InvalidData, error.to_string()).into())
            }
            _ => Err(error),
        }
    })
}

fn read_resolution_lock(path: &Path) -> io::Result<PackageResolutionLock> {
    PackageResolutionLock::from_json(&fs::read(path)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
}

fn read_trait_artifacts(paths: &[PathBuf]) -> io::Result<Vec<TraitEnvironmentArtifact>> {
    paths
        .iter()
        .map(|path| {
            TraitEnvironmentArtifact::from_json(&fs::read(path)?)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
        })
        .collect::<Result<Vec<_>, io::Error>>()
}

pub(super) fn package_module_path(module: Option<&Module>, input_path: &Path) -> String {
    module
        .and_then(|module| module.header.as_ref())
        .map(|header| header.path.render())
        .unwrap_or_else(|| input_path.to_string_lossy().into_owned())
}

pub(super) fn source_fingerprints(source: &str) -> TraitArtifactFingerprints {
    TraitArtifactFingerprints {
        compiler: env!("CARGO_PKG_VERSION").into(),
        stdlib: "current".into(),
        source: format!("{:x}", Sha256::digest(source.as_bytes())),
    }
}

pub(super) fn infer_from_source_set(
    source: &CompilationSource<'_>,
    config: &TypecheckConfig,
    locked: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
) -> Result<TypecheckReport, Box<dyn std::error::Error>> {
    // When the entry failed to parse, report its parse diagnostics as the single-module path does.
    let Some(entry_module) = source.module else {
        return Ok(TypecheckReport::default());
    };
    // 単独のファイルは、内蔵モジュールと組にするときもモジュール名を省ける。
    let entry_path = if source.additional.is_empty() && entry_module.header.is_none() {
        "main".to_owned()
    } else {
        declared_module_path(
            source.input,
            entry_module,
            "language.module.entry_header_missing",
        )?
    };
    let entry_path = entry_path.trim_start_matches("::").to_string();
    let modules = source_module_views(entry_module, &entry_path, source);
    let path_syntax = std::iter::once(source.entry_path_syntax)
        .chain(source.additional_path_syntax.iter().map(Vec::as_slice))
        .collect::<Vec<_>>();
    if let Some((lock, artifacts)) = locked {
        return TypecheckDriver::infer_source_modules_with_lock(
            &modules,
            0,
            config,
            &path_syntax,
            lock,
            artifacts,
        )
        // ロックなしの経路と同じく、安定したエラーコードを含む表示にする。
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()).into());
    }
    Ok(
        TypecheckDriver::infer_source_modules_with_path_syntax(&modules, 0, config, &path_syntax)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?,
    )
}

fn source_module_views<'a>(
    entry_module: &'a Module,
    entry_path: &'a str,
    source: &'a CompilationSource<'a>,
) -> Vec<SourceModuleInput<'a>> {
    let mut modules = Vec::with_capacity(source.additional.len() + 1);
    modules.push(SourceModuleInput {
        module_path: entry_path,
        module: entry_module,
        source: Some(source.text),
    });
    modules.extend(source.additional.iter().zip(source.additional_texts).map(
        |((module_path, module), text)| SourceModuleInput {
            module_path,
            module,
            source: Some(text),
        },
    ));
    modules
}
