//! Models, discovers, loads, validates, normalizes, and records LSP settings as JSON.
use super::runconfig_metadata::left_recursion_label;
use reml_frontend::parser::LeftRecursionMode;
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    str::FromStr,
};
#[derive(Debug, Default)]
/// LSP configuration overrides.
pub(super) struct LspConfigOverrides {
    pub(super) require_eof: Option<bool>,
    pub(super) packrat: Option<bool>,
    pub(super) left_recursion: Option<LeftRecursionMode>,
    pub(super) trace: Option<bool>,
    pub(super) merge_warnings: Option<bool>,
    pub(super) legacy_result: Option<bool>,
    pub(super) experimental_effects: Option<bool>,
    pub(super) extensions: Option<Map<String, Value>>,
}

impl LspConfigOverrides {
    /// Converts the settings to normalized JSON.
    pub(super) fn to_json(&self) -> Value {
        let mut map = Map::new();
        append_parser_switches(&mut map, self);
        append_diagnostic_switches(&mut map, self);
        if let Some(extensions) = &self.extensions {
            map.insert("extensions".to_string(), Value::Object(extensions.clone()));
        }
        Value::Object(map)
    }
}

#[derive(Clone, Copy)]
/// Precedence flags for LSP configuration overrides.
pub(super) struct LspOverrideFlags {
    pub(super) trace_overridden: bool,
    pub(super) merge_warnings_overridden: bool,
    pub(super) experimental_effects_overridden: bool,
}

/// Searches for an LSP configuration file.
pub(super) fn detect_lsp_config_path() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("REML_LSP_CONFIG_PATH") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    let default_path = PathBuf::from("tools/lsp/config/default.json");
    if default_path.exists() {
        return Some(default_path);
    }
    None
}

/// Loads an LSP configuration file and builds its overrides.
pub(super) fn load_lsp_config_overrides(path: &Path) -> Result<LspConfigOverrides, String> {
    let body =
        std::fs::read_to_string(path).map_err(|err| format!("{}: {}", path.display(), err))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|err| format!("{}: {}", path.display(), err))?;
    parse_lsp_config_value(&value)
}

#[allow(dead_code)]
/// Loads LSP settings as normalized JSON.
pub(super) fn load_lsp_config_normalized_json(path: &Path) -> Result<Value, String> {
    let overrides = load_lsp_config_overrides(path)?;
    Ok(overrides.to_json())
}

/// Extracts overrides from LSP configuration JSON.
pub(super) fn parse_lsp_config_value(value: &Value) -> Result<LspConfigOverrides, String> {
    let obj = value
        .as_object()
        .ok_or("LSP 設定は JSON オブジェクトである必要があります")?;
    let mut overrides = select_scalar_overrides(obj);
    select_left_recursion(obj, &mut overrides)?;
    if let Some(extensions) = obj.get("extensions").and_then(|value| value.as_object()) {
        overrides.extensions = Some(normalize_lsp_extensions(extensions));
    }
    Ok(overrides)
}

/// Normalizes an LSP extension key.
fn normalize_lsp_extensions(extensions: &Map<String, Value>) -> Map<String, Value> {
    let mut normalized = Map::new();
    for (key, value) in extensions {
        normalized.insert(key.clone(), normalize_lsp_extension_value(value));
    }
    normalized
}

/// Recursively normalizes LSP extension values.
fn normalize_lsp_extension_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut normalized = Map::new();
            for (key, value) in map {
                normalized.insert(normalize_lsp_key(key), normalize_lsp_extension_value(value));
            }
            Value::Object(normalized)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(normalize_lsp_extension_value).collect())
        }
        other => other.clone(),
    }
}

/// Converts LSP configuration keys to snake_case.
pub(super) fn normalize_lsp_key(key: &str) -> String {
    let mut normalized = String::with_capacity(key.len());
    let mut prev_is_lower = false;
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            if prev_is_lower {
                normalized.push('_');
            }
            normalized.push(ch.to_ascii_lowercase());
            prev_is_lower = false;
        } else {
            prev_is_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            normalized.push(ch);
        }
    }
    normalized
}

fn append_parser_switches(map: &mut Map<String, Value>, input: &LspConfigOverrides) {
    if let Some(value) = input.require_eof {
        map.insert("require_eof".to_string(), Value::Bool(value));
    }
    if let Some(value) = input.packrat {
        map.insert("packrat".to_string(), Value::Bool(value));
    }
    if let Some(value) = input.left_recursion {
        map.insert(
            "left_recursion".to_string(),
            Value::String(left_recursion_label(value).to_string()),
        );
    }
}

fn append_diagnostic_switches(map: &mut Map<String, Value>, input: &LspConfigOverrides) {
    if let Some(value) = input.trace {
        map.insert("trace".to_string(), Value::Bool(value));
    }
    if let Some(value) = input.merge_warnings {
        map.insert("merge_warnings".to_string(), Value::Bool(value));
    }
    if let Some(value) = input.legacy_result {
        map.insert("legacy_result".to_string(), Value::Bool(value));
    }
    if let Some(value) = input.experimental_effects {
        map.insert("experimental_effects".to_string(), Value::Bool(value));
    }
}

fn select_scalar_overrides(obj: &Map<String, Value>) -> LspConfigOverrides {
    LspConfigOverrides {
        require_eof: obj.get("requireEof").and_then(|value| value.as_bool()),
        packrat: obj.get("packrat").and_then(|value| value.as_bool()),
        left_recursion: None,
        trace: obj.get("trace").and_then(|value| value.as_bool()),
        merge_warnings: obj.get("mergeWarnings").and_then(|value| value.as_bool()),
        legacy_result: obj.get("legacyResult").and_then(|value| value.as_bool()),
        experimental_effects: obj
            .get("experimentalEffects")
            .and_then(|value| value.as_bool()),
        extensions: None,
    }
}

fn select_left_recursion(
    obj: &Map<String, Value>,
    overrides: &mut LspConfigOverrides,
) -> Result<(), String> {
    if let Some(left_recursion) = obj.get("leftRecursion").and_then(|value| value.as_str()) {
        overrides.left_recursion =
            Some(LeftRecursionMode::from_str(left_recursion).map_err(|_| {
                format!(
                    "leftRecursion は off/on/auto のいずれかである必要があります: {left_recursion}"
                )
            })?);
    }
    Ok(())
}
