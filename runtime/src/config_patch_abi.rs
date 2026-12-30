//! 設定の比較、前提条件つき適用、版付きパッチの保存と復元。
use super::change_set_abi::runtime_build_change_set_payload;
use super::config_diagnostic_abi::config_operation_error;
use super::config_witness_abi::runtime_config_snapshot_is_immutable;
use super::data_value_abi::{runtime_json_from_value, runtime_json_value};
use super::schema_abi::{
    runtime_schema_arc_clone, RuntimeConfigSchemaWitness, RuntimeSchemaHandle,
};
use super::{
    config_string_from_value, dec_ref, inc_ref, reml_adt_new, reml_adt_payload,
    reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag, reml_is_ctor_tag,
    reml_result_ok_payload, runtime_box_string, REML_TAG_FOREIGN_OWNER, RESULT_TAG_ERR,
    RESULT_TAG_OK,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{ffi::c_void, sync::Arc};

const PATCH_MAGIC: u64 = 0x5245_4d4c_4350_5431;
const PATCH_FORMAT: &str = "reml.config.patch/1";
pub(super) const CONFIG_UNCHANGED_TAG: i32 = 0;
pub(super) const CONFIG_CHANGED_TAG: i32 = 1;

struct OwnedValue(*mut c_void);

impl OwnedValue {
    fn into_raw(self) -> *mut c_void {
        let pointer = self.0;
        std::mem::forget(self);
        pointer
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

#[repr(C)]
struct ConfigPatch {
    magic: u64,
    type_id: u64,
    schema_sha256: String,
    before: OwnedValue,
    after: OwnedValue,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigPatchDocument {
    format: String,
    type_id: String,
    schema_sha256: String,
    before: Value,
    after: Value,
}

extern "C" fn release_patch(pointer: *mut c_void) {
    drop(unsafe { Box::from_raw(pointer.cast::<ConfigPatch>()) });
}

fn box_patch(patch: ConfigPatch) -> *mut c_void {
    let pointer = Box::into_raw(Box::new(patch)).cast();
    let owner = unsafe { reml_foreign_owner_new(pointer, release_patch as *mut c_void) };
    if owner.is_null() {
        release_patch(pointer);
    }
    owner
}

unsafe fn borrow_patch<'a>(owner: &'a OwnedValue) -> Option<&'a ConfigPatch> {
    if owner.0.is_null() || unsafe { reml_get_type_tag(owner.0) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let pointer = unsafe { reml_foreign_owner_payload(owner.0) }.cast::<ConfigPatch>();
    if pointer.is_null() || unsafe { std::ptr::addr_of!((*pointer).magic).read() } != PATCH_MAGIC {
        return None;
    }
    Some(unsafe { &*pointer })
}

fn retained(argument: *mut c_void) -> OwnedValue {
    unsafe { inc_ref(argument) };
    OwnedValue(argument)
}

fn schema_and_digest(
    pointer: *mut c_void,
    type_id: u64,
) -> Result<(Arc<RuntimeSchemaHandle>, String), *mut c_void> {
    let schema = unsafe { runtime_schema_arc_clone(pointer) }.ok_or_else(|| {
        config_operation_error(
            "config.patch.schema_invalid",
            "schema",
            "設定スキーマが無効です",
        )
    })?;
    if !schema.config_witness.bind(type_id) {
        return Err(config_operation_error(
            "config.patch.type_mismatch",
            "schema",
            "設定スキーマの型が一致しません",
        ));
    }
    let bytes = serde_json::to_value(&schema.value)
        .and_then(|mut descriptor| {
            descriptor.sort_all_objects();
            serde_json::to_vec(&descriptor)
        })
        .map_err(|error| {
            config_operation_error("config.patch.schema_invalid", "schema", &error.to_string())
        })?;
    Ok((schema, format!("{:x}", Sha256::digest(bytes))))
}

fn compare_snapshot(
    value: *mut c_void,
    witness: &RuntimeConfigSchemaWitness,
    field: &str,
) -> Result<OwnedValue, *mut c_void> {
    if value.is_null() {
        return Ok(OwnedValue(value));
    }
    let encoded = OwnedValue(unsafe { (witness.encode)(value) });
    if encoded.0.is_null() {
        return Err(config_operation_error(
            "config.compare.encode_failed",
            field,
            "比較値を符号化できません",
        ));
    }
    let decoded = OwnedValue(unsafe { (witness.decode)(encoded.0) });
    if decoded.0.is_null() || !unsafe { (witness.equal)(value, decoded.0) } {
        return Err(config_operation_error(
            "config.compare.decode_failed",
            field,
            "比較値を復元できません",
        ));
    }
    Ok(decoded)
}

#[export_name = "reml_std_system_config_compare"]
pub extern "C" fn reml_runtime_config_compare(
    before: *mut c_void,
    after: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    match compare(before, after, schema, type_id) {
        Ok(comparison) => unsafe { reml_result_ok_payload(comparison) },
        Err(error) => error,
    }
}

fn compare(
    before: *mut c_void,
    after: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> Result<*mut c_void, *mut c_void> {
    let (schema, schema_sha256) = schema_and_digest(schema, type_id)?;
    if !unsafe {
        runtime_config_snapshot_is_immutable(before) && runtime_config_snapshot_is_immutable(after)
    } {
        return Err(config_operation_error(
            "config.compare.value_not_snapshotable",
            "value",
            "変更可能な値や未対応のハンドルを設定のスナップショットに含められません",
        ));
    }
    let witness = &schema.config_witness;
    if unsafe { (witness.equal)(before, after) } {
        return Ok(unsafe { reml_adt_new(CONFIG_UNCHANGED_TAG, std::ptr::null_mut()) });
    }
    let before = compare_snapshot(before, witness, "before")?;
    let after = compare_snapshot(after, witness, "after")?;
    let patch = OwnedValue(box_patch(ConfigPatch {
        magic: PATCH_MAGIC,
        type_id,
        schema_sha256,
        before,
        after,
    }));
    if patch.0.is_null() {
        return Err(config_operation_error(
            "config.compare.patch_unavailable",
            "patch",
            "型付き差分を生成できません",
        ));
    }
    Ok(unsafe { reml_adt_new(CONFIG_CHANGED_TAG, patch.0) })
}

#[export_name = "reml_std_system_config_apply_diff"]
pub extern "C" fn reml_runtime_config_apply_diff(
    current: *mut c_void,
    patch: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    let current = OwnedValue(current);
    let patch = retained(patch);
    let result = (|| {
        let patch = unsafe { borrow_patch(&patch) }.ok_or_else(invalid_patch)?;
        if patch.type_id != type_id {
            return Err(type_mismatch());
        }
        let (schema, digest) = schema_and_digest(schema, type_id)?;
        if patch.schema_sha256 != digest {
            return Err(schema_mismatch());
        }
        if !unsafe { (schema.config_witness.equal)(current.0, patch.before.0) } {
            return Err(config_operation_error(
                "config.apply_diff.conflict",
                "before",
                "現在値が比較時の元の値と一致しません",
            ));
        }
        let output = unsafe { (schema.config_witness.apply)(patch.after.0) };
        if output.is_null() && !patch.after.0.is_null() {
            return Err(config_operation_error(
                "config.apply_diff.decode_failed",
                "after",
                "更新後の値を復元できません",
            ));
        }
        Ok(unsafe { reml_result_ok_payload(output) })
    })();
    result.unwrap_or_else(|error| error)
}

fn invalid_patch() -> *mut c_void {
    config_operation_error(
        "config.patch.invalid",
        "patch",
        "設定パッチの形式または内容が無効です",
    )
}

fn type_mismatch() -> *mut c_void {
    config_operation_error(
        "config.patch.type_mismatch",
        "type_id",
        "設定パッチの型が一致しません",
    )
}

fn schema_mismatch() -> *mut c_void {
    config_operation_error(
        "config.patch.schema_mismatch",
        "schema_sha256",
        "設定パッチのスキーマが一致しません",
    )
}

fn codec_payload(callback: *mut c_void, input: *mut c_void) -> Result<OwnedValue, *mut c_void> {
    let mut arguments = [input];
    let result = OwnedValue(unsafe { crate::callback::call(callback, &mut arguments) });
    if unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_ERR) } {
        return Err(result.into_raw());
    }
    if !unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_OK) } {
        return Err(invalid_patch());
    }
    Ok(retained(unsafe { reml_adt_payload(result.0) }))
}

fn encode_value(callback: *mut c_void, input: *mut c_void) -> Result<Value, *mut c_void> {
    let output = codec_payload(callback, input)?;
    unsafe { runtime_json_from_value(output.0) }
        .map(|json| json.as_serde().clone())
        .ok_or_else(invalid_patch)
}

fn encode_document(
    patch: &ConfigPatch,
    encoder: *mut c_void,
) -> Result<ConfigPatchDocument, *mut c_void> {
    let mut before = encode_value(encoder, patch.before.0)?;
    let mut after = encode_value(encoder, patch.after.0)?;
    if before == after {
        return Err(config_operation_error(
            "config.patch.codec_collision",
            "after",
            "変換後に比較前後の値を区別できません",
        ));
    }
    before.sort_all_objects();
    after.sort_all_objects();
    Ok(ConfigPatchDocument {
        format: PATCH_FORMAT.into(),
        type_id: format!("{:016x}", patch.type_id),
        schema_sha256: patch.schema_sha256.clone(),
        before,
        after,
    })
}

#[export_name = "reml_std_system_config_encode_patch"]
pub extern "C" fn reml_runtime_config_encode_patch(
    patch: *mut c_void,
    encoder: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let patch = retained(patch);
        let result = (|| {
            let patch = unsafe { borrow_patch(&patch) }.ok_or_else(invalid_patch)?;
            let document = encode_document(patch, encoder)?;
            let text = serde_json::to_string(&document).map_err(|_| invalid_patch())?;
            Ok(unsafe { reml_result_ok_payload(runtime_box_string(&text)) })
        })();
        result.unwrap_or_else(|error| error)
    })
}

#[export_name = "reml_std_system_config_patch_changes"]
pub extern "C" fn reml_runtime_config_patch_changes(
    patch: *mut c_void,
    encoder: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let patch = retained(patch);
        let result = (|| {
            let patch = unsafe { borrow_patch(&patch) }.ok_or_else(invalid_patch)?;
            let document = encode_document(patch, encoder)?;
            let change_set =
                crate::data::ChangeSet::from_entries(vec![crate::data::ChangeEntry::updated(
                    Vec::new(),
                    document.before,
                    document.after,
                )]);
            Ok(unsafe { reml_result_ok_payload(runtime_build_change_set_payload(&change_set)) })
        })();
        result.unwrap_or_else(|error| error)
    })
}

#[export_name = "reml_std_system_config_decode_patch"]
pub extern "C" fn reml_runtime_config_decode_patch(
    text: *mut c_void,
    schema: *mut c_void,
    decoder: *mut c_void,
    encoder: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let result = (|| {
            let text = unsafe { config_string_from_value(text) }
                .ok()
                .flatten()
                .ok_or_else(invalid_patch)?;
            let document: ConfigPatchDocument =
                serde_json::from_str(&text).map_err(|_| invalid_patch())?;
            if document.format != PATCH_FORMAT {
                return Err(config_operation_error(
                    "config.patch.version_unsupported",
                    "format",
                    "設定パッチの版に対応していません",
                ));
            }
            if document.type_id != format!("{type_id:016x}") {
                return Err(type_mismatch());
            }
            let (schema, digest) = schema_and_digest(schema, type_id)?;
            if document.schema_sha256 != digest {
                return Err(schema_mismatch());
            }
            let before = decode_value(decoder, encoder, document.before)?;
            let after = decode_value(decoder, encoder, document.after)?;
            if unsafe { (schema.config_witness.equal)(before.0, after.0) } {
                return Err(invalid_patch());
            }
            let patch = box_patch(ConfigPatch {
                magic: PATCH_MAGIC,
                type_id,
                schema_sha256: digest,
                before,
                after,
            });
            if patch.is_null() {
                return Err(invalid_patch());
            }
            Ok(unsafe { reml_result_ok_payload(patch) })
        })();
        result.unwrap_or_else(|error| error)
    })
}

fn decode_value(
    decoder: *mut c_void,
    encoder: *mut c_void,
    input: Value,
) -> Result<OwnedValue, *mut c_void> {
    let json = OwnedValue(runtime_json_value(crate::data::json::Json::from_serde(
        input.clone(),
    )));
    let decoded = codec_payload(decoder, json.0)?;
    if !unsafe { runtime_config_snapshot_is_immutable(decoded.0) }
        || encode_value(encoder, decoded.0)? != input
    {
        return Err(config_operation_error(
            "config.patch.codec_roundtrip",
            "patch",
            "保存した設定値を同じJSONに復元できません",
        ));
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change_set_abi::runtime_decode_change_set_payload;
    use crate::schema_abi::runtime_schema_into_ptr;
    use crate::{reml_box_i64, reml_unbox_i64, runtime_guard_diagnostic_from_public};

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn encode_int(_: *mut c_void, _: i64, args: *mut *mut c_void) -> *mut c_void {
        let value = unsafe { reml_unbox_i64(*args) };
        let json = runtime_json_value(crate::data::json::Json::integer(value));
        unsafe { reml_result_ok_payload(json) }
    }

    unsafe extern "C" fn decode_int(_: *mut c_void, _: i64, args: *mut *mut c_void) -> *mut c_void {
        let value =
            unsafe { runtime_json_from_value(*args) }.and_then(|json| json.as_serde().as_i64());
        match value {
            Some(int) => unsafe { reml_result_ok_payload(reml_box_i64(int)) },
            None => config_operation_error("test.codec.expected_int", "value", "expected Int"),
        }
    }

    #[test]
    fn config_compare_handles_independent_long_lists() {
        let schema =
            runtime_schema_into_ptr(RuntimeSchemaHandle::new(crate::data::Schema::default()));
        let list = || unsafe {
            OwnedValue(crate::runtime_owned_list(
                (0..512).map(|int| reml_box_i64(int)).collect(),
            ))
        };
        let left = list();
        let right = list();
        let compared = OwnedValue(reml_runtime_config_compare(left.0, right.0, schema, 8));
        assert!(unsafe { reml_is_ctor_tag(compared.0, RESULT_TAG_OK) });
        assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(compared.0), CONFIG_UNCHANGED_TAG) });
        crate::reml_runtime_data_schema_release(schema);
    }

    #[test]
    fn config_patch_document_checks_version_type_schema_and_values() {
        let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(
            crate::data::Schema::builder("IntConfig").finish(),
        ));
        let encoder = OwnedValue(unsafe {
            reml_closure_new(std::ptr::null_mut(), encode_int as *mut c_void)
        });
        let decoder = OwnedValue(unsafe {
            reml_closure_new(std::ptr::null_mut(), decode_int as *mut c_void)
        });
        let before = OwnedValue(unsafe { reml_box_i64(1) });
        let after = OwnedValue(unsafe { reml_box_i64(2) });
        let compared = OwnedValue(reml_runtime_config_compare(before.0, after.0, schema, 7));
        assert!(unsafe { reml_is_ctor_tag(compared.0, RESULT_TAG_OK) });
        let comparison = unsafe { reml_adt_payload(compared.0) };
        assert!(unsafe { reml_is_ctor_tag(comparison, CONFIG_CHANGED_TAG) });
        let patch = unsafe { reml_adt_payload(comparison) };
        let review = OwnedValue(reml_runtime_config_patch_changes(patch, encoder.0));
        assert!(unsafe { reml_is_ctor_tag(review.0, RESULT_TAG_OK) });
        let changes = unsafe { runtime_decode_change_set_payload(reml_adt_payload(review.0)) }
            .expect("review");
        assert_eq!(changes.entries[0].previous, Some(Value::from(1)));
        assert_eq!(changes.entries[0].current, Some(Value::from(2)));
        assert!(changes.entries[0].path.is_empty());

        let encoded = OwnedValue(reml_runtime_config_encode_patch(patch, encoder.0));
        assert!(unsafe { reml_is_ctor_tag(encoded.0, RESULT_TAG_OK) });
        let text = unsafe { reml_adt_payload(encoded.0) };
        let restored = OwnedValue(reml_runtime_config_decode_patch(
            text, schema, decoder.0, encoder.0, 7,
        ));
        assert!(unsafe { reml_is_ctor_tag(restored.0, RESULT_TAG_OK) });
        let applied = OwnedValue(reml_runtime_config_apply_diff(
            unsafe { reml_box_i64(1) },
            unsafe { reml_adt_payload(restored.0) },
            schema,
            7,
        ));
        assert!(unsafe { reml_is_ctor_tag(applied.0, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(applied.0)) }, 2);

        let document = unsafe { config_string_from_value(text) }.unwrap().unwrap();
        let valid: Value = serde_json::from_str(&document).expect("JSON document");
        for (key, value, code) in [
            (
                "format",
                Value::from("reml.config.patch/999"),
                "config.patch.version_unsupported",
            ),
            (
                "type_id",
                Value::from("0000000000000008"),
                "config.patch.type_mismatch",
            ),
            (
                "schema_sha256",
                Value::from("not-this-schema"),
                "config.patch.schema_mismatch",
            ),
            ("extra", Value::Bool(true), "config.patch.invalid"),
            ("after", Value::from("invalid"), "test.codec.expected_int"),
            ("after", Value::from(1), "config.patch.invalid"),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = value;
            let text = OwnedValue(unsafe { runtime_box_string(&invalid.to_string()) });
            let rejected = OwnedValue(reml_runtime_config_decode_patch(
                text.0, schema, decoder.0, encoder.0, 7,
            ));
            assert!(unsafe { reml_is_ctor_tag(rejected.0, RESULT_TAG_ERR) });
            let diagnostic =
                unsafe { runtime_guard_diagnostic_from_public(reml_adt_payload(rejected.0)) }
                    .expect("diagnostic");
            assert_eq!(diagnostic.code, code);
        }
        crate::reml_runtime_data_schema_release(schema);
    }
}
