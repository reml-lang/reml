//! 生成節の一時領域はブロックの外から参照できず、全要素の型変数を共有する。
use super::super::{
    coerce_expected_literal, infer_expr_with_expected, lower_typed_pattern, make_typed,
    unify_with_span, BuiltinType, DeclKind, Expr, ExprKind, Ident, InferState, PatternKind, Scheme,
    StdApiId, Stmt, StmtKind, Type, TypedExprDraft, TypedExprKindDraft, TypedStmtDraft,
    TypedStmtKindDraft,
};
use crate::parser::ast::{Decl, Pattern, Visibility, LIST_BUILDER, LIST_EMIT, LIST_FINISH};
use reml_mir::LIST_FINISH_SYMBOL;
use reml_contracts::stdlib::v3::{BUFFER_NEW, BUFFER_PUSH};

pub(in crate::typeck::driver) fn is_builder(stmt: &Stmt) -> bool {
    let StmtKind::Decl { decl } = &stmt.kind else {
        return false;
    };
    matches!(&decl.kind, DeclKind::Let { pattern, .. }
        if matches!(&pattern.kind, PatternKind::Var(name) if name.name == LIST_BUILDER))
}

/// 構文検査の後で作る `let name = value`。
pub(super) fn binding(name: Ident, value: Expr, span: crate::span::Span) -> Stmt {
    Stmt {
        kind: StmtKind::Decl {
            decl: Box::new(Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                kind: DeclKind::Let {
                    comptime: false,
                    pattern: Pattern {
                        kind: PatternKind::Var(name),
                        span,
                    },
                    type_annotation: None,
                    value,
                },
                span,
            }),
        },
        span,
        terminated_with_semicolon: false,
    }
}

/// ブロックの末尾に置く式。
pub(super) fn tail(expr: Expr) -> Stmt {
    Stmt {
        span: expr.span,
        kind: StmtKind::Expr {
            expr: Box::new(expr),
        },
        terminated_with_semicolon: false,
    }
}

// 生成節で作ったブロックだけ、先頭の一時領域にリスト全体の期待型を伝える。
// 空の初期値で型変数を一般化せず、後続のすべての追加で同じ型を使う。
pub(super) fn begin(
    stmt: &Stmt,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<TypedStmtDraft> {
    let StmtKind::Decl { decl } = &stmt.kind else {
        return None;
    };
    let DeclKind::Let { pattern, value, .. } = &decl.kind else {
        return None;
    };
    let PatternKind::Var(name) = &pattern.kind else {
        return None;
    };
    if name.name != LIST_BUILDER {
        return None;
    }
    let expected = super::literal::resolve_literal_expectation(expected, state);
    let element = match expected {
        Some(Type::App {
            constructor,
            arguments,
        }) if constructor.as_str() == "List" => arguments.into_iter().next(),
        _ => None,
    }
    .unwrap_or_else(|| state.var_gen.fresh_type());
    let empty = make_typed(
        value,
        TypedExprKindDraft::Array { elements: vec![] },
        Type::app("List", vec![element.clone()]),
        vec![],
    );
    let buffer = Type::app("Buffer", vec![element]);
    let init = storage(value, BUFFER_NEW, vec![empty], buffer.clone());
    state
        .env
        .insert_with_flags(LIST_BUILDER, Scheme::simple(buffer.clone()), false, false);
    Some(TypedStmtDraft {
        span: stmt.span,
        kind: TypedStmtKindDraft::Let {
            pattern: lower_typed_pattern(pattern, state.env, Some(&buffer)),
            value: Box::new(init),
        },
    })
}

pub(super) fn operation(
    expr: &Expr,
    callee: &Expr,
    args: &[Expr],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let ExprKind::Identifier(op) = &callee.kind else {
        return None;
    };
    let push = match op.name.as_str() {
        LIST_EMIT => true,
        LIST_FINISH => false,
        _ => return None,
    };
    let buffer = state
        .solver
        .substitution()
        .apply(&state.env.lookup(LIST_BUILDER)?.scheme.ty);
    let Type::App { arguments, .. } = &buffer else {
        return None;
    };
    let element = arguments.first()?.clone();
    let receiver = make_typed(
        &args[0],
        TypedExprKindDraft::Identifier {
            ident: Ident {
                name: LIST_BUILDER.into(),
                span: args[0].span,
            },
        },
        Type::reference(buffer, true),
        vec![],
    );
    if !push {
        // 取り出した直後に一時領域の寿命が終わる。公開 freeze と違い、
        // 利用者が元と結果の両方にアクセスできることはない。
        return Some(storage(
            expr,
            LIST_FINISH_SYMBOL,
            vec![receiver],
            Type::app("List", vec![element]),
        ));
    }
    let mut value = if state.context.in_json_items && super::json_literal::is_json(&element, state) {
        super::json_literal::element(&args[1], state)
    } else {
        infer_expr_with_expected(&args[1], Some(&element), state)
    };
    coerce_expected_literal(&mut value, &element, state);
    if !value.ty.is_never() {
        unify_with_span(
            state.env,
            state.solver,
            element,
            value.ty.clone(),
            args[1].span,
            state.violations,
        );
    }
    Some(storage(
        expr,
        BUFFER_PUSH,
        vec![receiver, value],
        Type::builtin(BuiltinType::Unit),
    ))
}

// 既存のバッファ ABI に解決し、利用者の同名の束縛やインポートに依存しない。
fn storage(expr: &Expr, name: &str, args: Vec<TypedExprDraft>, ty: Type) -> TypedExprDraft {
    let id = (name != LIST_FINISH_SYMBOL).then(|| StdApiId::from_canonical_path(name));
    let signature = Type::arrow(args.iter().map(|arg| arg.ty.clone()).collect(), ty.clone());
    let mut callee = make_typed(
        expr,
        TypedExprKindDraft::Identifier {
            ident: Ident {
                name: format!("{}{name}", crate::semantics::typed::LIST_STORAGE_PREFIX),
                span: expr.span,
            },
        },
        signature,
        vec![],
    );
    callee.std_api_id = id;
    let dicts = args
        .iter()
        .flat_map(|arg| arg.dict_ref_ids.iter().copied())
        .collect();
    let mut result = make_typed(
        expr,
        TypedExprKindDraft::Call {
            callee: Box::new(callee),
            args,
            qualified: None,
            extern_binding: None,
            resolved_function: None,
            invoked_latent_effects: vec![],
            invocation_types: vec![],
            evaluation_order: vec![],
            is_constructor: false,
        },
        ty,
        dicts,
    );
    result.std_api_id = id;
    result
}
