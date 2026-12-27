//! Native table layout, map conversion, and CSV provider diagnostics and ownership.
use super::buffer_abi::{call_table, hold_table, wrap_table_owned};
use super::collections_iter_owner::runtime_box_iter_values_owned;
use super::collections_key_abi::{
    reml_collection_key_layout_attach, reml_collection_key_layout_inherit, KeyLayoutOwner,
};
use super::collections_map_abi::runtime_map_insert_borrowed_values_owned_map;
use super::{
    config_string_from_value, dec_ref, inc_ref, reml_call_with_owned_args_v1, reml_get_type_tag,
    reml_panic_generation, reml_private_table_find, reml_private_table_insert,
    reml_private_table_len, reml_private_table_new, reml_private_table_remove, reml_result_err_payload,
    reml_result_ok_payload, reml_tuple_from, runtime_box_string,
    runtime_build_guard_diagnostic_payload, Map_u002Eempty_map, REML_TAG_TABLE,
};
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_option_some(value: *mut c_void) -> *mut c_void;
    fn reml_option_payload(option: *mut c_void) -> *mut c_void;
}

#[repr(C)]
struct RuntimeTableEntry {
    key: usize,
    value: usize,
    next: *mut RuntimeTableEntry,
}

#[repr(C)]
struct RuntimeTableHandle {
    head: *mut RuntimeTableEntry,
}

unsafe fn raw_table_with_layout(data: *const u8, length: i64) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return std::ptr::null_mut();
    };
    let table = unsafe { reml_private_table_new() };
    unsafe { reml_collection_key_layout_attach(table, layout.get()) };
    table
}

#[no_mangle]
pub extern "C" fn reml_table_new_checked_v2() -> *mut c_void {
    wrap_table_owned(unsafe { reml_private_table_new() })
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_new_typed_v2(data: *const u8, length: i64) -> *mut c_void {
    wrap_table_owned(unsafe { raw_table_with_layout(data, length) })
}

unsafe fn remove_entry(table: *mut c_void, key: *mut c_void) -> Option<(*mut c_void, *mut c_void)> {
    let mut removed_key = std::ptr::null_mut();
    let mut removed_value = std::ptr::null_mut();
    if unsafe { reml_private_table_remove(table, key, &mut removed_key, &mut removed_value) } {
        Some((removed_key, removed_value))
    } else {
        None
    }
}

unsafe fn removed_value(removed: Option<(*mut c_void, *mut c_void)>) -> *mut c_void {
    let Some((key, value)) = removed else {
        return std::ptr::null_mut();
    };
    unsafe {
        dec_ref(key);
        reml_option_some(value)
    }
}

/// テーブルから外した値を呼び出し元に移す。
#[no_mangle]
pub unsafe extern "C" fn reml_table_remove_checked_v2(
    table: *mut c_void,
    key: *mut c_void,
) -> *mut c_void {
    let removed = unsafe { call_table(table, true, |raw| remove_entry(raw, key)) };
    unsafe {
        dec_ref(key);
        removed_value(removed)
    }
}

/// 値の複製を `Option` で返し、テーブルは変更しない。
#[no_mangle]
pub unsafe extern "C" fn reml_table_get_checked_v2(
    table: *mut c_void,
    key: *mut c_void,
) -> *mut c_void {
    unsafe {
        call_table(table, false, |raw| {
            let place = reml_private_table_find(raw, key);
            (!place.is_null()).then(|| {
                let value = *place;
                inc_ref(value);
                value
            })
        })
        .map_or(std::ptr::null_mut(), |value| reml_option_some(value))
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_contains_key_checked_v2(
    table: *mut c_void,
    key: *mut c_void,
) -> bool {
    unsafe {
        call_table(table, false, |raw| {
            !reml_private_table_find(raw, key).is_null()
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_len_checked_v2(table: *mut c_void) -> i64 {
    unsafe { call_table(table, false, |raw| reml_private_table_len(raw)) }
}

/// 値の所有権を更新関数へ渡して呼ぶ。panic した場合は `Err` を返す。
///
/// 結果の `Some` は呼び出し元が所有する値、`None` は項目の削除を表す。
pub(super) unsafe fn transform_option(
    current: Option<*mut c_void>,
    transform: *mut c_void,
) -> Result<Option<*mut c_void>, ()> {
    let option = current.map_or(std::ptr::null_mut(), |value| unsafe {
        reml_option_some(value)
    });
    let mut owned = [u8::from(!option.is_null())];
    let mut args = [option, owned.as_mut_ptr().cast()];
    let before = unsafe { reml_panic_generation() };
    let next = unsafe {
        reml_call_with_owned_args_v1(transform, 1, args.as_mut_ptr(), std::ptr::null_mut(), true)
    };
    if unsafe { reml_panic_generation() } != before {
        return Err(());
    }
    if next.is_null() {
        return Ok(None);
    }
    let value = unsafe { reml_option_payload(next) };
    unsafe {
        inc_ref(value);
        dec_ref(next);
    }
    Ok(Some(value))
}

/// 更新関数の実行中は書き込みの借用を保ち、既存の項目の位置を変えない。
#[no_mangle]
pub unsafe extern "C" fn reml_table_update_checked_v2(
    table: *mut c_void,
    key: *mut c_void,
    transform: *mut c_void,
) {
    let held = unsafe { hold_table(table) };
    if held.is_null() {
        return;
    }
    // 値を取り出している間も項目は残す。空いた位置は、呼び出しの後で埋めるか取り除く。
    let current = unsafe {
        call_table(held, true, |raw| {
            let place = reml_private_table_find(raw, key);
            (!place.is_null()).then(|| std::ptr::replace(place, std::ptr::null_mut()))
        })
    };
    let next = unsafe { transform_option(current, transform) };
    unsafe {
        if let Ok(Some(value)) = next {
            // 呼び出し元のキーは借用なので、格納側が受け取る分を保持する。
            inc_ref(key);
            super::buffer_abi::reml_table_insert_checked_v2(held, key, value);
        } else if current.is_some() {
            if let Some((stored, _)) = call_table(held, true, |raw| remove_entry(raw, key)) {
                dec_ref(stored);
            }
        }
        dec_ref(held);
    }
}

pub(super) unsafe fn raw_insert_borrowed(
    table: *mut c_void,
    key: *mut c_void,
    value: *mut c_void,
) -> bool {
    let mut previous = std::ptr::null_mut();
    let inserted = unsafe { reml_private_table_insert(table, key, value, &mut previous) };
    unsafe { dec_ref(previous) };
    inserted
}

/// 内部構築に使うキーと値の所有権を受け取る。
pub(super) unsafe fn runtime_table_insert_owned_local(
    table: *mut c_void,
    key: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    let inserted = unsafe { raw_insert_borrowed(table, key, value) };
    unsafe {
        dec_ref(key);
        dec_ref(value);
    }
    if inserted {
        table
    } else {
        unsafe { dec_ref(table) };
        std::ptr::null_mut()
    }
}

fn raw_to_map(table_ptr: *mut c_void) -> *mut c_void {
    if table_ptr.is_null() {
        return unsafe { Map_u002Eempty_map() };
    }
    if unsafe { reml_get_type_tag(table_ptr) } != REML_TAG_TABLE {
        return std::ptr::null_mut();
    }
    let entries = unsafe { table_entries(table_ptr) };
    let mut map = unsafe { Map_u002Eempty_map() };
    unsafe { reml_collection_key_layout_inherit(map, table_ptr) };
    for (key, value) in entries {
        map = unsafe { runtime_map_insert_borrowed_values_owned_map(map, key, value) };
    }
    map
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_freeze_checked_v2(table: *mut c_void) -> *mut c_void {
    unsafe { call_table(table, false, raw_to_map) }
}

/// Borrows the table and returns an independent iterator owning the pairs in insertion order.
fn raw_iter(table_ptr: *mut c_void) -> *mut c_void {
    if table_ptr.is_null() {
        return runtime_box_iter_values_owned(Vec::new());
    }
    if unsafe { reml_get_type_tag(table_ptr) } != REML_TAG_TABLE {
        return std::ptr::null_mut();
    }
    let pairs = unsafe { table_entries(table_ptr) }
        .into_iter()
        .map(|(key, value)| unsafe {
            let mut elements = [key, value];
            reml_tuple_from(2, elements.as_mut_ptr())
        })
        .collect();
    runtime_box_iter_values_owned(pairs)
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_iter_checked_v2(table: *mut c_void) -> *mut c_void {
    unsafe { call_table(table, false, raw_iter) }
}

fn load_csv(path: *mut c_void, has_header: bool) -> *mut c_void {
    if !unsafe { crate::reml_path_has_native_style(path) } {
        return unsafe { table_path_decode_error("path style does not match the host") };
    }
    let path = match unsafe { config_string_from_value(path) } {
        Ok(Some(path)) => path,
        Ok(None) => String::new(),
        Err(message) => {
            return unsafe { table_path_decode_error(&message) };
        }
    };

    let path = std::path::Path::new(&path);
    let result = if has_header {
        crate::prelude::collectors::table_load_csv_with_header(path)
    } else {
        crate::prelude::collectors::table_load_csv(path)
    };
    match result {
        Ok(table) => unsafe { csv_table_payload(table) },
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[export_name = "reml_std_collections_table_load_csv_v2"]
pub extern "C" fn reml_std_collections_table_load_csv_export(path: *mut c_void) -> *mut c_void {
    load_csv(path, false)
}

#[export_name = "reml_std_collections_table_load_csv_with_header_v2"]
pub extern "C" fn reml_std_collections_table_load_csv_with_header_export(
    path: *mut c_void,
) -> *mut c_void {
    load_csv(path, true)
}

unsafe fn table_entries(table_ptr: *mut c_void) -> Vec<(*mut c_void, *mut c_void)> {
    let table = unsafe { &*(table_ptr as *const RuntimeTableHandle) };
    let mut entries = Vec::new();
    let mut node = table.head;
    while !node.is_null() {
        let entry = unsafe { &*node };
        entries.push((entry.key as *mut c_void, entry.value as *mut c_void));
        node = entry.next;
    }
    entries
}

unsafe fn table_path_decode_error(message: &str) -> *mut c_void {
    unsafe {
        csv_table_error(
            "collections.table.decode.invalid",
            format!("table load_csv path decode failed: {message}"),
        )
    }
}

unsafe fn csv_table_error(code: &'static str, message: String) -> *mut c_void {
    let diagnostic = crate::prelude::ensure::GuardDiagnostic {
        code,
        domain: "runtime",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    };
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

unsafe fn csv_table_payload(
    table: crate::prelude::collectors::Table<String, String>,
) -> *mut c_void {
    let mut runtime_table = unsafe { reml_private_table_new() };
    for (key, value) in table.into_entries() {
        if runtime_table.is_null() {
            break;
        }
        let key = unsafe { runtime_box_string(&key) };
        let value = unsafe { runtime_box_string(&value) };
        runtime_table = unsafe { runtime_table_insert_owned_local(runtime_table, key, value) };
    }
    if runtime_table.is_null() {
        return unsafe {
            csv_table_error(
                "collections.table.allocation_failed",
                "table load_csv could not allocate table storage".into(),
            )
        };
    }
    unsafe { reml_result_ok_payload(wrap_table_owned(runtime_table)) }
}

#[cfg(test)]
mod table_boundary_tests {
    use super::*;
    use crate::collections_iter_owner::runtime_iter_values_from_input;
    use crate::collections_map_abi::runtime_map_entries;
    use crate::{
        reml_adt_payload, reml_box_float, reml_box_i64, reml_field_access, reml_is_ctor_tag,
        reml_tuple_get, reml_unbox_i64, reml_unbox_string, runtime_string_from_abi, RESULT_TAG_ERR,
    };

    #[test]
    fn table_to_map_contains_one_nan_key_with_the_latest_value() {
        let mut table = unsafe { reml_private_table_new() };
        for (key, value) in [(f64::NAN, 1), (-f64::NAN, 2)] {
            table = unsafe {
                runtime_table_insert_owned_local(table, reml_box_float(key), reml_box_i64(value))
            };
        }
        let map = raw_to_map(table);
        unsafe { dec_ref(table) };
        let entries = unsafe { runtime_map_entries(map) }.unwrap();
        let values = entries
            .iter()
            .map(|(_, value)| unsafe { reml_unbox_i64(*value) })
            .collect::<Vec<_>>();
        assert_eq!(values, [2]);
        unsafe { dec_ref(map) };
    }

    #[test]
    fn table_to_map_handles_nil_checks_types_and_owns_order_independently() {
        let empty = raw_to_map(std::ptr::null_mut());
        assert!(unsafe { runtime_map_entries(empty) }.unwrap().is_empty());
        let invalid = unsafe { reml_box_i64(5) };
        assert!(raw_to_map(invalid).is_null());
        let table = unsafe {
            runtime_table_insert_owned_local(
                reml_private_table_new(),
                reml_box_i64(2),
                reml_box_i64(20),
            )
        };
        let table =
            unsafe { runtime_table_insert_owned_local(table, reml_box_i64(1), reml_box_i64(10)) };
        let map = raw_to_map(table);
        unsafe {
            dec_ref(table);
            dec_ref(empty);
            dec_ref(invalid);
        }
        let entries = unsafe { runtime_map_entries(map) }.unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|(key, value)| unsafe { (reml_unbox_i64(*key), reml_unbox_i64(*value)) })
                .collect::<Vec<_>>(),
            vec![(1, 10), (2, 20)]
        );
        unsafe { dec_ref(map) };
    }

    #[test]
    fn table_iter_preserves_original_insertion_order_after_updates_and_release() {
        unsafe {
            let table = runtime_table_insert_owned_local(
                reml_private_table_new(),
                reml_box_i64(2),
                reml_box_i64(20),
            );
            let table = runtime_table_insert_owned_local(table, reml_box_i64(1), reml_box_i64(10));
            let iter = raw_iter(table);
            let table = runtime_table_insert_owned_local(table, reml_box_i64(2), reml_box_i64(200));
            dec_ref(table);
            let pairs = runtime_iter_values_from_input(iter).unwrap();
            let values: Vec<_> = pairs
                .into_iter()
                .map(|pair| {
                    (
                        reml_unbox_i64(reml_tuple_get(pair, 0)),
                        reml_unbox_i64(reml_tuple_get(pair, 1)),
                    )
                })
                .collect();
            assert_eq!(values, vec![(2, 20), (1, 10)]);
            dec_ref(iter);
        }
    }

    #[test]
    fn table_remove_preserves_a_present_none_value_and_unlinks_the_key() {
        unsafe {
            let key = reml_box_i64(1);
            let table = reml_table_new_checked_v2();
            crate::inc_ref(key);
            crate::buffer_abi::reml_table_insert_checked_v2(table, key, std::ptr::null_mut());

            crate::inc_ref(key);
            let removed = reml_table_remove_checked_v2(table, key);
            assert!(!removed.is_null());
            assert!(reml_adt_payload(removed).is_null());
            crate::inc_ref(key);
            assert!(reml_table_remove_checked_v2(table, key).is_null());
            assert!(call_table(table, false, |raw| table_entries(raw).is_empty()));

            dec_ref(table);
            dec_ref(key);
            dec_ref(removed);
        }
    }

    #[test]
    fn table_csv_exposes_the_two_duplicate_record_locations() {
        let path = std::env::temp_dir().join(format!(
            "reml-table-csv-duplicate-{}.csv",
            std::process::id()
        ));
        std::fs::write(&path, b"key,value\na,1\nb,\"one\ntwo\"\na,3").unwrap();
        let result = unsafe {
            let input = runtime_box_string(path.to_str().unwrap());
            let result = reml_std_collections_table_load_csv_with_header_export(input);
            dec_ref(input);
            result
        };
        std::fs::remove_file(path).unwrap();
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let diagnostic =
            unsafe { crate::runtime_guard_diagnostic_from_public(reml_adt_payload(result)) }
                .unwrap();
        unsafe { dec_ref(result) };
        assert_eq!(diagnostic.code, "collections.table.csv.duplicate_key");
        let fields = &diagnostic.extensions["prelude.collector"];
        assert_eq!(fields["key"], "a");
        assert_eq!(
            fields["first_location"],
            serde_json::json!({"data_record": 1, "line": 2, "byte_offset": 10})
        );
        assert_eq!(
            fields["location"],
            serde_json::json!({"data_record": 3, "line": 5, "byte_offset": 26})
        );
    }

    #[test]
    fn table_csv_distinguishes_invalid_path_type_from_missing_provider() {
        let invalid = unsafe { reml_box_i64(5) };
        for (input, expected) in [
            (invalid, "collections.table.decode.invalid"),
            (std::ptr::null_mut(), "collections.table.load_csv_failed"),
        ] {
            let result = reml_std_collections_table_load_csv_export(input);
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
            let diagnostic = unsafe { reml_adt_payload(result) };
            let code = unsafe { reml_field_access(diagnostic, c"7".as_ptr()) };
            assert_eq!(
                unsafe { runtime_string_from_abi(reml_unbox_string(code)) },
                expected
            );
            if !input.is_null() {
                let message = unsafe { reml_field_access(diagnostic, c"2".as_ptr()) };
                assert_eq!(
                    unsafe { runtime_string_from_abi(reml_unbox_string(message)) },
                    "table load_csv path decode failed: value is not a string"
                );
                assert_eq!(unsafe { reml_unbox_i64(invalid) }, 5);
            }
            unsafe { dec_ref(result) };
        }
        unsafe { dec_ref(invalid) };
    }

    #[test]
    fn table_hash_index_preserves_insertion_order_across_rehash_and_remove() {
        use crate::buffer_abi::reml_table_insert_checked_v2;
        let table = reml_table_new_checked_v2();
        unsafe {
            for i in 0..40 {
                let k = reml_box_i64(i);
                let v = reml_box_i64(i * 10);
                reml_table_insert_checked_v2(table, k, v);
            }
            // Update existing key without changing insertion order.
            reml_table_insert_checked_v2(table, reml_box_i64(5), reml_box_i64(555));

            // Remove head (0), middle (20), tail (39).
            for target in [0, 20, 39] {
                let k = reml_box_i64(target);
                let removed = reml_table_remove_checked_v2(table, k);
                assert_eq!(reml_unbox_i64(removed), target * 10);
                dec_ref(removed);
            }

            let entries = call_table(table, false, |raw| {
                table_entries(raw)
                    .into_iter()
                    .map(|(k, v)| (reml_unbox_i64(k), reml_unbox_i64(v)))
                    .collect::<Vec<_>>()
            });
            assert_eq!(entries.len(), 37);
            assert_eq!(entries[0], (1, 10));
            assert_eq!(entries[4], (5, 555));
            assert_eq!(entries.last().copied(), Some((38, 380)));
            dec_ref(table);
        }
    }
}
