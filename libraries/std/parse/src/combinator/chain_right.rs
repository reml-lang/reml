//! Stores right-associative operands and operators, folds in reverse, and restores the input cursor when required.
use super::{
    cut_here, fail, ok, span_from_inputs, BinaryOp, Input, ParseError, ParseState, Parser, Reply,
    Span,
};

type Rejected = (ParseError, bool, bool);

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    op: &Parser<BinaryOp<T>>,
    state: &mut ParseState,
) -> Reply<T> {
    let start_input = state.input().clone();
    state.set_input(start_input.clone());
    let first = match term.parse(state) {
        Reply::Ok {
            value,
            consumed,
            committed,
            rest,
            ..
        } => (value, consumed, committed, rest),
        err @ Reply::Err { .. } => return err,
    };
    let mut operands = initial(first.0);
    let mut operators: Vec<BinaryOp<T>> = Vec::new();
    let mut consumed_any = first.1;
    let mut committed_any = first.2;
    let mut current_input = first.3.clone();
    loop {
        state.set_input(current_input.clone());
        let step = step(op, term);
        match step.parse(state) {
            Reply::Ok {
                value: (f, rhs),
                consumed,
                committed,
                rest,
                ..
            } => {
                if !consumed {
                    return empty(&mut state.input, start_input, &current_input);
                }
                push((&mut operators, &mut operands), f, rhs);
                advance(
                    (&mut consumed_any, &mut committed_any),
                    &mut current_input,
                    committed,
                    &rest,
                );
            }
            Reply::Err {
                consumed,
                committed,
                error,
            } => {
                if consumed || committed {
                    return rejected(
                        &mut state.input,
                        start_input,
                        (error, consumed, committed),
                        committed_any,
                    );
                }
                break;
            }
        }
    }
    let result = fold(&mut operands, &mut operators);
    finish(
        &mut state.input,
        &start_input,
        current_input,
        result,
        (consumed_any, committed_any),
    )
}

#[inline(always)]
fn initial<T>(first: T) -> Vec<T> {
    vec![first]
}

#[inline(always)]
fn step<T: Clone + Send + Sync + 'static>(
    op: &Parser<BinaryOp<T>>,
    term: &Parser<T>,
) -> Parser<(BinaryOp<T>, T)> {
    op.clone()
        .spanned()
        .then(cut_here())
        .and_then(|((operator, span), ())| checked(operator, &span))
        .then(term.clone())
}

#[inline(always)]
fn checked<T: Clone + Send + Sync + 'static>(
    operator: BinaryOp<T>,
    span: &Span,
) -> Parser<BinaryOp<T>> {
    if span.start.byte == span.end.byte {
        fail("chain operator succeeded without consuming input")
    } else {
        ok(operator)
    }
}

#[inline(always)]
fn push<T>(stack: (&mut Vec<BinaryOp<T>>, &mut Vec<T>), f: BinaryOp<T>, rhs: T) {
    stack.0.push(f);
    stack.1.push(rhs);
}

#[inline(always)]
fn advance(
    flags: (&mut bool, &mut bool),
    current_input: &mut Input,
    committed: bool,
    rest: &Input,
) {
    *flags.0 = true;
    *flags.1 = *flags.1 || committed;
    *current_input = rest.clone();
}

#[inline]
fn empty<T>(input: &mut Input, start_input: Input, current_input: &Input) -> Reply<T> {
    let err = ParseError::new("繰り返し本体が空成功しました", current_input.position());
    *input = start_input;
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

#[inline]
fn rejected<T>(
    input: &mut Input,
    start_input: Input,
    rejected: Rejected,
    committed_any: bool,
) -> Reply<T> {
    let (error, consumed, committed) = rejected;
    *input = start_input;
    Reply::Err {
        error,
        consumed,
        committed: committed || committed_any,
    }
}

#[inline(always)]
fn fold<T>(operands: &mut Vec<T>, operators: &mut Vec<BinaryOp<T>>) -> T {
    let mut result = operands
        .pop()
        .expect("chainr1 で operands が空になることはありません");
    while let Some(lhs) = operands.pop() {
        if let Some(op_fn) = operators.pop() {
            result = (*op_fn)(lhs, result);
        }
    }
    result
}

#[inline]
fn finish<T>(
    input: &mut Input,
    start_input: &Input,
    current_input: Input,
    result: T,
    flags: (bool, bool),
) -> Reply<T> {
    let span = span_from_inputs(start_input, &current_input);
    *input = current_input.clone();
    Reply::Ok {
        value: result,
        span,
        consumed: flags.0,
        committed: flags.1,
        rest: current_input,
    }
}

#[cfg(test)]
mod tests;
