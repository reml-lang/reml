use super::*;
use crate::parser::ast::{Expr, FunctionSignature, Ident, Param, Pattern, TypeKind, Visibility};

mod original {
    use super::*;
    pub(super) fn validate_extern_ownership_subjects(
        item: &ExternItem,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        let params = item
            .signature
            .params
            .iter()
            .filter_map(|param| match &param.pattern.kind {
                PatternKind::Var(name) => {
                    Some((name.name.as_str(), param.type_annotation.as_ref()))
                }
                _ => None,
            })
            .collect::<HashMap<_, _>>();
        let return_type = item.signature.ret_type.as_ref();
        let mut subjects = HashSet::new();
        for attr in item
            .attrs
            .iter()
            .filter(|attr| attr.name.name == "ownership")
        {
            let parameter = attr.args.iter().find_map(|arg| {
                let (name, value) = named_attribute_argument(arg)?;
                (name.name == "parameter")
                    .then(|| string_literal_value(value))
                    .flatten()
            });
            let result = attr.args.iter().any(|arg| {
                let Some((name, value)) = named_attribute_argument(arg) else {
                    return false;
                };
                matches!(name.name.as_str(), "result" | "return")
                    && matches!(
                        &value.kind,
                        ExprKind::Literal(Literal {
                            value: LiteralKind::Bool { value: true }
                        })
                    )
            });
            let (subject, ty) = if let Some(parameter) = parameter {
                let Some(ty) = params.get(parameter).copied().flatten() else {
                    diagnostics.push(
                    FrontendDiagnostic::new(format!(
                        "`@ownership` が未知または型注釈のないparameter `{parameter}` を参照しています。"
                    ))
                    .with_code("language.attribute.invalid_arguments")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(attr.span)
                    .with_recoverability(Recoverability::Recoverable),
                );
                    continue;
                };
                (format!("parameter:{parameter}"), ty)
            } else if result {
                let Some(ty) = return_type else {
                    diagnostics.push(
                        FrontendDiagnostic::new(
                            "`@ownership(result: true, ...)` には明示的な戻り値型が必要です。",
                        )
                        .with_code("language.attribute.invalid_arguments")
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_span(attr.span)
                        .with_recoverability(Recoverability::Recoverable),
                    );
                    continue;
                };
                ("return".to_string(), ty)
            } else {
                continue;
            };
            let rendered = ty.render();
            if !is_pointer_ownership_type(&rendered) {
                diagnostics.push(
                FrontendDiagnostic::new(format!(
                    "`@ownership` の対象 `{subject}` はpointer/reference型ではありません（型: `{rendered}`）。"
                ))
                .with_code("language.attribute.invalid_arguments")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_span(attr.span)
                .with_recoverability(Recoverability::Recoverable),
            );
            }
            if !subjects.insert(subject.clone()) {
                diagnostics.push(
                    FrontendDiagnostic::new(format!(
                        "`@ownership` の対象 `{subject}` が重複しています。"
                    ))
                    .with_code("language.attribute.duplicate")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(attr.span)
                    .with_recoverability(Recoverability::Recoverable),
                );
            }
        }
    }

    pub(super) fn is_pointer_ownership_type(ty: &str) -> bool {
        let normalized = ty.trim();
        normalized.starts_with("Ptr<")
            || normalized.starts_with("MutPtr<")
            || normalized.starts_with("ConstPtr<")
            || normalized.starts_with("NonNullPtr<")
            || normalized.starts_with("Ref<")
            || normalized.starts_with('*')
            || normalized.starts_with('&')
    }
}
fn id(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn ty(name: &str) -> TypeAnnot {
    let span = Span::new(2, 3);
    let kind = if let Some(callee) = name.strip_suffix("<Int>") {
        TypeKind::App {
            callee: id(callee, span),
            args: vec![ty("Int")],
        }
    } else if name == "&Int" || name == "&write Int" {
        TypeKind::Ref {
            target: Box::new(ty("Int")),
            mutable: name == "&write Int",
        }
    } else {
        TypeKind::Ident {
            name: id(name, span),
        }
    };
    TypeAnnot {
        kind,
        annotation_kind: None,
        span,
    }
}
fn named(name: &str, value: Expr) -> Expr {
    let span = Span::new(1, 2);
    Expr {
        kind: ExprKind::Assign {
            target: Box::new(Expr::identifier(id(name, span))),
            value: Box::new(value),
        },
        span,
    }
}
fn attribute(parameter: Option<&str>, result: Option<bool>, offset: u32) -> Attribute {
    let span = Span::new(offset, offset + 1);
    let mut args = Vec::new();
    if let Some(parameter) = parameter {
        args.push(named("parameter", Expr::string(parameter, span)));
    }
    if let Some(value) = result {
        args.push(named(
            "result",
            Expr {
                kind: ExprKind::Literal(Literal {
                    value: LiteralKind::Bool { value },
                }),
                span,
            },
        ));
    }
    Attribute {
        name: id("ownership", span),
        args,
        span,
    }
}
fn item(params: Vec<Param>, ret_type: Option<TypeAnnot>, attrs: Vec<Attribute>) -> ExternItem {
    let span = Span::new(100, 101);
    ExternItem {
        visibility: Visibility::Private,
        attrs,
        span,
        signature: FunctionSignature {
            name: id("f", span),
            qualified_name: None,
            generics: Vec::new(),
            params,
            varargs: false,
            ret_type,
            where_clause: Vec::new(),
            effect: None,
            is_async: false,
            is_unsafe: false,
            is_prop: false,
            span,
        },
    }
}
fn parameter(name: &str, type_annotation: Option<TypeAnnot>) -> Param {
    let span = Span::new(2, 3);
    Param {
        external_label: None,
        pattern: Pattern {
            kind: PatternKind::Var(id(name, span)),
            span,
        },
        type_annotation,
        default: None,
        span,
    }
}
fn compare(item: &ExternItem) -> Vec<FrontendDiagnostic> {
    let ast = serde_json::to_value(item).unwrap();
    let sentinel = FrontendDiagnostic::new("既存診断").with_code("sentinel");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    original::validate_extern_ownership_subjects(item, &mut before);
    validate_extern_ownership_subjects(item, &mut after);
    assert_eq!(format!("{before:?}"), format!("{after:?}"), "{item:?}");
    assert_eq!(ast, serde_json::to_value(item).unwrap());
    assert_eq!(after.remove(0).code.as_deref(), Some("sentinel"));
    after
}

#[test]
fn subject_type_matrix_keeps_full_diagnostics_order_and_ast() {
    for annotation in [
        None,
        Some(ty("Int")),
        Some(ty("Ptr<Int>")),
        Some(ty("MutPtr<Int>")),
        Some(ty("ConstPtr<Int>")),
        Some(ty("NonNullPtr<Int>")),
        Some(ty("Ref<Int>")),
        Some(ty("&Int")),
        Some(ty("&write Int")),
    ] {
        for ret in [None, Some(ty("Int")), Some(ty("Ptr<Int>"))] {
            for subject in [None, Some("p"), Some("missing")] {
                for result in [None, Some(false), Some(true)] {
                    let attrs = vec![
                        attribute(subject, result, 10),
                        attribute(subject, result, 20),
                    ];
                    compare(&item(
                        vec![parameter("p", annotation.clone())],
                        ret.clone(),
                        attrs,
                    ));
                }
            }
        }
    }
}

#[test]
fn missing_subject_continues_and_pointer_failure_still_records_duplicate() {
    let attrs = vec![
        attribute(Some("missing"), None, 10),
        attribute(None, Some(true), 20),
        attribute(Some("p"), None, 30),
        attribute(Some("p"), None, 40),
        attribute(Some("q"), None, 50),
    ];
    let diagnostics = compare(&item(
        vec![
            parameter("p", Some(ty("Int"))),
            parameter("q", Some(ty("Ptr<Int>"))),
        ],
        None,
        attrs,
    ));
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_deref())
            .collect::<Vec<_>>(),
        vec![
            Some("language.attribute.invalid_arguments"),
            Some("language.attribute.invalid_arguments"),
            Some("language.attribute.invalid_arguments"),
            Some("language.attribute.invalid_arguments"),
            Some("language.attribute.duplicate")
        ]
    );
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![10, 20, 30, 40, 40]
    );
    assert!(diagnostics[0].message.contains("未知または型注釈"));
    assert!(diagnostics[1].message.contains("戻り値型"));
}

#[test]
fn parameter_map_last_write_and_first_subject_value_keep_priority() {
    let mut attr = attribute(Some("p"), Some(true), 10);
    attr.args.insert(
        0,
        named("parameter", Expr::string("missing", Span::new(5, 6))),
    );
    let first = compare(&item(
        vec![parameter("p", Some(ty("Ptr<Int>")))],
        Some(ty("Ptr<Int>")),
        vec![attr],
    ));
    assert_eq!(first.len(), 1);
    assert!(
        first[0].message.contains("missing"),
        "parameter最初のstring値がresultに優先"
    );
    let overwritten = compare(&item(
        vec![
            parameter("p", Some(ty("Ptr<Int>"))),
            parameter("p", Some(ty("Int"))),
        ],
        None,
        vec![attribute(Some("p"), None, 10)],
    ));
    assert_eq!(overwritten.len(), 1);
    assert!(overwritten[0].message.contains("pointer/reference"));
    let span = Span::new(2, 3);
    let mut wildcard = parameter("p", Some(ty("Ptr<Int>")));
    wildcard.pattern = Pattern {
        kind: PatternKind::Wildcard,
        span,
    };
    let ignored = compare(&item(
        vec![wildcard],
        None,
        vec![attribute(Some("p"), None, 10)],
    ));
    assert_eq!(ignored.len(), 1);
    assert!(ignored[0].message.contains("未知または型注釈"));
    let mut alias = attribute(None, Some(false), 10);
    alias.args.push(named(
        "return",
        Expr {
            kind: ExprKind::Literal(Literal {
                value: LiteralKind::Bool { value: true },
            }),
            span,
        },
    ));
    assert!(
        compare(&item(Vec::new(), Some(ty("Ptr<Int>")), vec![alias])).is_empty(),
        "result/returnはtrueのany"
    );
}

#[test]
fn rendered_pointer_classifier_preserves_trim_and_prefix_boundary() {
    for name in [
        "Ptr<Int>",
        "MutPtr<Int>",
        "ConstPtr<Int>",
        "NonNullPtr<Int>",
        "Ref<Int>",
        "*Int",
        "  *Int  ",
        "Int",
        "&Int",
        "Ptr",
        "ptr<Int>",
    ] {
        assert_eq!(
            is_pointer_ownership_type(name),
            original::is_pointer_ownership_type(name),
            "{name}"
        );
    }
}
