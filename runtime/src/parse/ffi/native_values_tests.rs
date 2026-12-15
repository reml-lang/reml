//! Compares tags, fields, negative values, and rejection order with the original native scalar and record decoding.
use super::*;
fn before_bool_from_value(value: *mut c_void) -> Option<bool> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { reml_unbox_bool(value) })
}

fn before_i64_from_value(value: *mut c_void) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    Some(unsafe { reml_unbox_i64(value) })
}

fn before_usize_from_value(value: *mut c_void) -> Option<usize> {
    let raw = before_i64_from_value(value)?;
    if raw < 0 {
        return None;
    }
    Some(raw as usize)
}

fn before_field_ptr(record: *mut c_void, index: usize) -> *mut c_void {
    let idx = index.to_string();
    let cstr = CString::new(idx).unwrap_or_else(|_| CString::new("0").unwrap());
    unsafe { reml_field_access(record, cstr.as_ptr()) }
}

fn before_record_field_count(record: *mut c_void) -> i64 {
    if record.is_null() {
        return 0;
    }
    let tag = unsafe { reml_get_type_tag(record) };
    if tag != 0 && tag != REML_TAG_RECORD {
        return 0;
    }
    let record = record as *const reml_record_t;
    if record.is_null() {
        return 0;
    }
    let field_count = unsafe { (*record).field_count };
    if field_count <= 0 {
        return 0;
    }
    let values = unsafe { (*record).values };
    if values.is_null() {
        return 0;
    }
    field_count
}
use super::super::{
    dec_ref, reml_box_bool, reml_box_i64, reml_record_from, reml_source_metadata_register_record,
};
#[test]
fn native_scalars_preserve_null_tags_negative_values_and_integer_endpoints() {
    assert_eq!(
        before_bool_from_value(std::ptr::null_mut()),
        bool_from_value(std::ptr::null_mut())
    );
    assert_eq!(
        before_i64_from_value(std::ptr::null_mut()),
        i64_from_value(std::ptr::null_mut())
    );
    assert_eq!(
        before_usize_from_value(std::ptr::null_mut()),
        usize_from_value(std::ptr::null_mut())
    );
    for value in [i64::MIN, -1, 0, 1, i64::MAX] {
        let raw = unsafe { reml_box_i64(value) };
        assert_eq!(before_i64_from_value(raw), i64_from_value(raw));
        assert_eq!(before_usize_from_value(raw), usize_from_value(raw));
        assert_eq!(before_bool_from_value(raw), bool_from_value(raw));
        unsafe { dec_ref(raw) };
    }
    for value in [0, 1] {
        let raw = unsafe { reml_box_bool(value) };
        assert_eq!(before_bool_from_value(raw), bool_from_value(raw));
        unsafe { dec_ref(raw) };
    }
}
#[test]
fn native_records_preserve_tag_zero_compatibility_shape_and_borrow_order() {
    assert_eq!(
        before_record_field_count(std::ptr::null_mut()),
        record_field_count(std::ptr::null_mut())
    );
    let invalid = unsafe { reml_box_bool(1) };
    assert_eq!(
        before_record_field_count(invalid),
        record_field_count(invalid)
    );
    unsafe { dec_ref(invalid) };
    let children = [unsafe { reml_box_i64(10) }, unsafe { reml_box_i64(20) }];
    let mut fields = children;
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { reml_source_metadata_register_record(record, b"a\x1fb".as_ptr(), 3) };
    assert_eq!(
        before_record_field_count(record),
        record_field_count(record)
    );
    for index in [0, 1] {
        assert_eq!(before_field_ptr(record, index), field_ptr(record, index));
    }
    let view = record.cast::<reml_record_t>();
    let saved_count = unsafe { (*view).field_count };
    let saved_values = unsafe { (*view).values };
    for count in [i64::MIN, -1, 0, 1, 2] {
        unsafe { (*view).field_count = count };
        assert_eq!(
            before_record_field_count(record),
            record_field_count(record)
        );
    }
    unsafe {
        (*view).field_count = 2;
        (*view).values = std::ptr::null_mut()
    };
    assert_eq!(
        before_record_field_count(record),
        record_field_count(record)
    );
    unsafe {
        (*view).field_count = saved_count;
        (*view).values = saved_values;
        dec_ref(record);
        for child in children {
            dec_ref(child)
        }
    };
    let raw = unsafe { super::super::mem_alloc(std::mem::size_of::<reml_record_t>()) };
    let payload = raw.cast::<reml_record_t>();
    unsafe {
        payload.write(reml_record_t {
            field_count: 2,
            values: fields.as_mut_ptr(),
        })
    };
    assert_eq!(unsafe { reml_get_type_tag(raw) }, 0);
    assert_eq!(before_record_field_count(raw), record_field_count(raw));
    assert_eq!(record_field_count(raw), 2);
    unsafe { (*payload).values = std::ptr::null_mut() };
    assert_eq!(before_record_field_count(raw), record_field_count(raw));
    assert_eq!(record_field_count(raw), 0);
    unsafe { raw_free(raw) };
}
#[test]
fn integer_unbox_wrong_tag_matches_legacy_exit_and_diagnostic() {
    if let Ok(mode) = std::env::var("CMR_NATIVE_VALUES_CHILD") {
        let raw = unsafe { reml_box_bool(1) };
        match mode.as_str() {
            "before-i64" => {
                before_i64_from_value(raw);
            }
            "current-i64" => {
                i64_from_value(raw);
            }
            "before-usize" => {
                before_usize_from_value(raw);
            }
            "current-usize" => {
                usize_from_value(raw);
            }
            _ => {
                let mut fields = [raw];
                let record = unsafe { reml_record_from(1, fields.as_mut_ptr()) };
                let index = if mode.ends_with("max") { usize::MAX } else { 1 };
                if mode.starts_with("before") {
                    before_field_ptr(record, index);
                } else {
                    field_ptr(record, index);
                }
            }
        }
        panic!("Native拒否が必要です");
    }
    let exe = std::env::current_exe().unwrap();
    for leaf in ["i64", "usize", "field-1", "field-max"] {
        let outputs=["before","current"].map(|side|std::process::Command::new(&exe).args(["parse::ffi::native_values::tests::integer_unbox_wrong_tag_matches_legacy_exit_and_diagnostic","--exact","--nocapture"]).env("CMR_NATIVE_VALUES_CHILD",format!("{side}-{leaf}")).output().unwrap());
        assert_eq!(outputs[0].status.code(), Some(1));
        assert_eq!(outputs[0].status.code(), outputs[1].status.code());
        for output in outputs {
            assert!(String::from_utf8_lossy(&output.stderr).contains(
                if leaf.starts_with("field") {
                    "record field index out of bounds"
                } else {
                    "i64 unbox type tag mismatch"
                }
            ));
        }
    }
}

unsafe extern "C" {
    #[link_name = "mem_free"]
    fn raw_free(raw: *mut c_void);
}
