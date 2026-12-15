//! Validates subjects and type references in extern ownership annotations. Each extern item owns its parameter map and subject set.

use super::ast::{Attribute, ExprKind, ExternItem, Literal, LiteralKind, PatternKind, TypeAnnot};
use super::{named_attribute_argument, string_literal_value};
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
use std::collections::{HashMap, HashSet};

pub(super) fn validate_extern_ownership_subjects(
    item: &ExternItem,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let params = item
        .signature
        .params
        .iter()
        .filter_map(|param| match &param.pattern.kind {
            PatternKind::Var(name) => Some((name.name.as_str(), param.type_annotation.as_ref())),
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
        inspect_subject(attr, &params, return_type, &mut subjects, diagnostics);
    }
}

fn is_pointer_ownership_type(ty: &str) -> bool {
    let normalized = ty.trim();
    normalized.starts_with("Ptr<")
        || normalized.starts_with("MutPtr<")
        || normalized.starts_with("ConstPtr<")
        || normalized.starts_with("NonNullPtr<")
        || normalized.starts_with("ForeignPtr<")
        || normalized.starts_with("Ref<")
        || normalized.starts_with('*')
        || normalized.starts_with('&')
        || matches!(normalized, "CStrView" | reml_contracts::stdlib::v3::C_STR_VIEW_TYPE)
        || reml_mir::c_scalar::foreign_pointer_argument(normalized).is_some()
}

fn check_pointer_type(
    span: Span,
    subject: &str,
    ty: &TypeAnnot,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let rendered = ty.render();
    if !is_pointer_ownership_type(&rendered) {
        diagnostics.push(
                FrontendDiagnostic::new(format!(
                    "`@ownership` の対象 `{subject}` はpointer/reference型ではありません（型: `{rendered}`）。"
                ))
                .with_code("language.attribute.invalid_arguments")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_span(span)
                .with_recoverability(Recoverability::Recoverable),
            );
    }
}

fn check_subject_duplicate(
    span: Span,
    subject: String,
    subjects: &mut HashSet<String>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    if !subjects.insert(subject.clone()) {
        diagnostics.push(
            FrontendDiagnostic::new(format!(
                "`@ownership` の対象 `{subject}` が重複しています。"
            ))
            .with_code("language.attribute.duplicate")
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_span(span)
            .with_recoverability(Recoverability::Recoverable),
        );
    }
}

fn find_parameter(attr: &Attribute) -> Option<&str> {
    attr.args.iter().find_map(|arg| {
        let (name, value) = named_attribute_argument(arg)?;
        (name.name == "parameter")
            .then(|| string_literal_value(value))
            .flatten()
    })
}

fn find_result(attr: &Attribute) -> bool {
    attr.args.iter().any(|arg| {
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
    })
}

fn report_missing_parameter(
    span: Span,
    parameter: &str,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    diagnostics.push(
        FrontendDiagnostic::new(format!(
            "`@ownership` が未知または型注釈のないparameter `{parameter}` を参照しています。"
        ))
        .with_code("language.attribute.invalid_arguments")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_span(span)
        .with_recoverability(Recoverability::Recoverable),
    );
}

fn report_missing_return(span: Span, diagnostics: &mut Vec<FrontendDiagnostic>) {
    diagnostics.push(
        FrontendDiagnostic::new("`@ownership(result: true, ...)` には明示的な戻り値型が必要です。")
            .with_code("language.attribute.invalid_arguments")
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_span(span)
            .with_recoverability(Recoverability::Recoverable),
    );
}

fn resolve_subject<'a>(
    attr: &Attribute,
    params: &HashMap<&str, Option<&'a TypeAnnot>>,
    return_type: Option<&'a TypeAnnot>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) -> Option<(String, &'a TypeAnnot)> {
    let parameter = find_parameter(attr);
    let result = find_result(attr);
    let (subject, ty) = if let Some(parameter) = parameter {
        let Some(ty) = params.get(parameter).copied().flatten() else {
            report_missing_parameter(attr.span, parameter, diagnostics);
            return None;
        };
        (format!("parameter:{parameter}"), ty)
    } else if result {
        let Some(ty) = return_type else {
            report_missing_return(attr.span, diagnostics);
            return None;
        };
        ("return".to_string(), ty)
    } else {
        return None;
    };

    Some((subject, ty))
}

fn inspect_subject(
    attr: &Attribute,
    params: &HashMap<&str, Option<&TypeAnnot>>,
    return_type: Option<&TypeAnnot>,
    subjects: &mut HashSet<String>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let Some((subject, ty)) = resolve_subject(attr, params, return_type, diagnostics) else {
        return;
    };
    // 長さ付き領域と保持型コールバックは、別名を含む型を型解決後に照合する。
    if !attr.args.iter().any(|argument| {
        named_attribute_argument(argument).is_some_and(|(name, value)| {
            name.name == "length" || (name.name == "lifetime" && string_literal_value(value)
                == Some(reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME))
        })
    }) {
        check_pointer_type(attr.span, &subject, ty, diagnostics);
    }
    check_subject_duplicate(attr.span, subject, subjects, diagnostics);
}

#[cfg(test)]
#[path = "extern_ownership_tests.rs"]
mod tests;
