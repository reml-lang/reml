//! 上限と重複キーを検査する JSON の解析。ネイティブランタイムと MIR が同じ実装を使う。

use std::fmt;

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};

use super::json::Json;

pub const DEFAULT_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const DEFAULT_MAX_DEPTH: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonReadOptions {
    pub max_input_bytes: usize,
    pub max_depth: usize,
    pub reject_duplicate_keys: bool,
}

impl Default for JsonReadOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: DEFAULT_MAX_BYTES,
            max_depth: DEFAULT_MAX_DEPTH,
            reject_duplicate_keys: true,
        }
    }
}

/// 安定した code と説明を持つ解析の失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonReadError {
    pub code: &'static str,
    pub message: String,
}

struct JsonSeed {
    depth: usize,
    options: JsonReadOptions,
}

impl<'de> DeserializeSeed<'de> for JsonSeed {
    type Value = serde_json::Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if self.depth > self.options.max_depth {
            return Err(serde::de::Error::custom("JSON_DEPTH_LIMIT"));
        }
        deserializer.deserialize_any(JsonVisitor {
            depth: self.depth,
            options: self.options,
        })
    }
}

struct JsonVisitor {
    depth: usize,
    options: JsonReadOptions,
}

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = serde_json::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a bounded JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }

    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
        serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| E::custom("JSON_NON_FINITE_NUMBER"))
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(JsonSeed {
            depth: self.depth + 1,
            options: self.options,
        })? {
            values.push(value);
        }
        Ok(serde_json::Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut values = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if self.options.reject_duplicate_keys && values.contains_key(&key) {
                return Err(serde::de::Error::custom("JSON_DUPLICATE_KEY"));
            }
            let value = map.next_value_seed(JsonSeed {
                depth: self.depth + 1,
                options: self.options,
            })?;
            values.insert(key, value);
        }
        Ok(serde_json::Value::Object(values))
    }
}

pub fn read(text: &str, options: JsonReadOptions) -> Result<Json, JsonReadError> {
    if text.len() > options.max_input_bytes {
        return Err(JsonReadError {
            code: "std.encode.json.input_limit_exceeded",
            message: "JSON input byte limit exceeded".into(),
        });
    }
    let mut deserializer = serde_json::Deserializer::from_str(text);
    JsonSeed { depth: 1, options }
        .deserialize(&mut deserializer)
        .and_then(|value| {
            deserializer.end()?;
            Ok(Json::from_serde(value))
        })
        .map_err(|error| {
            let message = error.to_string();
            let code = if message.contains("JSON_DUPLICATE_KEY") {
                "std.encode.json.duplicate_key"
            } else if message.contains("JSON_DEPTH_LIMIT") {
                "std.encode.json.depth_limit_exceeded"
            } else {
                "std.encode.json.invalid_input"
            };
            JsonReadError { code, message }
        })
}
