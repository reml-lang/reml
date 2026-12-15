//! Checks plans before acceptance, with ownership of stage ordering and graph and type checking state.

use crate::{
    CallbackRef, NodeSource, ParserPlan, PlanDiagnostic, PlanNode, PlanResourceLimits, PlanValue,
    VerifyLimits, PLAN_FORMAT_VERSION,
};
use std::collections::BTreeSet;

#[path = "output_types.rs"]
mod output_types;
use output_types::verify_output_types;

#[path = "node_validation.rs"]
mod node_validation;

pub(super) fn verify_impl(
    plan: &ParserPlan,
    limits: &VerifyLimits,
    allow_rule_refs: bool,
) -> Result<(), PlanDiagnostic> {
    verify_header(plan, limits)?;
    verify_constants(
        &plan.constants,
        &limits.capabilities,
        limits.max_constant_bytes,
    )?;
    verify_source_map(
        &plan.source_map,
        plan.nodes.len(),
        limits.max_source_mappings,
    )?;
    verify_declared_limits(plan.declared_limits.as_ref())?;
    let root = verified_root(plan)?;
    verify_nodes(plan, limits, allow_rule_refs)?;
    verify_graph(plan, root, limits)?;
    verify_output_types(plan)?;
    Ok(())
}

fn verify_header(plan: &ParserPlan, limits: &VerifyLimits) -> Result<(), PlanDiagnostic> {
    if plan.version != PLAN_FORMAT_VERSION {
        return Err(PlanDiagnostic::verification(
            "parse.plan.version_unsupported",
        ));
    }
    if plan.nodes.is_empty() {
        return Err(PlanDiagnostic::verification("parse.plan.empty"));
    }
    if plan.nodes.len() > limits.max_nodes {
        return Err(PlanDiagnostic::verification(
            "parse.plan.node_budget_exceeded",
        ));
    }
    if plan.constants.len() > limits.max_constants {
        return Err(PlanDiagnostic::verification(
            "parse.plan.constant_budget_exceeded",
        ));
    }

    Ok(())
}

fn verify_constants(
    constants: &[PlanValue],
    capabilities: &BTreeSet<String>,
    max_constant_bytes: usize,
) -> Result<(), PlanDiagnostic> {
    for value in constants {
        verify_value(value, capabilities)?;
    }
    let constant_bytes = constants
        .iter()
        .map(value_size)
        .try_fold(0usize, usize::checked_add)
        .ok_or_else(|| PlanDiagnostic::verification("parse.plan.constant_budget_exceeded"))?;
    if constant_bytes > max_constant_bytes {
        return Err(PlanDiagnostic::verification(
            "parse.plan.constant_budget_exceeded",
        ));
    }
    Ok(())
}

fn verify_source_map(
    source_map: &[NodeSource],
    node_count: usize,
    max_source_mappings: usize,
) -> Result<(), PlanDiagnostic> {
    if source_map.len() > max_source_mappings {
        return Err(PlanDiagnostic::verification(
            "parse.plan.source_map_budget_exceeded",
        ));
    }
    let mut mapped_nodes = BTreeSet::new();
    for mapping in source_map {
        if mapping.node.index().is_none_or(|node| node >= node_count) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.source_map_node_out_of_bounds",
            ));
        }
        if mapping.start > mapping.end || mapping.source_id.is_empty() {
            return Err(PlanDiagnostic::verification(
                "parse.plan.source_map_invalid",
            ));
        }
        if !mapped_nodes.insert(mapping.node) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.source_map_duplicate",
            ));
        }
    }
    Ok(())
}

fn verify_declared_limits(
    declared_limits: Option<&PlanResourceLimits>,
) -> Result<(), PlanDiagnostic> {
    if let Some(declared) = declared_limits {
        if declared.max_input_bytes == Some(0)
            || declared.max_steps == Some(0)
            || declared.max_call_depth == Some(0)
            || declared.max_diagnostics == Some(0)
            || declared.max_repeat_items == Some(0)
            || declared.max_expected_items == Some(0)
            || declared.max_context_depth == Some(0)
            || declared.max_recovery_scan == Some(0)
        {
            return Err(PlanDiagnostic::verification(
                "parse.plan.resource_limit_invalid",
            ));
        }
    }
    Ok(())
}

fn verified_root(plan: &ParserPlan) -> Result<usize, PlanDiagnostic> {
    let root = plan
        .root
        .index()
        .filter(|root| *root < plan.nodes.len())
        .ok_or_else(|| PlanDiagnostic::verification("parse.plan.node_out_of_bounds"))?;
    Ok(root)
}

fn verify_nodes(
    plan: &ParserPlan,
    limits: &VerifyLimits,
    allow_rule_refs: bool,
) -> Result<(), PlanDiagnostic> {
    let mut edges = 0usize;
    for node in &plan.nodes {
        node_validation::verify_shape(node, allow_rule_refs)?;
        if let PlanNode::Constant { index } = node {
            if usize::try_from(*index)
                .ok()
                .is_none_or(|index| index >= plan.constants.len())
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.constant_out_of_bounds",
                ));
            }
        }
        match node {
            PlanNode::Value { value } | PlanNode::RecoverDefault { value, .. } => {
                verify_value(value, &limits.capabilities)?;
            }
            _ => {}
        }
        let callback = match node {
            PlanNode::Map { callback, .. }
            | PlanNode::TokenDecode { callback, .. }
            | PlanNode::Satisfy { callback, .. }
            | PlanNode::TakeWhile { callback, .. } => Some(callback),
            _ => None,
        };
        if let Some(CallbackRef::OpaqueClosure { capability, .. }) = callback {
            if !limits.capabilities.contains(capability) {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.callback_capability_required",
                ));
            }
        }
        if node.requires_dynamic_callback()
            && !limits
                .capabilities
                .contains("parse.callback.dynamic_closure")
        {
            return Err(PlanDiagnostic::verification(
                "parse.plan.callback_capability_required",
            ));
        }
        let children = node.children();
        edges = edges.saturating_add(children.len());
        if edges > limits.max_edges {
            return Err(PlanDiagnostic::verification(
                "parse.plan.edge_budget_exceeded",
            ));
        }
        if children
            .iter()
            .any(|child| child.index().is_none_or(|index| index >= plan.nodes.len()))
        {
            return Err(PlanDiagnostic::verification(
                "parse.plan.node_out_of_bounds",
            ));
        }
    }

    Ok(())
}

fn verify_graph(
    plan: &ParserPlan,
    root: usize,
    limits: &VerifyLimits,
) -> Result<(), PlanDiagnostic> {
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    visit(plan, root, 1, limits, &mut visiting, &mut visited)?;
    for node in 0..plan.nodes.len() {
        visit(plan, node, 1, limits, &mut visiting, &mut visited)?;
    }

    Ok(())
}

fn value_size(value: &PlanValue) -> usize {
    match value {
        PlanValue::Unit => 0,
        PlanValue::Bool(_) => 1,
        PlanValue::Char(_) => 4,
        PlanValue::Int(_) | PlanValue::Float(_) => 8,
        PlanValue::Text(value) => value.len(),
        PlanValue::Bytes(value) => value.len(),
        PlanValue::Tuple(values) | PlanValue::List(values) => values.iter().map(value_size).sum(),
        PlanValue::Record(values) => values
            .iter()
            .map(|(key, value)| key.len().saturating_add(value_size(value)))
            .sum(),
        PlanValue::Variant { tag, values } => tag
            .len()
            .saturating_add(values.iter().map(value_size).sum()),
        PlanValue::Opaque {
            identity,
            capability,
        } => identity.len().saturating_add(capability.len()),
    }
}

fn verify_value(value: &PlanValue, capabilities: &BTreeSet<String>) -> Result<(), PlanDiagnostic> {
    match value {
        PlanValue::Float(value) if !value.is_finite() => {
            Err(PlanDiagnostic::verification("parse.plan.value_non_finite"))
        }
        PlanValue::Opaque { capability, .. } if !capabilities.contains(capability) => Err(
            PlanDiagnostic::verification("parse.plan.value_capability_required"),
        ),
        PlanValue::Tuple(values) | PlanValue::List(values) | PlanValue::Variant { values, .. } => {
            for value in values {
                verify_value(value, capabilities)?;
            }
            Ok(())
        }
        PlanValue::Record(values) => {
            for value in values.values() {
                verify_value(value, capabilities)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn visit(
    plan: &ParserPlan,
    node: usize,
    depth: usize,
    limits: &VerifyLimits,
    visiting: &mut BTreeSet<usize>,
    visited: &mut BTreeSet<usize>,
) -> Result<(), PlanDiagnostic> {
    if depth > limits.max_depth {
        return Err(PlanDiagnostic::verification(
            "parse.plan.depth_budget_exceeded",
        ));
    }
    if visited.contains(&node) {
        return Ok(());
    }
    if !visiting.insert(node) {
        return Err(PlanDiagnostic::verification("parse.plan.cycle"));
    }
    for child in plan.nodes[node].children() {
        visit(
            plan,
            child.index().expect("bounds verified"),
            depth + 1,
            limits,
            visiting,
            visited,
        )?;
    }
    visiting.remove(&node);
    visited.insert(node);
    Ok(())
}

#[cfg(test)]
#[path = "verification_tests.rs"]
mod tests;
