//! Iterator ABI adapters for transformations, short-circuiting, windows, and folds, with callback ownership.
use super::collections_callback_abi::runtime_iter_predicate;
use super::collections_error_abi::{runtime_collect_error, runtime_collect_list_error};
use super::collections_iter_owner::{
    runtime_box_iter_values, runtime_box_iter_values_borrowed, runtime_box_iter_values_owned,
    runtime_iter_values_from_input,
};
use super::collections_key_abi::KeyLayoutOwner;
use super::{
    callback, dec_ref, inc_ref, ok_result, reml_adt_payload, reml_call_propagating,
    reml_collection_key_order, reml_is_ctor_tag, reml_panic_generation, reml_tuple_from,
    runtime_build_ptr_list_payload, RESULT_TAG_OK,
};
use std::ffi::c_void;
use std::ops::ControlFlow;

#[no_mangle]
pub extern "C" fn reml_std_collections_iter_empty() -> *mut c_void {
    runtime_box_iter_values_owned(Vec::new())
}

#[no_mangle]
pub extern "C" fn reml_std_collections_iter_once(value: *mut c_void) -> *mut c_void {
    runtime_box_iter_values_borrowed(vec![value])
}

#[no_mangle]
pub extern "C" fn Iter_u002Emap(iter_ptr: *mut c_void, closure: *mut c_void) -> *mut c_void {
    #[cfg(feature = "iter_ffi_exports")]
    if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_map_owner(iter_ptr, closure) } {
        return iter;
    }
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    if closure.is_null() {
        return runtime_box_iter_values_borrowed(values);
    }
    let mapped = values
        .into_iter()
        .map(|value| {
            let mut args = [value];
            unsafe { callback::call(closure, &mut args) }
        })
        .collect::<Vec<_>>();
    runtime_box_iter_values(mapped)
}

#[export_name = "reml_std_collections_iter_map"]
pub extern "C" fn reml_std_collections_iter_map_export(
    iter_ptr: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    Iter_u002Emap(iter_ptr, closure)
}

#[no_mangle]
pub extern "C" fn Iter_u002Efilter(iter_ptr: *mut c_void, closure: *mut c_void) -> *mut c_void {
    #[cfg(feature = "iter_ffi_exports")]
    if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_filter_owner(iter_ptr, closure) } {
        return iter;
    }
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    if closure.is_null() {
        return runtime_box_iter_values_borrowed(values);
    }
    let filtered = values
        .into_iter()
        .filter(|value| runtime_iter_predicate(closure, *value))
        .collect::<Vec<_>>();
    runtime_box_iter_values_borrowed(filtered)
}

#[export_name = "reml_std_collections_iter_filter"]
pub extern "C" fn reml_std_collections_iter_filter_export(
    iter_ptr: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    Iter_u002Efilter(iter_ptr, closure)
}

/// Type-erased generic ABI for `Iter.flat_map`. Pulls the outer sequence lazily and drains each inner sequence in order.
#[export_name = "reml_std_collections_iter_flat_map"]
pub extern "C" fn reml_std_collections_iter_flat_map_export(
    iter_ptr: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    #[cfg(feature = "iter_ffi_exports")]
    if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_flat_map_owner(iter_ptr, closure) }
    {
        return iter;
    }
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    if closure.is_null() {
        return runtime_box_iter_values_owned(Vec::new());
    }
    let mut flattened = Vec::new();
    for value in values {
        unsafe { append_flattened_values(&mut flattened, closure, value) };
    }
    runtime_box_iter_values_owned(flattened)
}

/// Borrows the input and retains the first item for which the predicate returns `wanted`.
/// `None` means that every item was tried. An unrecognized input or missing predicate is an error.
fn find_item(
    iter_ptr: *mut c_void,
    predicate: *mut c_void,
    wanted: bool,
) -> Result<Option<*mut c_void>, ()> {
    if predicate.is_null() {
        return Err(());
    }
    let mut found = None;
    let visit = |value| {
        let matched = runtime_iter_predicate(predicate, value) == wanted;
        if callback::panicked() {
            return ControlFlow::Break(std::ptr::null_mut());
        }
        if matched {
            unsafe { inc_ref(value) };
            found = Some(value);
            return ControlFlow::Break(std::ptr::null_mut());
        }
        ControlFlow::Continue(())
    };
    #[cfg(feature = "iter_ffi_exports")]
    let visited = unsafe { crate::prelude::iter::ffi::visit_iter(iter_ptr, true, Some(visit)) };
    #[cfg(not(feature = "iter_ffi_exports"))]
    let visited = unsafe { runtime_iter_values_from_input(iter_ptr) }
        .map(|values| values.into_iter().try_for_each(visit));
    visited.map(|_| found).ok_or(())
}

/// Whether an item for which the predicate returns `wanted` exists, or `None` for invalid input.
fn has_item(iter_ptr: *mut c_void, predicate: *mut c_void, wanted: bool) -> Option<bool> {
    let found = find_item(iter_ptr, predicate, wanted).ok()?;
    if let Some(value) = found {
        unsafe { dec_ref(value) };
    }
    Some(found.is_some())
}

/// Type-erased generic ABI for `Iter.all`. Borrows the input and short-circuits when the predicate determines the result.
#[export_name = "reml_std_collections_iter_all"]
pub extern "C" fn reml_std_collections_iter_all_export(
    iter_ptr: *mut c_void,
    predicate: *mut c_void,
) -> bool {
    callback::propagating(|| has_item(iter_ptr, predicate, false) == Some(false))
}

/// Type-erased generic ABI for `Iter.any`. Borrows the input and short-circuits when the predicate determines the result.
#[export_name = "reml_std_collections_iter_any"]
pub extern "C" fn reml_std_collections_iter_any_export(
    iter_ptr: *mut c_void,
    predicate: *mut c_void,
) -> bool {
    callback::propagating(|| has_item(iter_ptr, predicate, true) == Some(true))
}

/// Type-erased generic ABI for `Iter.find`. Returns a match owned independently of the input iterator.
#[export_name = "reml_std_collections_iter_find"]
pub extern "C" fn reml_std_collections_iter_find_export(
    iter_ptr: *mut c_void,
    predicate: *mut c_void,
) -> *mut c_void {
    callback::propagating(|| {
        let found = find_item(iter_ptr, predicate, true).ok().flatten();
        found.unwrap_or(std::ptr::null_mut())
    })
}

/// Streams candidates, retaining only the best item and its owned key.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_max_with_key_v1(
    iter: *mut c_void,
    key: *mut c_void,
) -> *mut c_void {
    iter_max_with_key(iter, key, None)
}

/// Selects the key with its static layout when its runtime tag is ambiguous.
///
/// # Safety
/// The compiler passes valid Reml values and `data` addresses `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn reml_iter_max_with_key_typed_v1(
    iter: *mut c_void,
    key: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        const MESSAGE: &str = "Iter.max_with_key のキーレイアウトが不正です";
        unsafe extern "C" {
            fn reml_panic_raise(message: *const u8, length: i64);
        }
        unsafe { reml_panic_raise(MESSAGE.as_ptr(), MESSAGE.len() as i64) };
        return std::ptr::null_mut();
    };
    iter_max_with_key(iter, key, Some(&layout))
}

fn iter_max_with_key(
    iter: *mut c_void,
    key: *mut c_void,
    layout: Option<&KeyLayoutOwner>,
) -> *mut c_void {
    if key.is_null() {
        return std::ptr::null_mut();
    }
    let generation = unsafe { reml_panic_generation() };
    let mut best: Option<(*mut c_void, *mut c_void)> = None;
    let visit = |item| {
        let score = unsafe { reml_call_propagating(key, 1, [item].as_mut_ptr()) };
        if unsafe { reml_panic_generation() } != generation {
            unsafe { dec_ref(score) };
            return ControlFlow::Break(std::ptr::null_mut());
        }
        let wins = best.is_none_or(|(_, previous)| unsafe {
            match layout {
                Some(layout) => layout.order(score, previous) > 0,
                None => reml_collection_key_order(score as usize, previous as usize) > 0,
            }
        });
        if wins {
            unsafe { inc_ref(item) };
            if let Some((item, previous)) = best.replace((item, score)) {
                unsafe {
                    dec_ref(item);
                    dec_ref(previous);
                }
            }
        } else {
            unsafe { dec_ref(score) };
        }
        ControlFlow::Continue(())
    };
    #[cfg(feature = "iter_ffi_exports")]
    let outcome = unsafe { crate::prelude::iter::ffi::visit_iter(iter, true, Some(visit)) };
    #[cfg(not(feature = "iter_ffi_exports"))]
    let outcome = unsafe { runtime_iter_values_from_input(iter) }
        .map(|values| values.into_iter().try_for_each(visit));

    let Some((item, score)) = best else {
        return std::ptr::null_mut();
    };
    let pair = if matches!(outcome, Some(ControlFlow::Continue(()))) {
        unsafe { reml_tuple_from(2, [item, score].as_mut_ptr()) }
    } else {
        std::ptr::null_mut()
    };
    unsafe {
        dec_ref(item);
        dec_ref(score);
    }
    if pair.is_null() {
        return pair;
    }
    crate::errors_adt_abi::reml_std_errors_option_some_v1(pair)
}

/// Type-erased generic ABI for `Iter.chunks`. Transfers each nested list owner to the iterator owner.
#[export_name = "reml_std_collections_iter_chunks"]
pub extern "C" fn reml_std_collections_iter_chunks_export(
    iter_ptr: *mut c_void,
    size: i64,
) -> *mut c_void {
    callback::propagating(|| {
        let size = match window_size_or_error(size, "Iter.chunks size must be greater than zero") {
            Ok(size) => size,
            Err(error) => return error,
        };
        let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
            return unsafe { runtime_collect_list_error("collections.iter.chunks.invalid_input") };
        };
        let chunks = values
            .chunks(size)
            .map(|chunk| unsafe { runtime_build_ptr_list_payload(chunk) })
            .collect::<Vec<_>>();
        ok_result(runtime_box_iter_values_owned(chunks))
    })
}

/// Type-erased generic ABI for `Iter.windows`. Returns an independent list owner for each overlapping window.
#[export_name = "reml_std_collections_iter_windows"]
pub extern "C" fn reml_std_collections_iter_windows_export(
    iter_ptr: *mut c_void,
    size: i64,
) -> *mut c_void {
    callback::propagating(|| {
        let size = match window_size_or_error(size, "Iter.windows size must be greater than zero") {
            Ok(size) => size,
            Err(error) => return error,
        };
        let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
            return unsafe { runtime_collect_list_error("collections.iter.windows.invalid_input") };
        };
        let windows = values
            .windows(size)
            .map(|window| unsafe { runtime_build_ptr_list_payload(window) })
            .collect::<Vec<_>>();
        ok_result(runtime_box_iter_values_owned(windows))
    })
}

#[no_mangle]
pub extern "C" fn Iter_u002Edrop(iter_ptr: *mut c_void, count: i64) -> *mut c_void {
    #[cfg(feature = "iter_ffi_exports")]
    if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_drop_owner(iter_ptr, count) } {
        return iter;
    }
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    let count = count.max(0) as usize;
    let values = values.into_iter().skip(count).collect::<Vec<_>>();
    let result = runtime_box_iter_values_borrowed(values);
    #[cfg(feature = "iter_ffi_exports")]
    unsafe {
        crate::prelude::iter::ffi::inherit_materialized_collector_audit(result, &[iter_ptr])
    };
    result
}

#[export_name = "reml_std_collections_iter_drop"]
pub extern "C" fn reml_std_collections_iter_drop_export(
    iter_ptr: *mut c_void,
    count: i64,
) -> *mut c_void {
    Iter_u002Edrop(iter_ptr, count)
}

#[no_mangle]
pub extern "C" fn Iter_u002Etake(iter_ptr: *mut c_void, count: i64) -> *mut c_void {
    #[cfg(feature = "iter_ffi_exports")]
    if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_take_owner(iter_ptr, count) } {
        return iter;
    }
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    let count = count.max(0) as usize;
    let values = values.into_iter().take(count).collect::<Vec<_>>();
    let result = runtime_box_iter_values_borrowed(values);
    #[cfg(feature = "iter_ffi_exports")]
    unsafe {
        crate::prelude::iter::ffi::inherit_materialized_collector_audit(result, &[iter_ptr])
    };
    result
}

#[export_name = "reml_std_collections_iter_take"]
pub extern "C" fn reml_std_collections_iter_take_export(
    iter_ptr: *mut c_void,
    count: i64,
) -> *mut c_void {
    Iter_u002Etake(iter_ptr, count)
}

#[no_mangle]
pub extern "C" fn Iter_u002Ezip(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    callback::propagating(|| {
        #[cfg(feature = "iter_ffi_exports")]
        if let Some(iter) = unsafe { crate::prelude::iter::ffi::try_zip_owners(left, right) } {
            return iter;
        }
        let Some(left_values) = (unsafe { runtime_iter_values_from_input(left) }) else {
            return std::ptr::null_mut();
        };
        let Some(right_values) = (unsafe { runtime_iter_values_from_input(right) }) else {
            return std::ptr::null_mut();
        };
        let mut values = Vec::new();
        for (lhs, rhs) in left_values.into_iter().zip(right_values.into_iter()) {
            let mut fields = [lhs, rhs];
            values.push(unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) });
        }
        let result = runtime_box_iter_values(values);
        #[cfg(feature = "iter_ffi_exports")]
        unsafe {
            crate::prelude::iter::ffi::inherit_materialized_collector_audit(result, &[left, right])
        };
        result
    })
}

#[export_name = "reml_std_collections_iter_zip"]
pub extern "C" fn reml_std_collections_iter_zip_export(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    Iter_u002Ezip(left, right)
}

#[no_mangle]
pub extern "C" fn Iter_u002Etry_fold(
    iter_ptr: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    if init.is_null() {
        return std::ptr::null_mut();
    }
    try_fold(iter_ptr, init, closure, false)
}

/// Starts with a borrowed accumulator and stops on the first `Err` or panic.
#[no_mangle]
pub extern "C" fn reml_iter_try_fold_propagating(
    iter_ptr: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    try_fold(iter_ptr, init, closure, true)
}

fn try_fold(
    iter_ptr: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
    propagating: bool,
) -> *mut c_void {
    unsafe { inc_ref(init) };

    let mut acc = init;
    let before = propagating.then(|| unsafe { reml_panic_generation() });
    let visit = |value| {
        let mut args = [acc, value];
        let result = unsafe {
            if let Some(previous) = before {
                let result = reml_call_propagating(closure, 2, args.as_mut_ptr());
                if previous != reml_panic_generation() {
                    return ControlFlow::Break(std::ptr::null_mut());
                }
                result
            } else {
                callback::call(closure, &mut args)
            }
        };
        if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
            return ControlFlow::Break(result);
        }
        let next = unsafe { reml_adt_payload(result) };
        unsafe { inc_ref(next) };
        unsafe { dec_ref(result) };
        if !propagating && next.is_null() {
            return ControlFlow::Break(std::ptr::null_mut());
        }
        unsafe { dec_ref(std::mem::replace(&mut acc, next)) };
        ControlFlow::Continue(())
    };
    let visit = (!closure.is_null()).then_some(visit);
    #[cfg(feature = "iter_ffi_exports")]
    let outcome = unsafe { crate::prelude::iter::ffi::visit_iter(iter_ptr, propagating, visit) };
    #[cfg(not(feature = "iter_ffi_exports"))]
    let outcome = unsafe { runtime_iter_values_from_input(iter_ptr) }.map(|values| match visit {
        Some(visit) => values.into_iter().try_for_each(visit),
        None => ControlFlow::Continue(()),
    });

    if let Some(ControlFlow::Continue(())) = outcome {
        return ok_result(acc);
    }
    unsafe { dec_ref(acc) };
    match outcome {
        Some(ControlFlow::Break(result)) => result,
        _ => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_collections_iter_try_fold"]
pub extern "C" fn reml_std_collections_iter_try_fold_export(
    iter_ptr: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    Iter_u002Etry_fold(iter_ptr, init, closure)
}

unsafe fn append_flattened_values(
    flattened: &mut Vec<*mut c_void>,
    closure: *mut c_void,
    value: *mut c_void,
) {
    let mut args = [value];
    let inner_owner = unsafe { callback::call(closure, &mut args) };
    if inner_owner.is_null() {
        return;
    }
    if let Some(inner_values) = unsafe { runtime_iter_values_from_input(inner_owner) } {
        for inner in inner_values {
            unsafe { inc_ref(inner) };
            flattened.push(inner);
        }
    }
    unsafe { dec_ref(inner_owner) };
}

fn window_size_or_error(size: i64, message: &str) -> Result<usize, *mut c_void> {
    const CAPACITY_OVERFLOW_TAG: i32 = 1;
    match usize::try_from(size) {
        Ok(size) if size > 0 => Ok(size),
        _ => Err(unsafe { runtime_collect_error(CAPACITY_OVERFLOW_TAG, message) }),
    }
}

#[cfg(test)]
mod iterator_callback_boundary_tests {
    use super::*;
    use crate::{reml_adt_new, reml_box_bool, reml_box_i64, reml_unbox_i64};
    use std::sync::atomic::{AtomicUsize, Ordering};
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static MODE: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn predicate(
        _env: *mut c_void,
        _argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        CALLS.fetch_add(1, Ordering::SeqCst);
        if MODE.load(Ordering::SeqCst) == 1 {
            return std::ptr::null_mut();
        }
        unsafe { reml_box_bool(u8::from(reml_unbox_i64(*argv) == 2)) }
    }

    #[test]
    fn predicate_short_circuit_and_null_callback_preserve_input_and_independent_find() {
        MODE.store(0, Ordering::SeqCst);
        let input = runtime_box_iter_values_owned(vec![
            unsafe { reml_box_i64(1) },
            unsafe { reml_box_i64(2) },
            unsafe { reml_box_i64(3) },
        ]);
        let callback = unsafe { reml_closure_new(std::ptr::null_mut(), predicate as *mut c_void) };
        CALLS.store(0, Ordering::SeqCst);
        assert!(!reml_std_collections_iter_all_export(input, callback));
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        CALLS.store(0, Ordering::SeqCst);
        assert!(reml_std_collections_iter_any_export(input, callback));
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        CALLS.store(0, Ordering::SeqCst);
        let found = reml_std_collections_iter_find_export(input, callback);
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        assert!(reml_std_collections_iter_all_export(
            std::ptr::null_mut(),
            callback
        ));
        assert!(!reml_std_collections_iter_any_export(
            std::ptr::null_mut(),
            callback
        ));
        assert!(reml_std_collections_iter_find_export(std::ptr::null_mut(), callback).is_null());
        assert!(!reml_std_collections_iter_all_export(
            input,
            std::ptr::null_mut()
        ));
        assert!(!reml_std_collections_iter_any_export(
            input,
            std::ptr::null_mut()
        ));
        assert!(reml_std_collections_iter_find_export(input, std::ptr::null_mut()).is_null());
        MODE.store(1, Ordering::SeqCst);
        for (operation, expected_calls) in [
            (
                reml_std_collections_iter_all_export
                    as extern "C" fn(*mut c_void, *mut c_void) -> bool,
                1,
            ),
            (reml_std_collections_iter_any_export, 3),
        ] {
            CALLS.store(0, Ordering::SeqCst);
            assert!(!operation(input, callback));
            assert_eq!(CALLS.load(Ordering::SeqCst), expected_calls);
        }
        CALLS.store(0, Ordering::SeqCst);
        assert!(reml_std_collections_iter_find_export(input, callback).is_null());
        assert_eq!(CALLS.load(Ordering::SeqCst), 3);
        unsafe {
            dec_ref(input);
            dec_ref(callback);
        }
        assert_eq!(unsafe { reml_unbox_i64(found) }, 2);
        unsafe { dec_ref(found) };
    }

    unsafe extern "C" fn fold(
        _env: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        CALLS.fetch_add(1, Ordering::SeqCst);
        match MODE.load(Ordering::SeqCst) {
            0 => std::ptr::null_mut(),
            1 => unsafe { reml_adt_new(RESULT_TAG_OK, std::ptr::null_mut()) },
            2 => unsafe { reml_adt_new(crate::RESULT_TAG_ERR, std::ptr::null_mut()) },
            _ => unsafe { reml_box_i64(71) },
        }
    }

    #[test]
    fn try_fold_short_circuits_on_null_empty_payloads_and_non_results_in_order() {
        let input = runtime_box_iter_values_owned(vec![unsafe { reml_box_i64(1) }, unsafe {
            reml_box_i64(2)
        }]);
        let init = unsafe { reml_box_i64(5) };
        let callback = unsafe { reml_closure_new(std::ptr::null_mut(), fold as *mut c_void) };
        for mode in 0..4 {
            MODE.store(mode, Ordering::SeqCst);
            CALLS.store(0, Ordering::SeqCst);
            let result = Iter_u002Etry_fold(input, init, callback);
            assert_eq!(CALLS.load(Ordering::SeqCst), 1);
            match mode {
                0 | 1 => assert!(result.is_null()),
                2 => assert!(unsafe { reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) }),
                _ => assert_eq!(unsafe { reml_unbox_i64(result) }, 71),
            }
            assert_eq!(unsafe { reml_unbox_i64(init) }, 5);
            unsafe { dec_ref(result) };
        }
        let identity = Iter_u002Etry_fold(input, init, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(identity, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_adt_payload(identity) }, init);
        assert!(Iter_u002Etry_fold(init, init, std::ptr::null_mut()).is_null());
        unsafe {
            dec_ref(identity);
            dec_ref(input);
            dec_ref(init);
            dec_ref(callback);
        }
    }

    #[test]
    fn checked_try_fold_continues_with_a_null_accumulator() {
        let input = runtime_box_iter_values_owned(vec![std::ptr::null_mut(); 2]);
        let callback = unsafe { reml_closure_new(std::ptr::null_mut(), fold as *mut c_void) };
        MODE.store(1, Ordering::SeqCst);
        CALLS.store(0, Ordering::SeqCst);
        let value = reml_iter_try_fold_propagating(input, std::ptr::null_mut(), callback);
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        assert!(unsafe { reml_is_ctor_tag(value, RESULT_TAG_OK) });
        assert!(unsafe { reml_adt_payload(value) }.is_null());
        unsafe {
            dec_ref(value);
            dec_ref(callback);
            dec_ref(input);
        }
    }
}
