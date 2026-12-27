//! 標準の複素数の演算子を、標準関数と成分ごとの演算へ落とす。

use super::super::operand_bindings::{bind_operand, with_operand_bindings};
use super::{
    apply_substitution_fully, expand_type_aliases, make_typed, unify_with_span, BinaryOp,
    BuiltinType, Expr, InferState, StdApiId, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};
use crate::parser::ast::{Ident, Literal, LiteralKind};
use reml_contracts::float_math::complex::{
    Operation as ComplexOperation, TYPE_NAME as COMPLEX_TYPE,
};

/// 複素数どうし、または複素数と `float` の算術を選ぶ。ほかの演算では `None` を返す。
pub(super) fn resolve(
    expr: &Expr,
    operator: &BinaryOp,
    operands: &mut [TypedExprDraft; 2],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let operation = match operator {
        BinaryOp::Add => Some(ComplexOperation::Add),
        BinaryOp::Sub => Some(ComplexOperation::Sub),
        BinaryOp::Mul => Some(ComplexOperation::Mul),
        BinaryOp::Div | BinaryOp::Mod => None,
        _ => return None,
    };
    let complex = Type::app(COMPLEX_TYPE, Vec::new());
    let float = Type::builtin(BuiltinType::Float);
    let types = [&operands[0], &operands[1]]
        .map(|operand| apply_substitution_fully(state.solver.substitution(), &operand.ty));
    if !types.iter().any(|ty| matches!(ty, Type::App { .. })) {
        return None;
    }
    let types = types.map(|ty| expand_type_aliases(&ty, state.env, state.violations));
    let is_complex = [types[0] == complex, types[1] == complex];
    let undecided = |ty: &Type| matches!(ty, Type::Var(_));
    let mixed_side = match is_complex {
        [true, false] if types[1] == float => Some(true),
        [false, true] if types[0] == float => Some(false),
        [true, true] => None,
        // 型が決まっていない側は、複素数どうしの演算として扱う。
        [true, false] if undecided(&types[1]) => None,
        [false, true] if undecided(&types[0]) => None,
        _ => return None,
    };
    let Some(operation) = operation else {
        let mut violation = TypecheckViolation::type_mismatch(
            expr.span,
            float,
            complex,
            matches!(operator, BinaryOp::Div).then(|| {
                "複素数の除算には `std.math.complex.checked_div` を使ってください。".into()
            }),
        );
        violation.message = format!(
            "演算子 `{}` は `Complex` に適用できません。",
            operator.symbol()
        );
        state.violations.push(violation);
        return Some(super::overload::failed(expr.span, operands));
    };
    if let Some(complex_on_left) = mixed_side {
        let [left, right] = operands.clone();
        return Some(mixed(expr, operator, left, right, complex_on_left));
    }
    for operand in operands.iter() {
        unify_with_span(
            state.env,
            state.solver,
            complex.clone(),
            operand.ty.clone(),
            operand.span,
            state.violations,
        );
    }
    let path = operation.path();
    let signature = Type::arrow(vec![complex.clone(); 2], complex.clone());
    let mut callee = super::super::comparison::identifier(expr.span, path, signature, Vec::new());
    callee.std_api_id = Some(StdApiId::from_canonical_path(path));
    Some(super::super::comparison::invoke(
        callee,
        operands.to_vec(),
        complex,
    ))
}

fn mixed(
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
