use super::*;
use crate::parser::ast::{BinaryOp, Ident};

mod original {
    use super::*;
    pub(super) fn ownership_argument_issues(attr: &Attribute) -> Vec<AttributeArgumentIssue> {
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
        let mut issues = Vec::new();
        let mut push = |reason: &'static str, field: Option<&str>, expected: &str, actual: &str| {
            issues.push(AttributeArgumentIssue {
                code: "language.attribute.argument.constraint",
                reason,
                field: field.map(str::to_string),
                expected: expected.to_string(),
                actual: actual.to_string(),
                span: attr.span,
            });
        };
        if parameter.is_some() == (result == Some(true)) {
            push(
                "ownership_subject_conflict",
                None,
                "exactly_one_of(parameter,result=true)",
                "missing_or_conflicting_subject",
            );
            return issues;
        }
        if result == Some(false) {
            push("ownership_result_false", Some("result"), "true", "false");
            return issues;
        }
        match (parameter.is_some(), mode) {
            (true, Some("borrowed")) => {
                if !matches!(lifetime, None | Some("call" | "registration")) {
                    push(
                        "ownership_lifetime_unsupported",
                        Some("lifetime"),
                        "call|registration",
                        lifetime.unwrap_or("missing"),
                    );
                }
                if allocator.is_some() || destructor.is_some() {
                    push(
                        "ownership_field_conflict",
                        None,
                        "borrowed_without_allocator_or_destructor",
                        "allocator_or_destructor",
                    );
                }
            }
            (true, Some("transferred")) | (false, Some("owned")) => {
                if allocator.is_none() {
                    push(
                        "ownership_field_missing",
                        Some("allocator"),
                        "non_empty_string",
                        "missing",
                    );
                }
                if destructor.is_none() {
                    push(
                        "ownership_field_missing",
                        Some("destructor"),
                        "non_empty_string",
                        "missing",
                    );
                }
                if lifetime.is_some() {
                    push(
                        "ownership_field_conflict",
                        Some("lifetime"),
                        "omitted",
                        lifetime.unwrap_or("present"),
                    );
                }
            }
            (true, Some(actual)) => push(
                "ownership_mode_invalid_for_subject",
                Some("mode"),
                "borrowed|transferred",
                actual,
            ),
            (false, Some(actual)) => push(
                "ownership_mode_invalid_for_subject",
                Some("mode"),
                "owned",
                actual,
            ),
            (_, None) => {}
        }
        issues
    }
}
fn named(name: &str, value: Expr) -> Expr {
    let span = Span::new(1, 2);
    Expr {
        kind: ExprKind::Assign {
            target: Box::new(Expr::identifier(Ident {
                name: name.into(),
                span,
            })),
            value: Box::new(value),
        },
        span,
    }
}
fn text(value: &str) -> Expr {
    Expr::string(value, Span::new(3, 4))
}
fn boolean(value: bool) -> Expr {
    Expr {
        kind: ExprKind::Literal(Literal {
            value: LiteralKind::Bool { value },
        }),
        span: Span::new(3, 4),
    }
}
fn attr(args: Vec<Expr>) -> Attribute {
    Attribute {
        name: Ident {
            name: "ownership".into(),
            span: Span::new(100, 101),
        },
        span: Span::new(100, 101),
        args,
    }
}
fn compare(value: &Attribute) -> Vec<AttributeArgumentIssue> {
    let ast = serde_json::to_value(value).unwrap();
    let before = original::ownership_argument_issues(value);
    let after = ownership_argument_issues(value);
    assert_eq!(format!("{before:?}"), format!("{after:?}"), "{value:?}");
    assert_eq!(ast, serde_json::to_value(value).unwrap());
    assert!(after.iter().all(|i| i.span == value.span));
    after
}

#[test]
fn subject_mode_and_optional_field_matrix_keeps_all_issue_fields_and_order() {
    for parameter in [
        None,
        Some(text("p")),
        Some(text("")),
        Some(Expr::int(1, "1".into(), Span::new(3, 4))),
    ] {
        for result in [
            None,
            Some(boolean(false)),
            Some(boolean(true)),
            Some(text("true")),
            Some(Expr::int(1, "1".into(), Span::new(3, 4))),
        ] {
            for mode in [
                None,
                Some(text("borrowed")),
                Some(text("transferred")),
                Some(text("owned")),
                Some(text("unknown")),
                Some(boolean(true)),
            ] {
                for lifetime in [None, Some(text("call")), Some(text("registration")), Some(text("forever"))] {
                    for allocator in [None, Some(text("lib"))] {
                        for destructor in [None, Some(text("free"))] {
                            let mut args = Vec::new();
                            for (name, value) in [
                                ("parameter", &parameter),
                                ("result", &result),
                                ("mode", &mode),
                                ("lifetime", &lifetime),
                                ("allocator", &allocator),
                                ("destructor", &destructor),
                            ] {
                                if let Some(value) = value {
                                    args.push(named(name, value.clone()));
                                }
                            }
                            compare(&attr(args));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn alias_last_write_and_subject_early_returns_keep_original_priority() {
    let first = attr(vec![
        named("result", boolean(true)),
        named("return", boolean(false)),
        named("mode", text("owned")),
    ]);
    assert_eq!(
        compare(&first)[0].reason,
        "ownership_subject_conflict",
        "parameter無し/result=falseはconflictが先"
    );
    let reverse = attr(vec![
        named("return", boolean(false)),
        named("result", boolean(true)),
        named("mode", text("owned")),
    ]);
    assert_eq!(
        compare(&reverse)
            .iter()
            .map(|i| i.field.as_deref())
            .collect::<Vec<_>>(),
        vec![Some("allocator"), Some("destructor")]
    );
    let false_result = attr(vec![
        named("parameter", text("p")),
        named("result", boolean(false)),
        named("mode", text("borrowed")),
    ]);
    assert_eq!(compare(&false_result)[0].reason, "ownership_result_false");
    let both = attr(vec![
        named("parameter", text("p")),
        named("result", boolean(true)),
        named("mode", text("invalid")),
    ]);
    let issues = compare(&both);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].reason, "ownership_subject_conflict");
    let span = Span::new(3, 4);
    let equality = Expr {
        span,
        kind: ExprKind::Binary {
            operator: BinaryOp::Eq,
            left: Box::new(Expr::identifier(Ident {
                name: "parameter".into(),
                span,
            })),
            right: Box::new(text("p")),
        },
    };
    let issues = compare(&attr(vec![equality, named("mode", text("borrowed"))]));
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].reason, "ownership_subject_conflict");
}

#[test]
fn borrowed_and_owned_handlers_preserve_multiple_constraint_order() {
    let borrowed = compare(&attr(vec![
        named("parameter", text("p")),
        named("mode", text("borrowed")),
        named("lifetime", text("forever")),
        named("allocator", text("lib")),
        named("destructor", text("free")),
    ]));
    assert_eq!(
        borrowed.iter().map(|i| i.reason).collect::<Vec<_>>(),
        vec!["ownership_lifetime_unsupported", "ownership_field_conflict"]
    );
    for subject in [
        named("parameter", text("p")),
        named("return", boolean(true)),
    ] {
        let mode = if matches!(&subject.kind,ExprKind::Assign { target,.. } if matches!(&target.kind,ExprKind::Identifier(id) if id.name=="parameter"))
        {
            "transferred"
        } else {
            "owned"
        };
        let owned = compare(&attr(vec![
            subject,
            named("mode", text(mode)),
            named("lifetime", text("call")),
        ]));
        assert_eq!(
            owned
                .iter()
                .map(|i| (i.reason, i.field.as_deref()))
                .collect::<Vec<_>>(),
            vec![
                ("ownership_field_missing", Some("allocator")),
                ("ownership_field_missing", Some("destructor")),
                ("ownership_field_conflict", Some("lifetime"))
            ]
        );
    }
}
