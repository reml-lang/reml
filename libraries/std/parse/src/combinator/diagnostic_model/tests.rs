//! Independent copy of the original owned diagnostic model.
use super::super::*;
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
