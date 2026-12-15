//! Sequential composition, including evaluation order, value projection, and diagnostic propagation.

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_then(
        &mut self,
        left: NodeId,
        right: NodeId,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut left = self.eval(left, start, depth + 1);
        let Some(left_value) = left.value.take() else {
            return left;
        };
        let mut right = self.eval(right, left.offset, depth + 1);
        if let Some(right_value) = right.value.take() {
            right.value = Some(PlanValue::Tuple(vec![left_value, right_value]));
        }
        right.inherit_prefix(left);
        right
    }

    pub(super) fn eval_skip_left(
        &mut self,
        left: NodeId,
        right: NodeId,
        start: usize,
        depth: usize,
    ) -> Reply {
        let left = self.eval(left, start, depth + 1);
        if !left.is_success() {
            return left;
        }
        let mut right = self.eval(right, left.offset, depth + 1);
        right.inherit_prefix(left);
        right
    }

    pub(super) fn eval_skip_right(
        &mut self,
        left: NodeId,
        right: NodeId,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut left = self.eval(left, start, depth + 1);
        let Some(value) = left.value.take() else {
            return left;
        };
        let mut right = self.eval(right, left.offset, depth + 1);
        if right.is_success() {
            right.value = Some(value);
        }
        right.inherit_prefix(left);
        right
    }
}

#[cfg(test)]
#[path = "sequences_tests.rs"]
mod tests;
