//! Builds parse-driver grammars with a narrow borrow of shared left-recursion state.
use super::parse_driver_lexer::{
    integer_literal_parser, lexpack_identifier, lexpack_number, lexpack_space_parser,
    lexpack_string, lexpack_value_parser, symbol_with_ws,
};
use reml_runtime::{parse as runtime_parse, run_config::LeftRecursionStrategy};
use std::sync::{Arc, Mutex};
/// Extracts the parse-driver input string.
pub(super) fn extract_parse_driver_input(source: &str) -> &str {
    if let Some(run_pos) = source.find("Parse.run(") {
        let tail = &source[run_pos..];
        if let Some(open_quote) = tail.find('"') {
            let after_quote = run_pos + open_quote + 1;
            if let Some(end_quote) = source[after_quote..].find('"') {
                return &source[after_quote..after_quote + end_quote];
            }
        }
    }
    source
}

/// Builds a simple arithmetic parser with a `label`.
pub(super) fn build_labelled_expr_parser(label: Option<&str>) -> runtime_parse::Parser<i32> {
    let int = integer_literal_parser();
    let plus = symbol_with_ws("+");
    let body = int
        .clone()
        .then(plus)
        .then(int)
        .map(|((lhs, _), rhs)| lhs.0 + rhs.0);
    let wrapped = if let Some(name) = label {
        runtime_parse::label(name.to_string(), body)
    } else {
        body
    };
    wrapped.skip_r(symbol_with_ws("").skip_r(runtime_parse::eof()))
}

/// Builds a simple syntax parser for lexpack basic.
pub(super) fn build_lexpack_basic_parser() -> runtime_parse::Parser<()> {
    let space = lexpack_space_parser();
    let identifier = runtime_parse::label("identifier", lexpack_identifier(space.clone()));
    let number = runtime_parse::label("number", lexpack_number(space.clone()));
    let string_lit = runtime_parse::label("string", lexpack_string(space.clone()));
    let value = lexpack_value_parser(identifier.clone(), number.clone(), string_lit.clone());

    let assign = identifier
        .clone()
        .then(runtime_parse::symbol(space.clone(), "="))
        .then(value)
        .then(runtime_parse::symbol(space.clone(), ";"))
        .map(|_| ());

    runtime_parse::preceded(space.clone(), assign)
        .many()
        .skip_r(space)
        .skip_r(runtime_parse::eof())
        .map(|_| ())
}

/// Builds a parser for checking the left-recursion guard.
pub(super) fn build_left_recursion_guard_parser() -> runtime_parse::Parser<i32> {
    let depth = Arc::new(Mutex::new(0usize));
    let slot: Arc<Mutex<Option<runtime_parse::Parser<i32>>>> = Arc::new(Mutex::new(None));
    let slot_inner = Arc::clone(&slot);
    let depth_inner = Arc::clone(&depth);
    let parser = runtime_parse::Parser::new(move |state| {
        parse_left_recursion(
            state,
            RecursionAccess {
                depth: &depth_inner,
                slot: &slot_inner,
            },
        )
    });
    *slot.lock().expect("left recursion parser slot") = Some(parser.clone());
    parser
}

/// Lets the callback borrow only the original `Arc` and `Mutex` state without taking ownership.
struct RecursionAccess<'a> {
    depth: &'a Mutex<usize>,
    slot: &'a Mutex<Option<runtime_parse::Parser<i32>>>,
}
fn parse_left_recursion(
    state: &mut runtime_parse::ParseState,
    access: RecursionAccess<'_>,
) -> runtime_parse::Reply<i32> {
    let mut current = access.depth.lock().expect("left recursion depth lock");
    if *current > 0 {
        return reject_left_recursion(state);
    }
    *current += 1;
    drop(current);
    let recursive = access
        .slot
        .lock()
        .expect("left recursion parser slot")
        .clone()
        .expect("left recursion parser initialized");
    let result = build_recursive_branch(&recursive).parse(state);
    let mut current = access.depth.lock().expect("left recursion depth lock");
    *current = current.saturating_sub(1);
    result
}
fn reject_left_recursion(state: &mut runtime_parse::ParseState) -> runtime_parse::Reply<i32> {
    if !matches!(state.run_config.left_recursion, LeftRecursionStrategy::Off) {
        state.record_left_recursion_guard();
    }
    runtime_parse::Reply::Err {
        error: runtime_parse::ParseError::new("left recursion", state.input().position()),
        consumed: false,
        committed: false,
    }
}
fn build_recursive_branch(recursive: &runtime_parse::Parser<i32>) -> runtime_parse::Parser<i32> {
    let plus = symbol_with_ws("+");
    let int = integer_literal_parser().map(|(value, _)| value);
    let branch = recursive
        .clone()
        .then(plus)
        .then(int.clone())
        .map(|((lhs, _), rhs)| lhs + rhs);
    branch.or(int)
}

#[cfg(test)]
#[path = "parse_driver_grammar_tests.rs"]
mod tests;
