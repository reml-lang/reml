//! Builds prefix and postfix operations and combines them with the operand through a fold.
use super::{ok, Parser, UnaryOp};

#[inline(always)]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    prefix: Option<Parser<UnaryOp<T>>>,
    postfix: Option<Parser<UnaryOp<T>>>,
) -> Parser<T> {
    let prefix_many = prefix.map(|p| p.many()).unwrap_or_else(|| ok(Vec::new()));
    let postfix_many = postfix.map(|p| p.many()).unwrap_or_else(|| ok(Vec::new()));
    prefix_many.and_then(move |pres| operand(pres, &postfix_many, &term))
}

#[inline(always)]
fn operand<T: Clone + Send + Sync + 'static>(
    pres: Vec<UnaryOp<T>>,
    postfix_many: &Parser<Vec<UnaryOp<T>>>,
    term: &Parser<T>,
) -> Parser<T> {
    let postfix_many = postfix_many.clone();
    let term = term.clone();
    term.and_then(move |core| postfix(core, &pres, &postfix_many))
}

#[inline(always)]
fn postfix<T: Clone + Send + Sync + 'static>(
    core: T,
    pres: &[UnaryOp<T>],
    postfix_many: &Parser<Vec<UnaryOp<T>>>,
) -> Parser<T> {
    let pres_clone = pres.to_vec();
    postfix_many
        .clone()
        .map(move |posts| apply(&pres_clone, &core, posts))
}

#[inline(always)]
fn apply<T: Clone + Send + Sync + 'static>(
    pres_clone: &[UnaryOp<T>],
    core: &T,
    posts: Vec<UnaryOp<T>>,
) -> T {
    let with_prefix = pres_clone
        .iter()
        .rev()
        .fold(core.clone(), |acc, f| (**f)(acc));
    posts.into_iter().fold(with_prefix, |acc, f| (*f)(acc))
}

#[cfg(test)]
mod tests;
