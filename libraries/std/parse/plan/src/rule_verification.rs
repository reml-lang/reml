//! Rejects invalid rule tables and zero-consumption cycles, with separate state for indexing, fixed points, and search.

use crate::rule_analysis::{collect_leading_rule_refs, node_nullable};
use crate::verification::verify_impl;
use crate::{
    CallbackRef, InputKind, ParserPlan, ParserRule, PlanDiagnostic, PlanNode, RuleId,
    RuleParserPlan, ValueKind, VerifyLimits, RULE_PLAN_FORMAT_VERSION,
};
use std::collections::{BTreeMap, BTreeSet};

/// Verifies a versioned rule table and its reference graph before execution.
pub fn verify_rule_plan(
    rule_plan: &RuleParserPlan,
    limits: &VerifyLimits,
) -> Result<(), PlanDiagnostic> {
    verify_rule_version(rule_plan.version)?;
    verify_impl(&rule_plan.plan, limits, true)?;
    verify_nonempty_rules(&rule_plan.rules)?;
    let mut rules = BTreeMap::new();
    let mut names = BTreeSet::new();
    verify_rule_table(
        &rule_plan.rules,
        rule_plan.input_kind,
        rule_plan.plan.nodes.len(),
        &limits.capabilities,
        &mut rules,
        &mut names,
    )?;
    verify_entry_rule(rule_plan.entry_rule, &rules)?;
    verify_rule_references(&rule_plan.plan.nodes, &rules)?;
    let nullable_rules = collect_nullable_rules(&rule_plan.plan, &rule_plan.rules);
    let leading = collect_leading_rules(&rule_plan.plan, &rule_plan.rules, &nullable_rules);
    verify_zero_consumption_cycles(&rule_plan.rules, &leading)?;
    Ok(())
}

fn verify_rule_version(version: u16) -> Result<(), PlanDiagnostic> {
    if version != RULE_PLAN_FORMAT_VERSION {
        return Err(PlanDiagnostic::verification(
            "parse.plan.rule_version_unsupported",
        ));
    }
    Ok(())
}

fn verify_nonempty_rules(rules: &[ParserRule]) -> Result<(), PlanDiagnostic> {
    if rules.is_empty() {
        return Err(PlanDiagnostic::verification("parse.plan.rule_table_empty"));
    }

    Ok(())
}

fn verify_rule_table<'a>(
    definitions: &'a [ParserRule],
    input_kind: InputKind,
    node_count: usize,
    capabilities: &BTreeSet<String>,
    rules: &mut BTreeMap<RuleId, &'a ParserRule>,
    names: &mut BTreeSet<&'a str>,
) -> Result<(), PlanDiagnostic> {
    for rule in definitions {
        if rules.insert(rule.id, rule).is_some() {
            return Err(PlanDiagnostic::verification("parse.plan.rule_id_duplicate"));
        }
        if rule.name.is_empty() || !names.insert(rule.name.as_str()) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.rule_name_duplicate",
            ));
        }
        verify_rule_fields(rule, input_kind, node_count, capabilities)?;
    }
    Ok(())
}

fn verify_rule_fields(
    rule: &ParserRule,
    input_kind: InputKind,
    node_count: usize,
    capabilities: &BTreeSet<String>,
) -> Result<(), PlanDiagnostic> {
    if rule.input_kind != input_kind {
        return Err(PlanDiagnostic::verification(
            "parse.plan.rule_input_kind_mismatch",
        ));
    }
    let Some(root) = rule.root else {
        return Err(PlanDiagnostic::verification(
            "parse.plan.rule_uninitialized",
        ));
    };
    if root.index().is_none_or(|index| index >= node_count) {
        return Err(PlanDiagnostic::verification(
            "parse.plan.rule_root_out_of_bounds",
        ));
    }
    verify_rule_callback(rule.callback.as_ref(), rule.output, capabilities)?;
    Ok(())
}

fn verify_rule_callback(
    callback: Option<&CallbackRef>,
    rule_output: ValueKind,
    capabilities: &BTreeSet<String>,
) -> Result<(), PlanDiagnostic> {
    if let Some(callback) = callback {
        let (capability, output) = match callback {
            CallbackRef::Named { output, .. } => (None, output),
            CallbackRef::OpaqueClosure {
                capability, output, ..
            } => (Some(capability), output),
        };
        if capability.is_some_and(|capability| !capabilities.contains(capability)) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.callback_capability_required",
            ));
        }
        if *output != ValueKind::Any && rule_output != ValueKind::Any && *output != rule_output {
            return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
        }
    }
    Ok(())
}

fn verify_entry_rule(
    entry_rule: RuleId,
    rules: &BTreeMap<RuleId, &ParserRule>,
) -> Result<(), PlanDiagnostic> {
    if !rules.contains_key(&entry_rule) {
        return Err(PlanDiagnostic::verification(
            "parse.plan.entry_rule_missing",
        ));
    }
    Ok(())
}

fn verify_rule_references(
    nodes: &[PlanNode],
    rules: &BTreeMap<RuleId, &ParserRule>,
) -> Result<(), PlanDiagnostic> {
    for node in nodes {
        if let PlanNode::RuleRef { rule } = node {
            if !rules.contains_key(rule) {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_reference_missing",
                ));
            }
        }
    }

    Ok(())
}

fn collect_nullable_rules(plan: &ParserPlan, definitions: &[ParserRule]) -> BTreeMap<RuleId, bool> {
    let mut nullable_rules = BTreeMap::<RuleId, bool>::new();
    for rule in definitions {
        nullable_rules.insert(rule.id, false);
    }
    loop {
        let mut changed = false;
        for rule in definitions {
            let root = rule.root.expect("rule roots verified");
            let nullable = node_nullable(&plan.nodes, root, &nullable_rules, &mut BTreeMap::new());
            if nullable && !nullable_rules[&rule.id] {
                nullable_rules.insert(rule.id, true);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    nullable_rules
}

fn collect_leading_rules(
    plan: &ParserPlan,
    definitions: &[ParserRule],
    nullable_rules: &BTreeMap<RuleId, bool>,
) -> BTreeMap<RuleId, BTreeSet<RuleId>> {
    let mut leading = BTreeMap::<RuleId, BTreeSet<RuleId>>::new();
    for rule in definitions {
        let mut references = BTreeSet::new();
        collect_leading_rule_refs(
            &plan.nodes,
            rule.root.expect("rule roots verified"),
            nullable_rules,
            &mut references,
        );
        leading.insert(rule.id, references);
    }

    leading
}

fn verify_zero_consumption_cycles(
    definitions: &[ParserRule],
    leading: &BTreeMap<RuleId, BTreeSet<RuleId>>,
) -> Result<(), PlanDiagnostic> {
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    if definitions
        .iter()
        .any(|rule| visit_rule(rule.id, leading, &mut visiting, &mut visited))
    {
        return Err(PlanDiagnostic::verification(
            "parse.plan.zero_consumption_rule_cycle",
        ));
    }
    Ok(())
}

fn visit_rule(
    rule: RuleId,
    leading: &BTreeMap<RuleId, BTreeSet<RuleId>>,
    visiting: &mut BTreeSet<RuleId>,
    visited: &mut BTreeSet<RuleId>,
) -> bool {
    if visited.contains(&rule) {
        return false;
    }
    if !visiting.insert(rule) {
        return true;
    }
    if leading[&rule]
        .iter()
        .any(|next| visit_rule(*next, leading, visiting, visited))
    {
        return true;
    }
    visiting.remove(&rule);
    visited.insert(rule);
    false
}

#[cfg(test)]
#[path = "rule_verification_tests.rs"]
mod tests;
