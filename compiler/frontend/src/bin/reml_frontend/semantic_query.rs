//! Loads semantic-query input, runs inference and projection, and emits results in order. The caller retains all owned values.
use super::typecheck_setup::install_typecheck_config;
use reml_contracts::trait_environment::{PackageResolutionLock, TraitEnvironmentArtifact};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::path_syntax::PathSyntaxNode;
use reml_frontend::semantic_query::build_function_query;
use reml_frontend::semantic_query::build_function_query_with_lock;
use reml_frontend::typeck::artifacts_use_embedded_modules;
use reml_frontend::typeck::uses_embedded_module;
use reml_frontend::typeck::SourceModuleInput;
use reml_frontend::typeck::TraitArtifactFingerprints;
use reml_frontend::typeck::TypecheckConfig;
use reml_frontend::typeck::TypecheckDriver;
use reml_frontend::typeck::TypecheckReport;
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io;
#[path = "semantic_query_arguments.rs"]
mod arguments;
use arguments::parse_arguments;
pub(super) fn try_run_semantic_query_command() -> Result<bool, Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some("semantic-query") {
        return Ok(false);
    }
    let mut function = None;
    let mut input = None;
    let mut trait_lock = None;
    let mut trait_artifacts = Vec::new();
    let mut capabilities = Vec::new();
    parse_arguments(
        &mut args,
        &mut function,
        &mut input,
        &mut trait_lock,
        &mut trait_artifacts,
        &mut capabilities,
    )?;
    let function = function.ok_or("semantic-query には --function <NAME|DefId> が必要です")?;
    let input = input.ok_or("semantic-query には入力ファイルが必要です")?;
    let source = fs::read_to_string(input)?;
    let parsed = reml_frontend::analysis::analyze_source(&source);
    let module = parsed
        .value
        .as_ref()
        .ok_or("semantic-query: parser did not produce a module")?;
    let config = TypecheckConfig::builder()
        .runtime_capabilities(capabilities)
        .build();
    install_typecheck_config(&config)?;
    let lock = trait_lock
        .as_ref()
        .map(|path| {
            PackageResolutionLock::from_json(&fs::read(path)?)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
        })
        .transpose()?;
    if lock.is_none() && !trait_artifacts.is_empty() {
        return Err("--trait-artifact には --trait-lock が必要です".into());
    }
    let available_artifacts = trait_artifacts
        .iter()
        .map(|path| {
            TraitEnvironmentArtifact::from_json(&fs::read(path)?)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
        })
        .collect::<Result<Vec<_>, io::Error>>()?;
    let mut report = infer_report(
        module,
        &config,
        lock.as_ref(),
        &source,
        &available_artifacts,
        &parsed.path_syntax,
    )?;
    let grants = config
        .runtime_capabilities
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    report.mir.apply_capability_grants_with_source(
        config.attribute_capability_grant_stage().as_str(),
        Some(config.attribute_capability_grant_source()),
        &grants,
    );
    let artifact = build_artifact(&report, &function, &source, lock.as_ref())?;
    serde_json::to_writer_pretty(io::stdout().lock(), &artifact)?;
    println!();
    Ok(true)
}
fn infer_report(
    module: &Module,
    config: &TypecheckConfig,
    lock: Option<&PackageResolutionLock>,
    source: &str,
    available_artifacts: &[TraitEnvironmentArtifact],
    path_syntax: &[PathSyntaxNode],
) -> Result<TypecheckReport, Box<dyn std::error::Error>> {
    if let Some(lock) = lock {
        let module_path = module
            .header
            .as_ref()
            .map(|header| header.path.render())
            .ok_or("semantic-query requires an explicit module header")?;
        if uses_embedded_module(module) || artifacts_use_embedded_modules(available_artifacts) {
            let sources = [SourceModuleInput {
                module_path: module_path.trim_start_matches("::"),
                module,
                source: Some(source),
            }];
            return TypecheckDriver::infer_source_modules_with_lock(
                &sources,
                0,
                config,
                &[path_syntax],
                lock,
                available_artifacts,
            )
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()).into());
        }
        Ok(
            TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
                Some(module),
                config,
                lock,
                &module_path,
                TraitArtifactFingerprints {
                    compiler: env!("CARGO_PKG_VERSION").into(),
                    stdlib: "current".into(),
                    source: format!("{:x}", Sha256::digest(source.as_bytes())),
                },
                available_artifacts,
                path_syntax,
            )
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?
            .report,
        )
    } else {
        Ok(TypecheckDriver::infer_module(Some(module), config))
    }
}

fn build_artifact(
    report: &TypecheckReport,
    function: &str,
    source: &str,
    lock: Option<&PackageResolutionLock>,
) -> Result<reml_analysis_model::semantic_query::SemanticQueryArtifact, Box<dyn std::error::Error>> {
    if let Some(lock) = lock {
        build_function_query_with_lock(report, function, source, Some(lock))
    } else {
        build_function_query(report, function, source)
    }
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()).into())
}
