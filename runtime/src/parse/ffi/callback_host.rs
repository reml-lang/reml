//! Looks up and calls native plan callbacks, projects typed results, and releases local owners.
use super::callback_carriers::{OwnedClosurePtr, OwnedValuePtr};
use super::plan_value_projection::runtime_plan_value_to_ptr;
use super::{
    dec_ref, next_plan_identity, reml_call, reml_get_type_tag, reml_unbox_bool, reml_unbox_char,
    reml_unbox_float, reml_unbox_i64, string_from_value, unit_value, REML_TAG_BOOL, REML_TAG_CHAR,
    REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_STRING,
};
use reml_parse_plan::{CallbackError, CallbackHost, CallbackRef, PlanValue, ValueKind};
use std::{collections::BTreeMap, ffi::c_void};

pub(super) fn runtime_callback_result(
    pointer: *mut c_void,
    output: ValueKind,
    values: &mut BTreeMap<String, OwnedValuePtr>,
) -> Result<PlanValue, CallbackError> {
    if output == ValueKind::Unit {
        return Ok(PlanValue::Unit);
    }
    if pointer.is_null() {
        return Err(CallbackError {
            code: "parse.plan.callback_null".into(),
            message: "runtime callback returned null".into(),
        });
    }
    let tag = unsafe { reml_get_type_tag(pointer) };
    match output {
        ValueKind::Bool if tag == REML_TAG_BOOL => {
            Ok(PlanValue::Bool(unsafe { reml_unbox_bool(pointer) }))
        }
        ValueKind::Char if tag == REML_TAG_CHAR => project_char_result(pointer),
        ValueKind::Int if tag == REML_TAG_INT => {
            Ok(PlanValue::Int(unsafe { reml_unbox_i64(pointer) }))
        }
        ValueKind::Float if tag == REML_TAG_FLOAT => {
            Ok(PlanValue::Float(unsafe { reml_unbox_float(pointer) }))
        }
        ValueKind::Text if tag == REML_TAG_STRING => project_text_result(pointer),
        ValueKind::Any => store_opaque_result(pointer, values),
        _ => Err(CallbackError {
            code: "parse.plan.callback_output_type_mismatch".into(),
            message: format!("runtime callback tag {tag} does not match {output:?}"),
        }),
    }
}

pub(super) struct RuntimePlanCallbackHost<'a> {
    callbacks: &'a BTreeMap<String, OwnedClosurePtr>,
    values: &'a mut BTreeMap<String, OwnedValuePtr>,
}

impl<'a> RuntimePlanCallbackHost<'a> {
    pub(super) fn from_handle(handle: &'a mut super::RuntimePlanHandle) -> Self {
        let (callbacks, values) = handle.callback_tables();
        Self::new(callbacks, values)
    }

    pub(super) fn new(
        callbacks: &'a BTreeMap<String, OwnedClosurePtr>,
        values: &'a mut BTreeMap<String, OwnedValuePtr>,
    ) -> Self {
        Self { callbacks, values }
    }
}

impl CallbackHost for RuntimePlanCallbackHost<'_> {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        let (identity, output, callback_ptr) = resolve_callback(callback, self.callbacks)?;
        let argument = runtime_plan_value_to_ptr(value, self.values)?;
        let mut argv = [argument];
        let result = unsafe { reml_call(callback_ptr, 1, argv.as_mut_ptr()) };
        let projected = if identity.starts_with("runtime-map-unit-") && result.is_null() {
            Ok(PlanValue::Unit)
        } else {
            runtime_callback_result(result, output, self.values)
        };
        release_call_values(argument, result, output);
        projected
    }
}

fn project_char_result(pointer: *mut c_void) -> Result<PlanValue, CallbackError> {
    char::from_u32(unsafe { reml_unbox_char(pointer) })
        .map(PlanValue::Char)
        .ok_or_else(|| CallbackError {
            code: "parse.plan.callback_output_type_mismatch".into(),
            message: "invalid Char callback result".into(),
        })
}

fn store_opaque_result(
    pointer: *mut c_void,
    values: &mut BTreeMap<String, OwnedValuePtr>,
) -> Result<PlanValue, CallbackError> {
    let identity = next_plan_identity("runtime-value");
    values.insert(
        identity.clone(),
        OwnedValuePtr::from_owned(pointer).expect("callback result is non-null"),
    );
    Ok(PlanValue::Opaque {
        identity,
        capability: "parse.value.opaque".into(),
    })
}

fn project_text_result(pointer: *mut c_void) -> Result<PlanValue, CallbackError> {
    string_from_value(pointer)
        .map(|value| PlanValue::Text(value.into()))
        .ok_or_else(|| CallbackError {
            code: "parse.plan.callback_output_type_mismatch".into(),
            message: "invalid Text callback result".into(),
        })
}

fn resolve_callback<'a>(
    callback: &'a CallbackRef,
    callbacks: &BTreeMap<String, OwnedClosurePtr>,
) -> Result<(&'a str, ValueKind, *mut c_void), CallbackError> {
    let CallbackRef::OpaqueClosure {
        identity, output, ..
    } = callback
    else {
        return Err(CallbackError {
            code: "parse.plan.callback_unresolved".into(),
            message: "native runtime requires an opaque callback handle".into(),
        });
    };
    let callback_ptr = callbacks
        .get(identity)
        .ok_or_else(|| CallbackError {
            code: "parse.plan.callback_unresolved".into(),
            message: identity.clone(),
        })?
        .as_ptr();
    Ok((identity, *output, callback_ptr))
}

fn release_call_values(argument: *mut c_void, result: *mut c_void, output: ValueKind) {
    // The callback ABI borrows arguments and transfers ownership of the result to the caller.
    // Release temporaries built from PlanValue and result owners already projected to scalars or Text.
    // Any transfers its owner to handle.values, leaving nothing to release here.
    unsafe {
        if !argument.is_null() && argument != unit_value().ptr() {
            dec_ref(argument);
        }
        if output != ValueKind::Any && !result.is_null() && result != unit_value().ptr() {
            dec_ref(result);
        }
    }
}
