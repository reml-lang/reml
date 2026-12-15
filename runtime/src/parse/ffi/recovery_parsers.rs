//! Recovery parser input lookup, strategy wiring, and shared ownership of native defaults.
use super::callback_carriers::OwnedValuePtr;
use super::parser_boundaries::parser_as_unit;
use super::runtime_plans::{
    binary_runtime_plan, compose_runtime_plans, next_plan_identity, parser_into_ptr_with_plan,
    runtime_plan_from_ptr, RuntimePlanHandle,
};
use super::{
    parser_from_ptr, parser_into_ptr, reml_parse_parser_t, reml_string_t, string_from_ptr,
    unit_value, FfiParser, ParseValue,
};
use crate::parse::combinator::{self, Parser};
use reml_parse_plan::{NodeId, PlanNode, PlanValue, RecoveryStrategy};
use std::ffi::c_void;
struct RecoveryInputs {
    shared_parser: Option<RuntimePlanHandle>,
    shared_until: Option<RuntimePlanHandle>,
    parser: FfiParser,
    until: Parser<()>,
}
fn recovery_inputs(
    raw: *mut reml_parse_parser_t,
    raw_until: *mut reml_parse_parser_t,
) -> Option<RecoveryInputs> {
    let shared_parser = runtime_plan_from_ptr(raw);
    let shared_until = runtime_plan_from_ptr(raw_until);
    let parser = parser_from_ptr(raw)?;
    let until = parser_as_unit(parser_from_ptr(raw_until)?);
    Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    })
}
struct BlockInputs {
    shared_parser: Option<RuntimePlanHandle>,
    shared_open: Option<RuntimePlanHandle>,
    shared_close: Option<RuntimePlanHandle>,
    parser: FfiParser,
    open: Parser<()>,
    close: Parser<()>,
}
fn block_inputs(
    raw: *mut reml_parse_parser_t,
    raw_open: *mut reml_parse_parser_t,
    raw_close: *mut reml_parse_parser_t,
) -> Option<BlockInputs> {
    let shared_parser = runtime_plan_from_ptr(raw);
    let shared_open = runtime_plan_from_ptr(raw_open);
    let shared_close = runtime_plan_from_ptr(raw_close);
    let parser = parser_from_ptr(raw)?;
    let open = parser_as_unit(parser_from_ptr(raw_open)?);
    let close = parser_as_unit(parser_from_ptr(raw_close)?);
    Some(BlockInputs {
        shared_parser,
        shared_open,
        shared_close,
        parser,
        open,
        close,
    })
}
/// Converts the ABI recovery value into a runtime value and a shared plan value.
///
/// Null represents unit. A non-null value also receives an opaque plan identity.
fn recovery_abi_value(value: *mut c_void) -> (ParseValue, PlanValue, Option<(String, usize)>) {
    if value.is_null() {
        return (unit_value(), PlanValue::Unit, None);
    }
    let identity = next_plan_identity("runtime-recovery-value");
    (
        ParseValue(value),
        PlanValue::Opaque {
            identity: identity.clone(),
            capability: "parse.value.opaque".into(),
        },
        Some((identity, value as usize)),
    )
}
fn attach_recovery_value(
    mut handle: RuntimePlanHandle,
    opaque: Option<(String, usize)>,
) -> RuntimePlanHandle {
    if let Some((identity, value)) = opaque {
        if let Some(value) = OwnedValuePtr::from_borrowed(value as *mut c_void) {
            handle.insert_value(identity, value);
        }
    }
    handle
}
#[export_name = "reml_std_parse_recover"]
pub extern "C" fn reml_parse_recover(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover(parser, until, with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: Vec::new(),
            strategy: RecoveryStrategy::SkipUntil,
        },
    )
}

/// Creates a recovery parser with a default value.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_recover_with_default"]
pub extern "C" fn reml_parse_recover_with_default(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover_with_default(parser, until, with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: Vec::new(),
            strategy: RecoveryStrategy::SkipUntil,
        },
    )
}

/// Creates a recovery parser that skips to a given position after failure.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_recover_until"]
pub extern "C" fn reml_parse_recover_until(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover_until(parser, until, with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: Vec::new(),
            strategy: RecoveryStrategy::SkipUntil,
        },
    )
}

/// Creates a parser that recovers by inserting the given token.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_recover_with_insert"]
pub extern "C" fn reml_parse_recover_with_insert(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _token: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let token = string_from_ptr(_token);
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover_with_insert(parser, until, token.clone(), with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: Vec::new(),
            strategy: RecoveryStrategy::Insert { token },
        },
    )
}

/// Creates a parser that attaches an additional message during recovery.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_recover_with_context"]
pub extern "C" fn reml_parse_recover_with_context(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _message: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let message = string_from_ptr(_message);
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover_with_context(parser, until, message.clone(), with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: vec![message.into()],
            strategy: RecoveryStrategy::SkipUntil,
        },
    )
}

/// Creates a parser that recovers by filling in a missing required token.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_recover_missing"]
pub extern "C" fn reml_parse_recover_missing(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _token: *const reml_string_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let token = string_from_ptr(_token);
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::recover_missing(parser, until, token.clone(), with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: Vec::new(),
            strategy: RecoveryStrategy::Insert { token },
        },
    )
}

/// Creates a parser that enters panic-mode recovery after an unrecoverable failure.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_panic_until"]
pub extern "C" fn reml_parse_panic_until(
    _parser: *mut reml_parse_parser_t,
    _until: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(RecoveryInputs {
        shared_parser,
        shared_until,
        parser,
        until,
    }) = recovery_inputs(_parser, _until)
    else {
        return std::ptr::null_mut();
    };
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::panic_until(parser, until, with);
    register_recovery(
        parser,
        shared_parser,
        shared_until,
        opaque,
        |child, until| PlanNode::RecoverDefault {
            child,
            until,
            value: plan_value,
            context: vec!["panic".into()],
            strategy: RecoveryStrategy::SkipUntil,
        },
    )
}

/// Creates a parser that uses block boundaries for panic-mode recovery.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_panic_block"]
pub extern "C" fn reml_parse_panic_block(
    _parser: *mut reml_parse_parser_t,
    _open: *mut reml_parse_parser_t,
    _close: *mut reml_parse_parser_t,
    _with: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(BlockInputs {
        shared_parser,
        shared_open,
        shared_close,
        parser,
        open,
        close,
    }) = block_inputs(_parser, _open, _close)
    else {
        return std::ptr::null_mut();
    };
    let (with, plan_value, opaque) = recovery_abi_value(_with);
    let parser = combinator::panic_block(parser, open, close, with);
    register_block(
        parser,
        shared_parser,
        shared_open,
        shared_close,
        plan_value,
        opaque,
    )
}

fn register_block(
    parser: FfiParser,
    shared_parser: Option<RuntimePlanHandle>,
    shared_open: Option<RuntimePlanHandle>,
    shared_close: Option<RuntimePlanHandle>,
    plan_value: PlanValue,
    opaque: Option<(String, usize)>,
) -> *mut reml_parse_parser_t {
    match (shared_parser, shared_open, shared_close) {
        (Some(parser_plan), Some(open_plan), Some(close_plan)) => parser_into_ptr_with_plan(
            parser,
            attach_recovery_value(
                compose_runtime_plans(vec![parser_plan, open_plan, close_plan], |nodes| {
                    PlanNode::RecoverBlock {
                        child: nodes[0],
                        open: nodes[1],
                        close: nodes[2],
                        value: plan_value,
                        context: vec!["panic_block".into()],
                    }
                }),
                opaque,
            ),
        ),
        _ => parser_into_ptr(parser),
    }
}

fn register_recovery(
    parser: FfiParser,
    shared_parser: Option<RuntimePlanHandle>,
    shared_until: Option<RuntimePlanHandle>,
    opaque: Option<(String, usize)>,
    node: impl FnOnce(NodeId, NodeId) -> PlanNode,
) -> *mut reml_parse_parser_t {
    match (shared_parser, shared_until) {
        (Some(parser_plan), Some(until_plan)) => parser_into_ptr_with_plan(
            parser,
            attach_recovery_value(binary_runtime_plan(parser_plan, until_plan, node), opaque),
        ),
        _ => parser_into_ptr(parser),
    }
}
#[cfg(test)]
#[path = "recovery_parsers_tests.rs"]
mod tests;
