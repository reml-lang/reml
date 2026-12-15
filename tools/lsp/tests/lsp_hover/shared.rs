use reml_contracts::std_parse_availability::{self, StdParseAvailabilityStatus};
use reml_syntax::attribute_registry::{
    lookup_attribute, AttributeArgumentSchema, AttributePhase, AttributeStability,
};
use reml_syntax::diagnostic::json as diag_json;
use reml_syntax::parser::{ast::Module, ParserDriver, ParserOptions, RunConfig};
use reml_syntax::Span;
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

pub(super) fn build_attribute_hover(source: &str, line: u32, character: u32) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && is_attribute_name_char(bytes[start - 1] as char) {
        start -= 1;
    }
    let at = start.checked_sub(1)?;
    if bytes.get(at) != Some(&b'@') {
        return None;
    }
    let mut end = offset.min(bytes.len());
    while end < bytes.len() && is_attribute_name_char(bytes[end] as char) {
        end += 1;
    }
    let name = source.get(start..end)?;
    let spec = lookup_attribute(name)?;
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": attribute_documentation(spec),
        },
        "range": {
            "start": { "line": line, "character": character.saturating_sub((offset - at) as u32) },
            "end": { "line": line, "character": character + (end - offset) as u32 },
        }
    }))
}

pub(super) fn attribute_documentation(spec: &crate::attribute_registry::AttributeSpec) -> String {
    let targets = spec
        .targets
        .iter()
        .map(|target| format!("`{}`", target.label()))
        .collect::<Vec<_>>()
        .join(", ");
    let aliases = if spec.aliases.is_empty() {
        "none".to_string()
    } else {
        spec.aliases
            .iter()
            .map(|alias| format!("`@{alias}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "**`@{}`**\n\n- targets: {}\n- arguments: `{}`\n- phase: `{}`\n- stability: `{}`\n- owner: `{}`\n- aliases: {}",
        spec.name,
        targets,
        attribute_argument_label(spec.arguments),
        attribute_phase_label(spec.phase),
        attribute_stability_label(spec.stability),
        spec.owner,
        aliases,
    )
}

pub(super) fn attribute_argument_label(schema: AttributeArgumentSchema) -> String {
    match schema {
        AttributeArgumentSchema::None => "none".to_string(),
        AttributeArgumentSchema::Positional { min, max, value } => format!(
            "positional(min={min}, max={}, value={})",
            max.map_or_else(|| "unbounded".to_string(), |max| max.to_string()),
            value.label()
        ),
        AttributeArgumentSchema::Named(fields) => fields
            .iter()
            .map(|field| {
                let required = if field.required {
                    "required"
                } else {
                    "optional"
                };
                let aliases = if field.aliases.is_empty() {
                    String::new()
                } else {
                    format!(", aliases={}", field.aliases.join("|"))
                };
                format!(
                    "{}: {} ({required}{aliases})",
                    field.name,
                    field.value.label()
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

pub(super) const fn attribute_phase_label(phase: AttributePhase) -> &'static str {
    match phase {
        AttributePhase::Parse => "parse",
        AttributePhase::CfgExpansion => "cfg_expansion",
        AttributePhase::Discovery => "discovery",
        AttributePhase::TypeEffect => "type_effect",
        AttributePhase::Mir => "mir",
        AttributePhase::Backend => "backend",
        AttributePhase::Runtime => "runtime",
    }
}

pub(super) const fn attribute_stability_label(stability: AttributeStability) -> &'static str {
    match stability {
        AttributeStability::Stable => "stable",
        AttributeStability::Experimental => "experimental",
        AttributeStability::Deprecated => "deprecated",
        AttributeStability::Internal => "internal",
        AttributeStability::Unsupported => "unsupported",
    }
}

pub(super) fn is_attribute_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub(super) fn build_canonical_profile_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    let mut end = offset.min(bytes.len());
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let spelling = source.get(start..end)?;
    if spelling.is_empty() {
        return None;
    }
    let adapter = crate::lsp::canonical_profile();
    let profile = adapter.profile();
    let (entry, compatibility_id) = profile
        .entries
        .iter()
        .find(|entry| entry.canonical_spelling == spelling)
        .map(|entry| (entry, None))
        .or_else(|| {
            let alias = profile
                .aliases
                .iter()
                .find(|alias| alias.spelling == spelling)?;
            let entry = alias
                .redirect_id
                .as_deref()
                .and_then(|id| adapter.canonical_entry(id))?;
            Some((entry, Some(alias.id.as_str())))
        })?;
    let compatibility = compatibility_id
        .map(|id| format!("\n\nCompatibility entry: `{id}`; use the canonical spelling."))
        .unwrap_or_default();
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!(
                "Canonical `{}` (`{:?}`)\n\nProfile: `{}` version `{}`{}",
                entry.canonical_spelling,
                entry.role,
                profile.profile_id,
                profile.version,
                compatibility,
            )
        },
        "range": {
            "start": {"line": line, "character": byte_offset_to_lsp_character(source, line, start)?},
            "end": {"line": line, "character": byte_offset_to_lsp_character(source, line, end)?}
        }
    }))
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

pub(super) fn byte_offset_to_lsp_character(source: &str, line: u32, offset: usize) -> Option<u32> {
    let line_start = source
        .split_inclusive('\n')
        .take(line as usize)
        .map(str::len)
        .sum::<usize>();
    let slice = source.get(line_start..offset)?;
    u32::try_from(slice.encode_utf16().count()).ok()
}

pub(super) fn identifier_byte_range_at(source: &str, offset: usize) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    if start == bytes.len() || !is_ident_byte(bytes[start]) {
        start = start.checked_sub(1)?;
    }
    if !is_ident_byte(*bytes.get(start)?) {
        return None;
    }
    let mut end = start + 1;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    Some((start, end))
}

pub(super) fn is_ident_byte(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}

pub(super) fn lsp_position_to_byte_offset(text: &str, line: u32, character: u32) -> Option<usize> {
    let line_start = line_start_offset(text, line)?;
    let line_end = text[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(text.len());
    let line_slice = &text[line_start..line_end];
    utf16_column_to_byte_offset(line_slice, character).map(|offset| line_start + offset)
}

pub(super) fn line_start_offset(text: &str, line: u32) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    let mut current_line = 0_u32;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            current_line += 1;
            if current_line == line {
                return Some(idx + ch.len_utf8());
            }
        }
    }
    None
}

pub(super) fn utf16_column_to_byte_offset(line: &str, column: u32) -> Option<usize> {
    if column == 0 {
        return Some(0);
    }
    let mut units = 0_u32;
    for (byte_idx, ch) in line.char_indices() {
        if units == column {
            return Some(byte_idx);
        }
        units = units.checked_add(ch.len_utf16() as u32)?;
        if units > column {
            return None;
        }
    }
    if units == column {
        Some(line.len())
    } else {
        None
    }
}

pub(super) fn parse_lsp_module(source: &str) -> Option<Module> {
    let run_config = RunConfig::default();
    let options = ParserOptions::from_run_config(&run_config);
    ParserDriver::parse_with_options_and_run_config(source, options, run_config).value
}

pub(super) fn document_module_name(module: &Module, uri: &str) -> String {
    module
        .header
        .as_ref()
        .map(|header| header.path.render().trim_start_matches("::").to_string())
        .unwrap_or_else(|| logical_module_name_from_uri(uri))
}

pub(super) fn logical_module_name_from_uri(uri: &str) -> String {
    uri.strip_prefix("file:///")
        .unwrap_or(uri)
        .trim_start_matches('/')
        .trim_end_matches(".reml")
        .replace('/', ".")
}

pub(super) fn span_to_lsp_range(span: Span, source: &str) -> Value {
    let index = diag_json::LineIndex::new(source);
    let (start_line, start_col) = index.line_col(span.start as usize);
    let (end_line, end_col) = index.line_col(span.end as usize);
    json!({
        "start": {
            "line": start_line.saturating_sub(1),
            "character": start_col.saturating_sub(1)
        },
        "end": {
            "line": end_line.saturating_sub(1),
            "character": end_col.saturating_sub(1)
        }
    })
}
