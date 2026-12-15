//! Transfers initial references into native records and lists.
//! Constructors retain child references for their parent, and these helpers consume each input reference once.
use crate::collections_list_abi::runtime_build_ptr_list_payload;
use crate::{dec_ref, reml_record_from};
use std::ffi::c_void;

pub(crate) unsafe fn runtime_owned_record(mut fields: Vec<*mut c_void>) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { release_initial_refs(fields) };
    record
}

pub(crate) unsafe fn runtime_owned_list(values: Vec<*mut c_void>) -> *mut c_void {
    let list = unsafe { runtime_build_ptr_list_payload(&values) };
    unsafe { release_initial_refs(values) };
    list
}
// Consume the input vector in order after the constructor retains its children. Own the vector's iterator here.
unsafe fn release_initial_refs(values: Vec<*mut c_void>) {
    for value in values {
        if !value.is_null() {
            unsafe { dec_ref(value) };
        }
    }
}

#[cfg(test)]
mod native_aggregate_boundary_tests {
    use super::*;
    use crate::collections_list_abi::runtime_collect_ptr_list;
    use crate::native_value_access::net_field_ptr;
    use crate::{inc_ref, reml_foreign_owner_new, reml_get_type_tag, REML_TAG_RECORD};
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
