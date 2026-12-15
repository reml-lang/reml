//! Tests collection results, rejection behavior, and ownership.
use super::*;

pub(super) fn collections_slot_arc_retains_its_value_until_replaced() {
    use crate::buffer_abi::{
        reml_slot_get_checked_v1, reml_slot_new_checked_v1, reml_slot_set_checked_v1,
    };

    unsafe {
        let first = reml_box_i64(20);
        let slot = reml_slot_new_checked_v1(first);
        crate::dec_ref(first);
        let snapshot = reml_slot_get_checked_v1(slot);
        assert_eq!(reml_unbox_i64(snapshot), 20);
        crate::dec_ref(snapshot);

        let second = reml_box_i64(30);
        reml_slot_set_checked_v1(slot, second);
        crate::dec_ref(second);
        let snapshot = reml_slot_get_checked_v1(slot);
        assert_eq!(reml_unbox_i64(snapshot), 30);
        crate::dec_ref(snapshot);
        crate::dec_ref(slot);
    }
}

pub(super) fn collections_list_head_returns_owned_elements_from_lists_and_arrays() {
    let list_value = unsafe { reml_box_i64(41) };
    let list = unsafe { super::super::List_u002Epush_front(std::ptr::null_mut(), list_value) };
    unsafe { crate::dec_ref(list_value) };
    let list_head = super::super::reml_runtime_list_head(list);
    unsafe { crate::dec_ref(list) };
    assert_eq!(unsafe { reml_unbox_i64(list_head) }, 41);
    unsafe { crate::dec_ref(list_head) };

    let array_value = unsafe { reml_box_i64(42) };
    let mut items = [array_value];
    let array = unsafe { super::super::reml_array_from(1, items.as_mut_ptr()) };
    unsafe { crate::dec_ref(array_value) };
    let array_head = super::super::reml_runtime_list_head(array);
    unsafe { crate::dec_ref(array) };
    assert_eq!(unsafe { reml_unbox_i64(array_head) }, 42);
    unsafe { crate::dec_ref(array_head) };

    assert!(super::super::reml_runtime_list_head(std::ptr::null_mut()).is_null());
}

pub(super) fn collections_slot_arc_shares_ownership_and_updates_after_share() {
    use crate::buffer_abi::{
        reml_slot_get_checked_v1, reml_slot_new_checked_v1, reml_slot_set_checked_v1,
        reml_slot_share_checked_v1,
    };

    unsafe {
        let first = reml_box_i64(20);
        let original = reml_slot_new_checked_v1(first);
        crate::dec_ref(first);
        let shared = reml_slot_share_checked_v1(original);
        let snapshot = reml_slot_get_checked_v1(shared);
        assert_eq!(reml_unbox_i64(snapshot), 20);

        let second = reml_box_i64(30);
        reml_slot_set_checked_v1(shared, second);
        crate::dec_ref(second);
        let updated = reml_slot_get_checked_v1(original);
        assert_eq!(reml_unbox_i64(updated), 30);
        crate::dec_ref(updated);
        crate::dec_ref(original);
        crate::dec_ref(shared);
        assert_eq!(reml_unbox_i64(snapshot), 20);
        crate::dec_ref(snapshot);
    }
}

pub(super) fn collections_table_load_csv_bridge_supports_compiled_smoke_first_lane() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let fixture_dir = repo_root.join(
            "reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-collections-table-load-csv-smoke/runtime-fixture",
        );
    std::fs::create_dir_all(&fixture_dir).expect("fixture dir should exist");
    let fixture_path = fixture_dir.join("bridge-owner.csv");
    std::fs::write(&fixture_path, "alpha,1\nbeta,2\n").expect("fixture write should succeed");

    let path = boxed_leaked_string_value(fixture_path.to_string_lossy().into_owned());
    let loaded = super::super::reml_std_collections_table_load_csv_export(path);
    unsafe { super::super::dec_ref(path) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Table.load_csv should return Ok for canonical csv fixture"
    );

    let table = decode_ok_payload(loaded);
    let map = unsafe { crate::collections_table_abi::reml_table_freeze_checked_v2(table) };
    assert!(
        super::super::Map_u002Econtains(
            map,
            crate::parse::ffi::reml_string_t {
                data: "alpha".as_ptr(),
                length: "alpha".len() as i64,
            },
        ),
        "loaded table should expose alpha key through Table.freeze + Map.contains"
    );
    unsafe {
        super::super::dec_ref(map);
        super::super::dec_ref(loaded);
    }
}

pub(super) fn collections_table_load_csv_bridge_surfaces_guard_diagnostic_for_missing_path() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let missing = repo_root.join(
            "reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-collections-table-load-csv-invalid-smoke/runtime-fixture/missing.csv",
        );

    let path = boxed_leaked_string_value(missing.to_string_lossy().into_owned());
    let loaded = super::super::reml_std_collections_table_load_csv_export(path);
    unsafe { super::super::dec_ref(path) };
    assert!(
        unsafe { reml_is_ctor_Err(loaded) },
        "Table.load_csv should return Err for missing csv fixture"
    );

    let payload = decode_err_payload(loaded);
    let code = unsafe { super::super::reml_field_access(payload, c"7".as_ptr()) };
    assert_eq!(
        unbox_string_value(code),
        "collections.table.load_csv_failed",
        "missing path should preserve current guard diagnostic code"
    );
    unsafe { super::super::dec_ref(loaded) };
}
