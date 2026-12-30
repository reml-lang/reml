//! Builds typed AST, constraint, and debug artifacts and handles snapshots and display.
use super::SCHEMA_VERSION;
use reml_frontend::{
    diagnostic::StageAuditPayload,
    semantics::{mir, typed},
    span::Span,
    typeck::{
        Constraint, PackageCodeReference, RecoverConfig, RuntimeCapability, StageContext,
        StageTraceStep, TypeRowMode, TypecheckConfig, TypecheckMetrics, TypecheckReport,
        TypecheckViolation, TypedFunctionSummary,
    },
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
#[derive(Clone, Serialize)]
/// Bundle of type-checking artifacts.
pub(super) struct TypeckArtifacts {
    pub(super) typed_ast: TypedAstFile,
    pub(super) constraints: ConstraintFile,
    pub(super) debug: TypeckDebugFile,
    pub(super) mir: mir::MirModule,
    #[serde(skip)]
    pub(super) required_package_code: BTreeMap<String, PackageCodeReference>,
}

#[derive(Clone, Serialize)]
/// JSON output format for a typed AST.
pub(super) struct TypedAstFile {
    input: String,
    function_summaries: Vec<FunctionSummaryExport>,
    rendered: String,
    pub(super) module: typed::TypedModule,
}

#[derive(Clone, Serialize)]
/// JSON output format for constraint information.
pub(super) struct ConstraintFile {
    function_summaries: Vec<FunctionSummaryExport>,
    stats: ConstraintStats,
    total_constraints: usize,
    breakdown: Vec<ConstraintBucket>,
    functions: Vec<FunctionConstraintSummary>,
    constraints: Vec<Constraint>,
    used_impls: Vec<String>,
}

#[derive(Clone, Serialize)]
/// JSON output format for a function summary.
struct FunctionSummaryExport {
    name: String,
    param_count: usize,
    return_type: String,
    effect_row: String,
    span: Span,
    dict_refs: usize,
}

#[derive(Clone, Serialize, Default)]
/// JSON output format for constraint statistics.
struct ConstraintStats {
    unify_calls: usize,
    ast_nodes: usize,
    token_count: usize,
}

#[derive(Clone, Serialize)]
/// One row in the constraint breakdown.
struct ConstraintBucket {
    metric: String,
    count: usize,
}

#[derive(Clone, Serialize)]
/// Constraint summary for one function.
struct FunctionConstraintSummary {
    name: String,
    constraints: usize,
    typed_exprs: usize,
    unresolved_identifiers: usize,
}

#[derive(Clone, Serialize)]
/// Describes branching behavior of an active pattern.
struct ActivePatternBranchPlan {
    on_match: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    on_miss: Option<String>,
}

#[derive(Clone, Serialize)]
/// Lowering information for an active pattern.
struct ActivePatternLowering {
    name: String,
    kind: typed::ActivePatternKind,
    carrier: typed::ActiveReturnCarrier,
    has_miss_path: bool,
    span: Span,
    branches: ActivePatternBranchPlan,
}

#[derive(Clone, Serialize)]
/// JSON output format for type-checking debug information.
pub(super) struct TypeckDebugFile {
    schema_version: &'static str,
    effect_context: StageContext,
    type_row_mode: TypeRowMode,
    recover: RecoverConfig,
    runtime_capabilities: Vec<RuntimeCapability>,
    trace_enabled: bool,
    stage_trace: Vec<StageTraceStep>,
    used_impls: Vec<String>,
    metrics: TypecheckMetrics,
    violations: Vec<TypecheckViolation>,
    active_patterns: Vec<ActivePatternLowering>,
    match_lowerings: Vec<mir::MatchLoweringPlan>,
    pub(super) mir: mir::MirModule,
}

/// Builds function summaries from a typed module.
fn build_function_summaries(
    module: &typed::TypedModule,
    metrics: &[TypedFunctionSummary],
) -> Vec<FunctionSummaryExport> {
    let mut summaries = Vec::with_capacity(module.functions.len().max(metrics.len()));
    append_typed_summaries(&mut summaries, &module.functions, metrics);
    append_metric_summaries(&mut summaries, metrics);
    summaries
}

/// Builds lowering information for active patterns.
fn build_active_pattern_lowerings(module: &typed::TypedModule) -> Vec<ActivePatternLowering> {
    module
        .active_patterns
        .iter()
        .map(|pattern| {
            let branches = build_active_pattern_branches(&pattern.return_carrier);
            ActivePatternLowering {
                name: pattern.name.clone(),
                kind: pattern.kind.clone(),
                carrier: pattern.return_carrier.clone(),
                has_miss_path: pattern.has_miss_path,
                span: pattern.span,
                branches,
            }
        })
        .collect()
}

/// Formats the typed AST as human-readable text.
fn render_typed_module(module: &typed::TypedModule) -> String {
    if module.functions.is_empty() && module.active_patterns.is_empty() {
        return "=== Typed AST ===\n\n<empty>".to_string();
    }
    let mut lines = vec!["=== Typed AST ===".to_string()];
    if !module.active_patterns.is_empty() {
        lines.push("[active_patterns]".to_string());
        for pattern in &module.active_patterns {
            lines.push(render_active_pattern(pattern));
        }
    }
    if !module.functions.is_empty() {
        lines.push("[functions]".to_string());
        for function in &module.functions {
            lines.push(render_function(function));
        }
    }
    lines.join("\n\n")
}

impl TypeckArtifacts {
    /// Builds artifacts from a type-checking report.
    pub(super) fn new(
        input: &Path,
        report: &TypecheckReport,
        config: &TypecheckConfig,
        stage_payload: &StageAuditPayload,
    ) -> Self {
        let typed_module = report.typed_module.clone();
        let function_summaries = build_function_summaries(&typed_module, &report.functions);
        let typed_ast = build_typed_ast(input, typed_module, &function_summaries);
        let constraints = build_constraints(report, &function_summaries);
        let debug = build_debug(report, config, stage_payload);
        Self {
            typed_ast,
            constraints,
            debug,
            mir: report.executable_mir(),
            required_package_code: report.required_package_code().clone(),
        }
    }
}

fn build_typed_ast(
    input: &Path,
    typed_module: typed::TypedModule,
    function_summaries: &[FunctionSummaryExport],
) -> TypedAstFile {
    let rendered = render_typed_module(&typed_module);
    TypedAstFile {
        input: input.display().to_string(),
        function_summaries: function_summaries.to_vec(),
        rendered,
        module: typed_module,
    }
}

fn build_constraints(
    report: &TypecheckReport,
    function_summaries: &[FunctionSummaryExport],
) -> ConstraintFile {
    let functions = build_constraint_functions(&report.functions);
    let breakdown = build_constraint_breakdown(&report.metrics);
    ConstraintFile {
        function_summaries: function_summaries.to_vec(),
        stats: ConstraintStats {
            unify_calls: report.metrics.unify_calls,
            ast_nodes: report.metrics.ast_nodes,
            token_count: report.metrics.token_count,
        },
        total_constraints: report.metrics.constraints_total,
        breakdown,
        functions,
        constraints: report.constraints.clone(),
        used_impls: report.used_impls.clone(),
    }
}

fn build_constraint_functions(
    functions: &[TypedFunctionSummary],
) -> Vec<FunctionConstraintSummary> {
    functions
        .iter()
        .map(|function| FunctionConstraintSummary {
            name: function.name.clone(),
            constraints: function.constraints,
            typed_exprs: function.typed_exprs,
            unresolved_identifiers: function.unresolved_identifiers,
        })
        .collect()
}

fn build_constraint_breakdown(metrics: &TypecheckMetrics) -> Vec<ConstraintBucket> {
    metrics
        .constraint_breakdown
        .iter()
        .map(|(metric, count)| ConstraintBucket {
            metric: metric.clone(),
            count: *count,
        })
        .collect()
}

fn build_debug(
    report: &TypecheckReport,
    config: &TypecheckConfig,
    stage_payload: &StageAuditPayload,
) -> TypeckDebugFile {
    TypeckDebugFile {
        schema_version: SCHEMA_VERSION,
        effect_context: config.effect_context.clone(),
        type_row_mode: config.type_row_mode,
        recover: config.recover.clone(),
        runtime_capabilities: config.runtime_capabilities.clone(),
        trace_enabled: config.trace_enabled,
        stage_trace: stage_payload.stage_trace().to_vec(),
        used_impls: report.used_impls.clone(),
        metrics: report.metrics.clone(),
        violations: report.violations.clone(),
        active_patterns: build_active_pattern_lowerings(&report.typed_module),
        match_lowerings: mir::build_match_lowerings(&report.typed_module),
        mir: report.executable_mir(),
    }
}

fn append_typed_summaries(
    summaries: &mut Vec<FunctionSummaryExport>,
    functions: &[typed::TypedFunction],
    metrics: &[TypedFunctionSummary],
) {
    for (typed_fn, stats) in functions.iter().zip(metrics.iter()) {
        summaries.push(FunctionSummaryExport {
            name: typed_fn.name.clone(),
            param_count: typed_fn.params.len(),
            return_type: stats.return_type.clone(),
            effect_row: String::new(),
            span: typed_fn.span,
            dict_refs: typed_fn.dict_ref_ids.len(),
        });
    }
}

fn append_metric_summaries(
    summaries: &mut Vec<FunctionSummaryExport>,
    metrics: &[TypedFunctionSummary],
) {
    if summaries.len() < metrics.len() {
        for stats in &metrics[summaries.len()..] {
            summaries.push(FunctionSummaryExport {
                name: stats.name.clone(),
                param_count: stats.param_types.len(),
                return_type: stats.return_type.clone(),
                effect_row: String::new(),
                span: Span::default(),
                dict_refs: 0,
            });
        }
    }
}

fn build_active_pattern_branches(carrier: &typed::ActiveReturnCarrier) -> ActivePatternBranchPlan {
    match carrier {
        typed::ActiveReturnCarrier::OptionLike => ActivePatternBranchPlan {
            on_match: "Some(value) を束縛して現在のアームを評価".to_string(),
            on_miss: Some("None なら次のアームへフォールスルー".to_string()),
        },
        typed::ActiveReturnCarrier::Value => ActivePatternBranchPlan {
            on_match: "値を束縛して現在のアームを評価".to_string(),
            on_miss: None,
        },
    }
}

fn render_active_pattern(pattern: &typed::TypedActivePattern) -> String {
    let params = render_params(&pattern.params);
    let head = active_pattern_head(pattern);
    let carrier = active_pattern_carrier_label(&pattern.return_carrier);
    if params.is_empty() {
        format!(
            "{head} : {}{}",
            carrier,
            miss_path_label(pattern.has_miss_path)
        )
    } else {
        format!(
            "{head}({}) : {}{}",
            params,
            carrier,
            miss_path_label(pattern.has_miss_path)
        )
    }
}

fn render_params(params: &[typed::TypedParam]) -> String {
    params
        .iter()
        .map(|param| format!("{}: {}", param.name, param.ty))
        .collect::<Vec<_>>()
        .join(", ")
}

fn active_pattern_head(pattern: &typed::TypedActivePattern) -> String {
    match pattern.kind {
        typed::ActivePatternKind::Partial => format!("(|{}|_|)", pattern.name),
        typed::ActivePatternKind::Total => format!("(|{}|)", pattern.name),
    }
}

fn active_pattern_carrier_label(carrier: &typed::ActiveReturnCarrier) -> &'static str {
    match carrier {
        typed::ActiveReturnCarrier::OptionLike => "OptionLike",
        typed::ActiveReturnCarrier::Value => "Value",
    }
}

fn render_function(function: &typed::TypedFunction) -> String {
    let params = render_params(&function.params);
    format!(
        "fn {}({}) : {}",
        function.name, params, function.return_type
    )
}

#[cfg(test)]
#[path = "typeck_artifacts_tests.rs"]
mod tests;

fn miss_path_label(has_miss_path: bool) -> &'static str {
    if has_miss_path {
        " (miss -> next arm)"
    } else {
        ""
    }
}
