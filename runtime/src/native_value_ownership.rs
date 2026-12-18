//! Transfers initial references into native records and lists via C runtime helpers.
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_record_from_owned(count: i64, fields: *mut *mut c_void) -> *mut c_void;
    fn reml_list_from_owned(values: *mut *mut c_void, count: usize) -> *mut c_void;
}

pub(crate) unsafe fn runtime_owned_record(mut fields: Vec<*mut c_void>) -> *mut c_void {
    unsafe { reml_record_from_owned(fields.len() as i64, fields.as_mut_ptr()) }
}

pub(crate) unsafe fn runtime_owned_list(mut values: Vec<*mut c_void>) -> *mut c_void {
    unsafe { reml_list_from_owned(values.as_mut_ptr(), values.len()) }
}

#[cfg(test)]
mod native_aggregate_boundary_tests {
    use super::*;
    use crate::collections_list_abi::runtime_collect_ptr_list;
    use crate::native_value_access::net_field_ptr;
    use crate::{dec_ref, inc_ref, reml_foreign_owner_new, reml_get_type_tag, REML_TAG_RECORD};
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
    fn record_transfer_consumes_initial_refs_and_parent_last_drop_releases_children() {
        let releases = Arc::new(AtomicUsize::new(0));
        let first = probe(&releases);
        let second = probe(&releases);
        unsafe {
            let record = runtime_owned_record(vec![first, std::ptr::null_mut(), second]);
            assert_eq!(releases.load(Ordering::SeqCst), 0);
            assert_eq!(net_field_ptr(record, 0), first);
            assert!(net_field_ptr(record, 1).is_null());
            assert_eq!(net_field_ptr(record, 2), second);
            inc_ref(record);
            dec_ref(record);
            assert_eq!(releases.load(Ordering::SeqCst), 0);
            dec_ref(record);
            assert_eq!(releases.load(Ordering::SeqCst), 2);
            let empty = runtime_owned_record(Vec::new());
            assert_eq!(reml_get_type_tag(empty), REML_TAG_RECORD);
            dec_ref(empty);
        }
    }

    #[test]
    fn list_transfer_and_shared_children_release_exactly_once() {
        let releases = Arc::new(AtomicUsize::new(0));
        let shared = probe(&releases);
        unsafe {
            inc_ref(shared);
            let list = runtime_owned_list(vec![shared, shared]);
            assert_eq!(runtime_collect_ptr_list(list), [shared, shared]);
            assert_eq!(releases.load(Ordering::SeqCst), 0);
            inc_ref(list);
            dec_ref(list);
            assert_eq!(releases.load(Ordering::SeqCst), 0);
            dec_ref(list);
            assert_eq!(releases.load(Ordering::SeqCst), 1);
            let empty = runtime_owned_list(Vec::new());
            assert!(runtime_collect_ptr_list(empty).is_empty());
            dec_ref(empty);
        }
    }
}
