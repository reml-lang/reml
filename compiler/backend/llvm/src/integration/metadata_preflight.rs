//! Checks plugin and debug metadata shapes and references while preserving the meaning of the metadata.
use super::MirMetadataEnvelopeError;
use reml_mir::{MIR_DEBUG_SCHEMA_VERSION, MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

fn metadata_error(code: &'static str, context: impl Into<String>) -> MirMetadataEnvelopeError {
    MirMetadataEnvelopeError::new(code, context)
}

fn required_text<'a>(
    value: &'a Value,
    field: &str,
    missing_code: &'static str,
    invalid_code: &'static str,
    context: &str,
) -> Result<&'a str, MirMetadataEnvelopeError> {
    let Some(raw) = value.get(field) else {
        return Err(metadata_error(
            missing_code,
            format!("{context} field={field}"),
        ));
    };
    raw.as_str()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| metadata_error(invalid_code, format!("{context} field={field}")))
}

fn required_array<'a>(
    value: &'a Value,
    field: &str,
    code: &'static str,
    context: &str,
) -> Result<&'a Vec<Value>, MirMetadataEnvelopeError> {
    value
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| metadata_error(code, format!("{context} field={field}")))
}

pub(super) fn validate_metadata_envelopes(root: &Value) -> Result<(), MirMetadataEnvelopeError> {
    validate_plugin_bootstrap(root)?;
    validate_debug_info(root)
}

fn validate_plugin_bootstrap(root: &Value) -> Result<(), MirMetadataEnvelopeError> {
    let mut plugins = BTreeSet::new();
    for plugin in root
        .get("plugin_bootstrap")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let plugin_id = validate_plugin_header(plugin)?;
        if !plugins.insert(plugin_id) {
            return Err(metadata_error(
                "backend.mir.plugin_bootstrap.plugin.duplicate",
                plugin_id,
            ));
        }
        validate_plugin_capabilities(plugin, plugin_id)?;
    }
    Ok(())
}

fn validate_debug_range(
    range: &Value,
    source_ids: &BTreeSet<u32>,
    context: &str,
) -> Result<(), MirMetadataEnvelopeError> {
    let Some(file_id) = range
        .get("fileId")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
    else {
        return Err(metadata_error(
            "backend.mir.debug.location.invalid",
            context,
        ));
    };
    if !source_ids.contains(&file_id) {
        return Err(metadata_error(
            "backend.mir.debug.reference.unresolved",
            context,
        ));
    }
    let number = |field: &str| range.get(field).and_then(Value::as_u64);
    let (
        Some(start),
        Some(end),
        Some(start_line),
        Some(start_column),
        Some(end_line),
        Some(end_column),
    ) = (
        number("start"),
        number("end"),
        number("startLine"),
        number("startColumn"),
        number("endLine"),
        number("endColumn"),
    )
    else {
        return Err(metadata_error(
            "backend.mir.debug.location.invalid",
            context,
        ));
    };
    if start > end || start_line == 0 || start_column == 0 || end_line == 0 || end_column == 0 {
        return Err(metadata_error(
            "backend.mir.debug.location.invalid",
            context,
        ));
    }
    Ok(())
}

fn validate_debug_info(root: &Value) -> Result<(), MirMetadataEnvelopeError> {
    let Some(debug) = root.get("debug") else {
        return Ok(());
    };
    if debug.get("schemaVersion").and_then(Value::as_str) != Some(MIR_DEBUG_SCHEMA_VERSION) {
        return Err(metadata_error("backend.mir.debug.schema.invalid", "debug"));
    }
    let sources = required_array(debug, "sources", "backend.mir.debug.field.missing", "debug")?;
    let functions = required_array(
        debug,
        "functions",
        "backend.mir.debug.field.missing",
        "debug",
    )?;
    let locations = required_array(
        debug,
        "locations",
        "backend.mir.debug.field.missing",
        "debug",
    )?;
    let source_ids = validate_debug_sources(sources)?;
    let mir_functions = mir_expression_ids(root);
    validate_debug_functions(functions, &mir_functions, &source_ids)?;
    validate_debug_locations(locations, &mir_functions, &source_ids)?;
    Ok(())
}

fn validate_plugin_header(plugin: &Value) -> Result<&str, MirMetadataEnvelopeError> {
    if plugin.get("schema_version").and_then(Value::as_str)
        != Some(MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION)
    {
        return Err(metadata_error(
            "backend.mir.plugin_bootstrap.schema.invalid",
            "plugin",
        ));
    }
    let plugin_id = required_text(
        plugin,
        "plugin_id",
        "backend.mir.plugin_bootstrap.field.missing",
        "backend.mir.plugin_bootstrap.value.invalid",
        "plugin",
    )?;
    for field in ["plugin_version", "manifest_path"] {
        required_text(
            plugin,
            field,
            "backend.mir.plugin_bootstrap.field.missing",
            "backend.mir.plugin_bootstrap.value.invalid",
            plugin_id,
        )?;
    }
    Ok(plugin_id)
}

fn validate_plugin_capabilities(
    plugin: &Value,
    plugin_id: &str,
) -> Result<(), MirMetadataEnvelopeError> {
    let capabilities = required_array(
        plugin,
        "capabilities",
        "backend.mir.plugin_bootstrap.field.missing",
        plugin_id,
    )?;
    if capabilities.is_empty() {
        return Err(metadata_error(
            "backend.mir.plugin_bootstrap.capability.empty",
            plugin_id,
        ));
    }
    let mut capability_ids = BTreeSet::new();
    for capability in capabilities {
        let id = validate_capability_header(capability, plugin_id)?;
        if !capability_ids.insert(id) {
            return Err(metadata_error(
                "backend.mir.plugin_bootstrap.capability.duplicate",
                id,
            ));
        }
        validate_declared_effects(capability, id)?;
    }
    Ok(())
}

fn validate_capability_header<'a>(
    capability: &'a Value,
    plugin_id: &str,
) -> Result<&'a str, MirMetadataEnvelopeError> {
    let id = required_text(
        capability,
        "id",
        "backend.mir.plugin_bootstrap.field.missing",
        "backend.mir.plugin_bootstrap.value.invalid",
        plugin_id,
    )?;
    required_text(
        capability,
        "stage",
        "backend.mir.plugin_bootstrap.field.missing",
        "backend.mir.plugin_bootstrap.value.invalid",
        plugin_id,
    )?;
    Ok(id)
}

fn validate_declared_effects(capability: &Value, id: &str) -> Result<(), MirMetadataEnvelopeError> {
    let effects = required_array(
        capability,
        "declared_effects",
        "backend.mir.plugin_bootstrap.field.missing",
        id,
    )?;
    let mut unique_effects = BTreeSet::new();
    for effect in effects {
        let Some(effect) = effect.as_str().filter(|value| !value.trim().is_empty()) else {
            return Err(metadata_error(
                "backend.mir.plugin_bootstrap.effect.invalid",
                id,
            ));
        };
        if !unique_effects.insert(effect) {
            return Err(metadata_error(
                "backend.mir.plugin_bootstrap.effect.invalid",
                id,
            ));
        }
    }
    Ok(())
}

fn validate_debug_sources(sources: &[Value]) -> Result<BTreeSet<u32>, MirMetadataEnvelopeError> {
    if sources.is_empty() {
        return Err(metadata_error(
            "backend.mir.debug.source.invalid",
            "sources",
        ));
    }
    let mut source_ids = BTreeSet::new();
    for source in sources {
        let Some(id) = source
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
        else {
            return Err(metadata_error(
                "backend.mir.debug.source.invalid",
                "source id",
            ));
        };
        if !source_ids.insert(id) {
            return Err(metadata_error(
                "backend.mir.debug.source.duplicate",
                id.to_string(),
            ));
        }
        required_text(
            source,
            "path",
            "backend.mir.debug.field.missing",
            "backend.mir.debug.source.invalid",
            "source",
        )?;
        let starts = required_array(
            source,
            "lineStarts",
            "backend.mir.debug.field.missing",
            "source",
        )?;
        let parsed = starts
            .iter()
            .map(Value::as_u64)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| metadata_error("backend.mir.debug.source.invalid", "lineStarts"))?;
        if parsed.first() != Some(&0) || parsed.windows(2).any(|window| window[0] > window[1]) {
            return Err(metadata_error(
                "backend.mir.debug.source.invalid",
                "lineStarts",
            ));
        }
    }
    Ok(source_ids)
}

fn mir_expression_ids(root: &Value) -> HashMap<String, BTreeSet<usize>> {
    root.get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|function| {
            let name = function.get("name")?.as_str()?.to_string();
            let ids = function
                .get("exprs")?
                .as_array()?
                .iter()
                .filter_map(|expr| {
                    expr.get("id")?
                        .as_u64()
                        .and_then(|id| usize::try_from(id).ok())
                })
                .collect::<BTreeSet<_>>();
            Some((name, ids))
        })
        .collect::<HashMap<_, _>>()
}

fn validate_debug_functions(
    functions: &[Value],
    mir_functions: &HashMap<String, BTreeSet<usize>>,
    source_ids: &BTreeSet<u32>,
) -> Result<(), MirMetadataEnvelopeError> {
    let mut debug_functions = BTreeSet::new();
    for function in functions {
        let name = required_text(
            function,
            "name",
            "backend.mir.debug.field.missing",
            "backend.mir.debug.function.invalid",
            "debug function",
        )?;
        if !mir_functions.contains_key(name) {
            return Err(metadata_error("backend.mir.debug.function.invalid", name));
        }
        if !debug_functions.insert(name) {
            return Err(metadata_error("backend.mir.debug.function.duplicate", name));
        }
        let range = function
            .get("source")
            .ok_or_else(|| metadata_error("backend.mir.debug.field.missing", name))?;
        validate_debug_range(range, source_ids, name)?;
    }
    Ok(())
}

fn validate_debug_locations(
    locations: &[Value],
    mir_functions: &HashMap<String, BTreeSet<usize>>,
    source_ids: &BTreeSet<u32>,
) -> Result<(), MirMetadataEnvelopeError> {
    let mut location_ids = BTreeSet::new();
    for location in locations {
        let Some(id) = location.get("id").and_then(Value::as_u64) else {
            return Err(metadata_error(
                "backend.mir.debug.location.invalid",
                "location id",
            ));
        };
        if !location_ids.insert(id) {
            return Err(metadata_error(
                "backend.mir.debug.location.duplicate",
                id.to_string(),
            ));
        }
        let function = validate_location_reference(location, mir_functions)?;
        let range = location
            .get("source")
            .ok_or_else(|| metadata_error("backend.mir.debug.field.missing", function))?;
        validate_debug_range(range, source_ids, function)?;
    }
    Ok(())
}

fn validate_location_reference<'a>(
    location: &'a Value,
    mir_functions: &HashMap<String, BTreeSet<usize>>,
) -> Result<&'a str, MirMetadataEnvelopeError> {
    let kind = required_text(
        location,
        "kind",
        "backend.mir.debug.field.missing",
        "backend.mir.debug.location.invalid",
        "location",
    )?;
    let function = location
        .get("scope")
        .and_then(|scope| scope.get("function"))
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| metadata_error("backend.mir.debug.location.invalid", "scope"))?;
    let Some(expr_ids) = mir_functions.get(function) else {
        return Err(metadata_error(
            "backend.mir.debug.reference.unresolved",
            function,
        ));
    };
    match kind {
        "function" if location.get("mirId").is_none() => {}
        "expr" => {
            let Some(expr_id) = location
                .get("mirId")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
            else {
                return Err(metadata_error(
                    "backend.mir.debug.location.invalid",
                    function,
                ));
            };
            if !expr_ids.contains(&expr_id) {
                return Err(metadata_error(
                    "backend.mir.debug.reference.unresolved",
                    function,
                ));
            }
        }
        _ => return Err(metadata_error("backend.mir.debug.location.invalid", kind)),
    }
    Ok(function)
}
