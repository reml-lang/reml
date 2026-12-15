//! Borrowed native predicate calls, character scanning, minimum widths, and owned tokens.
use super::{
    box_string_from_str, dec_ref, next_plan_identity, parser_into_ptr_with_plan,
    primitive_runtime_plan, reml_box_char, reml_call, reml_parse_parser_t, reml_unbox_bool,
    OwnedClosurePtr, ParseValue,
};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::{CallbackRef, PlanNode, ValueKind};
use std::ffi::c_void;

/// Calls the predicate on one character.
fn call_predicate(predicate: *mut c_void, ch: char) -> bool {
    if predicate.is_null() {
        return false;
    }
    let arg = unsafe { reml_box_char(ch as u32) };
    let mut argv = [arg];
    let result = unsafe { reml_call(predicate, 1, argv.as_mut_ptr()) };
    let ok = if result.is_null() {
        false
    } else {
        unsafe { reml_unbox_bool(result) }
    };
    unsafe {
        dec_ref(arg);
        if !result.is_null() {
            dec_ref(result);
        }
    }
    ok
}

/// Tests and consumes one character when the predicate succeeds.
///
/// # Notes
///
/// - Returns null if `_pred` is null.
#[no_mangle]
pub extern "C" fn reml_std_parse_satisfy_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| parse_satisfy(state, &pred));
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::Satisfy {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        expected: "satisfy predicate".into(),
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

/// Consumes input while the predicate stays true.
///
/// # Notes
///
/// - Returns null if `_pred` is null.
#[no_mangle]
pub extern "C" fn reml_std_parse_take_while_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| parse_predicate_prefix(state, &pred, false));
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::TakeWhile {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        min: 0,
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

/// Returns a `take_while` parser that must consume at least one character.
///
/// # Notes
///
/// - Returns null if `_pred` is null.
#[no_mangle]
pub extern "C" fn reml_std_parse_take_while1_v1(_pred: *mut c_void) -> *mut reml_parse_parser_t {
    if _pred.is_null() {
        return std::ptr::null_mut();
    }
    let callback = OwnedClosurePtr::from_borrowed(_pred);
    let pred = callback.clone();
    let parser = Parser::new(move |state| parse_predicate_prefix(state, &pred, true));
    let identity = next_plan_identity("runtime-predicate");
    let mut plan = primitive_runtime_plan(PlanNode::TakeWhile {
        callback: CallbackRef::OpaqueClosure {
            identity: identity.clone(),
            capability: "parse.callback.opaque".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        min: 1,
    });
    plan.insert_callback(identity, callback);
    parser_into_ptr_with_plan(parser, plan)
}

fn parse_satisfy(state: &mut ParseState, pred: &OwnedClosurePtr) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let mut chars = start_input.remaining().char_indices();
    let Some((_, ch)) = chars.next() else {
        return Reply::Err {
            error: ParseError::new("satisfy: 入力がありません", start_input.position()),
            consumed: false,
            committed: false,
        };
    };
    if call_predicate(pred.as_ptr(), ch) {
        finish_satisfied_character(state, &start_input, ch)
    } else {
        Reply::Err {
            error: ParseError::new("satisfy: 条件に一致しません", start_input.position()),
            consumed: false,
            committed: false,
        }
    }
}

fn finish_satisfied_character(
    state: &mut ParseState,
    start_input: &Input,
    ch: char,
) -> Reply<ParseValue> {
    let rest = start_input.advance(ch.len_utf8());
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: ParseValue(unsafe { reml_box_char(ch as u32) }),
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn parse_predicate_prefix(
    state: &mut ParseState,
    pred: &OwnedClosurePtr,
    required: bool,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let end = scan_predicate_end(start_input.remaining(), pred);
    if required && end == 0 {
        return Reply::Err {
            error: ParseError::new("takeWhile1: 1 文字以上が必要です", start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    if required {
        finish_required_prefix(state, &start_input, end)
    } else {
        finish_optional_prefix(state, &start_input, end)
    }
}

fn scan_predicate_end(remaining: &str, pred: &OwnedClosurePtr) -> usize {
    let mut end = 0usize;
    for (idx, ch) in remaining.char_indices() {
        if call_predicate(pred.as_ptr(), ch) {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    end
}

fn finish_optional_prefix(
    state: &mut ParseState,
    start_input: &Input,
    end: usize,
) -> Reply<ParseValue> {
    let token = &start_input.remaining()[..end];
    let boxed = box_string_from_str(token);
    let rest = start_input.advance(end);
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: boxed,
        span,
        consumed: end > 0,
        committed: false,
        rest,
    }
}

fn finish_required_prefix(
    state: &mut ParseState,
    start_input: &Input,
    end: usize,
) -> Reply<ParseValue> {
    let rest = start_input.advance(end);
    let span = start_input.span_to(&rest);
    let token = &start_input.remaining()[..end];
    let boxed = box_string_from_str(token);
    state.set_input(rest.clone());
    Reply::Ok {
        value: boxed,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

#[cfg(test)]
#[path = "predicate_parsers_tests.rs"]
mod tests;
