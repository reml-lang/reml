//! Builds local operator levels for the six fixities independently of parser state, callback execution, and grammar wiring.
use super::{BinaryOp, ExprOpLevel, FixitySymbol, Parser, TernaryOp, UnaryOp};

#[inline(always)]
pub(super) fn split<T: Clone + Send + Sync + 'static>(
    level: &ExprOpLevel<T>,
) -> Vec<(FixitySymbol, ExprOpLevel<T>)> {
    let mut parts = Vec::new();
    if !level.prefix.is_empty() {
        parts.push((FixitySymbol::Prefix, prefix(&level.prefix)));
    }
    if !level.postfix.is_empty() {
        parts.push((FixitySymbol::Postfix, postfix(&level.postfix)));
    }
    if !level.infixl.is_empty() {
        parts.push((FixitySymbol::InfixLeft, infixl(&level.infixl)));
    }
    if !level.infixr.is_empty() {
        parts.push((FixitySymbol::InfixRight, infixr(&level.infixr)));
    }
    if !level.infixn.is_empty() {
        parts.push((FixitySymbol::InfixNonassoc, infixn(&level.infixn)));
    }
    if !level.ternary.is_empty() {
        parts.push((FixitySymbol::Ternary, ternary(&level.ternary)));
    }
    parts
}

#[inline(always)]
fn prefix<T: Clone + Send + Sync + 'static>(ops: &[Parser<UnaryOp<T>>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: ops.to_vec(),
        postfix: Vec::new(),
        infixl: Vec::new(),
        infixr: Vec::new(),
        infixn: Vec::new(),
        ternary: Vec::new(),
    }
}

#[inline(always)]
fn postfix<T: Clone + Send + Sync + 'static>(ops: &[Parser<UnaryOp<T>>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: Vec::new(),
        postfix: ops.to_vec(),
        infixl: Vec::new(),
        infixr: Vec::new(),
        infixn: Vec::new(),
        ternary: Vec::new(),
    }
}

#[inline(always)]
fn infixl<T: Clone + Send + Sync + 'static>(ops: &[Parser<BinaryOp<T>>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: Vec::new(),
        postfix: Vec::new(),
        infixl: ops.to_vec(),
        infixr: Vec::new(),
        infixn: Vec::new(),
        ternary: Vec::new(),
    }
}

#[inline(always)]
fn infixr<T: Clone + Send + Sync + 'static>(ops: &[Parser<BinaryOp<T>>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: Vec::new(),
        postfix: Vec::new(),
        infixl: Vec::new(),
        infixr: ops.to_vec(),
        infixn: Vec::new(),
        ternary: Vec::new(),
    }
}

#[inline(always)]
fn infixn<T: Clone + Send + Sync + 'static>(ops: &[Parser<BinaryOp<T>>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: Vec::new(),
        postfix: Vec::new(),
        infixl: Vec::new(),
        infixr: Vec::new(),
        infixn: ops.to_vec(),
        ternary: Vec::new(),
    }
}

#[inline(always)]
fn ternary<T: Clone + Send + Sync + 'static>(ops: &[TernaryOp<T>]) -> ExprOpLevel<T> {
    ExprOpLevel {
        prefix: Vec::new(),
        postfix: Vec::new(),
        infixl: Vec::new(),
        infixr: Vec::new(),
        infixn: Vec::new(),
        ternary: ops.to_vec(),
    }
}

#[cfg(test)]
mod tests;
