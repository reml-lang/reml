//! Projects standard API completion and hover from the current contract independently of document state and host.
use super::lsp_position_to_byte_offset;
use reml_contracts::std_parse_availability::{self, StdParseAvailabilityStatus};
use reml_contracts::stdlib::v3::STDLIB_CONTRACT_V3_SCHEMA_VERSION;
use reml_contracts::stdlib::{self, FrontendBinding};
use serde_json::{json, Value};

const EXECUTION_GRAPH_API: &[(&str, &str)] = &[
    ("std.concurrency.plan.flow", "fn (() -> O) -> ExecutionGraph<Unit, O>"),
    ("std.concurrency.plan.then_step", "fn (ExecutionGraph<I, A>, (A -> O)) -> ExecutionGraph<I, O>"),
    ("std.concurrency.plan.fail_on_error", "fn ExecutionGraph<I, Result<O, E>> -> ExecutionGraph<I, O>"),
    ("std.concurrency.plan.validate", "fn ExecutionGraph<I, O> -> Result<ExecutionGraph<I, O>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.run", "fn (ExecutionGraph<I, O>, I, PlanRunOptions) -> Result<O, ExecutionGraphError>"),
    ("std.concurrency.plan.builder.create", "fn () -> (PlanBuilder<Unit>, OutputPort<Unit>)"),
    ("std.concurrency.plan.builder.add_source", "fn (PlanBuilder<I>, (() -> O)) -> (PlanBuilder<I>, NodeHandle, OutputPort<O>)"),
    ("std.concurrency.plan.builder.add_step", "fn (PlanBuilder<I>, (A -> O)) -> (PlanBuilder<I>, NodeHandle, InputPort<A>, OutputPort<O>)"),
    ("std.concurrency.plan.builder.connect", "fn (PlanBuilder<I>, OutputPort<T>, InputPort<T>) -> Result<PlanBuilder<I>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.builder.order_before", "fn (PlanBuilder<I>, NodeHandle, NodeHandle) -> Result<PlanBuilder<I>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.builder.finish", "fn (PlanBuilder<I>, OutputPort<O>) -> Result<ExecutionGraph<I, O>, ExecutionGraphDefinitionError>"),
];

/// Returns the qualified path prefix before the cursor.
pub(super) fn completion_path_prefix(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<String> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let before = &text[..offset.min(text.len())];
    let start = before
        .char_indices()
        .rev()
        .find_map(|(index, ch)| {
            (!(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'))
                .then_some(index + ch.len_utf8())
        })
        .unwrap_or(0);
    let prefix = &before[start..];
    (!prefix.is_empty()).then(|| prefix.to_string())
}

/// Builds completion candidates from the shared `std.math` contract.
pub(super) fn build_std_math_completion_items(prefix: &str) -> Vec<Value> {
    if !prefix.starts_with("std.math") {
        return Vec::new();
    }
    let contract = stdlib::v3::math_values_catalog_contract();
    let surfaces = contract
        .surfaces
        .into_iter()
        .map(|surface| (surface.key.clone(), surface))
        .collect::<std::collections::BTreeMap<_, _>>();
    let executions = contract
        .execution
        .into_iter()
        .map(|execution| (execution.surface_key.clone(), execution))
        .collect::<std::collections::BTreeMap<_, _>>();
    contract
        .frontend
        .into_iter()
        .filter(|entry| entry.binding == FrontendBinding::Generated)
        .filter_map(|entry| {
            let surface = surfaces.get(&entry.surface_key)?;
            let execution = executions.get(&entry.surface_key)?;
            surface.canonical_path.starts_with(prefix).then(|| {
                let signature = entry.signature.expect("std.math contract signature");
            json!({
                "label": surface.canonical_path,
                "kind": 3,
                "detail": format!(
                    "{}; {}; feature={}",
                    signature.id,
                    surface.specification_owner,
                    execution.availability.required_features.first().map(String::as_str).unwrap_or("none")
                ),
                "data": {
                    "stdApiId": surface.canonical_path,
                    "contractVersion": STDLIB_CONTRACT_V3_SCHEMA_VERSION,
                }
            })
            })
        })
        .collect()
}

/// Builds `std.parse` completion candidates from the generated availability contract.
pub(super) fn build_std_parse_completion_items(prefix: &str) -> Vec<Value> {
    if !prefix.starts_with("std.parse") {
        return Vec::new();
    }
    std_parse_availability::projection()
        .expect("checked-in std.parse availability matrix must be valid")
        .operations
        .into_iter()
        .filter(|entry| entry.operation.starts_with(prefix))
        .map(|entry| {
            let detail = entry
                .engines
                .iter()
                .map(|engine| format!("{}={:?}", engine.engine, engine.status).to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join(", ");
            // 新たな署名の表示は両経路に同じ条件で加え、従来の実行可否・
            // 候補順・直列化・割り当て量を引き続き照合する。
            let detail = stdlib::v3::parse_value_signature(&entry.operation)
                .and_then(|s| super::current::parse_signature_text(&entry.operation, &s))
                .map(|signature| format!("{signature}\n{detail}"))
                .unwrap_or(detail);
            json!({
                "label": entry.operation,
                "kind": 3,
                "detail": detail,
                "data": {
                    "availabilitySchema": std_parse_availability::STD_PARSE_AVAILABILITY_SCHEMA,
                    "contractRoute": entry.contract_route,
                    "engines": entry.engines,
                }
            })
        })
        .collect()
}

pub(super) fn build_execution_graph_completion_items(prefix: &str) -> Vec<Value> {
    if !prefix.starts_with("std.concurrency.plan") {
        return Vec::new();
    }
    EXECUTION_GRAPH_API
        .iter()
        .filter(|(path, _)| path.starts_with(prefix))
        .map(|(path, signature)| {
            json!({
                "label": path,
                "kind": 3,
                "detail": signature,
                "data": {
                    "wireSchema": reml_contracts::execution_graph::EXECUTION_GRAPH_SCHEMA_VERSION,
                    "abiSchema": reml_contracts::execution_graph_abi::EXECUTION_GRAPH_ABI_SCHEMA_VERSION,
                }
            })
        })
        .collect()
}

pub(super) fn build_execution_graph_api_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let path = std_parse_path_at_position(source, line, character)?;
    let (_, signature) = EXECUTION_GRAPH_API
        .iter()
        .find(|(candidate, _)| *candidate == path)?;
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!(
                "**`{path}`**\n\n`{signature}`\n\nTyped execution graph API; wire `{}`, ABI `{}`.",
                reml_contracts::execution_graph::EXECUTION_GRAPH_SCHEMA_VERSION,
                reml_contracts::execution_graph_abi::EXECUTION_GRAPH_ABI_SCHEMA_VERSION,
            )
        }
    }))
}

pub(super) fn std_parse_path_at_position(source: &str, line: u32, character: u32) -> Option<&str> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let is_path = |ch: char| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.';
    let start = source[..offset.min(source.len())]
        .char_indices()
        .rev()
        .find_map(|(index, ch)| (!is_path(ch)).then_some(index + ch.len_utf8()))
        .unwrap_or(0);
    let end = source[offset.min(source.len())..]
        .char_indices()
        .find_map(|(index, ch)| (!is_path(ch)).then_some(offset + index))
        .unwrap_or(source.len());
    (start < end).then_some(&source[start..end])
}

pub(super) fn build_std_parse_availability_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let path = std_parse_path_at_position(source, line, character)?;
    let entry = std_parse_availability::operation(path).ok()??;
    let mut lines = vec![
        format!("**`{}` availability**", entry.operation),
        format!("- contract route: `{}`", entry.contract_route),
    ];
    for engine in entry.engines {
        let status = match engine.status {
            StdParseAvailabilityStatus::Supported => "supported",
            StdParseAvailabilityStatus::Blocked => "blocked",
            StdParseAvailabilityStatus::Unsupported => "unsupported",
        };
        lines.push(format!(
            "- `{}`: **{}** (`{}`, stage `{}`)",
            engine.engine, status, engine.reason_code, engine.evidence_stage
        ));
    }
    Some(json!({
        "contents": { "kind": "markdown", "value": lines.join("\n") }
    }))
}
