//! Projects standard API completion and hover from the current contract independently of document state and host.
use super::positions::lsp_position_to_byte_offset;
use reml_contracts::std_parse_availability::{
    self, StdParseAvailabilityStatus, StdParseEngineAvailability, StdParseOperationAvailability,
};
use reml_contracts::stdlib::v3::{
    ExecutionContractV3, FrontendSemantics, SurfaceCatalogEntry, SurfaceKey, BUFFER_GENERATE,
    STDLIB_CONTRACT_V3_SCHEMA_VERSION,
};
use reml_contracts::stdlib::{self, FrontendBinding, Signature};
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
        .filter_map(|entry| math_completion_item(entry, &surfaces, &executions, prefix))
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
        .map(parse_completion_item)
        .collect()
}

pub(super) fn build_storage_completion_items(prefix: &str) -> Vec<Value> {
    let buffer_constructor = prefix.starts_with("Buffer.");
    if !buffer_constructor && !is_storage_api_path(prefix) {
        return Vec::new();
    }
    storage_signatures()
        .filter(|(path, _)| {
            if buffer_constructor {
                path == BUFFER_GENERATE && "Buffer.generate".starts_with(prefix)
            } else {
                path.starts_with(prefix)
            }
        })
        .map(|(path, signature)| {
            let label = if buffer_constructor { "Buffer.generate" } else { &path };
            json!({
                "label": label,
                "insertText": label.rsplit('.').next().expect("格納操作の名前"),
                "kind": 3,
                "detail": format!("effect {{{}}}", signature.effects.effects.join(", ")),
                "data": {
                    "stdApiId": path,
                    "contractVersion": STDLIB_CONTRACT_V3_SCHEMA_VERSION,
                }
            })
        })
        .collect()
}

pub(super) fn build_storage_api_hover(source: &str, line: u32, character: u32) -> Option<Value> {
    let path = qualified_path_at_position(source, line, character)?;
    let canonical = if path == "Buffer.generate" { BUFFER_GENERATE } else { path };
    if !is_storage_api_path(canonical) {
        return None;
    }
    let (_, signature) = storage_signatures().find(|(actual, _)| actual == canonical)?;
    let effects = signature.effects.effects.join(", ");
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!("**`{path}`**\n\n`effect {{{effects}}}`\n\nフロントエンド・公開 MIR")
        }
    }))
}

fn is_storage_api_path(path: &str) -> bool {
    path.starts_with("base.builtin.slot.")
        || path.starts_with("base.builtin.buffer.")
        || path.starts_with("base.builtin.read_view.")
        || path.starts_with("std.collections.buffer.")
        || path.starts_with("std.collections.queue.")
}

fn storage_signatures() -> impl Iterator<Item = (String, Signature)> {
    [
        stdlib::v3::builtin_storage_catalog_contract,
        stdlib::v3::collections_buffer_catalog_contract,
        stdlib::v3::collections_queue_catalog_contract,
    ]
    .into_iter()
    .flat_map(|build| {
        let contract = build();
        contract.frontend.into_iter().filter_map(move |entry| {
            let signature = entry.signature?;
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.key == entry.surface_key)?;
            Some((surface.canonical_path.clone(), signature))
        })
    })
}

pub(super) fn build_execution_graph_completion_items(prefix: &str) -> Vec<Value> {
    if !prefix.starts_with("std.concurrency.plan") {
        return Vec::new();
    }
    EXECUTION_GRAPH_API
        .iter()
        .filter(|(path, _)| path.starts_with(prefix))
        .map(|(path, signature)| graph_completion_item(path, signature))
        .collect()
}

pub(super) fn build_execution_graph_api_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let path = qualified_path_at_position(source, line, character)?;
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

fn qualified_path_at_position(source: &str, line: u32, character: u32) -> Option<&str> {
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
    let path = qualified_path_at_position(source, line, character)?;
    let entry = std_parse_availability::operation(path).ok()??;
    let mut lines = vec![
        format!("**`{}` availability**", entry.operation),
        format!("- contract route: `{}`", entry.contract_route),
    ];
    for engine in entry.engines {
        lines.push(parse_availability_line(&engine));
    }
    Some(json!({
        "contents": { "kind": "markdown", "value": lines.join("\n") }
    }))
}

fn math_completion_item(
    entry: FrontendSemantics,
    surfaces: &BTreeMap<SurfaceKey, SurfaceCatalogEntry>,
    executions: &BTreeMap<SurfaceKey, ExecutionContractV3>,
    prefix: &str,
) -> Option<Value> {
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
}

fn parse_completion_item(entry: StdParseOperationAvailability) -> Value {
    let availability = entry
        .engines
        .iter()
        .map(|engine| format!("{}={:?}", engine.engine, engine.status).to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(", ");
    let detail = stdlib::v3::parse_value_signature(&entry.operation)
        .and_then(|signature| parse_signature_text(&entry.operation, &signature))
        .map(|signature| format!("{signature}\n{availability}"))
        .unwrap_or(availability);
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
}

/// 公開宣言から、名前付き型だけで書ける閉じた署名を組み立てる。
/// 誤った型や制約を表示するよりも、未対応の形式では実行可否だけを示す。
pub(super) fn parse_signature_text(path: &str, signature: &Signature) -> Option<String> {
    fn render(ty: &stdlib::TypeExpr) -> Option<String> {
        use stdlib::{PrimitiveType, TypeExpr};
        Some(match ty {
            TypeExpr::Primitive { primitive } => match primitive {
                PrimitiveType::Unit => "()",
                PrimitiveType::Bool => "bool",
                PrimitiveType::Int => "int",
                PrimitiveType::Float => "float",
                PrimitiveType::Char => "char",
                PrimitiveType::String => "string",
                PrimitiveType::Bytes => "bytes",
                _ => return None,
            }
            .into(),
            TypeExpr::Variable { name } => name.clone(),
            TypeExpr::Named { path, arguments } if arguments.is_empty() => path.clone(),
            TypeExpr::Named { path, arguments } => {
                let args = arguments.iter().map(render).collect::<Option<Vec<_>>>()?;
                format!("{path}<{}>", args.join(", "))
            }
            _ => return None,
        })
    }

    if !signature.effects.effects.is_empty()
        || signature.effects.open_row.is_some()
        || signature
            .type_parameters
            .iter()
            .any(|t| !t.constraints.is_empty())
    {
        return None;
    }
    let name = path.rsplit('.').next()?;
    let vars = signature
        .type_parameters
        .iter()
        .map(|t| t.name.as_str())
        .collect::<Vec<_>>();
    let generics = if vars.is_empty() {
        String::new()
    } else {
        format!("<{}>", vars.join(", "))
    };
    let params = signature
        .parameters
        .iter()
        .map(|p| Some(format!("{}: {}", p.name, render(&p.ty)?)))
        .collect::<Option<Vec<_>>>()?;
    Some(format!(
        "fn {name}{generics}({}) -> {}",
        params.join(", "),
        render(&signature.result)?
    ))
}

fn graph_completion_item(path: &&str, signature: &&str) -> Value {
    json!({
        "label": path,
        "kind": 3,
        "detail": signature,
        "data": {
            "wireSchema": reml_contracts::execution_graph::EXECUTION_GRAPH_SCHEMA_VERSION,
            "abiSchema": reml_contracts::execution_graph_abi::EXECUTION_GRAPH_ABI_SCHEMA_VERSION,
        }
    })
}

fn parse_availability_line(engine: &StdParseEngineAvailability) -> String {
    let status = match engine.status {
        StdParseAvailabilityStatus::Supported => "supported",
        StdParseAvailabilityStatus::Blocked => "blocked",
        StdParseAvailabilityStatus::Unsupported => "unsupported",
    };
    format!(
        "- `{}`: **{}** (`{}`, stage `{}`)",
        engine.engine, status, engine.reason_code, engine.evidence_stage
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_operations_of_both_layers_are_offered() {
        for path in [
            BUFFER_GENERATE,
            stdlib::v3::BUFFER_MAX_BY_KEY,
            stdlib::v3::QUEUE_PUSH_BACK,
        ] {
            let items = build_storage_completion_items(path);
            assert_eq!(items.len(), 1, "{path}");
            assert_eq!(items[0]["label"], path);
            assert!(build_storage_api_hover(path, 0, 0).is_some(), "{path}");
        }
    }
}
