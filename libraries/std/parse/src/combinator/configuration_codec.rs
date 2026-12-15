//! Decodes profile, CST, and layout settings in the original order, preserving default construction. Field updates use only a read-only JSON map and the target field.
use super::{LayoutProfile, Map, ParseProfileConfig, PathBuf, RunConfig, Value};

pub(super) fn profile(run_config: &RunConfig) -> ParseProfileConfig {
    let mut config = ParseProfileConfig {
        enabled: run_config.profile,
        profile_output: None,
    };
    if let Some(parse) = run_config.extensions.get("parse") {
        profile_fields(parse, &mut config.enabled, &mut config.profile_output);
    }
    config
}

fn profile_fields(
    parse: &Map<String, Value>,
    enabled_slot: &mut bool,
    output_slot: &mut Option<PathBuf>,
) {
    if let Some(enabled) = parse.get("profile").and_then(|v| v.as_bool()) {
        *enabled_slot |= enabled;
    }
    if let Some(output) = parse.get("profile_output").and_then(|v| v.as_str()) {
        *enabled_slot = true;
        *output_slot = Some(PathBuf::from(output));
    }
}

pub(super) fn cst(run_config: &RunConfig) -> bool {
    run_config
        .extensions
        .get("parse")
        .and_then(|parse| parse.get("cst"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn enable_cst(run_config: &RunConfig) -> RunConfig {
    run_config.with_extension("parse", |mut ext| {
        ext.insert("cst".into(), Value::Bool(true));
        ext
    })
}

pub(super) fn layout(run_config: &RunConfig) -> Option<LayoutProfile> {
    let lex = run_config.extensions.get("lex")?;
    let layout_value = lex.get("layout_profile")?;
    let mut profile = LayoutProfile::default();
    if let Some(obj) = layout_value.as_object() {
        layout_tokens(
            obj,
            &mut profile.indent_token,
            &mut profile.dedent_token,
            &mut profile.newline_token,
        );
        layout_flags(obj, &mut profile.offside, &mut profile.allow_mixed_tabs);
        Some(profile)
    } else {
        None
    }
}

fn layout_tokens(
    obj: &Map<String, Value>,
    indent_slot: &mut String,
    dedent_slot: &mut String,
    newline_slot: &mut String,
) {
    if let Some(indent) = obj.get("indent_token").and_then(Value::as_str) {
        *indent_slot = indent.to_string();
    }
    if let Some(dedent) = obj.get("dedent_token").and_then(Value::as_str) {
        *dedent_slot = dedent.to_string();
    }
    if let Some(newline) = obj.get("newline_token").and_then(Value::as_str) {
        *newline_slot = newline.to_string();
    }
}

fn layout_flags(obj: &Map<String, Value>, offside_slot: &mut bool, mixed_slot: &mut bool) {
    if let Some(offside) = obj.get("offside").and_then(Value::as_bool) {
        *offside_slot = offside;
    }
    if let Some(mixed) = obj.get("allow_mixed_tabs").and_then(Value::as_bool) {
        *mixed_slot = mixed;
    }
}

#[cfg(test)]
mod tests;
