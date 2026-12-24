//! Tests the extracted inference handlers through the public AST for rec, effect blocks, sets, tuples, and indexing.
use reml_frontend::parser::ast::{Expr, ExprKind, Ident, Literal, LiteralKind};
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn rec_effect_and_set_keep_types_diagnostics_and_artifacts() {
    let parsed = ParserDriver::parse("fn boundary(value: i64) { value }");
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let template = parsed.value.unwrap();
    let span = template.functions[0].body.span;
    let reference = |name: &str| {
        Expr::identifier(Ident {
            name: name.into(),
            span,
        })
    };
    let zero = ParserDriver::parse("fn zero() = 0")
        .value
        .unwrap()
        .functions[0]
        .body
        .clone();
    let tuple = || Expr {
        kind: ExprKind::Literal(Literal {
            value: LiteralKind::Tuple {
                elements: vec![reference("value"), reference("value")],
            },
        }),
        span,
    };
    let array = || Expr {
        kind: ExprKind::Literal(Literal {
            value: LiteralKind::Array {
                elements: vec![reference("value"), reference("value")],
            },
        }),
        span,
    };
    let cases = [
        (
            ExprKind::Rec {
                expr: Box::new(reference("value")),
            },
            true,
        ),
        (
            ExprKind::Rec {
                expr: Box::new(reference("unresolved")),
            },
            false,
        ),
        (
            ExprKind::EffectBlock {
                tags: Vec::new(),
                body: Box::new(reference("value")),
            },
            true,
        ),
        (
            ExprKind::Literal(Literal {
                value: LiteralKind::Set {
                    elements: vec![reference("value"), reference("value")],
                },
            }),
            true,
        ),
        (
            ExprKind::TupleAccess {
                target: Box::new(tuple()),
                index: 1,
            },
            true,
        ),
        (
            ExprKind::TupleAccess {
                target: Box::new(tuple()),
                index: 3,
            },
            false,
        ),
        (
            ExprKind::Index {
                target: Box::new(array()),
                index: Box::new(zero.clone()),
            },
            true,
        ),
        (
            ExprKind::Index {
                target: Box::new(reference("value")),
                index: Box::new(zero),
            },
            false,
        ),
    ];
    let mut actual = Vec::new();
    for (kind, accepted) in cases {
        let mut module = template.clone();
        module.functions[0].body = Expr { kind, span };
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            accepted,
            "{:?}",
            report.violations
        );
        actual.push(serde_json::json!({"functions":report.functions,
            "constraints":report.constraints, "violations":report.violations,
            "typed":report.typed_module, "mir":report.mir}));
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/typeck_expression_boundaries.json"))
            .unwrap();
    assert_eq!(actual, expected);
}
