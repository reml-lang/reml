//! 複素数と実数の混合演算を成分ごとの演算へ落とす。

use super::super::operand_bindings::{bind_operand, with_operand_bindings};
use super::{
    make_typed, BinaryOp, BuiltinType, ComplexOperation, Expr, StdApiId, Type, TypedExprDraft,
    TypedExprKindDraft, COMPLEX_TYPE,
};
use crate::parser::ast::{Ident, Literal, LiteralKind};

pub(super) fn mixed(
    expr: &Expr,
    operator: &BinaryOp,
    mut left: TypedExprDraft,
    mut right: TypedExprDraft,
    complex_on_left: bool,
) -> TypedExprDraft {
    let start = expr.span.start;
    let end = expr.span.end;
    let statements = vec![
        bind_operand(&mut left, &format!("__reml_complex_left${start}${end}")),
        bind_operand(&mut right, &format!("__reml_complex_right${start}${end}")),
    ];
    let float = Type::builtin(BuiltinType::Float);
    let field = |target, name: &str| {
        make_typed(
            expr,
            TypedExprKindDraft::FieldAccess {
                target: Box::new(target),
                field: Ident {
                    name: name.into(),
                    span: expr.span,
                },
            },
            float.clone(),
            Vec::new(),
        )
    };
    let arithmetic = |op: &BinaryOp, left, right| {
        make_typed(
            expr,
            TypedExprKindDraft::Binary {
                operator: op.symbol().into(),
                left: Box::new(left),
                right: Box::new(right),
            },
            float.clone(),
            Vec::new(),
        )
    };
    let (re, im) = if complex_on_left {
        let re = arithmetic(operator, field(left.clone(), "re"), right.clone());
        let im = field(left, "im");
        let im = if matches!(operator, BinaryOp::Mul) {
            arithmetic(operator, im, right)
        } else {
            im
        };
        (re, im)
    } else {
        let re = arithmetic(operator, left.clone(), field(right.clone(), "re"));
        let im = field(right, "im");
        let im = match operator {
            BinaryOp::Mul => arithmetic(operator, left, im),
            BinaryOp::Sub => {
                // 単項マイナスと同じく、負のゼロを引き算の左辺に置く。
                let negative_zero = make_typed(
                    expr,
                    TypedExprKindDraft::Literal(Literal {
                        value: LiteralKind::Float { raw: "-0.0".into() },
                    }),
                    float.clone(),
                    Vec::new(),
                );
                arithmetic(operator, negative_zero, im)
            }
            _ => im,
        };
        (re, im)
    };
    let complex = Type::app(COMPLEX_TYPE, Vec::new());
    let path = ComplexOperation::New.path();
    let signature = Type::arrow(vec![float; 2], complex.clone());
    let mut callee = super::super::comparison::identifier(expr.span, path, signature, Vec::new());
    callee.std_api_id = Some(StdApiId::from_canonical_path(path));
    with_operand_bindings(
        super::super::comparison::invoke(callee, vec![re, im], complex),
        statements,
    )
}
