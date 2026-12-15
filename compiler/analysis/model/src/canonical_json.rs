//! Integer-only JCS-compatible canonical JSON for RCPS-D003.
//!
//! Proof core JSON permits only integer numbers. Object keys use RFC 8785
//! UTF-16 code unit order, and a SHA-256 digest seals the UTF-8 bytes.

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;

pub const CANONICAL_JSON_SCHEMA: &str = "reml.canonical-json/1";
pub const CANONICAL_JSON_NORMALIZATION: &str = "jcs-integer-v1";

#[derive(Debug, PartialEq, Eq)]
pub enum CanonicalJsonError {
    Serialization(String),
    FloatingPointNumber,
}

impl fmt::Display for CanonicalJsonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serialization(message) => {
                write!(formatter, "canonical JSON serialization failed: {message}")
            }
            Self::FloatingPointNumber => write!(
                formatter,
                "floating-point JSON numbers are forbidden in the proof artifact core"
            ),
        }
    }
}

impl std::error::Error for CanonicalJsonError {}

pub fn canonical_json_bytes(value: &impl Serialize) -> Result<Vec<u8>, CanonicalJsonError> {
    let value = serde_json::to_value(value)
        .map_err(|error| CanonicalJsonError::Serialization(error.to_string()))?;
    let mut output = Vec::new();
    write_value(&value, &mut output)?;
    Ok(output)
}

pub fn canonical_json_sha256(value: &impl Serialize) -> Result<String, CanonicalJsonError> {
    Ok(format!(
        "{:x}",
        Sha256::digest(canonical_json_bytes(value)?)
    ))
}

fn write_value(value: &Value, output: &mut Vec<u8>) -> Result<(), CanonicalJsonError> {
    match value {
        Value::Null => output.extend_from_slice(b"null"),
        Value::Bool(true) => output.extend_from_slice(b"true"),
        Value::Bool(false) => output.extend_from_slice(b"false"),
        Value::Number(number) => {
            if number.as_i64().is_none() && number.as_u64().is_none() {
                return Err(CanonicalJsonError::FloatingPointNumber);
            }
            output.extend_from_slice(number.to_string().as_bytes());
        }
        Value::String(value) => {
            let encoded = serde_json::to_string(value)
                .map_err(|error| CanonicalJsonError::Serialization(error.to_string()))?;
            output.extend_from_slice(encoded.as_bytes());
        }
        Value::Array(values) => {
            output.push(b'[');
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    output.push(b',');
                }
                write_value(value, output)?;
            }
            output.push(b']');
        }
        Value::Object(values) => {
            output.push(b'{');
            let mut entries = values.iter().collect::<Vec<_>>();
            entries.sort_by(|(left, _), (right, _)| {
                left.encode_utf16()
                    .cmp(right.encode_utf16())
                    .then_with(|| left.cmp(right))
            });
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index != 0 {
                    output.push(b',');
                }
                write_value(&Value::String(key.clone()), output)?;
                output.push(b':');
                write_value(value, output)?;
            }
            output.push(b'}');
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn object_keys_follow_utf16_order_and_output_is_compact() {
        let value = json!({"\u{fffd}": 2, "\u{1f600}": 1, "a": [true, null]});
        assert_eq!(
            String::from_utf8(canonical_json_bytes(&value).expect("canonical JSON")).unwrap(),
            "{\"a\":[true,null],\"😀\":1,\"�\":2}"
        );
    }

    #[test]
    fn insertion_order_does_not_change_digest() {
        let left = json!({"b": 2, "a": 1});
        let right = json!({"a": 1, "b": 2});
        assert_eq!(
            canonical_json_sha256(&left).unwrap(),
            canonical_json_sha256(&right).unwrap()
        );
    }

    #[test]
    fn floating_point_numbers_are_rejected() {
        assert_eq!(
            canonical_json_bytes(&json!({"value": 1.5})),
            Err(CanonicalJsonError::FloatingPointNumber)
        );
    }

    #[test]
    fn repository_golden_fixture_matches() {
        let input: Value = serde_json::from_str(include_str!(
            "../../../../tests/examples/schema/canonical-json-integer-v1.input.json"
        ))
        .expect("golden input");
        let expected = include_str!(
            "../../../../tests/examples/schema/canonical-json-integer-v1.expected.json"
        )
        .trim();
        assert_eq!(
            String::from_utf8(canonical_json_bytes(&input).expect("canonical JSON")).unwrap(),
            expected
        );
    }
}
