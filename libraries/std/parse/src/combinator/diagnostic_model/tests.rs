//! Independent copy of the original owned diagnostic model.
use super::super::*;
impl ParseError {
    fn before_new(message: impl Into<String>, position: InputPosition) -> Self {
        Self {
            message: message.into(),
            position,
            source_dsl: None,
            embedded_metadata: None,
            expected_tokens: Vec::new(),
            recover: None,
            fixits: Vec::new(),
            notes: Vec::new(),
            code: None,
            extensions: Map::new(),
        }
    }
    fn before_with_source_dsl(mut self, dsl_id: impl Into<String>) -> Self {
        self.source_dsl = Some(dsl_id.into());
        self
    }
    fn before_with_embedded_metadata(
        mut self,
        span: Span,
        parent_id: Option<String>,
        graph: EmbeddedDslGraph,
        mode: impl Into<String>,
        start: impl Into<String>,
        end: impl Into<String>,
    ) -> Self {
        self.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
            span,
            parent_id,
            graph,
            mode: mode.into(),
            start: start.into(),
            end: end.into(),
        });
        self
    }
    fn before_with_expected_tokens(
        mut self,
        tokens: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.expected_tokens
            .extend(tokens.into_iter().map(Into::into));
        self
    }
    fn before_with_recover(mut self, meta: RecoverMeta) -> Self {
        self.recover = Some(meta);
        self
    }
    fn before_with_fixit(mut self, fixit: ParseFixIt) -> Self {
        self.fixits.push(fixit);
        self
    }
    fn before_with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
    fn before_with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }
    fn before_with_extension(mut self, key: impl Into<String>, value: Value) -> Self {
        self.extensions.insert(key.into(), value);
        self
    }
}
impl ParseFixIt {
    fn before_to_json(&self) -> Value {
        match self {
            Self::InsertToken { token } => json!({
                "kind": "insert_token",
                "token": token,
            }),
        }
    }
}
impl RecoverAction {
    fn before_as_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Skip => "skip",
            Self::Insert => "insert",
            Self::Context => "context",
        }
    }
}
impl RecoverMeta {
    fn before_collect(action: RecoverAction) -> Self {
        Self {
            mode: Some("collect".into()),
            action: Some(action),
            sync: None,
            inserted: None,
            context: None,
        }
    }
    fn before_with_sync(mut self, sync: Option<String>) -> Self {
        self.sync = sync;
        self
    }
    fn before_with_inserted(mut self, inserted: impl Into<String>) -> Self {
        self.inserted = Some(inserted.into());
        self
    }
    fn before_with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
}
fn before_numeric_overflow_error(
    span: Span,
    digits: &str,
    info: NumericOverflowInfo,
    radix: u8,
) -> ParseError {
    let mut numeric = Map::new();
    numeric.insert("radix".into(), Value::from(radix));
    numeric.insert("target".into(), Value::String(info.target.clone()));
    numeric.insert("min".into(), Value::String(info.min.clone()));
    numeric.insert("max".into(), Value::String(info.max.clone()));
    ParseError::new(format!("numeric overflow: {digits}"), span.start)
        .with_code("parser.number.overflow")
        .with_note(format!("min: {}", info.min))
        .with_note(format!("max: {}", info.max))
        .with_extension("numeric", Value::Object(numeric))
}
fn before_numeric_parse_error(span: Span, repr: &str, cause: impl Into<String>) -> ParseError {
    let mut numeric = Map::new();
    numeric.insert("cause".into(), Value::String(cause.into()));
    ParseError::new(format!("invalid numeric literal: {repr}"), span.start)
        .with_code("parser.number.invalid")
        .with_extension("numeric", Value::Object(numeric))
}
#[test]
fn parse_fixit_projects_losslessly_to_shared_diagnostic() {
    let error = ParseError::new(
        "missing token",
        InputPosition {
            byte: 4,
            line: 2,
            column: 3,
        },
    )
    .with_fixit(ParseFixIt::InsertToken { token: ")".into() });
    let diagnostic = error.to_guard_diagnostic();
    assert_eq!(diagnostic.audit_metadata["parser.fixits.count"], 1);
    assert_eq!(diagnostic.extensions["fixits"][0]["kind"], "insert_token");
    assert_eq!(diagnostic.extensions["fixits"][0]["token"], ")");
}
fn compare(old: &ParseError, current: &ParseError) {
    assert_eq!(old, current);
    assert_eq!(
        format!("{:?}", old.to_guard_diagnostic()),
        format!("{:?}", current.to_guard_diagnostic())
    );
}
#[test]
fn diagnostic_builders_preserve_field_order_duplicates_and_ownership() {
    for text in ["", "β\0", "同じ", " a "] {
        for action in [
            RecoverAction::Default,
            RecoverAction::Skip,
            RecoverAction::Insert,
            RecoverAction::Context,
        ] {
            for flags in 0..8 {
                let position = InputPosition {
                    byte: flags,
                    line: 0,
                    column: usize::MAX,
                };
                let span = Span::new(
                    position,
                    InputPosition {
                        byte: 0,
                        line: 7,
                        column: 8,
                    },
                );
                let mut old = ParseError::before_new(text, position);
                let mut current = ParseError::new(text, position);
                compare(&old, &current);
                old = old.before_with_source_dsl(text);
                current = current.with_source_dsl(text);
                compare(&old, &current);
                let parent = if flags & 1 == 0 {
                    None
                } else {
                    Some(text.into())
                };
                let graph = EmbeddedDslGraph::from_parent_path(&["root".into(), text.into()], "子");
                old = old.before_with_embedded_metadata(
                    span.clone(),
                    parent.clone(),
                    graph.clone(),
                    text,
                    "始",
                    "終",
                );
                current = current.with_embedded_metadata(span, parent, graph, text, "始", "終");
                compare(&old, &current);
                old = old.before_with_expected_tokens([text, "", text]);
                current = current.with_expected_tokens([text, "", text]);
                old = old.before_with_expected_tokens([text]);
                current = current.with_expected_tokens([text]);
                assert_eq!(current.expected_tokens, vec![text, "", text, text]);
                compare(&old, &current);
                let sync = if flags & 2 == 0 {
                    None
                } else {
                    Some(text.into())
                };
                let old_meta = RecoverMeta::before_collect(action.clone())
                    .before_with_sync(sync.clone())
                    .before_with_inserted(text)
                    .before_with_context(text);
                let meta = RecoverMeta::collect(action.clone())
                    .with_sync(sync)
                    .with_inserted(text)
                    .with_context(text);
                assert_eq!(old_meta, meta);
                assert_eq!(action.before_as_str(), action.as_str());
                old = old.before_with_recover(old_meta);
                current = current.with_recover(meta);
                compare(&old, &current);
                let fix = ParseFixIt::InsertToken { token: text.into() };
                assert_eq!(fix.before_to_json(), fix.to_json());
                assert_eq!(fix.to_json(), json!({"kind":"insert_token","token":text}));
                old = old
                    .before_with_fixit(fix.clone())
                    .before_with_note(text)
                    .before_with_code("diagnostic-model.fixture")
                    .before_with_extension("custom", json!([text, flags]));
                current = current
                    .with_fixit(fix)
                    .with_note(text)
                    .with_code("diagnostic-model.fixture")
                    .with_extension("custom", json!([text, flags]));
                compare(&old, &current);
                old = old
                    .before_with_note(text)
                    .before_with_extension("custom", json!(null));
                current = current
                    .with_note(text)
                    .with_extension("custom", json!(null));
                compare(&old, &current);
                assert_eq!(current.notes, vec![text, text]);
                assert_eq!(current.extensions["custom"], Value::Null);
            }
        }
    }
}
#[test]
fn numeric_diagnostics_preserve_legacy_payload_positions_codes_and_notes_for_each_radix() {
    let mut cases = 0;
    for radix in 0..=u8::MAX {
        for text in ["", "β\0", "-0", " "] {
            let span = Span::new(
                InputPosition {
                    byte: radix as usize,
                    line: 0,
                    column: usize::MAX,
                },
                InputPosition {
                    byte: 0,
                    line: 7,
                    column: 1,
                },
            );
            let info = NumericOverflowInfo {
                min: format!("最小{text}"),
                max: format!("最大{text}"),
                target: text.into(),
            };
            let old = before_numeric_overflow_error(span.clone(), text, info.clone(), radix);
            let current = numeric_overflow_error(span.clone(), text, info, radix);
            compare(&old, &current);
            assert_eq!(current.position, span.start);
            assert_eq!(current.code, Some("parser.number.overflow"));
            assert_eq!(
                current.extensions["numeric"],
                json!({"radix":radix,"target":text,"min":format!("最小{text}"),"max":format!("最大{text}")})
            );
            assert_eq!(
                current.notes,
                vec![format!("min: 最小{text}"), format!("max: 最大{text}")]
            );
            let old = before_numeric_parse_error(span.clone(), text, text);
            let current = numeric_parse_error(span.clone(), text, text);
            compare(&old, &current);
            assert_eq!(current.code, Some("parser.number.invalid"));
            assert_eq!(current.extensions["numeric"], json!({"cause":text}));
            cases += 1;
        }
    }
    assert_eq!(cases, 1024);
}
struct Converted {
    label: &'static str,
    value: String,
    events: Arc<Mutex<Vec<String>>>,
}
impl From<Converted> for String {
    fn from(mut value: Converted) -> Self {
        value
            .events
            .lock()
            .unwrap()
            .push(format!("into-{}", value.label));
        std::mem::take(&mut value.value)
    }
}
impl Drop for Converted {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop-{}", self.label));
    }
}
fn conversion(label: &'static str, events: &Arc<Mutex<Vec<String>>>) -> Converted {
    let mut value = String::with_capacity(32);
    value.push_str(label);
    Converted {
        label,
        value,
        events: events.clone(),
    }
}
#[test]
fn diagnostic_model_transfers_owned_strings_and_graphs_in_order() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let position = InputPosition {
        byte: 0,
        line: 0,
        column: 0,
    };
    let message = conversion("message", &events);
    let pointer = message.value.as_ptr();
    let mut error = ParseError::new(message, position);
    assert_eq!(error.message.as_ptr(), pointer);
    assert_eq!(error.message.capacity(), 32);
    let source = conversion("source", &events);
    let pointer = source.value.as_ptr();
    error = error.with_source_dsl(source);
    assert_eq!(error.source_dsl.as_ref().unwrap().as_ptr(), pointer);
    let mut graph = EmbeddedDslGraph::from_parent_path(&[], "root");
    graph.path.reserve(32);
    let graph_pointer = graph.path.as_ptr();
    let graph_cap = graph.path.capacity();
    let mode = conversion("mode", &events);
    let mode_pointer = mode.value.as_ptr();
    let start = conversion("start", &events);
    let start_pointer = start.value.as_ptr();
    let end = conversion("end", &events);
    let end_pointer = end.value.as_ptr();
    error =
        error.with_embedded_metadata(Span::new(position, position), None, graph, mode, start, end);
    let meta = error.embedded_metadata.as_ref().unwrap();
    assert_eq!(
        (meta.graph.path.as_ptr(), meta.graph.path.capacity()),
        (graph_pointer, graph_cap)
    );
    assert_eq!(meta.mode.as_ptr(), mode_pointer);
    assert_eq!(meta.start.as_ptr(), start_pointer);
    assert_eq!(meta.end.as_ptr(), end_pointer);
    let a = conversion("a", &events);
    let a_pointer = a.value.as_ptr();
    let b = conversion("b", &events);
    let b_pointer = b.value.as_ptr();
    error = error.with_expected_tokens([a, b]);
    assert_eq!(error.expected_tokens[0].as_ptr(), a_pointer);
    assert_eq!(error.expected_tokens[1].as_ptr(), b_pointer);
    error = error
        .with_note(conversion("note", &events))
        .with_extension(conversion("key", &events), json!(true));
    assert_eq!(error.notes, vec!["note"]);
    assert_eq!(error.extensions["key"], json!(true));
    let _invalid = numeric_parse_error(
        Span::new(position, position),
        "repr",
        conversion("cause", &events),
    );
    let expected: Vec<_> = [
        "message", "source", "mode", "start", "end", "a", "b", "note", "key", "cause",
    ]
    .into_iter()
    .flat_map(|label| [format!("into-{label}"), format!("drop-{label}")])
    .collect();
    assert_eq!(*events.lock().unwrap(), expected);
    assert!(std::any::type_name::<ParseError>().contains("parse::combinator::ParseError"));
    assert!(std::any::type_name::<RecoverMeta>().contains("parse::combinator::RecoverMeta"));
}
