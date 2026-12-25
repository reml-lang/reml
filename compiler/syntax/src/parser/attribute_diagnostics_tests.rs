use super::*;
use crate::parser::ast::Ident;
use crate::span::Span;

fn ident(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn attribute(name: &str, span: Span) -> Attribute {
    Attribute {
        name: ident(name, span),
        args: Vec::new(),
        span,
    }
}

#[test]
fn registered_contract_precedes_intrinsic_and_target_rejection_keeps_span() {
    let span = Span::new(4, 9);
    for target in [
        AttributeTarget::Function,
        AttributeTarget::ImplFunction,
        AttributeTarget::TraitItem,
        AttributeTarget::Block,
        AttributeTarget::ExternFunction,
    ] {
        let attrs = vec![attribute("intrinsic", span)];
        let mut diagnostics = Vec::new();
        validate_attrs(&attrs, target, &mut diagnostics);
        assert!(diagnostics.len() >= 2, "{target:?}: {diagnostics:?}");
        assert!(diagnostics[0]
            .code
            .as_deref()
            .unwrap()
            .starts_with("language.attribute."));
        let last = diagnostics.last().unwrap();
        assert_eq!(
            last.code.as_deref(),
            Some("native.intrinsic.invalid_syntax")
        );
        assert_eq!(last.primary_span(), Some(span));
        assert_eq!(last.recoverability, Recoverability::Recoverable);
        assert!(matches!(last.severity, Some(DiagnosticSeverity::Error)));
        let permitted = matches!(
            target,
            AttributeTarget::Function | AttributeTarget::ImplFunction | AttributeTarget::TraitItem
        );
        assert_eq!(last.message.contains("形式"), permitted);
    }
}
