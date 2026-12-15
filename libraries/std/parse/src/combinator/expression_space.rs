//! Applies whitespace parsers to operator levels independently of parse state, registries, and grammar construction.
use super::{ExprOpLevel, Parser, TernaryOp};

#[inline(always)]
pub(super) fn decorate<T: Clone + Send + Sync + 'static>(
    level: &ExprOpLevel<T>,
    space: &Option<Parser<()>>,
) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: parsers(&level.prefix, space),
        postfix: parsers(&level.postfix, space),
        infixl: parsers(&level.infixl, space),
        infixr: parsers(&level.infixr, space),
        infixn: parsers(&level.infixn, space),
        ternary: ternaries(&level.ternary, space),
    }
}

/// Unary and binary operators use the same implementation. Keep per-field space cloning and dropping within the shared scope.
#[inline(always)]
fn parsers<V: Clone + Send + Sync + 'static>(
    ops: &[Parser<V>],
    space: &Option<Parser<()>>,
) -> Vec<Parser<V>> {
    if let Some(sp) = space.clone() {
        ops.iter()
            .cloned()
            .map(|p| p.with_space(sp.clone()))
            .collect::<Vec<_>>()
    } else {
        ops.to_vec()
    }
}

#[inline(always)]
fn ternaries<T: Clone + Send + Sync + 'static>(
    ops: &[TernaryOp<T>],
    space: &Option<Parser<()>>,
) -> Vec<TernaryOp<T>> {
    if let Some(sp) = space.clone() {
        ops.iter()
            .map(|op| TernaryOp {
                head: op.head.clone().with_space(sp.clone()),
                mid: op.mid.clone().with_space(sp.clone()),
                build: op.build.clone(),
            })
            .collect::<Vec<_>>()
    } else {
        ops.to_vec()
    }
}

#[cfg(test)]
mod tests;
