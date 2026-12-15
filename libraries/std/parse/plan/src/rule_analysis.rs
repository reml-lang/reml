//! Rule graph analysis. Separates in-place nullable fixed points, snapshot-based FIRST fixed points, and reporting.

use crate::{
    verify_rule_plan, NodeId, ParserRule, PlanDiagnostic, PlanNode, RuleFixedPointAnalysis, RuleId,
    RuleParserPlan, RulePlanAnalysisReport, VerifyLimits,
};
use std::collections::{BTreeMap, BTreeSet};

/// Computes nullable and FIRST sets for recursive rule graphs using finite fixed points.
pub fn analyze_rule_plan_fixed_point(
    rule_plan: &RuleParserPlan,
    limits: &VerifyLimits,
) -> Result<RulePlanAnalysisReport, PlanDiagnostic> {
    verify_rule_plan(rule_plan, limits)?;
    let mut nullable = rule_plan
        .rules
        .iter()
        .map(|rule| (rule.id, false))
        .collect::<BTreeMap<_, _>>();
    evolve_nullable(&rule_plan.plan.nodes, &rule_plan.rules, &mut nullable);
    let mut first = rule_plan
        .rules
        .iter()
        .map(|rule| (rule.id, (BTreeSet::<String>::new(), false)))
        .collect::<BTreeMap<_, _>>();
    evolve_first(
        &rule_plan.plan.nodes,
        &rule_plan.rules,
        &nullable,
        &mut first,
    );
    let mut rules = Vec::with_capacity(rule_plan.rules.len());
    append_rule_results(
        &rule_plan.plan.nodes,
        &rule_plan.rules,
        &nullable,
        &first,
        &mut rules,
    );
    Ok(RulePlanAnalysisReport {
        schema: "reml.std-parse-rule-analysis/1".into(),
        rules,
    })
}

fn evolve_nullable(
    nodes: &[PlanNode],
    definitions: &[ParserRule],
    nullable: &mut BTreeMap<RuleId, bool>,
) {
    loop {
        let mut changed = false;
        for rule in definitions {
            let value = node_nullable(
                nodes,
                rule.root.expect("verified"),
                nullable,
                &mut BTreeMap::new(),
            );
            if value && !nullable[&rule.id] {
                nullable.insert(rule.id, true);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

fn evolve_first(
    nodes: &[PlanNode],
    definitions: &[ParserRule],
    nullable: &BTreeMap<RuleId, bool>,
    first: &mut BTreeMap<RuleId, (BTreeSet<String>, bool)>,
) {
    loop {
        let previous = first.clone();
        for rule in definitions {
            let mut literals = BTreeSet::new();
            let mut unknown = false;
            collect_rule_first(
                nodes,
                rule.root.expect("verified"),
                nullable,
                &previous,
                &mut literals,
                &mut unknown,
            );
            first.insert(rule.id, (literals, unknown));
        }
        if *first == previous {
            break;
        }
    }
}

fn append_rule_results(
    nodes: &[PlanNode],
    definitions: &[ParserRule],
    nullable: &BTreeMap<RuleId, bool>,
    first: &BTreeMap<RuleId, (BTreeSet<String>, bool)>,
    rules: &mut Vec<RuleFixedPointAnalysis>,
) {
    for rule in definitions {
        let mut leading = BTreeSet::new();
        collect_leading_rule_refs(nodes, rule.root.expect("verified"), nullable, &mut leading);
        let (literals, unknown) = &first[&rule.id];
        rules.push(RuleFixedPointAnalysis {
            rule: rule.id,
            name: rule.name.clone(),
            nullable: nullable[&rule.id],
            leading_rule_refs: leading.into_iter().collect(),
            first_text_literals: literals.iter().cloned().collect(),
            first_unknown: *unknown,
        });
    }
}

pub(super) fn node_nullable(
    nodes: &[PlanNode],
    node: NodeId,
    nullable_rules: &BTreeMap<RuleId, bool>,
    memo: &mut BTreeMap<NodeId, bool>,
) -> bool {
    if let Some(nullable) = memo.get(&node) {
        return *nullable;
    }
    let nullable = match &nodes[node.index().expect("verified node")] {
        PlanNode::RuleRef { rule } => nullable_rules.get(rule).copied().unwrap_or(false),
        PlanNode::Literal { text } | PlanNode::CaseInsensitiveLiteral { text } => text.is_empty(),
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => {
            node_nullable(nodes, *left, nullable_rules, memo)
                && node_nullable(nodes, *right, nullable_rules, memo)
        }
        PlanNode::Choice { alternatives } => alternatives
            .iter()
            .any(|child| node_nullable(nodes, *child, nullable_rules, memo)),
        PlanNode::Attempt { child }
        | PlanNode::Lookahead { child }
        | PlanNode::Cut { child }
        | PlanNode::Label { child, .. }
        | PlanNode::Context { child, .. }
        | PlanNode::Map { child, .. }
        | PlanNode::TokenDecode { child, .. } => node_nullable(nodes, *child, nullable_rules, memo),
        PlanNode::UnaryOperators { term, .. } | PlanNode::TernaryOperators { term, .. } => {
            node_nullable(nodes, *term, nullable_rules, memo)
        }
        PlanNode::Optional { .. }
        | PlanNode::NotFollowedBy { .. }
        | PlanNode::Commit
        | PlanNode::Eof
        | PlanNode::Position
        | PlanNode::TokenPosition
        | PlanNode::Peek
        | PlanNode::Value { .. }
        | PlanNode::Constant { .. } => true,
        PlanNode::Repeat { child, min, .. } => {
            *min == 0 || node_nullable(nodes, *child, nullable_rules, memo)
        }
        PlanNode::Separated { item, min, .. } => {
            *min == 0 || node_nullable(nodes, *item, nullable_rules, memo)
        }
        PlanNode::Whitespace { min, .. } | PlanNode::TakeWhile { min, .. } => *min == 0,
        PlanNode::TakeText { bytes } => *bytes == 0,
        PlanNode::TakeCodepoints { count } => *count == 0,
        _ => false,
    };
    memo.insert(node, nullable);
    nullable
}

pub(super) fn collect_leading_rule_refs(
    nodes: &[PlanNode],
    node: NodeId,
    nullable_rules: &BTreeMap<RuleId, bool>,
    output: &mut BTreeSet<RuleId>,
) {
    match &nodes[node.index().expect("verified node")] {
        PlanNode::RuleRef { rule } => {
            output.insert(*rule);
        }
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => {
            collect_leading_rule_refs(nodes, *left, nullable_rules, output);
            if node_nullable(nodes, *left, nullable_rules, &mut BTreeMap::new()) {
                collect_leading_rule_refs(nodes, *right, nullable_rules, output);
            }
        }
        PlanNode::Choice { alternatives } => {
            for child in alternatives {
                collect_leading_rule_refs(nodes, *child, nullable_rules, output);
            }
        }
        PlanNode::Attempt { child }
        | PlanNode::Optional { child }
        | PlanNode::Lookahead { child }
        | PlanNode::NotFollowedBy { child, .. }
        | PlanNode::Cut { child }
        | PlanNode::Label { child, .. }
        | PlanNode::Context { child, .. }
        | PlanNode::Map { child, .. }
        | PlanNode::TokenDecode { child, .. }
        | PlanNode::Repeat { child, .. }
        | PlanNode::LengthPrefixed { child, .. }
        | PlanNode::Till { end: child }
        | PlanNode::SyncTo { sync: child } => {
            collect_leading_rule_refs(nodes, *child, nullable_rules, output);
        }
        PlanNode::ManyTill { item, end } => {
            collect_leading_rule_refs(nodes, *end, nullable_rules, output);
            collect_leading_rule_refs(nodes, *item, nullable_rules, output);
        }
        PlanNode::Chain { term, operator, .. }
        | PlanNode::TernaryOperators {
            term,
            head: operator,
            ..
        } => {
            collect_leading_rule_refs(nodes, *term, nullable_rules, output);
            if node_nullable(nodes, *term, nullable_rules, &mut BTreeMap::new()) {
                collect_leading_rule_refs(nodes, *operator, nullable_rules, output);
            }
        }
        PlanNode::UnaryOperators {
            term,
            prefix,
            postfix,
        } => {
            if let Some(prefix) = prefix {
                collect_leading_rule_refs(nodes, *prefix, nullable_rules, output);
            }
            collect_leading_rule_refs(nodes, *term, nullable_rules, output);
            if let Some(postfix) = postfix {
                if node_nullable(nodes, *term, nullable_rules, &mut BTreeMap::new()) {
                    collect_leading_rule_refs(nodes, *postfix, nullable_rules, output);
                }
            }
        }
        PlanNode::Separated {
            item, separator, ..
        } => {
            collect_leading_rule_refs(nodes, *item, nullable_rules, output);
            if node_nullable(nodes, *item, nullable_rules, &mut BTreeMap::new()) {
                collect_leading_rule_refs(nodes, *separator, nullable_rules, output);
            }
        }
        PlanNode::RecoverDefault { child, until, .. } => {
            collect_leading_rule_refs(nodes, *child, nullable_rules, output);
            collect_leading_rule_refs(nodes, *until, nullable_rules, output);
        }
        PlanNode::RecoverBlock {
            child, open, close, ..
        } => {
            collect_leading_rule_refs(nodes, *child, nullable_rules, output);
            collect_leading_rule_refs(nodes, *open, nullable_rules, output);
            collect_leading_rule_refs(nodes, *close, nullable_rules, output);
        }
        _ => {}
    }
}

fn collect_rule_first(
    nodes: &[PlanNode],
    node: NodeId,
    nullable_rules: &BTreeMap<RuleId, bool>,
    rule_first: &BTreeMap<RuleId, (BTreeSet<String>, bool)>,
    literals: &mut BTreeSet<String>,
    unknown: &mut bool,
) {
    match &nodes[node.index().expect("verified node")] {
        PlanNode::RuleRef { rule } => {
            if let Some((values, value_unknown)) = rule_first.get(rule) {
                literals.extend(values.iter().cloned());
                *unknown |= *value_unknown;
            }
        }
        PlanNode::Literal { text } | PlanNode::CaseInsensitiveLiteral { text } => {
            if !text.is_empty() {
                literals.insert(text.clone());
            }
        }
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => {
            collect_rule_first(nodes, *left, nullable_rules, rule_first, literals, unknown);
            if node_nullable(nodes, *left, nullable_rules, &mut BTreeMap::new()) {
                collect_rule_first(nodes, *right, nullable_rules, rule_first, literals, unknown);
            }
        }
        PlanNode::Choice { alternatives } => {
            for child in alternatives {
                collect_rule_first(nodes, *child, nullable_rules, rule_first, literals, unknown);
            }
        }
        PlanNode::Attempt { child }
        | PlanNode::Optional { child }
        | PlanNode::Lookahead { child }
        | PlanNode::Cut { child }
        | PlanNode::Label { child, .. }
        | PlanNode::Context { child, .. }
        | PlanNode::Map { child, .. }
        | PlanNode::TokenDecode { child, .. }
        | PlanNode::Repeat { child, .. } => {
            collect_rule_first(nodes, *child, nullable_rules, rule_first, literals, unknown)
        }
        PlanNode::Value { .. }
        | PlanNode::Constant { .. }
        | PlanNode::Commit
        | PlanNode::Eof
        | PlanNode::Position
        | PlanNode::TokenPosition => {}
        PlanNode::TernaryOperators { term, head, .. } => {
            collect_rule_first(nodes, *term, nullable_rules, rule_first, literals, unknown);
            if node_nullable(nodes, *term, nullable_rules, &mut BTreeMap::new()) {
                collect_rule_first(nodes, *head, nullable_rules, rule_first, literals, unknown);
            }
        }
        PlanNode::UnaryOperators {
            term,
            prefix,
            postfix,
        } => {
            if let Some(prefix) = prefix {
                collect_rule_first(
                    nodes,
                    *prefix,
                    nullable_rules,
                    rule_first,
                    literals,
                    unknown,
                );
            }
            collect_rule_first(nodes, *term, nullable_rules, rule_first, literals, unknown);
            if let Some(postfix) = postfix {
                if node_nullable(nodes, *term, nullable_rules, &mut BTreeMap::new()) {
                    collect_rule_first(
                        nodes,
                        *postfix,
                        nullable_rules,
                        rule_first,
                        literals,
                        unknown,
                    );
                }
            }
        }
        _ => *unknown = true,
    }
}

#[cfg(test)]
#[path = "rule_analysis_tests.rs"]
mod tests;
