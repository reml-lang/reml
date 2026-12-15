use crate::*;

fn before_retained_allocation_estimate(envelope: &PlanEnvelope) -> RetainedAllocationEstimate {
    fn visit(
        value: &PlanValue,
        estimate: &mut RetainedAllocationEstimate,
        seen_text: &mut BTreeSet<(usize, usize)>,
    ) {
        estimate.values = estimate.values.saturating_add(1);
        match value {
            PlanValue::Text(text) => {
                if seen_text.insert((text.as_ptr() as usize, text.len())) {
                    estimate.owned_bytes = estimate.owned_bytes.saturating_add(text.len() as u64);
                }
            }
            PlanValue::Bytes(bytes) => {
                estimate.owned_bytes = estimate.owned_bytes.saturating_add(bytes.len() as u64);
            }
            PlanValue::Tuple(values) | PlanValue::List(values) => {
                for value in values {
                    visit(value, estimate, seen_text);
                }
            }
            PlanValue::Record(fields) => {
                for (key, value) in fields {
                    estimate.owned_bytes = estimate.owned_bytes.saturating_add(key.len() as u64);
                    visit(value, estimate, seen_text);
                }
            }
            PlanValue::Variant { tag, values } => {
                estimate.owned_bytes = estimate.owned_bytes.saturating_add(tag.len() as u64);
                for value in values {
                    visit(value, estimate, seen_text);
                }
            }
            PlanValue::Opaque {
                identity,
                capability,
            } => {
                estimate.owned_bytes = estimate
                    .owned_bytes
                    .saturating_add(identity.len() as u64)
                    .saturating_add(capability.len() as u64);
            }
            PlanValue::Unit
            | PlanValue::Bool(_)
            | PlanValue::Char(_)
            | PlanValue::Int(_)
            | PlanValue::Float(_) => {}
        }
    }

    let mut estimate = RetainedAllocationEstimate::default();
    let mut seen_text = BTreeSet::new();
    if let Some(value) = &envelope.value {
        visit(value, &mut estimate, &mut seen_text);
    }
    for diagnostic in &envelope.diagnostics {
        estimate.values = estimate.values.saturating_add(1);
        estimate.owned_bytes = estimate
            .owned_bytes
            .saturating_add(diagnostic.code.len() as u64)
            .saturating_add(
                diagnostic
                    .unexpected
                    .as_deref()
                    .map_or(0, |value| value.len() as u64),
            )
            .saturating_add(
                diagnostic
                    .expected
                    .iter()
                    .map(|value| value.len() as u64)
                    .sum::<u64>(),
            );
    }
    estimate
}

fn before_visit_value(
    value: &PlanValue,
    estimate: &mut RetainedAllocationEstimate,
    seen_text: &mut BTreeSet<(usize, usize)>,
) {
    estimate.values = estimate.values.saturating_add(1);
    match value {
        PlanValue::Text(text) => {
            if seen_text.insert((text.as_ptr() as usize, text.len())) {
                estimate.owned_bytes = estimate.owned_bytes.saturating_add(text.len() as u64);
            }
        }
        PlanValue::Bytes(bytes) => {
            estimate.owned_bytes = estimate.owned_bytes.saturating_add(bytes.len() as u64);
        }
        PlanValue::Tuple(values) | PlanValue::List(values) => {
            for value in values {
                before_visit_value(value, estimate, seen_text);
            }
        }
        PlanValue::Record(fields) => {
            for (key, value) in fields {
                estimate.owned_bytes = estimate.owned_bytes.saturating_add(key.len() as u64);
                before_visit_value(value, estimate, seen_text);
            }
        }
        PlanValue::Variant { tag, values } => {
            estimate.owned_bytes = estimate.owned_bytes.saturating_add(tag.len() as u64);
            for value in values {
                before_visit_value(value, estimate, seen_text);
            }
        }
        PlanValue::Opaque {
            identity,
            capability,
        } => {
            estimate.owned_bytes = estimate
                .owned_bytes
                .saturating_add(identity.len() as u64)
                .saturating_add(capability.len() as u64);
        }
        PlanValue::Unit
        | PlanValue::Bool(_)
        | PlanValue::Char(_)
        | PlanValue::Int(_)
        | PlanValue::Float(_) => {}
    }
}

use super::RetainedEstimator;

fn values() -> Vec<PlanValue> {
    let shared: Arc<str> = "雪".into();
    let distinct: Arc<str> = "雪".into();
    assert!(!Arc::ptr_eq(&shared, &distinct));
    let mut values = vec![
        PlanValue::Unit,
        PlanValue::Bool(false),
        PlanValue::Char('雪'),
        PlanValue::Int(i64::MIN),
        PlanValue::Float(f64::NAN),
        PlanValue::Text(shared.clone()),
        PlanValue::Bytes(vec![0, 1, 255]),
        PlanValue::Tuple(vec![]),
        PlanValue::List(vec![]),
        PlanValue::Tuple(vec![
            PlanValue::Text(shared.clone()),
            PlanValue::Text(shared.clone()),
        ]),
        PlanValue::List(vec![
            PlanValue::Text(shared.clone()),
            PlanValue::Text(distinct),
        ]),
        PlanValue::Record(BTreeMap::from([
            ("雪".into(), PlanValue::Text(shared.clone())),
            ("text".into(), PlanValue::Bytes(vec![1, 2])),
        ])),
        PlanValue::Variant {
            tag: "雪".into(),
            values: vec![PlanValue::Text(shared), PlanValue::Unit],
        },
        PlanValue::Opaque {
            identity: "kernel".into(),
            capability: "audit".into(),
        },
    ];
    let mut deep = PlanValue::Unit;
    for _ in 0..32 {
        deep = PlanValue::List(vec![deep]);
    }
    values.push(deep);
    values.push(PlanValue::Tuple(values.clone()));
    assert_eq!(values.len(), 16);
    values
}
fn diagnostic() -> PlanDiagnostic {
    let mut diagnostic = PlanDiagnostic::expected("雪", 3);
    diagnostic.unexpected = Some("?".into());
    diagnostic.message = Some("従来の推定へ加えないmessage".into());
    diagnostic.context.push("加えないcontext".into());
    diagnostic.notes.push("加えないnote".into());
    diagnostic
        .extensions
        .insert("metadata".into(), serde_json::json!([1, 2, 3]));
    diagnostic.action = Some(RecoveryAction::Insert {
        token: "加えないtoken".into(),
    });
    diagnostic
}
fn envelope(
    value: Option<PlanValue>,
    diagnostics: Vec<PlanDiagnostic>,
    status: PlanStatus,
) -> PlanEnvelope {
    PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status,
        value,
        offset: 9,
        consumed: true,
        committed: true,
        recovered: true,
        execution_started: true,
        diagnostics,
        metrics: ExecutionMetrics::default(),
    }
}
#[test]
fn retained_value_families_diagnostics_and_partial_saturation_match_original() {
    let values = values();
    let mut optional = values.iter().cloned().map(Some).collect::<Vec<_>>();
    optional.push(None);
    for value in optional {
        for diagnostics in [
            vec![],
            vec![diagnostic()],
            vec![diagnostic(), PlanDiagnostic::expected("", 0)],
        ] {
            for status in [PlanStatus::Success, PlanStatus::ResourceLimit] {
                let envelope = envelope(value.clone(), diagnostics.clone(), status);
                assert_eq!(
                    super::retained_allocation_estimate(&envelope),
                    before_retained_allocation_estimate(&envelope)
                );
            }
        }
    }
    for value in &values {
        for count in [0, u64::MAX] {
            for bytes in [0, u64::MAX] {
                for seeded in [false, true] {
                    let mut seen_text = BTreeSet::new();
                    if seeded {
                        if let PlanValue::Text(text) = &values[5] {
                            seen_text.insert((text.as_ptr() as usize, text.len()));
                        }
                    }
                    let mut expected = RetainedAllocationEstimate {
                        values: count,
                        owned_bytes: bytes,
                    };
                    let mut old_seen = seen_text.clone();
                    before_visit_value(value, &mut expected, &mut old_seen);
                    let mut current = RetainedEstimator {
                        estimate: RetainedAllocationEstimate {
                            values: count,
                            owned_bytes: bytes,
                        },
                        seen_text,
                    };
                    current.visit_value(value);
                    assert_eq!(current.estimate, expected);
                    assert_eq!(current.seen_text, old_seen);
                }
            }
        }
    }
}
#[test]
fn retained_real_shared_distinct_text_bytes_and_diagnostic_scope_are_reached() {
    let shared: Arc<str> = "雪".into();
    let distinct: Arc<str> = "雪".into();
    for (values, expected_bytes) in [
        (
            vec![
                PlanValue::Text(shared.clone()),
                PlanValue::Text(shared.clone()),
            ],
            3,
        ),
        (vec![PlanValue::Text(shared), PlanValue::Text(distinct)], 6),
        (
            vec![
                PlanValue::Bytes(vec![1, 2, 3]),
                PlanValue::Bytes(vec![1, 2, 3]),
            ],
            6,
        ),
    ] {
        let envelope = envelope(Some(PlanValue::List(values)), vec![], PlanStatus::Success);
        let current = super::retained_allocation_estimate(&envelope);
        assert_eq!(current, before_retained_allocation_estimate(&envelope));
        assert_eq!(current.values, 3);
        assert_eq!(current.owned_bytes, expected_bytes);
    }
    let diagnostic = diagnostic();
    let expected_bytes = (diagnostic.code.len() + 1 + 3) as u64;
    let envelope = envelope(None, vec![diagnostic], PlanStatus::Failure);
    let current = super::retained_allocation_estimate(&envelope);
    assert_eq!(current, before_retained_allocation_estimate(&envelope));
    assert_eq!(current.values, 1);
    assert_eq!(current.owned_bytes, expected_bytes);
}
