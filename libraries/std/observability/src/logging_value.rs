//! 構造化ログの値と、I/Oを伴わない検証・更新処理。

extern crate alloc;

use self::alloc::collections::BTreeMap;
use self::alloc::string::String;
use self::alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_MESSAGE_BYTES: usize = 4_096;
pub const MAX_FIELD_KEY_BYTES: usize = 128;
pub const MAX_FIELD_VALUE_BYTES: usize = 4_096;
pub const MAX_FIELDS: usize = 32;
pub const MAX_JSON_DEPTH: usize = 8;
pub const MAX_EVENT_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
#[repr(i32)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LogError {
    InvalidEvent(String),
    InvalidField(String),
    LimitExceeded(String),
    SerializationFailed(String),
    Backpressure(LogBackpressure),
    SinkFailed(String),
    DeadlineExpired(u64),
    Internal(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum LogBackpressureReason {
    QueueCount,
    QueueBytes,
    Producers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LogBackpressure {
    pub reason: LogBackpressureReason,
    pub used: u64,
    pub limit: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LogEvent {
    pub level: LogLevel,
    pub message: String,
    pub fields: BTreeMap<String, Value>,
    pub diagnostic: Option<Value>,
}

pub fn event(level: LogLevel, message: impl Into<String>) -> Result<LogEvent, LogError> {
    let message = message.into();
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(LogError::LimitExceeded("observe.message.bytes".into()));
    }
    Ok(LogEvent {
        level,
        message,
        fields: BTreeMap::new(),
        diagnostic: None,
    })
}

pub fn field(event: &LogEvent, key: &str, value: Value) -> Result<LogEvent, LogError> {
    validate_key(key)?;
    let key = key.to_ascii_lowercase();
    let value = redact_field(&key, value);
    validate_json(&value)?;
    let mut next = event.clone();
    if !next.fields.contains_key(&key) && next.fields.len() >= MAX_FIELDS {
        return Err(LogError::LimitExceeded("observe.fields.count".into()));
    }
    next.fields.insert(key, value);
    validate_event(&next)?;
    Ok(next)
}

pub fn error(event: &LogEvent, diagnostic: Value) -> Result<LogEvent, LogError> {
    let diagnostic = redact_nested(diagnostic);
    validate_json(&diagnostic)?;
    let mut next = event.clone();
    next.diagnostic = Some(diagnostic);
    validate_event(&next)?;
    Ok(next)
}

fn validate_key(key: &str) -> Result<(), LogError> {
    if key.is_empty() {
        return Err(LogError::InvalidField("observe.field.empty".into()));
    }
    if key.len() > MAX_FIELD_KEY_BYTES {
        return Err(LogError::LimitExceeded("observe.field.key.bytes".into()));
    }
    Ok(())
}

fn validate_json(value: &Value) -> Result<(), LogError> {
    if json_depth(value) > MAX_JSON_DEPTH {
        return Err(LogError::LimitExceeded("observe.field.value.depth".into()));
    }
    let encoded = serde_json::to_vec(value)
        .map_err(|_| LogError::SerializationFailed("observe.field.value.encode".into()))?;
    if encoded.len() > MAX_FIELD_VALUE_BYTES {
        return Err(LogError::LimitExceeded("observe.field.value.bytes".into()));
    }
    Ok(())
}

fn validate_event(event: &LogEvent) -> Result<(), LogError> {
    encode_checked_event(event).map(|_| ())
}

fn encode_checked_event(event: &LogEvent) -> Result<Vec<u8>, LogError> {
    if event.message.len() > MAX_MESSAGE_BYTES {
        return Err(LogError::LimitExceeded("observe.message.bytes".into()));
    }
    if event.fields.len() > MAX_FIELDS {
        return Err(LogError::LimitExceeded("observe.fields.count".into()));
    }
    let payload = encode_event(event)?;
    if payload.len() > MAX_EVENT_BYTES {
        return Err(LogError::LimitExceeded("observe.event.bytes".into()));
    }
    Ok(payload)
}

pub(super) fn encode_for_queue(event: &LogEvent) -> Result<Vec<u8>, LogError> {
    let mut prepared = event.clone();
    prepared.fields.clear();
    for (key, value) in &event.fields {
        validate_key(key)?;
        let key = key.to_ascii_lowercase();
        let value = redact_field(&key, value.clone());
        validate_json(&value)?;
        prepared.fields.insert(key, value);
    }
    if let Some(diagnostic) = &mut prepared.diagnostic {
        *diagnostic = redact_nested(core::mem::take(diagnostic));
        validate_json(diagnostic)?;
    }
    encode_checked_event(&prepared)
}

pub(super) fn encode_event(event: &LogEvent) -> Result<Vec<u8>, LogError> {
    serde_json::to_value(event)
        .and_then(|value| serde_json::to_vec(&value))
        .map_err(|_| LogError::SerializationFailed("observe.event.encode".into()))
}

fn json_depth(value: &Value) -> usize {
    match value {
        Value::Array(values) => 1 + values.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(values) => 1 + values.values().map(json_depth).max().unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let separator = |byte| matches!(byte, b'.' | b'_' | b'-');
    let compound = ["api_key", "api-key"].into_iter().any(|name| {
        lower.match_indices(name).any(|(start, hit)| {
            let bytes = lower.as_bytes();
            let end = start + hit.len();
            (start == 0 || separator(bytes[start - 1]))
                && (end == bytes.len() || separator(bytes[end]))
        })
    });
    compound
        || lower
            .split(['.', '_', '-'])
            .any(|part| matches!(part, "token" | "password" | "secret" | "authorization"))
}

pub(super) fn redact_field(key: &str, value: Value) -> Value {
    if is_sensitive_key(key) {
        Value::String("[redacted]".into())
    } else {
        redact_nested(value)
    }
}

pub(super) fn redact_nested(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(redact_nested).collect()),
        Value::Object(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| {
                    let value = redact_field(&key, value);
                    (key, value)
                })
                .collect(),
        ),
        value => value,
    }
}
