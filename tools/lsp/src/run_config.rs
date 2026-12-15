//! LSP 側で RunConfig 相当の JSON を読み込むための PoC。

use serde_json::{Map, Value};

#[derive(Debug, Clone, Default)]
pub struct LspRunConfig {
    pub require_eof: Option<bool>,
    pub packrat: Option<bool>,
    pub left_recursion: Option<LeftRecursionMode>,
    pub trace: Option<bool>,
    pub merge_warnings: Option<bool>,
    pub legacy_result: Option<bool>,
    pub experimental_effects: Option<bool>,
    pub extensions: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftRecursionMode {
    Off,
    On,
    Auto,
}

impl LeftRecursionMode {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "on" => Some(Self::On),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LeftRecursionMode::Off => "off",
            LeftRecursionMode::On => "on",
            LeftRecursionMode::Auto => "auto",
        }
    }
}

impl std::fmt::Display for LeftRecursionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl LspRunConfig {
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let obj = value
            .as_object()
            .ok_or("LSP 設定は JSON オブジェクトである必要があります")?;
        let mut config = LspRunConfig::default();
        config.require_eof = obj.get("requireEof").and_then(|value| value.as_bool());
        config.packrat = obj.get("packrat").and_then(|value| value.as_bool());
        if let Some(raw) = obj.get("leftRecursion").and_then(|value| value.as_str()) {
            config.left_recursion = Some(
                LeftRecursionMode::parse(raw).ok_or_else(|| {
                    format!("leftRecursion は off/on/auto のいずれかである必要があります: {raw}")
                })?,
            );
        }
        config.trace = obj.get("trace").and_then(|value| value.as_bool());
        config.merge_warnings = obj.get("mergeWarnings").and_then(|value| value.as_bool());
        config.legacy_result = obj.get("legacyResult").and_then(|value| value.as_bool());
        config.experimental_effects = obj
            .get("experimentalEffects")
            .and_then(|value| value.as_bool());
        if let Some(extensions) = obj.get("extensions").and_then(|value| value.as_object()) {
            config.extensions = Some(normalize_extensions(extensions));
        }
        Ok(config)
    }

    pub fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let body = std::fs::read_to_string(path)
            .map_err(|err| format!("{}: {}", path.display(), err))?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|err| format!("{}: {}", path.display(), err))?;
        Self::from_json(&value)
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        if let Some(value) = self.require_eof {
            map.insert("require_eof".to_string(), Value::Bool(value));
        }
        if let Some(value) = self.packrat {
            map.insert("packrat".to_string(), Value::Bool(value));
        }
        if let Some(value) = self.left_recursion {
            map.insert(
                "left_recursion".to_string(),
                Value::String(value.as_str().to_string()),
            );
        }
        if let Some(value) = self.trace {
            map.insert("trace".to_string(), Value::Bool(value));
        }
        if let Some(value) = self.merge_warnings {
            map.insert("merge_warnings".to_string(), Value::Bool(value));
        }
        if let Some(value) = self.legacy_result {
            map.insert("legacy_result".to_string(), Value::Bool(value));
        }
        if let Some(value) = self.experimental_effects {
            map.insert("experimental_effects".to_string(), Value::Bool(value));
        }
        if let Some(extensions) = &self.extensions {
            map.insert("extensions".to_string(), Value::Object(extensions.clone()));
        }
        Value::Object(map)
    }
}

fn normalize_extensions(extensions: &Map<String, Value>) -> Map<String, Value> {
    let mut normalized = Map::new();
    for (key, value) in extensions {
        normalized.insert(key.clone(), normalize_extension_value(value));
    }
    normalized
}

fn normalize_extension_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut normalized = Map::new();
            for (key, value) in map {
                normalized.insert(normalize_key(key), normalize_extension_value(value));
            }
            Value::Object(normalized)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(normalize_extension_value).collect())
        }
        other => other.clone(),
    }
}

fn normalize_key(key: &str) -> String {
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
