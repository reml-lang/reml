//! Reports missing effect operation type annotations. Traversal locates the omission and passes its span to the diagnostic builder.
use super::ast::Module;
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
/// Adds diagnostics for missing type annotations on effect operations.
pub(super) fn collect_effect_operation_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for effect in &module.effects {
        for op in &effect.operations {
            if op.signature.is_some() {
                continue;
            }
            diagnostics.push(missing_operation_signature(op.span));
        }
    }
}

fn missing_operation_signature(span: Span) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new("効果操作には型注釈が必要です。")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("effects.operation.missing_signature")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span);
    diagnostic.add_note(DiagnosticNote::new(
        "effects.operation.signature_hint",
        "例: `operation log : Text -> Unit` のように型注釈を追加してください。",
    ));

    diagnostic
}

#[cfg(test)]
#[path = "effect_operations_tests.rs"]
mod tests;
