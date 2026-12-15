//! Collects expected tokens and context and assembles parse-driver diagnostic JSON.
use reml_frontend::diagnostic::{ExpectedToken, ExpectedTokenCollector, ExpectedTokensSummary};
use reml_runtime::{parse as runtime_parse, parse::combinator::LEFT_RECURSION_MESSAGE};
use serde_json::{json, Map, Value};
/// Converts a parse-driver `ParseError` to CLI diagnostic JSON.
pub(super) fn build_parse_driver_diagnostic(
    err: &runtime_parse::ParseError,
    source: &str,
    label: Option<&str>,
) -> Value {
    if err.message == LEFT_RECURSION_MESSAGE {
        return json!({
            "severity": "error",
            "code": "E4001",
            "domain": "parser",
            "message": "左再帰を検出しました",
            "expected": [],
        });
    }
    let collector = collect_expected_tokens(&err.expected_tokens, label);
    let context_note = derive_context_note(source, err.position.byte, label);
    let summary = collector.summarize_with_context(context_note.clone());
    let message = context_note
        .or_else(|| summary.humanized.clone())
        .map(|text| format!("構文エラー: {text}"))
        .unwrap_or_else(|| "構文エラー: 入力を解釈できません".to_string());
    let expected = expected_from_summary(&summary);

    build_syntax_record(message, expected)
}

/// Maps parse-driver token labels to diagnostic categories.
pub(super) fn classify_parse_driver_token(token: &str) -> ExpectedToken {
    if token == "<eof>" {
        ExpectedToken::eof()
    } else if token == "number"
        || token == "string"
        || token.contains("identifier")
        || token.contains("literal")
        || token.ends_with("EOF")
    {
        ExpectedToken::class(token.to_string())
    } else if token.chars().all(|ch| ch.is_ascii_lowercase())
        && token.chars().all(|ch| ch.is_ascii_alphabetic())
    {
        ExpectedToken::keyword(token.to_string())
    } else {
        ExpectedToken::token(token.to_string())
    }
}

/// Builds context notes for the parse driver.
pub(super) fn derive_context_note(
    source: &str,
    error_byte: usize,
    label: Option<&str>,
) -> Option<String> {
    let context_label = label.unwrap_or("項");
    let prefix = source.get(..error_byte)?;
    let trimmed = prefix.trim_end_matches(char::is_whitespace);
    if let Some(last) = trimmed.chars().next_back() {
        if last == '+' {
            return Some(format!("`+` の後に {context_label} が必要です"));
        }
    }
    label.map(|rule| format!("{rule} が必要です"))
}

/// Converts the expected-token summary to JSON.
pub(super) fn expected_from_summary(summary: &ExpectedTokensSummary) -> Value {
    let alternatives = expected_alternatives(summary);
    build_expected_record(summary, alternatives)
}

fn collect_expected_tokens(tokens: &[String], label: Option<&str>) -> ExpectedTokenCollector {
    let mut collector = ExpectedTokenCollector::new();
    let mut label_added = false;
    for token in tokens {
        if let Some(rule) = label {
            if token == rule {
                collector.push_rule(token.to_string());
                label_added = true;
                continue;
            }
        }
        collector.push(classify_parse_driver_token(token));
    }
    if let Some(rule) = label {
        if !label_added {
            collector.push_rule(rule.to_string());
        }
    }
    if collector.is_empty() {
        if let Some(rule) = label {
            collector.push_rule(rule.to_string());
        } else {
            collector.push_custom("value");
        }
    }
    collector
}

fn build_syntax_record(message: String, expected: Value) -> Value {
    json!({
        "severity": "error",
        "code": "parser.syntax.expected_tokens",
        "domain": "parser",
        "message": message,
        "expected": expected,
    })
}

fn expected_alternatives(summary: &ExpectedTokensSummary) -> Vec<Value> {
    let alternatives: Vec<Value> = summary
        .alternatives
        .iter()
        .map(|token| {
            let label = token.raw_label();
            let kind = token.kind_label();
            json!({
                "token": label,
                "label": label,
                "hint": kind,
                "kind": kind,
            })
        })
        .collect();
    alternatives
}

fn build_expected_record(summary: &ExpectedTokensSummary, alternatives: Vec<Value>) -> Value {
    let mut expected = Map::new();
    expected.insert(
        "message_key".to_string(),
        json!(summary
            .message_key
            .clone()
            .unwrap_or_else(|| "parse.expected".to_string())),
    );
    expected.insert("humanized".to_string(), json!(summary.humanized));
    expected.insert(
        "locale_args".to_string(),
        json!(summary.locale_args.clone()),
    );
    expected.insert("alternatives".to_string(), json!(alternatives));
    if let Some(context) = summary.context_note.as_ref() {
        if !context.trim().is_empty() {
            expected.insert("context_note".to_string(), json!(context));
        }
    }
    Value::Object(expected)
}

#[cfg(test)]
#[path = "parse_driver_diagnostics_tests.rs"]
mod tests;
