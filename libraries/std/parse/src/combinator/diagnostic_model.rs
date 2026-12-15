//! Builds numeric diagnostic payloads from read-only overflow information and cause conversion.
use super::{Map, NumericOverflowInfo, Value};

pub(super) fn overflow_fields(radix: u8, info: &NumericOverflowInfo) -> Map<String, Value> {
    let mut numeric = Map::new();
    numeric.insert("radix".into(), Value::from(radix));
    numeric.insert("target".into(), Value::String(info.target.clone()));
    numeric.insert("min".into(), Value::String(info.min.clone()));
    numeric.insert("max".into(), Value::String(info.max.clone()));
    numeric
}

pub(super) fn invalid_fields(cause: impl Into<String>) -> Map<String, Value> {
    let mut numeric = Map::new();
    numeric.insert("cause".into(), Value::String(cause.into()));
    numeric
}

#[cfg(test)]
mod tests;
