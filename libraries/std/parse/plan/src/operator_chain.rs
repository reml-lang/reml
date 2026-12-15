//! Scans and combines operator chains. Preserves single ownership of operands and operators, callback order, and diagnostic aggregation.

use crate::{CallbackHost, ChainAssociativity, Evaluator, NodeId, PlanValue, Reply};

struct ChainOperands {
    // Preserve the original local drop order of operators before operands.
    operators: Vec<PlanValue>,
    operands: Vec<PlanValue>,
    cursor: usize,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_chain(
        &mut self,
        term: NodeId,
        operator: NodeId,
        associativity: ChainAssociativity,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut first = self.eval(term, start, depth + 1);
        let Some(first_value) = first.value.take() else {
            return first;
        };
        let aggregate = first;
        let collected = ChainOperands {
            cursor: aggregate.offset,
            operands: vec![first_value],
            operators: Vec::new(),
        };
        let (mut aggregate, collected, associativity) =
            match self.collect_chain(term, operator, associativity, depth, aggregate, collected) {
                Ok(collected) => collected,
                Err(reply) => return reply,
            };
        let cursor = collected.cursor;
        let result = match match associativity {
            ChainAssociativity::Left | ChainAssociativity::NonAssociative => {
                self.fold_chain_left(collected, associativity, start)
            }
            ChainAssociativity::Right => self.fold_chain_right(collected, start),
            ChainAssociativity::OperatorTagged => unreachable!("結合規則は演算子から取得済み"),
        } {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        aggregate.value = Some(result);
        aggregate.offset = cursor;
        aggregate.consumed |= cursor > start;
        aggregate
    }

    fn collect_chain(
        &mut self,
        term: NodeId,
        operator: NodeId,
        associativity: ChainAssociativity,
        depth: usize,
        mut aggregate: Reply,
        mut collected: ChainOperands,
    ) -> Result<(Reply, ChainOperands, ChainAssociativity), Reply> {
        let mut actual_associativity = None;
        loop {
            if collected.operators.len() >= self.limits.max_repeat_items {
                return Err(self.resource("parse.resource.repeat_limit", collected.cursor));
            }
            let mut parsed_operator = self.eval(operator, collected.cursor, depth + 1);
            let Some(callable) = parsed_operator.value.take() else {
                if parsed_operator.consumed
                    || parsed_operator.committed
                    || parsed_operator.resource_limited
                    || parsed_operator.callback_failed
                {
                    parsed_operator.inherit_prefix(aggregate);
                    return Err(parsed_operator);
                }
                break;
            };
            let callable = if associativity == ChainAssociativity::OperatorTagged {
                let next = decode_tagged_operator(callable);
                let Some((next_associativity, callable)) = next else {
                    return Err(self.resource("parse.operator.invalid_tag", collected.cursor));
                };
                if let Some((code, message)) =
                    actual_associativity.and_then(|previous: ChainAssociativity| {
                        previous.following_operator_error(next_associativity)
                    })
                {
                    let mut diagnostic = self.diagnostic("演算子", collected.cursor);
                    diagnostic.code = code.into();
                    diagnostic.message = Some(message.into());
                    diagnostic.expected.clear();
                    diagnostic
                        .notes
                        .push(ChainAssociativity::GROUPING_NOTE.into());
                    let mut failure =
                        Reply::failure(diagnostic, collected.cursor, collected.cursor);
                    failure.inherit_prefix(parsed_operator);
                    failure.inherit_prefix(aggregate);
                    return Err(failure);
                }
                actual_associativity = Some(next_associativity);
                if parsed_operator.offset == collected.cursor {
                    return Err(self.resource("parse.repeat.empty_success", collected.cursor));
                }
                callable
            } else {
                callable
            };
            let after_operator = parsed_operator.offset;
            let mut parsed_term = self.eval(term, after_operator, depth + 1);
            let Some(value) = parsed_term.value.take() else {
                parsed_term.inherit_prefix(parsed_operator);
                parsed_term.inherit_prefix(aggregate);
                return Err(parsed_term);
            };
            if parsed_term.offset == collected.cursor {
                return Err(self.resource("parse.repeat.empty_success", collected.cursor));
            }
            collected.cursor = parsed_term.offset;
            collected.operators.push(callable);
            collected.operands.push(value);
            aggregate.inherit_suffix(parsed_operator);
            aggregate.inherit_suffix(parsed_term);
        }
        let associativity = actual_associativity.unwrap_or(
            if associativity == ChainAssociativity::OperatorTagged {
                ChainAssociativity::Left
            } else {
                associativity
            },
        );
        Ok((aggregate, collected, associativity))
    }

    fn fold_chain_left(
        &mut self,
        collected: ChainOperands,
        associativity: ChainAssociativity,
        start: usize,
    ) -> Result<PlanValue, Reply> {
        let cursor = collected.cursor;

        let mut values = collected.operands.into_iter();
        let mut value = values.next().expect("chain has a first operand");
        if associativity == ChainAssociativity::NonAssociative && collected.operators.len() > 1 {
            let mut diagnostic = self.diagnostic("non-associative operator", cursor);
            diagnostic.code = "parse.operator.non_associative_chain".into();
            return Err(Reply::failure(diagnostic, start, cursor));
        }
        for (operator, right) in collected.operators.into_iter().zip(values) {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            value = self
                .host
                .invoke_dynamic(operator, vec![value, right])
                .map_err(|error| self.dynamic_callback_failure(error, start, cursor))?;
        }
        Ok(value)
    }

    fn fold_chain_right(
        &mut self,
        mut collected: ChainOperands,
        start: usize,
    ) -> Result<PlanValue, Reply> {
        let cursor = collected.cursor;

        let mut value = collected.operands.pop().expect("chain has a final operand");
        while let Some(operator) = collected.operators.pop() {
            let left = collected
                .operands
                .pop()
                .expect("operator has a left operand");
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            value = self
                .host
                .invoke_dynamic(operator, vec![left, value])
                .map_err(|error| self.dynamic_callback_failure(error, start, cursor))?;
        }
        Ok(value)
    }
}

fn decode_tagged_operator(value: PlanValue) -> Option<(ChainAssociativity, PlanValue)> {
    let PlanValue::Tuple(mut fields) = value else {
        return None;
    };
    let callable = fields.pop()?;
    let [PlanValue::Int(tag)] = fields.as_slice() else {
        return None;
    };
    Some((ChainAssociativity::from_operator_tag(*tag)?, callable))
}

#[cfg(test)]
#[path = "operator_chain_tests.rs"]
mod tests;
