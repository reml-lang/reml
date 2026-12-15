//! 三項演算子の開始記号に対応する区切りと結合関数を使う。

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply, TernaryBranch};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_ternary_operators(
        &mut self,
        node: NodeId,
        term: NodeId,
        head: NodeId,
        branches: &[TernaryBranch],
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut condition = self.eval(term, start, depth + 1);
        if !condition.is_success() {
            return condition;
        }
        let mut opening = self.eval(head, condition.offset, depth + 1);
        let index = match opening.value.take() {
            Some(PlanValue::Int(index)) => index,
            Some(_) => return self.resource("parse.operator.invalid_tag", condition.offset),
            None => {
                if opening.consumed
                    || opening.committed
                    || opening.resource_limited
                    || opening.callback_failed
                {
                    opening.inherit_prefix(condition);
                    return opening;
                }
                return condition;
            }
        };
        let Some(branch) = usize::try_from(index)
            .ok()
            .and_then(|index| branches.get(index))
        else {
            return self.resource("parse.operator.invalid_tag", condition.offset);
        };
        if opening.offset == condition.offset {
            return self.resource("parse.repeat.empty_success", condition.offset);
        }
        let condition_value = condition.value.take().expect("条件を読み取り済み");
        opening.inherit_prefix(condition);

        let mut middle = self.eval(term, opening.offset, depth + 1);
        middle.inherit_prefix(opening);
        let Some(middle_value) = middle.value.take() else {
            return middle;
        };
        let mut separator = self.eval(branch.middle, middle.offset, depth + 1);
        separator.inherit_prefix(middle);
        if !separator.is_success() {
            return separator;
        }

        let mut alternative = self.eval(node, separator.offset, depth + 1);
        alternative.inherit_prefix(separator);
        let Some(alternative_value) = alternative.value.take() else {
            return alternative;
        };
        let mut build = self.eval(branch.build, alternative.offset, depth + 1);
        let Some(callable) = build.value.take() else {
            build.inherit_prefix(alternative);
            return build;
        };
        self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
        match self.host.invoke_dynamic(
            callable,
            vec![condition_value, middle_value, alternative_value],
        ) {
            Ok(value) => {
                alternative.value = Some(value);
                alternative
            }
            Err(error) => {
                let mut failure = self.dynamic_callback_failure(error, start, alternative.offset);
                failure.inherit_prefix(alternative);
                failure
            }
        }
    }
}
