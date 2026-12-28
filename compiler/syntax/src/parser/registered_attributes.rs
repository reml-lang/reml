//! Validates registered attributes by stage. Each target traversal owns its duplicate map and tag set.

use super::ast::Attribute;
use super::{string_literal_value, validate_attribute_arguments};
use crate::attribute_registry::{
    canonical_attribute_name, lookup_attribute, suggest_attribute, AttributeMultiplicity,
    AttributeSpec, AttributeTarget,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
use std::collections::{HashMap, HashSet};

struct RegisteredAttributeState {
    // Preserve the original reverse drop order, with test_tags dropped before seen.
    test_tags: HashSet<String>,
    seen: HashMap<&'static str, Span>,
}

/// Checks attribute names, targets, field-level arguments, and duplicates against the registry.
pub(super) fn validate_registered_attributes(
    attrs: &[Attribute],
    target: AttributeTarget,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let mut state = RegisteredAttributeState {
        seen: HashMap::new(),
        test_tags: HashSet::new(),
    };
    for attr in attrs {
        let Some(spec) = lookup_attribute(&attr.name.name) else {
            report_unknown(attr, target, diagnostics);
            continue;
        };
        if spec.stability == crate::attribute_registry::AttributeStability::Unsupported {
            report_unsupported(attr, spec, diagnostics);
            continue;
        }
        if spec.stability == crate::attribute_registry::AttributeStability::Internal {
            report_internal(attr, spec, diagnostics);
            continue;
        }

        check_target(attr, spec, target, diagnostics);

        append_argument_diagnostics(attr, spec, target, diagnostics);

        check_test_tags(attr, spec, target, &mut state.test_tags, diagnostics);

        check_multiplicity(attr, spec, target, &mut state.seen, diagnostics);
    }
}

fn report_unknown(
    attr: &Attribute,
    target: AttributeTarget,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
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
        let prefix = if attr.span.start == attr.name.span.start {
            ""
        } else {
            "@"
        };
        diagnostic.add_note(DiagnosticNote::new(
            "language.attribute.suggestion",
            format!("`{prefix}{suggestion}` の誤記か確認してください。"),
        ));
    }
    diagnostics.push(diagnostic);
}

fn report_unsupported(
    attr: &Attribute,
    spec: &AttributeSpec,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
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
}

fn report_internal(
    attr: &Attribute,
    spec: &AttributeSpec,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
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
}

fn check_target(
    attr: &Attribute,
    spec: &AttributeSpec,
    target: AttributeTarget,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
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
}

fn append_argument_diagnostics(
    attr: &Attribute,
    spec: &AttributeSpec,
    target: AttributeTarget,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for issue in validate_attribute_arguments(attr, spec) {
        let field = issue.field.as_deref().unwrap_or("<positional>");
        let message = match issue.reason {
            "link_kind_required" | "named_argument_required" if spec.name == "link" => {
                "`@link` には `framework` と `library` のどちらか1つを書いてください。".into()
            }
            "invalid_link_name" => format!(
                "`@link` の名前 `{}` が不正です。英数字と `_`、`+`、`.`、`-` を使い、`-` で始めないでください。",
                issue.actual
            ),
            _ => format!("`@{}` の引数 `{field}` が属性schemaと一致しません。", spec.name),
        };
        let mut diagnostic = FrontendDiagnostic::new(message)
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
}

fn check_test_tags(
    attr: &Attribute,
    spec: &AttributeSpec,
    target: AttributeTarget,
    test_tags: &mut HashSet<String>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    if target == AttributeTarget::Test && spec.name == "tag" {
        for arg in &attr.args {
            let Some(value) = string_literal_value(arg) else {
                continue;
            };
            if !test_tags.insert(value.to_string()) {
                let mut diagnostic =
                    FrontendDiagnostic::new(format!("test tag `{value}` が重複しています。"))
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
}

fn check_multiplicity(
    attr: &Attribute,
    spec: &AttributeSpec,
    target: AttributeTarget,
    seen: &mut HashMap<&'static str, Span>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let canonical = canonical_attribute_name(&attr.name.name).unwrap_or(spec.name);
    if spec.multiplicity != AttributeMultiplicity::Single {
        return;
    }
    match seen.entry(canonical) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(attr.span);
        }
        std::collections::hash_map::Entry::Occupied(first) => {
            let mut diagnostic = FrontendDiagnostic::new(format!(
                "`@{canonical}` は同じ対象へ複数回指定できません。"
            ))
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code("language.attribute.duplicate")
            .with_recoverability(Recoverability::Recoverable)
            .with_span(attr.span);
            diagnostic.add_note(
                DiagnosticNote::new(
                    "language.attribute.duplicate.previous",
                    "最初の指定はここです。",
                )
                .with_span(*first.get()),
            );
            if target == AttributeTarget::Test {
                diagnostic.push_code("language.test.attribute_invalid");
            }
            diagnostics.push(diagnostic);
        }
    }
}
