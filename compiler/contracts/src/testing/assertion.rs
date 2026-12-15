//! 第一級テストの等値検査が保持する表示の共通規約。

use serde_json::{json, Map, Value};

pub const ASSERTION_FAILURE_CODE: &str = "testing.assertion_failed";
pub const ASSERTION_DISPLAY_LIMIT: usize = 256;

pub struct AssertionDisplay {
    text: String,
    truncated: bool,
}

impl AssertionDisplay {
    pub fn new(text: &str) -> Self {
        let truncated = text.len() > ASSERTION_DISPLAY_LIMIT;
        if !truncated {
            return Self {
                text: text.into(),
                truncated,
            };
        }

        const SUFFIX: &str = "…";
        let mut end = ASSERTION_DISPLAY_LIMIT - SUFFIX.len();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut text = text[..end].to_owned();
        text.push_str(SUFFIX);
        Self { text, truncated }
    }
}

pub fn equality_failure(
    actual: Option<AssertionDisplay>,
    expected: Option<AssertionDisplay>,
) -> (String, Map<String, Value>) {
    let message = match (&actual, &expected) {
        (Some(actual), Some(expected)) => {
            format!("actual={}, expected={}", actual.text, expected.text)
        }
        _ => "actual and expected differ".into(),
    };
    let mut extensions = Map::new();
    for (name, value) in [("actual", actual), ("expected", expected)] {
        if let Some(value) = value {
            extensions.insert(name.into(), json!(value.text));
            extensions.insert(format!("{name}_truncated"), json!(value.truncated));
        }
    }
    (message, extensions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_each_display_at_a_utf8_boundary() {
        let actual = "é".repeat(ASSERTION_DISPLAY_LIMIT / 2 + 1);
        let (_, extensions) = equality_failure(
            Some(AssertionDisplay::new(&actual)),
            Some(AssertionDisplay::new("42")),
        );
        let truncated = extensions["actual"].as_str().unwrap();
        assert_eq!(truncated.len(), ASSERTION_DISPLAY_LIMIT - 1);
        assert!(truncated.ends_with('…'));
        assert_eq!(extensions["actual_truncated"], true);
        assert_eq!(extensions["expected"], "42");
        assert_eq!(extensions["expected_truncated"], false);
    }
}
