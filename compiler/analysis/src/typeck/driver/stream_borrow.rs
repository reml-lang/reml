//! `&write File` や `&write R` の仮引数で、読み書きする資源を呼び出しの間だけ借りる。
//!
//! 借用と所有値は実行時に同じ表現なので、型だけを切り替える。借りた資源を消費しないことは
//! `cursor_ownership` が調べる。

use super::{
    algebraic_place, cursor_ownership, validate_call_trait_obligations, ConstraintSolver,
    FunctionContext, StdApiId, TraitObligation, Type, TypeEnv, TypedExprDraft,
};

const STREAM_TRAITS: [&str; 2] = ["std.io.Reader", "std.io.Writer"];

/// `Reader` と `Writer` のメソッドか。受け手を借りるだけで、呼び出しの後も続けて使える。
pub(super) fn is_method(name: &str) -> bool {
    matches!(
        name,
        "read" | "read_exact" | "read_into" | "read_up_to" | "write" | "write_all" | "flush"
    )
}

/// 標準の関数が、`index` 番目の引数の資源を借りるだけか。
pub(super) fn std_argument(id: Option<StdApiId>, binary_io: bool, index: usize) -> bool {
    let is = |path| id == Some(StdApiId::from_canonical_path(path));
    match index {
        0 => {
            binary_io
                || super::io_borrows_first_argument(id)
                || is("std.io.stream.copy")
                || is("std.io.sync_all")
                || is("std.io.sync_data")
                || is("std.io.decode_stream")
                || is("std.io.encode_stream")
        }
        1 => is("std.io.stream.copy"),
        _ => false,
    }
}

/// `File` か、`Reader` か `Writer` を実装した型か。型引数は宣言した制約で調べる。
fn is_stream(
    ty: &Type,
    env: &TypeEnv,
    context: FunctionContext<'_>,
    solver: &ConstraintSolver,
) -> bool {
    if matches!(ty, Type::Ref { .. }) || algebraic_place::is_sum(ty, env) {
        return false;
    }
    if cursor_ownership::is_file_owner(&ty.label(), &|name| env.lookup_type_decl(name)) {
        return true;
    }
    STREAM_TRAITS.iter().any(|name| {
        let Some(identity) = env.trait_identity(name) else {
            return false;
        };
        if matches!(ty, Type::Var(_)) {
            return context.where_trait_obligations.iter().any(|bound| {
                bound.trait_identity == *identity
                    && solver.substitution().apply(&bound.target_ty) == *ty
            });
        }
        let obligation = TraitObligation {
            trait_identity: identity.clone(),
            target_ty: ty.clone(),
            arguments: Vec::new(),
            associated_types: Default::default(),
            span: Default::default(),
        };
        let mut rejected = Vec::new();
        let proofs = validate_call_trait_obligations(
            &[obligation],
            solver.substitution(),
            env,
            context,
            Default::default(),
            &mut rejected,
        );
        rejected.is_empty() && !proofs.is_empty()
    })
}

/// 借りた資源を、借りるだけの操作へ渡せる型にする。
pub(super) fn read(
    value: &mut TypedExprDraft,
    env: &TypeEnv,
    context: FunctionContext<'_>,
    solver: &ConstraintSolver,
) {
    let ty = solver.substitution().apply(&value.ty);
    if let Type::Ref {
        target,
        mutable: true,
    } = ty
    {
        if is_stream(&target, env, context, solver) {
            value.ty = *target;
        }
    }
}

/// 所有する資源を `&write T` の仮引数へ渡すとき、引数の型と合わせる借用先。
pub(super) fn parameter_target<'a>(
    actual: &Type,
    expected: &'a Type,
    obligations: &[TraitObligation],
    env: &TypeEnv,
    context: FunctionContext<'_>,
    solver: &ConstraintSolver,
) -> Option<&'a Type> {
    let Type::Ref {
        target,
        mutable: true,
    } = expected
    else {
        return None;
    };
    let actual = solver.substitution().apply(actual);
    if matches!(actual, Type::Ref { .. }) {
        return None;
    }
    let accepts = match target.as_ref() {
        Type::Var(_) => obligations.iter().any(|bound| {
            solver.substitution().apply(&bound.target_ty) == **target
                && STREAM_TRAITS
                    .iter()
                    .any(|name| env.trait_identity(name) == Some(&bound.trait_identity))
        }),
        target => is_stream(target, env, context, solver),
    };
    accepts.then_some(target)
}
