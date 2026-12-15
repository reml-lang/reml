//! Exercises the existing Unknown fallback cases through the public AST.
use reml_frontend::parser::ast::{Expr, ExprKind, FixityKind, Ident, TypeAnnot, TypeKind};
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::typed::TypedExprKind;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn existing_fallback_variants_keep_unknown_without_inferencing_their_children() {
    let parsed = ParserDriver::parse("fn fallback() { 0 }");
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let template = parsed.value.unwrap();
    let span = template.functions[0].body.span;
    let ident = |name: &str| Ident {
        name: name.into(),
        span,
    };
    let annotation = |name: &str| TypeAnnot {
        kind: TypeKind::Ident { name: ident(name) },
        annotation_kind: None,
        span,
    };
    let kinds = [
        ExprKind::FixityLiteral(FixityKind::Prefix),
        ExprKind::WitnessSelection {
            trait_ref: Box::new(annotation("UnresolvedTrait")),
            self_type: Box::new(annotation("Int64")),
            item: ident("unresolved_item"),
        },
        ExprKind::Defer {
            body: Box::new(Expr::identifier(ident("unvisited_child"))),
        },
    ];
    for kind in kinds {
        let mut module = template.clone();
        module.functions[0].body = Expr { kind, span };
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.functions[0].typed_exprs, 1);
        assert!(matches!(
            report.typed_module.functions[0].body.kind,
            TypedExprKind::Unknown
        ));
    }
}
