use super::*;
use crate::parser::ast::{EffectDecl, Ident, OperationDecl, TypeAnnot, TypeKind};
mod original {
    use super::*;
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
                let mut diagnostic = FrontendDiagnostic::new("効果操作には型注釈が必要です。")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_code("effects.operation.missing_signature")
                    .with_recoverability(Recoverability::Recoverable)
                    .with_span(op.span);
                diagnostic.add_note(DiagnosticNote::new(
                    "effects.operation.signature_hint",
                    "例: `operation log : Text -> Unit` のように型注釈を追加してください。",
                ));
                diagnostics.push(diagnostic);
            }
        }
    }
}
fn id(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn operation(annotated: bool, offset: u32) -> OperationDecl {
    let span = Span::new(offset, offset + 1);
    OperationDecl {
        attrs: Vec::new(),
        name: id("op", span),
        span,
        signature: annotated.then(|| TypeAnnot {
            kind: TypeKind::Ident {
                name: id("Int", span),
            },
            span,
            annotation_kind: None,
        }),
    }
}
#[test]
fn annotation_matrix_keeps_all_diagnostic_fields_notes_and_order() {
    for flags in 0..16 {
        let span = Span::new(100, 101);
        let effects = (0..2)
            .map(|group| EffectDecl {
                attrs: Vec::new(),
                name: id("E", span),
                span,
                tag: None,
                operations: (0..2)
                    .map(|i| operation(flags & (1 << (group * 2 + i)) != 0, (group * 2 + i) * 10))
                    .collect(),
            })
            .collect();
        let module = Module {
            inserted_delimiters: Vec::new(),
            cfg_exclusions: Vec::new(),
            header: None,
            uses: Vec::new(),
            effects,
            functions: Vec::new(),
            active_patterns: Vec::new(),
            decls: Vec::new(),
            exprs: Vec::new(),
        };
        let ast = serde_json::to_value(&module).unwrap();
        let sentinel = FrontendDiagnostic::new("既存欠損診断")
            .with_code("effects.operation.missing_signature");
        let mut before = vec![sentinel.clone()];
        let mut after = vec![sentinel];
        original::collect_effect_operation_diagnostics(&module, &mut before);
        collect_effect_operation_diagnostics(&module, &mut after);
        assert_eq!(format!("{before:?}"), format!("{after:?}"));
        assert_eq!(ast, serde_json::to_value(&module).unwrap());
        let expected = (0..4)
            .filter(|i| flags & (1 << i) == 0)
            .map(|i| i * 10)
            .collect::<Vec<_>>();
        assert_eq!(
            after[1..]
                .iter()
                .map(|d| d.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            expected,
            "既存同codeはoperation検査を抑制しない"
        );
    }
}
