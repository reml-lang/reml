use super::*;
mod before {
    use super::*;
    pub(super) fn canonical_plan_bytes(plan: &ParserPlan) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(plan)
    }
    pub(super) fn plan_cache_identity(plan: &ParserPlan) -> Result<String, serde_json::Error> {
        let digest = Sha256::digest(canonical_plan_bytes(plan)?);
        Ok(format!("v{}:{digest:x}", plan.version))
    }
    pub(super) fn plan_cache_scope(plan: &ParserPlan) -> PlanCacheScope {
        fn opaque(value: &PlanValue) -> bool {
            match value {
                PlanValue::Opaque { .. } => true,
                PlanValue::Tuple(values)
                | PlanValue::List(values)
                | PlanValue::Variant { values, .. } => values.iter().any(opaque),
                PlanValue::Record(values) => values.values().any(opaque),
                _ => false,
            }
        }
        if plan.constants.iter().any(opaque)
            || plan.nodes.iter().any(|node| {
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
                        opaque(value)
                    }
                    _ => false,
                }
            })
        {
            PlanCacheScope::ProcessLocal
        } else {
            PlanCacheScope::Persistent
        }
    }
}
fn plan() -> ParserPlan {
    ParserPlan {
        version: crate::PLAN_FORMAT_VERSION,
        root: crate::NodeId(0),
        nodes: vec![PlanNode::Value {
            value: PlanValue::Unit,
        }],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    }
}
fn opaque() -> PlanValue {
    PlanValue::Opaque {
        identity: "local".into(),
        capability: "cap".into(),
    }
}
fn values() -> Vec<PlanValue> {
    vec![
        opaque(),
        PlanValue::Tuple(vec![PlanValue::Unit, opaque()]),
        PlanValue::List(vec![opaque()]),
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![opaque()],
        },
        PlanValue::Record(std::collections::BTreeMap::from([("key".into(), opaque())])),
        PlanValue::Unit,
        PlanValue::Text("永続".into()),
        PlanValue::Bytes(vec![0, 255]),
        PlanValue::Tuple(vec![]),
    ]
}
fn compare(p: &ParserPlan) {
    assert_eq!(plan_cache_scope(p), before::plan_cache_scope(p));
    assert_eq!(
        canonical_plan_bytes(p).unwrap(),
        before::canonical_plan_bytes(p).unwrap()
    );
    assert_eq!(
        plan_cache_identity(p).unwrap(),
        before::plan_cache_identity(p).unwrap()
    );
    let decoded: ParserPlan = serde_json::from_slice(&canonical_plan_bytes(p).unwrap()).unwrap();
    assert_eq!(
        canonical_plan_bytes(p).unwrap(),
        canonical_plan_bytes(&decoded).unwrap()
    );
}
#[test]
fn nested_values_keep_canonical_bytes_hash_and_process_scope() {
    for value in values() {
        let mut p = plan();
        p.constants.push(value.clone());
        compare(&p);
        p.constants.clear();
        p.nodes[0] = PlanNode::Value {
            value: value.clone(),
        };
        compare(&p);
        p.nodes[0] = PlanNode::RecoverDefault {
            child: crate::NodeId(0),
            until: crate::NodeId(0),
            value: value.clone(),
            context: vec![],
            strategy: crate::RecoveryStrategy::SkipUntil,
        };
        compare(&p);
        p.nodes[0] = PlanNode::RecoverBlock {
            child: crate::NodeId(0),
            open: crate::NodeId(0),
            close: crate::NodeId(0),
            value,
            context: vec![],
        };
        compare(&p);
    }
    let mut p = plan();
    p.metadata.insert("z".into(), "[1,2]".into());
    p.metadata.insert("a".into(), "日本語".into());
    compare(&p);
    p.version = 2;
    compare(&p);
}
#[test]
fn callback_variants_preserve_original_scope_selection() {
    use crate::{NodeId, ValueKind};
    for callback in [
        CallbackRef::Named {
            symbol: "named".into(),
            input: ValueKind::Any,
            output: ValueKind::Any,
        },
        CallbackRef::OpaqueClosure {
            identity: "local".into(),
            capability: "cap".into(),
            input: ValueKind::Any,
            output: ValueKind::Any,
        },
    ] {
        for node in [
            PlanNode::Map {
                child: NodeId(0),
                callback: callback.clone(),
            },
            PlanNode::TokenDecode {
                child: NodeId(0),
                callback: callback.clone(),
            },
            PlanNode::TakeWhile {
                callback: callback.clone(),
                min: 0,
            },
            PlanNode::Satisfy {
                callback: callback.clone(),
                expected: "x".into(),
            },
        ] {
            let mut p = plan();
            p.nodes[0] = node;
            compare(&p);
        }
    }
    // Changes to acceptance or semantics are tracked separately. Preserve cases outside the old scope check as well.
    let mut p = plan();
    p.nodes[0] = PlanNode::Satisfy {
        callback: CallbackRef::OpaqueClosure {
            identity: "local".into(),
            capability: "cap".into(),
            input: ValueKind::Any,
            output: ValueKind::Any,
        },
        expected: "x".into(),
    };
    assert_eq!(plan_cache_scope(&p), PlanCacheScope::Persistent);
}
