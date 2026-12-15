//! Private atomic owner, accepted orderings, borrowed loads, and slot ownership transitions.
use super::{
    dec_ref, inc_ref, reml_collection_value_compare, reml_foreign_owner_new,
    reml_foreign_owner_payload, reml_get_type_tag, reml_is_ctor_tag, reml_result_err_payload,
    reml_result_ok_payload, REML_TAG_FOREIGN_OWNER,
};
use std::{ffi::c_void, sync::Mutex};

const P50_ATOMIC_MAGIC: u64 = 0x5245_4d4c_4154_4f4d;

struct RuntimeP50Atomic {
    magic: u64,
    value: Mutex<usize>,
}

impl Drop for RuntimeP50Atomic {
    fn drop(&mut self) {
        let value = *self.value.get_mut().expect("P50 atomic mutex poisoned");
        unsafe { dec_ref(value as *mut c_void) };
    }
}

extern "C" fn release_p50_atomic(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Atomic) });
    }
}

fn p50_atomic_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Atomic> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *mut RuntimeP50Atomic;
    if payload.is_null() || unsafe { (*payload).magic } != P50_ATOMIC_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

fn p50_memory_order_tag(value: *mut c_void) -> Option<i32> {
    (0..=4).find(|tag| unsafe { reml_is_ctor_tag(value, *tag) })
}

/// Versioned constructor for creating an `Atomic<T>` owner through FFI.
#[export_name = "reml_std_concurrency_atomic_new_v1"]
pub extern "C" fn reml_std_concurrency_atomic_new(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    let payload = Box::into_raw(Box::new(RuntimeP50Atomic {
        magic: P50_ATOMIC_MAGIC,
        value: Mutex::new(value as usize),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_atomic as *mut c_void) }
}

#[export_name = "reml_std_concurrency_atomic_load"]
pub extern "C" fn reml_std_concurrency_atomic_load(
    atomic: *mut c_void,
    order: *mut c_void,
) -> *mut c_void {
    if !valid_load_order(order) {
        return std::ptr::null_mut();
    }
    let Some(atomic) = p50_atomic_from_value(atomic) else {
        return std::ptr::null_mut();
    };
    let value = *atomic.value.lock().expect("P50 atomic mutex poisoned") as *mut c_void;
    unsafe { inc_ref(value) };
    value
}

#[export_name = "reml_std_concurrency_atomic_compare_exchange"]
pub extern "C" fn reml_std_concurrency_atomic_compare_exchange(
    atomic: *mut c_void,
    current: *mut c_void,
    new: *mut c_void,
    success: *mut c_void,
    failure: *mut c_void,
) -> *mut c_void {
    if !valid_exchange_orders(success, failure) {
        return std::ptr::null_mut();
    }
    let Some(atomic) = p50_atomic_from_value(atomic) else {
        return std::ptr::null_mut();
    };
    let mut slot = atomic.value.lock().expect("P50 atomic mutex poisoned");
    exchange_slot_value(&mut slot, current, new)
}

fn valid_load_order(order: *mut c_void) -> bool {
    p50_memory_order_tag(order).is_some_and(|order| matches!(order, 0 | 1 | 4))
}

fn valid_exchange_orders(success: *mut c_void, failure: *mut c_void) -> bool {
    let (Some(success), Some(failure)) =
        (p50_memory_order_tag(success), p50_memory_order_tag(failure))
    else {
        return false;
    };
    matches!(success, 0..=4) && matches!(failure, 0 | 1 | 4)
}

fn exchange_slot_value(slot: &mut usize, current: *mut c_void, new: *mut c_void) -> *mut c_void {
    let observed = *slot as *mut c_void;
    let equal = unsafe { reml_collection_value_compare(observed as usize, current as usize) == 0 };
    if equal {
        unsafe { inc_ref(new) };
        *slot = new as usize;
        unsafe { reml_result_ok_payload(observed) }
    } else {
        unsafe { inc_ref(observed) };
        unsafe { reml_result_err_payload(observed) }
    }
}

#[cfg(test)]
mod atomic_boundary_tests {
    use super::*;
    use crate::{reml_adt_new, reml_adt_payload, reml_box_i64, reml_unbox_i64};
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
