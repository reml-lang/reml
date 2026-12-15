//! Pure runtime implementation for `std.encode.json`.

use std::collections::BTreeMap;

/// JSON value with consistent comparison across execution engines.
#[derive(Clone, Debug, PartialEq)]
pub struct Json(serde_json::Value);

impl Json {
    pub fn from_serde(value: serde_json::Value) -> Self {
        Self(value)
    }

    pub fn null() -> Self {
        Self(serde_json::Value::Null)
    }

    pub fn string(value: impl Into<String>) -> Self {
        Self(serde_json::Value::String(value.into()))
    }

    pub fn bool(value: bool) -> Self {
        Self(serde_json::Value::Bool(value))
    }

    pub fn integer(value: i64) -> Self {
        Self(serde_json::Value::Number(value.into()))
    }

    pub fn unsigned(value: u64) -> Self {
        Self(serde_json::Value::Number(value.into()))
    }

    pub fn float(value: f64) -> Result<Self, JsonNumberError> {
        serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .map(Self)
            .ok_or(JsonNumberError::NonFinite)
    }

    pub fn array(values: impl IntoIterator<Item = Self>) -> Self {
        Self(serde_json::Value::Array(
            values.into_iter().map(|value| value.0).collect(),
        ))
    }

    pub fn object(values: BTreeMap<String, Self>) -> Self {
        Self(serde_json::Value::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, value.0))
                .collect(),
        ))
    }

    /// Encodes `None` as JSON `null` under the public `Option<Json>` contract.
    pub fn stringify(value: Option<&Self>) -> String {
        value
            .map(|value| &value.0)
            .unwrap_or(&serde_json::Value::Null)
            .to_string()
    }

    pub fn as_serde(&self) -> &serde_json::Value {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JsonNumberError {
    NonFinite,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p30_020_json_string_owns_text_independently_of_input() {
        let source = String::from("owned-json-text");
        let value = Json::string(source.clone());
        drop(source);

        assert_eq!(Json::stringify(Some(&value)), r#""owned-json-text""#);
    }

    #[test]
    fn json_escapes_text_sorts_keys_encodes_none_and_rejects_non_finite_numbers() {
        let object = Json::object(BTreeMap::from([
            ("z".into(), Json::integer(2)),
            ("a".into(), Json::string("line\n\"q\"")),
        ]));
        assert_eq!(
            Json::stringify(Some(&object)),
            r#"{"a":"line\n\"q\"","z":2}"#
        );
        assert_eq!(Json::stringify(None), "null");
        assert_eq!(Json::float(f64::NAN), Err(JsonNumberError::NonFinite));
    }
}
