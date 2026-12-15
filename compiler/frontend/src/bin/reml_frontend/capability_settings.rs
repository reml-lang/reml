//! Expands runtime capability settings and deduplicates them in order. The host handles configuration I/O.
use reml_frontend::typeck::{env::StageId, RuntimeCapability};
use serde_json::{Map, Value};
use std::str::FromStr;

pub(super) fn extend_capabilities(target: &mut Vec<RuntimeCapability>, value: &Value) {
    match value {
        Value::String(name) => {
            add_runtime_capability_from_str(target, name);
        }
        Value::Array(entries) => {
            for entry in entries {
                extend_capabilities(target, entry);
            }
        }
        Value::Object(map) => {
            extend_object(target, map);
        }
        _ => {}
    }
}

fn extend_object(target: &mut Vec<RuntimeCapability>, map: &Map<String, Value>) {
    if let Some(id) = map.get("id").and_then(|v| v.as_str()) {
        let stage_str = map
            .get("stage")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let stage = select_stage(&stage_str, id);
        push_runtime_capability(target, RuntimeCapability::new(id, stage));
    }
}

fn select_stage(stage_str: &str, id: &str) -> StageId {
    if stage_str.is_empty() {
        StageId::stable()
    } else {
        StageId::from_str(stage_str).unwrap_or_else(|_| {
                        eprintln!(
                            "[CONFIG] runtime_capability `{id}` の stage `{stage_str}` は解釈できないため stable を使用します"
                        );
                        StageId::stable()
                    })
    }
}

fn add_runtime_capability_from_str(target: &mut Vec<RuntimeCapability>, entry: &str) {
    if let Some(capability) = RuntimeCapability::parse(entry) {
        push_runtime_capability(target, capability);
    } else if !entry.trim().is_empty() {
        eprintln!("[CONFIG] runtime_capability `{entry}` は Capability として解析できませんでした");
    }
}

pub(super) fn push_runtime_capability(
    target: &mut Vec<RuntimeCapability>,
    capability: RuntimeCapability,
) {
    target.retain(|existing| existing.id() != capability.id());
    target.push(capability);
}
