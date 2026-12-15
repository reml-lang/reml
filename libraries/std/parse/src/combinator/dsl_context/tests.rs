//! Compares state and ownership for DSL paths, parent paths, and diagnostics with the ten original methods.
use super::super::*;
impl ParseState {
    fn before_enter_dsl(&mut self, dsl_id: &str) {
        self.dsl_stack.push(dsl_id.to_string());
    }
    fn before_exit_dsl(&mut self) {
        self.dsl_stack.pop();
    }
    fn before_current_dsl_id(&self) -> Option<&str> {
        self.dsl_stack.last().map(String::as_str)
    }
    fn before_enter_embedded_parent_dsl(&mut self, parent_id: &str) {
        self.embedded_parent_dsl_stack.push(parent_id.to_string());
    }
    fn before_exit_embedded_parent_dsl(&mut self) {
        self.embedded_parent_dsl_stack.pop();
    }
    fn before_current_embedded_parent_dsl_id(&self) -> Option<&str> {
        self.embedded_parent_dsl_stack.last().map(String::as_str)
    }
    fn before_current_embedded_parent_dsl_path(&self) -> Vec<String> {
        let mut path = self.embedded_parent_dsl_stack.clone();
        if let Some(current_dsl_id) = self.before_current_dsl_id() {
            if path.last().map(String::as_str) != Some(current_dsl_id) {
                path.push(current_dsl_id.to_string());
            }
        }
        path
    }
    fn before_set_embedded_parent_dsl_path(&mut self, path: Vec<String>) {
        self.embedded_parent_dsl_stack = path;
    }
    fn before_push_diagnostic(&mut self, mut error: ParseError) {
        if error.source_dsl.is_none() {
            if let Some(dsl_id) = self.before_current_dsl_id() {
                error.source_dsl = Some(dsl_id.to_string());
            }
        }
        self.diagnostics.push(error);
    }
    fn before_take_diagnostics(&mut self) -> Vec<ParseError> {
        std::mem::take(&mut self.diagnostics)
    }
}

fn view(state: &ParseState) -> String {
    format!(
        "{state:?}|dslcap={}|parentcap={}|diagcap={}|refs={}",
        state.dsl_stack.capacity(),
        state.embedded_parent_dsl_stack.capacity(),
        state.diagnostics.capacity(),
        Arc::strong_count(&state.input.source)
    )
}
fn cases() -> Vec<Vec<String>> {
    [
        vec![],
        vec![""],
        vec!["a"],
        vec!["β"],
        vec!["a", "b"],
        vec!["a", "a"],
        vec!["\0", "\n"],
        vec!["e\u{301}", "é"],
    ]
    .into_iter()
    .map(|v| v.into_iter().map(str::to_string).collect())
    .collect()
}
fn error(state: &ParseState, source: usize) -> ParseError {
    let mut error = ParseError::new("診断\0β", state.input().position())
        .with_code("dsl.context.fixture")
        .with_extension("unknown", json!({"a": [1,"β"],"b":false}));
    error.source_dsl = match source {
        0 => None,
        1 => Some(String::new()),
        2 => Some("固定".into()),
        _ => Some("β\0".into()),
    };
    error
}
fn exercise(
    before: bool,
    parents: &[String],
    stack: &[String],
    source: usize,
    input_index: usize,
    flags: usize,
    spare: bool,
) -> Vec<String> {
    let (text, start) = match input_index {
        0 => ("", 0),
        1 => ("β\nx\0", 0),
        2 => ("β\nx\0", 2),
        _ => ("β\nx\0", 5),
    };
    let source_arc: Arc<str> = Arc::from(text);
    let weak = Arc::downgrade(&source_arc);
    let mut cfg = RunConfig {
        profile: flags & 1 != 0,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":flags&2!=0}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_with_input(Input::from_arc_str(source_arc).advance(start), cfg);
    state.dsl_stack = stack.to_vec();
    state.embedded_parent_dsl_stack = parents.to_vec();
    if spare {
        state.dsl_stack.reserve(31);
        state.embedded_parent_dsl_stack.reserve(31);
        state.diagnostics.reserve(31);
    }
    state.recovered = true;
    state.layout_pending.push_back("保持".into());
    state.layout_stack.push(7);
    state
        .memo
        .insert((ParserId::from_raw(0x5e00_0001), 0), Box::new(3_u32));
    state
        .active_parsers
        .insert((ParserId::from_raw(0x5e00_0002), 0));
    state.parser_invocations = 9;
    state.backtrack_count = 8;
    state.budget_error = Some(ParseError::new("予算保持", state.input().position()));
    let mut events = Vec::new();
    for action in [
        0, 1, 2, 3, 0, 4, 0, 1, 5, 6, 0, 7, 8, 0, 5, 5, 6, 6, 1, 9, 0,
    ] {
        match action {
            0 => {
                let mut path = if before {
                    state.before_current_embedded_parent_dsl_path()
                } else {
                    state.current_embedded_parent_dsl_path()
                };
                events.push(format!("path:{path:?}:cap={}", path.capacity()));
                path.push("呼出側変更".into());
                if let Some(first) = path.first_mut() {
                    first.push_str("変更");
                }
                drop(path);
            }
            1 => {
                let error = error(&state, source);
                if before {
                    state.before_push_diagnostic(error);
                } else {
                    state.push_diagnostic(error);
                }
            }
            2 => {
                let value = if before {
                    state.before_current_dsl_id()
                } else {
                    state.current_dsl_id()
                };
                assert_eq!(
                    value.map(str::as_ptr),
                    state.dsl_stack.last().map(|value| value.as_ptr())
                );
                events.push(format!("dsl:{value:?}"));
            }
            3 => {
                if before {
                    state.before_enter_dsl("増β\0");
                } else {
                    state.enter_dsl("増β\0");
                }
            }
            4 => {
                if before {
                    state.before_enter_embedded_parent_dsl("親β");
                } else {
                    state.enter_embedded_parent_dsl("親β");
                }
            }
            5 => {
                if before {
                    state.before_exit_dsl();
                } else {
                    state.exit_dsl();
                }
            }
            6 => {
                if before {
                    state.before_exit_embedded_parent_dsl();
                } else {
                    state.exit_embedded_parent_dsl();
                }
            }
            7 => {
                let diagnostics = if before {
                    state.before_take_diagnostics()
                } else {
                    state.take_diagnostics()
                };
                events.push(format!(
                    "take:{diagnostics:?}:cap={}",
                    diagnostics.capacity()
                ));
                drop(diagnostics);
            }
            8 => {
                let mut path = vec!["差替".to_string(), "\0".to_string()];
                path.reserve(13);
                if before {
                    state.before_set_embedded_parent_dsl_path(path);
                } else {
                    state.set_embedded_parent_dsl_path(path);
                }
            }
            _ => {
                let value = if before {
                    state.before_current_embedded_parent_dsl_id()
                } else {
                    state.current_embedded_parent_dsl_id()
                };
                assert_eq!(
                    value.map(str::as_ptr),
                    state
                        .embedded_parent_dsl_stack
                        .last()
                        .map(|value| value.as_ptr())
                );
                events.push(format!("parent:{value:?}"));
            }
        }
        events.push(view(&state));
    }
    drop(state);
    assert_eq!(weak.strong_count(), 0);
    events
}
#[test]
fn dsl_context_methods_preserve_diagnostic_priority_stack_order_ownership_and_state() {
    let cases = cases();
    let mut pairs = 0;
    for parents in &cases {
        for stack in &cases {
            for source in 0..4 {
                for input in 0..4 {
                    for flags in 0..4 {
                        for spare in [false, true] {
                            assert_eq!(exercise(true,parents,stack,source,input,flags,spare),exercise(false,parents,stack,source,input,flags,spare),"parents={parents:?},stack={stack:?},source={source},input={input},flags={flags},spare={spare}");
                            pairs += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(pairs, 8192);
}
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
