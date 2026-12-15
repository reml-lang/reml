//! Uses the original implementation to compare extension precedence and DSL metadata.
use super::super::*;

impl ParseError {
    /// Converts to `GuardDiagnostic`.
    fn before_to_guard_diagnostic(&self) -> GuardDiagnostic {
        let mut extensions = Map::new();
        let mut audit_metadata = Map::new();
        extensions.insert(
            "parser.position".into(),
            Value::Object({
                let mut obj = Map::new();
                obj.insert("byte".into(), Value::from(self.position.byte as u64));
                obj.insert("line".into(), Value::from(self.position.line as u64));
                obj.insert("column".into(), Value::from(self.position.column as u64));
                obj
            }),
        );
        if !self.expected_tokens.is_empty() {
            extensions.insert(
                "parser.syntax.expected_tokens".into(),
                Value::Array(
                    self.expected_tokens
                        .iter()
                        .cloned()
                        .map(Value::from)
                        .collect(),
                ),
            );
            audit_metadata.insert(
                "parser.syntax.expected_tokens.count".into(),
                Value::from(self.expected_tokens.len() as u64),
            );
        }
        if let Some(recover) = &self.recover {
            let mut recover_payload = Map::new();
            if let Some(mode) = recover.mode.as_ref() {
                recover_payload.insert("mode".into(), Value::String(mode.clone()));
            }
            if let Some(action) = recover.action.as_ref() {
                recover_payload.insert("action".into(), Value::String(action.as_str().into()));
            }
            if let Some(sync) = recover.sync.as_ref() {
                recover_payload.insert("sync".into(), Value::String(sync.clone()));
            }
            if let Some(inserted) = recover.inserted.as_ref() {
                recover_payload.insert("inserted".into(), Value::String(inserted.clone()));
            }
            if let Some(context) = recover.context.as_ref() {
                recover_payload.insert("context".into(), Value::String(context.clone()));
            }
            if !recover_payload.is_empty() {
                extensions.insert("recover".into(), Value::Object(recover_payload));
            }
        }
        if !self.fixits.is_empty() {
            extensions.insert(
                "fixits".into(),
                Value::Array(self.fixits.iter().map(ParseFixIt::to_json).collect()),
            );
            audit_metadata.insert(
                "parser.fixits.count".into(),
                Value::from(self.fixits.len() as u64),
            );
        }
        for (key, value) in &self.extensions {
            if !extensions.contains_key(key) {
                extensions.insert(key.clone(), value.clone());
            }
        }

        let mut diagnostic = GuardDiagnostic {
            code: self.code.unwrap_or(if self.expected_tokens.is_empty() {
                "parser.syntax.error"
            } else {
                "parser.syntax.expected_tokens"
            }),
            domain: "parser",
            severity: DiagnosticSeverity::Error,
            message: self.message.clone(),
            notes: self
                .notes
                .iter()
                .cloned()
                .map(DiagnosticNote::plain)
                .collect(),
            extensions,
            audit_metadata,
        };
        if let Some(source_dsl) = self.source_dsl.as_deref() {
            let embedded_span = self
                .embedded_metadata
                .as_ref()
                .map(|metadata| metadata.span.clone())
                .unwrap_or_else(|| Span::new(self.position, self.position));
            apply_dsl_metadata(
                &mut diagnostic,
                source_dsl,
                self.embedded_metadata
                    .as_ref()
                    .and_then(|metadata| metadata.parent_id.as_deref()),
                &self
                    .embedded_metadata
                    .as_ref()
                    .map(|metadata| metadata.graph.clone())
                    .unwrap_or_else(|| EmbeddedDslGraph::from_parent_path(&[], source_dsl)),
                embedded_span,
            );
        }
        if let Some(metadata) = &self.embedded_metadata {
            diagnostic.audit_metadata.insert(
                "dsl.embedding.mode".into(),
                Value::String(metadata.mode.clone()),
            );
            diagnostic.audit_metadata.insert(
                "dsl.embedding.start".into(),
                Value::String(metadata.start.clone()),
            );
            diagnostic.audit_metadata.insert(
                "dsl.embedding.end".into(),
                Value::String(metadata.end.clone()),
            );
            if let Some(Value::Object(dsl_extension)) = diagnostic.extensions.get_mut("dsl") {
                dsl_extension.insert(
                    "embedding_mode".into(),
                    Value::String(metadata.mode.clone()),
                );
                dsl_extension.insert(
                    "embedding_start".into(),
                    Value::String(metadata.start.clone()),
                );
                dsl_extension.insert("embedding_end".into(), Value::String(metadata.end.clone()));
            }
        }
        diagnostic
    }
}

#[test]
fn guard_projection_preserves_extension_priority_and_dsl_recovery_boundaries() {
    let position = InputPosition {
        byte: 7,
        line: 3,
        column: 2,
    };
    let mut cases = 0;
    for expected in [false, true] {
        for recover in 0..8 {
            for fixits in [false, true] {
                for source in [false, true] {
                    for metadata in [false, true] {
                        for custom_dsl in 0..3 {
                            for code in [false, true] {
                                for collisions in [false, true] {
                                    let mut error = ParseError::new("診断β", position);
                                    error.notes = vec!["一つ目".into(), "二つ目".into()];
                                    if expected {
                                        error.expected_tokens =
                                            vec!["β".into(), "β".into(), "終端".into()];
                                    }
                                    if code {
                                        error.code = Some("fixture.explicit");
                                    }
                                    error.recover = match recover {
                                        0 => None,
                                        1 => Some(RecoverMeta {
                                            mode: None,
                                            action: None,
                                            sync: None,
                                            inserted: None,
                                            context: None,
                                        }),
                                        2 => Some(RecoverMeta {
                                            mode: Some(String::new()),
                                            action: None,
                                            sync: None,
                                            inserted: None,
                                            context: None,
                                        }),
                                        3 => Some(RecoverMeta {
                                            mode: None,
                                            action: None,
                                            sync: Some(";".into()),
                                            inserted: Some("}".into()),
                                            context: Some("文脈".into()),
                                        }),
                                        _ => Some(
                                            RecoverMeta::collect(match recover {
                                                4 => RecoverAction::Default,
                                                5 => RecoverAction::Skip,
                                                6 => RecoverAction::Insert,
                                                _ => RecoverAction::Context,
                                            })
                                            .with_sync(Some(";".into()))
                                            .with_inserted("}")
                                            .with_context("文脈"),
                                        ),
                                    };
                                    if fixits {
                                        error.fixits = vec![
                                            ParseFixIt::InsertToken { token: "β".into() },
                                            ParseFixIt::InsertToken { token: "}".into() },
                                        ];
                                    }
                                    if source {
                                        error.source_dsl = Some("child".into());
                                    }
                                    if metadata {
                                        error.embedded_metadata =
                                            Some(EmbeddedDiagnosticMetadata {
                                                span: Span::new(
                                                    position,
                                                    InputPosition {
                                                        byte: 11,
                                                        line: 4,
                                                        column: 1,
                                                    },
                                                ),
                                                parent_id: Some("parent".into()),
                                                graph: EmbeddedDslGraph::from_parent_path(
                                                    &["parent".into()],
                                                    "child",
                                                ),
                                                mode: "serialized".into(),
                                                start: "{".into(),
                                                end: "}".into(),
                                            });
                                    }
                                    if custom_dsl == 1 {
                                        error.extensions.insert("dsl".into(), json!("scalar"));
                                    }
                                    if custom_dsl == 2 {
                                        error.extensions.insert(
                                            "dsl".into(),
                                            json!({"embedding_mode":"collision","custom":17}),
                                        );
                                    }
                                    error
                                        .extensions
                                        .insert("fixture.custom".into(), json!({"順":[2,1]}));
                                    if collisions {
                                        for key in [
                                            "parser.position",
                                            "parser.syntax.expected_tokens",
                                            "recover",
                                            "fixits",
                                        ] {
                                            error.extensions.insert(key.into(), json!("collision"));
                                        }
                                    }
                                    let old = error.before_to_guard_diagnostic();
                                    let current = error.to_guard_diagnostic();
                                    assert_eq!(current.code, old.code);
                                    assert_eq!(current.domain, old.domain);
                                    assert_eq!(
                                        format!("{:?}", current.severity),
                                        format!("{:?}", old.severity)
                                    );
                                    assert_eq!(current.message, old.message);
                                    assert_eq!(
                                        current
                                            .notes
                                            .iter()
                                            .map(|n| &n.message)
                                            .collect::<Vec<_>>(),
                                        old.notes.iter().map(|n| &n.message).collect::<Vec<_>>()
                                    );
                                    assert_eq!(current.extensions, old.extensions);
                                    assert_eq!(current.audit_metadata, old.audit_metadata);
                                    cases += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 1536);
}
