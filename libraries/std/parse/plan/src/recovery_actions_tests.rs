use crate::*;

fn before_insert_recovery_reply(
    value: &PlanValue,
    token: String,
    mut recovered_diagnostic: PlanDiagnostic,
    start: usize,
    start_byte: usize,
) -> Reply {
    recovered_diagnostic.code = "parse.recovered.insert".into();
    recovered_diagnostic.primary_span = Some(ByteSpan {
        start: start_byte,
        end: start_byte,
    });
    recovered_diagnostic.action = Some(RecoveryAction::Insert {
        token: token.clone(),
    });
    recovered_diagnostic.fix = Some(MachineFix {
        span: ByteSpan {
            start: start_byte,
            end: start_byte,
        },
        replacement: token.clone(),
        applicable: true,
    });
    Reply {
        value: Some(value.clone()),
        offset: start,
        consumed: false,
        committed: false,
        recovered: true,
        callback_failed: false,
        resource_limited: false,
        diagnostics: vec![recovered_diagnostic],
    }
}

fn snapshot(reply: Reply) -> serde_json::Value {
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics
    ])
}

#[test]
fn insertion_preserves_existing_diagnostic_metadata_value_and_zero_width_flags() {
    let values = [
        PlanValue::Unit,
        PlanValue::Int(-1),
        PlanValue::Text("所有値".into()),
        PlanValue::List(vec![PlanValue::Int(3)]),
        PlanValue::Opaque {
            identity: "callable".into(),
            capability: "test.dynamic".into(),
        },
    ];
    for value in &values {
        for token in ["", ")", "雪", "\0", "\n", "a\"b"] {
            for start in [0, 1, 3, usize::MAX] {
                for start_byte in [0, 1, 7, usize::MAX] {
                    for severity in [
                        DiagnosticSeverity::Error,
                        DiagnosticSeverity::Warning,
                        DiagnosticSeverity::Info,
                    ] {
                        for depth in 0..4 {
                            let mut diagnostic = PlanDiagnostic::expected("元期待", 2);
                            diagnostic.code = "old.code".into();
                            diagnostic.severity = severity;
                            diagnostic.context = (0..depth)
                                .map(|i| Arc::<str>::from(format!("context{i}")))
                                .collect();
                            diagnostic.action = Some(RecoveryAction::Default {
                                value: PlanValue::Int(17),
                            });
                            diagnostic.fix = Some(MachineFix {
                                span: ByteSpan { start: 3, end: 9 },
                                replacement: "old.fix".into(),
                                applicable: false,
                            });
                            let actual = super::insert_recovery_reply(
                                value,
                                token,
                                diagnostic.clone(),
                                start,
                                start_byte,
                            );
                            let before = before_insert_recovery_reply(
                                value,
                                token.into(),
                                diagnostic,
                                start,
                                start_byte,
                            );
                            if let (PlanValue::Text(source), Some(PlanValue::Text(owned))) =
                                (value, &actual.value)
                            {
                                assert!(Arc::ptr_eq(source, owned));
                            }
                            assert_eq!(
                                snapshot(actual),
                                snapshot(before),
                                "{value:?}/{token:?}/{start}/{start_byte}/{severity:?}/{depth}"
                            );
                        }
                    }
                }
            }
        }
    }
}

fn before_delete_recovery_reply(
    value: &PlanValue,
    mut recovered_diagnostic: PlanDiagnostic,
    next: usize,
    start_byte: usize,
    end_byte: usize,
) -> Reply {
    let span = ByteSpan {
        start: start_byte,
        end: end_byte,
    };
    recovered_diagnostic.code = "parse.recovered.delete".into();
    recovered_diagnostic.primary_span = Some(span.clone());
    recovered_diagnostic.action = Some(RecoveryAction::Delete { span: span.clone() });
    recovered_diagnostic.fix = Some(MachineFix {
        span,
        replacement: String::new(),
        applicable: true,
    });
    Reply {
        value: Some(value.clone()),
        offset: next,
        consumed: true,
        committed: false,
        recovered: true,
        callback_failed: false,
        resource_limited: false,
        diagnostics: vec![recovered_diagnostic],
    }
}

#[test]
fn deletion_preserves_diagnostic_metadata_owned_value_byte_span_and_flags() {
    let values = [
        PlanValue::Unit,
        PlanValue::Int(-1),
        PlanValue::Text("所有値".into()),
        PlanValue::List(vec![PlanValue::Int(3)]),
        PlanValue::Opaque {
            identity: "callable".into(),
            capability: "test.dynamic".into(),
        },
    ];
    for value in &values {
        for next in [0, 1, 3, usize::MAX] {
            for start_byte in [0, 1, 7, usize::MAX] {
                for end_byte in [0, 2, 8, usize::MAX] {
                    for severity in [
                        DiagnosticSeverity::Error,
                        DiagnosticSeverity::Warning,
                        DiagnosticSeverity::Info,
                    ] {
                        for depth in 0..4 {
                            let mut diagnostic = PlanDiagnostic::expected("元期待", 2);
                            diagnostic.code = "old.code".into();
                            diagnostic.severity = severity;
                            diagnostic.context = (0..depth)
                                .map(|i| Arc::<str>::from(format!("context{i}")))
                                .collect();
                            diagnostic.action = Some(RecoveryAction::Default {
                                value: PlanValue::Int(17),
                            });
                            diagnostic.fix = Some(MachineFix {
                                span: ByteSpan { start: 3, end: 9 },
                                replacement: "old.fix".into(),
                                applicable: false,
                            });
                            let actual = super::delete_recovery_reply(
                                value,
                                diagnostic.clone(),
                                next,
                                start_byte,
                                end_byte,
                            );
                            let before = before_delete_recovery_reply(
                                value, diagnostic, next, start_byte, end_byte,
                            );
                            if let (PlanValue::Text(source), Some(PlanValue::Text(owned))) =
                                (value, &actual.value)
                            {
                                assert!(Arc::ptr_eq(source, owned));
                            }
                            assert_eq!(
                                snapshot(actual),
                                snapshot(before),
                                "{value:?}/{next}/{start_byte}/{end_byte}/{severity:?}/{depth}"
                            );
                        }
                    }
                }
            }
        }
    }
}
