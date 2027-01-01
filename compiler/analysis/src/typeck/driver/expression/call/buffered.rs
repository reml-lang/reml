//! Adds typed Reader and Writer callbacks to the calls that read or write a stream.
use super::super::super::{
    infer_lambda_with_expected_signature, typed, BuiltinType, ExpectedLambdaSignature, Expr,
    ExprKind, Ident, InferState, ModulePath, Param, Pattern, PatternKind, Span, StdApiId, Type,
    TypedExprDraft, TypedExprKindDraft,
};
const BUFFERED: StdApiId = StdApiId::from_canonical_path("std.io.buffered");

/// 内部コールバックを渡す操作、公開引数の個数、選ばれた実装のメソッド。
const CALLBACKS: [(StdApiId, usize, Method); 9] = {
    const fn id(path: &str) -> StdApiId {
        StdApiId::from_canonical_path(path)
    }
    [
        (BUFFERED, 2, Method::Read),
        (id("std.io.stream.read"), 2, Method::Read),
        (id("std.io.stream.read_exact"), 2, Method::ReadExact),
        (id("std.io.stream.write"), 2, Method::Write),
        (id("std.io.stream.write_all"), 2, Method::Write),
        (id("std.io.stream.flush"), 1, Method::Flush),
        (id("std.io.csv.write_record"), 3, Method::Write),
        (id("std.io.json.read"), 2, Method::Read),
        (id("std.io.json.write"), 3, Method::Write),
    ]
};

enum Method {
    Read,
    ReadExact,
    Write,
    Flush,
}

impl Method {
    /// トレイトの名前、メソッドの名前、2番目の引数、成功値の型。
    fn signature(&self) -> (&'static str, &'static str, Option<Type>, BuiltinType) {
        let builtin = |ty| Some(Type::builtin(ty));
        let buffer = || {
            Type::reference(
                Type::app("Buffer", vec![Type::builtin(BuiltinType::UInt8)]),
                true,
            )
        };
        match self {
            Self::Read => ("Reader", "read", Some(buffer()), BuiltinType::Int),
            Self::ReadExact => (
                "Reader",
                "read_exact",
                builtin(BuiltinType::Int),
                BuiltinType::Bytes,
            ),
            Self::Write => (
                "Writer",
                "write",
                builtin(BuiltinType::Bytes),
                BuiltinType::Int,
            ),
            Self::Flush => ("Writer", "flush", None, BuiltinType::Unit),
        }
    }
}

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
    let method = CALLBACKS.iter().find_map(|(path, arity, method)| {
        (callee_result.std_api_id == Some(*path) && typed_args.len() == *arity).then_some(method)
    });
    // Pass the resource as an argument so it is evaluated exactly once.
    if let Some(method) = method {
        let buffered = callee_result.std_api_id == Some(BUFFERED);
        let (owner, method, argument, result_value) = method.signature();
        let span = expr.span();
        let ident = |name: &str| Ident {
            name: name.into(),
            span,
        };
        // 仮引数は長さ0の位置に置く。呼び先と同じ位置だと、モジュールをつなぐときに
        // 呼び先まで仮引数とみなされ、実装の名前が直されない。
        let local = |name: &str| Ident {
            name: name.into(),
            span: Span::new(span.start, span.start),
        };
        let names = ["__io_resource", "__io_argument"];
        let names = &names[..1 + usize::from(argument.is_some())];
        let params = names
            .iter()
            .map(|&name| Param {
                external_label: None,
                pattern: Pattern {
                    kind: PatternKind::Var(local(name)),
                    span: local(name).span,
                },
                type_annotation: None,
                default: None,
                span,
            })
            .collect::<Vec<_>>();
        let body = Expr::call(
            Expr {
                kind: ExprKind::ModulePath(ModulePath::Root {
                    segments: ["std", "io", owner, method]
                        .into_iter()
                        .map(ident)
                        .collect(),
                }),
                span,
            },
            names
                .iter()
                .map(|name| Expr::identifier(local(name)))
                .collect(),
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
        let resource = state.solver.substitution().apply(&typed_args[0].ty);
        let parameters = std::iter::once(resource)
            .chain(argument)
            .collect::<Vec<_>>();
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
