//! 型付きの前置・後置演算子を読み取り、オペランドに適用する。

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_unary_operators(
        &mut self,
        term: NodeId,
        prefix: Option<NodeId>,
        postfix: Option<NodeId>,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut before = self.read_unary_operators(prefix, start, depth);
        let Some(PlanValue::List(prefix)) = before.value.take() else {
            return before;
        };
        let mut operand = self.eval(term, before.offset, depth + 1);
        operand.inherit_prefix(before);
        let Some(mut value) = operand.value.take() else {
            return operand;
        };
        let mut after = self.read_unary_operators(postfix, operand.offset, depth);
        after.inherit_prefix(operand);
        let Some(PlanValue::List(postfix)) = after.value.take() else {
            return after;
        };
        for operator in prefix.into_iter().rev().chain(postfix) {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            value = match self.host.invoke_dynamic(operator, vec![value]) {
                Ok(value) => value,
                Err(error) => {
                    let mut failure = self.dynamic_callback_failure(error, start, after.offset);
                    failure.inherit_prefix(after);
                    return failure;
                }
            };
        }
        after.value = Some(value);
        after
    }

    fn read_unary_operators(
        &mut self,
        operator: Option<NodeId>,
        start: usize,
        depth: usize,
    ) -> Reply {
        match operator {
            Some(node) => self.eval_repeat(node, 0, None, false, start, depth),
            None => Reply::success(PlanValue::List(Vec::new()), start, start),
        }
    }
}
