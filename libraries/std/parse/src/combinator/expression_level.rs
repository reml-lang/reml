//! Builds an operator level from commit rules, candidates, and associativity using borrowed parser types.
use super::{
    apply_prefix_postfix, apply_ternary, chainl1, chainr1, choice, choice_ops, cut_here,
    empty_span, infix_nonassoc, BinaryOp, ExprCommit, ExprOpLevel, Input, ParseError, ParseState,
    Parser, Reply, TernaryOp,
};

#[inline(always)]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    level: &ExprOpLevel<T>,
    commit: ExprCommit,
) -> Parser<T> {
    build_with(term, level, commit, false)
}

pub(super) fn build_typed<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    level: &ExprOpLevel<T>,
    commit: ExprCommit,
) -> Parser<T> {
    build_with(term, level, commit, true)
}

fn build_with<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    level: &ExprOpLevel<T>,
    commit: ExprCommit,
    typed: bool,
) -> Parser<T> {
    let mut prefix = level.prefix.clone();
    let mut postfix = level.postfix.clone();
    let mut infixl = level.infixl.clone();
    let mut infixr = level.infixr.clone();
    let mut infixn = level.infixn.clone();
    if commit == ExprCommit::CommitOperators {
        prefix = commit_ops(prefix);
        postfix = commit_ops(postfix);
        infixl = commit_ops(infixl);
        infixr = commit_ops(infixr);
        infixn = commit_ops(infixn);
    }

    let prefix_choice = choice_ops(&prefix);
    let postfix_choice = choice_ops(&postfix);
    let infixl_choice = choice_ops(&infixl);
    let infixr_choice = choice_ops(&infixr);
    let infixn_choice = choice_ops(&infixn);
    let legacy_ternary = if typed {
        None
    } else {
        ternary_choice(&level.ternary)
    };
    let term = apply_prefix_postfix(term, prefix_choice, postfix_choice);

    if typed {
        let term = super::expression_ternary::build_typed(term, &level.ternary, commit);
        return super::expression_infix::build(term, infixl_choice, infixr_choice, infixn_choice);
    }
    let term = if let Some(ternary) = legacy_ternary {
        apply_ternary(term, ternary)
    } else {
        term
    };

    associate(term, infixl_choice, infixr_choice, infixn_choice)
}

#[inline(always)]
fn commit_ops<V: Clone + Send + Sync + 'static>(ops: Vec<Parser<V>>) -> Vec<Parser<V>> {
    ops.into_iter()
        .map(|p| p.then(cut_here()).map(|(f, _)| f))
        .collect()
}

#[inline(always)]
fn ternary_choice<T: Clone + Send + Sync + 'static>(
    ops: &[TernaryOp<T>],
) -> Option<Parser<TernaryOp<T>>> {
    if ops.is_empty() {
        None
    } else {
        // Ternary operators at the same level have equal precedence. Use the first that matches.
        let ops = ops.to_vec();
        let parser = Parser::new(move |state| candidate(&ops, state));
        Some(parser)
    }
}

#[inline(always)]
fn candidate<T: Clone + Send + Sync + 'static>(
    ops: &[TernaryOp<T>],
    state: &mut ParseState,
) -> Reply<TernaryOp<T>> {
    for op in ops.iter() {
        let op_parser = Parser::new({
            let op = op.clone();
            move |state| accepted(&op, state.input())
        });
        match op_parser.parse(state) {
            ok @ Reply::Ok { .. } => return ok,
            Reply::Err { .. } => continue,
        }
    }
    Reply::Err {
        error: ParseError::new("ternary operator not matched", state.input().position()),
        consumed: false,
        committed: false,
    }
}

#[inline(always)]
fn accepted<T: Clone + Send + Sync + 'static>(
    op: &TernaryOp<T>,
    input: &Input,
) -> Reply<TernaryOp<T>> {
    Reply::Ok {
        value: op.clone(),
        span: empty_span(input),
        consumed: false,
        committed: false,
        rest: input.clone(),
    }
}

#[inline(always)]
fn associate<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    infixl_choice: Option<Parser<BinaryOp<T>>>,
    infixr_choice: Option<Parser<BinaryOp<T>>>,
    infixn_choice: Option<Parser<BinaryOp<T>>>,
) -> Parser<T> {
    if let Some(op) = infixl_choice {
        chainl1(term, op)
    } else if let Some(op) = infixr_choice {
        chainr1(term, op)
    } else if let Some(op) = infixn_choice {
        infix_nonassoc(term, op)
    } else {
        term
    }
}

#[inline(always)]
pub(super) fn choose<T: Clone + Send + Sync + 'static>(ops: &[Parser<T>]) -> Option<Parser<T>> {
    match ops.len() {
        0 => None,
        1 => Some(ops[0].clone()),
        _ => Some(choice(ops.to_vec())),
    }
}

#[cfg(test)]
mod tests;
