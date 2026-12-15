//! 型付きの中置演算子を同じ段で照合し、結合規則に従って適用する。

use super::{choice, BinaryOp, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::ChainAssociativity;

type Operator<T> = (ChainAssociativity, BinaryOp<T>);

pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    left: Option<Parser<BinaryOp<T>>>,
    right: Option<Parser<BinaryOp<T>>>,
    non_associative: Option<Parser<BinaryOp<T>>>,
) -> Parser<T> {
    let alternatives = [
        (ChainAssociativity::Left, left),
        (ChainAssociativity::Right, right),
        (ChainAssociativity::NonAssociative, non_associative),
    ]
    .into_iter()
    .filter_map(|(association, parser)| {
        parser.map(|parser| parser.map(move |op| (association, op)))
    })
    .collect::<Vec<_>>();
    if alternatives.is_empty() {
        return term;
    }
    let operator = choice(alternatives);
    Parser::new(move |state| {
        let start = state.input().clone();
        let result = execute(&term, &operator, state);
        if matches!(result, Reply::Err { .. }) {
            state.set_input(start);
        }
        result
    })
}

fn execute<T: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    operator: &Parser<Operator<T>>,
    state: &mut ParseState,
) -> Reply<T> {
    let start = state.input().position();
    let (first, mut rest, mut consumed, mut committed) = match term.parse(state) {
        Reply::Ok {
            value,
            rest,
            consumed,
            committed,
            ..
        } => (value, rest, consumed, committed),
        failure => return failure,
    };
    let mut operands = vec![first];
    let mut operators: Vec<Operator<T>> = Vec::new();
    loop {
        let position = rest.position();
        state.set_input(rest.clone());
        let ((association, function), after_operator) = match operator.parse(state) {
            Reply::Ok {
                value,
                committed: op_commit,
                rest,
                ..
            } => {
                committed |= op_commit;
                (value, rest)
            }
            Reply::Err {
                consumed: false,
                committed: false,
                ..
            } => break,
            Reply::Err {
                error,
                consumed: op_consumed,
                committed: op_committed,
            } => {
                return Reply::Err {
                    error,
                    consumed: consumed || op_consumed,
                    committed: committed || op_committed,
                };
            }
        };
        if let Some((code, message)) = operators
            .last()
            .and_then(|(previous, _)| previous.following_operator_error(association))
        {
            return Reply::Err {
                error: ParseError::new(message, position)
                    .with_code(code)
                    .with_note(ChainAssociativity::GROUPING_NOTE),
                consumed: true,
                committed,
            };
        }
        if after_operator.position().byte == position.byte {
            return Reply::Err {
                error: ParseError::new("繰り返し本体が空成功しました", position)
                    .with_code("parse.repeat.empty_success"),
                consumed,
                committed,
            };
        }
        state.set_input(after_operator);
        match term.parse(state) {
            Reply::Ok {
                value,
                rest: remaining,
                committed: term_committed,
                ..
            } => {
                rest = remaining;
                committed |= term_committed;
                consumed = true;
                operands.push(value);
                operators.push((association, function));
            }
            Reply::Err {
                error,
                committed: term_committed,
                ..
            } => {
                return Reply::Err {
                    error,
                    consumed: true,
                    committed: committed || term_committed,
                };
            }
        }
    }
    state.set_input(rest.clone());
    Reply::Ok {
        value: fold(operands, operators),
        span: super::Span::new(start, rest.position()),
        rest,
        consumed,
        committed,
    }
}

fn fold<T>(mut operands: Vec<T>, mut operators: Vec<Operator<T>>) -> T {
    if matches!(operators.last(), Some((ChainAssociativity::Right, _))) {
        let mut value = operands.pop().expect("最初のオペランドを読み取り済み");
        while let Some((_, operator)) = operators.pop() {
            let left = operands.pop().expect("演算子の左オペランドを読み取り済み");
            value = operator(left, value);
        }
        value
    } else {
        let mut operands = operands.into_iter();
        let first = operands.next().expect("最初のオペランドを読み取り済み");
        operators
            .into_iter()
            .zip(operands)
            .fold(first, |left, ((_, operator), right)| operator(left, right))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::combinator::{symbol, RunConfig};
    use std::sync::Arc;

    #[test]
    fn typed_infix_reports_the_following_operator_in_original_bytes() {
        let literal = |token| symbol(None::<Parser<()>>, token);
        let operator = |token| literal(token).map(|_| Arc::new(|a, b| a - b) as BinaryOp<i64>);
        let parser = build(
            literal("雪").map(|_| 3),
            Some(operator("+")),
            Some(operator("^")),
            Some(operator("<")),
        );
        for (input, code) in [
            ("雪+雪^", "parse.operator.associativity_conflict"),
            ("雪^雪+", "parse.operator.associativity_conflict"),
            ("雪<雪<", "parse.operator.non_associative_chain"),
            ("雪+雪<", "parse.operator.non_associative_chain"),
        ] {
            let mut state = ParseState::new(input, RunConfig::default());
            let Reply::Err {
                error,
                consumed: true,
                ..
            } = parser.parse(&mut state)
            else {
                panic!("後続の演算子で失敗する入力 {input}");
            };
            assert_eq!(error.code, Some(code));
            assert_eq!(error.position.byte, 7);
            assert_eq!(error.notes, [ChainAssociativity::GROUPING_NOTE]);
            assert_eq!(state.input().position().byte, 0);
        }
    }
}
