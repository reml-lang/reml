//! 直和型の所有値と、その格納位置への書き込み借用を区別する。

use super::{immutable, InferState, Type, TypeDeclKind, TypeEnv};

pub(super) fn is_sum(ty: &Type, env: &TypeEnv) -> bool {
    let Type::App { constructor, .. } = ty else {
        return false;
    };
    env.lookup_type_decl(constructor)
        .is_some_and(|decl| decl.kind == TypeDeclKind::Sum && decl.body_span.is_some())
}

pub(super) fn writable_sum<'a>(ty: &'a Type, env: &TypeEnv) -> Option<&'a Type> {
    let Type::Ref {
        target,
        mutable: true,
    } = ty
    else {
        return None;
    };
    is_sum(target, env).then_some(target)
}

pub(super) fn can_borrow(ty: &Type, state: &InferState<'_, '_>) -> bool {
    let proof = immutable::requirement_proof(
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
    );
    proof(&immutable::identity(), ty) == Some(true)
        && proof(&immutable::shareable_identity(), ty) == Some(true)
}
