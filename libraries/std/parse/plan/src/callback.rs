//! Engine-independent host callback contract and a host that rejects calls. This module has no plan serialization format or evaluation state.

use crate::{CallbackRef, PlanValue};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallbackError {
    pub code: String,
    pub message: String,
}

pub trait CallbackHost {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError>;

    fn invoke_dynamic(
        &mut self,
        _callable: PlanValue,
        _arguments: Vec<PlanValue>,
    ) -> Result<PlanValue, CallbackError> {
        Err(CallbackError {
            code: "parse.plan.dynamic_callback_unavailable".into(),
            message: "dynamic callback host is unavailable".into(),
        })
    }
}

#[derive(Default)]
pub struct RejectCallbacks;

impl CallbackHost for RejectCallbacks {
    fn invoke(
        &mut self,
        _callback: &CallbackRef,
        _value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        Err(CallbackError {
            code: "parse.plan.callback_unavailable".into(),
            message: "callback host is unavailable".into(),
        })
    }
}
