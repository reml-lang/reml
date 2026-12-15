//! Builds non-associative operators, including their operands, application, and rejection of another operator.
use super::{ok, BinaryOp, Parser};

#[inline(always)]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<BinaryOp<T>>,
) -> Parser<T> {
    term.clone().and_then(move |lhs| operand(lhs, &op, &term))
}

#[inline(always)]
fn operand<T: Clone + Send + Sync + 'static>(
    lhs: T,
    op: &Parser<BinaryOp<T>>,
    term: &Parser<T>,
) -> Parser<T> {
    let lhs_for_ok = lhs.clone();
    let op = op.clone();
    let trailing_op = op.clone();
    let term = term.clone();
    op.and_then(move |f| binary(f, &term, &lhs))
        .and_then(move |value| guard(value, &trailing_op))
        .or(ok(lhs_for_ok))
}

#[inline(always)]
fn binary<T: Clone + Send + Sync + 'static>(
    f: BinaryOp<T>,
    term: &Parser<T>,
    lhs: &T,
) -> Parser<T> {
    let term = term.clone();
    let lhs_for_map = lhs.clone();
    term.map(move |rhs| apply(&f, &lhs_for_map, rhs))
}

#[inline(always)]
fn apply<T: Clone + Send + Sync + 'static>(f: &BinaryOp<T>, lhs_for_map: &T, rhs: T) -> T {
    (**f)(lhs_for_map.clone(), rhs)
}

#[inline(always)]
fn guard<T: Clone + Send + Sync + 'static>(
    value: T,
    trailing_op: &Parser<BinaryOp<T>>,
) -> Parser<T> {
    let value = value.clone();
    trailing_op
        .clone()
        .not_followed_by()
        .map(move |_| value.clone())
}

#[cfg(test)]
mod tests;
