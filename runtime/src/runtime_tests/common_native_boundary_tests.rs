use super::*;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

unsafe extern "C" fn release_probe(payload: *mut c_void) {
    let releases = unsafe { Box::from_raw(payload.cast::<Arc<AtomicUsize>>()) };
    releases.fetch_add(1, Ordering::SeqCst);
}

fn probe(releases: &Arc<AtomicUsize>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(Arc::clone(releases))).cast();
    unsafe { reml_foreign_owner_new(payload, release_probe as *mut c_void) }
}

#[test]
fn string_abi_layout_and_public_leaf_signatures_remain_common_connections() {
    use std::mem::{align_of, offset_of, size_of};
    assert_eq!(
        size_of::<RuntimeAbiString>(),
        size_of::<crate::parse::ffi::reml_string_t>()
    );
    assert_eq!(
        align_of::<RuntimeAbiString>(),
        align_of::<crate::parse::ffi::reml_string_t>()
    );
    assert_eq!(
        offset_of!(RuntimeAbiString, data),
        offset_of!(crate::parse::ffi::reml_string_t, data)
    );
    assert_eq!(
        offset_of!(RuntimeAbiString, length),
        offset_of!(crate::parse::ffi::reml_string_t, length)
    );
    let _option: extern "C" fn(*mut c_void) -> bool = Option_u002Eis_some;
    let _cocoa: extern "C" fn(crate::parse::ffi::reml_string_t) -> i64 =
        std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len;
    let value = unsafe { reml_box_i64(7) };
    assert!(!Option_u002Eis_some(std::ptr::null_mut()));
    assert!(Option_u002Eis_some(value));
    unsafe { dec_ref(value) };
}

#[test]
fn common_unit_string_and_result_transfer_do_not_add_child_refs() {
    let releases = Arc::new(AtomicUsize::new(0));
    unsafe {
        let unit = runtime_config_unit_payload();
        assert_eq!(reml_get_type_tag(unit), REML_TAG_STRING);
        assert_eq!(runtime_string_from_abi(reml_unbox_string(unit)), "");
        dec_ref(unit);
        let value = probe(&releases);
        let result = ok_result(value);
        assert!(reml_is_ctor_tag(result, RESULT_TAG_OK));
        assert_eq!(reml_adt_payload(result), value);
        inc_ref(result);
        dec_ref(result);
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        dec_ref(result);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn foreign_payload_is_borrowed_and_wrong_tags_do_not_consume_values() {
    let releases = Arc::new(AtomicUsize::new(0));
    unsafe {
        let owner = probe(&releases);
        assert_eq!(
            p50_foreign_payload(owner),
            Some(reml_foreign_owner_payload(owner))
        );
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        dec_ref(owner);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        let wrong = reml_box_i64(61);
        assert!(p50_foreign_payload(wrong).is_none());
        assert_eq!(reml_unbox_i64(wrong), 61);
        dec_ref(wrong);
        assert!(p50_foreign_payload(std::ptr::null_mut()).is_none());
    }
}
