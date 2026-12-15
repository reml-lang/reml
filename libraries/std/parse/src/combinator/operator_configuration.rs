//! Decodes operator settings and manages level queues without borrowing State or RunConfig.
use super::{ExprOpLevel, FixitySymbol};
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Debug)]
pub(super) struct OperatorTableOverride {
    pub(super) fixities: Vec<FixitySymbol>,
    pub(super) commit_operators: Option<bool>,
}

type Buckets<T> = HashMap<FixitySymbol, VecDeque<ExprOpLevel<T>>>;

#[inline(always)]
pub(super) fn decode(parse: Option<&Map<String, Value>>) -> Option<OperatorTableOverride> {
    let parse = parse?;
    let levels = parse.get("operator_table")?.as_array()?;
    let fixities = fixities(levels);
    let commit_operators = commit(parse);
    Some(OperatorTableOverride {
        fixities,
        commit_operators,
    })
}

#[inline(always)]
fn fixities(levels: &[Value]) -> Vec<FixitySymbol> {
    let mut fixities = Vec::new();
    for level in levels {
        if let Some(label) = level.get("fixity").and_then(Value::as_str) {
            if let Some(symbol) = fixity(label) {
                fixities.push(symbol);
            }
        }
    }
    fixities
}

#[inline(always)]
fn fixity(label: &str) -> Option<FixitySymbol> {
    Some(match label {
        ":prefix" | "prefix" => FixitySymbol::Prefix,
        ":postfix" | "postfix" => FixitySymbol::Postfix,
        ":infix_left" | "infixl" | "infix_left" => FixitySymbol::InfixLeft,
        ":infix_right" | "infixr" | "infix_right" => FixitySymbol::InfixRight,
        ":infix_nonassoc" | "infixn" | "infix_nonassoc" => FixitySymbol::InfixNonassoc,
        ":ternary" | "ternary" => FixitySymbol::Ternary,
        _ => return None,
    })
}

#[inline(always)]
fn commit(parse: &Map<String, Value>) -> Option<bool> {
    parse
        .get("commit_operators")
        .and_then(Value::as_bool)
        .or_else(|| parse.get("commitOperators").and_then(Value::as_bool))
}

#[inline(always)]
pub(super) fn reorder<T: Clone + Send + Sync + 'static>(
    levels: &[ExprOpLevel<T>],
    override_fixities: &[FixitySymbol],
) -> Vec<ExprOpLevel<T>> {
    let mut buckets: Buckets<T> = HashMap::new();
    populate(&mut buckets, levels);
    let mut reordered = Vec::new();
    requested(&mut buckets, override_fixities, &mut reordered);
    remaining(&mut buckets, &mut reordered);
    reordered
}

#[inline(always)]
fn populate<T: Clone + Send + Sync + 'static>(buckets: &mut Buckets<T>, levels: &[ExprOpLevel<T>]) {
    for level in levels {
        for (fixity, part) in level.split_by_fixity() {
            buckets.entry(fixity).or_default().push_back(part);
        }
    }
}

#[inline(always)]
fn requested<T: Clone + Send + Sync + 'static>(
    buckets: &mut Buckets<T>,
    override_fixities: &[FixitySymbol],
    reordered: &mut Vec<ExprOpLevel<T>>,
) {
    for fixity in override_fixities {
        if let Some(queue) = buckets.get_mut(fixity) {
            if let Some(level) = queue.pop_front() {
                reordered.push(level);
            }
        }
    }
}

#[inline(always)]
fn remaining<T: Clone + Send + Sync + 'static>(
    buckets: &mut Buckets<T>,
    reordered: &mut Vec<ExprOpLevel<T>>,
) {
    for queue in buckets.values_mut() {
        while let Some(level) = queue.pop_front() {
            reordered.push(level);
        }
    }
}

#[cfg(test)]
mod tests;
