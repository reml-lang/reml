use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

unsafe extern "C" {
    fn reml_foreign_owner_new(payload: *mut c_void, release_fn: *mut c_void) -> *mut c_void;
    fn reml_foreign_owner_payload(owner: *mut c_void) -> *mut c_void;
    fn inc_ref(value: *mut c_void);
    fn dec_ref(value: *mut c_void);
}

static RELEASES: AtomicUsize = AtomicUsize::new(0);

extern "C" fn count_release(_payload: *mut c_void) {
    RELEASES.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn foreign_owner_calls_its_allocator_release_once_at_final_reml_ref() {
    // Link the package library and inspect the native runtime in the same archive.
    reml_runtime::parse_ffi::reml_parse_parser_retain(std::ptr::null_mut());
    RELEASES.store(0, Ordering::SeqCst);
    let payload = std::ptr::dangling_mut::<u8>().cast::<c_void>();
    let owner = unsafe { reml_foreign_owner_new(payload, count_release as *mut c_void) };
    assert!(!owner.is_null());
    assert_eq!(unsafe { reml_foreign_owner_payload(owner) }, payload);

    unsafe {
        inc_ref(owner);
        dec_ref(owner);
    }
    assert_eq!(RELEASES.load(Ordering::SeqCst), 0);

    unsafe { dec_ref(owner) };
    assert_eq!(RELEASES.load(Ordering::SeqCst), 1);
}
