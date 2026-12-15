//! Pins the original attribute extraction precedence and stage string conversion while preserving the public attribute acceptance rules.
use super::{dsl_stage_text, extract_dsl_export_attr};
use crate::parser::ast::{Attribute, Expr, ExprKind, Ident, Literal, LiteralKind};
use crate::Span;
fn ident(name: &str) -> Ident {
    Ident {
        name: name.into(),
        span: Span::default(),
    }
}
fn argument(name: &str, value: Expr) -> Expr {
    Expr {
        kind: ExprKind::Assign {
            target: Box::new(Expr {
                kind: ExprKind::Identifier(ident(name)),
                span: Span::default(),
            }),
            value: Box::new(value),
        },
        span: Span::default(),
    }
}
fn list(values: &[&str]) -> Expr {
    Expr::literal(
        Literal {
            value: LiteralKind::Array {
                elements: values
                    .iter()
                    .map(|v| Expr::string(*v, Span::default()))
                    .collect(),
            },
        },
        Span::default(),
    )
}
#[test]
fn first_named_argument_and_capability_fallback_keep_existing_precedence() {
    let mut attr = Attribute {
        name: ident("dsl_export"),
        args: vec![
            argument("name", Expr::string("First", Span::default())),
            argument("name", Expr::string("Second", Span::default())),
            argument("requires_capabilities", list(&[])),
            argument("capabilities", list(&["z", "a", "z"])),
        ],
        span: Span::default(),
    };
    let result = extract_dsl_export_attr(&[attr.clone()]).unwrap();
    assert_eq!(result.name.as_deref(), Some("First"));
    assert_eq!(result.requires_capabilities, ["a", "z"]);
    attr.args[2] = argument("requires_capabilities", list(&["primary"]));
    assert_eq!(
        extract_dsl_export_attr(&[attr])
            .unwrap()
            .requires_capabilities,
        ["primary"]
    );
}
#[test]
fn stage_leaf_and_field_access_keep_last_component_and_case() {
    let target = Expr::string("Stage::BETA", Span::default());
    assert_eq!(dsl_stage_text(&target).as_deref(), Some("beta"));
    let field = Expr {
        kind: ExprKind::FieldAccess {
            target: Box::new(target),
            field: ident("STABLE"),
            static_access: false,
        },
        span: Span::default(),
    };
    assert_eq!(dsl_stage_text(&field).as_deref(), Some("stable"));
    assert_eq!(dsl_stage_text(&list(&[])), None);
}
