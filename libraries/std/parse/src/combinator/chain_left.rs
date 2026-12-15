//! Advances left-associative chains using the parser, cursor, accumulator, and terminator.
use super::{
    cut_here, fail, ok, BinaryOp, Input, InputPosition, ParseError, ParseState, Parser, Reply, Span,
};

type Accepted<T> = (T, InputPosition, bool, bool);
type Rejected = (ParseError, bool, bool);

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    op: &Parser<BinaryOp<T>>,
    state: &mut ParseState,
) -> Reply<T> {
    let start_input = state.input().clone();
    let mut current_input = start_input.clone();
    state.set_input(current_input.clone());
    let reply = match term.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            initial(&mut current_input, &rest);
            (value, span, consumed, committed)
        }
        err @ Reply::Err { .. } => {
            state.set_input(start_input);
            return err;
        }
    };
    let mut acc = reply.0;
    let mut acc_span = reply.1;
    let mut any_consumed = reply.2;
    let mut any_committed = reply.3;
    loop {
        let iter_input = current_input.clone();
        state.set_input(iter_input.clone());
        let step = step(op, term);
        match step.parse(state) {
            Reply::Ok {
                value: (f, rhs),
                span: rhs_span,
                consumed,
                committed,
                rest,
            } => {
                if !consumed {
                    return empty(&mut state.input, start_input, &iter_input);
                }
                acc = combine(&f, acc, rhs);
                advance(
                    &mut acc_span,
                    (&mut any_consumed, &mut any_committed),
                    &mut current_input,
                    rhs_span.end,
                    committed,
                    &rest,
                );
            }
            Reply::Err {
                consumed,
                committed,
                error,
            } => {
                return finish(
                    &mut state.input,
                    iter_input,
                    start_input,
                    current_input,
                    (acc, acc_span.start, any_consumed, any_committed),
                    (error, consumed, committed),
                    step,
                );
            }
        }
    }
}

#[inline(always)]
fn initial(current_input: &mut Input, rest: &Input) {
    *current_input = rest.clone();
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
fn combine<T>(f: &BinaryOp<T>, acc: T, rhs: T) -> T {
    (**f)(acc, rhs)
}

#[inline(always)]
fn advance(
    span: &mut Span,
    flags: (&mut bool, &mut bool),
    current_input: &mut Input,
    end: InputPosition,
    committed: bool,
    rest: &Input,
) {
    *span = Span::new(span.start, end);
    *flags.0 = true;
    *flags.1 = *flags.1 || committed;
    *current_input = rest.clone();
}

#[inline]
fn empty<T>(input: &mut Input, start_input: Input, iter_input: &Input) -> Reply<T> {
    let err = ParseError::new("繰り返し本体が空成功しました", iter_input.position());
    *input = start_input;
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

#[inline]
fn finish<T>(
    input: &mut Input,
    iter_input: Input,
    start_input: Input,
    current_input: Input,
    accepted: Accepted<T>,
    rejected: Rejected,
    _step: Parser<(BinaryOp<T>, T)>,
) -> Reply<T> {
    let (error, consumed, committed) = rejected;
    *input = iter_input;
    if consumed || committed {
        *input = start_input;
        Reply::Err {
            error,
            consumed,
            committed: committed || accepted.3,
        }
    } else {
        *input = current_input.clone();
        let span = Span::new(accepted.1, current_input.position());
        Reply::Ok {
            value: accepted.0,
            span,
            consumed: accepted.2,
            committed: accepted.3,
            rest: current_input,
        }
    }
}

#[cfg(test)]
mod tests;
