//! Compares input, queue and stack updates, cloning, and diagnostic order with the original implementation and seven helpers.
use super::super::*;

fn before_layout_profile(state: &ParseState) -> Option<LayoutProfile> {
    state.layout_profile.clone()
}

fn before_set_layout_profile(state: &mut ParseState, layout: Option<LayoutProfile>) {
    state.layout_profile = layout;
    state.layout_pending.clear();
    state.layout_stack.clear();
    if matches!(state.layout_profile, Some(ref lp) if lp.offside) {
        state.layout_stack.push(0);
    }
}

fn before_layout_active(state: &ParseState) -> bool {
    matches!(state.layout_profile, Some(ref lp) if lp.offside)
}

fn before_layout_peek_token(state: &ParseState) -> Option<String> {
    state.layout_pending.front().cloned()
}

fn before_layout_pop_token(state: &mut ParseState) -> Option<String> {
    state.layout_pending.pop_front()
}

fn before_emit_layout_diagnostic(state: &mut ParseState, message: impl Into<String>) {
    let error = ParseError::new(message, state.input.position());
    state.push_diagnostic(error);
}

fn before_produce_layout_tokens(state: &mut ParseState) {
    if !before_layout_active(state) {
        return;
    }
    if !state.layout_pending.is_empty() {
        return;
    }
    let profile = match state.layout_profile.clone() {
        Some(p) => p,
        None => return,
    };

    // Emit pending dedents at EOF.
    if state.input.is_empty() {
        while state.layout_stack.len() > 1 {
            state.layout_stack.pop();
            state.layout_pending.push_back(profile.dedent_token.clone());
        }
        return;
    }

    // Consume the line break and emit a newline token.
    let remaining = state.input.remaining();
    let mut advanced_newline = false;
    if remaining.starts_with("\r\n") {
        let rest = state.input.advance(2);
        state.set_input(rest);
        advanced_newline = true;
    } else if remaining.starts_with('\n') {
        let rest = state.input.advance(1);
        state.set_input(rest);
        advanced_newline = true;
    }
    if advanced_newline && !(state.input.line() == 1 && state.input.byte_offset() == 0) {
        state
            .layout_pending
            .push_back(profile.newline_token.clone());
    }

    // Measure indentation at the start of the line and emit indent or dedent tokens.
    if state.input.column() == 1 {
        let (indent_width, mixed, consumed_bytes) =
            before_count_indent(state.input.remaining(), profile.allow_mixed_tabs);
        if mixed {
            before_emit_layout_diagnostic(state, "インデントにタブとスペースが混在しています");
        }
        if consumed_bytes > 0 {
            let rest = state.input.advance(consumed_bytes);
            state.set_input(rest);
        }
        let current = *state.layout_stack.last().unwrap_or(&0);
        if indent_width > current {
            state.layout_stack.push(indent_width);
            state.layout_pending.push_back(profile.indent_token.clone());
        } else if indent_width < current {
            while let Some(&top) = state.layout_stack.last() {
                if top > indent_width {
                    state.layout_stack.pop();
                    state.layout_pending.push_back(profile.dedent_token.clone());
                } else {
                    break;
                }
            }
        }
    }
}

fn before_count_indent(input: &str, allow_mixed_tabs: bool) -> (usize, bool, usize) {
    let mut spaces = 0usize;
    let mut tabs = 0usize;
    let mut consumed_bytes = 0usize;
    for (idx, ch) in input.char_indices() {
        match ch {
            ' ' => spaces += 1,
            '\t' => tabs += 1,
            _ => {
                consumed_bytes = idx;
                break;
            }
        }
    }
    if consumed_bytes == 0 {
        consumed_bytes = input.len();
    }
    let mixed = spaces > 0 && tabs > 0 && !allow_mixed_tabs;
    let width = spaces + tabs;
    (width, mixed, consumed_bytes)
}

fn test_layout(mode: usize) -> Option<LayoutProfile> {
    (mode != 0).then(|| LayoutProfile {
        indent_token: if mode == 3 { "⤴" } else { "<indent>" }.into(),
        dedent_token: "<dedent>".into(),
        newline_token: "<newline>".into(),
        offside: mode >= 2,
        allow_mixed_tabs: mode == 3,
    })
}
fn test_state(
    input: &str,
    mode: usize,
    pending: usize,
    stack: usize,
    offset: bool,
    dsl: bool,
) -> (ParseState, Arc<str>) {
    let source: Arc<str> = if offset {
        format!("γ\n{input}")
    } else {
        input.into()
    }
    .into();
    let cfg = RunConfig {
        packrat: true,
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    }
    .with_extension("parse", |mut e| {
        e.insert("cst".into(), json!(true));
        e
    });
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    if offset {
        state.set_input(state.input().advance("γ\n".len()));
    }
    before_set_layout_profile(&mut state, test_layout(mode));
    state.layout_pending = match pending {
        0 => VecDeque::new(),
        1 => ["<indent>", "tail"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        2 => ["⤴", ""].into_iter().map(str::to_owned).collect(),
        _ => ["", "<newline>"].into_iter().map(str::to_owned).collect(),
    };
    state.layout_stack = match stack {
        0 => vec![],
        1 => vec![0],
        2 => vec![0, 2, 4],
        3 => vec![0, 4, 2],
        4 => vec![3, 1],
        _ => vec![0, 1, 1],
    };
    if dsl {
        state.enter_dsl("保存元layout文脈");
    }
    (state, source)
}
fn projection(state: &ParseState, source: &Arc<str>) -> String {
    format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{}",
        state.input(),
        state.layout_profile,
        state.layout_pending,
        state.layout_stack,
        state.diagnostics,
        state.observer,
        state.cst_builder,
        state.observed_tokens,
        state.parser_invocations,
        state.backtrack_count,
        Arc::strong_count(source)
    )
}
fn producer_execute(
    before: bool,
    input: &str,
    mode: usize,
    pending: usize,
    stack: usize,
    offset: bool,
    dsl: bool,
) -> Vec<String> {
    let (mut state, source) = test_state(input, mode, pending, stack, offset, dsl);
    let mut snapshots = Vec::new();
    for _ in 0..3 {
        if before {
            before_produce_layout_tokens(&mut state);
        } else {
            state.produce_layout_tokens();
        }
        snapshots.push(projection(&state, &source));
        let peek = if before {
            before_layout_peek_token(&state)
        } else {
            state.layout_peek_token()
        };
        let pop = if before {
            before_layout_pop_token(&mut state)
        } else {
            state.layout_pop_token()
        };
        snapshots.push(format!("{peek:?}:{pop:?}:{}", projection(&state, &source)));
    }
    drop(state);
    snapshots.push(format!("end:{}", Arc::strong_count(&source)));
    snapshots
}
#[test]
fn layout_generation_preserves_early_rejection_eof_line_breaks_diagnostics_and_stack_order() {
    let mut count = 0;
    for input in [
        "",
        "x",
        "β",
        "😀",
        "  x",
        "\tβ",
        "\n  x",
        "\r\n \tβ",
        "\n",
        "\r",
        " \t",
        "\n  \nx",
    ] {
        for mode in 0..4 {
            for pending in 0..4 {
                for stack in 0..6 {
                    for offset in [false, true] {
                        for dsl in [false, true] {
                            assert_eq!(
                                producer_execute(false, input, mode, pending, stack, offset, dsl),
                                producer_execute(true, input, mode, pending, stack, offset, dsl),
                                "{input:?}/{mode}/{pending}/{stack}/{offset}/{dsl}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 4608);
}
struct MessageProbe {
    source: Arc<str>,
    events: Arc<Mutex<Vec<String>>>,
}
impl From<MessageProbe> for String {
    fn from(value: MessageProbe) -> Self {
        value
            .events
            .lock()
            .unwrap()
            .push(format!("into:{}", Arc::strong_count(&value.source)));
        "独立診断".into()
    }
}
fn model_execute(
    before: bool,
    mode: usize,
    pending: usize,
    dsl: bool,
) -> (Vec<String>, Vec<String>) {
    let (mut state, source) = test_state("\n \tβ", mode, pending, 2, true, dsl);
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut snapshots = vec![];
    let mut got = if before {
        before_layout_profile(&state)
    } else {
        state.layout_profile()
    };
    if let Some(p) = got.as_mut() {
        p.indent_token.push_str("返却cloneだけを変更");
    }
    snapshots.push(format!("{got:?}:{}", projection(&state, &source)));
    drop(got);
    for setting in [None, test_layout(1), test_layout(3)] {
        if before {
            before_set_layout_profile(&mut state, setting);
        } else {
            state.set_layout_profile(setting);
        }
        let active = if before {
            before_layout_active(&state)
        } else {
            state.layout_active()
        };
        let peek = if before {
            before_layout_peek_token(&state)
        } else {
            state.layout_peek_token()
        };
        let pop = if before {
            before_layout_pop_token(&mut state)
        } else {
            state.layout_pop_token()
        };
        let message = MessageProbe {
            source: Arc::clone(&source),
            events: Arc::clone(&events),
        };
        if before {
            before_emit_layout_diagnostic(&mut state, message);
        } else {
            state.emit_layout_diagnostic(message);
        }
        snapshots.push(format!(
            "{active}:{peek:?}:{pop:?}:{}",
            projection(&state, &source)
        ));
        state.layout_pending.push_back("後続未消費".into());
        state.layout_stack.push(9);
    }
    drop(state);
    snapshots.push(format!("end:{}", Arc::strong_count(&source)));
    let trace = events.lock().unwrap().clone();
    (snapshots, trace)
}
#[test]
fn layout_state_access_preserves_clone_reset_and_dsl_diagnostics() {
    let mut count = 0;
    for mode in 0..4 {
        for pending in 0..4 {
            for dsl in [false, true] {
                assert_eq!(
                    model_execute(false, mode, pending, dsl),
                    model_execute(true, mode, pending, dsl),
                    "{mode}/{pending}/{dsl}"
                );
                count += 1;
            }
        }
    }
    assert_eq!(count, 32);
}
#[test]
fn indentation_scan_preserves_utf8_prefix_fallback_and_mixed_whitespace_detection() {
    let inputs = [
        "",
        "x",
        "β",
        "😀",
        " ",
        "\t",
        " \t",
        "\t ",
        "  x",
        "\tβ",
        " \t😀",
        "\t \tβ",
        "\n",
        "\r\n",
        "\n  x",
        "\r \t",
        "　x",
        "\u{00a0}x",
        " x β",
        "\t\n",
        " \tx\n",
        "\t \t ",
        "    ",
        "\t\tβ",
        "x \t",
        "\0x",
    ];
    let mut count = 0;
    for input in inputs {
        for mixed in [false, true] {
            assert_eq!(
                count_indent(input, mixed),
                before_count_indent(input, mixed),
                "{input:?}/{mixed}"
            );
            count += 1;
        }
    }
    assert_eq!(count, 52);
}
