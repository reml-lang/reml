//! Validates format templates and infers argument types.
use super::super::super::{
    format_spec_accepts_type, format_spec_supported, infer_expr_with_state, make_typed, read_borrowed_string,
    scan_format_placeholders, typed, BuiltinType, Expr, ExprKind, Ident, InferState, Literal,
    LiteralKind, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(super) fn infer_print(
    expr: &Expr,
    args: &[Expr],
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let span = expr.span;
    let callee = |name: &str| {
        Expr::identifier(Ident {
            name: name.into(),
            span,
        })
    };
    let formatted = Expr::call(callee("std.text.format"), args.to_vec(), span);
    let print = Expr::call(callee("std.io.print"), vec![formatted], span);
    super::infer_call(&print, false, None, None, None, None, state)
}
pub(super) fn infer(expr: &Expr, args: &[Expr], state: &mut InferState<'_, '_>) -> TypedExprDraft {
    if args.is_empty() {
        state
            .violations
            .push(TypecheckViolation::format_literal_required(expr.span));
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            Type::builtin(BuiltinType::Unknown),
            Vec::new(),
        );
    }
    let template = match &args[0].kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => value.clone(),
        _ => {
            state
                .violations
                .push(TypecheckViolation::format_literal_required(args[0].span()));
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                Vec::new(),
            );
        }
    };
    let placeholders = match scan_format_placeholders(template.as_str()) {
        Ok(placeholders) => placeholders,
        Err((raw, spec)) => {
            if let Some(spec) = spec {
                state
                    .violations
                    .push(TypecheckViolation::format_unsupported_specifier(
                        args[0].span(),
                        spec.as_str(),
                    ));
            } else {
                state
                    .violations
                    .push(TypecheckViolation::format_invalid_placeholder(
                        args[0].span(),
                        raw.as_str(),
                    ));
            }
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                Vec::new(),
            );
        }
    };
    if placeholders.len() != args.len().saturating_sub(1) {
        state
            .violations
            .push(TypecheckViolation::format_argument_count_mismatch(
                expr.span,
                placeholders.len(),
                args.len().saturating_sub(1),
            ));
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            Type::builtin(BuiltinType::Unknown),
            Vec::new(),
        );
    }
    let mut typed_args = Vec::new();
    let mut dicts = Vec::new();
    let mut typed_placeholders = Vec::new();
    for (index, (placeholder, arg)) in placeholders.iter().zip(args.iter().skip(1)).enumerate() {
        if let Some(spec) = &placeholder.spec {
            if !format_spec_supported(spec.as_str()) {
                state
                    .violations
                    .push(TypecheckViolation::format_unsupported_specifier(
                        arg.span(),
                        spec.as_str(),
                    ));
            }
        }
        let mut typed_arg = infer_expr_with_state(arg, state);
        read_borrowed_string(&mut typed_arg, state.solver);
        let resolved_ty = state.solver.substitution().apply(&typed_arg.ty);
        if !format_spec_accepts_type(placeholder.spec.as_deref(), &resolved_ty) {
            state
                .violations
                .push(TypecheckViolation::format_type_mismatch(
                    arg.span(),
                    placeholder.spec.as_deref().unwrap_or(""),
                    &resolved_ty,
                ));
        }
        dicts.extend(typed_arg.dict_ref_ids.clone());
        typed_args.push(typed_arg);
        typed_placeholders.push(typed::TypedFormatPlaceholder {
            index,
            raw: placeholder.raw.clone(),
            spec: placeholder.spec.clone(),
        });
    }
    make_typed(
        expr,
        TypedExprKindDraft::FormatCall {
            template,
            placeholders: typed_placeholders,
            args: typed_args,
        },
        Type::builtin(BuiltinType::Str),
        dicts,
    )
}
