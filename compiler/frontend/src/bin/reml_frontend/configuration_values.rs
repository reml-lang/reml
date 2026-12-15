//! Pure conversions for CLI setting scalars and JSON extensions. The host controls I/O and application order.
use reml_frontend::typeck::StageId;
use reml_runtime::run_config::LeftRecursionStrategy;
use reml_runtime_core::stage::StageId as RuntimeStageId;
use serde_json::{Map, Value};

pub(super) fn parse_on_off(value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        other => Err(format!("値 `{other}` は on/off ではありません")),
    }
}

pub(super) fn parse_left_recursion_strategy(value: &str) -> Result<LeftRecursionStrategy, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Ok(LeftRecursionStrategy::Off),
        "on" => Ok(LeftRecursionStrategy::On),
        "auto" => Ok(LeftRecursionStrategy::Auto),
        other => Err(format!("値 `{other}` は off/on/auto ではありません")),
    }
}

pub(super) fn convert_stage_id(stage: &StageId) -> RuntimeStageId {
    match stage.as_str().to_ascii_lowercase().as_str() {
        "stable" => RuntimeStageId::Stable,
        "beta" => RuntimeStageId::Beta,
        "alpha" => RuntimeStageId::Alpha,
        _ => RuntimeStageId::Experimental,
    }
}

pub(super) fn merge_extension(existing: Option<&Value>, overrides: &Map<String, Value>) -> Value {
    let mut payload = existing
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for (key, value) in overrides {
        payload.insert(key.clone(), value.clone());
    }
    Value::Object(payload)
}
