//! Adds typed Reader callbacks to the buffered and stream-read calls.
use super::super::super::{
    infer_lambda_with_expected_signature, typed, BuiltinType, ExpectedLambdaSignature, Expr,
    ExprKind, Ident, InferState, ModulePath, Param, Pattern, PatternKind, StdApiId, Type,
    TypedExprDraft, TypedExprKindDraft,
};
// Keep boxing TypedExprDraft to limit the size of recursive stack frames.
#[allow(clippy::vec_box)]
pub(super) fn rewrite(
    expr: &Expr,
    callee_result: &mut TypedExprDraft,
    typed_args: &mut Vec<Box<TypedExprDraft>>,
    qualified_call: &mut Option<typed::QualifiedCall>,
    dict_ids: &mut Vec<typed::DictRefId>,
    result_type: &Type,
    state: &mut InferState<'_, '_>,
) {
    let buffered =
        callee_result.std_api_id == Some(StdApiId::from_canonical_path("std.io.buffered"));
    let read =
        callee_result.std_api_id == Some(StdApiId::from_canonical_path("std.io.stream.read"));
    let read_exact =
        callee_result.std_api_id == Some(StdApiId::from_canonical_path("std.io.stream.read_exact"));
    // Pass the reader as a receiver argument so it is evaluated exactly once.
    if (buffered || read || read_exact) && typed_args.len() == 2 {
        let (method, argument_name, argument, result_value) = if buffered || read {
            (
                "read",
                "__io_buffer",
                Type::reference(
                    Type::app("Buffer", vec![Type::builtin(BuiltinType::UInt8)]),
                    true,
                ),
                BuiltinType::Int,
            )
        } else {
            (
                "read_exact",
                "__io_size",
                Type::builtin(BuiltinType::Int),
                BuiltinType::Bytes,
            )
        };
        let span = expr.span();
        let ident = |name: &str| Ident {
            name: name.into(),
            span,
        };
        let params = ["__io_reader", argument_name]
            .into_iter()
            .map(|name| Param {
                external_label: None,
                pattern: Pattern {
                    kind: PatternKind::Var(ident(name)),
                    span,
                },
                type_annotation: None,
                default: None,
                span,
            })
            .collect::<Vec<_>>();
        let body = Expr::call(
            Expr {
                kind: ExprKind::ModulePath(ModulePath::Root {
                    segments: ["std", "io", "Reader", method]
                        .into_iter()
                        .map(ident)
                        .collect(),
                }),
                span,
            },
            vec![
                Expr::identifier(ident("__io_reader")),
                Expr::identifier(ident(argument_name)),
            ],
            span,
        );
        let lambda = Expr {
            kind: ExprKind::Lambda {
                params: params.clone(),
                ret_type: None,
                body: Box::new(body.clone()),
                arrow: false,
            },
            span,
        };
        let parameters = [
            state.solver.substitution().apply(&typed_args[0].ty),
            argument,
        ];
        let result = Type::app(
            "Result",
            vec![Type::builtin(result_value), Type::app("IoError", vec![])],
        );
        let callback = infer_lambda_with_expected_signature(
            &lambda,
            &params,
            None,
            &body,
            state,
            ExpectedLambdaSignature {
                params: &parameters,
                result: &result,
            },
        );
        dict_ids.extend(callback.dict_ref_ids.iter().copied());
        typed_args.push(Box::new(callback));
        if buffered {
            callee_result.kind = TypedExprKindDraft::Identifier {
                ident: ident("reml_std_io_buffered_with_reader_v2"),
            };
            callee_result.ty = Type::arrow(
                typed_args.iter().map(|arg| arg.ty.clone()).collect(),
                state.solver.substitution().apply(result_type),
            );
            callee_result.std_api_id = None;
            callee_result.runtime_call_id = None;
            *qualified_call = None;
        }
    }
}
