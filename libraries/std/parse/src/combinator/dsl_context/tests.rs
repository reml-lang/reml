//! Compares state and ownership for DSL paths, parent paths, and diagnostics with the ten original methods.
use super::super::*;
#[test]
fn public_dsl_paths_and_diagnostics_preserve_empty_ids_duplicates_and_explicit_sources() {
    let mut state = ParseState::new("β\nx", RunConfig::default());
    assert!(state.current_dsl_id().is_none());
    assert!(state.current_embedded_parent_dsl_id().is_none());
    state.exit_dsl();
    state.exit_embedded_parent_dsl();
    assert!(state.current_embedded_parent_dsl_path().is_empty());
    state.enter_embedded_parent_dsl("親");
    state.enter_embedded_parent_dsl("子");
    state.enter_dsl("中間");
    state.enter_dsl("子");
    assert_eq!(state.current_embedded_parent_dsl_path(), ["親", "子"]);
    state.exit_dsl();
    assert_eq!(
        state.current_embedded_parent_dsl_path(),
        ["親", "子", "中間"]
    );
    state.enter_dsl("");
    assert_eq!(state.current_embedded_parent_dsl_path(), ["親", "子", ""]);
    state.push_diagnostic(ParseError::new("追加", state.input().position()));
    assert_eq!(state.diagnostics[0].source_dsl.as_deref(), Some(""));
    let mut explicit = ParseError::new("明示", state.input().position());
    explicit.source_dsl = Some("別".into());
    state.push_diagnostic(explicit);
    assert_eq!(state.diagnostics[1].source_dsl.as_deref(), Some("別"));
    let diagnostics = state.take_diagnostics();
    assert_eq!(diagnostics.len(), 2);
    assert!(state.diagnostics.is_empty());
    assert!(state.take_diagnostics().is_empty());
    assert_eq!(state.current_dsl_id(), Some(""));
    let mut supplied = vec!["new".to_string()];
    supplied.reserve(19);
    let pointer = supplied.as_ptr();
    let capacity = supplied.capacity();
    state.set_embedded_parent_dsl_path(supplied);
    assert_eq!(state.embedded_parent_dsl_stack.as_ptr(), pointer);
    assert_eq!(state.embedded_parent_dsl_stack.capacity(), capacity);
    assert_eq!(state.current_embedded_parent_dsl_path(), ["new", ""]);
    state.exit_embedded_parent_dsl();
    assert!(state.current_embedded_parent_dsl_id().is_none());
}
