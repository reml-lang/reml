//! Projects PlanValue to the native ABI, borrowing only the required read-only table of opaque values.
use super::{
    box_string_from_str, canonical_parse_value_ptr, dec_ref, list_push_back_owned_local,
    materialize_parse_result_value, reml_box_bool, reml_box_char, reml_box_float, reml_box_i64,
    reml_record_from, reml_source_metadata_register_record, reml_tuple_from, unit_value,
    List_u002Eempty, OwnedValuePtr, ParseValue, OPTION_NONE_CHAR_SENTINEL,
};
use reml_parse_plan::{CallbackError, PlanValue};
use std::{collections::BTreeMap, ffi::c_void};

pub(super) fn runtime_plan_value_to_ptr(
    value: PlanValue,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    match value {
        PlanValue::Unit => Ok(unit_value().ptr()),
        PlanValue::Bool(value) => Ok(unsafe { reml_box_bool(u8::from(value)) }),
        PlanValue::Char(value) => Ok(unsafe { reml_box_char(value as u32) }),
        PlanValue::Int(value) => Ok(unsafe { reml_box_i64(value) }),
        PlanValue::Float(value) => Ok(unsafe { reml_box_float(value) }),
        // The native string box owns its buffer. A pointer into a temporary PlanValue string
        // would dangle after return, so move it to a buffer owned by the ABI.
        PlanValue::Text(value) => Ok(box_string_from_str(&value).ptr()),
        // `Bytes` is represented by the native byte-string ABI.  Returning a
        // generic List<Int> here is readable by input adapters, but breaks
        // public Bytes equality and record fields produced by parsers.
        PlanValue::Bytes(values) => Ok(unsafe { crate::net_box_bytes(&values) }),
        PlanValue::Tuple(values) => project_tuple(values, owned_values),
        PlanValue::List(values) => project_list(values, owned_values),
        PlanValue::Record(values) => project_record(values, owned_values),
        PlanValue::Variant { tag, values } => project_variant(tag, values, owned_values),
        PlanValue::Opaque { identity, .. } => project_opaque(identity, owned_values),
    }
}

/// Projects a shared plan's success value to the nullable carrier for `ParseResult.value`.
///
/// In `ParseResult<Option<T>>`, parse failure and `Option::None` both use null.
/// Encode a successful None using the non-null sentinel recognized by the backend.
/// Some uses its payload directly under the nullable Option ABI.
pub(super) fn materialize_runtime_plan_result_value(
    value: PlanValue,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    match value {
        PlanValue::Variant { tag, values } if tag == "None" && values.is_empty() => {
            Ok(unsafe { reml_box_char(OPTION_NONE_CHAR_SENTINEL) })
        }
        PlanValue::Variant { tag, mut values } if tag == "Some" && values.len() == 1 => {
            materialize_runtime_plan_result_value(values.remove(0), owned_values)
        }
        value => runtime_plan_value_to_ptr(value, owned_values)
            .map(|value| materialize_parse_result_value(ParseValue(value))),
    }
}

fn project_tuple(
    values: Vec<PlanValue>,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    let mut pointers = values
        .into_iter()
        .map(|value| runtime_plan_value_to_ptr(value, owned_values))
        .collect::<Result<Vec<_>, _>>()?;
    for pointer in &mut pointers {
        *pointer = canonical_parse_value_ptr(ParseValue(*pointer));
    }
    Ok(unsafe { reml_tuple_from(pointers.len() as i64, pointers.as_mut_ptr()) })
}

fn project_list(
    values: Vec<PlanValue>,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        let value = runtime_plan_value_to_ptr(value, owned_values)?;
        let value = canonical_parse_value_ptr(ParseValue(value));
        list = unsafe { list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    Ok(list)
}

fn project_record(
    values: BTreeMap<String, PlanValue>,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    let field_schema = values.keys().cloned().collect::<Vec<_>>().join("\u{1f}");
    let mut pointers = Vec::with_capacity(values.len());
    for value in values.into_values() {
        match runtime_plan_value_to_ptr(value, owned_values) {
            Ok(pointer) => pointers.push(pointer),
            Err(error) => {
                for pointer in pointers {
                    unsafe { dec_ref(pointer) };
                }
                return Err(error);
            }
        }
    }
    for pointer in &mut pointers {
        *pointer = canonical_parse_value_ptr(ParseValue(*pointer));
    }
    let record = unsafe { reml_record_from(pointers.len() as i64, pointers.as_mut_ptr()) };
    unsafe {
        reml_source_metadata_register_record(
            record,
            field_schema.as_ptr(),
            field_schema.len() as i64,
        );
        // record_from retains each field. Release local owners after conversion,
        // or each TokenView or TypedToken nested graph will leak an owner.
        for pointer in pointers {
            dec_ref(pointer);
        }
    }
    Ok(record)
}

fn project_variant(
    tag: String,
    mut values: Vec<PlanValue>,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    match tag.as_str() {
        // LLVM lowering represents Option<T> as nullable T at the language ABI
        // boundary. Keep plan projection aligned with that representation so
        // Option fields inside records are consumable by generated code.
        "None" if values.is_empty() => Ok(std::ptr::null_mut()),
        "Some" if values.len() == 1 => {
            let payload = runtime_plan_value_to_ptr(values.remove(0), owned_values)?;
            Ok(canonical_parse_value_ptr(ParseValue(payload)))
        }
        _ => Err(CallbackError {
            code: "parse.plan.variant_projection_unsupported".into(),
            message: tag,
        }),
    }
}

fn project_opaque(
    identity: String,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> Result<*mut c_void, CallbackError> {
    owned_values
        .get(&identity)
        .map(OwnedValuePtr::clone_ptr)
        .ok_or_else(|| CallbackError {
            code: "parse.plan.opaque_value_unresolved".into(),
            message: identity,
        })
}
