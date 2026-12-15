//! Builds attribute hover and completion from the central registry using borrowed input.
use super::positions::lsp_position_to_byte_offset;
use crate::attribute_registry::{
    lookup_attribute, AttributeArgumentSchema, AttributeNamedArgumentSpec, AttributePhase,
    AttributeSpec, AttributeStability, ATTRIBUTE_SPECS,
};
use serde_json::{json, Value};

/// Returns the `@name` prefix immediately before the cursor.
pub(super) fn attribute_completion_prefix(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<String> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let before = &text[..offset.min(text.len())];
    let start = before
        .char_indices()
        .rev()
        .find_map(|(index, ch)| (!is_attribute_name_char(ch)).then_some(index + ch.len_utf8()))
        .unwrap_or(0);
    let name = &before[start..];
    let at = start.checked_sub(1)?;
    (before.as_bytes().get(at) == Some(&b'@')).then(|| name.to_string())
}

fn is_attribute_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Builds completion candidates for canonical attributes from the central registry.
pub(super) fn build_attribute_completion_items(prefix: &str) -> Vec<Value> {
    ATTRIBUTE_SPECS
        .iter()
        .filter(|spec| {
            !matches!(
                spec.stability,
                AttributeStability::Internal | AttributeStability::Unsupported
            ) && spec.name.starts_with(prefix)
        })
        .map(attribute_completion_item)
        .collect()
}

/// Builds hover information for `@name` from the central registry.
pub(super) fn build_attribute_hover(source: &str, line: u32, character: u32) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let (at, end, name) = attribute_name_range(source, offset)?;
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

fn attribute_argument_label(schema: AttributeArgumentSchema) -> String {
    match schema {
        AttributeArgumentSchema::None => "none".to_string(),
        AttributeArgumentSchema::Positional { min, max, value } => format!(
            "positional(min={min}, max={}, value={})",
            max.map_or_else(|| "unbounded".to_string(), |max| max.to_string()),
            value.label()
        ),
        AttributeArgumentSchema::Named(fields) => fields
            .iter()
            .map(attribute_named_argument_label)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

const fn attribute_phase_label(phase: AttributePhase) -> &'static str {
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

const fn attribute_stability_label(stability: AttributeStability) -> &'static str {
    match stability {
        AttributeStability::Stable => "stable",
        AttributeStability::Experimental => "experimental",
        AttributeStability::Deprecated => "deprecated",
        AttributeStability::Internal => "internal",
        AttributeStability::Unsupported => "unsupported",
    }
}

fn attribute_completion_item(spec: &AttributeSpec) -> Value {
    json!({
        "label": format!("@{}", spec.name),
        "kind": 14,
        "insertText": format!("@{}", spec.name),
        "detail": format!(
            "Reml attribute; phase={}; stability={}",
            attribute_phase_label(spec.phase),
            attribute_stability_label(spec.stability),
        ),
        "documentation": {
            "kind": "markdown",
            "value": attribute_documentation(spec),
        },
        "data": { "canonicalAttribute": spec.name }
    })
}

fn attribute_name_range(source: &str, offset: usize) -> Option<(usize, usize, &str)> {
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
    Some((at, end, name))
}

fn attribute_named_argument_label(field: &AttributeNamedArgumentSpec) -> String {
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
}
