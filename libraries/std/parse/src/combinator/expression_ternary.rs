//! Wires recursive ternary expressions and captures the data needed at each stage.
use super::{
    choice, cut_here, ok, ExprCommit, OnceLock, ParseError, ParseState, Parser, ParserFn, ParserId,
    Reply, TernaryBuild, TernaryOp,
};
use std::sync::{Arc, Weak};

pub(super) fn build_typed<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    definitions: &[TernaryOp<T>],
    commit: ExprCommit,
) -> Parser<T> {
    if definitions.is_empty() {
        return term;
    }
    let openings = definitions.iter().map(|definition| {
        let head = definition.head.clone();
        let definition = definition.clone();
        let opening = Parser::new(move |state| {
            let start = state.input().position();
            match head.parse(state) {
                Reply::Ok { ref rest, .. } if rest.position().byte == start.byte => Reply::Err {
                    error: ParseError::new("繰り返し本体が空成功しました", start)
                        .with_code("parse.repeat.empty_success"),
                    consumed: false,
                    committed: true,
                },
                reply => reply,
            }
        });
        let opening = if commit == ExprCommit::CommitOperators {
            opening.then(cut_here()).map(|_| ())
        } else {
            opening
        };
        opening.map(move |_| definition.clone())
    });
    let opening = choice(openings.collect());
    let recursive = Arc::new(OnceLock::<Weak<ParserFn<T>>>::new());
    let id = ParserId::fresh();
    let parser = Parser::with_id(id, {
        let recursive = Arc::clone(&recursive);
        move |state| {
            let alternative = Parser {
                id,
                f: recursive
                    .get()
                    .and_then(Weak::upgrade)
                    .expect("三項パーサーを構築済み"),
            };
            let opening = opening.clone();
            let middle = term.clone();
            term.clone()
                .and_then(move |condition| {
                    let fallback = condition.clone();
                    let middle = middle.clone();
                    let alternative = alternative.clone();
                    opening
                        .clone()
                        .and_then(move |op| {
                            let condition = condition.clone();
                            middle.clone().then(op.mid).then(alternative.clone()).map(
                                move |((middle, ()), alternative)| {
                                    (op.build)(condition.clone(), middle, alternative)
                                },
                            )
                        })
                        .or(ok(fallback))
                })
                .parse(state)
        }
    });
    let _ = recursive.set(Arc::downgrade(&parser.f));
    parser
}

#[inline(always)]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<TernaryOp<T>>,
) -> Parser<T> {
    let parser_cell: Arc<OnceLock<Parser<T>>> = Arc::new(OnceLock::new());
    let parser = Parser::new({
        let parser_cell = Arc::clone(&parser_cell);
        let term = term.clone();
        let op = op.clone();
        move |state| execute(&parser_cell, &term, &op, state)
    });
    let _ = parser_cell.set(parser.clone());
    parser
}

#[inline(always)]
fn execute<T: Clone + Send + Sync + 'static>(
    parser_cell: &Arc<OnceLock<Parser<T>>>,
    term: &Parser<T>,
    op: &Parser<TernaryOp<T>>,
    state: &mut ParseState,
) -> Reply<T> {
    let branch_parser = parser_cell
        .get()
        .expect("ternary parser not initialized")
        .clone();
    term.clone()
        .and_then({
            let op = op.clone();
            let term_for_then = term.clone();
            let branch_parser = branch_parser.clone();
            move |cond| select(cond, &op, &branch_parser, &term_for_then)
        })
        .parse(state)
}

#[inline(always)]
fn select<T: Clone + Send + Sync + 'static>(
    cond: T,
    op: &Parser<TernaryOp<T>>,
    branch_parser: &Parser<T>,
    term_for_then: &Parser<T>,
) -> Parser<T> {
    let cond_for_ok = cond.clone();
    let cond_shared = Arc::new(cond.clone());
    let op_parser = op.clone();
    let branch_for_op = branch_parser.clone();
    let term_for_then = term_for_then.clone();
    op_parser
        .and_then(move |op| branches(op, &term_for_then, &branch_for_op, &cond_shared))
        .or(ok(cond_for_ok))
}

#[inline(always)]
fn branches<T: Clone + Send + Sync + 'static>(
    op: TernaryOp<T>,
    term_for_then: &Parser<T>,
    branch_for_op: &Parser<T>,
    cond_shared: &Arc<T>,
) -> Parser<T> {
    let t_branch = term_for_then.clone();
    let f_branch = branch_for_op.clone();
    op.head
        .clone()
        .then(t_branch)
        .then(op.mid.clone())
        .then(f_branch)
        .map({
            let cond_shared = cond_shared.clone();
            let build = op.build.clone();
            move |values| apply(values, &build, &cond_shared)
        })
}

#[inline(always)]
fn apply<T: Clone + Send + Sync + 'static>(
    ((((), t_val), ()), f_val): ((((), T), ()), T),
    build: &TernaryBuild<T>,
    cond_shared: &Arc<T>,
) -> T {
    (**build)((**cond_shared).clone(), t_val, f_val)
}

#[cfg(test)]
mod tests;
