//! Applies runtime overrides and constructs expressions in the original order, with captures limited to individual fields.
use super::{
    build_level, decode_operator_table_override, expression_level, reorder_levels, ExprCommit,
    ExprOpLevel, OperatorTableOverride, ParseState, Parser, Reply,
};

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static>(
    configured_commit: ExprCommit,
    configured_space: &Option<Parser<()>>,
    atom: &Parser<T>,
    levels: &[ExprOpLevel<T>],
    typed: bool,
    state: &mut ParseState,
) -> Reply<T> {
    let override_table = if typed {
        None
    } else {
        decode_operator_table_override(&state.run_config)
    };
    let commit_style = commit(
        override_table.as_ref().and_then(|cfg| cfg.commit_operators),
        configured_commit,
    );
    let space = configured_space.clone().or_else(|| state.space());
    let base_atom = spaced_atom(atom, &space);
    let reordered = ordered_levels(levels, override_table);
    let spaced_levels = with_space(&reordered, &space);
    let parser = assemble(base_atom, &spaced_levels, commit_style, typed);
    parser.parse(state)
}

#[inline(always)]
fn commit(value: Option<bool>, configured: ExprCommit) -> ExprCommit {
    match value {
        Some(true) => ExprCommit::CommitOperators,
        Some(false) => ExprCommit::Preserve,
        None => configured,
    }
}

#[inline(always)]
fn spaced_atom<T: Clone + Send + Sync + 'static>(
    atom: &Parser<T>,
    space: &Option<Parser<()>>,
) -> Parser<T> {
    match space {
        Some(sp) => atom.clone().with_space(sp.clone()),
        None => atom.clone(),
    }
}

#[inline(always)]
fn ordered_levels<T: Clone + Send + Sync + 'static>(
    levels: &[ExprOpLevel<T>],
    override_table: Option<OperatorTableOverride>,
) -> Vec<ExprOpLevel<T>> {
    if let Some(cfg) = override_table {
        reorder_levels(levels, &cfg.fixities)
    } else {
        levels.to_vec()
    }
}

#[inline(always)]
fn with_space<T: Clone + Send + Sync + 'static>(
    reordered: &[ExprOpLevel<T>],
    space: &Option<Parser<()>>,
) -> Vec<ExprOpLevel<T>> {
    reordered.iter().map(|lvl| lvl.with_space(space)).collect()
}

#[inline(always)]
fn assemble<T: Clone + Send + Sync + 'static>(
    mut parser: Parser<T>,
    spaced_levels: &[ExprOpLevel<T>],
    commit_style: ExprCommit,
    typed: bool,
) -> Parser<T> {
    for level in spaced_levels.iter() {
        parser = if typed {
            expression_level::build_typed(parser, level, commit_style)
        } else {
            build_level(parser, level, commit_style)
        };
    }
    parser
}

#[cfg(test)]
mod tests;
