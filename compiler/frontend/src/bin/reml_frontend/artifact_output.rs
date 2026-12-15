//! Publishes artifacts in order and handles dual-write and JSON file sinks.
use super::typeck_artifacts::{ConstraintFile, TypeckArtifacts, TypeckDebugFile, TypedAstFile};
use super::typeck_observation::{
    build_impl_registry_payload, ImplRegistryFile, TypecheckMetricsPayload,
};
use reml_frontend::{
    diagnostic::StageAuditPayload,
    parser::{ast::Module, ParseResult},
    semantics::typed,
    typeck::{
        DualWriteGuards, TypecheckConfig, TypecheckMetrics, TypecheckViolation,
        TypedFunctionSummary,
    },
};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
pub(super) struct TypeckOutputPaths<'a> {
    pub(super) constraints: Option<&'a Path>,
    pub(super) debug: Option<&'a Path>,
    pub(super) metrics: Option<&'a Path>,
    pub(super) registry: Option<&'a Path>,
}
pub(super) struct ObservationInputs<'a> {
    pub(super) metrics: &'a TypecheckMetrics,
    pub(super) functions: &'a [TypedFunctionSummary],
    pub(super) violations: &'a [TypecheckViolation],
    pub(super) module: &'a typed::TypedModule,
    pub(super) used_impls: &'a [String],
}
impl<'a> ObservationInputs<'a> {
    fn metrics_payload(&self, stage: &StageAuditPayload) -> TypecheckMetricsPayload<'a> {
        TypecheckMetricsPayload::new(self.metrics, self.functions, self.violations, stage)
    }
    fn registry_payload(&self, run: Option<&str>, case: Option<&str>) -> ImplRegistryFile {
        build_impl_registry_payload(self.module, self.used_impls, run, case)
    }
}
pub(super) fn publish_before_mir(
    ast_path: Option<&Path>,
    typed_path: Option<&Path>,
    module: Option<&Module>,
    typed_ast: &TypedAstFile,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = ast_path {
        if let Some(ast) = module {
            write_json_file(path, ast)?;
        }
    }

    if let Some(path) = typed_path {
        write_json_file(path, typed_ast)?;
    }
    Ok(())
}
pub(super) fn publish_after_mir(
    paths: TypeckOutputPaths<'_>,
    constraints: &ConstraintFile,
    debug: &TypeckDebugFile,
    observation: &ObservationInputs<'_>,
    stage: &StageAuditPayload,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = paths.constraints {
        write_json_file(path, constraints)?;
    }
    if let Some(path) = paths.debug {
        write_json_file(path, debug)?;
    }
    publish_observation(paths.metrics, paths.registry, observation, stage)
}
fn publish_observation(
    metrics_path: Option<&Path>,
    registry_path: Option<&Path>,
    observation: &ObservationInputs<'_>,
    stage: &StageAuditPayload,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = metrics_path {
        let payload = observation.metrics_payload(stage);
        write_json_file(path, &payload)?;
    }
    if let Some(path) = registry_path {
        let payload = observation.registry_payload(None, None);
        write_json_file(path, &payload)?;
    }
    Ok(())
}
pub(super) fn write_dualwrite_typeck_payload(
    guards: &DualWriteGuards,
    observation: &ObservationInputs<'_>,
    config: &TypecheckConfig,
    artifacts: &TypeckArtifacts,
    stage_payload: &StageAuditPayload,
) -> Result<(), Box<dyn std::error::Error>> {
    guards.write_json("typeck/config.json", config)?;
    let payload = observation.metrics_payload(stage_payload);
    guards.write_json("typeck/metrics.json", &payload)?;
    write_dualwrite_typed_payloads(guards, artifacts)?;
    let (run_label, case_label) = guards.labels();
    let impl_registry =
        observation.registry_payload(Some(run_label.as_ref()), Some(case_label.as_ref()));
    guards.write_json("typeck/impl-registry.rust.json", &impl_registry)?;
    Ok(())
}
fn write_dualwrite_typed_payloads(
    guards: &DualWriteGuards,
    artifacts: &TypeckArtifacts,
) -> Result<(), Box<dyn std::error::Error>> {
    guards.write_json("typeck/typed-ast.rust.json", &artifacts.typed_ast)?;
    guards.write_json("typeck/mir.rust.json", &artifacts.mir)?;
    guards.write_json("typeck/constraints.rust.json", &artifacts.constraints)?;
    guards.write_json("typeck/typeck-debug.rust.json", &artifacts.debug)?;
    Ok(())
}
pub(super) fn write_dualwrite_parse_payload(
    guards: &DualWriteGuards,
    result: &ParseResult<Module>,
    run_config_value: &Value,
) -> Result<(), Box<dyn std::error::Error>> {
    guards.write_json("parse/ast.rust.json", &result.value)?;
    let cache_payload = parse_cache_payload(result);
    guards.write_json("parse/packrat_cache.json", &cache_payload)?;
    guards.write_json("parse/parser_run_config.rust.json", run_config_value)?;
    Ok(())
}
fn parse_cache_payload(result: &ParseResult<Module>) -> Value {
    json!({
        "packrat_stats": result.packrat_stats,
        "packrat_snapshot": result.packrat_snapshot,
        "packrat_cache": result.packrat_cache,
    })
}

pub(super) fn write_json_file(
    path: &Path,
    value: &impl Serialize,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(value)?;
    std::fs::write(path, json)?;
    Ok(())
}
