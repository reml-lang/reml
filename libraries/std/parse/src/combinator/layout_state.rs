//! Keeps layout data directly on State and handles input, queue, and stack updates and pure layout operations.
use super::{count_indent, Input, InputPosition, LayoutProfile, ParseError, ParseState, VecDeque};

/// The caller owns the sole profile clone. Check for an empty queue before cloning.
#[inline(always)]
pub(super) fn produce(state: &mut ParseState) {
    if !state.layout_active() {
        return;
    }
    if !state.layout_pending.is_empty() {
        return;
    }
    let profile = match state.layout_profile.clone() {
        Some(p) => p,
        None => return,
    };
    if state.input.is_empty() {
        drain_eof(
            &mut state.layout_stack,
            &mut state.layout_pending,
            &profile.dedent_token,
        );
        return;
    }
    consume_newline(
        &mut state.input,
        &mut state.layout_pending,
        &profile.newline_token,
    );
    produce_indentation(state, &profile);
}

#[inline(always)]
fn drain_eof(stack: &mut Vec<usize>, pending: &mut VecDeque<String>, dedent: &str) {
    while stack.len() > 1 {
        stack.pop();
        pending.push_back(dedent.to_owned());
    }
}

/// The old set_input only assigned the field. Preserve the order of advancing and releasing the old input.
#[inline(always)]
fn consume_newline(input: &mut Input, pending: &mut VecDeque<String>, newline: &str) {
    let remaining = input.remaining();
    let mut advanced_newline = false;
    if remaining.starts_with("\r\n") {
        let rest = input.advance(2);
        *input = rest;
        advanced_newline = true;
    } else if remaining.starts_with('\n') {
        let rest = input.advance(1);
        *input = rest;
        advanced_newline = true;
    }
    if advanced_newline && !(input.line() == 1 && input.byte_offset() == 0) {
        pending.push_back(newline.to_owned());
    }
}

/// State adds DSL context to diagnostics, preserving the order of diagnostic, input advance, and stack updates.
#[inline(always)]
fn produce_indentation(state: &mut ParseState, profile: &LayoutProfile) {
    if state.input.column() == 1 {
        let (indent_width, mixed, consumed_bytes) =
            count_indent(state.input.remaining(), profile.allow_mixed_tabs);
        if mixed {
            state.emit_layout_diagnostic("インデントにタブとスペースが混在しています");
        }
        advance_indent(&mut state.input, consumed_bytes);
        update_stack(
            &mut state.layout_stack,
            &mut state.layout_pending,
            indent_width,
            &profile.indent_token,
            &profile.dedent_token,
        );
    }
}

#[inline(always)]
fn advance_indent(input: &mut Input, consumed_bytes: usize) {
    if consumed_bytes > 0 {
        let rest = input.advance(consumed_bytes);
        *input = rest;
    }
}

#[inline(always)]
fn update_stack(
    stack: &mut Vec<usize>,
    pending: &mut VecDeque<String>,
    width: usize,
    indent: &str,
    dedent: &str,
) {
    let current = *stack.last().unwrap_or(&0);
    if width > current {
        stack.push(width);
        pending.push_back(indent.to_owned());
    } else if width < current {
        while let Some(&top) = stack.last() {
            if top > width {
                stack.pop();
                pending.push_back(dedent.to_owned());
            } else {
                break;
            }
        }
    }
}

#[inline(always)]
pub(super) fn profile(profile: &Option<LayoutProfile>) -> Option<LayoutProfile> {
    profile.clone()
}

#[inline(always)]
pub(super) fn set_profile(
    profile: &mut Option<LayoutProfile>,
    pending: &mut VecDeque<String>,
    stack: &mut Vec<usize>,
    layout: Option<LayoutProfile>,
) {
    *profile = layout;
    pending.clear();
    stack.clear();
    if matches!(*profile,Some(ref lp) if lp.offside) {
        stack.push(0);
    }
}

#[inline(always)]
pub(super) fn active(profile: &Option<LayoutProfile>) -> bool {
    matches!(*profile,Some(ref lp) if lp.offside)
}

#[inline(always)]
pub(super) fn peek(pending: &VecDeque<String>) -> Option<String> {
    pending.front().cloned()
}

#[inline(always)]
pub(super) fn pop(pending: &mut VecDeque<String>) -> Option<String> {
    pending.pop_front()
}

#[inline(always)]
pub(super) fn diagnostic(message: impl Into<String>, position: InputPosition) -> ParseError {
    ParseError::new(message, position)
}

/// Scans once and preserves the original fallback to the input length when idx is zero.
#[inline(always)]
pub(super) fn scan_indent(input: &str, allow_mixed_tabs: bool) -> (usize, bool, usize) {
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

#[cfg(test)]
mod tests;
