//! Validates attribute argument schemas. The caller owns the issues and tracks the named arguments already seen.

use super::ast::{Attribute, Expr, ExprKind, Ident, Literal, LiteralKind};
use super::ownership_argument_issues;
use crate::attribute_registry::{
    AttributeArgumentSchema, AttributeNamedArgumentSpec, AttributeSpec, AttributeValueKind,
};
use crate::span::Span;
use std::collections::HashSet;

#[derive(Debug)]
pub(super) struct AttributeArgumentIssue {
    pub(super) code: &'static str,
    pub(super) reason: &'static str,
    pub(super) field: Option<String>,
    pub(super) expected: String,
    pub(super) actual: String,
    pub(super) span: Span,
}

pub(super) fn named_attribute_argument(arg: &Expr) -> Option<(&Ident, &Expr)> {
    let ExprKind::Assign { target, value } = &arg.kind else {
        return None;
    };
    let ExprKind::Identifier(ident) = &target.kind else {
        return None;
    };
    Some((ident, value))
}

fn is_qualified_attribute_name(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(_) | ExprKind::ModulePath(_) => true,
        ExprKind::FieldAccess { target, .. } => is_qualified_attribute_name(target),
        _ => false,
    }
}

pub(super) fn string_literal_value(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => Some(value),
        _ => None,
    }
}

fn stage_bound_value(expr: &Expr) -> Option<String> {
    let value = match &expr.kind {
        ExprKind::Identifier(ident) => ident.name.clone(),
        ExprKind::ModulePath(path) => path.render(),
        ExprKind::FieldAccess { field, .. } => field.name.clone(),
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => value.clone(),
        _ => return None,
    };
    Some(
        value
            .rsplit(['.', ':'])
            .find(|part| !part.is_empty())
            .unwrap_or(&value)
            .to_ascii_lowercase(),
    )
}

fn stage_bounds_are_valid(expr: &Expr) -> bool {
    let ExprKind::Literal(Literal {
        value: LiteralKind::Record { fields, .. },
    }) = &expr.kind
    else {
        return false;
    };
    let mut seen = HashSet::new();
    fields.iter().all(|field| {
        matches!(field.key.name.as_str(), "minimum" | "current" | "maximum")
            && seen.insert(field.key.name.as_str())
            && stage_bound_value(&field.value)
                .is_some_and(|value| matches!(value.as_str(), "experimental" | "beta" | "stable"))
    })
}

fn attribute_value_matches(expr: &Expr, kind: AttributeValueKind) -> bool {
    match kind {
        AttributeValueKind::Expression => true,
        AttributeValueKind::String => string_literal_value(expr).is_some(),
        AttributeValueKind::NonEmptyString => {
            string_literal_value(expr).is_some_and(|value| !value.is_empty())
        }
        AttributeValueKind::StringEnum(allowed) => {
            string_literal_value(expr).is_some_and(|value| allowed.contains(&value))
        }
        AttributeValueKind::StringList => match &expr.kind {
            ExprKind::Literal(Literal {
                value: LiteralKind::Array { elements },
            }) => elements
                .iter()
                .all(|element| string_literal_value(element).is_some()),
            _ => false,
        },
        AttributeValueKind::QualifiedName => is_qualified_attribute_name(expr),
        AttributeValueKind::CfgPredicate => true,
        AttributeValueKind::StageBounds => stage_bounds_are_valid(expr),
        AttributeValueKind::CapabilityId => {
            string_literal_value(expr).is_some_and(reml_mir::is_canonical_capability_id)
        }
        AttributeValueKind::Bool => matches!(
            &expr.kind,
            ExprKind::Literal(Literal {
                value: LiteralKind::Bool { .. }
            })
        ),
    }
}

fn positional_argument_issues(
    attr: &Attribute,
    min: usize,
    max: Option<usize>,
    value: AttributeValueKind,
) -> Vec<AttributeArgumentIssue> {
    let mut issues = Vec::new();
    if attr.args.len() < min {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.missing",
            reason: "missing_argument",
            field: None,
            expected: format!("at_least_{min}"),
            actual: attr.args.len().to_string(),
            span: attr.span,
        });
    }
    if max.is_some_and(|max| attr.args.len() > max) {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.unexpected",
            reason: "unexpected_argument",
            field: None,
            expected: max.map_or_else(|| "unbounded".to_string(), |max| format!("at_most_{max}")),
            actual: attr.args.len().to_string(),
            span: attr.span,
        });
    }
    for arg in &attr.args {
        if !attribute_value_matches(arg, value) {
            issues.push(AttributeArgumentIssue {
                code: "language.attribute.argument.type_mismatch",
                reason: "argument_type_mismatch",
                field: None,
                expected: value.label(),
                actual: "expression".to_string(),
                span: arg.span,
            });
        }
    }
    issues
}

fn resolve_named_argument<'a>(
    fields: &'a [AttributeNamedArgumentSpec],
    name: &str,
) -> Option<&'a AttributeNamedArgumentSpec> {
    fields
        .iter()
        .find(|field| field.name == name || field.aliases.contains(&name))
}

fn named_argument_issues(
    attr: &Attribute,
    fields: &[AttributeNamedArgumentSpec],
) -> Vec<AttributeArgumentIssue> {
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    for arg in &attr.args {
        inspect_named_argument(arg, fields, &mut seen, &mut issues);
    }
    append_required_arguments(attr.span, fields, &seen, &mut issues);
    issues
}

pub(super) fn validate_attribute_arguments(
    attr: &Attribute,
    spec: &AttributeSpec,
) -> Vec<AttributeArgumentIssue> {
    let mut issues = match spec.arguments {
        AttributeArgumentSchema::None if attr.args.is_empty() => Vec::new(),
        AttributeArgumentSchema::None => vec![AttributeArgumentIssue {
            code: "language.attribute.argument.unexpected",
            reason: "unexpected_argument",
            field: None,
            expected: "no_arguments".to_string(),
            actual: attr.args.len().to_string(),
            span: attr.span,
        }],
        AttributeArgumentSchema::Positional { min, max, value } => {
            positional_argument_issues(attr, min, max, value)
        }
        AttributeArgumentSchema::Named(fields) => named_argument_issues(attr, fields),
    };
    if spec.name == "ownership" {
        relabel_ownership_shape(&mut issues);
    }
    if spec.name == "ownership" && issues.is_empty() {
        issues.extend(ownership_argument_issues(attr));
    }
    if spec.name == "link" && issues.is_empty() {
        append_link_issue(attr, &mut issues);
    }
    if spec.name == "timeout" && issues.is_empty() {
        append_timeout_issue(attr, &mut issues);
    }
    issues
}

fn inspect_named_argument(
    arg: &Expr,
    fields: &[AttributeNamedArgumentSpec],
    seen: &mut HashSet<&'static str>,
    issues: &mut Vec<AttributeArgumentIssue>,
) {
    let Some((name, value)) = named_attribute_argument(arg) else {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.unexpected",
            reason: "named_argument_required",
            field: None,
            expected: "named_argument".to_string(),
            actual: "positional_argument".to_string(),
            span: arg.span,
        });
        return;
    };
    let Some(field) = resolve_named_argument(fields, &name.name) else {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.unknown",
            reason: "unknown_argument",
            field: Some(name.name.clone()),
            expected: fields
                .iter()
                .map(|field| field.name)
                .collect::<Vec<_>>()
                .join("|"),
            actual: name.name.clone(),
            span: name.span,
        });
        return;
    };
    if !seen.insert(field.name) {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.duplicate",
            reason: "duplicate_argument",
            field: Some(field.name.to_string()),
            expected: "single_value".to_string(),
            actual: "duplicate_value".to_string(),
            span: name.span,
        });
    }
    if !attribute_value_matches(value, field.value) {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.type_mismatch",
            reason: "argument_type_mismatch",
            field: Some(field.name.to_string()),
            expected: field.value.label(),
            actual: "expression".to_string(),
            span: value.span,
        });
    }
}

fn append_required_arguments(
    span: Span,
    fields: &[AttributeNamedArgumentSpec],
    seen: &HashSet<&'static str>,
    issues: &mut Vec<AttributeArgumentIssue>,
) {
    for field in fields {
        if field.required && !seen.contains(field.name) {
            issues.push(AttributeArgumentIssue {
                code: "language.attribute.argument.missing",
                reason: "missing_argument",
                field: Some(field.name.to_string()),
                expected: field.value.label(),
                actual: "missing".to_string(),
                span,
            });
        }
    }
}

fn relabel_ownership_shape(issues: &mut [AttributeArgumentIssue]) {
    for issue in issues {
        if issue.reason == "named_argument_required" {
            issue.code = "language.attribute.ownership.legacy_shape";
            issue.reason = "legacy_function_level_string_removed";
            issue.expected = "@ownership(parameter: \"name\", mode: \"borrowed\", lifetime: \"call\") or @ownership(result: true, mode: \"owned\", allocator: \"domain\", destructor: \"symbol\")".to_string();
        }
    }
}

fn append_link_issue(attr: &Attribute, issues: &mut Vec<AttributeArgumentIssue>) {
    let [argument] = attr.args.as_slice() else {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.constraint",
            reason: "link_kind_required",
            field: None,
            expected: "framework|library".to_string(),
            actual: attr.args.len().to_string(),
            span: attr.span,
        });
        return;
    };
    let Some((kind, value)) = named_attribute_argument(argument) else {
        return;
    };
    let name = string_literal_value(value).unwrap_or_default();
    if !reml_mir::extern_links::is_link_name(name) {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.constraint",
            reason: "invalid_link_name",
            field: Some(kind.name.clone()),
            expected: "[A-Za-z0-9_+.][A-Za-z0-9_+.-]*".to_string(),
            actual: name.to_string(),
            span: value.span,
        });
    }
}

fn append_timeout_issue(attr: &Attribute, issues: &mut Vec<AttributeArgumentIssue>) {
    let duration = attr.args.first().and_then(string_literal_value);
    let valid = duration.is_some_and(|value| {
        ["ms", "s", "m"].iter().any(|suffix| {
            value
                .strip_suffix(suffix)
                .is_some_and(|amount| amount.parse::<u64>().is_ok_and(|amount| amount > 0))
        })
    });
    if !valid {
        issues.push(AttributeArgumentIssue {
            code: "language.attribute.argument.constraint",
            reason: "invalid_test_timeout",
            field: None,
            expected: "<positive integer>ms|s|m".to_string(),
            actual: duration.unwrap_or("non_string").to_string(),
            span: attr.span,
        });
    }
}
