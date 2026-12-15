//! Collects CLI summary statistics and information about embedded DSLs.
use super::diagnostic_pipeline::FilterStats;
use indexmap::IndexMap;
use reml_frontend::dsl_exports::collect_dsl_export_descriptors;
use reml_frontend::{
    output::cli::{CliDslEmbedding, CliSummary},
    parser::ast::{Decl, DeclKind, ExprKind, Literal, LiteralKind, Module},
};
use serde_json::{json, Map, Value};
use std::path::Path;
/// Inputs for the CLI summary statistics.
pub(super) struct CliSummaryInput<'a> {
    pub(super) program_name: &'a str,
    pub(super) raw_args: &'a [String],
    pub(super) input_path: &'a Path,
    pub(super) module: Option<&'a Module>,
    pub(super) started_at: &'a str,
    pub(super) finished_at: &'a str,
    pub(super) runconfig_top_level: &'a Value,
    pub(super) parse_result: &'a Value,
    pub(super) stream_meta: &'a Value,
    pub(super) diagnostic_count: usize,
    pub(super) filter_stats: &'a FilterStats,
}

/// Builds summary statistics for CLI output.
pub(super) fn build_cli_summary(input: CliSummaryInput<'_>) -> CliSummary {
    let CliSummaryInput {
        program_name,
        raw_args,
        input_path,
        module,
        started_at,
        finished_at,
        runconfig_top_level,
        parse_result,
        stream_meta,
        diagnostic_count,
        filter_stats,
    } = input;
    let stats = build_summary_stats(
        CommandLine {
            program_name,
            raw_args,
        },
        module,
        SummaryStatistics {
            runconfig_top_level,
            parse_result,
            stream_meta,
            diagnostic_count,
            filter_stats,
        },
    );
    CliSummary {
        inputs: vec![input_path.display().to_string()],
        started_at: started_at.to_string(),
        finished_at: finished_at.to_string(),
        artifact: None,
        stats,
        dsl_embeddings: collect_cli_dsl_embeddings(module),
    }
}

fn collect_cli_dsl_embeddings(module: Option<&Module>) -> Vec<CliDslEmbedding> {
    let Some(module) = module else {
        return Vec::new();
    };

    let mut bound_embeddings = IndexMap::new();
    collect_bound_cli_dsl_embeddings_from_module(module, &mut bound_embeddings);

    bound_embeddings.into_values().collect()
}

fn collect_bound_cli_dsl_embeddings_from_module(
    module: &Module,
    embeddings: &mut IndexMap<String, CliDslEmbedding>,
) {
    for decl in &module.decls {
        collect_bound_cli_dsl_embeddings_from_decl(decl, embeddings);
    }
}

fn collect_bound_cli_dsl_embeddings_from_module_body(
    body: &reml_frontend::parser::ast::ModuleBody,
    embeddings: &mut IndexMap<String, CliDslEmbedding>,
) {
    for decl in &body.decls {
        collect_bound_cli_dsl_embeddings_from_decl(decl, embeddings);
    }
}

fn collect_bound_cli_dsl_embeddings_from_decl(
    decl: &Decl,
    embeddings: &mut IndexMap<String, CliDslEmbedding>,
) {
    match &decl.kind {
        DeclKind::Let { pattern, value, .. } | DeclKind::Var { pattern, value, .. } => {
            collect_pattern_embedding(pattern, value, embeddings);
        }
        DeclKind::Const { name, value, .. } => {
            let Some(embedding) = extract_cli_dsl_embedding(value) else {
                return;
            };
            embeddings.insert(name.name.clone(), embedding);
        }
        DeclKind::Module(module_decl) => {
            collect_bound_cli_dsl_embeddings_from_module_body(&module_decl.body, embeddings);
        }
        _ => {}
    }
}

fn cli_decl_binding_name_from_pattern(
    pattern: &reml_frontend::parser::ast::Pattern,
) -> Option<String> {
    match &pattern.kind {
        reml_frontend::parser::ast::PatternKind::Var(ident) => Some(ident.name.clone()),
        _ => None,
    }
}

fn extract_cli_dsl_embedding(expr: &reml_frontend::parser::ast::Expr) -> Option<CliDslEmbedding> {
    let ExprKind::Call { callee, args } = &expr.kind else {
        return None;
    };
    if !matches_identifier_expr(callee, "embedded_dsl") {
        return None;
    }

    let (dsl_id, mode, has_lsp) = collect_embedding_arguments(args);
    let dsl_id = dsl_id?;
    embedding_record(dsl_id, mode, has_lsp, &expr.span)
}

fn matches_identifier_expr(expr: &reml_frontend::parser::ast::Expr, expected: &str) -> bool {
    matches!(&expr.kind, ExprKind::Identifier(ident) if ident.name == expected)
}

fn expr_ident_name(expr: &reml_frontend::parser::ast::Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(ident) => Some(ident.name.as_str()),
        _ => None,
    }
}

fn extract_string_literal(expr: &reml_frontend::parser::ast::Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => Some(value.clone()),
        _ => None,
    }
}

fn matches_none_literal(expr: &reml_frontend::parser::ast::Expr) -> bool {
    matches!(&expr.kind, ExprKind::Identifier(ident) if ident.name == "None")
}

fn extract_embedded_mode(expr: &reml_frontend::parser::ast::Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::FieldAccess { target, field, .. } => {
            if matches_identifier_expr(target, "EmbeddedMode") {
                Some(field.name.clone())
            } else {
                None
            }
        }
        ExprKind::ModulePath(path) => extract_embedded_mode_from_path(path),
        ExprKind::Identifier(ident) => Some(ident.name.clone()),
        _ => None,
    }
}

fn extract_embedded_mode_from_segments(
    segments: &[reml_frontend::parser::ast::Ident],
) -> Option<String> {
    let names = segments
        .iter()
        .map(|segment| segment.name.as_str())
        .collect::<Vec<_>>();
    extract_embedded_mode_from_names(&names)
}

fn extract_embedded_mode_from_names(names: &[&str]) -> Option<String> {
    if names.len() >= 2 && names.first().copied() == Some("EmbeddedMode") {
        names.last().map(|name| (*name).to_string())
    } else {
        None
    }
}

/// Statistics inputs borrowed only while building the summary.
struct SummaryStatistics<'a> {
    runconfig_top_level: &'a Value,
    parse_result: &'a Value,
    stream_meta: &'a Value,
    diagnostic_count: usize,
    filter_stats: &'a FilterStats,
}
struct CommandLine<'a> {
    program_name: &'a str,
    raw_args: &'a [String],
}
fn build_summary_stats(
    command: CommandLine<'_>,
    module: Option<&Module>,
    input: SummaryStatistics<'_>,
) -> Map<String, Value> {
    let SummaryStatistics {
        runconfig_top_level,
        parse_result,
        stream_meta,
        diagnostic_count,
        filter_stats,
    } = input;
    let mut stats = Map::new();
    stats.insert("diagnostic_count".to_string(), json!(diagnostic_count));
    stats.insert("filtering".to_string(), filtering_statistics(filter_stats));
    stats.insert("run_config".to_string(), runconfig_top_level.clone());
    stats.insert("parse_result".to_string(), parse_result.clone());
    stats.insert("stream_meta".to_string(), stream_meta.clone());
    stats.insert(
        "cli_command".to_string(),
        json!(render_command_line(command.program_name, command.raw_args)),
    );
    stats.insert(
        "dsl_exports".to_string(),
        json!(module
            .map(collect_dsl_export_descriptors)
            .unwrap_or_default()),
    );
    stats
}
fn filtering_statistics(filter_stats: &FilterStats) -> Value {
    json!({
        "suppressed": filter_stats.suppressed_by_filter,
        "audit_policy_dropped": filter_stats.audit_dropped,
        "audit_policy_anonymized": filter_stats.audit_anonymized,
    })
}
pub(super) fn render_command_line(program_name: &str, raw_args: &[String]) -> String {
    std::iter::once(program_name.to_owned())
        .chain(raw_args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn collect_embedding_arguments(
    args: &[reml_frontend::parser::ast::Expr],
) -> (Option<String>, Option<String>, bool) {
    let mut dsl_id = None;
    let mut mode = None;
    let mut has_lsp = false;
    for arg in args {
        let ExprKind::Assign { target, value } = &arg.kind else {
            continue;
        };
        let Some(name) = expr_ident_name(target) else {
            continue;
        };
        match name {
            "dsl_id" => dsl_id = extract_string_literal(value),
            "mode" => mode = extract_embedded_mode(value),
            "lsp" => has_lsp = !matches_none_literal(value),
            _ => {}
        }
    }

    (dsl_id, mode, has_lsp)
}
fn embedding_record(
    dsl_id: String,
    mode: Option<String>,
    has_lsp: bool,
    span: &reml_frontend::span::Span,
) -> Option<CliDslEmbedding> {
    Some(CliDslEmbedding {
        root_id: dsl_id.clone(),
        path: vec![dsl_id.clone()],
        depth: 0,
        edges: Vec::new(),
        dsl_id,
        span: Some(json!(span)),
        mode,
        parent_id: None,
        has_lsp,
    })
}

fn collect_pattern_embedding(
    pattern: &reml_frontend::parser::ast::Pattern,
    value: &reml_frontend::parser::ast::Expr,
    embeddings: &mut IndexMap<String, CliDslEmbedding>,
) {
    let Some(binding_name) = cli_decl_binding_name_from_pattern(pattern) else {
        return;
    };
    let Some(embedding) = extract_cli_dsl_embedding(value) else {
        return;
    };
    embeddings.insert(binding_name, embedding);
}

fn extract_embedded_mode_from_path(
    path: &reml_frontend::parser::ast::ModulePath,
) -> Option<String> {
    match path {
        reml_frontend::parser::ast::ModulePath::Root { segments } => {
            extract_embedded_mode_from_segments(segments)
        }
        reml_frontend::parser::ast::ModulePath::Relative { head, segments } => {
            extract_relative_embedded_mode(head, segments)
        }
    }
}
fn extract_relative_embedded_mode(
    head: &reml_frontend::parser::ast::RelativeHead,
    segments: &[reml_frontend::parser::ast::Ident],
) -> Option<String> {
    let mut names = Vec::new();
    if let reml_frontend::parser::ast::RelativeHead::PlainIdent(ident) = head {
        names.push(ident.name.as_str());
    }
    for segment in segments {
        names.push(segment.name.as_str());
    }
    extract_embedded_mode_from_names(&names)
}

#[cfg(test)]
#[path = "summary_output_tests.rs"]
mod tests;
