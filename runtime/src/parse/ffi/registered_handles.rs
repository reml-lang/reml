//! Shared ownership boundary that rejects unregistered handles before changing Arc references.
use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};

pub(super) fn registered_arc_into_ptr<T>(
    value: T,
    registry: &'static OnceLock<Mutex<HashSet<usize>>>,
) -> *mut c_void {
    let handle = Arc::into_raw(Arc::new(value)).cast_mut().cast::<c_void>();
    registry
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(handle as usize);
    handle
}

pub(super) unsafe fn registered_arc_clone<T>(
    value: *const c_void,
    registry: &'static OnceLock<Mutex<HashSet<usize>>>,
) -> Option<Arc<T>> {
    if value.is_null() {
        return None;
    }
    let handles = registry
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !handles.contains(&(value as usize)) {
        return None;
    }
    unsafe { Arc::increment_strong_count(value as *const T) };
    Some(unsafe { Arc::from_raw(value as *const T) })
}

pub(super) unsafe fn registered_arc_retain<T>(
    value: *mut c_void,
    registry: &'static OnceLock<Mutex<HashSet<usize>>>,
) -> bool {
    if value.is_null() {
        return false;
    }
    let handles = registry
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !handles.contains(&(value as usize)) {
        return false;
    }
    unsafe { Arc::increment_strong_count(value as *const T) };
    true
}

pub(super) unsafe fn registered_arc_release<T>(
    value: *mut c_void,
    registry: &'static OnceLock<Mutex<HashSet<usize>>>,
) -> bool {
    if value.is_null() {
        return false;
    }
    let mut handles = registry
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !handles.contains(&(value as usize)) {
        return false;
    }
    let handle = std::mem::ManuallyDrop::new(unsafe { Arc::from_raw(value as *const T) });
    if Arc::strong_count(&handle) == 1 {
        handles.remove(&(value as usize));
    }
    unsafe { Arc::decrement_strong_count(value as *const T) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static REGISTRY: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    static POISONED: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    static DROPS: AtomicUsize = AtomicUsize::new(0);
    static POISON_DROPS: AtomicUsize = AtomicUsize::new(0);
    struct Owner;
    impl Drop for Owner {
        fn drop(&mut self) {
            assert!(matches!(
                REGISTRY.get().unwrap().try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }
    struct PoisonOwner;
    impl Drop for PoisonOwner {
        fn drop(&mut self) {
            POISON_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }
    #[test]
    fn handle_registry_preserves_missing_rejection_intermediate_owner_and_final_drop_under_lock() {
        for p in [std::ptr::null_mut(), std::ptr::dangling_mut::<c_void>()] {
            assert!(unsafe { registered_arc_clone::<Owner>(p, &REGISTRY) }.is_none());
            assert!(!unsafe { registered_arc_retain::<Owner>(p, &REGISTRY) });
            assert!(!unsafe { registered_arc_release::<Owner>(p, &REGISTRY) });
        }
        let p = registered_arc_into_ptr(Owner, &REGISTRY);
        let cloned = unsafe { registered_arc_clone::<Owner>(p, &REGISTRY) }.unwrap();
        assert_eq!(Arc::strong_count(&cloned), 2);
        assert!(unsafe { registered_arc_retain::<Owner>(p, &REGISTRY) });
        assert_eq!(Arc::strong_count(&cloned), 3);
        assert!(unsafe { registered_arc_release::<Owner>(p, &REGISTRY) });
        assert_eq!(Arc::strong_count(&cloned), 2);
        drop(cloned);
        assert_eq!(DROPS.load(Ordering::SeqCst), 0);
        assert!(unsafe { registered_arc_release::<Owner>(p, &REGISTRY) });
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
        assert!(!unsafe { registered_arc_release::<Owner>(p, &REGISTRY) });
        assert!(unsafe { registered_arc_clone::<Owner>(p, &REGISTRY) }.is_none());
    }
    #[test]
    fn handle_registry_recovers_from_poison_and_preserves_last_release() {
        let result = std::panic::catch_unwind(|| {
            let _guard = POISONED
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
                .unwrap();
            panic!("登録集合のpoison fixture");
        });
        assert!(result.is_err());
        let p = registered_arc_into_ptr(PoisonOwner, &POISONED);
        let cloned = unsafe { registered_arc_clone::<PoisonOwner>(p, &POISONED) }.unwrap();
        drop(cloned);
        assert_eq!(POISON_DROPS.load(Ordering::SeqCst), 0);
        assert!(unsafe { registered_arc_release::<PoisonOwner>(p, &POISONED) });
        assert_eq!(POISON_DROPS.load(Ordering::SeqCst), 1);
        assert!(!unsafe { registered_arc_release::<PoisonOwner>(p, &POISONED) });
    }
}
