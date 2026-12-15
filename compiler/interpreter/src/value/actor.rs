use crate::operations::{adt, mir_async_error};
use crate::MirValue;
use std::cell::RefCell;

#[derive(Debug)]
enum ReplyState {
    Pending,
    Replied(MirValue),
    Stopped,
    Closed,
}

/// 1件の要求に対応する、MIR上の型付き返信先。
#[derive(Debug)]
pub struct ActorReply {
    pub(crate) deadline: i128,
    state: RefCell<ReplyState>,
}

impl PartialEq for ActorReply {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl ActorReply {
    pub(crate) fn new(deadline: i128) -> Self {
        Self {
            deadline,
            state: RefCell::new(ReplyState::Pending),
        }
    }

    pub(crate) fn reply(&self, now: i128, value: MirValue) -> bool {
        let mut state = self.state.borrow_mut();
        if now >= self.deadline || !matches!(*state, ReplyState::Pending) {
            return false;
        }
        *state = ReplyState::Replied(value);
        true
    }

    pub(crate) fn stop(&self, now: i128) {
        let mut state = self.state.borrow_mut();
        if now < self.deadline && matches!(*state, ReplyState::Pending) {
            *state = ReplyState::Stopped;
        }
    }

    pub(crate) fn cancel(&self) {
        *self.state.borrow_mut() = ReplyState::Closed;
    }

    pub(crate) fn is_ready(&self) -> bool {
        !matches!(*self.state.borrow(), ReplyState::Pending)
    }

    pub(crate) fn take_result(&self) -> MirValue {
        match self.state.replace(ReplyState::Closed) {
            ReplyState::Replied(value) => adt("Ok", vec![value]),
            ReplyState::Stopped => mir_async_error("ActorStopped", "actor is stopped", "actor"),
            ReplyState::Pending | ReplyState::Closed => {
                mir_async_error("Timeout", "actor ask timeout", "actor")
            }
        }
    }
}
