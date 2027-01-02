//! ランタイムが返すエラーとレコードの組み立て。GPU、GUI、音声が使う。

use std::{collections::BTreeMap, ffi::c_void};

pub(crate) unsafe fn error_record(
    kind: i32,
    code: &str,
    message: &str,
    context: BTreeMap<String, String>,
) -> *mut c_void {
    const SCHEMA: &[u8] = b"kind\x1fcode\x1fmessage\x1fcontext";
    unsafe {
        let mut fields = crate::Map_u002Eempty_map();
        for (key, value) in context {
            fields = crate::collections_map_abi::runtime_map_insert_owned_local(
                fields,
                crate::runtime_box_string(&key),
                crate::runtime_box_string(&value),
            );
        }
        named_record(
            vec![
                crate::reml_adt_new(kind, std::ptr::null_mut()),
                crate::runtime_box_string(code),
                crate::runtime_box_string(message),
                fields,
            ],
            SCHEMA,
        )
    }
}

pub(crate) unsafe fn named_record(fields: Vec<*mut c_void>, schema: &[u8]) -> *mut c_void {
    unsafe {
        let record = crate::runtime_owned_record(fields);
        if !record.is_null() {
            crate::reml_source_metadata_register_record(
                record,
                schema.as_ptr(),
                schema.len() as i64,
            );
        }
        record
    }
}
