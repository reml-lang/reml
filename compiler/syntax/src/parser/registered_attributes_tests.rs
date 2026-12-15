use super::*;
use crate::attribute_registry::ATTRIBUTE_SPECS;
use crate::parser::ast::{Expr, Ident};

mod original {
    use super::*;
    /// Checks attribute names, targets, field-level arguments, and duplicates against the registry.
    pub(super) fn validate_registered_attributes(
        attrs: &[Attribute],
        target: AttributeTarget,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        let mut seen = HashMap::new();
        let mut test_tags = HashSet::new();
        for attr in attrs {
            let Some(spec) = lookup_attribute(&attr.name.name) else {
                let mut diagnostic =
                    FrontendDiagnostic::new(format!("未知の属性 `@{}` です。", attr.name.name))
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_code("language.attribute.unknown")
                        .with_recoverability(Recoverability::Recoverable)
                        .with_span(attr.span);
                if target == AttributeTarget::Test {
                    diagnostic.push_code("language.test.attribute_invalid");
                }
                if let Some(suggestion) = suggest_attribute(&attr.name.name) {
                    diagnostic.add_note(DiagnosticNote::new(
                        "language.attribute.suggestion",
                        format!("`@{suggestion}` の誤記か確認してください。"),
                    ));
                }
                diagnostics.push(diagnostic);
                continue;
            };
            if spec.stability == crate::attribute_registry::AttributeStability::Unsupported {
                let mut diagnostic = FrontendDiagnostic::new(format!(
                    "`@{}` は現在の実行契約ではサポートされていません。",
                    spec.name
                ))
                .with_code("language.attribute.unsupported")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_span(attr.span)
                .with_recoverability(Recoverability::Fatal);
                match spec.name {
                "no_audit" => diagnostic.add_note(DiagnosticNote::new(
                    "language.attribute.no_audit.withdrawn",
                    "全面監査抑止はsecurity/capability/FFI等のmandatory eventを隠すため撤回されました。限定代替は現在ありません。",
                )),
                "reentrant" => diagnostic.add_note(DiagnosticNote::new(
                    "language.attribute.reentrant.deferred",
                    "continuation ownershipと同時resumeのruntime invariantが確定するまで利用できません。",
                )),
                _ => {}
            }
                diagnostics.push(diagnostic);
                continue;
            }
            if spec.stability == crate::attribute_registry::AttributeStability::Internal {
                diagnostics.push(
                    FrontendDiagnostic::new(format!(
                        "`@{}` はcompiler内部専用であり、public sourceでは使用できません。",
                        spec.name
                    ))
                    .with_code("language.attribute.internal")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(attr.span)
                    .with_recoverability(Recoverability::Fatal),
                );
                continue;
            }

            if !spec.allows(target) {
                let mut diagnostic = FrontendDiagnostic::new(format!(
                    "`@{}` は {} に付与できません。",
                    spec.name,
                    target.label()
                ))
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("language.attribute.invalid_target")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(attr.span);
                if target == AttributeTarget::Test {
                    diagnostic.push_code("language.test.attribute_invalid");
                }
                diagnostics.push(diagnostic);
            }

            for issue in validate_attribute_arguments(attr, spec) {
                let field = issue.field.as_deref().unwrap_or("<positional>");
                let mut diagnostic = FrontendDiagnostic::new(format!(
                    "`@{}` の引数 `{field}` が属性schemaと一致しません。",
                    spec.name
                ))
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("language.attribute.invalid_arguments")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(issue.span);
                diagnostic.push_code(issue.code);
                if target == AttributeTarget::Test {
                    diagnostic.push_code("language.test.attribute_invalid");
                }
                diagnostic.extensions_mut().insert(
                    "attribute".to_string(),
                    serde_json::json!({
                        "name": spec.name,
                        "reason": issue.reason,
                        "field": issue.field,
                        "expected": issue.expected,
                        "actual": issue.actual,
                    }),
                );
                diagnostics.push(diagnostic);
            }

            if target == AttributeTarget::Test && spec.name == "tag" {
                for arg in &attr.args {
                    let Some(value) = string_literal_value(arg) else {
                        continue;
                    };
                    if !test_tags.insert(value.to_string()) {
                        let mut diagnostic = FrontendDiagnostic::new(format!(
                            "test tag `{value}` が重複しています。"
                        ))
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_code("language.attribute.duplicate")
                        .with_recoverability(Recoverability::Recoverable)
                        .with_span(arg.span);
                        diagnostic.push_code("language.test.attribute_invalid");
                        diagnostics.push(diagnostic);
                    }
                }
            }

            let canonical = canonical_attribute_name(&attr.name.name).unwrap_or(spec.name);
            if spec.multiplicity == AttributeMultiplicity::Single
                && seen.insert(canonical, attr.span).is_some()
            {
                let mut diagnostic = FrontendDiagnostic::new(format!(
                    "`@{canonical}` は同じ対象へ複数回指定できません。"
                ))
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("language.attribute.duplicate")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(attr.span);
                if target == AttributeTarget::Test {
                    diagnostic.push_code("language.test.attribute_invalid");
                }
                diagnostics.push(diagnostic);
            }
        }
    }
}
fn attr(name: &str, args: Vec<Expr>, offset: u32) -> Attribute {
    let span = Span::new(offset, offset + 1);
    Attribute {
        name: Ident {
            name: name.into(),
            span: Span::new(offset + 1, offset + 1),
        },
        args,
        span,
    }
}
fn compare(attrs: &[Attribute], target: AttributeTarget) -> Vec<FrontendDiagnostic> {
    let before_ast = serde_json::to_value(attrs).unwrap();
    let sentinel = FrontendDiagnostic::new("既存診断").with_code("sentinel");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    original::validate_registered_attributes(attrs, target, &mut before);
    validate_registered_attributes(attrs, target, &mut after);
    // 新たに加わった最初の指定位置だけは、従来の診断との比較前に別途検査する。
    for diagnostic in &mut after {
        if diagnostic.code.as_deref() == Some("language.attribute.duplicate")
            && diagnostic.message.starts_with("`@")
        {
            let note = diagnostic.notes.pop().unwrap();
            assert_eq!(note.message, "最初の指定はここです。");
            let first = attrs
                .iter()
                .find(|attr| {
                    diagnostic
                        .message
                        .starts_with(&format!("`@{}`", attr.name.name))
                })
                .unwrap();
            assert_eq!(note.span, Some(first.span));
        }
    }
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "{target:?}: {attrs:?}"
    );
    assert_eq!(before_ast, serde_json::to_value(attrs).unwrap());
    assert_eq!(after.remove(0).code.as_deref(), Some("sentinel"));
    after
}

#[test]
fn all_registered_names_and_targets_keep_full_diagnostic_fields_and_order() {
    let targets = [
        AttributeTarget::Module,
        AttributeTarget::Function,
        AttributeTarget::FunctionSignature,
        AttributeTarget::Test,
        AttributeTarget::ActivePattern,
        AttributeTarget::Type,
        AttributeTarget::Struct,
        AttributeTarget::Enum,
        AttributeTarget::Trait,
        AttributeTarget::TraitItem,
        AttributeTarget::TraitMethod,
        AttributeTarget::Impl,
        AttributeTarget::ImplFunction,
        AttributeTarget::Let,
        AttributeTarget::Var,
        AttributeTarget::Const,
        AttributeTarget::ExternBlock,
        AttributeTarget::ExternFunction,
        AttributeTarget::Effect,
        AttributeTarget::EffectOperation,
        AttributeTarget::Handler,
        AttributeTarget::HandlerOperation,
        AttributeTarget::ModuleDeclaration,
        AttributeTarget::Macro,
        AttributeTarget::ActorSpec,
        AttributeTarget::Block,
    ];
    for spec in ATTRIBUTE_SPECS {
        for target in targets {
            for args in [
                Vec::new(),
                vec![Expr::string("invalid", Span::new(2, 3))],
                vec![Expr::int(1, "1".into(), Span::new(2, 3))],
            ] {
                let first = attr(spec.name, args, 1);
                let mut second = first.clone();
                second.span = Span::new(5, 6);
                compare(&[first, second], target);
            }
        }
    }
}

#[test]
fn early_rejections_do_not_enter_later_checks_or_suppress_following_attributes() {
    let attrs = vec![
        attr("must_ues", Vec::new(), 1),
        attr("no_audit", Vec::new(), 2),
        attr("reentrant", Vec::new(), 3),
        attr("pure", Vec::new(), 4),
        attr("pure", Vec::new(), 5),
    ];
    let diagnostics = compare(&attrs, AttributeTarget::Test);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_deref().unwrap())
            .collect::<Vec<_>>(),
        vec![
            "language.attribute.unknown",
            "language.attribute.unsupported",
            "language.attribute.unsupported",
            "language.attribute.invalid_target",
            "language.attribute.invalid_target",
            "language.attribute.duplicate"
        ]
    );
    assert_eq!(diagnostics[0].primary_span(), Some(Span::new(1, 2)));
    assert!(diagnostics[0]
        .codes
        .iter()
        .any(|c| c == "language.test.attribute_invalid"));
    assert_eq!(diagnostics[1].recoverability, Recoverability::Fatal);
    assert!(diagnostics[1]
        .notes
        .iter()
        .any(|n| n.label == "language.attribute.no_audit.withdrawn"));
    assert!(diagnostics[2]
        .notes
        .iter()
        .any(|n| n.label == "language.attribute.reentrant.deferred"));
    assert_eq!(
        diagnostics.last().unwrap().primary_span(),
        Some(Span::new(5, 6))
    );
}

#[test]
fn tag_and_single_attribute_state_is_scoped_to_one_target() {
    let attrs = vec![
        attr(
            "tag",
            vec![
                Expr::string("x", Span::new(11, 12)),
                Expr::string("x", Span::new(12, 13)),
            ],
            1,
        ),
        attr("tag", vec![Expr::string("x", Span::new(13, 14))], 2),
        attr("timeout", vec![Expr::string("0ms", Span::new(14, 15))], 3),
        attr("timeout", vec![Expr::string("1ms", Span::new(15, 16))], 4),
    ];
    let first = compare(&attrs, AttributeTarget::Test);
    let second = compare(&attrs, AttributeTarget::Test);
    assert_eq!(
        format!("{first:?}"),
        format!("{second:?}"),
        "別対象へ状態を持ち越さない"
    );
    assert_eq!(
        first
            .iter()
            .map(|d| d.code.as_deref().unwrap())
            .collect::<Vec<_>>(),
        vec![
            "language.attribute.duplicate",
            "language.attribute.duplicate",
            "language.attribute.invalid_arguments",
            "language.attribute.duplicate"
        ]
    );
    assert_eq!(
        first
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![12, 13, 3, 4]
    );
    assert_eq!(
        first[2].extensions["attribute"]["reason"],
        "invalid_test_timeout"
    );
}
