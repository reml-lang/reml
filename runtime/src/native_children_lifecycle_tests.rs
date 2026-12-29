//! Tests native aggregate borrows, moves, and final release of shared parents and children with the actual provider.
use super::{
    dec_ref, inc_ref, reml_adt_new, reml_array_from, reml_foreign_owner_new,
    reml_foreign_owner_payload, reml_record_from, reml_result_err_payload, reml_result_ok_payload,
    reml_tuple_from,
};
use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};
unsafe extern "C" {
    fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    fn reml_box_from_owned(value: *mut c_void) -> *mut c_void;
}
extern "C" fn released(payload: *mut c_void) {
    // The foreign owner borrows the counter during this synchronized test and assumes no native payload header.
    unsafe { &*payload.cast::<AtomicUsize>() }.fetch_add(1, Ordering::SeqCst);
}
fn probe(counter: &AtomicUsize) -> *mut c_void {
    let payload = (counter as *const AtomicUsize).cast_mut().cast();
    let owner = unsafe { reml_foreign_owner_new(payload, released as *mut c_void) };
    assert!(!owner.is_null());
    assert_eq!(unsafe { reml_foreign_owner_payload(owner) }, payload);
    owner
}
fn parent(case: usize, child: *mut c_void) -> (*mut c_void, bool) {
    let mut items = [child, child];
    // Tuple, Record, Array, Closure, and ADT borrow. Result and Box take owned inputs.
    unsafe {
        match case {
            0 => (reml_tuple_from(2, items.as_mut_ptr()), false),
            1 => (reml_record_from(2, items.as_mut_ptr()), false),
            2 => (reml_array_from(2, items.as_mut_ptr()), false),
            3 => (reml_closure_new(child, std::ptr::null_mut()), false),
            4 => (reml_adt_new(7, child), false),
            5 => (reml_result_ok_payload(child), true),
            6 => (reml_result_err_payload(child), true),
            7 => (reml_box_from_owned(child), true),
            _ => unreachable!(),
        }
    }
}
#[test]
fn aggregate_borrow_move_alias_and_last_drop_release_each_child_exactly_once() {
    for case in 0..8 {
        for _ in 0..1000 {
            let drops = AtomicUsize::new(0);
            let child = probe(&drops);
            let (outer, moved) = parent(case, child);
            assert!(!outer.is_null());
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            if !moved {
                unsafe { dec_ref(child) };
            }
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe {
                inc_ref(outer);
                dec_ref(outer);
            }
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe { dec_ref(outer) };
            assert_eq!(drops.load(Ordering::SeqCst), 1, "case={case}");
        }
        let (empty, _) = parent(case, std::ptr::null_mut());
        assert!(!empty.is_null());
        unsafe { dec_ref(empty) };
    }
}
#[test]
fn nested_aggregate_owners_release_a_shared_leaf_once_at_fixed_depth() {
    for case in 0..8 {
        let drops = AtomicUsize::new(0);
        let mut value = probe(&drops);
        for _ in 0..256 {
            // Build a fixed-depth DAG with eight container kinds, each holding the same child twice.
            // Reference counting prevents recursive double release. Each level consumes or releases its local owner.
            let (outer, moved) = parent(case, value);
            assert!(!outer.is_null());
            if !moved {
                unsafe { dec_ref(value) };
            }
            value = outer;
            assert_eq!(drops.load(Ordering::SeqCst), 0);
        }
        unsafe {
            inc_ref(value);
            dec_ref(value);
        }
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(value) };
        assert_eq!(drops.load(Ordering::SeqCst), 1, "case={case}");
    }
}

fn collection_parent(case: usize, child: *mut c_void) -> *mut c_void {
    use super::{
        reml_set_insert, reml_set_new, List_u002Epush_front, Map_u002Eempty_map, Map_u002Einsert,
    };
    use crate::buffer_abi::{reml_buffer_push_checked_v1, reml_buffer_with_capacity_checked_v1};
    unsafe {
        match case {
            0 => crate::buffer_abi::reml_slot_new_checked_v1(child),
            1 => {
                let result = reml_buffer_with_capacity_checked_v1(0);
                let value = crate::reml_adt_payload(result);
                inc_ref(value);
                dec_ref(result);
                for _ in 0..2 {
                    inc_ref(child);
                    reml_buffer_push_checked_v1(value, child);
                }
                value
            }
            2 => {
                let empty = Map_u002Eempty_map();
                let value = Map_u002Einsert(empty, child as usize, child as usize);
                dec_ref(empty);
                value
            }
            3 => {
                let empty = reml_set_new();
                let value = reml_set_insert(empty, child);
                dec_ref(empty);
                value
            }
            4 => {
                let value = crate::collections_table_abi::reml_table_new_checked_v2();
                inc_ref(child);
                inc_ref(child);
                crate::buffer_abi::reml_table_insert_checked_v2(value, child, child);
                value
            }
            5 => List_u002Epush_front(std::ptr::null_mut(), child),
            _ => unreachable!(),
        }
    }
}
#[test]
fn native_collections_preserve_borrowed_children_and_drop_shared_parents_once() {
    for case in 0..6 {
        for _ in 0..1000 {
            let drops = AtomicUsize::new(0);
            let child = probe(&drops);
            let value = collection_parent(case, child);
            assert!(!value.is_null());
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe {
                dec_ref(child);
                inc_ref(value);
                dec_ref(value);
            }
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe { dec_ref(value) };
            assert_eq!(drops.load(Ordering::SeqCst), 1, "case={case}");
        }
        let drops = AtomicUsize::new(0);
        let mut value = probe(&drops);
        for _ in 0..256 {
            let outer = collection_parent(case, value);
            assert!(!outer.is_null());
            unsafe { dec_ref(value) };
            value = outer;
            assert_eq!(drops.load(Ordering::SeqCst), 0);
        }
        unsafe { dec_ref(value) };
        assert_eq!(drops.load(Ordering::SeqCst), 1, "depth256 case={case}");
    }
}
#[test]
fn slot_replacement_releases_previous_child_and_preserves_new_child_until_last_owner() {
    for _ in 0..1000 {
        let old_drops = AtomicUsize::new(0);
        let new_drops = AtomicUsize::new(0);
        let old = probe(&old_drops);
        let new = probe(&new_drops);
        let slot = unsafe { crate::buffer_abi::reml_slot_new_checked_v1(old) };
        unsafe {
            dec_ref(old);
            inc_ref(slot);
        }
        assert_eq!(old_drops.load(Ordering::SeqCst), 0);
        unsafe {
            crate::buffer_abi::reml_slot_set_checked_v1(slot, new);
            dec_ref(new);
        }
        assert_eq!(old_drops.load(Ordering::SeqCst), 1);
        assert_eq!(new_drops.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(slot) };
        assert_eq!(new_drops.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(slot) };
        assert_eq!(old_drops.load(Ordering::SeqCst), 1);
        assert_eq!(new_drops.load(Ordering::SeqCst), 1);
    }
}

unsafe extern "C" {
    fn reml_generator_new(thunk: *mut c_void) -> *mut c_void;
    #[link_name = "Generator_u002Efrom_fn"]
    fn generator_from_fn(closure: *mut c_void) -> *mut c_void;
}
fn unstarted_generator(case: usize, child: *mut c_void) -> *mut c_void {
    // A null code pointer represents an uncalled closure. Generator creation and destruction do not invoke it.
    let thunk = unsafe { reml_closure_new(child, std::ptr::null_mut()) };
    let generator = if case == 0 {
        unsafe { reml_generator_new(thunk) }
    } else {
        unsafe { generator_from_fn(thunk) }
    };
    assert!(!generator.is_null());
    unsafe { dec_ref(thunk) };
    generator
}
#[test]
fn unstarted_generators_keep_thunk_environment_until_the_last_shared_owner() {
    for case in 0..2 {
        for _ in 0..1000 {
            let drops = AtomicUsize::new(0);
            let child = probe(&drops);
            let generator = unstarted_generator(case, child);
            unsafe {
                dec_ref(child);
                inc_ref(generator);
                dec_ref(generator);
            }
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe { dec_ref(generator) };
            assert_eq!(drops.load(Ordering::SeqCst), 1, "case={case}");
        }
    }
}
#[test]
#[cfg(feature = "iter_ffi_exports")]
fn embedded_iter_owner_keeps_generator_after_caller_release_and_drops_environment_once() {
    use crate::prelude::iter::ffi::reml_std_collections_iter_from_generator;
    assert!(reml_std_collections_iter_from_generator(std::ptr::null_mut()).is_null());
    for case in 0..2 {
        for _ in 0..1000 {
            let drops = AtomicUsize::new(0);
            let child = probe(&drops);
            let generator = unstarted_generator(case, child);
            unsafe { dec_ref(child) };
            let iter = reml_std_collections_iter_from_generator(generator);
            assert!(!iter.is_null());
            unsafe {
                dec_ref(generator);
                inc_ref(iter);
                dec_ref(iter);
            }
            assert_eq!(drops.load(Ordering::SeqCst), 0);
            unsafe { dec_ref(iter) };
            assert_eq!(drops.load(Ordering::SeqCst), 1, "case={case}");
        }
    }
}

extern "C" fn finalized(context: *mut c_void) -> i32 {
    unsafe { &*context.cast::<AtomicUsize>() }.fetch_add(1, Ordering::SeqCst);
    0
}
fn observe_finalizer(value: *mut c_void, counter: &AtomicUsize) {
    assert!(unsafe {
        super::reml_object_register_finalizer(
            value,
            (counter as *const AtomicUsize).cast_mut().cast(),
            finalized,
        )
    });
}
#[test]
fn native_scalar_and_string_objects_finalize_once_after_the_last_shared_owner() {
    use super::{
        reml_box_char, reml_box_float, reml_box_i64, reml_get_type_tag, runtime_box_string,
    };
    for case in 0..4 {
        for _ in 0..1000 {
            let finalizers = AtomicUsize::new(0);
            let (value, tag) = unsafe {
                match case {
                    0 => (reml_box_i64(i64::MIN), 1),
                    1 => (reml_box_float(f64::NAN), 2),
                    2 => (reml_box_char('あ' as u32), 10),
                    3 => (runtime_box_string("あ\0b"), 4),
                    _ => unreachable!(),
                }
            };
            assert!(!value.is_null());
            assert_eq!(unsafe { reml_get_type_tag(value) }, tag);
            observe_finalizer(value, &finalizers);
            unsafe {
                inc_ref(value);
                dec_ref(value);
            }
            assert_eq!(finalizers.load(Ordering::SeqCst), 0);
            unsafe { dec_ref(value) };
            assert_eq!(finalizers.load(Ordering::SeqCst), 1, "case={case}");
        }
    }
}
/// `bool` の箱は値ごとに1つで、参照を手放しても解放されない。
#[test]
fn native_bool_objects_are_shared_and_never_destroyed() {
    use super::{reml_box_bool, reml_get_type_tag, reml_unbox_bool};
    for value in [0, 1] {
        let first = unsafe { reml_box_bool(value) };
        for _ in 0..1000 {
            let next = unsafe { reml_box_bool(value) };
            assert_eq!(next, first);
            unsafe { dec_ref(next) };
        }
        assert_eq!(unsafe { reml_get_type_tag(first) }, 3);
        assert_eq!(unsafe { reml_unbox_bool(first) }, value == 1);
    }
    assert_ne!(unsafe { reml_box_bool(0) }, unsafe { reml_box_bool(1) });
}
unsafe extern "C" {
    fn reml_string_retain(value: crate::parse::ffi::reml_string_t);
    fn reml_string_release_checked(value: crate::parse::ffi::reml_string_t) -> bool;
}
#[test]
fn native_boxed_strings_keep_shared_buffer_until_the_final_raw_owner_release() {
    use super::{
        reml_box_string, reml_unbox_string, runtime_string_from_abi, runtime_string_to_abi,
    };
    for _ in 0..1000 {
        let raw = unsafe { runtime_string_to_abi("あ\0b") };
        assert!(!raw.data.is_null());
        // Allocate the raw caller owner and the two boxed buffer owners independently.
        unsafe {
            reml_string_retain(raw);
            reml_string_retain(raw);
        }
        let a = unsafe { reml_box_string(raw) };
        let b = unsafe { reml_box_string(raw) };
        let a_final = AtomicUsize::new(0);
        let b_final = AtomicUsize::new(0);
        observe_finalizer(a, &a_final);
        observe_finalizer(b, &b_final);
        unsafe {
            inc_ref(a);
            dec_ref(a);
        }
        assert_eq!(a_final.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(a) };
        assert_eq!(a_final.load(Ordering::SeqCst), 1);
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(b)) },
            "あ\0b"
        );
        unsafe { dec_ref(b) };
        assert_eq!(b_final.load(Ordering::SeqCst), 1);
        assert_eq!(unsafe { runtime_string_from_abi(raw) }, "あ\0b");
        assert!(unsafe { reml_string_release_checked(raw) });
        // The raw data has been released. Only read the counter from here on.
        assert_eq!(a_final.load(Ordering::SeqCst), 1);
        assert_eq!(b_final.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn static_strings_remain_borrowed_after_box_and_raw_owner_operations() {
    use super::{reml_box_string, reml_unbox_string, runtime_string_from_abi};
    static TEXT: &[u8] = "静的\0文字".as_bytes();
    for _ in 0..1000 {
        let raw = crate::parse::ffi::reml_string_t {
            data: TEXT.as_ptr(),
            length: TEXT.len() as i64,
        };
        unsafe {
            reml_string_retain(raw);
            reml_string_retain(raw);
        }
        let a = unsafe { reml_box_string(raw) };
        let b = unsafe { reml_box_string(raw) };
        let drops = AtomicUsize::new(0);
        observe_finalizer(a, &drops);
        observe_finalizer(b, &drops);
        unsafe {
            inc_ref(a);
            dec_ref(a);
        }
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(a) };
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(b)) },
            "静的\0文字"
        );
        unsafe { dec_ref(b) };
        assert_eq!(drops.load(Ordering::SeqCst), 2);
        // A static buffer never becomes a registry owner, so checked release returns false.
        assert!(!unsafe { reml_string_release_checked(raw) });
        assert_eq!(unsafe { runtime_string_from_abi(raw) }, "静的\0文字");
    }
}
#[test]
fn empty_strings_keep_null_and_static_buffer_release_boundaries() {
    use super::{
        reml_box_string, reml_unbox_string, runtime_box_string, runtime_string_from_abi,
        runtime_string_to_abi,
    };
    static EMPTY: &[u8] = b"";
    for _ in 0..1000 {
        let raw = unsafe { runtime_string_to_abi("") };
        assert!(raw.data.is_null());
        assert_eq!(raw.length, 0);
        let static_raw = crate::parse::ffi::reml_string_t {
            data: EMPTY.as_ptr(),
            length: 0,
        };
        let drops = AtomicUsize::new(0);
        for value in [
            unsafe { runtime_box_string("") },
            unsafe { reml_box_string(raw) },
            unsafe { reml_box_string(static_raw) },
        ] {
            observe_finalizer(value, &drops);
            assert_eq!(
                unsafe { runtime_string_from_abi(reml_unbox_string(value)) },
                ""
            );
            unsafe {
                inc_ref(value);
                dec_ref(value);
                dec_ref(value);
            }
        }
        assert_eq!(drops.load(Ordering::SeqCst), 3);
        unsafe {
            reml_string_retain(raw);
            reml_string_retain(static_raw);
        }
        // Null with length zero is a valid no-op. A non-null static view is unregistered and returns false.
        assert!(unsafe { reml_string_release_checked(raw) });
        assert!(!unsafe { reml_string_release_checked(static_raw) });
        assert_eq!(unsafe { runtime_string_from_abi(static_raw) }, "");
    }
}
unsafe extern "C" {
    fn reml_op_level_new(builder: *mut c_void) -> *mut c_void;
}
#[test]
fn op_level_keeps_the_builder_as_a_borrowed_opaque_pointer() {
    for _ in 0..1000 {
        let child_drops = AtomicUsize::new(0);
        let child = probe(&child_drops);
        let level = unsafe { reml_op_level_new(child) };
        assert_eq!(unsafe { super::reml_get_type_tag(level) }, 12);
        let level_drops = AtomicUsize::new(0);
        observe_finalizer(level, &level_drops);
        unsafe {
            inc_ref(level);
            dec_ref(level);
        }
        assert_eq!(level_drops.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(level) };
        assert_eq!(level_drops.load(Ordering::SeqCst), 1);
        assert_eq!(child_drops.load(Ordering::SeqCst), 0);
        // The constructor and destructor do not retain or release the opaque builder.
        unsafe { dec_ref(child) };
        assert_eq!(child_drops.load(Ordering::SeqCst), 1);
    }
}
