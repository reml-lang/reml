use super::*;
use crate::attribute_registry::{lookup_attribute, ATTRIBUTE_SPECS};

mod original {
    use super::*;
    use crate::parser::ast::BinaryOp;
    fn named_attribute_argument(arg: &Expr) -> Option<(&Ident, &Expr)> {
        match &arg.kind {
            ExprKind::Assign { target, value }
                if matches!(&target.kind, ExprKind::Identifier(_)) =>
            {
                let ExprKind::Identifier(ident) = &target.kind else {
                    return None;
                };
                Some((ident, value))
            }
            ExprKind::Binary {
                operator: BinaryOp::Eq,
                left,
                right,
            } if matches!(&left.kind, ExprKind::Identifier(_)) => {
                let ExprKind::Identifier(ident) = &left.kind else {
                    return None;
                };
                Some((ident, right))
            }
            _ => None,
        }
    }

    fn is_qualified_attribute_name(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Identifier(_) | ExprKind::ModulePath(_) => true,
            ExprKind::FieldAccess { target, .. } => is_qualified_attribute_name(target),
            _ => false,
        }
    }

    fn string_literal_value(expr: &Expr) -> Option<&str> {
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
                && stage_bound_value(&field.value).is_some_and(|value| {
                    matches!(value.as_str(), "experimental" | "beta" | "stable")
                })
        })
    }

    fn is_canonical_capability_id(value: &str) -> bool {
        !value.is_empty()
            && value.split('.').all(|segment| {
                let mut chars = segment.chars();
                chars.next().is_some_and(|ch| ch.is_ascii_lowercase())
                    && chars.all(|ch| {
                        ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '-')
                    })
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
                string_literal_value(expr).is_some_and(is_canonical_capability_id)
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
                expected: max
                    .map_or_else(|| "unbounded".to_string(), |max| format!("at_most_{max}")),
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
            let Some((name, value)) = named_attribute_argument(arg) else {
                issues.push(AttributeArgumentIssue {
                    code: "language.attribute.argument.unexpected",
                    reason: "named_argument_required",
                    field: None,
                    expected: "named_argument".to_string(),
                    actual: "positional_argument".to_string(),
                    span: arg.span,
                });
                continue;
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
                continue;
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
        for field in fields {
            if field.required && !seen.contains(field.name) {
                issues.push(AttributeArgumentIssue {
                    code: "language.attribute.argument.missing",
                    reason: "missing_argument",
                    field: Some(field.name.to_string()),
                    expected: field.value.label(),
                    actual: "missing".to_string(),
                    span: attr.span,
                });
            }
        }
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
            for issue in &mut issues {
                if issue.reason == "named_argument_required" {
                    issue.code = "language.attribute.ownership.legacy_shape";
                    issue.reason = "legacy_function_level_string_removed";
                    issue.expected = "@ownership(parameter: \"name\", mode: \"borrowed\", lifetime: \"call\") or @ownership(result: true, mode: \"owned\", allocator: \"domain\", destructor: \"symbol\")".to_string();
                }
            }
        }
        if spec.name == "ownership" && issues.is_empty() {
            issues.extend(ownership_argument_issues(attr));
        }
        if spec.name == "timeout" && issues.is_empty() {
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
        issues
    }
}
fn arg_name(name: &str, span: Span) -> Expr {
    Expr::identifier(Ident {
        name: name.into(),
        span,
    })
}
fn named(name: &str, value: Expr, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Assign {
            target: Box::new(arg_name(name, span)),
            value: Box::new(value),
        },
        span,
    }
}
fn attr(name: &str, args: Vec<Expr>) -> Attribute {
    Attribute {
        name: Ident {
            name: name.into(),
            span: Span::new(0, 1),
        },
        span: Span::new(0, 1),
        args,
    }
}
fn compare(attr: &Attribute, spec: &AttributeSpec) -> Vec<AttributeArgumentIssue> {
    let ast = serde_json::to_value(attr).unwrap();
    let before = original::validate_attribute_arguments(attr, spec);
    let after = validate_attribute_arguments(attr, spec);
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "{attr:?}: {}",
        spec.name
    );
    assert_eq!(ast, serde_json::to_value(attr).unwrap());
    after
}

#[test]
fn registry_argument_schemas_keep_every_issue_field_and_order() {
    let span = Span::new(2, 3);
    let cases = vec![
        Vec::new(),
        vec![Expr::string("x", span)],
        vec![Expr::int(1, "1".into(), span)],
        vec![arg_name("Console", span)],
        vec![named("id", Expr::string("net.connect", span), span)],
        vec![
            named("unknown", Expr::string("x", span), span),
            Expr::int(1, "1".into(), span),
        ],
        vec![Expr {
            kind: ExprKind::Literal(Literal {
                value: LiteralKind::Array {
                    elements: vec![Expr::string("x", span)],
                },
            }),
            span,
        }],
    ];
    for spec in ATTRIBUTE_SPECS {
        for args in &cases {
            compare(&attr(spec.name, args.clone()), spec);
        }
    }
}

#[test]
fn named_argument_continuation_alias_seen_and_required_fields_keep_order() {
    static FIELDS: &[AttributeNamedArgumentSpec] = &[
        AttributeNamedArgumentSpec {
            name: "name",
            aliases: &["alias"],
            value: AttributeValueKind::String,
            required: true,
        },
        AttributeNamedArgumentSpec {
            name: "enabled",
            aliases: &[],
            value: AttributeValueKind::Bool,
            required: true,
        },
    ];
    let spec = AttributeSpec {
        arguments: AttributeArgumentSchema::Named(FIELDS),
        ..*lookup_attribute("dsl_export").unwrap()
    };
    let value = attr(
        "dsl_export",
        vec![
            Expr::string("positional", Span::new(1, 2)),
            named(
                "unknown",
                Expr::string("x", Span::new(2, 3)),
                Span::new(2, 3),
            ),
            named(
                "alias",
                Expr::int(1, "1".into(), Span::new(30, 31)),
                Span::new(3, 4),
            ),
            named("name", Expr::string("x", Span::new(4, 5)), Span::new(4, 5)),
        ],
    );
    let issues = compare(&value, &spec);
    assert_eq!(
        issues.iter().map(|i| i.reason).collect::<Vec<_>>(),
        vec![
            "named_argument_required",
            "unknown_argument",
            "argument_type_mismatch",
            "duplicate_argument",
            "missing_argument"
        ]
    );
    assert_eq!(
        issues.iter().map(|i| i.span.start).collect::<Vec<_>>(),
        vec![1, 2, 30, 4, 0]
    );
    assert_eq!(issues.last().unwrap().field.as_deref(), Some("enabled"));
    let missing = compare(&attr("dsl_export", Vec::new()), &spec);
    assert_eq!(
        missing
            .iter()
            .map(|i| i.field.as_deref())
            .collect::<Vec<_>>(),
        vec![Some("name"), Some("enabled")]
    );
}

#[test]
fn ownership_legacy_and_timeout_postprocessing_keep_empty_issue_guards() {
    let span = Span::new(2, 3);
    let ownership = lookup_attribute("ownership").unwrap();
    let legacy = compare(
        &attr("ownership", vec![Expr::string("borrowed", span)]),
        ownership,
    );
    assert_eq!(legacy[0].code, "language.attribute.ownership.legacy_shape");
    assert_eq!(legacy[0].reason, "legacy_function_level_string_removed");
    assert!(
        legacy
            .iter()
            .all(|i| !i.reason.starts_with("ownership_subject")),
        "schema拒否時に意味検証を追加しない"
    );
    let invalid = compare(
        &attr(
            "ownership",
            vec![
                named("parameter", Expr::string("p", span), span),
                named("mode", Expr::string("borrowed", span), span),
                named("lifetime", Expr::string("forever", span), span),
            ],
        ),
        ownership,
    );
    assert!(!invalid.is_empty());
    for value in [
        "0ms",
        "1ms",
        "1s",
        "1m",
        "-1s",
        "1.5s",
        "18446744073709551616s",
        "",
    ] {
        let result = compare(
            &attr("timeout", vec![Expr::string(value, span)]),
            lookup_attribute("timeout").unwrap(),
        );
        assert_eq!(
            result.is_empty(),
            matches!(value, "1ms" | "1s" | "1m"),
            "{value}"
        );
    }
    let wrong = compare(
        &attr("timeout", vec![Expr::int(1, "1".into(), span)]),
        lookup_attribute("timeout").unwrap(),
    );
    assert_eq!(wrong.len(), 1);
    assert_eq!(wrong[0].reason, "argument_type_mismatch");
}
