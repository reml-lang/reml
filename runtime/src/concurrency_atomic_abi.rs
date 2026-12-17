//! Thin Rust wrappers for the C-implemented `Atomic<T>` ABI in `std_concurrency_atomic_exports.c`.
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_std_concurrency_atomic_new_v1(value: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_concurrency_atomic_load"]
    fn c_reml_std_concurrency_atomic_load(atomic: *mut c_void, order: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_concurrency_atomic_compare_exchange"]
    fn c_reml_std_concurrency_atomic_compare_exchange(
        atomic: *mut c_void,
        current: *mut c_void,
        new: *mut c_void,
        success: *mut c_void,
        failure: *mut c_void,
    ) -> *mut c_void;
}

/// Versioned constructor for creating an `Atomic<T>` owner through FFI.
pub extern "C" fn reml_std_concurrency_atomic_new(value: *mut c_void) -> *mut c_void {
    unsafe { reml_std_concurrency_atomic_new_v1(value) }
}

/// Loads the current value from an `Atomic<T>` owner through FFI.
pub extern "C" fn reml_std_concurrency_atomic_load(
    atomic: *mut c_void,
    order: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_concurrency_atomic_load(atomic, order) }
}

/// Performs a compare-and-exchange operation on an `Atomic<T>` owner through FFI.
pub extern "C" fn reml_std_concurrency_atomic_compare_exchange(
    atomic: *mut c_void,
    current: *mut c_void,
    new: *mut c_void,
    success: *mut c_void,
    failure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_concurrency_atomic_compare_exchange(atomic, current, new, success, failure) }
}

#[cfg(test)]
mod atomic_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, reml_adt_new, reml_adt_payload, reml_box_i64, reml_foreign_owner_new,
        reml_is_ctor_tag, reml_unbox_i64,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RELEASES: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn release_child(payload: *mut c_void) {
        drop(unsafe { Box::from_raw(payload.cast::<u8>()) });
        RELEASES.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn atomic_orders_preserve_accepted_values_and_failed_compare_keeps_the_slot() {
        let orders = (0..=5)
            .map(|tag| unsafe { reml_adt_new(tag, std::ptr::null_mut()) })
            .collect::<Vec<_>>();
        let value = unsafe { reml_box_i64(1) };
        let atomic = reml_std_concurrency_atomic_new(value);
        unsafe { dec_ref(value) };
        for (tag, order) in orders.iter().enumerate() {
            let loaded = reml_std_concurrency_atomic_load(atomic, *order);
            assert_eq!(!loaded.is_null(), matches!(tag, 0 | 1 | 4));
            if !loaded.is_null() {
                assert_eq!(unsafe { reml_unbox_i64(loaded) }, 1);
                unsafe { dec_ref(loaded) };
            }
        }
        let current = unsafe { reml_box_i64(2) };
        let new = unsafe { reml_box_i64(3) };
        for (success, success_order) in orders.iter().enumerate() {
            for (failure, failure_order) in orders.iter().enumerate() {
                let result = reml_std_concurrency_atomic_compare_exchange(
                    atomic,
                    current,
                    new,
                    *success_order,
                    *failure_order,
                );
                assert_eq!(
                    !result.is_null(),
                    success <= 4 && matches!(failure, 0 | 1 | 4)
                );
                if !result.is_null() {
                    assert!(unsafe { reml_is_ctor_tag(result, 1) });
                    assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(result)) }, 1);
                    unsafe { dec_ref(result) };
                }
            }
        }
        let loaded = reml_std_concurrency_atomic_load(atomic, orders[0]);
        assert_eq!(unsafe { reml_unbox_i64(loaded) }, 1);
        unsafe {
            dec_ref(loaded);
            dec_ref(current);
            dec_ref(new);
            dec_ref(atomic);
        }
        for order in orders {
            unsafe { dec_ref(order) };
        }
    }

    #[test]
    fn atomic_load_result_outlives_the_atomic_owner() {
        RELEASES.store(0, Ordering::SeqCst);
        let child = unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(1_u8)).cast(),
                release_child as *mut c_void,
            )
        };
        let atomic = reml_std_concurrency_atomic_new(child);
        unsafe { dec_ref(child) };
        let order = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
        let loaded = reml_std_concurrency_atomic_load(atomic, order);
        unsafe {
            dec_ref(atomic);
            dec_ref(order);
        }
        assert_eq!(RELEASES.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(loaded) };
        assert_eq!(RELEASES.load(Ordering::SeqCst), 1);
    }
}
