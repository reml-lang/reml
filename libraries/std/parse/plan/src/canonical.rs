//! Canonical plan bytes and identity, with pure checks for cache lifetime.

use crate::{CallbackRef, ParserPlan, PlanNode, PlanValue};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanCacheScope {
    Persistent,
    ProcessLocal,
}

pub fn canonical_plan_bytes(plan: &ParserPlan) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(plan)
}

pub fn plan_cache_identity(plan: &ParserPlan) -> Result<String, serde_json::Error> {
    let digest = Sha256::digest(canonical_plan_bytes(plan)?);
    Ok(format!("v{}:{digest:x}", plan.version))
}

pub fn plan_cache_scope(plan: &ParserPlan) -> PlanCacheScope {
    if plan.constants.iter().any(value_is_process_local)
        || plan.nodes.iter().any(node_is_process_local)
    {
        PlanCacheScope::ProcessLocal
    } else {
        PlanCacheScope::Persistent
    }
}

fn value_is_process_local(value: &PlanValue) -> bool {
    match value {
        PlanValue::Opaque { .. } => true,
        PlanValue::Tuple(values) | PlanValue::List(values) | PlanValue::Variant { values, .. } => {
            values.iter().any(value_is_process_local)
        }
        PlanValue::Record(values) => values.values().any(value_is_process_local),
        _ => false,
    }
}

fn node_is_process_local(node: &PlanNode) -> bool {
    matches!(
        node,
        PlanNode::Map {
            callback: CallbackRef::OpaqueClosure { .. },
            ..
        } | PlanNode::TokenDecode {
            callback: CallbackRef::OpaqueClosure { .. },
            ..
        } | PlanNode::TakeWhile {
            callback: CallbackRef::OpaqueClosure { .. },
            ..
        }
    ) || match node {
        PlanNode::Value { value } | PlanNode::RecoverDefault { value, .. } => {
            value_is_process_local(value)
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "canonical_tests.rs"]
mod tests;
