//! Checks the structure of ownership attributes, keeping ownership of maps and issues separate from the read-only field traversal.

use super::ast::{Attribute, Expr, ExprKind, Literal, LiteralKind};
use super::{named_attribute_argument, string_literal_value, AttributeArgumentIssue};
use crate::span::Span;
use std::collections::HashMap;

struct OwnershipFields<'a> {
    parameter: Option<&'a str>,
    result: Option<bool>,
    mode: Option<&'a str>,
    lifetime: Option<&'a str>,
    allocator: Option<&'a str>,
    destructor: Option<&'a str>,
}

struct OwnershipIssueSink<'a> {
    issues: &'a mut Vec<AttributeArgumentIssue>,
    span: Span,
}

pub(super) fn ownership_argument_issues(attr: &Attribute) -> Vec<AttributeArgumentIssue> {
    let values = collect_ownership_values(attr);
    let OwnershipFields {
        parameter,
        result,
        mode,
        lifetime,
        allocator,
        destructor,
    } = project_ownership_fields(&values);
    let mut issues = Vec::new();
    let mut push = OwnershipIssueSink {
        issues: &mut issues,
        span: attr.span,
    };
    if parameter.is_some() == (result == Some(true)) {
        push.push(
            "ownership_subject_conflict",
            None,
            "exactly_one_of(parameter,result=true)",
            "missing_or_conflicting_subject",
        );
        return issues;
    }
    if result == Some(false) {
        push.push("ownership_result_false", Some("result"), "true", "false");
        return issues;
    }
    match (parameter.is_some(), mode) {
        (true, Some("borrowed")) => {
            check_borrowed_fields(lifetime, allocator, destructor, &mut push)
        }
        (true, Some("transferred")) | (false, Some("owned")) => {
            check_owned_fields(lifetime, allocator, destructor, &mut push)
        }
        (true, Some(actual)) => push.push(
            "ownership_mode_invalid_for_subject",
            Some("mode"),
            "borrowed|transferred",
            actual,
        ),
        (false, Some(actual)) => push.push(
            "ownership_mode_invalid_for_subject",
            Some("mode"),
            "owned",
            actual,
        ),
        (_, None) => {}
    }
    issues
}

fn collect_ownership_values(attr: &Attribute) -> HashMap<&str, &Expr> {
    let mut values = HashMap::new();
    for arg in &attr.args {
        if let Some((name, value)) = named_attribute_argument(arg) {
            let canonical = if name.name == "return" {
                "result"
            } else {
                name.name.as_str()
            };
            values.insert(canonical, value);
        }
    }

    values
}

fn project_ownership_fields<'a>(values: &HashMap<&str, &'a Expr>) -> OwnershipFields<'a> {
    let parameter = values
        .get("parameter")
        .and_then(|value| string_literal_value(value));
    let result = values.get("result").and_then(|value| match &value.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Bool { value },
        }) => Some(*value),
        _ => None,
    });
    let mode = values
        .get("mode")
        .and_then(|value| string_literal_value(value));
    let lifetime = values
        .get("lifetime")
        .and_then(|value| string_literal_value(value));
    let allocator = values
        .get("allocator")
        .and_then(|value| string_literal_value(value));
    let destructor = values
        .get("destructor")
        .and_then(|value| string_literal_value(value));

    OwnershipFields {
        parameter,
        result,
        mode,
        lifetime,
        allocator,
        destructor,
    }
}

fn check_borrowed_fields(
    lifetime: Option<&str>,
    allocator: Option<&str>,
    destructor: Option<&str>,
    push: &mut OwnershipIssueSink<'_>,
) {
    if !matches!(lifetime, None | Some("call" | reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME)) {
        push.push(
            "ownership_lifetime_unsupported",
            Some("lifetime"),
            "call|registration",
            lifetime.unwrap_or("missing"),
        );
    }
    if allocator.is_some() || destructor.is_some() {
        push.push(
            "ownership_field_conflict",
            None,
            "borrowed_without_allocator_or_destructor",
            "allocator_or_destructor",
        );
    }
}

fn check_owned_fields(
    lifetime: Option<&str>,
    allocator: Option<&str>,
    destructor: Option<&str>,
    push: &mut OwnershipIssueSink<'_>,
) {
    if allocator.is_none() {
        push.push(
            "ownership_field_missing",
            Some("allocator"),
            "non_empty_string",
            "missing",
        );
    }
    if destructor.is_none() {
        push.push(
            "ownership_field_missing",
            Some("destructor"),
            "non_empty_string",
            "missing",
        );
    }
    if lifetime.is_some() {
        push.push(
            "ownership_field_conflict",
            Some("lifetime"),
            "omitted",
            lifetime.unwrap_or("present"),
        );
    }
}

impl OwnershipIssueSink<'_> {
    fn push(&mut self, reason: &'static str, field: Option<&str>, expected: &str, actual: &str) {
        self.issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.constraint",
            reason,
            field: field.map(str::to_string),
            expected: expected.to_string(),
            actual: actual.to_string(),
            span: self.span,
        });
    }
}

#[cfg(test)]
#[path = "ownership_constraints_tests.rs"]
mod tests;
